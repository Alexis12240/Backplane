#include "Steady.h"

#include <SDL.h>

#include <algorithm>
#include <cstring>
#include <cstdlib>
#include <iostream>
#include <string>
#include <vector>

#ifdef SEXCRANDR_RAYS
#include <bp_rays.h>
#endif
#ifdef _WIN32
#include <windows.h>
#elif defined(__linux__)
#include <dlfcn.h>
#endif

namespace sexcrandr::wgpu_app {

#if defined(SEXCRANDR_RAYS) && !defined(__APPLE__)
namespace {

constexpr int kHalf3 = 259, kFloat = 1;      // OIDNFormat
constexpr size_t kPlanes = 6, kPoint = 8;    // guides.wgsl: pictures, and bytes a point
constexpr size_t kDisplays = 4;              // guides.wgsl

// The few functions of its C interface that are used. Version 2 has the same names and is in this program too, so they are asked for one by one.
struct Library {
    void* (*newDevice)(const void* uuid) = nullptr;
    void (*setDeviceBool)(void*, const char*, bool) = nullptr;
    int (*getDeviceInt)(void*, const char*) = nullptr;
    int (*getDeviceError)(void*, const char**) = nullptr;
    void (*commitDevice)(void*) = nullptr;
    void (*releaseDevice)(void*) = nullptr;
#ifdef _WIN32
    void* (*share)(void*, int kind, void* handle, const void* name, size_t bytes) = nullptr;
#else
    void* (*share)(void*, int kind, int handle, size_t bytes) = nullptr;
#endif
    void (*read)(void*, size_t at, size_t bytes, void* to) = nullptr;
    void (*write)(void*, size_t at, size_t bytes, const void* from) = nullptr;
    void (*releaseBuffer)(void*) = nullptr;
    void* (*newFilter)(void*, const char*) = nullptr;
    void (*setImage)(void*, const char*, void* buffer, int format, size_t w, size_t h, size_t at, size_t point, size_t row) = nullptr;
    void (*setBool)(void*, const char*, bool) = nullptr;
    void (*setFloat2)(void*, const char*, float, float) = nullptr;
    void (*commitFilter)(void*) = nullptr;
    void (*executeFilter)(void*) = nullptr;
    void (*releaseFilter)(void*) = nullptr;
    bool there = false;

