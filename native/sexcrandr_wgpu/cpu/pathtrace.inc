// f153bef79952442c63a8edbea318d3c5809b615d17a7ede59fade16f9e641650 61ff66d5393f9f3ed5591aad427094f52e1e911b099b49f9b0def2cd9d452a50 a1decbbf7b2ab818ff169ad085fe47d82d5dd7873e85f05ee88344251f0e4a86 d32333ba22248f4647a2f4c39ab02be3fda8b6fe511aaeab1e5cc92819da5378
// Made by translate.py; do not change it here.
namespace pt {
// language: metal2.4


struct _mslBufferSizes {
    uint size1;
    uint size2;
    uint size3;
    uint size8;
    uint size12;
    uint size16;
    uint size28;
};

struct HitInfo {
    bool hit;
    char _pad1[3];
    float t;
    uint triIdx;
    float u;
    float v;
    bool isFloor;
    char _pad6[11];
    metal::float3 cut;
};
struct BvhNode {
    metal::packed_float3 bmin;
    uint leftOrFirst;
    metal::packed_float3 bmax;
    uint count;
};
typedef BvhNode type_4[1 << 24];
struct BvhTri {
    metal::packed_float3 v0_;
    float u0_;
    metal::packed_float3 e1_;
    float v0_uv;
    metal::packed_float3 e2_;
    float u1_;
    metal::packed_float3 n0_;
    float v1_uv;
    metal::packed_float3 n1_;
    float u2_;
    metal::packed_float3 n2_;
    float v2_uv;
    uint matIdx;
    uint role;
    float clear;
    float pad1_;
};
typedef BvhTri type_5[1 << 24];
struct StudioPanel {
    metal::float4 center;
    metal::float4 right;
    metal::float4 up;
    metal::float4 normal;
    metal::float4 radiance;
};
struct type_8 {
    StudioPanel inner[4];
};
struct PathTraceUniforms {
    metal::float4x4 invViewProj;
    metal::float4 cameraPos;
    metal::float4 studio;
    metal::float4 lightParams;
    metal::float4 screenInfo;
    metal::float4 bgParams;
    metal::float4 matTint;
    metal::float4 floorInfo;
    type_8 panels;
    metal::float4 clipMin;
    metal::float4 clipMax;
};
struct BvhMat {
    metal::float4 baseColor;
    float metallic;
    float roughness;
    float clearcoat;
    float clearcoatRoughness;
    float anisotropy;
    uint role;
    float medium;
    float pad1_;
};
typedef BvhMat type_12[1 << 24];
struct type_14 {
    uint inner[32];
};
struct Field {
    metal::float4x4 inv;
    metal::float4 cells;
    metal::float4 board;
    metal::uint4 size;
    metal::uint4 start;
    metal::uint4 more;
};
struct type_16 {
    Field inner[2];
};
struct Fields {
    type_16 told;
    metal::float4 over;
};
typedef float type_17[1 << 24];
struct Lamp {
    metal::float4 chip;
    metal::float4 body;
    metal::float4 up;
    metal::float4 light;
    metal::float4 resin;
    metal::float4 reach;
};
typedef Lamp type_21[1 << 24];
struct Lamps {
    uint count;
    uint a;
    uint b;
    uint c;
    type_21 lamp;
};
struct Surface {
    metal::float3 pos;
    metal::float3 N;
    metal::float3 T;
    metal::float3 B;
    metal::float3 coatN;
    metal::packed_float3 albedo;
    float metal_;
    float rough;
    float clearCoat;
    float coatRough;
    float aniso;
    float reflectance;
    float glow;
    int role;
    char _pad14[4];
};
struct BsdfEval {
    metal::float3 lamp;
    metal::packed_float3 f;
    float pdf;
};
struct Passage {
    bool surface;
    char _pad1[15];
    Surface s;
    metal::float3 orig;
    metal::float3 dir;
    metal::packed_float3 weight;
    bool turned;
    char _pad6[3];
    metal::packed_float3 glow;
    int met;
};
constant float LAMP_LIGHT = 5.0f;
constant metal::float3 DOT_LIGHT = metal::mk_float3(0.86f, 0.94f, 1.0f);
constant float DOT_SHINE = 0.24f;
constant metal::float3 DOT_DARK = metal::mk_float3(0.006f, 0.006f, 0.008f);
constant metal::float3 LUMA = metal::mk_float3(0.2126f, 0.7152f, 0.0722f);
constant uint MOST_LAMPS = 256u;
constant float LAMP_PI = 3.1415927f;
constant float ONWARD = 0.7f;
constant float MIST = 0.6f;
constant float PI = 3.1415927f;
constant float INV_PI = 0.31830987f;
constant float LAMP_GLARE = 0.15f;
constant float WORTH_A_LOOK = 0.004f;
constant float IOR = 1.5f;

static metal::float3 safeInvDir(
    metal::float3 d
) {
    return metal::mk_float3((metal::abs(d.x) > 0.0000000001f) ? (1.0f / d.x) : 1000000000000.0f, (metal::abs(d.y) > 0.0000000001f) ? (1.0f / d.y) : 1000000000000.0f, (metal::abs(d.z) > 0.0000000001f) ? (1.0f / d.z) : 1000000000000.0f);
}

static BvhTri readTriangle(
    uint index,
    device type_5 const& bvhTris,
    device type_5 const& bvhTriTail,
    constant _mslBufferSizes& _buffer_sizes
) {
    uint count_1 = 1 + (_buffer_sizes.size2 - 0 - 112) / 112;
    if (index < count_1) {
        BvhTri _e6 = bvhTris[index];
        return _e6;
    }
    BvhTri _e10 = bvhTriTail[index - count_1];
    return _e10;
}

static bool copperAt(
    BvhTri tri_1,
    float u,
    float v,
    metal::texture2d<float, metal::access::sample> tBoardTopLayers,
    metal::sampler sLinear,
    metal::texture2d<float, metal::access::sample> tBoardBotLayers
) {
    float w = (1.0f - u) - v;
    metal::float2 uv_2 = metal::mk_float2(((tri_1.u0_ * w) + (tri_1.u1_ * u)) + (tri_1.u2_ * v), ((tri_1.v0_uv * w) + (tri_1.v1_uv * u)) + (tri_1.v2_uv * v));
    if (tri_1.role == 0u) {
        metal::float4 _e29 = tBoardTopLayers.sample(sLinear, uv_2, metal::level(0.0f));
        return _e29.x >= 0.5f;
    }
    metal::float4 _e36 = tBoardBotLayers.sample(sLinear, uv_2, metal::level(0.0f));
    return _e36.x >= 0.5f;
}

static metal::float4 markingAt(
    BvhTri tri_2,
    float u_1,
    float v_1,
    metal::sampler sLinear,
    metal::texture2d<float, metal::access::sample> tMarkings
) {
    float w_1 = (1.0f - u_1) - v_1;
    metal::float2 uv_3 = metal::mk_float2(((tri_2.u0_ * w_1) + (tri_2.u1_ * u_1)) + (tri_2.u2_ * v_1), ((tri_2.v0_uv * w_1) + (tri_2.v1_uv * u_1)) + (tri_2.v2_uv * v_1));
    metal::float4 _e26 = tMarkings.sample(sLinear, uv_3, metal::level(0.0f));
    return _e26;
}

static bool passes(
    BvhTri tri_3,
    float u_2,
    float v_2,
    uint hidden,
    bool anyHit,
    constant PathTraceUniforms& uPt,
    metal::texture2d<float, metal::access::sample> tBoardTopLayers,
    metal::sampler sLinear,
    metal::texture2d<float, metal::access::sample> tBoardBotLayers,
    device type_12 const& bvhMats,
    metal::texture2d<float, metal::access::sample> tMarkings,
    thread metal::float3& shadowTint,
    constant _mslBufferSizes& _buffer_sizes
) {
    bool local_5 = {};
    bool local_6 = {};
    bool local_7 = {};
    if (((hidden >> tri_3.role) & 1u) != 0u) {
        return true;
    }
    float _e15 = uPt.clipMin.w;
    if (_e15 > 0.5f) {
        local_5 = tri_3.role < 2u;
    } else {
        local_5 = false;
    }
    bool _e24 = local_5;
    if (_e24) {
        bool _e27 = copperAt(tri_3, u_2, v_2, tBoardTopLayers, sLinear, tBoardBotLayers);
        local_6 = !(_e27);
    } else {
        local_6 = false;
    }
    bool _e30 = local_6;
    if (_e30) {
        return true;
    }
    if (tri_3.clear > 1.5f) {
        float _e40 = bvhMats[tri_3.matIdx].baseColor.w;
        metal::float4 _e41 = markingAt(tri_3, u_2, v_2, sLinear, tMarkings);
        return (_e40 * _e41.w) < 0.08f;
    }
    if (anyHit) {
        local_7 = tri_3.clear > 0.5f;
    } else {
        local_7 = false;
    }
    bool _e52 = local_7;
    if (_e52) {
        metal::float3 _e54 = shadowTint;
        metal::float4 _e59 = bvhMats[tri_3.matIdx].baseColor;
        shadowTint = _e54 * (0.94f * metal::sqrt(metal::max(_e59.xyz, metal::mk_float3(0.02f))));
        return true;
    }
    return false;
}

static float intersectAabb(
    metal::float3 orig_1,
    metal::float3 invDir,
    metal::float3 bmin,
    metal::float3 bmax,
    float tMin,
    float tMax
) {
    metal::float3 t0_ = (bmin - orig_1) * invDir;
    metal::float3 t1_ = (bmax - orig_1) * invDir;
    metal::float3 tSmall = metal::min(t0_, t1_);
    metal::float3 tBig = metal::max(t0_, t1_);
    float tEnter = metal::max(metal::max(tSmall.x, tSmall.y), metal::max(tSmall.z, tMin));
    float tExit = metal::min(metal::min(tBig.x, tBig.y), metal::min(tBig.z, tMax));
    return (tExit >= tEnter) ? tEnter : 1000000000000000000000000000000.0f;
}

static void meet(
    thread HitInfo& best,
    metal::float3 orig_2,
    metal::float3 dir_1,
    float tNear,
    float tFar,
    uint hidden_1,
    bool anyHit_1,
    thread uint& sought,
    device type_4 const& bvhNodes,
    device type_5 const& bvhTris,
    device type_5 const& bvhTriTail,
    constant PathTraceUniforms& uPt,
    metal::texture2d<float, metal::access::sample> tBoardTopLayers,
    metal::sampler sLinear,
    metal::texture2d<float, metal::access::sample> tBoardBotLayers,
    device type_12 const& bvhMats,
    metal::texture2d<float, metal::access::sample> tMarkings,
    thread metal::float3& shadowTint,
    constant _mslBufferSizes& _buffer_sizes
) {
    const metal::float3 inverse = safeInvDir(dir_1);
    float far = metal::min(best.t, tFar);
    const float o[3] = {orig_2.x, orig_2.y, orig_2.z}, d[3] = {dir_1.x, dir_1.y, dir_1.z}, inv[3] = {inverse.x, inverse.y, inverse.z};
    wide::tree->meet(o, d, inv, tNear, far, [&](uint i, float t, float u, float v) __attribute__((always_inline)) {
        if (passes(bvhTris[i], u, v, hidden_1, anyHit_1, uPt, tBoardTopLayers, sLinear, tBoardBotLayers, bvhMats, tMarkings, shadowTint, _buffer_sizes)) return false;
        best.hit = true;
        if (anyHit_1) return true;
        best.t = far = t;
        best.triIdx = i;
        best.u = u;
        best.v = v;
        best.isFloor = false;
        return false;
    });
}

static metal::float3 lampColour(
    metal::float3 c
) {
    return (c * c) / metal::mk_float3(metal::max(metal::max(c.x, metal::max(c.y, c.z)), 0.001f));
}

uint naga_f2u32(float value) {
    return metal::to<uint>(metal::clamp(value, 0.0f, 4294967000.0f));
}

static metal::float3 fieldShade(
    uint m,
    float way,
    constant Fields& uFields,
    device type_17 const& fieldAt,
    constant _mslBufferSizes& _buffer_sizes
) {
    uint _e7 = uFields.told.inner[m].start.x;
    uint last_1 = _e7 - 1u;
    float q_2 = metal::clamp(way, 0.0f, 1.0f) * metal::to<float>(last_1);
    uint _e20 = uFields.told.inner[m].more.x;
    uint k_5 = _e20 + (metal::min(naga_f2u32(q_2), last_1 - 1u) * 3u);
    float _e30 = fieldAt[k_5];
    float _e35 = fieldAt[k_5 + 1u];
    float _e40 = fieldAt[k_5 + 2u];
    metal::float3 a_2 = metal::mk_float3(_e30, _e35, _e40);
    float _e46 = fieldAt[k_5 + 3u];
    float _e51 = fieldAt[k_5 + 4u];
    float _e56 = fieldAt[k_5 + 5u];
    metal::float3 b_1 = metal::mk_float3(_e46, _e51, _e56);
    return metal::mix(a_2, b_1, q_2 - metal::floor(metal::min(q_2, metal::to<float>(last_1) - 1.0f)));
}

metal::uint2 naga_f2u32(metal::float2 value) {
    return metal::to<metal::uint2>(metal::clamp(value, 0.0f, 4294967000.0f));
}

static metal::float2 fieldFace(
    uint m_1,
    metal::float2 p,
    uint side,
    constant Fields& uFields,
    device type_17 const& fieldAt,
    constant _mslBufferSizes& _buffer_sizes
) {
    metal::uint4 _e7 = uFields.told.inner[m_1].size;
    metal::float2 last_2 = metal::to<metal::float2>(_e7.xy) - metal::mk_float2(1.0f);
    metal::float4 _e17 = uFields.told.inner[m_1].cells;
    metal::float4 _e24 = uFields.told.inner[m_1].cells;
    metal::float2 q_3 = metal::clamp(((p - _e17.xy) / _e24.zw) - metal::mk_float2(0.5f), metal::mk_float2(0.0f), last_2);
    metal::uint2 a_3 = naga_f2u32(q_3);
    metal::uint2 b_2 = metal::min(a_3 + metal::mk_uint2(1u), naga_f2u32(last_2));
    metal::float2 f_1 = q_3 - metal::to<metal::float2>(a_3);
    uint w_2 = uFields.told.inner[m_1].size.x;
    uint _e52 = uFields.told.inner[m_1].start.y;
    uint _e59 = uFields.told.inner[m_1].size.y;
    uint at_3 = _e52 + ((side * w_2) * _e59);
    float _e69 = fieldAt[(at_3 + (a_3.y * w_2)) + a_3.x];
    float _e77 = fieldAt[(at_3 + (a_3.y * w_2)) + b_2.x];
    float _e85 = fieldAt[(at_3 + (b_2.y * w_2)) + a_3.x];
    float _e93 = fieldAt[(at_3 + (b_2.y * w_2)) + b_2.x];
    metal::float4 v_5 = metal::mk_float4(_e69, _e77, _e85, _e93);
    metal::float4 g = metal::mk_float4((1.0f - f_1.x) * (1.0f - f_1.y), f_1.x * (1.0f - f_1.y), (1.0f - f_1.x) * f_1.y, f_1.x * f_1.y) * metal::step(metal::mk_float4(0.0f), v_5);
    float all_3 = metal::dot(g, metal::mk_float4(1.0f));
    return metal::mk_float2(metal::dot(g, v_5) / metal::max(all_3, 0.000001f), all_3);
}

uint naga_mod(uint lhs, uint rhs) {
    return lhs % metal::select(rhs, 1u, rhs == 0u);
}

uint naga_div(uint lhs, uint rhs) {
    return lhs / metal::select(rhs, 1u, rhs == 0u);
}

static metal::float2 fieldDot(
    uint m_2,
    metal::float2 p_1,
    uint side_1,
    constant Fields& uFields,
    device type_17 const& fieldAt,
    thread metal::float3& stepAcross,
    thread metal::float3& stepDown,
    constant _mslBufferSizes& _buffer_sizes
) {
    uint at_1 = {};
    uint i_2 = 0u;
    bool local_11 = {};
    bool local_12 = {};
    uint lit_1 = {};
    uint k_1 = {};
    uint _e8 = uFields.told.inner[m_2].more.y;
    at_1 = _e8;
    bool loop_init_1 = true;
    while(true) {
        if (!loop_init_1) {
            uint _e268 = i_2;
            i_2 = _e268 + 1u;
        }
        loop_init_1 = false;
        uint _e12 = i_2;
        uint _e18 = uFields.told.inner[m_2].more.z;
        if (_e12 < _e18) {
        } else {
            break;
        }
        {
            uint _e21 = at_1;
            float _e23 = fieldAt[_e21];
            uint _e25 = at_1;
            float _e29 = fieldAt[_e25 + 1u];
            metal::float2 off = p_1 - metal::mk_float2(_e23, _e29);
            uint _e33 = at_1;
            float _e37 = fieldAt[_e33 + 2u];
            uint _e39 = at_1;
            float _e43 = fieldAt[_e39 + 3u];
            metal::float2 across = metal::mk_float2(_e37, _e43);
            uint _e46 = at_1;
            float _e50 = fieldAt[_e46 + 4u];
            uint _e52 = at_1;
            float _e56 = fieldAt[_e52 + 5u];
            metal::float2 down = metal::mk_float2(_e50, _e56);
            metal::float2 q_4 = metal::mk_float2(metal::dot(off, across) / metal::dot(across, across), metal::dot(off, down) / metal::dot(down, down));
            uint _e66 = at_1;
            float _e70 = fieldAt[_e66 + 7u];
            uint _e73 = at_1;
            float _e77 = fieldAt[_e73 + 8u];
            metal::uint2 n_2 = metal::mk_uint2(naga_f2u32(_e70), naga_f2u32(_e77));
            if (metal::all(q_4 >= metal::mk_float2(0.0f))) {
                local_11 = metal::all(q_4 < metal::mk_float2(1.0f));
            } else {
                local_11 = false;
            }
            bool _e91 = local_11;
            if (_e91) {
                uint _e95 = at_1;
                float _e99 = fieldAt[_e95 + 6u];
                local_12 = (_e99 > 0.5f) == (side_1 == 1u);
            } else {
                local_12 = false;
            }
            bool _e106 = local_12;
            if (_e106) {
                uint _e108 = at_1;
                float _e112 = fieldAt[_e108 + 9u];
                uint _e118 = at_1;
                float _e122 = fieldAt[_e118 + 9u];
                float bright = (0.25f + (0.75f * _e112)) * metal::step(0.0001f, _e122);
                if (bright <= 0.0f) {
                    return metal::mk_float2(0.0f);
                }
                metal::float4x4 _e134 = uFields.told.inner[m_2].inv;
                metal::float3 _e136 = stepAcross;
                metal::float2 u_10 = (_e134 * metal::mk_float4(_e136, 0.0f)).xz * 1000.0f;
                metal::float4x4 _e147 = uFields.told.inner[m_2].inv;
                metal::float3 _e149 = stepDown;
                metal::float2 v_6 = (_e147 * metal::mk_float4(_e149, 0.0f)).xz * 1000.0f;
                metal::float2 qu = metal::mk_float2(metal::dot(u_10, across) / metal::dot(across, across), metal::dot(u_10, down) / metal::dot(down, down));
                metal::float2 qv = metal::mk_float2(metal::dot(v_6, across) / metal::dot(across, across), metal::dot(v_6, down) / metal::dot(down, down));
                bool still = (metal::dot(u_10, u_10) + metal::dot(v_6, v_6)) == 0.0f;
                uint tries = still ? 1u : 16u;
                lit_1 = 0u;
                k_1 = 0u;
                bool loop_init_2 = true;
                while(true) {
                    if (!loop_init_2) {
                        uint _e251 = k_1;
                        k_1 = _e251 + 1u;
                    }
                    loop_init_2 = false;
                    uint _e182 = k_1;
                    if (_e182 < tries) {
                    } else {
                        break;
                    }
                    {
                        uint _e184 = k_1;
                        uint _e188 = k_1;
                        metal::float2 o_1 = still ? metal::mk_float2(0.0f) : (((metal::mk_float2(metal::to<float>(naga_mod(_e184, 4u)), metal::to<float>(naga_div(_e188, 4u))) + metal::mk_float2(0.5f)) / metal::mk_float2(4.0f)) - metal::mk_float2(0.5f));
                        metal::uint2 d_2 = metal::min(naga_f2u32(metal::clamp((q_4 + (qu * o_1.x)) + (qv * o_1.y), metal::mk_float2(0.0f), metal::mk_float2(1.0f)) * metal::to<metal::float2>(n_2)), n_2 - metal::mk_uint2(1u));
                        uint _e223 = lit_1;
                        uint _e225 = at_1;
                        float _e239 = fieldAt[((_e225 + 10u) + (d_2.y * naga_div(n_2.x, 16u))) + naga_div(d_2.x, 16u)];
                        lit_1 = _e223 + ((naga_f2u32(_e239) >> (15u - naga_mod(d_2.x, 16u))) & 1u);
                    }
                }
                uint _e253 = lit_1;
                return metal::mk_float2(metal::to<float>(_e253) / metal::to<float>(tries), bright);
            }
            uint _e258 = at_1;
            at_1 = _e258 + (10u + (naga_div(n_2.x, 16u) * n_2.y));
        }
    }
    return metal::mk_float2(-1.0f);
}

static metal::float2 dotBy(
    uint m_3,
    metal::float3 world,
    metal::float3 normal,
    int role,
    constant Fields& uFields,
    device type_17 const& fieldAt,
    thread metal::float3& stepAcross,
    thread metal::float3& stepDown,
    constant _mslBufferSizes& _buffer_sizes
) {
    bool local_13 = {};
    uint _e9 = uFields.told.inner[m_3].more.z;
    if (!((_e9 == 0u))) {
        local_13 = role != 3;
    } else {
        local_13 = true;
    }
    bool _e18 = local_13;
    if (_e18) {
        return metal::mk_float2(-1.0f);
    }
    metal::float4x4 _e25 = uFields.told.inner[m_3].inv;
    metal::float3 p_9 = (_e25 * metal::mk_float4(world, 1.0f)).xyz * 1000.0f;
    float _e38 = uFields.told.inner[m_3].board.x;
    float _e44 = uFields.told.inner[m_3].board.y;
    bool front = p_9.y > ((_e38 + _e44) * 0.5f);
    metal::float4x4 _e53 = uFields.told.inner[m_3].inv;
    float up = metal::normalize((_e53 * metal::mk_float4(normal, 0.0f)).xyz).y * (front ? 1.0f : -1.0f);
    if (up < 0.9f) {
        return metal::mk_float2(-1.0f);
    }
    metal::float2 _e72 = fieldDot(m_3, p_9.xz, front ? 0u : 1u, uFields, fieldAt, stepAcross, stepDown, _buffer_sizes);
    return _e72;
}

metal::int2 naga_f2i32(metal::float2 value) {
    return metal::to<metal::int2>(metal::clamp(value, -2147483600.0f, 2147483500.0f));
}

static float fieldSays(
    uint m_4,
    metal::float2 p_2,
    uint side_2,
    constant Fields& uFields,
    device type_17 const& fieldAt,
    constant _mslBufferSizes& _buffer_sizes
) {
    metal::uint4 _e7 = uFields.told.inner[m_4].size;
    metal::float4 _e14 = uFields.told.inner[m_4].cells;
    metal::float2 wide = metal::to<metal::float2>(_e7.xy) * _e14.zw;
    metal::uint4 _e21 = uFields.told.inner[m_4].size;
    metal::int2 last_3 = as_type<metal::int2>(as_type<metal::uint2>(metal::to<metal::int2>(_e21.zw)) - as_type<metal::uint2>(metal::mk_int2(1)));
    metal::float4 _e31 = uFields.told.inner[m_4].cells;
    metal::uint4 _e39 = uFields.told.inner[m_4].size;
    metal::uint2 q_5 = metal::to<metal::uint2>(metal::clamp(naga_f2i32(metal::floor(((p_2 - _e31.xy) / wide) * metal::to<metal::float2>(_e39.zw))), metal::mk_int2(0), last_3));
    uint _e55 = uFields.told.inner[m_4].start.w;
    uint _e61 = uFields.told.inner[m_4].size.w;
    uint _e70 = uFields.told.inner[m_4].size.z;
    float _e76 = fieldAt[(_e55 + (((side_2 * _e61) + q_5.y) * _e70)) + q_5.x];
    return _e76;
}

static float glowBy(
    uint m_5,
    metal::float3 world_1,
    metal::float3 normal_1,
    int role_1,
    constant Fields& uFields,
    device type_17 const& fieldAt,
    thread metal::float3& stepAcross,
    thread metal::float3& stepDown,
    constant _mslBufferSizes& _buffer_sizes
) {
    bool local_14 = {};
    bool local_15 = {};
    float _e9 = uFields.told.inner[m_5].board.w;
    if (!((_e9 < 1.5f))) {
        local_14 = role_1 != 3;
    } else {
        local_14 = true;
    }
    bool _e18 = local_14;
    if (_e18) {
        return 0.0f;
    }
    metal::float2 _e20 = dotBy(m_5, world_1, normal_1, role_1, uFields, fieldAt, stepAcross, stepDown, _buffer_sizes);
    if (_e20.x >= 0.0f) {
        float _e34 = uFields.told.inner[m_5].board.z;
        return ((_e20.x * _e20.y) * DOT_SHINE) * _e34;
    }
    metal::float4x4 _e40 = uFields.told.inner[m_5].inv;
    metal::float3 p_10 = (_e40 * metal::mk_float4(world_1, 1.0f)).xyz * 1000.0f;
    float _e55 = uFields.told.inner[m_5].board.x;
    float _e61 = uFields.told.inner[m_5].board.y;
    uint side_6 = (p_10.y > ((_e55 + _e61) * 0.5f)) ? 0u : 1u;
    float _e68 = fieldSays(m_5, p_10.xz, side_6, uFields, fieldAt, _buffer_sizes);
    float _e76 = uFields.told.inner[m_5].board.z;
    if (_e68 >= 4.0f) {
        local_15 = _e68 < 5.5f;
    } else {
        local_15 = false;
    }
    bool _e85 = local_15;
    return _e85 ? ((_e68 - 4.0f) * _e76) : 0.0f;
}

static float fieldGlow(
    metal::float3 world_2,
    metal::float3 normal_2,
    int role_2,
    constant Fields& uFields,
    device type_17 const& fieldAt,
    thread metal::float3& stepAcross,
    thread metal::float3& stepDown,
    constant _mslBufferSizes& _buffer_sizes
) {
    float t_1 = uFields.over.x;
    float _e8 = glowBy(0u, world_2, normal_2, role_2, uFields, fieldAt, stepAcross, stepDown, _buffer_sizes);
    if (t_1 >= 1.0f) {
        return _e8;
    }
    float _e12 = glowBy(1u, world_2, normal_2, role_2, uFields, fieldAt, stepAcross, stepDown, _buffer_sizes);
    return metal::mix(_e12, _e8, t_1);
}

int naga_f2i32(float value) {
    return metal::to<int>(metal::clamp(value, -2147483600.0f, 2147483500.0f));
}

static int fieldPart(
    uint m_6,
    metal::float2 p_3,
    uint side_3,
    constant Fields& uFields,
    device type_17 const& fieldAt,
    constant _mslBufferSizes& _buffer_sizes
) {
    float _e3 = fieldSays(m_6, p_3, side_3, uFields, fieldAt, _buffer_sizes);
    return naga_f2i32(metal::floor(_e3));
}

static float fieldLayer(
    uint at_2,
    metal::uint2 n,
    metal::float2 q,
    uint k_2,
    device type_17 const& fieldAt,
    constant _mslBufferSizes& _buffer_sizes
) {
    metal::uint2 a_4 = naga_f2u32(q);
    metal::uint2 b_3 = metal::min(a_4 + metal::mk_uint2(1u), n - metal::mk_uint2(1u));
    metal::float2 f_2 = q - metal::to<metal::float2>(a_4);
    uint o_2 = at_2 + ((k_2 * n.x) * n.y);
    float _e27 = fieldAt[(o_2 + (a_4.y * n.x)) + a_4.x];
    float _e36 = fieldAt[(o_2 + (a_4.y * n.x)) + b_3.x];
    float _e47 = fieldAt[(o_2 + (b_3.y * n.x)) + a_4.x];
    float _e56 = fieldAt[(o_2 + (b_3.y * n.x)) + b_3.x];
    return metal::mix(metal::mix(_e27, _e36, f_2.x), metal::mix(_e47, _e56, f_2.x), f_2.y);
}

static float fieldBody(
    uint m_7,
    metal::float3 p_4,
    uint side_4,
    uint row,
    constant Fields& uFields,
    device type_17 const& fieldAt,
    constant _mslBufferSizes& _buffer_sizes
) {
    uint _e9 = uFields.told.inner[m_7].start.z;
    uint o_3 = _e9 + (row * 10u);
    float _e15 = fieldAt[o_3];
    float _e20 = fieldAt[o_3 + 1u];
    float _e25 = fieldAt[o_3 + 2u];
    float _e30 = fieldAt[o_3 + 3u];
    metal::float4 box = metal::mk_float4(_e15, _e20, _e25, _e30);
    float _e36 = fieldAt[o_3 + 5u];
    bool back = _e36 > 0.5f;
    float _e45 = uFields.told.inner[m_7].board.y;
    float _e52 = uFields.told.inner[m_7].board.x;
    float up_1 = back ? (_e52 - p_4.y) : (p_4.y - _e45);
    if (up_1 < -0.02f) {
        metal::float2 _e62 = fieldFace(m_7, p_4.xz, back ? 0u : 1u, uFields, fieldAt, _buffer_sizes);
        return _e62.x;
    }
    float _e68 = fieldAt[o_3 + 7u];
    float _e74 = fieldAt[o_3 + 8u];
    metal::uint2 n_3 = metal::mk_uint2(naga_f2u32(_e68), naga_f2u32(_e74));
    float _e81 = fieldAt[o_3 + 9u];
    uint at_4 = naga_f2u32(_e81);
    metal::float2 q_6 = metal::clamp((((p_4.xz - box.xy) / metal::max(box.zw - box.xy, metal::mk_float2(0.001f))) * metal::to<metal::float2>(n_3)) - metal::mk_float2(0.5f), metal::mk_float2(0.0f), metal::to<metal::float2>(n_3 - metal::mk_uint2(1u)));
    float _e109 = fieldAt[o_3 + 4u];
    float l_8 = metal::clamp(((up_1 / _e109) * 6.0f) - 0.5f, 0.0f, 5.0f);
    uint k_6 = metal::min(naga_f2u32(l_8), 4u);
    float _e121 = fieldLayer(at_4, n_3, q_6, k_6, fieldAt, _buffer_sizes);
    float _e124 = fieldLayer(at_4, n_3, q_6, k_6 + 1u, fieldAt, _buffer_sizes);
    float body = metal::mix(_e121, _e124, l_8 - metal::to<float>(k_6));
    float off_1 = metal::length(metal::max(metal::max(box.xy - p_4.xz, p_4.xz - box.zw), metal::mk_float2(0.0f)));
    float _e145 = fieldAt[o_3 + 6u];
    float lead = metal::clamp((off_1 - 0.15f) / metal::max(_e145, 0.3f), 0.0f, 1.0f);
    if (lead <= 0.0f) {
        return body;
    }
    metal::float2 _e155 = fieldFace(m_7, p_4.xz, side_4, uFields, fieldAt, _buffer_sizes);
    return metal::mix(body, _e155.x, lead);
}

static metal::float2 fieldThrough(
    uint m_8,
    metal::float2 p_5,
    uint side_5,
    constant Fields& uFields,
    device type_17 const& fieldAt,
    constant _mslBufferSizes& _buffer_sizes
) {
    metal::float2 all = metal::mk_float2(0.0f);
    uint i_3 = 0u;
    metal::float4 _e7 = uFields.told.inner[m_8].cells;
    metal::float2 d_3 = _e7.zw * 0.75f;
    bool loop_init_3 = true;
    while(true) {
        if (!loop_init_3) {
            uint _e44 = i_3;
            i_3 = _e44 + 1u;
        }
        loop_init_3 = false;
        uint _e16 = i_3;
        if (_e16 < 4u) {
        } else {
            break;
        }
        {
            uint _e19 = i_3;
            uint _e23 = i_3;
            metal::float2 _e35 = fieldFace(m_8, p_5 + (d_3 * ((metal::mk_float2(metal::to<float>(_e19 & 1u), metal::to<float>(_e23 >> 1u)) * 2.0f) - metal::mk_float2(1.0f))), side_5, uFields, fieldAt, _buffer_sizes);
            metal::float2 _e36 = all;
            all = _e36 + metal::mk_float2(_e35.x * _e35.y, _e35.y);
        }
    }
    float _e47 = all.x;
    float _e49 = all.y;
    float _e54 = all.y;
    return metal::mk_float2(_e47 / metal::max(_e49, 0.000001f), _e54 * 0.25f);
}

static float colouredBy(
    float cells,
    int role_3,
    thread float& copperHere
) {
    bool local_16 = {};
    if (role_3 < 2) {
        float _e7 = copperHere;
        local_16 = _e7 >= 0.0f;
    } else {
        local_16 = false;
    }
    bool _e11 = local_16;
    if (_e11) {
        float _e16 = copperHere;
        return metal::smoothstep(0.0f, 0.1f, cells) * _e16;
    }
    return metal::smoothstep(0.35f, 0.65f, cells);
}

static bool fieldOn(
    constant Fields& uFields
) {
    bool local_17 = {};
    bool local_18 = {};
    float _e5 = uFields.over.x;
    uint m_11 = (_e5 > 0.5f) ? 0u : 1u;
    float _e14 = uFields.told.inner[m_11].board.w;
    if (_e14 > 0.5f) {
        float _e24 = uFields.told.inner[m_11].board.w;
        local_17 = _e24 < 1.5f;
    } else {
        local_17 = false;
    }
    bool _e28 = local_17;
    if (_e28) {
        float _e36 = uFields.told.inner[m_11].board.z;
        local_18 = _e36 > 0.5f;
    } else {
        local_18 = false;
    }
    bool _e40 = local_18;
    return _e40;
}

static metal::float4 mappedBy(
    uint m_9,
    metal::float3 world_3,
    metal::float3 normal_3,
    int role_4,
    metal::float3 base,
    constant Fields& uFields,
    device type_17 const& fieldAt,
    thread metal::float3& stepAcross,
    thread metal::float3& stepDown,
    thread float& copperHere,
    constant _mslBufferSizes& _buffer_sizes
) {
    bool local_19 = {};
    metal::float2 c_1 = metal::mk_float2(0.0f);
    metal::float2 o = metal::mk_float2(0.0f);
    bool local_20 = {};
    metal::float3 out = {};
    bool local_21 = {};
    float way_1 = 0.0f;
    float _e10 = uFields.told.inner[m_9].board.w;
    if (!((_e10 < 0.5f))) {
        local_19 = role_4 > 4;
    } else {
        local_19 = true;
    }
    bool _e19 = local_19;
    if (_e19) {
        return metal::mk_float4(0.0f);
    }
    metal::float4x4 _e26 = uFields.told.inner[m_9].inv;
    metal::float3 p_11 = (_e26 * metal::mk_float4(world_3, 1.0f)).xyz * 1000.0f;
    float _e41 = uFields.told.inner[m_9].board.x;
    float _e47 = uFields.told.inner[m_9].board.y;
    uint side_7 = (p_11.y > ((_e41 + _e47) * 0.5f)) ? 0u : 1u;
    float own_1 = metal::sqrt(metal::clamp(metal::dot(base, LUMA), 0.0f, 1.0f));
    float _e64 = uFields.told.inner[m_9].board.w;
    if (_e64 > 1.5f) {
        metal::float3 grey = metal::mk_float3(metal::dot(base, LUMA));
        metal::float3 rest = metal::mix(grey, base, 0.35f) * 0.55f;
        if (!((role_4 < 2))) {
            local_20 = role_4 == 4;
        } else {
            local_20 = true;
        }
        bool _e88 = local_20;
        if (_e88) {
            metal::float2 _e90 = fieldFace(m_9, p_11.xz, side_7, uFields, fieldAt, _buffer_sizes);
            c_1 = _e90;
            if (role_4 < 2) {
                metal::float2 _e96 = fieldThrough(m_9, p_11.xz, 1u - side_7, uFields, fieldAt, _buffer_sizes);
                o = _e96;
            }
        }
        float _e98 = o.x;
        metal::float3 _e99 = fieldShade(m_9, _e98, uFields, fieldAt, _buffer_sizes);
        float _e106 = o.y;
        out = metal::mix(rest, (_e99 * 0.55f) + metal::mk_float3(0.012f), 0.8f * metal::smoothstep(0.1f, 0.9f, _e106));
        metal::float3 _e114 = out;
        float _e116 = c_1.x;
        metal::float3 _e117 = fieldShade(m_9, _e116, uFields, fieldAt, _buffer_sizes);
        float _e119 = c_1.y;
        float _e120 = colouredBy(_e119, role_4, copperHere);
        out = metal::mix(_e114, _e117, _e120);
        metal::float2 _e122 = dotBy(m_9, world_3, normal_3, role_4, uFields, fieldAt, stepAcross, stepDown, _buffer_sizes);
        if (_e122.x >= 0.0f) {
            out = metal::mix(DOT_DARK, DOT_LIGHT, metal::min(1.0f, _e122.x * 4.0f));
        } else {
            if (role_4 == 3) {
                int _e137 = fieldPart(m_9, p_11.xz, side_7, uFields, fieldAt, _buffer_sizes);
                if (!((_e137 == 1))) {
                    local_21 = _e137 == 4;
                } else {
                    local_21 = true;
                }
                bool _e146 = local_21;
                if (_e146) {
                    out = base;
                }
                if (_e137 == 6) {
                    out = metal::mk_float3(0.05f, 0.42f, 0.14f) * (0.35f + (0.8f * own_1));
                }
                if (_e137 == 2) {
                    out = metal::mk_float3(0.9f, 0.36f, 0.03f) * (0.35f + (0.8f * own_1));
                }
                if (_e137 == 3) {
                    out = metal::mk_float3(0.8f, 0.035f, 0.03f) * (0.35f + (0.8f * own_1));
                }
            }
        }
        metal::float3 _e180 = out;
        float _e186 = uFields.told.inner[m_9].board.z;
        return metal::mk_float4(_e180, _e186);
    }
    if (role_4 == 2) {
        metal::float2 _e194 = fieldFace(m_9, p_11.xz, 1u, uFields, fieldAt, _buffer_sizes);
        metal::float2 _e198 = fieldFace(m_9, p_11.xz, 0u, uFields, fieldAt, _buffer_sizes);
        float _e206 = uFields.told.inner[m_9].board.x;
        float _e213 = uFields.told.inner[m_9].board.y;
        float _e219 = uFields.told.inner[m_9].board.x;
        way_1 = metal::mix(_e194.x, _e198.x, metal::clamp((p_11.y - _e206) / metal::max(_e213 - _e219, 0.001f), 0.0f, 1.0f));
    } else {
        metal::float2 _e229 = fieldFace(m_9, p_11.xz, side_7, uFields, fieldAt, _buffer_sizes);
        way_1 = _e229.x;
        if (role_4 == 3) {
            int _e234 = fieldPart(m_9, p_11.xz, side_7, uFields, fieldAt, _buffer_sizes);
            if (_e234 >= 0) {
                float _e238 = fieldBody(m_9, p_11, side_7, metal::to<uint>(_e234), uFields, fieldAt, _buffer_sizes);
                way_1 = _e238;
            }
        }
    }
    float _e239 = way_1;
    metal::float3 _e240 = fieldShade(m_9, _e239, uFields, fieldAt, _buffer_sizes);
    float _e256 = uFields.told.inner[m_9].board.z;
    return metal::mk_float4((_e240 * (0.72f + (0.5f * own_1))) + metal::mk_float3((0.02f * own_1) * own_1), _e256);
}

static float metalBy(
    uint m_10,
    metal::float3 world_4,
    int role_5,
    constant Fields& uFields,
    device type_17 const& fieldAt,
    thread float& copperHere,
    constant _mslBufferSizes& _buffer_sizes
) {
    bool local_22 = {};
    bool local_23 = {};
    bool local_24 = {};
    float on = uFields.told.inner[m_10].board.z;
    float _e14 = uFields.told.inner[m_10].board.w;
    if (!((_e14 < 0.5f))) {
        local_22 = role_5 > 4;
    } else {
        local_22 = true;
    }
    bool _e23 = local_22;
    if (_e23) {
        return 1.0f;
    }
    float _e30 = uFields.told.inner[m_10].board.w;
    if (_e30 < 1.5f) {
        return 1.0f - on;
    }
    metal::float4x4 _e39 = uFields.told.inner[m_10].inv;
    metal::float3 p_12 = (_e39 * metal::mk_float4(world_4, 1.0f)).xyz * 1000.0f;
    float _e54 = uFields.told.inner[m_10].board.x;
    float _e60 = uFields.told.inner[m_10].board.y;
    uint side_8 = (p_12.y > ((_e54 + _e60) * 0.5f)) ? 0u : 1u;
    if (role_5 == 3) {
        int _e69 = fieldPart(m_10, p_12.xz, side_8, uFields, fieldAt, _buffer_sizes);
        if (!((_e69 == 2))) {
            local_23 = _e69 == 3;
        } else {
            local_23 = true;
        }
        bool _e80 = local_23;
        if (!(_e80)) {
            local_24 = _e69 == 6;
        } else {
            local_24 = true;
        }
        bool _e87 = local_24;
        return _e87 ? (1.0f - on) : 1.0f;
    }
    if (role_5 == 2) {
        return 1.0f;
    }
    metal::float2 _e94 = fieldFace(m_10, p_12.xz, side_8, uFields, fieldAt, _buffer_sizes);
    float _e96 = colouredBy(_e94.y, role_5, copperHere);
    return 1.0f - (on * _e96);
}

static float metalLeft(
    metal::float3 world_5,
    int role_6,
    float metal_,
    constant Fields& uFields,
    device type_17 const& fieldAt,
    thread float& copperHere,
    constant _mslBufferSizes& _buffer_sizes
) {
    if (metal_ <= 0.0f) {
        return 0.0f;
    }
    float _e7 = metalBy(0u, world_5, role_6, uFields, fieldAt, copperHere, _buffer_sizes);
    float t_2 = uFields.over.x;
    if (t_2 >= 1.0f) {
        return metal_ * _e7;
    }
    float _e16 = metalBy(1u, world_5, role_6, uFields, fieldAt, copperHere, _buffer_sizes);
    return metal_ * metal::mix(_e16, _e7, t_2);
}

static metal::float3 painted(
    metal::float3 base_1,
    metal::float4 map,
    float left
) {
    return metal::mix(base_1, map.xyz, map.w * (1.0f - metal::smoothstep(0.5f, 0.95f, left)));
}

static metal::float4 mapped(
    metal::float3 world_6,
    metal::float3 normal_4,
    int role_7,
    metal::float3 base_2,
    constant Fields& uFields,
    device type_17 const& fieldAt,
    thread metal::float3& stepAcross,
    thread metal::float3& stepDown,
    thread float& copperHere,
    constant _mslBufferSizes& _buffer_sizes
) {
    metal::float4 _e5 = mappedBy(0u, world_6, normal_4, role_7, base_2, uFields, fieldAt, stepAcross, stepDown, copperHere, _buffer_sizes);
    float t_3 = uFields.over.x;
    if (t_3 >= 1.0f) {
        return _e5;
    }
    metal::float4 _e13 = mappedBy(1u, world_6, normal_4, role_7, base_2, uFields, fieldAt, stepAcross, stepDown, copperHere, _buffer_sizes);
    float a_5 = metal::mix(_e13.w, _e5.w, t_3);
    return metal::mk_float4(metal::mix(_e13.xyz * _e13.w, _e5.xyz * _e5.w, t_3) / metal::mk_float3(metal::max(a_5, 0.000001f)), a_5);
}

static float cloudedGoes(
    float c_2
) {
    return 0.83f + (c_2 * (0.6f + (0.5f * c_2)));
}

static metal::float3 lampIntensity(
    Lamp l,
    metal::float3 away
) {
    float c_4 = metal::max(0.0f, metal::dot(away, l.up.xyz));
    float _e19 = cloudedGoes(metal::dot(away, l.up.xyz));
    return l.light.xyz * metal::mix(metal::pow(c_4, l.up.w), (l.reach.y / 12.566371f) * _e19, l.light.w);
}

static metal::float3 chipIntensity(
    Lamp l_1,
    metal::float3 away_1
) {
    return l_1.light.xyz * (((l_1.reach.z * l_1.reach.y) / LAMP_PI) * ((0.8f * metal::max(0.0f, metal::dot(away_1, l_1.up.xyz))) + 0.05f));
}

static metal::float3 resinLeaves(
    Lamp l_2,
    float way_2
) {
    return metal::pow(l_2.resin.xyz, metal::mk_float3(way_2 / 0.004f)) * metal::exp((-(way_2) * 1000.0f) / l_2.resin.w);
}

static float goesOn(
    float c_3
) {
    float b_4 = 1.49f - (1.4f * c_3);
    return 0.51f / ((12.566371f * b_4) * metal::sqrt(b_4));
}

static metal::float3 lampHaze(
    Lamp l_3,
    metal::float3 eye,
    metal::float3 dir_2,
    float far,
    float u_3
) {
    float along = metal::dot(l_3.chip.xyz - eye, dir_2);
    float off_2 = metal::max(metal::length((eye + (dir_2 * along)) - l_3.chip.xyz), l_3.chip.w * 0.5f);
    float a_6 = metal::atan2(-(along), off_2);
    float b_5 = metal::atan2(far - along, off_2);
    float t_4 = metal::clamp(along + (off_2 * metal::tan(metal::mix(a_6, b_5, u_3))), 0.0f, far);
    metal::float3 to = (eye + (dir_2 * t_4)) - l_3.chip.xyz;
    float r = metal::max(metal::length(to), l_3.chip.w * 0.5f);
    metal::float3 _e43 = chipIntensity(l_3, to / metal::mk_float3(r));
    metal::float3 _e45 = resinLeaves(l_3, t_4 + r);
    float _e57 = goesOn(-(metal::dot(to, dir_2)) / r);
    return (_e43 * _e45) * (((((b_5 - a_6) / off_2) * 1000.0f) / l_3.resin.w) * _e57);
}

static metal::float3 lampGlow(
    Lamp l_4,
    metal::float3 eye_1,
    metal::float3 dir_3,
    float far_1,
    float u_4
) {
    float along_1 = metal::dot(l_4.chip.xyz - eye_1, dir_3);
    float off_3 = metal::max(metal::length((eye_1 + (dir_3 * along_1)) - l_4.chip.xyz), l_4.chip.w * 0.5f);
    float a_7 = metal::atan2(-(along_1), off_3);
    float b_6 = metal::atan2(far_1 - along_1, off_3);
    float t_5 = metal::clamp(along_1 + (off_3 * metal::tan(metal::mix(a_7, b_6, u_4))), 0.0f, far_1);
    float r_1 = metal::length(metal::mk_float2(t_5 - along_1, off_3));
    float s_11 = 1000.0f / l_4.resin.w;
    metal::float3 stays = metal::pow(l_4.resin.xyz, metal::mk_float3((t_5 + r_1) / 0.004f)) * metal::exp((-0.3f * s_11) * t_5);
    metal::float3 _e49 = lampHaze(l_4, eye_1, dir_3, far_1, u_4);
    return _e49 + ((l_4.light.xyz * stays) * (((((((MIST * l_4.reach.z) * l_4.reach.y) * s_11) * s_11) * (b_6 - a_7)) * r_1) / (((off_3 * 16.0f) * LAMP_PI) * LAMP_PI)));
}

static metal::float3 lampChip(
    Lamp l_5,
    metal::float3 eye_2,
    metal::float3 dir_4,
    float far_2
) {
    bool local_25 = {};
    bool local_26 = {};
    float along_2 = metal::dot(l_5.chip.xyz - eye_2, dir_4);
    if (!((along_2 < 0.0f))) {
        local_25 = along_2 > far_2;
    } else {
        local_25 = true;
    }
    bool _e15 = local_25;
    if (!(_e15)) {
        local_26 = metal::length((eye_2 + (dir_4 * along_2)) - l_5.chip.xyz) > l_5.chip.w;
    } else {
        local_26 = true;
    }
    bool _e29 = local_26;
    if (_e29) {
        return metal::mk_float3(0.0f);
    }
    metal::float3 _e33 = chipIntensity(l_5, -(dir_4));
    metal::float3 _e34 = resinLeaves(l_5, along_2);
    return (_e33 * _e34) / metal::mk_float3((LAMP_PI * l_5.chip.w) * l_5.chip.w);
}

static uint mixBits(
    uint seed
) {
    uint x = {};
    x = seed;
    uint _e2 = x;
    uint _e3 = x;
    x = (_e2 ^ (_e3 >> 16u)) * 2146121005u;
    uint _e9 = x;
    uint _e10 = x;
    x = (_e9 ^ (_e10 >> 15u)) * 2221713035u;
    uint _e16 = x;
    uint _e17 = x;
    return _e16 ^ (_e17 >> 16u);
}

static metal::float2 sequence2D(
    uint pixel,
    uint dim,
    uint index_1
) {
    uint seed_1 = pixel + (dim * 2654435769u);
    uint _e6 = mixBits(seed_1);
    uint _e9 = mixBits(seed_1 ^ 2246822507u);
    metal::uint2 rotation = metal::mk_uint2(_e6, _e9);
    metal::uint2 step = metal::mk_uint2(3242174889u, 2447445413u);
    metal::uint2 delta = metal::select(step, metal::mk_uint2(0u) - step, (rotation & metal::mk_uint2(1u)) != metal::mk_uint2(0u));
    return metal::to<metal::float2>((rotation + (index_1 * delta)) >> metal::mk_uint2(8u)) * 0.000000059604645f;
}

static float sequence1D(
    uint pixel_1,
    uint dim_1,
    uint index_2
) {
    uint j = {};
    uint _e6 = mixBits(pixel_1 + (dim_1 * 2654435769u));
    j = index_2 ^ ((index_2 >> 1u) & _e6);
    uint _e12 = j;
    uint _e13 = j;
    j = _e12 ^ ((_e13 >> 2u) & (_e6 >> 8u));
    uint _e20 = j;
    uint _e21 = j;
    j = _e20 ^ ((_e21 >> 4u) & (_e6 >> 16u));
    uint _e28 = j;
    return metal::to<float>((metal::reverse_bits(_e28) ^ _e6) >> 8u) * 0.000000059604645f;
}

static metal::float3 reconstructWorldPos(
    metal::float2 uv,
    float depth,
    constant PathTraceUniforms& uPt
) {
    metal::float4 ndc = metal::mk_float4((uv.x * 2.0f) - 1.0f, ((1.0f - uv.y) * 2.0f) - 1.0f, depth, 1.0f);
    metal::float4x4 _e18 = uPt.invViewProj;
    metal::float4 wp = _e18 * ndc;
    return wp.xyz / metal::mk_float3(wp.w);
}

static metal::float3 rotStudioY(
    metal::float3 v_3,
    float angle
) {
    float c_5 = metal::cos(angle);
    float s_12 = metal::sin(angle);
    return metal::mk_float3((c_5 * v_3.x) - (s_12 * v_3.z), v_3.y, (s_12 * v_3.x) + (c_5 * v_3.z));
}

static metal::float3x3 buildONB(
    metal::float3 n_1
) {
    metal::float3 refAxis = (metal::abs(n_1.x) < 0.9f) ? metal::mk_float3(1.0f, 0.0f, 0.0f) : metal::mk_float3(0.0f, 0.0f, 1.0f);
    metal::float3 t_6 = metal::normalize(metal::cross(refAxis, n_1));
    metal::float3 b_7 = metal::cross(n_1, t_6);
    return metal::float3x3(t_6, b_7, n_1);
}

static HitInfo traceScene(
    metal::float3 orig_3,
    metal::float3 dir_5,
    float tMin_1,
    float tMax_1,
    bool includeFloor,
    bool anyHit_2,
    thread uint& sought,
    device type_4 const& bvhNodes,
    device type_5 const& bvhTris,
    device type_5 const& bvhTriTail,
    constant PathTraceUniforms& uPt,
    metal::texture2d<float, metal::access::sample> tBoardTopLayers,
    metal::sampler sLinear,
    metal::texture2d<float, metal::access::sample> tBoardBotLayers,
    device type_12 const& bvhMats,
    metal::texture2d<float, metal::access::sample> tMarkings,
    thread metal::float3& shadowTint,
    constant _mslBufferSizes& _buffer_sizes
) {
    HitInfo best_1 = {};
    bool local_27 = {};
    bool local_28 = {};
    bool local_29 = {};
    bool local_30 = {};
    float tNear_1 = {};
    float tFar_1 = 1000000000000000000000000000000.0f;
    metal::float3 enter = metal::mk_float3(0.0f);
    bool local_31 = {};
    bool local_32 = {};
    bool local_33 = {};
    best_1.hit = false;
    best_1.t = tMax_1;
    best_1.triIdx = 0u;
    best_1.u = 0.0f;
    best_1.v = 0.0f;
    best_1.isFloor = false;
    best_1.cut = metal::mk_float3(0.0f);
    if (includeFloor) {
        float _e26 = uPt.bgParams.w;
        local_27 = metal::abs(_e26) < 0.5f;
    } else {
        local_27 = false;
    }
    bool _e31 = local_27;
    if (_e31) {
        local_28 = dir_5.y < -0.000001f;
    } else {
        local_28 = false;
    }
    bool _e38 = local_28;
    if (_e38) {
        float tf = -(orig_3.y) / dir_5.y;
        if (tf > tMin_1) {
            float _e47 = best_1.t;
            local_29 = tf < _e47;
        } else {
            local_29 = false;
        }
        bool _e50 = local_29;
        if (_e50) {
            metal::float3 pFloor = orig_3 + (dir_5 * tf);
            if (metal::abs(pFloor.x) < 1.5f) {
                local_30 = metal::abs(pFloor.z) < 1.5f;
            } else {
                local_30 = false;
            }
            bool _e64 = local_30;
            if (_e64) {
                best_1.hit = true;
                best_1.t = tf;
                best_1.isFloor = true;
            }
        }
    }
    float _e73 = uPt.screenInfo.w;
    uint numNodes = naga_f2u32(_e73);
    if (numNodes == 0u) {
        HitInfo _e77 = best_1;
        return _e77;
    }
    metal::float3 _e78 = safeInvDir(dir_5);
    float _e82 = uPt.clipMax.w;
    uint hidden_2 = naga_f2u32(_e82);
    tNear_1 = tMin_1;
    metal::float4 _e92 = uPt.clipMax;
    metal::float4 _e96 = uPt.clipMin;
    metal::bool3 cutAxes = _e92.xyz > _e96.xyz;
    if (metal::any(cutAxes)) {
        metal::float4 _e102 = uPt.clipMin;
        metal::float3 t0_1 = (_e102.xyz - orig_3) * _e78;
        metal::float4 _e108 = uPt.clipMax;
        metal::float3 t1_1 = (_e108.xyz - orig_3) * _e78;
        metal::float3 near_1 = metal::select(metal::mk_float3(-1000000000000000000000000000000.0f), metal::min(t0_1, t1_1), cutAxes);
        metal::float3 far_3 = metal::select(metal::mk_float3(1000000000000000000000000000000.0f), metal::max(t0_1, t1_1), cutAxes);
        float tIn = metal::max(near_1.x, metal::max(near_1.y, near_1.z));
        tFar_1 = metal::min(far_3.x, metal::min(far_3.y, far_3.z));
        if (tIn > tMin_1) {
            tNear_1 = tIn;
            metal::float3 axis = (near_1.x == tIn) ? metal::mk_float3(1.0f, 0.0f, 0.0f) : ((near_1.y == tIn) ? metal::mk_float3(0.0f, 1.0f, 0.0f) : metal::mk_float3(0.0f, 0.0f, 1.0f));
            enter = -(axis) * metal::sign(metal::dot(dir_5, axis));
        }
        float _e153 = tFar_1;
        float _e154 = tNear_1;
        if (_e153 <= _e154) {
            HitInfo _e156 = best_1;
            return _e156;
        }
    }
    metal::float3 _e160 = bvhNodes[0].bmin;
    metal::float3 _e164 = bvhNodes[0].bmax;
    float _e165 = tNear_1;
    float _e167 = best_1.t;
    float _e168 = tFar_1;
    float _e170 = intersectAabb(orig_3, _e78, _e160, _e164, _e165, metal::min(_e167, _e168));
    if (_e170 >= 100000000000000000000000000000.0f) {
        HitInfo _e173 = best_1;
        return _e173;
    }
    float _e174 = tNear_1;
    float _e175 = tFar_1;
    meet(best_1, orig_3, dir_5, _e174, _e175, hidden_2, anyHit_2, sought, bvhNodes, bvhTris, bvhTriTail, uPt, tBoardTopLayers, sLinear, tBoardBotLayers, bvhMats, tMarkings, shadowTint, _buffer_sizes);
    if (anyHit_2) {
        bool _e179 = best_1.hit;
        local_31 = _e179;
    } else {
        local_31 = false;
    }
    bool _e181 = local_31;
    if (_e181) {
        HitInfo _e182 = best_1;
        return _e182;
    }
    bool _e184 = best_1.hit;
    if (_e184) {
        bool _e188 = best_1.isFloor;
        local_32 = !(_e188);
    } else {
        local_32 = false;
    }
    bool _e191 = local_32;
    if (_e191) {
        metal::float3 _e194 = enter;
        metal::float3 _e195 = enter;
        local_33 = metal::dot(_e194, _e195) > 0.5f;
    } else {
        local_33 = false;
    }
    bool _e200 = local_33;
    if (_e200) {
        uint _e202 = best_1.triIdx;
        BvhTri _e203 = readTriangle(_e202, bvhTris, bvhTriTail, _buffer_sizes);
        metal::float3 g_1 = metal::cross(_e203.e1_, _e203.e2_);
        if ((metal::dot(g_1, dir_5) * metal::dot(g_1, (_e203.n0_ + _e203.n1_) + _e203.n2_)) > 0.0f) {
            float _e218 = tNear_1;
            best_1.t = _e218;
            metal::float3 _e220 = enter;
            best_1.cut = _e220;
        }
    }
    HitInfo _e221 = best_1;
    return _e221;
}

static metal::float3 panelEmission(
    StudioPanel sb,
    metal::float2 uv_1,
    float cosine
) {
    float r_2 = metal::max(0.0f, 1.0f - metal::length(uv_1));
    float scrim = 0.35f + ((0.9f * r_2) * r_2);
    float tangent = metal::sqrt(metal::max(0.0f, 1.0f - (cosine * cosine))) / metal::max(0.00001f, cosine);
    return sb.radiance.xyz * (scrim * metal::max(0.0f, 1.0f - (tangent * sb.center.w)));
}

static float reflectionCard(
    metal::float3 d_1,
    metal::float3 center,
    metal::float2 size
) {
    metal::float3 axis_1 = metal::normalize(center);
    float t_7 = metal::dot(axis_1, d_1);
    if (t_7 <= 0.2f) {
        return 0.0f;
    }
    metal::float3 right = metal::normalize(metal::mk_float3(axis_1.z, 0.0f, -(axis_1.x)));
    metal::float2 uv_4 = (metal::mk_float2(metal::dot(d_1, right), metal::dot(d_1, metal::cross(axis_1, right))) * ((2.0f * metal::length(center)) / t_7)) / size;
    return (1.0f - metal::smoothstep(1.0f, 1.14f, metal::max(metal::abs(uv_4.x), metal::abs(uv_4.y)))) * metal::max(0.45f, 1.0f - (0.28f * metal::dot(uv_4, uv_4)));
}

static metal::float3 studioDome(
    metal::float3 dir_6,
    constant PathTraceUniforms& uPt
) {
    bool local_34 = {};
    metal::float3 env = {};
    float _e4 = uPt.lightParams.z;
    if (_e4 > 0.5f) {
        float _e14 = uPt.lightParams.y;
        return metal::mk_float3(0.42f, 0.44f, 0.47f) * _e14;
    }
    float _e19 = uPt.studio.y;
    metal::float3 _e21 = rotStudioY(dir_6, -(_e19));
    metal::float3 d_4 = _e21 * metal::mk_float3(-1.0f, 1.0f, -1.0f);
    float y = d_4.y - 0.12f;
    if (metal::abs(d_4.x) > 0.65f) {
        local_34 = metal::abs(d_4.y) < 0.48f;
    } else {
        local_34 = false;
    }
    bool neg = local_34;
    env = metal::mk_float3(0.82f, 0.9f, 1.0f) * (neg ? 0.002f : (0.014f + (0.065f * metal::exp((-10.0f * y) * y))));
    metal::float3 _e58 = env;
    float _e70 = reflectionCard(d_4, metal::mk_float3(-16.0f, 16.0f, 10.0f), metal::mk_float2(18.0f, 22.0f));
    env = _e58 + (metal::mk_float3(1.4f, 1.344f, 1.26f) * _e70);
    metal::float3 _e73 = env;
    float _e85 = reflectionCard(d_4, metal::mk_float3(18.0f, 12.0f, -16.0f), metal::mk_float2(24.0f, 7.0f));
    env = _e73 + (metal::mk_float3(1.672f, 1.936f, 2.2f) * _e85);
    metal::float3 _e88 = env;
    float _e100 = reflectionCard(d_4, metal::mk_float3(-4.0f, 24.0f, -10.0f), metal::mk_float2(12.0f, 12.0f));
    env = _e88 + (metal::mk_float3(1.4399999f, 1.455f, 1.5f) * _e100);
    metal::float3 _e103 = env;
    float _e107 = uPt.lightParams.y;
    return _e103 * ((0.45f * _e107) / 0.6f);
}

static metal::float3 sampleHdriEnv(
    metal::float3 dir_7,
    constant PathTraceUniforms& uPt,
    metal::sampler sLinear,
    metal::texture2d<float, metal::access::sample> tHdri
) {
    float _e4 = uPt.studio.y;
    metal::float3 _e6 = rotStudioY(dir_7, -(_e4));
    metal::float3 d_5 = metal::normalize(_e6);
    float u_11 = metal::fract((metal::atan2(d_5.z, d_5.x) / 6.2831855f) + 0.5f);
    float v_7 = metal::clamp(metal::acos(metal::clamp(d_5.y, -1.0f, 1.0f)) / PI, 0.001f, 0.999f);
    metal::float4 _e30 = tHdri.sample(sLinear, metal::mk_float2(u_11, v_7), metal::level(0.0f));
    float _e35 = uPt.lightParams.y;
    return _e30.xyz * _e35;
}

static float roomPdf(
    metal::float3 dir_8,
    constant PathTraceUniforms& uPt,
    device type_17 const& envTable,
    constant _mslBufferSizes& _buffer_sizes
) {
    float _e3 = envTable[0];
    uint W = naga_f2u32(_e3);
    float _e7 = envTable[1];
    uint H = naga_f2u32(_e7);
    if (W == 0u) {
        return 0.0f;
    }
    float _e15 = uPt.studio.y;
    metal::float3 _e17 = rotStudioY(dir_8, -(_e15));
    metal::float3 d_6 = metal::normalize(_e17);
    uint x_1 = metal::min(naga_f2u32(metal::fract((metal::atan2(d_6.z, d_6.x) / 6.2831855f) + 0.5f) * metal::to<float>(W)), W - 1u);
    uint y_1 = metal::min(naga_f2u32((metal::acos(metal::clamp(d_6.y, -1.0f, 1.0f)) / PI) * metal::to<float>(H)), H - 1u);
    uint row_1 = (3u + H) + (y_1 * (W + 1u));
    float _e56 = envTable[3u + y_1];
    float _e61 = envTable[2u + y_1];
    float _e68 = envTable[(row_1 + x_1) + 1u];
    float _e72 = envTable[row_1 + x_1];
    float share_1 = (_e56 - _e61) * (_e68 - _e72);
    return ((share_1 * metal::to<float>(W)) * metal::to<float>(H)) / (19.73921f * metal::max(0.0001f, metal::sqrt(metal::max(0.0f, 1.0f - (d_6.y * d_6.y)))));
}

static metal::float2 shareAt(
    uint first,
    uint count,
    float u_5,
    device type_17 const& envTable,
    constant _mslBufferSizes& _buffer_sizes
) {
    uint lo = 0u;
    uint hi = {};
    hi = count;
    while(true) {
        uint _e6 = hi;
        uint _e7 = lo;
        if ((_e6 - _e7) > 1u) {
        } else {
            break;
        }
        {
            uint _e11 = lo;
            uint _e12 = hi;
            uint mid = (_e11 + _e12) >> 1u;
            float _e19 = envTable[first + mid];
            if (_e19 <= u_5) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
    }
    uint _e22 = lo;
    float a_8 = envTable[first + _e22];
    uint _e26 = lo;
    uint _e30 = lo;
    float _e35 = envTable[(first + _e30) + 1u];
    return metal::mk_float2(metal::to<float>(_e26), metal::clamp((u_5 - a_8) / metal::max(0.000000001f, _e35 - a_8), 0.0f, 0.9999f));
}

static metal::float3 sampleRoom(
    metal::float2 u_6,
    constant PathTraceUniforms& uPt,
    device type_17 const& envTable,
    constant _mslBufferSizes& _buffer_sizes
) {
    float _e3 = envTable[0];
    uint W_1 = naga_f2u32(_e3);
    float _e7 = envTable[1];
    uint H_1 = naga_f2u32(_e7);
    metal::float2 _e11 = shareAt(2u, H_1, u_6.x, envTable, _buffer_sizes);
    metal::float2 _e21 = shareAt((3u + H_1) + (naga_f2u32(_e11.x) * (W_1 + 1u)), W_1, u_6.y, envTable, _buffer_sizes);
    float theta = (PI * (_e11.x + _e11.y)) / metal::to<float>(H_1);
    float phi = 6.2831855f * (((_e21.x + _e21.y) / metal::to<float>(W_1)) - 0.5f);
    float _e49 = uPt.studio.y;
    metal::float3 _e50 = rotStudioY(metal::mk_float3(metal::sin(theta) * metal::cos(phi), metal::cos(theta), metal::sin(theta) * metal::sin(phi)), _e49);
    return _e50;
}

static float powerHeuristic(
    float a,
    float b
) {
    float a2_ = a * a;
    return a2_ / metal::max(0.000000000001f, a2_ + (b * b));
}

static metal::float3 environment(
    metal::float3 orig_4,
    metal::float3 dir_9,
    float bsdfPdf,
    float selection,
    metal::float3 lamp,
    constant PathTraceUniforms& uPt,
    metal::sampler sLinear,
    device type_17 const& envTable,
    metal::texture2d<float, metal::access::sample> tHdri,
    constant _mslBufferSizes& _buffer_sizes
) {
    metal::float3 result = {};
    int i_4 = 0;
    float _e8 = uPt.lightParams.w;
    if (_e8 > 0.5f) {
        metal::float3 _e11 = sampleHdriEnv(dir_9, uPt, sLinear, tHdri);
        float _e12 = roomPdf(dir_9, uPt, envTable, _buffer_sizes);
        float _e13 = powerHeuristic(bsdfPdf, _e12);
        return _e11 * _e13;
    }
    metal::float3 _e15 = studioDome(dir_9, uPt);
    result = _e15;
    bool loop_init_4 = true;
    while(true) {
        if (!loop_init_4) {
            int _e82 = i_4;
            i_4 = as_type<int>(as_type<uint>(_e82) + as_type<uint>(1));
        }
        loop_init_4 = false;
        int _e19 = i_4;
        if (_e19 < 4) {
        } else {
            break;
        }
        {
            int _e24 = i_4;
            StudioPanel sb_1 = uPt.panels.inner[_e24];
            float cosine_1 = -(metal::dot(dir_9, sb_1.normal.xyz));
            if (cosine_1 <= 0.0001f) {
                continue;
            }
            float t_8 = metal::dot(orig_4 - sb_1.center.xyz, sb_1.normal.xyz) / cosine_1;
            if (t_8 <= 0.0f) {
                continue;
            }
            metal::float3 q_7 = (orig_4 + (dir_9 * t_8)) - sb_1.center.xyz;
            metal::float2 uv_5 = metal::mk_float2(metal::dot(q_7, sb_1.right.xyz) / sb_1.right.w, metal::dot(q_7, sb_1.up.xyz) / sb_1.up.w);
            if (metal::max(metal::abs(uv_5.x), metal::abs(uv_5.y)) <= 1.0f) {
                float pdf_1 = (t_8 * t_8) / metal::max(0.00000001f, sb_1.normal.w * cosine_1);
                metal::float3 _e74 = result;
                metal::float3 _e75 = panelEmission(sb_1, uv_5, cosine_1);
                float _e78 = powerHeuristic(bsdfPdf, pdf_1 * selection);
                result = _e74 + ((lamp * _e75) * _e78);
            }
        }
    }
    metal::float3 _e84 = result;
    return _e84;
}

static float ggxEnergy(
    float alpha,
    float nv
) {
    float t_9 = nv / (nv + alpha);
    metal::float4 basis = metal::mk_float4(1.0f, t_9, t_9 * t_9, (t_9 * t_9) * t_9);
    metal::float4 loss = metal::mk_float4(0.07346f, -0.41386f, 2.73212f, -2.43561f) + (alpha * (metal::mk_float4(-0.18107f, 0.11451f, 0.69862f, -2.57781f) + (alpha * (metal::mk_float4(0.18501f, 5.43337f, -12.37942f, 21.93563f) + (alpha * metal::mk_float4(-0.05309f, -2.23232f, 4.9889f, -9.67176f))))));
    return metal::clamp(1.0f - ((1.0f - t_9) * metal::dot(basis, loss)), 0.3f, 1.0f);
}

static metal::float3 fresnelSchlick(
    metal::float3 f0_,
    float cosTheta
) {
    float x_2 = metal::clamp(1.0f - cosTheta, 0.0f, 1.0f);
    float x2_ = x_2 * x_2;
    return f0_ + ((metal::mk_float3(1.0f) - f0_) * ((x2_ * x2_) * x_2));
}

static metal::float3 metalDip(
    metal::float3 f0_1,
    float cosTheta_1,
    float metal_1
) {
    float top = metal::max(f0_1.x, metal::max(f0_1.y, f0_1.z));
    float coloured = metal::smoothstep(0.2f, 0.45f, (top - metal::min(f0_1.x, metal::min(f0_1.y, f0_1.z))) / metal::max(top, 0.0001f));
    float kept = metal::mix(metal::min(0.59f + (0.34f * top), 0.92f), 0.97f, coloured);
    float x_3 = metal::clamp(1.0f - cosTheta_1, 0.0f, 1.0f);
    float x2_1 = x_3 * x_3;
    return (f0_1 + ((metal::mk_float3(1.0f) - f0_1) * 0.4627f)) * (((((((1.0f - kept) * metal_1) * 17.651f) * (1.0f - x_3)) * x2_1) * x2_1) * x2_1);
}

static float underCoat(
    float cosTheta_2,
    float coat
) {
    return metal::mix(cosTheta_2, metal::sqrt(1.0f - ((1.0f - metal::min(1.0f, cosTheta_2 * cosTheta_2)) / 2.25f)), metal::clamp(coat, 0.0f, 1.0f));
}

static float D_GGX_Aniso(
    float hx,
    float hy,
    float hz,
    float ax,
    float ay
) {
    float a2_1 = ax * ay;
    float d_7 = (((hx * hx) / (ax * ax)) + ((hy * hy) / (ay * ay))) + (hz * hz);
    return 1.0f / metal::max(0.0000001f, ((PI * a2_1) * d_7) * d_7);
}

static float G1_GGX_Aniso(
    float vx,
    float vy,
    float vz,
    float ax_1,
    float ay_1
) {
    float l_9 = metal::sqrt(1.0f + ((((vx * ax_1) * (vx * ax_1)) + ((vy * ay_1) * (vy * ay_1))) / metal::max(0.0000001f, vz * vz)));
    return 2.0f / (1.0f + l_9);
}

static metal::float3 sampleGGX_VNDF(
    metal::float3 vLoc,
    float ax_2,
    float ay_2,
    float u1_,
    float u2_
) {
    float p2_ = {};
    metal::float3 vh = metal::normalize(metal::mk_float3(ax_2 * vLoc.x, ay_2 * vLoc.y, vLoc.z));
    float lensq = (vh.x * vh.x) + (vh.y * vh.y);
    metal::float3 t1_2 = (lensq > 0.0000001f) ? (metal::mk_float3(-(vh.y), vh.x, 0.0f) * metal::rsqrt(lensq)) : metal::mk_float3(1.0f, 0.0f, 0.0f);
    metal::float3 t2_ = metal::cross(vh, t1_2);
    float r_3 = metal::sqrt(metal::clamp(u1_, 0.0f, 0.999999f));
    float phi_1 = 6.2831855f * u2_;
    float p1_ = r_3 * metal::cos(phi_1);
    p2_ = r_3 * metal::sin(phi_1);
    float s_13 = 0.5f * (1.0f + vh.z);
    float _e59 = p2_;
    p2_ = ((1.0f - s_13) * metal::sqrt(metal::max(0.0f, 1.0f - (p1_ * p1_)))) + (s_13 * _e59);
    float _e63 = p2_;
    float _e69 = p2_;
    float _e70 = p2_;
    metal::float3 nh = ((p1_ * t1_2) + (_e63 * t2_)) + (metal::sqrt(metal::max(0.0f, (1.0f - (p1_ * p1_)) - (_e69 * _e70))) * vh);
    return metal::normalize(metal::mk_float3(ax_2 * nh.x, ay_2 * nh.y, metal::max(0.001f, nh.z)));
}

static metal::float3 sampleCosineHemisphere(
    float u1_1,
    float u2_1
) {
    float r_4 = metal::sqrt(metal::clamp(u1_1, 0.0f, 0.999999f));
    float phi_2 = 6.2831855f * u2_1;
    return metal::mk_float3(r_4 * metal::cos(phi_2), r_4 * metal::sin(phi_2), metal::sqrt(metal::max(0.0f, 1.0f - u1_1)));
}

static metal::float3 computeLobeWeights(
    Surface s,
    float nv_1
) {
    metal::float3 f0_2 = metal::mix(metal::mk_float3((0.16f * s.reflectance) * s.reflectance), s.albedo, s.metal_);
    float _e14 = underCoat(nv_1, s.clearCoat * s.metal_);
    metal::float3 _e15 = fresnelSchlick(f0_2, _e14);
    float specF = metal::dot(_e15, metal::mk_float3(0.3333f));
    float coatF = s.clearCoat * (0.04f + (0.96f * metal::pow(metal::max(0.0f, 1.0f - nv_1), 5.0f)));
    float diffW = ((1.0f - s.metal_) * (1.0f - coatF)) * metal::max(0.08f, metal::dot(s.albedo, metal::mk_float3(0.2126f, 0.7152f, 0.0722f)));
    float specW = metal::max(0.06f, specF * (1.0f - coatF));
    float coatW = coatF * 1.4f;
    float sum = metal::max(0.00001f, (diffW + specW) + coatW);
    return metal::mk_float3(diffW / sum, specW / sum, coatW / sum);
}

static BsdfEval evalBsdf(
    Surface s_1,
    metal::float3 V,
    metal::float3 L
) {
    BsdfEval out_1 = {};
    bool local_35 = {};
    float roughT = {};
    float roughB = {};
    float coatBrdf = 0.0f;
    float coatPdf = 0.0f;
    float coatAtten = 1.0f;
    bool local_36 = {};
    out_1.f = metal::mk_float3(0.0f);
    out_1.lamp = metal::mk_float3(0.0f);
    out_1.pdf = 0.0f;
    float nl = metal::dot(s_1.N, L);
    float nv_2 = metal::dot(s_1.N, V);
    if (!((nl <= 0.00001f))) {
        local_35 = nv_2 <= 0.00001f;
    } else {
        local_35 = true;
    }
    bool _e24 = local_35;
    if (_e24) {
        BsdfEval _e25 = out_1;
        return _e25;
    }
    metal::float3 H_2 = metal::normalize(V + L);
    float nh_1 = metal::max(0.00001f, metal::dot(s_1.N, H_2));
    float vh_1 = metal::max(0.00001f, metal::dot(V, H_2));
    roughT = metal::max(0.045f, s_1.rough);
    float _e39 = roughT;
    roughB = _e39;
    if (metal::abs(s_1.aniso) > 0.01f) {
        float aspect = metal::sqrt(1.0f - (0.9f * metal::clamp(s_1.aniso, -0.9f, 0.9f)));
        float _e54 = roughT;
        roughT = metal::clamp(_e54 / metal::sqrt(aspect), 0.035f, 0.98f);
        float _e60 = roughB;
        roughB = metal::clamp(_e60 * metal::sqrt(aspect), 0.035f, 0.98f);
    }
    float _e66 = roughT;
    float _e67 = roughT;
    float ax_3 = _e66 * _e67;
    float _e69 = roughB;
    float _e70 = roughB;
    float ay_3 = _e69 * _e70;
    float meanA = metal::sqrt(ax_3 * ay_3);
    metal::float3 vLoc_1 = metal::mk_float3(metal::dot(V, s_1.T), metal::dot(V, s_1.B), nv_2);
    metal::float3 lLoc = metal::mk_float3(metal::dot(L, s_1.T), metal::dot(L, s_1.B), nl);
    metal::float3 hLoc = metal::mk_float3(metal::dot(H_2, s_1.T), metal::dot(H_2, s_1.B), nh_1);
    metal::float3 f0_3 = metal::mix(metal::mk_float3((0.16f * s_1.reflectance) * s_1.reflectance), s_1.albedo, s_1.metal_);
    float _e101 = underCoat(vh_1, s_1.clearCoat * s_1.metal_);
    metal::float3 _e104 = fresnelSchlick(f0_3, _e101);
    metal::float3 _e106 = metalDip(f0_3, _e101, s_1.metal_);
    metal::float3 F = metal::max(metal::mk_float3(0.0f), _e104 - _e106);
    float _e112 = D_GGX_Aniso(hLoc.x, hLoc.y, hLoc.z, ax_3, ay_3);
    float _e116 = G1_GGX_Aniso(vLoc_1.x, vLoc_1.y, vLoc_1.z, ax_3, ay_3);
    float _e120 = G1_GGX_Aniso(lLoc.x, lLoc.y, lLoc.z, ax_3, ay_3);
    float G = (_e116 * _e120) / metal::max(0.000001f, (_e116 + _e120) - (_e116 * _e120));
    float _e128 = ggxEnergy(meanA, nv_2);
    metal::float3 multiComp = metal::mk_float3(1.0f) + (f0_3 * ((1.0f / _e128) - 1.0f));
    metal::float3 specBrdf = (((_e112 * G) * F) * multiComp) / metal::mk_float3(metal::max(0.000001f, (4.0f * nv_2) * nl));
    if (s_1.clearCoat > 0.01f) {
        float cnl = metal::dot(s_1.coatN, L);
        float cnv = metal::dot(s_1.coatN, V);
        if (cnl > 0.00001f) {
            local_36 = cnv > 0.00001f;
        } else {
            local_36 = false;
        }
        bool _e167 = local_36;
        if (_e167) {
            float cnh = metal::max(0.00001f, metal::dot(s_1.coatN, H_2));
            float ca = metal::max(0.035f, s_1.coatRough) * metal::max(0.035f, s_1.coatRough);
            float ca2_ = ca * ca;
            float cd = ((cnh * cnh) * (ca2_ - 1.0f)) + 1.0f;
            float Dc = ca2_ / metal::max(0.00000000000001f, (PI * cd) * cd);
            float Fc = s_1.clearCoat * (0.04f + (0.96f * metal::pow(metal::max(0.0f, 1.0f - vh_1), 5.0f)));
            float Gvc = 2.0f / (1.0f + metal::sqrt(1.0f + ((ca2_ * (1.0f - (cnv * cnv))) / metal::max(0.000001f, cnv * cnv))));
            float Glc = 2.0f / (1.0f + metal::sqrt(1.0f + ((ca2_ * (1.0f - (cnl * cnl))) / metal::max(0.000001f, cnl * cnl))));
            coatBrdf = (((Dc * Gvc) * Glc) * Fc) / metal::max(0.000001f, (4.0f * cnv) * cnl);
            coatPdf = ((Dc * Gvc) * vh_1) / metal::max(0.000001f, (4.0f * cnv) * vh_1);
            float inward = 1.0f - (s_1.clearCoat * (0.04f + (0.96f * metal::pow(metal::max(0.0f, 1.0f - cnl), 5.0f))));
            float outward = 1.0f - (s_1.clearCoat * (0.04f + (0.96f * metal::pow(metal::max(0.0f, 1.0f - cnv), 5.0f))));
            coatAtten = inward * outward;
        }
    }
    metal::float3 diffBrdf = (s_1.albedo * ((1.0f - s_1.metal_) * INV_PI)) * (metal::mk_float3(1.0f) - F);
    float _e292 = coatAtten;
    float _e294 = coatBrdf;
    metal::float3 totalBrdf = ((diffBrdf + specBrdf) * _e292) + metal::mk_float3(_e294);
    metal::float3 _e297 = computeLobeWeights(s_1, nv_2);
    float diffPdf = nl * INV_PI;
    float specPdf = (_e112 * _e116) / metal::max(0.000001f, 4.0f * nv_2);
    out_1.f = totalBrdf * nl;
    metal::float3 _e310 = out_1.f;
    out_1.lamp = _e310;
    if (s_1.role < 2) {
        float _e321 = coatAtten;
        float _e323 = coatBrdf;
        out_1.lamp = (((diffBrdf + (specBrdf * metal::mix(LAMP_GLARE, 1.0f, s_1.metal_))) * _e321) + metal::mk_float3(_e323 * LAMP_GLARE)) * nl;
    }
    float _e336 = coatPdf;
    out_1.pdf = ((_e297.x * diffPdf) + (_e297.y * specPdf)) + (_e297.z * _e336);
    BsdfEval _e339 = out_1;
    return _e339;
}

static float walkRandom(
    thread uint& walkSeed
) {
    uint _e2 = walkSeed;
    uint _e5 = mixBits(_e2 + 2654435769u);
    walkSeed = _e5;
    uint _e7 = walkSeed;
    return metal::to<float>(_e7 >> 8u) * 0.000000059604645f;
}

static float worthALook(
    metal::float3 much,
    thread uint& walkSeed
) {
    float most = metal::max(much.x, metal::max(much.y, much.z));
    if (most >= WORTH_A_LOOK) {
        return 1.0f;
    }
    float _e9 = walkRandom(walkSeed);
    if ((_e9 * WORTH_A_LOOK) >= most) {
        return 0.0f;
    }
    return WORTH_A_LOOK / most;
}

static metal::float3 evalSoftboxNEE(
    Surface s_2,
    metal::float3 V_1,
    int sbIdx,
    float u1_2,
    float u2_2,
    float misScale,
    metal::float3 through,
    thread uint& sought,
    device type_4 const& bvhNodes,
    device type_5 const& bvhTris,
    device type_5 const& bvhTriTail,
    constant PathTraceUniforms& uPt,
    metal::texture2d<float, metal::access::sample> tBoardTopLayers,
    metal::sampler sLinear,
    metal::texture2d<float, metal::access::sample> tBoardBotLayers,
    device type_12 const& bvhMats,
    metal::texture2d<float, metal::access::sample> tMarkings,
    thread metal::float3& shadowTint,
    thread uint& walkSeed,
    constant _mslBufferSizes& _buffer_sizes
) {
    bool local_37 = {};
    StudioPanel sb_2 = uPt.panels.inner[sbIdx];
    float su = (u1_2 * 2.0f) - 1.0f;
    float sv = (u2_2 * 2.0f) - 1.0f;
    metal::float3 lightP = (sb_2.center.xyz + (sb_2.right.xyz * (su * sb_2.right.w))) + (sb_2.up.xyz * (sv * sb_2.up.w));
    metal::float3 toLight = lightP - s_2.pos;
    float dist2_ = metal::dot(toLight, toLight);
    float dist = metal::sqrt(dist2_);
    metal::float3 L_1 = toLight / metal::mk_float3(metal::max(0.000001f, dist));
    float nl_1 = metal::dot(s_2.N, L_1);
    float cosEmit = metal::dot(-(L_1), sb_2.normal.xyz);
    if (!((nl_1 <= 0.00001f))) {
        local_37 = cosEmit <= 0.0001f;
    } else {
        local_37 = true;
    }
    bool _e57 = local_37;
    if (_e57) {
        return metal::mk_float3(0.0f);
    }
    metal::float3 _e61 = panelEmission(sb_2, metal::mk_float2(su, sv), cosEmit);
    if (metal::all(_e61 <= metal::mk_float3(0.0f))) {
        return metal::mk_float3(0.0f);
    }
    float area = sb_2.normal.w;
    float lightPdf = dist2_ / metal::max(0.00000001f, area * cosEmit);
    BsdfEval _e74 = evalBsdf(s_2, V_1, L_1);
    float _e77 = powerHeuristic(lightPdf * misScale, _e74.pdf);
    metal::float3 light_1 = (_e74.lamp * _e61) * (_e77 / metal::max(0.00000001f, lightPdf));
    float _e85 = worthALook(light_1 * through, walkSeed);
    if (_e85 == 0.0f) {
        return metal::mk_float3(0.0f);
    }
    shadowTint = metal::mk_float3(1.0f);
    HitInfo _e103 = traceScene(s_2.pos + (s_2.N * 0.00002f), L_1, 0.00001f, dist - 0.0002f, false, true, sought, bvhNodes, bvhTris, bvhTriTail, uPt, tBoardTopLayers, sLinear, tBoardBotLayers, bvhMats, tMarkings, shadowTint, _buffer_sizes);
    if (_e103.hit) {
        return metal::mk_float3(0.0f);
    }
    metal::float3 _e108 = shadowTint;
    return (light_1 * _e108) * _e85;
}

static float lampCap(
    Lamp l_6,
    metal::float3 p_6
) {
    float q_8 = l_6.body.w / metal::max(metal::distance(p_6, l_6.body.xyz), l_6.body.w);
    return (q_8 * q_8) / (1.0f + metal::sqrt(1.0f - (q_8 * q_8)));
}

static float lampShare(
    Lamp l_7,
    Surface s_3
) {
    metal::float3 q_9 = l_7.body.xyz - s_3.pos;
    float d2_ = metal::max(metal::dot(q_9, q_9), l_7.body.w * l_7.body.w);
    metal::float3 w_3 = q_9 * metal::rsqrt(metal::max(metal::dot(q_9, q_9), 0.000000000001f));
    metal::float3 _e19 = lampIntensity(l_7, -(w_3));
    return (metal::dot(_e19, metal::mk_float3(0.2126f, 0.7152f, 0.0722f)) / d2_) * metal::max(0.02f, metal::dot(s_3.N, w_3) + (l_7.body.w * metal::rsqrt(d2_)));
}

static float lampPdf(
    Surface s_4,
    uint met,
    device Lamps const& lamps,
    constant _mslBufferSizes& _buffer_sizes
) {
    float all_1 = 0.0f;
    uint i_5 = 0u;
    bool loop_init_5 = true;
    while(true) {
        if (!loop_init_5) {
            uint _e22 = i_5;
            i_5 = _e22 + 1u;
        }
        loop_init_5 = false;
        uint _e6 = i_5;
        uint _e9 = lamps.count;
        if (_e6 < metal::min(_e9, MOST_LAMPS)) {
        } else {
            break;
        }
        {
            float _e13 = all_1;
            uint _e16 = i_5;
            Lamp _e18 = lamps.lamp[_e16];
            float _e19 = lampShare(_e18, s_4);
            all_1 = _e13 + _e19;
        }
    }
    Lamp _e27 = lamps.lamp[met];
    float _e28 = lampShare(_e27, s_4);
    float _e29 = all_1;
    Lamp _e37 = lamps.lamp[met];
    float _e39 = lampCap(_e37, s_4.pos);
    return (_e28 / metal::max(_e29, 0.00000000000000000001f)) / (6.2831855f * _e39);
}

static metal::float3 lampNEE(
    Surface s_5,
    metal::float3 V_2,
    float pick,
    metal::float2 u_7,
    metal::float3 through_1,
    thread uint& sought,
    device type_4 const& bvhNodes,
    device type_5 const& bvhTris,
    device type_5 const& bvhTriTail,
    constant PathTraceUniforms& uPt,
    metal::texture2d<float, metal::access::sample> tBoardTopLayers,
    metal::sampler sLinear,
    metal::texture2d<float, metal::access::sample> tBoardBotLayers,
    device type_12 const& bvhMats,
    metal::texture2d<float, metal::access::sample> tMarkings,
    thread metal::float3& shadowTint,
    device Lamps const& lamps,
    thread uint& walkSeed,
    constant _mslBufferSizes& _buffer_sizes
) {
    float all_2 = 0.0f;
    float share = 0.0f;
    uint k_3 = 0u;
    float left_1 = {};
    uint i_6 = 0u;
    bool local_38 = {};
    left_1 = pick;
    bool loop_init_6 = true;
    while(true) {
        if (!loop_init_6) {
            uint _e44 = i_6;
            i_6 = _e44 + 1u;
        }
        loop_init_6 = false;
        uint _e14 = i_6;
        uint _e17 = lamps.count;
        if (_e14 < metal::min(_e17, MOST_LAMPS)) {
        } else {
            break;
        }
        {
            uint _e23 = i_6;
            Lamp _e25 = lamps.lamp[_e23];
            float _e26 = lampShare(_e25, s_5);
            if (_e26 <= 0.0f) {
                continue;
            }
            float _e29 = all_2;
            all_2 = _e29 + _e26;
            float _e31 = all_2;
            float chance = _e26 / _e31;
            float _e33 = left_1;
            if (_e33 < chance) {
                uint _e35 = i_6;
                k_3 = _e35;
                share = _e26;
                float _e36 = left_1;
                left_1 = _e36 / chance;
            } else {
                float _e38 = left_1;
                left_1 = (_e38 - chance) / (1.0f - chance);
            }
        }
    }
    float _e46 = all_2;
    if (_e46 <= 0.0000001f) {
        return metal::mk_float3(0.0f);
    }
    uint _e53 = k_3;
    Lamp l_10 = lamps.lamp[_e53];
    float _e56 = share;
    float _e57 = all_2;
    float chosen = _e56 / _e57;
    metal::float3 q_10 = l_10.body.xyz - s_5.pos;
    float d_8 = metal::length(q_10);
    metal::float3 w_4 = q_10 / metal::mk_float3(metal::max(d_8, 0.000000001f));
    float _e69 = lampCap(l_10, s_5.pos);
    float down_1 = u_7.x * _e69;
    float r_5 = metal::sqrt(down_1 * (2.0f - down_1));
    metal::float3x3 _e76 = buildONB(w_4);
    metal::float3 L_2 = ((_e76[0] * (r_5 * metal::cos(6.2831855f * u_7.y))) + (_e76[1] * (r_5 * metal::sin(6.2831855f * u_7.y)))) + (w_4 * (1.0f - down_1));
    if (metal::dot(s_5.N, L_2) <= 0.0001f) {
        return metal::mk_float3(0.0f);
    }
    BsdfEval _e102 = evalBsdf(s_5, V_2, L_2);
    metal::float3 _e104 = lampIntensity(l_10, -(w_4));
    metal::float3 much_1 = _e104 / metal::mk_float3(metal::max(d_8 * d_8, l_10.body.w * l_10.body.w));
    float _e120 = powerHeuristic(chosen / (6.2831855f * _e69), _e102.pdf);
    metal::float3 light_2 = (_e102.f * much_1) * (_e120 / chosen);
    float _e124 = worthALook(light_2 * through_1, walkSeed);
    if (_e124 == 0.0f) {
        return metal::mk_float3(0.0f);
    }
    shadowTint = metal::mk_float3(1.0f);
    if (d_8 > (l_10.body.w * 1.1f)) {
        HitInfo _e152 = traceScene(s_5.pos + (s_5.N * 0.00002f), L_2, 0.00001f, d_8 - (l_10.body.w * 1.05f), false, true, sought, bvhNodes, bvhTris, bvhTriTail, uPt, tBoardTopLayers, sLinear, tBoardBotLayers, bvhMats, tMarkings, shadowTint, _buffer_sizes);
        local_38 = _e152.hit;
    } else {
        local_38 = false;
    }
    bool _e155 = local_38;
    if (_e155) {
        return metal::mk_float3(0.0f);
    }
    metal::float3 _e159 = shadowTint;
    return (light_2 * _e159) * _e124;
}

static metal::float3 evalRoomNEE(
    Surface s_6,
    metal::float3 V_3,
    metal::float2 u_8,
    thread uint& sought,
    device type_4 const& bvhNodes,
    device type_5 const& bvhTris,
    device type_5 const& bvhTriTail,
    constant PathTraceUniforms& uPt,
    metal::texture2d<float, metal::access::sample> tBoardTopLayers,
    metal::sampler sLinear,
    metal::texture2d<float, metal::access::sample> tBoardBotLayers,
    device type_12 const& bvhMats,
    metal::texture2d<float, metal::access::sample> tMarkings,
    thread metal::float3& shadowTint,
    device type_17 const& envTable,
    metal::texture2d<float, metal::access::sample> tHdri,
    constant _mslBufferSizes& _buffer_sizes
) {
    bool local_39 = {};
    float _e5 = envTable[0];
    if (_e5 < 1.0f) {
        return metal::mk_float3(0.0f);
    }
    metal::float3 _e10 = sampleRoom(u_8, uPt, envTable, _buffer_sizes);
    if (metal::dot(s_6.N, _e10) <= 0.0001f) {
        return metal::mk_float3(0.0f);
    }
    float _e17 = roomPdf(_e10, uPt, envTable, _buffer_sizes);
    BsdfEval _e18 = evalBsdf(s_6, V_3, _e10);
    if (!((_e17 <= 0.0000001f))) {
        local_39 = _e18.pdf <= 0.0f;
    } else {
        local_39 = true;
    }
    bool _e28 = local_39;
    if (_e28) {
        return metal::mk_float3(0.0f);
    }
    shadowTint = metal::mk_float3(1.0f);
    HitInfo _e45 = traceScene(s_6.pos + (s_6.N * 0.00002f), _e10, 0.00001f, 100.0f, s_6.role != 5, true, sought, bvhNodes, bvhTris, bvhTriTail, uPt, tBoardTopLayers, sLinear, tBoardBotLayers, bvhMats, tMarkings, shadowTint, _buffer_sizes);
    if (_e45.hit) {
        return metal::mk_float3(0.0f);
    }
    metal::float3 _e50 = sampleHdriEnv(_e10, uPt, sLinear, tHdri);
    metal::float3 _e53 = shadowTint;
    float _e56 = powerHeuristic(_e17, _e18.pdf);
    return ((_e18.f * _e50) * _e53) * (_e56 / _e17);
}

static Surface buildHitSurface(
    HitInfo hit,
    metal::float3 rayOrig,
    metal::float3 rayDir,
    device type_5 const& bvhTris,
    device type_5 const& bvhTriTail,
    constant PathTraceUniforms& uPt,
    metal::sampler sLinear,
    device type_12 const& bvhMats,
    metal::texture2d<float, metal::access::sample> tMarkings,
    constant Fields& uFields,
    device type_17 const& fieldAt,
    thread metal::float3& stepAcross,
    thread metal::float3& stepDown,
    thread float& copperHere,
    metal::texture2d<float, metal::access::sample> tBoardTopBC,
    metal::texture2d<float, metal::access::sample> tBoardBotBC,
    metal::texture2d<float, metal::access::sample> tBoardTopSurface,
    metal::texture2d<float, metal::access::sample> tBoardBotSurface,
    constant _mslBufferSizes& _buffer_sizes
) {
    Surface s_7 = {};
    bool local_40 = {};
    metal::float3 N = {};
    bool local_41 = {};
    metal::float3 bc = {};
    metal::float4 surface = {};
    s_7.pos = rayOrig + (rayDir * hit.t);
    if (hit.isFloor) {
        s_7.N = metal::mk_float3(0.0f, 1.0f, 0.0f);
        s_7.T = metal::mk_float3(1.0f, 0.0f, 0.0f);
        s_7.B = metal::mk_float3(0.0f, 0.0f, 1.0f);
        metal::float3 _e26 = s_7.N;
        s_7.coatN = _e26;
        float _e30 = uPt.lightParams.z;
        bool isLight = _e30 > 0.5f;
        metal::float4 _e40 = uPt.floorInfo;
        s_7.albedo = isLight ? _e40.xyz : metal::mk_float3(0.012f, 0.013f, 0.015f);
        s_7.metal_ = 0.0f;
        s_7.rough = isLight ? 0.62f : 0.56f;
        s_7.clearCoat = 0.0f;
        s_7.coatRough = 0.5f;
        s_7.aniso = 0.0f;
        s_7.reflectance = 0.35f;
        if (!(isLight)) {
            float _e63 = uPt.floorInfo.w;
            local_40 = _e63 < 0.5f;
        } else {
            local_40 = false;
        }
        bool _e67 = local_40;
        if (_e67) {
            metal::float3 _e69 = s_7.pos;
            float _e75 = uPt.studio.x;
            float r_6 = metal::length(_e69.xz) / _e75;
            float x_4 = metal::clamp((r_6 - 0.42f) / 0.73f, 0.0f, 1.0f);
            float f_3 = 1.0f - (((x_4 * x_4) * x_4) * ((x_4 * ((6.0f * x_4) - 15.0f)) + 10.0f));
            metal::float4 _e103 = uPt.floorInfo;
            s_7.albedo = metal::mix(metal::mk_float3(0.0005f, 0.0006f, 0.0009f), _e103.xyz, f_3);
            s_7.rough = metal::mix(0.94f, 0.3f, f_3);
            s_7.reflectance = metal::sqrt(0.13f * f_3);
        }
        s_7.role = 5;
        Surface _e116 = s_7;
        return _e116;
    }
    BvhTri _e118 = readTriangle(hit.triIdx, bvhTris, bvhTriTail, _buffer_sizes);
    BvhMat mat_1 = bvhMats[_e118.matIdx];
    float w_5 = (1.0f - hit.u) - hit.v;
    N = metal::normalize(((_e118.n0_ * w_5) + (_e118.n1_ * hit.u)) + (_e118.n2_ * hit.v));
    metal::float3 _e140 = N;
    if (metal::dot(_e140, rayDir) > 0.0f) {
        metal::float3 _e144 = N;
        N = -(_e144);
    }
    metal::float3 _e146 = N;
    metal::float3x3 _e147 = buildONB(_e146);
    metal::float3 _e149 = N;
    s_7.N = _e149;
    s_7.T = _e147[0];
    s_7.B = _e147[1];
    metal::float3 _e155 = N;
    s_7.coatN = _e155;
    s_7.role = metal::to<int>(_e118.role);
    if (!((_e118.role == 0u))) {
        local_41 = _e118.role == 1u;
    } else {
        local_41 = true;
    }
    bool _e169 = local_41;
    if (_e169) {
        metal::float2 uv_6 = metal::mk_float2(((_e118.u0_ * w_5) + (_e118.u1_ * hit.u)) + (_e118.u2_ * hit.v), ((_e118.v0_uv * w_5) + (_e118.v1_uv * hit.u)) + (_e118.v2_uv * hit.v));
        if (_e118.role == 0u) {
            metal::float4 _e199 = tBoardTopBC.sample(sLinear, uv_6, metal::level(1.0f));
            bc = _e199.xyz;
            metal::float4 _e204 = tBoardTopSurface.sample(sLinear, uv_6, metal::level(1.0f));
            surface = _e204;
        } else {
            metal::float4 _e208 = tBoardBotBC.sample(sLinear, uv_6, metal::level(1.0f));
            bc = _e208.xyz;
            metal::float4 _e213 = tBoardBotSurface.sample(sLinear, uv_6, metal::level(1.0f));
            surface = _e213;
        }
        metal::float3 _e215 = bc;
        metal::float3 _e216 = bc;
        metal::float4 _e219 = uPt.matTint;
        float _e223 = surface.y;
        float _e232 = uPt.matTint.w;
        s_7.albedo = metal::mix(_e215, _e216 * _e219.xyz, (1.0f - metal::smoothstep(0.7f, 1.0f, _e223)) * _e232);
        float _e237 = surface.x;
        s_7.rough = metal::clamp(_e237, 0.06f, 0.98f);
        float _e243 = surface.y;
        s_7.metal_ = _e243;
        float _e246 = surface.z;
        s_7.clearCoat = _e246;
        float _e249 = surface.w;
        s_7.coatRough = metal::clamp(_e249, 0.06f, 0.6f);
        s_7.aniso = 0.0f;
        s_7.reflectance = 0.3436f;
        float _e260 = uPt.clipMin.w;
        if (_e260 > 0.5f) {
            s_7.albedo = metal::mk_float3(0.9f, 0.39f, 0.14f);
            s_7.rough = 0.22f;
            s_7.metal_ = 1.0f;
            s_7.clearCoat = 0.0f;
        }
    } else {
        s_7.albedo = mat_1.baseColor.xyz;
        if (_e118.clear > 1.5f) {
            metal::float3 _e281 = s_7.albedo;
            metal::float4 _e284 = markingAt(_e118, hit.u, hit.v, sLinear, tMarkings);
            s_7.albedo = _e281 * _e284.xyz;
        }
        s_7.metal_ = mat_1.metallic;
        s_7.rough = metal::clamp(mat_1.roughness, 0.08f, 0.96f);
        s_7.clearCoat = mat_1.clearcoat;
        s_7.coatRough = metal::clamp(mat_1.clearcoatRoughness, 0.08f, 0.6f);
        s_7.aniso = mat_1.anisotropy;
        s_7.reflectance = 0.5f;
    }
    if (metal::dot(hit.cut, hit.cut) > 0.5f) {
        s_7.N = hit.cut;
        s_7.T = (metal::abs(hit.cut.x) > 0.5f) ? metal::mk_float3(0.0f, 0.0f, 1.0f) : metal::mk_float3(1.0f, 0.0f, 0.0f);
        metal::float3 _e329 = s_7.N;
        metal::float3 _e331 = s_7.T;
        s_7.B = metal::cross(_e329, _e331);
        metal::float3 _e335 = s_7.N;
        s_7.coatN = _e335;
        if (_e118.role <= 2u) {
            s_7.albedo = metal::mk_float3(0.3f, 0.235f, 0.105f);
            s_7.metal_ = 0.0f;
        }
        float _e348 = s_7.metal_;
        s_7.rough = (_e118.role <= 2u) ? 0.62f : metal::mix(0.55f, 0.32f, _e348);
        s_7.clearCoat = 0.0f;
        s_7.aniso = 0.0f;
        s_7.reflectance = 0.5f;
        s_7.role = metal::to<int>(metal::max(_e118.role, 2u));
    }
    metal::float3 _e369 = s_7.pos;
    metal::float3 _e371 = s_7.N;
    int _e373 = s_7.role;
    metal::float3 _e375 = s_7.albedo;
    metal::float4 _e376 = mapped(_e369, _e371, _e373, _e375, uFields, fieldAt, stepAcross, stepDown, copperHere, _buffer_sizes);
    metal::float3 _e379 = s_7.pos;
    metal::float3 _e381 = s_7.N;
    int _e383 = s_7.role;
    float _e384 = fieldGlow(_e379, _e381, _e383, uFields, fieldAt, stepAcross, stepDown, _buffer_sizes);
    float _e386 = s_7.metal_;
    s_7.glow = _e384 * (1.0f - _e386);
    metal::float3 _e392 = s_7.pos;
    int _e394 = s_7.role;
    float _e396 = s_7.metal_;
    float _e397 = metalLeft(_e392, _e394, _e396, uFields, fieldAt, copperHere, _buffer_sizes);
    s_7.metal_ = _e397;
    metal::float3 _e400 = s_7.albedo;
    float _e402 = s_7.metal_;
    metal::float3 _e403 = painted(_e400, _e376, _e402);
    s_7.albedo = _e403;
    Surface _e404 = s_7;
    return _e404;
}

static float fresnelDielectric(
    float cosIn,
    float eta
) {
    float sin2_ = (eta * eta) * (1.0f - (cosIn * cosIn));
    if (sin2_ >= 1.0f) {
        return 1.0f;
    }
    float cosOut = metal::sqrt(1.0f - sin2_);
    float a_9 = ((eta * cosIn) - cosOut) / ((eta * cosIn) + cosOut);
    float b_8 = (cosIn - (eta * cosOut)) / (cosIn + (eta * cosOut));
    return 0.5f * ((a_9 * a_9) + (b_8 * b_8));
}

static Surface mattSkin(
    metal::float3 p_7,
    metal::float3 N_1
) {
    Surface s_8 = {};
    metal::float3x3 _e3 = buildONB(N_1);
    s_8.pos = p_7;
    s_8.N = N_1;
    s_8.T = _e3[0];
    s_8.B = _e3[1];
    s_8.coatN = N_1;
    s_8.albedo = metal::mk_float3(1.0f);
    s_8.rough = 0.95f;
    s_8.coatRough = 0.6f;
    s_8.role = 3;
    Surface _e20 = s_8;
    return _e20;
}

static int lampRound(
    metal::float3 p_8,
    device Lamps const& lamps,
    constant _mslBufferSizes& _buffer_sizes
) {
    int best_2 = -1;
    float near = 1.0f;
    uint i_7 = 0u;
    bool loop_init_7 = true;
    while(true) {
        if (!loop_init_7) {
            uint _e37 = i_7;
            i_7 = _e37 + 1u;
        }
        loop_init_7 = false;
        uint _e7 = i_7;
        uint _e10 = lamps.count;
        if (_e7 < metal::min(_e10, MOST_LAMPS)) {
        } else {
            break;
        }
        {
            uint _e16 = i_7;
            metal::float4 _e19 = lamps.lamp[_e16].body;
            uint _e24 = i_7;
            float _e28 = lamps.lamp[_e24].reach.x;
            float d_9 = metal::distance(p_8, _e19.xyz) / (_e28 * 1.02f);
            float _e32 = near;
            if (d_9 < _e32) {
                near = d_9;
                uint _e34 = i_7;
                best_2 = metal::to<int>(_e34);
            }
        }
    }
    int _e39 = best_2;
    return _e39;
}

static Passage travel(
    metal::float3 orig0_,
    metal::float3 dir0_,
    float medium0_,
    metal::float3 color0_,
    bool includeFloor_1,
    thread uint& sought,
    device type_4 const& bvhNodes,
    device type_5 const& bvhTris,
    device type_5 const& bvhTriTail,
    constant PathTraceUniforms& uPt,
    metal::texture2d<float, metal::access::sample> tBoardTopLayers,
    metal::sampler sLinear,
    metal::texture2d<float, metal::access::sample> tBoardBotLayers,
    device type_12 const& bvhMats,
    metal::texture2d<float, metal::access::sample> tMarkings,
    thread metal::float3& shadowTint,
    constant Fields& uFields,
    device type_17 const& fieldAt,
    thread metal::float3& stepAcross,
    thread metal::float3& stepDown,
    thread float& copperHere,
    metal::texture2d<float, metal::access::sample> tBoardTopBC,
    metal::texture2d<float, metal::access::sample> tBoardBotBC,
    metal::texture2d<float, metal::access::sample> tBoardTopSurface,
    metal::texture2d<float, metal::access::sample> tBoardBotSurface,
    device Lamps const& lamps,
    thread uint& walkSeed,
    constant _mslBufferSizes& _buffer_sizes
) {
    Passage out_2 = {};
    metal::float3 orig_5 = {};
    metal::float3 dir_10 = {};
    float medium_1 = {};
    metal::float3 color_1 = {};
    bool scattered = false;
    int inLamp = -1;
    int i_8 = 0;
    bool local_42 = {};
    bool local_43 = {};
    bool local_44 = {};
    metal::float3 seen_1 = {};
    int k_4 = {};
    bool local_45 = {};
    bool local_46 = {};
    float z = {};
    bool local_47 = {};
    bool local_48 = {};
    bool local_49 = {};
    bool local_50 = {};
    bool local_51 = {};
    bool local_52 = {};
    bool local_53 = {};
    bool local_54 = {};
    bool local_55 = {};
    bool local_56 = {};
    bool local_57 = {};
    out_2.weight = metal::mk_float3(1.0f);
    out_2.turned = medium0_ > 0.0f;
    out_2.met = -1;
    orig_5 = orig0_;
    dir_10 = dir0_;
    medium_1 = medium0_;
    color_1 = color0_;
    float _e22 = medium_1;
    if (_e22 >= 2.0f) {
        metal::float3 _e25 = orig_5;
        int _e26 = lampRound(_e25, lamps, _buffer_sizes);
        inLamp = _e26;
    }
    bool loop_init_8 = true;
    while(true) {
        if (!loop_init_8) {
            int _e553 = i_8;
            i_8 = as_type<int>(as_type<uint>(_e553) + as_type<uint>(1));
        }
        loop_init_8 = false;
        int _e29 = i_8;
        if (_e29 < 24) {
        } else {
            break;
        }
        {
            metal::float3 _e32 = orig_5;
            metal::float3 _e33 = dir_10;
            int _e34 = i_8;
            if (_e34 == 0) {
                float _e39 = medium_1;
                local_42 = _e39 == 0.0f;
            } else {
                local_42 = false;
            }
            bool _e43 = local_42;
            if (includeFloor_1) {
                float _e50 = medium_1;
                local_43 = _e50 == 0.0f;
            } else {
                local_43 = false;
            }
            bool _e54 = local_43;
            HitInfo _e56 = traceScene(_e32, _e33, _e43 ? 0.00001f : 0.000004f, 100.0f, _e54, false, sought, bvhNodes, bvhTris, bvhTriTail, uPt, tBoardTopLayers, sLinear, tBoardBotLayers, bvhMats, tMarkings, shadowTint, _buffer_sizes);
            int _e57 = inLamp;
            if (_e57 >= 0) {
                float _e62 = medium_1;
                local_44 = _e62 >= 2.0f;
            } else {
                local_44 = false;
            }
            bool _e66 = local_44;
            if (_e66) {
                int _e69 = inLamp;
                Lamp l_11 = lamps.lamp[_e69];
                float far_4 = _e56.hit ? _e56.t : 0.0f;
                float _e76 = walkRandom(walkSeed);
                seen_1 = metal::mk_float3(0.0f);
                k_4 = 0;
                bool loop_init_9 = true;
                while(true) {
                    if (!loop_init_9) {
                        int _e98 = k_4;
                        k_4 = as_type<int>(as_type<uint>(_e98) + as_type<uint>(1));
                    }
                    loop_init_9 = false;
                    int _e82 = k_4;
                    if (_e82 < 4) {
                    } else {
                        break;
                    }
                    {
                        metal::float3 _e85 = seen_1;
                        metal::float3 _e86 = orig_5;
                        metal::float3 _e87 = dir_10;
                        int _e88 = k_4;
                        metal::float3 _e93 = lampHaze(l_11, _e86, _e87, far_4, (metal::to<float>(_e88) + _e76) * 0.25f);
                        seen_1 = _e85 + (_e93 * 0.25f);
                    }
                }
                int _e101 = out_2.met;
                if (_e101 < 0) {
                    bool _e107 = out_2.turned;
                    local_45 = !(_e107);
                } else {
                    local_45 = false;
                }
                bool _e110 = local_45;
                if (_e110) {
                    int _e112 = inLamp;
                    out_2.met = _e112;
                }
                bool _e113 = scattered;
                if (!(_e113)) {
                    metal::float3 _e115 = seen_1;
                    metal::float3 _e116 = orig_5;
                    metal::float3 _e117 = dir_10;
                    metal::float3 _e118 = lampChip(l_11, _e116, _e117, far_4);
                    seen_1 = _e115 + _e118;
                }
                metal::float3 _e121 = out_2.glow;
                metal::float3 _e123 = out_2.weight;
                metal::float3 _e124 = seen_1;
                out_2.glow = _e121 + (_e123 * _e124);
            }
            float _e127 = medium_1;
            if (_e127 > 0.0f) {
                float _e130 = medium_1;
                bool see = _e130 >= 2.0f;
                float _e133 = walkRandom(walkSeed);
                float _e140 = medium_1;
                float free = (-(metal::log(metal::max(0.000001f, 1.0f - _e133))) * (_e140 - (see ? 2.0f : 1.0f))) * 0.001f;
                float way_3 = metal::min(free, _e56.hit ? _e56.t : 0.0f);
                if (see) {
                    metal::float3 _e154 = out_2.weight;
                    metal::float3 _e155 = color_1;
                    out_2.weight = _e154 * metal::pow(metal::max(_e155, metal::mk_float3(0.004f)), metal::mk_float3(way_3 / 0.004f));
                }
                if (_e56.hit) {
                    local_46 = free < _e56.t;
                } else {
                    local_46 = false;
                }
                bool _e170 = local_46;
                if (_e170) {
                    if (!(see)) {
                        metal::float3 _e172 = color_1;
                        metal::float3 c_6 = metal::clamp(_e172, metal::mk_float3(0.0f), metal::mk_float3(0.98f));
                        metal::float3 _e179 = out_2.weight;
                        out_2.weight = _e179 * (metal::mk_float3(1.0f) - metal::exp(c_6 * (metal::mk_float3(-5.09406f) + (c_6 * (metal::mk_float3(2.61188f) - (4.31805f * c_6))))));
                    }
                    float _e197 = out_2.weight[0];
                    float _e200 = out_2.weight[1];
                    float _e203 = out_2.weight[2];
                    if (metal::max(_e197, metal::max(_e200, _e203)) < 0.004f) {
                        break;
                    }
                    metal::float3 _e208 = orig_5;
                    metal::float3 _e209 = dir_10;
                    orig_5 = _e208 + (_e209 * free);
                    float _e212 = walkRandom(walkSeed);
                    z = 1.0f - (2.0f * _e212);
                    if (see) {
                        float _e220 = z;
                        float q_11 = 0.51f / (1.0f + (ONWARD * _e220));
                        z = metal::clamp((1.49f - (q_11 * q_11)) / 1.4f, -1.0f, 1.0f);
                    }
                    float _e233 = walkRandom(walkSeed);
                    float phi_3 = 6.2831855f * _e233;
                    float _e236 = z;
                    float _e237 = z;
                    float r_7 = metal::sqrt(metal::max(0.0f, 1.0f - (_e236 * _e237)));
                    if (see) {
                        int _e246 = inLamp;
                        local_47 = _e246 >= 0;
                    } else {
                        local_47 = false;
                    }
                    bool _e250 = local_47;
                    if (_e250) {
                        int _e253 = inLamp;
                        metal::float4 _e256 = lamps.lamp[_e253].chip;
                        metal::float3 _e258 = orig_5;
                        metal::float3 chip = metal::normalize(_e256.xyz - _e258);
                        metal::float3 before = dir_10;
                        float _e262 = walkRandom(walkSeed);
                        if (_e262 < 0.2f) {
                            float _e266 = walkRandom(walkSeed);
                            float a_10 = PI * _e266;
                            metal::float3x3 _e268 = buildONB(chip);
                            dir_10 = metal::normalize(((_e268[0] * (metal::sin(a_10) * metal::cos(phi_3))) + (_e268[1] * (metal::sin(a_10) * metal::sin(phi_3)))) + (chip * metal::cos(a_10)));
                        } else {
                            metal::float3 _e284 = dir_10;
                            metal::float3x3 _e285 = buildONB(_e284);
                            metal::float3 _e295 = dir_10;
                            float _e296 = z;
                            dir_10 = metal::normalize(((_e285[0] * (r_7 * metal::cos(phi_3))) + (_e285[1] * (r_7 * metal::sin(phi_3)))) + (_e295 * _e296));
                        }
                        metal::float3 _e300 = dir_10;
                        float c_7 = metal::dot(_e300, chip);
                        metal::float3 _e302 = dir_10;
                        float _e304 = goesOn(metal::dot(before, _e302));
                        metal::float3 _e306 = out_2.weight;
                        out_2.weight = _e306 * (_e304 / ((0.8f * _e304) + (0.1f / (9.869605f * metal::sqrt(metal::max(0.00000001f, 1.0f - (c_7 * c_7)))))));
                    } else {
                        if (see) {
                            metal::float3 _e322 = dir_10;
                            metal::float3x3 _e323 = buildONB(_e322);
                            metal::float3 _e333 = dir_10;
                            float _e334 = z;
                            dir_10 = metal::normalize(((_e323[0] * (r_7 * metal::cos(phi_3))) + (_e323[1] * (r_7 * metal::sin(phi_3)))) + (_e333 * _e334));
                        } else {
                            float _e340 = z;
                            dir_10 = metal::mk_float3(r_7 * metal::cos(phi_3), _e340, r_7 * metal::sin(phi_3));
                        }
                    }
                    scattered = true;
                    continue;
                }
            }
            if (!(_e56.hit)) {
                float _e349 = medium_1;
                local_48 = _e349 > 0.0f;
            } else {
                local_48 = false;
            }
            bool _e353 = local_48;
            if (_e353) {
                float _e356 = medium_1;
                local_49 = _e356 < 2.0f;
            } else {
                local_49 = false;
            }
            bool _e360 = local_49;
            if (_e360) {
                out_2.surface = true;
                metal::float3 _e364 = dir_10;
                out_2.dir = _e364;
                metal::float3 _e366 = orig_5;
                metal::float3 _e367 = dir_10;
                Surface _e368 = mattSkin(_e366, _e367);
                out_2.s = _e368;
                Passage _e369 = out_2;
                return _e369;
            }
            if (!(_e56.hit)) {
                metal::float3 _e373 = orig_5;
                out_2.orig = _e373;
                metal::float3 _e375 = dir_10;
                out_2.dir = _e375;
                Passage _e376 = out_2;
                return _e376;
            }
            if (!(_e56.isFloor)) {
                local_50 = metal::dot(_e56.cut, _e56.cut) > 0.5f;
            } else {
                local_50 = true;
            }
            bool _e387 = local_50;
            if (_e387) {
                out_2.surface = true;
                metal::float3 _e391 = dir_10;
                out_2.dir = _e391;
                metal::float3 _e393 = orig_5;
                metal::float3 _e394 = dir_10;
                Surface _e395 = buildHitSurface(_e56, _e393, _e394, bvhTris, bvhTriTail, uPt, sLinear, bvhMats, tMarkings, uFields, fieldAt, stepAcross, stepDown, copperHere, tBoardTopBC, tBoardBotBC, tBoardTopSurface, tBoardBotSurface, _buffer_sizes);
                out_2.s = _e395;
                Passage _e396 = out_2;
                return _e396;
            }
            BvhTri _e398 = readTriangle(_e56.triIdx, bvhTris, bvhTriTail, _buffer_sizes);
            BvhMat mat_2 = bvhMats[_e398.matIdx];
            bool _e404 = fieldOn(uFields);
            float clouds = _e404 ? 0.0f : mat_2.medium;
            metal::float3 N_2 = metal::normalize(((_e398.n0_ * ((1.0f - _e56.u) - _e56.v)) + (_e398.n1_ * _e56.u)) + (_e398.n2_ * _e56.v));
            metal::float3 _e426 = dir_10;
            bool leaving = (metal::dot(metal::cross(_e398.e1_, _e398.e2_), _e426) * metal::sign(metal::dot(metal::cross(_e398.e1_, _e398.e2_), N_2))) > 0.0f;
            metal::float3 _e436 = orig_5;
            metal::float3 _e437 = dir_10;
            metal::float3 p_13 = _e436 + (_e437 * _e56.t);
            float _e441 = medium_1;
            if (_e441 > 0.0f) {
                float _e446 = medium_1;
                local_51 = _e446 < 2.0f;
            } else {
                local_51 = false;
            }
            bool _e450 = local_51;
            if (_e450) {
                local_52 = !(leaving);
            } else {
                local_52 = false;
            }
            bool _e455 = local_52;
            if (_e455) {
                float _e458 = medium_1;
                local_53 = clouds == _e458;
            } else {
                local_53 = false;
            }
            bool _e461 = local_53;
            if (_e461) {
                metal::float3 _e462 = dir_10;
                orig_5 = p_13 + (_e462 * 0.000003f);
                continue;
            }
            float _e466 = medium_1;
            if (_e466 > 0.0f) {
                float _e471 = medium_1;
                local_54 = _e471 < 2.0f;
            } else {
                local_54 = false;
            }
            bool _e475 = local_54;
            if (_e475) {
                local_55 = leaving;
            } else {
                local_55 = false;
            }
            bool _e479 = local_55;
            if (_e479) {
                local_56 = clouds > 1.0f;
            } else {
                local_56 = false;
            }
            bool _e485 = local_56;
            if (_e485) {
                out_2.surface = true;
                metal::float3 _e489 = dir_10;
                out_2.dir = _e489;
                Surface _e491 = mattSkin(p_13, N_2);
                out_2.s = _e491;
                Passage _e492 = out_2;
                return _e492;
            }
            if (clouds < 2.0f) {
                out_2.surface = true;
                metal::float3 _e498 = dir_10;
                out_2.dir = _e498;
                metal::float3 _e500 = orig_5;
                metal::float3 _e501 = dir_10;
                Surface _e502 = buildHitSurface(_e56, _e500, _e501, bvhTris, bvhTriTail, uPt, sLinear, bvhMats, tMarkings, uFields, fieldAt, stepAcross, stepDown, copperHere, tBoardTopBC, tBoardBotBC, tBoardTopSurface, tBoardBotSurface, _buffer_sizes);
                out_2.s = _e502;
                Passage _e503 = out_2;
                return _e503;
            }
            metal::float3 n_4 = leaving ? -(N_2) : N_2;
            float eta_1 = leaving ? IOR : 0.6666667f;
            metal::float3 _e509 = dir_10;
            float cosIn_1 = metal::clamp(-(metal::dot(_e509, n_4)), 0.001f, 1.0f);
            float _e515 = walkRandom(walkSeed);
            float _e516 = fresnelDielectric(cosIn_1, eta_1);
            if (_e515 < _e516) {
                metal::float3 _e518 = dir_10;
                dir_10 = metal::reflect(_e518, n_4);
                out_2.turned = true;
                orig_5 = p_13 + (n_4 * 0.000005f);
            } else {
                bool _e525 = scattered;
                if (_e525) {
                    local_57 = leaving;
                } else {
                    local_57 = false;
                }
                bool _e529 = local_57;
                if (_e529) {
                    out_2.surface = true;
                    metal::float3 _e533 = dir_10;
                    out_2.dir = _e533;
                    Surface _e535 = mattSkin(p_13, N_2);
                    out_2.s = _e535;
                    Passage _e536 = out_2;
                    return _e536;
                } else {
                    metal::float3 _e537 = dir_10;
                    dir_10 = metal::normalize(metal::refract(_e537, n_4, eta_1));
                    orig_5 = p_13 - (n_4 * 0.000005f);
                    medium_1 = leaving ? 0.0f : clouds;
                    color_1 = mat_2.baseColor.xyz;
                    float _e547 = medium_1;
                    if (_e547 >= 2.0f) {
                        metal::float3 _e550 = orig_5;
                        int _e551 = lampRound(_e550, lamps, _buffer_sizes);
                        inLamp = _e551;
                    }
                }
            }
        }
    }
    out_2.surface = false;
    metal::float3 _e558 = orig_5;
    out_2.orig = _e558;
    metal::float3 _e560 = dir_10;
    out_2.dir = _e560;
    out_2.weight = metal::mk_float3(0.0f);
    Passage _e564 = out_2;
    return _e564;
}

static metal::float3 seenFrom(
    Surface first_1,
    metal::float3 toEye,
    float clear,
    uint pixel_2,
    uint sample,
    float straight,
    thread uint& sought,
    device type_4 const& bvhNodes,
    device type_5 const& bvhTris,
    device type_5 const& bvhTriTail,
    constant PathTraceUniforms& uPt,
    metal::texture2d<float, metal::access::sample> tBoardTopLayers,
    metal::sampler sLinear,
    metal::texture2d<float, metal::access::sample> tBoardBotLayers,
    device type_12 const& bvhMats,
    metal::texture2d<float, metal::access::sample> tMarkings,
    thread metal::float3& shadowTint,
    constant Fields& uFields,
    device type_17 const& fieldAt,
    thread metal::float3& stepAcross,
    thread metal::float3& stepDown,
    thread float& copperHere,
    device type_17 const& envTable,
    metal::texture2d<float, metal::access::sample> tHdri,
    metal::texture2d<float, metal::access::sample> tBoardTopBC,
    metal::texture2d<float, metal::access::sample> tBoardBotBC,
    metal::texture2d<float, metal::access::sample> tBoardTopSurface,
    metal::texture2d<float, metal::access::sample> tBoardBotSurface,
    device Lamps const& lamps,
    thread uint& walkSeed,
    constant _mslBufferSizes& _buffer_sizes
) {
    Surface surf = {};
    metal::float3 V_4 = {};
    float medium_2 = {};
    metal::float3 radiance = metal::mk_float3(0.0f);
    metal::float3 throughput = metal::mk_float3(1.0f);
    int bounce = 0;
    metal::float3 direct0_ = {};
    int li = {};
    bool local_58 = {};
    metal::float3 ownLight = {};
    metal::float3 nextDir = {};
    metal::float3 rayOrig_1 = {};
    float pdf = {};
    float enters = {};
    metal::float3 lamp_1 = {};
    float roughT_1 = {};
    float roughB_1 = {};
    metal::float3 own = {};
    metal::float3 envContrib = {};
    surf = first_1;
    V_4 = toEye;
    medium_2 = clear;
    uint _e14 = mixBits((pixel_2 * 2654435769u) + 461845907u);
    uint _e17 = mixBits(sample + 1374496523u);
    walkSeed = _e14 ^ _e17;
    metal::float3 body_1 = surf.albedo;
    float _e21 = medium_2;
    if (_e21 > 0.0f) {
        surf.albedo = metal::mk_float3(0.0f);
    }
    float _e36 = uPt.studio.w;
    int maxBounces = naga_f2i32(metal::rint(_e36));
    float _e42 = uPt.lightParams.w;
    bool isHdri = _e42 > 0.5f;
    bool loop_init_10 = true;
    while(true) {
        if (!loop_init_10) {
            int _e654 = bounce;
            bounce = as_type<int>(as_type<uint>(_e654) + as_type<uint>(1));
        }
        loop_init_10 = false;
        int _e47 = bounce;
        if (_e47 < maxBounces) {
        } else {
            break;
        }
        {
            int _e49 = bounce;
            uint dim_2 = metal::to<uint>(_e49) * 8u;
            metal::float3 _e53 = radiance;
            metal::float3 _e54 = throughput;
            metal::float3 _e56 = surf.albedo;
            metal::float3 _e57 = lampColour(_e56);
            float _e60 = surf.glow;
            radiance = _e53 + ((_e54 * _e57) * (_e60 * LAMP_LIGHT));
            metal::float3 _e65 = throughput;
            int _e66 = bounce;
            metal::float3 falls = _e65 * ((_e66 == 0) ? straight : 1.0f);
            if (((falls.x + falls.y) + falls.z) == 0.0f) {
            } else {
                if (!(isHdri)) {
                    int _e80 = bounce;
                    if (_e80 == 0) {
                        direct0_ = metal::mk_float3(0.0f);
                        li = 0;
                        bool loop_init_11 = true;
                        while(true) {
                            if (!loop_init_11) {
                                int _e105 = li;
                                li = as_type<int>(as_type<uint>(_e105) + as_type<uint>(1));
                            }
                            loop_init_11 = false;
                            int _e88 = li;
                            if (_e88 < 4) {
                            } else {
                                break;
                            }
                            {
                                int _e91 = li;
                                metal::float2 _e93 = sequence2D(pixel_2, metal::to<uint>(_e91), sample);
                                metal::float3 _e94 = direct0_;
                                Surface _e95 = surf;
                                metal::float3 _e96 = V_4;
                                int _e97 = li;
                                metal::float3 _e103 = evalSoftboxNEE(_e95, _e96, _e97, _e93.x, _e93.y, 1.0f, metal::mk_float3(1.0f), sought, bvhNodes, bvhTris, bvhTriTail, uPt, tBoardTopLayers, sLinear, tBoardBotLayers, bvhMats, tMarkings, shadowTint, walkSeed, _buffer_sizes);
                                direct0_ = _e94 + _e103;
                            }
                        }
                        int _e109 = surf.role;
                        if (_e109 == 3) {
                            metal::float3 _e113 = surf.albedo;
                            float baseLuma = metal::dot(_e113, metal::mk_float3(0.2126f, 0.7152f, 0.0722f));
                            float _e120 = surf.metal_;
                            float pale = (1.0f - _e120) * metal::smoothstep(0.24f, 0.5f, baseLuma);
                            if (pale > 0.01f) {
                                metal::float3 _e130 = surf.N;
                                metal::float3 _e131 = V_4;
                                float nv0_ = metal::clamp(metal::dot(_e130, _e131), 0.0f, 1.0f);
                                float _e142 = surf.N.y;
                                float thinRim = metal::pow(1.0f - nv0_, 2.2f) * (1.0f - metal::abs(_e142));
                                metal::float3 _e147 = direct0_;
                                metal::float3 _e149 = surf.albedo;
                                direct0_ = _e147 + (((_e149 * pale) * metal::mk_float3(0.06f, 0.05f, 0.038f)) * (0.35f + thinRim));
                            }
                        }
                        metal::float3 _e160 = radiance;
                        metal::float3 _e161 = direct0_;
                        radiance = _e160 + (falls * _e161);
                    } else {
                        float _e164 = sequence1D(pixel_2, dim_2, sample);
                        int li_1 = naga_f2i32(_e164 * 4.0f);
                        metal::float2 _e170 = sequence2D(pixel_2, dim_2 + 1u, sample);
                        Surface _e171 = surf;
                        metal::float3 _e172 = V_4;
                        metal::float3 _e176 = throughput;
                        metal::float3 _e179 = evalSoftboxNEE(_e171, _e172, li_1, _e170.x, _e170.y, 0.25f, _e176 * 4.0f, sought, bvhNodes, bvhTris, bvhTriTail, uPt, tBoardTopLayers, sLinear, tBoardBotLayers, bvhMats, tMarkings, shadowTint, walkSeed, _buffer_sizes);
                        metal::float3 dBounce = _e179 * 4.0f;
                        metal::float3 _e182 = throughput;
                        metal::float3 contrib = _e182 * dBounce;
                        float lum = metal::dot(contrib, metal::mk_float3(0.2126f, 0.7152f, 0.0722f));
                        float scale = (lum > 8.0f) ? (8.0f / lum) : 1.0f;
                        metal::float3 _e195 = radiance;
                        radiance = _e195 + (contrib * scale);
                    }
                } else {
                    Surface _e198 = surf;
                    metal::float3 _e199 = V_4;
                    metal::float2 _e202 = sequence2D(pixel_2, dim_2 + 1u, sample);
                    metal::float3 _e203 = evalRoomNEE(_e198, _e199, _e202, sought, bvhNodes, bvhTris, bvhTriTail, uPt, tBoardTopLayers, sLinear, tBoardBotLayers, bvhMats, tMarkings, shadowTint, envTable, tHdri, _buffer_sizes);
                    metal::float3 contrib_1 = falls * _e203;
                    float lum_1 = metal::dot(contrib_1, metal::mk_float3(0.2126f, 0.7152f, 0.0722f));
                    metal::float3 _e210 = radiance;
                    int _e213 = bounce;
                    if (_e213 > 0) {
                        local_58 = lum_1 > 8.0f;
                    } else {
                        local_58 = false;
                    }
                    bool _e221 = local_58;
                    radiance = _e210 + (contrib_1 * (_e221 ? (8.0f / lum_1) : 1.0f));
                }
            }
            float _e226 = walkRandom(walkSeed);
            float _e227 = walkRandom(walkSeed);
            float _e228 = walkRandom(walkSeed);
            metal::float3 pick_1 = metal::mk_float3(_e226, _e227, _e228);
            ownLight = metal::mk_float3(0.0f);
            if (((falls.x + falls.y) + falls.z) > 0.0f) {
                Surface _e240 = surf;
                metal::float3 _e241 = V_4;
                metal::float3 _e244 = throughput;
                metal::float3 _e245 = lampNEE(_e240, _e241, pick_1.x, pick_1.yz, _e244, sought, bvhNodes, bvhTris, bvhTriTail, uPt, tBoardTopLayers, sLinear, tBoardBotLayers, bvhMats, tMarkings, shadowTint, lamps, walkSeed, _buffer_sizes);
                ownLight = falls * _e245;
            }
            metal::float3 _e247 = radiance;
            metal::float3 _e248 = ownLight;
            metal::float3 _e249 = ownLight;
            int _e261 = bounce;
            radiance = _e247 + (_e248 * ((_e261 > 0) ? metal::min(1.0f, 8.0f / metal::max(metal::dot(_e249, metal::mk_float3(0.2126f, 0.7152f, 0.0722f)), 0.000001f)) : 1.0f));
            metal::float3 _e269 = surf.N;
            metal::float3 _e270 = V_4;
            float nv_3 = metal::max(0.0001f, metal::dot(_e269, _e270));
            metal::float3 _e276 = surf.pos;
            metal::float3 _e278 = surf.N;
            rayOrig_1 = _e276 + (_e278 * 0.00002f);
            pdf = 1000000000000.0f;
            enters = 0.0f;
            lamp_1 = metal::mk_float3(1.0f);
            float _e290 = medium_2;
            if (_e290 > 0.0f) {
                float _e294 = fresnelDielectric(nv_3, 0.6666667f);
                float skin = metal::clamp(_e294, 0.2f, 0.9f);
                float _e298 = medium_2;
                enters = _e298;
                medium_2 = 0.0f;
                float _e300 = walkRandom(walkSeed);
                if (_e300 >= skin) {
                    metal::float3 _e302 = throughput;
                    throughput = _e302 * ((1.0f - _e294) / (1.0f - skin));
                    float _e309 = enters;
                    if (_e309 >= 2.0f) {
                        metal::float3 _e312 = V_4;
                        metal::float3 _e315 = surf.N;
                        nextDir = metal::normalize(metal::refract(-(_e312), _e315, 0.6666667f));
                    } else {
                        float _e319 = walkRandom(walkSeed);
                        float _e320 = walkRandom(walkSeed);
                        metal::float3 _e321 = sampleCosineHemisphere(_e319, _e320);
                        metal::float3 _e323 = surf.T;
                        metal::float3 _e327 = surf.B;
                        metal::float3 _e332 = surf.N;
                        nextDir = -(metal::normalize(((_e323 * _e321.x) + (_e327 * _e321.y)) + (_e332 * _e321.z)));
                    }
                    metal::float3 _e339 = surf.pos;
                    metal::float3 _e341 = surf.N;
                    rayOrig_1 = _e339 - (_e341 * 0.000005f);
                } else {
                    metal::float3 _e345 = throughput;
                    throughput = _e345 / metal::mk_float3(skin);
                    enters = 0.0f;
                }
            }
            float _e349 = enters;
            if (_e349 == 0.0f) {
                Surface _e352 = surf;
                metal::float3 _e353 = computeLobeWeights(_e352, nv_3);
                float _e356 = sequence1D(pixel_2, dim_2 + 4u, sample);
                metal::float2 _e359 = sequence2D(pixel_2, dim_2 + 5u, sample);
                float u1_3 = _e359.x;
                float u2_3 = _e359.y;
                if (_e356 < _e353.x) {
                    metal::float3 _e364 = sampleCosineHemisphere(u1_3, u2_3);
                    metal::float3 _e366 = surf.T;
                    metal::float3 _e370 = surf.B;
                    metal::float3 _e375 = surf.N;
                    nextDir = metal::normalize(((_e366 * _e364.x) + (_e370 * _e364.y)) + (_e375 * _e364.z));
                } else {
                    if (_e356 < (_e353.x + _e353.y)) {
                        float _e385 = surf.rough;
                        roughT_1 = metal::max(0.045f, _e385);
                        float _e389 = roughT_1;
                        roughB_1 = _e389;
                        float _e392 = surf.aniso;
                        if (metal::abs(_e392) > 0.01f) {
                            float _e397 = surf.aniso;
                            float aspect_1 = metal::sqrt(1.0f - (0.9f * metal::clamp(_e397, -0.9f, 0.9f)));
                            float _e406 = roughT_1;
                            roughT_1 = metal::clamp(_e406 / metal::sqrt(aspect_1), 0.035f, 0.98f);
                            float _e412 = roughB_1;
                            roughB_1 = metal::clamp(_e412 * metal::sqrt(aspect_1), 0.035f, 0.98f);
                        }
                        metal::float3 _e418 = V_4;
                        metal::float3 _e420 = surf.T;
                        metal::float3 _e422 = V_4;
                        metal::float3 _e424 = surf.B;
                        metal::float3 vLoc_2 = metal::mk_float3(metal::dot(_e418, _e420), metal::dot(_e422, _e424), nv_3);
                        float _e427 = roughT_1;
                        float _e428 = roughT_1;
                        float _e430 = roughB_1;
                        float _e431 = roughB_1;
                        metal::float3 _e433 = sampleGGX_VNDF(vLoc_2, _e427 * _e428, _e430 * _e431, u1_3, u2_3);
                        metal::float3 _e435 = surf.T;
                        metal::float3 _e439 = surf.B;
                        metal::float3 _e444 = surf.N;
                        metal::float3 H_3 = metal::normalize(((_e435 * _e433.x) + (_e439 * _e433.y)) + (_e444 * _e433.z));
                        metal::float3 _e449 = V_4;
                        nextDir = metal::reflect(-(_e449), H_3);
                    } else {
                        metal::float3 _e453 = surf.coatN;
                        metal::float3x3 _e454 = buildONB(_e453);
                        metal::float3 _e456 = surf.coatN;
                        metal::float3 _e457 = V_4;
                        float cnv_1 = metal::max(0.0001f, metal::dot(_e456, _e457));
                        metal::float3 _e461 = V_4;
                        metal::float3 _e464 = V_4;
                        metal::float3 vLoc_3 = metal::mk_float3(metal::dot(_e461, _e454[0]), metal::dot(_e464, _e454[1]), cnv_1);
                        float _e469 = surf.coatRough;
                        float _e473 = surf.coatRough;
                        float ca_1 = metal::max(0.035f, _e469) * metal::max(0.035f, _e473);
                        metal::float3 _e477 = sampleGGX_VNDF(vLoc_3, ca_1, ca_1, u1_3, u2_3);
                        metal::float3 _e486 = surf.coatN;
                        metal::float3 H_4 = metal::normalize(((_e454[0] * _e477.x) + (_e454[1] * _e477.y)) + (_e486 * _e477.z));
                        metal::float3 _e491 = V_4;
                        nextDir = metal::reflect(-(_e491), H_4);
                    }
                }
                metal::float3 _e494 = nextDir;
                metal::float3 _e496 = surf.N;
                if (metal::dot(_e494, _e496) <= 0.00001f) {
                    break;
                }
                Surface _e500 = surf;
                metal::float3 _e501 = V_4;
                metal::float3 _e502 = nextDir;
                BsdfEval _e503 = evalBsdf(_e500, _e501, _e502);
                if (_e503.pdf <= 0.0000001f) {
                    break;
                }
                metal::float3 stepWeight = _e503.f / metal::mk_float3(_e503.pdf);
                lamp_1 = _e503.lamp / metal::max(_e503.f, metal::mk_float3(0.000000001f));
                float wLum = metal::max(stepWeight.x, metal::max(stepWeight.y, stepWeight.z));
                float wScale = (wLum > 6.0f) ? (6.0f / wLum) : 1.0f;
                metal::float3 _e528 = throughput;
                throughput = _e528 * (stepWeight * wScale);
                pdf = _e503.pdf;
            }
            metal::float3 _e532 = rayOrig_1;
            metal::float3 _e533 = nextDir;
            float _e534 = enters;
            int _e536 = surf.role;
            Passage _e539 = travel(_e532, _e533, _e534, body_1, _e536 != 5, sought, bvhNodes, bvhTris, bvhTriTail, uPt, tBoardTopLayers, sLinear, tBoardBotLayers, bvhMats, tMarkings, shadowTint, uFields, fieldAt, stepAcross, stepDown, copperHere, tBoardTopBC, tBoardBotBC, tBoardTopSurface, tBoardBotSurface, lamps, walkSeed, _buffer_sizes);
            if (metal::any(_e539.glow > metal::mk_float3(0.0f))) {
                metal::float3 _e545 = throughput;
                own = _e545 * _e539.glow;
                if (_e539.met >= 0) {
                    metal::float3 _e552 = own;
                    float _e553 = pdf;
                    Surface _e554 = surf;
                    float _e557 = lampPdf(_e554, metal::to<uint>(_e539.met), lamps, _buffer_sizes);
                    float _e558 = powerHeuristic(_e553, _e557);
                    own = _e552 * _e558;
                }
                metal::float3 _e560 = radiance;
                metal::float3 _e561 = own;
                metal::float3 _e562 = own;
                int _e574 = bounce;
                radiance = _e560 + (_e561 * ((_e574 > 0) ? metal::min(1.0f, 8.0f / metal::max(metal::dot(_e562, metal::mk_float3(0.2126f, 0.7152f, 0.0722f)), 0.000001f)) : 1.0f));
            }
            metal::float3 _e581 = throughput;
            throughput = _e581 * _e539.weight;
            if (!(_e539.surface)) {
                int _e586 = bounce;
                float selection_1 = (_e586 == 0) ? 1.0f : 0.25f;
                metal::float3 _e592 = throughput;
                float _e595 = pdf;
                metal::float3 _e599 = lamp_1;
                metal::float3 _e600 = environment(_e539.orig, _e539.dir, _e539.turned ? 1000000000000.0f : _e595, selection_1, _e599, uPt, sLinear, envTable, tHdri, _buffer_sizes);
                envContrib = _e592 * _e600;
                int _e603 = bounce;
                if (_e603 >= 1) {
                    metal::float3 _e606 = envContrib;
                    float cLum = metal::dot(_e606, metal::mk_float3(0.2126f, 0.7152f, 0.0722f));
                    if (cLum > 8.0f) {
                        metal::float3 _e614 = envContrib;
                        envContrib = _e614 * (8.0f / cLum);
                    }
                }
                metal::float3 _e618 = radiance;
                metal::float3 _e619 = envContrib;
                radiance = _e618 + _e619;
                break;
            }
            int _e621 = bounce;
            if (_e621 >= 1) {
                float _e625 = throughput.x;
                float _e627 = throughput.y;
                float _e629 = throughput.z;
                float pSurv = metal::clamp(metal::max(_e625, metal::max(_e627, _e629)), 0.08f, 0.95f);
                float _e637 = sequence1D(pixel_2, dim_2 + 6u, sample);
                if (_e637 > pSurv) {
                    break;
                }
                metal::float3 _e639 = throughput;
                throughput = _e639 / metal::mk_float3(pSurv);
            }
            surf = _e539.s;
            metal::float3 _e646 = surf.N;
            metal::float3 _e648 = surf.N;
            V_4 = (metal::dot(_e648, _e539.dir) > 0.0f) ? _e646 : -(_e539.dir);
        }
    }
    metal::float3 _e657 = radiance;
    metal::float3 _e658 = radiance;
    if (metal::any(_e657 != _e658)) {
        return metal::mk_float3(0.0f);
    }
    metal::float3 _e663 = radiance;
    return metal::clamp(_e663, metal::mk_float3(0.0f), metal::mk_float3(60000.0f));
}

static void tracePoint(
    metal::uint3 gid_1,
    thread uint& sought,
    device type_4 const& bvhNodes,
    device type_5 const& bvhTris,
    device type_5 const& bvhTriTail,
    constant PathTraceUniforms& uPt,
    metal::texture2d<float, metal::access::sample> tBoardTopLayers,
    metal::sampler sLinear,
    metal::texture2d<float, metal::access::sample> tBoardBotLayers,
    device type_12 const& bvhMats,
    metal::texture2d<float, metal::access::sample> tMarkings,
    thread metal::float3& shadowTint,
    constant Fields& uFields,
    device type_17 const& fieldAt,
    thread metal::float3& stepAcross,
    thread metal::float3& stepDown,
    thread float& copperHere,
    device type_17 const& envTable,
    metal::texture2d<float, metal::access::sample> tRT0_,
    metal::texture2d<float, metal::access::sample> tRT1_,
    metal::texture2d<float, metal::access::sample> tRT2_,
    metal::texture2d<float, metal::access::sample> tRT3_,
    metal::texture2d<float, metal::access::sample> tRT4_,
    metal::depth2d<float, metal::access::sample> tDepth,
    metal::texture2d<float, metal::access::sample> tHdri,
    metal::texture2d<float, metal::access::sample> tBoardTopBC,
    metal::texture2d<float, metal::access::sample> tBoardBotBC,
    metal::texture2d<float, metal::access::sample> tBoardTopSurface,
    metal::texture2d<float, metal::access::sample> tBoardBotSurface,
    device Lamps const& lamps,
    metal::texture2d<float, metal::access::write> outHdr,
    metal::texture2d<float, metal::access::write> outAlbedo,
    metal::texture2d<float, metal::access::write> outNormal,
    thread uint& walkSeed,
    constant _mslBufferSizes& _buffer_sizes
) {
    bool local_59 = {};
    metal::float3 bg = {};
    Surface surf_1 = {};
    bool local_60 = {};
    float medium_3 = {};
    metal::float3 T = {};
    metal::float3 V_5 = {};
    metal::float3 radiance_1 = metal::mk_float3(0.0f);
    uint i_9 = 0u;
    float _e4 = uPt.screenInfo.x;
    uint W_2 = naga_f2u32(_e4);
    float _e9 = uPt.screenInfo.y;
    uint H_5 = naga_f2u32(_e9);
    if (!((gid_1.x >= W_2))) {
        local_59 = gid_1.y >= H_5;
    } else {
        local_59 = true;
    }
    bool _e19 = local_59;
    if (_e19) {
        return;
    }
    metal::int2 px = metal::mk_int2(metal::to<int>(gid_1.x), metal::to<int>(gid_1.y));
    metal::float4 _e35 = uPt.screenInfo;
    metal::float2 uv_7 = (metal::mk_float2(metal::to<float>(gid_1.x), metal::to<float>(gid_1.y)) + metal::mk_float2(0.5f)) / _e35.xy;
    float depth_1 = tDepth.read(metal::mk_uint2(px), 0);
    if (depth_1 >= 0.99999f) {
        float _e46 = uPt.bgParams.w;
        if (_e46 > 0.5f) {
            outHdr.write(metal::mk_float4(0.0f, 0.0f, 0.0f, 0.0f), metal::mk_uint2(px));
            outAlbedo.write(metal::mk_float4(0.0f), metal::mk_uint2(px));
            outNormal.write(metal::mk_float4(0.0f, 0.0f, 1.0f, 0.0f), metal::mk_uint2(px));
            return;
        }
        metal::float3 _e65 = reconstructWorldPos(uv_7, 0.999f, uPt);
        metal::float4 _e68 = uPt.cameraPos;
        metal::float3 rayDir_1 = metal::normalize(_e65 - _e68.xyz);
        float _e76 = uPt.lightParams.w;
        if (_e76 > 0.5f) {
            metal::float3 _e79 = sampleHdriEnv(rayDir_1, uPt, sLinear, tHdri);
            bg = _e79;
        } else {
            float grad = metal::clamp((rayDir_1.y * 0.5f) + 0.5f, 0.0f, 1.0f);
            metal::float4 _e90 = uPt.bgParams;
            bg = _e90.xyz * metal::mix(0.65f, 1.15f, grad);
        }
        metal::float3 _e97 = bg;
        outHdr.write(metal::mk_float4(_e97, 1.0f), metal::mk_uint2(px));
        metal::float3 _e101 = bg;
        outAlbedo.write(metal::mk_float4(metal::clamp(_e101, metal::mk_float3(0.0f), metal::mk_float3(1.0f)), 1.0f), metal::mk_uint2(px));
        outNormal.write(metal::mk_float4(0.0f, 0.0f, 1.0f, 0.0f), metal::mk_uint2(px));
        return;
    }
    metal::float4 rt0_ = tRT0_.read(metal::mk_uint2(px), 0);
    metal::float4 rt1_ = tRT1_.read(metal::mk_uint2(px), 0);
    metal::float4 rt2_ = tRT2_.read(metal::mk_uint2(px), 0);
    metal::float4 rt3_ = tRT3_.read(metal::mk_uint2(px), 0);
    metal::float4 rt4_ = tRT4_.read(metal::mk_uint2(px), 0);
    metal::float3 _e132 = reconstructWorldPos(uv_7, depth_1, uPt);
    surf_1.pos = _e132;
    surf_1.N = metal::normalize(rt1_.xyz);
    surf_1.albedo = rt0_.xyz;
    if (rt0_.w > 1.0f) {
        local_60 = naga_f2i32(metal::rint(rt3_.w)) == 3;
    } else {
        local_60 = false;
    }
    bool _e150 = local_60;
    medium_3 = _e150 ? rt0_.w : 0.0f;
    surf_1.rough = metal::max(0.055f, rt1_.w);
    surf_1.coatN = metal::normalize(rt2_.xyz);
    surf_1.clearCoat = rt2_.w;
    surf_1.metal_ = rt3_.x;
    surf_1.coatRough = metal::max(0.055f, rt3_.y);
    surf_1.aniso = rt3_.z;
    surf_1.role = naga_f2i32(metal::rint(rt3_.w));
    surf_1.reflectance = (rt4_.w > 1.5f) ? 0.5f : metal::max(0.15f, rt4_.w);
    surf_1.glow = metal::max(0.0f, rt4_.w - 2.0f);
    int _e191 = surf_1.role;
    if (_e191 == 5) {
        surf_1.clearCoat = 0.0f;
        surf_1.coatRough = 0.5f;
        surf_1.aniso = 0.0f;
        surf_1.reflectance = rt4_.w;
    }
    metal::float3 _e204 = surf_1.N;
    metal::float3 _e207 = surf_1.N;
    T = rt4_.xyz - (_e204 * metal::dot(rt4_.xyz, _e207));
    metal::float3 _e212 = T;
    metal::float3 _e213 = T;
    if (metal::dot(_e212, _e213) > 0.000001f) {
        metal::float3 _e218 = T;
        surf_1.T = metal::normalize(_e218);
    } else {
        metal::float3 _e221 = surf_1.N;
        metal::float3x3 _e222 = buildONB(_e221);
        surf_1.T = _e222[0];
    }
    metal::float3 _e227 = surf_1.N;
    metal::float3 _e229 = surf_1.T;
    surf_1.B = metal::cross(_e227, _e229);
    metal::float4 _e233 = uPt.cameraPos;
    metal::float3 _e236 = surf_1.pos;
    V_5 = metal::normalize(_e233.xyz - _e236);
    metal::float3 _e241 = surf_1.N;
    metal::float3 _e242 = V_5;
    if (metal::dot(_e241, _e242) < 0.0f) {
        metal::float3 _e248 = surf_1.N;
        surf_1.N = -(_e248);
        metal::float3 _e252 = surf_1.coatN;
        surf_1.coatN = -(_e252);
    }
    float _e255 = surf_1.reflectance;
    float _e259 = surf_1.reflectance;
    float f0_4 = (0.16f * _e255) * _e259;
    metal::float3 _e262 = surf_1.albedo;
    metal::float3 dielectric = (_e262 * (1.0f - f0_4)) + metal::mk_float3(f0_4);
    metal::float3 _e269 = surf_1.albedo;
    float _e271 = surf_1.metal_;
    metal::float3 aovAlb = metal::mix(dielectric, _e269, _e271);
    float _e274 = surf_1.clearCoat;
    float coat_1 = 0.04f * _e274;
    metal::float3 _e278 = surf_1.N;
    metal::float3 _e280 = surf_1.coatN;
    float _e282 = surf_1.clearCoat;
    metal::float3 aovN = metal::normalize(metal::mix(_e278, _e280, _e282));
    outAlbedo.write(metal::mk_float4(metal::clamp((aovAlb * (1.0f - coat_1)) + metal::mk_float3(coat_1), metal::mk_float3(0.0f), metal::mk_float3(1.0f)), 1.0f), metal::mk_uint2(px));
    outNormal.write(metal::mk_float4(aovN, 0.0f), metal::mk_uint2(px));
    uint pixel_3 = gid_1.x + (gid_1.y * W_2);
    float _e308 = uPt.screenInfo.z;
    uint sample_1 = naga_f2u32(_e308) - 1u;
    float _e317 = uPt.studio.z;
    float _e320 = medium_3;
    uint looks = (_e320 >= 2.0f) ? metal::max(1u, naga_f2u32(_e317)) : 1u;
    bool loop_init_12 = true;
    while(true) {
        if (!loop_init_12) {
            uint _e350 = i_9;
            i_9 = _e350 + 1u;
        }
        loop_init_12 = false;
        uint _e329 = i_9;
        if (_e329 < looks) {
        } else {
            break;
        }
        {
            metal::float3 _e331 = radiance_1;
            Surface _e332 = surf_1;
            metal::float3 _e333 = V_5;
            float _e334 = medium_3;
            uint _e336 = i_9;
            uint _e339 = i_9;
            metal::float3 _e344 = seenFrom(_e332, _e333, _e334, pixel_3, (sample_1 * looks) + _e336, (_e339 == 0u) ? metal::to<float>(looks) : 0.0f, sought, bvhNodes, bvhTris, bvhTriTail, uPt, tBoardTopLayers, sLinear, tBoardBotLayers, bvhMats, tMarkings, shadowTint, uFields, fieldAt, stepAcross, stepDown, copperHere, envTable, tHdri, tBoardTopBC, tBoardBotBC, tBoardTopSurface, tBoardBotSurface, lamps, walkSeed, _buffer_sizes);
            radiance_1 = _e331 + (_e344 / metal::mk_float3(metal::to<float>(looks)));
        }
    }
    metal::float3 _e353 = radiance_1;
    outHdr.write(metal::mk_float4(_e353, 1.0f), metal::mk_uint2(px));
    return;
}

static metal::float3 plainLight(
    Surface s_9,
    metal::float3 V_6,
    thread uint& sought,
    device type_4 const& bvhNodes,
    device type_5 const& bvhTris,
    device type_5 const& bvhTriTail,
    constant PathTraceUniforms& uPt,
    metal::texture2d<float, metal::access::sample> tBoardTopLayers,
    metal::sampler sLinear,
    metal::texture2d<float, metal::access::sample> tBoardBotLayers,
    device type_12 const& bvhMats,
    metal::texture2d<float, metal::access::sample> tMarkings,
    thread metal::float3& shadowTint,
    metal::texture2d<float, metal::access::sample> tHdri,
    device Lamps const& lamps,
    constant _mslBufferSizes& _buffer_sizes
) {
    metal::float3 given = metal::mk_float3(0.0f);
    metal::float3 spec = metal::mk_float3(0.0f);
    int i_10 = 0;
    metal::float3 e = {};
    bool local_61 = {};
    uint i_11 = 0u;
    metal::float3 R = metal::reflect(-(V_6), s_9.N);
    metal::float3 f0_5 = metal::mix(metal::mk_float3((0.16f * s_9.reflectance) * s_9.reflectance), s_9.albedo, s_9.metal_);
    float _e23 = uPt.lightParams.w;
    if (_e23 > 0.5f) {
        metal::float3 _e27 = sampleHdriEnv(s_9.N, uPt, sLinear, tHdri);
        given = _e27 * 0.8f;
        metal::float3 _e30 = sampleHdriEnv(R, uPt, sLinear, tHdri);
        spec = _e30;
    } else {
        bool loop_init_13 = true;
        while(true) {
            if (!loop_init_13) {
                int _e160 = i_10;
                i_10 = as_type<int>(as_type<uint>(_e160) + as_type<uint>(1));
            }
            loop_init_13 = false;
            int _e33 = i_10;
            if (_e33 < 4) {
            } else {
                break;
            }
            {
                int _e38 = i_10;
                StudioPanel sb_3 = uPt.panels.inner[_e38];
                metal::float3 q_12 = sb_3.center.xyz - s_9.pos;
                float d2_1 = metal::dot(q_12, q_12);
                metal::float3 l_12 = q_12 * metal::rsqrt(d2_1);
                float c_8 = metal::max(0.0f, -(metal::dot(l_12, sb_3.normal.xyz)));
                float footprint = ((sb_3.right.w * sb_3.right.w) + (sb_3.up.w * sb_3.up.w)) / d2_1;
                float spread = metal::max(0.0f, c_8 - (sb_3.center.w * metal::sqrt(metal::max(0.0f, 1.0f - (c_8 * c_8)) + (0.19f * footprint))));
                e = sb_3.radiance.xyz * ((((0.468f * spread) * sb_3.normal.w) * INV_PI) / d2_1);
                int _e93 = i_10;
                if (_e93 == 0) {
                    local_61 = metal::dot(s_9.N, l_12) > 0.0f;
                } else {
                    local_61 = false;
                }
                bool _e103 = local_61;
                if (_e103) {
                    shadowTint = metal::mk_float3(1.0f);
                    HitInfo _e118 = traceScene(s_9.pos + (s_9.N * 0.00002f), l_12, 0.00001f, metal::sqrt(d2_1) - 0.0002f, false, true, sought, bvhNodes, bvhTris, bvhTriTail, uPt, tBoardTopLayers, sLinear, tBoardBotLayers, bvhMats, tMarkings, shadowTint, _buffer_sizes);
                    if (_e118.hit) {
                        e = metal::mk_float3(0.0f);
                    }
                    metal::float3 _e122 = e;
                    metal::float3 _e124 = shadowTint;
                    e = _e122 * _e124;
                }
                metal::float3 _e126 = given;
                metal::float3 _e127 = e;
                given = _e126 + (_e127 * metal::max(0.0f, metal::dot(s_9.N, l_12)));
                float wide_1 = metal::max(s_9.rough * s_9.rough, 0.02f) + (footprint * 0.25f);
                metal::float3 _e142 = spec;
                metal::float3 _e143 = e;
                spec = _e142 + (_e143 * ((metal::pow(metal::max(0.0f, metal::dot(R, l_12)), 2.0f / wide_1) * (1.0f + (1.0f / wide_1))) * 0.5f));
            }
        }
        metal::float3 _e162 = given;
        given = _e162 + metal::mk_float3(0.055f);
        metal::float3 _e166 = spec;
        metal::float3 _e167 = studioDome(R, uPt);
        spec = _e166 + _e167;
    }
    bool loop_init_14 = true;
    while(true) {
        if (!loop_init_14) {
            uint _e220 = i_11;
            i_11 = _e220 + 1u;
        }
        loop_init_14 = false;
        uint _e171 = i_11;
        uint _e174 = lamps.count;
        if (_e171 < metal::min(_e174, 32u)) {
        } else {
            break;
        }
        {
            uint _e180 = i_11;
            Lamp l_13 = lamps.lamp[_e180];
            metal::float3 q_13 = l_13.body.xyz - s_9.pos;
            float d2_2 = metal::max(metal::dot(q_13, q_13), l_13.body.w * l_13.body.w);
            metal::float3 w_6 = q_13 * metal::rsqrt(metal::max(metal::dot(q_13, q_13), 0.000000000001f));
            metal::float3 _e200 = lampIntensity(l_13, -(w_6));
            metal::float3 e_1 = _e200 * (INV_PI / d2_2);
            metal::float3 _e204 = given;
            given = _e204 + (e_1 * metal::max(0.0f, metal::dot(s_9.N, w_6)));
            metal::float3 _e211 = spec;
            spec = _e211 + (e_1 * (metal::max(0.0f, metal::dot(R, w_6)) * 0.5f));
        }
    }
    metal::float3 _e227 = given;
    metal::float3 _e229 = spec;
    metal::float3 _e233 = lampColour(s_9.albedo);
    return (((s_9.albedo * (1.0f - s_9.metal_)) * _e227) + (f0_5 * _e229)) + (_e233 * (s_9.glow * LAMP_LIGHT));
}

struct cs_mainInput {
};
static void cs_main(
  metal::uint3 gid 
, device type_4 const& bvhNodes 
, device type_5 const& bvhTris 
, device type_5 const& bvhTriTail 
, constant PathTraceUniforms& uPt 
, metal::texture2d<float, metal::access::sample> tBoardTopLayers 
, metal::sampler sLinear 
, metal::texture2d<float, metal::access::sample> tBoardBotLayers 
, device type_12 const& bvhMats 
, metal::texture2d<float, metal::access::sample> tMarkings 
, constant Fields& uFields 
, device type_17 const& fieldAt 
, device type_17 const& envTable 
, metal::texture2d<float, metal::access::sample> tRT0_ 
, metal::texture2d<float, metal::access::sample> tRT1_ 
, metal::texture2d<float, metal::access::sample> tRT2_ 
, metal::texture2d<float, metal::access::sample> tRT3_ 
, metal::texture2d<float, metal::access::sample> tRT4_ 
, metal::depth2d<float, metal::access::sample> tDepth 
, metal::texture2d<float, metal::access::sample> tHdri 
, metal::texture2d<float, metal::access::sample> tBoardTopBC 
, metal::texture2d<float, metal::access::sample> tBoardBotBC 
, metal::texture2d<float, metal::access::sample> tBoardTopSurface 
, metal::texture2d<float, metal::access::sample> tBoardBotSurface 
, device Lamps const& lamps 
, metal::texture2d<float, metal::access::write> outHdr 
, metal::texture2d<float, metal::access::write> outAlbedo 
, metal::texture2d<float, metal::access::write> outNormal 
, constant _mslBufferSizes& _buffer_sizes 
) {
    uint sought = {};
    metal::float3 shadowTint = {};
    metal::float3 stepAcross = metal::mk_float3(0.0f);
    metal::float3 stepDown = metal::mk_float3(0.0f);
    float copperHere = -1.0f;
    uint walkSeed = {};
    tracePoint(gid, sought, bvhNodes, bvhTris, bvhTriTail, uPt, tBoardTopLayers, sLinear, tBoardBotLayers, bvhMats, tMarkings, shadowTint, uFields, fieldAt, stepAcross, stepDown, copperHere, envTable, tRT0_, tRT1_, tRT2_, tRT3_, tRT4_, tDepth, tHdri, tBoardTopBC, tBoardBotBC, tBoardTopSurface, tBoardBotSurface, lamps, outHdr, outAlbedo, outNormal, walkSeed, _buffer_sizes);
    return;
}


struct cs_clearInput {
};
static void cs_clear(
  metal::uint3 at 
, device type_4 const& bvhNodes 
, device type_5 const& bvhTris 
, device type_5 const& bvhTriTail 
, constant PathTraceUniforms& uPt 
, metal::texture2d<float, metal::access::sample> tBoardTopLayers 
, metal::sampler sLinear 
, metal::texture2d<float, metal::access::sample> tBoardBotLayers 
, device type_12 const& bvhMats 
, metal::texture2d<float, metal::access::sample> tMarkings 
, constant Fields& uFields 
, device type_17 const& fieldAt 
, device type_17 const& envTable 
, metal::texture2d<float, metal::access::sample> tRT0_ 
, metal::texture2d<float, metal::access::sample> tRT1_ 
, metal::texture2d<float, metal::access::sample> tRT3_ 
, metal::depth2d<float, metal::access::sample> tDepth 
, metal::texture2d<float, metal::access::sample> tHdri 
, metal::texture2d<float, metal::access::sample> tBoardTopBC 
, metal::texture2d<float, metal::access::sample> tBoardBotBC 
, metal::texture2d<float, metal::access::sample> tBoardTopSurface 
, metal::texture2d<float, metal::access::sample> tBoardBotSurface 
, device Lamps const& lamps 
, metal::texture2d<float, metal::access::write> outAlbedo 
, constant _mslBufferSizes& _buffer_sizes 
) {
    uint sought = {};
    metal::float3 shadowTint = {};
    metal::float3 stepAcross = metal::mk_float3(0.0f);
    metal::float3 stepDown = metal::mk_float3(0.0f);
    float copperHere = -1.0f;
    bool local = {};
    bool local_1 = {};
    bool local_2 = {};
    metal::float3 N0_ = {};
    metal::float3 weight = {};
    metal::float3 light = metal::mk_float3(0.0f);
    float cloud = 0.0f;
    float clearSoFar = 1.0f;
    metal::float3 color = {};
    float medium = {};
    metal::float3 dir = {};
    metal::float3 orig = {};
    int lit = -1;
    bool done = false;
    int i = 0;
    metal::float3 seen = {};
    int k = {};
    bool local_3 = {};
    bool opaque = {};
    BvhMat mat = {};
    BvhTri tri = {};
    bool local_4 = {};
    float _e4 = uPt.studio.w;
    uint corner = naga_f2u32(_e4);
    metal::uint2 gid_2 = at.xy + (8u * metal::mk_uint2(naga_mod(corner, 4096u), naga_div(corner, 4096u)));
    float _e20 = uPt.screenInfo.x;
    if (!((metal::to<float>(gid_2.x) >= _e20))) {
        float _e30 = uPt.screenInfo.y;
        local = metal::to<float>(gid_2.y) >= _e30;
    } else {
        local = true;
    }
    bool _e33 = local;
    if (_e33) {
        return;
    }
    metal::int2 px_1 = metal::to<metal::int2>(gid_2);
    metal::float4 rt0_1 = tRT0_.read(metal::mk_uint2(px_1), 0);
    if (!((rt0_1.w < 2.0f))) {
        local_1 = rt0_1.w > 100.0f;
    } else {
        local_1 = true;
    }
    bool _e48 = local_1;
    if (_e48) {
        return;
    }
    float depth_2 = tDepth.read(metal::mk_uint2(px_1), 0);
    if (!((depth_2 >= 0.99999f))) {
        metal::float4 _e59 = tRT3_.read(metal::mk_uint2(px_1), 0);
        local_2 = naga_f2i32(metal::rint(_e59.w)) != 3;
    } else {
        local_2 = true;
    }
    bool _e66 = local_2;
    if (_e66) {
        return;
    }
    metal::float4 _e73 = uPt.screenInfo;
    metal::float3 _e76 = reconstructWorldPos((metal::to<metal::float2>(gid_2) + metal::mk_float2(0.5f)) / _e73.xy, depth_2, uPt);
    metal::float4 _e79 = uPt.cameraPos;
    metal::float3 V_7 = metal::normalize(_e79.xyz - _e76);
    metal::float4 _e85 = tRT1_.read(metal::mk_uint2(px_1), 0);
    N0_ = metal::normalize(_e85.xyz);
    metal::float3 _e89 = N0_;
    if (metal::dot(_e89, V_7) < 0.0f) {
        metal::float3 _e93 = N0_;
        N0_ = -(_e93);
    }
    float _e99 = uPt.screenInfo.z;
    float jitter = metal::fract(52.982918f * metal::fract(metal::dot(metal::to<metal::float2>(gid_2) + metal::mk_float2(5.588238f * _e99), metal::mk_float2(0.06711056f, 0.00583715f))));
    metal::float3 _e112 = N0_;
    float _e117 = fresnelDielectric(metal::max(0.001f, metal::dot(_e112, V_7)), 0.6666667f);
    weight = metal::mk_float3(1.0f - _e117);
    color = metal::max(rt0_1.xyz, metal::mk_float3(0.004f));
    medium = rt0_1.w;
    metal::float3 _e137 = N0_;
    dir = metal::normalize(metal::refract(-(V_7), _e137, 0.6666667f));
    metal::float3 _e142 = N0_;
    orig = _e76 - (_e142 * 0.000005f);
    float _e149 = medium;
    if (_e149 >= 2.0f) {
        metal::float3 _e152 = orig;
        int _e153 = lampRound(_e152, lamps, _buffer_sizes);
        lit = _e153;
    }
    bool loop_init_15 = true;
    while(true) {
        if (!loop_init_15) {
            int _e387 = i;
            i = as_type<int>(as_type<uint>(_e387) + as_type<uint>(1));
        }
        loop_init_15 = false;
        int _e158 = i;
        if (_e158 < 9) {
        } else {
            break;
        }
        {
            float _e161 = medium;
            bool within = _e161 >= 2.0f;
            metal::float3 _e164 = orig;
            metal::float3 _e165 = dir;
            HitInfo _e170 = traceScene(_e164, _e165, 0.000004f, 100.0f, !(within), false, sought, bvhNodes, bvhTris, bvhTriTail, uPt, tBoardTopLayers, sLinear, tBoardBotLayers, bvhMats, tMarkings, shadowTint, _buffer_sizes);
            if (within) {
                float way_4 = _e170.hit ? _e170.t : 0.0f;
                int _e175 = lit;
                if (_e175 >= 0) {
                    int _e180 = lit;
                    Lamp l_14 = lamps.lamp[_e180];
                    metal::float3 _e183 = orig;
                    metal::float3 _e184 = dir;
                    metal::float3 _e185 = lampChip(l_14, _e183, _e184, way_4);
                    seen = _e185;
                    k = 0;
                    bool loop_init_16 = true;
                    while(true) {
                        if (!loop_init_16) {
                            int _e205 = k;
                            k = as_type<int>(as_type<uint>(_e205) + as_type<uint>(1));
                        }
                        loop_init_16 = false;
                        int _e189 = k;
                        if (_e189 < 4) {
                        } else {
                            break;
                        }
                        {
                            metal::float3 _e192 = seen;
                            metal::float3 _e193 = orig;
                            metal::float3 _e194 = dir;
                            int _e195 = k;
                            metal::float3 _e200 = lampGlow(l_14, _e193, _e194, way_4, (metal::to<float>(_e195) + jitter) * 0.25f);
                            seen = _e192 + (0.25f * _e200);
                        }
                    }
                    metal::float3 _e207 = light;
                    metal::float3 _e208 = weight;
                    metal::float3 _e209 = seen;
                    light = _e207 + (_e208 * _e209);
                }
                float _e215 = medium;
                float through_2 = metal::exp((-(way_4) * 1000.0f) / metal::max(_e215 - 2.0f, 0.01f));
                int _e222 = i;
                if (_e222 < 3) {
                    float _e225 = cloud;
                    float _e226 = clearSoFar;
                    cloud = _e225 + (_e226 * (1.0f - through_2));
                    float _e231 = clearSoFar;
                    clearSoFar = _e231 * through_2;
                }
                metal::float3 _e233 = weight;
                metal::float3 _e234 = color;
                weight = _e233 * (metal::pow(_e234, metal::mk_float3(way_4 / 0.004f)) * through_2);
            }
            if (!(_e170.hit)) {
                metal::float3 _e243 = light;
                metal::float3 _e244 = weight;
                metal::float3 _e245 = orig;
                metal::float3 _e246 = dir;
                metal::float3 _e251 = environment(_e245, _e246, 1000000000000.0f, 1.0f, metal::mk_float3(1.0f), uPt, sLinear, envTable, tHdri, _buffer_sizes);
                light = _e243 + (_e244 * _e251);
                done = true;
                break;
            }
            if (!(_e170.isFloor)) {
                local_3 = metal::dot(_e170.cut, _e170.cut) > 0.5f;
            } else {
                local_3 = true;
            }
            bool _e265 = local_3;
            opaque = _e265;
            bool _e269 = opaque;
            if (!(_e269)) {
                BvhTri _e272 = readTriangle(_e170.triIdx, bvhTris, bvhTriTail, _buffer_sizes);
                tri = _e272;
                uint _e275 = tri.matIdx;
                BvhMat _e277 = bvhMats[_e275];
                mat = _e277;
                float _e279 = mat.medium;
                if (!((_e279 < 2.0f))) {
                    bool _e285 = fieldOn(uFields);
                    local_4 = _e285;
                } else {
                    local_4 = true;
                }
                bool _e287 = local_4;
                opaque = _e287;
            }
            bool _e288 = opaque;
            if (_e288) {
                metal::float3 _e289 = light;
                metal::float3 _e290 = weight;
                metal::float3 _e291 = orig;
                metal::float3 _e292 = dir;
                Surface _e293 = buildHitSurface(_e170, _e291, _e292, bvhTris, bvhTriTail, uPt, sLinear, bvhMats, tMarkings, uFields, fieldAt, stepAcross, stepDown, copperHere, tBoardTopBC, tBoardBotBC, tBoardTopSurface, tBoardBotSurface, _buffer_sizes);
                metal::float3 _e294 = dir;
                metal::float3 _e296 = plainLight(_e293, -(_e294), sought, bvhNodes, bvhTris, bvhTriTail, uPt, tBoardTopLayers, sLinear, tBoardBotLayers, bvhMats, tMarkings, shadowTint, tHdri, lamps, _buffer_sizes);
                light = _e289 + (_e290 * _e296);
                done = true;
                break;
            }
            metal::float3 _e301 = tri.n0_;
            metal::float3 _e309 = tri.n1_;
            metal::float3 _e314 = tri.n2_;
            metal::float3 N_3 = metal::normalize(((_e301 * ((1.0f - _e170.u) - _e170.v)) + (_e309 * _e170.u)) + (_e314 * _e170.v));
            metal::float3 _e320 = tri.e1_;
            metal::float3 _e322 = tri.e2_;
            metal::float3 _e324 = dir;
            metal::float3 _e327 = tri.e1_;
            metal::float3 _e329 = tri.e2_;
            bool leaving_1 = (metal::dot(metal::cross(_e320, _e322), _e324) * metal::sign(metal::dot(metal::cross(_e327, _e329), N_3))) > 0.0f;
            metal::float3 _e336 = orig;
            metal::float3 _e337 = dir;
            metal::float3 p_14 = _e336 + (_e337 * _e170.t);
            metal::float3 n_5 = leaving_1 ? -(N_3) : N_3;
            float eta_2 = leaving_1 ? IOR : 0.6666667f;
            metal::float3 _e346 = dir;
            float _e352 = fresnelDielectric(metal::clamp(-(metal::dot(_e346, n_5)), 0.001f, 1.0f), eta_2);
            if (_e352 > 0.5f) {
                metal::float3 _e355 = weight;
                weight = _e355 * _e352;
                metal::float3 _e357 = dir;
                dir = metal::reflect(_e357, n_5);
                orig = p_14 + (n_5 * 0.000005f);
            } else {
                metal::float3 _e362 = weight;
                weight = _e362 * (1.0f - _e352);
                metal::float3 _e366 = dir;
                dir = metal::normalize(metal::refract(_e366, n_5, eta_2));
                orig = p_14 - (n_5 * 0.000005f);
                float _e373 = mat.medium;
                medium = leaving_1 ? 0.0f : _e373;
                metal::float4 _e377 = mat.baseColor;
                color = metal::max(_e377.xyz, metal::mk_float3(0.004f));
                lit = -1;
                if (!(leaving_1)) {
                    metal::float3 _e384 = orig;
                    int _e385 = lampRound(_e384, lamps, _buffer_sizes);
                    lit = _e385;
                }
            }
        }
    }
    bool _e389 = done;
    if (!(_e389)) {
        float _e391 = cloud;
        float _e392 = clearSoFar;
        cloud = metal::min(1.0f, _e391 + (_e392 * 0.5f));
    }
    metal::float3 _e399 = light;
    float _e405 = cloud;
    outAlbedo.write(metal::mk_float4(metal::clamp(_e399, metal::mk_float3(0.0f), metal::mk_float3(40.0f)), metal::clamp(_e405, 0.001f, 1.0f)), metal::mk_uint2(px_1));
    return;
}

struct Bound {
    const type_4* bvhNodes;
    const type_5* bvhTris;
    const type_5* bvhTriTail;
    const PathTraceUniforms* uPt;
    metal::texture2d<float, metal::access::sample> tBoardTopLayers;
    metal::sampler sLinear;
    metal::texture2d<float, metal::access::sample> tBoardBotLayers;
    const type_12* bvhMats;
    metal::texture2d<float, metal::access::sample> tMarkings;
    const Fields* uFields;
    const type_17* fieldAt;
    const type_17* envTable;
    metal::texture2d<float, metal::access::sample> tRT0_;
    metal::texture2d<float, metal::access::sample> tRT1_;
    metal::texture2d<float, metal::access::sample> tRT2_;
    metal::texture2d<float, metal::access::sample> tRT3_;
    metal::texture2d<float, metal::access::sample> tRT4_;
    metal::depth2d<float, metal::access::sample> tDepth;
    metal::texture2d<float, metal::access::sample> tHdri;
    metal::texture2d<float, metal::access::sample> tBoardTopBC;
    metal::texture2d<float, metal::access::sample> tBoardBotBC;
    metal::texture2d<float, metal::access::sample> tBoardTopSurface;
    metal::texture2d<float, metal::access::sample> tBoardBotSurface;
    const Lamps* lamps;
    metal::texture2d<float, metal::access::write> outHdr;
    metal::texture2d<float, metal::access::write> outAlbedo;
    metal::texture2d<float, metal::access::write> outNormal;
    const _mslBufferSizes* _buffer_sizes;
};
void run(const Bound& b, uint x, uint y) { cs_main(metal::uint3{x, y, 0}, *b.bvhNodes, *b.bvhTris, *b.bvhTriTail, *b.uPt, b.tBoardTopLayers, b.sLinear, b.tBoardBotLayers, *b.bvhMats, b.tMarkings, *b.uFields, *b.fieldAt, *b.envTable, b.tRT0_, b.tRT1_, b.tRT2_, b.tRT3_, b.tRT4_, b.tDepth, b.tHdri, b.tBoardTopBC, b.tBoardBotBC, b.tBoardTopSurface, b.tBoardBotSurface, *b.lamps, b.outHdr, b.outAlbedo, b.outNormal, *b._buffer_sizes); }

}
