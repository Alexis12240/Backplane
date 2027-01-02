#include "Renderer.h"
#include "EnvTable.h"
#include <stb_image.h>

#ifdef SEXCRANDR_HAS_PNG
#include <png.h>
#else
#include <stb_image_write.h>
#endif

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstring>
#include <cstdlib>
#include <iostream>
#include <string_view>
#include <future>
#ifdef _MSC_VER
#include <intrin.h>
#endif
#ifdef _WIN32
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#elif defined(__linux__)
#include <sys/resource.h>
#include <sys/syscall.h>
#include <unistd.h>
#elif defined(__APPLE__)
#include <pthread.h>
#endif

namespace sexcrandr::wgpu_app {

namespace {

struct alignas(16) ShadowUboData {
    float lightVP[16];
    float model[16];
    float clipMin[4];
    float clipMax[4];
};

struct alignas(16) FrameUboData {
    float viewProj[16];
    float invViewProj[16];
    float model[16];
    float cameraPos[4];
    float clipMin[4];
    float clipMax[4];
    float boardParams[4];
    float boardParams2[4];
    float maskTint[4];
    float maskBare[4];
    float floorParams[4];
    float matParams[4];
    float matLogoRect[4];
    float deskColor[4];
    float wipe[4];
    float fine[4];
};

struct alignas(16) MatUboData {
    float baseColor[4];
    float factors[4];
    float brush[4];
    float maps[4];
    float medium[4];
};

// World-space rectangular emitters shared by raster and ray lighting.
// The fourth components pack half-extents, inverse spread and area.
struct alignas(16) StudioPanel {
    float center[4], right[4], up[4], normal[4], radiance[4];
};

struct alignas(16) LightUboData {
    float viewProj[16];
    float invViewProj[16];
    float lightVP[16];
    float cameraPos[4];
    float studio[4];
    float lightParams[4];
    float screenParams[4];
    float keyDir[4];
    float bgParams[4];
    StudioPanel panels[4];
    RoomLight room;
    float pastViewProj[16];
    float past[4]; // x whether there is a picture before, y whether the view moves
    float above[4]; // of mAbove: x half over its half width, y and z the height of a depth d is y - z * d, w whether it is there
};

struct alignas(16) PathTraceUboData {
    float invViewProj[16];
    float cameraPos[4];
    float studio[4];
    float lightParams[4];
    float screenInfo[4];
    float bgParams[4];
    float matTint[4];
    float floorInfo[4];
    StudioPanel panels[4];
    float clipMin[4];
    float clipMax[4];
};

struct alignas(16) PostUboData {
    float sampleIndex;
    float exposure;
    float bloomAmount;
    float vignette;
    float toneMode;
    float width;
    float height;
    float filterMode;
    float coc[4]; // pixel radius = abs(depth * coc.x + coc.y)
    float shift[4];
};

} // namespace

Mat4 DeferredRenderer::assemblyMatrix(bool flipBack) const {
    constexpr float floorClearance = 0.00002f;
    const float cxM = mManifest.boardCenterX_mm * 0.001f;
    const float czM = mManifest.boardCenterZ_mm * 0.001f;
    const float midYM = 0.5f * (mManifest.boardYBot_mm + mManifest.boardYTop_mm) * 0.001f;
    const float lowestY = flipBack ? (midYM - mScene.assemblyMax.y) : (mScene.assemblyMin.y - midYM);
    const float liftY = -lowestY + floorClearance;
    Mat4 toCenter = Mat4::translation({-cxM, -midYM, -czM});
    Mat4 pose = flipBack ? Mat4::rotationZ(kPi) : Mat4::identity();
    return Mat4::translation({0.0f, liftY, 0.0f}) * pose * toCenter;
}

float DeferredRenderer::topPlaneY(bool flipBack) const {
    constexpr float floorClearance = 0.00002f;
    const float midYM = 0.5f * (mManifest.boardYBot_mm + mManifest.boardYTop_mm) * 0.001f;
    const float lowestY = flipBack ? (midYM - mScene.assemblyMax.y) : (mScene.assemblyMin.y - midYM);
    const float liftY = -lowestY + floorClearance;
    return liftY + (flipBack ? (midYM - mManifest.boardYBot_mm * 0.001f)
                             : (mManifest.boardYTop_mm * 0.001f - midYM));
}

#if defined(SEXCRANDR_CPU_TRACE) || defined(SEXCRANDR_CPU_FINISH)
bool CpuTrace::able() {
    static const bool can = [] {
        const char* said = std::getenv("SEXCRANDR_CPU");
        if (said && *said == '0') return false;
#ifdef _MSC_VER
        int a[4], b[4];
        __cpuid(a, 1);
        __cpuidex(b, 7, 0);
        constexpr int kFirst = 1 << 12 | 1 << 27 | 1 << 28 | 1 << 29; // FMA, XSAVE in use, AVX, F16C
        return (a[2] & kFirst) == kFirst && (_xgetbv(0) & 6) == 6 && (b[1] & (1 << 5)) && (b[1] & (1 << 3));
#else
        return __builtin_cpu_supports("avx2") && __builtin_cpu_supports("fma") && __builtin_cpu_supports("f16c") && __builtin_cpu_supports("bmi");
#endif
    }();
    return can;
}
#endif

bool DeferredRenderer::init(const WgpuContext& ctx, const std::filesystem::path& assetsDir,
                            const std::filesystem::path& shadersDir, WGPUTextureFormat displayFormat) {
    mDisplayFormat = displayFormat;

    WGPUSamplerDescriptor sd{};
    sd.magFilter = WGPUFilterMode_Linear;
    sd.minFilter = WGPUFilterMode_Linear;
    sd.mipmapFilter = WGPUMipmapFilterMode_Linear;
    sd.addressModeU = WGPUAddressMode_Repeat;
    sd.addressModeV = WGPUAddressMode_Repeat;
    sd.addressModeW = WGPUAddressMode_Repeat;
    sd.maxAnisotropy = 8;
    mLinearSampler = wgpuDeviceCreateSampler(ctx.device, &sd);

    WGPUSamplerDescriptor csd = sd;
    csd.magFilter = WGPUFilterMode_Nearest;
    csd.minFilter = WGPUFilterMode_Nearest;
    csd.mipmapFilter = WGPUMipmapFilterMode_Nearest;
    csd.addressModeU = WGPUAddressMode_ClampToEdge;
    csd.addressModeV = WGPUAddressMode_ClampToEdge;
    csd.addressModeW = WGPUAddressMode_ClampToEdge;
    csd.maxAnisotropy = 1;
    mClampSampler = wgpuDeviceCreateSampler(ctx.device, &csd);

    mWhiteTex = ctx.createSolidTexture(255, 255, 255, 255, false);
    mBlackTex = ctx.createSolidTexture(0, 0, 0, 0, false);
    mFlatNormalTex = ctx.createSolidTexture(128, 128, 255, 255, false);
    mHdriTex = ctx.loadHdrTexture("");
    mRtIndirect = ctx.createSolidTexture(0, 0, 0, 0, false);

    auto logoPath = assetsDir / "mat_logo.png";
    mMatLogoTex = std::filesystem::is_regular_file(logoPath) ? ctx.loadPngTexture(logoPath, false, true)
                                                     : ctx.createSolidTexture(0, 0, 0, 0, false);
    mFloorShadowTex = ctx.createSolidTexture(255, 255, 255, 255, false);

    mShadowUbo = ctx.createBuffer(nullptr, sizeof(ShadowUboData), WGPUBufferUsage_Uniform | WGPUBufferUsage_CopyDst, "shadow_ubo");
    mFrameUbo = ctx.createBuffer(nullptr, sizeof(FrameUboData), WGPUBufferUsage_Uniform | WGPUBufferUsage_CopyDst, "frame_ubo");
    mLightUbo = ctx.createBuffer(nullptr, sizeof(LightUboData), WGPUBufferUsage_Uniform | WGPUBufferUsage_CopyDst, "light_ubo");
    mPtUbo = ctx.createBuffer(nullptr, sizeof(PathTraceUboData), WGPUBufferUsage_Uniform | WGPUBufferUsage_CopyDst, "pt_ubo");
    mPostUbo = ctx.createBuffer(nullptr, sizeof(PostUboData), WGPUBufferUsage_Uniform | WGPUBufferUsage_CopyDst, "post_ubo");

    MatUboData slateMat{};
    slateMat.maps[3] = static_cast<float>(MeshRole::Slate);
    mSlateMatUbo = ctx.createBuffer(&slateMat, sizeof(slateMat), WGPUBufferUsage_Uniform | WGPUBufferUsage_CopyDst, "slate_mat_ubo");

    // Large floor / cutting mat plane at y = 0 (3 m x 3 m)
    const float S = 1.5f;
    const GpuVertex slateVerts[4] = {
        {{-S, 0, -S}, {0, 1, 0}, {1, 0, 0, 1}, {0, 0}},
        {{ S, 0, -S}, {0, 1, 0}, {1, 0, 0, 1}, {1, 0}},
        {{ S, 0,  S}, {0, 1, 0}, {1, 0, 0, 1}, {1, 1}},
        {{-S, 0,  S}, {0, 1, 0}, {1, 0, 0, 1}, {0, 1}},
    };
    const uint32_t slateIdx[6] = {0, 2, 1, 0, 3, 2};
    mSlateVertexBuf = ctx.createBuffer(slateVerts, sizeof(slateVerts), WGPUBufferUsage_Vertex, "slate_vb");
    mSlateIndexBuf = ctx.createBuffer(slateIdx, sizeof(slateIdx), WGPUBufferUsage_Index, "slate_ib");

    // Shadow map depth texture
    mShadowDepth = ctx.createRenderTarget(kShadowSize, kShadowSize, WGPUTextureFormat_Depth32Float, 0, "shadow_depth");
    mAbove = ctx.createRenderTarget(kAboveSize, kAboveSize, WGPUTextureFormat_Depth32Float, 0, "above");
    mAboveUbo = ctx.createBuffer(nullptr, sizeof(ShadowUboData), WGPUBufferUsage_Uniform | WGPUBufferUsage_CopyDst, "above_ubo");

    createPipelines(ctx, shadersDir, displayFormat);

    // Slate material bind group
    WGPUBindGroupEntry smE[5]{};
    smE[0].binding = 0; smE[0].buffer = mSlateMatUbo; smE[0].size = sizeof(MatUboData);
    smE[1].binding = 1; smE[1].textureView = mWhiteTex.view;
    smE[2].binding = 2; smE[2].textureView = mWhiteTex.view;
    smE[3].binding = 3; smE[3].textureView = mFlatNormalTex.view;
    smE[4].binding = 4; smE[4].textureView = mBlackTex.view;
    WGPUBindGroupDescriptor smD{};
    smD.layout = mMatBGL; smD.entryCount = 5; smD.entries = smE;
    mSlateMatBG = wgpuDeviceCreateBindGroup(ctx.device, &smD);

    return mGBufPipe[0] != nullptr && mLightPipe != nullptr && mAccumPipe != nullptr;
}

void DeferredRenderer::shadowGroups(const WgpuContext& ctx) {
    WGPUBindGroupEntry e[2]{};
    e[0].binding = 0; e[0].size = sizeof(ShadowUboData);
    e[1].binding = 1; e[1].buffer = mPartsBuf; e[1].size = WGPU_WHOLE_SIZE;
    WGPUBindGroupDescriptor d{};
    d.layout = mShadowBGL; d.entryCount = 2; d.entries = e;
    for (auto [group, from] : {std::pair{&mShadowBG, mShadowUbo}, std::pair{&mAboveBG, mAboveUbo}}) {
        if (*group) wgpuBindGroupRelease(*group);
        e[0].buffer = from;
        *group = wgpuDeviceCreateBindGroup(ctx.device, &d);
    }
}

std::map<std::string, std::pair<Vec3, Vec3>> DeferredRenderer::partBounds() const {
    std::map<std::string, std::pair<Vec3, Vec3>> out;
    for (const auto& run : mScene.runs) {
        auto& [lo, hi] = out.try_emplace(mScene.parts[run.part], Vec3{1e9f, 1e9f, 1e9f}, Vec3{-1e9f, -1e9f, -1e9f}).first->second;
        for (uint32_t i = 0; i < run.indexCount; ++i) {
            const float* p = mScene.vertices[mScene.indices[run.firstIndex + i]].pos;
            lo = vmin(lo, {p[0], p[1], p[2]});
            hi = vmax(hi, {p[0], p[1], p[2]});
        }
    }
    return out;
}

void DeferredRenderer::build(const WgpuContext& ctx, const Building& built) {
    const float half = mManifest.boardSizeX_mm * 0.0005f + 0.0002f;
    const float layers[4] = {built.copper, built.mask, built.silk, built.solder};
    for (int i = 0; i < 4; ++i) mWipe[i] = layers[i] >= 1.0f ? 1e9f : -half + 2.0f * half * layers[i];
    if (built.parts.empty() && !mPartsMoved) return;
    mBuilt = built;
    writeParts(ctx);
    mPartsMoved = !built.parts.empty();
}

void DeferredRenderer::writeParts(const WgpuContext& ctx) {
    std::vector<std::array<float, 8>> at = mPartsAt;
    const size_t parts = mScene.parts.size();
    for (size_t i = 0; i < at.size(); ++i) {
        const float way = at[i][5];
        at[i][5] = 0;
        // a piece comes with its part
        const bool piece = i > parts;
        const size_t of = piece ? mScene.moving[i - parts - 1] + 1 : i;
        if (of >= 1 && of <= mBuilt.parts.size()) {
            const auto& b = mBuilt.parts[of - 1];
            at[i][3] = b.size;
            at[i][5] = way * b.lift;
            if (piece) for (int k = 0; k < 3; ++k) at[i][4 + k] += (mPartsAt[of][k] - at[i][k]) * (1.0f - b.size);
        }
        if (piece) {
            const auto& m = mMoved[i - parts - 1];
            at[i][4] += m.off.x; at[i][5] += m.off.y; at[i][6] += m.off.z; at[i][7] = m.turn;
        }
    }
    wgpuQueueWriteBuffer(ctx.queue, mPartsBuf, 0, at.data(), at.size() * sizeof(at[0]));
    mAboveKnown = false; // the heights are of the parts as they stand
}

bool DeferredRenderer::pose(const WgpuContext& ctx, const std::string& ref, float down, float turn) {
    for (size_t i = 0; i < mScene.moving.size(); ++i) {
        if (mScene.parts[mScene.moving[i]] != ref) continue;
        const float way = mPartsAt[1 + mScene.parts.size() + i][5]; // up, from its side of the board
        auto& m = mMoved[i];
        if (m.off.y == -way * down && m.turn == -way * turn) return false;
        m.off = {0, -way * down, 0};
        m.turn = -way * turn;
        ++mPosed;
        writeParts(ctx);
        return true;
    }
    return false;
}

void DeferredRenderer::createPipelines(const WgpuContext& ctx, const std::filesystem::path& shadersDir,
                                       WGPUTextureFormat displayFormat) {
    mShaderDir = shadersDir;
    // The driver compiles each on one core, and a slow one takes seconds: all at once.
    // 1. Shadow pipeline
    auto shadow = std::async(std::launch::async, [&] {
        WGPUBindGroupLayoutEntry e[2]{};
        e[0].binding = 0;
        e[0].visibility = WGPUShaderStage_Vertex | WGPUShaderStage_Fragment;
        e[0].buffer.type = WGPUBufferBindingType_Uniform;
        e[1].binding = 1;
        e[1].visibility = WGPUShaderStage_Vertex;
        e[1].buffer.type = WGPUBufferBindingType_ReadOnlyStorage;
        WGPUBindGroupLayoutDescriptor d{}; d.entryCount = 2; d.entries = e;
        mShadowBGL = wgpuDeviceCreateBindGroupLayout(ctx.device, &d);

        WGPUPipelineLayoutDescriptor pld{}; pld.bindGroupLayoutCount = 1; pld.bindGroupLayouts = &mShadowBGL;
        WGPUPipelineLayout pl = wgpuDeviceCreatePipelineLayout(ctx.device, &pld);

        WGPUShaderModule mod = ctx.loadShaderFile(shadersDir / "shadow.wgsl");
        WGPUVertexAttribute attr{};
        attr.format = WGPUVertexFormat_Float32x3; attr.offset = 0; attr.shaderLocation = 0;
        WGPUVertexBufferLayout vbl{};
        vbl.arrayStride = sizeof(GpuVertex); vbl.stepMode = WGPUVertexStepMode_Vertex;
        vbl.attributeCount = 1; vbl.attributes = &attr;
        WGPUVertexAttribute part{};
        part.format = WGPUVertexFormat_Uint32; part.offset = 0; part.shaderLocation = 4;
        WGPUVertexBufferLayout buffers[2] = {vbl, {}};
        buffers[1].arrayStride = sizeof(uint32_t); buffers[1].stepMode = WGPUVertexStepMode_Vertex;
        buffers[1].attributeCount = 1; buffers[1].attributes = &part;

        WGPUDepthStencilState ds{};
        ds.format = WGPUTextureFormat_Depth32Float;
        ds.depthWriteEnabled = WGPUOptionalBool_True;
        ds.depthCompare = WGPUCompareFunction_Less;
        ds.depthBias = 2;
        ds.depthBiasSlopeScale = 1.5f;

        WGPUFragmentState frag{};
        frag.module = mod; frag.entryPoint = wgpuStr("fs_main"); frag.targetCount = 0;

        WGPURenderPipelineDescriptor rpd{};
        rpd.label = wgpuStr("shadow_pipe");
        rpd.layout = pl;
        rpd.vertex.module = mod; rpd.vertex.entryPoint = wgpuStr("vs_main");
        rpd.vertex.bufferCount = 2; rpd.vertex.buffers = buffers;
        rpd.primitive.topology = WGPUPrimitiveTopology_TriangleList;
        rpd.primitive.cullMode = WGPUCullMode_None;
        rpd.depthStencil = &ds;
        rpd.multisample.count = 1; rpd.multisample.mask = 0xFFFFFFFFu;
        rpd.fragment = &frag;
        mShadowPipe = wgpuDeviceCreateRenderPipeline(ctx.device, &rpd);
        wgpuShaderModuleRelease(mod);
        wgpuPipelineLayoutRelease(pl);
    });

    // 2. G-Buffer pipeline (5 x RGBA16Float MRTs + Depth32Float)
    auto gbuffer = std::async(std::launch::async, [&] {
        WGPUBindGroupLayoutEntry fe[5]{};
        fe[0].binding = 0; fe[0].visibility = WGPUShaderStage_Vertex | WGPUShaderStage_Fragment; fe[0].buffer.type = WGPUBufferBindingType_Uniform;
        fe[1].binding = 1; fe[1].visibility = WGPUShaderStage_Fragment; fe[1].sampler.type = WGPUSamplerBindingType_Filtering;
        fe[2].binding = 2; fe[2].visibility = WGPUShaderStage_Fragment; fe[2].texture.sampleType = WGPUTextureSampleType_Float; fe[2].texture.viewDimension = WGPUTextureViewDimension_2D;
        fe[3].binding = 3; fe[3].visibility = WGPUShaderStage_Fragment; fe[3].texture.sampleType = WGPUTextureSampleType_Float; fe[3].texture.viewDimension = WGPUTextureViewDimension_2D;
        fe[4].binding = 4; fe[4].visibility = WGPUShaderStage_Vertex; fe[4].buffer.type = WGPUBufferBindingType_ReadOnlyStorage;
        WGPUBindGroupLayoutDescriptor fd{}; fd.entryCount = 5; fd.entries = fe;
        mFrameBGL = wgpuDeviceCreateBindGroupLayout(ctx.device, &fd);

        WGPUBindGroupLayoutEntry me[5]{};
        me[0].binding = 0; me[0].visibility = WGPUShaderStage_Vertex | WGPUShaderStage_Fragment; me[0].buffer.type = WGPUBufferBindingType_Uniform;
        for (int i = 1; i <= 4; ++i) {
            me[i].binding = static_cast<uint32_t>(i);
            me[i].visibility = WGPUShaderStage_Fragment;
            me[i].texture.sampleType = WGPUTextureSampleType_Float;
            me[i].texture.viewDimension = WGPUTextureViewDimension_2D;
        }
        WGPUBindGroupLayoutDescriptor md{}; md.entryCount = 5; md.entries = me;
        mMatBGL = wgpuDeviceCreateBindGroupLayout(ctx.device, &md);

        createSurfacePipes(ctx, mGBufPipe, "fs_main", 5);
    });

    // 3. Deferred Lighting pipeline (full-screen triangle -> RGBA32Float HDR)
    auto light = std::async(std::launch::async, [&] {
        WGPUBindGroupLayoutEntry le[15]{};
        le[0].binding = 0; le[0].visibility = WGPUShaderStage_Fragment; le[0].buffer.type = WGPUBufferBindingType_Uniform;
        le[1].binding = 1; le[1].visibility = WGPUShaderStage_Fragment; le[1].sampler.type = WGPUSamplerBindingType_Filtering;
        le[2].binding = 2; le[2].visibility = WGPUShaderStage_Fragment; le[2].sampler.type = WGPUSamplerBindingType_NonFiltering;
        for (int i = 3; i <= 7; ++i) {
            le[i].binding = static_cast<uint32_t>(i);
            le[i].visibility = WGPUShaderStage_Fragment;
            le[i].texture.sampleType = WGPUTextureSampleType_Float;
            le[i].texture.viewDimension = WGPUTextureViewDimension_2D;
        }
        le[8].binding = 8; le[8].visibility = WGPUShaderStage_Fragment; le[8].texture.sampleType = WGPUTextureSampleType_Depth; le[8].texture.viewDimension = WGPUTextureViewDimension_2D;
        le[9].binding = 9; le[9].visibility = WGPUShaderStage_Fragment; le[9].texture.sampleType = WGPUTextureSampleType_Depth; le[9].texture.viewDimension = WGPUTextureViewDimension_2D;
        le[10].binding = 10; le[10].visibility = WGPUShaderStage_Fragment; le[10].texture.sampleType = WGPUTextureSampleType_Float; le[10].texture.viewDimension = WGPUTextureViewDimension_2D;
        le[11].binding = 11; le[11].visibility = WGPUShaderStage_Fragment; le[11].texture.sampleType = WGPUTextureSampleType_Float; le[11].texture.viewDimension = WGPUTextureViewDimension_2D;

        le[12] = le[11]; le[12].binding = 12;
        le[13] = le[9]; le[13].binding = 13;

        le[14].binding = 14; le[14].visibility = WGPUShaderStage_Fragment; le[14].buffer.type = WGPUBufferBindingType_ReadOnlyStorage;

        WGPUBindGroupLayoutDescriptor ld{}; ld.entryCount = 15; ld.entries = le;
        mLightBGL = wgpuDeviceCreateBindGroupLayout(ctx.device, &ld);

        WGPUPipelineLayoutDescriptor pld{}; pld.bindGroupLayoutCount = 1; pld.bindGroupLayouts = &mLightBGL;
        WGPUPipelineLayout pl = wgpuDeviceCreatePipelineLayout(ctx.device, &pld);
        WGPUShaderModule mod = ctx.loadShaderFile(shadersDir / "deferred_lighting.wgsl", {shadersDir / "lamps.wgsl"});

        WGPUColorTargetState ct{};
        ct.format = WGPUTextureFormat_RGBA32Float;
        ct.writeMask = WGPUColorWriteMask_All;

        WGPUFragmentState frag{};
        frag.module = mod; frag.entryPoint = wgpuStr("fs_main");
        frag.targetCount = 1; frag.targets = &ct;

        WGPURenderPipelineDescriptor rpd{};
        rpd.label = wgpuStr("deferred_lighting_pipe");
        rpd.layout = pl;
        rpd.vertex.module = mod; rpd.vertex.entryPoint = wgpuStr("vs_main");
        rpd.primitive.topology = WGPUPrimitiveTopology_TriangleList;
        rpd.multisample.count = 1; rpd.multisample.mask = 0xFFFFFFFFu;
        rpd.fragment = &frag;
        mLightPipe = wgpuDeviceCreateRenderPipeline(ctx.device, &rpd);
        wgpuShaderModuleRelease(mod);
        wgpuPipelineLayoutRelease(pl);
    });

    // 4. Accumulate & Tonemap pipelines
    {
        WGPUBindGroupLayoutEntry pe[6]{};
        pe[0].binding = 0; pe[0].visibility = WGPUShaderStage_Fragment; pe[0].buffer.type = WGPUBufferBindingType_Uniform;
        pe[1].binding = 1; pe[1].visibility = WGPUShaderStage_Fragment; pe[1].sampler.type = WGPUSamplerBindingType_NonFiltering;
        pe[2].binding = 2; pe[2].visibility = WGPUShaderStage_Fragment; pe[2].texture.sampleType = WGPUTextureSampleType_UnfilterableFloat; pe[2].texture.viewDimension = WGPUTextureViewDimension_2D;
        pe[3].binding = 3; pe[3].visibility = WGPUShaderStage_Fragment; pe[3].texture.sampleType = WGPUTextureSampleType_UnfilterableFloat; pe[3].texture.viewDimension = WGPUTextureViewDimension_2D;
        pe[4].binding = 4; pe[4].visibility = WGPUShaderStage_Fragment;
        pe[4].texture.sampleType = WGPUTextureSampleType_Depth;
        pe[4].texture.viewDimension = WGPUTextureViewDimension_2D;
        pe[5] = pe[3];
        pe[5].binding = 5;
        WGPUBindGroupLayoutDescriptor pd{}; pd.entryCount = 6; pd.entries = pe;
        mPostBGL = wgpuDeviceCreateBindGroupLayout(ctx.device, &pd);

        WGPUPipelineLayoutDescriptor pld{}; pld.bindGroupLayoutCount = 1; pld.bindGroupLayouts = &mPostBGL;
        WGPUPipelineLayout pl = wgpuDeviceCreatePipelineLayout(ctx.device, &pld);
        WGPUShaderModule mod = ctx.loadShaderFile(shadersDir / "accum_tonemap.wgsl");

        auto makePostPipe = [&](const char* entry, WGPUTextureFormat fmt, const char* label, size_t targets = 1, const WGPUBlendState* blend = nullptr) {
            WGPUColorTargetState ct[2]{};
            for (auto& c : ct) { c.format = fmt; c.blend = blend; c.writeMask = WGPUColorWriteMask_All; }
            WGPUFragmentState frag{};
            frag.module = mod; frag.entryPoint = wgpuStr(entry);
            frag.targetCount = targets; frag.targets = ct;
            WGPURenderPipelineDescriptor rpd{};
            rpd.label = wgpuStr(label);
            rpd.layout = pl;
            rpd.vertex.module = mod; rpd.vertex.entryPoint = wgpuStr("vs_main");
            rpd.primitive.topology = WGPUPrimitiveTopology_TriangleList;
            rpd.multisample.count = 1; rpd.multisample.mask = 0xFFFFFFFFu;
            rpd.fragment = &frag;
            return wgpuDeviceCreateRenderPipeline(ctx.device, &rpd);
        };

        auto accum = std::async(std::launch::async, [&] {
            mAccumPipe = makePostPipe("fs_accum", WGPUTextureFormat_RGBA32Float, "accum_pipe");
        });
        auto tone = std::async(std::launch::async, [&] {
            mTonemapDisplayPipe = makePostPipe("fs_tonemap", displayFormat, "tonemap_display_pipe");
        });
        mTonemapRgba8Pipe = makePostPipe("fs_tonemap", WGPUTextureFormat_RGBA8Unorm, "tonemap_rgba8_pipe");
        accum.get();
        tone.get();
        mLensPipe = makePostPipe("fs_lens", WGPUTextureFormat_RGBA16Float, "lens_pipe");
        mWidestPipe = makePostPipe("fs_widest", WGPUTextureFormat_RGBA16Float, "widest_pipe");
        WGPUBlendState average{};
        average.color = {WGPUBlendOperation_Add, WGPUBlendFactor_Constant, WGPUBlendFactor_OneMinusConstant};
        average.alpha = average.color;
        mGuidesPipe = makePostPipe("fs_guides", WGPUTextureFormat_RGBA16Float, "guides_pipe", 2, &average);
        mNearPipe = makePostPipe("fs_near", WGPUTextureFormat_RGBA16Float, "near_pipe");
        wgpuShaderModuleRelease(mod);
        wgpuPipelineLayoutRelease(pl);
    }

    shadow.get();
    gbuffer.get();
    light.get();
}

// One for each kind of surface, which are made side by side.
void DeferredRenderer::createSurfacePipes(const WgpuContext& ctx, WGPURenderPipeline (&pipes)[4], const char* entry, size_t targetCount) {
    WGPUBindGroupLayout bgls[3] = {mFrameBGL, mMatBGL, mHeat.mapLayout(ctx)};
    WGPUPipelineLayoutDescriptor pld{}; pld.bindGroupLayoutCount = 3; pld.bindGroupLayouts = bgls;
    WGPUPipelineLayout pl = wgpuDeviceCreatePipelineLayout(ctx.device, &pld);

    WGPUShaderModule mod = ctx.loadShaderFile(mShaderDir / "gbuffer.wgsl", {mShaderDir / "field.wgsl"});

    WGPUVertexAttribute attrs[4]{};
    attrs[0].format = WGPUVertexFormat_Float32x3; attrs[0].offset = offsetof(GpuVertex, pos);     attrs[0].shaderLocation = 0;
    attrs[1].format = WGPUVertexFormat_Float32x3; attrs[1].offset = offsetof(GpuVertex, normal);  attrs[1].shaderLocation = 1;
    attrs[2].format = WGPUVertexFormat_Float32x4; attrs[2].offset = offsetof(GpuVertex, tangent); attrs[2].shaderLocation = 2;
    attrs[3].format = WGPUVertexFormat_Float32x2; attrs[3].offset = offsetof(GpuVertex, uv);      attrs[3].shaderLocation = 3;

    WGPUVertexBufferLayout vbl{};
    vbl.arrayStride = sizeof(GpuVertex); vbl.stepMode = WGPUVertexStepMode_Vertex;
    vbl.attributeCount = 4; vbl.attributes = attrs;
    WGPUVertexAttribute part{};
    part.format = WGPUVertexFormat_Uint32; part.offset = 0; part.shaderLocation = 4;
    WGPUVertexBufferLayout buffers[2] = {vbl, {}};
    buffers[1].arrayStride = sizeof(uint32_t); buffers[1].stepMode = WGPUVertexStepMode_Vertex;
    buffers[1].attributeCount = 1; buffers[1].attributes = &part;

    WGPUColorTargetState targets[5]{};
    for (int i = 0; i < 5; ++i) {
        targets[i].format = WGPUTextureFormat_RGBA16Float;
        targets[i].writeMask = WGPUColorWriteMask_All;
    }

    WGPUDepthStencilState ds{};
    ds.format = WGPUTextureFormat_Depth32Float;
    ds.depthWriteEnabled = WGPUOptionalBool_True;
    ds.depthCompare = WGPUCompareFunction_Less;

    WGPUFragmentState frag{};
    frag.module = mod; frag.entryPoint = wgpuStr(entry);
    frag.targetCount = targetCount; frag.targets = targets;

    WGPURenderPipelineDescriptor rpd{};
    rpd.label = wgpuStr("gbuffer_pipe");
    rpd.layout = pl;
    rpd.vertex.module = mod; rpd.vertex.entryPoint = wgpuStr("vs_main");
    rpd.vertex.bufferCount = 2; rpd.vertex.buffers = buffers;
    rpd.primitive.topology = WGPUPrimitiveTopology_TriangleList;
    rpd.primitive.cullMode = WGPUCullMode_None;
    rpd.depthStencil = &ds;
    rpd.multisample.count = 1; rpd.multisample.mask = 0xFFFFFFFFu;
    rpd.fragment = &frag;
    const auto one = [&, rpd, frag](double surface) mutable {
        WGPUConstantEntry which{};
        which.key = wgpuStr("SURFACE"); which.value = surface;
        frag.constantCount = 1; frag.constants = &which;
        rpd.fragment = &frag;
        return wgpuDeviceCreateRenderPipeline(ctx.device, &rpd);
    };
    std::future<WGPURenderPipeline> each[4];
    for (int i = 0; i < 4; ++i) each[i] = std::async(std::launch::async, one, double(i));
    for (int i = 0; i < 4; ++i) pipes[i] = each[i].get();
    wgpuShaderModuleRelease(mod);
    wgpuPipelineLayoutRelease(pl);
}

// The thread this is called on works on what a view at rest will need, while the view may be moving: the picture goes first. Not without a card:
// the drawing has every core then, and what gives way to it never comes to an end. Clear bodies would stay solid for as long as the view moves.
static void givesWay(const WgpuContext& ctx) {
    if (ctx.software) return;
#ifdef _WIN32
    SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_LOWEST);
#elif defined(__linux__)
    setpriority(PRIO_PROCESS, static_cast<id_t>(syscall(SYS_gettid)), 10);
#elif defined(__APPLE__)
    pthread_set_qos_class_self_np(QOS_CLASS_UTILITY, 0);
#endif
}

