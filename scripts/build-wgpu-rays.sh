#!/bin/sh
# scripts/build-wgpu-rays.sh SDK OUT: wgpu-native v29.0.1.1 with native/sexcrandr_wgpu/rays/rays.rs in it, for the ray tracing cores of a graphics
# card. SDK is the published one, whose headers it takes; OUT gets the same, with the new lib/. Needs cargo and clang (bindgen). JOBS: compile jobs at once.
set -eu
cd "$(dirname "$0")/.."
ROOT=$PWD
SDK=${1:?the published SDK}
OUT=${2:?where to}
SHA=${WGPU_SRC_SHA:-6008651e1d10022d4ded15b69405b4ba88577be5d623938ba98ad241b2cbf818}
WORK=$(mktemp -d); trap 'rm -rf "$WORK"' EXIT
curl -fsSL --retry 3 -o "$WORK/src.tgz" https://codeload.github.com/gfx-rs/wgpu-native/tar.gz/refs/tags/v29.0.1.1
got=$( (sha256sum "$WORK/src.tgz" 2>/dev/null || shasum -a 256 "$WORK/src.tgz") | cut -d' ' -f1)
[ "$got" = "$SHA" ] || { echo "build-wgpu-rays: the source is not the one expected ($got)" >&2; exit 1; }
tar xzf "$WORK/src.tgz" -C "$WORK"
SRC="$WORK/wgpu-native-29.0.1.1"
mkdir -p "$SRC/ffi/webgpu-headers"
cp "$SDK/include/webgpu/webgpu.h" "$SRC/ffi/webgpu-headers/" # a submodule, which the archive leaves out
cp native/sexcrandr_wgpu/rays/rays.rs "$SRC/src/"
sed -i.bak 's/^pub mod conv;/pub mod conv;\nmod rays;/' "$SRC/src/lib.rs"
sed -i.bak -e 's/experimental_features: wgt::ExperimentalFeatures::disabled()/experimental_features: unsafe { wgt::ExperimentalFeatures::enabled() }/' \
  -e 's/required_limits: match unsafe { des.requiredLimits.as_ref() } {/required_limits: crate::rays::limits(map_features(make_slice(des.requiredFeatures, des.requiredFeatureCount)), match unsafe { des.requiredLimits.as_ref() } {/' \
  -e '/None => base_limits,/{n;s/},/}),/;}' "$SRC/src/conv.rs"
# for the memory it shares; wgpu-hal has this very one already, so that no version changes
printf '\n[target."cfg(any(windows, target_os = \\"linux\\"))".dependencies]\nash = { version = "0.38", default-features = false }\n' >> "$SRC/Cargo.toml"
sed -i.bak '/^name = "wgpu-native"$/,/^]$/s/^dependencies = \[$/dependencies = [\n "ash",/' "$SRC/Cargo.lock"
grep -q 'ExperimentalFeatures::enabled' "$SRC/src/conv.rs" && grep -q 'rays::limits' "$SRC/src/conv.rs" && grep -q '^mod rays' "$SRC/src/lib.rs" ||
  { echo "build-wgpu-rays: the source has changed" >&2; exit 1; }
(cd "$SRC" && CARGO_TARGET_DIR="${WGPU_RAYS_TARGET:-$WORK/target}" cargo build --release --locked ${JOBS:+-j "$JOBS"})
mkdir -p "$OUT/lib"
cp -R "$SDK/include" "$OUT/"
cp native/sexcrandr_wgpu/rays/bp_rays.h "$OUT/include/"
for f in libwgpu_native.so libwgpu_native.dylib wgpu_native.dll wgpu_native.dll.lib; do
  if [ -f "${WGPU_RAYS_TARGET:-$WORK/target}/release/$f" ]; then cp "${WGPU_RAYS_TARGET:-$WORK/target}/release/$f" "$OUT/lib/"; fi
done
