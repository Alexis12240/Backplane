#pragma once

#include <condition_variable>
#include <deque>
#include <future>
#include <mutex>
#include <thread>
#include <vector>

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
                                       std::string& why, bool packed = false);
    // Whether pictures can come as Packed.h has them.
#ifdef __APPLE__
    static constexpr bool kPacks = false;
#else
    static constexpr bool kPacks = true;
#endif
    // The next picture: RGBA, from the top row down; or, where the film was opened as `packed`, NV12.
    virtual bool add(const uint8_t* picture) = 0;
    // The file is whole after this, and only then.
    virtual bool close() = 0;

  protected:
    // Bits a second for a picture that is nearly without loss.
    static uint32_t rate(uint32_t width, uint32_t height, uint32_t fps) {
        return static_cast<uint32_t>(uint64_t(width) * height * fps / 4);
    }
};

// Writes a film on a thread of its own, so the next picture is drawn while the last one is written. Two may wait: more would only fill the
// memory where the writer is the slower one.
class MovieQueue {
  public:
    MovieQueue(std::unique_ptr<Movie> movie, size_t bytes);
    ~MovieQueue();
    // False once a picture before could not be written.
    bool add(std::vector<uint8_t> rgba);
    bool add(std::future<std::vector<uint8_t>> rgba); // one that is still being made
    // The memory of a picture that has been written, for the next one; empty when there is none.
    std::vector<uint8_t> spent();
    // Waits for the last picture. Whether the file is whole.
    bool close();

  private:
    std::unique_ptr<Movie> mMovie;
    size_t mBytes;
    std::mutex mLock;
    std::condition_variable mTurn;
    std::deque<std::future<std::vector<uint8_t>>> mWaiting;
    std::vector<uint8_t> mSpent;
    bool mEnd = false, mFailed = false, mDrop = false;
    std::thread mWriter;
};

} // namespace sexcrandr::wgpu_app