// Only needed once the BVH is ready. Keep compilation off the initial raster path.
void DeferredRenderer::createTracePipeline(const WgpuContext& ctx) {
    const auto& shadersDir = mShaderDir;
    // 5. Stage 2 GPU Compute Multi-Bounce MIS Path Tracer / Real-Time RT GI pipeline
    if (std::filesystem::is_regular_file(shadersDir / "pathtrace.wgsl")) {
        WGPUBindGroupLayoutEntry e0[21]{};
        e0[0].binding = 0; e0[0].visibility = WGPUShaderStage_Compute; e0[0].buffer.type = WGPUBufferBindingType_Uniform;
        e0[1].binding = 1; e0[1].visibility = WGPUShaderStage_Compute; e0[1].sampler.type = WGPUSamplerBindingType_Filtering;
        for (int i = 2; i <= 4; ++i) {
            e0[i].binding = static_cast<uint32_t>(i);
            e0[i].visibility = WGPUShaderStage_Compute;
            e0[i].buffer.type = WGPUBufferBindingType_ReadOnlyStorage;
        }
        for (int i = 5; i <= 9; ++i) {
            e0[i].binding = static_cast<uint32_t>(i);
            e0[i].visibility = WGPUShaderStage_Compute;
            e0[i].texture.sampleType = WGPUTextureSampleType_Float;
            e0[i].texture.viewDimension = WGPUTextureViewDimension_2D;
        }
        e0[10].binding = 10; e0[10].visibility = WGPUShaderStage_Compute; e0[10].texture.sampleType = WGPUTextureSampleType_Depth; e0[10].texture.viewDimension = WGPUTextureViewDimension_2D;
        for (int i = 11; i <= 15; ++i) {
            e0[i].binding = static_cast<uint32_t>(i);
            e0[i].visibility = WGPUShaderStage_Compute;
            e0[i].texture.sampleType = WGPUTextureSampleType_Float;
            e0[i].texture.viewDimension = WGPUTextureViewDimension_2D;
        }
        e0[16] = e0[3];
        e0[16].binding = 16;
        e0[17] = e0[3];
        e0[17].binding = 17;
        for (uint32_t i = 18; i < 21; ++i) {
            e0[i] = e0[14];
            e0[i].binding = i;
        }
        WGPUBindGroupLayoutDescriptor d0{}; d0.entryCount = 21; d0.entries = e0;
#ifdef SEXCRANDR_RAYS
        if (ctx.rays) mPtBGL0 = bpRaysBindGroupLayout(ctx.device, &d0, 21);
#endif
        if (!mPtBGL0) mPtBGL0 = wgpuDeviceCreateBindGroupLayout(ctx.device, &d0);

        WGPUBindGroupLayoutEntry e1[3]{};
        for (int i = 0; i < 3; ++i) {
            e1[i].binding = static_cast<uint32_t>(i);
            e1[i].visibility = WGPUShaderStage_Compute;
            e1[i].storageTexture.access = WGPUStorageTextureAccess_WriteOnly;
            e1[i].storageTexture.format = i ? WGPUTextureFormat_RGBA16Float : WGPUTextureFormat_RGBA32Float;
            e1[i].storageTexture.viewDimension = WGPUTextureViewDimension_2D;
        }
        WGPUBindGroupLayoutDescriptor d1{}; d1.entryCount = 3; d1.entries = e1;
        mPtBGL1 = wgpuDeviceCreateBindGroupLayout(ctx.device, &d1);

        WGPUBindGroupLayout bgls[3] = {mPtBGL0, mPtBGL1, mHeat.mapLayout(ctx)};
        WGPUPipelineLayoutDescriptor pld{}; pld.bindGroupLayoutCount = 3; pld.bindGroupLayouts = bgls;
        WGPUPipelineLayout pl = wgpuDeviceCreatePipelineLayout(ctx.device, &pld);
        WGPUShaderModule mod =
            ctx.loadShaderFile(shadersDir / "pathtrace.wgsl", {shadersDir / (ctx.rays ? "rays.wgsl" : "tree.wgsl"), shadersDir / "field.wgsl", shadersDir / "lamps.wgsl"});

        const auto one = [&](const char* label, const char* entry) {
            WGPUComputePipelineDescriptor cpd{};
            cpd.label = wgpuStr(label);
            cpd.layout = pl;
            cpd.compute.module = mod;
            cpd.compute.entryPoint = wgpuStr(entry);
            return wgpuDeviceCreateComputePipeline(ctx.device, &cpd);
        };
        // Each keeps the driver on one core for long: side by side.
        auto clear = std::async(std::launch::async, [&] { givesWay(ctx); return one("clear_pipe", "cs_clear"); });
        if (Waves::able(ctx)) mWaves.create(ctx, shadersDir, bgls, [&] { givesWay(ctx); });
        else mPtPipe = one("pathtrace_pipe", "cs_main");
        mClearPipe = clear.get();
        wgpuShaderModuleRelease(mod);
        wgpuPipelineLayoutRelease(pl);
    }
}

// The largest shader: compiled out of the way, or the view would stop at its first rest.
void DeferredRenderer::prefetchTrace(const WgpuContext& ctx) {
    if (!mTracing.valid() && !traces())
        mTracing = std::async(std::launch::async, [this, &ctx] { givesWay(ctx); createTracePipeline(ctx); });
}

void DeferredRenderer::buildFloorShadowMap(const WgpuContext& ctx, bool flipBack) {
    // Soft analytical board perimeter shadow map (256x256, matches Filament floorShadowMap)
    const uint32_t N = 256;
    const float diag = 0.001f * std::hypot(mManifest.boardSizeX_mm, mManifest.boardSizeZ_mm);
    const float span = std::max(0.08f, diag * 2.2f);
    const float hx = mManifest.boardSizeX_mm * 0.0005f;
    const float hz = mManifest.boardSizeZ_mm * 0.0005f;
    std::vector<uint8_t> pixels(N * N * 4, 255);
    for (uint32_t y = 0; y < N; ++y) {
        float wz = ((static_cast<float>(y) + 0.5f) / N - 0.5f) * span;
        for (uint32_t x = 0; x < N; ++x) {
            float wx = ((static_cast<float>(x) + 0.5f) / N - 0.5f) * span;
            float dx = std::max(0.0f, std::abs(wx) - hx);
            float dz = std::max(0.0f, std::abs(wz) - hz);
            float d = std::hypot(dx, dz);
            // Smooth ambient contact drop-off right under and around the board footprint
            float under = (std::abs(wx) <= hx && std::abs(wz) <= hz) ? 0.30f : 1.0f;
            float halo = 1.0f - 0.62f * std::exp(-d / std::max(0.004f, diag * 0.065f));
            float v = std::min(under, halo);
            uint8_t b = static_cast<uint8_t>(std::clamp(v * 255.0f, 0.0f, 255.0f));
            uint8_t* p = &pixels[(y * N + x) * 4];
            p[0] = p[1] = p[2] = b; p[3] = 255;
        }
    }
    mFloorShadowTex.release();
    mFloorShadowTex = ctx.createTextureRGBA8(pixels.data(), N, N, false, true, "floor_shadow");
    (void)flipBack;

    if (mFrameBG) { wgpuBindGroupRelease(mFrameBG); mFrameBG = nullptr; }
    WGPUBindGroupEntry fe[5]{};
    fe[0].binding = 0; fe[0].buffer = mFrameUbo; fe[0].size = sizeof(FrameUboData);
    fe[1].binding = 1; fe[1].sampler = mLinearSampler;
    fe[2].binding = 2; fe[2].textureView = mFloorShadowTex.view;
    fe[3].binding = 3; fe[3].textureView = mMatLogoTex.view;
    fe[4].binding = 4; fe[4].buffer = mPartsBuf; fe[4].size = WGPU_WHOLE_SIZE;
    WGPUBindGroupDescriptor fbgd{};
    fbgd.layout = mFrameBGL; fbgd.entryCount = 5; fbgd.entries = fe;
    mFrameBG = wgpuDeviceCreateBindGroup(ctx.device, &fbgd);
}

// CPU-only work can run while the window acquires its GPU and compiles
// raster pipelines. Futures own the paths, including during early shutdown.
void DeferredRenderer::prefetchScene(const SceneManifest& manifest) {
    mGeometry = std::async(std::launch::async, [manifest] { return loadSceneGeometry(manifest); });
    const std::filesystem::path paths[] = {
        manifest.topBaseColor, manifest.botBaseColor, manifest.topSurface, manifest.botSurface,
        manifest.topNormal, manifest.botNormal, manifest.topLayers, manifest.botLayers
    };
    // Bound speculative memory to 512 MiB. Larger maps decode on demand.
    uint64_t budget = 512u << 20;
    for (size_t i = 0; i < mImages.size(); ++i) {
        int w, h, channels;
        auto name = paths[i].string();
        if (!stbi_info(name.c_str(), &w, &h, &channels) || w <= 0 || h <= 0) continue;
        uint64_t bytes = uint64_t(w)*h*4;
        if (bytes > budget) continue;
        budget -= bytes;
        mImages[i] = std::async(std::launch::async, [name] {
            BoardImage image;
            int channels;
            image.data.reset(stbi_load(name.c_str(), &image.w, &image.h, &channels, 4), stbi_image_free);
            return image;
        });
    }
}

