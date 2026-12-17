# Third-party software

Puppi3's Track Analyzer is free software under the GNU AGPL, version 3 ([`LICENSE`](LICENSE)). It builds on the
open-source work below, used under each project's own licence. All of these licences can be combined with the AGPL v3.

## Code and data shipped with this project

| What | Where | By | Licence |
|---|---|---|---|
| Ports of [Essentia](https://essentia.upf.edu) (loudness, resampling, mel bands, key, BPM) | `dsp/src/` | Music Technology Group, Universitat Pompeu Fabra | AGPL-3.0-or-later |
| Port of [FFTW](https://www.fftw.org) 3.3.10's codelets and plans | `dsp/src/` | Matteo Frigo and MIT | GPL-2.0-or-later, used as GPL-3.0 ([`dsp/licenses/FFTW-COPYING`](dsp/licenses/FFTW-COPYING)) |
| Port of [libsamplerate](https://github.com/libsndfile/libsamplerate) 0.2.2 | `dsp/src/resample.rs`, `dsp/src/mid_qual_coeffs.rs` | Erik de Castro Lopo | BSD-2-Clause |
| Rust crates compiled into the `dj-track-analyzer` program (276: tokio, axum, rusqlite, rayon, faer, ffmpeg-next, ort and others) | `Cargo.lock` | their authors | mostly MIT or Apache-2.0; also BSD, ISC, Zlib, Unicode-3.0, WTFPL; [rbox](https://github.com/dylanljones/rbox) (Rekordbox's ANLZ files, by pyrekordbox's author) GPL-3.0 ([`licenses/THIRD-PARTY-RUST.md`](licenses/THIRD-PARTY-RUST.md), every crate with its licence text) |
| [SQLCipher](https://www.zetetic.net/sqlcipher/) with [SQLite](https://sqlite.org) (Rekordbox's encrypted library), built in by `libsqlite3-sys` | `Cargo.lock` | Zetetic LLC; SQLite is public domain | BSD-3-Clause |
| [OpenSSL](https://www.openssl.org) 3 (SQLCipher's crypto on Windows, built in by `openssl-src`; macOS uses Apple's CommonCrypto, Linux the system's libcrypto) | `Cargo.lock` | The OpenSSL Project | Apache-2.0 |
| [ONNX Runtime](https://onnxruntime.ai) (runs the stems models), Microsoft's prebuilt library linked in by the `ort` crate | `Cargo.lock` | Microsoft | MIT ([its third-party notices](https://github.com/microsoft/onnxruntime/blob/main/ThirdPartyNotices.txt)) |
| [MusicalKeyCNN](https://github.com/a1ex90/MusicalKeyCNN) key model, code and weights (design: KeyNet, Korzeniowski & Widmer, ISMIR 2018) | `crates/features/src/keycnn.rs`, `resources/starter/keynet.npz` | © 2025 Alexander Sommer | MIT ([`resources/starter/keynet.LICENSE`](resources/starter/keynet.LICENSE)) |
| Ports for stems: [Music-Source-Separation-Training](https://github.com/ZFTurbo/Music-Source-Separation-Training)'s chunking and overlap-add and SC-Former's front end; [SubRoformer](https://github.com/ArchiMickey/SubRoformer)'s subband filterbank | `crates/separate/src/` | © 2024 Roman Solovyev (ZFTurbo); © 2026 ArchiMickey | MIT |
| Port of [julius](https://github.com/adefossez/julius)'s `resample_frac` | `crates/resample/src/` | © 2020 Alexandre Défossez | MIT |
| The network layout of BS-RoFormer SW, without its weights, exported from Music-Source-Separation-Training's code (after [BS-RoFormer](https://github.com/lucidrains/BS-RoFormer) by Phil Wang). **The weights have no licence:** they're neither shipped nor downloaded, and come only from a file the user already has | `resources/stems/sw-own-1/` | © 2024 Roman Solovyev (ZFTurbo); Phil Wang | Code: MIT |

Details of the ports in `dsp/`, with exact versions and files: [`dsp/NOTICE.md`](dsp/NOTICE.md).

## Libraries shipped with the app

The release zip's `bin/<system>/` holds, beside the `dj-track-analyzer` binary, the FFmpeg 8.1.2 libraries it decodes
audio with, copied unchanged from PyAV 18.1.0's wheels (macOS, Linux and Windows builds of
[pyav-ffmpeg](https://github.com/PyAV-Org/pyav-ffmpeg) 8.1.2-1).

| What | By | Licence |
|---|---|---|
| [FFmpeg](https://ffmpeg.org) 8.1.2 | the FFmpeg developers | LGPL-3.0-or-later |
| [x264](https://www.videolan.org/developers/x264.html), [x265](https://www.x265.org) (linked by FFmpeg) | VideoLAN; MulticoreWare | GPL-2.0-or-later, used as GPL-3.0 |
| LAME, dav1d, Opus, libvpx, libwebp, SVT-AV1, opencore-amr; on Linux GnuTLS, Nettle, GMP, libunistring, ALSA, oneVPL, libxcb, libXau, libdrm; on Windows oneVPL, GCC's runtime, winpthreads, libiconv, zlib | their authors | LGPL, BSD, MIT, Apache-2.0 and others |

Every library with its version, licence and source, and the licence texts: [`licenses/ffmpeg/`](licenses/ffmpeg/README.md).

On Windows, `bin/windows-x86_64/` also holds Microsoft's Visual C++ 2015-2022 runtime (`msvcp140.dll`,
`vcruntime140.dll`, `vcruntime140_1.dll`), copied from Visual Studio's redistributable folder as Microsoft allows, for
computers that don't have it installed: the binary and TensorFlow's library use it.

## Downloaded on first use

| What | By | Licence |
|---|---|---|
| [Essentia's models](https://essentia.upf.edu/models/): EffNet-Discogs, MAEST and the style, mood and instrument heads on them, downloaded by Setup (an unchanged copy with Essentia's LICENSE is the [`models-essentia-1` release](https://github.com/puppi3-music/puppi3s-track-analyzer/releases/tag/models-essentia-1); that LICENSE's title says NoDerivatives while it links BY-NC-SA, and the copy is unchanged, so it's allowed either way) | Music Technology Group, Universitat Pompeu Fabra | [CC BY-NC-SA 4.0](https://creativecommons.org/licenses/by-nc-sa/4.0/): **non-commercial use only** (MTG licenses them for other uses) |
| [TensorFlow](https://www.tensorflow.org) 2.15.0, which runs those models: on a Mac Google's `tensorflow-macos` package from PyPI, on Linux and Windows Google's own C library build | Google | Apache-2.0 |
| [Demucs](https://github.com/facebookresearch/demucs) htdemucs weights, exported to ONNX (`dsp/demucs_export.py`) and published with this project's releases (`models-demucs-1`) | Meta Platforms, Inc. (Alexandre Défossez) | Code: MIT. **Weights: no clear licence.** [Its author says](https://github.com/adefossez/demucs#license) the MIT licence covers the code only, and that he can't grant one for the weights because of the music they were trained on |
| [SC-Former](https://github.com/ZFTurbo/Music-Source-Separation-Training/releases/tag/v1.0.24) Small, 4 stems, for loop parts: the weights exported to ONNX (`dsp/scformer_export.py`) and published with this project's releases (`models-scformer-1`), downloaded only with the Setup tab's Download button or `gpu --download scformer` | © 2024 Roman Solovyev (ZFTurbo) | MIT (in the download). Trained on MUSDB18-HQ and MoisesDB, datasets whose own terms are non-commercial |
| [SubRoformer](https://huggingface.co/archimickey/SubRoformer) base, 4 stems, perceptual fine-tune: the weights, as Music-Source-Separation-Training's release v1.0.23 packs them, exported to ONNX (`dsp/roformer_export.py`) and published with this project's releases (`models-subroformer-p-1`), downloaded only with `gpu --download subroformer` | © 2026 ArchiMickey (paper: Wu, Ding, Smaragdis and Kong, [arXiv:2611.08130](https://arxiv.org/abs/2611.08130)) | MIT (in the download). Trained on MUSDB18-HQ, whose own terms are non-commercial, and its authors' tracks |
| Microsoft's [WebGPU plugin for ONNX Runtime](https://pypi.org/project/onnxruntime-ep-webgpu/) 0.6.0, for stems on the GPU, on Linux and Windows only, the first time a stems model would use the GPU: unchanged files from its PyPI wheels, published with this project's releases (`plugin-webgpu-1`, made by `scripts/webgpu_plugin_zips.py`). On Windows it includes the [DirectX Shader Compiler](https://github.com/microsoft/DirectXShaderCompiler) (`dxcompiler.dll`) but not the wheel's `D3D12/` folder (the preview DirectX 12 Agility SDK, whose licence doesn't allow passing it on) | Microsoft | MIT (its third-party notices in the download); the shader compiler: University of Illinois/NCSA and MIT |

Each download is checked against its pinned SHA-256 and kept in the data folder's `models/` (the WebGPU plugin in
`plugins/`), with its licence file where the download has one.

## Used by 1.x only

Version 1.x ran on Python, with TensorFlow, librosa, NumPy, scikit-learn, joblib, PyAV, mutagen, pyrekordbox,
Starlette, uvicorn and (optionally) PyTorch installed from PyPI. 2.0 is one Rust program and uses none of them; their
roles are taken by the code and crates above. 1.x's own `THIRD-PARTY.md` lists them.
