#pragma once

#include "RoomLight.h"
#include "Bvh.h"
#include "GltfLoader.h"
#include "Heat.h"
#include "Lit.h"
#include "Glare.h"
#include "Past.h"
#include "Between.h"
#include "Sieve.h"
#include "Waves.h"
#include "VecMath.h"
#include "SceneConfig.h"
#include "CpuFinish.h"
#include "CpuTrace.h"
#include "WgpuContext.h"

#include <filesystem>
#include <atomic>
#include <optional>
#include <future>
#include <map>
#include <array>
#include <memory>
#include <string>
#include <utility>
#include <vector>

namespace sexcrandr::wgpu_app {

struct CameraState {
    float rollDeg = 0;
    float yawDeg = -22.0f;
    float pitchDeg = 32.0f;
    float distanceM = 0.24f;
    Vec3 targetOffset{0.0f, 0.004f, 0.0f};
    float focalLengthMm = 85.0f;
    float fstop = 18.0f;
    bool dofEnabled = true;
    bool autoFocus = true;
    float focusDistanceM = 0.24f;
    float focusOffsetMm = 0.0f;
    // From here on in the iris closes (see lensRadius): a fixed one blurs a close view away. 0 = never.
    float lensFromM = 0.0f;
    bool onSurface = false; // the target was put on what is looked at, and the focus is on it
    bool ortho = false;

    bool operator==(const CameraState& o) const {
        return rollDeg == o.rollDeg && yawDeg == o.yawDeg && pitchDeg == o.pitchDeg && distanceM == o.distanceM &&
               targetOffset.x == o.targetOffset.x && targetOffset.y == o.targetOffset.y &&
               targetOffset.z == o.targetOffset.z && focalLengthMm == o.focalLengthMm && fstop == o.fstop &&
               dofEnabled == o.dofEnabled && autoFocus == o.autoFocus && focusDistanceM == o.focusDistanceM &&
               focusOffsetMm == o.focusOffsetMm && lensFromM == o.lensFromM &&
               onSurface == o.onSurface && ortho == o.ortho;
    }
};

// A side of a picture `larger` times as large.
inline uint32_t grown(uint32_t side, float larger) { return uint32_t(float(side) * larger + 0.5f); }

struct RenderSettings {
    int bgMode = 0;            // 0=dark studio, 1=light studio, 2=KiCad gradient, 3=transparent
    int bgColor = -1;          // 0xRRGGBB the light studio is painted in, or its own grey
    int hdriIndex = 0;         // 0=procedural studio, >0 = bundled HDRI
    int toneMode = 0;          // 0=AgX Medium High, 1=ACES, 2=Linear
    bool flipBack = false;
    bool showBoard = true;
    bool showComponents = true;
    bool showSolder = true;
    bool showMat = true;
    bool showSilkscreen = true;
    bool showCopperOnly = false;
    bool chromePreview = false;
    bool realtime = false;
    bool waits = false; // each picture is kept: what one needs is waited for, and not drawn without until it is there
    bool pathtrace = false;    // Stage 2 progressive multi-bounce path tracer
    bool rtIndirect = false;   // Stage 2 interactive RT bounce/reflections
    bool useOidn = false;      // Stage 2 OIDN final export denoise
    bool surfaces = false;     // only its surfaces are drawn: by renderBetween
    bool onward = false;       // a traced picture that goes on from the ones before it: only by renderTraced
    bool sure = false;         // a traced picture with hardly a grain: the others of a film are made of it (Between.h)
    bool film = false;         // a realtime picture that is written, not shown: the whole lens is made of it (lensBlur), and not a sketch
    float larger = 1.0f;       // and how many times wider and higher than what is traced for it, 1 to 3: for renderTraced and a realtime picture
    bool unseen = false;       // it is only for the next one to go on from: what would only be looked at may be left out
    int looks = 4;             // of such a picture: the samples of a pixel that shows a clear body, for each of the others