    Library() {
        const char* asked = std::getenv("SEXCRANDR_STEADY"); // 0: without; 1: also where there is no card, and for a picture of the film's own size
        if (asked && *asked == '0') return;
        char* base = SDL_GetBasePath();
        if (!base) return;
        std::string path = base;
        SDL_free(base);
#ifdef _WIN32
        path += "OpenImageDenoise3.dll";
#else
        path += "sexcrandr-lib/libOpenImageDenoise3.so";
#endif
#ifdef __linux__
        void* lib = dlopen(path.c_str(), RTLD_NOW | RTLD_LOCAL | RTLD_DEEPBIND); // or what version 2 has of the same name would be called inside it
#else
        void* lib = SDL_LoadObject(path.c_str()); // kept to the end
#endif
        if (!lib) return;
        bool all = true;
        const auto find = [&](auto& f, const char* name) {
            f = reinterpret_cast<std::decay_t<decltype(f)>>(SDL_LoadFunction(lib, name));
            all = all && f;
        };
        find(newDevice, "oidnNewDeviceByUUID");
        find(setDeviceBool, "oidnSetDeviceBool");
        find(getDeviceInt, "oidnGetDeviceInt");
        find(getDeviceError, "oidnGetDeviceError");
        find(commitDevice, "oidnCommitDevice");
        find(releaseDevice, "oidnReleaseDevice");
#ifdef _WIN32
        find(share, "oidnNewSharedBufferFromWin32Handle");
#else
        find(share, "oidnNewSharedBufferFromFD");
#endif
        find(read, "oidnReadBuffer");
        find(write, "oidnWriteBuffer");
        find(releaseBuffer, "oidnReleaseBuffer");
        find(newFilter, "oidnNewFilter");
        find(setImage, "oidnSetFilterImage");
        find(setBool, "oidnSetFilterBool");
        find(setFloat2, "oidnSetFilterFloat2");
        find(commitFilter, "oidnCommitFilter");
        find(executeFilter, "oidnExecuteFilter");
        find(releaseFilter, "oidnReleaseFilter");
        there = all;
    }
};

const Library& library() {
    static const Library lib;
    return lib;
}

struct alignas(16) Ubo {
    float fromNow[16], now[16], past[16], onBoard[16];
    float eye[4];
    float begun[kDisplays][8]; // the first number after the six: whether there is one
};

void send(const WgpuContext& ctx, WGPUCommandEncoder enc) {
    WGPUCommandBuffer cb = wgpuCommandEncoderFinish(enc, nullptr);
    wgpuQueueSubmit(ctx.queue, 1, &cb);
    wgpuCommandBufferRelease(cb);
    wgpuCommandEncoderRelease(enc);
}

} // namespace

struct Steady::Made {
    uint32_t w = 0, h = 0, wide = 0, high = 0;
    WGPUBindGroupLayout layout = nullptr;
    WGPUComputePipeline pipe = nullptr;
    WGPUBuffer ubo = nullptr;
    WGPUBuffer guides = nullptr; // what the shader writes: the shared memory is for copies alone
    WGPUBuffer shared = nullptr;
    void *dev = nullptr, *theirs = nullptr, *filter = nullptr; // theirs: `shared`, as the denoiser has it
    size_t bytes = 0;

    ~Made() {
        forget();
        if (pipe) wgpuComputePipelineRelease(pipe);
        if (layout) wgpuBindGroupLayoutRelease(layout);
        if (ubo) wgpuBufferRelease(ubo);
    }
    void forget() {
        const Library& lib = library();
        if (filter) lib.releaseFilter(filter);
        if (theirs) lib.releaseBuffer(theirs);
        if (dev) lib.releaseDevice(dev);
        filter = theirs = dev = nullptr;
        if (guides) wgpuBufferRelease(guides);
        if (shared) wgpuBufferRelease(shared);
        guides = shared = nullptr;
        w = h = wide = high = 0;
    }
    uint32_t row() const { return (wide * uint32_t(kPoint) + 255u) & ~255u; }
    size_t given() const { return size_t(w) * h * kPoint * kPlanes; }
    size_t outAt() const { return (given() + 255) & ~size_t(255); }

    bool failed() {
        const char* why = nullptr;
        if (library().getDeviceError(dev, &why) == 0) return false;
        std::cerr << "[OIDN 3] " << (why ? why : "unknown") << std::endl;
        return true;
    }

