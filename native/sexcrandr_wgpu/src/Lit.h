#pragma once

#include "GltfLoader.h"
#include "VecMath.h"
#include "WgpuContext.h"

#include <map>
#include <string>
#include <vector>

namespace sexcrandr::wgpu_app {

// The outline of the part that was picked, drawn over the finished picture. It shows through what
// stands before the part, so one picked on the schematic is found. The scene is lit as without it.
class LitPart {
  public:
    // "" for none. A unit of a part (U1A) is the part. True when that changes what is drawn.
    bool choose(const LoadedScene& scene, const std::string& ref);
    void sceneChanged(const LoadedScene& scene) { mShown.clear(); choose(scene, mRef); }
    bool any() const { return !mShown.empty(); }
    void from(const Mat4& clip) { mClip = clip; }
    void over(const WgpuContext& ctx, WGPUCommandEncoder enc, WGPUTextureView target, WGPUTextureFormat format,
              WGPUBuffer vertices, WGPUBuffer indices, uint32_t width, uint32_t height, bool tinted);
    void release();

  private:
    void createPipelines(const WgpuContext& ctx);

    std::string mRef;
    std::vector<PartRun> mShown;
    Mat4 mClip = Mat4::identity();
    uint32_t mWidth = 0, mHeight = 0;
    WGPUTexture mSoft = nullptr;
    WGPUTextureView mSoftView = nullptr;
    GpuTexture mMask;
    WGPUBuffer mUbo = nullptr;
    WGPUBindGroupLayout mMaskBGL = nullptr, mOverBGL = nullptr;
    WGPUShaderModule mModule = nullptr;
    WGPURenderPipeline mMaskPipe = nullptr;
    std::map<WGPUTextureFormat, WGPURenderPipeline> mOverPipes;
};

} // namespace sexcrandr::wgpu_app
