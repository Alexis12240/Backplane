#define STB_IMAGE_IMPLEMENTATION
#include <stb_image.h>
#define STB_IMAGE_WRITE_IMPLEMENTATION
#include <stb_image_write.h>

#include "WgpuContext.h"

#ifdef SEXCRANDR_HAS_OIDN
#include <OpenImageDenoise/oidn.hpp>
#endif

#if defined(SEXCRANDR_RAYS) && defined(__linux__)
#include <sys/mman.h>
#include <sys/stat.h>
#include <unistd.h>
#endif

#include <SDL.h>
#include <SDL_syswm.h>
#ifdef None
#undef None
#endif
#ifdef Success
#undef Success
#endif

#include <algorithm>
#include <array>
#include <atomic>
#include <chrono>
#include <cmath>
#include <cstdlib>
#include <cstring>
#include <fstream>
#include <iostream>
#include <mutex>
#include <sstream>
#include <stdexcept>

namespace sexcrandr::wgpu_app {

namespace {

inline float srgbByteToLin(uint8_t u) {
    float c = u / 255.0f;
    return c <= 0.04045f ? c / 12.92f : std::pow((c + 0.055f) / 1.055f, 2.4f);
}

inline uint8_t linToSrgbByte(float c) {
    c = std::clamp(c, 0.0f, 1.0f);
    float s = c <= 0.0031308f ? c * 12.92f : 1.055f * std::pow(c, 1.0f / 2.4f) - 0.055f;
    return static_cast<uint8_t>(std::clamp(std::lround(s * 255.0f), 0L, 255L));
}

// IEEE-754 float32 -> float16 conversion for RGBA16Float HDR uploads
uint16_t floatToHalf(float value) {
    uint32_t bits = 0;
    std::memcpy(&bits, &value, 4);
    uint32_t sign = (bits >> 16) & 0x8000u;
    int32_t exp = static_cast<int32_t>((bits >> 23) & 0xFFu) - 127 + 15;
    uint32_t mant = bits & 0x007FFFFFu;
    if (exp <= 0) {
        if (exp < -10) return static_cast<uint16_t>(sign);
        mant |= 0x00800000u;
        uint32_t shift = static_cast<uint32_t>(14 - exp);
        return static_cast<uint16_t>(sign | (mant >> shift));
    }
    if (exp >= 31) return static_cast<uint16_t>(sign | 0x7BFFu); // clamp finite max (65504)
    return static_cast<uint16_t>(sign | (static_cast<uint32_t>(exp) << 10) | (mant >> 13));
}

void onUncapturedError(WGPUDevice const*, WGPUErrorType type, WGPUStringView message, void*, void*) {
    std::cerr << "[wgpu ERROR type=" << static_cast<int>(type) << "] "
              << std::string_view(message.data ? message.data : "", message.length) << "\n";
}

std::atomic<bool> gClosing{false}; // the device is being given back by this program itself

void onDeviceLost(WGPUDevice const*, WGPUDeviceLostReason reason, WGPUStringView message, void*, void*) {
    if (reason != WGPUDeviceLostReason_Destroyed) {
        std::cerr << "[wgpu DEVICE LOST reason=" << static_cast<int>(reason) << "] "
                  << std::string_view(message.data ? message.data : "", message.length) << std::endl;
    }
    // The card went away under us (its driver was updated or reset, or it was unplugged). Nothing is drawn again from here, and whoever started
    // this program would go on showing the last picture: ending tells it, and it can start another on a card that works.
    if (reason == WGPUDeviceLostReason_Unknown && !gClosing) std::_Exit(3);
}

WGPUSurface createSurfaceFromSDL(WGPUInstance instance, SDL_Window* window) {
    if (!window) return nullptr;
#ifdef __APPLE__
    void* layer = createMetalLayerForSDLWindow(window);
    WGPUSurfaceSourceMetalLayer metalSrc{};
    metalSrc.chain.sType = WGPUSType_SurfaceSourceMetalLayer;
    metalSrc.layer = layer;
    WGPUSurfaceDescriptor desc{};
    desc.nextInChain = &metalSrc.chain;
    return wgpuInstanceCreateSurface(instance, &desc);
#else
    SDL_SysWMinfo wm{};
    SDL_VERSION(&wm.version);
    if (!SDL_GetWindowWMInfo(window, &wm)) {
        throw std::runtime_error(std::string("SDL_GetWindowWMInfo failed: ") + SDL_GetError());
    }
#ifdef _WIN32
    WGPUSurfaceSourceWindowsHWND winSrc{};
    winSrc.chain.sType = WGPUSType_SurfaceSourceWindowsHWND;
    winSrc.hinstance = wm.info.win.hinstance;
    winSrc.hwnd = wm.info.win.window;
    WGPUSurfaceDescriptor desc{};
    desc.nextInChain = &winSrc.chain;
    return wgpuInstanceCreateSurface(instance, &desc);
#else
    if (wm.subsystem == SDL_SYSWM_WAYLAND) {
        WGPUSurfaceSourceWaylandSurface wlSrc{};
        wlSrc.chain.sType = WGPUSType_SurfaceSourceWaylandSurface;
        wlSrc.display = wm.info.wl.display;
        wlSrc.surface = wm.info.wl.surface;
        WGPUSurfaceDescriptor desc{};
        desc.nextInChain = &wlSrc.chain;
        return wgpuInstanceCreateSurface(instance, &desc);
    }
    WGPUSurfaceSourceXlibWindow x11Src{};
    x11Src.chain.sType = WGPUSType_SurfaceSourceXlibWindow;
    x11Src.display = wm.info.x11.display;
    x11Src.window = static_cast<uint64_t>(wm.info.x11.window);
    WGPUSurfaceDescriptor desc{};
    desc.nextInChain = &x11Src.chain;
    return wgpuInstanceCreateSurface(instance, &desc);
#endif
#endif
}

#ifdef _WIN32
// The full path, in UTF-8, of a file in the program's own folder; empty when it is not there.
std::string besideProgram(const wchar_t* name) {
    std::wstring path(32768, L'\0');
    const DWORD n = GetModuleFileNameW(nullptr, path.data(), static_cast<DWORD>(path.size()));
    if (n == 0 || n >= path.size()) return {};
    path.resize(path.find_last_of(L"\\/", n) + 1);
    path += name;
    if (GetFileAttributesW(path.c_str()) == INVALID_FILE_ATTRIBUTES) return {};
    const int size = WideCharToMultiByte(CP_UTF8, 0, path.data(), static_cast<int>(path.size()), nullptr, 0, nullptr, nullptr);
    std::string out(static_cast<size_t>(size), '\0');
    WideCharToMultiByte(CP_UTF8, 0, path.data(), static_cast<int>(path.size()), out.data(), size, nullptr, nullptr);
    return out;
}
#endif

} // namespace

void sayStep(const char* what) {
    static const bool said = std::getenv("BACKPLANE_STUDIO_TIMING") != nullptr;
    if (!said) return;
    using Clock = std::chrono::steady_clock;
    static auto last = Clock::now();
    const auto now = Clock::now();
    std::cout << "step " << what << ' ' << std::chrono::duration<double>(now - last).count() << " s" << std::endl;
    last = now;
}

bool WgpuContext::init(SDL_Window* window, int width, int height, bool headless) {
    WGPUInstanceDescriptor instDesc{};
#ifdef _WIN32
    // Direct3D 12's own shader compiler (FXC) takes many seconds over the path tracer. DXC is quick, and is used where its library is beside the program.
    WGPUInstanceExtras extras{};
    const std::string dxc = besideProgram(L"dxcompiler.dll");
    if (!dxc.empty()) {
        extras.chain.sType = static_cast<WGPUSType>(WGPUSType_InstanceExtras);
        extras.dx12ShaderCompiler = WGPUDx12Compiler_Dxc;
        extras.dxcPath = {dxc.data(), dxc.size()};
        extras.dxcMaxShaderModel = WGPUDxcMaxShaderModel_V6_5;
        instDesc.nextInChain = &extras.chain;
    }
    // Direct3D 12 and OpenGL take their time to wake each card up too, and a card with Vulkan is used through it: they are asked when there is none.
    extras.chain.sType = static_cast<WGPUSType>(WGPUSType_InstanceExtras);
    extras.backends = WGPUInstanceBackend_Vulkan;
    instDesc.nextInChain = &extras.chain;
#endif
    bool asking = false; // whether there is a card with Vulkan: where there is none a window can not be given to an instance that has nothing else
#ifdef _WIN32
    asking = true;
#endif
    const auto begin = [&] {
        if (surface) wgpuSurfaceRelease(surface);
        if (instance) wgpuInstanceRelease(instance);
        surface = nullptr;
        instance = wgpuCreateInstance(&instDesc);
        if (instance && !headless && window && !asking) surface = createSurfaceFromSDL(instance, window);
        return instance != nullptr;
    };
    sayStep("begun");
    if (!begin()) return false;
    sayStep("instance");

    struct AdapterWait {
        WGPUAdapter adapter = nullptr;
        bool done = false;
    };

    auto requestAdapter = [&](WGPUPowerPreference power, bool forceFallback) -> WGPUAdapter {
        AdapterWait aw;
        WGPURequestAdapterOptions opts{};
        opts.powerPreference = power;
        opts.compatibleSurface = surface;
        opts.forceFallbackAdapter = forceFallback;
#ifdef __linux__
        // Sexcrandr's WGSL shaders use textureLoad on depth textures, which wgpu's
        // OpenGL/GLSL backend rejects; always target Vulkan (hardware or lavapipe).
        opts.backendType = WGPUBackendType_Vulkan;
#endif
        WGPURequestAdapterCallbackInfo acb{};
        acb.mode = WGPUCallbackMode_AllowSpontaneous;
        acb.callback = [](WGPURequestAdapterStatus status, WGPUAdapter ad, WGPUStringView msg, void* ud1, void*) {
            auto* w = static_cast<AdapterWait*>(ud1);
            if (status == WGPURequestAdapterStatus_Success) {
                w->adapter = ad;
            } else {
                std::cerr << "[wgpu] Adapter request failed: "
                          << std::string_view(msg.data ? msg.data : "", msg.length) << "\n";
            }
            w->done = true;
        };
        acb.userdata1 = &aw;
        wgpuInstanceRequestAdapter(instance, &opts, acb);
        while (!aw.done) wgpuInstanceProcessEvents(instance);
        return aw.adapter;
    };

    const char* swEnv = std::getenv("SEXCRANDR_SOFTWARE");
    bool wantSoftware = swEnv && swEnv[0] != '\0' && std::string_view(swEnv) != "0";
    bool tree = false;
    auto requestDevice = [&](WGPUAdapter ad) -> WGPUDevice {
        WGPULimits supportedLimits{};
        wgpuAdapterGetLimits(ad, &supportedLimits);

        WGPULimits reqLimits = supportedLimits;
        // Request generous limits supported by this GPU (5+ MRT G-buffer, large BVH storage buffers)
        reqLimits.maxColorAttachments = std::min<uint32_t>(supportedLimits.maxColorAttachments, 8);
        reqLimits.maxStorageBuffersPerShaderStage = std::min<uint32_t>(supportedLimits.maxStorageBuffersPerShaderStage, 16);
        reqLimits.maxSampledTexturesPerShaderStage = std::min<uint32_t>(supportedLimits.maxSampledTexturesPerShaderStage, 16);

        // Optional native features (e.g., Float32Filterable if supported)
        std::vector<WGPUFeatureName> features;
        if (wgpuAdapterHasFeature(ad, WGPUFeatureName_Float32Filterable)) {
            features.push_back(WGPUFeatureName_Float32Filterable);
        }

#ifdef SEXCRANDR_RAYS
        // The ray tracing cores. Of a card that has them only through Direct3D 12 they are left alone: nobody has tried that here.
        // A processor has none, and its own version of them is asked for by name.
        const char* cores = std::getenv("SEXCRANDR_RAYS");
        WGPUAdapterInfo card{};
        if (wgpuAdapterGetInfo(ad, &card) == WGPUStatus_Success) {
            rays = !tree && wgpuAdapterHasFeature(ad, static_cast<WGPUFeatureName>(WGPUNativeFeature_RayQuery)) && card.backendType == WGPUBackendType_Vulkan &&
                   (cores ? *cores == '1' : card.adapterType != WGPUAdapterType_CPU);
            wgpuAdapterInfoFreeMembers(card);
        }
        if (rays) features.push_back(static_cast<WGPUFeatureName>(WGPUNativeFeature_RayQuery));
#endif

        struct DeviceWait {
            WGPUDevice device = nullptr;
            bool done = false;
        } dw;

        WGPUDeviceDescriptor devDesc{};
        devDesc.label = wgpuStr("sexcrandr_wgpu_device");
        devDesc.requiredFeatureCount = features.size();
        devDesc.requiredFeatures = features.empty() ? nullptr : features.data();
        devDesc.requiredLimits = &reqLimits;
        devDesc.deviceLostCallbackInfo.mode = WGPUCallbackMode_AllowSpontaneous;
        devDesc.deviceLostCallbackInfo.callback = onDeviceLost;
        devDesc.uncapturedErrorCallbackInfo.callback = onUncapturedError;

        WGPURequestDeviceCallbackInfo dcb{};
        dcb.mode = WGPUCallbackMode_AllowSpontaneous;
        dcb.callback = [](WGPURequestDeviceStatus status, WGPUDevice dev, WGPUStringView msg, void* ud1, void*) {
            auto* w = static_cast<DeviceWait*>(ud1);
            if (status == WGPURequestDeviceStatus_Success) {
                w->device = dev;
            } else {
                std::cerr << "[wgpu] Device request failed: "
                          << std::string_view(msg.data ? msg.data : "", msg.length) << "\n";
            }
            w->done = true;
        };
        dcb.userdata1 = &dw;
        wgpuAdapterRequestDevice(ad, &devDesc, dcb);
        while (!dw.done) wgpuInstanceProcessEvents(instance);
        return dw.device;
    };

    // The desktop app's "3D renderer" setting (BACKPLANE_SEXCRANDR_GPU=integrated): the card built into the processor first. Else the fastest one first.
    // A card that is there but gives no device (its driver is broken, or it is out of memory) is passed over for the other one, then for the processor.
    const char* gpuEnv = std::getenv("BACKPLANE_SEXCRANDR_GPU");
    const bool low = gpuEnv && std::string_view(gpuEnv) == "integrated";
    const WGPUPowerPreference first = low ? WGPUPowerPreference_LowPower : WGPUPowerPreference_HighPerformance;
    const WGPUPowerPreference second = low ? WGPUPowerPreference_HighPerformance : WGPUPowerPreference_LowPower;
    struct Try { WGPUPowerPreference power; bool software; };
    std::vector<Try> tries;
    if (!wantSoftware) { tries.push_back({first, false}); tries.push_back({second, false}); }
    tries.push_back({first, true});
#ifdef _WIN32
    // Only the card that would be taken anyway: a dedicated one, or the one of the processor where that is what was asked for.
    if (!wantSoftware) {
        adapter = requestAdapter(first, false);
        WGPUAdapterInfo found{};
        bool right = false;
        if (adapter && wgpuAdapterGetInfo(adapter, &found) == WGPUStatus_Success) {
            right = found.adapterType == (low ? WGPUAdapterType_IntegratedGPU : WGPUAdapterType_DiscreteGPU);
            wgpuAdapterInfoFreeMembers(found);
        }
        if (adapter) wgpuAdapterRelease(adapter);
        adapter = nullptr;
        if (!right) extras.backends = WGPUInstanceBackend_All;
    } else {
        extras.backends = WGPUInstanceBackend_All;
    }
    asking = false;
    if (extras.backends == WGPUInstanceBackend_All && !begin()) return false;
    if (!surface && !headless && window) surface = createSurfaceFromSDL(instance, window);
    sayStep("cards");
#endif
    const auto take = [&] {
        for (const Try& t : tries) {
            adapter = requestAdapter(t.power, t.software);
            if (!adapter) continue;
            device = requestDevice(adapter);
            if (!device && rays) { // as it was before the cores were used
                tree = true;
                device = requestDevice(adapter);
                tree = false;
            }
            if (device) return true;
            wgpuAdapterRelease(adapter);
            adapter = nullptr;
        }
        return false;
    };
    bool taken = take();
#ifdef _WIN32
    if (!taken && extras.backends != WGPUInstanceBackend_All) { // its Vulkan gives no device: perhaps another way in does
        extras.backends = WGPUInstanceBackend_All;
        taken = begin() && take();
    }
#endif
    if (!taken) return false;
    sayStep("device");

    WGPUAdapterInfo info{};
    if (wgpuAdapterGetInfo(adapter, &info) == WGPUStatus_Success) {
        if (info.device.data) adapterName.assign(info.device.data, info.device.length);
        const char* api = info.backendType == WGPUBackendType_D3D12 ? "Direct3D 12"
                          : info.backendType == WGPUBackendType_Vulkan ? "Vulkan"
                          : info.backendType == WGPUBackendType_Metal ? "Metal" : "";
        software = info.adapterType == WGPUAdapterType_CPU;
        const char* kind = info.adapterType == WGPUAdapterType_DiscreteGPU ? "dedicated"
                           : info.adapterType == WGPUAdapterType_IntegratedGPU ? "integrated"
                           : info.adapterType == WGPUAdapterType_CPU ? "cpu" : "other";
        std::cout << "[sexcrandr_wgpu] Adapter: " << adapterName;
        if (*api) std::cout << " (" << api << ")";
        if (rays) std::cout << ", ray tracing cores";
        std::cout << std::endl;
        // for the app that shows this window: what draws, tab separated (native/gpui/src/viewers/studio.rs)
        if (std::getenv("BACKPLANE_SEXCRANDR_EMBED")) {
            std::cout << "gpu " << kind << '\t' << api << '\t' << adapterName << std::endl;
#ifdef SEXCRANDR_RAYS
            std::cout << "rays " << (rays ? "on" : "off") << std::endl;
#else
            std::cout << "rays none" << std::endl; // a build without them
#endif
        }
        wgpuAdapterInfoFreeMembers(info);
    }

    queue = wgpuDeviceGetQueue(device);

    if (surface) {
        WGPUSurfaceCapabilities caps{};
        wgpuSurfaceGetCapabilities(surface, adapter, &caps);
        surfaceFormat = WGPUTextureFormat_BGRA8Unorm;
        for (size_t i = 0; i < caps.formatCount; ++i) {
            if (caps.formats[i] == WGPUTextureFormat_BGRA8Unorm || caps.formats[i] == WGPUTextureFormat_RGBA8Unorm) {
                surfaceFormat = caps.formats[i];
                break;
            }
        }
        wgpuSurfaceCapabilitiesFreeMembers(caps);
        resizeSurface(width, height);
    }
    return true;
}

void WgpuContext::resizeSurface(int width, int height) {
    if (!surface || width <= 0 || height <= 0) return;
    surfaceWidth = static_cast<uint32_t>(width);
    surfaceHeight = static_cast<uint32_t>(height);
    WGPUSurfaceConfiguration cfg{};
    cfg.device = device;
    cfg.format = surfaceFormat;
    cfg.usage = WGPUTextureUsage_RenderAttachment;
    cfg.width = surfaceWidth;
    cfg.height = surfaceHeight;
    cfg.presentMode = WGPUPresentMode_Fifo;
    cfg.alphaMode = WGPUCompositeAlphaMode_Auto;
    wgpuSurfaceConfigure(surface, &cfg);
}

// What the denoisers keep from one picture to the next. Left to the end of the program they would go after the card whose memory they have,
// and after libraries of theirs that came later than they did.
static std::mutex gKeptLock;
static std::vector<std::function<void()>> gKept;
[[maybe_unused]] static bool letGoAtTheEnd(std::function<void()> letGo) {
    std::lock_guard<std::mutex> lock(gKeptLock);
    gKept.push_back(std::move(letGo));
    return true;
}

void WgpuContext::shutdown() {
    gClosing = true;
    if (device) wgpuDevicePoll(device, true, nullptr); // the card may still be writing to what the denoisers let go
    {
        std::lock_guard<std::mutex> lock(gKeptLock);
        for (const auto& letGo : gKept) letGo(); // what comes after finds them empty, and begins again
    }
    if (surface) { wgpuSurfaceUnconfigure(surface); wgpuSurfaceRelease(surface); surface = nullptr; }
    if (mReadback) { wgpuBufferRelease(mReadback); mReadback = nullptr; mReadbackBytes = 0; }
    if (mGrainy) { wgpuBufferRelease(mGrainy); mGrainy = nullptr; mGrainyBytes = 0; }
    if (mLooked) { wgpuBufferRelease(mLooked); mLooked = nullptr; mLookedBytes = 0; }
    if (queue) { wgpuQueueRelease(queue); queue = nullptr; }
    if (device) { wgpuDeviceRelease(device); device = nullptr; }
    if (adapter) { wgpuAdapterRelease(adapter); adapter = nullptr; }
    if (instance) { wgpuInstanceRelease(instance); instance = nullptr; }
}

WGPUShaderModule WgpuContext::createShaderModule(const std::string& wgslSource, const char* label) const {
    WGPUShaderSourceWGSL wgsl{};
    wgsl.chain.sType = WGPUSType_ShaderSourceWGSL;
    wgsl.code = wgpuStr(wgslSource);
    WGPUShaderModuleDescriptor desc{};
    desc.nextInChain = &wgsl.chain;
    desc.label = wgpuStr(label);
    return wgpuDeviceCreateShaderModule(device, &desc);
}

WGPUShaderModule WgpuContext::loadShaderFile(const std::filesystem::path& path, const std::vector<std::filesystem::path>& pre) const {
    std::ifstream f(path);
    if (!f) throw std::runtime_error("Cannot open WGSL shader: " + path.string());
    std::ostringstream ss;
    for (const auto& part : pre) {
        std::ifstream q(part);
        if (!q) throw std::runtime_error("Cannot open WGSL shader: " + part.string());
        ss << q.rdbuf();
    }
    ss << f.rdbuf();
    return createShaderModule(ss.str(), path.filename().string().c_str());
}

GpuTexture WgpuContext::createTextureRGBA8(const uint8_t* rgba, uint32_t w, uint32_t h, bool srgb,
                                           bool genMips, const char* label) const {
    GpuTexture out;
    out.width = std::max(1u, w);
    out.height = std::max(1u, h);
    out.mipLevels = genMips ? (static_cast<uint32_t>(std::floor(std::log2(std::max(out.width, out.height)))) + 1u) : 1u;
    out.format = srgb ? WGPUTextureFormat_RGBA8UnormSrgb : WGPUTextureFormat_RGBA8Unorm;

    WGPUTextureDescriptor td{};
    td.label = wgpuStr(label);
    td.dimension = WGPUTextureDimension_2D;
    td.size = {out.width, out.height, 1};
    td.mipLevelCount = out.mipLevels;
    td.sampleCount = 1;
    td.format = out.format;
    td.usage = WGPUTextureUsage_TextureBinding | WGPUTextureUsage_CopyDst | WGPUTextureUsage_CopySrc;
    out.texture = wgpuDeviceCreateTexture(device, &td);

    // Encode the 2x2 box average in linear light. Avoid 15 pow calls per
    // output texel on large sRGB atlases. Quantize only at the final lookup.
    static const auto decode = [] {
        std::array<float, 256> lut{};
        for (size_t i = 0; i < lut.size(); ++i) lut[i] = srgbByteToLin(i);
        return lut;
    }();
    static const auto encode = [] {
        std::array<uint8_t, 65536> lut{};
        for (size_t i = 0; i < lut.size(); ++i) lut[i] = linToSrgbByte(i / 65535.0f);
        return lut;
    }();
    std::vector<uint8_t> mipPixels;
    const uint8_t* cur = rgba;
    uint32_t cw = out.width, ch = out.height;
    for (uint32_t mip = 0; mip < out.mipLevels; ++mip) {
        WGPUTexelCopyTextureInfo dst{};
        dst.texture = out.texture;
        dst.mipLevel = mip;
        dst.aspect = WGPUTextureAspect_All;
        WGPUTexelCopyBufferLayout layout{};
        layout.bytesPerRow = cw * 4;
        layout.rowsPerImage = ch;
        WGPUExtent3D ext{cw, ch, 1};
        wgpuQueueWriteTexture(queue, &dst, cur, size_t(cw) * ch * 4, &layout, &ext);

        if (mip + 1 < out.mipLevels) {
            uint32_t nw = std::max(1u, cw / 2);
            uint32_t nh = std::max(1u, ch / 2);
            std::vector<uint8_t> next(static_cast<size_t>(nw) * nh * 4);
            for (uint32_t y = 0; y < nh; ++y) {
                for (uint32_t x = 0; x < nw; ++x) {
                    uint32_t sx0 = std::min(cw - 1, x * 2);
                    uint32_t sx1 = std::min(cw - 1, x * 2 + 1);
                    uint32_t sy0 = std::min(ch - 1, y * 2);
                    uint32_t sy1 = std::min(ch - 1, y * 2 + 1);
                    const uint8_t* p00 = &cur[(sy0 * cw + sx0) * 4];
                    const uint8_t* p10 = &cur[(sy0 * cw + sx1) * 4];
                    const uint8_t* p01 = &cur[(sy1 * cw + sx0) * 4];
                    const uint8_t* p11 = &cur[(sy1 * cw + sx1) * 4];
                    uint8_t* d = &next[(y * nw + x) * 4];
                    if (srgb) {
                        for (int c = 0; c < 3; ++c) {
                            float avg = 0.25f * (decode[p00[c]] + decode[p10[c]] +
                                                 decode[p01[c]] + decode[p11[c]]);
                            d[c] = encode[static_cast<unsigned>(avg * 65535.0f + 0.5f)];
                        }
                        d[3] = static_cast<uint8_t>((int(p00[3]) + p10[3] + p01[3] + p11[3] + 2) >> 2);
                    } else {
                        for (int c = 0; c < 4; ++c) {
                            d[c] = static_cast<uint8_t>((int(p00[c]) + p10[c] + p01[c] + p11[c] + 2) >> 2);
                        }
                    }
                }
            }
            mipPixels.swap(next);
            cur = mipPixels.data();
            cw = nw; ch = nh;
        }
    }

    WGPUTextureViewDescriptor tvd{};
    tvd.format = out.format;
    tvd.dimension = WGPUTextureViewDimension_2D;
    tvd.baseMipLevel = 0;
    tvd.mipLevelCount = out.mipLevels;
    tvd.baseArrayLayer = 0;
    tvd.arrayLayerCount = 1;
    tvd.aspect = WGPUTextureAspect_All;
    out.view = wgpuTextureCreateView(out.texture, &tvd);
    return out;
}

GpuTexture WgpuContext::loadPngTexture(const std::filesystem::path& path, bool srgb, bool genMips) const {
    if (!std::filesystem::is_regular_file(path)) {
        return createSolidTexture(255, 255, 255, 255, srgb);
    }
    int w = 0, h = 0, ch = 0;
    stbi_uc* pixels = stbi_load(path.string().c_str(), &w, &h, &ch, 4);
    if (!pixels) {
        return createSolidTexture(255, 255, 255, 255, srgb);
    }
    GpuTexture t = createTextureRGBA8(pixels, static_cast<uint32_t>(w), static_cast<uint32_t>(h),
                                      srgb, genMips, path.filename().string().c_str());
    stbi_image_free(pixels);
    return t;
}

GpuTexture WgpuContext::loadHdrTexture(const std::filesystem::path& path, std::vector<float>* pixels) const {
    GpuTexture out;
    int w = 0, h = 0, ch = 0;
    float* data = std::filesystem::is_regular_file(path) ? stbi_loadf(path.string().c_str(), &w, &h, &ch, 4) : nullptr;
    if (!data || w <= 0 || h <= 0) {
        if (data) stbi_image_free(data);
        out.width = 1; out.height = 1; out.mipLevels = 1;
        out.format = WGPUTextureFormat_RGBA16Float;
        WGPUTextureDescriptor td{};
        td.dimension = WGPUTextureDimension_2D;
        td.size = {1, 1, 1};
        td.mipLevelCount = 1;
        td.sampleCount = 1;
        td.format = out.format;
        td.usage = WGPUTextureUsage_TextureBinding | WGPUTextureUsage_CopyDst | WGPUTextureUsage_CopySrc;
        out.texture = wgpuDeviceCreateTexture(device, &td);
        uint16_t zero[4] = {0, 0, 0, floatToHalf(1.0f)};
        WGPUTexelCopyTextureInfo dst{}; dst.texture = out.texture; dst.aspect = WGPUTextureAspect_All;
        WGPUTexelCopyBufferLayout layout{}; layout.bytesPerRow = 8; layout.rowsPerImage = 1;
        WGPUExtent3D ext{1, 1, 1};
        wgpuQueueWriteTexture(queue, &dst, zero, sizeof(zero), &layout, &ext);
        out.view = wgpuTextureCreateView(out.texture, nullptr);
        return out;
    }

    out.width = static_cast<uint32_t>(w);
    out.height = static_cast<uint32_t>(h);
    out.mipLevels = static_cast<uint32_t>(std::floor(std::log2(std::max(out.width, out.height)))) + 1u;
    out.format = WGPUTextureFormat_RGBA16Float;

    const std::string hdrLabel = path.filename().string();
    WGPUTextureDescriptor td{};
    td.label = wgpuStr(hdrLabel);
    td.dimension = WGPUTextureDimension_2D;
    td.size = {out.width, out.height, 1};
    td.mipLevelCount = out.mipLevels;
    td.sampleCount = 1;
    td.format = out.format;
    td.usage = WGPUTextureUsage_TextureBinding | WGPUTextureUsage_CopyDst | WGPUTextureUsage_CopySrc;
    out.texture = wgpuDeviceCreateTexture(device, &td);

    std::vector<float> cur(data, data + static_cast<size_t>(w) * h * 4);
    stbi_image_free(data);
    if (pixels) *pixels = cur;
    uint32_t cw = out.width, chH = out.height;
    for (uint32_t mip = 0; mip < out.mipLevels; ++mip) {
        std::vector<uint16_t> halfBuf(cur.size());
        for (size_t i = 0; i < cur.size(); ++i) halfBuf[i] = floatToHalf(cur[i]);
        WGPUTexelCopyTextureInfo dst{}; dst.texture = out.texture; dst.mipLevel = mip; dst.aspect = WGPUTextureAspect_All;
        WGPUTexelCopyBufferLayout layout{}; layout.bytesPerRow = cw * 8; layout.rowsPerImage = chH;
        WGPUExtent3D ext{cw, chH, 1};
        wgpuQueueWriteTexture(queue, &dst, halfBuf.data(), halfBuf.size() * 2, &layout, &ext);
        if (mip + 1 < out.mipLevels) {
            uint32_t nw = std::max(1u, cw / 2);
            uint32_t nh = std::max(1u, chH / 2);
            std::vector<float> next(static_cast<size_t>(nw) * nh * 4);
            for (uint32_t y = 0; y < nh; ++y) {
                for (uint32_t x = 0; x < nw; ++x) {
                    uint32_t sx0 = std::min(cw - 1, x * 2), sx1 = std::min(cw - 1, x * 2 + 1);
                    uint32_t sy0 = std::min(chH - 1, y * 2), sy1 = std::min(chH - 1, y * 2 + 1);
                    const float* p00 = &cur[(sy0 * cw + sx0) * 4];
                    const float* p10 = &cur[(sy0 * cw + sx1) * 4];
                    const float* p01 = &cur[(sy1 * cw + sx0) * 4];
                    const float* p11 = &cur[(sy1 * cw + sx1) * 4];
                    float* d = &next[(y * nw + x) * 4];
                    for (int c = 0; c < 4; ++c) d[c] = 0.25f * (p00[c] + p10[c] + p01[c] + p11[c]);
                }
            }
            cur.swap(next);
            cw = nw; chH = nh;
        }
    }
    out.view = wgpuTextureCreateView(out.texture, nullptr);
    return out;
}

GpuTexture WgpuContext::createSolidTexture(uint8_t r, uint8_t g, uint8_t b, uint8_t a, bool srgb) const {
    uint8_t px[4] = {r, g, b, a};
    return createTextureRGBA8(px, 1, 1, srgb, false, "solid");
}

GpuTexture WgpuContext::createRenderTarget(uint32_t w, uint32_t h, WGPUTextureFormat fmt,
                                           WGPUTextureUsage extraUsage, const char* label) const {
    GpuTexture out;
    out.width = std::max(1u, w);
    out.height = std::max(1u, h);
    out.mipLevels = 1;
    out.format = fmt;
    WGPUTextureDescriptor td{};
    td.label = wgpuStr(label);
    td.dimension = WGPUTextureDimension_2D;
    td.size = {out.width, out.height, 1};
    td.mipLevelCount = 1;
    td.sampleCount = 1;
    td.format = fmt;
    td.usage = WGPUTextureUsage_RenderAttachment | WGPUTextureUsage_TextureBinding | extraUsage;
    out.texture = wgpuDeviceCreateTexture(device, &td);
    out.view = wgpuTextureCreateView(out.texture, nullptr);
    return out;
}

WGPUBuffer WgpuContext::createBuffer(const void* data, size_t sizeBytes, WGPUBufferUsage usage,
                                     const char* label) const {
    size_t aligned = (std::max<size_t>(sizeBytes, 16) + 15) & ~size_t(15);
    WGPUBufferDescriptor bd{};
    bd.label = wgpuStr(label);
    bd.size = aligned;
    bd.usage = usage | (data ? WGPUBufferUsage_CopyDst : 0);
    WGPUBuffer buf = wgpuDeviceCreateBuffer(device, &bd);
    if (data && sizeBytes > 0) {
        if ((sizeBytes & 3) == 0) {
            wgpuQueueWriteBuffer(queue, buf, 0, data, sizeBytes);
        } else {
            std::vector<uint8_t> tmp(aligned, 0);
            std::memcpy(tmp.data(), data, sizeBytes);
            wgpuQueueWriteBuffer(queue, buf, 0, tmp.data(), aligned);
        }
    }
    return buf;
}

void Fetched::begin(const WgpuContext& ctx, WGPUTexture from, uint32_t w, uint32_t h) {
    mDevice = ctx.device;
    Slot& s = mSlots[(mFirst + mWaiting) % kMost];
    const uint32_t pitch = (w * 4 + 255u) & ~255u;
    s.w = w;
    s.h = h;
    s.done = s.ok = false;
    if (s.bytes != size_t(pitch) * h) {
        if (s.buffer) wgpuBufferRelease(s.buffer);
        s.bytes = size_t(pitch) * h;
        WGPUBufferDescriptor bd{};
        bd.size = s.bytes;
        bd.usage = WGPUBufferUsage_CopyDst | WGPUBufferUsage_MapRead;
        s.buffer = wgpuDeviceCreateBuffer(ctx.device, &bd);
    }
    WGPUCommandEncoder enc = wgpuDeviceCreateCommandEncoder(ctx.device, nullptr);
    WGPUTexelCopyTextureInfo src{};
    src.texture = from;
    src.aspect = WGPUTextureAspect_All;
    WGPUTexelCopyBufferInfo dst{};
    dst.buffer = s.buffer;
    dst.layout = {0, pitch, h};
    const WGPUExtent3D ext{w, h, 1};
    wgpuCommandEncoderCopyTextureToBuffer(enc, &src, &dst, &ext);
    WGPUCommandBuffer cb = wgpuCommandEncoderFinish(enc, nullptr);
    s.turn = wgpuQueueSubmitForIndex(ctx.queue, 1, &cb);
    wgpuCommandBufferRelease(cb);
    wgpuCommandEncoderRelease(enc);
    WGPUBufferMapCallbackInfo how{};
    how.mode = WGPUCallbackMode_AllowSpontaneous;
    how.callback = [](WGPUMapAsyncStatus st, WGPUStringView, void* to, void*) {
        static_cast<Slot*>(to)->ok = st == WGPUMapAsyncStatus_Success;
        static_cast<Slot*>(to)->done = true;
    };
    how.userdata1 = &s;
    wgpuBufferMapAsync(s.buffer, WGPUMapMode_Read, 0, s.bytes, how);
    ++mWaiting;
}

void Fetched::take(const WgpuContext& ctx, std::vector<uint8_t>& to) {
    if (!mWaiting) { to.clear(); return; }
    Slot& s = mSlots[mFirst];
    mFirst = (mFirst + 1) % kMost;
    --mWaiting;
    while (!s.done) wgpuDevicePoll(ctx.device, true, &s.turn); // for this one only: what was sent after it goes on
    if (!s.ok) { to.clear(); return; }
    to.resize(size_t(s.w) * s.h * 4);
    const auto* mapped = static_cast<const uint8_t*>(wgpuBufferGetConstMappedRange(s.buffer, 0, s.bytes));
    for (uint32_t y = 0; y < s.h; ++y) std::memcpy(&to[size_t(y) * s.w * 4], mapped + size_t(y) * (s.bytes / s.h), s.w * 4);
    wgpuBufferUnmap(s.buffer);
}

void Fetched::forget() {
    for (; mWaiting; --mWaiting, mFirst = (mFirst + 1) % kMost)
        while (!mSlots[mFirst].done) wgpuDevicePoll(mDevice, true, nullptr);
    for (Slot& s : mSlots) {
        if (s.buffer) wgpuBufferRelease(s.buffer);
        s = {};
    }
}

std::vector<uint8_t> WgpuContext::readTextureRGBA8(WGPUTexture tex, uint32_t w, uint32_t h, std::vector<uint8_t> out) const {
    const uint32_t bytesPerRow = ((w * 4) + 255u) & ~255u;
    const size_t totalBytes = static_cast<size_t>(bytesPerRow) * h;

    if (mReadbackBytes != totalBytes) {
        if (mReadback) wgpuBufferRelease(mReadback);
        WGPUBufferDescriptor bd{};
        bd.size = totalBytes;
        bd.usage = WGPUBufferUsage_CopyDst | WGPUBufferUsage_MapRead;
        mReadback = wgpuDeviceCreateBuffer(device, &bd);
        mReadbackBytes = totalBytes;
    }
    WGPUBuffer staging = mReadback;

    WGPUCommandEncoder enc = wgpuDeviceCreateCommandEncoder(device, nullptr);
    WGPUTexelCopyTextureInfo src{}; src.texture = tex; src.aspect = WGPUTextureAspect_All;
    WGPUTexelCopyBufferInfo dst{}; dst.buffer = staging; dst.layout.bytesPerRow = bytesPerRow; dst.layout.rowsPerImage = h;
    WGPUExtent3D ext{w, h, 1};
    wgpuCommandEncoderCopyTextureToBuffer(enc, &src, &dst, &ext);
    WGPUCommandBuffer cb = wgpuCommandEncoderFinish(enc, nullptr);
    wgpuQueueSubmit(queue, 1, &cb);
    wgpuCommandBufferRelease(cb);
    wgpuCommandEncoderRelease(enc);

    struct MapWait { bool done = false; WGPUMapAsyncStatus status = WGPUMapAsyncStatus_Error; } mw;
    WGPUBufferMapCallbackInfo mcb{};
    mcb.mode = WGPUCallbackMode_AllowSpontaneous;
    mcb.callback = [](WGPUMapAsyncStatus st, WGPUStringView, void* ud1, void*) {
        auto* m = static_cast<MapWait*>(ud1);
        m->status = st;
        m->done = true;
    };
    mcb.userdata1 = &mw;
    wgpuBufferMapAsync(staging, WGPUMapMode_Read, 0, totalBytes, mcb);
    while (!mw.done) wgpuDevicePoll(device, true, nullptr);

    out.resize(static_cast<size_t>(w) * h * 4);
    if (mw.status == WGPUMapAsyncStatus_Success) {
        const auto* mapped = static_cast<const uint8_t*>(wgpuBufferGetConstMappedRange(staging, 0, totalBytes));
        for (uint32_t y = 0; y < h; ++y)
            std::memcpy(&out[static_cast<size_t>(y) * w * 4], &mapped[static_cast<size_t>(y) * bytesPerRow], w * 4);
        wgpuBufferUnmap(staging);
    }
    return out;
}

static float fromHalf(uint16_t h) {
    const int e = h >> 10 & 31;
    const float m = float(h & 1023);
    const float v = e ? std::ldexp(m + 1024.0f, e - 25) : std::ldexp(m, -24); // none here is endless
    return h & 0x8000 ? -v : v;
}

std::vector<float> WgpuContext::readTextureRGBA32F(WGPUTexture tex, uint32_t w, uint32_t h) const {
    const bool half = wgpuTextureGetFormat(tex) == WGPUTextureFormat_RGBA16Float;
    const uint32_t bytesPerRow = ((w * (half ? 8 : 16)) + 255u) & ~255u;
    const size_t totalBytes = static_cast<size_t>(bytesPerRow) * h;

    WGPUBufferDescriptor bd{};
    bd.size = totalBytes;
    bd.usage = WGPUBufferUsage_CopyDst | WGPUBufferUsage_MapRead;
    WGPUBuffer staging = wgpuDeviceCreateBuffer(device, &bd);

    WGPUCommandEncoder enc = wgpuDeviceCreateCommandEncoder(device, nullptr);
    WGPUTexelCopyTextureInfo src{}; src.texture = tex; src.aspect = WGPUTextureAspect_All;
    WGPUTexelCopyBufferInfo dst{}; dst.buffer = staging; dst.layout.bytesPerRow = bytesPerRow; dst.layout.rowsPerImage = h;
    WGPUExtent3D ext{w, h, 1};
    wgpuCommandEncoderCopyTextureToBuffer(enc, &src, &dst, &ext);
    WGPUCommandBuffer cb = wgpuCommandEncoderFinish(enc, nullptr);
    wgpuQueueSubmit(queue, 1, &cb);
    wgpuCommandBufferRelease(cb);
    wgpuCommandEncoderRelease(enc);

    struct MapWait { bool done = false; WGPUMapAsyncStatus status = WGPUMapAsyncStatus_Error; } mw;
    WGPUBufferMapCallbackInfo mcb{};
    mcb.mode = WGPUCallbackMode_AllowSpontaneous;
    mcb.callback = [](WGPUMapAsyncStatus st, WGPUStringView, void* ud1, void*) {
        auto* m = static_cast<MapWait*>(ud1);
        m->status = st;
        m->done = true;
    };
    mcb.userdata1 = &mw;
    wgpuBufferMapAsync(staging, WGPUMapMode_Read, 0, totalBytes, mcb);
    while (!mw.done) wgpuDevicePoll(device, true, nullptr);

    std::vector<float> out;
    if (mw.status == WGPUMapAsyncStatus_Success) {
        out.resize(static_cast<size_t>(w) * h * 4);
        const auto* mapped = static_cast<const uint8_t*>(wgpuBufferGetConstMappedRange(staging, 0, totalBytes));
        for (uint32_t y = 0; y < h; ++y) {
            float* to = &out[static_cast<size_t>(y) * w * 4];
            const uint8_t* row = &mapped[static_cast<size_t>(y) * bytesPerRow];
            if (half) for (size_t i = 0; i < size_t(w) * 4; ++i) to[i] = fromHalf(reinterpret_cast<const uint16_t*>(row)[i]);
            else std::memcpy(to, row, size_t(w) * 16);
        }
        wgpuBufferUnmap(staging);
    }
    wgpuBufferRelease(staging);
    return out;
}

bool WgpuContext::denoiseOidn(std::vector<float>& beautyRgb, const std::vector<float>* albedoRgb,
                              const std::vector<float>* normalRgb, uint32_t w, uint32_t h,
                              const std::atomic<bool>* stop) {
#ifdef SEXCRANDR_HAS_OIDN
#ifndef _WIN32
    setenv("HWLOC_HIDE_ERRORS", "2", 0);
#endif
    try {
        // Persist OIDN device, filter, and buffers across live viewport settles so repeat
        // Metal/CPU denoises skip kernel compilation (~60-150 ms on Apple Silicon).
        struct OidnCache {
            oidn::DeviceRef dev;
            oidn::FilterRef filter;
            oidn::BufferRef colorBuf, albBuf, nrmBuf, outBuf;
            uint32_t w = 0, h = 0;
            bool hasAlb = false, hasNrm = false;
        };
        static OidnCache cache;
        [[maybe_unused]] static const bool known = letGoAtTheEnd([] { cache = OidnCache{}; });
        static const std::atomic<bool>* asked; // read while the filter works, one at a time
        asked = stop;

        const bool wantAlb = albedoRgb && albedoRgb->size() == static_cast<size_t>(w) * h * 3;
        const bool wantNrm = normalRgb && normalRgb->size() == static_cast<size_t>(w) * h * 3;
        const size_t bytes = beautyRgb.size() * sizeof(float);

        if (!cache.dev) {
            cache.dev = oidn::newDevice(oidn::DeviceType::Default);
            cache.dev.commit();
        }
        if (!cache.filter || cache.w != w || cache.h != h || cache.hasAlb != wantAlb || cache.hasNrm != wantNrm) {
            cache.colorBuf = cache.dev.newBuffer(bytes);
            cache.outBuf = cache.dev.newBuffer(bytes);
            cache.albBuf = wantAlb ? cache.dev.newBuffer(bytes) : oidn::BufferRef();
            cache.nrmBuf = wantNrm ? cache.dev.newBuffer(bytes) : oidn::BufferRef();

            cache.filter = cache.dev.newFilter("RT");
            cache.filter.setImage("color", cache.colorBuf, oidn::Format::Float3, w, h);
            if (wantAlb) cache.filter.setImage("albedo", cache.albBuf, oidn::Format::Float3, w, h);
            if (wantNrm) cache.filter.setImage("normal", cache.nrmBuf, oidn::Format::Float3, w, h);
            cache.filter.setImage("output", cache.outBuf, oidn::Format::Float3, w, h);
            cache.filter.set("hdr", true);
            cache.filter.set("cleanAux", true);
            cache.filter.setProgressMonitorFunction([](void*, double) { return !(asked && asked->load(std::memory_order_relaxed)); });
            cache.filter.commit();
            cache.w = w; cache.h = h;
            cache.hasAlb = wantAlb; cache.hasNrm = wantNrm;
        }

        cache.colorBuf.write(0, bytes, beautyRgb.data());
        if (wantAlb) cache.albBuf.write(0, bytes, albedoRgb->data());
        if (wantNrm) cache.nrmBuf.write(0, bytes, normalRgb->data());
        cache.filter.execute();

        const char* err = nullptr;
        const auto error = cache.dev.getError(err);
        if (error == oidn::Error::Cancelled) return false;
        if (error != oidn::Error::None) {
            std::cerr << "[OIDN] Error: " << (err ? err : "unknown") << "\n";
            cache = OidnCache{};
            return false;
        }
        cache.outBuf.read(0, bytes, beautyRgb.data());
        return true;
    } catch (...) {
        return false;
    }
#else
    (void)beautyRgb; (void)albedoRgb; (void)normalRgb; (void)w; (void)h;
    return false;
#endif
}

bool WgpuContext::look(const std::vector<const GpuTexture*>& at, const std::function<void(const uint8_t* const*, const size_t*)>& see) const {
    std::vector<size_t> pitch, first;
    size_t all = 0;
    for (const auto* t : at) {
        const size_t point = t->format == WGPUTextureFormat_RGBA32Float ? 16 : t->format == WGPUTextureFormat_RGBA16Float ? 8 : 4;
        pitch.push_back((t->width * point + 255) & ~size_t(255));
        first.push_back(all);
        all += pitch.back() * t->height;
    }
    if (mLookedBytes < all) {
        if (mLooked) wgpuBufferRelease(mLooked);
        WGPUBufferDescriptor bd{};
        bd.size = all;
        bd.usage = WGPUBufferUsage_CopyDst | WGPUBufferUsage_MapRead;
        mLooked = wgpuDeviceCreateBuffer(device, &bd);
        mLookedBytes = all;
    }
    WGPUCommandEncoder enc = wgpuDeviceCreateCommandEncoder(device, nullptr);
    for (size_t i = 0; i < at.size(); ++i) {
        WGPUTexelCopyTextureInfo src{};
        src.texture = at[i]->texture;
        src.aspect = WGPUTextureAspect_All;
        WGPUTexelCopyBufferInfo dst{};
        dst.buffer = mLooked;
        dst.layout = {first[i], uint32_t(pitch[i]), at[i]->height};
        const WGPUExtent3D ext{at[i]->width, at[i]->height, 1};
        wgpuCommandEncoderCopyTextureToBuffer(enc, &src, &dst, &ext);
    }
    WGPUCommandBuffer cb = wgpuCommandEncoderFinish(enc, nullptr);
    wgpuQueueSubmit(queue, 1, &cb);
    wgpuCommandBufferRelease(cb);
    wgpuCommandEncoderRelease(enc);
    struct Wait { bool done = false, ok = false; } wait;
    WGPUBufferMapCallbackInfo info{};
    info.mode = WGPUCallbackMode_AllowSpontaneous;
    info.callback = [](WGPUMapAsyncStatus s, WGPUStringView, void* w, void*) {
        static_cast<Wait*>(w)->ok = s == WGPUMapAsyncStatus_Success;
        static_cast<Wait*>(w)->done = true;
    };
    info.userdata1 = &wait;
    wgpuBufferMapAsync(mLooked, WGPUMapMode_Read, 0, all, info);
    while (!wait.done) wgpuDevicePoll(device, true, nullptr);
    if (!wait.ok) return false;
    const auto* bytes = static_cast<const uint8_t*>(wgpuBufferGetConstMappedRange(mLooked, 0, all));
    std::vector<const uint8_t*> where;
    for (const size_t f : first) where.push_back(bytes + f);
    see(where.data(), pitch.data());
    wgpuBufferUnmap(mLooked);
    return true;
}

#ifdef SEXCRANDR_HAS_OIDN
namespace {

// Where the denoiser has the light, the albedo and the normal, one after the other: the first in whole numbers, those that guide it in halves.
struct Grainy {
    uint32_t row[3];
    size_t at[3], all;
    Grainy(uint32_t w, uint32_t h) : all(0) {
        for (int i = 0; i < 3; ++i) {
            row[i] = (w * (i ? 8 : 16) + 255u) & ~255u;
            at[i] = all;
            all += size_t(row[i]) * h;
        }
    }
    void tell(oidn::FilterRef& filter, const oidn::BufferRef& in, uint32_t w, uint32_t h) const {
        const char* names[] = {"color", "albedo", "normal"};
        for (int i = 0; i < 3; ++i) filter.setImage(names[i], in, i ? oidn::Format::Half3 : oidn::Format::Float3, w, h, at[i], i ? 8 : 16, row[i]);
    }
};

} // namespace
#endif

#if defined(SEXCRANDR_HAS_OIDN) && defined(SEXCRANDR_RAYS) && !defined(__APPLE__)
namespace {

// The denoiser at work in the card's own memory: where the library that draws and the one that cleans are on the same card, the pictures need not
// cross to the processor's memory and back, which for one of 4K is 900 MB.
class OnCard {
  public:
    bool clean(const WgpuContext& ctx, const std::array<WGPUTexture, 3>& from, WGPUTexture to, uint32_t w, uint32_t h, oidn::Quality quality) {
        if (mNot) return false;
        try {
            if (const char* why = tried(ctx, from, to, w, h, quality)) {
                std::cerr << "[sexcrandr_wgpu] Denoising by way of the processor's memory: " << why << std::endl;
                mNot = true;
            }
        } catch (...) {
            mNot = true;
        }
        if (mNot) forget();
        return !mNot;
    }

