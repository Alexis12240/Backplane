cmake_minimum_required(VERSION 3.20)
project(sexcrandr_wgpu LANGUAGES C CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)

set(SEXCRANDR_SHARED_DIR "${CMAKE_CURRENT_SOURCE_DIR}/../sexcrandr" CACHE PATH "Shared sexcrandr dir")
set(IMGUI_ROOT "${SEXCRANDR_SHARED_DIR}/third_party/imgui" CACHE PATH "Path to Dear ImGui")
set(STB_ROOT   "${SEXCRANDR_SHARED_DIR}/third_party/stb"   CACHE PATH "Path to stb headers")
set(CGLTF_ROOT "${SEXCRANDR_SHARED_DIR}/third_party/cgltf" CACHE PATH "Path to cgltf.h")

if(APPLE)
    set(WGPU_PLATFORM "macos-arm64")
    set(OIDN_PLATFORM "macos-arm64")
elseif(WIN32)
    set(WGPU_PLATFORM "windows-x86_64-msvc")
    set(OIDN_PLATFORM "windows-x86_64")
elseif(CMAKE_SYSTEM_PROCESSOR MATCHES "^(aarch64|arm64|ARM64)$")
    set(WGPU_PLATFORM "linux-aarch64")
    set(OIDN_PLATFORM "linux-aarch64")
else()
    set(WGPU_PLATFORM "linux-x86_64")
    set(OIDN_PLATFORM "linux-x86_64")
endif()

set(WGPU_ROOT "${SEXCRANDR_SHARED_DIR}/third_party/wgpu/${WGPU_PLATFORM}" CACHE PATH "Path to wgpu-native SDK")
set(OIDN_ROOT "${SEXCRANDR_SHARED_DIR}/third_party/oidn/${OIDN_PLATFORM}" CACHE PATH "Optional path to OIDN SDK")

# Locate SDL2
option(SEXCRANDR_STATIC_SDL2 "Require static SDL2::SDL2-static target" OFF)
option(SEXCRANDR_PORTABLE "Avoid baking absolute build-machine paths into release binaries" OFF)
set(SDL2_ROOT "" CACHE PATH "Optional path to SDL2 development kit")
if(SDL2_ROOT)
    list(PREPEND CMAKE_PREFIX_PATH "${SDL2_ROOT}" "${SDL2_ROOT}/cmake" "${SDL2_ROOT}/lib/cmake/SDL2")
endif()
if(APPLE AND NOT SDL2_ROOT AND EXISTS "/opt/homebrew/opt/sdl2")
    list(APPEND CMAKE_PREFIX_PATH "/opt/homebrew/opt/sdl2")
endif()

set(SDL2_LINK_TARGET "")
set(SDL2_EXTRA_INCLUDES "")
set(SDL2_EXTRA_LIBDIRS "")
find_package(SDL2 CONFIG QUIET)
if(SEXCRANDR_STATIC_SDL2)
    if(TARGET SDL2::SDL2-static)
        set(SDL2_LINK_TARGET SDL2::SDL2-static)
    else()
        message(FATAL_ERROR "SEXCRANDR_STATIC_SDL2=ON requires SDL2::SDL2-static (check SDL2_ROOT)")
    endif()
elseif(TARGET SDL2::SDL2)
    set(SDL2_LINK_TARGET SDL2::SDL2)
elseif(TARGET SDL2::SDL2-static)
    set(SDL2_LINK_TARGET SDL2::SDL2-static)
else()
    find_package(PkgConfig QUIET)
    if(PkgConfig_FOUND)
        pkg_check_modules(SDL2 REQUIRED sdl2)
        set(SDL2_EXTRA_INCLUDES ${SDL2_INCLUDE_DIRS})
        set(SDL2_EXTRA_LIBDIRS ${SDL2_LIBRARY_DIRS})
        set(SDL2_LINK_TARGET ${SDL2_LIBRARIES})
    else()
        find_package(SDL2 REQUIRED)
        set(SDL2_EXTRA_INCLUDES ${SDL2_INCLUDE_DIRS})
        set(SDL2_LINK_TARGET ${SDL2_LIBRARIES})
    endif()
endif()

