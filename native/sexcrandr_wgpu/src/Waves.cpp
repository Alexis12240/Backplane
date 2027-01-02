#include "Waves.h"

#include <algorithm>
#include <cstdlib>
#include <future>
#include <string_view>

namespace sexcrandr::wgpu_app {
namespace {

enum Pipe { kFirst, kBegin, kAgain, kOnSurfaces, kInside, kLast };
constexpr const char* kNames[6] = {"first", "begin", "again", "onSurfaces", "inside", "last"};

// As waves.wgsl has them.
struct Step { uint32_t row, look, list, ways, hits, none[3]; };
struct Told { uint32_t groups, one, andOne, count; };
constexpr uint64_t kRecord = 64; // of a hit and of a way
constexpr uint32_t kStride = 256; // between two steps in their buffer

// The lists of a wave, in `told`: the clear bodies, then of each bounce the ways, how many of those are taken, and the surfaces.
constexpr uint32_t kMostBounces = 8;
constexpr uint32_t waysOf(uint32_t bounce) { return 1 + 3 * bounce; }
constexpr uint32_t hitsOf(uint32_t bounce) { return 3 + 3 * bounce; }
constexpr uint32_t kLists = 1 + 3 * kMostBounces;

// How many points a band has at most. So many ways keep any card full, and take 430 MB.
constexpr uint32_t kSlots = 1u << 21;

} // namespace

bool Waves::able(const WgpuContext& ctx) {
    const char* wanted = std::getenv("SEXCRANDR_WAVES");
    WGPULimits has{};
    return !(wanted && std::string_view(wanted) == "0") && wgpuDeviceGetLimits(ctx.device, &has) == WGPUStatus_Success && has.maxStorageBuffersPerShaderStage >= 13 &&
           has.maxBindGroups >= 4;
}

void Waves::create(const WgpuContext& ctx, const std::filesystem::path& shaders, const WGPUBindGroupLayout groups[3], const std::function<void()>& quietly) {
    WGPUBindGroupLayoutEntry e[7]{};
    for (uint32_t i = 0; i < 7; ++i) {
        e[i].binding = i;
        e[i].visibility = WGPUShaderStage_Compute;
        e[i].buffer.type = i == 0 ? WGPUBufferBindingType_Uniform : i == 1 ? WGPUBufferBindingType_ReadOnlyStorage : WGPUBufferBindingType_Storage;
    }
    e[0].buffer.hasDynamicOffset = true;
    e[0].buffer.minBindingSize = sizeof(Step);
    WGPUBindGroupLayoutDescriptor d{};
    d.entryCount = 7;
    d.entries = e;
    mLayout = wgpuDeviceCreateBindGroupLayout(ctx.device, &d);

    const WGPUBindGroupLayout all[4] = {groups[0], groups[1], groups[2], mLayout};
    WGPUPipelineLayoutDescriptor pld{};
    pld.bindGroupLayoutCount = 4;
    pld.bindGroupLayouts = all;
    WGPUPipelineLayout layout = wgpuDeviceCreatePipelineLayout(ctx.device, &pld);
    WGPUShaderModule module = ctx.loadShaderFile(shaders / "waves.wgsl", {shaders / (ctx.rays ? "rays.wgsl" : "tree.wgsl"), shaders / "field.wgsl",
                                                                          shaders / "lamps.wgsl", shaders / "pathtrace.wgsl"});
    std::future<WGPUComputePipeline> made[6];
    for (int i = 0; i < 6; ++i)
        made[i] = std::async(std::launch::async, [&, i] {
            quietly();
            WGPUComputePipelineDescriptor cpd{};
            cpd.label = wgpuStr(kNames[i]);
            cpd.layout = layout;
            cpd.compute.module = module;
            cpd.compute.entryPoint = wgpuStr(kNames[i]);
            return wgpuDeviceCreateComputePipeline(ctx.device, &cpd);
        });
    for (int i = 5; i >= 0; --i) mPipes[i] = made[i].get();
    wgpuShaderModuleRelease(module);
    wgpuPipelineLayoutRelease(layout);
}

void Waves::makeRoom(const WgpuContext& ctx, uint32_t w, uint32_t h, uint32_t looks, uint32_t bounces) {
    const uint32_t wanted[4] = {w, h, looks, bounces};
    if (mSteps && std::equal(wanted, wanted + 4, mFor)) return;
    letGo();
    std::copy(wanted, wanted + 4, mFor);
    WGPULimits has{};
    wgpuDeviceGetLimits(ctx.device, &has);
    const uint32_t most = uint32_t(std::min<uint64_t>(kSlots, std::min(has.maxStorageBufferBindingSize, has.maxBufferSize) / kRecord));
    mRows = std::min(std::max(most / w / 8u, 1u) * 8u, (h + 7u) / 8u * 8u);
    const uint64_t slots = uint64_t(w) * mRows;

    std::vector<uint8_t> steps;
    const auto step = [&](uint32_t row, uint32_t look, uint32_t list, uint32_t ways, uint32_t hits) {
        steps.resize(steps.size() + kStride);
        *reinterpret_cast<Step*>(&steps[steps.size() - kStride]) = {row, look, list, ways, hits, {}};
    };
    // in the order `trace` takes them
    for (uint32_t row = 0; row < h; row += mRows) {
        step(row, 0, 0, 0, 0);
        for (uint32_t look = 0; look < looks; ++look) {
            step(row, look, 0, waysOf(0), hitsOf(1));
            for (uint32_t b = 0; b < bounces; ++b) {
                if (b) step(row, look, hitsOf(b), waysOf(b), hitsOf(b + 1));
                step(row, look, waysOf(b), 0, hitsOf(b + 1));
            }
        }
        step(row, 0, 0, 0, 0);
    }
    mSteps = ctx.createBuffer(steps.data(), steps.size(), WGPUBufferUsage_Uniform | WGPUBufferUsage_CopyDst, "wave_steps");
    const Told none{0, 1, 1, 0};
    const std::vector<Told> nones(kLists, none);
    const size_t toldSize = sizeof(Told) * kLists;
    mNone = ctx.createBuffer(nones.data(), toldSize, WGPUBufferUsage_CopySrc | WGPUBufferUsage_CopyDst, "wave_none");
    mTold = ctx.createBuffer(nullptr, toldSize, WGPUBufferUsage_Storage | WGPUBufferUsage_CopyDst | WGPUBufferUsage_CopySrc, "wave_told");
    mCounts = ctx.createBuffer(nullptr, toldSize, WGPUBufferUsage_Indirect | WGPUBufferUsage_CopyDst, "wave_counts");
    for (WGPUBuffer& b : mHits) b = ctx.createBuffer(nullptr, slots * kRecord, WGPUBufferUsage_Storage, "wave_hits");
    mWays = ctx.createBuffer(nullptr, slots * kRecord, WGPUBufferUsage_Storage, "wave_ways");
    mLight = ctx.createBuffer(nullptr, slots * 16, WGPUBufferUsage_Storage, "wave_light");
    mClears = ctx.createBuffer(nullptr, slots * 4, WGPUBufferUsage_Storage, "wave_clears");
    for (int i = 0; i < 2; ++i) {
        const WGPUBuffer buffers[7] = {mSteps, mHits[i], mHits[1 - i], mWays, mLight, mTold, mClears};
        WGPUBindGroupEntry e[7]{};
        for (uint32_t k = 0; k < 7; ++k) {
            e[k].binding = k;
            e[k].buffer = buffers[k];
            e[k].size = k ? WGPU_WHOLE_SIZE : sizeof(Step);
        }
        WGPUBindGroupDescriptor bgd{};
        bgd.layout = mLayout;
        bgd.entryCount = 7;
        bgd.entries = e;
        mGroups[i] = wgpuDeviceCreateBindGroup(ctx.device, &bgd);
    }
}

void Waves::trace(const WgpuContext& ctx, WGPUCommandEncoder& enc, const WGPUBindGroup groups[3], uint32_t w, uint32_t h, uint32_t looks, uint32_t bounces,
                  const std::function<void(const char*)>& after) {
    bounces = std::min(bounces, kMostBounces - 1);
    makeRoom(ctx, w, h, looks, bounces);
    uint32_t at = 0;
    // `list` < 0: for each point of the band
    const auto run = [&](Pipe pipe, uint32_t bounce, int list, uint32_t rows) {
        if (list >= 0) wgpuCommandEncoderCopyBufferToBuffer(enc, mTold, uint64_t(list) * sizeof(Told), mCounts, uint64_t(list) * sizeof(Told), 12);
        WGPUComputePassEncoder pass = wgpuCommandEncoderBeginComputePass(enc, nullptr);
        wgpuComputePassEncoderSetPipeline(pass, mPipes[pipe]);
        for (uint32_t i = 0; i < 3; ++i) wgpuComputePassEncoderSetBindGroup(pass, i, groups[i], 0, nullptr);
        const uint32_t offset = kStride * at++;
        wgpuComputePassEncoderSetBindGroup(pass, 3, mGroups[bounce & 1u], 1, &offset);
        if (list >= 0) wgpuComputePassEncoderDispatchWorkgroupsIndirect(pass, mCounts, uint64_t(list) * sizeof(Told));
        else wgpuComputePassEncoderDispatchWorkgroups(pass, (w + 7u) / 8u, (rows + 7u) / 8u, 1u);
        wgpuComputePassEncoderEnd(pass);
        wgpuComputePassEncoderRelease(pass);
        if (after) after(kNames[pipe]);
    };
    for (uint32_t row = 0; row < h; row += mRows) {
        const uint32_t rows = std::min(mRows, h - row);
        wgpuCommandEncoderCopyBufferToBuffer(enc, mNone, 0, mTold, 0, sizeof(Told) * kLists);
        run(kFirst, 0, -1, rows);
        for (uint32_t look = 0; look < looks; ++look) {
            if (look) wgpuCommandEncoderCopyBufferToBuffer(enc, mNone, sizeof(Told), mTold, sizeof(Told), sizeof(Told) * (kLists - 1));
            run(look ? kAgain : kBegin, 0, look ? 0 : -1, rows);
            for (uint32_t b = 0; b < bounces; ++b) {
                if (b) run(kOnSurfaces, b, int(hitsOf(b)), rows);
                run(kInside, b, int(waysOf(b)), rows);
            }
        }
        run(kLast, 0, -1, rows);
    }
}

void Waves::letGo() {
    for (WGPUBindGroup& g : mGroups)
        if (g) { wgpuBindGroupRelease(g); g = nullptr; }
    for (WGPUBuffer* b : {&mSteps, &mHits[0], &mHits[1], &mWays, &mLight, &mTold, &mNone, &mCounts, &mClears})
        if (*b) { wgpuBufferRelease(*b); *b = nullptr; }
}

void Waves::release() {
    letGo();
    for (WGPUComputePipeline& p : mPipes)
        if (p) { wgpuComputePipelineRelease(p); p = nullptr; }
    if (mLayout) { wgpuBindGroupLayoutRelease(mLayout); mLayout = nullptr; }
}

} // namespace sexcrandr::wgpu_app