    // Whether each sees in some places of the memory what the other has written there.
    bool same(const WgpuContext& ctx) {
        constexpr size_t kPiece = 4096, kPieces = 8;
        std::vector<uint8_t> a(kPiece * kPieces), b(a.size());
        uint32_t x = 2463534242u;
        for (auto& v : a) { x ^= x << 13; x ^= x >> 17; x ^= x << 5; v = uint8_t(x); }
        const auto at = [&](size_t i) { return (bytes - kPiece) / kPieces * i / kPiece * kPiece; };
        for (size_t i = 0; i < kPieces; ++i) wgpuQueueWriteBuffer(ctx.queue, shared, at(i), a.data() + kPiece * i, kPiece);
        wgpuQueueSubmit(ctx.queue, 0, nullptr);
        wgpuDevicePoll(ctx.device, true, nullptr);
        for (size_t i = 0; i < kPieces; ++i) library().read(theirs, at(i), kPiece, b.data() + kPiece * i);
        if (a != b) return false;
        for (auto& v : a) v = uint8_t(~v);
        for (size_t i = 0; i < kPieces; ++i) library().write(theirs, at(i), kPiece, a.data() + kPiece * i);
        WGPUBufferDescriptor bd{};
        bd.size = a.size();
        bd.usage = WGPUBufferUsage_CopyDst | WGPUBufferUsage_MapRead;
        WGPUBuffer seen = wgpuDeviceCreateBuffer(ctx.device, &bd);
        WGPUCommandEncoder enc = wgpuDeviceCreateCommandEncoder(ctx.device, nullptr);
        for (size_t i = 0; i < kPieces; ++i) wgpuCommandEncoderCopyBufferToBuffer(enc, shared, at(i), seen, kPiece * i, kPiece);
        send(ctx, enc);
        struct Wait { bool done = false, ok = false; } wait;
        WGPUBufferMapCallbackInfo cb{};
        cb.mode = WGPUCallbackMode_AllowSpontaneous;
        cb.callback = [](WGPUMapAsyncStatus st, WGPUStringView, void* to, void*) { *static_cast<Wait*>(to) = {true, st == WGPUMapAsyncStatus_Success}; };
        cb.userdata1 = &wait;
        wgpuBufferMapAsync(seen, WGPUMapMode_Read, 0, a.size(), cb);
        while (!wait.done) wgpuDevicePoll(ctx.device, true, nullptr);
        const void* ours = wait.ok ? wgpuBufferGetConstMappedRange(seen, 0, a.size()) : nullptr;
        const bool equal = ours && std::memcmp(ours, a.data(), a.size()) == 0;
        wgpuBufferRelease(seen);
        return equal;
    }

    // Null when it is ready for pictures of this size, or why it can not be.
    const char* ready(const WgpuContext& ctx, uint32_t w_, uint32_t h_, uint32_t wide_, uint32_t high_) {
        if (w == w_ && h == h_ && wide == wide_ && high == high_) return nullptr;
        forget();
        wgpuDevicePoll(ctx.device, true, nullptr);
        w = w_; h = h_; wide = wide_; high = high_;
        const Library& lib = library();
        constexpr size_t kWhole = size_t(2) << 20; // so that the card gives just as much as it is asked for
        bytes = (outAt() + size_t(row()) * high + kWhole - 1) / kWhole * kWhole;
        intptr_t handle = 0;
        uint8_t card[16] = {};
        shared = bpSharedCreate(ctx.device, bytes, &handle, card);
        if (!shared) return "the card shares no memory";
#ifdef _WIN32
        struct Close { HANDLE h; ~Close() { CloseHandle(h); } } close{reinterpret_cast<HANDLE>(handle)};
        constexpr int kKind = 1 << 2;
#else
        constexpr int kKind = 1 << 0;
#endif
        dev = lib.newDevice(card);
        if (!dev) return "it does not know this card";
        lib.setDeviceBool(dev, "vulkanFloat16Input", true); // quicker, and no other picture to the eye
        lib.commitDevice(dev);
        if (failed()) return "it does not run on this card";
        if (!(lib.getDeviceInt(dev, "externalMemoryTypes") & kKind)) return "it shares no memory on this card";
#ifdef _WIN32
        theirs = lib.share(dev, kKind, close.h, nullptr, bytes);
#else
        theirs = lib.share(dev, kKind, int(handle), bytes); // which has the descriptor from here on
#endif
        if (!theirs || failed()) return "it would not have the card's memory";
        if (!same(ctx)) return "the two do not see the same memory";
        std::vector<uint8_t> opaque(size_t(row()) * high, 0);
        for (size_t i = 6; i < opaque.size(); i += 8) opaque[i + 1] = 0x3c; // the fourth number stays as it is
        lib.write(theirs, outAt(), opaque.size(), opaque.data());

        WGPUBufferDescriptor bd{};
        bd.size = given();
        bd.usage = WGPUBufferUsage_Storage | WGPUBufferUsage_CopySrc;
        guides = wgpuDeviceCreateBuffer(ctx.device, &bd);
        filter = lib.newFilter(dev, "RTViewportTemporalDenoiseUpscale");
        if (!filter || failed()) return "it has no such filter";
        const size_t plane = size_t(w) * h * kPoint;
        const char* names[] = {"color", "diffuseAlbedo", "specularAlbedo", "normal", "motion"};
        for (size_t i = 0; i < 5; ++i) lib.setImage(filter, names[i], theirs, kHalf3, w, h, plane * i, kPoint, 0);
        lib.setImage(filter, "roughness", theirs, kFloat, w, h, plane * 5, kPoint, 0);
        lib.setImage(filter, "depth", theirs, kFloat, w, h, plane * 5 + 4, kPoint, 0);
        lib.setImage(filter, "output", theirs, kHalf3, wide, high, outAt(), kPoint, row());
        lib.commitFilter(filter);
        return failed() ? "its filter would not be made" : nullptr;
    }

