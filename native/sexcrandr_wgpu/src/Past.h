#pragma once

#include "VecMath.h"
#include "WgpuContext.h"

#include <array>
#include <filesystem>
#include <map>
#include <string>
#include <vector>

namespace sexcrandr::wgpu_app {

// The pictures before this one, for a view that moves: shaders/past.wgsl.
class Past {
  public:
    static constexpr float kHeld = 15.0f;
    struct View {
        Mat4 fromNow; // the last sample's screen to the world
        Mat4 now;     // the world to the screen, without the samples' offsets
        uint32_t samples = 1;
        float taken[2]{}; // how far off the samples looked on average, as a part of the picture: where the middle of their sum is
        Mat4 onBoard{};                              // the world to the board, m
        std::vector<std::array<float, 6>> begun{};   // displays that show another picture than before: corner and two sides, mm on it
        float most = kHeld;                         // pictures that a traced film goes on from
    };
    // The light of `now` (`width` x `height`, linear) joined with what the pictures before knew. It is kept for the next. `way`: the shader's entry,
    // the same each time.
    WGPUTextureView join(const WgpuContext& ctx, WGPUCommandEncoder enc, const std::filesystem::path& shaders, WGPUSampler smooth,
                         WGPUTextureView now, WGPUTextureView depth, const View& view, uint32_t width, uint32_t height,
                         const char* way = "fs_main");
    // The last joined picture, if there is one, and where the world stood in it.
    WGPUTextureView last() const { return mKnown ? mLight[mAt].view : nullptr; }
    const Mat4& lastView() const { return mView; }
    const GpuTexture& picture() const { return mLight[mAt]; }
    // The last joined picture, when it was made elsewhere (CpuFinish.h): four half floats a point.
    void know(const WgpuContext& ctx, const std::vector<uint16_t>& light, uint32_t width, uint32_t height, const Mat4& view);
    // The same, for one that is made in the card: where to put it, and that it is there.
    const GpuTexture& next(const WgpuContext& ctx, uint32_t width, uint32_t height) { size(ctx, width, height); return mLight[1 - mAt]; }
    void took(const Mat4& view) { mAt = 1 - mAt; mView = view; mKnown = true; }
    void forget() { mKnown = false; }
    std::map<std::string, float> lit; // how bright each lamp was in the last joined picture
    void release();

  private:
    void size(const WgpuContext& ctx, uint32_t width, uint32_t height);
    WGPUBindGroupLayout mBGL = nullptr;
    WGPURenderPipeline mPipe = nullptr;
    WGPUBuffer mUbo = nullptr;
    GpuTexture mLight[2], mFar[2];
    Mat4 mView{};
    uint32_t mWidth = 0, mHeight = 0;
    int mAt = 0;
    bool mKnown = false;
};

} // namespace sexcrandr::wgpu_app
