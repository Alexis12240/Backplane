// Movie.h for Windows and for Linux. The Mac's is Movie.mm.
#include "Movie.h"

#include <cstring>

#ifdef _WIN32
#include <windows.h>
#include <mfapi.h>
#include <mfidl.h>
#include <mfreadwrite.h>
#include <mferror.h>
#include <mftransform.h>
#include <iostream>
#else
#include <cerrno>
#include <csignal>
#include <fcntl.h>
#include <spawn.h>
#include <sys/wait.h>
#include <unistd.h>
extern char** environ;
#endif

namespace sexcrandr::wgpu_app {
namespace {

#ifdef _WIN32

template <class T> struct Com { // releases what it holds
    T* p = nullptr;
    ~Com() { if (p) p->Release(); }
    T** operator&() { return &p; }
    T* operator->() const { return p; }
};

class WindowsMovie : public Movie {
  public:
    ~WindowsMovie() override {
        if (mWriter) mWriter->Release(); // a file that was not closed is of no use, and its maker removes it
        if (mStarted) MFShutdown();
        if (mCom) CoUninitialize();
    }
    HRESULT begin(const std::filesystem::path& path, uint32_t w, uint32_t h, uint32_t fps, bool packed) {
        mWidth = w; mHeight = h; mFps = fps; mPacked = packed;
        mCom = SUCCEEDED(CoInitializeEx(nullptr, COINIT_MULTITHREADED));
        HRESULT hr = MFStartup(MF_VERSION, MFSTARTUP_LITE);
        if (FAILED(hr)) return hr;
        mStarted = true;
        Com<IMFAttributes> how;
        Com<IMFMediaType> out, in;
        const auto common = [&](IMFMediaType* type, const GUID& format) {
            HRESULT r = type->SetGUID(MF_MT_MAJOR_TYPE, MFMediaType_Video);
            if (SUCCEEDED(r)) r = type->SetGUID(MF_MT_SUBTYPE, format);
            if (SUCCEEDED(r)) r = type->SetUINT32(MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive);
            if (SUCCEEDED(r)) r = MFSetAttributeSize(type, MF_MT_FRAME_SIZE, w, h);
            if (SUCCEEDED(r)) r = MFSetAttributeRatio(type, MF_MT_FRAME_RATE, fps, 1);
            if (SUCCEEDED(r)) r = MFSetAttributeRatio(type, MF_MT_PIXEL_ASPECT_RATIO, 1, 1);
            if (packed) { // what its numbers mean: BT.709, from 16 to 235
                type->SetUINT32(MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709);
                type->SetUINT32(MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709);
                type->SetUINT32(MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709);
                type->SetUINT32(MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235);
            }
            return r;
        };
        if (FAILED(hr = MFCreateAttributes(&how, 1))) return hr;
        // The graphics card's own encoder where there is one; the picture is the same either way.
        how->SetUINT32(MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, TRUE);
        if (FAILED(hr = MFCreateSinkWriterFromURL(path.c_str(), nullptr, how.p, &mWriter))) return hr;
        if (FAILED(hr = MFCreateMediaType(&out)) || FAILED(hr = common(out.p, MFVideoFormat_H264))) return hr;
        if (FAILED(hr = out->SetUINT32(MF_MT_AVG_BITRATE, rate(w, h, fps)))) return hr;
        if (FAILED(hr = mWriter->AddStream(out.p, &mStream))) return hr;
        if (FAILED(hr = MFCreateMediaType(&in)) || FAILED(hr = common(in.p, packed ? MFVideoFormat_NV12 : MFVideoFormat_RGB32))) return hr;
        // RGB runs from the bottom row up unless its rows are said to be a positive distance apart.
        if (FAILED(hr = in->SetUINT32(MF_MT_DEFAULT_STRIDE, packed ? w : w * 4))) return hr;
        if (FAILED(hr = mWriter->SetInputMediaType(mStream, in.p, nullptr))) return hr;
        if (FAILED(hr = mWriter->BeginWriting())) return hr;
        say();
        return hr;
    }
    // For the log: what makes the film, and whether that is the graphics card's.
    void say() {
        Com<IMFSinkWriterEx> parts;
        if (FAILED(mWriter->QueryInterface(IID_PPV_ARGS(&parts)))) return;
        for (DWORD i = 0;; ++i) {
            GUID kind{};
            Com<IMFTransform> part;
            if (FAILED(parts->GetTransformForStream(mStream, i, &kind, &part)) || !part.p) return;
            if (kind != MFT_CATEGORY_VIDEO_ENCODER) continue;
            Com<IMFAttributes> is;
            WCHAR name[128] = L"";
            UINT32 n = 0;
            const bool card = SUCCEEDED(part->GetAttributes(&is)) && is.p && SUCCEEDED(is->GetStringLength(MFT_ENUM_HARDWARE_URL_Attribute, &n));
            if (is.p) is->GetString(MFT_FRIENDLY_NAME_Attribute, name, 128, nullptr);
            char plain[256] = "";
            WideCharToMultiByte(CP_UTF8, 0, name, -1, plain, sizeof plain, nullptr, nullptr);
            std::cerr << "[sexcrandr_wgpu] Film written by " << (card ? "the graphics card" : "the processor") << (*plain ? ": " : "") << plain << std::endl;
            return;
        }
    }
    bool add(const uint8_t* picture) override {
        const DWORD bytes = mPacked ? mWidth * mHeight * 3 / 2 : mWidth * mHeight * 4;
        Com<IMFMediaBuffer> buffer;
        Com<IMFSample> sample;
        BYTE* to = nullptr;
        if (FAILED(MFCreateMemoryBuffer(bytes, &buffer)) || FAILED(buffer->Lock(&to, nullptr, nullptr))) return false;
        if (mPacked) std::memcpy(to, picture, bytes);
        else for (DWORD i = 0; i < bytes; i += 4) {
            to[i] = picture[i + 2];
            to[i + 1] = picture[i + 1];
            to[i + 2] = picture[i];
            to[i + 3] = 255;
        }
        buffer->Unlock();
        const LONGLONG second = 10000000, at = mCount * second / mFps, next = (mCount + 1) * second / mFps;
        ++mCount;
        return SUCCEEDED(buffer->SetCurrentLength(bytes)) && SUCCEEDED(MFCreateSample(&sample)) &&
               SUCCEEDED(sample->AddBuffer(buffer.p)) && SUCCEEDED(sample->SetSampleTime(at)) &&
               SUCCEEDED(sample->SetSampleDuration(next - at)) && SUCCEEDED(mWriter->WriteSample(mStream, sample.p));
    }
    bool close() override { return SUCCEEDED(mWriter->Finalize()); }

