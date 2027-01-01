#pragma once

#include "WgpuContext.h"

#include <filesystem>
#include <vector>

namespace sexcrandr::wgpu_app {

// The glow round what is too bright for the picture: shaders/glare.wgsl. It is as wide in a picture of any size.
class Glare {
  public:
    // Where the glow will be, to be bound before there is any; anew for each size.
    WGPUTextureView resize(const WgpuContext& ctx, uint32_t width, uint32_t height);
    void spread(const WgpuContext& ctx, WGPUCommandEncoder enc, const std::filesystem::path& shaders, WGPUTextureView light, float exposure,
                float larger = 1.0f); // how many times larger `light` is than the picture resize was told of
    // The first level, for whoever has it already: then `light` is null.
    const GpuTexture* first() const { return mDown.empty() ? nullptr : &mDown[0]; }
    float block() const { return float(mBlock); }
    const GpuTexture* glow() const { return mUp.empty() ? nullptr : &mUp[0]; }
    WGPUTextureView view() const { return mUp.empty() ? nullptr : mUp[0].view; }
    void release();

  private:
    WGPUBindGroupLayout mBGL = nullptr, mLightBGL = nullptr;
    WGPURenderPipeline mFirst = nullptr, mHalf = nullptr, mAdd = nullptr;
    WGPUSampler mSmooth = nullptr;
    GpuTexture mNone;
    std::vector<GpuTexture> mDown, mUp;
    std::vector<WGPUBuffer> mUbo; // of each level
    uint32_t mBlock = 1, mHeight = 0;
};

} // namespace sexcrandr::wgpu_app