bool DeferredRenderer::loadSample(const WgpuContext& ctx, const SceneManifest& manifest) {
    // Sizes that are no power of two and have mips, as a board's own.
    constexpr int kW = 48, kH = 36;
    for (auto& image : mImages) {
        std::promise<BoardImage> made;
        BoardImage flat{kW, kH, std::shared_ptr<unsigned char>(
            static_cast<unsigned char*>(std::malloc(kW * kH * 4)), std::free)};
        std::fill_n(flat.data.get(), kW * kH * 4, static_cast<unsigned char>(160));
        made.set_value(std::move(flat));
        image = made.get_future();
    }
    LoadedScene scene;
    scene.images.push_back({kW, kH, true, std::vector<uint8_t>(kW * kH * 4, 200)});
    scene.images.push_back({kW, kH, false, std::vector<uint8_t>(kW * kH * 4, 128)});
    scene.parts = {"A"};
    const float x = manifest.boardSizeX_mm * 0.0005f, z = manifest.boardSizeZ_mm * 0.0005f;
    const float bottom = manifest.boardYBot_mm * 0.001f, top = manifest.boardYTop_mm * 0.001f;
    auto quad = [&](MeshRole role, float y, float x0, float x1, bool up, float medium, bool transparent) {
        LoadedMaterial mat;
        mat.role = role;
        mat.medium = medium;
        mat.transparent = transparent;
        mat.metallic = role == MeshRole::Solder ? 1.0f : 0.0f;
        mat.clearcoat = 0.3f;
        if (role == MeshRole::Component && !transparent) {
            mat.baseColorTex = 0;
            mat.mrTex = mat.normalTex = 1;
        }
        LoadedSubmesh mesh;
        mesh.role = role;
        mesh.firstVertex = static_cast<uint32_t>(scene.vertices.size());
        mesh.firstIndex = static_cast<uint32_t>(scene.indices.size());
        mesh.vertexCount = 4;
        mesh.indexCount = 6;
        mesh.materialIndex = static_cast<int>(scene.materials.size());
        mesh.boundsMin = {x0, y, -z};
        mesh.boundsMax = {x1, y, z};
        for (int i = 0; i < 4; ++i) {
            const float u = static_cast<float>(i & 1), v = static_cast<float>(i >> 1);
            scene.vertices.push_back({{x0 + (x1 - x0) * u, y, -z + 2.0f * z * v},
                                      {0, up ? 1.0f : -1.0f, 0}, {1, 0, 0, 1}, {u, v}});
        }
        const uint32_t order[2][6] = {{0, 1, 2, 1, 3, 2}, {0, 2, 1, 1, 2, 3}};
        for (uint32_t i : order[up ? 1 : 0]) scene.indices.push_back(mesh.firstVertex + i);
        if (role == MeshRole::Component) scene.runs.push_back({0, mesh.firstIndex, 6});
        scene.assemblyMin = {-x, bottom, -z};
        scene.assemblyMax = {x, top + 0.004f, z};
        scene.materials.push_back(std::move(mat));
        scene.submeshes.push_back(std::move(mesh));
    };
    quad(MeshRole::BoardTop, top, -x, x, true, 0, false);
    quad(MeshRole::BoardBot, bottom, -x, x, false, 0, false);
    quad(MeshRole::BoardEdge, bottom, -x, x, true, 0, false);
    quad(MeshRole::Component, top + 0.004f, -x, -0.4f * x, true, 0, false);
    quad(MeshRole::Component, top + 0.004f, -0.3f * x, 0.1f * x, true, 1.4f, false);
    quad(MeshRole::Component, top + 0.004f, 0.2f * x, 0.5f * x, true, 2.4f, true);
    quad(MeshRole::Solder, top + 0.001f, 0.6f * x, 0.9f * x, true, 0, false);
    std::promise<LoadedScene> made;
    made.set_value(std::move(scene));
    mGeometry = made.get_future();
    return loadScene(ctx, manifest, {});
}

bool DeferredRenderer::loadScene(const WgpuContext& ctx, const sexcrandr::SceneManifest& manifest,
                                 const std::filesystem::path& assetsDir) {
    (void)assetsDir;
    // The BVH worker reads mScene until its future is joined.
    mPending = {};
    mManifest = manifest;
    if (!mGeometry.valid()) prefetchScene(manifest);

    // Load board face PBR textures
    mTopBC.release(); mTopSurf.release(); mTopNorm.release(); mTopLay.release();
    mBotBC.release(); mBotSurf.release(); mBotNorm.release(); mBotLay.release();
    auto upload = [&](size_t index, const auto& path) {
        const bool srgb = index < 2;
        if (mImages[index].valid()) {
            auto image = mImages[index].get();
            if (image.data) return ctx.createTextureRGBA8(image.data.get(), image.w, image.h,
                                                          srgb, true, "board");
        }
        if (index >= 6 && !std::filesystem::is_regular_file(path))
            return ctx.createSolidTexture(0, 0, 0, 255, false);
        return ctx.loadPngTexture(path, srgb, true);
    };
    auto bottom = std::async(std::launch::async, [&] {
        mBotBC = upload(1, manifest.botBaseColor);
        mBotNorm = upload(5, manifest.botNormal);
    });
    auto surfaces = std::async(std::launch::async, [&] {
        mTopSurf = upload(2, manifest.topSurface);
        mTopLay = upload(6, manifest.topLayers);
    });
    auto back = std::async(std::launch::async, [&] {
        mBotSurf = upload(3, manifest.botSurface);
        mBotLay = upload(7, manifest.botLayers);
    });
    mTopBC = upload(0, manifest.topBaseColor);
    mTopNorm = upload(4, manifest.topNormal);
    bottom.get();
    surfaces.get();
    back.get();
    sayStep("board textures");

    mScene = mGeometry.get();
    sayStep("geometry");
    mHeat.sceneChanged();
    mLit.sceneChanged(mScene);
    std::map<std::string, HeatLayer::Lens> lenses;
    for (const auto& run : mScene.runs) {
        const auto of = std::find_if(mScene.submeshes.begin(), mScene.submeshes.end(), [&](const auto& sm) {
            return run.firstIndex >= sm.firstIndex && run.firstIndex < sm.firstIndex + sm.indexCount; });
        if (of == mScene.submeshes.end() || mScene.materials[of->materialIndex].medium < 2.0f) continue;
        const auto& mat = mScene.materials[of->materialIndex];
        auto& lens = lenses[mScene.parts[run.part]];
        for (uint32_t i = 0; i < run.indexCount; ++i) {
            const float* p = mScene.vertices[mScene.indices[run.firstIndex + i]].pos;
            lens.lo = vmin(lens.lo, {p[0], p[1], p[2]});
            lens.hi = vmax(lens.hi, {p[0], p[1], p[2]});
        }
        std::copy_n(mat.baseColor, 3, lens.color.begin());
        lens.scatter = mat.medium - 2.0f;
    }
    // A bullet shines out of its narrower end, whichever way it lies. A flat one shines away from the board.
    for (auto& [ref, lens] : lenses) {
        const Vec3 size = lens.hi - lens.lo, middle = (lens.lo + lens.hi) * 0.5f;
        const float side = middle.y < 0.0005f * (manifest.boardYBot_mm + manifest.boardYTop_mm) ? -1.0f : 1.0f;
        lens.toward = {0, side, 0};
        const float s[3] = {size.x, size.y, size.z}, m[3] = {middle.x, middle.y, middle.z}, lo[3] = {lens.lo.x, lens.lo.y, lens.lo.z};
        const int a = s[0] > s[1] && s[0] > s[2] ? 0 : s[1] > s[2] ? 1 : 2, b = (a + 1) % 3, c = (a + 2) % 3;
        if (s[a] < 1.05f * std::max(s[b], s[c]) || std::max(s[b], s[c]) > 1.35f * std::min(s[b], s[c])) continue;
        lens.domed = true;
        float wide[2] = {0, 0};
        for (const auto& run : mScene.runs) {
            if (mScene.parts[run.part] != ref) continue;
            for (uint32_t i = 0; i < run.indexCount; ++i) {
                const float* p = mScene.vertices[mScene.indices[run.firstIndex + i]].pos;
                const float t = (p[a] - lo[a]) / s[a], r = std::hypot(p[b] - m[b], p[c] - m[c]);
                if (r > 0.55f * std::max(s[b], s[c])) continue; // a lead that goes on past the lens
                if (t > -0.01f && t < 0.12f) wide[0] = std::max(wide[0], r);
                if (t > 0.88f && t < 1.01f) wide[1] = std::max(wide[1], r);
            }
        }
        if (std::fabs(wide[0] - wide[1]) < 0.05f * s[b] && a == 1) continue;
        float to[3] = {0, 0, 0};
        to[a] = wide[0] < wide[1] ? -1.0f : 1.0f;
        lens.toward = {to[0], to[1], to[2]};
    }
    mHeat.setLenses(std::move(lenses));
    mHasClear = std::any_of(mScene.materials.begin(), mScene.materials.end(), [](const auto& m) { return m.medium >= 2.0f; });
    if (mScene.vertices.empty() || mScene.indices.empty()) {
        std::cerr << "[sexcrandr_wgpu] Empty geometry for scene: " << manifest.boardName << "\n";
        return false;
    }

    if (mVertexBuf) wgpuBufferRelease(mVertexBuf);
    if (mIndexBuf) wgpuBufferRelease(mIndexBuf);
    mVertexBuf = ctx.createBuffer(mScene.vertices.data(), mScene.vertices.size() * sizeof(GpuVertex),
                                  WGPUBufferUsage_Vertex, "scene_vb");
    mIndexBuf = ctx.createBuffer(mScene.indices.data(), mScene.indices.size() * sizeof(uint32_t),
                                 WGPUBufferUsage_Index, "scene_ib");

    // Whose each vertex is, and where each part stands: in its place.
    std::vector<uint32_t> whose(mScene.vertices.size(), 0);
    for (const auto& run : mScene.runs)
        for (uint32_t i = 0; i < run.indexCount; ++i)
            whose[mScene.indices[run.firstIndex + i]] = run.moves < 0 ? run.part + 1 : uint32_t(1 + mScene.parts.size() + run.moves);
    mPartsAt.assign(mScene.parts.size() + 1, {0, 0, 0, 1, 0, 0, 0, 0});
    for (const auto& [ref, box] : partBounds()) {
        const size_t at = 1 + size_t(std::find(mScene.parts.begin(), mScene.parts.end(), ref) - mScene.parts.begin());
        const auto& [lo, hi] = box;
        const bool below = (lo.y + hi.y) * 0.5f < 0.0005f * (manifest.boardYBot_mm + manifest.boardYTop_mm);
        mPartsAt[at] = {(lo.x + hi.x) * 0.5f, below ? hi.y : lo.y, (lo.z + hi.z) * 0.5f, 1, 0, below ? -1.0f : 1.0f, 0, 0};
    }
    // and each piece that moves about its own middle, on the side its part is on
    mMoved.assign(mScene.moving.size(), {});
    for (size_t i = 0; i < mMoved.size(); ++i) {
        Vec3 lo{1e9f, 1e9f, 1e9f}, hi{-1e9f, -1e9f, -1e9f};
        for (const auto& run : mScene.runs) {
            if (run.moves != int32_t(i)) continue;
            for (uint32_t k = 0; k < run.indexCount; ++k) {
                const float* p = mScene.vertices[mScene.indices[run.firstIndex + k]].pos;
                lo = vmin(lo, {p[0], p[1], p[2]});
                hi = vmax(hi, {p[0], p[1], p[2]});
            }
        }
        const float way = mPartsAt[1 + mScene.moving[i]][5];
        mMoved[i].about = {(lo.x + hi.x) * 0.5f, way < 0 ? hi.y : lo.y, (lo.z + hi.z) * 0.5f};
        const Vec3& a = mMoved[i].about;
        mPartsAt.push_back({a.x, a.y, a.z, 1, 0, way, 0, 0});
    }
    mBuilt = {};
    mPosed = mBvhPosed = mPendingPosed = 0;
    mPartsMoved = false;
    std::fill(std::begin(mWipe), std::end(mWipe), 1e9f);
    if (mWhoseBuf) wgpuBufferRelease(mWhoseBuf);
    if (mPartsBuf) wgpuBufferRelease(mPartsBuf);
    mWhoseBuf = ctx.createBuffer(whose.data(), whose.size() * sizeof(uint32_t), WGPUBufferUsage_Vertex, "scene_whose");
    std::vector<std::array<float, 8>> still = mPartsAt;
    for (auto& p : still) p[4] = p[5] = p[6] = 0;
    mPartsBuf = ctx.createBuffer(still.data(), still.size() * sizeof(still[0]), WGPUBufferUsage_Storage | WGPUBufferUsage_CopyDst, "scene_parts");
    shadowGroups(ctx);

    // Upload embedded GLB textures (markings atlas, brushed metal maps, STEP textures)
    for (auto& t : mEmbeddedTextures) t.release();
    mEmbeddedTextures.clear();
    mEmbeddedTextures.reserve(mScene.images.size());
    for (const auto& img : mScene.images) {
        mEmbeddedTextures.push_back(ctx.createTextureRGBA8(img.rgba.data(),
                                                           static_cast<uint32_t>(img.width),
                                                           static_cast<uint32_t>(img.height),
                                                           img.srgb, true, "glb_tex"));
    }

    sayStep("parts textures");

    // Create per-material uniform buffers & bind groups
    for (auto& mg : mMaterialsGpu) {
        if (mg.bindGroup) wgpuBindGroupRelease(mg.bindGroup);
        if (mg.uniformBuf) wgpuBufferRelease(mg.uniformBuf);
    }
    mMaterialsGpu.clear();
    mMaterialsGpu.resize(mScene.materials.size());

    for (size_t i = 0; i < mScene.materials.size(); ++i) {
        const auto& lm = mScene.materials[i];
        auto& mg = mMaterialsGpu[i];
        mg.role = lm.role;
        mg.transparent = lm.transparent;

        MatUboData u{};
        for (int k = 0; k < 4; ++k) u.baseColor[k] = lm.baseColor[k];
        u.factors[0] = lm.metallic;
        u.factors[1] = lm.roughness;
        u.factors[2] = lm.clearcoat;
        u.factors[3] = lm.clearcoatRoughness;
        u.brush[0] = lm.anisotropy;
        u.brush[1] = lm.anisotropyDir[0];
        u.brush[2] = lm.anisotropyDir[1];
        u.brush[3] = lm.brushFilter;
        u.maps[0] = lm.baseColorTex >= 0 ? 1.0f : 0.0f;
        u.maps[1] = lm.mrTex >= 0 ? 1.0f : 0.0f;
        u.maps[2] = lm.normalTex >= 0 ? lm.normalScale : 0.0f;
        u.maps[3] = static_cast<float>(lm.role);
        mg.surface = lm.role == MeshRole::BoardTop || lm.role == MeshRole::BoardBot ? 0 : u.maps[0] > 0.0f || u.maps[1] > 0.0f || u.maps[2] > 0.0f ? 1 : 2;
        u.medium[0] = lm.medium;
        mg.uniformBuf = ctx.createBuffer(&u, sizeof(u), WGPUBufferUsage_Uniform | WGPUBufferUsage_CopyDst, "mat_ubo");

        WGPUTextureView bcV = mWhiteTex.view;
        WGPUTextureView sfV = mWhiteTex.view;
        WGPUTextureView nmV = mFlatNormalTex.view;
        WGPUTextureView lyV = mBlackTex.view;
        if (lm.role == MeshRole::BoardTop) {
            bcV = mTopBC.view; sfV = mTopSurf.view; nmV = mTopNorm.view; lyV = mTopLay.view;
        } else if (lm.role == MeshRole::BoardBot) {
            bcV = mBotBC.view; sfV = mBotSurf.view; nmV = mBotNorm.view; lyV = mBotLay.view;
        } else {
            if (lm.baseColorTex >= 0) bcV = mEmbeddedTextures[lm.baseColorTex].view;
            if (lm.mrTex >= 0) sfV = mEmbeddedTextures[lm.mrTex].view;
            if (lm.normalTex >= 0) nmV = mEmbeddedTextures[lm.normalTex].view;
        }

        WGPUBindGroupEntry e[5]{};
        e[0].binding = 0; e[0].buffer = mg.uniformBuf; e[0].size = sizeof(MatUboData);
        e[1].binding = 1; e[1].textureView = bcV;
        e[2].binding = 2; e[2].textureView = sfV;
        e[3].binding = 3; e[3].textureView = nmV;
        e[4].binding = 4; e[4].textureView = lyV;
        WGPUBindGroupDescriptor bgd{};
        bgd.layout = mMatBGL; bgd.entryCount = 5; bgd.entries = e;
        mg.bindGroup = wgpuDeviceCreateBindGroup(ctx.device, &bgd);
    }

    buildFloorShadowMap(ctx, false);
    mBvhFlipState = -1;
    mBvh = {};
    mAboveKnown = false;
    mPast.forget();
    resetAccumulation();
    return true;
}

bool DeferredRenderer::pollBvh(const WgpuContext& ctx, bool flipBack) {
    if (mBvhFlipState == int(flipBack) && mBvhPosed == mPosed) return true;
    prefetchTrace(ctx);
    if (mTracing.valid() && mTracing.wait_for(std::chrono::seconds(0)) != std::future_status::ready)
        return false;
    if (mPending.valid()) {
        if (mPending.wait_for(std::chrono::seconds(0)) != std::future_status::ready)
            return false;
        if (mPendingFlip == int(flipBack) && mPendingPosed == mPosed) {
            ensureBvhForFlip(ctx, flipBack);
            return true;
        }
        mPending.get();
    }
    mPendingFlip = int(flipBack);
    mPendingPosed = mPosed;
    mPending = std::async(std::launch::async, [this, &ctx, matrix = assemblyMatrix(flipBack), moved = mMoved, split = !ctx.rays] {
        givesWay(ctx);
        SceneBvh result;
        result.build(mScene, matrix, moved, split);
        return result;
    });
    return false;
}

void DeferredRenderer::ensureBvhForFlip(const WgpuContext& ctx, bool flipBack, bool exact) {
    int want = flipBack ? 1 : 0;
    if (mBvhFlipState == want && (mBvhPosed == mPosed || !exact)) return;
    if (mTracing.valid()) {
        mTracing.get();
        sayStep("tracing shaders");
    }
    if (!traces()) createTracePipeline(ctx);
    mBvhFlipState = want;
    const bool begun = mPending.valid() && mPendingFlip == want && mPendingPosed == mPosed;
    mBvhPosed = mPosed;
    if (begun)
        mBvh = mPending.get();
    else
        mBvh.build(mScene, assemblyMatrix(flipBack), mMoved, !ctx.rays);
    sayStep("tree");
    createBvhGpuBuffers(ctx);
    sayStep("tree sent");
}

void DeferredRenderer::createBvhGpuBuffers(const WgpuContext& ctx) {
    if (mBvhNodeBuf) { wgpuBufferRelease(mBvhNodeBuf); mBvhNodeBuf = nullptr; }
    if (mBvhTriBuf)  { wgpuBufferRelease(mBvhTriBuf);  mBvhTriBuf = nullptr; }
    if (mBvhTriTail) { wgpuBufferRelease(mBvhTriTail); mBvhTriTail = nullptr; }
    if (mBvhMatBuf)  { wgpuBufferRelease(mBvhMatBuf);  mBvhMatBuf = nullptr; }
    // The WebGPU storage binding limit can be smaller than a single board's
    // triangle array. Keep global BVH indices, splitting at a triangle boundary.
    WGPULimits limits{};
    wgpuDeviceGetLimits(ctx.device, &limits);
    const auto bytes = std::min<uint64_t>(limits.maxBufferSize, limits.maxStorageBufferBindingSize);
    const size_t capacity = bytes / sizeof(GpuBvhTri);
    if (mBvh.triangles.size() > 2 * capacity ||
        mBvh.nodes.size() > bytes / sizeof(GpuBvhNode) ||
        mBvh.materials.size() > bytes / sizeof(GpuBvhMat)) {
        std::cerr << "[sexcrandr] BVH exceeds device storage limits, retaining raster preview\n";
        rebuildPathTraceBindGroups(ctx);
        return;
    }
    const GpuBvhNode* nodes = mBvh.nodes.data();
    size_t nodeCount = mBvh.nodes.size();
    const std::vector<GpuBvhTri>* triangles = &mBvh.triangles;
#ifdef SEXCRANDR_RAYS
    if (mRays) { bpRaysRelease(mRays); mRays = nullptr; }
    GpuBvhNode root{};
    std::vector<GpuBvhTri> lots;
    if (ctx.rays && !mBvh.nodes.empty()) {
        // As rays.wgsl has them: the triangles that stop every ray, then the others. Neither lot may be empty, so each begins with one that nothing meets.
        lots.reserve(mBvh.triangles.size() + 2);
        lots.push_back({});
        for (const auto& tri : mBvh.triangles) if (tri.clear < 0.5f) lots.push_back(tri);
        root = mBvh.nodes[0];
        root.leftOrFirst = uint32_t(lots.size());
        lots.push_back({});
        for (const auto& tri : mBvh.triangles) if (tri.clear >= 0.5f) lots.push_back(tri);
        std::vector<Vec3> corners;
        corners.reserve(lots.size() * 3);
        for (const auto& tri : lots) {
            const Vec3 at{tri.v0[0], tri.v0[1], tri.v0[2]};
            corners.insert(corners.end(), {at, at + Vec3{tri.e1[0], tri.e1[1], tri.e1[2]}, at + Vec3{tri.e2[0], tri.e2[1], tri.e2[2]}});
        }
        static_assert(sizeof(Vec3) == 12);
        WGPUBuffer buffer = ctx.createBuffer(corners.data(), corners.size() * sizeof(Vec3), BpRaysVertices, "ray_corners");
        mRays = bpRaysCreate(ctx.device, buffer, root.leftOrFirst * 3, uint32_t(corners.size()) - root.leftOrFirst * 3);
        wgpuBufferRelease(buffer);
        if (!mRays) {
            std::cerr << "[sexcrandr] the card would not take the board for its ray tracing cores, retaining raster preview\n";
            rebuildPathTraceBindGroups(ctx);
            return;
        }
        nodes = &root;
        nodeCount = 1;
        triangles = &lots;
    }
#endif
    if (nodeCount) {
        mBvhNodeBuf = ctx.createBuffer(nodes, nodeCount * sizeof(GpuBvhNode),
                                       WGPUBufferUsage_Storage, "bvh_nodes");
    }
    if (!triangles->empty()) {
        const size_t count = std::min(triangles->size(), capacity);
        mBvhTriBuf = ctx.createBuffer(triangles->data(), count * sizeof(GpuBvhTri),
                                      WGPUBufferUsage_Storage, "bvh_tris");
        if (count < triangles->size()) {
            mBvhTriTail = ctx.createBuffer(triangles->data() + count,
                (triangles->size() - count) * sizeof(GpuBvhTri),
                WGPUBufferUsage_Storage, "bvh_tris_tail");
        }
    }
    if (!mBvh.materials.empty()) {
        mBvhMatBuf = ctx.createBuffer(mBvh.materials.data(), mBvh.materials.size() * sizeof(GpuBvhMat),
                                      WGPUBufferUsage_Storage, "bvh_mats");
    }
    if (mWidth > 0 && mHeight > 0) rebuildPathTraceBindGroups(ctx);
}

