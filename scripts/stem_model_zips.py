"""The stems models' release assets (2.1 stems, stage 2-5): the Setup tab's Download button fetches these zips
(crates/app/src/gpu.rs; their sha256, and each unpacked file's, pinned in crates/library/src/model_files.rs,
SCFORMER / SUBROFORMER_P).

    python3 -I scripts/stem_model_zips.py [ONNX] [OUT]     (defaults logs/stems21/onnx/, logs/stem-models/)

Takes our ONNX exports (dsp/scformer_export.py, dsp/roformer_export.py; each file's sha256 pinned here, so a new
export needs a new tag) and each author's MIT licence (downloaded at a fixed commit, sha256 pinned), and writes one
zip per model, the same bytes on every run (fixed times and order), then prints each zip's sha256 and size and the
`gh release` commands that upload them. Standard library only.

Every weight in both exports is a float16 value stored as float32 (the checkpoints are float16), so the zips are
about half the size of the files they unpack to, losslessly.
"""

import hashlib
import shutil
import sys
import urllib.request
import zipfile
from pathlib import Path

MSST_LICENSE = (
    "https://raw.githubusercontent.com/ZFTurbo/Music-Source-Separation-Training/629c103b1344de50521bf86881f96a1a1ee14098/LICENSE",
    "3282dc057695ef5b9a64909a7092ca40b2c292c232580fc6ace6e5d665cc0207",
)
SUBROFORMER_LICENSE = (
    "https://huggingface.co/archimickey/SubRoformer/resolve/52aec5eb034f06b897421de603b09622d83a9548/LICENSE",
    "97701d1f07fe51066881d92e0e79b93aa547768387c8389b82b53ec5f1468366",
)

MODELS = {
    # tag: (zip name, title, licence, [(file in ONNX, sha256)], readme)
    "models-scformer-1": (
        "scformer-1.zip",
        "SC-Former Small (MUSDB18-HQ + MoisesDB) as ONNX",
        MSST_LICENSE,
        [
            ("scformer.onnx", "04c1b42ac6f76f059aad9dbe2108f5b5f9f8a72e67baf3b28070ee96e815fb5a"),
            ("scformer.json", "954a4195c3c46224d38774666f6a0b4bce012d6d33950054574e5ba2c689f731"),
        ],
        """\
SC-Former Small, 4 stems (vocals, bass, drums, other), as Puppi3's Track Analyzer runs it to make stems (loop parts;
the Fast stems). Weights released by Roman Solovyev (ZFTurbo) in Music-Source-Separation-Training's release v1.0.24,
"Licence: MIT":
https://github.com/ZFTurbo/Music-Source-Separation-Training/releases/tag/v1.0.24
  scformer_fp16_musdb_moises_sdr_9.3759.ckpt  sha256 34e1d65708d77491012aeeda3c0a84a6e8da67bc967c75bc2fabcb7ed541f3cb
  scformer_fp16_musdb_moises_sdr_9.3759.yaml  sha256 b266174fc1333a3335f9808293d896df8878e7a73c0435b8bd1ea85e8f77de17

scformer.onnx is that checkpoint's network exported to ONNX (float32; every weight is the checkpoint's float16 value)
by dsp/scformer_export.py in https://github.com/puppi3-music/puppi3s-track-analyzer; the STFT around it is the
app's. scformer.json says how to run it (sample rate, STFT, chunks, stems and their order).
Licence: LICENSE (MIT, Music-Source-Separation-Training's). It was trained on MUSDB18-HQ and MoisesDB, datasets with
their own non-commercial terms.
""",
    ),
    "models-subroformer-p-1": (
        "subroformer-p-1.zip",
        "SubRoformer perceptual (SiLU) as ONNX",
        SUBROFORMER_LICENSE,
        [
            ("subroformer-p.onnx", "e683eec5fdc41ba924c4f743e4206345c67a21d4e01d6584d23dfaf0df57fc06"),
            ("subroformer-p.json", "fc70063601507f5bd9ae2990e65b8a290012738313ee103a7b2b8b1d35bab64c"),
            ("subroformer-p.frontend.bin", "9e14ef5e7b116a30adb46478d704dc7ddca21553e3caf9965f0e104622ce8a5e"),
        ],
        """\
SubRoformer base, 4 stems, perceptual fine-tune with SiLU (Wu, Ding, Smaragdis and Kong, arXiv:2611.08130), as
Puppi3's Track Analyzer runs it to make its Best stems. Weights by ArchiMickey under the MIT licence:
https://github.com/ArchiMickey/SubRoformer and https://huggingface.co/archimickey/SubRoformer
taken as Music-Source-Separation-Training's release v1.0.23 packs them:
https://github.com/ZFTurbo/Music-Source-Separation-Training/releases/tag/v1.0.23
  sub_roformer_base_4stem_silu.ckpt   sha256 6c3964e53241868cc138fb0130d11f40faa8c70bb7a23b189ff3fb7e30703bc1
  subroformer_base_4stem_silu.yaml    sha256 92803fdff9a8370d3e2e61516a15a1fe1561d30fb22ec7f82722bd072adbd9d2

subroformer-p.onnx is that checkpoint's network exported to ONNX (float32; every weight is the checkpoint's float16
value) by dsp/roformer_export.py in https://github.com/puppi3-music/puppi3s-track-analyzer; subroformer-p.frontend.bin
holds its subband filterbank's filters, run by the app around the network; subroformer-p.json says how (48 kHz,
subbands, chunks, stems and their order).
Licence: LICENSE (MIT, ArchiMickey's). Its authors trained it on MUSDB18-HQ, whose terms are non-commercial, and
tracks of their own.
""",
    ),
}


