#include "Between.h"

#include <cmath>
#include <cstring>

namespace sexcrandr::wgpu_app {

namespace {
struct alignas(16) Ubo {
    float from[16], steady[16], now[16];
    float width, height, pixel, share;
    struct { float now[16], from[16], off[2], much, unused; } keys[2];
};

// How far off its screen without offsets the middle of a sample's screen is, pixels.
void offset(const Mat4& now, const Mat4& from, float w, float h, float* to) {
    const Mat4 back = now * from;
    const float over = back.m[11] * 0.5f + back.m[15];
    to[0] = -0.5f * (back.m[8] * 0.5f + back.m[12]) / over * w;
    to[1] = 0.5f * (back.m[9] * 0.5f + back.m[13]) / over * h;
}
} // namespace

void Between::keep(const WgpuContext& ctx, const GpuTexture& light, const GpuTexture& depth, const Past::View& view) {
    mNewer = 1 - mNewer;
    Key& k = mKeys[mNewer];
    if (k.light.width != light.width || k.light.height != light.height || !k.light.view) {
        k.light.release();
        k.depth.release();
        k.light = ctx.createRenderTarget(light.width, light.height, WGPUTextureFormat_RGBA16Float, WGPUTextureUsage_CopyDst, "key_light");
        k.depth = ctx.createRenderTarget(depth.width, depth.height, WGPUTextureFormat_Depth32Float, WGPUTextureUsage_CopyDst, "key_depth");
    }
    WGPUCommandEncoder enc = wgpuDeviceCreateCommandEncoder(ctx.device, nullptr);
    const auto copy = [&](const GpuTexture& a, const GpuTexture& b) {
        WGPUTexelCopyTextureInfo src{}, dst{};
        src.texture = a.texture;
        dst.texture = b.texture;
        src.aspect = dst.aspect = WGPUTextureAspect_All;
        const WGPUExtent3D ext{a.width, a.height, 1};
        wgpuCommandEncoderCopyTextureToTexture(enc, &src, &dst, &ext);
    };
    copy(light, k.light);
    copy(depth, k.depth);
    WGPUCommandBuffer cb = wgpuCommandEncoderFinish(enc, nullptr);
    wgpuQueueSubmit(ctx.queue, 1, &cb);
    wgpuCommandBufferRelease(cb);
    wgpuCommandEncoderRelease(enc);
    k.now = view.now;
    k.from = view.fromNow;
    ++mKept;
}

void Between::add(const WgpuContext& ctx, const std::filesystem::path& shaders, WGPUSampler smooth, const GpuTexture& depth, const GpuTexture& colour,
                  const Past::View& view, float along, bool first, float share, const GpuTexture& to) {
    constexpr uint32_t kBindings = 8;
    if (!mPipe) {
        WGPUBindGroupLayoutEntry e[kBindings]{};
        for (uint32_t i = 0; i < kBindings; ++i) {
            e[i].binding = i;
            e[i].visibility = WGPUShaderStage_Fragment;
            if (i == 0) e[i].buffer.type = WGPUBufferBindingType_Uniform;
            else if (i == 1) e[i].sampler.type = WGPUSamplerBindingType_Filtering;
            else {
                e[i].texture.sampleType = i == 2 || i == 5 || i == 7 ? WGPUTextureSampleType_Depth : WGPUTextureSampleType_Float;
                e[i].texture.viewDimension = WGPUTextureViewDimension_2D;
            }
        }
        WGPUBindGroupLayoutDescriptor bgl{};
        bgl.entryCount = kBindings;
        bgl.entries = e;
        mBGL = wgpuDeviceCreateBindGroupLayout(ctx.device, &bgl);
        WGPUPipelineLayoutDescriptor pld{};
        pld.bindGroupLayoutCount = 1;
        pld.bindGroupLayouts = &mBGL;
        WGPUPipelineLayout layout = wgpuDeviceCreatePipelineLayout(ctx.device, &pld);
        WGPUShaderModule module = ctx.loadShaderFile(shaders / "between.wgsl");
        WGPUBlendState sum{};
        sum.color = sum.alpha = {WGPUBlendOperation_Add, WGPUBlendFactor_One, WGPUBlendFactor_One};
        WGPUColorTargetState t{};
        t.format = WGPUTextureFormat_RGBA16Float;
        t.writeMask = WGPUColorWriteMask_All;
        t.blend = &sum;
        WGPUFragmentState frag{};
        frag.module = module;
        frag.entryPoint = wgpuStr("fs_main");
        frag.targetCount = 1;
        frag.targets = &t;
        WGPURenderPipelineDescriptor rpd{};
        rpd.label = wgpuStr("between");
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
        mUbo = ctx.createBuffer(nullptr, sizeof(Ubo), WGPUBufferUsage_Uniform | WGPUBufferUsage_CopyDst, "between");
    }
    const Key* keys[2] = {&mKeys[1 - mNewer], &mKeys[mNewer]};
    Ubo u{};
    const float w = float(to.width), h = float(to.height);
    const Mat4 steady = inverseMat4(view.now);
    std::memcpy(u.from, view.fromNow.m, sizeof u.from);
    std::memcpy(u.steady, steady.m, sizeof u.steady);
    std::memcpy(u.now, view.now.m, sizeof u.now);
    u.width = w;
    u.height = h;
    // The second row of the matrix is as long as half the picture is high, at a distance of 1.
    u.pixel = 2.0f / (h * std::sqrt(view.now.m[1] * view.now.m[1] + view.now.m[5] * view.now.m[5] + view.now.m[9] * view.now.m[9]));
    u.share = share;
    for (int i = 0; i < 2; ++i) {
        std::memcpy(u.keys[i].now, keys[i]->now.m, sizeof u.keys[i].now);
        std::memcpy(u.keys[i].from, keys[i]->from.m, sizeof u.keys[i].from);
        offset(keys[i]->now, keys[i]->from, w, h, u.keys[i].off);
        u.keys[i].much = i ? along : 1.0f - along;
    }
    wgpuQueueWriteBuffer(ctx.queue, mUbo, 0, &u, sizeof u);

    WGPUBindGroupEntry e[kBindings]{};
    for (uint32_t i = 0; i < kBindings; ++i) e[i].binding = i;
    e[0].buffer = mUbo;
    e[0].size = sizeof(Ubo);
    e[1].sampler = smooth;
    e[2].textureView = depth.view;
    e[3].textureView = colour.view;
    e[4].textureView = keys[0]->light.view;
    e[5].textureView = keys[0]->depth.view;
    e[6].textureView = keys[1]->light.view;
    e[7].textureView = keys[1]->depth.view;
    WGPUBindGroupDescriptor bgd{};
    bgd.layout = mBGL;
    bgd.entryCount = kBindings;
    bgd.entries = e;
    WGPUBindGroup group = wgpuDeviceCreateBindGroup(ctx.device, &bgd);
    WGPURenderPassColorAttachment ca{};
    ca.view = to.view;
    ca.depthSlice = WGPU_DEPTH_SLICE_UNDEFINED;
    ca.loadOp = first ? WGPULoadOp_Clear : WGPULoadOp_Load;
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
}

void Between::release() {
    for (Key& k : mKeys) { k.light.release(); k.depth.release(); }
    if (mUbo) { wgpuBufferRelease(mUbo); mUbo = nullptr; }
    if (mPipe) { wgpuRenderPipelineRelease(mPipe); mPipe = nullptr; }
    if (mBGL) { wgpuBindGroupLayoutRelease(mBGL); mBGL = nullptr; }
    mKept = 0;
}

} // namespace sexcrandr::wgpu_app