void DeferredRenderer::loadHdriIfNeeded(const WgpuContext& ctx, const std::filesystem::path& hdrPath) {
    std::string p = hdrPath.string();
    if (p == mLoadedHdriPath) return;
    std::vector<float> pixels;
    GpuTexture nextTex = ctx.loadHdrTexture(hdrPath, &pixels);
    if (!nextTex.texture || !nextTex.view) return;
    WGPUBuffer prevTable = mEnvTable;
    const auto table = envTable(pixels, nextTex.width, nextTex.height);
    mRoomLight = roomLight(pixels, nextTex.width, nextTex.height);
    mEnvTable = ctx.createBuffer(table.data(), table.size() * sizeof(float), WGPUBufferUsage_Storage | WGPUBufferUsage_CopyDst | WGPUBufferUsage_CopySrc, "env_table");
    GpuTexture prevTex = mHdriTex;
    mHdriTex = nextTex;
    mLoadedHdriPath = p;
    if (mWidth > 0 && mHeight > 0) {
        rebuildLightingBindGroup(ctx);
        rebuildPathTraceBindGroups(ctx);
    }
    prevTex.release();
    if (prevTable) wgpuBufferRelease(prevTable);
    resetAccumulation();
}

void DeferredRenderer::createTargets(const WgpuContext& ctx, uint32_t w, uint32_t h) {
    mWidth = std::max(1u, w);
    mHeight = std::max(1u, h);
    mPast.forget();
    mJoined = false;
    for (int i = 0; i < 5; ++i) {
        mGBufRT[i].release();
        mGBufRT[i] = ctx.createRenderTarget(mWidth, mHeight, WGPUTextureFormat_RGBA16Float, WGPUTextureUsage_CopySrc, "gbuf_rt");
    }
    mGBufDepth.release();
    mGBufDepth = ctx.createRenderTarget(mWidth, mHeight, WGPUTextureFormat_Depth32Float, WGPUTextureUsage_CopySrc, "gbuf_depth");

    mHdrCurrent.release();
    mHdrCurrent = ctx.createRenderTarget(mWidth, mHeight, WGPUTextureFormat_RGBA32Float,
                                         WGPUTextureUsage_StorageBinding | WGPUTextureUsage_CopyDst | WGPUTextureUsage_CopySrc, "hdr_cur");

    mAovAlbedoCur.release();
    mAovAlbedoCur = ctx.createRenderTarget(mWidth, mHeight, WGPUTextureFormat_RGBA16Float,
                                           WGPUTextureUsage_StorageBinding | WGPUTextureUsage_CopyDst, "aov_alb_cur");
    mAovNormalCur.release();
    mAovNormalCur = ctx.createRenderTarget(mWidth, mHeight, WGPUTextureFormat_RGBA16Float,
                                           WGPUTextureUsage_StorageBinding | WGPUTextureUsage_CopyDst, "aov_nrm_cur");

    for (int i = 0; i < 2; ++i) {
        mAccum[i].release();
        mAccum[i] = ctx.createRenderTarget(mWidth, mHeight, WGPUTextureFormat_RGBA32Float,
                                           WGPUTextureUsage_CopySrc | WGPUTextureUsage_CopyDst, "hdr_accum");
    }
    mAovAlbedoAccum.release(); // the first traced picture makes them
    mAovNormalAccum.release();
    mLarger.release();
    mLens.release();
    mNear.release();
    mWidest.release();
    mHeadlessOut.release();
    mHeadlessOut = ctx.createRenderTarget(mWidth, mHeight, WGPUTextureFormat_RGBA8Unorm,
                                          WGPUTextureUsage_CopySrc, "headless_out");

    mGlare.resize(ctx, mWidth, mHeight);
    mKept.release(); // keptView makes it

    if (mCutBG) { wgpuBindGroupRelease(mCutBG); mCutBG = nullptr; }
    rebuildLightingBindGroup(ctx);
    rebuildAccumBindGroups(ctx);
    rebuildPathTraceBindGroups(ctx);
    resetAccumulation();
}

void DeferredRenderer::rebuildLightingBindGroup(const WgpuContext& ctx) {
    if (mLightBG) { wgpuBindGroupRelease(mLightBG); mLightBG = nullptr; }
    WGPUBindGroupEntry le[15]{};
    le[0].binding = 0; le[0].buffer = mLightUbo; le[0].size = sizeof(LightUboData);
    le[1].binding = 1; le[1].sampler = mLinearSampler;
    le[2].binding = 2; le[2].sampler = mClampSampler;
    for (int i = 0; i < 5; ++i) {
        le[3 + i].binding = static_cast<uint32_t>(3 + i);
        le[3 + i].textureView = mGBufRT[i].view;
    }
    le[8].binding = 8;   le[8].textureView = mGBufDepth.view;
    le[9].binding = 9;   le[9].textureView = mShadowDepth.view;
    le[10].binding = 10; le[10].textureView = mHdriTex.view;
    le[11].binding = 11; le[11].textureView = mAovAlbedoCur.view; // (which only a path traced picture has another use for)
    mLightPast = mPastNow->last();
    le[12].binding = 12; le[12].textureView = mLightPast ? mLightPast : mRtIndirect.view;
    le[13].binding = 13; le[13].textureView = mAbove.view;
    WGPUBindGroupDescriptor lbgd{};
    le[14].binding = 14; le[14].buffer = mHeat.lamps(ctx); le[14].size = WGPU_WHOLE_SIZE;
    lbgd.layout = mLightBGL; lbgd.entryCount = 15; lbgd.entries = le;
    mLightBG = wgpuDeviceCreateBindGroup(ctx.device, &lbgd);
}

void DeferredRenderer::rebuildAccumBindGroups(const WgpuContext& ctx) {
    for (int i = 0; i < 2; ++i) {
        if (mAccumBG[i]) { wgpuBindGroupRelease(mAccumBG[i]); mAccumBG[i] = nullptr; }
        if (i == 0 && mGuidesBG) { wgpuBindGroupRelease(mGuidesBG); mGuidesBG = nullptr; }
        if (mTonemapBG[i]) { wgpuBindGroupRelease(mTonemapBG[i]); mTonemapBG[i] = nullptr; }

        auto makeAccum = [&](WGPUTextureView curView, WGPUTextureView histView) {
            WGPUBindGroupEntry ae[6]{};
            ae[0].binding = 0; ae[0].buffer = mPostUbo; ae[0].size = sizeof(PostUboData);
            ae[1].binding = 1; ae[1].sampler = mClampSampler;
            ae[2].binding = 2; ae[2].textureView = curView;
            ae[3].binding = 3; ae[3].textureView = histView;
            ae[4].binding = 4; ae[4].textureView = mGBufDepth.view;
            WGPUBindGroupDescriptor abgd{};
            ae[5].binding = 5; ae[5].textureView = mWhiteTex.view;
            abgd.layout = mPostBGL; abgd.entryCount = 6; abgd.entries = ae;
            return wgpuDeviceCreateBindGroup(ctx.device, &abgd);
        };

        mAccumBG[i] = makeAccum(mHdrCurrent.view, mAccum[1 - i].view);
        if (i == 0) mGuidesBG = makeAccum(mAovAlbedoCur.view, mAovNormalCur.view);

        // Tonemap pass reads mAccum[i] (as tCurrent)
        WGPUBindGroupEntry te[6]{};
        te[0].binding = 0; te[0].buffer = mPostUbo; te[0].size = sizeof(PostUboData);
        te[1].binding = 1; te[1].sampler = mClampSampler;
        te[2].binding = 2; te[2].textureView = mAccum[i].view;
        te[3].binding = 3; te[3].textureView = mGlare.view();
        te[4].binding = 4; te[4].textureView = mGBufDepth.view;
        WGPUBindGroupDescriptor tbgd{};
        te[5].binding = 5; te[5].textureView = mWhiteTex.view;
        tbgd.layout = mPostBGL; tbgd.entryCount = 6; tbgd.entries = te;
        mTonemapBG[i] = wgpuDeviceCreateBindGroup(ctx.device, &tbgd);
    }
}

void DeferredRenderer::rebuildPathTraceBindGroups(const WgpuContext& ctx) {
#ifdef SEXCRANDR_CPU_TRACE
    mCpuTrace.forget();
#endif
    if (mPtBG0) { wgpuBindGroupRelease(mPtBG0); mPtBG0 = nullptr; }
    if (mPtBG1) { wgpuBindGroupRelease(mPtBG1); mPtBG1 = nullptr; }
    if (!traces() || !mPtBGL0 || !mPtBGL1 || !mBvhNodeBuf || !mBvhTriBuf || !mBvhMatBuf ||
        !mGBufDepth.view || !mHdrCurrent.view) {
        return;
    }

    WGPUBindGroupEntry e0[21]{};
    e0[0].binding = 0; e0[0].buffer = mPtUbo; e0[0].size = sizeof(PathTraceUboData);
    e0[1].binding = 1; e0[1].sampler = mLinearSampler;
    e0[2].binding = 2; e0[2].buffer = mBvhNodeBuf; e0[2].size = WGPU_WHOLE_SIZE;
    e0[3].binding = 3; e0[3].buffer = mBvhTriBuf;  e0[3].size = WGPU_WHOLE_SIZE;
    e0[4].binding = 4; e0[4].buffer = mBvhMatBuf;  e0[4].size = WGPU_WHOLE_SIZE;
    for (int i = 0; i < 5; ++i) {
        e0[5 + i].binding = static_cast<uint32_t>(5 + i);
        e0[5 + i].textureView = mGBufRT[i].view;
    }
    e0[10].binding = 10; e0[10].textureView = mGBufDepth.view;
    e0[11].binding = 11; e0[11].textureView = mHdriTex.view;
    e0[12].binding = 12; e0[12].textureView = mTopBC.view ? mTopBC.view : mWhiteTex.view;
    e0[13].binding = 13; e0[13].textureView = mBotBC.view ? mBotBC.view : mWhiteTex.view;
    e0[14].binding = 14; e0[14].textureView = mTopSurf.view;
    e0[15].binding = 15; e0[15].textureView = mBotSurf.view;
    // A small scene aliases the first read-only binding without extra allocation.
    e0[16].binding = 16; e0[16].buffer = mBvhTriTail ? mBvhTriTail : mBvhTriBuf;
    e0[16].size = WGPU_WHOLE_SIZE;
    if (!mEnvTable) {
        const float none[4]{};
        mEnvTable = ctx.createBuffer(none, sizeof(none), WGPUBufferUsage_Storage | WGPUBufferUsage_CopyDst | WGPUBufferUsage_CopySrc, "env_table");
    }
    e0[17].binding = 17; e0[17].buffer = mEnvTable; e0[17].size = WGPU_WHOLE_SIZE;
    e0[18].binding = 18; e0[18].textureView = mTopLay.view ? mTopLay.view : mWhiteTex.view;
    const int printed = mScene.markings();
    e0[20].binding = 20;
    e0[20].textureView = printed >= 0 && size_t(printed) < mEmbeddedTextures.size() ? mEmbeddedTextures[printed].view : mWhiteTex.view;
    e0[19].binding = 19; e0[19].textureView = mBotLay.view ? mBotLay.view : mWhiteTex.view;
    WGPUBindGroupDescriptor bgd0{};
    bgd0.layout = mPtBGL0; bgd0.entryCount = 21; bgd0.entries = e0;
#ifdef SEXCRANDR_RAYS
    if (mRays) mPtBG0 = bpRaysBindGroup(ctx.device, &bgd0, 21, mRays);
#endif
    if (!mPtBG0) mPtBG0 = wgpuDeviceCreateBindGroup(ctx.device, &bgd0);

    WGPUBindGroupEntry e1[3]{};
    e1[0].binding = 0; e1[0].textureView = mHdrCurrent.view;
    e1[1].binding = 1; e1[1].textureView = mAovAlbedoCur.view;
    e1[2].binding = 2; e1[2].textureView = mAovNormalCur.view;
    WGPUBindGroupDescriptor bgd1{};
    bgd1.layout = mPtBGL1; bgd1.entryCount = 3; bgd1.entries = e1;
    mPtBG1 = wgpuDeviceCreateBindGroup(ctx.device, &bgd1);
}

void DeferredRenderer::resize(const WgpuContext& ctx, uint32_t w, uint32_t h) {
    if (w == mWidth && h == mHeight && mGBufDepth.texture != nullptr) return;
    createTargets(ctx, w, h);
}

float DeferredRenderer::computeAutofocusDistance(const CameraState& cam, const RenderSettings& rs,
                                                 uint32_t w, uint32_t h) const {
    (void)w; (void)h;
    if (cam.onSurface) return std::max(0.01f, cam.distanceM);
    const float yaw = cam.yawDeg * kDeg2Rad;
    const float pitch = std::clamp(cam.pitchDeg, -89.9f, 89.9f) * kDeg2Rad;
    Vec3 eye = cam.targetOffset + Vec3{
        cam.distanceM * std::cos(pitch) * std::sin(yaw),
        cam.distanceM * std::sin(pitch),
        cam.distanceM * std::cos(pitch) * std::cos(yaw),
    };
    Vec3 fwd = normalize(cam.targetOffset - eye);
    // Lock focus to the PCB plane even if a tall part crosses the optical axis.
    const float topY = topPlaneY(rs.flipBack);
    if (fwd.y < -0.08f) {
        float tPlane = (topY - eye.y) / fwd.y;
        if (tPlane > 0.01f && tPlane < 2.0f * cam.distanceM) return tPlane;
    }
    return std::max(0.01f, cam.distanceM);
}

void DeferredRenderer::overlays(const WgpuContext& ctx, WGPUCommandEncoder enc, WGPUTextureView target,
                                WGPUTextureFormat format, WGPUTextureView) {
    mHeat.over(ctx, enc, target, format);
    // Over the heat the body keeps its colour: that one is the temperature's.
    const float larger = target == mLarger.view ? mShownLarger : 1.0f;
    if (!mStill) mLit.over(ctx, enc, target, format, mVertexBuf, mIndexBuf, grown(mWidth, larger), grown(mHeight, larger), !mHeat.active());
}

void DeferredRenderer::cutTo(RenderSettings& rs, Vec3 from, Vec3 to) const {
    const Mat4 pose = assemblyMatrix(rs.flipBack);
    const float lo[3] = {mScene.assemblyMin.x, mScene.assemblyMin.y, mScene.assemblyMin.z};
    const float hi[3] = {mScene.assemblyMax.x, mScene.assemblyMax.y, mScene.assemblyMax.z};
    const float f[3] = {from.x, from.y, from.z}, t[3] = {to.x, to.y, to.z};
    float a[3], b[3];
    for (int i = 0; i < 3; ++i) {
        // An end that is not moved takes nothing away, not even the outermost faces.
        a[i] = f[i] <= 0.0f ? lo[i] - 0.001f : lo[i] + (hi[i] - lo[i]) * f[i];
        b[i] = t[i] >= 1.0f ? hi[i] + 0.001f : lo[i] + (hi[i] - lo[i]) * t[i];
    }
    const Vec3 p = pose.transformPoint({a[0], a[1], a[2]}), q = pose.transformPoint({b[0], b[1], b[2]});
    rs.clipMin = rs.clipMax = {};
    if (t[0] > f[0]) { rs.clipMin.x = std::min(p.x, q.x); rs.clipMax.x = std::max(p.x, q.x); }
    if (t[1] > f[1]) { rs.clipMin.y = std::min(p.y, q.y); rs.clipMax.y = std::max(p.y, q.y); }
    if (t[2] > f[2]) { rs.clipMin.z = std::min(p.z, q.z); rs.clipMax.z = std::max(p.z, q.z); }
}

bool DeferredRenderer::withinCut(Vec3 eye, Vec3 dir, float& tMin, float& tMax) const {
    const float lo[3] = {mCutMin.x, mCutMin.y, mCutMin.z}, hi[3] = {mCutMax.x, mCutMax.y, mCutMax.z};
    const float o[3] = {eye.x, eye.y, eye.z}, d[3] = {dir.x, dir.y, dir.z};
    for (int i = 0; i < 3; ++i) {
        if (hi[i] <= lo[i]) continue;
        if (std::abs(d[i]) < 1e-12f) {
            if (o[i] < lo[i] || o[i] > hi[i]) return false;
            continue;
        }
        const float a = (lo[i] - o[i]) / d[i], b = (hi[i] - o[i]) / d[i];
        tMin = std::max(tMin, std::min(a, b));
        tMax = std::min(tMax, std::max(a, b));
    }
    return tMax > tMin;
}

void DeferredRenderer::drawCutDepth(const WgpuContext& ctx, WGPUCommandEncoder enc) {
    if (!mCutPipe) {
        WGPUShaderModule mod = ctx.loadShaderFile(mShaderDir / "cut.wgsl");
        WGPUDepthStencilState ds{};
        ds.format = WGPUTextureFormat_Depth32Float;
        ds.depthWriteEnabled = WGPUOptionalBool_True;
        ds.depthCompare = WGPUCompareFunction_Always;
        WGPUFragmentState frag{};
        frag.module = mod; frag.entryPoint = wgpuStr("fs_main");
        WGPURenderPipelineDescriptor rpd{};
        rpd.label = wgpuStr("cut_pipe");
        rpd.vertex.module = mod; rpd.vertex.entryPoint = wgpuStr("vs_main");
        rpd.primitive.topology = WGPUPrimitiveTopology_TriangleList;
        rpd.depthStencil = &ds;
        rpd.multisample.count = 1; rpd.multisample.mask = 0xFFFFFFFFu;
        rpd.fragment = &frag;
        mCutPipe = wgpuDeviceCreateRenderPipeline(ctx.device, &rpd);
        wgpuShaderModuleRelease(mod);
    }
    if (!mCutBG) {
        WGPUBindGroupLayout layout = wgpuRenderPipelineGetBindGroupLayout(mCutPipe, 0);
        WGPUBindGroupEntry e[3]{};
        e[0].binding = 0; e[0].buffer = mFrameUbo; e[0].size = sizeof(FrameUboData);
        e[1].binding = 1; e[1].textureView = mGBufRT[1].view;
        e[2].binding = 2; e[2].textureView = mGBufRT[3].view;
        WGPUBindGroupDescriptor bgd{};
        bgd.layout = layout; bgd.entryCount = 3; bgd.entries = e;
        mCutBG = wgpuDeviceCreateBindGroup(ctx.device, &bgd);
        wgpuBindGroupLayoutRelease(layout);
    }
    WGPURenderPassDepthStencilAttachment ds{};
    ds.view = mGBufDepth.view;
    ds.depthLoadOp = WGPULoadOp_Load;
    ds.depthStoreOp = WGPUStoreOp_Store;
    WGPURenderPassDescriptor rpd{};
    rpd.depthStencilAttachment = &ds;
    WGPURenderPassEncoder pass = wgpuCommandEncoderBeginRenderPass(enc, &rpd);
    wgpuRenderPassEncoderSetPipeline(pass, mCutPipe);
    wgpuRenderPassEncoderSetBindGroup(pass, 0, mCutBG, 0, nullptr);
    wgpuRenderPassEncoderDraw(pass, 3, 1, 0, 0);
    wgpuRenderPassEncoderEnd(pass);
    wgpuRenderPassEncoderRelease(pass);
}

std::string DeferredRenderer::partAlong(const WgpuContext& ctx, Vec3 eye, Vec3 dir, bool flipBack) {
    ensureBvhForFlip(ctx, flipBack, false); // (a piece that a hand has pressed in is still whose it is)
    float tMin = 1e-4f, tMax = 1e30f;
    if (!withinCut(eye, dir, tMin, tMax)) return {};
    const RayHit hit = mBvh.intersect(eye, dir, tMin, tMax, mHidden);
    if (!hit.hit) return {};
    const auto& tri = mBvh.triangles[hit.triIdx];
    if (tri.part > 0.0f) return mScene.parts[static_cast<size_t>(tri.part) - 1];
    if (tri.role != static_cast<uint32_t>(MeshRole::Solder)) return {};
    // A joint is of the smallest footprint it lies in.
    const Vec3 at = inverseMat4(assemblyMatrix(flipBack)).transformPoint(eye + dir * hit.t) * 1000.0f;
    std::string ref;
    float least = 1e30f;
    for (const auto& c : mManifest.components) {
        const auto& b = c.bounds;
        const float area = (b[2] - b[0]) * (b[3] - b[1]);
        if (at.x < b[0] || at.x > b[2] || at.z < b[1] || at.z > b[3] || area >= least) continue;
        least = area;
        ref = c.ref;
    }
    return ref;
}

