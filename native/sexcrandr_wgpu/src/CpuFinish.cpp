// Built for AVX2, FMA and F16C (CMakeLists.txt), so nothing here may run before the renderer has asked the processor.
// The numbers are the shaders', and stay so: a change there is made here too.
#include "CpuFinish.h"

#include <algorithm>
#include <array>
#include <atomic>
#include <cmath>
#include <cstring>
#include <immintrin.h>
#include <thread>

namespace sexcrandr::wgpu_app {
namespace {
// `rows` in bands, each to whichever thread is free.
template <class F> void bands(uint32_t rows, F&& row) {
    constexpr uint32_t kBand = 8;
    std::atomic<uint32_t> next{0};
    const auto work = [&] {
        for (uint32_t y; (y = next.fetch_add(kBand, std::memory_order_relaxed)) < rows;)
            for (uint32_t i = y; i < std::min(rows, y + kBand); ++i) row(i);
    };
    std::vector<std::thread> hands;
    for (unsigned i = 1; i < std::max(1u, std::thread::hardware_concurrency()); ++i) hands.emplace_back(work);
    work();
    for (auto& h : hands) h.join();
}
inline __m128 halves(const uint16_t* p) { return _mm_cvtph_ps(_mm_loadl_epi64(reinterpret_cast<const __m128i*>(p))); }
inline void keep(uint16_t* to, __m128 v) { _mm_storel_epi64(reinterpret_cast<__m128i*>(to), _mm_cvtps_ph(v, _MM_FROUND_TO_NEAREST_INT)); }
inline float most3(__m128 v) {
    const __m128 a = _mm_max_ss(v, _mm_shuffle_ps(v, v, 0x55));
    return _mm_cvtss_f32(_mm_max_ss(a, _mm_shuffle_ps(v, v, 0xaa)));
}
// The fourth number goes along.
inline __m128 lane(__m128 v, __m128 fourth) { return _mm_blend_ps(v, fourth, 8); }
inline __m128 dim(__m128 c) { return lane(_mm_div_ps(c, _mm_set1_ps(1.0f + most3(c))), c); }
inline __m128 undim(__m128 c) { return lane(_mm_div_ps(c, _mm_set1_ps(std::max(1.0f - most3(c), 1e-3f))), c); }
inline __m128 split(__m128 c) {
    const __m128 r = _mm_shuffle_ps(c, c, 0x00), g = _mm_shuffle_ps(c, c, 0x55), b = _mm_shuffle_ps(c, c, 0xaa);
    const __m128 s = _mm_fmadd_ps(r, _mm_setr_ps(0.25f, 0.5f, -0.25f, 0), _mm_fmadd_ps(g, _mm_setr_ps(0.5f, 0, 0.5f, 0), _mm_mul_ps(b, _mm_setr_ps(0.25f, -0.5f, -0.25f, 0))));
    return lane(s, c);
}
inline __m128 joined(__m128 c) {
    const __m128 x = _mm_shuffle_ps(c, c, 0x00), y = _mm_shuffle_ps(c, c, 0x55), z = _mm_shuffle_ps(c, c, 0xaa);
    return lane(_mm_fmadd_ps(y, _mm_setr_ps(1, 0, -1, 0), _mm_fmadd_ps(z, _mm_setr_ps(-1, 1, -1, 0), x)), c);
}
inline __m128 none(__m128 c) { return _mm_max_ps(c, _mm_setzero_ps()); }
struct Four { float x, y, z, w; };
inline Four times(const float* m, float x, float y, float z, float w) {
    return {m[0] * x + m[4] * y + m[8] * z + m[12] * w, m[1] * x + m[5] * y + m[9] * z + m[13] * w,
            m[2] * x + m[6] * y + m[10] * z + m[14] * w, m[3] * x + m[7] * y + m[11] * z + m[15] * w};
}
inline float screenX(const Four& c) { return 0.5f + 0.5f * c.x / c.w; }
inline float screenY(const Four& c) { return 0.5f - 0.5f * c.y / c.w; }
constexpr float kReach = 4.0f; // past.wgsl, TRACED_REACH

// One side of the larger picture against what was drawn.
struct Side {
    std::vector<int> at;       // which of the points drawn
    std::vector<float> weight; // three each, of the points round it
    std::vector<float> worth;
    Side(uint32_t large, uint32_t small, float times, float off) : at(large), weight(large * 3), worth(large) {
        for (uint32_t i = 0; i < large; ++i) {
            const float own = (float(i) + 0.5f) / times - off;
            at[i] = std::clamp(int(std::floor(own)), 0, int(small) - 1);
            const float away = own - float(at[i]) - 0.5f;
            float total = 0.0f;
            for (int k = 0; k < 3; ++k) total += weight[i * 3 + k] = std::exp(-kReach * (away - float(k - 1)) * (away - float(k - 1)));
            for (int k = 0; k < 3; ++k) weight[i * 3 + k] /= total;
            worth[i] = std::exp(-0.5f * away * away * times * times * (times - 1.0f));
        }
    }
};

inline void cubic(float f, float w[4]) {
    w[0] = f * (-0.5f + f * (1.0f - 0.5f * f));
    w[1] = 1.0f + f * f * (-2.5f + 1.5f * f);
    w[2] = f * (0.5f + f * (2.0f - 1.5f * f));
    w[3] = f * f * (-0.5f + 0.5f * f);
}

// Eight at a time.
inline __m256 all(float v) { return _mm256_set1_ps(v); }
inline __m256 log2of(__m256 x) { // x > 0. The series of atanh about 1, off by less than 1e-6
    const __m256i bits = _mm256_castps_si256(x);
    const __m256i e = _mm256_srai_epi32(_mm256_sub_epi32(bits, _mm256_set1_epi32(0x3f3504f3)), 23);
    const __m256 m = _mm256_castsi256_ps(_mm256_sub_epi32(bits, _mm256_slli_epi32(e, 23)));
    const __m256 s = _mm256_div_ps(_mm256_sub_ps(m, all(1)), _mm256_add_ps(m, all(1))), q = _mm256_mul_ps(s, s);
    __m256 p = _mm256_fmadd_ps(q, all(2.0f / 7.0f), all(2.0f / 5.0f));
    p = _mm256_fmadd_ps(q, p, all(2.0f / 3.0f));
    p = _mm256_fmadd_ps(q, p, all(2.0f));
    return _mm256_fmadd_ps(_mm256_mul_ps(s, p), all(1.44269504f), _mm256_cvtepi32_ps(e));
}
inline __m256 exp2of(__m256 x) {
    x = _mm256_max_ps(all(-126.0f), _mm256_min_ps(x, all(126.0f)));
    const __m256 whole = _mm256_round_ps(x, _MM_FROUND_TO_NEAREST_INT | _MM_FROUND_NO_EXC), f = _mm256_mul_ps(_mm256_sub_ps(x, whole), all(0.693147181f));
    __m256 p = _mm256_fmadd_ps(f, all(1.0f / 720.0f), all(1.0f / 120.0f));
    p = _mm256_fmadd_ps(f, p, all(1.0f / 24.0f));
    p = _mm256_fmadd_ps(f, p, all(1.0f / 6.0f));
    p = _mm256_fmadd_ps(f, p, all(0.5f));
    p = _mm256_fmadd_ps(f, p, all(1.0f));
    p = _mm256_fmadd_ps(f, p, all(1.0f));
    return _mm256_castsi256_ps(_mm256_add_epi32(_mm256_castps_si256(p), _mm256_slli_epi32(_mm256_cvtps_epi32(whole), 23)));
}
inline __m256 powOf(__m256 x, __m256 y) { return exp2of(_mm256_mul_ps(y, log2of(_mm256_max_ps(x, all(1e-30f))))); }
inline __m256 mix3(float a, __m256 x, float b, __m256 y, float c, __m256 z) { return _mm256_fmadd_ps(all(a), x, _mm256_fmadd_ps(all(b), y, _mm256_mul_ps(all(c), z))); }
inline __m256 least0(__m256 v) { return _mm256_max_ps(v, _mm256_setzero_ps()); }
inline __m256 curve(__m256 x) { // agxCurveScalar
    const __m256 lg = _mm256_fmadd_ps(_mm256_sub_ps(log2of(_mm256_max_ps(x, all(1e-10f))), all(-2.4739311883f)), all(1.2f), all(-2.4739311883f));
    const __m256 n = least0(_mm256_min_ps(all(1), _mm256_mul_ps(_mm256_add_ps(lg, all(12.47393f)), all(1.0f / 16.5f))));
    const __m256 d = _mm256_mul_ps(_mm256_sub_ps(n, all(10.0f / 16.5f)), all(2.396491f));
    const __m256 low = _mm256_cmp_ps(d, _mm256_setzero_ps(), _CMP_LT_OQ);
    const __m256 lim = _mm256_blendv_ps(all(1.0f / 0.719617f), all(1.0f / 0.562127f), low), pwr = _mm256_blendv_ps(all(1.489628f), all(1.525021f), low);
    const __m256 under = _mm256_blendv_ps(all(-1.0f / 1.489628f), all(-1.0f / 1.525021f), low);
    const __m256 size = _mm256_andnot_ps(all(-0.0f), d);
    return _mm256_fmadd_ps(d, powOf(_mm256_add_ps(all(1), powOf(_mm256_mul_ps(size, lim), pwr)), under), all(0.48929125f));
}
// A function of one number from 2^From to 2^To, straight between 2^Fine places an octave. A lookup takes a third of the time of two powers.
template <int From, int To, int Fine> struct Curved {
    static constexpr int kShift = 23 - Fine, kFirst = (127 + From) << 23, kPlaces = (To - From) << Fine;
    alignas(32) float value[kPlaces + 1], rise[kPlaces + 1];
    template <class F> explicit Curved(F&& of) {
        for (int i = 0; i <= kPlaces; i += 8) {
            const __m256i at = _mm256_add_epi32(_mm256_set1_epi32(i), _mm256_setr_epi32(0, 1, 2, 3, 4, 5, 6, 7));
            alignas(32) float eight[8];
            _mm256_store_ps(eight, of(_mm256_castsi256_ps(_mm256_add_epi32(_mm256_slli_epi32(at, kShift), _mm256_set1_epi32(kFirst)))));
            for (int k = 0; k < 8 && i + k <= kPlaces; ++k) value[i + k] = eight[k];
        }
        for (int i = 0; i < kPlaces; ++i) rise[i] = (value[i + 1] - value[i]) / float(1 << kShift);
        rise[kPlaces] = 0.0f;
    }
    __m256 operator()(__m256 x) const {
        const __m256i last = _mm256_set1_epi32(kPlaces << kShift);
        const __m256i far = _mm256_max_epi32(_mm256_setzero_si256(), _mm256_min_epi32(last, _mm256_sub_epi32(_mm256_castps_si256(x), _mm256_set1_epi32(kFirst))));
        const __m256i at = _mm256_srli_epi32(far, kShift), on = _mm256_and_si256(far, _mm256_set1_epi32((1 << kShift) - 1));
        return _mm256_fmadd_ps(_mm256_cvtepi32_ps(on), _mm256_i32gather_ps(rise, at, 4), _mm256_i32gather_ps(value, at, 4));
    }
};
struct Tones {
    Curved<-11, 3, 7> agx{[](__m256 x) { return curve(x); }}; // it is level outside of these
    Curved<-10, 1, 8> opened{[](__m256 x) { return powOf(x, all(2.4f)); }};
    Curved<-9, 0, 8> closed{[](__m256 x) { return _mm256_fmadd_ps(all(1.055f), powOf(x, all(1.0f / 2.4f)), all(-0.055f)); }};
    __m256 encoded(__m256 c) const { // linearToSrgb
        c = _mm256_min_ps(least0(c), all(1));
        return _mm256_blendv_ps(closed(c), _mm256_mul_ps(c, all(12.92f)), _mm256_cmp_ps(c, all(0.0031308f), _CMP_LE_OQ));
    }
};
inline __m256 part(__m256 v) { return _mm256_sub_ps(v, _mm256_floor_ps(v)); }
} // namespace

void CpuFinish::join(const Light& in, const View& view, const Way& way, uint32_t width, uint32_t height) {
    const int w = int(in.width), h = int(in.height);
    if (width != mWidth || height != mHeight || in.width != mW || in.height != mH) {
        mWidth = width; mHeight = height; mW = in.width; mH = in.height;
        for (int i = 0; i < 2; ++i) { mLight[i].assign(size_t(width) * height * 4, 0); mFar[i].assign(size_t(width) * height * 2, 0); }
        for (auto* v : {&mSplit, &mMean, &mWide, &mMove, &mLens}) v->assign(size_t(w) * h * 4, 0.0f);
        mDepth.assign(size_t(w) * h, 0.0f);
        mSpread.assign(size_t(w) * h, 0.0f);
        mFocus.assign(size_t(w) * h, 0.0f);
        mNearest.assign(size_t(w) * h, 0);
        mKnown = false;
    }
    const bool known = mKnown && view.displays <= 4;
    bands(uint32_t(h), [&](uint32_t y) {
        const uint8_t* from = in.light + y * in.lightPitch;
        float* to = &mSplit[size_t(y) * w * 4];
        for (int x = 0; x < w; ++x) {
            const __m128 c = in.halves ? halves(reinterpret_cast<const uint16_t*>(from) + x * 4) : _mm_loadu_ps(reinterpret_cast<const float*>(from) + x * 4);
            _mm_storeu_ps(to + x * 4, split(dim(c)));
        }
        std::memcpy(&mDepth[size_t(y) * w], in.depth + y * in.depthPitch, size_t(w) * 4);
    });
    // What is round each point drawn and which of that is nearest, and where the point was in the picture before.
    bands(uint32_t(h), [&](uint32_t y) {
        const float *s[3], *d[3];
        int rows[3];
        for (int k = 0; k < 3; ++k) { rows[k] = std::clamp(int(y) + k - 1, 0, h - 1); s[k] = &mSplit[size_t(rows[k]) * w * 4]; d[k] = &mDepth[size_t(rows[k]) * w]; }
        __m128 sum[3], square[3];
        const auto column = [&](int x, __m128& a, __m128& b) {
            const __m128 p = _mm_loadu_ps(s[0] + x * 4), q = _mm_loadu_ps(s[1] + x * 4), r = _mm_loadu_ps(s[2] + x * 4);
            a = _mm_add_ps(p, _mm_add_ps(q, r));
            b = _mm_fmadd_ps(p, p, _mm_fmadd_ps(q, q, _mm_mul_ps(r, r)));
        };
        column(0, sum[1], square[1]);
        sum[0] = sum[1]; square[0] = square[1];
        const __m128 ninth = _mm_set1_ps(1.0f / 9.0f), room = _mm_set1_ps(way.room);
        const __m128 told = view.sure ? _mm_setr_ps(0.25f, 0.1f, 0.1f, 1.0f) : _mm_set1_ps(1.0f); // past.wgsl's TRACED_SURE
        for (int x = 0; x < w; ++x) {
            column(std::min(x + 1, w - 1), sum[2], square[2]);
            const __m128 mean = _mm_mul_ps(ninth, _mm_add_ps(sum[0], _mm_add_ps(sum[1], sum[2])));
            const __m128 sq = _mm_mul_ps(ninth, _mm_add_ps(square[0], _mm_add_ps(square[1], square[2])));
            const __m128 wide = _mm_fmadd_ps(room, _mm_sqrt_ps(none(_mm_fnmadd_ps(mean, mean, sq))), _mm_mul_ps(told, _mm_set1_ps(way.shimmer * _mm_cvtss_f32(mean) + 0.002f)));
            const size_t p = (size_t(y) * w + x) * 4;
            _mm_storeu_ps(&mMean[p], mean);
            _mm_storeu_ps(&mWide[p], wide);
            sum[0] = sum[1]; sum[1] = sum[2]; square[0] = square[1]; square[1] = square[2];

            float nearest = 2.0f;
            int nx = x, ny = int(y);
            for (int k = 0; k < 3; ++k) for (int i = std::max(0, x - 1); i <= std::min(w - 1, x + 1); ++i) if (d[k][i] < nearest) { nearest = d[k][i]; nx = i; ny = rows[k]; }
            mNearest[size_t(y) * w + x] = uint32_t(size_t(ny) * w + nx);
            const Four point = times(view.fromNow, (float(x) + 0.5f) / float(w) * 2.0f - 1.0f, 1.0f - 2.0f * (float(y) + 0.5f) / float(h), std::min(d[1][x], 0.99999f), 1.0f);
            const float a = point.x / point.w, b = point.y / point.w, c = point.z / point.w;
            const Four now = times(view.now, a, b, c, 1.0f), past = times(mPast, a, b, c, 1.0f);
            float* move = &mMove[p];
            move[2] = now.w;
            move[3] = known && past.w > 0.0f ? past.w : 0.0f; // 0: it was not there
            if (move[3] == 0.0f) continue;
            if (view.displays) { // a display's new picture has nothing of the one before
                const Four on = times(view.onBoard, a, b, c, 1.0f);
                for (size_t i = 0; i < view.displays; ++i) {
                    const float* q = view.begun[i];
                    const float ox = on.x * 1000.0f - q[0], oz = on.z * 1000.0f - q[1];
                    const float u = (ox * q[2] + oz * q[3]) / (q[2] * q[2] + q[3] * q[3]), v = (ox * q[4] + oz * q[5]) / (q[4] * q[4] + q[5] * q[5]);
                    if (u > 0.0f && u < 1.0f && v > 0.0f && v < 1.0f) move[3] = 0.0f;
                }
            }
            move[0] = (screenX(past) - screenX(now)) * float(width);
            move[1] = (screenY(past) - screenY(now)) * float(height);
        }
    });

    const float larger = float(height) / float(h);
    const Side across(width, in.width, larger, view.taken[0] * float(w)), down(height, in.height, larger, view.taken[1] * float(h));
    const uint16_t *before = mLight[mAt].data(), *beforeFar = mFar[mAt].data();
    const int W = int(width), H = int(height), reach = int(std::ceil(float(W) / float(w)));
    // past.wgsl, foundWith: from how many samples a point is that moved so, 0 where it was not seen then.
    const auto found = [&](const float* move, float ax, float ay) {
        if (!(move[3] > 0.0f && ax >= 0.0f && ay >= 0.0f && ax <= float(W) && ay <= float(H))) return 0.0f;
        // One of the four around it must be as far away as it was, or one a little farther out.
        const int ix = int(std::floor(ax - 0.5f)), iy = int(std::floor(ay - 0.5f));
        float off = move[3], seen = 0.0f;
        if (ix >= 0 && iy >= 0 && ix + 1 < W && iy + 1 < H) { // nearly always: the four lie together
            const uint16_t* q = beforeFar + (size_t(iy) * W + ix) * 2;
            const __m256 was = _mm256_cvtph_ps(_mm_unpacklo_epi64(_mm_loadl_epi64(reinterpret_cast<const __m128i*>(q)), _mm_loadl_epi64(reinterpret_cast<const __m128i*>(q + size_t(W) * 2))));
            const __m256 away = _mm256_shuffle_ps(_mm256_andnot_ps(all(-0.0f), _mm256_sub_ps(was, all(move[3]))), was, 0xd8); // two of how far off, two of how many, twice
            const __m128 o4 = _mm_shuffle_ps(_mm256_castps256_ps128(away), _mm256_extractf128_ps(away, 1), 0x44), s4 = _mm_shuffle_ps(_mm256_castps256_ps128(away), _mm256_extractf128_ps(away, 1), 0xee);
            const __m128 l2 = _mm_min_ps(o4, _mm_movehl_ps(o4, o4)), least = _mm_min_ss(l2, _mm_shuffle_ps(l2, l2, 1));
            if (_mm_cvtss_f32(least) <= 0.008f * move[3]) {
                const int which = _mm_movemask_ps(_mm_cmpeq_ps(o4, _mm_shuffle_ps(least, least, 0)));
                alignas(16) float from[4];
                _mm_store_ps(from, s4);
                return from[which & 1 ? 0 : which & 2 ? 1 : which & 4 ? 2 : 3];
            }
        }
        for (const int out : {0, reach}) {
            const int x0 = std::clamp(ix - out, 0, W - 1), x1 = std::clamp(ix + 1 + out, 0, W - 1), y0 = std::clamp(iy - out, 0, H - 1), y1 = std::clamp(iy + 1 + out, 0, H - 1);
            uint32_t raw[4];
            const uint16_t *r0 = beforeFar + size_t(y0) * W * 2, *r1 = beforeFar + size_t(y1) * W * 2;
            std::memcpy(raw, r0 + x0 * 2, 4); std::memcpy(raw + 1, r0 + x1 * 2, 4); std::memcpy(raw + 2, r1 + x0 * 2, 4); std::memcpy(raw + 3, r1 + x1 * 2, 4);
            alignas(32) float was[8];
            _mm256_store_ps(was, _mm256_cvtph_ps(_mm_loadu_si128(reinterpret_cast<const __m128i*>(raw))));
            for (int i = 0; i < 4 && (out == 0 || off > 0.008f * move[3]); ++i) {
                const float o = std::fabs(was[i * 2] - move[3]);
                if (o < off) { off = o; seen = was[i * 2 + 1]; }
            }
            if (off <= 0.008f * move[3]) return seen;
        }
        return 0.0f;
    };
    bands(height, [&](uint32_t y) {
        uint16_t *light = &mLight[1 - mAt][size_t(y) * W * 4], *far = &mFar[1 - mAt][size_t(y) * W * 2];
        const int py = down.at[y];
        const float* s[3];
        for (int k = 0; k < 3; ++k) s[k] = &mSplit[size_t(std::clamp(py + k - 1, 0, h - 1)) * w * 4];
        const __m128 wy[3] = {_mm_set1_ps(down.weight[y * 3]), _mm_set1_ps(down.weight[y * 3 + 1]), _mm_set1_ps(down.weight[y * 3 + 2])};
        const auto column = [&](int x) {
            return _mm_fmadd_ps(wy[0], _mm_loadu_ps(s[0] + x * 4), _mm_fmadd_ps(wy[1], _mm_loadu_ps(s[1] + x * 4), _mm_mul_ps(wy[2], _mm_loadu_ps(s[2] + x * 4))));
        };
        int held = -1;
        __m128 col[3]{};
        for (int x = 0; x < W; ++x) {
            const int px = across.at[x];
            if (px != held) {
                if (px == held + 1 && held >= 0) { col[0] = col[1]; col[1] = col[2]; }
                else { col[0] = column(std::max(px - 1, 0)); col[1] = column(px); }
                col[2] = column(std::min(px + 1, w - 1));
                held = px;
            }
            const float* wx = &across.weight[size_t(x) * 3];
            const __m128 here = _mm_fmadd_ps(_mm_set1_ps(wx[0]), col[0], _mm_fmadd_ps(_mm_set1_ps(wx[1]), col[1], _mm_mul_ps(_mm_set1_ps(wx[2]), col[2])));
            const float worth = view.samples * across.worth[x] * down.worth[y];
            const size_t p = (size_t(py) * w + px) * 4;
            const float own = mMove[p + 2];
            const float* move = &mMove[size_t(mNearest[p / 4]) * 4];
            __m128 shown = here;
            float from = worth;
            float ax = float(x) + 0.5f + move[0], ay = float(y) + 0.5f + move[1], seen = found(move, ax, ay);
            if (seen == 0.0f && move != &mMove[p]) { // what it moves with was not seen then: it may still be what it was behind that
                move = &mMove[p];
                ax = float(x) + 0.5f + move[0]; ay = float(y) + 0.5f + move[1];
                seen = found(move, ax, ay);
            }
            if (seen > 0.0f) {
                const float cx = std::floor(ax - 0.5f), cy = std::floor(ay - 0.5f);
                const int ix = int(cx), iy = int(cy);
                float cw[4], ch[4];
                cubic(ax - 0.5f - cx, cw);
                cubic(ay - 0.5f - cy, ch);
                __m128 sum;
                if (ix >= 1 && iy >= 1 && ix + 2 < W && iy + 2 < H) {
                    const uint16_t* at = before + (size_t(iy - 1) * W + ix - 1) * 4;
                    const size_t line = size_t(W) * 4;
                    const auto middleTwo = [&](const uint16_t* q) { return _mm256_cvtph_ps(_mm_loadu_si128(reinterpret_cast<const __m128i*>(q))); };
                    const __m256 mid = _mm256_set_m128(_mm_set1_ps(cw[2]), _mm_set1_ps(cw[1])), ends = _mm256_set_m128(_mm_set1_ps(cw[3]), _mm_set1_ps(cw[0]));
                    __m256 two = _mm256_mul_ps(all(ch[0]), middleTwo(at + 4));
                    two = _mm256_fmadd_ps(all(ch[1]), middleTwo(at + line + 4), two);
                    two = _mm256_fmadd_ps(all(ch[2]), middleTwo(at + 2 * line + 4), two);
                    two = _mm256_fmadd_ps(all(ch[3]), middleTwo(at + 3 * line + 4), two);
                    const __m256 out1 = _mm256_set_m128(halves(at + line + 12), halves(at + line)), out2 = _mm256_set_m128(halves(at + 2 * line + 12), halves(at + 2 * line));
                    two = _mm256_fmadd_ps(mid, two, _mm256_mul_ps(ends, _mm256_fmadd_ps(all(ch[1]), out1, _mm256_mul_ps(all(ch[2]), out2))));
                    sum = _mm_add_ps(_mm256_castps256_ps128(two), _mm256_extractf128_ps(two, 1));
                } else {
                    sum = _mm_setzero_ps();
                    for (int j = 0; j < 4; ++j) for (int i = 0; i < 4; ++i) {
                        if ((i == 0 || i == 3) && (j == 0 || j == 3)) continue;
                        const size_t q = size_t(std::clamp(iy + j - 1, 0, H - 1)) * W + std::clamp(ix + i - 1, 0, W - 1);
                        sum = _mm_fmadd_ps(_mm_set1_ps(cw[i] * ch[j]), halves(before + q * 4), sum);
                    }
                }
                const float total = 1.0f - (cw[0] + cw[3]) * (ch[0] + ch[3]);
                const __m128 old = split(dim(none(_mm_mul_ps(sum, _mm_set1_ps(1.0f / total)))));
                const __m128 mean = _mm_loadu_ps(&mMean[p]), way2 = _mm_sub_ps(old, mean);
                const float too = most3(_mm_div_ps(_mm_andnot_ps(_mm_set1_ps(-0.0f), way2), _mm_loadu_ps(&mWide[p])));
                const __m128 kept = _mm_fmadd_ps(way2, _mm_set1_ps(1.0f / std::max(too, 1.0f)), mean);
                const float much = std::min(seen, way.most * view.samples);
                shown = lane(_mm_fmadd_ps(_mm_sub_ps(here, kept), _mm_set1_ps(worth / (much + worth)), kept), here);
                from = much + worth;
            }
            keep(light + x * 4, undim(none(joined(shown))));
            const __m128i f = _mm_cvtps_ph(_mm_setr_ps(own, from, 0, 0), _MM_FROUND_TO_NEAREST_INT);
            const int both = _mm_cvtsi128_si32(f);
            std::memcpy(far + x * 2, &both, 4);
        }
    });
    std::memcpy(mPast, view.now, sizeof(mPast));
    mAt = 1 - mAt;
    mKnown = true;
}

void CpuFinish::bright(float exposure, float block, uint32_t width, uint32_t height, std::vector<uint16_t>& to) const {
    to.resize(size_t(width) * height * 4);
    const float bright = std::exp2(exposure);
    const int side = int(std::ceil(block)), W = int(mWidth), H = int(mHeight);
    bands(height, [&](uint32_t y) {
        for (uint32_t x = 0; x < width; ++x) {
            const int cx = int(float(x) * block), cy = int(float(y) * block);
            __m128 sum = _mm_setzero_ps();
            for (int j = 0; j < side; ++j) {
                const uint16_t* row = &mLight[mAt][size_t(std::min(cy + j, H - 1)) * W * 4];
                for (int i = 0; i < side; ++i) {
                    const __m128 c = _mm_mul_ps(halves(row + std::min(cx + i, W - 1) * 4), _mm_set1_ps(bright));
                    const float luma = _mm_cvtss_f32(_mm_dp_ps(c, _mm_setr_ps(0.2126f, 0.7152f, 0.0722f, 0), 0x71));
                    if (luma > 1.15f) sum = _mm_fmadd_ps(c, _mm_set1_ps(std::min(luma - 1.15f, 60.0f) / luma), sum);
                }
            }
            keep(&to[(size_t(y) * width + x) * 4], _mm_blend_ps(_mm_mul_ps(sum, _mm_set1_ps(1.0f / float(side * side))), _mm_set1_ps(1.0f), 8));
        }
    });
}

void CpuFinish::small(std::vector<uint16_t>& to) const {
    to.resize(size_t(mW) * mH * 4);
    const float block = float(mHeight) / float(mH);
    const int side = int(std::ceil(block)), W = int(mWidth), H = int(mHeight);
    const __m128 share = _mm_set1_ps(1.0f / float(side * side));
    bands(mH, [&](uint32_t y) {
        for (uint32_t x = 0; x < mW; ++x) {
            const int cx = int(float(x) * block), cy = int(float(y) * block);
            __m128 sum = _mm_setzero_ps();
            for (int j = 0; j < side; ++j)
                for (int i = 0; i < side; ++i) sum = _mm_add_ps(sum, halves(&mLight[mAt][(size_t(std::min(cy + j, H - 1)) * W + std::min(cx + i, W - 1)) * 4]));
            keep(&to[(size_t(y) * mW + x) * 4], _mm_mul_ps(sum, share));
        }
    });
}

namespace {
// lensBlur of accum_tonemap.wgsl. Which way each look goes is the same for every point.
struct Lens {
    const uint16_t* light;
    const float *depth, *focus, *spread; // of what was drawn: how deep, how wide it is blurred (less than 0 behind what is sharp), and that as it is used
    const int *atX, *atY;        // which of the points drawn a point of the picture is
    float byX, byY, offX, offY;  // and how that is reckoned
    int W, H, w, h;
    float most;
    alignas(32) float ways[49][3][48]; // of 8 to 48 looks: where each lies on a disk as wide as 1, and how far from its middle
    Lens() {
        float a[2] = {1.0f, 0.0f}, axis[48][2];
        for (auto& v : axis) {
            v[0] = a[0]; v[1] = a[1];
            const float x = -0.737369f * a[0] - 0.675490f * a[1];
            a[1] = 0.675490f * a[0] - 0.737369f * a[1];
            a[0] = x;
        }
        for (int n = 8; n <= 48; ++n) for (int i = 0; i < 48; ++i) {
            const float r = i < n ? std::sqrt((float(i) + 0.5f) / float(n)) : 0.0f;
            ways[n][0][i] = axis[i][0] * r;
            ways[n][1][i] = axis[i][1] * r;
            ways[n][2][i] = r;
        }
    }
    static __m256 step(__m256 from, __m256 over, __m256 v) { // smoothstep, `over` 1 by its width
        const __m256 t = _mm256_min_ps(all(1.0f), least0(_mm256_mul_ps(_mm256_sub_ps(v, from), over)));
        return _mm256_mul_ps(_mm256_mul_ps(t, t), _mm256_fnmadd_ps(all(2.0f), t, all(3.0f)));
    }
    // The looks `i` to `i` + 7 of `count` on a disk: which of the points drawn each is, where in the picture, and how far off.
    struct Looks { __m256i at, x, y; __m256 away; };
    Looks looks(int x, int y, float radius, int count, int i) const {
        const __m256 r = all(radius), ox = _mm256_mul_ps(r, _mm256_load_ps(&ways[count][0][i])), oy = _mm256_mul_ps(r, _mm256_load_ps(&ways[count][1][i]));
        const __m256i zero = _mm256_setzero_si256();
        const __m256i qx = _mm256_max_epi32(zero, _mm256_min_epi32(_mm256_set1_epi32(W - 1), _mm256_add_epi32(_mm256_set1_epi32(x), _mm256_cvtps_epi32(ox))));
        const __m256i qy = _mm256_max_epi32(zero, _mm256_min_epi32(_mm256_set1_epi32(H - 1), _mm256_add_epi32(_mm256_set1_epi32(y), _mm256_cvtps_epi32(oy))));
        const auto drawn = [&](__m256i q, float by, float off, int size) {
            const __m256i at = _mm256_cvttps_epi32(least0(_mm256_fmadd_ps(_mm256_cvtepi32_ps(q), all(by), all(off))));
            return _mm256_min_epi32(at, _mm256_set1_epi32(size - 1));
        };
        return {_mm256_add_epi32(_mm256_mullo_epi32(drawn(qy, byY, offY, h), _mm256_set1_epi32(w)), drawn(qx, byX, offX, w)), qx, qy,
                _mm256_mul_ps(r, _mm256_load_ps(&ways[count][2][i]))};
    }
    // Adds what of the light each look gives. `clear`: a point seen through gives less.
    void take(const Looks& l, __m256 share, int n, bool clear, __m128& sum) const {
        if (_mm256_movemask_ps(_mm256_cmp_ps(share, _mm256_setzero_ps(), _CMP_GT_OQ)) == 0) return;
        alignas(32) int px[8], py[8];
        alignas(32) float s[8];
        _mm256_store_si256(reinterpret_cast<__m256i*>(px), l.x);
        _mm256_store_si256(reinterpret_cast<__m256i*>(py), l.y);
        _mm256_store_ps(s, share);
        for (int k = std::max(n, 0); k < 8; ++k) s[k] = 0.0f;
        __m256 both = _mm256_setzero_ps();
        for (int k = 0; k < 8; k += 2) {
            if (s[k] <= 0.0f && s[k + 1] <= 0.0f) continue;
            const auto at = [&](int i) { return _mm_loadl_epi64(reinterpret_cast<const __m128i*>(light + (size_t(py[i]) * W + px[i]) * 4)); };
            const __m256 tap = _mm256_cvtph_ps(_mm_unpacklo_epi64(at(k), at(k + 1)));
            __m256 much = _mm256_insertf128_ps(_mm256_castps128_ps256(_mm_set1_ps(s[k])), _mm_set1_ps(s[k + 1]), 1);
            if (clear) much = _mm256_mul_ps(_mm256_shuffle_ps(tap, tap, 0xff), much);
            both = _mm256_fmadd_ps(_mm256_blend_ps(tap, all(1.0f), 0x88), much, both);
        }
        sum = _mm_add_ps(sum, _mm_add_ps(_mm256_castps256_ps128(both), _mm256_extractf128_ps(both, 1)));
    }
    // The last number is how wide it is spread there.
    __m128 blur(int x, int y, __m128 center, float ahead) const {
        const size_t here = size_t(atY[y]) * w + atX[x];
        const float z = depth[here], off = focus[here], own = spread[here];
        const __m256 one = all(1.0f);
        __m128 blurred = center;
        float wide = own;
        if (own >= 0.5f) {
            const int count = std::clamp(int(own * own * 1.5f), 8, 32);
            const float first = 1.0f / std::max(1.0f, own * own);
            __m128 sum = _mm_blend_ps(_mm_mul_ps(center, _mm_set1_ps(first)), _mm_set1_ps(first), 8);
            for (int i = 0; i < count; i += 8) {
                const Looks l = looks(x, y, own, count, i);
                // Past the edge of a body out of focus the lens sees what is behind it, however sharp that is.
                const __m256 tr = _mm256_blendv_ps(_mm256_i32gather_ps(spread, l.at, 4), all(own), _mm256_cmp_ps(_mm256_i32gather_ps(depth, l.at, 4), all(z), _CMP_GT_OQ));
                const __m256 share = step(_mm256_sub_ps(l.away, one), all(1.0f / 1.5f), tr);
                take(l, _mm256_div_ps(share, _mm256_max_ps(one, _mm256_mul_ps(tr, tr))), count - i, true, sum);
            }
            blurred = _mm_div_ps(sum, _mm_shuffle_ps(sum, sum, 0xff));
        }
        if (ahead > std::max(0.75f, 1.2f * std::max(off, 0.0f))) {
            const int count = std::clamp(int(ahead * ahead * 1.5f), 8, 48);
            const __m256 part = all(ahead * ahead / float(count));
            __m128 over = _mm_setzero_ps();
            for (int i = 0; i < count; i += 8) {
                const Looks l = looks(x, y, ahead, count, i);
                const __m256 tr = _mm256_min_ps(all(most), _mm256_i32gather_ps(focus, l.at, 4));
                const __m256 front = _mm256_and_ps(step(all(0.15f), all(4.0f), _mm256_div_ps(_mm256_sub_ps(tr, all(off)), _mm256_max_ps(tr, all(2.0f)))),
                                                   _mm256_cmp_ps(tr, _mm256_setzero_ps(), _CMP_GT_OQ));
                const __m256 share = _mm256_mul_ps(_mm256_mul_ps(front, part), step(_mm256_sub_ps(l.away, one), all(1.0f / 1.5f), tr));
                take(l, _mm256_div_ps(share, _mm256_max_ps(one, _mm256_mul_ps(tr, tr))), count - i, false, over);
            }
            const float covers = _mm_cvtss_f32(_mm_shuffle_ps(over, over, 0xff));
            if (covers > 0.0f) {
                blurred = _mm_fmadd_ps(_mm_sub_ps(_mm_div_ps(over, _mm_set1_ps(covers)), blurred), _mm_set1_ps(std::min(covers, 1.0f)), blurred);
                wide = std::max(wide, ahead);
            }
        }
        return _mm_blend_ps(blurred, _mm_set1_ps(wide), 8);
    }
};
constexpr float kLensWide = 2.0f; // LENS_WIDE
constexpr int kNearTile = 16;     // NEAR_TILE
} // namespace

void CpuFinish::develop(const Tone& tone, const uint8_t* glow, size_t glowPitch, uint32_t glowWidth, uint32_t glowHeight, std::vector<uint8_t>& to) {
    const int W = int(mWidth), H = int(mHeight), w = int(mW), h = int(mH);
    to.resize(size_t(W) * H * 4);
    const uint16_t* light = mLight[mAt].data();
    const bool blurs = tone.coc[0] != 0.0f;
    static Lens lens;
    static const Tones tones;
    std::vector<int> atX(W), atY(H);
    for (int x = 0; x < W; ++x) atX[x] = std::clamp(int(std::floor((float(x) + 0.5f) * float(w) / float(W) - tone.shift[0])), 0, w - 1);
    for (int y = 0; y < H; ++y) atY[y] = std::clamp(int(std::floor((float(y) + 0.5f) * float(h) / float(H) - tone.shift[1])), 0, h - 1);
    if (blurs) {
        lens.light = light; lens.depth = mDepth.data(); lens.focus = mFocus.data(); lens.spread = mSpread.data(); lens.atX = atX.data(); lens.atY = atY.data();
        lens.W = W; lens.H = H; lens.w = w; lens.h = h;
        lens.byX = float(w) / float(W); lens.byY = float(h) / float(H);
        lens.offX = 0.5f * lens.byX - tone.shift[0]; lens.offY = 0.5f * lens.byY - tone.shift[1];
        lens.most = float(H) / 40.0f;
        bands(uint32_t(h), [&](uint32_t y) {
            for (size_t p = size_t(y) * w; p < size_t(y + 1) * w; ++p) {
                mFocus[p] = mDepth[p] * tone.coc[0] + tone.coc[1];
                mSpread[p] = std::min(lens.most, std::fabs(mFocus[p]));
            }
        });
        // fs_widest, fs_near
        const int tilesX = (w + kNearTile - 1) / kNearTile, tilesY = (h + kNearTile - 1) / kNearTile;
        const float larger = float(W) / float(w);
        const int step = lens.most / larger > 40.0f ? 4 : 2, reach = int(std::ceil(lens.most / larger / float(kNearTile)));
        std::vector<float> widests(size_t(tilesX) * tilesY, 0.0f);
        bands(uint32_t(tilesY), [&](uint32_t ty) {
            for (int tx = 0; tx < tilesX; ++tx) {
                float& widest = widests[size_t(ty) * tilesX + tx];
                for (int y = int(ty) * kNearTile + step / 2; y < std::min(h, int(ty + 1) * kNearTile); y += step)
                    for (int x = tx * kNearTile + step / 2; x < std::min(w, (tx + 1) * kNearTile); x += step)
                        widest = std::max(widest, std::min(lens.most, mFocus[size_t(y) * w + x]));
            }
        });
        mNear.assign(size_t(tilesX) * tilesY, 0.0f);
        bands(uint32_t(tilesY), [&](uint32_t ty) {
            for (int tx = 0; tx < tilesX; ++tx) {
                float widest = 0.0f;
                for (int y = -reach; y <= reach; ++y) for (int x = -reach; x <= reach; ++x) {
                    const int qx = tx + x, qy = int(ty) + y;
                    if (qx < 0 || qy < 0 || qx >= tilesX || qy >= tilesY) continue;
                    const float c = widests[size_t(qy) * tilesX + qx];
                    const float ox = float(std::max((std::abs(x) - 1) * kNearTile, 0)), oy = float(std::max((std::abs(y) - 1) * kNearTile, 0)), room = (c + 4.0f) / larger;
                    if (c > widest && room * room > ox * ox + oy * oy) widest = c;
                }
                mNear[size_t(ty) * tilesX + tx] = widest;
            }
        });
        bands(uint32_t(h), [&](uint32_t y) {
            const int py = int((float(y) + 0.5f) / float(h) * float(H) + 0.05f); // as fs_lens
            for (int x = 0; x < w; ++x) {
                const int px = int((float(x) + 0.5f) / float(w) * float(W) + 0.05f);
                const __m128 center = halves(light + (size_t(py) * W + px) * 4);
                const float ahead = mNear[size_t(int64_t(py) * h / H / kNearTile) * tilesX + size_t(int64_t(px) * w / W / kNearTile)];
                _mm_storeu_ps(&mLens[(size_t(y) * w + x) * 4], lens.blur(px, py, center, ahead));
            }
        });
    }
    // Between which two of a smaller picture's points each of ours lies, and how far on from the first.
    struct Between { int a, b; float f; };
    const auto between = [](int large, int size) {
        std::vector<Between> all(large);
        for (int i = 0; i < large; ++i) {
            const float at = (float(i) + 0.5f) / float(large) * float(size) - 0.5f, c = std::floor(at);
            all[i] = {std::clamp(int(c), 0, size - 1), std::clamp(int(c) + 1, 0, size - 1), at - c};
        }
        return all;
    };
    const auto lensX = between(W, w), lensY = between(H, h), glowX = between(W, int(glowWidth)), glowY = between(H, int(glowHeight));
    std::vector<float> aside(W); // how far a column is from the middle, squared and twice
    for (int x = 0; x < W; ++x) { const float u = (float(x) + 0.5f) / float(W) - 0.5f; aside[x] = u * u * 2.0f; }
    const __m128 bright = _mm_set1_ps(std::exp2(tone.exposure)), bloom = _mm_set1_ps(tone.bloom);
    bands(uint32_t(H), [&](uint32_t y) {
        alignas(32) float line[4][8];
        const float v = (float(y) + 0.5f) / float(H), lf = lensY[y].f;
        const float above = (v - 0.5f) * (v - 0.5f) * 2.0f;
        thread_local std::vector<float> shine; // the glow along this row
        if (glow) {
            shine.resize(size_t(glowWidth) * 4);
            const auto *a = reinterpret_cast<const uint16_t*>(glow + glowY[y].a * glowPitch), *b = reinterpret_cast<const uint16_t*>(glow + glowY[y].b * glowPitch);
            const __m128 f = _mm_set1_ps(glowY[y].f);
            for (size_t i = 0; i < shine.size(); i += 4) {
                const __m128 p = halves(a + i);
                _mm_storeu_ps(&shine[i], _mm_mul_ps(bloom, _mm_fmadd_ps(_mm_sub_ps(halves(b + i), p), f, p)));
            }
        }
        const float* shines = shine.data();
        // What the lens spreads, along this row: the light times its share and the share, and the widest of what is hardly spread. With both
        // rows blended already, a point has only its own two to blend.
        thread_local std::vector<float> wides, narrows;
        if (blurs) {
            wides.resize(size_t(w) * 4);
            narrows.resize(size_t(w));
            const float *first = &mLens[size_t(lensY[y].a) * w * 4], *second = &mLens[size_t(lensY[y].b) * w * 4];
            for (int i = 0; i < w; ++i) {
                const float *p = first + i * 4, *q = second + i * 4;
                const float sp = (1.0f - lf) * std::clamp(p[3] - kLensWide, 0.0f, 1.0f), sq = lf * std::clamp(q[3] - kLensWide, 0.0f, 1.0f);
                const __m128 one = _mm_set1_ps(1.0f);
                _mm_storeu_ps(&wides[size_t(i) * 4], _mm_fmadd_ps(_mm_blend_ps(_mm_loadu_ps(p), one, 8), _mm_set1_ps(sp),
                                                                   _mm_mul_ps(_mm_blend_ps(_mm_loadu_ps(q), one, 8), _mm_set1_ps(sq))));
                narrows[i] = std::max(p[3] < kLensWide + 1.0f ? p[3] : 0.0f, q[3] < kLensWide + 1.0f ? q[3] : 0.0f);
            }
        }
        const auto two = [](const float* from, int a, int b) { return _mm256_insertf128_ps(_mm256_castps128_ps256(_mm_loadu_ps(from + size_t(a) * 4)), _mm_loadu_ps(from + size_t(b) * 4), 1); };
        const auto blend = [&](const float* from, const Between& p, const Between& q) {
            const __m256 a = two(from, p.a, q.a), f = _mm256_insertf128_ps(_mm256_castps128_ps256(_mm_set1_ps(p.f)), _mm_set1_ps(q.f), 1);
            return _mm256_fmadd_ps(_mm256_sub_ps(two(from, p.b, q.b), a), f, a);
        };
        for (int x0 = 0; x0 < W; x0 += 8) {
            const int n = std::min(8, W - x0);
            __m256 pair[4]{};
            for (int k = 0; k < n; k += 2) { // two points at once
                const int x = x0 + k, next = std::min(x + 1, W - 1);
                const uint16_t* row = light + size_t(y) * W * 4;
                const __m256 center = next > x ? _mm256_cvtph_ps(_mm_loadu_si128(reinterpret_cast<const __m128i*>(row + size_t(x) * 4)))
                                               : _mm256_broadcast_ps(std::array<__m128, 1>{halves(row + size_t(x) * 4)}.data());
                __m256 c = center;
                if (blurs) {
                    // lensAt: on the edge between what is sharp and what is not, as much of each as lies on its side.
                    const __m256 alpha = _mm256_shuffle_ps(center, center, 0xff), whole = _mm256_cmp_ps(alpha, all(0.99f), _CMP_GT_OQ);
                    const __m256 wide = blend(wides.data(), lensX[x], lensX[next]), much = _mm256_shuffle_ps(wide, wide, 0xff);
                    const float narrow[2] = {std::max(narrows[lensX[x].a], narrows[lensX[x].b]), std::max(narrows[lensX[next].a], narrows[lensX[next].b])};
                    if (narrow[0] >= 0.5f || narrow[1] >= 0.5f) {
                        const int solid = _mm256_movemask_ps(whole), little = _mm256_movemask_ps(_mm256_cmp_ps(much, all(0.999f), _CMP_LT_OQ));
                        __m128 each[2] = {_mm256_castps256_ps128(center), _mm256_extractf128_ps(center, 1)};
                        for (int i = 0; i < 2; ++i)
                            if (narrow[i] >= 0.5f && (solid >> (i * 4) & 1) && (little >> (i * 4) & 1)) each[i] = lens.blur(i ? next : x, int(y), each[i], narrow[i]);
                        c = _mm256_insertf128_ps(_mm256_castps128_ps256(each[0]), each[1], 1);
                    }
                    c = _mm256_blendv_ps(center, _mm256_fmadd_ps(c, _mm256_sub_ps(all(1.0f), much), wide), whole);
                }
                c = _mm256_mul_ps(c, _mm256_broadcastss_ps(bright));
                if (glow) c = _mm256_add_ps(c, blend(shines, glowX[x], glowX[next]));
                const float darker[2] = {1.0f - std::clamp((aside[x] + above) * tone.vignette, 0.0f, 0.35f), 1.0f - std::clamp((aside[next] + above) * tone.vignette, 0.0f, 0.35f)};
                c = _mm256_mul_ps(c, _mm256_insertf128_ps(_mm256_castps128_ps256(_mm_set1_ps(darker[0])), _mm_set1_ps(darker[1]), 1));
                pair[k / 2] = _mm256_blend_ps(c, center, 0x88);
            }
            {   // from four numbers a point to eight points a number
                const __m256 a = _mm256_permute2f128_ps(pair[0], pair[2], 0x20), b = _mm256_permute2f128_ps(pair[0], pair[2], 0x31);
                const __m256 c = _mm256_permute2f128_ps(pair[1], pair[3], 0x20), d = _mm256_permute2f128_ps(pair[1], pair[3], 0x31);
                const __m256 p = _mm256_unpacklo_ps(a, b), q = _mm256_unpackhi_ps(a, b), r = _mm256_unpacklo_ps(c, d), t = _mm256_unpackhi_ps(c, d);
                _mm256_store_ps(line[0], _mm256_shuffle_ps(p, r, 0x44));
                _mm256_store_ps(line[1], _mm256_shuffle_ps(p, r, 0xee));
                _mm256_store_ps(line[2], _mm256_shuffle_ps(q, t, 0x44));
                _mm256_store_ps(line[3], _mm256_shuffle_ps(q, t, 0xee));
            }
            // tonemapAgXMediumHigh
            const __m256 r = least0(_mm256_load_ps(line[0])), gr = least0(_mm256_load_ps(line[1])), b = least0(_mm256_load_ps(line[2]));
            const __m256 sx = tones.agx(mix3(0.573793f, r, 0.345088f, gr, 0.081119f, b)), sy = tones.agx(mix3(0.094147f, r, 0.830934f, gr, 0.074919f, b)),
                         sz = tones.agx(mix3(0.083802f, r, 0.081830f, gr, 0.834368f, b));
            const __m256 ox = tones.opened(least0(mix3(1.057168f, sx, -0.039414f, sy, -0.017754f, sz))), oy = tones.opened(least0(mix3(-0.023556f, sx, 0.984542f, sy, 0.039014f, sz))),
                         oz = tones.opened(least0(mix3(-0.266861f, sx, 0.149165f, sy, 1.117696f, sz)));
            const __m256 xs = _mm256_add_ps(all(float(x0)), _mm256_setr_ps(0, 1, 2, 3, 4, 5, 6, 7));
            const __m256 dither = _mm256_mul_ps(_mm256_sub_ps(part(_mm256_mul_ps(all(52.9829189f), part(_mm256_fmadd_ps(all(0.06711056f), xs, all(0.00583715f * float(y)))))), all(0.5f)), all(1.0f / 255.0f));
            const auto byte = [&](__m256 c, __m256 more) { return _mm256_cvtps_epi32(_mm256_mul_ps(_mm256_min_ps(all(1), least0(_mm256_add_ps(c, more))), all(255.0f))); };
            const __m256i br = byte(tones.encoded(mix3(1.6605f, ox, -0.5876f, oy, -0.0728f, oz)), dither), bg = byte(tones.encoded(mix3(-0.1246f, ox, 1.1329f, oy, -0.0083f, oz)), dither),
                          bb = byte(tones.encoded(mix3(-0.0182f, ox, -0.1006f, oy, 1.1187f, oz)), dither), ba = byte(_mm256_load_ps(line[3]), _mm256_setzero_ps());
            alignas(32) uint32_t done[8];
            _mm256_store_si256(reinterpret_cast<__m256i*>(done), _mm256_or_si256(_mm256_or_si256(br, _mm256_slli_epi32(bg, 8)), _mm256_or_si256(_mm256_slli_epi32(bb, 16), _mm256_slli_epi32(ba, 24))));
            std::memcpy(&to[(size_t(y) * W + x0) * 4], done, size_t(n) * 4);
        }
    });
}
}
