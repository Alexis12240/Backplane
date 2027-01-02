#include "Bvh.h"

#include <algorithm>
#include <cmath>
#include <functional>
#include <limits>
#include <numeric>

namespace sexcrandr::wgpu_app {

namespace {

struct Aabb {
    Vec3 mn{1e30f, 1e30f, 1e30f};
    Vec3 mx{-1e30f, -1e30f, -1e30f};
    void grow(const Vec3& p) { mn = vmin(mn, p); mx = vmax(mx, p); }
    void grow(const Aabb& b) { mn = vmin(mn, b.mn); mx = vmax(mx, b.mx); }
    float area() const {
        Vec3 e = mx - mn;
        if (e.x < 0 || e.y < 0 || e.z < 0) return 0.0f;
        return 2.0f * (e.x * e.y + e.y * e.z + e.z * e.x);
    }
};

struct TriBuild {
    Aabb box;
    Vec3 centroid;
    uint32_t srcIdx;
};

// Out here, and `subdivide` below not a generic lambda: Visual C++ 14.52 ends with an internal error on them inside of one.
constexpr int kBins = 16;
// What a step down the tree costs, in triangles tested.
constexpr float kStep = 2.0f;
struct Bin { Aabb box; uint32_t in = 0, out = 0; };
struct Best { float cost = 1e30f; int axis = -1; float at = 0.0f; uint32_t more = 0; Aabb left, right; };

// The cheapest of the planes between the bins of `count` triangles.
void sweep(Best& best, const Bin* bins, int axis, float from, float span, uint32_t count) {
    Aabb rightBox[kBins];
    uint32_t rightCount[kBins];
    Aabb box;
    uint32_t n = 0;
    for (int i = kBins - 1; i > 0; --i) {
        box.grow(bins[i].box);
        n += bins[i].out;
        rightBox[i] = box;
        rightCount[i] = n;
    }
    box = Aabb{};
    n = 0;
    for (int i = 1; i < kBins; ++i) {
        box.grow(bins[i - 1].box);
        n += bins[i - 1].in;
        if (n == 0 || rightCount[i] == 0) continue;
        const float cost = n * box.area() + rightCount[i] * rightBox[i].area();
        if (cost < best.cost) best = {cost, axis, from + span * (float(i) / kBins), n + rightCount[i] - count, box, rightBox[i]};
    }
}

inline bool intersectAabb(const Vec3& orig, const Vec3& invDir, const float bmin[3], const float bmax[3],
                          float tMin, float tMax, float& tHit) {
    float tx1 = (bmin[0] - orig.x) * invDir.x;
    float tx2 = (bmax[0] - orig.x) * invDir.x;
    float t0 = std::min(tx1, tx2), t1 = std::max(tx1, tx2);
    float ty1 = (bmin[1] - orig.y) * invDir.y;
    float ty2 = (bmax[1] - orig.y) * invDir.y;
    t0 = std::max(t0, std::min(ty1, ty2));
    t1 = std::min(t1, std::max(ty1, ty2));
    float tz1 = (bmin[2] - orig.z) * invDir.z;
    float tz2 = (bmax[2] - orig.z) * invDir.z;
    t0 = std::max(t0, std::min(tz1, tz2));
    t1 = std::min(t1, std::max(tz1, tz2));
    tHit = t0;
    return t1 >= std::max(t0, tMin) && t0 < tMax;
}

} // namespace

void SceneBvh::build(const LoadedScene& scene, const Mat4& assembly, const std::vector<Moved>& moved, bool split) {
    nodes.clear();
    triangles.clear();
    materials.clear();

    materials.resize(scene.materials.size());
    for (size_t i = 0; i < scene.materials.size(); ++i) {
        const auto& src = scene.materials[i];
        auto& dst = materials[i];
        for (int k = 0; k < 4; ++k) dst.baseColor[k] = src.baseColor[k];
        dst.metallic = src.metallic;
        dst.roughness = src.roughness;
        dst.clearcoat = src.clearcoat;
        dst.clearcoatRoughness = src.clearcoatRoughness;
        dst.anisotropy = src.anisotropy;
        dst.role = static_cast<uint32_t>(src.role);
        dst.medium = src.medium; dst.pad1 = 0.0f;
    }

    const int printed = scene.markings();
    std::vector<GpuBvhTri> rawTris;
    std::vector<TriBuild> buildInfo;
    rawTris.reserve(scene.indices.size() / 3);
    buildInfo.reserve(scene.indices.size() / 3);

    auto run = scene.runs.begin(); // both go up the indices
    for (const auto& sm : scene.submeshes) {
        for (uint32_t i = 0; i + 2 < sm.indexCount; i += 3) {
            const auto& v0 = scene.vertices[scene.indices[sm.firstIndex + i]];
            const auto& v1 = scene.vertices[scene.indices[sm.firstIndex + i + 1]];
            const auto& v2 = scene.vertices[scene.indices[sm.firstIndex + i + 2]];
            const uint32_t index = sm.firstIndex + i;
            while (run != scene.runs.end() && index >= run->firstIndex + run->indexCount) ++run;
            const bool of = run != scene.runs.end() && index >= run->firstIndex;
            const Moved* by = of && run->moves >= 0 && size_t(run->moves) < moved.size() ? &moved[run->moves] : nullptr;
            auto turned = [&](Vec3 d) { // as gbuffer.wgsl does
                const float c = std::cos(by->turn), n = std::sin(by->turn);
                return Vec3{c * d.x + n * d.z, d.y, c * d.z - n * d.x};
            };
            auto place = [&](const float* p) {
                const Vec3 at{p[0], p[1], p[2]};
                return assembly.transformPoint(by ? by->about + turned(at - by->about) + by->off : at);
            };
            auto way = [&](const float* n) { const Vec3 d{n[0], n[1], n[2]}; return normalize(assembly.transformDir(by ? turned(d) : d)); };
            Vec3 p0 = place(v0.pos), p1 = place(v1.pos), p2 = place(v2.pos);
            Vec3 e1 = p1 - p0;
            Vec3 e2 = p2 - p0;
            if (length(cross(e1, e2)) < 1e-13f) continue;

            Vec3 n0 = way(v0.normal), n1 = way(v1.normal), n2 = way(v2.normal);

            GpuBvhTri t{};
            if (of) t.part = static_cast<float>(run->part + 1);
            t.v0[0] = p0.x; t.v0[1] = p0.y; t.v0[2] = p0.z; t.u0 = v0.uv[0];
            t.e1[0] = e1.x; t.e1[1] = e1.y; t.e1[2] = e1.z; t.v0_uv = v0.uv[1];
            t.e2[0] = e2.x; t.e2[1] = e2.y; t.e2[2] = e2.z; t.u1 = v1.uv[0];
            t.n0[0] = n0.x; t.n0[1] = n0.y; t.n0[2] = n0.z; t.v1_uv = v1.uv[1];
            t.n1[0] = n1.x; t.n1[1] = n1.y; t.n1[2] = n1.z; t.u2 = v2.uv[0];
            t.n2[0] = n2.x; t.n2[1] = n2.y; t.n2[2] = n2.z; t.v2_uv = v2.uv[1];
            t.matIdx = static_cast<uint32_t>(sm.materialIndex);
            t.role = static_cast<uint32_t>(sm.role);
            t.clear = scene.materials[sm.materialIndex].medium >= 2.0f ? 1.0f
                    : sm.role == MeshRole::Component && printed >= 0 && scene.materials[sm.materialIndex].baseColorTex == printed ? 2.0f : 0.0f;

            TriBuild tb;
            tb.box.grow(p0); tb.box.grow(p1); tb.box.grow(p2);
            tb.centroid = (p0 + p1 + p2) * (1.0f / 3.0f);
            tb.srcIdx = static_cast<uint32_t>(rawTris.size());

            rawTris.push_back(t);
            buildInfo.push_back(tb);
        }
    }

    if (rawTris.empty()) {
        GpuBvhNode dummy{};
        nodes.push_back(dummy);
        return;
    }

    // A board is long thin triangles that lie across one another's boxes, so a triangle may stand in both halves of a split, each with
    // the box of its part there (Stich, Friedrich, Dietrich: Spatial Splits in Bounding Volume Hierarchies, HPG 2009). One that a shadow ray
    // goes through and is tinted by stays whole, or it would count twice.
    size_t spare = split ? rawTris.size() / 2 : 0; // how many more there may be for it
    nodes.reserve((rawTris.size() + spare) * 2);
    nodes.emplace_back(); // root = 0
    std::vector<uint32_t> order; // the triangles as the leaves have them
    order.reserve(rawTris.size() + spare);

    // The part of a triangle between two planes across an axis, within the box it has already.
    const auto between = [&](const TriBuild& ref, int axis, float lo, float hi) {
        const GpuBvhTri& t = rawTris[ref.srcIdx];
        const Vec3 p0{t.v0[0], t.v0[1], t.v0[2]};
        Vec3 poly[8]{p0, p0 + Vec3{t.e1[0], t.e1[1], t.e1[2]}, p0 + Vec3{t.e2[0], t.e2[1], t.e2[2]}};
        int n = 3;
        for (const float side : {1.0f, -1.0f}) {
            const float plane = side > 0 ? lo : hi;
            Vec3 cut[8];
            int m = 0;
            for (int i = 0; i < n; ++i) {
                const Vec3 a = poly[i], b = poly[(i + 1) % n];
                const float da = side * (a[axis] - plane), db = side * (b[axis] - plane);
                if (da >= 0) cut[m++] = a;
                if ((da > 0 && db < 0) || (da < 0 && db > 0)) cut[m++] = a + (b - a) * (da / (da - db));
            }
            n = m;
            std::copy_n(cut, n, poly);
        }
        Aabb box;
        for (int i = 0; i < n; ++i) box.grow(poly[i]);
        // The cut's rounding must leave no gap a ray slips through.
        const float slack = 1e-7f + 1e-6f * std::max(std::fabs(lo), std::fabs(hi));
        const Vec3 more{slack, slack, slack};
        box.mn = vmax(box.mn - more, ref.box.mn);
        box.mx = vmin(box.mx + more, ref.box.mx);
        return box;
    };
    const auto real = [](const Aabb& b) { return b.mn.x <= b.mx.x && b.mn.y <= b.mx.y && b.mn.z <= b.mx.z; };

    float whole = 0.0f;
    std::function<void(uint32_t, std::vector<TriBuild>, int)> subdivide = [&](uint32_t nodeIdx, std::vector<TriBuild> refs, int depth) {
        const uint32_t count = static_cast<uint32_t>(refs.size());
        Aabb bounds, centBounds;
        for (auto& r : refs) {
            r.centroid = (r.box.mn + r.box.mx) * 0.5f;
            bounds.grow(r.box);
            centBounds.grow(r.centroid);
        }
        if (depth == 0) whole = bounds.area();
        auto& node = nodes[nodeIdx];
        node.bmin[0] = bounds.mn.x; node.bmin[1] = bounds.mn.y; node.bmin[2] = bounds.mn.z;
        node.bmax[0] = bounds.mx.x; node.bmax[1] = bounds.mx.y; node.bmax[2] = bounds.mx.z;
        const auto leaf = [&] {
            nodes[nodeIdx].leftOrFirst = static_cast<uint32_t>(order.size());
            nodes[nodeIdx].count = count;
            for (const auto& r : refs) order.push_back(r.srcIdx);
        };
        // GPU traversal stores at most one pending sibling per level.
        // Stop splitting pathological trees instead of silently dropping hits.
        // A card with ray tracing cores makes a tree of its own, and of this one only the focus and the hand ask, a ray at a time: lots will do.
        if (count <= (split ? 1u : 64u) || depth == 32) return leaf();

        Best object, space;
        for (int axis = 0; axis < 3; ++axis) {
            const float from = centBounds.mn[axis], span = centBounds.mx[axis] - from;
            if (span < 1e-7f) continue;
            Bin bins[kBins];
            for (const auto& r : refs) {
                Bin& b = bins[std::clamp(int((r.centroid[axis] - from) * (kBins / span)), 0, kBins - 1)];
                ++b.in;
                ++b.out;
                b.box.grow(r.box);
            }
            sweep(object, bins, axis, from, span, count);
        }
        // Worth a look only where the halves would lie well across one another.
        Aabb both;
        both.mn = vmax(object.left.mn, object.right.mn);
        both.mx = vmin(object.left.mx, object.right.mx);
        if (spare > 0 && (object.axis < 0 || (real(both) && both.area() > 1e-3f * whole))) {
            for (int axis = 0; axis < 3; ++axis) {
                const float from = bounds.mn[axis], span = bounds.mx[axis] - from;
                if (span < 1e-6f) continue;
                Bin bins[kBins];
                const auto bin = [&](float x) { return std::clamp(int((x - from) * (kBins / span)), 0, kBins - 1); };
                for (const auto& r : refs) {
                    int first = bin(r.box.mn[axis]), last = bin(r.box.mx[axis]);
                    if (rawTris[r.srcIdx].clear == 1.0f) first = last = bin(r.centroid[axis]);
                    ++bins[first].in;
                    ++bins[last].out;
                    if (first == last) bins[first].box.grow(r.box);
                    else for (int i = first; i <= last; ++i) {
                        const Aabb part = between(r, axis, from + span * (float(i) / kBins), from + span * (float(i + 1) / kBins));
                        if (real(part)) bins[i].box.grow(part);
                    }
                }
                sweep(space, bins, axis, from, span, count);
            }
        }
        const bool cuts = space.axis >= 0 && space.cost < object.cost && space.more <= spare;
        const Best& best = cuts ? space : object;
        if (best.axis < 0 || (count <= 4 && kStep * bounds.area() + best.cost >= count * bounds.area())) {
            if (count <= 8 || best.axis < 0) return leaf();
        }

        std::vector<TriBuild> left, right;
        if (cuts) {
            for (const auto& r : refs) {
                const float lo = r.box.mn[best.axis], hi = r.box.mx[best.axis];
                if (rawTris[r.srcIdx].clear == 1.0f || hi <= best.at || lo >= best.at) {
                    (hi <= best.at || (lo < best.at && r.centroid[best.axis] < best.at) ? left : right).push_back(r);
                    continue;
                }
                TriBuild a = r, b = r;
                a.box = between(r, best.axis, lo, best.at);
                b.box = between(r, best.axis, best.at, hi);
                const bool isA = real(a.box), isB = real(b.box);
                if (isA) left.push_back(a);
                if (isB) right.push_back(b);
                if (!isA && !isB) left.push_back(r);
            }
        } else {
            for (const auto& r : refs) (r.centroid[best.axis] < best.at ? left : right).push_back(r);
        }
        if (left.empty() || right.empty() || left.size() + right.size() > count + spare) {
            left.assign(refs.begin(), refs.begin() + count / 2);
            right.assign(refs.begin() + count / 2, refs.end());
        }
        spare -= left.size() + right.size() - count;
        std::vector<TriBuild>().swap(refs);

        uint32_t leftChild = static_cast<uint32_t>(nodes.size());
        nodes.emplace_back();
        nodes.emplace_back();
        nodes[nodeIdx].leftOrFirst = leftChild;
        nodes[nodeIdx].count = 0;

        subdivide(leftChild, std::move(left), depth + 1);
        subdivide(leftChild + 1, std::move(right), depth + 1);
    };

    subdivide(0, std::move(buildInfo), 0);

    triangles.resize(order.size());
    for (size_t i = 0; i < order.size(); ++i) triangles[i] = rawTris[order[i]];
}

RayHit SceneBvh::intersect(const Vec3& origin, const Vec3& dir, float tMin, float tMax, uint32_t hidden) const {
    RayHit best;
    best.t = tMax;
    if (nodes.empty() || triangles.empty()) return best;

    Vec3 invDir{
        std::abs(dir.x) > 1e-12f ? 1.0f / dir.x : 1e12f,
        std::abs(dir.y) > 1e-12f ? 1.0f / dir.y : 1e12f,
        std::abs(dir.z) > 1e-12f ? 1.0f / dir.z : 1e12f,
    };

    uint32_t stack[64];
    int sp = 0;
    float rootT = 0.0f;
    if (!intersectAabb(origin, invDir, nodes[0].bmin, nodes[0].bmax, tMin, best.t, rootT)) {
        return best;
    }
    stack[sp++] = 0;

    while (sp > 0) {
        const auto& n = nodes[stack[--sp]];
        if (n.count > 0) {
            for (uint32_t i = 0; i < n.count; ++i) {
                const auto& tri = triangles[n.leftOrFirst + i];
                if ((hidden >> tri.role) & 1u) continue;
                Vec3 e1{tri.e1[0], tri.e1[1], tri.e1[2]};
                Vec3 e2{tri.e2[0], tri.e2[1], tri.e2[2]};
                Vec3 h = cross(dir, e2);
                float a = dot(e1, h);
                if (std::abs(a) < 1e-12f) continue;
                float f = 1.0f / a;
                Vec3 s = origin - Vec3{tri.v0[0], tri.v0[1], tri.v0[2]};
                float u = f * dot(s, h);
                if (u < 0.0f || u > 1.0f) continue;
                Vec3 q = cross(s, e1);
                float v = f * dot(dir, q);
                if (v < 0.0f || u + v > 1.0f) continue;
                float t = f * dot(e2, q);
                if (t > tMin && t < best.t) {
                    best.hit = true;
                    best.t = t;
                    best.triIdx = n.leftOrFirst + i;
                    best.u = u;
                    best.v = v;
                }
            }
        } else {
            uint32_t c0 = n.leftOrFirst;
            uint32_t c1 = c0 + 1;
            float t0 = 1e30f, t1 = 1e30f;
            bool h0 = intersectAabb(origin, invDir, nodes[c0].bmin, nodes[c0].bmax, tMin, best.t, t0);
            bool h1 = intersectAabb(origin, invDir, nodes[c1].bmin, nodes[c1].bmax, tMin, best.t, t1);
            if (h0 && h1) {
                if (t0 < t1) {
                    if (sp < 63) stack[sp++] = c1;
                    if (sp < 63) stack[sp++] = c0;
                } else {
                    if (sp < 63) stack[sp++] = c0;
                    if (sp < 63) stack[sp++] = c1;
                }
            } else if (h0 && sp < 64) {
                stack[sp++] = c0;
            } else if (h1 && sp < 64) {
                stack[sp++] = c1;
            }
        }
    }
    return best;
}

} // namespace sexcrandr::wgpu_app
