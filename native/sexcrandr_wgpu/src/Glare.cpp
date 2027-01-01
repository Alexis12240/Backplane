#include "Glare.h"

#include <algorithm>
#include <cmath>

namespace sexcrandr::wgpu_app {

namespace {
struct Ubo { float exposure, share, block, wider; };

// How much of a light the eye spreads to between r and 2r degrees from it: Spencer, Shirley, Zimmerman and Greenberg, Physically-Based Glare
// Effects for Digital Images, SIGGRAPH 1995, eq. 5, by day: 0.478 * 20.91 / t^3 + 0.138 * 72.37 / t^2 for each steradian.
float spreadTo(float r) {
    const float sr = 2.0f * 3.14159265f * 3.14159265f * 3.14159265f / (180.0f * 180.0f);
    return sr * (0.478f * 20.91f * 0.5f / r + 0.138f * 72.37f * 0.6931f);
}
constexpr float kPictureDegrees = 30.0f; // the picture's height, seen from twice as far as it is high
constexpr uint32_t kFirstHeight = 540;
} // namespace

WGPUTextureView Glare::resize(const WgpuContext& ctx, uint32_t width, uint32_t height) {
    for (auto& t : mDown) t.release();
    for (auto& t : mUp) t.release();
    mDown.clear();
    mUp.clear();
    mBlock = std::max(1u, (height + kFirstHeight / 2) / kFirstHeight);
    mHeight = height;
    uint32_t w = (width + mBlock - 1) / mBlock, h = (height + mBlock - 1) / mBlock;
    do {
        mDown.push_back(ctx.createRenderTarget(w, h, WGPUTextureFormat_RGBA16Float, WGPUTextureUsage_CopyDst, "glare_down"));
        mUp.push_back(ctx.createRenderTarget(w, h, WGPUTextureFormat_RGBA16Float, WGPUTextureUsage_CopySrc, "glare_up"));
        w = (w + 1) / 2;
        h = (h + 1) / 2;
    } while (std::min(w, h) >= 6);
    return mUp[0].view;
}

void Glare::spread(const WgpuContext& ctx, WGPUCommandEncoder enc, const std::filesystem::path& shaders, WGPUTextureView light, float exposure,
                   float larger) {
    if (mDown.empty()) return;
    if (!mFirst) {
        WGPUBindGroupLayoutEntry e[4]{};
        for (uint32_t i = 0; i < 4; ++i) {
            e[i].binding = i;
            e[i].visibility = WGPUShaderStage_Fragment;
            if (i == 0) e[i].buffer.type = WGPUBufferBindingType_Uniform;
            else if (i == 1) e[i].sampler.type = WGPUSamplerBindingType_Filtering;
            else {
                e[i].texture.sampleType = WGPUTextureSampleType_Float;
                e[i].texture.viewDimension = WGPUTextureViewDimension_2D;
            }
        }
        WGPUBindGroupLayoutDescriptor bgl{};
        bgl.entryCount = 4;
        bgl.entries = e;
        mBGL = wgpuDeviceCreateBindGroupLayout(ctx.device, &bgl);
        WGPUShaderModule module = ctx.loadShaderFile(shaders / "glare.wgsl");
        const auto pipe = [&](const char* entry, WGPUBindGroupLayout of) {
            WGPUPipelineLayoutDescriptor pld{};
            pld.bindGroupLayoutCount = 1;
            pld.bindGroupLayouts = &of;
            WGPUPipelineLayout layout = wgpuDeviceCreatePipelineLayout(ctx.device, &pld);
            WGPUColorTargetState t{};
            t.format = WGPUTextureFormat_RGBA16Float;
            t.writeMask = WGPUColorWriteMask_All;
            WGPUFragmentState frag{};
            frag.module = module;
            frag.entryPoint = wgpuStr(entry);
            frag.targetCount = 1;
            frag.targets = &t;
            WGPURenderPipelineDescriptor rpd{};
            rpd.label = wgpuStr("glare");
            rpd.layout = layout;
            rpd.vertex.module = module;
            rpd.vertex.entryPoint = wgpuStr("vs_main");
            rpd.primitive.topology = WGPUPrimitiveTopology_TriangleList;
            rpd.multisample.count = 1;
            rpd.multisample.mask = 0xFFFFFFFFu;
            rpd.fragment = &frag;
            WGPURenderPipeline made = wgpuDeviceCreateRenderPipeline(ctx.device, &rpd);
            wgpuPipelineLayoutRelease(layout);
            return made;
        };
        mHalf = pipe("fs_down", mBGL);
        mAdd = pipe("fs_up", mBGL);
        e[2].texture.sampleType = WGPUTextureSampleType_UnfilterableFloat; // the light itself is in whole floats
        mLightBGL = wgpuDeviceCreateBindGroupLayout(ctx.device, &bgl);
        mFirst = pipe("fs_first", mLightBGL);
        wgpuShaderModuleRelease(module);
        WGPUSamplerDescriptor sd{};
        sd.addressModeU = sd.addressModeV = sd.addressModeW = WGPUAddressMode_ClampToEdge;
        sd.magFilter = sd.minFilter = WGPUFilterMode_Linear;
        sd.maxAnisotropy = 1;
        mSmooth = wgpuDeviceCreateSampler(ctx.device, &sd);
        mNone = ctx.createRenderTarget(1, 1, WGPUTextureFormat_RGBA16Float, 0, "glare_none");
    }
    while (mUbo.size() < mDown.size())
        mUbo.push_back(ctx.createBuffer(nullptr, sizeof(Ubo), WGPUBufferUsage_Uniform | WGPUBufferUsage_CopyDst, "glare"));
    const auto draw = [&](WGPURenderPipeline pipe, WGPUBindGroupLayout layout, size_t level, WGPUTextureView from, WGPUTextureView wider, WGPUTextureView to) {
        WGPUBindGroupEntry e[4]{};
        for (uint32_t i = 0; i < 4; ++i) e[i].binding = i;
        e[0].buffer = mUbo[level];
        e[0].size = sizeof(Ubo);
        e[1].sampler = mSmooth;
        e[2].textureView = from;
        e[3].textureView = wider;
        WGPUBindGroupDescriptor bgd{};
        bgd.layout = layout;
        bgd.entryCount = 4;
        bgd.entries = e;
        WGPUBindGroup group = wgpuDeviceCreateBindGroup(ctx.device, &bgd);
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
    const size_t levels = mDown.size();
    for (size_t i = 0; i < levels; ++i) {
        const float degrees = kPictureDegrees / (float(mHeight) / float(mBlock)) * float(1u << i);
        const Ubo u{std::exp2(exposure), std::min(0.2f, spreadTo(degrees)), float(mBlock) * larger, i + 1 < levels ? 1.0f : 0.0f};
        wgpuQueueWriteBuffer(ctx.queue, mUbo[i], 0, &u, sizeof(u));
    }
    if (light) draw(mFirst, mLightBGL, 0, light, mNone.view, mDown[0].view);
    for (size_t i = 1; i < levels; ++i) draw(mHalf, mBGL, i, mDown[i - 1].view, mNone.view, mDown[i].view);
    for (size_t i = levels; i-- > 0;) draw(mAdd, mBGL, i, mDown[i].view, i + 1 < levels ? mUp[i + 1].view : mNone.view, mUp[i].view);
}

void Glare::release() {
    for (auto& t : mDown) t.release();
    for (auto& t : mUp) t.release();
    mDown.clear();
    mUp.clear();
    mNone.release();
    for (auto b : mUbo) wgpuBufferRelease(b);
    mUbo.clear();
    for (auto* p : {&mFirst, &mHalf, &mAdd}) if (*p) { wgpuRenderPipelineRelease(*p); *p = nullptr; }
    for (auto* l : {&mBGL, &mLightBGL}) if (*l) { wgpuBindGroupLayoutRelease(*l); *l = nullptr; }
    if (mSmooth) { wgpuSamplerRelease(mSmooth); mSmooth = nullptr; }
}

} // namespace sexcrandr::wgpu_app
