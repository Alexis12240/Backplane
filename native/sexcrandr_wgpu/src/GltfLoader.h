#pragma once

#include "VecMath.h"
#include "SceneConfig.h"

#include <cstdint>
#include <filesystem>
#include <string>
#include <vector>

namespace sexcrandr::wgpu_app {

// Interleaved vertex shared by raster G-buffer pass & BVH builder (48 bytes)
struct GpuVertex {
    float pos[3];
    float normal[3];
    float tangent[4]; // xyz + bitangent sign w
    float uv[2];
};
static_assert(sizeof(GpuVertex) == 48);

enum class MeshRole : uint32_t {
    BoardTop = 0,
    BoardBot = 1,
    BoardEdge = 2,
    Component = 3,
    Solder = 4,
    Slate = 5,
};

struct EmbeddedImage {
    int width = 0;
    int height = 0;
    bool srgb = false;
    std::vector<uint8_t> rgba; // tightly packed RGBA8
};

struct LoadedMaterial {
    std::string name;
    MeshRole role = MeshRole::Component;
    float baseColor[4] = {0.8f, 0.8f, 0.8f, 1.0f};
    float metallic = 0.0f;
    float roughness = 0.45f;
    float clearcoat = 0.0f;
    float clearcoatRoughness = 0.10f;
    float anisotropy = 0.0f;
    float anisotropyDir[2] = {1.0f, 0.0f};
    // What the light that enters the body meets, in millimetres a scatter: 0 nothing enters it, 1 + mm (under 1)
    // it comes out near by, clouded (a pale plastic, a ceramic), 2 + mm it is seen through (glass, a lamp's lens).
    float medium = 0.0f;
    float brushFilter = 0.0f; // >0 on brushed aluminum/steel lids
    float normalScale = 1.0f;
    bool doubleSided = true;
    bool transparent = false;

    int baseColorTex = -1; // index into LoadedScene::images (-1 = none)
    int mrTex = -1;        // glTF metallicRoughness (G=rough, B=metal)
    int normalTex = -1;    // tangent-space normal
};

struct LoadedSubmesh {
    std::string name;
    MeshRole role = MeshRole::Component;
    uint32_t firstVertex = 0;
    uint32_t vertexCount = 0;
    uint32_t firstIndex = 0;
    uint32_t indexCount = 0;
    int materialIndex = 0;
    Vec3 boundsMin{1e9f, 1e9f, 1e9f};
    Vec3 boundsMax{-1e9f, -1e9f, -1e9f};
};

// Triangles of one part of the board, as preparation left them in a batch.
struct PartRun {
    uint32_t part = 0; // index into LoadedScene::parts
    uint32_t firstIndex = 0;
    uint32_t indexCount = 0;
    int32_t moves = -1; // index into LoadedScene::moving, -1: it stands still
};

struct LoadedScene {
    std::vector<GpuVertex> vertices;
    std::vector<uint32_t> indices;
    std::vector<LoadedMaterial> materials;
    std::vector<LoadedSubmesh> submeshes;
    std::vector<EmbeddedImage> images;
    std::vector<std::string> parts; // their references
    std::vector<uint32_t> moving;   // what a hand moves of a part (its run is called `SW1/cap`): whose each is, in `parts`
    std::vector<PartRun> runs;      // in the order of the indices

    // The picture of what is printed on the parts, -1 for none: the first that a part's material has.
    int markings() const {
        for (const auto& m : materials)
            if (m.role == MeshRole::Component && m.baseColorTex >= 0) return m.baseColorTex;
        return -1;
    }

    // Assembly bounds in un-transformed GLB coordinates (meters)
    Vec3 assemblyMin{1e9f, 1e9f, 1e9f};
    Vec3 assemblyMax{-1e9f, -1e9f, -1e9f};
};

// Loads board.glb, components.glb, and solder.glb referenced by manifest.
LoadedScene loadSceneGeometry(const sexcrandr::SceneManifest& manifest);

} // namespace sexcrandr::wgpu_app
