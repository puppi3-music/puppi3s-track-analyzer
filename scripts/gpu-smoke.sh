#!/bin/sh
# The GPU layer's smoke check (2.1 stems, stage 1-7; tests.yml on Linux and Windows, or by hand on any machine):
# the WebGPU plugin downloaded as the app downloads it (`install webgpu`: our release asset plugin-webgpu-1), then
# Demucs's stand-in (demucs-probe stand-in: its inputs and outputs, a few hundred bytes) opened on WebGPU by the
# stand-in build's `gpu --check` (TRACK_ANALYZER_DEMUCS_MODEL works only there), which checks it against the CPU.
# GitHub's runners have no GPU: Linux gets Mesa's software Vulkan (lavapipe, mesa-vulkan-drivers), Windows D3D12's
# software adapter (WARP).
#   sh scripts/gpu-smoke.sh     after `sh scripts/app-build.sh suite` (which leaves the stand-in build in
#                               target/<profile>/; APP_PROFILE as there, release when unset)
# Fails when the download or a command fails, or WebGPU opens and then fails (didn't open, its check under 60 dB,
# the plugin didn't load). WebGPU finding no adapter fails on Linux (the runners offer one: 1414:0006 in PR #94) and
# is a warning only on Windows (Dawn doesn't take WARP: the runners offer none, so the CPU was used, as the app does).
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
profile=${APP_PROFILE:-release}
out="$root/target/$profile"
case "$(uname -s)" in
  MINGW*|MSYS*|CYGWIN*) exe=.exe; windows=1 ;;
  Darwin) echo "macOS has no WebGPU plugin (CoreML is its GPU; cargo test checks it): nothing to do"; exit 0 ;;
  *) exe=; windows= ;;
esac
app="$out/dj-track-analyzer$exe"
[ -x "$app" ] || { echo "no $app: run sh scripts/app-build.sh suite first" >&2; exit 1; }
[ -x "$out/demucs-probe$exe" ] && [ -x "$out/accel-probe$exe" ] ||
  (cd "$root" && cargo build --profile "$profile" -p demucs -p accel --bins)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
export TRACK_ANALYZER_HOME="$tmp/data"
mkdir -p "$TRACK_ANALYZER_HOME"
for k in TRACK_ANALYZER_DEVICE TRACK_ANALYZER_DEMUCS_DEVICE TRACK_ANALYZER_WEBGPU_PLUGIN TRACK_ANALYZER_ACCEL_FAIL; do unset "$k"; done
"$out/demucs-probe$exe" stand-in "$tmp/stand-in.onnx"

echo "== install webgpu"
"$app" install webgpu
plugin=$(ls "$TRACK_ANALYZER_HOME"/plugins/webgpu-*/*onnxruntime_providers_webgpu* 2>/dev/null | head -1)
[ -n "$plugin" ] || { echo "install webgpu left no plugin in $TRACK_ANALYZER_HOME/plugins" >&2; exit 1; }
echo "== what ONNX Runtime sees"
"$out/accel-probe$exe" devices --plugin "$plugin"

echo "== gpu --check on WebGPU"
r=$(DJTA_STAND_IN="$tmp/none.json" TRACK_ANALYZER_DEMUCS_MODEL="$tmp/stand-in.onnx" TRACK_ANALYZER_DEVICE=webgpu \
    "$app" gpu --check 2>&1) || { echo "$r"; echo "gpu --check failed" >&2; exit 1; }
echo "$r"
line=$(echo "$r" | grep -E '^(✓ |✗ )?Demucs (runs|doesn.t use)' | head -1)  # the check's verdict for the model it ran (gpu.rs `report`)
case "$line" in
  "✓ Demucs runs on the GPU (WebGPU,"*) echo "WebGPU used: $line" ;;
  *"no GPU it can use"*)
    msg="WebGPU found no adapter on this machine; the CPU was used ($line)"
    [ -n "$windows" ] || { echo "$msg: on Linux that's a failure (is mesa-vulkan-drivers installed?)" >&2; exit 1; }
    if [ -n "${GITHUB_ACTIONS:-}" ]; then echo "::warning title=GPU smoke check::$msg"; else echo "warning: $msg"; fi ;;
  *) echo "WebGPU wasn't used, for a reason other than no adapter: $line" >&2; exit 1 ;;
esac