    float exposure = -0.35f;
    float keyIntensity = 1.0f;
    float envIntensity = 1.0f;
    float envRotationDeg = 0.0f;
    float maskOpacity = 1.0f;
    float bakedAO = 0.95f;
    float normalStrength = 1.0f;
    float clearCoatScale = 1.0f;
    float roughnessScale = 1.0f;
    float bloomAmount = 1.0f;
    float vignette = 0.075f;
    bool hasCustomTint = false;
    Vec3 maskTint{1.0f, 1.0f, 1.0f};
    Vec3 maskBare{0.55f, 0.55f, 0.55f};
    Vec3 clipMin{0.0f, 0.0f, 0.0f};
    Vec3 clipMax{0.0f, 0.0f, 0.0f};
};

// How much of the board is there, for a script that builds it (Shots.h): the share of its width each layer has come to, from the left,
// and for each part (as in partNames) how high above its place it is, in metres, and its size, 0 to 1. No parts said: all in place.
struct Building {
    float copper = 1, mask = 1, silk = 1, solder = 1;
    float placed = 1; // of all the parts: how much of the shade they cast on the board, which is baked, there is
    struct Part { float lift, size; };
    std::vector<Part> parts;
    bool whole() const { return copper >= 1 && mask >= 1 && silk >= 1 && solder >= 1 && parts.empty(); }
};

class DeferredRenderer {
  public:
    ~DeferredRenderer() { shutdown(); }

    bool init(const WgpuContext& ctx, const std::filesystem::path& assetsDir,
              const std::filesystem::path& shadersDir, WGPUTextureFormat displayFormat);
    void prefetchTrace(const WgpuContext& ctx);
    // A small made-up board with one of every kind of surface, for a picture nobody sees: graphics
    // drivers finish their shaders at the first draw, which takes seconds.
    bool loadSample(const WgpuContext& ctx, const sexcrandr::SceneManifest& manifest);
    void prefetchScene(const sexcrandr::SceneManifest& manifest);
    bool loadScene(const WgpuContext& ctx, const sexcrandr::SceneManifest& manifest,
                   const std::filesystem::path& assetsDir);
    void resize(const WgpuContext& ctx, uint32_t w, uint32_t h);
    // What a cut leaves, from the share of each axis it goes from and to (0 to 1, the scene's own axes; from >= to: that axis is whole).
    void cutTo(RenderSettings& rs, Vec3 from, Vec3 to) const;
    void resetAccumulation() { mSampleCount = 0; mDenoised = false; }
    uint32_t sampleCount() const { return mSampleCount; }
    bool isDenoised() const { return mDenoised; }

    // PCB-plane autofocus distance, before applying the manual focus offset.
    float computeAutofocusDistance(const CameraState& cam, const RenderSettings& rs, uint32_t w, uint32_t h) const;

    // Render one progressive sample (G-buffer + Shadow + Deferred Lighting + Accumulate)
    // and optionally tonemap into `targetView`.
    void renderSample(const WgpuContext& ctx, const CameraState& cam, const RenderSettings& rs,
                      WGPUTextureView targetView, bool runTonemap = true);

    // Re-tonemap the already-accumulated HDR buffer into `targetView` without tracing a new sample.
    // With `part` (left, top, width, height) it is only there, and nothing is laid over it.
    void presentAccumulated(const WgpuContext& ctx, WGPUTextureView targetView, const std::array<uint32_t, 4>* part = nullptr);

    // The same with the grain of few samples taken out on the graphics card, for the picture on the way.
    void presentSieved(const WgpuContext& ctx, WGPUTextureView targetView);

    // The last clean picture, in the display's format. It stays up while the path tracer's
    // grain settles out of sight; `showKept` lays it over `targetView`, `much` of it (0..1).
    WGPUTextureView keptView(const WgpuContext& ctx);
    void showKept(const WgpuContext& ctx, WGPUTextureView targetView, float much);

    // Run OIDN v2.5.1 in-place on the settled accumulated HDR buffer using accumulated Albedo & Normal AOVs.
    bool denoiseAccumulated(const WgpuContext& ctx, int* outElapsedMs = nullptr);
    // The same out of the way, for a view that may be moved meanwhile: begun, asked after (nothing while it works, then whether the
    // buffer holds the clean picture), and dropped when the picture it is for is no longer wanted.
    bool beginDenoise(const WgpuContext& ctx);
    std::optional<bool> denoiseDone(const WgpuContext& ctx);
    void dropDenoise() { mDenoiseStop = true; mDenoiseWanted = false; }

    // One picture of a film, traced in a few samples that are joined with those of the pictures before it, and cleaned of its grain: into the
    // offscreen target. `alone`: without the ones before.
    bool renderTraced(const WgpuContext& ctx, const CameraState& cam, RenderSettings rs, uint32_t samples, bool alone = false);

