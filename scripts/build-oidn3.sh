#!/bin/sh
# scripts/build-oidn3.sh OUT: Intel Open Image Denoise 3 (alpha) by way of Vulkan, whose temporal filter goes on from one picture of a film to the next
# (native/sexcrandr_wgpu/src/Steady.h). Intel's own alpha runs on Intel's cards alone; this is ZDisket's port of it, Apache 2.0 as the original and its
# weights are. OUT gets lib/ and the licences; give it to scripts/build-sexcrandr.sh as OIDN3_ROOT. Needs cmake, ninja and a C++17 compiler.
set -eu
OUT=${1:?where to}
COMMIT=3b14ebc78fcdcc1868d96edeb2a87dd73e4e045a
SHA=${OIDN3_SRC_SHA:-2f64720e5e4493c5d492b6cc9051bb64f15daa16991889da21667d04c334171d}
WORK=$(mktemp -d); trap 'rm -rf "$WORK"' EXIT
# On Windows the folder by its whole name: CMake, given `RUNNER~1`, writes the weights' headers where nothing looks for them.
! command -v cygpath > /dev/null || WORK=$(cygpath -m -l "$WORK")
curl -fsSL --retry 3 -o "$WORK/src.tgz" "https://codeload.github.com/ZDisket/oidn3-vulkan/tar.gz/$COMMIT"
got=$( (sha256sum "$WORK/src.tgz" 2>/dev/null || shasum -a 256 "$WORK/src.tgz") | cut -d' ' -f1)
[ "$got" = "$SHA" ] || { echo "build-oidn3: the source is not the one expected ($got)" >&2; exit 1; }
(cd "$WORK" && tar xzf src.tgz)
SRC="$WORK/oidn3-vulkan-$COMMIT"
# Its libraries find each other where they are.
echo 'set(CMAKE_INSTALL_RPATH "$ORIGIN")' >> "$SRC/cmake/oidn_package.cmake"
# A name of its own: version 2 is beside it, and in the same program.
cmake -S "$SRC" -B "$WORK/build" -G Ninja -DCMAKE_BUILD_TYPE=Release -DOIDN_DEVICE_CPU=OFF -DOIDN_LIBRARY_NAME=OpenImageDenoise3 \
  -DOIDN_LIBRARY_VERSIONED=OFF -DOIDN_APPS=OFF -DCMAKE_BUILD_WITH_INSTALL_RPATH=ON >&2
cmake --build "$WORK/build" --parallel ${JOBS:-} >&2
mkdir -p "$OUT/lib"
found=0
for f in "$WORK/build"/libOpenImageDenoise3*.so "$WORK/build"/OpenImageDenoise3*.dll; do
  if [ -f "$f" ]; then cp "$f" "$OUT/lib/"; found=$((found + 1)); fi
done
[ "$found" -eq 3 ] || { echo "build-oidn3: $found libraries of 3" >&2; exit 1; }
cp "$SRC/LICENSE.txt" "$OUT/OpenImageDenoise3-LICENSE.txt"
cp "$SRC/NOTICE.md" "$OUT/OpenImageDenoise3-NOTICE.md"
echo "$OUT"