    void forget() {
        mFilter = {};
        mSame = {};
        mDev = {};
#ifndef _WIN32
        if (mSeen) munmap(mSeen, mSeenBytes);
        mSeen = nullptr;
#endif
        if (mBuffer) wgpuBufferRelease(mBuffer);
        mBuffer = nullptr;
        mWidth = mHeight = 0;
        mSure = false;
    }

  private:
    bool mNot = false, mSure = false;
    WGPUBuffer mBuffer = nullptr;
    oidn::DeviceRef mDev;
    oidn::BufferRef mSame; // mBuffer, as the denoiser has it
    oidn::FilterRef mFilter;
    uint32_t mWidth = 0, mHeight = 0;
    oidn::Quality mQuality = oidn::Quality::Default;
    void* mSeen = nullptr; // for a test without a card (SEXCRANDR_SHARED=1)
    size_t mBytes = 0, mSeenBytes = 0;

    const char* failed() {
        const char* why = nullptr;
        if (mDev.getError(why) == oidn::Error::None) return nullptr;
        std::cerr << "[OIDN] " << (why ? why : "unknown") << std::endl;
        return "the denoiser would not";
    }

    static void send(const WgpuContext& ctx, WGPUCommandEncoder enc) {
        WGPUCommandBuffer cb = wgpuCommandEncoderFinish(enc, nullptr);
        wgpuQueueSubmit(ctx.queue, 1, &cb);
        wgpuCommandBufferRelease(cb);
        wgpuCommandEncoderRelease(enc);
    }

