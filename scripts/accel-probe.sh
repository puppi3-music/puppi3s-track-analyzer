#!/bin/sh
# What the GPU layer (crates/accel) finds on this machine (2.1 stems, stage 1-4), to run once on each machine:
#   sh scripts/accel-probe.sh [MODEL.onnx …]
# Builds accel-probe, fetches Microsoft's WebGPU plugin (onnxruntime-ep-webgpu, from PyPI, sha256 pinned) for this
# OS into logs/accel-probe/plugin/ (not the data folder: the app doesn't use it from there), then runs
# `accel-probe devices` and `accel-probe check` on htdemucs.onnx (found in the data folder or target/demucs/) and on
# every MODEL given (e.g. SC-Former's export, logs/stems21/onnx/scformer.onnx). Everything printed is also saved to
# logs/accel-probe/<host>.txt: paste that back. Needs cargo, curl, and unzip or Python.
# Takes 1-3 min a model (on a Mac, CoreML's first compile of htdemucs ~40 s); nothing is written outside logs/ and
# target/, except CoreML's compile caches (~/Library/Caches).
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
ver=0.6.0
case "$(uname -s)-$(uname -m)" in
    Darwin-*) tag=macosx_14_0_universal2 sum=a4cb7f57f74dcebf6b420413dbc6c7624fa8153ff546dbff2a21109935274cc5 ;;
    Linux-x86_64) tag=manylinux_2_28_x86_64 sum=791d991f2779ae23cdd273d4689413e798080cfa4b736012ec53da8cd14a7c79 ;;
    Linux-aarch64) tag=manylinux_2_28_aarch64 sum=974d8d2cdc280bdb962ef19a306e5bd98ed17bfdfd40c8f540010fb48283740a ;;
    MINGW*-x86_64|MSYS*-x86_64|CYGWIN*-x86_64)
        tag=win_amd64 sum=00853e242f74f4b9072e1620bce9222547c2f988265eb674b5749680c8d62fb9 ;;
    *) echo "no WebGPU plugin for $(uname -s) $(uname -m)"; exit 1 ;;
esac
out=logs/accel-probe
mkdir -p "$out"
host=$(hostname | cut -d. -f1)
log="$out/$host.txt"

echo "[1/3] building accel-probe (cargo, release; first time a few minutes)"
cargo build --release -p accel --bin accel-probe 2>&1 | tail -2
exe=target/release/accel-probe
[ -f "$exe.exe" ] && exe="$exe.exe"

whl="$out/onnxruntime_ep_webgpu-$ver-py3-none-$tag.whl"
if [ ! -d "$out/plugin" ]; then
    echo "[2/3] fetching the WebGPU plugin $ver for $tag"
    url=$(curl -fsS "https://pypi.org/pypi/onnxruntime-ep-webgpu/$ver/json" | tr ',' '\n' | grep '"url"' | grep "$tag" | cut -d'"' -f4)
    curl -fL --progress-bar -o "$whl" "$url"
    got=$( (sha256sum "$whl" 2>/dev/null || shasum -a 256 "$whl") | cut -d' ' -f1)
    [ "$got" = "$sum" ] || { echo "sha256 mismatch: $got"; rm -f "$whl"; exit 1; }
    rm -rf "$out/wheel" && mkdir -p "$out/wheel"
    if command -v unzip >/dev/null; then
        unzip -q "$whl" -d "$out/wheel"
    else
        "$(command -v python3 || command -v python)" -I -m zipfile -e "$whl" "$out/wheel"
    fi
    mv "$out/wheel/onnxruntime_ep_webgpu" "$out/plugin"
    rm -rf "$out/wheel" "$whl"
else
    echo "[2/3] WebGPU plugin already in $out/plugin"
fi
# Windows: the app's download leaves out the wheel's D3D12/ (the preview Agility SDK may not be passed on), so the
# probe runs without it first, then once more with it, to see whether it changes anything
if [ -d "$out/plugin/D3D12" ]; then
    rm -rf "$out/d3d12-agility" && mv "$out/plugin/D3D12" "$out/d3d12-agility"
fi
plugin=$(ls "$out"/plugin/*onnxruntime_providers_webgpu.* | head -1)

# htdemucs: the data folder's (TRACK_ANALYZER_HOME, the checkout's data/, the per-user folder), else the export's
models=""
for f in "${TRACK_ANALYZER_HOME:-/nonexistent}/models/htdemucs.onnx" data/models/htdemucs.onnx \
    "$HOME/Library/Application Support/Puppi3's Track Analyzer/models/htdemucs.onnx" \
    "${XDG_DATA_HOME:-$HOME/.local/share}/puppi3s-track-analyzer/models/htdemucs.onnx" \
    "${LOCALAPPDATA:-/nonexistent}/Puppi3's Track Analyzer/models/htdemucs.onnx" target/demucs/htdemucs.onnx; do
    [ -f "$f" ] && { models="$f"; break; }
done
[ -n "$models" ] || echo "no htdemucs.onnx found (download it on the page's Setup tab, or pass its path)"

echo "[3/3] probing; also saved to $log"
{
    echo "== $host, $(date -u +%Y-%m-%dT%H:%MZ), $(uname -s -r -m), plugin $ver"
    "$exe" devices --plugin "$plugin" 2>&1 | grep -v 'implemented in both'
    for m in "$models" "$@"; do
        [ -n "$m" ] || continue
        id=$(basename "$m" .onnx)
        echo "-- $(date +%T) checking $id (each device: open, check against the CPU, 4 timed runs)"
        "$exe" check "$m" --id "$id" --plugin "$plugin" 2>&1 | grep -v 'implemented in both'
    done
    if [ -d "$out/d3d12-agility" ] && [ -n "$models" ]; then
        echo "-- $(date +%T) again with Microsoft's D3D12/ folder (preview Agility SDK; not in the app's download)"
        cp -R "$out/d3d12-agility" "$out/plugin/D3D12"
        "$exe" devices --plugin "$plugin" 2>&1
        "$exe" check "$models" --id htdemucs --plugin "$plugin" 2>&1
        rm -rf "$out/plugin/D3D12"
    fi
    echo "-- done $(date +%T)"
} 2>&1 | tee "$log"
