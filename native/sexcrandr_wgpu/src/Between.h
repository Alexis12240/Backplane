#pragma once

#include "Past.h"
#include "WgpuContext.h"

#include <filesystem>

namespace sexcrandr::wgpu_app {

// The pictures of a traced film that are not traced: where nothing but the camera moves, and only a little, a place is lit in them as in the traced
// one before and the one after (between.wgsl). (Nehab et al.: Accelerating Real-Time Shading with Reverse Reprojection Caching, 2007.)
class Between {
  public:
    // Keeps a traced picture, in place of the older of the two: its light before the lens, and its last sample's depth.
    void keep(const WgpuContext& ctx, const GpuTexture& light, const GpuTexture& depth, const Past::View& view);
    bool ready() const { return mKept >= 2; }
    void forget() { mKept = 0; }
    // Adds one drawing of the surfaces to a picture, `along` the way from the older to the newer. The first begins it.
    void add(const WgpuContext& ctx, const std::filesystem::path& shaders, WGPUSampler smooth, const GpuTexture& depth, const GpuTexture& colour,
             const Past::View& view, float along, bool first, float share, const GpuTexture& to);
    void release();

  private:
    struct Key {
        GpuTexture light, depth;
        Mat4 now, from;
    };
    Key mKeys[2];
    int mNewer = 0, mKept = 0;
    WGPUBuffer mUbo = nullptr;
    WGPURenderPipeline mPipe = nullptr;
    WGPUBindGroupLayout mBGL = nullptr;
};

} // namespace sexcrandr::wgpu_app
