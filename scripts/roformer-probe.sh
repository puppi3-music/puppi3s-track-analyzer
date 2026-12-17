#!/bin/sh
# One file through a separation model on one device, measured (2.1 stems, stage 2-4), to run on each machine:
#   sh scripts/roformer-probe.sh MODEL.onnx FILE [auto|cpu|coreml|webgpu] [--start S] [--seconds N] [--overlap N]
#                                [--no-cpu] [--keep DIR]
# e.g. sh scripts/roformer-probe.sh logs/stems21/onnx/scformer.onnx track.mp3 auto --start 60 --seconds 60
# MODEL.onnx needs its sidecar beside it (scformer.json; subroformer-p.json and subroformer-p.frontend.bin).
# Prints the time, peak memory, the null test with the add-up step off and on, and each stem's SDR against the same run
# on the CPU (SC-Former: 20-35 s per minute of audio on an M1 Pro; SubRoformer 4 minutes: --seconds 30, or --no-cpu).
# Saved too in logs/roformer-probe/<host>.txt, run after run: paste that back.
# The first run builds the app and the probe (scripts/app-build.sh; a few minutes). WebGPU: the plugin is
# TRACK_ANALYZER_WEBGPU_PLUGIN, else the one scripts/accel-probe.sh fetched (run that first on Linux and Windows).
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
[ $# -ge 2 ] || { sed -n '2,12s/^# \{0,1\}//p' "$0"; exit 2; }
out="$root/logs/roformer-probe"
mkdir -p "$out"
log="$out/$(hostname | cut -d. -f1).txt"
echo "building the probe (the first time a few minutes; progress in $out/build.log)"
sh "$root/scripts/app-build.sh" probe >"$out/build.log" 2>&1 || { tail -20 "$out/build.log"; echo "the build failed: $out/build.log"; exit 1; }
exe="$root/target/release/roformer-probe"
[ -f "$exe.exe" ] && exe="$exe.exe"
if [ -z "${TRACK_ANALYZER_WEBGPU_PLUGIN:-}" ]; then
    plugin=$(ls "$root"/logs/accel-probe/plugin/*onnxruntime_providers_webgpu.* 2>/dev/null | head -1)
    [ -n "$plugin" ] && export TRACK_ANALYZER_WEBGPU_PLUGIN="$plugin"
fi
{
    echo "== $(hostname | cut -d. -f1), $(date -u +%Y-%m-%dT%H:%MZ), $(uname -s -r -m)"
    rc=0
    "$exe" "$@" 2>&1 || rc=$?
    [ $rc = 0 ] || echo "failed ($rc)"
} | grep -v 'implemented in both' | tee -a "$log"
