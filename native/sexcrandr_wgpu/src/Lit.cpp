#include "Lit.h"

#include <algorithm>
#include <cctype>
#include <cstring>

namespace sexcrandr::wgpu_app {
namespace {

struct alignas(16) LitUbo {
    float clip[16];
    float look[4]; // the outline's width in pixels, how much of its colour the body takes
};

constexpr const char* kShader = R"(
struct Lit { clip : mat4x4<f32>, look : vec4<f32> };
@group(0) @binding(0) var<uniform> lit : Lit;
@group(0) @binding(1) var mask : texture_2d<f32>;

@vertex fn vs_part(@location(0) p : vec3<f32>) -> @builtin(position) vec4<f32> { return lit.clip * vec4<f32>(p, 1.0); }
@fragment fn fs_part() -> @location(0) vec4<f32> { return vec4<f32>(1.0); }

@vertex fn vs_all(@builtin(vertex_index) i : u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(f32((i << 1u) & 2u) * 2.0 - 1.0, 1.0 - f32(i & 2u) * 2.0, 0.0, 1.0);
}
fn at(p : vec2<f32>) -> f32 {
    let last = vec2<i32>(textureDimensions(mask)) - 1;
    return textureLoad(mask, clamp(vec2<i32>(p), vec2<i32>(0), last), 0).r;
}
fn near(p : vec2<f32>, r : f32) -> f32 {
    var most = 0.0;
    for (var i = 0u; i < 16u; i++) {
        let a = f32(i) * 0.39269908;
        let d = vec2<f32>(cos(a), sin(a));
        most = max(most, max(at(p + d * r), at(p + d * r * 0.5)));
    }
    return most;
}
@fragment fn fs_all(@builtin(position) q : vec4<f32>) -> @location(0) vec4<f32> {
    let own = at(q.xy);
    let line = max(0.0, near(q.xy, lit.look.x) - own);
    let edge = max(0.0, near(q.xy, lit.look.x * 1.7) - own - line) * 0.45; // seen on a pale ground too
    let much = max(line, own * lit.look.y);
    return vec4<f32>(vec3<f32>(1.0, 0.878, 0.4) * much, max(much, edge));
}
)";

std::string whole(const std::string& ref) {
    size_t n = ref.size();
    while (n && std::isupper(static_cast<unsigned char>(ref[n - 1]))) --n;
    return n && n < ref.size() && std::isdigit(static_cast<unsigned char>(ref[n - 1])) ? ref.substr(0, n) : ref;
}

} // namespace

bool LitPart::choose(const LoadedScene& scene, const std::string& ref) {
    mRef = ref;
    std::vector<PartRun> shown;
    for (const std::string& name : {ref, whole(ref)}) {
        const auto found = std::find(scene.parts.begin(), scene.parts.end(), name);
        if (name.empty() || found == scene.parts.end()) continue;
        const auto part = static_cast<uint32_t>(found - scene.parts.begin());
        for (const auto& run : scene.runs) if (run.part == part) shown.push_back(run);
        break;
    }
    const bool same = shown.size() == mShown.size() &&
        std::equal(shown.begin(), shown.end(), mShown.begin(), [](const PartRun& a, const PartRun& b) {
            return a.firstIndex == b.firstIndex && a.indexCount == b.indexCount;
        });
    mShown = std::move(shown);
    return !same;
}

