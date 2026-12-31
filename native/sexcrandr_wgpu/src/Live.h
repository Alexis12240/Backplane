#pragma once

#include <nlohmann/json.hpp>

#include <filesystem>
#include <string>
#include <vector>

namespace sexcrandr::wgpu_app {

// A circuit that was worked, written down to be filmed (README, "Shots"): what its nets, lights, screens, caps and shafts did, so many
// times a second. Between two of them the lights and the voltages go evenly from one to the next.
class Live {
  public:
    // Throws std::runtime_error with what is wrong.
    static Live read(const std::filesystem::path& file);

    bool any() const { return !mFrames.empty(); }
    // The commands (`now`, `pose`) that put a scene as it was `at` seconds in; before the first and after the last it stands still.
    std::vector<std::string> at(float at) const;

  private:
    float mHz = 30.0f;
    std::vector<nlohmann::json> mFrames;
};

} // namespace sexcrandr::wgpu_app
