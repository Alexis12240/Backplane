#include "Movie.h"

#include <chrono>
#include <cstdlib>
#include <iostream>

namespace sexcrandr::wgpu_app {

MovieQueue::MovieQueue(std::unique_ptr<Movie> movie, size_t bytes) : mMovie(std::move(movie)), mBytes(bytes) {
    mWriter = std::thread([this] {
        for (;;) {
            std::future<std::vector<uint8_t>> coming;
            {
                std::unique_lock lock(mLock);
                mTurn.wait(lock, [&] { return mEnd || !mWaiting.empty(); });
                if (mDrop || mWaiting.empty()) return;
                coming = std::move(mWaiting.front());
                mWaiting.pop_front();
            }
            mTurn.notify_all();
            auto next = coming.get();
            const auto began = std::chrono::steady_clock::now();
            const bool written = next.size() == mBytes && mMovie->add(next.data()); // of another size it could not be read back
            static const bool timed = std::getenv("SEXCRANDR_PROFILE") != nullptr;
            if (timed) std::cout << "pass write " + std::to_string(std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - began).count()) + "\n" << std::flush;
            if (written) {
                std::lock_guard lock(mLock);
                mSpent = std::move(next);
                continue;
            }
            {
                std::lock_guard lock(mLock);
                mFailed = true;
            }
            mTurn.notify_all();
            return;
        }
    });
}

MovieQueue::~MovieQueue() {
    {
        std::lock_guard lock(mLock);
        mEnd = mDrop = true;
    }
    mTurn.notify_all();
    if (mWriter.joinable()) mWriter.join();
}

bool MovieQueue::add(std::vector<uint8_t> rgba) {
    if (rgba.size() != mBytes) return false;
    std::promise<std::vector<uint8_t>> made;
    made.set_value(std::move(rgba));
    return add(made.get_future());
}

bool MovieQueue::add(std::future<std::vector<uint8_t>> rgba) {
    std::unique_lock lock(mLock);
    mTurn.wait(lock, [&] { return mFailed || mWaiting.size() < 2; });
    if (mFailed) return false;
    mWaiting.push_back(std::move(rgba));
    lock.unlock();
    mTurn.notify_all();
    return true;
}

std::vector<uint8_t> MovieQueue::spent() {
    std::lock_guard lock(mLock);
    return std::move(mSpent);
}

bool MovieQueue::close() {
    {
        std::lock_guard lock(mLock);
        mEnd = true;
    }
    mTurn.notify_all();
    if (mWriter.joinable()) mWriter.join();
    return !mFailed && mMovie->close();
}

} // namespace sexcrandr::wgpu_app
