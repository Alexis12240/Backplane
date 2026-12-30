#include "Sieve.h"

namespace sexcrandr::wgpu_app {

WGPUTextureView Sieve::over(const WgpuContext& ctx, WGPUCommandEncoder enc, const std::filesystem::path& shaders,
                            WGPUTextureView traced, WGPUTextureView albedo, WGPUTextureView normal,
                            WGPUTextureView depth, uint32_t width, uint32_t height) {
    if (!mPipe) {
        WGPUBindGroupLayoutEntry e[6]{};
        for (uint32_t i = 0; i < 6; ++i) {
            e[i].binding = i;
            e[i].visibility = WGPUShaderStage_Fragment;
            if (i == 0) {
                e[i].buffer.type = WGPUBufferBindingType_Uniform;
                continue;
            }
            e[i].texture.sampleType = i == 4 ? WGPUTextureSampleType_Depth : WGPUTextureSampleType_UnfilterableFloat;
            e[i].texture.viewDimension = WGPUTextureViewDimension_2D;
        }
        WGPUBindGroupLayoutDescriptor bgl{};
        bgl.entryCount = 6;
        bgl.entries = e;
        mBGL = wgpuDeviceCreateBindGroupLayout(ctx.device, &bgl);
        WGPUPipelineLayoutDescriptor pld{};
        pld.bindGroupLayoutCount = 1;
        pld.bindGroupLayouts = &mBGL;
        WGPUPipelineLayout layout = wgpuDeviceCreatePipelineLayout(ctx.device, &pld);
        WGPUShaderModule module = ctx.loadShaderFile(shaders / "sieve.wgsl");
        WGPUColorTargetState t{};
        t.format = WGPUTextureFormat_RGBA32Float;
        t.writeMask = WGPUColorWriteMask_All;
        WGPUFragmentState frag{};
        frag.module = module;
        frag.entryPoint = wgpuStr("fs_main");
        frag.targetCount = 1;
        frag.targets = &t;
        WGPURenderPipelineDescriptor rpd{};
        rpd.label = wgpuStr("sieve");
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
        for (int i = 0; i < kSteps; ++i) {
            const int32_t step[4] = {i ? 1 << (i - 1) : 1, i == 0, i == kSteps - 1, 0};
            mStep[i] = ctx.createBuffer(step, sizeof(step), WGPUBufferUsage_Uniform | WGPUBufferUsage_CopyDst, "sieve_step");
        }
    }
    if (width != mWidth || height != mHeight || !mLight[0].view) {
        for (auto& light : mLight) {
            light.release();
            light = ctx.createRenderTarget(width, height, WGPUTextureFormat_RGBA32Float, 0, "sieve");
        }
        mWidth = width;
        mHeight = height;
    }
    for (int i = 0; i < kSteps; ++i) {
        WGPUBindGroupEntry e[6]{};
        const WGPUTextureView views[6] = {nullptr, i ? mLight[(i - 1) & 1].view : traced, albedo, normal, depth, traced};
        for (uint32_t k = 0; k < 6; ++k) {
            e[k].binding = k;
            e[k].textureView = views[k];
        }
        e[0].buffer = mStep[i];
        e[0].size = 16;
        WGPUBindGroupDescriptor bgd{};
        bgd.layout = mBGL;
        bgd.entryCount = 6;
        bgd.entries = e;
        WGPUBindGroup group = wgpuDeviceCreateBindGroup(ctx.device, &bgd);
        WGPURenderPassColorAttachment ca{};
        ca.view = mLight[i & 1].view;
        ca.depthSlice = WGPU_DEPTH_SLICE_UNDEFINED;
        ca.loadOp = WGPULoadOp_Clear;
        ca.storeOp = WGPUStoreOp_Store;
        WGPURenderPassDescriptor rpd{};
        rpd.colorAttachmentCount = 1;
        rpd.colorAttachments = &ca;
        WGPURenderPassEncoder pass = wgpuCommandEncoderBeginRenderPass(enc, &rpd);
        wgpuRenderPassEncoderSetPipeline(pass, mPipe);
        wgpuRenderPassEncoderSetBindGroup(pass, 0, group, 0, nullptr);
        wgpuRenderPassEncoderDraw(pass, 3, 1, 0, 0);
        wgpuRenderPassEncoderEnd(pass);
        wgpuRenderPassEncoderRelease(pass);
        wgpuBindGroupRelease(group);
    }
    return mLight[(kSteps - 1) & 1].view;
}

void Sieve::release() {
    for (auto& light : mLight) light.release();
    for (auto& step : mStep) if (step) { wgpuBufferRelease(step); step = nullptr; }
    if (mPipe) { wgpuRenderPipelineRelease(mPipe); mPipe = nullptr; }
    if (mBGL) { wgpuBindGroupLayoutRelease(mBGL); mBGL = nullptr; }
}

} // namespace sexcrandr::wgpu_app
