# Stems (2.1)

Choosing the models (Phase 0). `dsp/stems_ref.py` times and scores them in PyTorch, `dsp/stems_ab.py` makes a blind
listening test. Neither is part of the app.

## Speed on an Apple M1 Pro (2026-12-14, float32, batch 1)

| Model | Weights' licence | Parameters | Seconds per minute of audio | Raw stems' sum misses the mix by |
|---|---|---|---|---|
| htdemucs | unclear | 42 M | 4.5 | -30.9 dB |
| SC-Former Small | MIT | 20 M | 9.6 | -27.5 dB |
| BS-RoFormer SW (reference only) | none | 175 M | 88 | -36.1 dB |
| SubRoformer | MIT | 97 M | 195 | -37.5 dB |
| SubRoformer perceptual | MIT | 97 M | 197 | -23.4 dB |

One clip of 20 s (27 s for SW), PyTorch on Metal.

- SubRoformer is slow because of its windows: 2 s each with fourfold overlap, 1.5 s of work per window. fp16 autocast
  doesn't help in PyTorch.
- Its authors' CoreML version (fp16) takes 0.44 s per window on the GPU: 52 s per minute of audio, 26 at twofold
  overlap, without its signal processing around the network.
- CoreML on the Neural Engine: macOS was still compiling that model after 11 minutes (stopped). Use CPU and GPU only.

## Adding up

`stems_ref.add_up`: each STFT bin's leftover goes to the stems by their power there, then float rounding is shared out.
The sum then misses the mix by -163 dBFS RMS, for under 1.5 s per minute of audio on the CPU.

## Quality on MUSDB18-HQ (2026-12-15)

The 50 test tracks, the middle 60 s of each, after the adding-up step. SDR in dB (MSST's `sdr`, the mean over tracks);
"low" is the SDR below 150 Hz, where kick and bass meet. Bleedless and fullness are MSST's (higher is better).
Check: SC-Former on whole tracks scores 9.38, its authors' 9.3756.

| Model | Vocals | Bass | Drums | Other | Avg | Low bass / drums | Bleedless | Fullness | s/min, PyTorch on Metal |
|---|---|---|---|---|---|---|---|---|---|
| htdemucs | 8.99 | 8.46 | 10.01 | 6.15 | 8.40 | 10.3 / 13.9 | 22.2 | 17.5 | 4 |
| SC-Former | 11.13 | 8.74 | 10.75 | 7.07 | 9.42 | 10.4 / 14.3 | 27.4 | 17.7 | 8 |
| SC-Former, 4× overlap | 11.20 | 8.79 | 10.77 | 7.11 | 9.47 | 10.5 / 14.4 | 27.4 | 17.8 | 17 |
| SC-Former, TTA (3 passes) | 11.24 | 8.84 | 10.78 | 7.16 | 9.51 | 10.5 / 14.4 | 27.0 | 17.9 | 24 |
| SubRoformer | 12.98 | 8.94 | 11.78 | 8.30 | 10.50 | 10.4 / 15.2 | 36.8 | 16.8 | 182 |
| SubRoformer, 2× overlap | 12.87 | 8.72 | 11.60 | 8.17 | 10.34 | 10.2 / 14.9 | 36.5 | 16.6 | 89 |
| SubRoformer perceptual | 12.92 | 8.80 | 11.65 | 8.21 | 10.40 | 10.3 / 15.1 | 28.4 | 21.3 | 177 |
| SubRoformer perceptual, 2× | 12.79 | 8.54 | 11.45 | 8.08 | 10.22 | 10.0 / 14.8 | 27.8 | 21.1 | 88 |
| SW (no licence, reference) | 12.59 | 10.78 | 12.83 | 9.11 | 11.33 | 12.8 / 17.1 | 37.7 | 17.0 | 59 |

Combinations, from stems saved as float16 (raw rows; see the note below):

| Combination | Vocals | Bass | Drums | Other | Avg | Low bass / drums |
|---|---|---|---|---|---|---|
| SubRoformer, bass and drums averaged with SC-Former | 13.02 | 9.39 | 11.50 | 8.31 | 10.55 | 11.0 / 15.3 |
| SubRoformer + SC-Former, every stem averaged | 12.46 | 9.39 | 11.50 | 8.08 | 10.36 | 11.0 / 15.3 |
| SubRoformer + perceptual + SC-Former averaged | 12.82 | 9.37 | 11.60 | 8.27 | 10.51 | 11.0 / 15.5 |
| SubRoformer's vocals and other, SC-Former's bass and drums | 13.02 | 8.72 | 10.65 | 8.31 | 10.18 | 10.4 / 14.3 |

- **Bass is where every licensed model falls short:** 8.5-9.0 dB against SW's 10.8. SubRoformer's bass is no better than
  SC-Former's. Averaging the two models' bass gains 0.45 dB (0.6 below 150 Hz), the only combination that clearly helps.
- **Overlap:** halving SubRoformer's overlap halves its time and costs 0.16 dB. SC-Former's 4× overlap and TTA gain
  0.05-0.09 dB for 2-3× the time: not worth it.
- **Perceptual SubRoformer** trades bleed for fullness: fullness 21.3 against 16.8, bleedless 28.4 against 36.8.
- **Adding up:** by power (`sum`) or by magnitude (`sum1`) score the same; all of the leftover to "other" is worse (other
  -0.4 dB, its bleedless -3 to -10). Adding up never costs SDR (+0 to +0.4 dB).
- **Resampling loses the top band:** 44.1 -> 48 -> 44.1 kHz with soxr (VHQ or HQ) leaves 20-21 kHz 16 dB down and
  21-22 kHz almost gone, so a 48 kHz model's stems lack it until the adding-up step returns it. Sharing that band by power
  needs the stems' full precision: from float16 copies the shares go wrong there and SubRoformer's `sum` scores drop
  0.1-0.2 dB. A Rust front end should resample with the stems kept in float32, or hand the band to the stems directly.

## Listening test (2026-12-15)

`stems_ab.py`, blind: 13 tracks of the test collection (kick and bass overlapping, acid, hardcore, trance, vocal), 25 s
each where the low end is loudest, every stem scored 1-5. Six versions, all added up. Mean rank of 6 (1 is best) and
the score against each item's mean, over the 55 items scored for every version:

| Version | Mean rank | Overall | Drums | Bass | No drums | Other | Vocals |
|---|---|---|---|---|---|---|---|
| SW (reference) | 2.93 | +0.39 | +0.64 | +0.56 | +0.50 | +0.02 | -0.12 |
| SubRoformer perceptual | 3.03 | +0.24 | -0.44 | +0.10 | +0.50 | +0.52 | +0.88 |
| SubRoformer, 2× overlap | 3.27 | +0.17 | +0.18 | +0.41 | -0.35 | +0.40 | +0.38 |
| SubRoformer, bass and drums averaged with SC-Former | 3.81 | -0.16 | -0.13 | -0.28 | -0.12 | -0.23 | 0 |
| SC-Former | 3.95 | -0.34 | +0.03 | -0.44 | -0.19 | -0.35 | -1.00 |
| SubRoformer | 4.01 | -0.30 | -0.28 | -0.36 | -0.35 | -0.35 | -0.12 |

- **Noise:** the averaged version's vocals and other are the same audio as SubRoformer's, yet got another score half
  the time (0.67 apart on average). SubRoformer at 2× overlap came out 0.49 above 4× (4 of 13 tracks the other way), the
  reverse of their 0.16 dB SDR gap. Gaps under about 0.5 are noise here.
- **Holds up:** perceptual SubRoformer beats plain SubRoformer (10 tracks to 2, Wilcoxon p 0.02) and SC-Former (9 to 3,
  p 0.05). The ear prefers its fullness to plain SubRoformer's lower bleed. Its weak stem is drums: synth comes through.
- **Doesn't show:** averaging the bass with SC-Former (+0.45 dB SDR) wasn't heard. Halving SubRoformer's overlap wasn't
  either. SW's lead in drums and bass matches its SDR.
- Scorer's notes: on tracks without vocals every version leaves some sound in vocals; SC-Former puts drums in other and
  vocals, and synth in vocals.

### NUO Stems against ours (Phase 5-0, 2026-12-19)

The same blind test (`stems_ab.py`; `logs/stems21/tools/ab5_prep.py` feeds it the app's own exports, so no model runs
there but Kim's): 6 tracks of the test collection (5 with vocals in the excerpt, 1 acid track without), 25 s with
vocals and low end, every stem scored 1-5. Four versions, all added up: NUO Stems' files (`mel_vocals_bs_others`,
AAC 320, lined up by `--quality traktor`), SW, SW with SubRoformer's vocals, SW with Kim's Mel-Band RoFormer vocals
(MIT, `KimberleyJSN/melbandroformer`; vocals only, the rest = mix − vocals). Mean score:

| Version | Drums | Bass | No drums | Other | Vocals | All |
|---|---|---|---|---|---|---|
| NUO Stems | 4.17 | 4.00 | 3.83 | 3.67 | 3.83 | 3.90 |
| SW | 3.83 | 4.17 | 4.17 | 3.67 | 3.40 | 3.86 |
| SW, SubRoformer's vocals | 3.17 | 3.50 | 3.67 | 3.50 | 2.50 | 3.27 |
| SW, Kim's vocals | 3.83 | 4.33 | 4.17 | 4.00 | 3.50 | 3.97 |

- **SW is as good as NUO's stems, not better:** item by item 12 better, 14 worse (sign test p 0.85); SW with Kim's
  vocals 13 to 12 (p 1.0). So replacing NUO's stems in Traktor with ours gains nothing audible.
- **Another model's vocals don't help SW.** SubRoformer's are worse (SW beats it 15 to 5, p 0.04; buzzing and synth
  in the vocals), and they pull the other stems down too: the add-up step spreads the difference between the two
  vocals over drums, bass and other. Kim's vocals are about even with SW's own (3 to 2), better on three vocal tracks
  and worst of all on the track without vocals (it leaves the synth in). Not worth a second model run per track.

