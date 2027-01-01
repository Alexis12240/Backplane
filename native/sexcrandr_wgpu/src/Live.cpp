#include "Live.h"

#include <algorithm>
#include <cmath>
#include <fstream>
#include <sstream>
#include <stdexcept>

namespace sexcrandr::wgpu_app {

using Json = nlohmann::json;

Live Live::read(const std::filesystem::path& file) {
    std::ifstream in(file, std::ios::binary);
    if (!in) throw std::runtime_error("the simulation's file cannot be read");
    const Json doc = Json::parse(in, nullptr, false);
    if (!doc.is_object() || !doc.contains("frames") || !doc["frames"].is_array() || doc["frames"].empty())
        throw std::runtime_error("the simulation's file must be an object with a list of `frames`");
    Live out;
    if (doc.contains("hz")) {
        if (!doc["hz"].is_number()) throw std::runtime_error("the simulation's `hz` must be a number");
        out.mHz = doc["hz"].get<float>();
    }
    if (!(out.mHz >= 0.1f && out.mHz <= 1000.0f)) throw std::runtime_error("the simulation's `hz` must be from 0.1 to 1000");
    for (const auto& frame : doc["frames"]) {
        if (!frame.is_object()) throw std::runtime_error("each of the simulation's frames must be an object");
        for (const char* key : {"nets", "lights"})
            if (frame.contains(key) && !frame[key].is_object())
                throw std::runtime_error(std::string("a frame's `") + key + "` must be an object of numbers");
        if (frame.contains("poses")) {
            if (!frame["poses"].is_object()) throw std::runtime_error("a frame's `poses` must be an object of [mm down, degrees turned]");
            for (const auto& [ref, p] : frame["poses"].items())
                if (!p.is_array() || p.size() != 2 || !p[0].is_number() || !p[1].is_number())
                    throw std::runtime_error("the pose of " + ref + " must be [mm down, degrees turned]");
        }
        out.mFrames.push_back(frame);
    }
    return out;
}

std::vector<std::string> Live::at(float at) const {
    if (mFrames.empty()) return {};
    const float along = std::clamp(at * mHz, 0.0f, float(mFrames.size() - 1));
    const size_t i = size_t(along), j = std::min(i + 1, mFrames.size() - 1);
    const float u = along - float(i);
    const Json &a = mFrames[i], &b = mFrames[j];
    const auto between = [&](const Json& x, const Json* y) { // a number that is in both
        return y && x.is_number() && y->is_number() ? x.get<float>() + (y->get<float>() - x.get<float>()) * u : x.is_number() ? x.get<float>() : 0.0f;
    };
    const auto other = [&](const char* key, const std::string& name) -> const Json* {
        return b.contains(key) && b[key].contains(name) ? &b[key][name] : nullptr;
    };
    Json now = Json::object();
    for (const char* key : {"nets", "lights"}) {
        if (!a.contains(key)) continue;
        now[key] = Json::object();
        for (const auto& [name, v] : a[key].items()) now[key][name] = between(v, other(key, name));
    }
    if (a.contains("screens")) now["screens"] = a["screens"];
    std::vector<std::string> out{"now " + now.dump()};
    if (a.contains("poses"))
        for (const auto& [ref, p] : a["poses"].items()) {
            const Json* q = other("poses", ref);
            std::ostringstream say;
            say << "pose " << ref << ' ' << between(p[0], q ? &(*q)[0] : nullptr) << ' ' << between(p[1], q ? &(*q)[1] : nullptr);
            out.push_back(say.str());
        }
    return out;
}

bool Live::between(const std::vector<std::string>& then, const std::vector<std::string>& from, const std::vector<std::string>& to, float along) {
    if (then == from && then == to) return true;
    if (then.size() != from.size() || then.size() != to.size()) return false;
    for (size_t i = 0; i < then.size(); ++i) {
        if (then[i] == from[i] && then[i] == to[i]) continue;
        if (then[i].rfind("now ", 0) || from[i].rfind("now ", 0) || to[i].rfind("now ", 0)) return false; // a cap or a shaft that moves
        const Json c = Json::parse(then[i].substr(4)), a = Json::parse(from[i].substr(4)), b = Json::parse(to[i].substr(4));
        if (c.value("screens", Json()) != a.value("screens", Json()) || c.value("screens", Json()) != b.value("screens", Json())) return false;
        for (const auto& [key, most] : {std::pair{"nets", 0.05f}, std::pair{"lights", 0.01f}}) { // volts; of a lamp's full light
            if (c.contains(key) != a.contains(key) || c.contains(key) != b.contains(key)) return false;
            if (!c.contains(key)) continue;
            for (const auto& [name, v] : c[key].items()) {
                if (!a[key].contains(name) || !b[key].contains(name)) return false;
                const float x = a[key][name].get<float>(), y = b[key][name].get<float>();
                if (std::fabs(v.get<float>() - (x + (y - x) * along)) > most) return false;
            }
        }
    }
    return true;
}

} // namespace sexcrandr::wgpu_app
