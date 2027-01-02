#include "Packed.h"

namespace sexcrandr::wgpu_app {

const GpuTexture& Packed::pack(const WgpuContext& ctx, const std::filesystem::path& shaders, WGPUTexture from, uint32_t w, uint32_t h) {
    if (!mPipe) {
        WGPUShaderModule module = ctx.loadShaderFile(shaders / "packed.wgsl");
        WGPUColorTargetState t{};
        t.format = WGPUTextureFormat_RGBA8Unorm;
        t.writeMask = WGPUColorWriteMask_All;
        WGPUFragmentState frag{};
        frag.module = module;
        frag.entryPoint = wgpuStr("fs_main");
        frag.targetCount = 1;
        frag.targets = &t;
        WGPURenderPipelineDescriptor rpd{};
        rpd.label = wgpuStr("packed");
        rpd.vertex.module = module;
        rpd.vertex.entryPoint = wgpuStr("vs_main");
        rpd.primitive.topology = WGPUPrimitiveTopology_TriangleList;
        rpd.multisample.count = 1;
        rpd.multisample.mask = 0xFFFFFFFFu;
        rpd.fragment = &frag;
        mPipe = wgpuDeviceCreateRenderPipeline(ctx.device, &rpd);
        wgpuShaderModuleRelease(module);
    }
    if (mTo.width != w / 4 || mTo.height != h * 3 / 2) {
        mTo.release();
        mTo = ctx.createRenderTarget(w / 4, h * 3 / 2, WGPUTextureFormat_RGBA8Unorm, WGPUTextureUsage_CopySrc, "packed");
    }
    WGPUTextureView view = wgpuTextureCreateView(from, nullptr);
    WGPUBindGroupEntry e{};
    e.textureView = view;
    WGPUBindGroupDescriptor bgd{};
    bgd.layout = wgpuRenderPipelineGetBindGroupLayout(mPipe, 0);
    bgd.entryCount = 1;
    bgd.entries = &e;
    WGPUBindGroup group = wgpuDeviceCreateBindGroup(ctx.device, &bgd);
    wgpuBindGroupLayoutRelease(bgd.layout);
    WGPURenderPassColorAttachment ca{};
    ca.view = mTo.view;
    ca.depthSlice = WGPU_DEPTH_SLICE_UNDEFINED;
    ca.loadOp = WGPULoadOp_Clear;
    ca.storeOp = WGPUStoreOp_Store;
    WGPURenderPassDescriptor rpd{};
    rpd.colorAttachmentCount = 1;
    rpd.colorAttachments = &ca;
    WGPUCommandEncoder enc = wgpuDeviceCreateCommandEncoder(ctx.device, nullptr);
    WGPURenderPassEncoder pass = wgpuCommandEncoderBeginRenderPass(enc, &rpd);
    wgpuRenderPassEncoderSetPipeline(pass, mPipe);
    wgpuRenderPassEncoderSetBindGroup(pass, 0, group, 0, nullptr);
    wgpuRenderPassEncoderDraw(pass, 3, 1, 0, 0);
    wgpuRenderPassEncoderEnd(pass);
    wgpuRenderPassEncoderRelease(pass);
    WGPUCommandBuffer cb = wgpuCommandEncoderFinish(enc, nullptr);
    wgpuQueueSubmit(ctx.queue, 1, &cb);
    wgpuCommandBufferRelease(cb);
    wgpuCommandEncoderRelease(enc);
    wgpuBindGroupRelease(group);
    wgpuTextureViewRelease(view);
    return mTo;
}

void Packed::release() {
    mTo.release();
    if (mPipe) { wgpuRenderPipelineRelease(mPipe); mPipe = nullptr; }
}

} // namespace sexcrandr::wgpu_app
