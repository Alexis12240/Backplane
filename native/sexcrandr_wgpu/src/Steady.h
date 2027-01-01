#pragma once

#include "Past.h"
#include "WgpuContext.h"

#include <array>
#include <filesystem>
#include <memory>

namespace sexcrandr::wgpu_app {

// Takes the grain out of a traced film and makes it larger, each picture going on from the one before: Intel Open Image Denoise 3's temporal filter,
// in the card's own memory, by way of Vulkan (github.com/ZDisket/oidn3-vulkan; Intel's own alpha knows only Intel's cards).
// Its library is looked for beside the program when it is first wanted. Where it is missing, or does not run on the card, the film is made as it was without.
class Steady {
  public:
    Steady();
    ~Steady();
    struct Given {
        const GpuTexture* light;              // of `width` x `height`, linear, in one sample or in several that looked the same way
        std::array<const GpuTexture*, 5> surfaces; // gbuffer.wgsl's
        const GpuTexture* depth;
        const Past::View* view;
        Mat4 past;                            // the world to the screen in the picture before
        bool known;                           // whether there is one that this goes on from
        float eye[3];
    };
    // Whether it is done: the clean picture is in `to`, RGBA16Float and up to three times as wide and high.
    bool clean(const WgpuContext& ctx, const std::filesystem::path& shaders, const Given& given, const GpuTexture& to);
    // Whether it may be: only a first picture tells for certain.
    bool may(const WgpuContext& ctx, bool larger); // `larger`: for a picture of more points than are traced. One of as many version 2 still does better
    void release();

  private:
    struct Made;
    std::unique_ptr<Made> mMade;
    bool mNot = false;
};

} // namespace sexcrandr::wgpu_app