def fetch(url: str, sha: str, dest: Path) -> bytes:
    """url's bytes, kept in dest; their sha256 must be sha."""
    if not dest.is_file():
        print(f"  download {url}")
        with urllib.request.urlopen(url) as r:
            dest.write_bytes(r.read())
    data = dest.read_bytes()
    got = hashlib.sha256(data).hexdigest()
    if got != sha:
        dest.unlink()
        sys.exit(f"{dest.name}: sha256 {got}, expected {sha}; deleted")
    return data


def sha_file(p: Path) -> str:
    h = hashlib.sha256()
    with p.open("rb") as f:
        while b := f.read(1 << 20):
            h.update(b)
    return h.hexdigest()


def info(name: str, size: int) -> zipfile.ZipInfo:
    """The same header every time: 1980's date, rw-r--r--, deflated at level 9."""
    i = zipfile.ZipInfo(name, date_time=(1980, 1, 1, 0, 0, 0))
    i.compress_type = zipfile.ZIP_DEFLATED
    i.create_system = 3
    i.external_attr = 0o100644 << 16
    i.file_size = size
    return i


def main() -> None:
    src = Path(sys.argv[1] if len(sys.argv) > 1 else "logs/stems21/onnx")
    out = Path(sys.argv[2] if len(sys.argv) > 2 else "logs/stem-models")
    cache = out / "downloads"
    cache.mkdir(parents=True, exist_ok=True)
    for tag, (zname, title, (lurl, lsha), files, readme) in MODELS.items():
        lic = fetch(lurl, lsha, cache / f"LICENSE-{tag}")
        for name, sha in files:
            got = sha_file(src / name)
            if got != sha:
                sys.exit(f"{src / name}: sha256 {got}, expected {sha} (a new export needs a new tag and new pins)")
        zpath = out / zname
        print(f"  zip {zpath}")
        with zipfile.ZipFile(zpath, "w", compresslevel=9) as z:
            for name, _ in files:
                p = src / name
                with p.open("rb") as f, z.open(info(name, p.stat().st_size), "w") as w:
                    shutil.copyfileobj(f, w, 1 << 20)
            for name, data in [("LICENSE", lic), ("README.txt", readme.encode())]:
                z.writestr(info(name, len(data)), data, compresslevel=9)
        sha = sha_file(zpath)
        size = zpath.stat().st_size
        print(f"\n{zname}  {size} bytes ({size / 1e6:.1f} MB)  sha256 {sha}")
        with zipfile.ZipFile(zpath) as zz:
            for i in zz.infolist():
                print(f"    {i.file_size:>10}  {i.filename}")
        notes = out / f"{tag}.md"
        notes.write_text(
            f"{title}, for Puppi3's Track Analyzer 2.1: the app downloads it when you press Download on the Setup tab "
            f"(Stems), and checks its SHA-256. Licence, source checkpoint and how it was made: README.txt in the zip. "
            f"Made by `scripts/stem_model_zips.py`.\n\n`{zname}` SHA-256: `{sha}`\n\n"
            "Not an app release: the app's own releases are the `v…` tags.\n")
        print(f"  upload: gh release create {tag} --prerelease --title \"Model: {title}\" --notes-file {notes} {zpath}")


if __name__ == "__main__":
    main()
