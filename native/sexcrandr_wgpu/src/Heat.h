#pragma once

#include "SceneConfig.h"
#include "VecMath.h"
#include "WgpuContext.h"

#include <array>
#include <filesystem>
#include <map>
#include <string>
#include <vector>

namespace sexcrandr::wgpu_app {

// How a board warms over simulated time, as the hub works it out (`mgmt.power.film`).
// The hub decides the instants, the colours and what happens. This only reads it.
struct HeatFilm {
    struct Part {
        float high = 0.01f; // how far the body stands up from its side of the board, mm
        bool back = false;
        std::vector<std::array<float, 6>> layers; // K over the air at each instant, from the board up
    };
    struct Limit { double at; std::string ref; };

    static HeatFilm read(const std::filesystem::path& path);
    // `way` runs evenly along the film (0..1). Most of the warming is early, so time is its square.
    double seconds(float way) const { return double(way) * way * at.back(); }
    float played(double seconds) const;

    float ambient = 25.0f, high = 100.0f;
    float x0 = 0.0f, y0 = 0.0f, pitch = 1.0f, scale = 1.0f;
    uint32_t nx = 0, ny = 0;
    std::vector<float> shades;    // display sRGB, rgb after rgb
    std::vector<double> at;       // seconds
    std::vector<uint16_t> faces;  // instant by instant, the front's cells and then the back's
    std::map<std::string, Part> parts;
    std::vector<Limit> limits;    // the parts that pass their limit, in order
};

// Draws the film's colours over the finished picture, and smoke over a part past its
// limit. The smoke is an illustration, not a prediction. Nothing here changes how the
// scene is lit: without a film, no pass runs and no pixel differs.
class HeatLayer {
  public:
    struct Frame { // one sample's camera, with its subpixel and lens offsets
        Mat4 viewProj, invViewProj, assembly;
        float diagM = 0.1f;
        uint32_t sample = 1;
    };
    struct Views { WGPUTextureView albedo, role, depth, light; };

    bool active() const { return mOn; }
    void show(HeatFilm film) { mFilm = std::move(film); mOn = true; mStale = true; mWay = 1.0f; }
    void hide() { mOn = false; mFilm = {}; }
    void setWay(float way) { mWay = std::min(1.0f, std::max(0.0f, way)); }
    void setSmoke(bool on) { mSmoke = on; }
    void sceneChanged() { mStale = true; }

    // Add one sample to the running mean.
    void sample(const WgpuContext& ctx, WGPUCommandEncoder enc, const sexcrandr::SceneManifest& scene,
                const std::filesystem::path& shaders, const Frame& frame, const Views& views,
                uint32_t width, uint32_t height);
    // Lay the mean over a tonemapped picture. `light` is the accumulated scene-linear one.
    void over(const WgpuContext& ctx, WGPUCommandEncoder enc, WGPUTextureView target,
              WGPUTextureFormat format, WGPUTextureView light);
    void release();

  private:
    void createPipelines(const WgpuContext& ctx, const std::filesystem::path& shaders);
    void placeParts(const WgpuContext& ctx, const sexcrandr::SceneManifest& scene);

    HeatFilm mFilm;
    bool mOn = false, mStale = true, mSmoke = true;
    float mWay = 1.0f;
    uint32_t mWidth = 0, mHeight = 0;
    std::vector<const HeatFilm::Part*> mRows;
    uint32_t mGridW = 1, mGridH = 1;
    GpuTexture mMean[3]; // heat; smoke with what already glows; how light the surface itself is
    WGPUBuffer mUbo = nullptr, mData = nullptr, mGrid = nullptr;
    size_t mDataBytes = 0;
    WGPUBindGroupLayout mSampleBGL = nullptr, mOverBGL = nullptr;
    WGPURenderPipeline mSamplePipe = nullptr;
    WGPUPipelineLayout mOverLayout = nullptr;
    WGPUShaderModule mModule = nullptr;
    std::map<WGPUTextureFormat, WGPURenderPipeline> mOverPipes;
};

} // namespace sexcrandr::wgpu_app
