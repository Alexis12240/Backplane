#pragma once
// What makes a film's picture of what was drawn or traced for it, on the processor itself: past.wgsl's `larger`, and the lens and the
// tone curve of accum_tonemap.wgsl. Without a card each look into a texture costs far more than the sum it is for.
#include <cstddef>
#include <cstdint>
#include <vector>

namespace sexcrandr::wgpu_app {
class CpuFinish {
  public:
    struct Light { // of what was drawn, `width` x `height`: four numbers a point, whole or half floats, and how deep it is
        const uint8_t* light;
        size_t lightPitch;
        bool halves;
        const uint8_t* depth;
        size_t depthPitch;
        uint32_t width, height;
    };
    struct View { // past.wgsl's Uniforms
        float fromNow[16], now[16], onBoard[16];
        float samples;
        float taken[2];
        const float (*begun)[6];
        size_t displays;
        bool sure = false;
    };
    struct Way { float room, shimmer, most; }; // as fs_traced and fs_larger give them
    struct Tone { float exposure, bloom, vignette, coc[2], shift[2]; }; // shift: of the depth, in its points

    // Joins the light with the pictures before, as `width` x `height`.
    void join(const Light& in, const View& view, const Way& way, uint32_t width, uint32_t height);
    // The first level of the glow (glare.wgsl, fs_first): four half floats a point.
    void bright(float exposure, float block, uint32_t width, uint32_t height, std::vector<uint16_t>& to) const;
    // The joined light as large as what was drawn for it, for the reflections of the next picture.
    void small(std::vector<uint16_t>& to) const;
    // The picture as it is seen, four bytes a point. `glow`: four half floats a point, or null.
    void develop(const Tone& tone, const uint8_t* glow, size_t glowPitch, uint32_t glowWidth, uint32_t glowHeight, std::vector<uint8_t>& to);
    void forget() { mKnown = false; }

  private:
    uint32_t mWidth = 0, mHeight = 0, mW = 0, mH = 0; // of the picture, and of what is drawn for it
    int mAt = 0;
    bool mKnown = false;
    float mPast[16];
    std::vector<uint16_t> mLight[2], mFar[2];
    std::vector<float> mSplit, mMean, mWide, mMove, mDepth, mFocus, mSpread, mNear, mLens;
    std::vector<uint32_t> mNearest; // which of the nine round each point drawn is
};
}
