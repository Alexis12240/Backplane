#pragma once

#include "WgpuContext.h"

#include <filesystem>

namespace sexcrandr::wgpu_app {

// A film's pictures made ready for its encoder on the card (packed.wgsl): NV12, which is what encoders work with. That is 12 MB of a 4K picture to fetch
// instead of 33, and the processor has nothing to change in it.
class Packed {
  public:
    static bool fits(uint32_t w, uint32_t h) { return w % 4 == 0 && h % 2 == 0; }
    static size_t bytes(uint32_t w, uint32_t h) { return size_t(w) * h * 3 / 2; }
    // `from` in a texture of a quarter of its width and one and a half times its height, four bytes a point.
    const GpuTexture& pack(const WgpuContext& ctx, const std::filesystem::path& shaders, WGPUTexture from, uint32_t w, uint32_t h);
    void release();

  private:
    GpuTexture mTo;
    WGPURenderPipeline mPipe = nullptr;
};

} // namespace sexcrandr::wgpu_app
