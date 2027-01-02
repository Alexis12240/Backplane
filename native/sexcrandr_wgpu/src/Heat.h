#pragma once

#include "SceneConfig.h"
#include "VecMath.h"
#include "WgpuContext.h"

#include <algorithm>
#include <array>
#include <cmath>
#include <filesystem>
#include <map>
#include <string>
#include <vector>

namespace sexcrandr::wgpu_app {

// What a lamp's data sheet says of it at its full current: the light along its axis, the angle across which there is at least half of that,
// and the wavelength its colour is that of. 0 where it is not known.
struct LampRating { float mcd = 0, deg = 0, nm = 0; };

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
    // `way` runs evenly along the film (0..1). Most of the warming is early, so its time is the square; a circuit's runs on evenly.
    double seconds(float way) const { return (copper ? double(way) : double(way) * way) * at.back(); }
    float played(double seconds) const;

    float ambient = 25.0f, high = 100.0f;
    float x0 = 0.0f, y0 = 0.0f, pitch = 1.0f, scale = 1.0f;
    uint32_t nx = 0, ny = 0;
    std::vector<float> shades;    // display sRGB, rgb after rgb
    std::vector<double> at;       // seconds
    std::vector<uint16_t> faces;  // instant by instant, the front's cells and then the back's
    std::map<std::string, Part> parts;
    std::vector<Limit> limits;    // the parts that pass their limit, in order

    // A circuit at work instead (`mgmt.power.run`): the volts or the current of the copper at each instant.
    bool copper = false;
    std::vector<uint8_t> steps;   // instant by instant, face by face: one more than the step of the scale, 0 where nothing of it runs
    std::map<std::string, int> says;                  // as CopperMap has it
    std::map<std::string, std::vector<float>> lights; // how bright each lamp is at each instant, 0 to 1
    std::map<std::string, LampRating> rated;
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
    enum Says : int { Nothing = 0, Named = 1, Past = 2, Fault = 3, Safe = 6 }; // (4 to 5 is how bright a lamp is, field.wgsl)
    std::map<std::string, int> says;
    std::map<std::string, float> lights; // how bright each lamp is, 0 to 1
    std::map<std::string, LampRating> rated;

    // A circuit worked by hand while it runs (`mgmt.power.live`): the cells say whose they are, and the volts come after.
    std::vector<uint8_t> whose;     // one more than the net's place in `nets`, 0 for none
    std::vector<std::string> nets;
    std::vector<float> ways;        // each net's place on the scale
    float low = 0.0f, high = 1.0f;  // the volts at its two ends
    std::vector<std::string> acts;  // the parts a hand works
    // A display that shows what a program draws on it: the corner its picture begins at and its two sides, mm on the board.
    struct Screen {
        std::array<float, 2> at{}, across{}, down{};
        bool back = false;
        uint32_t wide = 0, tall = 0;   // dots; the width is a multiple of 16
        float level = 0.0f;            // how bright its dots are, 0 to 1
        bool fresh = false;            // another picture than the last one drawn
        std::vector<uint8_t> dots;     // row after row, eight to a byte, the leftmost the highest bit; none: it is dark
    };
    std::map<std::string, Screen> screens;
    // What the circuit does now: `{nets: {NAME: volts}, lights: {REF: 0..1}, screens: {REF: {dots, level}}}`. False: nothing an eye would see has changed.
    bool now(const Json& said);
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

