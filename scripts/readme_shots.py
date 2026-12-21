"""Take the README's and the guide's screenshots (docs/img/) from your own scanned library, with every track name, artist, album and
file path replaced by made-up ones in the browser first. Starts the built binary's `web` on a spare port (nothing
opened, nothing written; sh scripts/app-build.sh first), then drives headless Chrome (readme_shots.mjs; needs
Chrome/Brave/Chromium and node 22+; with ffmpeg the files come out half the size). Plain python3, from anywhere.

    python3 scripts/readme_shots.py                   # the first track with your own cues
    python3 scripts/readme_shots.py --track "Title"   # a track whose path contains this
    python3 scripts/readme_shots.py --only hype,mixes --out /tmp/shots

The pictures, each -light and -dark: overview, new-tracks, sync, genres, hype, tempo, mixes, track, cues, key. Tempo needs a
scanned tempo view, mixes an analysed mix, and key a track whose two keys differ.

Look at every picture before committing: the swap covers what the page shows today, not text added later.
"""

import argparse
import atexit
import json
import os
import shutil
import socket
import subprocess
import sys
import time
import urllib.request
from pathlib import Path

HERE = Path(__file__).resolve().parent
SHOTS = ["overview", "new-tracks", "sync", "genres", "hype", "tempo", "mixes", "track", "cues", "key"]
OUT = HERE.parent / "docs" / "img"


def start() -> str:
    """The binary's `web` on a free port (no browser), stopped when this script ends."""
    root = HERE.parent
    exe = root / "target/release" / ("dj-track-analyzer.exe" if sys.platform == "win32" else "dj-track-analyzer")
    if not exe.is_file():
        raise SystemExit(f"no binary at {exe}: build it (sh scripts/app-build.sh)")
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        port = s.getsockname()[1]
    base = f"http://127.0.0.1:{port}"
    # a plain cargo build finds FFmpeg's dylibs beside it this way
    env = {**os.environ, **({"DYLD_LIBRARY_PATH": str(exe.parent)} if sys.platform == "darwin" else {})}
    server = subprocess.Popen([str(exe), "web", "--host", "127.0.0.1", "--port", str(port), "--no-open"], env=env,
                              cwd=root, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    atexit.register(server.terminate)
    for _ in range(100):
        try:
            urllib.request.urlopen(base + "/api/jobs", timeout=1)
            return base
        except OSError:
            time.sleep(0.1)
    raise SystemExit("the app didn't start")


def shrink(pictures: list[Path]) -> None:
    """Each PNG with a palette of its own 255 colours: half the size, and it looks the same. They ship in the app."""
    ffmpeg = shutil.which("ffmpeg")
    if not ffmpeg:
        return print("  no ffmpeg on the PATH: the pictures stay twice the size they could be")
    for p in pictures:
        small = p.with_suffix(".small.png")
        subprocess.run([ffmpeg, "-v", "error", "-y", "-i", str(p), "-vf", "split[a][b];[a]palettegen=max_colors=255:reserve_transparent=0:"
                        "stats_mode=full[p];[b][p]paletteuse=dither=none", str(small)], check=True)
        small.replace(p) if small.stat().st_size < p.stat().st_size else small.unlink()


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--track", help="text in the path of the track to show (default: the first with your own cues)")
    ap.add_argument("--out", type=Path, default=OUT)
    ap.add_argument("--only", help="just these pictures, with commas (track also takes cues): " + ", ".join(SHOTS))
    a = ap.parse_args()
    if wrong := set((a.only or "").split(",")) - {"", *SHOTS}:
        raise SystemExit(f"no such picture: {', '.join(sorted(wrong))}")
    chrome = next((p for p in ["/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
                               "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
                               shutil.which("chromium") or "", shutil.which("google-chrome") or ""] if p and Path(p).exists()), None)
    node = shutil.which("node")
    if not chrome or not node:
        raise SystemExit("needs Chrome/Brave/Chromium and node 22+")
    base = start()
    rows = json.load(urllib.request.urlopen(base + "/api/tracks", timeout=60))["tracks"]
    tracks = [t["path"] for t in rows if t.get("type") == "track" and t.get("own_cues")]
    if a.track:
        tracks = [p for p in tracks if a.track.lower() in p.lower()]
    if not tracks:
        raise SystemExit("no scanned track with your own cues" + (f" matches {a.track!r}" if a.track else ""))
    # the Key line: a track to decide, listened to for its cues
    unsure = [t["path"] for t in rows if t["path"] in tracks and t.get("traktor_camelot") and t.get("camelot")
              and t["traktor_camelot"] != t["camelot"] and not t.get("key_pick")]
    a.out.mkdir(parents=True, exist_ok=True)
    began = time.time()
    subprocess.run([node, str(HERE / "readme_shots.mjs"), chrome, base, str(a.out), tracks[0], a.only or "", unsure[0] if unsure else ""], check=True, timeout=600)
    shrink([p for p in a.out.glob("*.png") if p.stat().st_mtime >= began - 1])


if __name__ == "__main__":
    main()
