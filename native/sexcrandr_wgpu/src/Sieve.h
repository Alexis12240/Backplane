#pragma once

#include "WgpuContext.h"

#include <filesystem>

namespace sexcrandr::wgpu_app {

// Takes the grain out of a path traced picture without it leaving the graphics card: shaders/sieve.wgsl.
class Sieve {
  public:
    // The clean picture, in linear light. The views are of `width` x `height`.
    WGPUTextureView over(const WgpuContext& ctx, WGPUCommandEncoder enc, const std::filesystem::path& shaders,
                         WGPUTextureView traced, WGPUTextureView albedo, WGPUTextureView normal,
                         WGPUTextureView depth, uint32_t width, uint32_t height);
    void release();

  private:
    static constexpr int kSteps = 5; // the first only measures
    WGPUBindGroupLayout mBGL = nullptr;
    WGPURenderPipeline mPipe = nullptr;
    WGPUBuffer mStep[kSteps] = {};
    GpuTexture mLight[2];
    uint32_t mWidth = 0, mHeight = 0;
};

} // namespace sexcrandr::wgpu_app