void LitPart::createPipelines(const WgpuContext& ctx) {
    if (mMaskPipe) return;
    mModule = ctx.createShaderModule(kShader, "lit");
    WGPUBindGroupLayoutEntry e[2]{};
    e[0].binding = 0;
    e[0].visibility = WGPUShaderStage_Vertex | WGPUShaderStage_Fragment;
    e[0].buffer.type = WGPUBufferBindingType_Uniform;
    e[1].binding = 1;
    e[1].visibility = WGPUShaderStage_Fragment;
    e[1].texture.sampleType = WGPUTextureSampleType_Float;
    e[1].texture.viewDimension = WGPUTextureViewDimension_2D;
    WGPUBindGroupLayoutDescriptor bgl{};
    bgl.entryCount = 1;
    bgl.entries = e;
    mMaskBGL = wgpuDeviceCreateBindGroupLayout(ctx.device, &bgl);
    bgl.entryCount = 2;
    mOverBGL = wgpuDeviceCreateBindGroupLayout(ctx.device, &bgl);

    WGPUPipelineLayoutDescriptor pld{};
    pld.bindGroupLayoutCount = 1;
    pld.bindGroupLayouts = &mMaskBGL;
    WGPUPipelineLayout layout = wgpuDeviceCreatePipelineLayout(ctx.device, &pld);
    WGPUVertexAttribute attr{};
    attr.format = WGPUVertexFormat_Float32x3;
    WGPUVertexBufferLayout vbl{};
    vbl.arrayStride = sizeof(GpuVertex);
    vbl.stepMode = WGPUVertexStepMode_Vertex;
    vbl.attributeCount = 1;
    vbl.attributes = &attr;
    WGPUColorTargetState t{};
    t.format = WGPUTextureFormat_R8Unorm;
    t.writeMask = WGPUColorWriteMask_All;
    WGPUFragmentState frag{};
    frag.module = mModule;
    frag.entryPoint = wgpuStr("fs_part");
    frag.targetCount = 1;
    frag.targets = &t;
    WGPURenderPipelineDescriptor rpd{};
    rpd.label = wgpuStr("lit_mask");
    rpd.layout = layout;
    rpd.vertex.module = mModule;
    rpd.vertex.entryPoint = wgpuStr("vs_part");
    rpd.vertex.bufferCount = 1;
    rpd.vertex.buffers = &vbl;
    rpd.primitive.topology = WGPUPrimitiveTopology_TriangleList;
    rpd.multisample.count = 4;
    rpd.multisample.mask = 0xFFFFFFFFu;
    rpd.fragment = &frag;
    mMaskPipe = wgpuDeviceCreateRenderPipeline(ctx.device, &rpd);
    wgpuPipelineLayoutRelease(layout);
    mUbo = ctx.createBuffer(nullptr, sizeof(LitUbo), WGPUBufferUsage_Uniform | WGPUBufferUsage_CopyDst, "lit_ubo");
}

