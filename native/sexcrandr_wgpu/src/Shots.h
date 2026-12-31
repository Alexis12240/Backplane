#pragma once

#include "Renderer.h"

#include <string>
#include <utility>
#include <vector>

namespace sexcrandr::wgpu_app {

// A script of shots (README, "Shots"): where the camera stands at each moment, and how far the board is built. It is read once and
// asked for any moment, so the same script plays at the pace of the screen and is saved picture by picture.
class Shots {
  public:
    // Throws std::runtime_error with what is wrong, in words for whoever wrote the script.
    static Shots read(const std::string& json, const DeferredRenderer& renderer, const SceneManifest& manifest);

    float seconds() const { return mSeconds; }
    bool builds() const { return mBuilds; }
    // Where the simulation that is filmed (Live.h) stands then: it goes on from shot to shot, unless one says `live`.
    float live(float at) const;
    // The moment `at` seconds in: moves the camera (its lens stays) and says how much of the board is there. True where one shot is
    // cut to another since `before`, so nothing of the picture before is of use.
    bool moment(float at, float before, float aspect, CameraState& cam, bool& flip, Building& built) const;

  private:
    struct Pose {
        Vec3 at;           // looked at: metres, as the picture has it
        float width;       // metres across the picture there
        float yaw, pitch, roll;
    };
    enum Stage { Copper, Mask, Silk, Solder, Parts, kStages };
    struct Span { float from = -1, to = -1, seen = -1; }; // seconds; from < 0: it is there all along; seen >= 0: above the board from then on
    struct Shot {
        float from, moves, to; // seconds; it stands still after `moves`
        float live;            // seconds into the simulation as it begins
        bool even, cut, flip;
        std::vector<Pose> path;
    };
    std::vector<Shot> mShots;
    Span mStages[kStages];
    std::vector<std::pair<uint32_t, float>> mOrder; // the parts, the smallest first, and where in the row each comes (0 to 1)
    float fitted(float aspect) const; // metres across a picture that holds the board
    float mSeconds = 0, mLift = 0.03f, mAcross = 0.1f;
    bool mBuilds = false;
};

} // namespace sexcrandr::wgpu_app
