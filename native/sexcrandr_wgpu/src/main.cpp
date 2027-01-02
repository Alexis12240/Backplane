#include "ImGuiWgpu.h"
#include "NativeDialogs.h"
#include "Movie.h"
#include "Packed.h"
#include "Outlet.h"
#include "Live.h"
#include "Pictures.h"
#include "Shots.h"
#include "VecMath.h"
#include "Renderer.h"
#include "SceneConfig.h"
#include "Ui.h"
#include "WgpuContext.h"

#ifdef __APPLE__
#include "MacWindowStyle.h"
#endif

#ifndef SDL_MAIN_HANDLED
#define SDL_MAIN_HANDLED
#endif
#include <SDL.h>
#ifdef _WIN32
#include <SDL_syswm.h>
#endif
#include <imgui.h>
#include <imgui_impl_sdl2.h>

#include <algorithm>
#include <array>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <filesystem>
#include <fstream>
#include <functional>
#include <future>
#include <iostream>
#include <sstream>
#include <string>
#include <string_view>
#include <utility>
#include <vector>
#ifdef _WIN32
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#include <fcntl.h>
#include <io.h>
#else
#include <poll.h>
#include <unistd.h>
#endif

#include <stb_image_write.h>

using namespace sexcrandr;
using namespace sexcrandr::wgpu_app;

namespace {

#ifdef _WIN32
// Windows opens what a background process starts behind the window in use, and gives it no keys. A script's window comes over the others once, when it
// has a picture, and is one among them again; until it is clicked, Escape is heard for as long as it is the one on top.
class InFront {
  public:
    void tick(SDL_Window* window) {
        if (++mTurn < 3) return; // the first pictures
        if (mStep == 0) {
            mWindow = handle(window);
            if (!mWindow) return;
            place(HWND_TOPMOST);
            mSince = SDL_GetTicks64();
            mStep = 1;
        } else if (mStep == 1 && SDL_GetTicks64() - mSince > 300) {
            place(HWND_NOTOPMOST);
            mStep = 2;
        }
        const SHORT key = GetAsyncKeyState(VK_ESCAPE); // the low bit: pressed since the last time, however long a picture took
        const bool down = (key & 0x8000) != 0;
        if ((down || (key & 1)) && !mDown && GetForegroundWindow() != mWindow && onTop()) {
            SDL_Event e{};
            e.type = SDL_KEYDOWN;
            e.key.state = SDL_PRESSED;
            e.key.keysym.sym = SDLK_ESCAPE;
            SDL_PushEvent(&e);
        }
        mDown = down;
    }

  private:
    static HWND handle(SDL_Window* window) {
        SDL_SysWMinfo info;
        SDL_VERSION(&info.version);
        return SDL_GetWindowWMInfo(window, &info) ? info.info.win.window : nullptr;
    }
    void place(HWND after) const { SetWindowPos(mWindow, after, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); }
    bool onTop() const {
        RECT r{};
        GetWindowRect(mWindow, &r);
        return GetAncestor(WindowFromPoint({(r.left + r.right) / 2, (r.top + r.bottom) / 2}), GA_ROOT) == mWindow;
    }
    HWND mWindow = nullptr;
    int mStep = 0, mTurn = 0;
    Uint64 mSince = 0;
    bool mDown = false;
};
#endif

// Preserve single-byte visibility messages for older hosts. New actions
// are newline-delimited and may arrive split across arbitrary pipe reads.
// What a circuit worked by hand says of its displays is by far the longest line. More than this is no renderer's command.
constexpr size_t kLongestLine = size_t(4) << 20;
template<class Dispatch>
bool readControls(bool& visible, std::string& line, Dispatch dispatch) {
    // As much as has come at once: byte by byte, each was two calls to the system.
    std::array<char, 65536> came;
    for (;;) {
#ifdef _WIN32
        HANDLE input = GetStdHandle(STD_INPUT_HANDLE);
        DWORD available, count;
        if (!PeekNamedPipe(input, nullptr, 0, nullptr, &available, nullptr)) return false;
        if (!available) return true;
        if (!ReadFile(input, came.data(), static_cast<DWORD>(came.size()), &count, nullptr) || !count) return false;
#else
        pollfd input{STDIN_FILENO, POLLIN, 0};
        if (poll(&input, 1, 0) <= 0) return true;
        const ssize_t count = read(STDIN_FILENO, came.data(), came.size());
        if (count <= 0) return false;
#endif
        const std::string_view text(came.data(), static_cast<size_t>(count));
        for (size_t at = 0; at < text.size();) {
            if (line.empty() && (text[at] == '1' || text[at] == '0')) {
                visible = text[at++] == '1';
                continue;
            }
            const size_t end = std::min(text.find('\n', at), text.size());
            line += text.substr(at, end - at);
            if (line.size() > kLongestLine) return false;
            at = end + 1;
            if (end == text.size()) break;
            if (!line.empty()) dispatch(line);
            line.clear();
        }
    }
}

// A renderer started with --wait has its shaders ready before there is a scene: the
// first `load` names it. What was said around it is kept for the session.
std::optional<std::string> waitScene(bool& visible, std::string& control, std::vector<std::string>& early) {
    std::optional<std::string> scene;
    while (readControls(visible, control, [&](const std::string& line) {
        if (!scene && line.rfind("load ", 0) == 0) scene = line.substr(5);
        else early.push_back(line);
    })) {
        if (scene) return scene;
        SDL_Delay(4);
    }
    return scene;
}

std::vector<uint8_t> readBytes(const std::filesystem::path& p) {
    std::ifstream f(p, std::ios::binary | std::ios::ate);
    if (!f) return {};
    auto sz = f.tellg();
    std::vector<uint8_t> out(static_cast<size_t>(sz));
    f.seekg(0);
    f.read(reinterpret_cast<char*>(out.data()), sz);
    return out;
}

Vec3 hexToLinear(const std::string& hex) {
    if (hex.size() < 7 || hex[0] != '#') return {1.0f, 1.0f, 1.0f};
    unsigned rgb = static_cast<unsigned>(std::stoul(hex.substr(1), nullptr, 16));
    auto lin = [](unsigned u) {
        float c = static_cast<float>(u & 255u) / 255.0f;
        return c <= 0.04045f ? c / 12.92f : std::pow((c + 0.055f) / 1.055f, 2.4f);
    };
    return {lin(rgb >> 16), lin(rgb >> 8), lin(rgb)};
}

void fitBoard(CameraState& cam, const SceneManifest& m, float aspect) {
    float radius = 0.0005f * std::hypot(m.boardSizeX_mm, m.boardSizeZ_mm);
    cam.distanceM = radius * 1.12f *
        std::hypot(1.0f, cam.focalLengthMm * std::min(1.0f, aspect / 1.5f) / 12.0f / std::min(1.0f, aspect));
    cam.targetOffset = {0.0f, (m.boardYTop_mm - m.boardYBot_mm) * 0.0005f, 0.0f};
    cam.autoFocus = true;
    cam.onSurface = false;
    cam.lensFromM = cam.distanceM;
}

void applyShotPreset(CameraState& cam, Json& s, const Json& schema, std::string shot,
                     const SceneManifest& m, float aspect) {
    if (!schema["shots"].contains(shot)) shot = "hero";
    s["shot"] = shot;
    s["flip"] = (shot == "bottom");
    s["turntable"] = false;
    const auto& preset = schema["shots"][shot];
    cam.yawDeg = preset[0].get<float>();
    cam.pitchDeg = preset[1].get<float>();
    cam.autoFocus = true;
    cam.focalLengthMm = s["focal"].get<float>();
    if (preset.size() == 2) {
        fitBoard(cam, m, aspect);
        return;
    }
    const float diag = 0.001f * std::hypot(m.boardSizeX_mm, m.boardSizeZ_mm);
    cam.distanceM = cam.lensFromM = diag * preset[2].get<float>();
    cam.onSurface = false;
    s["focal"] = preset[3];
    cam.focalLengthMm = preset[3].get<float>();
    cam.targetOffset = {
        diag * preset[4].get<float>(),
        0.001f * preset[6].get<float>(),
        diag * preset[5].get<float>(),
    };
}

// `background 0|1|RRGGBB`: the dark studio, the light one, or the light one painted in a colour.
bool backgroundCommand(Json& s, const std::string& line) {
    if (line.rfind("background ", 0) != 0) return false;
    const std::string v = line.substr(11);
    const bool hex = v.size() == 6 && v.find_first_not_of("0123456789abcdefABCDEF") == std::string::npos;
    if (!hex && v != "0" && v != "1") return true;
    s["bg"] = v == "0" ? 0 : 1;
    s["bgColor"] = hex ? static_cast<int>(std::stoul(v, nullptr, 16)) : -1;
    return true;
}

RenderSettings settingsFromJson(const Json& s, const Json& schema, const SceneManifest& manifest,
                                const std::filesystem::path& assetsDir,
                                const WgpuContext& ctx, DeferredRenderer& renderer) {
    RenderSettings rs;
    rs.bgMode = s.value("bg", 0);
    rs.bgColor = s.value("bgColor", -1);
    rs.hdriIndex = s.value("hdri", 0);
    rs.toneMode = s.value("tone", 0);
    rs.flipBack = s.value("flip", false);
    rs.showBoard = s.value("body", 0) != 2;
    rs.showComponents = s.value("components", true);
    rs.showSolder = s.value("solder", true);
    rs.showMat = s.value("mat", true);
    rs.showSilkscreen = s.value("silk", true);
    rs.showCopperOnly = s.value("copper", false);
    rs.chromePreview = s.value("chromePreview", false) || s.value("chrome", false);
    rs.realtime = s.value("realtime", false);

    rs.exposure = s.value("exposure", 0.0f);
    rs.keyIntensity = s.value("key", 1.0f);
    rs.envIntensity = s.value("env", 1.0f);
    rs.envRotationDeg = s.value("rotation", 0.0f);
    rs.maskOpacity = s.value("mask", true) ? s.value("opacity", 100.0f) * 0.01f : 0.0f;
    rs.bakedAO = s.value("ao", 0.95f);
    rs.normalStrength = 1.15f * s.value("relief", 1.0f);
    rs.clearCoatScale = s.value("coat", 1.0f);
    rs.roughnessScale = s.value("rough", 1.0f);
    rs.bloomAmount = s.value("bloom", true) ? 1.0f : 0.0f;

    const std::string tintHex = s.value("tint", std::string("#ffffff"));
    rs.maskTint = hexToLinear(tintHex);
    rs.hasCustomTint = (rs.maskTint.x < 0.999f || rs.maskTint.y < 0.999f || rs.maskTint.z < 0.999f);
    size_t finIdx = static_cast<size_t>(std::max(0, s.value("finish", 0)));
    if (schema.contains("finishes") && finIdx < schema["finishes"].size()) {
        const auto& fin = schema["finishes"][finIdx];
        if (fin.size() >= 5 && fin[1].get<std::string>() == tintHex && !fin[4].get<std::string>().empty()) {
            rs.maskBare = hexToLinear(fin[4].get<std::string>());
        } else {
            rs.maskBare = rs.maskTint * 0.55f;
        }
    }

    if (rs.hdriIndex > 0 && schema.contains("hdris") && static_cast<size_t>(rs.hdriIndex) < schema["hdris"].size()) {
        std::string hdrRel = schema["hdris"][rs.hdriIndex][1].get<std::string>();
        auto hdrFile = assetsDir / hdrRel;
        if (!hdrRel.empty() && std::filesystem::is_regular_file(hdrFile)) {
            renderer.loadHdriIfNeeded(ctx, hdrFile);
        } else {
            rs.hdriIndex = 0;
        }
    }
    // A cut: the share of the width, the depth and the height that is left (the window says Z for the height).
    const auto share = [&](const char* axis, bool from) {
        if (!s.value(std::string("clip") + axis, false)) return 0.0f;
        return std::clamp(s.value(std::string(from ? "min" : "max") + axis, from ? 0.0f : 100.0f) * 0.01f, 0.0f, 1.0f);
    };
    renderer.cutTo(rs, {share("X", true), share("Z", true), share("Y", true)},
                   {share("X", false), share("Z", false), share("Y", false)});
    (void)manifest;
    return rs;
}

struct CameraAxes { Vec3 eye, right, up, fwd; float perDepth; }; // perDepth: view height over depth

CameraAxes cameraAxes(const CameraState& camera, float aspect) {
    const float focalEff = camera.focalLengthMm * std::min(1.0f, aspect / 1.5f);
    const float yaw = camera.yawDeg * kDeg2Rad;
    const float pitch = std::clamp(camera.pitchDeg, -89.5f, 89.5f) * kDeg2Rad;
    const Vec3 back{std::cos(pitch) * std::sin(yaw), std::sin(pitch), std::cos(pitch) * std::cos(yaw)};
    const Vec3 baseUp{-std::sin(yaw) * std::sin(pitch), std::cos(pitch),
                      -std::cos(yaw) * std::sin(pitch)};
    const Vec3 fwd = back * -1.0f;
    const float roll = camera.rollDeg * kDeg2Rad;
    const Vec3 right = normalize(cross(fwd, baseUp)) * std::cos(roll) + baseUp * std::sin(roll);
    return {camera.targetOffset + back * camera.distanceM, right, cross(right, fwd), fwd,
            24.0f / std::max(1.0f, focalEff)};
}

// Screen-space pan by fractions of the view height, so the board follows the pointer.
void panCamera(CameraState& camera, float aspect, float dx, float dy) {
    const auto axes = cameraAxes(camera, aspect);
    // Drag right (dx>0) -> board moves right -> target moves left (-right)
    // Drag down  (dy>0) -> board moves down  -> target moves up   (+up)
    camera.targetOffset += (axes.up * dy - axes.right * dx) * (camera.distanceM * axes.perDepth);
}

// Put the target as deep as what is seen at (x, y), measured from the centre in view heights. The
// view stays as it is; the next move is then measured from the thing looked at. From a target left
// behind it or in front of it, one step of the wheel was a leap or nothing at all.
void anchorCamera(CameraState& cam, const DeferredRenderer& renderer, const Json& s, float aspect, float x, float y) {
    if (cam.ortho) return;
    const auto axes = cameraAxes(cam, aspect);
    const Vec3 dir = axes.fwd + (axes.right * x - axes.up * y) * axes.perDepth;
    const float depth = renderer.depthAlong(axes.eye, dir, s.value("flip", false), s.value("components", true));
    if (depth <= 0.001f) return;
    cam.targetOffset = axes.eye + axes.fwd * depth;
    cam.distanceM = depth;
    cam.onSurface = true;
}

// Whose part is seen at (x, y), measured from the centre in view heights: "" for none.
std::string pickPart(const WgpuContext& ctx, DeferredRenderer& renderer, const CameraState& cam, const Json& s,
                     float aspect, float x, float y) {
    const auto axes = cameraAxes(cam, aspect);
    const Vec3 off = (axes.right * x - axes.up * y) * axes.perDepth;
    const bool flat = s.value("ortho", false);
    return renderer.partAlong(ctx, flat ? axes.eye + off * cam.distanceM : axes.eye,
                              flat ? axes.fwd : normalize(axes.fwd + off), s.value("flip", false));
}

// `look YAW PITCH ROLL DISTANCE X Y Z`: where the view before this one stood, in degrees and metres.
bool lookFrom(CameraState& cam, Json& s, const SceneManifest& m, float aspect, const std::string& line) {
    std::istringstream in(line);
    std::string op;
    float v[7];
    if (!(in >> op) || op != "look") return false;
    for (float& x : v) if (!(in >> x) || !std::isfinite(x)) return true;
    fitBoard(cam, m, aspect);
    cam.yawDeg = std::remainder(v[0], 360.0f);
    cam.pitchDeg = std::clamp(v[1], -89.5f, 89.5f);
    cam.rollDeg = std::remainder(v[2], 360.0f);
    cam.distanceM = std::max(0.002f, v[3]);
    cam.targetOffset = {v[4], v[5], v[6]};
    s["shot"] = "custom";
    s["flip"] = false;
    return true;
}

// Nearer than this there is no more to see, and the camera would be in the parts.
constexpr float kNearestM = 0.012f;

// Zoom by z about (x, y). The board stays in sight: no farther than twice where it fills the view.
void zoomCamera(CameraState& cam, const DeferredRenderer& renderer, const Json& s, const SceneManifest& m,
                float aspect, float z, float x, float y) {
    anchorCamera(cam, renderer, s, aspect, x, y);
    CameraState whole = cam;
    fitBoard(whole, m, aspect);
    const float before = cam.distanceM;
    cam.distanceM = z > 1.0f ? std::max(before / z, std::min(before, kNearestM))
                             : std::min(before / z, std::max(before, 2.0f * whole.distanceM));
    const float shift = 1.0f - before / cam.distanceM;
    panCamera(cam, aspect, x * shift, y * shift);
}

// A picture of a moving view is joined with the ones before it (Past.h), so two samples are enough
// where the GPU has time for them. It rests on more.
constexpr uint32_t kMovingSamples = 2, kRestingSamples = 8;

// Whether the traced picture is worth a look before all its samples are there: with the grain sieved out, and only
// on a computer where the rest is still a while away. On a fast one the finished picture is the next thing seen.
constexpr uint32_t kSievedFrom = 8;
bool sieveNow(uint32_t samples, uint32_t all, double tookMs) {
    return samples >= kSievedFrom && samples % 8 == 0 && samples < all && tookMs / samples * (all - samples) > 300.0;
}

// `put KEY VALUE`: a number of the window's own panel (ui_schema.json), which `set` has only switches of. Its bounds are the panel's; a
// board colour (`finish`) brings its tint, coat and roughness.
bool putCommand(Json& s, const Json& schema, const std::string& line) {
    std::istringstream in(line);
    std::string op, key;
    float v = 0.0f;
    if (!(in >> op) || op != "put") return false;
    if (!(in >> key >> v) || !std::isfinite(v) || !s.contains(key) || !s[key].is_number()) return true;
    struct Bounds { const char* key; float least, most; };
    const auto last = [&](const char* list) { return schema.contains(list) ? float(schema[list].size()) - 1.0f : 0.0f; };
    const Bounds bounds[] = {
        {"hdri", 0, last("hdris")}, {"finish", 0, last("finishes")}, {"env", 0, 2.5f}, {"key", 0, 5}, {"rotation", -180, 180},
        {"opacity", 0, 100}, {"minX", 0, 100}, {"maxX", 0, 100}, {"minY", 0, 100}, {"maxY", 0, 100}, {"minZ", 0, 100}, {"maxZ", 0, 100},
    };
    for (const auto& b : bounds) {
        if (key != b.key) continue;
        v = std::clamp(v, b.least, std::max(b.least, b.most));
        if (key != "hdri" && key != "finish") {
            s[key] = v;
            return true;
        }
        s[key] = int(v);
        if (key == "finish" && schema.contains("finishes")) {
            const auto& f = schema["finishes"][int(v)];
            s["tint"] = f[1];
            s["coat"] = f[2];
            s["rough"] = f[3];
        }
    }
    return true;
}

// The heat film (Heat.h): `heat FILE` shows one, `heat` takes it away, `way 0..1` is where along it
// the picture stands, `fade SECONDS` how long the next one takes to come, `smoke 0|1` is the illustration over a part past its limit.
bool heatCommand(DeferredRenderer& renderer, const std::string& line) {
    std::istringstream in(line);
    std::string op;
    in >> op;
    float x = 0.0f;
    if (op == "heat") {
        if (line.size() <= 5) renderer.heat().hide();
        else {
            try {
                renderer.heat().show(HeatFilm::read(line.substr(5)));
            } catch (const std::exception& e) {
                std::cerr << "[sexcrandr_wgpu] " << e.what() << "\n";
                renderer.heat().hide();
            }
        }
    } else if (op == "map") {
        if (line.size() <= 4) renderer.heat().hide();
        else {
            try {
                renderer.heat().show(CopperMap::read(line.substr(4)));
            } catch (const std::exception& e) {
                std::cerr << "[sexcrandr_wgpu] " << e.what() << "\n";
                renderer.heat().hide();
            }
        }
    } else if (op == "fade" && in >> x && std::isfinite(x)) {
        renderer.heat().setFade(x);
        return true; // the picture stays as it is
    } else if (op == "blend" && in >> x && std::isfinite(x)) renderer.heat().setBlend(x);
    else if (op == "way" && in >> x && std::isfinite(x)) renderer.heat().setWay(x);
    else if (op == "smoke" && in >> x) renderer.heat().setSmoke(x != 0.0f);
    else return false;
    renderer.resetAccumulation();
    return true;
}

// The film `heat FILE` names, read away from the picture: it is megabytes of text, and a view on the move stood still for it. What is said of
// the simulation meanwhile is about this film, and waits for it.
class FilmReader {
  public:
    // Whether the line was taken: it starts a film, or waits for the one that is read.
    bool take(const std::string& op, const std::string& line) {
        if (op == "heat" || op == "map") { // another takes its place
            if (mFilm.valid()) mDropped.push_back(std::move(mFilm));
            mFilm = {};
            mSince.clear();
            if (op == "map" || line.size() <= 5) return false;
            mFilm = std::async(std::launch::async, [path = line.substr(5)] { return HeatFilm::read(path); });
            return true;
        }
        if (!mFilm.valid() || (op != "way" && op != "smoke" && op != "fade" && op != "blend" && op != "now" && op != "pose")) return false;
        mSince.push_back(line);
        return true;
    }
    // Shows it once it is read. True then, and `said` is what waited for it.
    bool ready(DeferredRenderer& renderer, std::vector<std::string>& said) {
        using namespace std::chrono_literals;
        mDropped.erase(std::remove_if(mDropped.begin(), mDropped.end(), [](auto& f) { return f.wait_for(0s) == std::future_status::ready; }), mDropped.end());
        if (!mFilm.valid() || mFilm.wait_for(0s) != std::future_status::ready) return false;
        try {
            renderer.heat().show(mFilm.get());
        } catch (const std::exception& e) {
            std::cerr << "[sexcrandr_wgpu] " << e.what() << "\n";
            renderer.heat().hide();
        }
        renderer.resetAccumulation();
        said = std::exchange(mSince, {});
        return true;
    }