find_package(nlohmann_json 3.10 QUIET)
if(NOT nlohmann_json_FOUND)
    include(FetchContent)
    FetchContent_Declare(nlohmann_json
        URL https://github.com/nlohmann/json/releases/download/v3.11.3/json.tar.xz
        URL_HASH SHA256=d6c65aca6b1ed68e7a182f4757257b107ae403032760ed6ef121c9d55e81757d)
    FetchContent_MakeAvailable(nlohmann_json)
endif()

set(ASSETS_DIR "${CMAKE_CURRENT_BINARY_DIR}/assets")
file(MAKE_DIRECTORY "${ASSETS_DIR}/fonts" "${ASSETS_DIR}/shaders" "${ASSETS_DIR}/hdris")

# Support building both inside kicad-mcp (../../src/kicad_mcp/sexcrandr) and Backplane (../sexcrandr/assets_src)
set(HDRIS_SRC_DIR "" CACHE PATH "Optional override directory containing bundled .hdr environment maps")
if(EXISTS "${CMAKE_CURRENT_SOURCE_DIR}/../../src/kicad_mcp/sexcrandr/ui_schema.json")
    set(PY_SEXCRANDR_DIR "${CMAKE_CURRENT_SOURCE_DIR}/../../src/kicad_mcp/sexcrandr")
    set(UI_SCHEMA_SRC "${PY_SEXCRANDR_DIR}/ui_schema.json")
    set(MAT_LOGO_SRC  "${PY_SEXCRANDR_DIR}/assets/mat_logo.png")
    set(FONTS_SRC_DIR "${PY_SEXCRANDR_DIR}/web_viewer/fonts")
    if(NOT HDRIS_SRC_DIR)
        set(HDRIS_SRC_DIR "${PY_SEXCRANDR_DIR}/web_viewer/hdris")
    endif()
else()
    set(ASSETS_SRC_DIR "${SEXCRANDR_SHARED_DIR}/assets_src")
    set(UI_SCHEMA_SRC "${ASSETS_SRC_DIR}/ui_schema.json")
    set(MAT_LOGO_SRC  "${ASSETS_SRC_DIR}/mat_logo.png")
    set(FONTS_SRC_DIR "${ASSETS_SRC_DIR}/fonts")
    if(NOT HDRIS_SRC_DIR)
        set(HDRIS_SRC_DIR "${ASSETS_SRC_DIR}/hdris")
    endif()
endif()

configure_file("${UI_SCHEMA_SRC}" "${ASSETS_DIR}/ui_schema.json" COPYONLY)
configure_file("${MAT_LOGO_SRC}"  "${ASSETS_DIR}/mat_logo.png"   COPYONLY)
foreach(font Roboto.ttf RobotoMono.ttf)
    configure_file("${FONTS_SRC_DIR}/${font}" "${ASSETS_DIR}/fonts/${font}" COPYONLY)
endforeach()
file(GLOB BUNDLED_HDRIS "${HDRIS_SRC_DIR}/*.hdr")
foreach(HDR_SRC ${BUNDLED_HDRIS})
    get_filename_component(HDR_FILE "${HDR_SRC}" NAME)
    configure_file("${HDR_SRC}" "${ASSETS_DIR}/hdris/${HDR_FILE}" COPYONLY)
endforeach()
file(GLOB WGSL_SHADERS "${CMAKE_CURRENT_SOURCE_DIR}/shaders/*.wgsl")
foreach(SHD ${WGSL_SHADERS})
    get_filename_component(SHD_FILE "${SHD}" NAME)
    configure_file("${SHD}" "${ASSETS_DIR}/shaders/${SHD_FILE}" COPYONLY)
    file(SHA256 "${SHD}" SHD_MARK)
    string(APPEND SHADERS_ARE "${SHD_FILE} ${SHD_MARK} ")
endforeach()
# The program says so when the shaders beside it came with another one.
string(SHA256 SHADERS_ARE "${SHADERS_ARE}")
file(WRITE "${ASSETS_DIR}/shaders/made-with" "${SHADERS_ARE}")

set(PLATFORM_SOURCES)
if(APPLE)
    enable_language(OBJCXX)
    list(APPEND PLATFORM_SOURCES
        "${SEXCRANDR_SHARED_DIR}/src/MacWindowStyle.mm"
        src/MetalSurface.mm
        src/Movie.mm
    )