    // One finished picture of `w` x `h`, without the outline of what was picked: RGBA, from the top row down.
    bool renderStill(const WgpuContext& ctx, const CameraState& cam, const RenderSettings& rs, uint32_t w, uint32_t h,
                     int samples, std::vector<uint8_t>& rgba);
    // Headless multi-sample capture -> PNG (with optional OIDN on Stage 2 path-traced HDR).
    bool renderStillToPng(const WgpuContext& ctx, const CameraState& cam, const RenderSettings& rs,
                          uint32_t w, uint32_t h, int samples, const std::filesystem::path& outPng,
                          std::vector<uint8_t>* memory = nullptr);

    // Offscreen target for a streamed session (`--serve`), sized by resize().
    WGPUTextureView offscreenView() const { return mHeadlessOut.view; }
    std::vector<uint8_t> readOffscreen(const WgpuContext& ctx, std::vector<uint8_t> memory = {}) const {
        return ctx.readTextureRGBA8(mHeadlessOut.texture, mWidth, mHeight, std::move(memory));
    }

    void sayLimits(const WgpuContext& ctx);
    // Keeps the last picture of renderTraced, so that ones between it and the one kept before can be made.
    void keepKey(const WgpuContext& ctx);
    void forgetKeys() { mBetween.forget(); mPastShown.forget(); }
    // A picture of the same scene from between where the last two kept were seen, `along` the way from the older, 0 to 1. False: it has to be traced.
    bool renderBetween(const WgpuContext& ctx, const CameraState& cam, RenderSettings rs, float along);

    // Memory for the next such picture: taking as much anew for each costs more than filling it.
    void lend(std::vector<uint8_t> memory) { mLent = std::move(memory); }
    // The last picture of renderTraced with `larger` over 1.
    std::future<std::vector<uint8_t>> readLarger(const WgpuContext& ctx) {
        if (mByHand.valid()) return std::move(mByHand);
        std::promise<std::vector<uint8_t>> read;
        read.set_value(ctx.readTextureRGBA8(mLarger.texture, mLarger.width, mLarger.height));
        return read.get_future();
    }
    bool byHand() const { return mByHand.valid(); } // whether it is made by the processor, and is not on the card
    const GpuTexture& larger() const { return mLarger; }
    const std::filesystem::path& shaders() const { return mShaderDir; }
    WGPUTexture offscreen() const { return mHeadlessOut.texture; }

    // Build/rebuild Stage 2 BVH when board flip changes.
    bool pollBvh(const WgpuContext& ctx, bool flipBack);
    void ensureBvhForFlip(const WgpuContext& ctx, bool flipBack, bool exact = true);

    // How far along `dir` the scene is from `eye`, in lengths of `dir`; 0 where there is nothing.
    // Until the BVH is there, or with the parts hidden, the board's own plane answers.
    float depthAlong(Vec3 eye, Vec3 dir, bool flipBack, bool parts) const;

    // The reference of the part seen along `dir` from `eye`, or "": the board, or nothing there.
    std::string partAlong(const WgpuContext& ctx, Vec3 eye, Vec3 dir, bool flipBack);
    // Outlines a part, or none for "". True when the picture has changed.
    bool light(const std::string& ref) { return mLit.choose(mScene, ref); }

    // Accessors for UI / picking
    const SceneBvh& bvh() const { return mBvh; }
    HeatLayer& heat() { return mHeat; }
    // Only for the drawn picture: the path tracer has the board whole.
    void build(const WgpuContext& ctx, const Building& built);
    // What a hand moves of a part, its cap or its shaft: pressed in by so many metres, and turned by so many radians clockwise as it is looked at.
    // False: it has no such piece, or it is there already.
    bool pose(const WgpuContext& ctx, const std::string& ref, float down, float turn);
    const std::vector<std::string>& partNames() const { return mScene.parts; }
    // The box of each part, in the scene's own metres.
    std::map<std::string, std::pair<Vec3, Vec3>> partBounds() const;
    void forgetPast() { mPast.forget(); mPastTraced.forget(); mPastLarger.forget(); forgetFinish(); }
    Mat4 assemblyMatrix(bool flipBack) const;
    float topPlaneY(bool flipBack) const;
    void loadHdriIfNeeded(const WgpuContext& ctx, const std::filesystem::path& hdrPath);

