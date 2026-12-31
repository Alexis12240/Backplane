#include "Pictures.h"

#include <algorithm>
#include <atomic>
#include <cmath>
#include <condition_variable>
#include <cstdint>
#include <cstdio>
#include <mutex>
#include <string>
#include <thread>
#include <vector>

#include <nlohmann/json.hpp>

#ifdef _WIN32
#include <fcntl.h>
#include <io.h>
#endif

namespace {

using Floats = std::vector<float>;
using Bytes = std::vector<uint8_t>;

float clamp01(float v) { return std::min(std::max(v, 0.0f), 1.0f); }
uint8_t level(float v) { return static_cast<uint8_t>(clamp01(v) * 255.0f + 0.5f); }

bool take(void* to, size_t bytes) { return std::fread(to, 1, bytes, stdin) == bytes; }

struct Via { double x, y, radius; };
struct Tile { int rows = 0, period = 1; Floats data; };  // slope across, slope down, roughness: `rows` rows as wide as the board each
struct Face { Bytes copper, opening, ink; std::vector<Via> vias; Floats shade; int shadeW = 0, shadeH = 0; };

struct Board {
    int w = 0, h = 0, halo = 0;
    float mm = 1;
    float roughFr4, roughCu, coatFr4, coatCu, roughMetal, roughInk, coatRough;
    float mirror = 0;   // of the light that comes back from copper under the mask, what the copper mirrors
    float shine = 0;    // the same at a track's shoulder, where the mask is thinnest
    float thinner[3];   // and how much more light comes through there, by colour: the exponent
    float paint[5][3];  // lacquer over laminate, lacquer over copper, bare laminate, metal, ink
    Tile metal, inkTile;
    Face face[2];
    // The glass weave is a sum of what depends on the column and what depends on the row.
    Floats cosX, sinX, cosY, sinY;
    float weave = 0;
    std::vector<uint8_t> toByte;
    float turn[257];
};

/// Rows of a strip and the planes worked on there, kept by each thread from one strip to the next.
struct Strip {
    int w = 0, h = 0, start = 0, first = 0, last = 0;  // `first`..`last`: the rows it is asked for, the others are the halo
    std::vector<Floats> planes;
    Floats line;
    float* plane(size_t i) {
        if (planes.size() <= i) planes.resize(i + 1);
        if (planes[i].size() < size_t(w) * h) planes[i].resize(size_t(w) * h);
        return planes[i].data();
    }
};

void blur(Strip& s, const float* from, float* to, float* between, float sigma) {
    const size_t all = size_t(s.w) * s.h;
    // Most strips have no ink or no opening at all, and a plane of one value stays as it is.
    if (sigma < 0.25f || std::all_of(from, from + all, [v = from[0]](float x) { return x == v; })) {
        std::copy(from, from + all, to);
        return;
    }
    const int radius = std::max(1, static_cast<int>(std::ceil(3.0 * sigma)));
    std::vector<float> k(radius + 1);
    float sum = 0;
    for (int i = 0; i <= radius; ++i) {
        k[i] = std::exp(-0.5f * (i / sigma) * (i / sigma));
        sum += i ? 2 * k[i] : k[i];
    }
    for (float& v : k) v /= sum;
    const int w = s.w, h = s.h;
    for (int y = 0; y < h; ++y) {
        float* out = between + size_t(y) * w;
        const float* mid = from + size_t(y) * w;
        for (int x = 0; x < w; ++x) out[x] = mid[x] * k[0];
        for (int i = 1; i <= radius; ++i) {
            const float *a = from + size_t(std::max(0, y - i)) * w, *b = from + size_t(std::min(h - 1, y + i)) * w;
            const float f = k[i];
            for (int x = 0; x < w; ++x) out[x] += (a[x] + b[x]) * f;
        }
    }
    s.line.resize(size_t(w) + 2 * radius);
    float* line = s.line.data() + radius;
    for (int y = 0; y < h; ++y) {
        const float* row = between + size_t(y) * w;
        std::fill(line - radius, line, row[0]);
        std::copy(row, row + w, line);
        std::fill(line + w, line + w + radius, row[w - 1]);
        float* out = to + size_t(y) * w;
        for (int x = 0; x < w; ++x) out[x] = line[x] * k[0];
        for (int i = 1; i <= radius; ++i) {
            const float *a = line - i, *b = line + i;
            const float f = k[i];
            for (int x = 0; x < w; ++x) out[x] += (a[x] + b[x]) * f;
        }
    }
}

/// Central differences, one-sided at the borders (numpy.gradient).
void across(const Strip& s, const float* f, float* d, float step) {
    const float half = 1.0f / (2 * step), one = 1.0f / step;
    for (int y = 0; y < s.h; ++y, f += s.w, d += s.w) {
        for (int x = 1; x < s.w - 1; ++x) d[x] = (f[x + 1] - f[x - 1]) * half;
        d[0] = (f[1] - f[0]) * one;
        d[s.w - 1] = (f[s.w - 1] - f[s.w - 2]) * one;
    }
}
void down(const Strip& s, const float* f, float* d, float step) {
    const size_t w = s.w;
    for (int y = 0; y < s.h; ++y) {
        const int a = std::max(0, y - 1), b = std::min(s.h - 1, y + 1);
        const float *fa = f + a * w, *fb = f + b * w, by = 1.0f / ((b - a) * step);
        float* out = d + y * w;
        for (size_t x = 0; x < w; ++x) out[x] = (fb[x] - fa[x]) * by;
    }
}

/// The resin's bowl in each via, and its rolled lip. The copper plot cuts out the drill: `support` gets that hole closed.
bool meniscus(const Strip& s, const std::vector<Via>& vias, float mm, float* depth, float* support) {
    std::fill(depth, depth + size_t(s.w) * s.h, 0.0f);
    bool any = false;
    for (const Via& via : vias) {
        const double y = via.y - s.start, extent = 1.35 * via.radius;
        if (y + extent < 0 || y - extent >= s.h) continue;
        any = true;
        const int x0 = std::max(0, int(via.x - extent)), x1 = std::min(s.w, int(std::ceil(via.x + extent)));
        const int y0 = std::max(0, int(y - extent)), y1 = std::min(s.h, int(std::ceil(y + extent)));
        const double deep = std::min(0.044, 0.3 * via.radius * mm);
        for (int v = y0; v < y1; ++v)
            for (int u = x0; u < x1; ++u) {
                const size_t at = size_t(v) * s.w + u;
                const double r = std::hypot(u + 0.5 - via.x, v + 0.5 - y) / via.radius;
                if (support) support[at] = std::max(support[at], float(std::clamp((1 - r) * via.radius + 0.5, 0.0, 1.0)));
                const double bowl = std::max(0.0, 1 - r * r), lip = (r - 1.02) / 0.14;
                depth[at] += float(deep * (bowl * bowl - 0.12 * std::exp(-lip * lip)));
            }
    }
    return any;
}

enum { COPPER, OPEN, INK, DEPTH, BETWEEN, PLANES };

void cover(const Board& b, const Face& f, Strip& s, int row, int rows) {
    s.start = std::max(0, row - b.halo);
    const int stop = std::min(b.h, row + rows);
    s.w = b.w;
    s.h = std::min(b.h, stop + b.halo) - s.start;
    s.first = row - s.start;
    s.last = stop - s.start;
    float *c = s.plane(COPPER), *o = s.plane(OPEN), *i = s.plane(INK);
    const size_t from = size_t(s.start) * b.w;
    const uint8_t *cu = f.copper.data() + from, *op = f.opening.data() + from, *in = f.ink.data() + from;
    for (size_t n = 0, all = size_t(s.w) * s.h; n < all; ++n) {
        c[n] = cu[n] / 255.0f;
        o[n] = op[n] / 255.0f;
        i[n] = in[n] / 255.0f * (1 - o[n]);
    }
}

void shape(const Board& b, const Face& f, Strip& s, uint8_t* normals, uint8_t* surface) {
    const size_t w = s.w, all = w * s.h;
    float *C = s.plane(COPPER), *O = s.plane(OPEN), *S = s.plane(INK), *depth = s.plane(DEPTH), *tmp = s.plane(BETWEEN);
    enum { SUPPORT = PLANES, SILK, RAISED, HOLES, RELIEF, ROUGH, DX, DY, NX, NY, NZ, BX, BY, BZ, CY, CX, CYY, CYX, CXX };
    s.plane(CXX);  // all of them, so that none moves while it is in use
    float *support = s.plane(SUPPORT), *silk = s.plane(SILK), *copper = s.plane(RAISED), *holes = s.plane(HOLES);
    float *relief = s.plane(RELIEF), *rough = s.plane(ROUGH), *dx = s.plane(DX), *dy = s.plane(DY);
    float *n[3] = {s.plane(NX), s.plane(NY), s.plane(NZ)}, *m[3] = {s.plane(BX), s.plane(BY), s.plane(BZ)};
    std::copy(C, C + all, support);
    meniscus(s, f.vias, b.mm, depth, support);
    const float fine = 0.012f / b.mm;
    blur(s, S, silk, tmp, fine);
    blur(s, support, copper, tmp, 0.023f / b.mm);
    blur(s, O, holes, tmp, fine);
    for (int y = 0; y < s.h; ++y) {
        const size_t at = y * w;
        const float cy = b.cosY[s.start + y], sy = b.sinY[s.start + y];
        const float *c = C + at, *o = O + at, *i = S + at, *d = depth + at, *k = silk + at, *hole = holes + at;
        float *up = copper + at, *re = relief + at, *ro = rough + at;
        for (size_t x = 0; x < w; ++x) {
            const float bare = o[x] * (1 - c[x]), fibers = (b.cosX[x] + cy + b.sinX[x] * sy) * b.weave * bare;
            up[x] *= 0.034f;
            re[x] = 0.0014f * fibers - d[x] * (1 - o[x]) + up[x] - 0.019f * hole[x] + 0.025f * k[x];
            const float r = (1 - c[x]) * (1 - o[x]) * b.roughFr4 + c[x] * (1 - o[x]) * b.roughCu + bare * 0.71f + 0.025f * fibers +
                            c[x] * o[x] * b.roughMetal;
            ro[x] = r * (1 - i[x]) + i[x] * b.roughInk;
        }
    }
    across(s, relief, dx, b.mm);
    down(s, relief, dy, b.mm);
    for (const Tile* tile : {&b.metal, &b.inkTile}) {
        if (!tile->rows) continue;
        const size_t plane = size_t(tile->rows) * w;
        for (int y = 0; y < s.h; ++y) {
            const size_t at = y * w, row = size_t((s.start + y) % tile->period) * tile->rows / tile->period * w;
            const float *a = tile->data.data() + row, *c = a + plane, *e = c + plane;
            const float *cu = C + at, *o = O + at, *i = S + at;
            float *x_ = dx + at, *y_ = dy + at, *r = rough + at;
            const bool ink = tile == &b.inkTile;
            for (size_t x = 0; x < w; ++x) {
                const float mask = ink ? i[x] : cu[x] * o[x];
                x_[x] -= a[x] * mask;
                y_[x] -= c[x] * mask;
                r[x] += e[x] * mask;
            }
        }
    }
    for (size_t i = 0; i < all; ++i) {
        const float length = std::sqrt(1 + dx[i] * dx[i] + dy[i] * dy[i]);
        n[0][i] = -dx[i] / length;
        n[1][i] = -dy[i] / length;
        n[2][i] = 1 / length;
    }
    for (int i = 0; i < 3; ++i) blur(s, n[i], m[i], tmp, 0.85f);
    float *cy = s.plane(CY), *cx = s.plane(CX), *cyy = s.plane(CYY), *cyx = s.plane(CYX), *cxx = s.plane(CXX);
    down(s, copper, cy, b.mm);
    across(s, copper, cx, b.mm);
    down(s, cy, cyy, 1);
    across(s, cy, cyx, 1);
    across(s, cx, cxx, 1);
    Floats coat(w), lacquer(w), base(w);
    for (int y = s.first; y < s.last; ++y) {
        const size_t at = y * w;
        const float *c = C + at, *o = O + at, *ink = S + at, *r = rough + at;
        const float *mx = m[0] + at, *my = m[1] + at, *mz = m[2] + at, *yy = cyy + at, *yx = cyx + at, *xx = cxx + at;
        for (size_t x = 0; x < w; ++x) {
            const float over = (1 - c[x]) * (1 - o[x]), bare = o[x] * (1 - c[x]), clean = 1 - ink[x];
            const float variance = std::min(std::max(0.5f * (1 - (mx[x] * mx[x] + my[x] * my[x] + mz[x] * mz[x])), 0.0f), 0.025f);
            coat[x] = (over * b.coatFr4 + c[x] * (1 - o[x]) * b.coatCu + 0.04f * bare) * clean;
            float gloss = (b.coatRough + 0.020f * over) * clean + 0.20f * ink[x];
            gloss += (0.48f - gloss) * bare;
            const float r2 = r[x] * r[x], g2 = gloss * gloss;
            const float bend = std::abs(yy[x] * xx[x] - yx[x] * yx[x]);
            const float corner = clamp01((bend - 0.004f) / 0.016f) * (1 - o[x]) * clean;
            base[x] = std::sqrt(std::sqrt(r2 * r2 + std::min(variance, 0.0025f))) + 0.04f * corner;
            lacquer[x] = std::sqrt(std::sqrt(g2 * g2 + std::min(variance * 0.04f, 0.00032f))) + 0.09f * corner;
        }
        const size_t to = size_t(s.start + y) * w;
        uint8_t *a = normals + to * 3, *e = surface + to * 4;
        for (size_t x = 0; x < w; ++x, a += 3, e += 4) {
            for (int i = 0; i < 3; ++i) a[i] = level(n[i][at + x] * 0.5f + 0.5f);
            e[0] = level(base[x]);
            e[1] = level((c[x] * o[x] + b.mirror * c[x] * (1 - o[x])) * (1 - ink[x]));
            e[2] = level(coat[x]);
            e[3] = level(lacquer[x]);
        }
    }
}

/// Linear light to sRGB's 8 bits: the level where the value starts from a table, then the exact limits between levels.
void prepareLevels(Board& b) {
    b.turn[0] = 0;
    for (int i = 1; i < 256; ++i) {
        const double v = (i - 0.5) / 255;
        b.turn[i] = float(v <= 0.04045 ? v / 12.92 : std::pow((v + 0.055) / 1.055, 2.4));
    }
    b.turn[256] = 2;
    b.toByte.resize(4097);
    for (int i = 0, at = 0; i <= 4096; ++i) {
        while (b.turn[at + 1] <= i / 4096.0f) ++at;
        b.toByte[i] = uint8_t(at);
    }
}

/// A row of the parts' shade, drawn smaller, at the size of the board's pictures (Pillow's bilinear when it enlarges).
struct Reach { int first; float one, two; };
Reach reach(int at, int in, int out) {
    const double centre = (at + 0.5) * in / out;
    const int first = std::max(0, int(centre - 0.5)), last = std::min(in - 1, first + 1);
    const double a = std::max(0.0, 1 - std::abs(first + 0.5 - centre)), c = last > first ? std::max(0.0, 1 - std::abs(last + 0.5 - centre)) : 0;
    return {first, float(a / (a + c)), float(c / (a + c))};
}

void colour(const Board& b, const Face& f, Strip& s, const std::vector<Reach>& columns, uint8_t* base, uint8_t* layers) {
    enum { SHADOW = PLANES, WIDE };
    const size_t w = s.w;
    s.plane(WIDE);
    float *C = s.plane(COPPER), *O = s.plane(OPEN), *S = s.plane(INK), *depth = s.plane(DEPTH);
    float *silk = s.plane(SHADOW), *wide = s.plane(WIDE);
    meniscus(s, f.vias, b.mm, depth, nullptr);
    blur(s, S, silk, s.plane(BETWEEN), 0.012f / b.mm);
    if (b.shine > 0) blur(s, C, wide, s.plane(BETWEEN), 0.035f / b.mm);
    Floats shade(w), out(w * 3);
    for (int y = s.first; y < s.last; ++y) {
        const size_t at = y * w;
        if (f.shadeW) {
            const Reach r = reach(s.start + y, f.shadeH, b.h);
            const float *one = f.shade.data() + size_t(r.first) * f.shadeW, *two = r.two > 0 ? one + f.shadeW : one;
            for (size_t x = 0; x < w; ++x) {
                const Reach c = columns[x];
                const int next = c.two > 0 ? c.first + 1 : c.first;
                shade[x] = (one[c.first] * c.one + one[next] * c.two) * r.one + (two[c.first] * c.one + two[next] * c.two) * r.two;
            }
        }
        const float *c = C + at, *o = O + at, *ink = S + at, *d = depth + at, *k = silk + at, *spread = wide + at;
        const float cy = b.cosY[s.start + y], sy = b.sinY[s.start + y];
        for (size_t x = 0; x < w; ++x) {
            const float over = (1 - c[x]) * (1 - o[x]), covered = c[x] * (1 - o[x]), bare = o[x] * (1 - c[x]), metal = c[x] * o[x];
            const float fibers = bare + 0.27f * ((b.cosX[x] + cy + b.sinX[x] * sy) * b.weave * bare);
            const float dark = (1 - 0.30f * shade[x] - 0.45f * std::max(0.0f, k[x] - ink[x])) * (1 - 9 * std::max(d[x] * (1 - o[x]), 0.0f));
            // A track's shoulder, 0.07 mm wide: less mask to go through (Beer and Lambert).
            const float shoulder = b.shine > 0 && covered > 0 ? clamp01(2 - 2 * spread[x]) : 0;
            for (int i = 0; i < 3; ++i) {
                float v = over * b.paint[0][i] + covered * b.paint[1][i] + fibers * b.paint[2][i] + metal * b.paint[3][i];
                if (shoulder > 0) v += b.shine * covered * b.paint[1][i] * (std::exp(b.thinner[i] * shoulder) - 1);
                out[x * 3 + i] = clamp01((v * (1 - ink[x]) + ink[x] * b.paint[4][i]) * dark);
            }
        }
        const size_t to = size_t(s.start + y) * w;
        uint8_t *a = base + to * 3, *e = layers + to * 4;
        for (size_t i = 0; i < w * 3; ++i) {
            int v = b.toByte[int(out[i] * 4096)];
            while (out[i] >= b.turn[v + 1]) ++v;
            a[i] = uint8_t(v);
        }
        for (size_t x = 0; x < w; ++x, e += 4) {
            e[0] = level(c[x]);
            e[1] = level(o[x]);
            e[2] = level(ink[x]);
            e[3] = level(1 - shade[x]);
        }
    }
}

/// Each row as PNG keeps it when it is told apart from the one above: only the compression is left to do.
bool send(const Bytes& picture, int w, int h, int channels) {
    const size_t row = size_t(w) * channels;
    const int many = std::max(1, int((1 << 20) / (row + 1)));
    Bytes out((row + 1) * many);
    for (int y = 0; y < h; y += many) {
        const int now = std::min(many, h - y);
        for (int i = 0; i < now; ++i) {
            uint8_t* to = out.data() + (row + 1) * i;
            const uint8_t* from = picture.data() + row * (y + i);
            *to++ = 2;
            if (y + i == 0) std::copy(from, from + row, to);
            else for (size_t x = 0; x < row; ++x) to[x] = uint8_t(from[x] - from[ptrdiff_t(x) - ptrdiff_t(row)]);
        }
        if (std::fwrite(out.data(), 1, (row + 1) * now, stdout) != (row + 1) * now) return false;
    }
    return std::fflush(stdout) == 0;
}

/// Both faces' strips over every core; each face's two pictures go out as soon as it is done.
template <class Work>
bool faces(const Board& b, int rows, int first, int second, Work work) {
    Bytes made[2][2];
    const int strips = (b.h + rows - 1) / rows;
    std::atomic<int> next{0};
    std::atomic<bool> stop{false};
    int done[2] = {0, 0};
    std::mutex m;
    std::condition_variable changed;
    for (auto& face : made) {
        face[0].resize(size_t(b.w) * b.h * first);
        face[1].resize(size_t(b.w) * b.h * second);
    }
    std::vector<std::thread> threads;
    for (unsigned i = 0; i < std::clamp(std::thread::hardware_concurrency(), 1u, 16u); ++i)
        threads.emplace_back([&] {
            Strip s;
            for (int job; !stop && (job = next++) < strips * 2;) {
                const int face = job / strips;
                cover(b, b.face[face], s, job % strips * rows, rows);
                work(face, s, made[face][0].data(), made[face][1].data());
                std::lock_guard<std::mutex> lock(m);
                if (++done[face] == strips) changed.notify_all();
            }
        });
    bool ok = true;
    for (int face = 0; face < 2 && ok; ++face) {
        std::unique_lock<std::mutex> lock(m);
        changed.wait(lock, [&] { return done[face] == strips; });
        lock.unlock();
        ok = send(made[face][0], b.w, b.h, first) && send(made[face][1], b.w, b.h, second);
    }
    stop = !ok;
    for (auto& t : threads) t.join();
    return ok;
}

bool readTile(const nlohmann::json& said, int w, Tile& tile) {
    if (said.is_null()) return true;
    tile.rows = said.at(0);
    tile.period = said.at(1);
    if (tile.rows < 1 || tile.rows > 4096 || tile.period < 1) return false;
    tile.data.resize(size_t(tile.rows) * w * 3);
    return take(tile.data.data(), tile.data.size() * sizeof(float));
}

int draw() {
    std::fputs("pictures 2\n", stdout);
    std::fflush(stdout);
    std::string line;
    for (int c; (c = std::getchar()) != '\n';) {
        if (c == EOF || line.size() > (64u << 20)) return 0;
        line.push_back(char(c));
    }
    const auto said = nlohmann::json::parse(line);
    Board b;
    b.w = said.at("size").at(0);
    b.h = said.at("size").at(1);
    b.mm = said.at("mm_per_px");
    b.halo = said.at("halo");
    const int rows = said.at("rows");
    if (b.w < 2 || b.h < 2 || b.w > 32768 || b.h > 32768 || !(b.mm > 0) || b.halo < 0 || rows < 1) return 2;
    const auto& r = said.at("rough");
    b.roughFr4 = r.at(0), b.roughCu = r.at(1), b.coatFr4 = r.at(2), b.coatCu = r.at(3);
    b.roughMetal = r.at(4), b.roughInk = r.at(5), b.coatRough = r.at(6), b.mirror = r.at(7);
    for (int i = 0; i < 5; ++i)
        for (int j = 0; j < 3; ++j) b.paint[i][j] = said.at("paint").at(i).at(j);
    b.shine = said.at("shoulder").at(0);
    for (int i = 0; i < 3; ++i) b.thinner[i] = said.at("shoulder").at(i + 1);
    const size_t all = size_t(b.w) * b.h;
    for (int i = 0; i < 2; ++i) {
        for (const auto& v : said.at("vias").at(i)) b.face[i].vias.push_back({v.at(0), v.at(1), v.at(2)});
        for (Bytes* layer : {&b.face[i].copper, &b.face[i].opening, &b.face[i].ink}) {
            layer->resize(all);
            if (!take(layer->data(), all)) return 2;
        }
    }
    if (!readTile(said.at("metal"), b.w, b.metal) || !readTile(said.at("ink"), b.w, b.inkTile)) return 2;
    // Glass bundles crossed every 0.31 and 0.29 mm.
    const double turn = 6.283185307179586;
    for (int x = 0; x < b.w; ++x) {
        const float at = float(x) * float(turn * b.mm / 0.31);
        b.cosX.push_back(0.55f * std::cos(at));
        b.sinX.push_back(0.32f * std::sin(0.5f * at));
    }
    for (int y = 0; y < b.h; ++y) {
        const float at = float(y) * float(turn * b.mm / 0.29);
        b.cosY.push_back(0.45f * std::cos(at));
        b.sinY.push_back(std::sin(0.5f * at));
    }
    b.weave = clamp01(2 - b.mm / 0.05f);
    if (!faces(b, rows, 3, 4, [&](int face, Strip& s, uint8_t* n, uint8_t* f) { shape(b, b.face[face], s, n, f); })) return 1;

    // The parts' shade comes later, when KiCad has given them. The end of the input: the pictures are not wanted any more.
    std::vector<Reach> columns[2];
    for (int i = 0; i < 2; ++i) {
        uint32_t size[2];
        if (!take(size, sizeof size)) return 0;
        if (size[0] > uint32_t(b.w) || size[1] > uint32_t(b.h) || !size[0] != !size[1]) return 2;
        Face& f = b.face[i];
        f.shadeW = int(size[0]);
        f.shadeH = int(size[1]);
        f.shade.resize(size_t(f.shadeW) * f.shadeH);
        if (!take(f.shade.data(), f.shade.size() * sizeof(float))) return 2;
        for (int x = 0; f.shadeW && x < b.w; ++x) columns[i].push_back(reach(x, f.shadeW, b.w));
    }
    prepareLevels(b);
    return faces(b, rows, 3, 4, [&](int face, Strip& s, uint8_t* c, uint8_t* l) {
        colour(b, b.face[face], s, columns[face], c, l);
    }) ? 0 : 1;
}

}  // namespace

int drawBoardPictures() {
#ifdef _WIN32
    _setmode(_fileno(stdin), _O_BINARY);
    _setmode(_fileno(stdout), _O_BINARY);
#endif
    try {
        return draw();
    } catch (const std::exception& e) {
        std::fprintf(stderr, "Board pictures: %s\n", e.what());
        return 2;
    }
}
