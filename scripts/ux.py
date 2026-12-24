"""The web page's usability checks (docs/UX.md): made-up data folders, the shot list, the speed budgets.
Plain python3; `shots` and `budget` also need node 22+ and Chrome/Brave/Chromium, and the built binary
(sh scripts/app-build.sh). Everything runs in DIR: nothing in your own home or data folder is read or written.

    python3 scripts/ux.py make DIR --models ~/my/data/models   # DIR/fresh, small (20 tracks), big (5,000), rekordbox
    python3 scripts/ux.py make DIR --copy-data ~/my/data --copy-traktor "~/Documents/Native Instruments/Traktor 4.5.0"
                                                    # + DIR/collection: a scratch copy of a real library
    python3 scripts/ux.py budget DIR                # the speed budgets on big (and collection when made)
    python3 scripts/ux.py shots DIR OUT --state fresh --tab setup --width 400

Each state is DIR/<state>/ with home/ (HOME: where the DJ app's files are found), data/ (TRACK_ANALYZER_HOME) and
music/. The made-up tracks are the same on every run (a fixed seed); their names are made up. The rekordbox state's
master.db is written by `crates/app/tests/ux_master.rs` (SQLCipher with Rekordbox's key, as the tests make it):
the first run builds that test (cargo, a few minutes). Shots of the collection state show real names: keep them
out of the repo.
"""

import argparse
import atexit
import json
import os
import random
import re
import shutil
import socket
import sqlite3
import subprocess
import sys
import time
import urllib.request
from pathlib import Path
from xml.sax.saxutils import quoteattr

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
WINDOWS = sys.platform == "win32"
STATES = ["fresh", "small", "big", "rekordbox", "collection"]
BUDGET_STATES = ["big", "collection"]

# ---------- made-up tracks ----------

COLOURS = ["Red", "Orange", "Yellow", "Green", "Blue", "Violet", "Magenta"]  # Traktor's COLOR 1..7
PITCH = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"]
# Camelot number of each pitch class: minor (A) and major (B), as the app names them
CAMELOT_MINOR = {"Ab": 1, "Eb": 2, "Bb": 3, "F": 4, "C": 5, "G": 6, "D": 7, "A": 8, "E": 9, "B": 10, "F#": 11, "C#": 12}
CAMELOT_MAJOR = {"B": 1, "F#": 2, "C#": 3, "Ab": 4, "Eb": 5, "Bb": 6, "F": 7, "C": 8, "G": 9, "D": 10, "A": 11, "E": 12}
# genre: weight (a house/techno-heavy collection with a long tail)
GENRES = {"Progressive House": 30, "House": 15, "Melodic House & Techno": 10, "Techno": 8, "Trance": 6,
          "Progressive Trance": 5, "Tech House": 5, "Deep House": 4, "Tech Trance": 3, "Psytrance": 2,
          "Hard Techno": 2, "Acid Techno": 1, "Hardcore": 1, "Drum and Bass": 1, "Breaks": 1, "Minimal": 1,
          "Nu Disco": 1, "Downtempo": 1}
SYL = ["ka", "lo", "mi", "ra", "ven", "tor", "sel", "da", "rin", "ox", "lu", "ne", "zor", "pa", "qui", "fen", "ma",
       "tro", "vik", "sa", "lem", "dra", "nu", "bel", "cor", "yo", "an", "ish", "ul", "ze"]
WORDS = ["Night", "Signal", "Echo", "Drift", "Pulse", "Harbor", "Glass", "Motion", "Orbit", "Static", "Velvet",
         "Ember", "Shift", "Tide", "Lantern", "Circuit", "Bloom", "Haze", "Vertex", "Mirage", "Atlas", "Ritual",
         "Spark", "Horizon", "Fable", "Copper", "Prism", "Northern", "Hollow", "Golden", "Silent", "Electric",
         "Lucid", "Distant", "Paper", "Neon", "Cobalt", "Feral", "Solar", "Marble", "Café", "Ångström", "Ñandú"]
INSTRUMENTS = ["synthesizer", "bass", "drums", "vocals", "piano", "guitar", "strings"]