else()
    list(APPEND PLATFORM_SOURCES src/Movie.cpp)
endif()

add_executable(sexcrandr_wgpu
    src/main.cpp
    src/WgpuContext.cpp
    src/GltfLoader.cpp
    src/Bvh.cpp
    src/Heat.cpp
    src/Lit.cpp
    src/Sieve.cpp
    src/Past.cpp
    src/Between.cpp
    src/Packed.cpp
    src/Limits.cpp
    src/Waves.cpp
    src/Pictures.cpp
    src/Glare.cpp
    src/Shots.cpp
    src/Live.cpp
    src/MovieQueue.cpp
    src/Renderer.cpp
    src/ImGuiWgpu.cpp
    src/NativeDialogs.cpp
    "${SEXCRANDR_SHARED_DIR}/src/Ui.cpp"
    ${PLATFORM_SOURCES}
    "${IMGUI_ROOT}/imgui.cpp"
    "${IMGUI_ROOT}/imgui_draw.cpp"
    "${IMGUI_ROOT}/imgui_tables.cpp"
    "${IMGUI_ROOT}/imgui_widgets.cpp"
    "${IMGUI_ROOT}/backends/imgui_impl_sdl2.cpp"
)

# Path tracing on the processor itself, where there is no card (cpu/translate.py). metal.h is written with vectors that only clang has.
# Visual C++'s library refuses a clang older than it knows, though what is used of it here compiles with one: the first that does is taken.
find_program(SEXCRANDR_CLANG clang++ HINTS "$ENV{ProgramFiles}/LLVM/bin")
find_program(SEXCRANDR_CLANG_VC clang++ PATHS "$ENV{VCINSTALLDIR}/Tools/Llvm/x64/bin" "$ENV{VCToolsInstallDir}/../../Llvm/x64/bin" NO_DEFAULT_PATH)
if(MSVC)
    set(CPU_TRACE_FLAGS -fms-runtime-lib=dll)
    set(CPU_TRACE_WAYS "none" "-D_ALLOW_COMPILER_AND_STL_VERSION_MISMATCH")
else()
    set(CPU_TRACE_FLAGS -fPIC)
    set(CPU_TRACE_WAYS "none")
endif()
set(CPU_TRACE_TRY "${CMAKE_CURRENT_BINARY_DIR}/clang-try.cpp")
set(CPU_TRACE_CLANG "")
set(CPU_TRACE_WHY "no clang++ here")
file(WRITE "${CPU_TRACE_TRY}" "#include <algorithm>\n#include <atomic>\n#include <chrono>\n#include <cmath>\n#include <cstring>\n#include <immintrin.h>\n#include <iostream>\n#include <map>\n#include <memory>\n#include <string>\n#include <thread>\n#include <vector>\nstd::map<std::string, std::vector<float>> all;\n")
foreach(WAY ${CPU_TRACE_WAYS})
    foreach(CLANG "${SEXCRANDR_CLANG}" "${SEXCRANDR_CLANG_VC}")
        if(CPU_TRACE_CLANG OR NOT CLANG)
            continue()
        endif()
        set(EXTRA ${CPU_TRACE_FLAGS})
        if(NOT WAY STREQUAL "none")
            list(APPEND EXTRA "${WAY}")
        endif()
        execute_process(COMMAND "${CLANG}" -std=c++17 -mavx2 -mfma -mf16c -w ${EXTRA} -c "${CPU_TRACE_TRY}" -o "${CPU_TRACE_TRY}.o"
            RESULT_VARIABLE CPU_TRACE_BAD OUTPUT_QUIET ERROR_VARIABLE CPU_TRACE_SAID)
        if(CPU_TRACE_BAD STREQUAL "0")
            set(CPU_TRACE_CLANG "${CLANG}")
            set(CPU_TRACE_FLAGS ${EXTRA})
        else()
            string(SUBSTRING "${CPU_TRACE_SAID}" 0 600 CPU_TRACE_WHY)
        endif()
    endforeach()
endforeach()
set(CPU_TRACE_MARKS "//")
foreach(SHD tree field lamps pathtrace)
    file(READ "shaders/${SHD}.wgsl" SHD_TEXT)
    string(REPLACE "\r\n" "\n" SHD_TEXT "${SHD_TEXT}")
    string(SHA256 SHD_MARK "${SHD_TEXT}")
    string(APPEND CPU_TRACE_MARKS " ${SHD_MARK}")