  private:
    std::future<HeatFilm> mFilm;
    std::vector<std::future<HeatFilm>> mDropped; // a future waits for its thread as it goes
    std::vector<std::string> mSince;
};

// A circuit worked by hand (Heat.h, CopperMap): `now JSON` is what it does, as the hub tells it, and `pose REF DOWN_MM TURN_DEG` where a
// hand has a part's cap or shaft. Whether the line was one of these, and whether the picture is another for it.
enum class Hand { No, Same, Changed };
Hand handCommand(const WgpuContext& ctx, DeferredRenderer& renderer, const std::string& line) {
    bool changed = false;
    if (line.rfind("now ", 0) == 0) changed = renderer.heat().now(Json::parse(line.substr(4), nullptr, false));
    else if (line.rfind("pose ", 0) == 0) {
        std::istringstream in(line.substr(5));
        std::string ref;
        float down = 0.0f, turn = 0.0f;
        if (in >> ref >> down >> turn && std::isfinite(down) && std::isfinite(turn))
            changed = renderer.pose(ctx, ref, std::clamp(down, 0.0f, 20.0f) * 0.001f, turn * kDeg2Rad);
    } else return Hand::No;
    if (changed) renderer.resetAccumulation();
    return changed ? Hand::Changed : Hand::Same;
}

// Without a graphics card, a picture is denoised from fewer samples, or a film would take hours.
bool gNoCard = false; // as the context found it
bool bySoftware() {
    const char* said = std::getenv("SEXCRANDR_SOFTWARE");
    return said && *said ? std::string_view(said) != "0" : gNoCard;
}

// `film SECONDS FILE`: once around the board from where the view stands, each picture as finished as a saved one, and a
// simulation warms meanwhile. `film N TOTAL` says how far it is, `film ok` or `film failed WHY` how it ended.
// `film stop` ends it. Nothing is left of a film that was not finished.
class Filming {
  public:
    static constexpr uint32_t kFps = 30;
    bool on() const { return mMovie != nullptr; }
    static constexpr uint32_t kWidth = 1920, kHeight = 1080;
    // Where a picture of the film is shown whole in one of `w` x `h`: left, top, width, height.
    static std::array<uint32_t, 4> within(uint32_t w, uint32_t h, uint32_t width = kWidth, uint32_t height = kHeight) {
        const uint32_t wide = std::max(1u, std::min(w, h * width / height)), high = std::max(1u, std::min(h, w * height / width));
        return {(w - wide) / 2, (h - high) / 2, wide, high};
    }
    // The last one so, black around it.
    std::vector<uint8_t> shown(uint32_t w, uint32_t h) const {
        std::vector<uint8_t> out(size_t(w) * h * 4, 0);
        for (size_t i = 3; i < out.size(); i += 4) out[i] = 255;
        const auto [left, top, wide, high] = within(w, h);
        for (uint32_t y = 0; y < high && !mPicture.empty(); ++y) {
            const uint32_t y0 = y * kHeight / high, y1 = std::max(y0 + 1, (y + 1) * kHeight / high);
            for (uint32_t x = 0; x < wide; ++x) {
                const uint32_t x0 = x * kWidth / wide, x1 = std::max(x0 + 1, (x + 1) * kWidth / wide);
                uint32_t sum[3] = {};
                for (uint32_t v = y0; v < y1; ++v)
                    for (uint32_t u = x0; u < x1; ++u)
                        for (int c = 0; c < 3; ++c) sum[c] += mPicture[(size_t(v) * kWidth + u) * 4 + c];
                uint8_t* to = &out[(size_t(top + y) * w + left + x) * 4];
                for (int c = 0; c < 3; ++c) to[c] = uint8_t(sum[c] / ((y1 - y0) * (x1 - x0)));
            }
        }
        return out;
    }
    uint32_t samples() const { return uint32_t(mSamples); }

    // True when the line was about a film.
    bool command(DeferredRenderer& renderer, const std::string& line, const CameraState& cam, const RenderSettings& rs,
                 int samples) {
        std::istringstream in(line);
        std::string op, file;
        if (!(in >> op) || op != "film") return false;
        float seconds = 0.0f;
        if (line == "film stop") {
            if (on()) end(renderer, "stopped");
            return true;
        }
        if (on() || !(in >> seconds) || !(seconds > 0.0f) || !std::getline(in >> std::ws, file) || file.empty()) return true;
        mFile = std::filesystem::u8path(file);
        std::string why;
        auto movie = Movie::open(mFile, kWidth, kHeight, kFps, why);
        if (movie) mMovie = std::make_unique<MovieQueue>(std::move(movie), size_t(kWidth) * kHeight * 4);
        else {
            std::cout << "film failed " << why << std::endl;
            return true;
        }
        mCam = cam;
        mRs = rs;
        mRs.pathtrace = mRs.useOidn = true;
        mRs.realtime = false;
        mSamples = samples;
        mShot = 0;
        mTotal = std::max(1, int(std::lround(std::min(seconds, 120.0f) * kFps)));
        mWay = renderer.heat().way();
        std::cout << "film 0 " << mTotal << std::endl;
        return true;
    }

    // Keeps a command for after the film. Of a simulation that plays meanwhile only the last instant counts.
    static void hold(std::vector<std::string>& later, const std::string& line) {
        if (!later.empty() && line.rfind("way ", 0) == 0 && later.back().rfind("way ", 0) == 0) later.back() = line;
        else later.push_back(line);
    }

    // The next picture. True while there is one to show.
    bool step(const WgpuContext& ctx, DeferredRenderer& renderer) {
        CameraState cam = mCam;
        cam.yawDeg = std::remainder(mCam.yawDeg + 360.0f * float(mShot) / float(mTotal), 360.0f);
        // It is hot for the last sixth, to be looked at.
        if (renderer.heat().warms()) renderer.heat().setWay(std::min(1.0f, 1.2f * float(mShot) / float(mTotal)));
        if (!renderer.renderStill(ctx, cam, mRs, kWidth, kHeight, mSamples, mPicture)) return end(renderer, "failed picture");
        if (!mMovie->add(mPicture)) return end(renderer, "failed encoder");
        std::cout << "film " << ++mShot << ' ' << mTotal << std::endl;
        if (mShot < mTotal) return true;
        return end(renderer, mMovie->close() ? "ok" : "failed encoder");
    }

    bool end(DeferredRenderer& renderer, const char* how) {
        if (!on()) return false;
        mMovie.reset();
        if (std::string_view(how) != "ok") {
            std::error_code gone;
            std::filesystem::remove(mFile, gone);
        }
        if (renderer.heat().warms()) renderer.heat().setWay(mWay);
        renderer.resetAccumulation();
        std::cout << "film " << how << std::endl;
        return false;
    }

  private:
    std::unique_ptr<MovieQueue> mMovie;
    std::filesystem::path mFile;
    std::vector<uint8_t> mPicture;
    CameraState mCam;
    RenderSettings mRs;
    int mSamples = 32, mShot = 0, mTotal = 0;
    float mWay = 1.0f;
};

// `--play FILE [--save FILE.mp4]`: a script of shots (Shots.h) in the window, at the pace of the clock, or as fast as the card draws them
// while they are saved. Every picture is a drawn one (the moving view's), so a second of film is a matter of seconds.
class Playing {
  public:
    static constexpr uint32_t kFps = 30;
    bool on() const { return mShots.has_value(); }
    bool flip() const { return mFlip; } // whether the last picture showed the back
    bool saving() const { return mMovie != nullptr; }
    float share() const { return mShots ? std::min(1.0f, mAt / mShots->seconds()) : 1.0f; }
    // Samples of a saved picture, which goes on from the ones before: twice as many look the same. A larger one needs fewer, for its pixels are finer.
    uint32_t finest() const { return mHeight > 1080 ? 2 : 4; }
    // A saved film is traced like a finished picture instead of drawn, `samples` new ones a picture (0: as many as suits the computer),
    // unless its script builds the board, for the tracer has it only whole.
    void live(Live&& circuit) { mLive = std::move(circuit); }
    // A heat film warms up while the shots play, and is hot for the last sixth, as in Filming; false leaves it where it stands.
    // `rate` simulated seconds go by in each of the film's instead, and at its end it stands still.
    void warm(bool on, float rate = 0.0f) { mWarm = on; mRate = rate; }
    void trace(int samples) { mTrace = samples > 0 ? uint32_t(samples) : bySoftware() ? 2u : 4u; }

