#pragma once
// What a photographed room gives a matt surface, by where the surface looks: nine colours stand for all of it, within 3 % on average
// (Ramamoorthi, Hanrahan: An Efficient Representation for Irradiance Environment Maps, SIGGRAPH 2001).
// deferred_lighting.wgsl reads them (`hdriDiffuse`), for the picture of a moving board.
#include <algorithm>
#include <array>
#include <cmath>
#include <cstdint>
#include <vector>

namespace sexcrandr::wgpu_app {

using RoomLight = std::array<std::array<float, 4>, 9>;

inline RoomLight roomLight(const std::vector<float>& rgba, uint32_t w, uint32_t h) {
    RoomLight out{};
    if (!w || !h || rgba.size() < size_t(w) * h * 4) return out;
    constexpr double pi = 3.14159265358979;
    double sum[9][3] = {};
    for (uint32_t y = 0; y < h; ++y) {
        const double down = pi * (y + 0.5) / h, ring = std::sin(down), up = std::cos(down);
        for (uint32_t x = 0; x < w; ++x) {
            const double turn = 2 * pi * ((x + 0.5) / w - 0.5), dx = std::cos(turn) * ring, dz = std::sin(turn) * ring;
            const double at[9] = {1, up, dz, dx, dx * up, up * dz, 3 * dz * dz - 1, dx * dz, dx * dx - up * up};
            const float* p = &rgba[(size_t(y) * w + x) * 4];
            for (int c = 0; c < 3; ++c) {
                const double light = std::isfinite(p[c]) ? std::max(0.0f, p[c]) * ring : 0.0;
                for (int i = 0; i < 9; ++i) sum[i][c] += light * at[i];
            }
        }
    }
    // The size of a pixel, the harmonics' own factors squared, and the cosine's over pi: 1, 2/3 and 1/4 by band.
    const double pixel = 2 * pi / w * pi / h, own = pixel / (4 * pi);
    const double by[9] = {own, 2 * own, 2 * own, 2 * own, 3.75 * own, 3.75 * own, 0.3125 * own, 3.75 * own, 0.9375 * own};
    for (int i = 0; i < 9; ++i)
        for (int c = 0; c < 3; ++c) out[i][c] = float(sum[i][c] * by[i]);
    return out;
}

} // namespace sexcrandr::wgpu_app
