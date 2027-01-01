// What a streamed session (`--serve`) says and shows, written by a thread of its own: while one picture goes through the pipe the next is drawn.
#pragma once

#include <algorithm>
#include <chrono>
#include <condition_variable>
#include <cstdint>
#include <cstdio>
#include <deque>
#include <functional>
#include <iostream>
#include <mutex>
#include <streambuf>
#include <string>
#include <thread>
#include <tuple>
#include <utility>
#include <vector>

namespace sexcrandr::wgpu_app {

// Takes std::cout's place for as long as it lives. A line of text, from any thread, never lands inside a picture, and both keep their order.
class Outlet : std::streambuf {
  public:
    // Makes what to write: the header line and the picture's bytes. Called on the writing thread.
    using Picture = std::function<std::pair<std::string, std::vector<uint8_t>>()>;

    Outlet() : mWriter([this] { write(); }) { mPrior = std::cout.rdbuf(this); }
    ~Outlet() override {
        std::cout.rdbuf(mPrior);
        {
            std::lock_guard lock(mMutex);
            mEnd = true;
            // nobody looks any more
            mItems.erase(std::remove_if(mItems.begin(), mItems.end(), [](const Item& i) { return bool(i.picture); }), mItems.end());
        }
        mWake.notify_all();
        mWriter.join();
    }
    Outlet(const Outlet&) = delete;
    Outlet& operator=(const Outlet&) = delete;

    // The newest picture is the one worth sending: it takes the place of one that still waits.
    void show(Picture picture) {
        {
            std::lock_guard lock(mMutex);
            if (!mItems.empty() && mItems.back().picture) mItems.back().picture = std::move(picture);
            else mItems.push_back({{}, std::move(picture)});
        }
        mWake.notify_all();
    }
    // Waits at most `most` for room: false while a picture still has to begin its way out. Another drawn now would only be older when seen.
    bool room(std::chrono::milliseconds most) {
        std::unique_lock lock(mMutex);
        return mTaken.wait_for(lock, most, [&] {
            for (const auto& i : mItems) if (i.picture) return false;
            return true;
        });
    }

    // How long a picture took to be written, on average since this was last asked, in ms: what the pipe and its reader cost.
    double sent() {
        std::lock_guard lock(mMutex);
        return std::exchange(mSpent, 0.0) / std::max(1, std::exchange(mSent, 0));
    }

    // The memory of a picture that has been sent, for the next one to use. Empty when there is none.
    std::vector<uint8_t> spare() {
        std::lock_guard lock(mMutex);
        return std::exchange(mSpare, {});
    }

  private:
    struct Item { std::string text; Picture picture; };

    std::streamsize xsputn(const char* text, std::streamsize n) override {
        std::lock_guard lock(mMutex);
        for (std::streamsize i = 0; i < n; ++i) put(text[i]);
        return n;
    }
    int_type overflow(int_type c) override {
        std::lock_guard lock(mMutex);
        if (c != traits_type::eof()) put(static_cast<char>(c));
        return traits_type::not_eof(c);
    }
    void put(char c) {
        mLine += c;
        if (c != '\n') return;
        mItems.push_back({std::exchange(mLine, {}), {}});
        mWake.notify_all();
    }
    void write() {
        std::unique_lock lock(mMutex);
        for (;;) {
            mWake.wait(lock, [&] { return mEnd || !mItems.empty(); });
            if (mItems.empty()) return;
            Item item = std::move(mItems.front());
            mItems.pop_front();
            mTaken.notify_all();
            lock.unlock();
            const auto began = std::chrono::steady_clock::now();
            std::vector<uint8_t> bytes;
            if (item.picture) std::tie(item.text, bytes) = item.picture();
            std::fwrite(item.text.data(), 1, item.text.size(), stdout);
            if (!bytes.empty()) std::fwrite(bytes.data(), 1, bytes.size(), stdout);
            std::fflush(stdout);
            lock.lock();
            if (!bytes.empty()) mSpare = std::move(bytes);
            if (item.picture) {
                mSpent += std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - began).count();
                ++mSent;
            }
        }
    }

    std::mutex mMutex;
    std::condition_variable mWake, mTaken;
    std::deque<Item> mItems;
    std::string mLine;
    std::vector<uint8_t> mSpare;
    bool mEnd = false;
    double mSpent = 0.0;
    int mSent = 0;
    std::streambuf* mPrior = nullptr;
    std::thread mWriter; // last: it uses all of the above
};

} // namespace sexcrandr::wgpu_app