    // Whether what the renderer has at some places of the buffer is what the denoiser has there.
    bool same(const WgpuContext& ctx, size_t at, size_t bytes) {
        constexpr size_t kPiece = 4096;
        constexpr int kPieces = 8;
        WGPUBufferDescriptor bd{};
        bd.size = kPiece * kPieces;
        bd.usage = WGPUBufferUsage_CopyDst | WGPUBufferUsage_MapRead;
        WGPUBuffer seen = wgpuDeviceCreateBuffer(ctx.device, &bd);
        WGPUCommandEncoder enc = wgpuDeviceCreateCommandEncoder(ctx.device, nullptr);
        std::vector<uint8_t> theirs(size_t(bd.size));
        for (int i = 0; i < kPieces; ++i) {
            const size_t place = at + (bytes - kPiece) / kPieces * size_t(i) / kPiece * kPiece;
            wgpuCommandEncoderCopyBufferToBuffer(enc, mBuffer, place, seen, kPiece * size_t(i), kPiece);
            mSame.read(place, kPiece, theirs.data() + kPiece * size_t(i));
        }
        send(ctx, enc);
        struct Wait { bool done = false, ok = false; } wait;
        WGPUBufferMapCallbackInfo cb{};
        cb.mode = WGPUCallbackMode_AllowSpontaneous;
        cb.callback = [](WGPUMapAsyncStatus st, WGPUStringView, void* to, void*) {
            *static_cast<Wait*>(to) = {true, st == WGPUMapAsyncStatus_Success};
        };
        cb.userdata1 = &wait;
        wgpuBufferMapAsync(seen, WGPUMapMode_Read, 0, size_t(bd.size), cb);
        while (!wait.done) wgpuDevicePoll(ctx.device, true, nullptr);
        const void* ours = wait.ok ? wgpuBufferGetConstMappedRange(seen, 0, size_t(bd.size)) : nullptr;
        const bool equal = ours && std::memcmp(ours, theirs.data(), theirs.size()) == 0;
        wgpuBufferRelease(seen);
        return equal;
    }