float DeferredRenderer::depthAlong(Vec3 eye, Vec3 dir, bool flipBack, bool parts) const {
    float tMin = 1e-4f, tMax = 1e30f;
    if (parts && mBvhFlipState == int(flipBack) && withinCut(eye, dir, tMin, tMax)) {
        const RayHit hit = mBvh.intersect(eye, dir, tMin, tMax, mHidden);
        if (hit.hit) return hit.t;
    }
    if (std::abs(dir.y) < 1e-4f) return 0.0f;
    const float t = (topPlaneY(flipBack) - eye.y) / dir.y;
    const Vec3 at = eye + dir * t;
    const float diag = 0.001f * std::hypot(mManifest.boardSizeX_mm, mManifest.boardSizeZ_mm);
    return t > 0.0f && std::hypot(at.x, at.z) < diag ? t : 0.0f;
}

// The lens of a view from `focusM`. Blur grows with the square of nearness, so the iris closes as
// the camera comes in, and a part that fills the view is as sharp as the board was from afar.
static float lensRadius(const CameraState& cam, float focalMm, float focusM) {
    const float open = 0.5f * (focalMm * 0.001f) / std::clamp(cam.fstop, 1.4f, 32.0f);
    return cam.lensFromM > 0.0f ? open * std::pow(std::min(1.0f, focusM / cam.lensFromM), 1.5f) : open;
}

