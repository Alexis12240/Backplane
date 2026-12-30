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
        std::array<float, 4> box{}; // its body on the board: left, top, right, bottom, mm
        float reach = 0.0f;         // how far its leads stand out of the body, mm
        uint32_t nx = 1, ny = 1;    // cells across and down, six layers of them
        std::vector<uint16_t> cells; // instant by instant, layer by layer from the board up, as the faces are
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

// The volts or the current of a board's copper, as the hub draws them (`mgmt.power.map`): outlines in steps of colour,
// put here on a grid over each of the two outer faces.
struct CopperMap {
    static CopperMap read(const std::filesystem::path& path);

    float x0 = 0.0f, y0 = 0.0f, pitch = 1.0f;
    uint32_t nx = 0, ny = 0;
    std::vector<float> shades; // display sRGB, rgb after rgb
    std::vector<float> faces;  // place on the scale, 0 to 1, under 0 where nothing of it runs: the front's cells and then the back's
    // What the map says of a part: it feeds or draws (it keeps its own colour), it is past a limit, or it is at fault.
    enum Says : int { Nothing = 0, Named = 1, Past = 2, Fault = 3 };
    std::map<std::string, int> says;
};

// Gives the surfaces the colours of a simulation (field.wgsl, which the scene's own shaders are compiled with), and lays
// smoke over a part past its limit. The smoke is an illustration, not a prediction. Without a simulation the group is
// empty, no pass of its own runs and no pixel differs.
class HeatLayer {
  public:
    struct Frame { // one sample's camera, with its subpixel and lens offsets
        Mat4 viewProj, invViewProj, assembly;
        float diagM = 0.1f;
        uint32_t sample = 1;
    };
    struct Views { WGPUTextureView depth; };

    bool active() const { return mOn || mCopper.nx; }
    void show(HeatFilm film) { hide(); mFilm = std::move(film); mOn = true; mStale = true; mWay = 1.0f; }
    void show(CopperMap map) { hide(); mCopper = std::move(map); mStale = true; }
    void hide() { mOn = false; mFilm = {}; mCopper = {}; mFresh = false; }
    // How much of the surfaces' own colour the simulation's has taken over, 0 to 1.
    void setBlend(float blend) { mBlend = std::min(1.0f, std::max(0.0f, blend)); }
    bool warms() const { return mOn; } // over time, which a map does not
    float way() const { return mWay; }
    void setWay(float way) { mWay = std::min(1.0f, std::max(0.0f, way)); mFresh = false; }
    void setSmoke(bool on) { mSmoke = on; }
    void sceneChanged() { mStale = true; }

    // field.wgsl's group, for the pipelines that colour a surface. It is there with or without a simulation.
    WGPUBindGroupLayout mapLayout(const WgpuContext& ctx);
    WGPUBindGroup mapGroup(const WgpuContext& ctx);
    // Before the first pass of a sample: what the group says now.
    void prepare(const WgpuContext& ctx, const sexcrandr::SceneManifest& scene, const Mat4& assembly);

    // Add one sample of the smoke to the running mean.
    void sample(const WgpuContext& ctx, WGPUCommandEncoder enc, const sexcrandr::SceneManifest& scene,
                const std::filesystem::path& shaders, const Frame& frame, const Views& views,
                uint32_t width, uint32_t height);
    // Lay the mean over a tonemapped picture.
    void over(const WgpuContext& ctx, WGPUCommandEncoder enc, WGPUTextureView target,
              WGPUTextureFormat format);
    void release();

  private:
    void createPipelines(const WgpuContext& ctx, const std::filesystem::path& shaders);
    void placeParts(const sexcrandr::SceneManifest& scene);
    // The part grid over `wide` by `high` mm from (x0, y0): what `row` says of the part that stands over each spot.
    template <class Row> void standOver(const sexcrandr::SceneManifest& scene, float x0, float y0, float wide, float high, Row&& row);
    bool smokes() const { return mOn && mSmoke && !mFilm.limits.empty(); }

    HeatFilm mFilm;
    CopperMap mCopper;
    bool mOn = false, mStale = true, mSmoke = true, mFresh = false;
    float mWay = 1.0f, mBlend = 1.0f;
    uint32_t mWidth = 0, mHeight = 0;
    std::vector<const HeatFilm::Part*> mRows;
    uint32_t mGridW = 1, mGridH = 1;
    std::vector<float> mGrid; // which row (of copper: what the map says of the part) stands over each spot, on the front and then on the back; -1 for none
    GpuTexture mMean; // smoke: what it gives back, and how much is seen through it
    WGPUBuffer mUbo = nullptr, mFieldUbo = nullptr, mData = nullptr;
    size_t mDataBytes = 0;
    WGPUBindGroupLayout mFieldBGL = nullptr;
    WGPUBindGroup mFieldBG = nullptr;
    WGPUBindGroupLayout mSampleBGL = nullptr, mOverBGL = nullptr;
    WGPURenderPipeline mSamplePipe = nullptr;
    WGPUPipelineLayout mOverLayout = nullptr;
    WGPUShaderModule mModule = nullptr;
    std::map<WGPUTextureFormat, WGPURenderPipeline> mOverPipes;
};

} // namespace sexcrandr::wgpu_app