    void shader(const WgpuContext& ctx, const std::filesystem::path& shaders) {
        if (pipe) return;
        WGPUBindGroupLayoutEntry e[9]{};
        for (uint32_t i = 0; i < 9; ++i) {
            e[i].binding = i;
            e[i].visibility = WGPUShaderStage_Compute;
            if (i == 0) e[i].buffer.type = WGPUBufferBindingType_Uniform;
            else if (i == 8) e[i].buffer.type = WGPUBufferBindingType_Storage;
            else {
                e[i].texture.sampleType = i == 7 ? WGPUTextureSampleType_Depth : WGPUTextureSampleType_UnfilterableFloat;
                e[i].texture.viewDimension = WGPUTextureViewDimension_2D;
            }
        }
        WGPUBindGroupLayoutDescriptor bgl{};
        bgl.entryCount = 9;
        bgl.entries = e;
        layout = wgpuDeviceCreateBindGroupLayout(ctx.device, &bgl);
        WGPUPipelineLayoutDescriptor pld{};
        pld.bindGroupLayoutCount = 1;
        pld.bindGroupLayouts = &layout;
        WGPUPipelineLayout pl = wgpuDeviceCreatePipelineLayout(ctx.device, &pld);
        WGPUShaderModule module = ctx.loadShaderFile(shaders / "guides.wgsl");
        WGPUComputePipelineDescriptor cpd{};
        cpd.label = wgpuStr("guides");
        cpd.layout = pl;
        cpd.compute.module = module;
        cpd.compute.entryPoint = wgpuStr("cs_main");
        pipe = wgpuDeviceCreateComputePipeline(ctx.device, &cpd);
        wgpuPipelineLayoutRelease(pl);
        wgpuShaderModuleRelease(module);
        ubo = ctx.createBuffer(nullptr, sizeof(Ubo), WGPUBufferUsage_Uniform | WGPUBufferUsage_CopyDst, "guides");
    }
};

bool Steady::may(const WgpuContext& ctx, bool larger) {
    static const char* asked = std::getenv("SEXCRANDR_STEADY");
    return !mNot && ((larger && !ctx.software) || (asked && *asked == '1')) && library().there;
}

bool Steady::clean(const WgpuContext& ctx, const std::filesystem::path& shaders, const Given& g, const GpuTexture& to) {
    if (!may(ctx, to.width > g.light->width)) return false;
    if (!mMade) mMade = std::make_unique<Made>();
    Made& m = *mMade;
    const Library& lib = library();
    const bool first = m.w == 0;
    const auto no = [&](const char* why) {
        std::cerr << "[sexcrandr_wgpu] Without the temporal denoiser: " << why << std::endl;
        mNot = true;
        mMade.reset();
        return false;
    };
    const uint32_t w = g.light->width, h = g.light->height;
    if (const char* why = m.ready(ctx, w, h, to.width, to.height)) return no(why);
    m.shader(ctx, shaders);

    Ubo u{};
    std::memcpy(u.fromNow, g.view->fromNow.m, sizeof u.fromNow);
    std::memcpy(u.now, g.view->now.m, sizeof u.now);
    std::memcpy(u.past, g.past.m, sizeof u.past);
    std::memcpy(u.onBoard, g.view->onBoard.m, sizeof u.onBoard);
    std::memcpy(u.eye, g.eye, sizeof g.eye);
    const bool known = g.known && g.view->begun.size() <= kDisplays;
    u.eye[3] = known ? 1.0f : 0.0f;
    for (size_t i = 0; i < std::min(g.view->begun.size(), kDisplays); ++i) {
        std::memcpy(u.begun[i], g.view->begun[i].data(), sizeof(g.view->begun[i]));
        u.begun[i][6] = 1.0f;
    }
    wgpuQueueWriteBuffer(ctx.queue, m.ubo, 0, &u, sizeof u);

    WGPUBindGroupEntry e[9]{};
    for (uint32_t i = 0; i < 9; ++i) e[i].binding = i;
    e[0].buffer = m.ubo;
    e[0].size = sizeof(Ubo);
    e[1].textureView = g.light->view;
    for (uint32_t i = 0; i < 5; ++i) e[2 + i].textureView = g.surfaces[i]->view;
    e[7].textureView = g.depth->view;
    e[8].buffer = m.guides;
    e[8].size = WGPU_WHOLE_SIZE;
    WGPUBindGroupDescriptor bgd{};
    bgd.layout = m.layout;
    bgd.entryCount = 9;
    bgd.entries = e;
    WGPUBindGroup group = wgpuDeviceCreateBindGroup(ctx.device, &bgd);
    WGPUCommandEncoder enc = wgpuDeviceCreateCommandEncoder(ctx.device, nullptr);
    WGPUComputePassEncoder pass = wgpuCommandEncoderBeginComputePass(enc, nullptr);
    wgpuComputePassEncoderSetPipeline(pass, m.pipe);
    wgpuComputePassEncoderSetBindGroup(pass, 0, group, 0, nullptr);
    wgpuComputePassEncoderDispatchWorkgroups(pass, (w + 7) / 8, (h + 7) / 8, 1);
    wgpuComputePassEncoderEnd(pass);
    wgpuComputePassEncoderRelease(pass);
    wgpuCommandEncoderCopyBufferToBuffer(enc, m.guides, 0, m.shared, 0, m.given());
    send(ctx, enc);
    wgpuBindGroupRelease(group);
    wgpuDevicePoll(ctx.device, true, nullptr); // the denoiser begins when the card has ended

    lib.setFloat2(m.filter, "jitterOffset", -g.view->taken[0] * float(w), -g.view->taken[1] * float(h));
    lib.setBool(m.filter, "resetHistory", !known);
    lib.commitFilter(m.filter);
    lib.executeFilter(m.filter);
    if (m.failed()) return no("it has failed");
    if (first) std::cerr << "[sexcrandr_wgpu] Denoising from picture to picture, in the card's own memory" << std::endl;

    WGPUTexelCopyBufferInfo src{};
    src.buffer = m.shared;
    src.layout = {m.outAt(), m.row(), to.height};
    WGPUTexelCopyTextureInfo dst{};
    dst.texture = to.texture;
    dst.aspect = WGPUTextureAspect_All;
    const WGPUExtent3D ext{to.width, to.height, 1};
    enc = wgpuDeviceCreateCommandEncoder(ctx.device, nullptr);
    wgpuCommandEncoderCopyBufferToTexture(enc, &src, &dst, &ext);
    send(ctx, enc);
    return true;
}
#else
struct Steady::Made {};
bool Steady::may(const WgpuContext&, bool) { return false; }
bool Steady::clean(const WgpuContext&, const std::filesystem::path&, const Given&, const GpuTexture&) { return false; }
#endif

Steady::Steady() = default;
Steady::~Steady() = default;
void Steady::release() { mMade.reset(); }

} // namespace sexcrandr::wgpu_app