    // Null when it is done, or why it can not be.
    const char* tried(const WgpuContext& ctx, const std::array<WGPUTexture, 3>& from, WGPUTexture to, uint32_t w, uint32_t h, oidn::Quality quality) {
        static const char* asked = std::getenv("SEXCRANDR_SHARED");
        const bool test = asked && *asked == '1';
        if (asked && *asked == '0') return "as SEXCRANDR_SHARED says";
        if (ctx.software && !test) return "there is no card";
        const Grainy in(w, h);
        const uint32_t rowOut = (w * 8 + 255u) & ~255u;
        const size_t all = in.all, clean = size_t(rowOut) * h;
        if (w != mWidth || h != mHeight) {
            forget();
            wgpuDevicePoll(ctx.device, true, nullptr);
            constexpr size_t kWhole = size_t(2) << 20; // so that the card gives just as much as it is asked for
            mBytes = (all + clean + kWhole - 1) / kWhole * kWhole;
            intptr_t handle = 0;
            oidn::UUID card{};
            mBuffer = bpSharedCreate(ctx.device, mBytes, &handle, card.bytes);
            if (!mBuffer) return "the card shares none";
#ifdef _WIN32
            struct Close { HANDLE h; ~Close() { CloseHandle(h); } } close{reinterpret_cast<HANDLE>(handle)};
            constexpr auto kKind = oidn::ExternalMemoryTypeFlag::OpaqueWin32;
#else
            constexpr auto kKind = oidn::ExternalMemoryTypeFlag::OpaqueFD;
#endif
            mDev = test ? oidn::newDevice(oidn::DeviceType::CPU) : oidn::newDevice(card);
            if (!mDev || failed()) return "the denoiser does not know this card";
            mDev.commit();
            if (failed()) return "the denoiser does not run on this card";
#ifndef _WIN32
            if (test) {
                struct stat file{};
                fstat(int(handle), &file);
                mSeenBytes = size_t(file.st_size);
                mSeen = mmap(nullptr, mSeenBytes, PROT_READ | PROT_WRITE, MAP_SHARED, int(handle), 0);
                ::close(int(handle));
                if (mSeen == MAP_FAILED) mSeen = nullptr;
                // Mesa's own renderer begins such a file with its size and where in it the memory is.
                size_t head[2] = {};
                if (mSeen) std::memcpy(head, mSeen, sizeof head);
                if (!mSeen || head[1] + mBytes > mSeenBytes) return "the test's memory is not to be seen";
                mSame = mDev.newBuffer(static_cast<uint8_t*>(mSeen) + head[1], mBytes);
            } else
#endif
            {
                if (!(mDev.get<oidn::ExternalMemoryTypeFlags>("externalMemoryTypes") & kKind)) return "the denoiser shares none on this card";
#ifdef _WIN32
                mSame = mDev.newBuffer(kKind, close.h, nullptr, mBytes);
#else
                mSame = mDev.newBuffer(kKind, int(handle), mBytes); // which has the descriptor from here on
#endif
            }
            if (!mSame || failed()) return "the denoiser would not have the card's memory";
            std::vector<uint8_t> opaque(clean, 0);
            for (size_t i = 6; i < clean; i += 8) opaque[i + 1] = 0x3c; // the denoiser leaves the fourth number as it is
            mSame.write(all, clean, opaque.data());
            mWidth = w;
            mHeight = h;
        }
        if (!mFilter || quality != mQuality) {
            mFilter = mDev.newFilter("RT");
            in.tell(mFilter, mSame, w, h);
            mFilter.setImage("output", mSame, oidn::Format::Half3, w, h, all, 8, rowOut);
            mFilter.set("hdr", true);
            mFilter.set("cleanAux", true);
            mFilter.set("quality", quality);
            mFilter.commit();
            if (const char* why = failed()) return why;
            mQuality = quality;
        }
        const WGPUExtent3D ext{w, h, 1};
        const auto place = [&](size_t at, uint32_t pitch) {
            WGPUTexelCopyBufferInfo b{};
            b.buffer = mBuffer;
            b.layout = {at, pitch, h};
            return b;
        };
        const auto picture = [](WGPUTexture t) {
            WGPUTexelCopyTextureInfo i{};
            i.texture = t;
            i.aspect = WGPUTextureAspect_All;
            return i;
        };
        WGPUCommandEncoder enc = wgpuDeviceCreateCommandEncoder(ctx.device, nullptr);
        for (size_t i = 0; i < from.size(); ++i) {
            const auto src = picture(from[i]);
            const auto dst = place(in.at[i], in.row[i]);
            wgpuCommandEncoderCopyTextureToBuffer(enc, &src, &dst, &ext);
        }
        send(ctx, enc);
        wgpuDevicePoll(ctx.device, true, nullptr); // the denoiser begins when the card has ended
        if (!mSure && !same(ctx, 0, all)) return "what is drawn does not get to the denoiser";
        mFilter.execute();
        if (const char* why = failed()) return why;
        if (!mSure && !same(ctx, all, clean)) return "what is denoised does not come back";
        if (!mSure) std::cerr << "[sexcrandr_wgpu] Denoising in the card's own memory" << std::endl;
        mSure = true;
        enc = wgpuDeviceCreateCommandEncoder(ctx.device, nullptr);
        const auto src = place(all, rowOut);
        const auto dst = picture(to);
        wgpuCommandEncoderCopyBufferToTexture(enc, &src, &dst, &ext);
        send(ctx, enc);
        return nullptr;
    }
};

} // namespace
#endif

bool WgpuContext::denoiseInto(const std::array<WGPUTexture, 3>& from, WGPUTexture to, uint32_t w, uint32_t h) const {
#ifdef SEXCRANDR_HAS_OIDN
#ifndef _WIN32
    setenv("HWLOC_HIDE_ERRORS", "2", 0);
#endif
    // The higher ones take twice as long and longer, for a picture of a film that is no nearer to one traced for long.
    const auto quality = oidn::Quality::Fast;
#if defined(SEXCRANDR_RAYS) && !defined(__APPLE__)
    static OnCard onCard;
    [[maybe_unused]] static const bool seen = letGoAtTheEnd([] { onCard.forget(); });
    if (onCard.clean(*this, from, to, w, h, quality)) return true;
#endif
    const Grainy in(w, h);
    const uint32_t rowOut = (w * 8 + 255u) & ~255u;
    const size_t all = in.all, clean = static_cast<size_t>(rowOut) * h;
    if (mGrainyBytes != all) {
        if (mGrainy) wgpuBufferRelease(mGrainy);
        WGPUBufferDescriptor bd{};
        bd.size = all;
        bd.usage = WGPUBufferUsage_CopyDst | WGPUBufferUsage_MapRead;
        mGrainy = wgpuDeviceCreateBuffer(device, &bd);
        mGrainyBytes = all;
    }
    const WGPUExtent3D ext{w, h, 1};
    WGPUCommandEncoder enc = wgpuDeviceCreateCommandEncoder(device, nullptr);
    for (size_t i = 0; i < from.size(); ++i) {
        WGPUTexelCopyTextureInfo src{};
        src.texture = from[i];
        src.aspect = WGPUTextureAspect_All;
        WGPUTexelCopyBufferInfo dst{};
        dst.buffer = mGrainy;
        dst.layout = {in.at[i], in.row[i], h};
        wgpuCommandEncoderCopyTextureToBuffer(enc, &src, &dst, &ext);
    }
    WGPUCommandBuffer cb = wgpuCommandEncoderFinish(enc, nullptr);
    wgpuQueueSubmit(queue, 1, &cb);
    wgpuCommandBufferRelease(cb);
    wgpuCommandEncoderRelease(enc);
    struct MapWait { bool done = false; WGPUMapAsyncStatus status = WGPUMapAsyncStatus_Error; } mw;
    WGPUBufferMapCallbackInfo mcb{};
    mcb.mode = WGPUCallbackMode_AllowSpontaneous;
    mcb.callback = [](WGPUMapAsyncStatus st, WGPUStringView, void* ud1, void*) {
        auto* m = static_cast<MapWait*>(ud1);
        m->status = st;
        m->done = true;
    };
    mcb.userdata1 = &mw;
    wgpuBufferMapAsync(mGrainy, WGPUMapMode_Read, 0, all, mcb);
    while (!mw.done) wgpuDevicePoll(device, true, nullptr);
    if (mw.status != WGPUMapAsyncStatus_Success) return false;
    const void* mapped = wgpuBufferGetConstMappedRange(mGrainy, 0, all);
    struct Unmap { WGPUBuffer b; ~Unmap() { if (b) wgpuBufferUnmap(b); } } unmap{mGrainy};
    try {
        struct Kept {
            oidn::DeviceRef dev;
            oidn::FilterRef filter;
            oidn::BufferRef in, out;
            uint32_t w = 0, h = 0;
            std::vector<uint8_t> clean;
        };
        static Kept k;
        [[maybe_unused]] static const bool known = letGoAtTheEnd([] { k = Kept{}; });
        if (!k.dev) {
            k.dev = oidn::newDevice(oidn::DeviceType::Default);
            k.dev.commit();
        }
        if (!k.filter || k.w != w || k.h != h) {
            k.in = k.dev.newBuffer(all);
            k.out = k.dev.newBuffer(clean);
            k.clean.assign(clean, 0);
            for (size_t i = 6; i < clean; i += 8) k.clean[i + 1] = 0x3c; // opaque: the denoiser leaves the fourth number as it is
            k.out.write(0, clean, k.clean.data());
            k.filter = k.dev.newFilter("RT");
            in.tell(k.filter, k.in, w, h);
            k.filter.setImage("output", k.out, oidn::Format::Half3, w, h, 0, 8, rowOut);
            k.filter.set("hdr", true);
            k.filter.set("cleanAux", true);
            k.filter.set("quality", quality);
            k.filter.commit();
            k.w = w; k.h = h;
        }
        k.in.write(0, all, mapped);
        k.filter.execute();
        const char* err = nullptr;
        if (k.dev.getError(err) != oidn::Error::None) {
            std::cerr << "[OIDN] Error: " << (err ? err : "unknown") << "\n";
            k = Kept{};
            return false;
        }
        k.out.read(0, clean, k.clean.data());
        WGPUTexelCopyTextureInfo dst{};
        dst.texture = to;
        dst.aspect = WGPUTextureAspect_All;
        const WGPUTexelCopyBufferLayout layout{0, rowOut, h};
        wgpuQueueWriteTexture(queue, &dst, k.clean.data(), clean, &layout, &ext);
        return true;
    } catch (...) {
        return false;
    }
#else
    (void)from; (void)to; (void)w; (void)h;
    return false;
#endif
}

} // namespace sexcrandr::wgpu_app
