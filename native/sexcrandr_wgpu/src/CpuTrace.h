#pragma once
// The path tracer on the processor itself, without a graphics driver between: pathtrace.wgsl as cpu/translate made C++ of it.
#include "WgpuContext.h"
#include <memory>
#include <string>
#include <vector>

namespace sexcrandr::wgpu_app {
class CpuTrace {
public:
    struct Buffer { std::string name; const void* data; size_t bytes; };
    struct Texture { std::string name; const GpuTexture* texture; bool still; }; // still: only read again after forget()
    // Whether this processor has the instructions it is built for (AVX2, FMA, F16C). SEXCRANDR_CPU=0 leaves it out.
    static bool able();
    CpuTrace();
    ~CpuTrace();
    void release();
    // What was read of the scene's own pictures is out of date.
    void forget();
    // Reads what the surfaces pass left (`enc` has been submitted), traces, and writes `out`: light, albedo and normal.
    bool trace(const WgpuContext& ctx, const std::vector<Buffer>& buffers, const std::vector<std::pair<std::string, WGPUBuffer>>& onCard,
               const std::vector<Texture>& textures, const GpuTexture* const out[3], uint32_t width, uint32_t height);
private:
    struct Part;
    std::unique_ptr<Part> mPart;
};
}
