"""The WebGPU plugin's release assets (2.1 stems, stage 1-5): Linux and Windows download these zips on first GPU use
(crates/app/src/gpu.rs; their sha256 pinned in crates/library/src/model_files.rs, WEBGPU_*). macOS has none: CoreML
is faster there.

    python3 -I scripts/webgpu_plugin_zips.py [OUT]      (default logs/webgpu-plugin/)

Takes Microsoft's onnxruntime-ep-webgpu wheels from PyPI and DXC's licence from GitHub (each sha256 pinned here),
and writes one zip per system, the same bytes on every run (fixed times and order), then prints each zip's sha256
and size and the `gh release` command that uploads them. Standard library only.

What's in them and why:
- the plugin library; on Windows also dxcompiler.dll (DXC 1.8.2502, NCSA/MIT), which it needs to compile shaders
- LICENSE (the plugin's MIT) and ThirdPartyNotices.txt from the wheel; LICENSE-DXC.txt; README.txt (this, short)
- NOT the wheel's D3D12/ folder: D3D12Core.dll is the preview DirectX 12 Agility SDK, whose licence (pre-release
  DirectX terms, 4e) doesn't allow passing it on; it also only switches on in Windows Developer Mode. Without it the
  plugin uses Windows' own D3D12. Nor d3d12SDKLayers.dll (Direct3D's debug layer).
"""

import hashlib
import json
import sys
import urllib.request
import zipfile
from pathlib import Path

VERSION = "0.6.0"
TAG = "plugin-webgpu-1"
DXC_LICENSE = (
    "https://raw.githubusercontent.com/microsoft/DirectXShaderCompiler/v1.8.2502/LICENSE.TXT",
    "27a49e35d1da96eba18fba54bc882667ff0ff8c0254f16f2b6e165d605ba7df8",
)
SYSTEMS = {
    # name in the zip's file name: (wheel tag, wheel sha256, [(path in the wheel, name in the zip)])
    "linux-x86_64": (
        "manylinux_2_28_x86_64",
        "791d991f2779ae23cdd273d4689413e798080cfa4b736012ec53da8cd14a7c79",
        [("onnxruntime_ep_webgpu/libonnxruntime_providers_webgpu.so", "libonnxruntime_providers_webgpu.so")],
    ),
    "windows-x86_64": (
        "win_amd64",
        "00853e242f74f4b9072e1620bce9222547c2f988265eb674b5749680c8d62fb9",
        [
            ("onnxruntime_ep_webgpu/onnxruntime_providers_webgpu.dll", "onnxruntime_providers_webgpu.dll"),
            ("onnxruntime_ep_webgpu/dxcompiler.dll", "dxcompiler.dll"),
        ],
    ),
}
LICENSES = [
    (f"onnxruntime_ep_webgpu-{VERSION}.dist-info/licenses/LICENSE", "LICENSE"),
    (f"onnxruntime_ep_webgpu-{VERSION}.dist-info/licenses/ThirdPartyNotices.txt", "ThirdPartyNotices.txt"),
]

README = """\
Microsoft's WebGPU execution provider for ONNX Runtime (onnxruntime-ep-webgpu {version}, MIT), as Puppi3's Track
Analyzer downloads it on Linux and Windows to make stems on the GPU. Unchanged files from the wheel on PyPI:
https://pypi.org/project/onnxruntime-ep-webgpu/{version}/ ({wheel}, sha256 {sha}).
{extra}Licences: LICENSE (the plugin), ThirdPartyNotices.txt (what it's built from){dxc}.
"""
EXTRA = {
    "linux-x86_64": "It needs the system's Vulkan loader (libvulkan.so.1) and a Vulkan driver for the GPU.\n",
    "windows-x86_64": (
        "dxcompiler.dll is Microsoft's DirectX Shader Compiler 1.8.2502. The wheel's D3D12/ folder (the preview\n"
        "DirectX 12 Agility SDK, whose licence doesn't allow passing it on) is left out: the plugin uses Windows' own\n"
        "Direct3D 12.\n"
    ),
}