  private:
    IMFSinkWriter* mWriter = nullptr;
    DWORD mStream = 0;
    uint32_t mWidth = 0, mHeight = 0, mFps = 30;
    LONGLONG mCount = 0;
    bool mCom = false, mStarted = false, mPacked = false;
};

#else

class PipedMovie : public Movie {
  public:
    ~PipedMovie() override { close(); }
    bool begin(const std::filesystem::path& path, uint32_t w, uint32_t h, uint32_t fps, bool packed) {
        mBytes = packed ? size_t(w) * h * 3 / 2 : size_t(w) * h * 4;
        int ends[2];
        if (pipe2(ends, O_CLOEXEC)) return false;
        const std::string size = std::to_string(w) + "x" + std::to_string(h), pace = std::to_string(fps), file = path.string();
        const char* args[] = {"ffmpeg", "-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt", packed ? "nv12" : "rgba", "-s", size.c_str(),
                              "-r", pace.c_str(), "-i", "-", "-vf", packed ? "scale=in_color_matrix=bt709:in_range=tv:out_color_matrix=bt709:out_range=tv" : "scale=out_color_matrix=bt709:out_range=tv", "-pix_fmt", "yuv420p",
                              "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709",
                              "-preset", "superfast", "-crf", "16", "-movflags", "+faststart", file.c_str(), nullptr};
        posix_spawn_file_actions_t moves;
        posix_spawn_file_actions_init(&moves);
        posix_spawn_file_actions_adddup2(&moves, ends[0], STDIN_FILENO);
        posix_spawn_file_actions_adddup2(&moves, STDERR_FILENO, STDOUT_FILENO); // ours is read by the window
        const int failed = posix_spawnp(&mPid, "ffmpeg", &moves, nullptr, const_cast<char**>(args), environ);
        posix_spawn_file_actions_destroy(&moves);
        ::close(ends[0]);
        mTo = ends[1];
        if (failed) mPid = 0;
        std::signal(SIGPIPE, SIG_IGN); // one that ends early is seen when it is written to
        return !failed;
    }
    bool add(const uint8_t* rgba) override {
        for (size_t at = 0; at < mBytes;) {
            const ssize_t n = write(mTo, rgba + at, mBytes - at);
            if (n < 0 && errno == EINTR) continue;
            if (n <= 0) return false;
            at += size_t(n);
        }
        return true;
    }
    bool close() override {
        if (mTo >= 0) ::close(mTo);
        mTo = -1;
        int status = 1;
        if (mPid) while (waitpid(mPid, &status, 0) < 0 && errno == EINTR) {}
        mPid = 0;
        return status == 0;
    }

  private:
    size_t mBytes = 0;
    int mTo = -1;
    pid_t mPid = 0;
};

#endif

} // namespace

std::unique_ptr<Movie> Movie::open(const std::filesystem::path& path, uint32_t width, uint32_t height, uint32_t fps,
                                   std::string& why, bool packed) {
#ifdef _WIN32
    auto movie = std::make_unique<WindowsMovie>();
    if (const HRESULT hr = movie->begin(path, width, height, fps, packed); FAILED(hr)) {
        char code[32];
        snprintf(code, sizeof code, "encoder 0x%08lx", static_cast<unsigned long>(hr));
        why = code;
        return nullptr;
    }
#else
    auto movie = std::make_unique<PipedMovie>();
    if (!movie->begin(path, width, height, fps, packed)) {
        why = "ffmpeg";
        return nullptr;
    }
#endif
    return movie;
}

} // namespace sexcrandr::wgpu_app