def made_up(n: int, seed: int) -> list:
    """n tracks of made-up analysis rows (collection.db's columns), the same for the same n and seed."""
    rng = random.Random(seed)
    gnames, gweights = list(GENRES), list(GENRES.values())
    bpm_range = {k: v.get("bpm") for k, v in json.loads((ROOT / "resources/dj_genres.json").read_text("utf-8"))["genres"].items()}
    artists = [(rng.choice(SYL) + rng.choice(SYL)).capitalize() + (" " + (rng.choice(SYL) + rng.choice(SYL)).capitalize() if rng.random() < 0.5 else "")
               for _ in range(max(8, n // 6))]
    rows, seen = [], set()
    for i in range(n):
        artist = rng.choice(artists)
        while True:
            title = " ".join(rng.sample(WORDS, rng.choice([1, 2, 2, 3])))
            if rng.random() < 0.25:
                title += rng.choice([" (Extended Mix)", " (Original Mix)", " (Dub)", " (Remix)"])
            if (artist, title) not in seen:
                seen.add((artist, title))
                break
        g = rng.choices(gnames, gweights)[0]
        lo, hi = bpm_range.get(g) or [118, 130]
        bpm = float(round(rng.triangular(lo, hi, (lo + hi) / 2)))
        minor = rng.random() < 0.7
        pc = rng.choice(PITCH)
        cam = f"{(CAMELOT_MINOR if minor else CAMELOT_MAJOR)[pc]}{'A' if minor else 'B'}"
        key = f"{pc} {'minor' if minor else 'major'}"
        others = rng.sample([x for x in gnames if x != g], 2)
        s1 = round(rng.uniform(0.3, 0.9), 3)
        s2, s3 = round(s1 * rng.uniform(0.5, 0.95), 3), 0.0
        s3 = round(s2 * rng.uniform(0.5, 0.95), 3)
        pos = round(rng.uniform(1, 7), 2)
        colour = COLOURS[min(6, int(pos) - 1)]
        tk_colour = None if rng.random() < 0.1 else COLOURS[max(0, min(6, int(pos) - 1 + rng.choice([-1, 0, 0, 0, 1])))]
        inst = sorted(rng.sample(INSTRUMENTS, 4), key=lambda _: rng.random())
        folder = f"{g}"
        name = f"{artist} - {title}.mp3"
        err = "decode: invalid data found when processing input" if rng.random() < 0.01 else None
        r = {"folder": folder, "filename": name, "artist": artist, "title": title,
             "album": None if rng.random() < 0.1 else " ".join(rng.sample(WORDS, 2)), "tag_genre": g,
             "type": "track", "duration_sec": float(rng.randint(150, 590))}
        if not err:
            r.update({
                "bpm": bpm, "bpm_confidence": round(rng.uniform(1, 4), 2), "key": key, "camelot": cam,
                "key_strength": round(rng.uniform(0.6, 1), 2), "traktor_bpm": bpm if rng.random() < 0.9 else bpm + 1,
                "traktor_camelot": cam, "cnn_key": key, "cnn_camelot": cam, "cnn_confidence": round(rng.uniform(0.4, 1), 3),
                "lufs": round(rng.uniform(-11, -6), 1), "loudness_range": round(rng.uniform(4, 12), 1),
                "genre": g, "genre_score": s1, "genre_2": others[0], "genre_2_score": s2, "genre_3": others[1],
                "genre_3_score": s3, "traktor_color": tk_colour, "color": colour, "color_position": pos,
                "color_confidence": round(rng.uniform(0.05, 0.6), 2),
                **{f"mood_{m}": round(rng.random(), 3) for m in ["aggressive", "happy", "party", "relaxed", "sad"]},
                "instruments": "; ".join(f"{x} {rng.uniform(0.1, 0.9):.2f}" for x in inst),
                "approachability": round(rng.random(), 3),
                "styles": f"{g} {s1:.2f}; {others[0]} {s2:.2f}; {others[1]} {s3:.2f}",
            })
        r.update({"error": err, "scanned_at": f"2026-11-{rng.randint(1, 28):02d} {rng.randint(0, 23):02d}:{rng.randint(0, 59):02d}"})
        r["_stars"] = rng.choice([0, 0, 3, 4, 4, 5])
        r["_cues"] = rng.random() < 0.6
        r["_comment"] = rng.choice(["", "", "", "Purchased online", "Hype!", "warm-up"])
        rows.append(r)
    # hype 1..10: deciles of a made-up score, as the app ranks them
    ranked = sorted(range(n), key=lambda i: rng.random())
    for k, i in enumerate(ranked):
        if rows[i].get("bpm"):
            rows[i]["hype"] = 1 + k * 10 // n
    return rows


def columns() -> list:
    """collection.db's tracks columns, read from crates/library/src/collection.rs (so the schema can't drift)."""
    src = (ROOT / "crates/library/src/collection.rs").read_text("utf-8")
    block = re.search(r"pub const COLUMNS: &\[\(&str, &str\)\] = &\[(.*?)\];", src, re.S).group(1)
    return re.findall(r'\("(\w+)", "([^"]+)"\)', block)


def write_collection_db(data: Path, rows: list) -> None:
    cols = columns()
    con = sqlite3.connect(data / "collection.db")
    con.execute(f"CREATE TABLE IF NOT EXISTS tracks ({', '.join(f'{c} {t}' for c, t in cols)})")
    for idx in ["genre", "bpm", "camelot"]:
        con.execute(f"CREATE INDEX IF NOT EXISTS ix_{idx} ON tracks({idx})")
    names = [c for c, _ in cols]
    con.executemany(f"INSERT INTO tracks ({', '.join(names)}) VALUES ({', '.join('?' * len(names))})",
                    [[r.get(c) for c in names] for r in rows])
    con.commit()
    con.close()


def location(p: Path) -> str:
    """LOCATION's attributes as Traktor writes them (docs/notes/core.md)."""
    if WINDOWS:
        dirs, volume = p.parent.parts[1:], p.drive
    else:
        dirs, volume = p.parent.parts[1:], "Macintosh HD"
    d = "".join(f"/:{x}" for x in dirs) + "/:"
    return f"DIR={quoteattr(d)} FILE={quoteattr(p.name)} VOLUME={quoteattr(volume)} VOLUMEID={quoteattr(volume)}"


def nml(rows: list) -> str:
    """collection.nml listing every track: Traktor's BPM, key, colour, stars, comment, and a grid and four cues on
    most, plus a playlist."""
    out = []
    for r in rows:
        info = [f'BITRATE="320000"', f"GENRE={quoteattr(r['tag_genre'])}", f'PLAYTIME="{int(r["duration_sec"])}"',
                f'PLAYTIME_FLOAT="{r["duration_sec"]:.6f}"', 'IMPORT_DATE="2026/11/2"', 'FLAGS="12"']
        if r["_comment"]:
            info.append(f"COMMENT={quoteattr(r['_comment'])}")
        if r["_stars"]:
            info.append(f'RANKING="{r["_stars"] * 51}"')
        if r.get("traktor_color"):
            info.append(f'COLOR="{COLOURS.index(r["traktor_color"]) + 1}"')
        e = [f"<ENTRY MODIFIED_DATE=\"2026/11/2\" MODIFIED_TIME=\"40000\" LOCK=\"0\" TITLE={quoteattr(r['title'])} "
             f"ARTIST={quoteattr(r['artist'])}><LOCATION {location(Path(r['path']))}></LOCATION>",
             f"<ALBUM TITLE={quoteattr(r['album'] or '')}></ALBUM>" if r["album"] else "",
             '<MODIFICATION_INFO AUTHOR_TYPE="user"></MODIFICATION_INFO>', f"<INFO {' '.join(info)}></INFO>"]
        if r.get("traktor_bpm"):
            bpm = r["traktor_bpm"]
            minor = r["key"].endswith("minor")
            e.append(f'<TEMPO BPM="{bpm:.6f}" BPM_QUALITY="100.000000"></TEMPO>')
            e.append(f'<MUSICAL_KEY VALUE="{PITCH.index(r["key"].split()[0]) + (12 if minor else 0)}"></MUSICAL_KEY>')
            if r["_cues"]:
                start, beat = 120.0, 60000.0 / bpm
                e.append(f'<CUE_V2 NAME="AutoGrid" DISPL_ORDER="0" TYPE="4" START="{start:.6f}" LEN="0.000000" '
                         f'REPEATS="-1" HOTCUE="-1"><GRID BPM="{bpm:.6f}"></GRID>\n</CUE_V2>')
                for k, bar in enumerate([16, 48, 80, 112]):
                    e.append(f'<CUE_V2 NAME="Cue {k + 1}" DISPL_ORDER="0" TYPE="0" START="{start + bar * 4 * beat:.6f}" '
                             f'LEN="0.000000" REPEATS="-1" HOTCUE="{k}"></CUE_V2>')
        e.append("</ENTRY>")
        out.append("\n".join(x for x in e if x))
    keys = "".join(f'<ENTRY><PRIMARYKEY TYPE="TRACK" KEY={quoteattr(primary_key(Path(r["path"])))}></PRIMARYKEY>\n</ENTRY>\n'
                   for r in rows[: min(40, len(rows))])
    return ('<?xml version="1.0" encoding="UTF-8" standalone="no" ?>\n'
            '<NML VERSION="20"><HEAD COMPANY="www.native-instruments.com" PROGRAM="Traktor Pro 4"></HEAD>\n'
            '<MUSICFOLDERS></MUSICFOLDERS>\n'
            f'<COLLECTION ENTRIES="{len(rows)}">' + "\n".join(out) + '</COLLECTION>\n<SETS ENTRIES="0"></SETS>\n'
            '<PLAYLISTS><NODE TYPE="FOLDER" NAME="$ROOT"><SUBNODES COUNT="1">'
            f'<NODE TYPE="PLAYLIST" NAME="Warm-up"><PLAYLIST ENTRIES="{min(40, len(rows))}" TYPE="LIST" '
            f'UUID="5f3c0d7e2b1a4c9d8e7f6a5b4c3d2e1f">{keys}</PLAYLIST>\n</NODE>\n</SUBNODES>\n</NODE>\n</PLAYLISTS>\n'
            '<INDEXING></INDEXING>\n</NML>\n')


def primary_key(p: Path) -> str:
    d = "".join(f"/:{x}" for x in p.parent.parts[1:]) + "/:"
    return (p.drive if WINDOWS else "Macintosh HD") + d + p.name


def settings_path(folder: Path) -> str:
    return str(folder) + "\\" if WINDOWS else "Macintosh HD:" + ":".join(folder.parts[1:]) + ":"


def traktor_dir(home: Path) -> Path:
    return home / "Documents" / "Native Instruments" / "Traktor 4.5.0"


def version() -> str:
    return re.search(r'(?m)^version\s*=\s*"([^"]+)"', (ROOT / "pyproject.toml").read_text("utf-8")).group(1)


def make_library(state: Path, n: int, seed: int, settings: dict, traktor: bool = True, audio: bool = False) -> list:
    home, data, music = state / "home", state / "data", state / "music"
    for d in (home, data, music):
        d.mkdir(parents=True)
    rows = made_up(n, seed)
    for r in rows:
        f = music / r["folder"] / r["filename"]
        if audio:  # a short quiet WAV, so the drawer's waveform and player have something to load
            f = f.with_suffix(".wav")
            r["filename"] = f.name
        f.parent.mkdir(parents=True, exist_ok=True)
        if audio:
            tone(f, 110.0 * (1 + rows.index(r) % 7))
        else:
            f.write_bytes(b"")
        st = f.stat()
        r.update({"path": str(f), "folder": str(f.parent), "size": st.st_size, "mtime": int(st.st_mtime)})
    write_collection_db(data, rows)
    (data / "settings.json").write_text(json.dumps({"app_version_seen": version(), **settings}, indent=2) + "\n", "utf-8")
    if traktor:
        tk = traktor_dir(home)
        tk.mkdir(parents=True)
        (tk / "collection.nml").write_text(nml(rows), "utf-8")
        (music / "Recordings").mkdir()
        (tk / "Traktor Settings.tsi").write_text(
            '<?xml version="1.0" encoding="UTF-8" standalone="no" ?>\n<NIXML><TraktorSettings>'
            f'<Entry Name="Browser.Dir.Loops" Type="3" Value={quoteattr(settings_path(music / "Samples"))}></Entry>'
            f'<Entry Name="Browser.Dir.Recordings" Type="3" Value={quoteattr(settings_path(music / "Recordings"))}></Entry>'
            "</TraktorSettings></NIXML>\n", "utf-8")
    return rows


def tone(path: Path, freq: float, seconds: float = 12.0) -> None:
    """A quiet mono 16-bit sine with a kick-like pulse at 125 BPM (22,050 Hz)."""
    import math
    import struct
    import wave
    rate = 22050
    beat = rate * 60 // 125
    with wave.open(str(path), "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(rate)
        frames = bytearray()
        for i in range(int(rate * seconds)):
            k = i % beat
            v = 0.15 * math.sin(2 * math.pi * freq * i / rate) + (0.5 * math.exp(-k / 900) * math.sin(2 * math.pi * 55 * k / rate))
            frames += struct.pack("<h", int(v * 20000))
        w.writeframes(bytes(frames))


def rekordbox_master(state: Path, rows: list) -> None:
    """master.db with these tracks (SQLCipher, Rekordbox's key) and Rekordbox chosen in settings.json, written by
    crates/app/tests/ux_master.rs."""
    files = state / "rekordbox-files.txt"
    files.write_text("\n".join(r["path"] for r in rows) + "\n", "utf-8")
    env = {**os.environ, "UX_MASTER_STATE": str(state), "UX_MASTER_FILES": str(files)}
    ff = ROOT / "target/ffmpeg-8.1"
    if ff.is_dir():
        env.setdefault("FFMPEG_DIR", str(ff))
    if sys.platform == "darwin":
        env.setdefault("DYLD_LIBRARY_PATH", str(ROOT / "target/release"))
    cmd = ["cargo", "test", "--release", "-q", "-p", "app", "--features", "tf,stand-in", "--test", "ux_master", "--",
           "--ignored", "--nocapture"]
    print("  building and running crates/app/tests/ux_master.rs (the first time takes a few minutes)…", flush=True)
    r = subprocess.run(cmd, cwd=ROOT, env=env)
    if r.returncode:
        raise SystemExit("ux_master failed: see above")
    files.unlink()


def copy_collection(state: Path, data_src: Path, traktor_src: Path) -> None:
    """A scratch copy of a real library: data folder (models linked, backups left out) and Traktor's collection and
    settings. The originals are only read."""
    home, data = state / "home", state / "data"
    home.mkdir(parents=True)
    skip = {"models", "deck-audio", "app-backups"}
    data.mkdir()
    for p in data_src.iterdir():
        if p.name in skip or "backups" in p.name or ".before-" in p.name:
            continue
        (shutil.copytree if p.is_dir() else shutil.copy2)(p, data / p.name)
    if (data_src / "models").is_dir():
        (data / "models").symlink_to((data_src / "models").resolve(), target_is_directory=True)
    tk = traktor_dir(home)
    tk.mkdir(parents=True)
    for f in ["collection.nml", "Traktor Settings.tsi"]:
        if (traktor_src / f).is_file():
            shutil.copy2(traktor_src / f, tk / f)


def make(a) -> None:
    out = a.dir
    if out.exists() and any(out.iterdir()):
        if not a.replace:
            raise SystemExit(f"{out} isn't empty: pass --replace to make it again")
        shutil.rmtree(out)
    out.mkdir(parents=True, exist_ok=True)
    t = time.time()
    for d in ["home", "data"]:
        (out / "fresh" / d).mkdir(parents=True)
    print("fresh: nothing downloaded or scanned")
    make_library(out / "small", 20, 20, {}, audio=True)
    print("small: 20 tracks, Simple")
    make_library(out / "big", 5000, 5000, {"mode": "full"})
    print("big: 5,000 tracks, Full")
    rows = make_library(out / "rekordbox", 20, 20, {"mode": "full"}, traktor=False, audio=True)
    rekordbox_master(out / "rekordbox", rows)
    print("rekordbox: the 20 tracks with Rekordbox as the DJ app")
    if a.copy_data:
        copy_collection(out / "collection", a.copy_data.expanduser(), a.copy_traktor.expanduser())
        print("collection: a copy of", a.copy_data)
    if a.models:
        for st in ["small", "big", "rekordbox"]:
            (out / st / "data" / "models").symlink_to(a.models.expanduser().resolve(), target_is_directory=True)
        print("small, big, rekordbox: models linked from", a.models)
    print(f"made in {time.time() - t:.0f} s: {out}")


# ---------- running the page ----------

def binary() -> Path:
    exe = ROOT / "target/release" / ("dj-track-analyzer.exe" if WINDOWS else "dj-track-analyzer")
    if not exe.is_file():
        raise SystemExit(f"no binary at {exe}: build it (sh scripts/app-build.sh)")
    return exe


def serve(state: Path) -> str:
    """The binary's `web` on a spare port for this state (its own HOME and data folder), stopped when this ends."""
    exe = binary()
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        port = s.getsockname()[1]
    base = f"http://127.0.0.1:{port}"
    home = state / "home"
    env = {**os.environ, "HOME": str(home), "USERPROFILE": str(home), "TRACK_ANALYZER_HOME": str(state / "data")}
    env["DJTA_DOCUMENTS"] = str(home / "Documents")  # Windows says where Documents is whatever USERPROFILE says
    env.pop("DJTA_STAND_IN", None)
    # the checkout's TensorFlow (app-build.sh's target/tf-*), so a state with models counts as set up; fresh has none
    tf = next((d / n for d in sorted((ROOT / "target").glob("tf-*"))
               for n in ["libtensorflow.dylib", "libtensorflow.so.2", "libtensorflow.so", "tensorflow.dll"]
               if (d / n).is_file()), None)
    if tf and "TRACK_ANALYZER_TENSORFLOW" not in env:
        env["TRACK_ANALYZER_TENSORFLOW"] = str(tf)
    if sys.platform == "darwin":
        env["DYLD_LIBRARY_PATH"] = str(exe.parent)
    log = open(state / "web.log", "w")
    server = subprocess.Popen([str(exe), "web", "--host", "127.0.0.1", "--port", str(port), "--no-open"], env=env,
                              cwd=ROOT, stdout=log, stderr=subprocess.STDOUT)
    atexit.register(server.terminate)
    for _ in range(150):
        try:
            urllib.request.urlopen(base + "/api/jobs", timeout=1)
            return base
        except OSError:
            if server.poll() is not None:
                raise SystemExit(f"the app stopped: see {state / 'web.log'}")
            time.sleep(0.1)
    raise SystemExit("the app didn't start")


def tools() -> tuple:
    chrome = next((p for p in [os.environ.get("CHROME", ""), "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
                               "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
                               shutil.which("chromium") or "", shutil.which("google-chrome") or "",
                               r"C:\Program Files\Google\Chrome\Application\chrome.exe"] if p and Path(p).exists()), None)
    node = shutil.which("node")
    if not chrome or not node:
        raise SystemExit("needs Chrome/Brave/Chromium (or CHROME=path) and node 22+")
    return node, chrome


def states_in(d: Path, want: list) -> list:
    have = [s for s in STATES if (d / s / "data").is_dir()]
    if not have:
        raise SystemExit(f"no states in {d}: python3 scripts/ux.py make {d}")
    return [s for s in (want or have) if s in have]


def shots(a) -> None:
    node, chrome = tools()
    for st in states_in(a.dir, a.state):
        base = serve(a.dir / st)
        args = [node, str(HERE / "ux.mjs"), "shots", chrome, base, str(a.out), "--state", st]
        for k in ["tab", "width", "theme"]:
            for v in getattr(a, k) or []:
                args += ["--" + k, str(v)]
        subprocess.run(args, check=True, timeout=3600)


def about(state: Path) -> dict:
    """The state's track count and the page's mode (webjobs.rs page_mode)."""
    data = state / "data"
    n = 0
    if (data / "collection.db").is_file():
        con = sqlite3.connect(f"file:{data / 'collection.db'}?mode=ro", uri=True)
        n = con.execute("SELECT count(*) FROM tracks WHERE type='track'").fetchone()[0]
        con.close()
    try:
        mode = json.loads((data / "settings.json").read_text("utf-8")).get("mode")
    except (OSError, ValueError):
        mode = None
    if mode not in ("simple", "full"):
        mode = "full" if (data / "cache.db").exists() else "simple"
    return {"tracks": n, "mode": mode}


BUDGETS = {"tab": 300, "first_rows": 500, "keystroke": 50}  # ms (docs/UX.md, S1)


def budget(a) -> None:
    node, chrome = tools()
    missed, report = [], {}
    for st in states_in(a.dir, a.state or BUDGET_STATES):
        base = serve(a.dir / st)
        r = subprocess.run([node, str(HERE / "ux.mjs"), "budget", chrome, base, "--runs", str(a.runs)],
                           check=True, timeout=1800, capture_output=True, text=True)
        sys.stderr.write(r.stderr)
        m = {**json.loads(r.stdout), **about(a.dir / st)}
        report[st] = m
        print(f"\n== {st} ({m['tracks']} tracks, {m['mode']}): median of {a.runs} runs, ms (worst)")
        print(f"  {'':10} {'switch':>13} {'cold load':>13}  slowest API call")
        for tab, v in m["tabs"].items():
            mark = "  MISSED" if v["switch"][0] > BUDGETS["tab"] else ""
            print(f"  {tab:10} {v['switch'][0]:6.0f} ({v['switch'][1]:4.0f}) {v['cold'][0]:6.0f} ({v['cold'][1]:4.0f})  {v['api']}{mark}")
            if mark:
                missed.append(f"{st}: {tab} switch {v['switch'][0]:.0f} ms > {BUDGETS['tab']}")
        fr, ks = m["first_rows"], m["keystroke"]
        rows = f"{fr[0]:.0f} ms ({fr[1]:.0f})" if fr[0] is not None else "no rows (nothing scanned)"
        print(f"  Tracks first rows, cold: {rows}; a search keystroke: {ks[0]:.0f} ms ({ks[1]:.0f})")
        if fr[0] is not None and fr[0] > BUDGETS["first_rows"]:
            missed.append(f"{st}: Tracks first rows {fr[0]:.0f} ms > {BUDGETS['first_rows']}")
        if ks[0] > BUDGETS["keystroke"]:
            missed.append(f"{st}: keystroke {ks[0]:.0f} ms > {BUDGETS['keystroke']}")
    if a.json:
        a.json.write_text(json.dumps(report, indent=1) + "\n", "utf-8")
    print(f"\nbudgets: a tab {BUDGETS['tab']} ms, Tracks' first rows {BUDGETS['first_rows']} ms, a keystroke {BUDGETS['keystroke']} ms")
    print("missed:\n  " + "\n  ".join(missed) if missed else "every budget met")
    sys.exit(1 if missed else 0)


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    m = sub.add_parser("make", help="make the states' folders in DIR")
    m.add_argument("dir", type=Path)
    m.add_argument("--replace", action="store_true", help="remove DIR's contents first")
    m.add_argument("--copy-data", type=Path, help="a real data folder to copy as the 'collection' state")
    m.add_argument("--copy-traktor", type=Path, help="its Traktor folder (collection.nml, Traktor Settings.tsi)")
    m.add_argument("--models", type=Path, help="a downloaded models folder to link into small, big and rekordbox "
                   "(without it their pages say the models aren't downloaded)")
    s = sub.add_parser("shots", help="take the shot list's screenshots (scripts/ux_shots.json)")
    s.add_argument("dir", type=Path)
    s.add_argument("out", type=Path)
    s.add_argument("--state", action="append", choices=STATES)
    s.add_argument("--tab", action="append", help="a shot list tab (repeatable)")
    s.add_argument("--width", action="append", type=int)
    s.add_argument("--theme", action="append", choices=["light", "dark"])
    b = sub.add_parser("budget", help="measure the speed budgets (exit 1 when one is missed)")
    b.add_argument("dir", type=Path)
    b.add_argument("--state", action="append", choices=STATES, help=f"default: {', '.join(BUDGET_STATES)}")
    b.add_argument("--runs", type=int, default=3)
    b.add_argument("--json", type=Path, help="also save the numbers here")
    a = ap.parse_args()
    if a.cmd == "make" and bool(a.copy_data) != bool(a.copy_traktor):
        ap.error("--copy-data and --copy-traktor go together")
    a.dir = a.dir.expanduser().resolve()  # the tracks' paths, and cargo runs ux_master in crates/app
    {"make": make, "shots": shots, "budget": budget}[a.cmd](a)


if __name__ == "__main__":
    main()
