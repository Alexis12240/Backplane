// The tree of Bvh.cpp with eight children to a node, and its triangles eight together: a ray is held against all eight at once (AVX2).
// Wald, Benthin and Boulos: Getting Rid of Packets, IEEE Symposium on Interactive Ray Tracing 2008. Moeller and Trumbore, 1997.
#pragma once
#include <immintrin.h>
#include <cfloat>
#include <cstdint>
#include <vector>

namespace wide {
struct alignas(32) Node { float lo[3][8], hi[3][8]; int32_t child[8]; }; // a child under 0 is a leaf: ~(first packet * 16 + packets - 1)
struct alignas(32) Packet { float v0[3][8], e1[3][8], e2[3][8]; uint32_t first, count; };

struct Tree {
    std::vector<Node> nodes;
    std::vector<Packet> packets;
    const void* of = nullptr;

    template <class N, class T> void build(const N* from, size_t count, const T* triangles) {
        nodes.clear();
        packets.clear();
        if (!count) return;
        struct Part { float lo[3], hi[3]; int32_t node; uint32_t first, count; }; // node under 0: a range of triangles
        const auto part = [&](uint32_t i) {
            const N& n = from[i];
            return Part{{n.bmin[0], n.bmin[1], n.bmin[2]}, {n.bmax[0], n.bmax[1], n.bmax[2]}, n.count ? -1 : int32_t(i), n.leftOrFirst, n.count};
        };
        const auto area = [](const Part& p) {
            const float x = p.hi[0] - p.lo[0], y = p.hi[1] - p.lo[1], z = p.hi[2] - p.lo[2];
            return x * y + y * z + z * x;
        };
        struct Job { Part of; uint32_t to; };
        std::vector<Job> jobs{{part(0), 0}};
        nodes.emplace_back();
        while (!jobs.empty()) {
            const Job job = jobs.back();
            jobs.pop_back();
            Part kids[8];
            int n = 0;
            constexpr uint32_t kMost = 128;
            if (job.of.node < 0) {
                const uint32_t each = (job.of.count + 7) / 8 > 1 && job.of.count > kMost ? (job.of.count + 7) / 8 : job.of.count;
                for (uint32_t at = 0; at < job.of.count; at += each) {
                    kids[n] = job.of;
                    kids[n].first = job.of.first + at;
                    kids[n++].count = std::min(each, job.of.count - at);
                }
            } else {
                kids[n++] = job.of;
                while (n < 8) { // open the largest that is no leaf
                    int open = -1;
                    for (int i = 0; i < n; ++i) if (kids[i].node >= 0 && (open < 0 || area(kids[i]) > area(kids[open]))) open = i;
                    if (open < 0) break;
                    const uint32_t left = from[kids[open].node].leftOrFirst;
                    kids[open] = part(left);
                    kids[n++] = part(left + 1);
                }
            }
            Node made;
            for (int i = 0; i < 8; ++i) {
                for (int a = 0; a < 3; ++a) { made.lo[a][i] = i < n ? kids[i].lo[a] : FLT_MAX; made.hi[a][i] = i < n ? kids[i].hi[a] : -FLT_MAX; }
                made.child[i] = 0;
                if (i >= n) continue;
                if (kids[i].node >= 0 || kids[i].count > kMost) {
                    made.child[i] = int32_t(nodes.size());
                    jobs.push_back({kids[i], uint32_t(nodes.size())});
                    nodes.emplace_back();
                    continue;
                }
                const uint32_t many = (kids[i].count + 7) / 8;
                made.child[i] = ~int32_t(packets.size() * 16 + many - 1);
                for (uint32_t k = 0; k < many; ++k) {
                    Packet p{};
                    p.first = kids[i].first + k * 8;
                    p.count = std::min(8u, kids[i].count - k * 8);
                    for (uint32_t j = 0; j < p.count; ++j) for (int a = 0; a < 3; ++a) {
                        p.v0[a][j] = triangles[p.first + j].v0[a];
                        p.e1[a][j] = triangles[p.first + j].e1[a];
                        p.e2[a][j] = triangles[p.first + j].e2[a];
                    }
                    packets.push_back(p); // what is over has no sides, so nothing meets it
                }
            }
            nodes[job.to] = made;
        }
    }

