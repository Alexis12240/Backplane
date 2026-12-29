#include "Heat.h"

#include <algorithm>
#include <cmath>
#include <cstring>
#include <stdexcept>

namespace sexcrandr::wgpu_app {
namespace {

constexpr float kPlays = 14.0f;    // seconds the film lasts at its normal speed: the smoke's own clock
constexpr float kGridMm = 0.25f;
constexpr float kReachMm = 3.0f;   // a body may stand out this far from its footprint's box
constexpr size_t kPlumes = 6;

struct alignas(16) HeatUbo {
    float viewProj[16];
    float invViewProj[16];
    float invAssembly[16];
    float field[4];  // left and top of the cells, mm; their pitch, mm; the scale's length, K
    float board[4];  // bottom and top faces, mm; the board's diagonal, mm; how many shades
    uint32_t size[4]; // cells across and down; the part grid across and down
    float smoke[kPlumes][4];  // where a plume begins, mm in the world, and how wide it is there
    float burned[kPlumes][4]; // seconds it has burned, the film's clock, the sample
};

std::vector<uint8_t> base64(const std::string& text) {
    std::vector<uint8_t> out;
    out.reserve(text.size() * 3 / 4);
    uint32_t bits = 0;
    int have = 0;
    for (char c : text) {
        const int v = c >= 'A' && c <= 'Z' ? c - 'A' : c >= 'a' && c <= 'z' ? c - 'a' + 26
                    : c >= '0' && c <= '9' ? c - '0' + 52 : c == '+' ? 62 : c == '/' ? 63 : -1;
        if (v < 0) {
            if (c == '=') break;
            throw std::runtime_error("Invalid heat film: faces");
        }
        bits = bits << 6 | uint32_t(v);
        if ((have += 6) >= 8) out.push_back(uint8_t(bits >> (have -= 8)));
    }
    return out;
}

// The instants either side of `s`, and how far it is from the first to the second.
std::pair<size_t, float> between(const std::vector<double>& at, double s) {
    if (at.size() < 2) return {0, 0.0f};
    const auto next = std::upper_bound(at.begin(), at.end(), s);
    const size_t i = std::min<size_t>(next == at.begin() ? 0 : next - at.begin() - 1, at.size() - 2);
    return {i, float(std::clamp((s - at[i]) / std::max(1e-9, at[i + 1] - at[i]), 0.0, 1.0))};
}

} // namespace

HeatFilm HeatFilm::read(const std::filesystem::path& path) {
    const Json doc = readJson(path);
    HeatFilm f;
    f.ambient = doc.at("ambient_c");
    f.high = doc.at("high");
    f.x0 = doc.at("x0");
    f.y0 = doc.at("y0");
    f.pitch = doc.at("pitch");
    f.scale = doc.at("scale");
    f.nx = doc.at("nx");
    f.ny = doc.at("ny");
    f.at = doc.at("at").get<std::vector<double>>();
    for (const auto& c : doc.at("colors")) {
        const std::string hex = c;
        const unsigned rgb = hex.size() == 7 ? unsigned(std::stoul(hex.substr(1), nullptr, 16)) : 0;
        for (int shift : {16, 8, 0}) f.shades.push_back(float(rgb >> shift & 255) / 255.0f);
    }
    const auto bytes = base64(doc.at("faces").get_ref<const std::string&>());
    const uint64_t cells = uint64_t(f.nx) * f.ny;
    if (f.at.empty() || f.shades.size() < 6 || !cells || cells > (1u << 22) || !(f.pitch > 0.0f) ||
        bytes.size() != cells * 2 * f.at.size() * 2)
        throw std::runtime_error("Invalid heat film");
    f.faces.resize(bytes.size() / 2);
    for (size_t i = 0; i < f.faces.size(); ++i) f.faces[i] = uint16_t(bytes[2 * i] | bytes[2 * i + 1] << 8);
    for (const auto& [ref, body] : doc.at("bodies").items()) {
        Part p;
        p.high = std::max(0.01f, body.at("high").get<float>());
        p.back = body.value("back", false);
        for (const auto& row : body.at("t")) {
            auto t = row.get<std::array<float, 6>>();
            for (auto& v : t) v -= f.ambient;
            p.layers.push_back(t);
        }
        if (p.layers.size() == f.at.size()) f.parts[ref] = std::move(p);
    }
    for (const auto& e : doc.at("events"))
        if (e.value("kind", "") == "limit") f.limits.push_back({e.at("at"), e.at("ref")});
    return f;
}

float HeatFilm::played(double s) const {
    return kPlays * float(std::sqrt(std::max(0.0, s) / std::max(1e-6, at.back())));
}

void HeatLayer::createPipelines(const WgpuContext& ctx, const std::filesystem::path& shaders) {
    if (mSamplePipe) return;
    mModule = ctx.loadShaderFile(shaders / "heat.wgsl");
    WGPUBindGroupLayoutEntry e[8]{};
    for (uint32_t i = 0; i < 8; ++i) {
        e[i].binding = i;
        e[i].visibility = WGPUShaderStage_Fragment;
        e[i].texture.viewDimension = WGPUTextureViewDimension_2D;
        e[i].texture.sampleType = WGPUTextureSampleType_UnfilterableFloat;
    }
    auto buffer = [&](int i, WGPUBufferBindingType type) {
        e[i].texture = {};
        e[i].buffer.type = type;
    };
    buffer(0, WGPUBufferBindingType_Uniform);
    buffer(1, WGPUBufferBindingType_ReadOnlyStorage);
    buffer(2, WGPUBufferBindingType_ReadOnlyStorage);
    e[5].texture.sampleType = WGPUTextureSampleType_Depth;
    WGPUBindGroupLayoutDescriptor bgl{};
    bgl.entryCount = 6;
    bgl.entries = e;
    mSampleBGL = wgpuDeviceCreateBindGroupLayout(ctx.device, &bgl);
    for (uint32_t i = 0; i < 4; ++i) {
        e[i] = e[4];
        e[i].binding = i;
    }
    bgl.entryCount = 4;
    mOverBGL = wgpuDeviceCreateBindGroupLayout(ctx.device, &bgl);
    WGPUPipelineLayoutDescriptor pld{};
    pld.bindGroupLayoutCount = 1;
    pld.bindGroupLayouts = &mSampleBGL;
    WGPUPipelineLayout layout = wgpuDeviceCreatePipelineLayout(ctx.device, &pld);
    pld.bindGroupLayouts = &mOverBGL;
    mOverLayout = wgpuDeviceCreatePipelineLayout(ctx.device, &pld);

    // The blend constant is one over the sample's number, which leaves the mean in the target.
    WGPUBlendState mean{};
    mean.color = {WGPUBlendOperation_Add, WGPUBlendFactor_Constant, WGPUBlendFactor_OneMinusConstant};
    mean.alpha = mean.color;
    WGPUColorTargetState targets[3]{};
    for (auto& t : targets) {
        t.format = WGPUTextureFormat_RGBA16Float;
        t.blend = &mean;
        t.writeMask = WGPUColorWriteMask_All;
    }
    WGPUFragmentState frag{};
    frag.module = mModule;
    frag.entryPoint = wgpuStr("fs_sample");
    frag.targetCount = 3;
    frag.targets = targets;
    WGPURenderPipelineDescriptor rpd{};
    rpd.label = wgpuStr("heat_sample");
    rpd.layout = layout;
    rpd.vertex.module = mModule;
    rpd.vertex.entryPoint = wgpuStr("vs_main");
    rpd.primitive.topology = WGPUPrimitiveTopology_TriangleList;
    rpd.multisample.count = 1;
    rpd.multisample.mask = 0xFFFFFFFFu;
    rpd.fragment = &frag;
    mSamplePipe = wgpuDeviceCreateRenderPipeline(ctx.device, &rpd);
    wgpuPipelineLayoutRelease(layout);
    mUbo = ctx.createBuffer(nullptr, sizeof(HeatUbo), WGPUBufferUsage_Uniform | WGPUBufferUsage_CopyDst, "heat_ubo");
}

// Which part stands over each quarter millimetre, seen from the front and from the back. The
// geometry is batched by material, so a part is found by the box of its footprint.
void HeatLayer::placeParts(const WgpuContext& ctx, const sexcrandr::SceneManifest& scene) {
    mStale = false;
    mRows.clear();
    mGridW = uint32_t(std::clamp(std::ceil(mFilm.nx * mFilm.pitch / kGridMm), 1.0f, 2048.0f));
    mGridH = uint32_t(std::clamp(std::ceil(mFilm.ny * mFilm.pitch / kGridMm), 1.0f, 2048.0f));
    const float dx = mFilm.nx * mFilm.pitch / mGridW, dy = mFilm.ny * mFilm.pitch / mGridH;
    const size_t cells = size_t(mGridW) * mGridH;
    std::vector<int32_t> grid(cells * 2, -1);
    std::vector<float> best(cells * 2, 1e30f);
    for (const auto& c : scene.components) {
        const auto found = mFilm.parts.find(c.ref);
        const auto row = int32_t(mRows.size());
        mRows.push_back(found == mFilm.parts.end() ? nullptr : &found->second);
        const auto& b = c.bounds;
        const float area = std::max(0.0f, b[2] - b[0]) * std::max(0.0f, b[3] - b[1]);
        const int i0 = std::max(0, int((b[0] - kReachMm - mFilm.x0) / dx));
        const int j0 = std::max(0, int((b[1] - kReachMm - mFilm.y0) / dy));
        const int i1 = std::min(int(mGridW) - 1, int((b[2] + kReachMm - mFilm.x0) / dx));
        const int j1 = std::min(int(mGridH) - 1, int((b[3] + kReachMm - mFilm.y0) / dy));
        for (int j = j0; j <= j1; ++j) {
            for (int i = i0; i <= i1; ++i) {
                const float x = mFilm.x0 + (i + 0.5f) * dx, y = mFilm.y0 + (j + 0.5f) * dy;
                const float ox = std::max({b[0] - x, x - b[2], 0.0f}), oy = std::max({b[1] - y, y - b[3], 0.0f});
                const float off = std::hypot(ox, oy);
                if (off > kReachMm) continue;
                // Inside a box the smallest wins, outside every box the nearest.
                const float rank = off > 0.0f ? 1e6f + off : std::min(area, 9e5f);
                for (int side = 0; side < 2; ++side) {
                    // A lead comes through to the other side, but what stands there goes first.
                    const float r = rank + (c.bottom() == (side == 1) ? 0.0f : 1e7f);
                    const size_t at = side * cells + size_t(j) * mGridW + i;
                    if (r < best[at]) { best[at] = r; grid[at] = row; }
                }
            }
        }
    }
    if (mGrid) wgpuBufferRelease(mGrid);
    mGrid = ctx.createBuffer(grid.data(), grid.size() * sizeof(int32_t), WGPUBufferUsage_Storage, "heat_grid");
}

void HeatLayer::sample(const WgpuContext& ctx, WGPUCommandEncoder enc, const sexcrandr::SceneManifest& scene,
                       const std::filesystem::path& shaders, const Frame& frame, const Views& views,
                       uint32_t width, uint32_t height) {
    if (!mOn) return;
    createPipelines(ctx, shaders);
    if (mStale) placeParts(ctx, scene);
    if (width != mWidth || height != mHeight || !mMean[0].view) {
        for (auto& t : mMean) {
            t.release();
            t = ctx.createRenderTarget(width, height, WGPUTextureFormat_RGBA16Float, 0, "heat_mean");
        }
        mWidth = width;
        mHeight = height;
    }

    // The film between two of its instants: the shades, the faces, and each part's layers.
    const double now = mFilm.seconds(mWay);
    const auto [i, f] = between(mFilm.at, now);
    const size_t next = std::min(i + 1, mFilm.at.size() - 1);
    const size_t cells = size_t(mFilm.nx) * mFilm.ny * 2;
    std::vector<float> data(mFilm.shades);
    data.reserve(data.size() + cells + mRows.size() * 8 + 8);
    const uint16_t* a = &mFilm.faces[i * cells];
    const uint16_t* b = &mFilm.faces[next * cells];
    for (size_t c = 0; c < cells; ++c) data.push_back((a[c] + (float(b[c]) - a[c]) * f) * mFilm.scale);
    for (const auto* p : mRows) {
        data.push_back(p ? p->high : 1.0f);
        data.push_back(p && p->back ? 1.0f : 0.0f);
        for (int l = 0; l < 6; ++l)
            data.push_back(p ? p->layers[i][l] + (p->layers[next][l] - p->layers[i][l]) * f : -1.0f);
    }
    if (mRows.empty()) data.resize(data.size() + 8, -1.0f);
    const size_t bytes = data.size() * sizeof(float);
    if (bytes != mDataBytes) {
        if (mData) wgpuBufferRelease(mData);
        mData = ctx.createBuffer(nullptr, bytes, WGPUBufferUsage_Storage | WGPUBufferUsage_CopyDst, "heat_data");
        mDataBytes = bytes;
    }
    wgpuQueueWriteBuffer(ctx.queue, mData, 0, data.data(), bytes);

    HeatUbo u{};
    std::memcpy(u.viewProj, frame.viewProj.m, sizeof(u.viewProj));
    std::memcpy(u.invViewProj, frame.invViewProj.m, sizeof(u.invViewProj));
    const Mat4 back = inverseMat4(frame.assembly);
    std::memcpy(u.invAssembly, back.m, sizeof(u.invAssembly));
    u.field[0] = mFilm.x0; u.field[1] = mFilm.y0; u.field[2] = mFilm.pitch;
    u.field[3] = std::max(0.1f, mFilm.high - mFilm.ambient);
    u.board[0] = scene.boardYBot_mm; u.board[1] = scene.boardYTop_mm;
    u.board[2] = frame.diagM * 1000.0f; u.board[3] = float(mFilm.shades.size() / 3);
    u.size[0] = mFilm.nx; u.size[1] = mFilm.ny; u.size[2] = mGridW; u.size[3] = mGridH;
    if (mSmoke) {
        const float clock = mFilm.played(now);
        size_t n = 0;
        std::vector<std::string> seen;
        for (const auto& limit : mFilm.limits) {
            if (n == kPlumes || limit.at > now) break;
            const auto part = mFilm.parts.find(limit.ref);
            const auto where = std::find_if(scene.components.begin(), scene.components.end(),
                                            [&](const auto& c) { return c.ref == limit.ref; });
            if (part == mFilm.parts.end() || where == scene.components.end() ||
                std::find(seen.begin(), seen.end(), limit.ref) != seen.end()) continue;
            seen.push_back(limit.ref);
            const auto& box = where->bounds;
            const float y = part->second.back ? scene.boardYBot_mm - part->second.high
                                              : scene.boardYTop_mm + part->second.high;
            const Vec3 from = frame.assembly.transformPoint(
                {(box[0] + box[2]) * 0.0005f, y * 0.001f, (box[1] + box[3]) * 0.0005f});
            const Vec3 up = frame.assembly.transformDir({0.0f, part->second.back ? -1.0f : 1.0f, 0.0f});
            const float burned = clock - mFilm.played(limit.at);
            // Only on the side that faces up: smoke does not go through a board.
            if (up.y <= 0.0f || burned <= 0.0f) continue;
            const float width = std::min(box[2] - box[0], box[3] - box[1]) * 0.4f;
            u.smoke[n][0] = from.x * 1000.0f; u.smoke[n][1] = from.y * 1000.0f; u.smoke[n][2] = from.z * 1000.0f;
            u.smoke[n][3] = std::clamp(width, 0.5f, 5.0f);
            u.burned[n][0] = burned; u.burned[n][1] = clock;
            u.burned[n][2] = float(frame.sample % 1024); // each sample looks between the last ones, so their grain cancels
            ++n;
        }
    }
    wgpuQueueWriteBuffer(ctx.queue, mUbo, 0, &u, sizeof(u));

    WGPUBindGroupEntry e[6]{};
    for (uint32_t k = 0; k < 6; ++k) e[k].binding = k;
    e[0].buffer = mUbo; e[0].size = sizeof(HeatUbo);
    e[1].buffer = mData; e[1].size = WGPU_WHOLE_SIZE;
    e[2].buffer = mGrid; e[2].size = WGPU_WHOLE_SIZE;
    e[3].textureView = views.albedo;
    e[4].textureView = views.role;
    e[5].textureView = views.depth;
    WGPUBindGroupDescriptor bgd{};
    bgd.layout = mSampleBGL;
    bgd.entryCount = 6;
    bgd.entries = e;
    WGPUBindGroup group = wgpuDeviceCreateBindGroup(ctx.device, &bgd);
    WGPURenderPassColorAttachment ca[3]{};
    for (int k = 0; k < 3; ++k) {
        ca[k].view = mMean[k].view;
        ca[k].depthSlice = WGPU_DEPTH_SLICE_UNDEFINED;
        ca[k].loadOp = frame.sample <= 1 ? WGPULoadOp_Clear : WGPULoadOp_Load;
        ca[k].storeOp = WGPUStoreOp_Store;
    }
    WGPURenderPassDescriptor rpd{};
    rpd.colorAttachmentCount = 3;
    rpd.colorAttachments = ca;
    WGPURenderPassEncoder pass = wgpuCommandEncoderBeginRenderPass(enc, &rpd);
    const double w = 1.0 / std::max(1u, frame.sample);
    const WGPUColor weight{w, w, w, w};
    wgpuRenderPassEncoderSetBlendConstant(pass, &weight);
    wgpuRenderPassEncoderSetPipeline(pass, mSamplePipe);
    wgpuRenderPassEncoderSetBindGroup(pass, 0, group, 0, nullptr);
    wgpuRenderPassEncoderDraw(pass, 3, 1, 0, 0);
    wgpuRenderPassEncoderEnd(pass);
    wgpuRenderPassEncoderRelease(pass);
    wgpuBindGroupRelease(group);
}

void HeatLayer::over(const WgpuContext& ctx, WGPUCommandEncoder enc, WGPUTextureView target,
                     WGPUTextureFormat format, WGPUTextureView light) {
    if (!mOn || !mMean[0].view) return;
    auto& pipe = mOverPipes[format];
    if (!pipe) {
        WGPUBlendState blend{};
        blend.color = {WGPUBlendOperation_Add, WGPUBlendFactor_One, WGPUBlendFactor_OneMinusSrcAlpha};
        blend.alpha = blend.color;
        WGPUColorTargetState t{};
        t.format = format;
        t.blend = &blend;
        t.writeMask = WGPUColorWriteMask_All;
        WGPUFragmentState frag{};
        frag.module = mModule;
        frag.entryPoint = wgpuStr("fs_over");
        frag.targetCount = 1;
        frag.targets = &t;
        WGPURenderPipelineDescriptor rpd{};
        rpd.label = wgpuStr("heat_over");
        rpd.layout = mOverLayout;
        rpd.vertex.module = mModule;
        rpd.vertex.entryPoint = wgpuStr("vs_main");
        rpd.primitive.topology = WGPUPrimitiveTopology_TriangleList;
        rpd.multisample.count = 1;
        rpd.multisample.mask = 0xFFFFFFFFu;
        rpd.fragment = &frag;
        pipe = wgpuDeviceCreateRenderPipeline(ctx.device, &rpd);
    }
    WGPUBindGroupEntry e[4]{};
    for (uint32_t k = 0; k < 4; ++k) {
        e[k].binding = k;
        e[k].textureView = k < 3 ? mMean[k].view : light;
    }
    WGPUBindGroupDescriptor bgd{};
    bgd.layout = mOverBGL;
    bgd.entryCount = 4;
    bgd.entries = e;
    WGPUBindGroup group = wgpuDeviceCreateBindGroup(ctx.device, &bgd);
    WGPURenderPassColorAttachment ca{};
    ca.view = target;
    ca.depthSlice = WGPU_DEPTH_SLICE_UNDEFINED;
    ca.loadOp = WGPULoadOp_Load;
    ca.storeOp = WGPUStoreOp_Store;
    WGPURenderPassDescriptor rpd{};
    rpd.colorAttachmentCount = 1;
    rpd.colorAttachments = &ca;
    WGPURenderPassEncoder pass = wgpuCommandEncoderBeginRenderPass(enc, &rpd);
    wgpuRenderPassEncoderSetPipeline(pass, pipe);
    wgpuRenderPassEncoderSetBindGroup(pass, 0, group, 0, nullptr);
    wgpuRenderPassEncoderDraw(pass, 3, 1, 0, 0);
    wgpuRenderPassEncoderEnd(pass);
    wgpuRenderPassEncoderRelease(pass);
    wgpuBindGroupRelease(group);
}

void HeatLayer::release() {
    for (auto& t : mMean) t.release();
    for (auto* b : {&mUbo, &mData, &mGrid}) if (*b) { wgpuBufferRelease(*b); *b = nullptr; }
    mDataBytes = 0;
    for (auto& [format, pipe] : mOverPipes) if (pipe) wgpuRenderPipelineRelease(pipe);
    mOverPipes.clear();
    if (mSamplePipe) { wgpuRenderPipelineRelease(mSamplePipe); mSamplePipe = nullptr; }
    if (mOverLayout) { wgpuPipelineLayoutRelease(mOverLayout); mOverLayout = nullptr; }
    for (auto* l : {&mSampleBGL, &mOverBGL}) if (*l) { wgpuBindGroupLayoutRelease(*l); *l = nullptr; }
    if (mModule) { wgpuShaderModuleRelease(mModule); mModule = nullptr; }
}

} // namespace sexcrandr::wgpu_app
