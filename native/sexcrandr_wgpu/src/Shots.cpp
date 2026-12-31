#include "Shots.h"

#include <algorithm>
#include <cmath>
#include <map>
#include <set>
#include <sstream>
#include <stdexcept>

namespace sexcrandr::wgpu_app {
namespace {

constexpr float kLongest = 180.0f;

[[noreturn]] void wrong(const std::string& what) { throw std::runtime_error(what); }

float smooth(float x) {
    x = std::clamp(x, 0.0f, 1.0f);
    return x * x * (3.0f - 2.0f * x);
}

float number(const Json& o, const char* key, float otherwise, float least, float most, const std::string& where) {
    if (!o.contains(key)) return otherwise;
    if (!o[key].is_number()) wrong(where + ": `" + key + "` must be a number");
    const float v = o[key].get<float>();
    if (!(v >= least && v <= most)) {
        std::ostringstream say;
        say << where << ": `" << key << "` must be from " << least << " to " << most;
        wrong(say.str());
    }
    return v;
}

void only(const Json& o, const std::set<std::string>& known, const std::string& where) {
    if (!o.is_object()) wrong(where + " must be an object");
    for (const auto& [key, value] : o.items()) {
        if (known.count(key)) continue;
        std::string all;
        for (const auto& k : known) all += (all.empty() ? "" : ", ") + k;
        wrong(where + ": no such key `" + key + "`. There are: " + all);
    }
}

// Through four points in a row, at `t` between the middle two.
float curve(float a, float b, float c, float d, float t) {
    return 0.5f * (2 * b + (c - a) * t + (2 * a - 5 * b + 4 * c - d) * t * t + (3 * b - a - 3 * c + d) * t * t * t);
}

} // namespace

Shots Shots::read(const std::string& text, const DeferredRenderer& renderer, const SceneManifest& m) {
    const Json doc = Json::parse(text, nullptr, false);
    if (doc.is_discarded()) wrong("the script is not JSON");
    only(doc, {"shots"}, "the script");
    if (!doc.contains("shots") || !doc["shots"].is_array() || doc["shots"].empty()) wrong("`shots` must be a list of at least one shot");

    Shots out;
    const auto parts = renderer.partBounds();
    const float boardW = m.boardSizeX_mm * 0.001f, boardD = m.boardSizeZ_mm * 0.001f, diag = std::hypot(boardW, boardD);
    out.mLift = std::clamp(diag * 0.2f, 0.012f, 0.05f);

    std::map<Stage, std::string> built;
    Pose last{{0, renderer.topPlaneY(false), 0}, 0.0f, -22.0f, 32.0f, 0.0f};
    bool lastFlip = false;
    float now = 0.0f;
    int index = 0;
    for (const auto& shot : doc["shots"]) {
        const std::string where = "shot " + std::to_string(++index);
        only(shot, {"name", "seconds", "hold", "path", "ease", "side", "build", "apart", "live"}, where);
        Shot s{};
        const float lasts = number(shot, "seconds", 5.0f, 0.1f, 120.0f, where);
        const float hold = number(shot, "hold", 0.0f, 0.0f, 30.0f, where);
        s.from = now;
        s.live = number(shot, "live", out.mShots.empty() ? 0.0f : out.mShots.back().live + now - out.mShots.back().from, 0.0f, 3600.0f, where);
        s.moves = now + lasts;
        s.to = now = s.moves + hold;
        s.even = shot.contains("ease") && shot["ease"].is_boolean() && !shot["ease"].get<bool>();
        const std::string side = shot.value("side", std::string(lastFlip ? "back" : "front"));
        if (side != "front" && side != "back") wrong(where + ": `side` is `front` or `back`");
        s.flip = side == "back";

        // What of the board comes in this shot: one after the other, the parts for longer.
        std::vector<Stage> comes;
        if (shot.contains("build")) {
            if (!shot["build"].is_array()) wrong(where + ": `build` must be a list");
            for (const auto& what : shot["build"]) {
                static const std::map<std::string, Stage> names{
                    {"copper", Copper}, {"mask", Mask}, {"silkscreen", Silk}, {"solder", Solder}, {"parts", Parts}};
                const auto found = what.is_string() ? names.find(what.get<std::string>()) : names.end();
                if (found == names.end()) wrong(where + ": `build` takes copper, mask, silkscreen, solder and parts");
                if (!built.emplace(found->second, where).second)
                    wrong(where + ": " + found->first + " was already built in " + built[found->second]);
                comes.push_back(found->second);
            }
            std::sort(comes.begin(), comes.end());
            float weight = 0.0f, at = s.from + 0.04f * lasts;
            for (const Stage c : comes) weight += c == Parts ? 3.0f : 1.0f;
            for (const Stage c : comes) {
                const float took = 0.92f * lasts * (c == Parts ? 3.0f : 1.0f) / weight;
                out.mStages[c] = {at, at + took, -1.0f};
                at += took;
                out.mBuilds = true;
            }
        }
        if (shot.value("apart", false)) {
            if (std::find(comes.begin(), comes.end(), Parts) == comes.end()) wrong(where + ": `apart` goes with `build`: [\"parts\"]");
            out.mStages[Parts].seen = s.from;
        }

        // The way of the camera. What a pose does not say is as in the one before.
        const Json path = shot.value("path", Json::array());
        if (!path.is_array()) wrong(where + ": `path` must be a list of poses");
        int step = 0;
        std::vector<Pose> poses;
        for (const auto& p : path) {
            const std::string here = where + ", pose " + std::to_string(++step);
            only(p, {"look", "height", "width", "yaw", "pitch", "roll"}, here);
            Pose pose = last;
            const float plane = renderer.topPlaneY(s.flip);
            bool moved = false;
            if (p.contains("look")) {
                moved = true;
                const Json& look = p["look"];
                if (look.is_array() && look.size() == 2 && look[0].is_number() && look[1].is_number()) {
                    const float x = (look[0].get<float>() - m.boardCenterX_mm) * 0.001f;
                    pose.at = {s.flip ? -x : x, plane, (look[1].get<float>() - m.boardCenterZ_mm) * 0.001f};
                    pose.width = std::max(0.012f, diag * 0.25f);
                } else if (look == "board") {
                    pose.at = {0, plane, 0};
                    pose.width = 0.0f; // fitted, for the shape of the picture
                } else if (look.is_string() && parts.count(look.get<std::string>())) {
                    const auto& [lo, hi] = parts.at(look.get<std::string>());
                    const Mat4 to = renderer.assemblyMatrix(s.flip);
                    const Vec3 c = to.transformPoint((lo + hi) * 0.5f);
                    pose.at = c;
                    pose.width = std::clamp(3.0f * std::max(hi.x - lo.x, hi.z - lo.z), 0.008f, std::max(0.02f, diag));
                } else {
                    wrong(here + ": `look` is \"board\", the reference of a part on it, or [x, y] in the board's millimetres" +
                          (look.is_string() ? "; there is no part " + look.get<std::string>() + " with a body" : ""));
                }
            }
            if (p.contains("height")) pose.at.y = plane + number(p, "height", 0, -5, 200, here) * 0.001f;
            pose.width = number(p, "width", pose.width * 1000.0f, 1.0f, 2000.0f, here) * 0.001f;
            pose.yaw = number(p, "yaw", pose.yaw, -3600, 3600, here);
            pose.pitch = number(p, "pitch", pose.pitch, -89, 89, here);
            pose.roll = number(p, "roll", moved ? 0.0f : pose.roll, -360, 360, here);
            poses.push_back(last = pose);
        }
        // One pose is where it goes from where the last shot ended; several are its own way, and it is cut to.
        s.cut = index == 1 || poses.size() > 1 || s.flip != lastFlip;
        if (poses.size() < 2 && !s.cut) poses.insert(poses.begin(), out.mShots.back().path.back());
        if (poses.empty()) poses.push_back(last);
        s.path = std::move(poses);
        lastFlip = s.flip;
        out.mShots.push_back(std::move(s));
    }
    if (now > kLongest) wrong("the shots together are longer than 180 seconds");
    out.mSeconds = now;
    // From corner to corner, however it is turned, and a little more where parts come from above it.
    out.mAcross = diag * (out.mStages[Parts].from >= 0.0f ? 1.45f : 1.2f);

    std::vector<std::pair<float, uint32_t>> bySize;
    const auto& refs = renderer.partNames();
    for (uint32_t i = 0; i < refs.size(); ++i) {
        const auto found = parts.find(refs[i]);
        if (found == parts.end()) continue;
        const Vec3 d = found->second.second - found->second.first;
        bySize.push_back({d.x * d.y * d.z, i});
    }
    std::stable_sort(bySize.begin(), bySize.end(), [](const auto& a, const auto& b) { return a.first < b.first; });
    for (size_t i = 0; i < bySize.size(); ++i)
        out.mOrder.push_back({bySize[i].second, bySize.size() < 2 ? 0.0f : float(i) / float(bySize.size() - 1)});
    return out;
}

float Shots::fitted(float aspect) const { return mAcross * std::max(1.0f, aspect / 1.75f); }

float Shots::live(float at) const {
    size_t i = 0;
    while (i + 1 < mShots.size() && at >= mShots[i + 1].from) ++i;
    return mShots[i].live + at - mShots[i].from;
}

bool Shots::moment(float at, float before, float aspect, CameraState& cam, bool& flip, Building& built) const {
    size_t i = 0;
    while (i + 1 < mShots.size() && at >= mShots[i + 1].from) ++i;
    const Shot& s = mShots[i];
    const float focal = cam.focalLengthMm * std::min(1.0f, aspect / 1.5f), perDepth = 24.0f / std::max(1.0f, focal);
    const float whole = fitted(aspect);
    const auto width = [&](const Pose& p) { return p.width > 0.0f ? p.width : whole; };

    float t = s.moves > s.from ? std::clamp((at - s.from) / (s.moves - s.from), 0.0f, 1.0f) : 1.0f;
    if (!s.even) t = smooth(t);
    const int n = int(s.path.size());
    const float along = t * float(n - 1);
    const int k = std::clamp(int(along), 0, std::max(0, n - 2));
    const float u = along - float(k);
    const auto pose = [&](int j) -> const Pose& { return s.path[size_t(std::clamp(j, 0, n - 1))]; };
    const auto mix = [&](auto&& of) { return n < 2 ? of(pose(0)) : curve(of(pose(k - 1)), of(pose(k)), of(pose(k + 1)), of(pose(k + 2)), u); };
    cam.targetOffset = {mix([](const Pose& p) { return p.at.x; }), mix([](const Pose& p) { return p.at.y; }),
                        mix([](const Pose& p) { return p.at.z; })};
    cam.yawDeg = std::remainder(mix([](const Pose& p) { return p.yaw; }), 360.0f);
    cam.pitchDeg = std::clamp(mix([](const Pose& p) { return p.pitch; }), -89.0f, 89.0f);
    cam.rollDeg = mix([](const Pose& p) { return p.roll; });
    // By its logarithm: coming nearer is as even as it looks.
    const float across = std::exp(mix([&](const Pose& p) { return std::log(width(p)); }));
    cam.distanceM = across / (aspect * perDepth);
    cam.lensFromM = whole / (aspect * perDepth);
    cam.autoFocus = cam.onSurface = true;
    flip = s.flip;

    const auto share = [&](Stage stage) {
        const Span& span = mStages[stage];
        return span.from < 0.0f ? 1.0f : std::clamp((at - span.from) / (span.to - span.from), 0.0f, 1.0f);
    };
    built = {};
    built.copper = smooth(share(Copper));
    built.mask = smooth(share(Mask));
    built.silk = smooth(share(Silk));
    built.solder = smooth(share(Solder));
    built.parts.clear();
    const float all = share(Parts);
    built.placed = all;
    if (mStages[Parts].from >= 0.0f && all < 1.0f) {
        // Each comes down in a third of the time, and they set off one after the other.
        constexpr float kFall = 0.34f;
        built.parts.assign(mOrder.size() ? 1 + size_t(std::max_element(mOrder.begin(), mOrder.end())->first) : 0, {0.0f, 1.0f});
        const float seen = mStages[Parts].seen;
        for (const auto& [part, turn] : mOrder) {
            const float fell = std::clamp((all - turn * (1.0f - kFall)) / kFall, 0.0f, 1.0f);
            const float left = std::pow(1.0f - fell, 3.0f); // fast at first, set down softly
            const float high = seen >= 0.0f ? 0.35f + 0.65f * turn : 1.0f;
            built.parts[part] = {left * mLift * high,
                                 seen >= 0.0f ? (at >= seen ? 1.0f : 0.0f) : smooth(fell / 0.22f)};
        }
    }
    return i > 0 && s.cut && before < s.from && at >= s.from;
}

} // namespace sexcrandr::wgpu_app
