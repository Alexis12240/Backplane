#include "Renderer.h"

#include <algorithm>
#include <chrono>
#include <iostream>
#include <map>
#include <string>

namespace sexcrandr::wgpu_app {

// SEXCRANDR_LIMITS: after a traced picture, what the card can do at most of each thing that such a one is made of. A line `limit NAME NUMBER UNIT`
// for each. What a pass takes says nothing of how much quicker it could be; beside these it does.
void DeferredRenderer::sayLimits(const WgpuContext& ctx) {
    if (!mPtBG0 || !mPtBG1 || !mPtBGL0) return;
    wgpuDevicePoll(ctx.device, true, nullptr);
    const auto took = [&](auto&& record) { // ms, the quickest of a few: a card is slow to wake
        double best = 1e30;
        for (int i = 0; i < 5; ++i) {
            const auto began = std::chrono::steady_clock::now();
            WGPUCommandEncoder enc = wgpuDeviceCreateCommandEncoder(ctx.device, nullptr);
            record(enc);
            WGPUCommandBuffer cb = wgpuCommandEncoderFinish(enc, nullptr);
            wgpuQueueSubmit(ctx.queue, 1, &cb);
            wgpuCommandBufferRelease(cb);
            wgpuCommandEncoderRelease(enc);
            wgpuDevicePoll(ctx.device, true, nullptr);
            best = std::min(best, std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - began).count());
        }
        return best;
    };
    const auto say = [](const char* name, double number, const char* unit) { std::cout << "limit " << name << ' ' << number << ' ' << unit << std::endl; };
    const double points = double(mWidth) * mHeight;

    WGPUBindGroupLayout groups[3] = {mPtBGL0, mPtBGL1, mHeat.mapLayout(ctx)};
    WGPUPipelineLayoutDescriptor pld{};
    pld.bindGroupLayoutCount = 3;
    pld.bindGroupLayouts = groups;
    WGPUPipelineLayout layout = wgpuDeviceCreatePipelineLayout(ctx.device, &pld);
    WGPUShaderModule module = ctx.loadShaderFile(mShaderDir / "limits.wgsl", {mShaderDir / (ctx.rays ? "rays.wgsl" : "tree.wgsl"), mShaderDir / "field.wgsl",
                                                                              mShaderDir / "lamps.wgsl", mShaderDir / "pathtrace.wgsl"});
    const auto pass = [&](const char* entry) {
        WGPUComputePipelineDescriptor cpd{};
        cpd.layout = layout;
        cpd.compute.module = module;
        cpd.compute.entryPoint = wgpuStr(entry);
        WGPUComputePipeline pipe = wgpuDeviceCreateComputePipeline(ctx.device, &cpd);
        const double ms = took([&](WGPUCommandEncoder enc) {
            WGPUComputePassEncoder c = wgpuCommandEncoderBeginComputePass(enc, nullptr);
            wgpuComputePassEncoderSetPipeline(c, pipe);
            wgpuComputePassEncoderSetBindGroup(c, 0, mPtBG0, 0, nullptr);
            wgpuComputePassEncoderSetBindGroup(c, 1, mPtBG1, 0, nullptr);
            wgpuComputePassEncoderSetBindGroup(c, 2, mHeat.mapGroup(ctx), 0, nullptr);
            wgpuComputePassEncoderDispatchWorkgroups(c, (mWidth + 7u) / 8u, (mHeight + 7u) / 8u, 1u);
            wgpuComputePassEncoderEnd(c);
            wgpuComputePassEncoderRelease(c);
        });
        wgpuComputePipelineRelease(pipe);
        return ms;
    };
    // Four rays a point, in limits.wgsl; the points where there is nothing ask for none.
    for (const char* entry : {"straight", "scattered", "shadows", "surfaces"}) say(entry, points * 4.0 / pass(entry) * 1e-3, "Mrays/s");
    const double own = pass("counted");
    double rays = 0.0;
    { // what it wrote is what is to be read, and only the picture's sum can be
        WGPUCommandEncoder enc = wgpuDeviceCreateCommandEncoder(ctx.device, nullptr);
        WGPUTexelCopyTextureInfo a{}, b{};
        a.texture = mHdrCurrent.texture;
        b.texture = mAccum[0].texture;
        a.aspect = b.aspect = WGPUTextureAspect_All;
        const WGPUExtent3D ext{mWidth, mHeight, 1};
        wgpuCommandEncoderCopyTextureToTexture(enc, &a, &b, &ext);
        WGPUCommandBuffer cb = wgpuCommandEncoderFinish(enc, nullptr);
        wgpuQueueSubmit(ctx.queue, 1, &cb);
        wgpuCommandBufferRelease(cb);
        wgpuCommandEncoderRelease(enc);
        const auto seen = ctx.readTextureRGBA32F(mAccum[0].texture, mWidth, mHeight);
        for (size_t i = 0; i < seen.size(); i += 4) rays += seen[i];
    }
    say("each", rays / points, "rays/point");
    say("whole", own, "ms"); // all in one shader, as the picture was traced before waves.wgsl
    if (mWaves.ready()) { // and by steps: each of those that go by one name, waited for by itself
        const WGPUBindGroup given[3] = {mPtBG0, mPtBG1, mHeat.mapGroup(ctx)};
        const auto all = [&](WGPUCommandEncoder& enc, const std::function<void(const char*)>& after) {
            mWaves.trace(ctx, enc, given, mWidth, mHeight, mLooks, mBounces, after);
        };
        say("waves", took([&](WGPUCommandEncoder enc) { all(enc, {}); }), "ms");
        std::map<std::string, double> parts;
        took([&](WGPUCommandEncoder& enc) {
            parts.clear();
            auto began = std::chrono::steady_clock::now();
            all(enc, [&](const char* name) {
                WGPUCommandBuffer cb = wgpuCommandEncoderFinish(enc, nullptr);
                wgpuQueueSubmit(ctx.queue, 1, &cb);
                wgpuCommandBufferRelease(cb);
                wgpuCommandEncoderRelease(enc);
                wgpuDevicePoll(ctx.device, true, nullptr);
                const auto now = std::chrono::steady_clock::now();
                parts[name] += std::chrono::duration<double, std::milli>(now - began).count();
                began = now;
                enc = wgpuDeviceCreateCommandEncoder(ctx.device, nullptr);
            });
        });
        for (const auto& [name, ms] : parts) say(("wave_" + name).c_str(), ms, "ms");
    }
    say("traced", rays / own * 1e-3, "Mrays/s");
    say("sums", points * 128.0 * 8.0 * 4.0 * 2.0 / pass("sums") * 1e-9, "TFLOPS");
    wgpuShaderModuleRelease(module);
    wgpuPipelineLayoutRelease(layout);

    constexpr int kCopies = 16;
    const double copied = took([&](WGPUCommandEncoder enc) {
        WGPUTexelCopyTextureInfo a{}, b{};
        a.texture = mAccum[0].texture;
        b.texture = mAccum[1].texture;
        a.aspect = b.aspect = WGPUTextureAspect_All;
        const WGPUExtent3D ext{mWidth, mHeight, 1};
        for (int i = 0; i < kCopies; ++i) i % 2 ? wgpuCommandEncoderCopyTextureToTexture(enc, &b, &a, &ext) : wgpuCommandEncoderCopyTextureToTexture(enc, &a, &b, &ext);
    });
    say("memory", points * 16.0 * 2.0 * kCopies / copied * 1e-6, "GB/s");
    resetAccumulation(); // nothing of it is a picture any more
}

} // namespace sexcrandr::wgpu_app