    // Says `play began SECONDS` or `play failed WHY`.
    bool begin(DeferredRenderer& renderer, const SceneManifest& manifest, const std::filesystem::path& script,
               const std::filesystem::path& save, uint32_t width, uint32_t height) {
        try {
            const auto bytes = readBytes(script);
            mShots = Shots::read(std::string(bytes.begin(), bytes.end()), renderer, manifest);
        } catch (const std::exception& e) {
            std::cout << "play failed " << e.what() << std::endl;
            return false;
        }
        mAt = 0.0f;
        mShot = 0;
        mKey = mNext = -1;
        renderer.forgetKeys();
        mWidth = width & ~1u; // as an MP4 has them
        mHeight = height & ~1u;
        if (!save.empty()) {
            mFile = save;
            mPart = save;
            mPart.replace_filename("." + save.stem().string() + ".part.mp4"); // seen under its name when it is whole
            std::string why;
            // Without a card the pictures are here already, in the colours they were made in. (1 makes them ready as a card would, to try it: not
            // together with CpuFinish.)
            static const char* asked = std::getenv("SEXCRANDR_PACKED");
            mPacks = Movie::kPacks && Packed::fits(mWidth, mHeight) && (asked && *asked ? std::string_view(asked) != "0" : !gNoCard);
            auto movie = Movie::open(mPart, mWidth, mHeight, kFps, why, mPacks);
            if (movie) mMovie = std::make_unique<MovieQueue>(std::move(movie), mPacks ? Packed::bytes(mWidth, mHeight) : size_t(mWidth) * mHeight * 4);
            else {
                mShots.reset();
                std::cout << "play failed " << why << std::endl;
                return false;
            }
        }
        sayStep("film");
        std::cout << "play began " << mShots->seconds() << std::endl;
        return true;
    }

    uint32_t width() const { return mWidth; }
    uint32_t height() const { return mHeight; }

    // Puts the scene as it is at the moment that comes, `dt` seconds after the last. False when there is none left.
    bool pose(const WgpuContext& ctx, DeferredRenderer& renderer, CameraState& cam, RenderSettings& rs, float aspect, float dt) {
        const float before = mAt;
        if (mMovie) mAt = float(mShot) / float(kFps);
        else mAt += mFirst ? 0.0f : dt;
        mFirst = false;
        if (mAt >= mShots->seconds()) return false;
        Building built;
        cam.ortho = false;
        mCut = mShots->moment(mAt, before, aspect, cam, rs.flipBack, built) || mAt == 0.0f;
        if (mCut) renderer.forgetPast();
        mFlip = rs.flipBack;
        renderer.build(ctx, built);
        for (const auto& said : mLive.at(mShots->live(mAt))) handCommand(ctx, renderer, said);
        if (mWarm && renderer.heat().warms()) {
            if (mRate > 0.0f) renderer.heat().setSeconds(double(mRate) * mAt);
            else renderer.heat().setWay(std::min(1.0f, 1.2f * share()));
        }
        rs.bakedAO *= built.placed;
        rs.realtime = rs.waits = true;
        rs.pathtrace = rs.useOidn = rs.rtIndirect = false;
        renderer.resetAccumulation();
        return true;
    }

    // One picture of the film: drawn, and written. False when it has ended, well or not.
    bool step(const WgpuContext& ctx, DeferredRenderer& renderer, CameraState& cam, RenderSettings rs) {
        if (!pose(ctx, renderer, cam, rs, float(mWidth) / float(mHeight), 0.0f)) {
            bool whole = true;
            while (whole && mFetched.waiting()) whole = fetch(ctx);
            whole = mMovie->close() && whole;
            std::error_code failed;
            if (whole) std::filesystem::rename(mPart, mFile, failed);
            return end(ctx, renderer, whole && !failed ? "ok" : "failed encoder");
        }
        const bool traced = mTrace && !mShots->builds();
        static const char* asked = std::getenv("SEXCRANDR_LARGER");
        if (!mShot) choose(ctx, renderer, cam, rs, traced, asked ? std::clamp(float(std::atof(asked)), 1.0f, 3.0f) : 1.0f);
        // On the processor, and on a card that is slow at it, a large film is put together from pictures of half its width and height, or as many times smaller as asked
        // (past.wgsl).
        rs.larger = std::clamp(asked ? float(std::atof(asked)) : mSparing && mHeight > 1080 ? 2.0f : 1.0f, 1.0f, 3.0f);
        const auto width = uint32_t(std::lround(float(mWidth) / rs.larger)), height = uint32_t(std::lround(float(mHeight) / rs.larger));
        rs.larger = float(mHeight) / float(height);
        if (grown(width, rs.larger) != mWidth) rs.larger = 1.0f; // no such whole size
        rs.film = true;
        const bool half = rs.larger > 1.0f;
        const uint32_t samples = !mSparing ? finest() : half ? 1 : 2;
        if (half) renderer.lend(mMovie->spent());
        renderer.resize(ctx, half ? width : mWidth, half ? height : mHeight);
        if (traced) {
            static const bool alone = std::getenv("SEXCRANDR_ALONE") != nullptr; // to compare: nothing from the pictures before
            // One that others are made of is traced as often as they would have been, up to three of them: its grain would be in each. (A fourth shows no more.)
            uint32_t samplesMore = 1;
            const auto trace = [&] { rs.sure = samplesMore > 1; return renderer.renderTraced(ctx, cam, rs, mTrace * samplesMore, alone); };
            if (mCut || !mShot) mKey = mNext = -1;
            const bool still = !alone && !half && !renderer.heat().warms() && !renderer.heat().fading();
            const auto many = [](int pictures) { return uint32_t(std::clamp(pictures, 1, 3)); };
            if (mKey >= 0 && mNext < mShot) {
                mNext = still ? reach(mKey, cam, rs, float(mWidth) / float(mHeight)) : -1;
                if (mNext > mShot) {
                    const int now = std::exchange(mShot, mNext);
                    pose(ctx, renderer, cam, rs, float(mWidth) / float(mHeight), 0.0f);
                    rs.film = true;
                    samplesMore = many(mNext - mKey);
                    if (!trace()) return end(ctx, renderer, "failed picture");
                    renderer.keepKey(ctx);
                    mShot = now;
                    pose(ctx, renderer, cam, rs, float(mWidth) / float(mHeight), 0.0f);
                    rs.film = true;
                }
            }
            // The one that was traced ahead is made like the ones that lead to it, and so is no other to the eye.
            if (!(mNext >= mShot && renderer.renderBetween(ctx, cam, rs, float(mShot - mKey) / float(mNext - mKey)))) {
                const int reached = still ? reach(mShot, cam, rs, float(mWidth) / float(mHeight)) : -1;
                samplesMore = reached < 0 ? 1 : mCut ? 3 : many(reached - mShot); // the first has none before it
                if (!trace()) return end(ctx, renderer, "failed picture");
                mKey = mShot;
                mNext = -1;
                renderer.forgetKeys();
                if (!half) renderer.keepKey(ctx);
            } else if (mNext == mShot) mKey = mNext;
        } else {
            // What the mirrors show and the fine detail come from the pictures before: the first after a cut is made a few times over.
            for (int k = mCut ? kFirst : 1; k > 0; --k) {
                renderer.resetAccumulation();
                rs.unseen = k > 1;
                for (uint32_t i = 1; i <= samples; ++i) renderer.renderSample(ctx, cam, rs, renderer.offscreenView(), i == samples);
            }
        }
        if (half && renderer.byHand()) {
            if (!mMovie->add(renderer.readLarger(ctx))) return end(ctx, renderer, "failed encoder");
        } else {
            const WGPUTexture picture = half ? renderer.larger().texture : renderer.offscreen();
            if (mPacks) {
                const GpuTexture& packed = mPacked.pack(ctx, renderer.shaders(), picture, mWidth, mHeight);
                mFetched.begin(ctx, packed.texture, packed.width, packed.height);
            } else mFetched.begin(ctx, picture, mWidth, mHeight);
            return shown(ctx, renderer);
        }
        return said();
    }

    // How far the next traced picture can be from `key`, so that those between are made out of the two (Between.h), or -1.
    // Nothing but the camera may move, and that by little: what a mirror shows moves with it.
    int reach(int key, const CameraState& cam, const RenderSettings& rs, float aspect) const {
        static const char* asked = std::getenv("SEXCRANDR_BETWEEN"); // 0: each is traced; or the most that are not, one after the other
        const int most = asked ? std::atoi(asked) : 15;
        if (most <= 0) return -1;
        constexpr float kTurn = 0.027f; // of the distance
        constexpr float kLook = 10.0f;  // degrees that it looks another way from where it stands: both keys have the same light then, but not the same edges
        constexpr float kCloser = 1.1f; // times as near by the lens: a key has no more points than it was traced with
        const auto at = [&](int shot, CameraState& c) {
            Building built;
            bool flip = rs.flipBack;
            const float t = float(shot) / float(kFps);
            return t < mShots->seconds() && !mShots->moment(t, t - 1.0f / float(kFps), aspect, c, flip, built) && flip == rs.flipBack;
        };
        const auto eye = [](const CameraState& c) {
            const float yaw = c.yawDeg * kDeg2Rad, pitch = c.pitchDeg * kDeg2Rad;
            return c.targetOffset + Vec3{std::cos(pitch) * std::sin(yaw), std::sin(pitch), std::cos(pitch) * std::cos(yaw)} * c.distanceM;
        };
        CameraState from = cam, c = cam;
        at(key, from);
        std::vector<std::vector<std::string>> circuit{mLive.at(mShots->live(float(key) / float(kFps)))};
        int reached = -1;
        for (int k = key + 1; k <= key + 1 + most; ++k) {
            if (!at(k, c)) break;
            circuit.push_back(mLive.at(mShots->live(float(k) / float(kFps))));
            bool even = true;
            for (int i = 1; i < k - key && even; ++i) even = Live::between(circuit[size_t(i)], circuit.front(), circuit.back(), float(i) / float(k - key));
            if (!even) break;
            const Vec3 moved = eye(c) - eye(from);
            if (std::sqrt(dot(moved, moved)) > kTurn * std::min(c.distanceM, from.distanceM)) break;
            const Vec3 was = normalize(from.targetOffset - eye(from)), is = normalize(c.targetOffset - eye(c));
            if (dot(was, is) < std::cos(kLook * kDeg2Rad) || std::fabs(c.rollDeg - from.rollDeg) > kLook || c.ortho != from.ortho ||
                std::max(c.focalLengthMm, from.focalLengthMm) > kCloser * std::min(c.focalLengthMm, from.focalLengthMm)) break;
            reached = k;
        }
        return reached > key + 1 ? reached : -1;
    }

    // Whether the film is made the finest way or the sparing one. A card is asked for its first picture the finest way, and then for it again,
    // with its shaders ready: where that takes longer than a minute of film in half an hour has for one, the sparing way it is, to the end.
    void choose(const WgpuContext& ctx, DeferredRenderer& renderer, const CameraState& cam, RenderSettings rs, bool traced, float larger) {
        mSparing = bySoftware();
        if (mSparing) return;
        constexpr double kMost = 1.0; // s
        rs.film = true;
        // At the size it will have: a larger one would only fill the card's memory.
        renderer.resize(ctx, uint32_t(std::lround(float(mWidth) / larger)), uint32_t(std::lround(float(mHeight) / larger)));
        if (traced) renderer.ensureBvhForFlip(ctx, rs.flipBack); // once for the whole film, and not what is asked here
        double took = 0.0;
        for (int k = 0; k < 2; ++k) {
            const auto began = std::chrono::steady_clock::now();
            renderer.resetAccumulation();
            if (traced) renderer.renderTraced(ctx, cam, rs, mTrace);
            else for (uint32_t i = 1; i <= finest(); ++i) renderer.renderSample(ctx, cam, rs, renderer.offscreenView(), i == finest());
            renderer.readOffscreen(ctx);
            took = std::chrono::duration<double>(std::chrono::steady_clock::now() - began).count();
            sayStep(k ? "second picture" : "first picture");
            if (took <= kMost) break; // with its shaders to make, and quick all the same
        }
        if (static const char* limits = std::getenv("SEXCRANDR_LIMITS"); limits && traced) renderer.sayLimits(ctx);
        renderer.forgetPast();
        mSparing = took > kMost;
        std::cerr << "[sexcrandr_wgpu] Film: " << took << " s a picture the finest way" << (mSparing ? ", so the sparing one" : "") << std::endl;
    }

    // Leaves the board whole.
    bool end(const WgpuContext& ctx, DeferredRenderer& renderer, const char* how) {
        if (!on()) return false;
        mFetched.forget();
        mPacked.release();
        mMovie.reset();
        std::error_code gone;
        if (!mPart.empty()) std::filesystem::remove(mPart, gone);
        mPart.clear();
        mShots.reset();
        mFirst = true;
        renderer.build(ctx, {});
        renderer.forgetPast();
        renderer.resetAccumulation();
        std::cout << "play " << how << std::endl;
        return false;
    }

  private:
    // The oldest picture on its way here goes to the film.
    bool fetch(const WgpuContext& ctx) {
        static const bool timed = std::getenv("SEXCRANDR_PROFILE") != nullptr;
        const auto began = std::chrono::steady_clock::now();
        auto picture = mMovie->spent();
        mFetched.take(ctx, picture);
        if (timed) std::cout << "pass fetch " << std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - began).count() << std::endl;
        return mMovie->add(std::move(picture));
    }

    bool said() {
        ++mShot;
        if (mShot % kFps == 0) std::cout << "play " << int(100.0f * share()) << std::endl;
        return true;
    }
    bool shown(const WgpuContext& ctx, DeferredRenderer& renderer) {
        if (mFetched.waiting() > 1 && !fetch(ctx)) return end(ctx, renderer, "failed encoder");
        return said();
    }

    std::optional<Shots> mShots;
    Fetched mFetched;
    Packed mPacked;
    bool mPacks = false;
    int mKey = -1, mNext = -1; // pictures: the last that was traced and is written, and one that is traced ahead
    Live mLive;
    std::unique_ptr<MovieQueue> mMovie;
    std::filesystem::path mFile, mPart;
    bool mWarm = true;
    float mRate = 0.0f;
    uint32_t mTrace = 0;
    uint32_t mWidth = Filming::kWidth, mHeight = Filming::kHeight;
    float mAt = 0.0f;
    int mShot = 0;
    bool mFirst = true, mFlip = false, mCut = false, mSparing = false;
    static constexpr int kFirst = 6;
};

