#include "Past.h"

#include <algorithm>
#include <cstring>

namespace sexcrandr::wgpu_app {

namespace {
constexpr size_t kDisplays = 4; // past.wgsl
struct alignas(16) Ubo {
    float fromNow[16], now[16], past[16];
    float width, height, samples, known;
    float onBoard[16];
    float taken[4];
    float begun[kDisplays][8]; // the first number after the six: whether there is one
};
} // namespace

void Past::size(const WgpuContext& ctx, uint32_t width, uint32_t height) {
    if (width != mWidth || height != mHeight || !mLight[0].view) {
        for (int i = 0; i < 2; ++i) {
            mLight[i].release();
            mFar[i].release();
            mLight[i] = ctx.createRenderTarget(width, height, WGPUTextureFormat_RGBA16Float, WGPUTextureUsage_CopyDst | WGPUTextureUsage_CopySrc, "past_light");
            mFar[i] = ctx.createRenderTarget(width, height, WGPUTextureFormat_RG16Float, 0, "past_far");
        }
        mWidth = width;
        mHeight = height;
        mKnown = false;
    }
}

void Past::know(const WgpuContext& ctx, const std::vector<uint16_t>& light, uint32_t width, uint32_t height, const Mat4& view) {
    size(ctx, width, height);
    mAt = 1 - mAt;
    WGPUTexelCopyTextureInfo to{};
    to.texture = mLight[mAt].texture;
    to.aspect = WGPUTextureAspect_All;
    WGPUTexelCopyBufferLayout layout{};
    layout.bytesPerRow = width * 8;
    layout.rowsPerImage = height;
    const WGPUExtent3D ext{width, height, 1};
    wgpuQueueWriteTexture(ctx.queue, &to, light.data(), light.size() * 2, &layout, &ext);
    mView = view;
    mKnown = true;
}

WGPUTextureView Past::join(const WgpuContext& ctx, WGPUCommandEncoder enc, const std::filesystem::path& shaders, WGPUSampler smooth,
                           WGPUTextureView now, WGPUTextureView depth, const View& view, uint32_t width, uint32_t height,
                           const char* way) {
    if (!mPipe) {
        WGPUBindGroupLayoutEntry e[6]{};
        for (uint32_t i = 0; i < 6; ++i) {
            e[i].binding = i;
            e[i].visibility = WGPUShaderStage_Fragment;
            if (i == 0) e[i].buffer.type = WGPUBufferBindingType_Uniform;
            else if (i == 1) e[i].sampler.type = WGPUSamplerBindingType_Filtering;
            else {
                e[i].texture.sampleType = i == 3 ? WGPUTextureSampleType_Depth
                                        : i == 4 ? WGPUTextureSampleType_Float : WGPUTextureSampleType_UnfilterableFloat;
                e[i].texture.viewDimension = WGPUTextureViewDimension_2D;
            }
        }
        WGPUBindGroupLayoutDescriptor bgl{};
        bgl.entryCount = 6;
        bgl.entries = e;
        mBGL = wgpuDeviceCreateBindGroupLayout(ctx.device, &bgl);
        WGPUPipelineLayoutDescriptor pld{};
        pld.bindGroupLayoutCount = 1;
        pld.bindGroupLayouts = &mBGL;
        WGPUPipelineLayout layout = wgpuDeviceCreatePipelineLayout(ctx.device, &pld);
        WGPUShaderModule module = ctx.loadShaderFile(shaders / "past.wgsl");
        WGPUColorTargetState t[2]{};
        t[0].format = WGPUTextureFormat_RGBA16Float;
        t[1].format = WGPUTextureFormat_RG16Float;
        t[0].writeMask = t[1].writeMask = WGPUColorWriteMask_All;
        WGPUFragmentState frag{};
        frag.module = module;
        frag.entryPoint = wgpuStr(way);
        frag.targetCount = 2;
        frag.targets = t;
        WGPURenderPipelineDescriptor rpd{};
        rpd.label = wgpuStr("past");
        rpd.layout = layout;
        rpd.vertex.module = module;
        rpd.vertex.entryPoint = wgpuStr("vs_main");
        rpd.primitive.topology = WGPUPrimitiveTopology_TriangleList;
        rpd.multisample.count = 1;
        rpd.multisample.mask = 0xFFFFFFFFu;
        rpd.fragment = &frag;
        mPipe = wgpuDeviceCreateRenderPipeline(ctx.device, &rpd);
        wgpuPipelineLayoutRelease(layout);
        wgpuShaderModuleRelease(module);
        mUbo = ctx.createBuffer(nullptr, sizeof(Ubo), WGPUBufferUsage_Uniform | WGPUBufferUsage_CopyDst, "past");
    }
    size(ctx, width, height);
    Ubo u{};
    std::memcpy(u.fromNow, view.fromNow.m, sizeof(u.fromNow));
    std::memcpy(u.now, view.now.m, sizeof(u.now));
    std::memcpy(u.past, mView.m, sizeof(u.past));
    u.width = float(width);
    u.height = float(height);
    u.samples = float(view.samples);
    u.taken[0] = view.taken[0];
    u.taken[1] = view.taken[1];
    u.taken[2] = view.most;
    u.taken[3] = view.sure ? 1.0f : 0.0f;
    u.known = mKnown && view.begun.size() <= kDisplays ? 1.0f : 0.0f;
    std::memcpy(u.onBoard, view.onBoard.m, sizeof(u.onBoard));
    for (size_t i = 0; i < std::min(view.begun.size(), kDisplays); ++i) {
        std::memcpy(u.begun[i], view.begun[i].data(), sizeof(view.begun[i]));
        u.begun[i][6] = 1.0f;
    }
    wgpuQueueWriteBuffer(ctx.queue, mUbo, 0, &u, sizeof(u));

    const int to = 1 - mAt;
    WGPUBindGroupEntry e[6]{};
    for (uint32_t i = 0; i < 6; ++i) e[i].binding = i;
    e[0].buffer = mUbo;
    e[0].size = sizeof(Ubo);
    e[1].sampler = smooth;
    e[2].textureView = now;
    e[3].textureView = depth;
    e[4].textureView = mLight[mAt].view;
    e[5].textureView = mFar[mAt].view;
    WGPUBindGroupDescriptor bgd{};
    bgd.layout = mBGL;
    bgd.entryCount = 6;
    bgd.entries = e;
    WGPUBindGroup group = wgpuDeviceCreateBindGroup(ctx.device, &bgd);
    WGPURenderPassColorAttachment ca[2]{};
    ca[0].view = mLight[to].view;
    ca[1].view = mFar[to].view;
    for (auto& c : ca) {
        c.depthSlice = WGPU_DEPTH_SLICE_UNDEFINED;
        c.loadOp = WGPULoadOp_Clear;
        c.storeOp = WGPUStoreOp_Store;
    }
    WGPURenderPassDescriptor rpd{};
    rpd.colorAttachmentCount = 2;
    rpd.colorAttachments = ca;
    WGPURenderPassEncoder pass = wgpuCommandEncoderBeginRenderPass(enc, &rpd);
    wgpuRenderPassEncoderSetPipeline(pass, mPipe);
    wgpuRenderPassEncoderSetBindGroup(pass, 0, group, 0, nullptr);
    wgpuRenderPassEncoderDraw(pass, 3, 1, 0, 0);
    wgpuRenderPassEncoderEnd(pass);
    wgpuRenderPassEncoderRelease(pass);
    wgpuBindGroupRelease(group);
    mAt = to;
    mView = view.now;
    mKnown = true;
    return mLight[mAt].view;
}

void Past::release() {
    for (int i = 0; i < 2; ++i) { mLight[i].release(); mFar[i].release(); }
    if (mUbo) { wgpuBufferRelease(mUbo); mUbo = nullptr; }
    if (mPipe) { wgpuRenderPipelineRelease(mPipe); mPipe = nullptr; }
    if (mBGL) { wgpuBindGroupLayoutRelease(mBGL); mBGL = nullptr; }
    mKnown = false;
}

} // namespace sexcrandr::wgpu_app
