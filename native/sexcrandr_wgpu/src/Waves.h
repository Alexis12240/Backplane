#pragma once

#include "WgpuContext.h"

#include <filesystem>
#include <functional>
#include <vector>

namespace sexcrandr::wgpu_app {

// A sample of a traced picture, by waves.wgsl: all its ways a step at a time, each step a small shader for those that are still on.
class Waves {
  public:
    // Whether the card takes as many buffers in a shader as this has; SEXCRANDR_WAVES=0 says no, to compare. Then pathtrace.wgsl's cs_main does it all.
    static bool able(const WgpuContext& ctx);
    // `groups`: the three of pathtrace.wgsl. `quietly` is called on each of the threads that compile.
    void create(const WgpuContext& ctx, const std::filesystem::path& shaders, const WGPUBindGroupLayout groups[3], const std::function<void()>& quietly);
    bool ready() const { return mPipes[0] != nullptr; }
    // `after` hears of each step once it is recorded; it may submit what there is, and give another encoder.
    void trace(const WgpuContext& ctx, WGPUCommandEncoder& enc, const WGPUBindGroup groups[3], uint32_t w, uint32_t h, uint32_t looks, uint32_t bounces,
               const std::function<void(const char*)>& after = {});
    void release();

  private:
    void makeRoom(const WgpuContext& ctx, uint32_t w, uint32_t h, uint32_t looks, uint32_t bounces);
    void letGo();

    WGPUBindGroupLayout mLayout = nullptr;
    WGPUComputePipeline mPipes[6]{};
    WGPUBuffer mSteps = nullptr, mHits[2]{}, mWays = nullptr, mLight = nullptr, mTold = nullptr, mNone = nullptr, mCounts = nullptr, mClears = nullptr;
    WGPUBindGroup mGroups[2]{}; // by which of mHits is read
    uint32_t mFor[4]{}, mRows = 0; // what the room is for; the rows of a band
};

} // namespace sexcrandr::wgpu_app