endforeach()
file(STRINGS cpu/pathtrace.inc CPU_TRACE_MADE LIMIT_COUNT 1)
if(APPLE OR NOT CMAKE_SYSTEM_PROCESSOR MATCHES "x86_64|AMD64" OR NOT CPU_TRACE_CLANG)
    message(STATUS "No path tracing on the processor itself: it needs clang++ and x86-64 (${CPU_TRACE_WHY})")
elseif(NOT CPU_TRACE_MADE STREQUAL CPU_TRACE_MARKS)
    message(WARNING "The shaders have changed since cpu/pathtrace.inc was made of them, so it is left out: run cpu/translate.py")
else()
    set(CPU_TRACE "${CMAKE_CURRENT_BINARY_DIR}/CpuTrace${CMAKE_CXX_OUTPUT_EXTENSION}")
    message(STATUS "Path tracing on the processor itself: ${CPU_TRACE_CLANG} ${CPU_TRACE_FLAGS}")
    add_custom_command(OUTPUT "${CPU_TRACE}"
        COMMAND "${CPU_TRACE_CLANG}" -std=c++17 -O3 -DNDEBUG -mavx2 -mfma -mf16c -mbmi -w ${CPU_TRACE_FLAGS}
                -ffp-contract=fast -fno-math-errno -freciprocal-math -fno-signed-zeros -fno-trapping-math
                -I "${WGPU_ROOT}/include" -I "${CMAKE_CURRENT_SOURCE_DIR}/cpu" -I "${SEXCRANDR_SHARED_DIR}/src"
                "-I$<JOIN:$<TARGET_PROPERTY:nlohmann_json::nlohmann_json,INTERFACE_INCLUDE_DIRECTORIES>,;-I>"
                -c "${CMAKE_CURRENT_SOURCE_DIR}/src/CpuTrace.cpp" -o "${CPU_TRACE}"
        DEPENDS src/CpuTrace.cpp src/CpuTrace.h src/Bvh.h src/WgpuContext.h cpu/metal.h cpu/wide.h cpu/pathtrace.inc
        COMMAND_EXPAND_LISTS)
    target_sources(sexcrandr_wgpu PRIVATE "${CPU_TRACE}")
    target_compile_definitions(sexcrandr_wgpu PRIVATE SEXCRANDR_CPU_TRACE=1)
endif()

# What finishes a film's picture on the processor itself. Last of the sources, so that nothing of it stands for what others share.
if(NOT APPLE AND CMAKE_SYSTEM_PROCESSOR MATCHES "x86_64|AMD64")
    target_sources(sexcrandr_wgpu PRIVATE src/CpuFinish.cpp)
    target_compile_definitions(sexcrandr_wgpu PRIVATE SEXCRANDR_CPU_FINISH=1)
    if(MSVC)
        set_source_files_properties(src/CpuFinish.cpp PROPERTIES COMPILE_OPTIONS "/arch:AVX2;/fp:fast")
    else()
        set_source_files_properties(src/CpuFinish.cpp PROPERTIES COMPILE_OPTIONS "-O3;-mavx2;-mfma;-mf16c;-ffp-contract=fast;-fno-math-errno")
    endif()
endif()

find_package(PNG 1.6 QUIET)
if(PNG_FOUND)
    target_link_libraries(sexcrandr_wgpu PRIVATE PNG::PNG)
    target_compile_definitions(sexcrandr_wgpu PRIVATE SEXCRANDR_HAS_PNG=1)
endif()

target_include_directories(sexcrandr_wgpu PRIVATE
    "${CMAKE_CURRENT_SOURCE_DIR}/src"
    "${SEXCRANDR_SHARED_DIR}/src"
    "${WGPU_ROOT}/include"
    "${IMGUI_ROOT}"
    "${IMGUI_ROOT}/backends"
    "${STB_ROOT}"
    "${CGLTF_ROOT}"
    ${SDL2_EXTRA_INCLUDES}
)

if(SEXCRANDR_PORTABLE OR SEXCRANDR_STATIC_SDL2)
    target_compile_definitions(sexcrandr_wgpu PRIVATE
        SEXCRANDR_ASSETS_DIR="sexcrandr-assets"
        SEXCRANDR_SHADERS_DIR="sexcrandr-assets/shaders"
    )
