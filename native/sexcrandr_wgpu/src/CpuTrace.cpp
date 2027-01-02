// Built by clang for AVX2 (CMakeLists.txt), so nothing here may run before the renderer has asked the processor: no initializers.
#include "CpuTrace.h"
#include "Bvh.h"
#include <atomic>
#include <chrono>
#include <cstdlib>
#include <iostream>
#include <map>
#include <thread>
#include "wide.h"
#include "metal.h"
#include "pathtrace.inc"
#undef thread
#undef device
#undef constant
#undef kernel

namespace {
int pointBytes(WGPUTextureFormat f) { return f == WGPUTextureFormat_RGBA32Float ? 16 : f == WGPUTextureFormat_RGBA16Float ? 8 : 4; }
}
float metal::kPlain[256], metal::kSrgb[256];
const wide::Tree* wide::tree = nullptr;

namespace sexcrandr::wgpu_app {
struct CpuTrace::Part {
    std::map<std::string, metal::Picture> pictures;
    std::map<std::string, std::vector<uint8_t>> held; // of the still pictures and of the buffers
    WGPUBuffer moving = nullptr;
    size_t movingBytes = 0;
    std::vector<uint8_t> out[3];
    wide::Tree tree;
};
CpuTrace::CpuTrace() : mPart(new Part) {}
static void fillTables() {
    for (int i = 0; i < 256; ++i) {
        const float v = float(i) / 255.0f;
        metal::kPlain[i] = v;
        metal::kSrgb[i] = v <= 0.04045f ? v / 12.92f : std::pow((v + 0.055f) / 1.055f, 2.4f);
    }
}
CpuTrace::~CpuTrace() { release(); }
void CpuTrace::release() {
    if (mPart->moving) wgpuBufferRelease(mPart->moving);
    mPart->moving = nullptr;
    mPart->movingBytes = 0;
}
void CpuTrace::forget() { mPart->tree.of = nullptr; mPart->pictures.clear(); mPart->held.clear(); }

static const uint8_t* mapped(const WgpuContext& ctx, WGPUBuffer buffer, size_t bytes) {
    bool done = false, ok = false;
    void* told[2] = {&done, &ok};
    WGPUBufferMapCallbackInfo info{};
    info.mode = WGPUCallbackMode_AllowSpontaneous;
    info.callback = [](WGPUMapAsyncStatus s, WGPUStringView, void* p, void*) {
        *static_cast<bool*>(static_cast<void**>(p)[1]) = s == WGPUMapAsyncStatus_Success;
        *static_cast<bool*>(static_cast<void**>(p)[0]) = true;
    };
    info.userdata1 = told;
    wgpuBufferMapAsync(buffer, WGPUMapMode_Read, 0, bytes, info);
    while (!done) wgpuDevicePoll(ctx.device, true, nullptr);
    return ok ? static_cast<const uint8_t*>(wgpuBufferGetConstMappedRange(buffer, 0, bytes)) : nullptr;
}

bool CpuTrace::trace(const WgpuContext& ctx, const std::vector<Buffer>& buffers, const std::vector<std::pair<std::string, WGPUBuffer>>& onCard,
                     const std::vector<Texture>& textures, const GpuTexture* const out[3], uint32_t width, uint32_t height) {
    static const bool filled = (fillTables(), true);
    (void)filled;
    const auto t0 = std::chrono::steady_clock::now();
    Part& p = *mPart;
    struct Copy { const Texture* t; uint32_t level; size_t at, pitch; };
    std::vector<Copy> copies;
    size_t total = 0;
    std::vector<std::pair<std::string, std::pair<size_t, size_t>>> bufs;
    WGPUCommandEncoder enc = wgpuDeviceCreateCommandEncoder(ctx.device, nullptr);
    for (const auto& t : textures) {
        if (t.still && p.pictures.count(t.name)) continue;
        for (uint32_t l = 0; l < t.texture->mipLevels; ++l) {
            const size_t w = std::max(1u, t.texture->width >> l), h = std::max(1u, t.texture->height >> l);
            const size_t pitch = (w * pointBytes(t.texture->format) + 255) & ~size_t(255);
            copies.push_back({&t, l, total, pitch});
            total += pitch * h;
        }
    }
    for (const auto& [name, buffer] : onCard) { const size_t n = wgpuBufferGetSize(buffer); bufs.push_back({name, {total, n}}); total += (n + 255) & ~size_t(255); }
    if (p.movingBytes < total) {
        if (p.moving) wgpuBufferRelease(p.moving);
        WGPUBufferDescriptor bd{};
        bd.size = total;
        bd.usage = WGPUBufferUsage_CopyDst | WGPUBufferUsage_MapRead;
        p.moving = wgpuDeviceCreateBuffer(ctx.device, &bd);
        p.movingBytes = total;
    }
    for (const auto& c : copies) {
        WGPUTexelCopyTextureInfo from{};
        from.texture = c.t->texture->texture; from.mipLevel = c.level; from.aspect = WGPUTextureAspect_All;
        WGPUTexelCopyBufferInfo to{};
        to.buffer = p.moving; to.layout.offset = c.at; to.layout.bytesPerRow = uint32_t(c.pitch);
        WGPUExtent3D size{std::max(1u, c.t->texture->width >> c.level), std::max(1u, c.t->texture->height >> c.level), 1};
        to.layout.rowsPerImage = size.height;
        wgpuCommandEncoderCopyTextureToBuffer(enc, &from, &to, &size);
    }
    for (size_t i = 0; i < bufs.size(); ++i) wgpuCommandEncoderCopyBufferToBuffer(enc, onCard[i].second, 0, p.moving, bufs[i].second.first, bufs[i].second.second);
    WGPUCommandBuffer cb = wgpuCommandEncoderFinish(enc, nullptr);
    wgpuQueueSubmit(ctx.queue, 1, &cb);
    wgpuCommandBufferRelease(cb);
    wgpuCommandEncoderRelease(enc);
    const uint8_t* all = mapped(ctx, p.moving, total);
    if (!all) return false;
    for (const auto& c : copies) {
        auto& q = p.pictures[c.t->name];
        const int h = int(std::max(1u, c.t->texture->height >> c.level));
        q.levels = int(std::min(14u, c.t->texture->mipLevels));
        if (c.level >= 14) continue;
        q.kind = c.t->texture->format == WGPUTextureFormat_RGBA32Float ? metal::Floats : c.t->texture->format == WGPUTextureFormat_RGBA16Float ? metal::Halves
               : c.t->texture->format == WGPUTextureFormat_RGBA8UnormSrgb ? metal::SrgbBytes : metal::Bytes;
        q.wide[c.level] = int(std::max(1u, c.t->texture->width >> c.level)); q.high[c.level] = h; q.pitch[c.level] = int(c.pitch);
        q.level[c.level] = all + c.at;
        if (c.t->still) {
            auto& v = p.held[c.t->name + "/" + std::to_string(c.level)];
            v.assign(all + c.at, all + c.at + c.pitch * size_t(h));
            q.level[c.level] = v.data();
        }
    }
    std::map<std::string, const void*> at;
    for (const auto& b : buffers) at[b.name] = b.data;
    for (const auto& [name, where] : bufs) at[name] = all + where.first;
    metal::Picture outs[3]{};
    for (int i = 0; i < 3; ++i) {
        p.out[i].resize(size_t(width) * height * 16);
        outs[i].level[0] = p.out[i].data(); outs[i].pitch[0] = int(width * 16); outs[i].wide[0] = int(width); outs[i].high[0] = int(height); outs[i].levels = 1; outs[i].kind = metal::Floats;
    }
    pt::_mslBufferSizes sizes{};
    for (const auto& b : buffers) if (b.name == "bvhTris") sizes.size1 = uint32_t(b.bytes);
    pt::Bound b{};
#define PT_BUFFER(n) b.n = reinterpret_cast<decltype(b.n)>(at.at(#n))
    PT_BUFFER(bvhNodes); PT_BUFFER(bvhTris); PT_BUFFER(bvhTriTail); PT_BUFFER(uPt); PT_BUFFER(bvhMats); PT_BUFFER(uFields); PT_BUFFER(fieldAt); PT_BUFFER(envTable); PT_BUFFER(lamps);
#define PT_PICTURE(n) b.n.q = &p.pictures.at(#n)
    PT_PICTURE(tBoardTopLayers); PT_PICTURE(tBoardBotLayers); PT_PICTURE(tMarkings); PT_PICTURE(tRT0_); PT_PICTURE(tRT1_); PT_PICTURE(tRT2_); PT_PICTURE(tRT3_); PT_PICTURE(tRT4_);
    PT_PICTURE(tDepth); PT_PICTURE(tHdri); PT_PICTURE(tBoardTopBC); PT_PICTURE(tBoardBotBC); PT_PICTURE(tBoardTopSurface); PT_PICTURE(tBoardBotSurface);
    b.outHdr.q = &outs[0]; b.outAlbedo.q = &outs[1]; b.outNormal.q = &outs[2];
    b._buffer_sizes = &sizes;
    if (!p.tree.of) {
        const auto* nodes = static_cast<const GpuBvhNode*>(at.at("bvhNodes"));
        size_t count = 0;
        for (const auto& it : buffers) if (it.name == "bvhNodes") count = it.bytes / sizeof(GpuBvhNode);
        p.tree.build(nodes, count, static_cast<const GpuBvhTri*>(at.at("bvhTris")));
        p.tree.of = nodes;
    }
    wide::tree = &p.tree;
    const auto t1 = std::chrono::steady_clock::now();
    std::atomic<uint32_t> next{0};
    constexpr uint32_t kTile = 16;
    const uint32_t across = (width + kTile - 1) / kTile, tiles = across * ((height + kTile - 1) / kTile);
    const auto work = [&] {
        for (uint32_t i; (i = next.fetch_add(1, std::memory_order_relaxed)) < tiles;) {
            const uint32_t x0 = i % across * kTile, y0 = i / across * kTile;
            for (uint32_t y = y0; y < std::min(height, y0 + kTile); ++y) for (uint32_t x = x0; x < std::min(width, x0 + kTile); ++x) pt::run(b, x, y);
        }
    };
    std::vector<std::thread> hands;
    for (unsigned i = 1; i < std::max(1u, std::thread::hardware_concurrency()); ++i) hands.emplace_back(work);
    work();
    for (auto& h : hands) h.join();
    const auto t2 = std::chrono::steady_clock::now();
    wgpuBufferUnmap(p.moving);
    for (int i = 0; i < 3; ++i) {
        WGPUTexelCopyTextureInfo to{};
        to.texture = out[i]->texture; to.aspect = WGPUTextureAspect_All;
        WGPUTexelCopyBufferLayout layout{};
        size_t bytes = p.out[i].size();
        if (out[i]->format == WGPUTextureFormat_RGBA16Float) { // in its own place: what is written is behind what is read
            bytes /= 2;
            const auto* whole = reinterpret_cast<const float*>(p.out[i].data());
            auto* half = reinterpret_cast<__m128i*>(p.out[i].data());
            for (size_t at = 0; at < size_t(width) * height; ++at) _mm_storel_epi64(
                reinterpret_cast<__m128i*>(reinterpret_cast<uint8_t*>(half) + at * 8), _mm_cvtps_ph(_mm_loadu_ps(whole + at * 4), 0));
        }
        layout.bytesPerRow = uint32_t(bytes / height); layout.rowsPerImage = height;
        WGPUExtent3D size{width, height, 1};
        wgpuQueueWriteTexture(ctx.queue, &to, p.out[i].data(), bytes, &layout, &size);
    }
    const auto t3 = std::chrono::steady_clock::now();
    if (std::getenv("SEXCRANDR_PROFILE")) {
        const auto ms = [](auto a, auto b) { return std::chrono::duration<double, std::milli>(b - a).count(); };
        std::cerr << "[cpu trace] read " << ms(t0, t1) << " trace " << ms(t1, t2) << " write " << ms(t2, t3) << " ms\n";
    }
    return true;
}
}