**Traktor's own stems against ours** (Phase 5-0b, 2026-12-19): Traktor 4.5 made its own stems for 3 of those tracks
(2 vocal, the acid one; NUO's files moved aside meanwhile and put back byte for byte). AAC ~250 kbps, no encoder tag.
Same blind test, three versions:

| Version | Drums | Bass | No drums | Other | Vocals | All |
|---|---|---|---|---|---|---|
| Traktor's own | 2.33 | 1.33 | 2.33 | 1.33 | 2.00 | 1.87 |
| SW | 4.67 | 4.33 | 4.00 | 3.33 | 4.00 | 4.07 |
| SubRoformer | 2.33 | 2.67 | 4.33 | 4.00 | 3.33 | 3.33 |

- **Ours are clearly better than Traktor's own:** SW better on all 15 items (sign test p 0.0001), SubRoformer 13 to 2
  (p 0.01). For a Traktor 4 user without NUO Stems, our stems in Traktor's place are a real upgrade, so Phase 5 writes
  them over Traktor's own (not over NUO's unless asked). SW against SubRoformer: 8 to 4 (p 0.39), SubRoformer weaker
  on drums and bass.

## Devices (Phase 1, 2026-12-15)

ONNX Runtime 1.32 (Python), the networks only (each model's STFT stays outside), fp32, one chunk at batch 1, after the
first run, on an Apple M1 Pro. htdemucs is `dsp/demucs_export.py`'s file (7.8 s chunk); SC-Former is
`dsp/scformer_export.py`'s (8 s chunk), whose FFTs inside the network are matrix products, so CoreML takes the whole
graph (1 partition, 2418 of 2418 nodes; htdemucs: 26 partitions, 1426 of 1451). SNR is against the CPU's output.

| Model | CPU | WebGPU (Metal) | CoreML (CPU and GPU) | CoreML's first compile | SNR, WebGPU / CoreML |
|---|---|---|---|---|---|
| htdemucs | 1.27 s | 0.73 s | 0.44 s | 38 s | 73.5 / 73.3 dB |
| SC-Former | 2.19 s | 0.73 s | 0.26 s | 10 s | 78.7 / 78.6 dB |

Opening a session takes 0.35-0.46 s on every device once CoreML's cache is there; the first run after opening takes
0.4-1 s more than later ones.

A loop part separates the loop plus 4 s either side. Chunks per piece: htdemucs ceil(len / 5.85 s); SC-Former at
twofold overlap ceil((len + 8 s) / 4 s), MSST's border padding included. Network time per piece at 126 BPM:

| Loop | Piece | htdemucs CPU / WebGPU / CoreML | SC-Former CPU / WebGPU / CoreML |
|---|---|---|---|
| 8 bars | 23 s | 5.1 / 2.9 / 1.8 s | 17.5 / 5.8 / 2.1 s |
| 16 bars | 38 s | 8.9 / 5.1 / 3.1 s | 26.3 / 8.8 / 3.1 s |
| 32 bars | 69 s | 15.2 / 8.8 / 5.3 s | 43.8 / 14.6 / 5.2 s |

- On CoreML the two models take the same time; on WebGPU SC-Former takes 1.7×, on the CPU 3×, because twofold
  overlap runs every sample twice. Without overlap (ceil(len / 8 s) chunks) the CPU would take about 1.25× htdemucs.
- CoreML is faster than WebGPU on Metal for both models: 1.7× for htdemucs, 2.8× for SC-Former.
- GPU against CPU: 73-79 dB, well above the 60 dB the device check asks for.

### The GPU layer: crate `accel` (stage 1-3, 2026-12-16)

ONNX Runtime through ort 2.0.0-rc.15 (ONNX Runtime 1.31.0, pyke's static build, with CoreML on macOS) and its
`api-22` feature, for the plugin calls. Each model asks `accel::open(Model { id, bytes, check }, Device, Config)`
for a session and gets a `DeviceInfo` back.
- **Order:** Auto = CoreML (macOS), WebGPU, CPU. A device asked for by name (`TRACK_ANALYZER_DEVICE`, or 2.0's
  `TRACK_ANALYZER_DEMUCS_DEVICE`) goes first, then the same order. A device that fails to open or fails the check
  is passed over with its reason in `DeviceInfo::fallbacks`, so work never stops because of a GPU.
- **Check:** the first time a model meets a GPU, the model's fixed check input (Demucs: one chunk of a made-up
  kick, bass, chord and noise) runs on that GPU and on the CPU. 60 dB is needed; htdemucs gets 89.0 dB on CoreML
  and 89.1 dB on WebGPU (Metal).
- **devices.json** (data folder): per model and device, ok/reason, SNR, adapter, the model's SHA-1, a fingerprint
  (OS version, ONNX Runtime build, plugin version, GPU vendor and device ids, the driver's metadata where the OS
  gives it: none on macOS, `Description`/driver on Windows) and the app's version. When any of them changes, the
  device is checked again. Devices that aren't there (no plugin, not macOS) aren't remembered.
- **During a run:** a GPU that fails is given up for that model (`accel::failed`: remembered, and skipped in that
  process); Demucs does the chunk again on the next device.
- **WebGPU plugin:** `TRACK_ANALYZER_WEBGPU_PLUGIN` (the file), else `<data>/plugins/webgpu-0.6.0/` (downloaded
  there on first GPU use: "Packaging the WebGPU plugin" below). It's registered once per process, and only when
  WebGPU is tried, so on a Mac with CoreML working it never loads. Loaded beside CoreML it prints Objective-C "class
  implemented in both" warnings (both carry `MATStreamingSessionDelegate`); the stems were still right (89.1 dB).
- **CoreML cache:** `~/Library/Caches/track-analyzer/coreml/<model>/<SHA-1, 16 hex>` (htdemucs 635 MB).
- **CPU memory (2026-12-17):** `accel::open_cpu` turns ONNX Runtime's memory pattern planning off: on one minute it
  nearly doubled the peak (htdemucs 5.0 -> 2.9 GB, SC-Former 4.2 -> 2.3 GB) for the same time and byte-for-byte the
  same stems. The CPU arena (`use_arena`) made no difference either way. CoreML and WebGPU sessions are unchanged
  (SC-Former on CoreML: ~2.1 GB over a whole hour).
- **Faked failures (tests):** `TRACK_ANALYZER_ACCEL_FAIL=<device>:<open|check|run>[,…]`.

Checked on the M1 Pro against rc.11 (30 s of a track through `demucs-probe`; loop parts from `parts_numbers`, an
ignored test in crates/app/src/parts.rs that prints one track's numbers):

| | rc.11 | rc.15 |
|---|---|---|
| CPU: open / whole run | 0.3 / 9.1 s | 0.5 / 9.0 s |
| CPU stems against rc.11's CPU | | 122.4 dB (max 7e-6) |
| CoreML stems against rc.11's CoreML | | 112.1 dB |
| Loop-part numbers, CoreML | | all 576 the same |
| Loop-part numbers, CPU | | 575 the same, one 7.0 → 7.1 (a rounding step) |


### Probing a machine (stage 1-4, 2026-12-16)

`sh scripts/accel-probe.sh [MODEL.onnx …]` builds `accel-probe` (crates/accel/src/bin), fetches the WebGPU plugin
for the OS from PyPI (sha256 pinned) into logs/accel-probe/plugin/, and saves to logs/accel-probe/<host>.txt:
- `accel-probe devices`: the OS, ONNX Runtime's build, the plugin (loaded or why not), every device ONNX Runtime
  sees (`accel::machine_report`), and each GPU's adapter and devices.json fingerprint.
- `accel-probe check MODEL`: each device as the app opens it (`accel::open`, nothing remembered), the first run and
  the median of 3 more. Input: fixed seeded noise (0.1 RMS) in each input's shape, so any model works; the SNR is
  on that noise, not on music (Demucs' own check gets 89 dB, noise 75).

M1 Pro (macOS 27.2.1, ONNX Runtime 1.31.0, plugin 0.6.0): ONNX Runtime lists CPU, CoreML twice (GPU and NPU) and,
with the plugin, WebGPU (Apple 106b, no driver metadata). Warm run per chunk:

| Model | CoreML | WebGPU | CPU | SNR vs CPU, CoreML / WebGPU |
|---|---|---|---|---|
| htdemucs | 0.46 s | 0.73 s | 1.31 s | 75.2 / 75.4 dB |
| SC-Former | 0.26 s | 0.73 s | 2.19 s | 74.9 / 74.9 dB |

Found while probing:
- ONNX Runtime reads a relative plugin path from the binary's folder, not the working one: `plugin_path` now makes
  it absolute.
- macOS keeps a second CoreML compile per program, in `~/Library/Caches/<program name>/com.apple.e5rt.e5bundlecache`
  (the app's: 798 MB; ours beside it: htdemucs 635 MB, SC-Former 218 MB). A program it hasn't seen compiles again
  (htdemucs: 34 s open with our cache there, 3.4 s after). Disk cost to show or clean in 1-6/1-7.

### Packaging the WebGPU plugin (stage 1-5, 2026-12-16)

Decided: no plugin on the Mac (CoreML is faster for both models; a developer can still set
`TRACK_ANALYZER_WEBGPU_PLUGIN`). Linux and Windows download it **the first time a stems model opens with a device
order that tries WebGPU before the CPU** (Auto or WebGPU; a forced CPU never fetches it), at the moment Demucs
itself is fetched: `crates/app/src/gpu.rs` (`config`, `fetch_plugin`), through `tflib::install` (curl, SHA-256,
unpacked into `<folder>.part/` and renamed when whole). A failed download is the reason WebGPU is passed over
(`accel::Config::plugin_missing`), the CPU is used, and the next open tries again. `setup` doesn't fetch it; 1-6
adds its state and a button to the Setup tab. Other versions' `plugins/webgpu-*` folders are removed after an
install.

Release `plugin-webgpu-1` (pre-release, like `models-demucs-1`), one zip per system, made the same bytes every run by
`python3 -I scripts/webgpu_plugin_zips.py` (wheels and DXC's licence SHA-256 pinned in it; the zips' in
`library::model_files::WEBGPU_*`):

| Zip | Download | Files |
|---|---|---|
| `webgpu-plugin-0.6.0-linux-x86_64.zip` | 7.2 MB | `libonnxruntime_providers_webgpu.so` 17.4 MB, LICENSE, ThirdPartyNotices.txt, README.txt |
| `webgpu-plugin-0.6.0-windows-x86_64.zip` | 13.8 MB | `onnxruntime_providers_webgpu.dll` 14.0 MB, `dxcompiler.dll` 18.0 MB (DXC 1.8.2502), LICENSE, ThirdPartyNotices.txt, LICENSE-DXC.txt, README.txt |

- **Left out on Windows: the wheel's `D3D12/`.** `D3D12Core.dll` is the DirectX 12 Agility SDK 1.721.3-preview,
  under Microsoft's pre-release DirectX licence: 4e forbids sharing, publishing or distributing it or offering it
  stand-alone, and the licence ends 30 days after the final release. (The wheel's MIT LICENSE and
  ThirdPartyNotices cover neither it nor DXC.) Its README also says the preview only switches on in Windows
  Developer Mode, so most users would be on Windows' own D3D12 anyway. `d3d12SDKLayers.dll` (debug layer) is out
  too. `scripts/accel-probe.sh` on Windows probes without the folder, then again with it, to see whether it matters.
- **Linux** needs the system's Vulkan loader (`libvulkan.so.1`, dlopened by the plugin) and a Vulkan driver; without
  them the plugin loads and finds no GPU, and the CPU is used.
- **Docker:** compose.yaml's dev service has the GPU pass-through (`/dev/dri` + render group, or NVIDIA's
  `graphics` capability) and the Dockerfile's base stage `libvulkan1 mesa-vulkan-drivers`, all commented out.
- Tests: `gpu::tests` (when it's fetched; each zip holds the file accel loads), and the ignored
  `gpu::tests::release_zips_install`, which installs both real zips through curl (`file://`) as a download does;
  with `WEBGPU_ZIPS=github` it downloads the release assets themselves (passed 2026-12-16, after the upload).
- **Released** 2026-12-16 as the pre-release `plugin-webgpu-1` (on `main`, like `models-demucs-1`); GitHub's
  digests match the pinned SHA-256s.

### On the page and the command line (stage 1-6, 2026-12-16)

- **The choice:** settings.json `"device"`: `cpu` or `gpu` (Auto removes the key); `gpu` = CoreML on macOS, WebGPU
  elsewhere (`Device::gpu`). `TRACK_ANALYZER_DEVICE` (or 2.0's `_DEMUCS_DEVICE`) wins; the page then greys the picker
  and names the variable (`gpu::device` gives the device and where it came from). Loop parts reopen Demucs when the
  choice changes (parts.rs keeps one separator per device), so the page needn't restart.
- **The device line** (`gpu::line`) is read from devices.json (`accel::remembered`), never by opening a model: down
  the device order, the first GPU remembered working, else the CPU with each GPU's reason; a GPU not checked yet (or
  checked by another app version) stops the guess: "Not used yet: …" / "Checked again after the update: …". The
  fingerprint isn't compared there (working it out loads the plugin).
- **Plain reasons:** a failed check says "its stems didn't match the CPU's (x dB, 60 needed), so they'd come out
  wrong"; WebGPU with no GPU names what Linux (a Vulkan driver) or Windows (DirectX 12, a current driver) needs; on
  macOS WebGPU says it has no plugin there. A missing curl for the plugin: `no_curl("Stems on the GPU", "Download
  plugin on the Setup tab")` (`tflib::install` takes the words).
- **Setup tab:** step 12 "Stems on the GPU" in Extra tools: the line, Auto / CPU only / GPU (POST /api/gpu/device),
  the plugin's state and **Download plugin** (`install webgpu`, Linux and Windows), **Check now** (`gpu --check`),
  and on macOS the compiled models' size with **Clear compiled models…** (`gpu --clear-cache`).
- **Check now checks again** (2026-12-20, the user's choice): `gpu --check` opens with `accel::Config::recheck`, so each
  GPU is compared with the CPU again whatever devices.json remembers, and the new outcome is remembered. Until then a
  remembered outcome stood until the driver or the app's version changed: a GPU that failed once (even a single failure
  during a run) stayed on the CPU with no way to try it again, and a remembered pass skipped the comparison Check now
  says it makes. Opens for stems, loop parts and exports still go by devices.json; a device that failed during a run in
  the same process is still passed over (a reopen after it mustn't take it again). Test: app tests/standin/gpu.rs.
  Check SW… (`--check-own`) checks again too (the user's pick, same day); its dialog always asks first (about 30 s and
  up to 8 GB for the comparison, the compile's 4 minutes the first time), unless the CPU is chosen (nothing to compare).
- **What a check says** (`gpu.rs` `checking`, `report`; 2026-12-18, after the user asked whether Check now gave the
  feedback it should): first what a check does ("This check makes sure stems come out right on the GPU: …"); per
  model "Checking X on Auto…" (". First, macOS compiles it for this Mac's GPU (about 35-50 s / 4 minutes, up to 11 GB
  of memory, once)" when `accel::coreml_seen` finds no `e5rt-<program>.txt` record for it: our folder alone misled, SW
  had been compiled by a test build, so the app's first open compiled for 3:38 unannounced; the record is now written
  on a program's first open even without macOS's bundles), accel's step lines ("Comparing its stems on the GPU with
  the CPU's…" when not remembered, "Compiled for this Mac's GPU in m:ss" after 10 s or more), "Timing it on 20 s of
  test sound…", a clock on the terminal (`with_clock`; the page has its own), then a verdict in words: "✓ X runs on the GPU (CoreML, Apple M1 Pro):
  its stems match the CPU's", "X runs on the CPU only, as chosen", or "✗ X doesn't use the GPU (CoreML): <the first
  device's reason>. It runs on the CPU, which is slower"; the speed ("about 10 s per minute of audio (a 6-minute track:
  about a minute)"; Demucs isn't timed); "Details:" with the dB and the open time; and "Not checked here:" for models
  not downloaded and SW (with the page's buttons in a job, the commands on the command line). A job's stdout is read
  for a JSON result only, so in a job `print_status` is skipped and a GPU passed over is printed as `{"warning": …}`:
  the Setup tab's panel shows it in a warning box and the toast says it instead of "✓ finished". The device line
  (`line`) is worded the same way ("on the GPU (…): its stems match the CPU's", "on the CPU (slower): the GPU isn't
  used"), the dB moved to `db` (the page's tooltip); /api/setup's models and own carry `speed` (`stemcache::measured`
  on the device that model's line names), shown next to each model. Check SW… times SW too. Each button of the step
  says what it does on hover or tap (`jb`'s `tip`, a data-tip), and Check SW…'s dialog says what the check is for.
- **macOS's CoreML copy** (e5rt, `accel::e5rt_caches`: `~/Library/Caches/<program>/…`, and the bundle id's folder when
  run from an .app) follows the binary, not the model: after a rebuild the first open took 35.7 s (htdemucs, our
  cache there) and macOS replaced its 833 MB copy with a new 209 MB one; the next open 0.6 s. So each app update costs
  one ~35 s compile per model on first use. Our cache dropping an old model version clears macOS's copy as well
  (`coreml_cache` says when it did). `cargo test` binaries leave copies under `dj_track_analyzer-<hash>/` (~200 MB
  each, dev machines only).

### Tests and the CI smoke check (stage 1-7, 2026-12-16)

- **Stand-in models:** `accel::onnx::Graph` writes a small ONNX model (protobuf by hand, float32, fixed shapes,
  opset 17; the graph last and its constants last in it, as own_model.rs writes SW). `demucs::stand_in_model()` (433 bytes) has htdemucs' inputs and outputs (`mix`, `spec` → `freq`,
  `time`), each stem a fixed share of the mix (`STAND_IN_SHARES`), part through the spectrogram branch and part
  through the time branch, so chunking, `spec`/`ispec` and the normalization are used and the result is known: each
  stem within 75 dB of its share through the time branch, 41-47 dB with the spectrogram's (spec drops the top bin,
  as Demucs does). On CoreML its output is the CPU's bit for bit (CoreML hands these nodes back to the CPU, its
  inputs being too long a side for it), so the summary says "the same as the CPU's output" there: the stand-in tests
  the plumbing, not CoreML's numbers.
- **crates/accel/tests/open.rs** (one test, its own process, HOME set to a temp folder for the CoreML cache): the
  CPU asked for; WebGPU without its plugin, with the app's download error, with a missing
  `TRACK_ANALYZER_WEBGPU_PLUGIN`; a missing device never remembered. macOS also: CoreML checked once then
  remembered; a remembered outcome standing until the app version changes; `coreml:check` / `coreml:open` faked
  (reason, remembered as bad, the forced device's order); a new model under the same id (own cache folder, the old
  removed, checked again); `failed` during a run.
- **crates/demucs/tests/stand_in.rs:** the Separator's stems on the stand-in (shares, the same every run, cancel);
  macOS: CoreML, then `coreml:run` faked, so the first chunk is done again on the CPU, the stems equal the CPU run's,
  and devices.json keeps the error.
- **crates/app/tests/standin/gpu.rs** (stand-in build: `TRACK_ANALYZER_DEMUCS_MODEL` names the model, no pin or download,
  only while `DJTA_STAND_IN` is set): `gpu --check` on the CPU (nothing downloaded or remembered); off macOS Auto
  with the plugin named but missing; on macOS CoreML checked then remembered, the check and the open faked to fail
  (the command's and the Setup tab's reasons, remembered), `--clear-cache`.
- **crates/separate/tests** (stage 2-7; the stand-ins in `common/mod.rs`, the mask = a share per stem, channel, re/im + a
  gain × the network's own input, so the right output is known): SC-Former at its real sizes, SubRoformer with a small bank
  of its kind (16 bands of 1500 Hz, filters made in the test: the real one's 24 MB aren't in the repository), SW with the
  shipped sw.json.
  - stand_in.rs (CPU): one chunk against the family's own STFT and the mask written out bin by bin (over 100 dB); whole
    tracks at 44.1 and 48 kHz onto disk, each stem its share (70 dB needed, 77.4 measured at worst; 33 with the ends, 39.2
    measured), the add-up step's sum within 1e-6 of the mix; the same samples in memory; a cancel after two chunks (what's on
    disk = the start of the whole run's stems); wrong sidecars, filters, models, tracks and a full disk refused with a reason.
  - gpu_fails.rs (macOS, its own process): the check passes on CoreML, the stems are the CPU's (90 dB needed), and
    `coreml:run` faked from the second chunk on does the rest on the CPU.
  - Checked by breaking the engine 12 ways (re/im or channels swapped, bin 0 kept, stems in another order, a cancel
    ignored, …): they catch 11. The 12th, the fade left on the first chunk, changes only a short track's first sample;
    demix.rs's `streamed_as_whole` catches it.
- **CI smoke check** (`scripts/gpu-smoke.sh`, tests.yml after the tests, Linux and Windows): `install webgpu` (our
  release asset, so plugin-webgpu-1 must be uploaded), `accel-probe devices`, then the stand-in build's `gpu --check`
  with `TRACK_ANALYZER_DEVICE=webgpu` on `demucs-probe stand-in`'s model. Linux installs `mesa-vulkan-drivers`
  (lavapipe); Windows has WARP. Fails on a command failing or WebGPU not used. "Found no GPU" is a failure on
  Linux (PR #94's runs found adapter 1414:0006, no name or vendor, so the app shows the ids:
  `accel::adapter_name`) and only a warning on Windows (Dawn doesn't take WARP: the runners offer no adapter).
- Not covered: loop parts reopening Demucs when the choice changes (`parts.rs` keeps one separator per device)
  needs a track with loop ideas, so it's left to a check on the page.

## The probe and loop parts (stage 2-4, 2026-12-17)

`sh scripts/roformer-probe.sh MODEL.onnx FILE [auto|cpu|coreml|webgpu] [--start S] [--seconds N] [--overlap N] [--no-cpu]
[--keep DIR]` builds `roformer-probe` (crates/app/src/bin, the `probe` feature: never in a shipped build) and runs one
audio file through crates/separate on one device. Printed, and added to logs/roformer-probe/<host>.txt: the time, the
peak memory while opening and while running (macOS: the footprint, GPU buffers and swapped-out memory included), the null
test with the add-up step off and on (both from one run), and each stem's SDR against the same run on the CPU. M1 Pro,
one track from 1:00, default overlap (2):

| | SC-Former, CoreML | SC-Former, WebGPU | SubRoformer perceptual, CoreML |
|---|---|---|---|
| Audio | 60 s | 60 s | 30 s |
| Time per minute of audio (CPU) | 6.7 s (39) | 14.6 s | 44.7 s (255) |
| Peak memory, opening / running (CPU) | 3.1 / 3.5 GB (2.4) | 4.6 / 5.3 GB | 5.7 / 3.9 GB (2.5) |
| Null test, add-up off | -37.1 dBFS RMS | -37.1 | -39.8 |
| Null test, add-up on | -162.9 dBFS RMS (peak -143.8) | -162.9 | -163.6 (peak -144.9) |
| SDR against the CPU, worst / best stem | 71 / 82 dB | not run | 113 / 128 dB |

SubRoformer's 5.7 GB and 105 s to open are CoreML's first compile for a program it hasn't seen.

**Overlap 1:** MSST's window is 0 on a chunk's first and last sample, so without overlap both samples at every seam came
out 0 / 0 → 0, a click. `demix::Plan` has no fades then; nothing else changes (the window divides out elsewhere).

**Loop parts, SC-Former without overlap against Demucs** (13 tracks of the test collection, their 78 loop ideas, all of 4
bars: pieces of 14-16 s with the 4 s either side):

| Piece | CPU: Demucs / SC-Former | CoreML |
|---|---|---|
| a 4-bar loop (median) | 4.1 / 4.6 s (1.07-1.21×) | 1.7 / 0.7 s |
| 23 s (8 bars) | 5.7 / 7.3 s (1.28×) | |
| 38 s (16 bars) | 9.7 / 12.1 s (1.25×) | |
| 69 s (32 bars) | 16.8 / 21.7 s (1.30×) | |

The add-up step adds 0.3 s a piece and changes 2 of 78 labels.

- **Speed is no obstacle** (the limits were 1.5× and +10 s).
- **No overlap is enough:** against twofold overlap 5 of 78 labels change, no kick answer, and 0.2-0.3% of beats move by
  over 3 dB in drums and bass (synth 10%, vocals 6%).
- **The labels, judged by SubRoformer's on all 78:** Demucs' whole label is the same on 51, SC-Former's on 43. SC-Former has the
  vocals right more often (72 against 67), the synth less (52 against 63; bass 70 and 71): other sounds leak into its synth, as the
  listening test said (mean error on the 32 ideas where the two models differ, per beat, floored at -40 dB: synth 13.0 against
  6.9 dB, vocals 2.7 against 5.2).
- **One level of its own:** "background synth" counts from -24 dB for SC-Former, not -33: 47 of 78, also when each track is
  left out of the choice. Tuning four levels together didn't hold up (42 with each track left out); moving any other one didn't help.
- **The kick rule misses long kicks, whatever the model:** a beat counts as a kick when the drum stem's first 60 ms
  (30-150 Hz) are louder than its 30-75% (`kick_pulse` > 0). Hard techno and acid kicks ring longer than that: with
  Demucs 27 of 78 loops say "No kick: pads / melody" while their kick band is within 5 dB of the whole loop, and the
  mix itself pulses on every beat. The 6 loops really without a steady kick sit at -26 dB or lower, so the level alone
  (cached as `kick_db`) tells them apart. SubRoformer fails the rule as Demucs does; SC-Former passes it on 21 of the 27,
  often by 0.2-0.5 dB.

**Decided 2026-12-17: loop parts use SC-Former** (one model for Fast and loop parts, MIT weights) once it's downloaded
(stage 2-5, below); until then Demucs, when 2.0 downloaded it (`parts::loop_model`). No overlap, no add-up
step. Each model's numbers are cached apart (`cues::PartLevels`: parts-3 Demucs, parts-4 SC-Former), so a track's ideas are separated
again once, when it's opened. `--standalone-separate` stays on Demucs: not measured with SC-Former.
To compare models again: the ignored test `parts_compare` in crates/app/src/parts.rs.

## Model files (stage 2-5, 2026-12-17)

Release assets, one zip per model, made by `python3 -I scripts/stem_model_zips.py` from the exports in
logs/stems21/onnx (each export's SHA-256 pinned in the script: a new export needs a new tag) and each author's MIT licence
(downloaded at a fixed commit, pinned). Pinned in `library::model_files::StemModel` (`SCFORMER`, `SUBROFORMER_P`): the zip's
SHA-256 and every model file's once unpacked. `parts::stem_model_ok` reads every byte once per process for each set of sizes and
times, and once for good when they pass: `.checked` in the model's folder (name, pin, size, modified time in ns per file) skips the
hash while the files are unchanged (2026-12-20: the first /api/setup of each server run took 2.4 s, 1.5 s of it hashing; now 0.27 s).

| Tag / zip | Holds | Download | Unpacked | CoreML's copy (M1 Pro) |
|---|---|---|---|---|
| `models-scformer-1` / `scformer-1.zip` | scformer.onnx, .json, LICENSE, README.txt | 49.4 MB | 86.4 MB | 0.23 GB |
| `models-subroformer-p-1` / `subroformer-p-1.zip` | subroformer-p.onnx, .json, .frontend.bin, LICENSE, README.txt | 233.5 MB | 416.4 MB | 1.57 GB |

- **Why zips halve them, losslessly:** both checkpoints are float16; every weight in the float32 exports is a float16 value,
  so its low 13 bits are zero and deflate takes them. zstd -19 would give 40.6 / 195.9 MB: not worth a new crate.
- **Licences, re-checked 2026-12-17 on the authors' pages:** SC-Former = Music-Source-Separation-Training's release v1.0.24,
  "Licence: MIT" (our checkpoint is that release's asset, SHA-256 34e1d657…). SubRoformer = MIT on
  github.com/ArchiMickey/SubRoformer and huggingface.co/archimickey/SubRoformer, whose card says it covers format conversion and
  redistribution; our checkpoint is MSST v1.0.23's `sub_roformer_base_4stem_silu.ckpt` (6c3964e5…). Both cards note that
  MUSDB18-HQ (and MoisesDB) have non-commercial dataset terms: the page says so beside the licence.
- **Downloaded only on request:** the Setup tab's **Download SC-Former** (job `gpu_download`, `gpu --download scformer`), after
  its download size, CoreML's copy (macOS) and licence. `gpu::download` = `tflib::install` (curl, the zip's SHA-256, unpacked
  into `models/scformer-1.part/`, renamed when whole, zip deleted), then every file against its pin (a mismatch deletes the
  folder), then other versions' folders (`scformer-<n>`) removed. `parts::stem_model_ok` hashes the files once per process
  for each set of sizes and times.
- **Before it's there:** loop parts use Demucs when 2.0 downloaded it, else don't run; the track panel links to
  `#setup/stems`. Check now / `gpu --check` open only the models already there (downloaded ones; Demucs only while loop
  parts use it, i.e. SC-Former isn't there) and download none: with none, the button is disabled ("Download SC-Former
  first") and the command says so. The device line follows the
  model loop parts use (SC-Former's devices.json entry when none is there).
- **SubRoformer** has its pins and `gpu --download subroformer`, but no page row until the Best stems use it.
- **Demucs** stays for `--standalone-separate` (unmeasured with SC-Former) and for 2.0's users until they download.
- Tests: `model_files` `stem_models_are_pinned`, `stem_model_ok_reads_every_pinned_file`; `page_setup::stems_device` (the
  page's list, the command's lines, Check with no model); ignored `gpu::tests::stem_model_zips_install` installs the zips
  through curl (`STEM_ZIPS=<folder>`, default logs/stem-models; `STEM_ZIPS=github` once uploaded).

## The user's own file: BS-RoFormer SW (stage 2-6, 2026-12-17)

SW has no licence: the app never hosts or ships its weights. Since 2026-12-18 the user's **Download SW…** (`gpu --download
sw`) fetches the checkpoint from its uploader's Hugging Face page (`OwnModel::url`: enerjazzer/BS-ROFO-SW-Fixed, pinned to
commit a443a298; not gated; the same file is also on Acapellas/BS-RoFormer-SW-6stem-ckpt and Noshibest/BS-Roformer-SW) into
`models/BS-Rofo-SW-Fixed.ckpt` (`.part` while it comes, resumed by curl's `-C -`), builds as below, and deletes it, built
or not (a wrong file is refused by its SHA-256). It needs ckpt + model + 0.5 GB free first. The page says the source and
that there's no licence before it starts; the job log says "Step 1 of 2" (the download's own bar) and "Step 2 of 2" (the
build's). It ships the graph without them
(`resources/stems/sw-own-1/`, made by `dsp/sw_own_graph.py`: `sw.graph.onnx` 1.7 MB, `sw.map.tsv`, the sidecar `sw.json`) and
builds the model from the user's `BS-Rofo-SW-Fixed.ckpt` (`library::own_model`).

- **One exact file:** 699412152 bytes, SHA-256 24e7d35e…, checked before anything is written. Every entry in that zip is stored,
  so the map lists each tensor's byte offset: no zip parsing, no unpickling. 1916 initializers, 926 of them 2-D transposes.
- **The result is pinned too:** `models/sw-own-1/sw.onnx`, 700427698 bytes, SHA-256 3953cd04…, written to `.part` and renamed once
  its SHA-256 matches. 5.5 s on an M1 Pro. The Python script writes the same bytes and checked them against the export.
  (A model built before 2026-12-17 evening, 700217680 bytes / 8ce3555d…, has the unsplit graph: `built` sees the size differ,
  so it has to be added again.)
- **The graph's time attention is split by band** (`split_time_attention` in the script, 2 bands per group, cut before the
  scale so ONNX Runtime fuses each group into the same FusedMatMul as the whole): byte-identical stems, less CPU memory
  (below). The export is left as it is; the script splits it and checks every other node is the export's, in its order.
- **Stopping:** the progress callback returns false (`workers::stopped`), the `.part` goes, a model built before stays. Only a
  killed build leaves its `.part`; the next build or `--remove-own` takes it.
- **The front end** (`crates/separate/src/stft.rs`): torch.stft / istft as BSRoformer uses them (2048 / 512, periodic Hann,
  centred reflect padding, bin 0 zeroed). Against PyTorch every stem is 86.8 dB or better (four 2-minute clips on the CPU, a whole
  track on CoreML 102.3). Stems under -80 dBFS (guitar and piano in tracks without them) are scored against the mix's level.
- **Speed and memory (M1 Pro):** CoreML 40.6 s per minute of audio (a whole 3.8-minute track; 40.4 as exported), 2.6 GB
  compiled. CPU 213-244 s per minute (2-minute clips). CPU memory with the split attention: 7.7-7.9 GB peak vs 9.4 as exported,
  the same stems byte for byte and no slower (four 1-minute clips, 241-251 vs 250-252 s per minute; logs/stems21/check29). The
  first open checks a chunk on the CPU: peak 7.6 GB on CoreML with the split (10.6 as exported); against PyTorch the split's
  CoreML stems score as the export's did (102.3 dB raw, 103.2 added up; logs/stems21/check30).
- **Opening on CoreML:** 3.5-4 minutes the first time (234-259 s, CPU check included), then ~4 s to load plus the CPU
  check when that runs (separate-probe: 37.8 s with the split, 30.8 s as exported; logs/stems21/check31). It compiles
  again (~3 min, our copy saves only the ~30 s ONNX-to-ML-Program step) when macOS's own copy
  (`~/Library/Caches/<program>/com.apple.e5rt.e5bundlecache`) is gone: **macOS marks its files purgeable and deletes them
  when the disk is nearly full** (cache_delete's `VQ_NEARLOWDISK`, ~12 GB free on the test Mac; the folders stay, and
  CoreML counts a copy only if `<hash>.bundle/H13S.bundle/H13S.e5` is there). That, not SW, made a reopen on 2026-12-17
  compile again: 699,637,760 bytes in 5 files purged a minute after the first open wrote them. Any model is hit the
  same way (htdemucs: 34 s instead of 3.5); SW costs the most. An open that compiled records the bundles macOS wrote
  and how long it took (`e5rt-<program>.txt` beside our copy, `accel::e5rt_record`); the next open checks them first and,
  when they're gone, the job log says why it compiles again and for how long (`accel::e5rt_gone`, through
  `Config::say`). Copies made before this (no record) compile again silently once. Clear compiled models already
  deletes macOS's whole folder for the app, empty bundle folders included. ORT keeps most of SW's weights inline (its `model.mil`:
  2.0 GB of text, weight.bin 53 MB, from 926 MatMuls with constant weights; which ORT step does it is not settled), so our
  copy takes 2.6 GB.
- **Command line:** `gpu --download sw`, `gpu --own-model FILE` (reads the file where it is), `--check-own`, `--remove-own` (its own files only: a
  checkpoint someone put in that folder stays; our compiled copy goes, macOS's goes with Clear compiled models).
- **Setup tab:** **Download SW…** asks first (the size, the source, no licence), then runs job `gpu_download` with model `sw`.
  **Have the file already? Add it instead** (a link under the row) opens a dialog with the file's name, size, SHA-256 and the disk it takes. The browser can't
  give a path, so the file is copied over: POST /api/own-model-upload streams it to `uploads/`, refusing any other
  Content-Length first. Job `own_model` builds from the copy, and the copy goes when the job ends, however it ends (`after_job`).
  Upload, check and build took 7.9 s. A dialog closed before a job took its copy discards it (/api/mix-upload/discard), also
  while another job runs, unless that job was given this very file (`webjobs::job_takes`).
- **Check now and `--check` leave SW out** (its compile takes minutes); **Check SW…** asks first, saying the time, memory and disk.
  The device line has SW's own devices.json entry (`sw`).
- **Best+ stems use it** (Phase 3, the stems cache); before Phase 3 nothing did.
- **Tests:** `own_stems_model` in page_setup.rs runs the page's and the command line's whole flow on a made-up checkpoint
  and a stand-in network with SW's sizes and shipped sidecar (`TRACK_ANALYZER_OWN_GRAPH`, stand-in builds only): the build
  (= `accel::onnx`'s own encoding), Check SW… on CoreML, then a faked bad check (the CPU and why), a damaged model, removal. The real file: `SW_CKPT=… cargo test -p library --release
  own_model -- --ignored`.

## The stems cache (Phase 3, 2026-12-17)

Each track's stems made once and kept, losslessly; loop parts and exports use them, and Phase 5's stem files will.
Crate `stems` keeps the files; `app/stemcache.rs` runs it (`stems-cache`, the page's jobs and Setup step).

- **One folder per entry**, `<cache>/<id[..2]>/<id>/`: each stem as float WavPack at the track's own rate
  (`audio::WavPack`, streamed: blocks of any size give the same bytes as one go), `entry.json` (what made it, the rate,
  the length, the bytes, when) and `used` (its time is the last read). Written into `<id>.part-<pid>-<n>` and renamed, so
  nothing half-written is ever found; an old `.part` folder (a day) is removed when the cache is listed.
- **Key** (`stems::Key::id`, SHA-1 of "stems-1|…"): the audio payload's SHA-1 (`audio::audio_bytes`: the same after a
  tag edit or a move), the model, the model file's pinned sha256, the overlap, the add-up step. The audio id is
  remembered by path, size and modification time (`audio-ids.json` in the cache): a file is read once for it. Readers
  that only look (the player, loop parts, the export's plan) ask `remembered_audio_id`: a file whose path had an id and
  whose date or size changed since (a tag written, a sync tool's touch) is read once more, so its stems are still
  found; a path never seen isn't read (until 2026-12-18 such stems looked missing until Make stems ran again).
- **Exact sum**: the stems are put on the 2^-23 grid and the last takes what the others leave, so a source on that grid
  (16/24-bit PCM, FLAC, and FFmpeg's fixed-point MP3 decoder) is their sum to the bit. **Time**: sample i of a stem is
  sample i of `audio::decode`'s output (Traktor's time = that + `grids::audio_offset`); a mono file is separated as both
  channels. Memory holds the track, not its stems (they're written as the chunks finish).
- **Real files** (check33, SC-Former on CoreML, M1 Pro): MP3 44.1 kHz 201 s → 24.9 s, 125 MB; FLAC 335 s → 40.8 s, 234 MB;
  MP3 48 kHz 294 s → 55.0 s (resampled there and back), 204 MB. Sums exact on all three, every stem at lag 0 (bass -1 once:
  a broad peak). Peak 2.8 GB. About 10.5 MB per stem and minute (4 stems ~42 MB/min); WavPack adds little to the time.
- **Quality**: Fast = SC-Former, Best = SubRoformer (now on the Setup tab with Download), Best+ = SW from the user's file.
  Default: the saved choice, else Best when SubRoformer is there, else Fast. A missing model's error points to the Setup
  tab's button.
- **Before a batch**: the tracks that have stems are skipped; the rest's minutes (their headers, `audio::stated_seconds`)
  give the disk (11 MB per stem-minute) and the time (this computer's speed, below). Refused when it's more than the
  cache's limit (the batch's first tracks would be deleted for its last) or would leave the drive under 15 GB free
  (macOS purges below ~12 GB, CoreML's compiled models first: see "Opening on CoreML" above). `--dry-run` stops there.
- **Limit** (default 50 GB): after each entry the least recently used others go until it fits; a lower limit deletes at
  once (the page asks first). **Folder**: moved entry by entry (renamed, or copied and checked by size, then removed), the
  audio ids with them; the setting saved. **Clear** keeps the audio ids.
- **Batch**: a counter line per track (`[i/n  ~t left]`, the page's progress), Stop between chunks (the track's
  half-made entry goes), the rest kept in `stems-queue.json`: Resume goes on, nothing starts by itself; Forget drops it.
  A track that fails is said and skipped. **Don't disturb a set**: before each track it waits while Traktor or Rekordbox
  is open (`--run-anyway` doesn't); on battery, a batch longer than the set minutes (10) is refused unless
  `--on-battery` (the dialog asks).
- **Speed**: `stems-speed.json` {model: {device: seconds per minute of audio}}: Check now and Check SW… time 20 s of
  tones (10 on the CPU) per downloaded model, and every track of a minute or more updates it (a running average). The M1 Pro's numbers
  until then. The page's estimates multiply it by minutes of audio (`need_minutes` is in minutes: the Export dialog
  once multiplied by 60 again). Written through a temporary file and a rename.
- **Loop parts** use the track's cached stems when it has some made with the defaults (SW first, then SubRoformer, then
  SC-Former): each idea's window cut from each stem, one stem in memory at a time (other = other + guitar + piano),
  resampled to 44.1 kHz. They're stored under their own version per model (`parts-cache-<model>-1`), apart from parts
  separated on the fly. SC-Former's cached stems keep SC-Former's levels; **SubRoformer's and SW's start from Demucs's
  levels, not measured on them yet** (a `parts_compare` run on them would set `synth_bg`). Finding them never reads the
  audio: a track whose stems were never made has no remembered audio id.
- **Page**: Tracks tab, a selection's **Make stems…** (Simple: Fast and Best; Full: Best+, the overlap and the add-up step
  too), with the estimate, the DJ app's state and the battery. Setup tab, **Stems cache** (step 13): what it holds, the
  quality, the limit, the battery minutes (Full), Resume / Forget, Make for all scanned tracks, Move folder, Clear.
  POST /api/stems/settings and /api/stems/pick-folder; jobs `stems_make`, `stems_resume`, `stems_forget`, `stems_clear`,
  `stems_folder`.
- **Tests**: crate `stems` (the store, the grid, LRU, move; `tests/make.rs` on `separate::stand_in`'s networks: sums, lags,
  resampling, mono, cancel, the tag-proof id; `real_files`, ignored, takes STEMS_MODEL and STEMS_FILES); `app/tests/
  stems_cache.rs` (the command and the page through TRACK_ANALYZER_STEMS_MODEL, stand-in builds only; waiting for the
  stand-in Traktor in nextest's group "alone"); `parts_from_cached_stems` in parts.rs.
- **Building**: `cargo check -p stems` (or `-p audio`) needs FFMPEG_DIR. Without it ffmpeg-sys-next binds Homebrew's
  FFmpeg, and its build script then keeps that output when FFMPEG_DIR is set later: delete
  `target/<profile>/build/ffmpeg-sys-next/<hash>` to make it run again. A build without the decoder (no `ffmpeg` feature)
  compiles again (the own-model upload had broken it).

## Exports (Phase 4, 2026-12-18)

Tracks' stems as files: `stems::export` (crate `stems`) writes them, `app/stemexport.rs` runs it (`stems-export`, the
page's **Export stems…**, the Setup tab's exports folder), `native.rs` `sync_stems` / `rbsync.rs` `stems_step` put the
DJ tools in the DJ app.

- **Profiles** (`export::PROFILES`): four (Drums, Bass, Music = the rest, Vocals; flac24), full (each stem; flac24),
  ableton (each stem, a folder per track; wav32f), dj-tools (Instrumental, Acapella, Drums + Bass, Drumless; aiff24:
  older Pioneer players, the XDJ-1000 among them, don't play FLAC). A file is the sum of its stems in f64 at the cache's
  rate, resampled after when the rate is 44.1 kHz (`resample`). Formats: WAV/AIFF 16/24, WAV 32f, FLAC/ALAC 16/24 and
  AAC, MP3, Opus (Full only on the page). Float formats get the sums as they are; fixed-point and lossy ones one gain
  for all of the track's files when any would clip (16-bit: room for the dither; lossy: 1 dB for the encoder's
  overshoot), in 0.01 dB steps, written as `TRACK_ANALYZER_STEM_GAIN`, so the files add up to the gain times the
  track. 16-bit gets TPDF dither (seeded by the track and the file: the same every run); 24-bit is rounded (the cache's
  stems are on its grid, so 24-bit at gain 1 is exact). Each file is written as `<name>.part` and renamed; Stop leaves
  nothing under a final name.
- **Exact**: lossless files at the source rate add up to the track (the null test, `export::residual`: −130 dB or
  below for FLAC 24, about −85 dB for WAV 16 with its dither, WAV 32f to the bit). Lossy files only approximately.
  `decode_delay`: what the decoder keeps in front of a file's audio (AAC's 1024-sample lead-in, Opus's
  312 pre-skip; LAME's is taken off by the decoder from its header).
- **Names and tags**: the template (default `{artist} - {title} - {bpm} - {camelot} - {stem}`, empty parts dropped,
  made safe for any drive). BPM and key are the collection's as the list shows them (Traktor's first),
  artist and title the file's; the file gets those, the genre, the cover, and `TRACK_ANALYZER_STEM` = the stem's name.
  A file there already is replaced only when it carries that tag; a track whose name another file has is skipped.
- **Where**: the exports folder (`stems_export_folder` in settings.json; default `~/Music/Track Analyzer Stems`), a
  subfolder per profile, or `--to`. The scan leaves out those subfolders and every folder an export wrote into
  (`stemexport::scan_skips`), so exports never become tracks: `stems-exports.json`'s `folders` keeps them all, also
  after their runs are dropped from the 20 (before 2026-12-18 only the kept runs' folders were left out).
- **Undo**: `stems-exports.json` keeps the last 20 runs (each file's path, bytes and mtime, the folders it made), saved
  after every track. `--undo` deletes the last run's files that still have their bytes and mtime, then its folders once
  empty, and drops the run. A track's files are written as `.part` and renamed at the end; if one rename fails, the
  ones renamed before it are deleted too, so no file is left that the run doesn't list. Two tracks of one run whose
  files would have the same names (compared ignoring case: macOS and Windows drives do) — the second is skipped and
  said. Stems the export has to make first: the tracks that have theirs are marked used before, so the cache's limit
  doesn't delete them to make room; that making isn't Make stems' queue (`Batch::for_export`: a stopped Make stems
  batch keeps its Resume, and a stop says to export again). The same file's `dj_tools` lists the DJ-tools files with their track and grid shift.
- **The sync's `stems` step**: every DJ-tools file still on disk that the DJ app lacks, into a root playlist "Track
  Analyzer stems". Traktor (`library::tracks`: `entry_at`, `copied`, `lock_attrs`, `into_playlist`): the track's
  INFO KEY, TEMPO, MUSICAL_KEY and type-4 CUE_V2 grid markers, the markers moved by the grid shift (whole beats later if
  that puts one before 0), and `LOCK="1" LOCK_MODIFICATION_TIME` when there's a tempo and a grid; cues aren't copied.
  Rekordbox: the track's row's BPM and KeyID copied (no key names guessed); there's no ANLZ to put a grid in until
  Rekordbox analyses the file, so a later sync's step (`rbsync::stem_grid`, `stem_grids`, 2026-12-21) writes the track's
  Rekordbox grid into each stem it has analysed, moved by the same grid shift (a whole bar later if that's before 0),
  and the track's BPM. Rekordbox has no lock: whenever the stem's grid differs again the next sync puts the track's
  back (as the grid step does for tracks). A track whose grid has tempo changes gives none (`stems_skipped`). The
  sync's backup and one undo, as every step.
- **Grid shift** (`stemexport::grid_shift`, worked out at export): Traktor's time of a file is the decoder's time plus
  `grids::audio_offset`. The stems are in the track's decoded time, so the track's offset comes off; the file's offset
  goes on, plus its `decode_delay`. The click set (an ignored unit test, `stemexport::tests::click_set`, `CLICK_SET=dir`;
  120 BPM, first click at 1.000 s) gave: WAV and FLAC decoded at 1000 ms, Traktor (predicted) 1000; MP3 320 decoded at
  1000, offset +51.2 ms, Traktor 1051.2; AAC 256 decoded at 1023.2 (the lead-in kept), offset −23.2, Traktor 1000. So
  an MP3 stem's grid moves 51.2 ms and an AAC one's doesn't. **Not yet checked in the apps**: the set waits for the
  user's readings in Traktor, Live and Rekordbox (logs/stems21/click-set/README.txt).
- **Other DJ apps** (searched 2026-12-18): Rekordbox (STEMS mode, 3 or 4 stems, from 7.2.8; earlier "Track
  Separation"), Serato DJ Pro (Serato Stems, from 3.0) and Engine DJ (4.2: stems rendered by Engine DJ Desktop, played
  on its hardware) all make their own stems; none of them is documented to read separate stem files or a `.stem.mp4`'s
  parts, which play as an ordinary MP4 (the full mix) where MP4 is read. So for them the DJ tools are tracks of their
  own, which is what the dialog's line says. Sources: rekordbox.com's 7.2.8 release notes; Serato's supported file
  types page; enginedj.com's 4.2 announcement and its stems FAQ; the Engine DJ community's "NI STEMS support" thread.
- **Traktor's stem files as the source** (`--quality traktor`, the dialog's **Traktor's**; 2026-12-18): the stems
  Traktor already has (its own, or NUO Stems' "native-traktor-pro-4" ones) written out, nothing made, no model needed.
  Found by the entry's AUDIO_ID (`library::stems::entry_stem`, the name Traktor gives; docs/notes/core.md "Generated
  stems"), else the one orphan (a file no entry's ID names) with the track's artist, title and length (±1 s): the
  stem check's match. Only orphans are read for tags: reading all of a 512-file folder's tags took 6.7 s, the orphans
  60 ms. Streams 1 to 4 are drums, bass, other, vocals (NI's layout; NUO names them so in its `stem` JSON), read by
  `audio::Reader::open_nth`. **Lined up** each time (`stemexport::line_up`): the file's mix (stream 0) against the track
  as the app decodes it, best lag of a cross-correlation at 30 % and 60 % (6 s windows, ±0.25 s), the two within 2
  samples and correlation ≥ 0.7, else the track is skipped with why; then `export::Source::StemFile` drops `lead`
  samples (or puts silence first) and cuts or fills to the track's length, so the files match our own stems' timeline
  (and the DJ-tools grid shift holds; a 48 kHz track's are made at the stem file's 44.1 kHz). Not taken from the decoders'
  offsets: NUO left an MP3's lead-in out of some stems (docs/notes/cues-grids.md, "Stems"). Measured on a 482 s MP3
  of the test collection: lag 0 after the line-up, identical length, the four FLACs null the track by 37.7 dB (AAC 320
  stems), 11 s for the track. On the test collection 508 of 509 scanned tracks have one.
- **Read in place** (`stems-cache --make --quality traktor`, Make stems' **Traktor's**; 2026-12-18): nothing is
  copied. `stemexport::lined_up` lines each track up (as above) and keeps it in `traktor-stems.json` (data folder: the
  stem file with its size and mtime in ns, lead, rate, samples, and the track's audio id, the stems cache's hash of its
  audio without tags). The stem file changed (Traktor made it again) or the track's audio changed: forgotten, no
  Traktor stems until it's lined up again. A tag write or a touched date (Syncthing) isn't a change: the audio id is
  hashed again once and memoized. An export of Traktor's keeps its line-ups too. The Setup count only checks the stem
  files (no hashing). **The player lines one up when it's opened** (2026-12-18, the user found a track with Traktor
  stems showing none: nothing had been lined up in the real data folder): `/api/stems/info` adds `traktor: true` when
  it has no stems but Traktor has a stem file (`stemexport::traktor_stem`, a TkStems kept while the NML's size and
  mtime stay, since loading it reads the whole collection), and deck.js then POSTs `/api/stems/lineup`
  (`stemcache::line_up_one`: `lined_up`, 1.7 s for an 8-minute MP3), saying "Lining up Traktor's stems for this track
  (a second or two, once)…" meanwhile. An orphan stem (no ID link) is matched by artist and title, so a retagged track
  loses that match. **A stem file that doesn't fit** (another version of the track, too short, drifting) is kept the
  same way with `unfit` (why), so `/api/stems/info` gives `unfit` instead of `traktor: true` and the player says why
  at once rather than measuring it each time it opens the track; Make stems and exports skip it. A change to either file
  measures it again. `/api/stems/lineup` answers the reason as a 400 (the files, not a bug).
- **What the player says about its stems** (2026-12-18, the user asked whether a stem that exists but isn't linked
  shows up): `/api/stems/info` gives `quality` (`traktor` for Traktor's), `made` (`here`, `by`, `when`) and `lost`; with
  no stems, `several` and `gone` too. `TkStems::find_how` says how it found the file: `Linked` (the AUDIO_ID names it),
  `Lost` (the one orphan with the track's artist, title and length), `Several` (more than one fits: Check and repair…
  asks which), `Gone` (the entry has HAS_STEMS and nothing is named or fits), `None`. `lost` is set when the stems
  playing are Traktor's and Traktor's own link doesn't name that file (a retagged track that no longer matches by name
  counts too). Who made Traktor's file (`stemexport::stem_maker`) comes from its encoder tag (`©too`): NUO Stems writes
  JSON with `nuoStemsVersion`, `algorithm` and `datetime`; FFmpeg writes `Lavf…`; Traktor's own separation writes the
  file with macOS's Core Media and no tags, so a file with no tag is taken as Traktor's ("no maker recorded"). In a test
  collection's 512 stem files: 509 NUO Stems (4.0.0-beta.61 to 4.2.0, all `mel_vocals_bs_others`), 3 with no tag. For
  ours: the quality, the model and the cache entry's `made` time. (The player's Remake… went 12-20, with the rule
  below; `stemPicks` still ranks qualities for Make stems' `now`.)
- **The player plays what the DJ app plays** (2026-12-20, the user: "it should play what's in the selected app, or
  what is being prepared for it… if the user isn't going to be using it, then why show it"; and "always 4 stems": no
  DJ app plays 6). `stemcache::for_player`, for /api/stems/info and both stem cuts (`stem_wav`, webmedia's
  `stem_stretched`); loop parts and exports keep `for_parts`. Traktor: a `stems --make` run's stems while it waits to
  write the track's file (`stemsmake::WAITING`, `stems-waiting.json`: each track with its cache key, saved every 5 s
  while it waits and at each track, removed by Drop at the end; older than 120 s = a run that's gone), folded to four
  (`Found::four`: Other sums every stem but drums, bass and vocals, as the stem file does; `version` gets "+four" so
  stretched pieces never mix with the six's); else the track's Traktor stem file, lined up. Cache stems alone: none
  ("Traktor has no stems for this track" + Make stems for Traktor… for that track, `stems --make FILE`). Traktor's
  own file (no maker tag): `traktors_own`, the player's Better stems… (`--replace-traktors` for the one track).
  Rekordbox (`tk::app()`): `app: "rekordbox"`, no stems row, one line (it splits live, reads no stem file; searched
  12-20, nothing documents it keeping or reading stems). The kept TkStems
  reloads when the collection file changes, not when the stems folder does: a new orphan shows up after the next
  collection write.
  `stemcache::for_parts` returns a `Found` (made stems in the cache, or Traktor's file through
  `stems::export::StemFileReader`, which starts at any sample of the track's timeline), read by the player
  (`stem_wav`), loop parts (`parts::cached_parts`, levels as SC-Former's) and `/api/stems/info` (model "traktor").
  The track's offset (`grids::audio_offset`, in the track file's samples) is turned into seconds at the track's rate
  (`Found::track_rate`), not the stem file's: a 48 kHz track's Traktor stems are 44.1 kHz.
  **Seeking** (`audio::Reader::seek`, 2026-12-18): the player's stretches and loop parts start reading at their
  sample, not at the file's start: the container's seek to 0.5 s before it (AAC frames overlap, so the one before is
  needed), then decoding with each frame's time saying where its samples are; under 5 s ahead it reads on. The same
  samples as reading from the start, bit for bit (`audio` tests: the cache's WavPack, FLAC, a five-stream AAC stem
  file; the ignored `seek_is_exact_on_real_stem_files` on six of the test collection's NUO stem files, every stream,
  eight places each). A second near the end of a stem: 200–370 ms read from the start, 3–13 ms seeking. The one
  exception: AAC's noise substitution (PNS) is random noise by the format and its generator is elsewhere after a seek,
  so a file that uses it gives other noise there (FFmpeg's own AAC encoder uses it on noise-like stereo; NI's and
  NUO's 320 kbps files don't).
  **Order** when a track has several: SW, SubRoformer, Traktor's, SC-Former (the user: Fast is lower quality than
  Traktor's, so making Fast must not push Traktor's aside). Traktor's files are only read, never written. (A first
  version, also 2026-12-18 and never released, copied them into the cache under model "traktor": ~42 MB per minute
  of audio, ~125 GB for the test collection's 509 tracks, so it went.) `--quality traktor` without `--make` is
  refused. The page's /api/stems/traktor-stems says how many of the chosen tracks have one, for the dialog's choice.
- **Page**: docs/notes/web.md "Stems on the page". **Tests**: crate `stems` (`tests/export.rs`: profiles, sums, gain,
  dither, names, tags, replace rules, cancel); `app/tests/standin/stems_export.rs` (the command, undo run by run, the page, the
  stems in the player, the sync's step on Traktor and Rekordbox with MP3 and AAC grid shifts, the scan skip, Traktor's
  stem files: a 5-stream ALAC file made by `audio::mux`, one late by its AUDIO_ID, one early found as an orphan, checked
  sample for sample);
  `library::tracks` unit tests (the copied entry, the lock, the playlist).

### Traktor stem files (Phase 5-1, 5-2, 2026-12-19)
- **Traktor's own and NUO's files, read from real ones.** Traktor's own: Apple AAC about 250 kbps, `elst` media time
  2112 (Apple's AAC delay), `ftyp` mp42, mdat before moov, every `tkhd` enabled, alternate group 0, no tags; the stems
  in Traktor's time of the track (an MP3 track's lead 2257 samples, 51.2 ms, as `grids::audio_offset` gives it; a
  FLAC's 0). NUO Stems: AAC 320 CBR, brand `M4A `, moov first, only the mix enabled; 2112 samples of lead-in it doesn't
  state (no `elst`, no iTunSMPB), so its MP3 tracks' lead is 4369; no level change (peaks over 0 dBFS kept).
- **Ours** (`stems::stemfile::write`, `--profile traktor`, format `stem`): the mix (every stem added) then the four
  profile's Drums, Bass, Other, Vocals, AAC 320 without PNS, at the track's rate up to 48 kHz. The encoder's own 1024
  priming plus 1088 zeros timed before 0, so FFmpeg's mov muxer states 2112 in each `elst` (it takes the lead-in from the
  first packet's time, not from `initial_padding`); the track's Traktor offset put in front (or cut), so sample 0 is
  Traktor's time 0, as in its own files. Brand `M4A `, moov first, alternate group 0, only the mix enabled; title,
  artist, the track's tags, cover; `©too` our JSON (app version, model, quality, time, samples, rate:
  `stemfile::maker`, told apart by `stemfile::is_ours`, which also lets an export replace its own file);
  `moov/udta/stem` Traktor 4.5's JSON as it writes it (compressor and limiter off; NI's four colours).
- **Measured on a real MP3 track** (SW's stems): the mix 2257 samples after the track (Traktor's own lead), the mix and
  the four stems summed each about -25 dB from the track as waveforms (AAC 320 on music; -55 dB on the tests' tones).
  66 MB for 6:08 (five streams at 320 kbps).
- **Five encoders at once**, a thread each (FFmpeg's AAC encoder uses one core): 56 s → 16 s for that track on an M1
  Pro, the audio bytes the same (mdat's SHA-256 checked).
- **The file's end:** `elst` states the track's length and FFmpeg's own tool stops there; `audio::Reader` leaves the
  lead-in out but not the last frame's padding (under 1024 samples after the end). A `--quality traktor` export cuts to
  the track's length anyway.
- **Words and steps:** `--format stem` only with `--profile traktor` and back; `--rate 44100` refused (the file keeps
  the track's rate); `--quality traktor` with `--profile traktor` refused (Traktor's stems are a stem file already).
  The sync leaves stem files out (12-20, after a check put a track in Traktor twice): a second entry
  for a track clutters the collection, and stems for Traktor go on the track itself (`stems --make`). The export
  doesn't hand them to the sync, and `dj_tools()` drops any `.stem.mp4` an earlier build remembered. The profile is
  for taking stems to another computer or app. The player's "made by" line
  names this app, the model and the quality.

### Stems made for Traktor (Phase 5-3, 2026-12-20)
- **`stems --make`** (`crates/app/src/stemsmake.rs`; the page: the Stem links dialog's "Make stems for Traktor", job
  `tk_stems_make`): our stem file (`stems::stemfile`) written at `<stems folder>/<shard>/<ID>.stem.mp4` for each track
  with an AUDIO_ID and no stem file there, and the track's FLAGS bit 64 set. `--replace-traktors` also replaces
  Traktor's own (a file there with no `©too`), each original moved first to `Stems backup/<shard>/` beside the stems
  folder. NUO Stems' (`©too` names nuoStemsVersion), ours (`stemfile::is_ours`) and other apps' are never touched. Tracks in
  Traktor's samples and recordings folders (`skip_folders`: Browser.Dir.Loops and the recordings folders, and the files
  in Traktor's `_RECORDINGS`/`_LOOPS` lists, as the scan leaves out; 12-20, the user) are counted as `in_folders` and left out, unless named alone as FILE (the player's button).
  Checked in Traktor 4.5 (12-20, one track at Best+): loads with no analysing, on the grid, clean. NUO Stems 4.2 lists
  the track as having no stems: it counts only its own files (its data folder has no stems list, only `queue.json`;
  most likely its `©too` nuoStemsVersion). Never fake NUO's tag. If NUO remakes it there, the undo keeps NUO's file
  (only `Maker::Ours` deleted) and its flag (cleared only where no file is left).
  First full `--sound` on a test collection (12-20): 509 of 510 fine, 1 NUO 4.1.0 file 26.1 ms late = one MP3 frame
  (1152). Its MP3 has an `Info` frame written by Lavf with no encoder-delay block (86 such tracks; the 4 others whose
  Traktor offset is the same, by NUO 4.0.0-beta.61 and 4.1.0-alpha.4, line up): most likely that NUO build decoded the
  Info frame as audio. Remake it in NUO Stems; ours never replace NUO's. A
  track whose stem is only lost (an orphan the fix would relink) is left to the fix. Tracks: the ones named (FILE,
  `--playlist`), else the whole collection, in its order; `--limit N` per run.
- **Why only Traktor's own:** a blind test on a test collection scored SW's stems 4.1 of 5 against Traktor's own 1.9,
  and level with NUO Stems' (3.9 each): docs/notes/stems.md above.
- **Quality:** Best+ when SW is there, else Best; Fast only when asked (a line says it's the roughest).
- **Order:** the plan (counts, disk, the drive's free space with 15 GB kept); the stems made first where missing
  (`stemcache::make`: its checks, its wait while the DJ app is open unless --run-anyway); then each file written only
  while Traktor is closed (`wait_traktor_closed`, polling `tk::running_state`), the record (`stems-last.json`,
  `kind: make`) saved after each file; then the flags set on the collection as it is then (Traktor may have saved it
  meanwhile), with a backup (`collection.nml.before-stems-*`). Stopped while waiting at the end: the files stay, the
  words say Fix sets the flags.
- **Undo** (`stems --undo`, the last run of either kind): our files deleted (one that isn't ours any more kept), the
  originals moved back, and only the flags that run set cleared (`library::stems::clear_has_stems`) where the stem
  file is gone, with a new backup. It doesn't put an old collection.nml back, so nothing Traktor saved since is lost.
  Only the last run: earlier runs' originals stay in the backup until Keep.
- **Keep** (`stems --keep`, Upkeep's "Keep the new stems", job `tk_stems_keep`): deletes every original in
  `Stems backup/`; the last run's undo goes with it when that run replaced any.
- **The maker tag** records the track's full AUDIO_ID (`traktorAudioId`), for 5-4's check.
- Tests: `crates/app/tests/standin/stems_export.rs` `stems_made_for_traktor` (counts, refusal of --quality traktor, fill +
  replace + flag, NUO's untouched, the page's counts and row, nothing left to do, undo, --limit, keep).

### The stem check: how they sound (Phase 5-4, 2026-12-20)
- **`stems --sound [FILE…]`** (`stemsmake::sound`; the page: the Stem links dialog's "How they sound", job
  `stems_sound`): each linked track's stem file (one at its ID's name) lined up with the track (`stemexport::lined_up`:
  the cross-correlation at 30 % and 60 %, kept in traktor-stems.json by the stem's size and mtime and the track's audio
  id, so an unchanged pair isn't measured again and a touched date isn't a change). Verdicts: fine (within 2 samples of
  Traktor's time), off by so many ms, or not matching (another version of the track, too short, drifting). Only
  listed (the user's choice): remade where they were made. About a second a track on an M1 Pro.
- **Traktor's time of a stem file** (`stemexport::traktor_lag`): the track's offset (`grids::audio_offset`, at the
  stem's rate) plus 2112 when the file states no lead-in (`tags::mp4_lead_in`: no edit list, NUO Stems' files), since
  Traktor drops AAC's 2112 then and FFmpeg doesn't; nothing more when it states one (Traktor's own, ours), which both
  drop. FFmpeg writes an edit list stating 0 for ALAC, so a test stand-in for NUO's files has its `edts` renamed `free`.
- **The dialog** shows what's kept (`sound_kept`, nothing measured): fine, off, not matching, not checked yet or changed
  since, with a "Check them all" button.
- Checked on four real tracks of a test collection (two MP3, two FLAC; NUO's): all fine, which confirms the rule on
  real files.
- Tests: `crates/app/tests/standin/stems_export.rs` `the_stems_sound_check` (fine, 48 ms early, not matching; kept the second
  time; the dialog's counts with a changed stem file); `crates/stems/tests/stemfile.rs` (ours state 2112).

### The stem check by itself, and Fix… (Phase 5-6, 2026-12-21)
- **Why:** the first full `--sound` found one NUO 4.1.0 file 26 ms late; the user: "could we detect issues like this in
  the future and ask the user if they want to fix it?" Their picks (2026-12-20): both when the page opens and with each
  scan; a notice, the player and Upkeep's Stems section; for NUO's, both "remake it in NUO Stems" and "replace with
  ours", only for files the check flagged.
- **The check** (`stemsmake::auto_check_start`): a thread in the page's server, not a job (it never holds the job
  slot). Started when the server starts, when the page asks (`GET /api/stems/flagged`, at most once a minute: the
  banner asks on each page load and after each job), and after the jobs in `webjobs::AFTER_STEMS` (scan, reanalyse,
  sync, copy, the stems jobs). One at a time; asked again while running, it goes round once more. Each linked stem file
  with nothing kept for it (`kept_for`: new, or its size, time or the track's audio changed) is measured with
  `stemexport::lined_up` (as `--sound`, kept in traktor-stems.json), waiting before each file while Traktor is open
  (no decoding beside a DJ playing) or a job runs (it may be changing the stems). `remember` takes an in-process lock
  (the player's line-up and the check both write traktor-stems.json).
- **What it keeps:** `stems-flagged.json` (data folder): the off and unfit rows of `sound_kept`, each with `what`, the
  maker's `kind` (nuo, traktor, ours, other) and its stem file's size and time; `flagged()` leaves out a row whose stem
  file changed since (remade, replaced, put back changes nothing: a rename keeps the time) or whose track is gone.
  `stems --sound` writes it too. The player's `flag` (`flag_of`) is worked out from traktor-stems.json directly.
- **Off:** settings.json `stems_auto_check` false (Upkeep's tick, `POST /api/stems/auto`);
  `TRACK_ANALYZER_STEM_CHECK=0` for one run (the tests' pages start with it, as the check would measure a test's
  stem files beside it; `the_stem_check_by_itself_and_fix` turns it on).
- **Fix…** (`stemFixDialog`, setup.js; from the banner, Upkeep's row and the player): per file, NUO's: remake in NUO
  Stems (words only; the new file is checked by itself) or ours; Traktor's own and ours: ours (again) or leave it;
  another app's: made again there. Ours go in with job `tk_stems_make` `flagged` = `stems --make --replace-flagged
  FILE…`: `plan` takes a file `is_flagged` (kept verdict not fine) whoever made it but another app, as a replace
  (`Todo.was`: the maker it expects; just before writing, a file whose maker changed or that isn't flagged any more is
  left alone). The original goes to `Stems backup` as Traktor's own do: the same undo and Keep. NUO Stems then lists
  the track as having no stems (it counts only its own files).
- Tests: `crates/app/tests/standin/stems_export.rs` `the_stem_check_by_itself_and_fix` (the server's check finds the two,
  the setup row, the player's flag, dry run counts, track 1's replaced and no longer flagged, NUO's good one never,
  undo puts NUO's back flagged again, the tick saved).