else()
    target_compile_definitions(sexcrandr_wgpu PRIVATE
        SEXCRANDR_ASSETS_DIR="${ASSETS_DIR}"
        SEXCRANDR_SHADERS_DIR="${CMAKE_CURRENT_SOURCE_DIR}/shaders"
    )
endif()
target_compile_definitions(sexcrandr_wgpu PRIVATE SEXCRANDR_SHADERS_ARE="${SHADERS_ARE}")

if(EXISTS "${OIDN_ROOT}/include/OpenImageDenoise/oidn.h")
    target_include_directories(sexcrandr_wgpu PRIVATE "${OIDN_ROOT}/include")
    target_compile_definitions(sexcrandr_wgpu PRIVATE SEXCRANDR_HAS_OIDN=1)
    if(APPLE)
        target_link_libraries(sexcrandr_wgpu PRIVATE "${OIDN_ROOT}/lib/libOpenImageDenoise.dylib")
    elseif(WIN32)
        target_link_libraries(sexcrandr_wgpu PRIVATE "${OIDN_ROOT}/lib/OpenImageDenoise.lib")
    else()
        target_link_libraries(sexcrandr_wgpu PRIVATE "${OIDN_ROOT}/lib/libOpenImageDenoise.so")
        set_target_properties(sexcrandr_wgpu PROPERTIES
            BUILD_RPATH "\$ORIGIN/sexcrandr-lib;\$ORIGIN;${WGPU_ROOT}/lib;${OIDN_ROOT}/lib"
        )
    endif()
else()
    if(NOT APPLE AND NOT WIN32)
        set_target_properties(sexcrandr_wgpu PROPERTIES
            BUILD_RPATH "\$ORIGIN/sexcrandr-lib;\$ORIGIN;${WGPU_ROOT}/lib"
        )
    endif()
endif()

if(CMAKE_SYSTEM_NAME STREQUAL "Linux")
    # OIDN loads companion libraries with no runpath of their own. Use a
    # transitive RPATH and keep build-machine SDK paths out of the bundle.
    target_link_options(sexcrandr_wgpu PRIVATE "LINKER:--disable-new-dtags")
    set_target_properties(sexcrandr_wgpu PROPERTIES INSTALL_RPATH "$ORIGIN/sexcrandr-lib")
endif()

if(TARGET nlohmann_json::nlohmann_json)
    target_link_libraries(sexcrandr_wgpu PRIVATE nlohmann_json::nlohmann_json)
endif()

if(APPLE)
    target_link_libraries(sexcrandr_wgpu PRIVATE
        "${WGPU_ROOT}/lib/libwgpu_native.dylib"
        ${SDL2_LINK_TARGET}
        "-framework Cocoa"
        "-framework Metal"
        "-framework QuartzCore"
        "-framework IOKit"
        "-framework CoreVideo"
        "-framework CoreMedia"
        "-framework AVFoundation"
        "-framework UniformTypeIdentifiers"
    )
    set_target_properties(sexcrandr_wgpu PROPERTIES
        INSTALL_RPATH "@loader_path/sexcrandr-lib"
        BUILD_RPATH "@loader_path/sexcrandr-lib;@loader_path;${WGPU_ROOT}/lib;${OIDN_ROOT}/lib"
    )
elseif(WIN32)
    target_compile_definitions(sexcrandr_wgpu PRIVATE NOMINMAX WIN32_LEAN_AND_MEAN SDL_MAIN_HANDLED)
    target_sources(sexcrandr_wgpu PRIVATE src/windows.manifest)
    target_link_libraries(sexcrandr_wgpu PRIVATE
        "${WGPU_ROOT}/lib/wgpu_native.dll.lib"
        ${SDL2_LINK_TARGET}
        user32 gdi32 comdlg32 ws2_32 bcrypt userenv ntdll mfplat mfreadwrite mfuuid ole32
    )
else()
    target_link_libraries(sexcrandr_wgpu PRIVATE
        "${WGPU_ROOT}/lib/libwgpu_native.so"
        ${SDL2_LINK_TARGET}
        X11 pthread dl m
    )
endif()