// While there is no board to show, a small picture of a made-up one is drawn twice and thrown away:
// with its shaders finished by then, the first of the real one comes seconds sooner.
void warmUp(const WgpuContext& ctx, DeferredRenderer& renderer, const Json& schema, Json s,
            const std::filesystem::path& assetsDir) {
    constexpr uint32_t kW = 192, kH = 128;
    const auto began = std::chrono::steady_clock::now();
    SceneManifest manifest;
    if (!renderer.loadSample(ctx, manifest)) return;
    renderer.resize(ctx, kW, kH);
    CameraState cam;
    applyShotPreset(cam, s, schema, "hero", manifest, float(kW) / float(kH));
    cam.focalLengthMm = s.value("focal", 85.0f);
    cam.fstop = s.value("aperture", 18.0f);
    cam.dofEnabled = s.value("dof", true);
    RenderSettings rs = settingsFromJson(s, schema, manifest, assetsDir, ctx, renderer);
    rs.realtime = rs.waits = true;
    renderer.light("A");
    renderer.resetAccumulation();
    for (int i = 0; i < 2; ++i) renderer.renderSample(ctx, cam, rs, renderer.offscreenView(), i == 1);
    renderer.readOffscreen(ctx);
    renderer.light("");
    // and once with a film over it: the shaders of its smoke were made as the first one began to play, and it stood still for them
    HeatFilm film;
    film.at = {0.0, 1.0};
    film.nx = film.ny = 1;
    film.pitch = 100.0f;
    film.faces.assign(4, 0);
    film.shades = {0, 0, 0, 1, 1, 1};
    film.limits.push_back({0.0, "A"});
    renderer.heat().show(std::move(film));
    renderer.resetAccumulation();
    renderer.renderSample(ctx, cam, rs, renderer.offscreenView(), true);
    renderer.readOffscreen(ctx);
    renderer.heat().hide();
    if (std::getenv("BACKPLANE_STUDIO_TIMING"))
        std::cout << "startup warm " << std::chrono::duration<double, std::milli>(
            std::chrono::steady_clock::now() - began).count() << " ms" << std::endl;
}

// ---- Streamed session (--serve) ----
// Text commands on stdin, one per line. On stdout a `frame` header line is
// followed by that many bytes of JPEG. The hub relays both to a browser.
// With --raw (a window on this machine) the header says `raw` and the bytes are
// the picture's opaque BGRA pixels. A renderer without it goes on with JPEG.
void showFrame(Outlet& out, std::vector<uint8_t> pixels, uint32_t w, uint32_t h, uint32_t samples,
               const CameraState& cam, const std::string& shot, bool raw) {
    out.show([pixels = std::move(pixels), w, h, samples, ortho = cam.ortho, shot, raw]() mutable {
        std::vector<uint8_t> bytes;
        if (raw) { // in a screen's order of colours, made on this thread: the other one has the next picture to draw
            bytes = std::move(pixels);
            for (size_t i = 0; i + 3 < bytes.size(); i += 4) {
                uint32_t p;
                std::memcpy(&p, &bytes[i], 4);
                p = 0xff000000u | (p & 0x0000ff00u) | ((p & 0xffu) << 16) | ((p >> 16) & 0xffu);
                std::memcpy(&bytes[i], &p, 4);
            }
        } else {
            bytes.reserve(w * h / 4);
            stbi_write_jpg_to_func([](void* to, void* from, int len) {
                auto* first = static_cast<uint8_t*>(from);
                static_cast<std::vector<uint8_t>*>(to)->insert(
                    static_cast<std::vector<uint8_t>*>(to)->end(), first, first + len);
            }, &bytes, static_cast<int>(w), static_cast<int>(h), 4, pixels.data(), samples ? 92 : 78);
        }
        std::ostringstream header;
        header << (raw ? "raw " : "frame ") << bytes.size() << ' ' << w << ' ' << h << ' ' << samples << ' '
               << (ortho ? 1 : 0) << ' ' << shot << '\n';
        return std::pair(header.str(), std::move(bytes));
    });
}

// How many samples a picture of a moving view gets: two where the card has the time, else one. What it had time for a moment ago is no
// reason to try again at once: a picture in more samples between two in one is seen as a shake.
class MovingSamples {
  public:
    uint32_t count() const { return mCount; }
    void took(double ms) {
        if (mCount == 1) {
            if (ms >= mLimit) return;
            mOne = ms;
            mCount = kMovingSamples;
        } else if (ms <= 16.0) {
            mLate = 0;
        } else if (++mLate == 4) {
            mCount = 1;
            mLate = 0;
            mLimit = mOne * 0.7;
        }
    }
    void rested() { mLimit = 5.0; mLate = 0; } // another view may be easier, and a card that slept is slow at first

  private:
    uint32_t mCount = 1;
    int mLate = 0;
    double mLimit = 5.0, mOne = 0.0;
};

// One movement, for the window's log: `pace PICTURES SECONDS LONGEST_MS DRAW_MS SAMPLES W H COMMANDS SEND_MS`. The longest is from a command to the picture
// that answers it, so a hand that stops is not counted.
struct Pace {
    using Clock = std::chrono::steady_clock;
    int pictures = 0, commands = 0;
    double longest = 0, drawn = 0;
    uint32_t samples = 0;
    Clock::time_point first, last;
    static double ms(Clock::duration d) { return std::chrono::duration<double, std::milli>(d).count(); }
    void add(Clock::time_point asked, Clock::time_point began, uint32_t n) {
        last = Clock::now();
        if (!pictures++) first = began;
        longest = std::max(longest, ms(last - asked));
        drawn += ms(last - began);
        samples = n;
    }
    void say(uint32_t w, uint32_t h, double sent) {
        if (pictures > 4)
            std::cout << "pace " << pictures << ' ' << ms(last - first) / 1000 << ' ' << longest << ' ' << drawn / pictures << ' '
                      << samples << ' ' << w << ' ' << h << ' ' << commands << ' ' << sent << std::endl;
        *this = {};
    }
};

// A card left alone for some three seconds sleeps, and draws the first half second of the next movement at half its speed. So for a while after a
// movement it is given a little to do now and then, and when the pointer comes back later, or a button goes down, enough to come up to speed.
// What is drawn is the picture that is there already, and none of it is sent. For the log: `woke FIRST_MS LAST_MS`, one drawing at each end.
struct Stir {
    using Clock = std::chrono::steady_clock;
    static constexpr auto kAfter = std::chrono::seconds(10);          // a movement is often followed by another
    static constexpr auto kEvery = std::chrono::milliseconds(1000);   // well before it sleeps
    static constexpr auto kTouch = std::chrono::milliseconds(50);
    static constexpr auto kWake = std::chrono::milliseconds(600);
    Clock::time_point until{}, last{};
    bool woken = false;
    double first = 0, now = 0;
    void wake() {
        if (Clock::now() < until) return;
        until = Clock::now() + kWake;
        woken = true;
        first = 0;
    }
    // Whether the card is to work now. `input`: the last movement.
    bool due(Clock::time_point input) {
        const auto at = Clock::now();
        if (at < until) return true;
        if (woken) std::cout << "woke " << first << ' ' << now << std::endl;
        woken = false;
        if (at - input > kAfter || at - std::max(last, input) < kEvery) return false;
        until = at + kTouch;
        return true;
    }
    // A few milliseconds of it, so that a command never waits for more.
    template <class Draw, class Wait> void work(Draw draw, Wait wait) {
        const auto began = Clock::now();
        int n = 0;
        for (int batch = 1; Clock::now() - began < std::chrono::milliseconds(4); batch = std::min(batch * 2, 16)) {
            for (int i = 0; i < batch; ++i) draw();
            wait();
            n += batch;
        }
        last = Clock::now();
        now = std::chrono::duration<double, std::milli>(last - began).count() / n;
        if (first == 0) first = now;
    }
};

// What the graphics card holds for this program, for a look at whether it grows.
void sayHeld(const WgpuContext& ctx) {
    if (!std::getenv("BACKPLANE_STUDIO_TIMING")) return;
    wgpuDevicePoll(ctx.device, true, nullptr);
    WGPUGlobalReport report{};
    wgpuGenerateReport(ctx.instance, &report);
    std::cout << "held buffers " << report.hub.buffers.numAllocated << " textures " << report.hub.textures.numAllocated
              << " views " << report.hub.textureViews.numAllocated << " groups " << report.hub.bindGroups.numAllocated
              << " commands " << report.hub.commandBuffers.numAllocated
              << " pipelines " << report.hub.renderPipelines.numAllocated + report.hub.computePipelines.numAllocated
              << std::endl;
}

int serve(WgpuContext& ctx, DeferredRenderer& renderer, SceneManifest manifest, const Json& schema, Json s,
          const std::filesystem::path& assetsDir, const CliOptions& cli, bool raw, bool visible,
          std::string control, const std::vector<std::string>& early) {
#ifdef _WIN32
    _setmode(_fileno(stdout), _O_BINARY);
#endif
    using Clock = std::chrono::steady_clock;
    const bool software = bySoftware();
    const uint32_t kSamples = software ? 4 : 32;
    const int kPngSamples = software ? 4 : 64;
    uint32_t w = static_cast<uint32_t>(cli.width), h = static_cast<uint32_t>(cli.height);
    auto aspect = [&] { return static_cast<float>(w) / static_cast<float>(std::max(1u, h)); };
    CameraState cam;
    applyShotPreset(cam, s, schema, cli.shot, manifest, aspect());
    renderer.resize(ctx, w, h);

    Outlet out;
    // No screen shows more than this many pictures.
    constexpr auto kSoonest = std::chrono::milliseconds(6);
    bool sized = false; // to another size, which takes every picture's memory anew: once a picture, however often it was said
    FilmReader film;
    bool moved = true, rested = false, tracing = false, denoising = false, done = false, relit = false;
    Clock::time_point traceBegan{};
    MovingSamples moving;
    Clock::time_point faded{}; // the last picture: a change of simulation goes on from there
    Pace pace;
    Stir stir;
    auto lastInput = Clock::now(), asked = lastInput, lastBegan = lastInput - kSoonest;
    std::string lastOp;
    Filming filming;
    std::vector<std::string> later;
    std::function<void(const std::string&)> act;
    auto back = [&] { // a film has ended: the view is as it was, and what came meanwhile is done now
        renderer.resize(ctx, w, h);
        sized = false;
        moved = true;
        for (const auto& line : std::exchange(later, {})) act(line);
    };
    act = [&](const std::string& line) {
        std::istringstream in(line);
        std::string op;
        in >> op;
        float x = 0, y = 0, z = 0;
        // A turn or a pan starts from what is in the middle.
        if ((op == "pan" || (op == "orbit" && cam.onSurface)) && op != lastOp)
            anchorCamera(cam, renderer, s, aspect(), 0.0f, 0.0f);
        if (op == "film") {
            const bool was = filming.on();
            filming.command(renderer, line, cam, settingsFromJson(s, schema, manifest, assetsDir, ctx, renderer),
                            static_cast<int>(kSamples));
            if (was && !filming.on()) back();
            return;
        }
        // A film is of one view: what would change it waits until it is done, and another board ends it.
        if (filming.on()) {
            if (op == "load") {
                filming.end(renderer, "stopped");
                back();
            } else if (op != "pick" && op != "look?" && op != "lit" && op != "wake") {
                filming.hold(later, line);
                return;
            }
        }
        if (op != "look?" && op != "wake") lastOp = op;
        if (op == "pick" && in >> x >> y) {
            std::cout << "picked " << pickPart(ctx, renderer, cam, s, aspect(), x, y) << std::endl;
            return;
        }
        if (op == "look?") { // where the view stands, as `look` takes it
            std::cout << "look " << cam.yawDeg << ' ' << cam.pitchDeg << ' ' << cam.rollDeg << ' ' << cam.distanceM << ' '
                      << cam.targetOffset.x << ' ' << cam.targetOffset.y << ' ' << cam.targetOffset.z << std::endl;
            return;
        }
        if (op == "wake") { // the pointer is over a view at rest: a movement may be next
            if (done && !software) stir.wake();
            return;
        }
        if (op == "lit") {
            if (!renderer.light(line.size() > 4 ? line.substr(4) : "")) return;
            relit = true;
            if (!done) moved = true;
            return;
        }
        // `hold X Y`: a press goes down there. The answer is `down REF` when it is on a part a hand works, else `down`.
        if (op == "hold" && in >> x >> y) {
            const auto ref = pickPart(ctx, renderer, cam, s, aspect(), x, y);
            std::cout << "down" << (renderer.heat().worked(ref) ? " " + ref : "") << std::endl;
            return;
        }
        if (film.take(op, line)) return;
        const Hand hand = handCommand(ctx, renderer, line);
        if (hand == Hand::Same) return;
        if (hand == Hand::Changed || heatCommand(renderer, line) || backgroundCommand(s, line) || putCommand(s, schema, line) || lookFrom(cam, s, manifest, aspect(), line)) {
        } else if (op == "orbit" && in >> x >> y) {
            cam.yawDeg = std::remainder(cam.yawDeg - x * 0.35f, 360.0f);
            cam.pitchDeg = std::clamp(cam.pitchDeg + y * 0.30f, -89.5f, 89.5f);
            s["shot"] = "custom";
        } else if (op == "roll" && in >> x && std::isfinite(x)) {
            cam.rollDeg = std::remainder(cam.rollDeg + x * 0.35f, 360.0f);
            s["shot"] = "custom";
        } else if (op == "exposure" && in >> x && std::isfinite(x)) {
            s["exposure"] = std::clamp(x, -4.0f, 4.0f);
        } else if (op == "aperture" && in >> x && std::isfinite(x)) {
            s["aperture"] = std::clamp(x, 1.4f, 32.0f);
        } else if (op == "pan" && in >> x >> y) {
            panCamera(cam, aspect(), x, y);
            s["shot"] = "custom";
        } else if (op == "zoom" && in >> z >> x >> y && z > 0.0f) {
            // Zoom by z about (x, y), measured from the centre in view heights.
            zoomCamera(cam, renderer, s, manifest, aspect(), z, x, y);
        } else if (op == "shot") {
            std::string name;
            in >> name;
            cam.rollDeg = 0;
            applyShotPreset(cam, s, schema, name, manifest, aspect());
        } else if (op == "fit") {
            fitBoard(cam, manifest, aspect());
        } else if (op == "set") {
            std::string key;
            int on = 0;
            if (!(in >> key >> on) || !s.contains(key) || !s[key].is_boolean()) return;
            s[key] = on != 0;
        } else if (op == "size" && in >> x >> y) {
            w = static_cast<uint32_t>(std::clamp(x, 128.0f, 3840.0f));
            h = static_cast<uint32_t>(std::clamp(y, 128.0f, 2400.0f));
            sized = true;
        } else if (op == "load") {
            sayStep("load");
            auto next = loadManifest(line.substr(5));
            if (!renderer.loadScene(ctx, next, assetsDir)) throw std::runtime_error("Invalid replacement scene");
            // The camera is kept for a save of the same board, and starts again on another.
            const bool reload = !next.boardFile.empty() && next.boardFile == manifest.boardFile;
            manifest = std::move(next);
            if (!reload) {
                cam.rollDeg = 0;
                applyShotPreset(cam, s, schema, "hero", manifest, aspect());
            }
            sayHeld(ctx);
            sayStep("load done");
            std::cout << "loaded" << std::endl;
        } else if (op == "png") {
            // Full quality still from the live camera.
            RenderSettings rs = settingsFromJson(s, schema, manifest, assetsDir, ctx, renderer);
            rs.pathtrace = rs.useOidn = true;
            rs.realtime = false;
            // 4K, where a graphics card draws it
            const float scale = std::max(1.0f, (software ? 2560.0f : 3840.0f) / static_cast<float>(std::max(w, h)));
            const bool ok = renderer.renderStillToPng(ctx, cam, rs, static_cast<uint32_t>(w * scale),
                                                      static_cast<uint32_t>(h * scale), kPngSamples, line.substr(4));
            std::cout << "png " << (ok ? "ok" : "failed") << std::endl;
            renderer.resize(ctx, w, h);
        } else {
            return;
        }
        lastInput = Clock::now();
        ++pace.commands;
        if (!moved) asked = lastInput;
        moved = true;
    };

    for (const auto& line : early) act(line);
    while (readControls(visible, control, act)) {
        cam.focalLengthMm = s.value("focal", 85.0f);
        cam.fstop = s.value("aperture", 18.0f);
        cam.ortho = s.value("ortho", false);
        cam.dofEnabled = s.value("dof", true) && !cam.ortho;
        const std::string shot = s.value("shot", std::string("custom"));
        if (std::vector<std::string> said; !filming.on() && film.ready(renderer, said)) {
            lastInput = Clock::now();
            if (!moved) asked = lastInput;
            moved = true;
            for (const auto& line : said) act(line);
        }
        if (sized && !filming.on()) {
            renderer.resize(ctx, w, h);
            sized = false;
        }
        if (filming.on()) {
            const bool more = filming.step(ctx, renderer);
            auto picture = filming.shown(w, h);
            if (out.room(std::chrono::milliseconds(0)))
                showFrame(out, std::move(picture), w, h, filming.samples(), cam, shot, raw);
            if (!more) back();
            continue;
        }
        if (renderer.heat().fading()) { // one frame of it with each picture of the view
            if (!moved) asked = Clock::now();
            moved = true;
        }
        const bool still = Clock::now() - lastInput > std::chrono::milliseconds(180);
        if (moved || (still && !rested)) {
            // The picture before is still to leave, or it is too soon: what is asked for meanwhile goes into this one.
            if (!out.room(std::chrono::milliseconds(2))) continue;
            if (moved && Clock::now() - lastBegan < kSoonest) {
                SDL_Delay(1);
                continue;
            }
            const auto began = lastBegan = Clock::now();
            const uint32_t samples = moved ? moving.count() : software ? 4 : kRestingSamples;
            RenderSettings rs = settingsFromJson(s, schema, manifest, assetsDir, ctx, renderer);
            rs.realtime = true;
            if (renderer.heat().fading()) {
                renderer.heat().pass(std::chrono::duration<float>(began - faded).count());
                lastInput = began;
            }
            faded = began;
            renderer.dropDenoise();
            renderer.resetAccumulation();
            for (uint32_t i = 1; i <= samples; ++i)
                renderer.renderSample(ctx, cam, rs, renderer.offscreenView(), i == samples);
            sayStep("picture asked");
            auto picture = renderer.readOffscreen(ctx, out.spare()); // waits for the GPU, so the time is its own
            sayStep("picture here");
            if (moved) {
                moving.took(Pace::ms(Clock::now() - began));
                pace.add(asked, began, samples);
            }
            showFrame(out, std::move(picture), w, h, 0, cam, shot, raw);
            rested = !moved;
            if (rested) {
                moving.rested();
                pace.say(w, h, out.sent());
            }
            done = rested && s.value("realtime", false);
            moved = tracing = denoising = relit = false;
            continue;
        }
        if (relit) { // the picture is done: only the outline changes
            relit = false;
            renderer.presentAccumulated(ctx, renderer.offscreenView());
            showFrame(out, renderer.readOffscreen(ctx, out.spare()), w, h, tracing ? renderer.sampleCount() : 0, cam, shot, raw);
        }
        if (denoising) { // away from here, and dropped when the view moves
            const auto clean = renderer.denoiseDone(ctx);
            if (!clean) {
                SDL_Delay(3);
                continue;
            }
            if (*clean) renderer.presentAccumulated(ctx, renderer.offscreenView());
            denoising = false;
            done = true;
            showFrame(out, renderer.readOffscreen(ctx, out.spare()), w, h, renderer.sampleCount(), cam, shot, raw);
            continue;
        }
        if (done && !software && stir.due(lastInput)) {
            stir.work([&] { renderer.presentAccumulated(ctx, renderer.offscreenView()); }, [&] { wgpuDevicePoll(ctx.device, true, nullptr); });
            continue;
        }
        if (done || !still || !renderer.pollBvh(ctx, s.value("flip", false))) {
            SDL_Delay(done ? 8 : 3);
            continue;
        }
        RenderSettings rs = settingsFromJson(s, schema, manifest, assetsDir, ctx, renderer);
        rs.pathtrace = rs.useOidn = true;
        if (!tracing) {
            renderer.resetAccumulation();
            tracing = true;
            traceBegan = Clock::now();
        }
        renderer.renderSample(ctx, cam, rs, renderer.offscreenView(), true);
        // Fence each sample so new input never waits behind a queue of them.
        wgpuDevicePoll(ctx.device, true, nullptr);
        const uint32_t n = renderer.sampleCount();
        if (n >= kSamples) {
            denoising = renderer.beginDenoise(ctx);
            if (!denoising) {
                done = true;
                showFrame(out, renderer.readOffscreen(ctx, out.spare()), w, h, n, cam, shot, raw);
            }
        } else if (sieveNow(n, kSamples, Pace::ms(Clock::now() - traceBegan)) && out.room(std::chrono::milliseconds(0))) {
            renderer.presentSieved(ctx, renderer.offscreenView());
            showFrame(out, renderer.readOffscreen(ctx, out.spare()), w, h, n, cam, shot, raw);
        }
    }
    filming.end(renderer, "stopped");
    return 0;
}

} // namespace