void DeferredRenderer::renderSample(const WgpuContext& ctx, const CameraState& cam, const RenderSettings& rs,
                                    WGPUTextureView targetView, bool runTonemap) {
    if (mWidth == 0 || mHeight == 0) return;
    if (rs.pathtrace || rs.rtIndirect) ensureBvhForFlip(ctx, rs.flipBack);
    // A clear body is seen through once the scene's tree is there. A piece that a hand turns meanwhile is still about where it was.
    bool clear = mHasClear && !rs.pathtrace && !rs.rtIndirect && !rs.chromePreview;
    if (clear && rs.waits) ensureBvhForFlip(ctx, rs.flipBack, false);
    else if (clear && mBvhFlipState != int(rs.flipBack)) pollBvh(ctx, rs.flipBack);
    clear = clear && mBvhFlipState == int(rs.flipBack) && !mTracing.valid() && mClearPipe && mPtBG0 && mPtBG1;

    const uint32_t sampleIdx = mSampleCount + 1;
    const float aspect = static_cast<float>(mWidth) / static_cast<float>(std::max(1u, mHeight));
    const float focalMm = cam.focalLengthMm * std::min(1.0f, aspect / 1.5f);
    const float fovyRad = 2.0f * std::atan(12.0f / std::max(1.0f, focalMm));

    const float yaw = cam.yawDeg * kDeg2Rad;
    const float pitch = std::clamp(cam.pitchDeg, -89.9f, 89.9f) * kDeg2Rad;
    Vec3 baseEye = cam.targetOffset + Vec3{
        cam.distanceM * std::cos(pitch) * std::sin(yaw),
        cam.distanceM * std::sin(pitch),
        cam.distanceM * std::cos(pitch) * std::cos(yaw),
    };
    Vec3 baseUp{-std::sin(yaw) * std::sin(pitch), std::cos(pitch), -std::cos(yaw) * std::sin(pitch)};
    Vec3 fwd = normalize(cam.targetOffset - baseEye);
    Vec3 right = normalize(cross(fwd, baseUp));
    const float roll = cam.rollDeg * kDeg2Rad;
    right = right * std::cos(roll) + baseUp * std::sin(roll);
    Vec3 up = cross(right, fwd);

    // Subpixel Halton AA + planar-focus 8-blade thin-lens macro DoF
    float jx = 0.0f, jy = 0.0f;
    Vec3 eye = baseEye;
    Vec3 target = cam.targetOffset;
    // A moving view goes on from its pictures before (Past.h), so its samples do not begin again with each.
    const bool joining = rs.realtime && !rs.pathtrace && !rs.rtIndirect;
    // A film is joined, blurred by the lens and developed at its own size, which may be larger than what is drawn for it (showLarger).
    const bool grows = joining && (rs.film || rs.larger > 1.0f);
    mPastNow = grows ? &mPastLarger : &mPast;
    // So does a traced film, or its grain would stand still.
    const bool onward = rs.onward && rs.pathtrace;
    mCleanShown = false;
    mShowLarger = runTonemap && targetView;
    mUnseen = rs.unseen;
    const uint32_t place = onward ? 1 + mTraced++ % 4096 : sampleIdx;
    const uint32_t offset = joining ? 1 + mMoving++ % 16 : place;
    if (offset > 1) {
        jx = static_cast<float>((halton(static_cast<int>(offset), 2) - 0.5) * (2.0 / mWidth));
        jy = static_cast<float>((halton(static_cast<int>(offset), 3) - 0.5) * (2.0 / mHeight));
    }
    if (rs.surfaces) { // the same in each picture, or its outlines would shimmer: a square turned, its middle in the pixel's
        constexpr float kAt[4][2] = {{-0.125f, -0.375f}, {0.375f, -0.125f}, {-0.375f, 0.125f}, {0.125f, 0.375f}};
        jx = kAt[(sampleIdx - 1) % 4][0] * 2.0f / float(mWidth);
        jy = kAt[(sampleIdx - 1) % 4][1] * 2.0f / float(mHeight);
    }
    const float focusDist = std::max(0.01f, (cam.autoFocus
        ? computeAutofocusDistance(cam, rs, mWidth, mHeight) : cam.focusDistanceM) + cam.focusOffsetMm * 0.001f);
    const float lensRadiusM = lensRadius(cam, focalMm, focusDist);
    // A few points of the lens would show as as many copies of every edge out of focus, so the
    // realtime picture is taken through its middle and blurred by depth (previewBlur). So is a traced film's (lensBlur).
    if (cam.dofEnabled && !cam.ortho && !rs.realtime && !onward) {
        auto [ax, ay] = aperturePoint8Blade(static_cast<int>(place));
        float ox = ax * lensRadiusM;
        float oy = ay * lensRadiusM;
        // True planar thin-lens shift: translate camera parallel to film plane & shear projection
        // so the plane at Z = focusDist stays rigidly stationary across all lens samples.
        eye = baseEye + right * ox + up * oy;
        target = cam.targetOffset + right * ox + up * oy;
        const float halfH = focusDist * std::tan(fovyRad * 0.5f);
        const float halfW = halfH * aspect;
        jx -= ox / std::max(1e-5f, halfW);
        jy -= oy / std::max(1e-5f, halfH);
    }

    const float zNear = std::max(0.002f, cam.distanceM * 0.02f);
    const float zFar = std::max(5.0f, cam.distanceM * 25.0f);
    Mat4 view = Mat4::lookAt(eye, target, up);
    Mat4 proj;
    if (cam.ortho) {
        float hh = cam.distanceM * 12.0f / std::max(1.0f, focalMm);
        proj = Mat4::orthoWGPU(-hh * aspect, hh * aspect, -hh, hh, zNear, zFar);
        // Orthographic clip w is one. Apply Halton offsets as translations
        // so each accumulated sample covers a different subpixel.
        proj.m[12] -= jx;
        proj.m[13] -= jy;
    } else {
        proj = Mat4::perspectiveWGPU(fovyRad, aspect, zNear, zFar, jx, jy);
    }
    Mat4 vp = proj * view;
    Mat4 invVp = inverseMat4(vp);
    Mat4 model = assemblyMatrix(rs.flipBack);
    // The outline is drawn once, without the samples' offsets.
    Mat4 steady = Mat4::perspectiveWGPU(fovyRad, aspect, zNear, zFar, 0.0f, 0.0f);
    if (cam.ortho) {
        steady = proj;
        steady.m[12] += jx;
        steady.m[13] += jy;
    }
    mLit.from(steady * Mat4::lookAt(baseEye, cam.targetOffset, up) * model);

    // Orient the rectangular area lights and the jittered shadow camera.
    const float envRot = rs.envRotationDeg * kDeg2Rad;
    auto rotY = [&](Vec3 v) {
        float c = std::cos(envRot), s = std::sin(envRot);
        return Vec3{c * v.x - s * v.z, v.y, s * v.x + c * v.z};
    };
    const float boardDiag = 0.001f * std::hypot(mManifest.boardSizeX_mm, mManifest.boardSizeZ_mm);
    const float topY = topPlaneY(rs.flipBack);
    LightUboData lu{};
    lu.room = mRoomLight;
    // cycles_studio.py: distance and full panel dimensions in board diagonals.
    // Integrating max(0, 1 - tan(theta)/tan(beta)) over projected solid
    // angle gives pi * (1 - beta/tan(beta)), beta = half spread.
    auto panel = [&](int index, float azimuth, float elevation, float dist, float width,
                     float height, float irradiance, Vec3 tint, float spread) {
        const float az = azimuth * kDeg2Rad, el = elevation * kDeg2Rad;
        const float beta = spread * 0.5f * kDeg2Rad;
        Vec3 center = rotY({std::sin(az) * std::cos(el), std::sin(el), std::cos(az) * std::cos(el)})
                      * (dist * boardDiag);
        Vec3 axis = normalize(center - Vec3{0, topY, 0});
        Vec3 horizontal = normalize(cross({0, 1, 0}, axis));
        // Normalize the UI's default key and environment levels to unity.
        float gain = index == 0 ? rs.keyIntensity / 1.95f : rs.envIntensity / 0.6f;
        float flux = gain * irradiance * dist * dist * std::sin(beta) * std::sin(beta);
        Vec3 emission = tint * (flux / (width * height * (1.0f - beta / std::tan(beta))));
        auto set = [](float* dst, Vec3 v, float w) {
            dst[0] = v.x; dst[1] = v.y; dst[2] = v.z; dst[3] = w;
        };
        auto& light = lu.panels[index];
        set(light.center, center, 1.0f / std::tan(beta));
        set(light.right, horizontal, width * boardDiag * 0.5f);
        set(light.up, cross(axis, horizontal), height * boardDiag * 0.5f);
        set(light.normal, axis * -1.0f, width * height * boardDiag * boardDiag);
        set(light.radiance, emission, 0.0f);
        return axis;
    };
    // Linear tints correspond to the key, rim, overhead and fill lamp temperatures.
    Vec3 keyBaseDir = panel(0, -42, 38, 2.2f, 1.45f, 1.05f, 2.45f, {1, 0.83613f, 0.70934f}, 70);
    panel(1, 118, 25, 2.1f, 2.20f, 0.42f, 1.75f, {0.89303f, 0.88907f, 1}, 56);
    panel(2, -12, 74, 2.4f, 1.45f, 0.45f, 0.72f, {1, 0.92284f, 0.84558f}, 76);
    panel(3, 60, 28, 2.4f, 1.65f, 1.10f, 0.38f, {0.74797f, 0.80400f, 1}, 86);
    Vec3 keyDir = keyBaseDir;
    if (sampleIdx > 1 && !joining) {
        // Jitter shadow ray across the physical Key softbox aperture for true penumbra softness
        Vec3 kR = normalize(cross(keyBaseDir, {0, 1, 0}));
        Vec3 kU = cross(kR, keyBaseDir);
        float su = static_cast<float>(halton(static_cast<int>(sampleIdx) + 7, 5) - 0.5) * (1.45f / 2.2f);
        float sv = static_cast<float>(halton(static_cast<int>(sampleIdx) + 11, 7) - 0.5) * (1.05f / 2.2f);
        keyDir = normalize(keyBaseDir + kR * su + kU * sv);
    }
    const float shHalf = std::max(0.04f, boardDiag * 0.85f);
    Vec3 lightEye = keyDir * (boardDiag * 2.5f + 0.15f);
    Mat4 lightView = Mat4::lookAt(lightEye, {0, 0, 0}, {0, 1, 0});
    Mat4 lightProj = Mat4::orthoWGPU(-shHalf, shHalf, -shHalf, shHalf, 0.01f, boardDiag * 5.0f + 0.5f);
    Mat4 lightVP = lightProj * lightView;

    mHeat.prepare(ctx, mManifest, model);

    // Upload Shadow UBO
    ShadowUboData su{};
    std::memcpy(su.lightVP, lightVP.m, sizeof(su.lightVP));
    std::memcpy(su.model, model.m, sizeof(su.model));
    su.clipMin[0] = rs.clipMin.x; su.clipMin[1] = rs.clipMin.y; su.clipMin[2] = rs.clipMin.z;
    su.clipMax[0] = rs.clipMax.x; su.clipMax[1] = rs.clipMax.y; su.clipMax[2] = rs.clipMax.z;
    wgpuQueueWriteBuffer(ctx.queue, mShadowUbo, 0, &su, sizeof(su));

    bool drawAbove = false;
    if (joining) {
        const Vec3 lo = mScene.assemblyMin, hi = mScene.assemblyMax;
        const float half = 0.001f + std::max({std::fabs(lo.x - mManifest.boardCenterX_mm * 0.001f), std::fabs(hi.x - mManifest.boardCenterX_mm * 0.001f),
                                              std::fabs(lo.z - mManifest.boardCenterZ_mm * 0.001f), std::fabs(hi.z - mManifest.boardCenterZ_mm * 0.001f)});
        const float top = hi.y - lo.y + 0.001f, deep = top + 0.001f;
        lu.above[0] = 0.5f / half; lu.above[1] = top; lu.above[2] = deep; lu.above[3] = 1.0f;
        const std::array<float, 9> of{rs.clipMin.x, rs.clipMin.y, rs.clipMin.z, rs.clipMax.x, rs.clipMax.y, rs.clipMax.z,
                                      float(rs.flipBack), float(rs.showComponents), float(rs.showBoard * 2 + rs.showSolder)};
        drawAbove = !mAboveKnown || of != mAboveOf;
        if (drawAbove) {
            const Mat4 down = Mat4::orthoWGPU(-half, half, -half, half, 0.0f, deep) * Mat4::lookAt({0, top, 0}, {0, 0, 0}, {0, 0, -1});
            std::memcpy(su.lightVP, down.m, sizeof(su.lightVP));
            wgpuQueueWriteBuffer(ctx.queue, mAboveUbo, 0, &su, sizeof(su));
            mAboveOf = of;
            mAboveKnown = true;
        }
    }

    // Cutting mat geometry parameters (identical to Filament main.cpp!)
    const float bxM = mManifest.boardSizeX_mm * 0.001f;
    const float bzM = mManifest.boardSizeZ_mm * 0.001f;
    const float matStepM = boardDiag < 0.035f ? 0.005f : (boardDiag > 0.34f ? 0.020f : 0.010f);
    const float gridHalfX = std::max(matStepM * 5.0f, std::ceil((bxM * 0.5f + std::max(matStepM * 1.8f, boardDiag * 0.24f)) / matStepM) * matStepM);
    const float gridHalfZ = std::max(matStepM * 4.0f, std::ceil((bzM * 0.5f + std::max(matStepM * 1.6f, boardDiag * 0.22f)) / matStepM) * matStepM);
    const float matOuterR = std::hypot(gridHalfX + matStepM, gridHalfZ + matStepM);
    const float logoW = std::clamp(boardDiag * 0.235f, matStepM * 1.5f, gridHalfX * 0.70f);
    const float logoH = logoW * 0.25f;
    const float logoX0 = -bxM * 0.34f;
    const float logoZ0 = bzM * 0.50f + std::max(0.0018f, boardDiag * 0.014f);
    const float shadowSpan = std::max(0.08f, boardDiag * 2.2f);
    const bool isLight = rs.bgMode == 1;

    // Upload Frame UBO
    FrameUboData fu{};
    std::memcpy(fu.viewProj, vp.m, sizeof(fu.viewProj));
    std::memcpy(fu.invViewProj, invVp.m, sizeof(fu.invViewProj));
    std::memcpy(fu.model, model.m, sizeof(fu.model));
    fu.cameraPos[0] = eye.x; fu.cameraPos[1] = eye.y; fu.cameraPos[2] = eye.z; fu.cameraPos[3] = topY;
    fu.clipMin[0] = rs.clipMin.x; fu.clipMin[1] = rs.clipMin.y; fu.clipMin[2] = rs.clipMin.z;
    fu.clipMax[0] = rs.clipMax.x; fu.clipMax[1] = rs.clipMax.y; fu.clipMax[2] = rs.clipMax.z;
    fu.boardParams[0] = rs.maskOpacity;
    fu.boardParams[1] = rs.showSilkscreen ? 1.0f : 0.0f;
    fu.boardParams[2] = rs.showCopperOnly ? 1.0f : 0.0f;
    fu.boardParams[3] = rs.bakedAO;
    fu.boardParams2[0] = rs.normalStrength;
    fu.boardParams2[1] = rs.clearCoatScale;
    fu.boardParams2[2] = rs.roughnessScale;
    fu.boardParams2[3] = rs.chromePreview ? 1.0f : 0.0f;
    fu.maskTint[0] = rs.maskTint.x; fu.maskTint[1] = rs.maskTint.y; fu.maskTint[2] = rs.maskTint.z;
    fu.maskTint[3] = rs.hasCustomTint ? 1.0f : 0.0f;
    fu.maskBare[0] = rs.maskBare.x; fu.maskBare[1] = rs.maskBare.y; fu.maskBare[2] = rs.maskBare.z;
    fu.maskBare[3] = isLight ? 1.0f : 0.0f;
    fu.floorParams[0] = 1.0f / shadowSpan;
    fu.floorParams[1] = matOuterR * 0.72f;
    fu.floorParams[2] = matOuterR * 1.65f;
    fu.floorParams[3] = isLight ? 0.58f : 0.42f;
    fu.matParams[0] = gridHalfX;
    fu.matParams[1] = gridHalfZ;
    fu.matParams[2] = matStepM;
    fu.matParams[3] = rs.showMat ? (rs.hdriIndex > 0 ? 2.0f : 1.0f) : 0.0f;
    fu.matLogoRect[0] = logoX0;
    fu.matLogoRect[1] = logoZ0;
    fu.matLogoRect[2] = 1.0f / std::max(1e-4f, logoW);
    fu.matLogoRect[3] = 1.0f / std::max(1e-4f, logoH);
    if (isLight) {
        fu.deskColor[0] = 0.56f; fu.deskColor[1] = 0.57f; fu.deskColor[2] = 0.59f;
    } else {
        fu.deskColor[0] = 0.011f; fu.deskColor[1] = 0.012f; fu.deskColor[2] = 0.015f;
    }
    // The studio's lights fall on it: a surface this much darker than the colour asked for is seen as that colour.
    const auto painted = [&](int shift) {
        const float v = float((rs.bgColor >> shift) & 255) / 255.0f;
        return 0.66f * (v <= 0.04045f ? v / 12.92f : std::pow((v + 0.055f) / 1.055f, 2.4f));
    };
    const bool paint = isLight && rs.bgColor >= 0;
    if (paint) for (int i = 0; i < 3; ++i) fu.deskColor[i] = painted(16 - 8 * i);
    fu.deskColor[3] = boardDiag;
    std::copy_n(mWipe, 4, fu.wipe);
    fu.fine[0] = 1.0f / rs.larger;
    static const char* relief = std::getenv("SEXCRANDR_RELIEF"); // 0: flat, to compare
    fu.fine[2] = relief && std::string_view(relief) == "0" ? 0.0f : 1.0f;
    fu.fine[1] = -std::log2(rs.larger);
    wgpuQueueWriteBuffer(ctx.queue, mFrameUbo, 0, &fu, sizeof(fu));

    // Upload Lighting UBO
    std::memcpy(lu.viewProj, vp.m, sizeof(lu.viewProj));
    std::memcpy(lu.invViewProj, invVp.m, sizeof(lu.invViewProj));
    std::memcpy(lu.lightVP, lightVP.m, sizeof(lu.lightVP));
    lu.cameraPos[0] = eye.x; lu.cameraPos[1] = eye.y; lu.cameraPos[2] = eye.z; lu.cameraPos[3] = topY;
    lu.studio[0] = 1.0f / std::max(0.02f, boardDiag);
    lu.studio[1] = topY;
    lu.studio[2] = 1.0f; // scene-linear radiance; exposure applied cleanly in tonemap pass
    lu.studio[3] = envRot;
    lu.lightParams[0] = rs.keyIntensity;
    lu.lightParams[1] = rs.envIntensity;
    lu.lightParams[2] = isLight ? 1.0f : 0.0f;
    lu.lightParams[3] = rs.hdriIndex > 0 ? 1.0f : 0.0f;
    lu.screenParams[0] = static_cast<float>(mWidth);
    lu.screenParams[1] = static_cast<float>(mHeight);
    lu.screenParams[2] = static_cast<float>(joining ? 1 + mMoving % 64 : sampleIdx);
    lu.past[1] = joining ? 1.0f : 0.0f;
    lu.past[2] = clear ? 1.0f : 0.0f;
    if (joining && mPastNow->last()) {
        std::memcpy(lu.pastViewProj, mPastNow->lastView().m, sizeof(lu.pastViewProj));
        lu.past[0] = 1.0f;
    }
    if (joining && mPastNow->last() != mLightPast) rebuildLightingBindGroup(ctx);
    lu.screenParams[3] = rs.rtIndirect ? 1.0f : 0.0f;
    lu.keyDir[0] = keyDir.x; lu.keyDir[1] = keyDir.y; lu.keyDir[2] = keyDir.z;
    lu.keyDir[3] = 1.5f * (2.0f * shHalf / kShadowSize);
    if (rs.bgMode == 2) {
        lu.bgParams[0] = 0.22f; lu.bgParams[1] = 0.31f; lu.bgParams[2] = 0.48f;
    } else if (isLight) {
        lu.bgParams[0] = 0.62f; lu.bgParams[1] = 0.64f; lu.bgParams[2] = 0.67f;
    } else {
        lu.bgParams[0] = 0.006f; lu.bgParams[1] = 0.007f; lu.bgParams[2] = 0.010f;
    }
    if (paint) for (int i = 0; i < 3; ++i) lu.bgParams[i] = 1.1f * fu.deskColor[i];
    lu.bgParams[3] = rs.bgMode == 3 ? 1.0f : (rs.bgMode == 2 ? -1.0f : 0.0f);
    wgpuQueueWriteBuffer(ctx.queue, mLightUbo, 0, &lu, sizeof(lu));

    mHidden = (rs.showBoard ? 0u : 7u) | (rs.showComponents ? 0u : 8u) | (rs.showSolder ? 0u : 16u);
    // Upload Stage 2 Path Tracer UBO when ray tracing or path tracing is active
    const bool useRayTracing = (rs.pathtrace || rs.rtIndirect) && traces() && mPtBG0 && mPtBG1;
    // The part of the picture that has clear bodies in it, in groups of 8 x 8.
    uint32_t clearAt[4]{};
    if (clear) {
        float lo[2] = {1, 1}, hi[2] = {-1, -1};
        for (const auto& [ref, lens] : mHeat.lenses()) for (int i = 0; i < 8; ++i) {
            const Vec3 p = model.transformPoint({i & 1 ? lens.hi.x : lens.lo.x, i & 2 ? lens.hi.y : lens.lo.y, i & 4 ? lens.hi.z : lens.lo.z});
            const float* m = vp.m;
            const float w = m[3] * p.x + m[7] * p.y + m[11] * p.z + m[15];
            const float at[2] = {m[0] * p.x + m[4] * p.y + m[8] * p.z + m[12], m[1] * p.x + m[5] * p.y + m[9] * p.z + m[13]};
            for (int k = 0; k < 2; ++k) {
                lo[k] = w > 1e-5f ? std::min(lo[k], at[k] / w) : -1.0f;
                hi[k] = w > 1e-5f ? std::max(hi[k], at[k] / w) : 1.0f;
            }
        }
        const float size[2] = {float(mWidth), float(mHeight)};
        std::swap(lo[1], hi[1]);
        lo[1] = -lo[1];
        hi[1] = -hi[1];
        for (int k = 0; k < 2; ++k) {
            const float from = std::clamp((lo[k] * 0.5f + 0.5f) * size[k] - 8.0f, 0.0f, size[k]), to = std::clamp((hi[k] * 0.5f + 0.5f) * size[k] + 8.0f, 0.0f, size[k]);
            clearAt[k] = uint32_t(from) / 8u;
            clearAt[2 + k] = to > from ? (uint32_t(std::ceil(to)) + 7u) / 8u - clearAt[k] : 0u;
        }
        if (clearAt[2] == 0 || clearAt[3] == 0) clear = false;
    }
    PathTraceUboData ptu{};
    if (useRayTracing || clear) {
        std::memcpy(ptu.panels, lu.panels, sizeof(lu.panels));
        std::memcpy(ptu.invViewProj, invVp.m, sizeof(ptu.invViewProj));
        ptu.cameraPos[0] = eye.x; ptu.cameraPos[1] = eye.y; ptu.cameraPos[2] = eye.z; ptu.cameraPos[3] = topY;
        ptu.studio[0] = std::max(0.02f, boardDiag);
        ptu.studio[1] = envRot;
        ptu.studio[2] = float(onward ? std::max(1, rs.looks) : 1);
        ptu.studio[3] = clear ? float(clearAt[0] + clearAt[1] * 4096u) : rs.pathtrace ? 4.0f : 2.0f;
        if (!clear) {
            mLooks = uint32_t(ptu.studio[2]);
            mBounces = uint32_t(ptu.studio[3]);
        }
        ptu.lightParams[0] = rs.keyIntensity;
        ptu.lightParams[1] = rs.envIntensity;
        ptu.lightParams[2] = isLight ? 1.0f : 0.0f;
        ptu.lightParams[3] = rs.hdriIndex > 0 ? 1.0f : 0.0f;
        ptu.screenInfo[0] = static_cast<float>(mWidth);
        ptu.screenInfo[1] = static_cast<float>(mHeight);
        ptu.screenInfo[2] = clear ? lu.screenParams[2] : static_cast<float>(place);
        ptu.screenInfo[3] = static_cast<float>(mBvh.nodes.size());
        ptu.bgParams[0] = lu.bgParams[0]; ptu.bgParams[1] = lu.bgParams[1];
        ptu.bgParams[2] = lu.bgParams[2]; ptu.bgParams[3] = lu.bgParams[3];
        ptu.matTint[0] = rs.maskTint.x; ptu.matTint[1] = rs.maskTint.y;
        ptu.matTint[2] = rs.maskTint.z; ptu.matTint[3] = rs.hasCustomTint ? 1.0f : 0.0f;
        std::copy_n(fu.deskColor, 3, ptu.floorInfo);
        if (!isLight && !rs.showMat) {
            ptu.floorInfo[0] = 0.0038f; ptu.floorInfo[1] = 0.0044f; ptu.floorInfo[2] = 0.0056f;
        }
        ptu.floorInfo[3] = rs.showMat ? 1.0f : 0.0f;
        std::copy_n(fu.clipMin, 4, ptu.clipMin);
        std::copy_n(fu.clipMax, 4, ptu.clipMax);
        ptu.clipMax[3] = float(mHidden);
        ptu.clipMin[3] = rs.showCopperOnly && mTopLay.width > 1 ? 1.0f : 0.0f;
        wgpuQueueWriteBuffer(ctx.queue, mPtUbo, 0, &ptu, sizeof(ptu));
    }

    // Upload Post UBO
    const int writeAccum = mAccumIndex;
    mAccumIndex = 1 - mAccumIndex;
    mSampleCount = sampleIdx;

    PostUboData pu{};
    pu.sampleIndex = static_cast<float>(sampleIdx);
    pu.exposure = rs.exposure;
    pu.bloomAmount = rs.bloomAmount;
    pu.vignette = rs.vignette;
    pu.toneMode = static_cast<float>(rs.toneMode);
    pu.width = static_cast<float>(mWidth);
    pu.height = static_cast<float>(mHeight);
    pu.filterMode = useRayTracing ? 0.0f : (rs.realtime ? 1.0f : 2.0f);
    if (cam.dofEnabled && !cam.ortho) {
        // The jittered lens projects to R * focalPixels * (1/z - 1/focus).
        // Perspective depth is affine in reciprocal view distance.
        const float scale = lensRadiusM * focalMm * mHeight / 24.0f;
        pu.coc[0] = scale * (1.0f / zFar - 1.0f / zNear);
        pu.coc[1] = scale * (1.0f / zNear - 1.0f / focusDist);
    }
    pu.coc[2] = joining && mPastNow->last() ? 1.0f : 0.0f;
    pu.coc[3] = onward || grows ? 1.0f : 0.0f;
    if (grows) pu.filterMode = 0.0f;
    if (joining || onward) {
        pu.shift[0] = jx * float(mWidth) * 0.5f;
        pu.shift[1] = -jy * float(mHeight) * 0.5f;
    }
    wgpuQueueWriteBuffer(ctx.queue, mPostUbo, 0, &pu, sizeof(pu));
    if ((onward || grows) && runTonemap && rs.larger > 1.0f) { // a film larger than what is traced for it is developed at its own size
        pu.width = float(grown(mWidth, rs.larger));
        pu.height = float(grown(mHeight, rs.larger));
        pu.coc[0] *= rs.larger;
        pu.coc[1] *= rs.larger;
        if (pu.coc[0] != 0.0f) pu.coc[3] = 2.0f;
        mPostLarger.assign(reinterpret_cast<const uint8_t*>(&pu), reinterpret_cast<const uint8_t*>(&pu) + sizeof(pu));
    }

    WGPUCommandEncoder enc = wgpuDeviceCreateCommandEncoder(ctx.device, nullptr);
    // With SEXCRANDR_PROFILE each pass is waited for by itself and said with its time.
    static const bool timed = std::getenv("SEXCRANDR_PROFILE") != nullptr;
    auto passBegan = std::chrono::steady_clock::now();
    const auto lap = [&](const char* pass) {
        if (!timed) return;
        WGPUCommandBuffer part = wgpuCommandEncoderFinish(enc, nullptr);
        wgpuQueueSubmit(ctx.queue, 1, &part);
        wgpuCommandBufferRelease(part);
        wgpuCommandEncoderRelease(enc);
        wgpuDevicePoll(ctx.device, true, nullptr);
        const auto now = std::chrono::steady_clock::now();
        std::cout << "pass " << pass << ' ' << std::chrono::duration<double, std::milli>(now - passBegan).count() << std::endl;
        passBegan = now;
        enc = wgpuDeviceCreateCommandEncoder(ctx.device, nullptr);
    };

    // --- Pass 1: Shadow Map (skipped in Stage 2 ray-traced mode!). The samples of a moving view share one. ---
    const auto drawBodies = [&](WGPUTextureView depth, WGPUBindGroup from) {
        WGPURenderPassDepthStencilAttachment ds{};
        ds.view = depth;
        ds.depthLoadOp = WGPULoadOp_Clear;
        ds.depthStoreOp = WGPUStoreOp_Store;
        ds.depthClearValue = 1.0f;
        WGPURenderPassDescriptor rpd{};
        rpd.depthStencilAttachment = &ds;
        WGPURenderPassEncoder pass = wgpuCommandEncoderBeginRenderPass(enc, &rpd);
        wgpuRenderPassEncoderSetPipeline(pass, mShadowPipe);
        wgpuRenderPassEncoderSetBindGroup(pass, 0, from, 0, nullptr);
        wgpuRenderPassEncoderSetVertexBuffer(pass, 0, mVertexBuf, 0, WGPU_WHOLE_SIZE);
        wgpuRenderPassEncoderSetVertexBuffer(pass, 1, mWhoseBuf, 0, WGPU_WHOLE_SIZE);
        wgpuRenderPassEncoderSetIndexBuffer(pass, mIndexBuf, WGPUIndexFormat_Uint32, 0, WGPU_WHOLE_SIZE);
        for (const auto& sm : mScene.submeshes) {
            if (sm.role == MeshRole::BoardTop || sm.role == MeshRole::BoardBot || sm.role == MeshRole::BoardEdge) {
                if (!rs.showBoard) continue;
            } else if (sm.role == MeshRole::Component && !rs.showComponents) continue;
            else if (sm.role == MeshRole::Solder && !rs.showSolder) continue;
            wgpuRenderPassEncoderDrawIndexed(pass, sm.indexCount, 1, sm.firstIndex, 0, 0);
        }
        wgpuRenderPassEncoderEnd(pass);
        wgpuRenderPassEncoderRelease(pass);
    };
    if (!useRayTracing && !(joining && sampleIdx > 1)) drawBodies(mShadowDepth.view, mShadowBG);
    if (drawAbove) drawBodies(mAbove.view, mAboveBG);
    lap("shadow");

    // --- Pass 2: Deferred G-Buffer (5 MRTs + Depth) ---
    {
        WGPURenderPassColorAttachment ca[5]{};
        for (int i = 0; i < 5; ++i) {
            ca[i].view = mGBufRT[i].view;
            ca[i].depthSlice = WGPU_DEPTH_SLICE_UNDEFINED;
            ca[i].loadOp = WGPULoadOp_Clear;
            ca[i].storeOp = WGPUStoreOp_Store;
            ca[i].clearValue = {0, 0, 0, 0};
        }
        WGPURenderPassDepthStencilAttachment ds{};
        ds.view = mGBufDepth.view;
        ds.depthLoadOp = WGPULoadOp_Clear;
        ds.depthStoreOp = WGPUStoreOp_Store;
        ds.depthClearValue = 1.0f;

        WGPURenderPassDescriptor rpd{};
        rpd.colorAttachmentCount = rs.surfaces ? 1 : 5;
        rpd.colorAttachments = ca;
        rpd.depthStencilAttachment = &ds;

        WGPURenderPassEncoder pass = wgpuCommandEncoderBeginRenderPass(enc, &rpd);
        wgpuRenderPassEncoderSetBindGroup(pass, 0, mFrameBG, 0, nullptr);
        wgpuRenderPassEncoderSetBindGroup(pass, 2, mHeat.mapGroup(ctx), 0, nullptr);

        // What is nearest first: a pixel that is hidden by then is not worked out. The parts, the board they stand on, the desk under it.
        wgpuRenderPassEncoderSetVertexBuffer(pass, 0, mVertexBuf, 0, WGPU_WHOLE_SIZE);
        wgpuRenderPassEncoderSetVertexBuffer(pass, 1, mWhoseBuf, 0, WGPU_WHOLE_SIZE);
        wgpuRenderPassEncoderSetIndexBuffer(pass, mIndexBuf, WGPUIndexFormat_Uint32, 0, WGPU_WHOLE_SIZE);
        const Vec3 from = inverseMat4(assemblyMatrix(rs.flipBack)).transformPoint(eye);
        const MeshRole facing = from.y > 0.5f * (mScene.assemblyMin.y + mScene.assemblyMax.y) ? MeshRole::BoardTop : MeshRole::BoardBot;
        const auto turn = [&](MeshRole role) {
            return role == MeshRole::Component ? 0 : role == MeshRole::Solder ? 1 : role == facing ? 2 : role == MeshRole::BoardEdge ? 3 : 4;
        };
        if (rs.surfaces && !mColourPipe[0]) createSurfacePipes(ctx, mColourPipe, "fs_colour", 1);
        const auto& pipes = rs.surfaces ? mColourPipe : mGBufPipe;
        int set = -1;
        for (int now = 0; now < 5; ++now) for (const auto& sm : mScene.submeshes) {
            if (turn(sm.role) != now) continue;
            if (sm.role == MeshRole::BoardTop || sm.role == MeshRole::BoardBot || sm.role == MeshRole::BoardEdge) {
                if (!rs.showBoard) continue;
            } else if (sm.role == MeshRole::Component && !rs.showComponents) continue;
            else if (sm.role == MeshRole::Solder && !rs.showSolder) continue;
            const int surface = mMaterialsGpu[sm.materialIndex].surface;
            if (surface != set) wgpuRenderPassEncoderSetPipeline(pass, pipes[set = surface]);
            wgpuRenderPassEncoderSetBindGroup(pass, 1, mMaterialsGpu[sm.materialIndex].bindGroup, 0, nullptr);
            wgpuRenderPassEncoderDrawIndexed(pass, sm.indexCount, 1, sm.firstIndex, 0, 0);
        }
        // Studio desk / cutting mat
        if (rs.bgMode < 2) {
            wgpuRenderPassEncoderSetPipeline(pass, pipes[3]);
            wgpuRenderPassEncoderSetBindGroup(pass, 1, mSlateMatBG, 0, nullptr);
            wgpuRenderPassEncoderSetVertexBuffer(pass, 0, mSlateVertexBuf, 0, WGPU_WHOLE_SIZE);
            wgpuRenderPassEncoderSetVertexBuffer(pass, 1, mWhoseBuf, 0, WGPU_WHOLE_SIZE);
            wgpuRenderPassEncoderSetIndexBuffer(pass, mSlateIndexBuf, WGPUIndexFormat_Uint32, 0, WGPU_WHOLE_SIZE);
            wgpuRenderPassEncoderDrawIndexed(pass, 6, 1, 0, 0, 0);
        }

        wgpuRenderPassEncoderEnd(pass);
        wgpuRenderPassEncoderRelease(pass);
    }

    const bool cut = rs.clipMax.x > rs.clipMin.x || rs.clipMax.y > rs.clipMin.y || rs.clipMax.z > rs.clipMin.z;
    mCutMin = rs.clipMin;
    mCutMax = rs.clipMax;
    if (cut) drawCutDepth(ctx, enc);
    lap("surfaces");
    if (rs.surfaces) {
        WGPUCommandBuffer part = wgpuCommandEncoderFinish(enc, nullptr);
        wgpuQueueSubmit(ctx.queue, 1, &part);
        wgpuCommandBufferRelease(part);
        wgpuCommandEncoderRelease(enc);
        mTracedView = {invVp, steady * Mat4::lookAt(baseEye, cam.targetOffset, up), sampleIdx, {}, inverseMat4(model), {}};
        mGlares = rs.bloomAmount > 0.001f;
        mGlareExposure = rs.exposure;
        return;
    }

    // --- Pass 3: Stage 2 GPU Compute Path Tracer / RT GI OR Stage 1 Deferred Lighting ---
    bool byHand = false;
#ifdef SEXCRANDR_CPU_TRACE
    if (useRayTracing && !clear && ctx.software && CpuTrace::able()) {
        WGPUCommandBuffer part = wgpuCommandEncoderFinish(enc, nullptr);
        wgpuQueueSubmit(ctx.queue, 1, &part);
        wgpuCommandBufferRelease(part);
        wgpuCommandEncoderRelease(enc);
        const auto or1 = [&](const GpuTexture& t) { return t.view ? &t : &mWhiteTex; };
        const int printed = mScene.markings();
        const GpuTexture* const out[3] = {&mHdrCurrent, &mAovAlbedoCur, &mAovNormalCur};
        mHeat.mapGroup(ctx);
        byHand = mCpuTrace.trace(ctx,
            {{"uPt", &ptu, sizeof(ptu)}, {"bvhNodes", mBvh.nodes.data(), mBvh.nodes.size() * sizeof(GpuBvhNode)},
             {"bvhTris", mBvh.triangles.data(), mBvh.triangles.size() * sizeof(GpuBvhTri)}, {"bvhTriTail", mBvh.triangles.data(), 0},
             {"bvhMats", mBvh.materials.data(), mBvh.materials.size() * sizeof(GpuBvhMat)}},
            {{"uFields", mHeat.fields()}, {"fieldAt", mHeat.fieldAt()}, {"lamps", mHeat.lamps(ctx)}, {"envTable", mEnvTable}},
            {{"tRT0_", &mGBufRT[0], false}, {"tRT1_", &mGBufRT[1], false}, {"tRT2_", &mGBufRT[2], false}, {"tRT3_", &mGBufRT[3], false},
             {"tRT4_", &mGBufRT[4], false}, {"tDepth", &mGBufDepth, false}, {"tHdri", &mHdriTex, true}, {"tBoardTopBC", or1(mTopBC), true},
             {"tBoardBotBC", or1(mBotBC), true}, {"tBoardTopSurface", &mTopSurf, true}, {"tBoardBotSurface", &mBotSurf, true},
             {"tBoardTopLayers", or1(mTopLay), true}, {"tBoardBotLayers", or1(mBotLay), true},
             {"tMarkings", printed >= 0 && size_t(printed) < mEmbeddedTextures.size() ? &mEmbeddedTextures[printed] : &mWhiteTex, true}},
            out, mWidth, mHeight);
        enc = wgpuDeviceCreateCommandEncoder(ctx.device, nullptr);
    }
#endif
    if (!byHand && useRayTracing && !clear && mWaves.ready()) {
        const WGPUBindGroup groups[3] = {mPtBG0, mPtBG1, mHeat.mapGroup(ctx)};
        mWaves.trace(ctx, enc, groups, mWidth, mHeight, mLooks, mBounces);
    } else if (!byHand && (useRayTracing || clear)) {
        WGPUComputePassEncoder cpass = wgpuCommandEncoderBeginComputePass(enc, nullptr);
        wgpuComputePassEncoderSetPipeline(cpass, clear ? mClearPipe : mPtPipe);
        wgpuComputePassEncoderSetBindGroup(cpass, 0, mPtBG0, 0, nullptr);
        wgpuComputePassEncoderSetBindGroup(cpass, 1, mPtBG1, 0, nullptr);
        wgpuComputePassEncoderSetBindGroup(cpass, 2, mHeat.mapGroup(ctx), 0, nullptr);
        if (clear) wgpuComputePassEncoderDispatchWorkgroups(cpass, clearAt[2], clearAt[3], 1u);
        else wgpuComputePassEncoderDispatchWorkgroups(cpass, (mWidth + 7u) / 8u, (mHeight + 7u) / 8u, 1u);
        wgpuComputePassEncoderEnd(cpass);
        wgpuComputePassEncoderRelease(cpass);
        if (clear) lap("clear");
    }
    if (!useRayTracing) {
        WGPURenderPassColorAttachment ca{};
        ca.view = mHdrCurrent.view;
        ca.depthSlice = WGPU_DEPTH_SLICE_UNDEFINED;
        ca.loadOp = WGPULoadOp_Clear;
        ca.storeOp = WGPUStoreOp_Store;
        WGPURenderPassDescriptor rpd{};
        rpd.colorAttachmentCount = 1; rpd.colorAttachments = &ca;
        WGPURenderPassEncoder pass = wgpuCommandEncoderBeginRenderPass(enc, &rpd);
        wgpuRenderPassEncoderSetPipeline(pass, mLightPipe);
        wgpuRenderPassEncoderSetBindGroup(pass, 0, mLightBG, 0, nullptr);
        wgpuRenderPassEncoderDraw(pass, 3, 1, 0, 0);
        wgpuRenderPassEncoderEnd(pass);
        wgpuRenderPassEncoderRelease(pass);
    }

    lap(useRayTracing ? "trace" : "light");
    // --- Pass 4: Progressive HDR Accumulation (+ Temporally-Aligned OIDN AOV Accumulation) ---
    auto runAccumPass = [&](WGPUTextureView dstView, WGPUBindGroup bg) {
        WGPURenderPassColorAttachment ca{};
        ca.view = dstView;
        ca.depthSlice = WGPU_DEPTH_SLICE_UNDEFINED;
        ca.loadOp = WGPULoadOp_Clear;
        ca.storeOp = WGPUStoreOp_Store;
        WGPURenderPassDescriptor rpd{};
        rpd.colorAttachmentCount = 1; rpd.colorAttachments = &ca;
        WGPURenderPassEncoder pass = wgpuCommandEncoderBeginRenderPass(enc, &rpd);
        wgpuRenderPassEncoderSetPipeline(pass, mAccumPipe);
        wgpuRenderPassEncoderSetBindGroup(pass, 0, bg, 0, nullptr);
        wgpuRenderPassEncoderDraw(pass, 3, 1, 0, 0);
        wgpuRenderPassEncoderEnd(pass);
        wgpuRenderPassEncoderRelease(pass);
    };
    runAccumPass(mAccum[writeAccum].view, mAccumBG[writeAccum]);
    if (useRayTracing && rs.useOidn) {
        if (!mAovAlbedoAccum.view) {
            mAovAlbedoAccum = ctx.createRenderTarget(mWidth, mHeight, WGPUTextureFormat_RGBA16Float, WGPUTextureUsage_CopySrc, "aov_alb_accum");
            mAovNormalAccum = ctx.createRenderTarget(mWidth, mHeight, WGPUTextureFormat_RGBA16Float, WGPUTextureUsage_CopySrc, "aov_nrm_accum");
        }
        WGPURenderPassColorAttachment ca[2]{};
        for (auto& c : ca) {
            c.depthSlice = WGPU_DEPTH_SLICE_UNDEFINED;
            c.loadOp = sampleIdx <= 1 ? WGPULoadOp_Clear : WGPULoadOp_Load;
            c.storeOp = WGPUStoreOp_Store;
        }
        ca[0].view = mAovAlbedoAccum.view;
        ca[1].view = mAovNormalAccum.view;
        WGPURenderPassDescriptor rpd{};
        rpd.colorAttachmentCount = 2; rpd.colorAttachments = ca;
        WGPURenderPassEncoder pass = wgpuCommandEncoderBeginRenderPass(enc, &rpd);
        const double w = 1.0 / double(std::max(1u, sampleIdx));
        const WGPUColor weight{w, w, w, w};
        wgpuRenderPassEncoderSetBlendConstant(pass, &weight);
        wgpuRenderPassEncoderSetPipeline(pass, mGuidesPipe);
        wgpuRenderPassEncoderSetBindGroup(pass, 0, mGuidesBG, 0, nullptr);
        wgpuRenderPassEncoderDraw(pass, 3, 1, 0, 0);
        wgpuRenderPassEncoderEnd(pass);
        wgpuRenderPassEncoderRelease(pass);
    }
    mHeat.sample(ctx, enc, mManifest, mShaderDir, {vp, invVp, model, boardDiag, sampleIdx},
                 {mGBufDepth.view}, mWidth, mHeight);

    lap("sum");
    mJoined = joining && !grows && runTonemap && targetView;
    WGPUBindGroup shown = mTonemapBG[writeAccum];
    if (mJoined) shown = postGroup(ctx, mPast.join(ctx, enc, mShaderDir, mLinearSampler, mAccum[writeAccum].view, mGBufDepth.view,
                                                   {invVp, steady * Mat4::lookAt(baseEye, cam.targetOffset, up), sampleIdx, {}, inverseMat4(model), mHeat.newPictures()}, mWidth, mHeight));

    if (onward || grows) {
        if (sampleIdx <= 1) mTaken[0] = mTaken[1] = 0.0f;
        const Mat4 back = steady * Mat4::lookAt(baseEye, cam.targetOffset, up) * invVp; // from this sample's screen to one without its offset
        const float over = back.m[11] * 0.5f + back.m[15];
        mTaken[0] += 0.5f * (back.m[8] * 0.5f + back.m[12]) / over;
        mTaken[1] -= 0.5f * (back.m[9] * 0.5f + back.m[13]) / over;
    }
    if ((onward || grows) && runTonemap) {
        // A traced one is cleaned first, and joined with the ones before then (renderTraced).
        mTracedView = {invVp, steady * Mat4::lookAt(baseEye, cam.targetOffset, up), sampleIdx, {}, inverseMat4(model), mHeat.newPictures()};
        for (int i = 0; i < 2; ++i) mTracedView.taken[i] = mTaken[i] / float(std::max(1u, sampleIdx));
        runTonemap = false;
    }

    lap("past");
    mGlares = rs.bloomAmount > 0.001f;
    mGlareExposure = rs.exposure;
    if (mGlares && runTonemap && targetView) mGlare.spread(ctx, enc, mShaderDir, mJoined ? mPast.last() : mAccum[writeAccum].view, rs.exposure);
    lap("glare");
    // --- Pass 5: Optical Bloom + Blender 5 AgX Tonemap ---
    if (runTonemap && targetView) {
        WGPURenderPassColorAttachment ca{};
        ca.view = targetView;
        ca.depthSlice = WGPU_DEPTH_SLICE_UNDEFINED;
        ca.loadOp = WGPULoadOp_Clear;
        ca.storeOp = WGPUStoreOp_Store;
        WGPURenderPassDescriptor rpd{};
        rpd.colorAttachmentCount = 1; rpd.colorAttachments = &ca;
        WGPURenderPassEncoder pass = wgpuCommandEncoderBeginRenderPass(enc, &rpd);
        bool isHeadless = (targetView == mHeadlessOut.view);
        wgpuRenderPassEncoderSetPipeline(pass, isHeadless ? mTonemapRgba8Pipe : mTonemapDisplayPipe);
        wgpuRenderPassEncoderSetBindGroup(pass, 0, shown, 0, nullptr);
        wgpuRenderPassEncoderDraw(pass, 3, 1, 0, 0);
        wgpuRenderPassEncoderEnd(pass);
        wgpuRenderPassEncoderRelease(pass);
        overlays(ctx, enc, targetView, isHeadless ? WGPUTextureFormat_RGBA8Unorm : mDisplayFormat,
                   mAccum[writeAccum].view);
    }
    if (mJoined) wgpuBindGroupRelease(shown);
    lap("picture");

    WGPUCommandBuffer cb = wgpuCommandEncoderFinish(enc, nullptr);
    wgpuQueueSubmit(ctx.queue, 1, &cb);
    wgpuCommandBufferRelease(cb);
    wgpuCommandEncoderRelease(enc);
    if (grows && mShowLarger) showLarger(ctx, mPastLarger, mAccum[writeAccum], "fs_larger", rs.larger);
}