    // Calls `hit(triangle, t, u, v)` for what the ray meets between tNear and `far`, a number `hit` may make smaller; it answers whether that was enough.
    template <class Hit> __attribute__((always_inline)) void meet(const float* o, const float* d, const float* inverse, float tNear, const float& far, Hit&& hit) const {
        const __m256 ox = _mm256_set1_ps(o[0]), oy = _mm256_set1_ps(o[1]), oz = _mm256_set1_ps(o[2]);
        const __m256 dx = _mm256_set1_ps(d[0]), dy = _mm256_set1_ps(d[1]), dz = _mm256_set1_ps(d[2]);
        const __m256 ix = _mm256_set1_ps(inverse[0]), iy = _mm256_set1_ps(inverse[1]), iz = _mm256_set1_ps(inverse[2]);
        const __m256 px = _mm256_mul_ps(ox, ix), py = _mm256_mul_ps(oy, iy), pz = _mm256_mul_ps(oz, iz), least = _mm256_set1_ps(tNear);
        const bool bx = inverse[0] < 0, by = inverse[1] < 0, bz = inverse[2] < 0;
        struct Later { int32_t child; float t; } stack[256];
        int sp = 0;
        int32_t current = 0;
        for (;;) {
            if (current >= 0) {
                const Node& n = nodes[size_t(current)];
                const __m256 x0 = _mm256_fmsub_ps(_mm256_load_ps(bx ? n.hi[0] : n.lo[0]), ix, px), x1 = _mm256_fmsub_ps(_mm256_load_ps(bx ? n.lo[0] : n.hi[0]), ix, px);
                const __m256 y0 = _mm256_fmsub_ps(_mm256_load_ps(by ? n.hi[1] : n.lo[1]), iy, py), y1 = _mm256_fmsub_ps(_mm256_load_ps(by ? n.lo[1] : n.hi[1]), iy, py);
                const __m256 z0 = _mm256_fmsub_ps(_mm256_load_ps(bz ? n.hi[2] : n.lo[2]), iz, pz), z1 = _mm256_fmsub_ps(_mm256_load_ps(bz ? n.lo[2] : n.hi[2]), iz, pz);
                const __m256 in = _mm256_max_ps(_mm256_max_ps(x0, y0), _mm256_max_ps(z0, least));
                const __m256 out = _mm256_min_ps(_mm256_min_ps(x1, y1), _mm256_min_ps(z1, _mm256_set1_ps(far)));
                // A hair of room, for a flat body's box has none.
                unsigned mask = unsigned(_mm256_movemask_ps(_mm256_cmp_ps(in, _mm256_mul_ps(out, _mm256_set1_ps(1.0000004f)), _CMP_LE_OQ)));
                if (mask) {
                    alignas(32) float t[8];
                    _mm256_store_ps(t, in);
                    int k = __builtin_ctz(mask);
                    mask &= mask - 1;
                    current = n.child[k];
                    float near = t[k];
                    const int base = sp;
                    for (; mask; mask &= mask - 1) { // the nearest next, the others with the farthest lowest
                        k = __builtin_ctz(mask);
                        Later l{n.child[k], t[k]};
                        if (l.t < near) { std::swap(l.t, near); std::swap(l.child, current); }
                        int at = sp++;
                        for (; at > base && stack[at - 1].t < l.t; --at) stack[at] = stack[at - 1];
                        stack[at] = l;
                    }
                    continue;
                }
            } else {
                const uint32_t which = uint32_t(~current);
                for (uint32_t k = which >> 4, end = k + (which & 15u); k <= end; ++k) {
                    const Packet& p = packets[k];
                    const auto L = [](const float* f) __attribute__((always_inline)) { return _mm256_load_ps(f); };
                    const __m256 e1x = L(p.e1[0]), e1y = L(p.e1[1]), e1z = L(p.e1[2]), e2x = L(p.e2[0]), e2y = L(p.e2[1]), e2z = L(p.e2[2]);
                    const __m256 hx = _mm256_fmsub_ps(dy, e2z, _mm256_mul_ps(dz, e2y)), hy = _mm256_fmsub_ps(dz, e2x, _mm256_mul_ps(dx, e2z)), hz = _mm256_fmsub_ps(dx, e2y, _mm256_mul_ps(dy, e2x));
                    const __m256 a = _mm256_fmadd_ps(e1x, hx, _mm256_fmadd_ps(e1y, hy, _mm256_mul_ps(e1z, hz)));
                    const __m256 f = _mm256_div_ps(_mm256_set1_ps(1.0f), a);
                    const __m256 sx = _mm256_sub_ps(ox, L(p.v0[0])), sy = _mm256_sub_ps(oy, L(p.v0[1])), sz = _mm256_sub_ps(oz, L(p.v0[2]));
                    const __m256 u = _mm256_mul_ps(f, _mm256_fmadd_ps(sx, hx, _mm256_fmadd_ps(sy, hy, _mm256_mul_ps(sz, hz))));
                    const __m256 qx = _mm256_fmsub_ps(sy, e1z, _mm256_mul_ps(sz, e1y)), qy = _mm256_fmsub_ps(sz, e1x, _mm256_mul_ps(sx, e1z)), qz = _mm256_fmsub_ps(sx, e1y, _mm256_mul_ps(sy, e1x));
                    const __m256 v = _mm256_mul_ps(f, _mm256_fmadd_ps(dx, qx, _mm256_fmadd_ps(dy, qy, _mm256_mul_ps(dz, qz))));
                    const __m256 t = _mm256_mul_ps(f, _mm256_fmadd_ps(e2x, qx, _mm256_fmadd_ps(e2y, qy, _mm256_mul_ps(e2z, qz))));
                    const __m256 zero = _mm256_setzero_ps(), one = _mm256_set1_ps(1.0f), sign = _mm256_set1_ps(-0.0f);
                    __m256 ok = _mm256_cmp_ps(_mm256_andnot_ps(sign, a), _mm256_set1_ps(1e-11f), _CMP_GE_OQ);
                    ok = _mm256_and_ps(ok, _mm256_and_ps(_mm256_cmp_ps(u, zero, _CMP_GE_OQ), _mm256_cmp_ps(v, zero, _CMP_GE_OQ)));
                    ok = _mm256_and_ps(ok, _mm256_cmp_ps(_mm256_add_ps(u, v), one, _CMP_LE_OQ));
                    ok = _mm256_and_ps(ok, _mm256_and_ps(_mm256_cmp_ps(t, least, _CMP_GT_OQ), _mm256_cmp_ps(t, _mm256_set1_ps(far), _CMP_LT_OQ)));
                    unsigned mask = unsigned(_mm256_movemask_ps(ok));
                    if (!mask) continue;
                    alignas(32) float ts[8], us[8], vs[8];
                    _mm256_store_ps(ts, t); _mm256_store_ps(us, u); _mm256_store_ps(vs, v);
                    for (; mask; mask &= mask - 1) {
                        const int i = __builtin_ctz(mask);
                        if (ts[i] < far && hit(p.first + uint32_t(i), ts[i], us[i], vs[i])) return;
                    }
                }
            }
            do {
                if (!sp) return;
                --sp;
            } while (stack[sp].t > far);
            current = stack[sp].child;
        }
    }
};
extern const Tree* tree;
}