    void shutdown();

  private:
    struct MaterialGpu {
        WGPUBuffer uniformBuf = nullptr;
        WGPUBindGroup bindGroup = nullptr;
        MeshRole role = MeshRole::Component;
        bool transparent = false;
        int surface = 1; // gbuffer.wgsl, SURFACE
    };

    void createPipelines(const WgpuContext& ctx, const std::filesystem::path& shadersDir,
                         WGPUTextureFormat displayFormat);
    void shadowGroups(const WgpuContext& ctx);
    void createTargets(const WgpuContext& ctx, uint32_t w, uint32_t h);
    void buildFloorShadowMap(const WgpuContext& ctx, bool flipBack);
    void rebuildLightingBindGroup(const WgpuContext& ctx);
    void rebuildAccumBindGroups(const WgpuContext& ctx);
    void rebuildPathTraceBindGroups(const WgpuContext& ctx);
    void createBvhGpuBuffers(const WgpuContext& ctx);

    sexcrandr::SceneManifest mManifest;
    struct BoardImage {
        int w = 0, h = 0;
        std::shared_ptr<unsigned char> data;
    };
    std::array<std::future<BoardImage>, 8> mImages;
    std::future<LoadedScene> mGeometry;
    LoadedScene mScene;
    SceneBvh mBvh;
    HeatLayer mHeat;
    LitPart mLit;
#ifdef SEXCRANDR_CPU_TRACE
    CpuTrace mCpuTrace;
#endif
#ifdef SEXCRANDR_CPU_FINISH
    CpuFinish mFinish;
    bool finishByHand(const WgpuContext& ctx, const GpuTexture& light, bool traced, float larger); // showLarger without a card
#endif
    std::future<std::vector<uint8_t>> mByHand; // the last picture so made, until it is read
    std::vector<uint8_t> mLent;
    std::future<void> mDeveloping; // it is developed while the next is drawn
    Sieve mSieve;
    Past mPast;            // the pictures of a moving view before this one
    Past mPastTraced;      // the same of a traced film
    Past mPastLarger;      // and of a drawn one larger than what is drawn for it
    bool mShowLarger = false;
    bool mUnseen = false;
    Past* mPastNow = &mPast; // which of the two that are drawn
    void forgetFinish() {
#ifdef SEXCRANDR_CPU_FINISH
        if (mDeveloping.valid()) mDeveloping.wait();
        mFinish.forget();
#endif
    }
    void makeClean(const WgpuContext& ctx);
    void createSurfacePipes(const WgpuContext& ctx, WGPURenderPipeline (&pipes)[4], const char* entry, size_t targetCount);
    static void timed(const WgpuContext& ctx, WGPUCommandEncoder& enc, const char* pass); // with SEXCRANDR_PROFILE: how long since the last
    void showLarger(const WgpuContext& ctx, Past& past, const GpuTexture& light, const char* way, float larger);
    GpuTexture mClean;     // its last picture, without its grain; and where one made of two is added up
    Past* mLargerShown = nullptr;
    float mShownLarger = 1.0f; // how many times larger than what is drawn mLarger is
    bool mCleanShown = false;
    Past::View mTracedView;
    Between mBetween;
    Past mPastShown;       // its pictures, joined one with the next as the traced ones are
    float mTaken[2]{}; // the sum of its samples' offsets
    uint32_t mTraced = 0;  // samples of it so far
    bool mJoined = false;  // whether the picture on show is joined with them
    uint32_t mMoving = 0;  // samples of a moving view so far: each looks a little beside the ones before
    WGPUTextureView mLightPast = nullptr; // what mLightBG was made with
    WGPUBindGroup postGroup(const WgpuContext& ctx, WGPUTextureView light, WGPUTextureView lens = nullptr) const;
    void overlays(const WgpuContext& ctx, WGPUCommandEncoder enc, WGPUTextureView target, WGPUTextureFormat format,
                  WGPUTextureView light);
    void develop(const WgpuContext& ctx, WGPUCommandEncoder enc, WGPUTextureView target, WGPUBindGroup light,
                 const std::array<uint32_t, 4>* part = nullptr);
    bool mStill = false; // a picture to keep: without the outline of what was picked
    std::future<SceneBvh> mPending;
    std::future<void> mTracing; // writes what traces and its layouts until it is joined
    int mPendingFlip = -1;
    int mBvhFlipState = -1;

