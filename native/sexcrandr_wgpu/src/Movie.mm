// Movie.h for the Mac.
#import <AVFoundation/AVFoundation.h>

#include "Movie.h"

namespace sexcrandr::wgpu_app {
namespace {

class MacMovie : public Movie {
  public:
    ~MacMovie() override {
        [mPixels release];
        [mInput release];
        [mWriter release];
    }
    bool begin(const std::filesystem::path& path, uint32_t w, uint32_t h, uint32_t fps, std::string& why) {
        @autoreleasepool {
            mWidth = w; mHeight = h; mFps = fps;
            NSError* error = nil;
            NSURL* url = [NSURL fileURLWithPath:[NSString stringWithUTF8String:path.c_str()]];
            mWriter = [[AVAssetWriter alloc] initWithURL:url fileType:AVFileTypeMPEG4 error:&error];
            if (!mWriter) {
                why = error.localizedDescription.UTF8String ?: "encoder";
                return false;
            }
            NSDictionary* how = @{
                AVVideoCodecKey: AVVideoCodecTypeH264,
                AVVideoWidthKey: @(w),
                AVVideoHeightKey: @(h),
                AVVideoCompressionPropertiesKey: @{AVVideoAverageBitRateKey: @(rate(w, h, fps))},
            };
            mInput = [[AVAssetWriterInput alloc] initWithMediaType:AVMediaTypeVideo outputSettings:how];
            mInput.expectsMediaDataInRealTime = NO;
            NSDictionary* pixels = @{
                (id)kCVPixelBufferPixelFormatTypeKey: @(kCVPixelFormatType_32BGRA),
                (id)kCVPixelBufferWidthKey: @(w),
                (id)kCVPixelBufferHeightKey: @(h),
            };
            mPixels = [[AVAssetWriterInputPixelBufferAdaptor alloc] initWithAssetWriterInput:mInput
                                                                 sourcePixelBufferAttributes:pixels];
            [mWriter addInput:mInput];
            if (![mWriter startWriting]) {
                why = mWriter.error.localizedDescription.UTF8String ?: "encoder";
                return false;
            }
            [mWriter startSessionAtSourceTime:kCMTimeZero];
            return true;
        }
    }
    bool add(const uint8_t* rgba) override {
        @autoreleasepool {
            while (!mInput.readyForMoreMediaData) {
                if (mWriter.status != AVAssetWriterStatusWriting) return false;
                [NSThread sleepForTimeInterval:0.002];
            }
            CVPixelBufferRef picture = nullptr;
            if (CVPixelBufferPoolCreatePixelBuffer(nullptr, mPixels.pixelBufferPool, &picture) != kCVReturnSuccess) return false;
            CVPixelBufferLockBaseAddress(picture, 0);
            auto* to = static_cast<uint8_t*>(CVPixelBufferGetBaseAddress(picture));
            const size_t row = CVPixelBufferGetBytesPerRow(picture);
            for (uint32_t y = 0; y < mHeight; ++y)
                for (uint32_t x = 0; x < mWidth; ++x) {
                    const uint8_t* from = rgba + (size_t(y) * mWidth + x) * 4;
                    uint8_t* px = to + y * row + x * 4;
                    px[0] = from[2]; px[1] = from[1]; px[2] = from[0]; px[3] = 255;
                }
            CVPixelBufferUnlockBaseAddress(picture, 0);
            const bool ok = [mPixels appendPixelBuffer:picture withPresentationTime:CMTimeMake(mCount++, int32_t(mFps))];
            CVPixelBufferRelease(picture);
            return ok;
        }
    }
    bool close() override {
        @autoreleasepool {
            [mInput markAsFinished];
            dispatch_semaphore_t done = dispatch_semaphore_create(0);
            [mWriter finishWritingWithCompletionHandler:^{ dispatch_semaphore_signal(done); }];
            dispatch_semaphore_wait(done, DISPATCH_TIME_FOREVER);
            dispatch_release(done);
            return mWriter.status == AVAssetWriterStatusCompleted;
        }
    }

  private:
    AVAssetWriter* mWriter = nil;
    AVAssetWriterInput* mInput = nil;
    AVAssetWriterInputPixelBufferAdaptor* mPixels = nil;
    uint32_t mWidth = 0, mHeight = 0, mFps = 30;
    int64_t mCount = 0;
};

} // namespace

std::unique_ptr<Movie> Movie::open(const std::filesystem::path& path, uint32_t width, uint32_t height, uint32_t fps,
                                   std::string& why, bool) {
    auto movie = std::make_unique<MacMovie>();
    if (!movie->begin(path, width, height, fps, why)) return nullptr;
    return movie;
}

} // namespace sexcrandr::wgpu_app
