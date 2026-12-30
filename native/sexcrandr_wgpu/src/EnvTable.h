#pragma once
// Where the light of a room comes from: numbers to pick a direction of a lat-long picture as often as it is bright, as lamps are picked, instead of
// waiting for a ray to find a small sun or a window by chance. pathtrace.wgsl reads them (`envTable`): the width and the height in cells, the share of
// the light above each row, and in each row the share left of each cell. (Pharr, Jakob, Humphreys: Physically Based Rendering, 4th ed., 12.5.)
#include <algorithm>
#include <cmath>
#include <vector>

namespace sexcrandr::wgpu_app {

inline std::vector<float> envTable(const std::vector<float>& rgba, uint32_t w, uint32_t h) {
    if (w < 2 || h < 2 || rgba.size() < size_t(w) * h * 4) return {0, 0, 0, 0};
    const uint32_t step = (w + 1023) / 1024, W = w / step, H = std::max(1u, h / step);
    std::vector<double> cell(size_t(W) * H);
    double all = 0;
    for (uint32_t y = 0; y < H; ++y) {
        const double ring = std::sin(3.14159265358979 * (y + 0.5) / H); // a row near a pole is a small ring of the sky
        for (uint32_t x = 0; x < W; ++x) {
            // One pixel past each side: the picture is read between its pixels, so a bright one reaches into the next cell.
            const int x0 = int(uint64_t(x) * w / W) - 1, x1 = int(uint64_t(x + 1) * w / W);
            const int y0 = std::max(0, int(uint64_t(y) * h / H) - 1), y1 = std::min(int(h) - 1, int(uint64_t(y + 1) * h / H));
            double sum = 0;
            for (int j = y0; j <= y1; ++j)
                for (int i = x0; i <= x1; ++i) {
                    const float* p = &rgba[(size_t(j) * w + size_t((i + int(w)) % int(w))) * 4];
                    const double lum = 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2];
                    if (std::isfinite(lum) && lum > 0) sum += lum;
                }
            all += cell[size_t(y) * W + x] = sum / (double(x1 - x0 + 1) * (y1 - y0 + 1)) * ring;
        }
    }
    if (!(all > 0)) return {0, 0, 0, 0};
    std::vector<float> out;
    out.reserve(2 + H + 1 + size_t(H) * (W + 1));
    out.push_back(float(W));
    out.push_back(float(H));
    std::vector<double> row(H);
    for (uint32_t y = 0; y < H; ++y)
        for (uint32_t x = 0; x < W; ++x) row[y] += cell[size_t(y) * W + x];
    double sum = 0;
    out.push_back(0);
    for (uint32_t y = 0; y < H; ++y) out.push_back(y + 1 == H ? 1.0f : float((sum += row[y]) / all));
    for (uint32_t y = 0; y < H; ++y) {
        out.push_back(0);
        sum = 0;
        for (uint32_t x = 0; x < W; ++x) {
            sum += cell[size_t(y) * W + x];
            out.push_back(x + 1 == W ? 1.0f : row[y] > 0 ? float(sum / row[y]) : float(x + 1) / W);
        }
    }
    return out;
}

} // namespace sexcrandr::wgpu_app