    uint32_t mWidth = 0;
    uint32_t mHeight = 0;
    uint32_t mSampleCount = 0;
    int mAccumIndex = 0; // ping-pong between mAccum[0] and mAccum[1]
    bool mDenoised = false;
    std::future<std::vector<float>> mDenoise; // the clean picture, empty when there is none
    std::atomic<bool> mDenoiseStop{false};
    bool mDenoiseWanted = false;
    int mDenoiseMs = 0; // written by the work above, read once it is done
    GpuTexture mKept;
    WGPURenderPipeline mKeptPipe = nullptr;
    WGPUTextureFormat mDisplayFormat = WGPUTextureFormat_RGBA8Unorm;

    // Geometry buffers
    WGPUBuffer mVertexBuf = nullptr;
    WGPUBuffer mIndexBuf = nullptr;
    WGPUBuffer mWhoseBuf = nullptr; // for each vertex, 1 + its part, or 0
    WGPUBuffer mPartsBuf = nullptr; // for each of those: middle x, foot y, middle z, size; the way it is off its place
    std::vector<std::array<float, 8>> mPartsAt; // the parts' and then the moving pieces'
    std::vector<SceneBvh::Moved> mMoved; // of those pieces, where a hand has them
    Building mBuilt;
    void writeParts(const WgpuContext& ctx);
    uint32_t mPosed = 0, mBvhPosed = 0, mPendingPosed = 0; // how often one has moved; and had when the BVH was begun
    bool mPartsMoved = false;
    float mWipe[4] = {1e9f, 1e9f, 1e9f, 1e9f}; // Building's layers, as x in the picture; past it there is none
    WGPUBuffer mSlateVertexBuf = nullptr;
    WGPUBuffer mSlateIndexBuf = nullptr;

    // Stage 2 GPU BVH buffers (uploaded on demand per assembly orientation)
    WGPUBuffer mBvhNodeBuf = nullptr;
    WGPUBuffer mBvhTriBuf = nullptr;
    WGPUBuffer mBvhTriTail = nullptr;
    WGPUBuffer mBvhMatBuf = nullptr;

    // Samplers
    WGPUSampler mLinearSampler = nullptr;
    WGPUSampler mClampSampler = nullptr;

    // Textures
    GpuTexture mWhiteTex, mBlackTex, mFlatNormalTex;
    GpuTexture mTopBC, mTopSurf, mTopNorm, mTopLay;
    GpuTexture mBotBC, mBotSurf, mBotNorm, mBotLay;
    GpuTexture mMatLogoTex;
    GpuTexture mFloorShadowTex;
    GpuTexture mHdriTex;
    std::string mLoadedHdriPath;
    RoomLight mRoomLight{};
    WGPUBuffer mEnvTable = nullptr; // EnvTable.h; of no picture: zeros
    std::vector<GpuTexture> mEmbeddedTextures;

    // Render targets
    static constexpr uint32_t kShadowSize = 2048;
    GpuTexture mShadowDepth;
    // The assembly from straight above, as heights: what a mirrored ray runs into, also where the view does not show it.
    // It is of the scene alone, so it is drawn again only when that changes, or what of it is shown.
    static constexpr uint32_t kAboveSize = 1024;
    GpuTexture mAbove;
    WGPUBuffer mAboveUbo = nullptr;
    WGPUBindGroup mAboveBG = nullptr;
    std::array<float, 9> mAboveOf{};
    bool mAboveKnown = false;
    GpuTexture mGBufRT[5]; // RT0..RT4 (RGBA16Float)
    GpuTexture mGBufDepth; // Depth32Float
    GpuTexture mHdrCurrent;        // RGBA32Float (single sample lighting / path-trace output)
    GpuTexture mAccum[2];          // RGBA32Float (running HDR average ping-pong)
    GpuTexture mAovAlbedoCur;      // RGBA16Float (Stage 2 OIDN albedo AOV current sample)
    GpuTexture mAovNormalCur;      // RGBA16Float (Stage 2 OIDN normal AOV current sample)
    GpuTexture mAovAlbedoAccum;    // RGBA16Float (Stage 2 OIDN albedo AOV running average)
    GpuTexture mAovNormalAccum;    // RGBA16Float (Stage 2 OIDN normal AOV running average)
    GpuTexture mRtIndirect;        // RGBA16Float (placeholder)
    GpuTexture mLarger;            // the same for a traced film larger than the rest
    GpuTexture mWidest;            // and what of that is of those pixels themselves (fs_widest)
    GpuTexture mNear;              // how far what is out of focus in front reaches, one number for 16 by 16 pixels (fs_near)
    GpuTexture mLens;              // its blur (fs_lens)
    WGPURenderPipeline mLensPipe = nullptr, mNearPipe = nullptr, mWidestPipe = nullptr;
    std::vector<uint8_t> mPostLarger;
    GpuTexture mHeadlessOut;       // RGBA8Unorm (for headless PNG readback)

