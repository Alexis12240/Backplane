#pragma once

#include <webgpu/webgpu.h>
#include <webgpu/wgpu.h>
#if __has_include(<bp_rays.h>)
#include <bp_rays.h>
#define SEXCRANDR_RAYS 1
#endif

#include <array>
#include <cstdint>
#include <filesystem>
#include <atomic>
#include <string>
#include <functional>
#include <vector>

struct SDL_Window;

namespace sexcrandr::wgpu_app {

inline WGPUStringView wgpuStr(const char* s) {
    return WGPUStringView{s, s ? WGPU_STRLEN : 0};
}
inline WGPUStringView wgpuStr(const std::string& s) {
    return WGPUStringView{s.c_str(), s.size()};
}
// Forbid passing a temporary std::string to wgpuStr (prevents dangling WGPUStringView pointers).
WGPUStringView wgpuStr(std::string&&) = delete;

struct GpuTexture {
    WGPUTexture texture = nullptr;
    WGPUTextureView view = nullptr;
    uint32_t width = 0;
    uint32_t height = 0;
    uint32_t mipLevels = 1;
    WGPUTextureFormat format = WGPUTextureFormat_RGBA8Unorm;

    void release() {
        if (view) { wgpuTextureViewRelease(view); view = nullptr; }
        if (texture) { wgpuTextureDestroy(texture); wgpuTextureRelease(texture); texture = nullptr; }
    }
};

// One step on the way to a picture, with the seconds since the last one. Said only with `BACKPLANE_STUDIO_TIMING`.
void sayStep(const char* what);

class WgpuContext {
  public:
    ~WgpuContext() { shutdown(); }

    bool init(SDL_Window* window, int width, int height, bool headless);
    void resizeSurface(int width, int height);
    void shutdown();

    WGPUShaderModule createShaderModule(const std::string& wgslSource, const char* label = nullptr) const;
    // `pre`: files of their own that go in front of it, for what more than one shader calls.
    WGPUShaderModule loadShaderFile(const std::filesystem::path& path, const std::vector<std::filesystem::path>& pre = {}) const;

    // Upload RGBA8 texture with full mipmap chain (box-filtered in linear space for sRGB textures).
    GpuTexture createTextureRGBA8(const uint8_t* rgba, uint32_t w, uint32_t h, bool srgb,
                                  bool genMips = true, const char* label = nullptr) const;
    GpuTexture loadPngTexture(const std::filesystem::path& path, bool srgb, bool genMips = true) const;
    // Load Radiance .hdr equirectangular panorama as RGBA16Float (fallback 1x1 black if missing).
    GpuTexture loadHdrTexture(const std::filesystem::path& path, std::vector<float>* pixels = nullptr) const;
    GpuTexture createSolidTexture(uint8_t r, uint8_t g, uint8_t b, uint8_t a, bool srgb = false) const;

    GpuTexture createRenderTarget(uint32_t w, uint32_t h, WGPUTextureFormat fmt,
                                  WGPUTextureUsage extraUsage = 0, const char* label = nullptr) const;

    WGPUBuffer createBuffer(const void* data, size_t sizeBytes, WGPUBufferUsage usage,
                            const char* label = nullptr) const;

    // Synchronous GPU readback helpers (for headless PNG export & OIDN denoising)
    // `screen`: opaque and in a window's order of bytes, BGRA.
    std::vector<uint8_t> readTextureRGBA8(WGPUTexture tex, uint32_t w, uint32_t h, std::vector<uint8_t> memory = {}) const; // in `memory`, where that is given
    std::vector<float> readTextureRGBA32F(WGPUTexture tex, uint32_t w, uint32_t h) const;

    // Optional Intel OIDN denoise on linear RGB32F beauty (+ optional albedo & normal AOVs).
    static bool denoiseOidn(std::vector<float>& beautyRgb, const std::vector<float>* albedoRgb,
                            const std::vector<float>* normalRgb, uint32_t w, uint32_t h,
                            const std::atomic<bool>* stop = nullptr);

    // The same for a picture of a film, from textures of RGBA32Float (its light, the surfaces' colours, their normals) into one of
    // RGBA16Float: nothing is turned into another format on the way. `finest` takes four times as long as without.
    bool denoiseInto(const std::array<WGPUTexture, 3>& from, WGPUTexture to, uint32_t w, uint32_t h, bool finest) const;

    // Shows `see` the bytes of these textures and how many a row of each has, without another copy. False when they could not be read.
    bool look(const std::vector<const GpuTexture*>& at, const std::function<void(const uint8_t* const*, const size_t*)>& see) const;

    WGPUInstance instance = nullptr;
    WGPUAdapter adapter = nullptr;
    WGPUDevice device = nullptr;
    bool software = false; // no card: the shaders run on the processor
    bool rays = false; // the card finds what a ray meets by itself (bp_rays.h)
    WGPUQueue queue = nullptr;
    WGPUSurface surface = nullptr;
    WGPUTextureFormat surfaceFormat = WGPUTextureFormat_BGRA8Unorm;
    uint32_t surfaceWidth = 0;
    uint32_t surfaceHeight = 0;
    std::string adapterName;

  private:
    mutable WGPUBuffer mReadback = nullptr; // kept between the pictures of a session: making one this large each time costs as much as reading it
    mutable size_t mReadbackBytes = 0;
    mutable WGPUBuffer mGrainy = nullptr; // the same of denoiseInto
    mutable size_t mGrainyBytes = 0;
    mutable WGPUBuffer mLooked = nullptr; // and of look
    mutable size_t mLookedBytes = 0;
};

#ifdef __APPLE__
void* createMetalLayerForSDLWindow(SDL_Window* window);
#endif

// Fetches the pictures of a film from the card while the next is drawn, so that the card never waits for the one before to get here.
class Fetched {
  public:
    ~Fetched() { forget(); }
    void begin(const WgpuContext& ctx, WGPUTexture from, uint32_t w, uint32_t h);
    size_t waiting() const { return mWaiting; }
    // The oldest of them, RGBA from the top row down, into `to`; empty where it could not be had.
    void take(const WgpuContext& ctx, std::vector<uint8_t>& to);
    void forget();

  private:
    static constexpr size_t kMost = 2;
    struct Slot {
        WGPUBuffer buffer = nullptr;
        size_t bytes = 0;
        uint32_t w = 0, h = 0;
        WGPUSubmissionIndex turn = 0;
        bool done = false, ok = false;
    } mSlots[kMost];
    size_t mFirst = 0, mWaiting = 0;
    WGPUDevice mDevice = nullptr;
};

} // namespace sexcrandr::wgpu_app