    bool active() const { return mNow.any() || mWas.any(); }
    std::map<std::string, float> lit() const; // how bright each lamp is now, 0 to 1
    void show(HeatFilm film) { hide(); mNow.film = std::move(film); mNow.warms = true; }
    void show(CopperMap map) { hide(); mNow.copper = std::move(map); }
    // What was shown goes, at once or as slowly as `setFade` said.
    void hide();
    // How long one takes to give way to the next, seconds. A picture made on its own has no time, and changes at once.
    void setFade(float seconds) { mFade = std::min(5.0f, std::max(0.0f, seconds)); }
    bool fading() const { return mOver < 1.0f; }
    // A frame has passed. A slow machine takes longer over a change rather than jump through it.
    void pass(float seconds);
    // How much of the surfaces' own colour the simulation's has taken over, 0 to 1.
    void setBlend(float blend) { mBlend = std::min(1.0f, std::max(0.0f, blend)); }
    bool warms() const { return mNow.warms; } // over time, which a map does not
    float way() const { return mNow.way; }
    void setWay(float way) { mNow.way = std::min(1.0f, std::max(0.0f, way)); mFresh = false; }
    // The parts a hand works in what is shown, and what their circuit does now.
    void setSeconds(double s) { if (warms() && !mNow.film.at.empty()) setWay(float(std::sqrt(std::max(0.0, s) / std::max(1e-6, mNow.film.at.back())))); } // as HeatFilm::seconds has it
    bool works() const { return !mNow.copper.acts.empty(); }
    bool worked(const std::string& ref) const { const auto& a = mNow.copper.acts; return std::find(a.begin(), a.end(), ref) != a.end(); }
    bool now(const Json& said) { if (!mNow.copper.now(said)) return false; mFresh = false; return true; }
    // The displays with another picture since this was last asked, each its corner and two sides, mm on the board.
    std::vector<std::array<float, 6>> newPictures();
    void setSmoke(bool on) { mSmoke = on; }
    void sceneChanged() { mNow.placed = mWas.placed = false; }
    // The clear body of a lamp, in the scene's metres, for the parts that have one: its light comes from within (lamps.wgsl).
    struct Lens {
        Vec3 lo{1e9f, 1e9f, 1e9f}, hi{-1e9f, -1e9f, -1e9f};
        std::array<float, 3> color{1, 1, 1};
        float scatter = 2.0f; // mm between two scatters
        Vec3 toward{0, 1, 0}; // where it shines
        bool domed = false;   // a bullet along that way, and not a flat one
    };
    void setLenses(std::map<std::string, Lens> lenses) { mLenses = std::move(lenses); sceneChanged(); mFresh = false; }
    const std::map<std::string, Lens>& lenses() const { return mLenses; }
    WGPUBuffer lamps(const WgpuContext& ctx) { mapGroup(ctx); return mLamps; }
    WGPUBuffer fields() const { return mFieldUbo; }
    WGPUBuffer fieldAt() const { return mData; }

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
    // One simulation: a film or a map, and where the parts stand in it.
    struct Told {
        HeatFilm film;
        CopperMap copper;
        bool warms = false, placed = false;
        float way = 1.0f;
        std::vector<const HeatFilm::Part*> rows;
        std::vector<const float*> bright; // of a circuit worked by hand, in the same way
        std::vector<bool> lensed;         // of either: it has a lens
        float level(const std::string& ref) const; // how bright the lamp is now, 0 to 1
        std::vector<const std::vector<float>*> lamps; // of a circuit's film, by their number in the grid
        uint32_t gridW = 1, gridH = 1;
        std::vector<float> grid; // which row (of copper: what the map says of the part) stands over each spot, on the front and then on the back; -1 for none
        bool any() const { return warms || copper.nx; }
        void place(const sexcrandr::SceneManifest& scene, const std::map<std::string, Lens>& lenses);
        // The part grid over `wide` by `high` mm from (x0, y0): what `row` says of the part that stands over each spot.
        template <class Row> void standOver(const sexcrandr::SceneManifest& scene, float x0, float y0, float wide, float high, Row&& row);
    };
    void writeLamps(const WgpuContext& ctx, const Mat4& assembly, float over);
    std::map<std::string, Lens> mLenses;
    WGPUBuffer mLamps = nullptr;
    bool mLampsLit = false;
    bool smokes() const { return mNow.warms && mSmoke && !mNow.film.limits.empty(); }

    Told mNow, mWas; // the one shown, and the one it takes the place of
    float mFade = 0.0f, mOver = 1.0f; // seconds a change takes; how far this one is
    bool mSmoke = true, mFresh = false;
    float mBlend = 1.0f;
    uint32_t mWidth = 0, mHeight = 0;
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