    // Uniform buffers
    WGPUBuffer mShadowUbo = nullptr;
    WGPUBuffer mFrameUbo = nullptr;
    WGPUBuffer mLightUbo = nullptr;
    WGPUBuffer mPtUbo = nullptr;
    WGPUBuffer mPostUbo = nullptr;
    WGPUBuffer mSlateMatUbo = nullptr;

    // Bind group layouts & bind groups
    WGPUBindGroupLayout mShadowBGL = nullptr;
    WGPUBindGroupLayout mFrameBGL = nullptr;
    WGPUBindGroupLayout mMatBGL = nullptr;
    WGPUBindGroupLayout mLightBGL = nullptr;
    WGPUBindGroupLayout mPostBGL = nullptr;
    WGPUBindGroupLayout mPtBGL0 = nullptr;
    WGPUBindGroupLayout mPtBGL1 = nullptr;

    WGPUBindGroup mShadowBG = nullptr;
    WGPUBindGroup mFrameBG = nullptr;
    WGPUBindGroup mLightBG = nullptr;
#ifdef SEXCRANDR_RAYS
    BpRays mRays = nullptr; // the triangles as the card's ray tracing cores have them
#endif
    WGPUBindGroup mPtBG0 = nullptr;
    WGPUBindGroup mPtBG1 = nullptr;
    WGPUBindGroup mAccumBG[2] = {nullptr, nullptr};
    WGPUBindGroup mGuidesBG = nullptr;
    Glare mGlare;
    float mGlareExposure = 0.0f; // of the picture last drawn
    bool mGlares = true;
    WGPUBindGroup mTonemapBG[2] = {nullptr, nullptr};
    WGPUBindGroup mSlateMatBG = nullptr;

    std::vector<MaterialGpu> mMaterialsGpu;

    // Pipelines
    WGPURenderPipeline mShadowPipe = nullptr;
    WGPURenderPipeline mGBufPipe[4]{}; // by what it draws: gbuffer.wgsl, SURFACE
    WGPURenderPipeline mColourPipe[4]{}; // the same with nothing but its colour and depth, made for the first picture between two
    WGPURenderPipeline mCutPipe = nullptr; // made for the first cut
    WGPUBindGroup mCutBG = nullptr;        // of the targets as they are now
    void drawCutDepth(const WgpuContext& ctx, WGPUCommandEncoder enc);
    // What is seen of a cut board along a ray: false when the cut leaves nothing there.
    bool withinCut(Vec3 eye, Vec3 dir, float& tMin, float& tMax) const;
    Vec3 mCutMin{}, mCutMax{}; // of the last picture
    uint32_t mHidden = 0;      // the same: a bit for each MeshRole that is not shown
    WGPURenderPipeline mLightPipe = nullptr;
    std::filesystem::path mShaderDir;
    void createTracePipeline(const WgpuContext& ctx);
    Waves mWaves;
    uint32_t mLooks = 1, mBounces = 1; // of the last traced picture
    WGPUComputePipeline mPtPipe = nullptr; // where those do not fit
    bool traces() const { return mWaves.ready() || mPtPipe; }
    WGPUComputePipeline mClearPipe = nullptr; // what is seen through clear bodies in the picture that is drawn
    bool mHasClear = false;
    WGPURenderPipeline mAccumPipe = nullptr;
    WGPURenderPipeline mGuidesPipe = nullptr;
    WGPURenderPipeline mTonemapDisplayPipe = nullptr;
    WGPURenderPipeline mTonemapRgba8Pipe = nullptr;
};

} // namespace sexcrandr::wgpu_app