int main(int argc, char** argv) {
    if (argc == 2 && std::string(argv[1]) == "--board-pictures") return drawBoardPictures();
    try {
        // Parse extra Stage 2 flags cleanly alongside standard SceneConfig::parseCli
        bool flagPathtrace = false;
        bool flagRtIndirect = false;
        bool flagOidn = false;
        bool flagServe = false, flagRaw = false, flagWait = false;
        std::string heatFile, mapFile, liveFile, heatWay;
        float heatRate = 0.0f;
        bool heatSmoke = true, fullscreen = false;
        std::filesystem::path playFile, saveFile;
        std::string customAssetsDir;
        std::string customShadersDir;
        std::vector<char*> filteredArgv;
        filteredArgv.push_back(argv[0]);
        for (int i = 1; i < argc; ++i) {
            std::string a = argv[i];
            if (a == "--pathtrace") { flagPathtrace = true; continue; }
            if (a == "--rt") { flagRtIndirect = true; continue; }
            if (a == "--oidn") { flagOidn = true; continue; }
            if (a == "--serve") { flagServe = true; continue; }
            if (a == "--raw") { flagRaw = true; continue; }
            if (a == "--wait") { flagWait = true; continue; }
            if (a == "--heat" && i + 1 < argc) { heatFile = argv[++i]; continue; }
            if (a == "--map" && i + 1 < argc) { mapFile = argv[++i]; continue; }
            if (a == "--live" && i + 1 < argc) { liveFile = argv[++i]; continue; }
            if (a == "--heat-way" && i + 1 < argc) { heatWay = argv[++i]; continue; }
            if (a == "--heat-rate" && i + 1 < argc) { heatRate = float(std::atof(argv[++i])); continue; }
            if (a == "--no-smoke") { heatSmoke = false; continue; }
            if (a == "--play" && i + 1 < argc) { playFile = std::filesystem::u8path(argv[++i]); continue; }
            if (a == "--save" && i + 1 < argc) { saveFile = std::filesystem::u8path(argv[++i]); continue; }
            if (a == "--fullscreen") { fullscreen = true; continue; }
            if (a == "--assets" && i + 1 < argc) { customAssetsDir = argv[++i]; continue; }
            if (a == "--shaders" && i + 1 < argc) { customShadersDir = argv[++i]; continue; }
            filteredArgv.push_back(argv[i]);
        }

        CliOptions cli = parseCli(static_cast<int>(filteredArgv.size()), filteredArgv.data());
        if (cli.sceneJsonPath.empty() && !flagWait) {
            std::cerr << "Usage: sexcrandr_wgpu --scene <scene.json> [--headless --out out.png] "
                         "[--shot hero|closeup|macro|top|bottom|...] [--width W] [--height H] "
                         "[--samples N] [--pathtrace] [--rt] [--oidn] [--serve [--raw]] [--wait] "
                         "[--heat film.json [--heat-way 0..1] [--no-smoke]] [--map map.json [--live live.json]] "
                         "[--play shots.json [--save film.mp4] [--fullscreen]]\n";
            return 1;
        }

        const auto exeDir = std::filesystem::weakly_canonical(argv[0]).parent_path();
        const char* envAssets = std::getenv("SEXCRANDR_ASSETS_DIR");
        std::filesystem::path assetsDir;
        if (!customAssetsDir.empty()) {
            assetsDir = std::filesystem::path(customAssetsDir);
        } else if (envAssets && envAssets[0] != '\0' && std::filesystem::is_directory(envAssets)) {
            assetsDir = std::filesystem::path(envAssets);
        } else if (std::filesystem::is_directory(exeDir / "sexcrandr-assets")) {
            assetsDir = exeDir / "sexcrandr-assets";
        } else if (std::filesystem::is_directory(exeDir / "assets")) {
            assetsDir = exeDir / "assets";
        } else {
            assetsDir = std::filesystem::path(SEXCRANDR_ASSETS_DIR);
        }
        std::filesystem::path shadersDir = !customShadersDir.empty()
            ? std::filesystem::path(customShadersDir)
            : (std::filesystem::is_directory(assetsDir / "shaders")
                   ? (assetsDir / "shaders")
                   : std::filesystem::path(SEXCRANDR_SHADERS_DIR));
        if (std::ifstream mark(shadersDir / "made-with"); mark) {
            std::string with;
            mark >> with;
            if (with != SEXCRANDR_SHADERS_ARE)
                std::cerr << "[sexcrandr_wgpu] The shaders in " << shadersDir.string() << " came with another build of this program: copy its whole folder." << std::endl;
        }

        SceneManifest manifest;
        if (!flagWait) manifest = loadManifest(cli.sceneJsonPath);
        bool shownEarly = flagServe;
        std::string control;
        std::vector<std::string> early;
        Json schema = readJson(assetsDir / "ui_schema.json");
        Json s = schema["defaults"];
        if (cli.studio == "light") s["bg"] = 1;
        else if (cli.studio == "kicad") s["bg"] = 2;
        else if (cli.studio == "transparent") s["bg"] = 3;
        if (!cli.hdri.empty() && schema.contains("hdris")) {
            auto lowerStr = [](std::string v) {
                for (auto& c : v) c = static_cast<char>(std::tolower(static_cast<unsigned char>(c)));
                return v;
            };
            std::string q = lowerStr(cli.hdri);
            for (size_t i = 0; i < schema["hdris"].size(); ++i) {
                std::string label = lowerStr(schema["hdris"][i][0].get<std::string>());
                std::string file = lowerStr(schema["hdris"][i][1].get<std::string>());
                if (label == q || std::to_string(i) == q ||
                    label.find(q) != std::string::npos || (!file.empty() && file.find(q) != std::string::npos)) {
                    s["hdri"] = static_cast<int>(i);
                    break;
                }
            }
        }
        if (!cli.finish.empty() && schema.contains("finishes")) {
            for (size_t i = 0; i < schema["finishes"].size(); ++i) {
                std::string fname = schema["finishes"][i][0].get<std::string>();
                if (fname == cli.finish || std::to_string(i) == cli.finish) {
                    s["finish"] = static_cast<int>(i);
                    s["tint"] = schema["finishes"][i][1];
                    break;
                }
            }
        }
        if (cli.hasFstop) s["aperture"] = cli.fstop;
        if (cli.hasExposure) s["exposure"] = cli.exposure;
        s["dof"] = cli.dof;
        s["solder"] = cli.solder;
        s["mat"] = cli.mat;
        s["ortho"] = cli.ortho;
        s["realtime"] = cli.realtime;

        // =================== HEADLESS MODE ===================
        if (cli.headless || flagServe) {
            auto t0 = std::chrono::steady_clock::now();
            auto phase = [&](const char* name) {
                if (flagServe && std::getenv("BACKPLANE_STUDIO_TIMING"))
                    std::cout << "startup " << name << " " <<
                        std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - t0).count()
                        << " ms" << std::endl;
            };
            WgpuContext ctx;
            DeferredRenderer renderer;
            if (!flagWait) renderer.prefetchScene(manifest);
            const bool made = ctx.init(nullptr, cli.width, cli.height, true);
            gNoCard = ctx.software;
            if (!made) {
                std::cerr << "[sexcrandr_wgpu] Failed to initialize headless WebGPU device\n";
                return 2;
            }
            phase("device");
            if (!renderer.init(ctx, assetsDir, shadersDir, WGPUTextureFormat_RGBA8Unorm)) {
                std::cerr << "[sexcrandr_wgpu] Failed to initialize deferred pipelines\n";
                return 3;
            }
            phase("raster");
            sayStep("drawing shaders");
            if (!playFile.empty() && !saveFile.empty()) renderer.prefetchTrace(ctx); // a film wants them for its first picture
            if (flagWait) {
                renderer.prefetchTrace(ctx);
                std::cout << "waiting" << std::endl;
                warmUp(ctx, renderer, schema, s, assetsDir);
                const auto scene = waitScene(shownEarly, control, early);
                if (!scene) return 0;
                manifest = loadManifest(*scene);
            }
            if (!renderer.loadScene(ctx, manifest, assetsDir)) {
                return 4;
            }
            phase("scene");
            if (flagWait) std::cout << "loaded" << std::endl;

            if (!mapFile.empty()) renderer.heat().show(CopperMap::read(mapFile));
            if (!heatFile.empty()) {
                renderer.heat().show(HeatFilm::read(heatFile));
                heatCommand(renderer, "way " + (heatWay.empty() ? "1" : heatWay));
                renderer.heat().setSmoke(heatSmoke);
            }
            if (flagServe) return serve(ctx, renderer, std::move(manifest), schema, std::move(s), assetsDir, cli, flagRaw,
                                        shownEarly, std::move(control), early);

            if (!playFile.empty()) { // the same film, with nobody looking
                if (saveFile.empty()) saveFile = std::filesystem::path(playFile).replace_extension(".mp4");
                CameraState cam;
                applyShotPreset(cam, s, schema, cli.shot, manifest, float(cli.width) / float(std::max(1, cli.height)));
                cam.focalLengthMm = s.value("focal", 85.0f);
                cam.fstop = s.value("aperture", 18.0f);
                cam.dofEnabled = cli.dof;
                Playing playing;
                playing.warm(heatWay.empty(), heatRate);
                if (!liveFile.empty()) playing.live(Live::read(std::filesystem::u8path(liveFile)));
                if (flagPathtrace) playing.trace(cli.samples);
                if (!playing.begin(renderer, manifest, playFile, saveFile, uint32_t(cli.width), uint32_t(cli.height))) return 6;
                const RenderSettings rs = settingsFromJson(s, schema, manifest, assetsDir, ctx, renderer);
                while (playing.step(ctx, renderer, cam, rs)) {}
                return std::filesystem::is_regular_file(saveFile) ? 0 : 6;
            }

            std::vector<std::string> shots = cli.shots;
            if (shots.empty()) shots.push_back(cli.shot);
            const int spp = cli.samples > 0 ? cli.samples : 32;
            const float aspect = static_cast<float>(cli.width) / static_cast<float>(std::max(1, cli.height));

            for (const auto& shot : shots) {
                CameraState cam;
                applyShotPreset(cam, s, schema, shot, manifest, aspect);
                if (cli.hasYaw) cam.yawDeg = cli.yawDeg;
                if (cli.hasPitch) cam.pitchDeg = cli.pitchDeg;
                cam.fstop = s.value("aperture", 18.0f);
                cam.dofEnabled = cli.dof && !cli.ortho;
                cam.ortho = cli.ortho;
                cam.focusOffsetMm = cli.focusOffsetMm;

                RenderSettings rs = settingsFromJson(s, schema, manifest, assetsDir, ctx, renderer);
                rs.pathtrace = flagPathtrace;
                rs.rtIndirect = flagRtIndirect;
                rs.useOidn = flagOidn;

                std::filesystem::path outPath = !cli.outDir.empty()
                    ? (std::filesystem::path(cli.outDir) / (shot + ".png"))
                    : std::filesystem::path(cli.outPngPath);

                auto ts = std::chrono::steady_clock::now();
                if (!renderer.renderStillToPng(ctx, cam, rs, static_cast<uint32_t>(cli.width),
                                               static_cast<uint32_t>(cli.height), spp, outPath)) {
                    std::cerr << "[sexcrandr_wgpu] Failed to write " << outPath << "\n";
                    return 5;
                }
                auto ms = std::chrono::duration_cast<std::chrono::milliseconds>(
                    std::chrono::steady_clock::now() - ts).count();
                std::cout << "[sexcrandr_wgpu] Captured " << cli.width << "x" << cli.height
                          << " (" << spp << " spp) -> " << outPath.string() << " (" << ms << " ms)\n";
            }
            auto totMs = std::chrono::duration_cast<std::chrono::milliseconds>(
                std::chrono::steady_clock::now() - t0).count();
            std::cout << "[sexcrandr_wgpu] Total elapsed: " << totMs << " ms\n";
            return 0;
        }

        // =================== INTERACTIVE SDL2 + PURE IMGUI MODE ===================
        if (SDL_Init(SDL_INIT_VIDEO | SDL_INIT_TIMER) != 0) {
            std::cerr << "SDL_Init failed: " << SDL_GetError() << "\n";
            return 2;
        }
        uint32_t winFlags = SDL_WINDOW_RESIZABLE | SDL_WINDOW_ALLOW_HIGHDPI;
        // The host adopts the unmapped SDL window by PID, then owns placement and focus.
        const bool embedded = std::getenv("BACKPLANE_SEXCRANDR_EMBED") != nullptr;
        if (embedded) {
            winFlags |= SDL_WINDOW_HIDDEN | SDL_WINDOW_BORDERLESS;
            s["embedded"] = true;
            if (const char* labels = std::getenv("BACKPLANE_STUDIO_LABELS")) {
                auto names = Json::parse(labels, nullptr, false);
                if (names.is_object()) schema["labels"].update(names);
            }
            s["inspector"] = false;
            s["hud"] = false;
        }
        std::string title = "SexyRendr (wgpu) — " + manifest.boardName;
        SDL_Window* window = SDL_CreateWindow(title.c_str(), SDL_WINDOWPOS_CENTERED, SDL_WINDOWPOS_CENTERED,
                                              cli.width, cli.height, winFlags);
        if (!window) {
            std::cerr << "SDL_CreateWindow failed: " << SDL_GetError() << "\n";
            SDL_Quit();
            return 2;
        }
#ifdef __APPLE__
        MacWindowChrome macChrome = configureStyledWindow(window);
#endif
        const auto startup = std::chrono::steady_clock::now();
        auto phase = [&](const char* name) {
            if (embedded && std::getenv("BACKPLANE_STUDIO_TIMING"))
                std::cout << "startup " << name << " " <<
                    std::chrono::duration<double,std::milli>(std::chrono::steady_clock::now()-startup).count()
                    << " ms" << std::endl;
        };
        if (embedded) std::cout << "window" << std::endl;
        int fbW = cli.width, fbH = cli.height;
        SDL_GetWindowSizeInPixels(window, &fbW, &fbH);

        WgpuContext ctx;
        DeferredRenderer renderer;
        if (!flagWait) renderer.prefetchScene(manifest);
        const bool made = ctx.init(window, fbW, fbH, false);
        gNoCard = ctx.software;
        if (!made) {
            std::cerr << "[sexcrandr_wgpu] WebGPU init failed\n";
            SDL_DestroyWindow(window);
            SDL_Quit();
            return 3;
        }
        phase("device");
        const bool initialized = renderer.init(ctx, assetsDir, shadersDir, ctx.surfaceFormat);
        phase("raster");
        if (initialized && flagWait) {
            renderer.prefetchTrace(ctx);
            std::cout << "waiting" << std::endl;
            warmUp(ctx, renderer, schema, s, assetsDir);
            const auto scene = waitScene(shownEarly, control, early);
            if (!scene) return 0;
            cli.sceneJsonPath = *scene;
            manifest = loadManifest(*scene);
            SDL_GetWindowSizeInPixels(window, &fbW, &fbH);
            ctx.resizeSurface(fbW, fbH);
        }
        if (!initialized || !renderer.loadScene(ctx, manifest, assetsDir)) {
            SDL_DestroyWindow(window);
            SDL_Quit();
            return 4;
        }
        renderer.resize(ctx, static_cast<uint32_t>(fbW), static_cast<uint32_t>(fbH));

        phase("scene");
        IMGUI_CHECKVERSION();
        ImGui::CreateContext();
        if (embedded) ImGui::GetIO().IniFilename = nullptr;
        ImGui_ImplSDL2_InitForOther(window);

        Ui ui;
        ui.setup(schema);
        int winW = cli.width, winH = cli.height;
        SDL_GetWindowSize(window, &winW, &winH);
        float dpiScale = winW > 0 ? static_cast<float>(fbW) / static_cast<float>(winW) : 1.0f;
        ui.addFonts(readBytes(assetsDir / "fonts/Roboto.ttf"),
                    readBytes(assetsDir / "fonts/RobotoMono.ttf"), dpiScale);
#ifdef __APPLE__
        ui.trafficLightInset = macChrome.leftInset;
        if (macChrome.stripHeight > 0.0f) ui.topStripHeight = macChrome.stripHeight;
        if (macChrome.centerY > 0.0f) ui.topStripCenterY = macChrome.centerY;
#endif

        ImGuiWgpu imguiWgpu;
        imguiWgpu.init(ctx, ctx.surfaceFormat);
        phase("ui");

        CameraState cam;
        applyShotPreset(cam, s, schema, cli.shot, manifest, static_cast<float>(fbW) / std::max(1, fbH));
        if (cli.hasYaw) cam.yawDeg = cli.yawDeg;
        if (cli.hasPitch) cam.pitchDeg = cli.pitchDeg;
        cam.fstop = s.value("aperture", 18.0f);
        cam.dofEnabled = cli.dof && !cli.ortho;

        // Inspector input is processed after rendering. Keep one more
        // frame scheduled so a realtime change is visible even at rest.
        bool edited = false;
        ui.edited = [&](const std::string&) { edited = true; renderer.resetAccumulation(); };

#ifdef __APPLE__
        struct DragHitCtx {
            float stripH = 38.0f;
            float minX = 0.0f;
            float maxX = 0.0f;
        } hitCtx;
        hitCtx.stripH = ui.topStripHeight;
        SDL_SetWindowHitTest(
            window,
            [](SDL_Window*, const SDL_Point* pt, void* data) -> SDL_HitTestResult {
                const auto* h = static_cast<const DragHitCtx*>(data);
                if (pt->y >= 0 && pt->y <= static_cast<int>(h->stripH) &&
                    pt->x >= static_cast<int>(h->minX) && pt->x <= static_cast<int>(h->maxX)) {
                    return SDL_HITTEST_DRAGGABLE;
                }
                return SDL_HITTEST_NORMAL;
            },
            &hitCtx);
#endif

        bool running = true;
        std::string drag = "none";
        bool grabbed = false; // pressed, not moved yet
        std::vector<std::string> drags{"rotate", "pan", "pan", "pan", "rotate", "rotate"};
        std::vector<std::string> wheels{"zoom", "zoom", "zoom", "zoom"};
        float direction = 1;
        int lastMx = 0, lastMy = 0;
        bool prevRtMode = s.value("realtime", false);
        bool prevWasDeferred = true;
        auto prevFrameTime = std::chrono::steady_clock::now();
        float smoothedMs = 16.67f;
        float shownFps = 60.0f;
        float shownMs = 16.67f;
        float fpsUpdateAccum = 1.0f;

        auto offset = [&](CameraState& camera, float dx, float dy) {
            // True 1:1 cursor-locked screen-space pan (exact match to Filament camera basis)
            int curW = 0, curH = 0;
            SDL_GetWindowSize(window, &curW, &curH);
            const float aspect = static_cast<float>(std::max(1, curW)) /
                                 static_cast<float>(std::max(1, curH));
            panCamera(camera, aspect, dx / std::max(1, curH), dy / std::max(1, curH));
        };
        struct Viewport { float cx, cy, scale; };
        auto viewport = [&] {
            int w, h;
            SDL_GetWindowSize(window, &w, &h);
            const float size = embedded && s.value("inspector", false) ? Ui::drawerSize(w,h) : 0.f;
            const float width = Ui::bottomDrawer(w) ? w : w-size;
            const float height = Ui::bottomDrawer(w) ? h-size : h;
            return Viewport{width/2, height/2, std::min(float(w), 1.5f*h) /
                std::max(1.f, std::min(width, 1.5f*height))};
        };
        auto pan = [&](float x, float y) {
            const float scale = viewport().scale;
            offset(cam, x*scale, y*scale);
        };
        // From the centre of the uncovered view, in window units.
        auto inView = [&](float x, float y, auto&& use) {
            int w, h;
            SDL_GetWindowSize(window, &w, &h);
            const float unit = viewport().scale / std::max(1, h);
            use(static_cast<float>(std::max(1, w)) / static_cast<float>(std::max(1, h)), x*unit, y*unit);
        };
        auto zoomAt = [&](float z, float x, float y) {
            inView(x, y, [&](float a, float u, float v) { zoomCamera(cam, renderer, s, manifest, a, z, u, v); });
        };
        auto anchorAt = [&](float x, float y) {
            inView(x, y, [&](float a, float u, float v) { anchorCamera(cam, renderer, s, a, u, v); });
        };
        bool live = !embedded && std::getenv("BACKPLANE_STUDIO_LIVE") != nullptr;
        bool firstFrame = true, tracing = false, converged = false;
        int pressX = 0, pressY = 0; // where a click went down; it is one while the pointer stays there
        std::string held; // the part a hand has hold of (`down REF`, `drag DX DY`, `up`)
        bool pressed = false, asked = false; // with the button that selects, with the one that asks for a menu
        std::chrono::steady_clock::time_point moving{}; // the heat film's last step
        std::chrono::steady_clock::time_point traced{}; // when the traced picture was done
        std::chrono::steady_clock::time_point traceBegan{};
        CameraState shownCam;
        Json shownState;
        uint32_t movingSamples = 1;
        int late = 0; // frames that came late with several samples; the third settles it
        bool wasMoving = false;
        Playing playing;
        if (!playFile.empty()) {
            if (fullscreen) SDL_SetWindowFullscreen(window, SDL_WINDOW_FULLSCREEN_DESKTOP);
            s["hud"] = s["inspector"] = false;
            if (!mapFile.empty()) renderer.heat().show(CopperMap::read(mapFile));
            if (!liveFile.empty()) playing.live(Live::read(std::filesystem::u8path(liveFile)));
            if (flagPathtrace) playing.trace(cli.samples);
            playing.begin(renderer, manifest, playFile, saveFile, uint32_t(cli.width), uint32_t(cli.height));
        }
        uint32_t playSamples = kMovingSamples;
        int playLate = 0;
        bool filmed = false; // a film has ended: the window has its size back at the next picture
        Filming filming;
        std::vector<std::string> later;
        std::function<void(const std::string&)> handleAction = [&](const std::string& act) {
            if (act.rfind("film ", 0) == 0) {
                const bool was = filming.on();
                filming.command(renderer, act, cam, settingsFromJson(s, schema, manifest, assetsDir, ctx, renderer),
                                bySoftware() ? 4 : s.value("samples", 32));
                filmed = was && !filming.on();
                return;
            }
            // A film is of one view: what would change it waits until it is done, and another board ends it.
            if (filming.on() && act.rfind("load ", 0) != 0) {
                filming.hold(later, act);
                return;
            }
            if (filming.on()) filmed = !filming.end(renderer, "stopped");
            edited = true;
            const float curAspect = static_cast<float>(fbW) / static_cast<float>(std::max(1, fbH));
            std::string k = act;
            if (k.rfind("shot:", 0) == 0) k = k.substr(5);
            if (k.rfind("lit", 0) == 0 && (k.size() == 3 || k[3] == ' ')) {
                // A picture that is done only takes the outline. One still at work starts again with it.
                if (renderer.light(k.size() > 4 ? k.substr(4) : "") && !converged) renderer.resetAccumulation();
                return;
            }
            if (backgroundCommand(s, k) || lookFrom(cam, s, manifest, curAspect, k)) {
                renderer.resetAccumulation();
                return;
            }
            if (const Hand hand = handCommand(ctx, renderer, k); hand != Hand::No) {
                if (hand == Hand::Changed) moving = std::chrono::steady_clock::now();
                return;
            }
            if (heatCommand(renderer, k)) {
                moving = std::chrono::steady_clock::now();
                return;
            }

            if (embedded && k.rfind("bindings ", 0) == 0) {
                auto cfg = Json::parse(k.substr(9), nullptr, false);
                if (cfg.is_object() && cfg["drag"].size() == 6 && cfg["wheel"].size() == 4) {
                    drags = cfg["drag"].get<std::vector<std::string>>();
                    wheels = cfg["wheel"].get<std::vector<std::string>>();
                    if (drags[3] == "none") drags[3] = "pan";
                    ImGui::GetIO().FontGlobalScale = std::clamp(cfg.value("scale", 1.f), .8f, 1.6f);
                    direction = cfg.value("invert", false) ? -1 : 1;
                }
                return;
            }
            if ((embedded || live) && k.rfind("load ", 0) == 0) {
                auto path = k.substr(5);
                auto next = loadManifest(path);
                if (!renderer.loadScene(ctx, next, assetsDir))
                    throw std::runtime_error("Invalid replacement scene");
                const bool reload = !next.boardFile.empty() && next.boardFile == manifest.boardFile;
                manifest = std::move(next);
                cli.sceneJsonPath = path;
                firstFrame = true;
                tracing = false;
                if (embedded) std::cout << "loaded" << std::endl;
                // loadScene resets GPU accumulation. Keep the live camera,
                // projection, focus and inspector edits for a save of this PCB.
                if (reload) return;
                k = "hero";
            }
            if (embedded && (k == "inspector" || k == "hud")) {
                bool open = !s.value("inspector", false);
                s["hud"] = s["inspector"] = open;
                ui.openTab = -1;
                renderer.resetAccumulation();
            } else if (schema.contains("shots") && schema["shots"].contains(k)) {
                cam.rollDeg = 0;
                applyShotPreset(cam, s, schema, k, manifest, curAspect);
                renderer.resetAccumulation();
            } else if (k == "cw" || k == "ccw") {
                cam.yawDeg += (k == "cw" ? 90.0f : -90.0f);
                s["shot"] = "custom";
                renderer.resetAccumulation();
            } else if (k == "fit") {
                fitBoard(cam, manifest, curAspect);
                renderer.resetAccumulation();
            } else if (k == "flip") {
                s["flip"] = !s.value("flip", false);
                cam.autoFocus = true;
                renderer.resetAccumulation();
            } else if (k == "studio" || k == "inspect") {
                s["hud"] = true;
                s["inspector"] = true;
                ui.openTab = (k == "studio") ? 0 : 2;
            } else if (k == "export" || k == "copy") {
                std::string boardStem = "pcb";
                if (!cli.sceneJsonPath.empty()) {
                    auto parent = std::filesystem::path(cli.sceneJsonPath).parent_path();
                    if (!manifest.boardName.empty()) {
                        boardStem = std::filesystem::path(manifest.boardName).stem().string();
                    } else if (!parent.empty()) {
                        boardStem = parent.filename().string();
                    }
                }
                const std::string shotTag = s.value("shot", std::string("hero"));
                const std::string suggestedName = boardStem + "_" + shotTag + ".png";
                const char* tmp = std::getenv("BACKPLANE_STUDIO_COPY");
                if (embedded && !tmp) {
                    std::cout << "failed" << std::endl;
                    return;
                }
                const bool directCopy = !embedded && k == "copy";
                std::optional<std::filesystem::path> chosenPath;
                if (embedded) chosenPath = tmp;
                else if (!directCopy) chosenPath = savePngDialog(window, suggestedName, "Export Studio PNG");
                if (!directCopy && !chosenPath) {
                    ui.pushDebugMessage("Export cancelled", IM_COL32(180, 192, 210, 220), 2.5f, "export");
                } else {
                    if (embedded) std::cout << "busy" << std::endl;
                    RenderSettings expRs = settingsFromJson(s, schema, manifest, assetsDir, ctx, renderer);
                    expRs.pathtrace = true;
                    expRs.useOidn = true;
                    expRs.realtime = false;
                    if (s.value("transparent", false)) expRs.bgMode = 3;
                    uint32_t expW = 2400, expH = 1600;
                    const int resIdx = s.value("resolution", 1);
                    if (schema.contains("resolutions") && resIdx >= 0 &&
                        resIdx < static_cast<int>(schema["resolutions"].size())) {
                        expW = schema["resolutions"][resIdx][0].get<uint32_t>();
                        expH = schema["resolutions"][resIdx][1].get<uint32_t>();
                    }
                    const int expSpp = std::max(64, s.value("samples", 32));
                    std::vector<uint8_t> png;
                    const bool saved = renderer.renderStillToPng(ctx, cam, expRs, expW, expH, expSpp,
                                                                 chosenPath.value_or(""), directCopy ? &png : nullptr);
                    renderer.resize(ctx, static_cast<uint32_t>(fbW), static_cast<uint32_t>(fbH));
                    if (embedded) std::cout << (saved ? (k == "copy" ? "copied" : "snapshot") : "failed") << std::endl;
                    if (directCopy) {
                        const bool copied = saved && copyPng(window, png);
                        const char* message = copied ? "Copied" : saved ? "Clipboard unavailable" : "Render failed";
                        ui.pushDebugMessage(message, copied ? IM_COL32(94, 224, 212, 245) : IM_COL32(255, 118, 118, 245),
                                            copied ? 1.5f : 4.0f, "copy");
                    } else if (saved) {
                        const std::string fname = chosenPath->filename().string();
                        ui.notice = "Saved " + chosenPath->string();
                        ui.pushDebugMessage("Exported " + fname + " (" + std::to_string(expW) + "x" +
                                                std::to_string(expH) + ", " + std::to_string(expSpp) + " spp)",
                                            IM_COL32(94, 224, 212, 245), 5.0f, "export");
                    } else {
                        ui.notice = "Failed to save " + chosenPath->string();
                        ui.pushDebugMessage("Export failed: " + chosenPath->filename().string(),
                                            IM_COL32(255, 118, 118, 245), 5.0f, "export");
                    }
                }
            } else if (s.contains(k) && s[k].is_boolean()) {
                s[k] = !s[k].get<bool>();
                if (k == "realtime") {
                    ui.pushDebugMessage(s[k].get<bool>() ? "Realtime mode enabled" : "Pathtracing enabled",
                                        IM_COL32(246, 214, 92, 245), 3.0f, "mode");
                }
                if (k == "measure" && s.value(k, false)) {
                    s["hud"] = true;
                    s["inspector"] = true;
                    ui.openTab = 2;
                }
                renderer.resetAccumulation();
            }
        };

        std::string lastState, lastStatus;
        bool visible = !embedded;
        bool resting = false;
        const bool timing = std::getenv("BACKPLANE_STUDIO_TIMING") != nullptr;
        uint64_t frames = 0;
        // Menus, tooltips and queued clicks take the panel a few frames after an input.
        constexpr auto kSettle = std::chrono::milliseconds(300);
        std::chrono::steady_clock::time_point awake{};
        for (const auto& line : early) handleAction(line);
        if (embedded && flagWait) std::cout << "loaded" << std::endl;
#ifdef _WIN32
        InFront front;
#endif
        while (running) {
#ifdef _WIN32
            if (!playFile.empty()) front.tick(window);
#endif
            // Detached windows keep their own event loop and survive hub EOF.
            if (!embedded) {
                const bool shown = visible;
                bool told = false;
                if (live && !readControls(visible, control, [&](const auto& cmd) {
                    handleAction(cmd);
                    told = true;
                })) {
                    live = false;
                    visible = true;
                }
                if (told || shown != visible) awake = std::chrono::steady_clock::now() + kSettle;
                // Rest once the last sample and its messages are drawn. The timeout only
                // looks at the control pipe and at whether a message begins to fade.
                else if (converged && !(visible && ui.fading())) {
                    const auto slept = std::chrono::steady_clock::now();
                    if (!resting && timing) std::cout << "rest " << frames << std::endl;
                    resting = true;
                    const bool event = SDL_WaitEventTimeout(nullptr, 24);
                    prevFrameTime += std::chrono::steady_clock::now() - slept;
                    if (!event) continue;
                }
                resting = converged = false;
            }
            if (embedded) {
                bool shown = visible;
                if (!readControls(shown, control, [&](const auto& cmd) {
                    handleAction(cmd);
                    converged = false;
                })) break;
                if (!shown) {
                    visible = false;
                    drag = "none";
                    SDL_Delay(8);
                    continue;
                }
                // Sleep without acquiring a surface after the last sample.
                // The timeout only checks the control pipe, it never redraws.
                if (visible && converged && !SDL_WaitEventTimeout(nullptr, 24)) continue;
                visible = true;
                converged = false;
            }
            auto now = std::chrono::steady_clock::now();
            const float dt = std::chrono::duration<float>(now - prevFrameTime).count();
            prevFrameTime = now;
            if (renderer.heat().fading()) {
                renderer.heat().pass(dt);
                renderer.resetAccumulation();
                moving = now;
            }

            SDL_Event ev;
            while (SDL_PollEvent(&ev)) {
                ImGui_ImplSDL2_ProcessEvent(&ev);
                if (!embedded) awake = std::chrono::steady_clock::now() + kSettle;
                if (ev.type == SDL_QUIT) running = false;
                else if (ev.type == SDL_WINDOWEVENT &&
                         (ev.window.event == SDL_WINDOWEVENT_SIZE_CHANGED ||
                          ev.window.event == SDL_WINDOWEVENT_RESIZED)) {
                    SDL_GetWindowSizeInPixels(window, &fbW, &fbH);
                    if (fbW > 0 && fbH > 0) {
                        ctx.resizeSurface(fbW, fbH);
                        renderer.resize(ctx, static_cast<uint32_t>(fbW), static_cast<uint32_t>(fbH));
                    }
                } else if (!held.empty() && (ev.type == SDL_MOUSEMOTION ||
                           (ev.type == SDL_MOUSEBUTTONUP && ev.button.button == SDL_BUTTON_LEFT) ||
                           (ev.type == SDL_WINDOWEVENT && ev.window.event == SDL_WINDOWEVENT_FOCUS_LOST))) {
                    if (ev.type == SDL_MOUSEMOTION) {
                        std::cout << "drag " << ev.motion.x - pressX << ' ' << ev.motion.y - pressY << std::endl;
                    } else {
                        held.clear();
                        std::cout << "up" << std::endl;
                    }
                } else if (ev.type == SDL_MOUSEBUTTONUP && (ev.button.button == SDL_BUTTON_LEFT ? pressed : ev.button.button == SDL_BUTTON_RIGHT && asked)) {
                    const bool menu = asked;
                    pressed = asked = false;
                    drag = "none";
                    const auto view = viewport();
                    if (menu) { // where in the window, for the app to open it there
                        int ww = 1, wh = 1;
                        SDL_GetWindowSize(window, &ww, &wh);
                        std::cout << "menu " << float(pressX) / float(std::max(1, ww)) << ' ' << float(pressY) / float(std::max(1, wh)) << std::endl;
                    }
                    inView(pressX - view.cx, pressY - view.cy, [&](float a, float u, float v) {
                        std::cout << "picked " << pickPart(ctx, renderer, cam, s, a, u, v) << std::endl;
                    });
                } else if (ev.type == SDL_MOUSEBUTTONUP ||
                           (ev.type == SDL_WINDOWEVENT && ev.window.event == SDL_WINDOWEVENT_FOCUS_LOST)) {
                    drag = "none";
                } else if (ev.type == SDL_KEYDOWN && !ImGui::GetIO().WantCaptureKeyboard) {
                    if (embedded && (ev.key.keysym.mod & (KMOD_CTRL | KMOD_GUI | KMOD_ALT))) continue;
                    auto key = ev.key.keysym.sym;
                    if (embedded && key >= SDLK_0 && key <= SDLK_6) {
                        static const char* views[] = {"hero", "top", "bottom", "front", "right", "back", "left"};
                        handleAction(views[key - SDLK_0]);
                        continue;
                    }
                    if (key == SDLK_ESCAPE && !embedded && !ev.key.repeat && (!playFile.empty() || (SDL_GetWindowFlags(window) & SDL_WINDOW_FULLSCREEN_DESKTOP))) {
                        if (playing.on()) filmed = !playing.end(ctx, renderer, "stopped");
                        else if (!playFile.empty()) running = false; // the window was opened for the script
                        else SDL_SetWindowFullscreen(window, 0);
                        continue;
                    }
                    if (key == SDLK_SPACE && !playFile.empty() && !playing.on()) { // once more, to look at
                        playing.begin(renderer, manifest, playFile, {}, 0, 0);
                        continue;
                    }
                    switch (key) {
                        case SDLK_LEFT: case SDLK_RIGHT: case SDLK_UP: case SDLK_DOWN: {
                            int x = (key == SDLK_RIGHT) - (key == SDLK_LEFT);
                            int y = (key == SDLK_DOWN) - (key == SDLK_UP);
                            if (ev.key.keysym.mod & KMOD_SHIFT) pan(30*x, 30*y);
                            else {
                                cam.yawDeg += x * 10;
                                cam.pitchDeg = std::clamp(cam.pitchDeg - y * 10, -89.5f, 89.5f);
                                s["shot"] = "custom";
                            }
                            renderer.resetAccumulation();
                            break;
                        }
                        case SDLK_EQUALS: case SDLK_PLUS: case SDLK_MINUS:
                            zoomAt(key == SDLK_MINUS ? 1/1.2f : 1.2f, 0.0f, 0.0f);
                            renderer.resetAccumulation();
                            break;
                        case SDLK_o: handleAction("ortho"); break;
                        case SDLK_HOME:
                        case SDLK_f: handleAction("fit"); break;
                        case SDLK_r:
                            if (embedded) std::cout << "refresh" << std::endl;
                            else handleAction("cw");
                            break;
                        case SDLK_ESCAPE:
                            if (embedded && !ev.key.repeat) std::cout << "escape" << std::endl;
                            break;
                        case SDLK_b: handleAction("flip"); break;
                        case SDLK_h: handleAction("hud"); break;
                        case SDLK_i: handleAction("inspector"); break;
                        case SDLK_t: handleAction("turntable"); break;
                        case SDLK_1: handleAction("hero"); break;
                        case SDLK_2: handleAction("closeup"); break;
                        case SDLK_3: handleAction("top"); break;
                        case SDLK_4: handleAction("bottom"); break;
                        case SDLK_5: handleAction("edge"); break;
                        default: break;
                    }
                } else if (!ImGui::GetIO().WantCaptureMouse) {
                    if (ev.type == SDL_MOUSEBUTTONDOWN) {
                        if (embedded) std::cout << "dismiss" << std::endl;
                        const auto mods = SDL_GetModState();
                        if (ev.button.button == SDL_BUTTON_LEFT && !(mods & (KMOD_ALT | KMOD_SHIFT | KMOD_CTRL | KMOD_GUI))) {
                            // a part a hand works is worked, and the view stays as it is
                            const auto view = viewport();
                            inView(ev.button.x - view.cx, ev.button.y - view.cy, [&](float a, float u, float v) {
                                if (renderer.heat().works()) held = pickPart(ctx, renderer, cam, s, a, u, v);
                            });
                            if (!renderer.heat().worked(held)) held.clear();
                            if (!held.empty()) {
                                pressX = ev.button.x; pressY = ev.button.y;
                                std::cout << "down " << held << std::endl;
                                continue;
                            }
                        }
                        if (ev.button.button == SDL_BUTTON_LEFT && ev.button.clicks == 2) {
                            handleAction("fit");
                            continue;
                        }
                        if (ev.button.button == SDL_BUTTON_LEFT)
                            drag = drags[mods & KMOD_ALT ? 5 : mods & KMOD_SHIFT ? 3 : mods & (KMOD_CTRL|KMOD_GUI) ? 4 : 0];
                        else if (ev.button.button == SDL_BUTTON_MIDDLE) drag = drags[1];
                        else if (ev.button.button == SDL_BUTTON_RIGHT) drag = drags[2];
                        lastMx = pressX = ev.button.x; lastMy = pressY = ev.button.y;
                        const bool plain = embedded && !(mods & (KMOD_ALT | KMOD_SHIFT | KMOD_CTRL | KMOD_GUI));
                        pressed = plain && ev.button.button == SDL_BUTTON_LEFT;
                        asked = plain && ev.button.button == SDL_BUTTON_RIGHT;
                        grabbed = true;
                    } else if (ev.type == SDL_MOUSEMOTION && (pressed || asked) && std::abs(ev.motion.x - pressX) <= 4 &&
                               std::abs(ev.motion.y - pressY) <= 4) {
                        // still a click
                    } else if (ev.type == SDL_MOUSEMOTION && (drag != "none")) {
                        pressed = asked = false;
                        int dx = ev.motion.x - lastMx;
                        int dy = ev.motion.y - lastMy;
                        // Turn about what is in the middle; pan holds what is under the pointer.
                        if (grabbed && (drag == "pan" || (drag == "rotate" && cam.onSurface))) {
                            const auto view = viewport();
                            const bool held = drag == "pan";
                            anchorAt(held ? lastMx - view.cx : 0.0f, held ? lastMy - view.cy : 0.0f);
                        }
                        grabbed = false;
                        lastMx = ev.motion.x; lastMy = ev.motion.y;
                        if (drag == "rotate") {
                            s["turntable"] = false;
                            s["shot"] = "custom";
                            cam.yawDeg -= dx * 0.35f;
                            cam.pitchDeg = std::clamp(cam.pitchDeg + dy * 0.30f, -89.5f, 89.5f);
                        } else if (drag == "roll") {
                            cam.rollDeg += dx * .35f;
                            s["shot"] = "custom";
                        } else if (drag == "zoom") {
                            zoomAt(std::exp(-.01f * direction * dy), 0.0f, 0.0f);
                        } else if (drag == "pan") {
                            pan(dx, dy);
                        }
                        renderer.resetAccumulation();
                    } else if (ev.type == SDL_MOUSEWHEEL) {
                        const auto mods = SDL_GetModState();
                        const auto& wheel = wheels[mods & KMOD_SHIFT ? 1 : mods & (KMOD_CTRL|KMOD_GUI) ? 2 : mods & KMOD_ALT ? 3 : 0];
                        if (wheel != "zoom") {
                            if (wheel == "none") continue;
                            float x = ev.wheel.preciseX, y = ev.wheel.preciseY;
                            pan(35 * (wheel == "pan-h" ? y : wheel == "pan-v" ? 0 : x), wheel == "pan-h" ? 0 : 35*y);
                            renderer.resetAccumulation();
                            continue;
                        }
                        int x, y;
                        SDL_GetMouseState(&x, &y);
                        const auto view = viewport();
                        // One event of a free-spinning wheel can carry a dozen notches.
                        const float notches = std::clamp(direction * ev.wheel.preciseY, -4.0f, 4.0f);
                        zoomAt(std::pow(0.88f, -notches), x - view.cx, y - view.cy);
                        renderer.resetAccumulation();
                    }
                }
            }

            if (s.value("turntable", false)) {
                cam.yawDeg += dt * 18.0f;
                if (cam.yawDeg > 180.0f) cam.yawDeg -= 360.0f;
                renderer.resetAccumulation();
            }

            WGPUSurfaceTexture surfTex{};
            wgpuSurfaceGetCurrentTexture(ctx.surface, &surfTex);
            if (surfTex.status != WGPUSurfaceGetCurrentTextureStatus_SuccessOptimal &&
                surfTex.status != WGPUSurfaceGetCurrentTextureStatus_SuccessSuboptimal) {
                if (surfTex.texture) wgpuTextureRelease(surfTex.texture);
                SDL_Delay(8);
                continue;
            }
            WGPUTextureView backView = wgpuTextureCreateView(surfTex.texture, nullptr);

            cam.focalLengthMm = s.value("focal", 85.0f);
            cam.fstop = s.value("aperture", 18.0f);
            cam.focusOffsetMm = s.value("focusOffset", 0.0f);
            cam.ortho = s.value("ortho", false);
            cam.dofEnabled = s.value("dof", true) && !cam.ortho;
            RenderSettings rs = settingsFromJson(s, schema, manifest, assetsDir, ctx, renderer);

            if (playing.on()) {
                const auto shown = [&] {
                    wgpuSurfacePresent(ctx.surface);
                    wgpuTextureViewRelease(backView);
                    wgpuTextureRelease(surfTex.texture);
                };
                if (playing.saving()) {
                    if (playing.step(ctx, renderer, cam, rs)) {
                        const auto part = Filming::within(static_cast<uint32_t>(fbW), static_cast<uint32_t>(fbH), playing.width(), playing.height());
                        renderer.presentAccumulated(ctx, backView, &part);
                        shown();
                        SDL_SetWindowTitle(window, ("SexyRendr — " + std::to_string(int(100.0f * playing.share())) + " %").c_str());
                        continue;
                    }
                } else if (playing.pose(ctx, renderer, cam, rs, float(fbW) / float(std::max(1, fbH)), dt)) {
                    // A late picture had more samples than there was time for.
                    if (dt > 0.024f && ++playLate == 4) playSamples = 1;
                    for (uint32_t i = 1; i <= playSamples; ++i)
                        renderer.renderSample(ctx, cam, rs, renderer.keptView(ctx), i == playSamples);
                    renderer.showKept(ctx, backView, 1.0f);
                    shown();
                    continue;
                } else playing.end(ctx, renderer, "ok");
                SDL_SetWindowTitle(window, title.c_str());
                s["shot"] = "custom";
                s["flip"] = playing.flip();
                filmed = true;
            }
            if (filming.on()) {
                if (filming.step(ctx, renderer)) {
                    const auto part = Filming::within(static_cast<uint32_t>(fbW), static_cast<uint32_t>(fbH));
                    renderer.presentAccumulated(ctx, backView, &part);
                    wgpuSurfacePresent(ctx.surface);
                    wgpuTextureViewRelease(backView);
                    wgpuTextureRelease(surfTex.texture);
                    continue;
                }
                filmed = true;
            }
            if (filmed) {
                filmed = false;
                renderer.resize(ctx, static_cast<uint32_t>(fbW), static_cast<uint32_t>(fbH));
                for (const auto& act : std::exchange(later, {})) handleAction(act);
            }

            const bool rtMode = s.value("realtime", false);
            if (rtMode != prevRtMode) {
                renderer.resetAccumulation();
                prevRtMode = rtMode;
            }
            const uint32_t targetSamples = static_cast<uint32_t>(std::clamp(s.value("samples", 32), 1, 256));
            const bool activeMove = drag != "none" || s.value("turntable", false) ||
                std::chrono::steady_clock::now() - moving < std::chrono::milliseconds(250);

            float kept = 1.0f - std::chrono::duration<float>(std::chrono::steady_clock::now() - traced).count() / 0.6f;

            // Center the interactive preview in the uncovered area. Exports
            // keep the original camera and never include the drawer offset.
            CameraState preview = cam;
            if (embedded && s.value("inspector", false)) {
                int w, h;
                SDL_GetWindowSize(window, &w, &h);
                const auto view = viewport();
                preview.distanceM *= view.scale;
                offset(preview, view.cx-w*.5f, view.cy-h*.5f);
            }
            const bool ready = (rtMode && !flagRtIndirect) || renderer.pollBvh(ctx, rs.flipBack);
            // A new view or setting is seen at once. What was traced for the last one is of no use.
            const bool changed = renderer.sampleCount() == 0 || !(preview == shownCam) || s != shownState;
            shownCam = preview;
            if (changed) shownState = s;
            if (firstFrame || !ready || rtMode || activeMove || changed ||
                (prevWasDeferred && renderer.sampleCount() < kRestingSamples)) {
                // Realtime mode or active drag: stay in fast 60+ FPS Stage 1 Deferred (never run idle PT!)
                rs.realtime = true;
                rs.pathtrace = false;
                rs.useOidn = false;
                rs.rtIndirect = flagRtIndirect && ready && !firstFrame;
                if (changed || !prevWasDeferred || rs.rtIndirect) {
                    // Frames wait for the display: one that comes late had more samples than it had time for.
                    if (wasMoving && dt > 0.024f && movingSamples > 1) { movingSamples = 1; ++late; }
                    else if (wasMoving && dt < 0.018f && late < 3) movingSamples = kMovingSamples;
                    const uint32_t samples = rs.rtIndirect ? 1 : movingSamples;
                    renderer.resetAccumulation();
                    for (uint32_t i = 1; i <= samples; ++i)
                        renderer.renderSample(ctx, preview, rs, renderer.keptView(ctx), i == samples);
                    wasMoving = true;
                } else {
                    // At rest: smoother with each sample. Two or three alone would lose the single one's own filter.
                    if (renderer.sampleCount() < kRestingSamples)
                        renderer.renderSample(ctx, preview, rs, renderer.keptView(ctx),
                                              renderer.sampleCount() + 1 >= kMovingSamples);
                    wasMoving = false;
                }
                prevWasDeferred = true;
                renderer.showKept(ctx, backView, 1.0f);
            } else {
                if (prevWasDeferred) {
                    renderer.resetAccumulation();
                    prevWasDeferred = false;
                }
                if (renderer.sampleCount() < targetSamples) {
                    // Idle progressive Stage 2 Path Tracing + temporally-aligned AOVs up to targetSamples,
                    // out of sight: its first samples are mostly grain, so the clean picture stays up.
                    rs.realtime = false;
                    rs.pathtrace = true;
                    rs.useOidn = true;
                    renderer.renderSample(ctx, preview, rs, nullptr, false);
                    // Trigger live OIDN immediately once targetSamples (e.g. 32 or 96) finishes!
                    if (renderer.sampleCount() >= targetSamples && !renderer.isDenoised()) {
                        int oidnMs = 0;
                        if (renderer.denoiseAccumulated(ctx, &oidnMs)) {
                            ui.pushDebugMessage("Denoising finished (" + std::to_string(oidnMs) + " ms)",
                                                IM_COL32(104, 236, 200, 245), 4.5f, "oidn");
                        }
                    }
                    if (renderer.sampleCount() >= targetSamples) {
                        traced = std::chrono::steady_clock::now();
                        kept = 1.0f;
                    }
                    const uint32_t n = renderer.sampleCount();
                    if (n == 1) traceBegan = std::chrono::steady_clock::now();
                    if (sieveNow(n, targetSamples, std::chrono::duration<double, std::milli>(
                                     std::chrono::steady_clock::now() - traceBegan).count()))
                        renderer.presentSieved(ctx, renderer.keptView(ctx));
                    renderer.showKept(ctx, backView, 1.0f);
                } else {
                    // Converged (+ OIDN denoised): re-present accumulated HDR without burning GPU
                    rs.pathtrace = true;
                    renderer.presentAccumulated(ctx, backView);
                    // The traced picture comes in over the one it takes the place of.
                    if (kept > 0.0f) renderer.showKept(ctx, backView, kept);
                }
            }

            // Pure Dear ImGui overlay pass on top of the 3D scene
            ImGui_ImplSDL2_NewFrame();
            ImGui::NewFrame();
            if (!rs.pathtrace) {
                const float rawMs = std::clamp(dt * 1000.0f, 0.25f, 250.0f);
                smoothedMs = smoothedMs * 0.88f + rawMs * 0.12f;
                fpsUpdateAccum += dt;
                if (fpsUpdateAccum >= 0.15f) {
                    shownMs = smoothedMs;
                    shownFps = 1000.0f / std::max(0.1f, smoothedMs);
                    fpsUpdateAccum = 0.0f;
                }
            }
            std::string status;
            if (!rs.pathtrace) {
                char fpsBuf[64];
                std::snprintf(fpsBuf, sizeof fpsBuf, "%.1f FPS (%.2f ms)", shownFps, shownMs);
                status = std::string("Realtime\n") + fpsBuf + "\n" + ctx.adapterName;
            } else if (renderer.isDenoised()) {
                status = "Pathtracing " + std::to_string(renderer.sampleCount()) + " spp (OIDN)\n" + ctx.adapterName;
            } else {
                status = "Pathtracing " + std::to_string(renderer.sampleCount()) + "/" +
                         std::to_string(targetSamples) + "\n" + ctx.adapterName;
            }
            edited = false;
            if (visible) ui.inspector(s, manifest, status, handleAction);
            else ImGui::GetForegroundDrawList()->AddText(ImVec2(16, 16), IM_COL32_WHITE, manifest.boardName.c_str());
#ifdef __APPLE__
            hitCtx.minX = ui.dragGapMinX;
            hitCtx.maxX = ui.dragGapMaxX;
#endif
            ImGui::Render();

            WGPUCommandEncoder enc = wgpuDeviceCreateCommandEncoder(ctx.device, nullptr);
            WGPURenderPassColorAttachment ca{};
            ca.view = backView;
            ca.depthSlice = WGPU_DEPTH_SLICE_UNDEFINED;
            ca.loadOp = visible ? WGPULoadOp_Load : WGPULoadOp_Clear;
            ca.clearValue = {0.02, 0.02, 0.02, 1.0};
            ca.storeOp = WGPUStoreOp_Store;
            WGPURenderPassDescriptor rpd{};
            rpd.colorAttachmentCount = 1; rpd.colorAttachments = &ca;
            WGPURenderPassEncoder pass = wgpuCommandEncoderBeginRenderPass(enc, &rpd);
            imguiWgpu.render(ctx, pass, ImGui::GetDrawData());
            wgpuRenderPassEncoderEnd(pass);
            wgpuRenderPassEncoderRelease(pass);
            WGPUCommandBuffer cb = wgpuCommandEncoderFinish(enc, nullptr);
            wgpuQueueSubmit(ctx.queue, 1, &cb);
            wgpuCommandBufferRelease(cb);
            wgpuCommandEncoderRelease(enc);

            converged = !edited && ready && !(firstFrame && flagRtIndirect) && !activeMove && (rtMode ? flagRtIndirect || renderer.sampleCount() >= kRestingSamples
                                                         : !prevWasDeferred && renderer.sampleCount() >= targetSamples && kept <= 0.0f)
                && !ImGui::IsAnyItemActive() && std::chrono::steady_clock::now() >= awake;
            wgpuSurfacePresent(ctx.surface);
            ++frames;
            if (embedded) {
                if (!rs.pathtrace || renderer.sampleCount() % 4 == 0 || renderer.sampleCount() >= targetSamples) {
                    std::string info = !rs.pathtrace ? "rt" : std::to_string(renderer.sampleCount()) +
                        (renderer.isDenoised() ? " spp · OIDN" : " spp");
                    if (lastStatus != info) std::cout << "status " << (lastStatus = info) << std::endl;
                }
                if (firstFrame) std::cout << "present" << std::endl;
                if (!tracing && rs.pathtrace) std::cout << "trace" << std::endl;
                std::string state = std::string("state ") + (cam.ortho ? "1 " : "0 ") +
                    (s.value("inspector", false) ? "1 " : "0 ") + s.value("shot", std::string("custom"));
                if (firstFrame || lastState != state) std::cout << (lastState = state) << std::endl;
            }
            firstFrame = false;
            tracing = rs.pathtrace;
            wgpuTextureViewRelease(backView);
            wgpuTextureRelease(surfTex.texture);
        }

        filming.end(renderer, "stopped");
        playing.end(ctx, renderer, "stopped");
        imguiWgpu.shutdown();
        ImGui_ImplSDL2_Shutdown();
        ImGui::DestroyContext();
        renderer.shutdown();
        ctx.shutdown();
        SDL_DestroyWindow(window);
        SDL_Quit();
        return 0;
    } catch (const std::exception& e) {
        std::cerr << "[sexcrandr_wgpu] Fatal: " << e.what() << "\n";
        return 1;
    }
}
