#include "Movie.h"

namespace sexcrandr::wgpu_app {

MovieQueue::MovieQueue(std::unique_ptr<Movie> movie, size_t bytes) : mMovie(std::move(movie)), mBytes(bytes) {
    mWriter = std::thread([this] {
        for (;;) {
            std::vector<uint8_t> next;
            {
                std::unique_lock lock(mLock);
                mTurn.wait(lock, [&] { return mEnd || !mWaiting.empty(); });
                if (mDrop || mWaiting.empty()) return;
                next = std::move(mWaiting.front());
                mWaiting.pop_front();
            }
            mTurn.notify_all();
            if (mMovie->add(next.data())) continue;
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
    if (rgba.size() != mBytes) return false; // it could not be read back
    std::unique_lock lock(mLock);
    mTurn.wait(lock, [&] { return mFailed || mWaiting.size() < 2; });
    if (mFailed) return false;
    mWaiting.push_back(std::move(rgba));
    lock.unlock();
    mTurn.notify_all();
    return true;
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
