// What naga's Metal text needs of Metal, for a processor. Only clang has these vectors.
#pragma once
#include <immintrin.h>
#include <cmath>
#include <cstdint>
#include <cstring>
#include <algorithm>
#include <type_traits>
typedef uint32_t uint;
#define thread
#define device
#define constant const
#define kernel
#define AI inline __attribute__((always_inline))
namespace metal {
using ::uint;
typedef float float2 __attribute__((ext_vector_type(2)));
typedef float float3 __attribute__((ext_vector_type(3)));
typedef float float4 __attribute__((ext_vector_type(4)));
typedef int int2 __attribute__((ext_vector_type(2)));
typedef int int3 __attribute__((ext_vector_type(3)));
typedef int int4 __attribute__((ext_vector_type(4)));
typedef uint uint2 __attribute__((ext_vector_type(2)));
typedef uint uint3 __attribute__((ext_vector_type(3)));
typedef uint uint4 __attribute__((ext_vector_type(4)));
typedef int3 bool3; typedef int2 bool2;
struct packed_float3 { float x, y, z; packed_float3() = default; AI packed_float3(float3 a) : x(a.x), y(a.y), z(a.z) {} AI operator float3() const { return float3{x, y, z}; } AI float operator[](uint i) const { return (&x)[i]; } };
AI float3 operator+(packed_float3 a, packed_float3 b) { return float3(a) + float3(b); }
AI float3 operator*(packed_float3 a, float b) { return float3(a) * b; } AI float3 operator*(float b, packed_float3 a) { return float3(a) * b; }
AI float3 operator+(packed_float3 a, float3 b) { return float3(a) + b; } AI float3 operator+(float3 b, packed_float3 a) { return float3(a) + b; }
AI float3 operator-(packed_float3 a, float3 b) { return float3(a) - b; } AI float3 operator-(float3 b, packed_float3 a) { return b - float3(a); }
AI float2 mk_float2(float a) { return float2{a, a}; } AI float2 mk_float2(float a, float b) { return float2{a, b}; } AI float2 mk_float2(float2 a) { return a; }
AI float2 mk_float2(int2 a) { return __builtin_convertvector(a, float2); } AI float2 mk_float2(uint2 a) { return __builtin_convertvector(a, float2); }
AI float3 mk_float3(float a) { return float3{a, a, a}; } AI float3 mk_float3(float a, float b, float c) { return float3{a, b, c}; }
AI float3 mk_float3(float2 a, float b) { return float3{a.x, a.y, b}; } AI float3 mk_float3(float a, float2 b) { return float3{a, b.x, b.y}; } AI float3 mk_float3(float3 a) { return a; }
AI float3 mk_float3(packed_float3 a) { return a; }
AI float4 mk_float4(float a) { return float4{a, a, a, a}; } AI float4 mk_float4(float a, float b, float c, float d) { return float4{a, b, c, d}; }
AI float4 mk_float4(float3 a, float b) { return float4{a.x, a.y, a.z, b}; } AI float4 mk_float4(float2 a, float b, float c) { return float4{a.x, a.y, b, c}; }
AI float4 mk_float4(float2 a, float2 b) { return float4{a.x, a.y, b.x, b.y}; } AI float4 mk_float4(float4 a) { return a; }
AI int2 mk_int2(int a, int b) { return int2{a, b}; } AI int2 mk_int2(int a) { return int2{a, a}; } AI int2 mk_int2(float2 a) { return __builtin_convertvector(a, int2); } AI int2 mk_int2(uint2 a) { return __builtin_convertvector(a, int2); } AI int2 mk_int2(int2 a) { return a; }
AI uint2 mk_uint2(uint a, uint b) { return uint2{a, b}; } AI uint2 mk_uint2(uint a) { return uint2{a, a}; } AI uint2 mk_uint2(float2 a) { return __builtin_convertvector(a, uint2); } AI uint2 mk_uint2(int2 a) { return __builtin_convertvector(a, uint2); } AI uint2 mk_uint2(uint2 a) { return a; }
AI uint3 mk_uint3(uint a, uint b, uint c) { return uint3{a, b, c}; }
AI uint4 mk_uint4(uint a, uint b, uint c, uint d) { return uint4{a, b, c, d}; }
AI int3 mk_bool3(bool a, bool b, bool c) { return int3{-int(a), -int(b), -int(c)}; }
// static_cast between vectors is a conversion in Metal.
template <class T> struct elems; template <> struct elems<float2> { using f = float2; }; template <> struct elems<float3> { using f = float3; }; template <> struct elems<float4> { using f = float4; };
template <class T, class S> AI T to(S a) { if constexpr (std::is_arithmetic_v<S>) return static_cast<T>(a); else return __builtin_convertvector(a, T); }
template <class T> constexpr bool isv = !std::is_arithmetic_v<T>;
template <class T> struct dim_; template <> struct dim_<float2> { static constexpr int n = 2; }; template <> struct dim_<float3> { static constexpr int n = 3; }; template <> struct dim_<float4> { static constexpr int n = 4; };
template <class V> AI V each(V a, float (*f)(float)) { for (int i = 0; i < dim_<V>::n; ++i) a[i] = f(a[i]); return a; }
#define M1(name, scalar) AI float name(float x) { return scalar; } \
 AI float2 name(float2 a) { return each(a, name); } AI float3 name(float3 a) { return each(a, name); } AI float4 name(float4 a) { return each(a, name); }
#define B1(name, scalar, vec) AI float name(float x) { return scalar; } AI float2 name(float2 a) { return vec(a); } AI float3 name(float3 a) { return vec(a); } AI float4 name(float4 a) { return vec(a); }
B1(abs, __builtin_fabsf(x), __builtin_elementwise_abs) B1(floor, __builtin_floorf(x), __builtin_elementwise_floor) B1(rint, __builtin_rintf(x), __builtin_elementwise_rint)
AI int abs(int a) { return a < 0 ? -a : a; }
M1(sqrt, __builtin_sqrtf(x)) M1(rsqrt, 1.0f / __builtin_sqrtf(x)) M1(sin, ::sinf(x)) M1(cos, ::cosf(x)) M1(tan, ::tanf(x)) M1(acos, ::acosf(x)) M1(asin, ::asinf(x))
M1(exp, ::expf(x)) M1(exp2, ::exp2f(x)) M1(log, ::logf(x)) M1(log2, ::log2f(x)) M1(ceil, __builtin_ceilf(x)) M1(trunc, __builtin_truncf(x))
M1(sign, float((x > 0) - (x < 0)))
AI float fract(float x) { return x - __builtin_floorf(x); } AI float2 fract(float2 x) { return x - floor(x); } AI float3 fract(float3 x) { return x - floor(x); }
AI float atan2(float a, float b) { return ::atan2f(a, b); }
AI float pow(float a, float b) { return ::powf(a, b); }
template <class V, std::enable_if_t<isv<V>, int> = 0> AI V pow(V a, V b) { for (int i = 0; i < dim_<V>::n; ++i) a[i] = ::powf(a[i], b[i]); return a; }
template <class T, std::enable_if_t<!isv<T>, int> = 0> AI T max(T a, T b) { return a > b ? a : b; }
template <class T, std::enable_if_t<!isv<T>, int> = 0> AI T min(T a, T b) { return a < b ? a : b; }
template <class T, std::enable_if_t<!isv<T>, int> = 0> AI T clamp(T x, T a, T b) { return min(max(x, a), b); }
AI float mix(float a, float b, float t) { return a + (b - a) * t; }
AI float step(float e, float x) { return x < e ? 0.0f : 1.0f; }
AI float2 step(float2 e, float2 x) { return float2{step(e.x, x.x), step(e.y, x.y)}; }
AI float4 step(float4 e, float4 x) { return float4{step(e.x, x.x), step(e.y, x.y), step(e.z, x.z), step(e.w, x.w)}; }
AI float3 step(float3 e, float3 x) { return float3{step(e.x, x.x), step(e.y, x.y), step(e.z, x.z)}; }
AI float smoothstep(float a, float b, float x) { const float t = clamp((x - a) / (b - a), 0.0f, 1.0f); return t * t * (3.0f - 2.0f * t); }
template <class V, std::enable_if_t<isv<V>, int> = 0> AI V smoothstep(V a, V b, V x) { for (int i = 0; i < dim_<V>::n; ++i) x[i] = smoothstep(a[i], b[i], x[i]); return x; }
AI float dot(float2 a, float2 b) { return a.x * b.x + a.y * b.y; } AI float dot(float3 a, float3 b) { a *= b; return a.x + a.y + a.z; } AI float dot(float4 a, float4 b) { a *= b; return a.x + a.y + a.z + a.w; }
AI float3 cross(float3 a, float3 b) { return a.yzx * b.zxy - a.zxy * b.yzx; }
template <class V> AI float length(V a) { return __builtin_sqrtf(dot(a, a)); }
template <class V> AI float distance(V a, V b) { return length(a - b); }
template <class V> AI V normalize(V a) { return a * (1.0f / length(a)); }
AI float3 reflect(float3 i, float3 n) { return i - 2.0f * dot(n, i) * n; }
AI float3 refract(float3 i, float3 n, float e) { const float d = dot(n, i), k = 1.0f - e * e * (1.0f - d * d); return k < 0.0f ? mk_float3(0.0f) : e * i - (e * d + __builtin_sqrtf(k)) * n; }
AI bool any(int2 a) { return (a.x | a.y) != 0; } AI bool any(int3 a) { return (a.x | a.y | a.z) != 0; } AI bool any(int4 a) { return (a.x | a.y | a.z | a.w) != 0; }
AI bool all(int2 a) { return (a.x & a.y) != 0; } AI bool all(int3 a) { return (a.x & a.y & a.z) != 0; } AI bool all(int4 a) { return (a.x & a.y & a.z & a.w) != 0; }
AI float2 max(float2 a, float2 b) { return __builtin_elementwise_max(a, b); } AI float2 min(float2 a, float2 b) { return __builtin_elementwise_min(a, b); } AI float2 clamp(float2 x, float2 a, float2 b) { return min(max(x, a), b); } AI float2 mix(float2 a, float2 b, float2 t) { return a + (b - a) * t; } AI float2 mix(float2 a, float2 b, float t) { return a + (b - a) * t; }
AI float3 max(float3 a, float3 b) { return __builtin_elementwise_max(a, b); } AI float3 min(float3 a, float3 b) { return __builtin_elementwise_min(a, b); } AI float3 clamp(float3 x, float3 a, float3 b) { return min(max(x, a), b); } AI float3 mix(float3 a, float3 b, float3 t) { return a + (b - a) * t; } AI float3 mix(float3 a, float3 b, float t) { return a + (b - a) * t; }
AI float4 max(float4 a, float4 b) { return __builtin_elementwise_max(a, b); } AI float4 min(float4 a, float4 b) { return __builtin_elementwise_min(a, b); } AI float4 clamp(float4 x, float4 a, float4 b) { return min(max(x, a), b); } AI float4 mix(float4 a, float4 b, float4 t) { return a + (b - a) * t; } AI float4 mix(float4 a, float4 b, float t) { return a + (b - a) * t; }
AI int2 max(int2 a, int2 b) { return __builtin_elementwise_max(a, b); } AI int2 min(int2 a, int2 b) { return __builtin_elementwise_min(a, b); } AI int2 clamp(int2 x, int2 a, int2 b) { return min(max(x, a), b); } AI int2 select(int2 a, int2 b, int2 c) { return c ? b : a; }
AI uint2 max(uint2 a, uint2 b) { return __builtin_elementwise_max(a, b); } AI uint2 min(uint2 a, uint2 b) { return __builtin_elementwise_min(a, b); } AI uint2 clamp(uint2 x, uint2 a, uint2 b) { return min(max(x, a), b); } AI uint2 select(uint2 a, uint2 b, int2 c) { return c ? b : a; }
AI float2 select(float2 a, float2 b, int2 c) { return c ? b : a; } AI float3 select(float3 a, float3 b, int3 c) { return c ? b : a; } AI float4 select(float4 a, float4 b, int4 c) { return c ? b : a; }
template <class V> AI V select(V a, V b, bool c) { return c ? b : a; }
AI uint reverse_bits(uint a) { return __builtin_bitreverse32(a); }
struct float4x4 { float4 c[4]; AI float4& operator[](int i) { return c[i]; } AI const float4& operator[](int i) const { return c[i]; } };
AI float4 operator*(const float4x4& m, float4 v) { return m.c[0] * v.x + m.c[1] * v.y + m.c[2] * v.z + m.c[3] * v.w; }
struct float3x3 { float3 c[3]; float3x3() = default; AI float3x3(float3 a, float3 b, float3 d) : c{a, b, d} {} AI float3& operator[](int i) { return c[i]; } AI const float3& operator[](int i) const { return c[i]; } };
AI float3 operator*(const float3x3& m, float3 v) { return m.c[0] * v.x + m.c[1] * v.y + m.c[2] * v.z; }
struct sampler {};
struct level { float l; AI explicit level(float x) : l(x) {} };
enum class access { sample, read, write };
// A picture as the card has it. `kind` is what one of its points is made of.
enum Kind { Floats, Halves, Bytes, SrgbBytes };
struct Picture { const uint8_t* level[14]; int pitch[14], wide[14], high[14]; int levels; Kind kind; };
extern float kPlain[256], kSrgb[256];
template <class T, access A = access::sample> struct texture2d {
    const Picture* q;
    AI uint get_width(uint l = 0) const { return uint(q->wide[l]); } AI uint get_height(uint l = 0) const { return uint(q->high[l]); } AI uint get_num_mip_levels() const { return uint(q->levels); }
    AI float4 at(int x, int y, int l) const {
        const uint8_t* row = q->level[l] + size_t(y) * size_t(q->pitch[l]);
        if (q->kind == Halves) { __m128i h = _mm_loadl_epi64(reinterpret_cast<const __m128i*>(row + 8 * size_t(x))); return __builtin_bit_cast(float4, _mm_cvtph_ps(h)); }
        if (q->kind == Floats) { float4 v; std::memcpy(&v, row + 16 * size_t(x), 16); return v; }
        const uint8_t* b = row + 4 * size_t(x);
        const float* t = q->kind == SrgbBytes ? kSrgb : kPlain;
        return float4{t[b[0]], t[b[1]], t[b[2]], kPlain[b[3]]};
    }
    AI float4 read(uint2 p, uint l = 0) const { return at(int(p.x), int(p.y), int(l)); }
    AI void write(float4 v, uint2 p) const { std::memcpy(const_cast<uint8_t*>(q->level[0]) + size_t(p.y) * size_t(q->pitch[0]) + 16 * size_t(p.x), &v, 16); }
    float4 sample(sampler, float2 uv, level lv) const {
        const int l = std::min(q->levels - 1, int(lv.l + 0.5f)), W = q->wide[l], H = q->high[l];
        const float x = fract(uv.x) * float(W) - 0.5f, y = fract(uv.y) * float(H) - 0.5f, fx = __builtin_floorf(x), fy = __builtin_floorf(y);
        const int xa = int(fx), ya = int(fy), x0 = xa < 0 ? W - 1 : xa, x1 = xa + 1 >= W ? 0 : xa + 1, y0 = ya < 0 ? H - 1 : ya, y1 = ya + 1 >= H ? 0 : ya + 1;
        const float s = x - fx, t = y - fy;
        return (at(x0, y0, l) * (1 - s) + at(x1, y0, l) * s) * (1 - t) + (at(x0, y1, l) * (1 - s) + at(x1, y1, l) * s) * t;
    }
};
template <class T, access A = access::sample> struct depth2d {
    const Picture* q;
    AI float read(uint2 p, uint = 0) const { float v; std::memcpy(&v, q->level[0] + size_t(p.y) * size_t(q->pitch[0]) + 4 * size_t(p.x), 4); return v; }
};
}
template <class A, class B> AI A as_type(B b) { return __builtin_bit_cast(A, b); }