def fetch(url: str, sha: str, dest: Path) -> bytes:
    """url's bytes, kept in dest; their sha256 must be sha (empty: printed, so it can be pinned)."""
    if not dest.is_file():
        print(f"  download {url}")
        with urllib.request.urlopen(url) as r:
            dest.write_bytes(r.read())
    data = dest.read_bytes()
    got = hashlib.sha256(data).hexdigest()
    if not sha:
        print(f"  unpinned: {dest.name} sha256 {got}")
    elif got != sha:
        dest.unlink()
        sys.exit(f"{dest.name}: sha256 {got}, expected {sha}; deleted")
    return data


def wheel_url(tag: str) -> str:
    with urllib.request.urlopen(f"https://pypi.org/pypi/onnxruntime-ep-webgpu/{VERSION}/json") as r:
        files = json.load(r)["urls"]
    return next(f["url"] for f in files if f["filename"].endswith(f"-{tag}.whl"))


def add(z: zipfile.ZipFile, name: str, data: bytes) -> None:
    """One file, the same bytes every time: 1980's date, rw-r--r--, deflated at level 9."""
    info = zipfile.ZipInfo(name, date_time=(1980, 1, 1, 0, 0, 0))
    info.compress_type = zipfile.ZIP_DEFLATED
    info.create_system = 3
    info.external_attr = 0o100644 << 16
    z.writestr(info, data, compresslevel=9)


def main() -> None:
    out = Path(sys.argv[1] if len(sys.argv) > 1 else "logs/webgpu-plugin")
    cache = out / "downloads"
    cache.mkdir(parents=True, exist_ok=True)
    dxc = fetch(DXC_LICENSE[0], DXC_LICENSE[1], cache / "DXC-LICENSE.TXT")
    made = []
    for system, (tag, sha, files) in SYSTEMS.items():
        whl_name = f"onnxruntime_ep_webgpu-{VERSION}-py3-none-{tag}.whl"
        whl = cache / whl_name
        fetch(wheel_url(tag) if not whl.is_file() else "", sha, whl)
        zpath = out / f"webgpu-plugin-{VERSION}-{system}.zip"
        windows = system.startswith("windows")
        with zipfile.ZipFile(whl) as w, zipfile.ZipFile(zpath, "w") as z:
            for src, name in files + LICENSES:
                add(z, name, w.read(src))
            if windows:
                add(z, "LICENSE-DXC.txt", dxc)
            readme = README.format(version=VERSION, wheel=whl_name, sha=sha, extra=EXTRA[system],
                                   dxc=", LICENSE-DXC.txt (dxcompiler.dll)" if windows else "")
            add(z, "README.txt", readme.encode())
        made.append(zpath)
    print()
    sums = []
    for z in made:
        data = z.read_bytes()
        sums.append(f"`{z.name}` SHA-256: `{hashlib.sha256(data).hexdigest()}`")
        print(f"{z.name}  {len(data) / 1e6:.1f} MB  sha256 {hashlib.sha256(data).hexdigest()}")
        with zipfile.ZipFile(z) as zz:
            for i in zz.infolist():
                print(f"    {i.file_size:>10}  {i.filename}")
    notes = out / "release-notes.md"
    notes.write_text(
        f"Microsoft's WebGPU execution provider for ONNX Runtime (onnxruntime-ep-webgpu {VERSION}, MIT), unchanged "
        f"files from its PyPI wheels, for Puppi3's Track Analyzer 2.1: on Linux and Windows the app downloads it the "
        f"first time it makes stems on the GPU, and checks its SHA-256. The Windows zip leaves out the wheel's D3D12/ "
        f"folder (the preview DirectX 12 Agility SDK, which may not be passed on). Licences and details: README.txt "
        f"in each zip. Made by `scripts/webgpu_plugin_zips.py`.\n\n" + "\n".join(sums)
        + "\n\nNot an app release: the app's own releases are the `v…` tags.\n")
    print(f"\nupload (a pre-release under its own tag, like models-demucs-1; notes in {notes}):")
    print(f"  gh release create {TAG} --prerelease --title \"Plugin: WebGPU for ONNX Runtime {VERSION}\" "
          f"--notes-file {notes} \\\n    " + " ".join(str(z) for z in made))


if __name__ == "__main__":
    main()