void DeferredRenderer::presentAccumulated(const WgpuContext& ctx, WGPUTextureView targetView,
                                          const std::array<uint32_t, 4>* part) {
    if (!targetView || mSampleCount == 0 || !mTonemapBG[1 - mAccumIndex]) return;
    WGPUCommandEncoder enc = wgpuDeviceCreateCommandEncoder(ctx.device, nullptr);
    if (mCleanShown || (mJoined && mPast.last())) {
        WGPUTextureView light = mCleanShown ? mLargerShown->last() : mPast.last();
        const bool lens = mCleanShown && targetView == mLarger.view && mLens.view;
        const auto over = [&](WGPURenderPipeline pipe, WGPUTextureView to, WGPUTextureView with) {
            WGPUBindGroup group = postGroup(ctx, light, with);
            WGPURenderPassColorAttachment ca{};
            ca.view = to;
            ca.depthSlice = WGPU_DEPTH_SLICE_UNDEFINED;
            ca.loadOp = WGPULoadOp_Clear;
            ca.storeOp = WGPUStoreOp_Store;
            WGPURenderPassDescriptor rpd{};
            rpd.colorAttachmentCount = 1;
            rpd.colorAttachments = &ca;
            WGPURenderPassEncoder pass = wgpuCommandEncoderBeginRenderPass(enc, &rpd);
            wgpuRenderPassEncoderSetPipeline(pass, pipe);
            wgpuRenderPassEncoderSetBindGroup(pass, 0, group, 0, nullptr);
            wgpuRenderPassEncoderDraw(pass, 3, 1, 0, 0);
            wgpuRenderPassEncoderEnd(pass);
            wgpuRenderPassEncoderRelease(pass);
            wgpuBindGroupRelease(group);
        };
        if (mCleanShown) {
            if (!mNear.view) mNear = ctx.createRenderTarget((mWidth + 15) / 16, (mHeight + 15) / 16, WGPUTextureFormat_RGBA16Float, 0, "near");
            if (!mWidest.view) mWidest = ctx.createRenderTarget((mWidth + 15) / 16, (mHeight + 15) / 16, WGPUTextureFormat_RGBA16Float, 0, "widest");
            over(mWidestPipe, mWidest.view, nullptr);
            over(mNearPipe, mNear.view, mWidest.view);
            timed(ctx, enc, "near");
        }
        if (lens) {
            over(mLensPipe, mLens.view, mNear.view);
            timed(ctx, enc, "lens");
        }
        WGPUBindGroup shown = postGroup(ctx, light, lens ? mLens.view : mCleanShown ? mNear.view : nullptr);
        if (mGlares) mGlare.spread(ctx, enc, mShaderDir, light, mGlareExposure, targetView == mLarger.view ? mShownLarger : 1.0f);
        timed(ctx, enc, "spread");
        develop(ctx, enc, targetView, shown, part);
        timed(ctx, enc, mCleanShown ? "picture" : "develop"); // two names: one costs next to nothing, and would hide the other
        wgpuBindGroupRelease(shown);
    } else {
        if (mGlares) mGlare.spread(ctx, enc, mShaderDir, mAccum[1 - mAccumIndex].view, mGlareExposure);
        develop(ctx, enc, targetView, mTonemapBG[1 - mAccumIndex], part);
    }
    WGPUCommandBuffer cb = wgpuCommandEncoderFinish(enc, nullptr);
    wgpuQueueSubmit(ctx.queue, 1, &cb);
    wgpuCommandBufferRelease(cb);
    wgpuCommandEncoderRelease(enc);
}

WGPUBindGroup DeferredRenderer::postGroup(const WgpuContext& ctx, WGPUTextureView light, WGPUTextureView lens) const {
    WGPUBindGroupEntry e[6]{};
    for (uint32_t i = 0; i < 6; ++i) e[i].binding = i;
    e[0].buffer = mPostUbo; e[0].size = sizeof(PostUboData);
    e[1].sampler = mClampSampler;
    e[2].textureView = light;
    e[3].textureView = mGlare.view();
    e[4].textureView = mGBufDepth.view;
    e[5].textureView = lens ? lens : mWhiteTex.view;
    WGPUBindGroupDescriptor bgd{};
    bgd.layout = mPostBGL; bgd.entryCount = 6; bgd.entries = e;
    return wgpuDeviceCreateBindGroup(ctx.device, &bgd);
}

void DeferredRenderer::presentSieved(const WgpuContext& ctx, WGPUTextureView targetView) {
    if (!targetView || mSampleCount == 0) return;
    const int last = 1 - mAccumIndex;
    WGPUCommandEncoder enc = wgpuDeviceCreateCommandEncoder(ctx.device, nullptr);
    WGPUTextureView clean = mSieve.over(ctx, enc, mShaderDir, mAccum[last].view, mAovAlbedoAccum.view,
                                        mAovNormalAccum.view, mGBufDepth.view, mWidth, mHeight);
    WGPUBindGroup group = postGroup(ctx, clean);
    if (mGlares) mGlare.spread(ctx, enc, mShaderDir, clean, mGlareExposure);
    develop(ctx, enc, targetView, group);
    wgpuBindGroupRelease(group);
    WGPUCommandBuffer cb = wgpuCommandEncoderFinish(enc, nullptr);
    wgpuQueueSubmit(ctx.queue, 1, &cb);
    wgpuCommandBufferRelease(cb);
    wgpuCommandEncoderRelease(enc);
}

// From linear light to the picture on the screen, with what is laid over it.
void DeferredRenderer::develop(const WgpuContext& ctx, WGPUCommandEncoder enc, WGPUTextureView target, WGPUBindGroup light,
                               const std::array<uint32_t, 4>* part) {
    const bool own = target == mHeadlessOut.view || target == mLarger.view;
    WGPURenderPassColorAttachment ca{};
    ca.view = target;
    ca.depthSlice = WGPU_DEPTH_SLICE_UNDEFINED;
    ca.loadOp = WGPULoadOp_Clear;
    ca.storeOp = WGPUStoreOp_Store;
    WGPURenderPassDescriptor rpd{};
    rpd.colorAttachmentCount = 1;
    rpd.colorAttachments = &ca;
    WGPURenderPassEncoder pass = wgpuCommandEncoderBeginRenderPass(enc, &rpd);
    wgpuRenderPassEncoderSetPipeline(pass, own ? mTonemapRgba8Pipe : mTonemapDisplayPipe);
    wgpuRenderPassEncoderSetBindGroup(pass, 0, light, 0, nullptr);
    if (part) wgpuRenderPassEncoderSetViewport(pass, float((*part)[0]), float((*part)[1]), float((*part)[2]), float((*part)[3]), 0.0f, 1.0f);
    wgpuRenderPassEncoderDraw(pass, 3, 1, 0, 0);
    wgpuRenderPassEncoderEnd(pass);
    wgpuRenderPassEncoderRelease(pass);
    if (!part) overlays(ctx, enc, target, own ? WGPUTextureFormat_RGBA8Unorm : mDisplayFormat, nullptr);
}

void DeferredRenderer::showKept(const WgpuContext& ctx, WGPUTextureView targetView, float much) {
    if (!targetView || !mKept.view) return;
    if (!mKeptPipe) {
        WGPUShaderModule module = ctx.createShaderModule(
            "@group(0) @binding(0) var kept : texture_2d<f32>;\n"
            "@vertex fn vs(@builtin(vertex_index) i : u32) -> @builtin(position) vec4<f32> {\n"
            "    return vec4<f32>(f32((i << 1u) & 2u) * 2.0 - 1.0, 1.0 - f32(i & 2u) * 2.0, 0.0, 1.0);\n"
            "}\n"
            "@fragment fn fs(@builtin(position) at : vec4<f32>) -> @location(0) vec4<f32> {\n"
            "    return textureLoad(kept, vec2<i32>(at.xy), 0);\n"
            "}\n", "kept_wgsl");
        WGPUBlendState blend{};
        blend.color = {WGPUBlendOperation_Add, WGPUBlendFactor_Constant, WGPUBlendFactor_OneMinusConstant};
        blend.alpha = blend.color;
        WGPUColorTargetState t{};
        t.format = mDisplayFormat;
        t.blend = &blend;
        t.writeMask = WGPUColorWriteMask_All;
        WGPUFragmentState frag{};
        frag.module = module;
        frag.entryPoint = wgpuStr("fs");
        frag.targetCount = 1;
        frag.targets = &t;
        WGPURenderPipelineDescriptor rpd{};
        rpd.label = wgpuStr("kept");
        rpd.vertex.module = module;
        rpd.vertex.entryPoint = wgpuStr("vs");
        rpd.primitive.topology = WGPUPrimitiveTopology_TriangleList;
        rpd.multisample.count = 1;
        rpd.multisample.mask = 0xFFFFFFFFu;
        rpd.fragment = &frag;
        mKeptPipe = wgpuDeviceCreateRenderPipeline(ctx.device, &rpd);
        wgpuShaderModuleRelease(module);
    }
    WGPUBindGroupEntry e{};
    e.textureView = mKept.view;
    WGPUBindGroupLayout layout = wgpuRenderPipelineGetBindGroupLayout(mKeptPipe, 0);
    WGPUBindGroupDescriptor bgd{};
    bgd.layout = layout;
    bgd.entryCount = 1;
    bgd.entries = &e;
    WGPUBindGroup group = wgpuDeviceCreateBindGroup(ctx.device, &bgd);
    WGPUCommandEncoder enc = wgpuDeviceCreateCommandEncoder(ctx.device, nullptr);
    WGPURenderPassColorAttachment ca{};
    ca.view = targetView;
    ca.depthSlice = WGPU_DEPTH_SLICE_UNDEFINED;
    ca.loadOp = much >= 1.0f ? WGPULoadOp_Clear : WGPULoadOp_Load;
    ca.storeOp = WGPUStoreOp_Store;
    WGPURenderPassDescriptor rpd{};
    rpd.colorAttachmentCount = 1;
    rpd.colorAttachments = &ca;
    WGPURenderPassEncoder pass = wgpuCommandEncoderBeginRenderPass(enc, &rpd);
    const WGPUColor weight{much, much, much, much};
    wgpuRenderPassEncoderSetBlendConstant(pass, &weight);
    wgpuRenderPassEncoderSetPipeline(pass, mKeptPipe);
    wgpuRenderPassEncoderSetBindGroup(pass, 0, group, 0, nullptr);
    wgpuRenderPassEncoderDraw(pass, 3, 1, 0, 0);
    wgpuRenderPassEncoderEnd(pass);
    wgpuRenderPassEncoderRelease(pass);
    WGPUCommandBuffer cb = wgpuCommandEncoderFinish(enc, nullptr);
    wgpuQueueSubmit(ctx.queue, 1, &cb);
    wgpuCommandBufferRelease(cb);
    wgpuCommandEncoderRelease(enc);
    wgpuBindGroupRelease(group);
    wgpuBindGroupLayoutRelease(layout);
}

bool DeferredRenderer::beginDenoise(const WgpuContext& ctx) {
    if (mWidth == 0 || mHeight == 0 || mSampleCount == 0) return false;
    if (mDenoise.valid()) { // one dropped before: it ends at its next step
        mDenoiseStop = true;
        mDenoise.wait();
        mDenoise = {};
    }
    wgpuDevicePoll(ctx.device, true, nullptr);
    const int lastAccum = 1 - mAccumIndex;
    auto beauty = ctx.readTextureRGBA32F(mAccum[lastAccum].texture, mWidth, mHeight);
    auto albedo = ctx.readTextureRGBA32F(mAovAlbedoAccum.texture, mWidth, mHeight);
    auto normal = ctx.readTextureRGBA32F(mAovNormalAccum.texture, mWidth, mHeight);
    const size_t nPix = static_cast<size_t>(mWidth) * mHeight;
    if (beauty.size() != nPix * 4 || albedo.size() != nPix * 4 || normal.size() != nPix * 4) {
        std::cerr << "[sexcrandr_wgpu] OIDN readback failed\n";
        return false;
    }
    mDenoiseStop = false;
    mDenoiseWanted = true;
    mDenoise = std::async(std::launch::async, [this, w = mWidth, h = mHeight, beauty = std::move(beauty),
                                               albedo = std::move(albedo), normal = std::move(normal)]() mutable {
        const size_t n = static_cast<size_t>(w) * h;
        std::vector<float> beautyRgb(n * 3), albRgb(n * 3), nrmRgb(n * 3);
        for (size_t i = 0; i < n; ++i) {
            std::copy_n(&beauty[i * 4], 3, &beautyRgb[i * 3]);
            std::copy_n(&albedo[i * 4], 3, &albRgb[i * 3]);
            std::copy_n(&normal[i * 4], 3, &nrmRgb[i * 3]);
        }
        const auto began = std::chrono::steady_clock::now();
        const bool ok = !mDenoiseStop && WgpuContext::denoiseOidn(beautyRgb, &albRgb, &nrmRgb, w, h, &mDenoiseStop);
        mDenoiseMs = static_cast<int>(std::chrono::duration_cast<std::chrono::milliseconds>(
            std::chrono::steady_clock::now() - began).count());
        if (!ok) {
            if (!mDenoiseStop) std::cerr << "[sexcrandr_wgpu] OIDN requested but denoising failed or is unavailable\n";
            return std::vector<float>{};
        }
        for (size_t i = 0; i < n; ++i)
            for (int c = 0; c < 3; ++c) beauty[i * 4 + c] = std::max(0.0f, beautyRgb[i * 3 + c]);
        return std::move(beauty);
    });
    return true;
}

std::optional<bool> DeferredRenderer::denoiseDone(const WgpuContext& ctx) {
    if (!mDenoise.valid()) return false;
    if (mDenoise.wait_for(std::chrono::seconds(0)) != std::future_status::ready) return std::nullopt;
    const auto clean = mDenoise.get();
    if (!mDenoiseWanted || clean.size() != static_cast<size_t>(mWidth) * mHeight * 4) return false;
    std::cout << "[sexcrandr_wgpu] OIDN v2.5.1 denoised " << mWidth << "x" << mHeight << " (" << mDenoiseMs << " ms)\n";
    WGPUTexelCopyTextureInfo dst{};
    dst.texture = mAccum[1 - mAccumIndex].texture;
    dst.aspect = WGPUTextureAspect_All;
    WGPUTexelCopyBufferLayout layout{};
    layout.bytesPerRow = mWidth * 16;
    layout.rowsPerImage = mHeight;
    WGPUExtent3D ext{mWidth, mHeight, 1};
    wgpuQueueWriteTexture(ctx.queue, &dst, clean.data(), clean.size() * sizeof(float), &layout, &ext);
    mDenoised = true;
    return true;
}

bool DeferredRenderer::denoiseAccumulated(const WgpuContext& ctx, int* outElapsedMs) {
    if (!beginDenoise(ctx)) return false;
    mDenoise.wait();
    const bool ok = denoiseDone(ctx).value_or(false);
    if (ok && outElapsedMs) *outElapsedMs = mDenoiseMs;
    return ok;
}

// Joins `light` with the pictures of a film before it, `larger` times wider and higher than it is, and develops that.
void DeferredRenderer::timed(const WgpuContext& ctx, WGPUCommandEncoder& enc, const char* pass) {
    static const bool wanted = std::getenv("SEXCRANDR_PROFILE") != nullptr;
    static auto began = std::chrono::steady_clock::now();
    if (!wanted) return;
    WGPUCommandBuffer part = wgpuCommandEncoderFinish(enc, nullptr);
    wgpuQueueSubmit(ctx.queue, 1, &part);
    wgpuCommandBufferRelease(part);
    wgpuCommandEncoderRelease(enc);
    wgpuDevicePoll(ctx.device, true, nullptr);
    const auto now = std::chrono::steady_clock::now();
    if (pass) std::cout << "pass " << pass << ' ' << std::chrono::duration<double, std::milli>(now - began).count() << std::endl;
    began = now;
    enc = wgpuDeviceCreateCommandEncoder(ctx.device, nullptr);
}