void LitPart::over(const WgpuContext& ctx, WGPUCommandEncoder enc, WGPUTextureView target, WGPUTextureFormat format,
                   WGPUBuffer vertices, WGPUBuffer indices, uint32_t width, uint32_t height, bool tinted) {
    if (mShown.empty() || !vertices || !indices) return;
    createPipelines(ctx);
    if (width != mWidth || height != mHeight || !mMask.view) {
        mMask.release();
        if (mSoftView) wgpuTextureViewRelease(mSoftView);
        if (mSoft) wgpuTextureRelease(mSoft);
        mMask = ctx.createRenderTarget(width, height, WGPUTextureFormat_R8Unorm, 0, "lit_mask");
        WGPUTextureDescriptor td{};
        td.usage = WGPUTextureUsage_RenderAttachment;
        td.dimension = WGPUTextureDimension_2D;
        td.size = {width, height, 1};
        td.format = WGPUTextureFormat_R8Unorm;
        td.mipLevelCount = 1;
        td.sampleCount = 4;
        mSoft = wgpuDeviceCreateTexture(ctx.device, &td);
        mSoftView = wgpuTextureCreateView(mSoft, nullptr);
        mWidth = width;
        mHeight = height;
    }
    auto& pipe = mOverPipes[format];
    if (!pipe) {
        WGPUPipelineLayoutDescriptor pld{};
        pld.bindGroupLayoutCount = 1;
        pld.bindGroupLayouts = &mOverBGL;
        WGPUPipelineLayout layout = wgpuDeviceCreatePipelineLayout(ctx.device, &pld);
        WGPUBlendState blend{};
        blend.color = {WGPUBlendOperation_Add, WGPUBlendFactor_One, WGPUBlendFactor_OneMinusSrcAlpha};
        blend.alpha = blend.color;
        WGPUColorTargetState t{};
        t.format = format;
        t.blend = &blend;
        t.writeMask = WGPUColorWriteMask_All;
        WGPUFragmentState frag{};
        frag.module = mModule;
        frag.entryPoint = wgpuStr("fs_all");
        frag.targetCount = 1;
        frag.targets = &t;
        WGPURenderPipelineDescriptor rpd{};
        rpd.label = wgpuStr("lit_over");
        rpd.layout = layout;
        rpd.vertex.module = mModule;
        rpd.vertex.entryPoint = wgpuStr("vs_all");
        rpd.primitive.topology = WGPUPrimitiveTopology_TriangleList;
        rpd.multisample.count = 1;
        rpd.multisample.mask = 0xFFFFFFFFu;
        rpd.fragment = &frag;
        pipe = wgpuDeviceCreateRenderPipeline(ctx.device, &rpd);
        wgpuPipelineLayoutRelease(layout);
    }

    LitUbo u{};
    std::memcpy(u.clip, mClip.m, sizeof(u.clip));
    u.look[0] = std::max(2.0f, float(height) / 360.0f);
    u.look[1] = tinted ? 0.16f : 0.0f;
    wgpuQueueWriteBuffer(ctx.queue, mUbo, 0, &u, sizeof(u));

    WGPUBindGroupEntry e[2]{};
    e[0].binding = 0;
    e[0].buffer = mUbo;
    e[0].size = sizeof(LitUbo);
    e[1].binding = 1;
    e[1].textureView = mMask.view;
    WGPUBindGroupDescriptor bgd{};
    bgd.layout = mMaskBGL;
    bgd.entryCount = 1;
    bgd.entries = e;
    WGPUBindGroup part = wgpuDeviceCreateBindGroup(ctx.device, &bgd);
    bgd.layout = mOverBGL;
    bgd.entryCount = 2;
    WGPUBindGroup all = wgpuDeviceCreateBindGroup(ctx.device, &bgd);

    WGPURenderPassColorAttachment ca{};
    ca.view = mSoftView;
    ca.resolveTarget = mMask.view;
    ca.depthSlice = WGPU_DEPTH_SLICE_UNDEFINED;
    ca.loadOp = WGPULoadOp_Clear;
    ca.storeOp = WGPUStoreOp_Discard;
    WGPURenderPassDescriptor rpd{};
    rpd.colorAttachmentCount = 1;
    rpd.colorAttachments = &ca;
    WGPURenderPassEncoder pass = wgpuCommandEncoderBeginRenderPass(enc, &rpd);
    wgpuRenderPassEncoderSetPipeline(pass, mMaskPipe);
    wgpuRenderPassEncoderSetBindGroup(pass, 0, part, 0, nullptr);
    wgpuRenderPassEncoderSetVertexBuffer(pass, 0, vertices, 0, WGPU_WHOLE_SIZE);
    wgpuRenderPassEncoderSetIndexBuffer(pass, indices, WGPUIndexFormat_Uint32, 0, WGPU_WHOLE_SIZE);
    for (const auto& run : mShown) wgpuRenderPassEncoderDrawIndexed(pass, run.indexCount, 1, run.firstIndex, 0, 0);
    wgpuRenderPassEncoderEnd(pass);
    wgpuRenderPassEncoderRelease(pass);

    ca = {};
    ca.view = target;
    ca.depthSlice = WGPU_DEPTH_SLICE_UNDEFINED;
    ca.loadOp = WGPULoadOp_Load;
    ca.storeOp = WGPUStoreOp_Store;
    pass = wgpuCommandEncoderBeginRenderPass(enc, &rpd);
    wgpuRenderPassEncoderSetPipeline(pass, pipe);
    wgpuRenderPassEncoderSetBindGroup(pass, 0, all, 0, nullptr);
    wgpuRenderPassEncoderDraw(pass, 3, 1, 0, 0);
    wgpuRenderPassEncoderEnd(pass);
    wgpuRenderPassEncoderRelease(pass);
    wgpuBindGroupRelease(part);
    wgpuBindGroupRelease(all);
}

void LitPart::release() {
    mMask.release();
    if (mSoftView) { wgpuTextureViewRelease(mSoftView); mSoftView = nullptr; }
    if (mSoft) { wgpuTextureRelease(mSoft); mSoft = nullptr; }
    if (mUbo) { wgpuBufferRelease(mUbo); mUbo = nullptr; }
    for (auto& [format, pipe] : mOverPipes) if (pipe) wgpuRenderPipelineRelease(pipe);
    mOverPipes.clear();
    if (mMaskPipe) { wgpuRenderPipelineRelease(mMaskPipe); mMaskPipe = nullptr; }
    for (auto* l : {&mMaskBGL, &mOverBGL}) if (*l) { wgpuBindGroupLayoutRelease(*l); *l = nullptr; }
    if (mModule) { wgpuShaderModuleRelease(mModule); mModule = nullptr; }
}

} // namespace sexcrandr::wgpu_app
