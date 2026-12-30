#pragma once

#include <cstdint>
#include <filesystem>
#include <memory>
#include <string>

namespace sexcrandr::wgpu_app {

// An MP4 file (H.264), written picture by picture with what the system has for it: Media Foundation on
// Windows, AVFoundation on a Mac, and the `ffmpeg` command elsewhere.
class Movie {
  public:
    virtual ~Movie() = default;
    // `width` and `height` are even. Nothing, and why, when there is no way to write one here.
    static std::unique_ptr<Movie> open(const std::filesystem::path& path, uint32_t width, uint32_t height, uint32_t fps,
                                       std::string& why);
    // The next picture: RGBA, from the top row down.
    virtual bool add(const uint8_t* rgba) = 0;
    // The file is whole after this, and only then.
    virtual bool close() = 0;

  protected:
    // Bits a second for a picture that is nearly without loss.
    static uint32_t rate(uint32_t width, uint32_t height, uint32_t fps) {
        return static_cast<uint32_t>(uint64_t(width) * height * fps / 4);
    }
};

} // namespace sexcrandr::wgpu_app