#ifdef SEXCRANDR_CPU_FINISH
bool DeferredRenderer::finishByHand(const WgpuContext& ctx, const GpuTexture& light, bool traced, float larger) {
    PostUboData pu;
    if (!ctx.software || larger <= 1.0f || !CpuTrace::able() || mPostLarger.size() != sizeof(pu)) return false;
    std::memcpy(&pu, mPostLarger.data(), sizeof(pu));
    if (pu.toneMode >= 0.5f) return false;
    if (mDeveloping.valid()) mDeveloping.wait(); // it reads what is written here
    static const bool timed = std::getenv("SEXCRANDR_PROFILE") != nullptr;
    auto began = std::chrono::steady_clock::now();
    const auto lap = [&](const char* pass) {
        const auto now = std::chrono::steady_clock::now();
        if (timed) std::cout << "pass " << pass << ' ' << std::chrono::duration<double, std::milli>(now - began).count() << std::endl;
        began = now;
    };
    const uint32_t w = grown(mWidth, larger), h = grown(mHeight, larger);
    CpuFinish::View view{};
    std::memcpy(view.fromNow, mTracedView.fromNow.m, sizeof(view.fromNow));
    std::memcpy(view.now, mTracedView.now.m, sizeof(view.now));
    std::memcpy(view.onBoard, mTracedView.onBoard.m, sizeof(view.onBoard));
    view.samples = float(mTracedView.samples);
    view.sure = mTracedView.sure;
    std::memcpy(view.taken, mTracedView.taken, sizeof(view.taken));
    view.displays = mTracedView.begun.size();
    view.begun = view.displays ? reinterpret_cast<const float(*)[6]>(mTracedView.begun.data()) : nullptr;
    if (!ctx.look({&light, &mGBufDepth}, [&](const uint8_t* const* at, const size_t* pitch) {
            lap("read");
            mFinish.join({at[0], pitch[0], light.format == WGPUTextureFormat_RGBA16Float, at[1], pitch[1], mWidth, mHeight}, view,
                         traced ? CpuFinish::Way{1.5f, 0.15f, mTracedView.most} : CpuFinish::Way{1.25f, 0.0f, 28.0f}, w, h); // past.wgsl's
        })) return false;
    if (!traced) {
        std::vector<uint16_t> before;
        mFinish.small(before);
        mPastLarger.know(ctx, before, mWidth, mHeight, mTracedView.now);
    }
    lap("join");
    if (mUnseen) return true;
    const CpuFinish::Tone tone{pu.exposure, pu.bloomAmount, pu.vignette, {pu.coc[0], pu.coc[1]}, {pu.shift[0], pu.shift[1]}};
    struct Glow { std::vector<uint8_t> light; size_t pitch = 0; uint32_t w = 1, h = 1; } glow;
    if (mGlares && mGlare.first()) {
        const GpuTexture& first = *mGlare.first();
        std::vector<uint16_t> bright;
        mFinish.bright(mGlareExposure, mGlare.block() * larger, first.width, first.height, bright);
        WGPUTexelCopyTextureInfo to{};
        to.texture = first.texture;
        to.aspect = WGPUTextureAspect_All;
        WGPUTexelCopyBufferLayout layout{};
        layout.bytesPerRow = first.width * 8;
        layout.rowsPerImage = first.height;
        const WGPUExtent3D size{first.width, first.height, 1};
        wgpuQueueWriteTexture(ctx.queue, &to, bright.data(), bright.size() * 2, &layout, &size);
        WGPUCommandEncoder enc = wgpuDeviceCreateCommandEncoder(ctx.device, nullptr);
        mGlare.spread(ctx, enc, mShaderDir, nullptr, mGlareExposure, larger);
        WGPUCommandBuffer cb = wgpuCommandEncoderFinish(enc, nullptr);
        wgpuQueueSubmit(ctx.queue, 1, &cb);
        wgpuCommandBufferRelease(cb);
        wgpuCommandEncoderRelease(enc);
        const GpuTexture& made = *mGlare.glow();
        if (!ctx.look({&made}, [&](const uint8_t* const* at, const size_t* pitch) {
                glow = {{at[0], at[0] + pitch[0] * made.height}, pitch[0], made.width, made.height};
            })) return false;
        lap("spread");
    }
    std::promise<std::vector<uint8_t>> seen;
    mByHand = seen.get_future();
    mDeveloping = std::async(std::launch::async, [this, tone, glow = std::move(glow), seen = std::move(seen), to = std::move(mLent)]() mutable {
        mFinish.develop(tone, glow.light.empty() ? nullptr : glow.light.data(), glow.pitch, glow.w, glow.h, to);
        seen.set_value(std::move(to));
    });
    mLent.clear();
    if (timed) {
        mDeveloping.wait();
        lap("picture");
    }
    if (mHeat.active() || (!mStill && mLit.any())) { // what lies over the picture is still the shaders'
        const auto seenAs = mByHand.get();
        WGPUTexelCopyTextureInfo to{};
        to.texture = mLarger.texture;
        to.aspect = WGPUTextureAspect_All;
        WGPUTexelCopyBufferLayout layout{};
        layout.bytesPerRow = w * 4;
        layout.rowsPerImage = h;
        const WGPUExtent3D size{w, h, 1};
        wgpuQueueWriteTexture(ctx.queue, &to, seenAs.data(), seenAs.size(), &layout, &size);
        WGPUCommandEncoder enc = wgpuDeviceCreateCommandEncoder(ctx.device, nullptr);
        overlays(ctx, enc, mLarger.view, WGPUTextureFormat_RGBA8Unorm, nullptr);
        WGPUCommandBuffer cb = wgpuCommandEncoderFinish(enc, nullptr);
        wgpuQueueSubmit(ctx.queue, 1, &cb);
        wgpuCommandBufferRelease(cb);
        wgpuCommandEncoderRelease(enc);
    }
    return true;
}
#endif

void DeferredRenderer::showLarger(const WgpuContext& ctx, Past& past, const GpuTexture& light, const char* way, float larger) {
    mByHand = {};
    mShownLarger = larger;
    {
        // What is joined lags behind by as many pictures as it goes on from: while a lamp changes, by no more than a 25th of its light.
        constexpr float kLate = 0.04f;
        auto lit = mHeat.lit();
        float change = 0.0f;
        for (const auto& [ref, level] : lit) {
            const auto was = past.lit.find(ref);
            const float before = was == past.lit.end() ? level : was->second;
            change = std::max(change, std::fabs(level - before) / std::max({level, before, 0.05f}));
        }
        mTracedView.most = std::min(Past::kHeld, kLate / std::max(change, 1e-6f));
        past.lit = std::move(lit);
    }
    if (larger > 1.0f && !mLarger.view) mLarger = ctx.createRenderTarget(grown(mWidth, larger), grown(mHeight, larger), WGPUTextureFormat_RGBA8Unorm,
                                                                         WGPUTextureUsage_CopySrc | WGPUTextureUsage_CopyDst, "larger");
#ifdef SEXCRANDR_CPU_FINISH
    if (finishByHand(ctx, light, &past == &mPastTraced, larger)) return;
#endif
    WGPUCommandEncoder enc = wgpuDeviceCreateCommandEncoder(ctx.device, nullptr);
    timed(ctx, enc, nullptr);
    past.join(ctx, enc, mShaderDir, mLinearSampler, light.view, mGBufDepth.view, mTracedView, grown(mWidth, larger), grown(mHeight, larger), way);
    timed(ctx, enc, "join");
    WGPUCommandBuffer cb = wgpuCommandEncoderFinish(enc, nullptr);
    wgpuQueueSubmit(ctx.queue, 1, &cb);
    wgpuCommandBufferRelease(cb);
    wgpuCommandEncoderRelease(enc);
    if (larger > 1.0f) {
        if (!mLens.view) mLens = ctx.createRenderTarget(mWidth, mHeight, WGPUTextureFormat_RGBA16Float, 0, "lens");
        wgpuQueueWriteBuffer(ctx.queue, mPostUbo, 0, mPostLarger.data(), mPostLarger.size());
    }
    mCleanShown = true;
    mLargerShown = &past;
    presentAccumulated(ctx, larger > 1.0f ? mLarger.view : mHeadlessOut.view);
}

void DeferredRenderer::makeClean(const WgpuContext& ctx) {
    if (mClean.width == mWidth && mClean.height == mHeight && mClean.view) return;
    mClean.release();
    mClean = ctx.createRenderTarget(mWidth, mHeight, WGPUTextureFormat_RGBA16Float, WGPUTextureUsage_CopyDst | WGPUTextureUsage_CopySrc, "clean");
}

WGPUTextureView DeferredRenderer::keptView(const WgpuContext& ctx) {
    if (!mKept.view) mKept = ctx.createRenderTarget(mWidth, mHeight, mDisplayFormat, 0, "kept");
    return mKept.view;
}

bool DeferredRenderer::renderTraced(const WgpuContext& ctx, const CameraState& cam, RenderSettings rs, uint32_t samples,
                                    bool alone) {
    rs.pathtrace = rs.useOidn = rs.onward = true;
    rs.realtime = rs.rtIndirect = false;
    ensureBvhForFlip(ctx, rs.flipBack);
    if (!traces() || !mPtBG0 || !mPtBG1) return false;
    if (alone) { mPastTraced.forget(); forgetFinish(); }
    makeClean(ctx);
    resetAccumulation();
    for (uint32_t i = 1; i <= samples; ++i) renderSample(ctx, cam, rs, mHeadlessOut.view, i == samples);
    const auto began = std::chrono::steady_clock::now();
    const int last = 1 - mAccumIndex;
    if (!ctx.denoiseInto({mAccum[last].texture, mAovAlbedoAccum.texture, mAovNormalAccum.texture}, mClean.texture,
                         mWidth, mHeight)) return false;
    static const bool timed = std::getenv("SEXCRANDR_PROFILE") != nullptr;
    if (timed) std::cout << "pass clean " << std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - began).count() << std::endl;
    mTracedView.sure = rs.sure;
    showLarger(ctx, mPastTraced, mClean, "fs_traced", rs.larger);
    return true;
}

void DeferredRenderer::keepKey(const WgpuContext& ctx) {
    mBetween.keep(ctx, mPastTraced.picture(), mGBufDepth, mTracedView);
}

bool DeferredRenderer::renderBetween(const WgpuContext& ctx, const CameraState& cam, RenderSettings rs, float along) {
    constexpr int kTimes = 4; // for outlines without steps
    if (!mBetween.ready()) return false;
    rs.pathtrace = rs.useOidn = rs.onward = rs.surfaces = true;
    rs.realtime = rs.rtIndirect = false;
    resetAccumulation();
    makeClean(ctx); // what the last traced one left there has been joined with the others
    static const bool timed_ = std::getenv("SEXCRANDR_PROFILE") != nullptr;
    auto began = std::chrono::steady_clock::now();
    for (int i = 0; i < kTimes; ++i) {
        renderSample(ctx, cam, rs, mHeadlessOut.view, i == kTimes - 1);
        if (timed_) began = std::chrono::steady_clock::now();
        mBetween.add(ctx, mShaderDir, mClampSampler, mGBufDepth, mGBufRT[0], mTracedView, along, i == 0, 1.0f / float(kTimes), mClean);
        if (timed_) {
            wgpuDevicePoll(ctx.device, true, nullptr);
            std::cout << "pass between " << std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - began).count() << std::endl;
        }
    }
    mTracedView.sure = true;
    showLarger(ctx, mPastShown, mClean, "fs_traced", 1.0f);
    return true;
}

bool DeferredRenderer::renderStill(const WgpuContext& ctx, const CameraState& cam, const RenderSettings& rs, uint32_t w,
                                   uint32_t h, int samples, std::vector<uint8_t>& rgba) {
    struct Still { bool& on; ~Still() { on = false; } } still{mStill = true};
    resize(ctx, w, h);
    resetAccumulation();
    const int n = std::max(1, samples);
    const bool doOidn = rs.useOidn && (rs.pathtrace || rs.rtIndirect);
    RenderSettings capture = rs;
    if (n > 1) capture.realtime = false;
    capture.waits = true;
    if (rs.pathtrace || rs.rtIndirect) {
        ensureBvhForFlip(ctx, rs.flipBack);
        if (!traces() || !mPtBG0 || !mPtBG1) {
            std::cerr << "[sexcrandr_wgpu] Ray tracing resources unavailable\n";
            return false;
        }
    }
    wgpuDevicePoll(ctx.device, true, nullptr);
    const auto begin = std::chrono::steady_clock::now();
    // Only a progress-aware headless caller opts into intermediate GPU fences.
    // Report completed samples, never the number merely submitted to the queue.
    const bool progress = std::getenv("SEXCRANDR_PROGRESS") != nullptr;
    const int batch = std::max(1, (n + 7) / 8);
    for (int i = 0; i < n; ++i) {
        renderSample(ctx, cam, capture, mHeadlessOut.view, !doOidn && (i == n - 1));
        if (progress && ((i + 1) % batch == 0 || i + 1 == n)) {
            wgpuDevicePoll(ctx.device, true, nullptr);
            std::cerr << "SEXCRANDR_STAGE:" << i + 1 << "/" << n << ":samples\n";
        }
    }
    wgpuDevicePoll(ctx.device, true, nullptr);

    const auto elapsed = std::chrono::steady_clock::now() - begin;
    std::cout << "[sexcrandr_wgpu] Render + GPU wait: "
              << std::chrono::duration<double, std::milli>(elapsed).count() << " ms\n";

    if (doOidn) {
        if (progress) std::cerr << "SEXCRANDR_STAGE:0/1:denoise\n";
        if (std::getenv("SEXCRANDR_SIEVE")) { // to compare the two
            presentSieved(ctx, mHeadlessOut.view);
        } else {
            if (!denoiseAccumulated(ctx)) return false;
            presentAccumulated(ctx, mHeadlessOut.view);
        }
        wgpuDevicePoll(ctx.device, true, nullptr);
    }

    if (progress) std::cerr << "SEXCRANDR_STAGE:0/1:encode\n";
    rgba = ctx.readTextureRGBA8(mHeadlessOut.texture, w, h);
    return !rgba.empty();
}

bool DeferredRenderer::renderStillToPng(const WgpuContext& ctx, const CameraState& cam, const RenderSettings& rs,
                                        uint32_t w, uint32_t h, int samples, const std::filesystem::path& outPng,
                                        std::vector<uint8_t>* memory) {
    std::vector<uint8_t> rgba;
    if (!renderStill(ctx, cam, rs, w, h, samples, rgba)) return false;
    if (outPng.has_parent_path()) std::filesystem::create_directories(outPng.parent_path());
#ifdef SEXCRANDR_HAS_PNG
    // libpng's fast lossless mode avoids making PNG compression the
    // dominant cost of single-frame captures.
    png_image image{};
    image.version = PNG_IMAGE_VERSION;
    image.width = w;
    image.height = h;
    image.format = PNG_FORMAT_RGBA;
    image.flags = PNG_IMAGE_FLAG_FAST;
    int ok;
    if (memory) {
        png_alloc_size_t size = PNG_IMAGE_PNG_SIZE_MAX(image);
        memory->resize(size);
        ok = png_image_write_to_memory(&image, memory->data(), &size, 0, rgba.data(), 0, nullptr);
        memory->resize(size);
    } else {
        ok = png_image_write_to_file(&image, outPng.string().c_str(), 0, rgba.data(), 0, nullptr);
    }
    png_image_free(&image);
#else
    if (memory) {
        memory->clear();
        return stbi_write_png_to_func([](void* ctx, void* bytes, int len) {
            auto& out = *static_cast<std::vector<uint8_t>*>(ctx);
            auto* first = static_cast<uint8_t*>(bytes);
            out.insert(out.end(), first, first + len);
        }, memory, w, h, 4, rgba.data(), w * 4) != 0;
    }
    int ok = stbi_write_png(outPng.string().c_str(), static_cast<int>(w), static_cast<int>(h), 4,
                            rgba.data(), static_cast<int>(w * 4));
#endif
    return ok != 0;
}

void DeferredRenderer::shutdown() {
    // Nothing may still be at work with what is let go here.
    mDenoiseStop = true;
    for (auto& image : mImages) if (image.valid()) image.wait();
    const auto done = [](auto&... work) { ((work.valid() ? work.wait() : void()), ...); };
    done(mGeometry, mPending, mTracing, mDenoise, mByHand, mDeveloping);
#ifdef SEXCRANDR_CPU_TRACE
    mCpuTrace.release(); // it has a buffer of the card's, which may go before this does
#endif
    for (auto& mg : mMaterialsGpu) {
        if (mg.bindGroup) wgpuBindGroupRelease(mg.bindGroup);
        if (mg.uniformBuf) wgpuBufferRelease(mg.uniformBuf);
    }
    mMaterialsGpu.clear();
    for (auto& t : mEmbeddedTextures) t.release();
    mEmbeddedTextures.clear();

    mWhiteTex.release(); mBlackTex.release(); mFlatNormalTex.release();
    mTopBC.release(); mTopSurf.release(); mTopNorm.release(); mTopLay.release();
    mBotBC.release(); mBotSurf.release(); mBotNorm.release(); mBotLay.release();
    mMatLogoTex.release(); mFloorShadowTex.release(); mHdriTex.release(); mRtIndirect.release();
    mGlare.release();
    mShadowDepth.release();
    mPastLarger.release();
    mPastTraced.release();
    mBetween.release();
    mWaves.release();
    mPastShown.release();
    mClean.release();
    mAbove.release();
    if (mAboveUbo) { wgpuBufferRelease(mAboveUbo); mAboveUbo = nullptr; }
    if (mAboveBG) { wgpuBindGroupRelease(mAboveBG); mAboveBG = nullptr; }
    for (int i = 0; i < 5; ++i) mGBufRT[i].release();
    mGBufDepth.release(); mHdrCurrent.release();
    mAovAlbedoCur.release(); mAovNormalCur.release();
    mAccum[0].release(); mAccum[1].release();
    mAovAlbedoAccum.release(); mAovNormalAccum.release();
    mLarger.release();
    mLens.release();
    mNear.release();
    mWidest.release();
    mHeadlessOut.release();
    mKept.release();
    mHeat.release();
    mLit.release();
    mSieve.release();
    mPast.release();

    auto relBuf = [](WGPUBuffer& b) { if (b) { wgpuBufferRelease(b); b = nullptr; } };
    relBuf(mVertexBuf); relBuf(mIndexBuf); relBuf(mWhoseBuf); relBuf(mPartsBuf); relBuf(mSlateVertexBuf); relBuf(mSlateIndexBuf);
    relBuf(mBvhNodeBuf); relBuf(mBvhTriBuf); relBuf(mBvhTriTail); relBuf(mBvhMatBuf); relBuf(mEnvTable);
    relBuf(mShadowUbo); relBuf(mFrameUbo); relBuf(mLightUbo); relBuf(mPtUbo); relBuf(mPostUbo); relBuf(mSlateMatUbo);

    auto relBG = [](WGPUBindGroup& g) { if (g) { wgpuBindGroupRelease(g); g = nullptr; } };
    relBG(mShadowBG); relBG(mFrameBG); relBG(mLightBG); relBG(mSlateMatBG);
    relBG(mPtBG0); relBG(mPtBG1);
#ifdef SEXCRANDR_RAYS
    if (mRays) { bpRaysRelease(mRays); mRays = nullptr; }
#endif
    relBG(mAccumBG[0]); relBG(mAccumBG[1]);
    relBG(mGuidesBG);
    relBG(mTonemapBG[0]); relBG(mTonemapBG[1]);

    auto relBGL = [](WGPUBindGroupLayout& l) { if (l) { wgpuBindGroupLayoutRelease(l); l = nullptr; } };
    if (mLensPipe) { wgpuRenderPipelineRelease(mLensPipe); mLensPipe = nullptr; }
    if (mWidestPipe) { wgpuRenderPipelineRelease(mWidestPipe); mWidestPipe = nullptr; }
    if (mNearPipe) { wgpuRenderPipelineRelease(mNearPipe); mNearPipe = nullptr; }
    relBGL(mShadowBGL); relBGL(mFrameBGL); relBGL(mMatBGL); relBGL(mLightBGL); relBGL(mPostBGL);
    relBGL(mPtBGL0); relBGL(mPtBGL1);

    auto relPipe = [](WGPURenderPipeline& p) { if (p) { wgpuRenderPipelineRelease(p); p = nullptr; } };
    relBG(mCutBG); relPipe(mCutPipe);
    relPipe(mShadowPipe); for (auto& p : mGBufPipe) relPipe(p); for (auto& p : mColourPipe) relPipe(p); relPipe(mLightPipe);
    relPipe(mKeptPipe);
    relPipe(mAccumPipe); relPipe(mGuidesPipe); relPipe(mTonemapDisplayPipe); relPipe(mTonemapRgba8Pipe);
    if (mPtPipe) { wgpuComputePipelineRelease(mPtPipe); mPtPipe = nullptr; }
    if (mClearPipe) { wgpuComputePipelineRelease(mClearPipe); mClearPipe = nullptr; }

    if (mLinearSampler) { wgpuSamplerRelease(mLinearSampler); mLinearSampler = nullptr; }
    if (mClampSampler)  { wgpuSamplerRelease(mClampSampler);  mClampSampler = nullptr; }
}

} // namespace sexcrandr::wgpu_app
