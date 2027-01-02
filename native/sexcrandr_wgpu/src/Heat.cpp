#include "Heat.h"

#include <utility>
#include <algorithm>
#include <cmath>
#include <cstring>
#include <stdexcept>

namespace sexcrandr::wgpu_app {
namespace {

constexpr float kPlays = 14.0f;    // seconds the film lasts at its normal speed: the smoke's own clock
constexpr float kGridMm = 0.25f;
constexpr float kCopperCells = 2000.0f; // the most cells along a face for the copper's map
constexpr float kReachMm = 3.0f;   // a body may stand out this far from its footprint's box
constexpr size_t kPlumes = 6;
constexpr size_t kRow = 10;       // numbers in a part's row (field.wgsl, fieldBody)
constexpr size_t kScreen = 10;  // the numbers of a display before its dots, sixteen of which are one number (field.wgsl)

// lamps.wgsl. Its measure is light on the board: the studio's lamps give a level surface kStudioLight in the scene's units (the sum of
// DeferredRenderer's four panels), which is taken to be kStudioLux. That is a choice, the light of a desk at work (EN 12464-1): the scene
// says how its lamps stand to one another and not how bright they are.
constexpr float kStudioLight = 2.72f, kStudioLux = 500.0f;
// A lamp whose data sheet is not known: 720 mcd across 20 degrees, a common 3 mm one at 20 mA (Stanley FY3863X), are 0.1 lm in all.
constexpr float kLumens = 0.1f;
struct LampGpu { float chip[4], body[4], up[4], light[4], resin[4], reach[4]; };
constexpr size_t kLampHead = 16, kMostLamps = 256;
constexpr float kLamp = 4.0f;     // from here to 5 the part grid says how bright a lamp is (field.wgsl, fieldGlow)
constexpr float kLamps = 10.0f;   // and from here on, before the numbers go to the shader, which lamp of a film it is

struct alignas(16) FieldUbo {
    float inv[16];
    float cells[4];   // left and top of the cells, mm; their two pitches, mm
    float board[4];   // bottom and top faces, mm; how much of the map there is; its kind: 0 none, 1 heat, 2 copper
    uint32_t size[4]; // cells across and down; the part grid across and down
    uint32_t from[4]; // the shades' count; where the faces, the parts' rows and the part grid begin
    uint32_t more[4]; // where the shades begin
};
struct FieldsUbo {
    FieldUbo of[2];  // the one shown, and the one it takes the place of
    float over[4];   // how far the change is
};

struct alignas(16) HeatUbo {
    float invViewProj[16];
    float board[4];  // the board's diagonal, mm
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

// What the marks of a map say of its parts.
std::map<std::string, int> saysOf(const Json& doc) {
    std::map<std::string, int> says;
    for (const auto& mark : doc.value("marks", Json::array())) {
        const std::string pad = mark.value("pad", "");
        // whether a hand can touch it, when that is what the map is of
        const std::string hand = mark.value("touch", "");
        const int say = !hand.empty() ? hand == "ok" ? CopperMap::Safe : hand == "near" ? CopperMap::Past : hand == "unknown" ? CopperMap::Nothing : CopperMap::Fault
                      : mark.value("fault", false) ? CopperMap::Fault : mark.contains("over") ? CopperMap::Past : CopperMap::Named;
        int& had = says[pad.substr(0, pad.find('.'))]; // a pad is `U3.2`
        had = std::max(had, say);
    }
    return says;
}

// Colours as the hub writes them, `#rrggbb`.
std::vector<float> shadesOf(const Json& colors) {
    std::vector<float> out;
    for (const auto& c : colors) {
        const std::string hex = c;
        const unsigned rgb = hex.size() == 7 ? unsigned(std::stoul(hex.substr(1), nullptr, 16)) : 0;
        for (int shift : {16, 8, 0}) out.push_back(float(rgb >> shift & 255) / 255.0f);
    }
    if (out.size() < 6) throw std::runtime_error("Invalid map: colors");
    return out;
}

std::vector<uint16_t> words(const std::string& text) {
    const auto bytes = base64(text);
    std::vector<uint16_t> out(bytes.size() / 2);
    for (size_t i = 0; i < out.size(); ++i) out[i] = uint16_t(bytes[2 * i] | bytes[2 * i + 1] << 8);
    return out;
}

} // namespace

// `{"lamps": [{"ref": "D1", "mcd": 720, "deg": 20, "nm": 590}]}`
static std::map<std::string, LampRating> ratedOf(const Json& doc) {
    std::map<std::string, LampRating> out;
    if (!doc.contains("lamps") || !doc["lamps"].is_array()) return out;
    for (const auto& l : doc["lamps"]) {
        if (!l.is_object() || !l.contains("ref") || !l["ref"].is_string()) continue;
        const auto of = [&](const char* key, float most) { return l.contains(key) && l[key].is_number() ? std::clamp(l[key].get<float>(), 0.0f, most) : 0.0f; };
        out[l["ref"].get<std::string>()] = {of("mcd", 1e6f), of("deg", 170.0f), of("nm", 780.0f)};
    }
    return out;
}

// The colour of light of one wavelength, linear, as near as a screen has it. The CIE 1931 observer by the sums of Gaussians of Wyman, Sloan
// and Shirley, Simple Analytic Approximations to the CIE XYZ Color Matching Functions, JCGT 2013. What no screen shows is brought in with white.
static std::array<float, 3> spectral(float nm) {
    const auto g = [&](float a, float mid, float below, float above) {
        const float t = (nm - mid) * (nm < mid ? below : above);
        return a * std::exp(-0.5f * t * t);
    };
    const float x = g(0.362f, 442.0f, 0.0624f, 0.0374f) + g(1.056f, 599.8f, 0.0264f, 0.0323f) + g(-0.065f, 501.1f, 0.0490f, 0.0382f);
    const float y = g(0.821f, 568.8f, 0.0213f, 0.0247f) + g(0.286f, 530.9f, 0.0613f, 0.0322f);
    const float z = g(1.217f, 437.0f, 0.0845f, 0.0278f) + g(0.681f, 459.0f, 0.0385f, 0.0725f);
    std::array<float, 3> c{3.2406f * x - 1.5372f * y - 0.4986f * z, -0.9689f * x + 1.8758f * y + 0.0415f * z, 0.0557f * x - 0.2040f * y + 1.0570f * z};
    const float least = std::min(0.0f, std::min(c[0], std::min(c[1], c[2])));
    float most = 1e-6f;
    for (float& v : c) most = std::max(most, v -= least);
    for (float& v : c) v = std::max(v / most, 0.002f);
    return c;
}

HeatFilm HeatFilm::read(const std::filesystem::path& path) {
    const Json doc = readJson(path);
    HeatFilm f;
    f.ambient = doc.value("ambient_c", 25.0f);
    f.high = doc.value("high", 100.0f);
    f.x0 = doc.at("x0");
    f.y0 = doc.at("y0");
    f.pitch = doc.at("pitch");
    f.scale = doc.value("scale", 1.0f);
    f.nx = doc.at("nx");
    f.ny = doc.at("ny");
    f.at = doc.at("at").get<std::vector<double>>();
    const Json& colors = doc.at("colors");
    f.shades = shadesOf(colors.is_object() ? colors.at("dark") : colors);
    if (doc.value("copper", false)) {
        f.copper = true;
        const uint64_t all = uint64_t(f.nx) * f.ny * 2 * f.at.size();
        if (f.at.empty() || !f.nx || !f.ny || uint64_t(f.nx) * f.ny > (1u << 22) || all > (1u << 28) || !(f.pitch > 0.0f))
            throw std::runtime_error("Invalid film of a circuit");
        // each instant is runs of the same step, its value and then how many there are, less one
        f.steps.reserve(all);
        for (const auto& frame : doc.at("frames")) {
            const auto runs = base64(frame.get_ref<const std::string&>());
            for (size_t i = 0; i + 1 < runs.size() && f.steps.size() < all; i += 2) f.steps.insert(f.steps.end(), size_t(runs[i + 1]) + 1, runs[i]);
        }
        if (f.steps.size() != all) throw std::runtime_error("Invalid film of a circuit");
        f.says = saysOf(doc);
        const Json lamps = doc.value("lights", Json::object());
        for (const auto& [ref, levels] : lamps.items()) {
            auto of = levels.get<std::vector<float>>();
            if (of.size() == f.at.size()) f.lights[ref] = std::move(of);
        }
        f.rated = ratedOf(doc);
        return f;
    }
    f.faces = words(doc.at("faces").get_ref<const std::string&>());
    const uint64_t cells = uint64_t(f.nx) * f.ny;
    if (f.at.empty() || !cells || cells > (1u << 22) || !(f.pitch > 0.0f) || f.faces.size() != cells * 2 * f.at.size())
        throw std::runtime_error("Invalid heat film");
    for (const auto& [ref, body] : doc.at("bodies").items()) {
        Part p;
        p.high = std::max(0.01f, body.at("high").get<float>());
        p.back = body.value("back", false);
        p.box = body.at("box").get<std::array<float, 4>>();
        p.reach = body.value("reach", 0.0f);
        p.nx = body.at("nx");
        p.ny = body.at("ny");
        p.cells = words(body.at("cells").get_ref<const std::string&>());
        if (p.nx && p.ny && p.cells.size() == uint64_t(p.nx) * p.ny * 6 * f.at.size()) f.parts[ref] = std::move(p);
    }
    for (const auto& e : doc.at("events"))
        if (e.value("kind", "") == "limit") f.limits.push_back({e.at("at"), e.at("ref")});
    return f;
}

CopperMap CopperMap::read(const std::filesystem::path& path) {
    const Json whole = readJson(path);
    const Json& doc = whole.contains("map") ? whole.at("map") : whole;
    CopperMap m;
    if (doc.value("live", false)) {
        const HeatFilm f = HeatFilm::read(path); // written the same way: one instant, of whose cells they are
        m.x0 = f.x0; m.y0 = f.y0; m.pitch = f.pitch; m.nx = f.nx; m.ny = f.ny;
        m.shades = f.shades; m.whose = f.steps; m.says = f.says;
        m.nets = doc.at("nets").get<std::vector<std::string>>();
        m.ways.assign(m.nets.size() + 1, 0.0f);
        m.low = doc.at("range").at(0); m.high = std::max(m.low + 1e-6f, doc.at("range").at(1).get<float>());
        for (const auto& lamp : doc.value("lamps", Json::array())) m.lights[lamp.at("ref").get<std::string>()] = 0.0f;
        m.rated = ratedOf(doc);
        for (const auto& act : doc.value("acts", Json::array())) m.acts.push_back(act.at("ref"));
        for (const auto& s : doc.value("screens", Json::array())) {
            CopperMap::Screen one;
            one.at = s.at("at").get<std::array<float, 2>>();
            one.across = s.at("across").get<std::array<float, 2>>();
            one.down = s.at("down").get<std::array<float, 2>>();
            one.back = s.value("back", false);
            one.wide = s.at("wide");
            one.tall = s.at("tall");
            if (one.wide && one.tall && one.wide % 16 == 0 && one.wide <= 1024 && one.tall <= 1024) m.screens[s.at("ref").get<std::string>()] = std::move(one);
        }
        m.faces.resize(m.whose.size());
        for (size_t i = 0; i < m.whose.size(); ++i) m.faces[i] = m.whose[i] && m.whose[i] <= m.nets.size() ? 0.0f : -1.0f;
        return m;
    }
    const Json& colors = doc.at("colors");
    m.shades = shadesOf(colors.is_object() ? colors.at("dark") : colors);
    const float last = std::max<float>(1.0f, float(m.shades.size() / 3 - 1));
    float box[4] = {1e9f, 1e9f, -1e9f, -1e9f};
    auto each = [&](auto&& take) {
        for (const auto& layer : doc.at("layers")) {
            const std::string name = layer.at("name");
            if (name != "F.Cu" && name != "B.Cu") continue;
            for (const auto& step : layer.at("steps"))
                take(name == "B.Cu", std::max(0.0f, step.at(0).get<float>()) / last, step.at(1));
        }
    };
    each([&](bool, float, const Json& rings) {
        for (const auto& ring : rings)
            for (size_t i = 0; i + 1 < ring.size(); i += 2) {
                const float x = ring[i].get<float>() * 1e-3f, y = ring[i + 1].get<float>() * 1e-3f;
                box[0] = std::min(box[0], x); box[1] = std::min(box[1], y);
                box[2] = std::max(box[2], x); box[3] = std::max(box[3], y);
            }
    });
    if (!(box[2] > box[0] && box[3] > box[1]) || box[2] - box[0] > 2000.0f || box[3] - box[1] > 2000.0f)
        throw std::runtime_error("Nothing of the map is on the board's outer faces");
    m.pitch = std::max(0.05f, std::max(box[2] - box[0], box[3] - box[1]) / kCopperCells);
    // an empty cell all round, so that nothing runs on past the copper
    m.x0 = box[0] - 1.5f * m.pitch;
    m.y0 = box[1] - 1.5f * m.pitch;
    m.nx = uint32_t(std::ceil((box[2] - m.x0) / m.pitch)) + 2;
    m.ny = uint32_t(std::ceil((box[3] - m.y0) / m.pitch)) + 2;
    const size_t cells = size_t(m.nx) * m.ny;
    m.faces.assign(cells * 2, -1.0f);
    // Each step over the last, by the non-zero rule along the middle of each row.
    std::vector<std::vector<std::pair<float, int>>> rows(m.ny);
    each([&](bool back, float way, const Json& rings) {
        for (auto& row : rows) row.clear();
        for (const auto& ring : rings) {
            const size_t n = ring.size() / 2;
            for (size_t i = 0; i < n; ++i) {
                const size_t k = (i + 1) % n;
                const float ax = ring[2 * i].get<float>() * 1e-3f, ay = ring[2 * i + 1].get<float>() * 1e-3f;
                const float bx = ring[2 * k].get<float>() * 1e-3f, by = ring[2 * k + 1].get<float>() * 1e-3f;
                if (ay == by) continue;
                const int turn = by > ay ? 1 : -1;
                const int from = std::max(0, int(std::ceil((std::min(ay, by) - m.y0) / m.pitch - 0.5f)));
                const int to = std::min(int(m.ny), int(std::ceil((std::max(ay, by) - m.y0) / m.pitch - 0.5f)));
                for (int j = from; j < to; ++j) {
                    const float y = m.y0 + (j + 0.5f) * m.pitch;
                    rows[j].push_back({ax + (y - ay) / (by - ay) * (bx - ax), turn});
                }
            }
        }
        for (uint32_t j = 0; j < m.ny; ++j) {
            auto& row = rows[j];
            std::sort(row.begin(), row.end());
            int wind = 0;
            for (size_t i = 0; i + 1 < row.size(); ++i) {
                wind += row[i].second;
                if (!wind) continue;
                const int a = std::max(0, int(std::ceil((row[i].first - m.x0) / m.pitch - 0.5f)));
                const int b = std::min(int(m.nx), int(std::ceil((row[i + 1].first - m.x0) / m.pitch - 0.5f)));
                for (int x = a; x < b; ++x) m.faces[(back ? cells : 0) + size_t(j) * m.nx + x] = way;
            }
        }
    });
    m.says = saysOf(doc);
    const Json lamps = doc.value("lights", Json::object());
    for (const auto& [ref, level] : lamps.items()) m.lights[ref] = std::clamp(level.get<float>(), 0.0f, 1.0f);
    m.rated = ratedOf(doc);
    return m;
}

bool CopperMap::now(const Json& said) {
    if (whose.empty() || !said.is_object()) return false;
    constexpr float kSeen = 0.004f; // a change under a step of a screen's 256
    bool changed = false, copper = false;
    const Json volts = said.value("nets", Json::object()), lit = said.value("lights", Json::object());
    for (size_t i = 0; i < nets.size(); ++i) {
        const auto v = volts.find(nets[i]);
        if (v == volts.end() || !v->is_number()) continue;
        const float way = std::clamp((v->get<float>() - low) / (high - low), 0.0f, 1.0f);
        if (std::fabs(way - ways[i + 1]) < kSeen) continue;
        ways[i + 1] = way;
        copper = true;
    }
    if (copper) for (size_t i = 0; i < faces.size(); ++i) if (faces[i] >= 0.0f) faces[i] = ways[whose[i]];
    for (auto& [ref, level] : lights) {
        const auto v = lit.find(ref);
        if (v == lit.end() || !v->is_number()) continue;
        const float to = std::clamp(v->get<float>(), -float(Fault), 1.0f); // (below 0: what it says, as a mark does)
        if (std::fabs(to - level) < kSeen && (to > 0.0f) == (level > 0.0f)) continue;
        level = to;
        changed = true;
    }
    const Json shown = said.value("screens", Json::object());
    for (auto& [ref, screen] : screens) {
        const auto v = shown.find(ref);
        if (v == shown.end() || !v->is_object()) continue;
        std::vector<uint8_t> dots = base64(v->value("dots", ""));
        if (dots.size() != size_t(screen.wide / 8) * screen.tall) dots.clear();
        const float level = std::clamp(v->value("level", 0.0f), 0.0f, 1.0f);
        if (dots == screen.dots && std::fabs(level - screen.level) < kSeen) continue;
        screen.fresh = true;
        screen.dots = std::move(dots);
        screen.level = level;
        changed = true;
    }
    return changed || copper;
}

std::vector<std::array<float, 6>> HeatLayer::newPictures() {
    std::vector<std::array<float, 6>> out;
    for (auto& [ref, s] : mNow.copper.screens) {
        if (std::exchange(s.fresh, false)) out.push_back({s.at[0], s.at[1], s.across[0], s.across[1], s.down[0], s.down[1]});
    }
    return out;
}

float HeatFilm::played(double s) const {
    return kPlays * float(std::sqrt(std::max(0.0, s) / std::max(1e-6, at.back())));
}

void HeatLayer::createPipelines(const WgpuContext& ctx, const std::filesystem::path& shaders) {
    if (mSamplePipe) return;
    mModule = ctx.loadShaderFile(shaders / "heat.wgsl");
    WGPUBindGroupLayoutEntry e[2]{};
    e[0].binding = 0;
    e[0].visibility = WGPUShaderStage_Fragment;
    e[0].buffer.type = WGPUBufferBindingType_Uniform;
    e[1].binding = 1;
    e[1].visibility = WGPUShaderStage_Fragment;
    e[1].texture.viewDimension = WGPUTextureViewDimension_2D;
    e[1].texture.sampleType = WGPUTextureSampleType_Depth;
    WGPUBindGroupLayoutDescriptor bgl{};
    bgl.entryCount = 2;
    bgl.entries = e;
    mSampleBGL = wgpuDeviceCreateBindGroupLayout(ctx.device, &bgl);
    e[1].binding = 0;
    e[1].texture.sampleType = WGPUTextureSampleType_UnfilterableFloat;
    bgl.entryCount = 1;
    bgl.entries = &e[1];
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
    WGPUColorTargetState kept{};
    kept.format = WGPUTextureFormat_RGBA16Float;
    kept.blend = &mean;
    kept.writeMask = WGPUColorWriteMask_All;
    WGPUFragmentState frag{};
    frag.module = mModule;
    frag.entryPoint = wgpuStr("fs_sample");
    frag.targetCount = 1;
    frag.targets = &kept;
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
void HeatLayer::Told::place(const sexcrandr::SceneManifest& scene, const std::map<std::string, Lens>& lenses) {
    placed = true;
    rows.clear();
    if (!warms) {
        bright.clear();
        lensed.clear();
        // every part is asked for, so that none takes its neighbour's
        standOver(scene, copper.x0, copper.y0, copper.nx * copper.pitch, copper.ny * copper.pitch, [&](const std::string& ref) {
            const auto found = copper.says.find(ref);
            const auto lamp = copper.lights.find(ref);
            const float say = found == copper.says.end() ? 0.0f : float(found->second);
            if (!copper.whose.empty() && lamp != copper.lights.end() && say < float(CopperMap::Fault)) {
                bright.push_back(&lamp->second);
                lensed.push_back(lenses.count(ref) > 0);
                return kLamps + float(bright.size() - 1);
            }
            if (lamp == copper.lights.end() || say >= float(CopperMap::Fault)) return say;
            return lenses.count(ref) ? float(CopperMap::Named) : kLamp + 0.999f * lamp->second;
        });
        return;
    }
    if (film.copper) {
        lamps.clear();
        lensed.clear();
        standOver(scene, film.x0, film.y0, film.nx * film.pitch, film.ny * film.pitch, [&](const std::string& ref) {
            const auto found = film.says.find(ref);
            const auto lamp = film.lights.find(ref);
            if (lamp == film.lights.end() || (found != film.says.end() && found->second == CopperMap::Fault))
                return found == film.says.end() ? 0.0f : float(found->second);
            lamps.push_back(&lamp->second);
            lensed.push_back(lenses.count(ref) > 0);
            return kLamps + float(lamps.size() - 1);
        });
        return;
    }
    standOver(scene, film.x0, film.y0, film.nx * film.pitch, film.ny * film.pitch, [&](const std::string& ref) {
        const auto found = film.parts.find(ref);
        if (found == film.parts.end()) return -1.0f;
        rows.push_back(&found->second);
        return float(rows.size() - 1);
    });
}

template <class Row>
void HeatLayer::Told::standOver(const sexcrandr::SceneManifest& scene, float x0, float y0, float wide, float high, Row&& of) {
    gridW = uint32_t(std::clamp(std::ceil(wide / kGridMm), 1.0f, 2048.0f));
    gridH = uint32_t(std::clamp(std::ceil(high / kGridMm), 1.0f, 2048.0f));
    const float dx = wide / gridW, dy = high / gridH;
    const size_t cells = size_t(gridW) * gridH;
    grid.assign(cells * 2, -1.0f);
    std::vector<float> best(cells * 2, 1e30f);
    for (const auto& c : scene.components) {
        const float row = of(c.ref);
        if (row < 0.0f) continue;
        const auto& b = c.bounds;
        const float area = std::max(0.0f, b[2] - b[0]) * std::max(0.0f, b[3] - b[1]);
        const int i0 = std::max(0, int((b[0] - kReachMm - x0) / dx));
        const int j0 = std::max(0, int((b[1] - kReachMm - y0) / dy));
        const int i1 = std::min(int(gridW) - 1, int((b[2] + kReachMm - x0) / dx));
        const int j1 = std::min(int(gridH) - 1, int((b[3] + kReachMm - y0) / dy));
        for (int j = j0; j <= j1; ++j) {
            for (int i = i0; i <= i1; ++i) {
                const float x = x0 + (i + 0.5f) * dx, y = y0 + (j + 0.5f) * dy;
                const float ox = std::max({b[0] - x, x - b[2], 0.0f}), oy = std::max({b[1] - y, y - b[3], 0.0f});
                const float off = std::hypot(ox, oy);
                if (off > kReachMm) continue;
                // Inside a box the smallest wins, outside every box the nearest.
                const float rank = off > 0.0f ? 1e6f + off : std::min(area, 9e5f);
                for (int side = 0; side < 2; ++side) {
                    // A lead comes through to the other side, but what stands there goes first.
                    const float r = rank + (c.bottom() == (side == 1) ? 0.0f : 1e7f);
                    const size_t at = side * cells + size_t(j) * gridW + i;
                    if (r < best[at]) { best[at] = r; grid[at] = row; }
                }
            }
        }
    }
}

WGPUBindGroupLayout HeatLayer::mapLayout(const WgpuContext& ctx) {
    if (mFieldBGL) return mFieldBGL;
    WGPUBindGroupLayoutEntry e[3]{};
    for (uint32_t i = 0; i < 3; ++i) {
        e[i].binding = i;
        e[i].visibility = WGPUShaderStage_Fragment | WGPUShaderStage_Compute;
        e[i].buffer.type = i ? WGPUBufferBindingType_ReadOnlyStorage : WGPUBufferBindingType_Uniform;
    }
    WGPUBindGroupLayoutDescriptor bgl{};
    bgl.entryCount = 3;
    bgl.entries = e;
    return mFieldBGL = wgpuDeviceCreateBindGroupLayout(ctx.device, &bgl);
}

WGPUBindGroup HeatLayer::mapGroup(const WgpuContext& ctx) {
    if (mFieldBG) return mFieldBG;
    if (!mFieldUbo) {
        const FieldsUbo none{};
        mFieldUbo = ctx.createBuffer(nullptr, sizeof(FieldsUbo), WGPUBufferUsage_Uniform | WGPUBufferUsage_CopyDst | WGPUBufferUsage_CopySrc, "field_ubo");
        wgpuQueueWriteBuffer(ctx.queue, mFieldUbo, 0, &none, sizeof(none));
    }
    if (!mData) {
        const float none[4]{};
        mData = ctx.createBuffer(none, sizeof(none), WGPUBufferUsage_Storage | WGPUBufferUsage_CopyDst | WGPUBufferUsage_CopySrc, "field_at");
        mDataBytes = sizeof(none);
    }
    if (!mLamps) {
        const std::vector<uint8_t> none(kLampHead + kMostLamps * sizeof(LampGpu));
        mLamps = ctx.createBuffer(none.data(), none.size(), WGPUBufferUsage_Storage | WGPUBufferUsage_CopyDst | WGPUBufferUsage_CopySrc, "lamps");
    }
    WGPUBindGroupEntry e[3]{};
    e[2].binding = 2; e[2].buffer = mLamps; e[2].size = WGPU_WHOLE_SIZE;
    e[0].binding = 0; e[0].buffer = mFieldUbo; e[0].size = sizeof(FieldsUbo);
    e[1].binding = 1; e[1].buffer = mData; e[1].size = WGPU_WHOLE_SIZE;
    WGPUBindGroupDescriptor bgd{};
    bgd.layout = mapLayout(ctx);
    bgd.entryCount = 3;
    bgd.entries = e;
    return mFieldBG = wgpuDeviceCreateBindGroup(ctx.device, &bgd);
}

void HeatLayer::hide() {
    mFresh = false;
    if (mFade > 0.0f && mNow.any()) { mWas = std::move(mNow); mOver = 0.0f; }
    else if (mFade > 0.0f && !mWas.any()) mOver = 0.0f; // the first comes over the board itself
    else if (mFade <= 0.0f) { mWas = {}; mOver = 1.0f; }
    mNow = {};
}

void HeatLayer::pass(float seconds) {
    if (!fading()) return;
    mOver = std::min(1.0f, mOver + std::min(seconds / std::max(mFade, 1e-3f), 0.125f));
    if (!fading()) { mWas = {}; mFresh = false; }
}

float HeatLayer::Told::level(const std::string& ref) const {
    if (!warms) {
        const auto l = copper.lights.find(ref);
        const auto says = copper.says.find(ref);
        return l == copper.lights.end() || (says != copper.says.end() && says->second == CopperMap::Fault) ? 0.0f : std::max(0.0f, l->second);
    }
    const auto l = film.lights.find(ref);
    const auto says = film.says.find(ref);
    if (l == film.lights.end() || (says != film.says.end() && says->second == CopperMap::Fault)) return 0.0f;
    const auto [i, f] = between(film.at, film.seconds(way));
    const size_t next = std::min(i + 1, film.at.size() - 1);
    return std::clamp(l->second[i] + (l->second[next] - l->second[i]) * f, 0.0f, 1.0f);
}

std::map<std::string, float> HeatLayer::lit() const {
    std::map<std::string, float> out;
    const auto add = [&](const auto& lights) { for (const auto& lamp : lights) out[lamp.first] = mNow.level(lamp.first); };
    if (mNow.warms) add(mNow.film.lights);
    else add(mNow.copper.lights);
    return out;
}

void HeatLayer::writeLamps(const WgpuContext& ctx, const Mat4& assembly, float over) {
    std::vector<LampGpu> lit;
    if (active()) for (const auto& [ref, lens] : mLenses) {
        const float level = mBlend * (over * mNow.level(ref) + (1.0f - over) * mWas.level(ref));
        if (level < 1e-4f || lit.size() == kMostLamps) continue;
        const auto& rated = mNow.warms ? mNow.film.rated : mNow.copper.rated;
        const auto own = rated.find(ref);
        const Vec3 size = lens.hi - lens.lo, middle = (lens.lo + lens.hi) * 0.5f;
        const Vec3 along{std::fabs(lens.toward.x), std::fabs(lens.toward.y), std::fabs(lens.toward.z)};
        const float tall = dot(size, along);
        const float radius = 0.5f * std::min({size.x + along.x, size.y + along.y, size.z + along.z}); // (its length is not in question)
        const float deg = own != rated.end() && own->second.deg > 0 ? own->second.deg : lens.domed ? 20.0f : 120.0f;
        const float power = std::max(0.5f, std::log(0.5f) / std::log(std::cos(deg * 0.5f * 3.14159265f / 180.0f)));
        const float flux = 2.0f * 3.14159265f / (power + 1.0f);
        const float candela = own != rated.end() && own->second.mcd > 0 ? own->second.mcd * 1e-3f : kLumens / flux;
        const float deep = tall * (lens.domed ? 0.58f : 0.7f); // from the chip to the tip
        const Vec3 chip = middle + lens.toward * (tall * 0.5f - deep);
        // Light that has gone through coloured resin is of a deeper colour than the resin is by day.
        std::array<float, 3> c;
        for (int k = 0; k < 3; ++k) c[k] = lens.color[k] * lens.color[k];
        if (own != rated.end() && own->second.nm >= 400) c = spectral(own->second.nm);
        const float luma = std::max(1e-3f, 0.2126f * c[0] + 0.7152f * c[1] + 0.0722f * c[2]);
        const float whole = level * candela * kStudioLight / kStudioLux / luma;
        const Vec3 at = assembly.transformPoint(chip), mid = assembly.transformPoint(middle), up = normalize(assembly.transformDir(lens.toward));
        LampGpu l{};
        l.chip[0] = at.x; l.chip[1] = at.y; l.chip[2] = at.z; l.chip[3] = 0.2f * radius;
        l.body[0] = mid.x; l.body[1] = mid.y; l.body[2] = mid.z; l.body[3] = radius;
        l.up[0] = up.x; l.up[1] = up.y; l.up[2] = up.z; l.up[3] = power;
        // Its light is of about one wavelength: the resin dims it, and its colour stays.
        const float passes = (c[0] * lens.color[0] + c[1] * lens.color[1] + c[2] * lens.color[2]) / std::max(1e-4f, c[0] + c[1] + c[2]);
        for (int k = 0; k < 3; ++k) { l.light[k] = c[k] * whole; l.resin[k] = std::clamp(passes, 0.004f, 1.0f); }
        l.light[3] = 1.0f - std::exp(-deep * 1000.0f / lens.scatter);
        l.resin[3] = lens.scatter;
        l.reach[0] = 0.5f * length(size);
        l.reach[1] = flux;
        // The data sheet is of what leaves the resin. In it the light goes about 1.25 times as far as from the chip to the tip (test/sexcrandr/resin_test.py).
        // And out of a body of index n light spreads over n squared as much of the directions: what is seen of it is as much weaker (Veach 1997, 5.2).
        constexpr float kIndex = 1.5f; // IOR in pathtrace.wgsl
        l.reach[2] = std::pow(l.resin[0], -1.25f * deep / 0.004f) / (kIndex * kIndex);
        lit.push_back(l);
    }
    if (lit.empty() && !mLampsLit) return;
    mLampsLit = !lit.empty();
    const uint32_t head[4] = {uint32_t(lit.size()), 0, 0, 0};
    wgpuQueueWriteBuffer(ctx.queue, mLamps, 0, head, sizeof(head));
    if (!lit.empty()) wgpuQueueWriteBuffer(ctx.queue, mLamps, kLampHead, lit.data(), lit.size() * sizeof(LampGpu));
}

void HeatLayer::prepare(const WgpuContext& ctx, const sexcrandr::SceneManifest& scene, const Mat4& assembly) {
    mapGroup(ctx);
    FieldsUbo u{};
    u.over[0] = 1.0f;
    writeLamps(ctx, assembly, mOver * mOver * (3.0f - 2.0f * mOver));
    if (!active()) { wgpuQueueWriteBuffer(ctx.queue, mFieldUbo, 0, &u, sizeof(u)); return; }
    const Mat4 back = inverseMat4(assembly);
    std::vector<float> data;
    size_t base = 0; // where this one's numbers begin
    for (int which = 0; which < 2; ++which) {
        Told& told = which ? mWas : mNow;
        if (!told.any()) continue;
        if (!told.placed) { told.place(scene, mLenses); mFresh = false; }
        const HeatFilm& film = told.film;
        const std::vector<float>& shades = told.warms ? film.shades : told.copper.shades;
        const uint32_t nx = told.warms ? film.nx : told.copper.nx, ny = told.warms ? film.ny : told.copper.ny;
        const size_t cells = size_t(nx) * ny * 2;
        const size_t faces = base + shades.size(), rows = faces + cells;
        const size_t grid = rows + (told.warms ? told.rows.size() * kRow : 0), after = grid + told.grid.size();
        size_t end = after;
        if (told.warms) for (const auto* p : told.rows) end += size_t(p->nx) * p->ny * 6;
        else for (const auto& [ref, s] : told.copper.screens) end += kScreen + size_t(s.wide / 16) * s.tall;
        if (!mFresh) {
            data.reserve(end + 1);
            // the scale is what is shown; a surface's own colour is in light
            for (float v : shades) data.push_back(v <= 0.04045f ? v / 12.92f : std::pow((v + 0.055f) / 1.055f, 2.4f));
            if (told.warms) {
                const auto [i, f] = between(film.at, film.seconds(told.way));
                const size_t next = std::min(i + 1, film.at.size() - 1);
                const float unit = film.scale / std::max(0.1f, film.high - film.ambient);
                auto put = [&, i = i, f = f](const std::vector<uint16_t>& from, size_t n) {
                    const uint16_t *a = &from[i * n], *b = &from[next * n];
                    for (size_t c = 0; c < n; ++c) data.push_back((a[c] + (float(b[c]) - a[c]) * f) * unit);
                };
                if (film.copper) {
                    const uint8_t *a = &film.steps[i * cells], *b = &film.steps[next * cells];
                    const float last = std::max<float>(1.0f, float(shades.size() / 3 - 1));
                    for (size_t c = 0; c < cells; ++c) {
                        // where only one of the two has a value, that one stands
                        const float from = a[c] ? a[c] : b[c], to = b[c] ? b[c] : a[c];
                        data.push_back(from > 0.0f ? (from + (to - from) * f - 1.0f) / last : -1.0f);
                    }
                    for (float v : told.grid) {
                        if (v >= kLamps && told.lensed[size_t(v - kLamps)]) {
                            v = float(CopperMap::Named);
                        } else if (v >= kLamps) {
                            const auto& lamp = *told.lamps[size_t(v - kLamps)];
                            v = kLamp + 0.999f * std::clamp(lamp[i] + (lamp[next] - lamp[i]) * f, 0.0f, 1.0f);
                        }
                        data.push_back(v);
                    }
                } else {
                put(film.faces, cells);
                size_t at = after;
                for (const auto* p : told.rows) {
                    data.insert(data.end(), p->box.begin(), p->box.end());
                    data.insert(data.end(), {p->high, p->back ? 1.0f : 0.0f, p->reach, float(p->nx), float(p->ny), float(at)});
                    at += size_t(p->nx) * p->ny * 6;
                }
                data.insert(data.end(), told.grid.begin(), told.grid.end());
                for (const auto* p : told.rows) put(p->cells, size_t(p->nx) * p->ny * 6);
                }
            } else {
                data.insert(data.end(), told.copper.faces.begin(), told.copper.faces.end());
                for (float v : told.grid) {
                    const float l = v >= kLamps ? *told.bright[size_t(v - kLamps)] : 0.0f;
                    data.push_back(v < kLamps ? v : l < 0.0f ? -l : told.lensed[size_t(v - kLamps)] ? float(CopperMap::Named) : kLamp + 0.999f * l);
                }
                for (const auto& [ref, s] : told.copper.screens) {
                    data.insert(data.end(), {s.at[0], s.at[1], s.across[0], s.across[1], s.down[0], s.down[1], s.back ? 1.0f : 0.0f,
                                             float(s.wide), float(s.tall), s.dots.empty() ? 0.0f : s.level});
                    for (size_t i = 0; i < size_t(s.wide / 16) * s.tall; ++i)
                        data.push_back(s.dots.empty() ? 0.0f : float(s.dots[2 * i] * 256 + s.dots[2 * i + 1]));
                }
            }
        }
        FieldUbo& of = u.of[which];
        std::memcpy(of.inv, back.m, sizeof(of.inv));
        of.cells[0] = told.warms ? film.x0 : told.copper.x0; of.cells[1] = told.warms ? film.y0 : told.copper.y0;
        of.cells[2] = of.cells[3] = told.warms ? film.pitch : told.copper.pitch;
        of.board[0] = scene.boardYBot_mm; of.board[1] = scene.boardYTop_mm; of.board[2] = mBlend; of.board[3] = told.warms && !film.copper ? 1.0f : 2.0f;
        of.size[0] = nx; of.size[1] = ny; of.size[2] = told.gridW; of.size[3] = told.gridH;
        of.from[0] = uint32_t(shades.size() / 3); of.from[1] = uint32_t(faces); of.from[2] = uint32_t(rows); of.from[3] = uint32_t(grid);
        of.more[0] = uint32_t(base); of.more[1] = uint32_t(after); of.more[2] = told.warms ? 0u : uint32_t(told.copper.screens.size());
        base = end;
    }
    if (!mFresh && !data.empty()) {
        const size_t bytes = data.size() * sizeof(float);
        if (bytes != mDataBytes) {
            if (mData) wgpuBufferRelease(mData);
            mData = ctx.createBuffer(nullptr, bytes, WGPUBufferUsage_Storage | WGPUBufferUsage_CopyDst | WGPUBufferUsage_CopySrc, "field_at");
            mDataBytes = bytes;
            wgpuBindGroupRelease(mFieldBG);
            mFieldBG = nullptr;
            mapGroup(ctx);
        }
        wgpuQueueWriteBuffer(ctx.queue, mData, 0, data.data(), bytes);
        mFresh = true;
    }
    // it sets off and arrives gently
    u.over[0] = mOver * mOver * (3.0f - 2.0f * mOver);
    wgpuQueueWriteBuffer(ctx.queue, mFieldUbo, 0, &u, sizeof(u));
}

void HeatLayer::sample(const WgpuContext& ctx, WGPUCommandEncoder enc, const sexcrandr::SceneManifest& scene,
                       const std::filesystem::path& shaders, const Frame& frame, const Views& views,
                       uint32_t width, uint32_t height) {
    if (!smokes()) return;
    createPipelines(ctx, shaders);
    if (width != mWidth || height != mHeight || !mMean.view) {
        mMean.release();
        mMean = ctx.createRenderTarget(width, height, WGPUTextureFormat_RGBA16Float, 0, "smoke_mean");
        mWidth = width;
        mHeight = height;
    }
    const double now = mNow.film.seconds(mNow.way);
    HeatUbo u{};
    std::memcpy(u.invViewProj, frame.invViewProj.m, sizeof(u.invViewProj));
    u.board[0] = frame.diagM * 1000.0f;
    {
        const float clock = mNow.film.played(now);
        size_t n = 0;
        std::vector<std::string> seen;
        for (const auto& limit : mNow.film.limits) {
            if (n == kPlumes || limit.at > now) break;
            const auto part = mNow.film.parts.find(limit.ref);
            const auto where = std::find_if(scene.components.begin(), scene.components.end(),
                                            [&](const auto& c) { return c.ref == limit.ref; });
            if (part == mNow.film.parts.end() || where == scene.components.end() ||
                std::find(seen.begin(), seen.end(), limit.ref) != seen.end()) continue;
            seen.push_back(limit.ref);
            const auto& box = where->bounds;
            const float y = part->second.back ? scene.boardYBot_mm - part->second.high
                                              : scene.boardYTop_mm + part->second.high;
            const Vec3 from = frame.assembly.transformPoint(
                {(box[0] + box[2]) * 0.0005f, y * 0.001f, (box[1] + box[3]) * 0.0005f});
            const Vec3 up = frame.assembly.transformDir({0.0f, part->second.back ? -1.0f : 1.0f, 0.0f});
            const float burned = clock - mNow.film.played(limit.at);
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

    WGPUBindGroupEntry e[2]{};
    e[0].binding = 0; e[0].buffer = mUbo; e[0].size = sizeof(HeatUbo);
    e[1].binding = 1; e[1].textureView = views.depth;
    WGPUBindGroupDescriptor bgd{};
    bgd.layout = mSampleBGL;
    bgd.entryCount = 2;
    bgd.entries = e;
    WGPUBindGroup group = wgpuDeviceCreateBindGroup(ctx.device, &bgd);
    WGPURenderPassColorAttachment ca{};
    ca.view = mMean.view;
    ca.depthSlice = WGPU_DEPTH_SLICE_UNDEFINED;
    ca.loadOp = frame.sample <= 1 ? WGPULoadOp_Clear : WGPULoadOp_Load;
    ca.storeOp = WGPUStoreOp_Store;
    WGPURenderPassDescriptor rpd{};
    rpd.colorAttachmentCount = 1;
    rpd.colorAttachments = &ca;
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
                     WGPUTextureFormat format) {
    if (!smokes() || !mMean.view) return;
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
    WGPUBindGroupEntry e{};
    e.textureView = mMean.view;
    WGPUBindGroupDescriptor bgd{};
    bgd.layout = mOverBGL;
    bgd.entryCount = 1;
    bgd.entries = &e;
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
    if (mLamps) { wgpuBufferRelease(mLamps); mLamps = nullptr; }
    mLampsLit = false;
    mMean.release();
    if (mFieldBG) { wgpuBindGroupRelease(mFieldBG); mFieldBG = nullptr; }
    if (mFieldBGL) { wgpuBindGroupLayoutRelease(mFieldBGL); mFieldBGL = nullptr; }
    mFresh = false;
    for (auto* b : {&mUbo, &mFieldUbo, &mData}) if (*b) { wgpuBufferRelease(*b); *b = nullptr; }
    mDataBytes = 0;
    for (auto& [format, pipe] : mOverPipes) if (pipe) wgpuRenderPipelineRelease(pipe);
    mOverPipes.clear();
    if (mSamplePipe) { wgpuRenderPipelineRelease(mSamplePipe); mSamplePipe = nullptr; }
    if (mOverLayout) { wgpuPipelineLayoutRelease(mOverLayout); mOverLayout = nullptr; }
    for (auto* l : {&mSampleBGL, &mOverBGL}) if (*l) { wgpuBindGroupLayoutRelease(*l); *l = nullptr; }
    if (mModule) { wgpuShaderModuleRelease(mModule); mModule = nullptr; }
}

} // namespace sexcrandr::wgpu_app
