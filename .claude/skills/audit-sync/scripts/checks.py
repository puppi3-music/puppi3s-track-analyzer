"""Live checks of the Traktor and Rekordbox side (reads, sync, copy, tempo view, undo) on COPIES of the real libraries.

  .venv/bin/python .claude/skills/audit-sync/scripts/checks.py               everything
  .venv/bin/python .claude/skills/audit-sync/scripts/checks.py read match    only some (read, match, backups write nothing)
  ... --app traktor | rekordbox      one DJ app        ... --keep      leave the copies for a closer look

Checks: read, match, roundtrip, twice, agree, locks, backups.

How the real libraries stay safe (macOS only, for this reason):
- every case runs on its own clone (cp -c) of collection.nml, the rekordbox folder and data/, in a new temp folder,
  with HOME and TRACK_ANALYZER_HOME both pointing there;
- the binary runs under sandbox-exec, which refuses every file write outside that folder and every outgoing
  connection (Lexicon's local API too); the script stops if the sandbox doesn't hold;
- the real files are hashed before and after.
Both libraries are also read here without the app (XML, SQLCipher, ANLZ), so a reader bug can't hide itself.
Needs sqlcipher3 (in .venv) and the built binary (sh scripts/app-build.sh).
"""

from __future__ import annotations

import argparse
import atexit
import bisect
import collections
import hashlib
import json
import os
import re
import shutil
import socket
import sqlite3
import struct
import subprocess
import sys
import tempfile
import time
import unicodedata
import urllib.error
import urllib.parse
import urllib.request
import xml.etree.ElementTree as ET
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
DATA = Path(os.environ.get("TRACK_ANALYZER_HOME") or ROOT / "data").expanduser()
EXE = ROOT / "target/release/dj-track-analyzer"
APPS = ("traktor", "rekordbox")
OURS = "(Track Analyzer)"  # every playlist folder the app writes has this in its name
SAMPLE = 40  # tracks whose cues are compared with the page's
OWN = "own_cues"
VIEW = "tempo-loaded.json"  # in the data folder while a tempo view is loaded
FOUND: list[str] = []
T0 = time.time()


def say(kind: str, check: str, text: str) -> None:
    """One result line: ok, info, skip or FINDING."""
    if kind == "FINDING":
        FOUND.append(f"{check}: {text}")
    print(f"[{time.time() - T0:5.0f}s] {kind:<8}{check:<24}{text}", flush=True)


def step(text: str) -> None:
    print(f"[{time.time() - T0:5.0f}s] ...     {text}", flush=True)


def nfc(s: str) -> str:
    return unicodedata.normalize("NFC", s)


def sha(p: Path) -> str:
    return hashlib.sha1(p.read_bytes()).hexdigest() if p.is_file() else "-"


def some(items, n: int = 3) -> str:
    items = list(items)
    return "; ".join(str(x) for x in items[:n]) + (f"; … {len(items) - n} more" if len(items) > n else "")


# ---- the real libraries ---------------------------------------------------------------------------------------------

def settings() -> dict:
    f = DATA / "settings.json"
    return json.loads(f.read_text()) if f.is_file() else {}


def real_nml() -> Path | None:
    """The collection chosen in Setup, else the newest Traktor folder's (as the app finds it)."""
    c = settings().get("traktor_collection")
    if c:
        return Path(c) if Path(c).is_file() else None
    found = []
    for p in (Path.home() / "Documents/Native Instruments").glob("Traktor*/collection.nml"):
        v = re.search(r"(\d+(?:\.\d+)*)", p.parent.name)
        found.append(([int(x) for x in v[1].split(".")] if v else [0], p))
    return max(found)[1] if found else None


def real_db() -> Path | None:
    c = settings().get("rekordbox_database")
    p = Path(c) if c else Path.home() / "Library/Pioneer/rekordbox/master.db"
    return p if p.is_file() else None


def running(app: str) -> bool:
    name = "Traktor" if app == "traktor" else "rekordbox"
    out = subprocess.run(["ps", "-axo", "comm="], capture_output=True, text=True).stdout
    return any(Path(x).name.startswith(name) for x in out.splitlines())


def fingerprint() -> dict[str, str]:
    """Hashes of what this must never change (share/ by its files' sizes and times: hundreds of MB)."""
    files = [DATA / "collection.db", DATA / "settings.json"]
    out = {}
    if n := real_nml():
        files += [n, *n.parent.glob("*.tsi")]
    if d := real_db():
        files += [d, d.with_name("masterPlaylists6.xml")]
        share = sorted((str(p), p.stat().st_size, p.stat().st_mtime) for p in (d.parent / "share").rglob("*") if p.is_file())
        out[str(d.parent / "share")] = hashlib.sha1(repr(share).encode()).hexdigest()
    return out | {str(f): sha(f) for f in files}


# ---- a case: its own copy of everything -------------------------------------------------------------------------------

class Lab:
    root: Path = Path()
    n = 0

    @classmethod
    def start(cls, keep: bool) -> None:
        cls.root = Path(tempfile.mkdtemp(prefix="audit-sync-")).resolve()  # /private/…: the sandbox wants the real path
        if keep:
            atexit.register(lambda: print(f"Copies kept in {cls.root}", flush=True))
        else:
            atexit.register(shutil.rmtree, cls.root, ignore_errors=True)
        outside = Path(tempfile.gettempdir()).resolve() / f"{cls.root.name}-outside"
        inside = cls.root / "inside"
        for f in (inside, outside):
            subprocess.run(["sandbox-exec", "-p", cls.profile(), "/usr/bin/touch", str(f)], capture_output=True)
        if outside.exists() or not inside.exists():
            outside.unlink(missing_ok=True)
            raise SystemExit("sandbox-exec doesn't confine writes here: stopping, nothing was run")

    @classmethod
    def profile(cls) -> str:
        return ('(version 1)(allow default)(deny file-write*)(deny network-outbound)'
                '(deny process-exec (literal "/usr/bin/open") (literal "/usr/bin/osascript"))'
                f'(allow file-write* (subpath "{cls.root}") (literal "/dev/null") (literal "/dev/tty"))')

    def __init__(self, app: str, normal: bool = False) -> None:
        """A copy of both libraries and the data folder. `normal`: when a tempo view is loaded for real, the copy is
        switched back first (the write checks need the normal library; the app refuses most writes under a view)."""
        Lab.n += 1
        self.app = app
        self.dir = Lab.root / f"case-{Lab.n}"
        self.home, self.data = self.dir / "home", self.dir / "data"
        (self.dir / "tmp").mkdir(parents=True)
        self.data.mkdir()
        self.nml = self.db = None
        if n := real_nml():
            to = self.home / "Documents/Native Instruments" / (n.parent.name if n.parent.name.startswith("Traktor") else "Traktor 4.0.0")
            to.mkdir(parents=True)
            clone(n, to / "collection.nml")
            for t in n.parent.glob("*.tsi"):
                clone(t, to / t.name)
            self.nml = to / "collection.nml"
        if d := real_db():
            to = self.home / "Library/Pioneer/rekordbox"
            to.parent.mkdir(parents=True)
            clone(d.parent, to)
            self.db = to / "master.db"
        self.sides = {p.name for p in self.db.parent.glob("master.db-*")} if self.db else set()
        for p in DATA.iterdir():
            # no backups and no undo records: they name the real files
            if ".before-" in p.name or p.name.endswith(("-backups", "-last.json", "-last-written.json")) or p.name in (
                    "art", "deck-audio", "jobs", "logs", "history.json"):
                continue
            clone(p, self.data / p.name)
        s = {k: v for k, v in settings().items() if k not in ("traktor_collection", "rekordbox_database")}
        (self.data / "settings.json").write_text(json.dumps(s | {"dj_app": app}))
        self.server = None
        if normal and (self.data / VIEW).is_file():
            self.to_normal(s)

    def to_normal(self, s: dict) -> None:
        """The copy switched back to normal, as the page's Switch back does (`tempo native`, in the DJ app the view is
        loaded in). Only the copy changes: the real library keeps its view."""
        in_app = json.loads((self.data / VIEW).read_text()).get("app") or "traktor"
        if in_app == "traktor" and not self.nml:
            raise SystemExit("a tempo view is loaded in a Traktor collection that isn't on this Mac: switch back to normal first")
        (self.data / "settings.json").write_text(json.dumps(s | {"dj_app": in_app}))
        # --nml: the view's record names the real collection, and the copy's is the one to switch back
        code, _, said = self.run("tempo", "native", *(["--nml", str(self.nml)] if in_app == "traktor" else []))
        (self.data / "settings.json").write_text(json.dumps(s | {"dj_app": self.app}))
        if code or (self.data / VIEW).exists():
            raise SystemExit(f"the copy couldn't be switched back to normal (exit {code}): {said[-400:]}")

    @property
    def lib(self) -> Path:
        return self.nml if self.app == "traktor" else self.db

    def command(self, args: list[str]) -> tuple[list[str], dict]:
        env = {k: v for k, v in os.environ.items() if not k.startswith(("TRACK_ANALYZER", "DJTA"))}
        env |= {"HOME": str(self.home), "TRACK_ANALYZER_HOME": str(self.data), "TMPDIR": str(self.dir / "tmp")}
        # env(1) sets DYLD_… again: macOS takes it away from a system binary such as sandbox-exec
        return (["sandbox-exec", "-p", self.profile(), "/usr/bin/env", f"DYLD_LIBRARY_PATH={EXE.parent}", str(EXE), *args], env)

    def run(self, *args: str) -> tuple[int, dict | None, str]:
        """(exit code, the JSON on stdout or None, everything it said)."""
        cmd, env = self.command(list(args))
        r = subprocess.run(cmd, env=env, capture_output=True, text=True, cwd=self.dir, timeout=600)
        i = r.stdout.find("{")
        try:
            j = json.loads(r.stdout[i:]) if i >= 0 else None
        except ValueError:
            j = None
        if "Operation not permitted" in r.stderr or "os error 1)" in r.stderr + r.stdout:
            say("FINDING", "sandbox", f"`{' '.join(args)}` tried to write outside its own folders: {(r.stderr or r.stdout)[-300:]}")
        return r.returncode, j, r.stderr + r.stdout

    def web(self):
        """A caller for this case's page: web(path) GETs, web(path, body) POSTs."""
        if self.server is None:
            with socket.socket() as s:
                s.bind(("127.0.0.1", 0))
                port = s.getsockname()[1]
            self.base = f"http://127.0.0.1:{port}"
            cmd, env = self.command(["web", "--host", "127.0.0.1", "--port", str(port), "--no-open"])
            self.server = subprocess.Popen(cmd, env=env, cwd=self.dir, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            atexit.register(self.stop)
            for _ in range(100):
                try:
                    urllib.request.urlopen(self.base + "/api/jobs", timeout=1).read()
                    break
                except OSError:
                    time.sleep(0.1)
            else:
                raise SystemExit("the app's page didn't start on the copy")

        def call(path: str, body: dict | None = None):
            req = urllib.request.Request(self.base + path, json.dumps(body).encode() if body is not None else None,
                                         {"Content-Type": "application/json", "Origin": self.base} if body is not None else {})
            try:
                return json.load(urllib.request.urlopen(req, timeout=120))
            except urllib.error.HTTPError as e:
                return {"error": e.read().decode(errors="replace")[:300], "status": e.code}
        return call

    def stop(self) -> None:
        if self.server and self.server.poll() is None:
            self.server.terminate()
            self.server.wait(20)
        self.server = None

    def state(self) -> dict[str, str]:
        """Hashes of every library file a write may touch, of both apps."""
        files = [self.nml] if self.nml else []
        if self.db:
            files += [self.db, self.db.with_name("masterPlaylists6.xml")]
            files += [p for p in (self.db.parent / "share").rglob("*") if p.suffix in (".DAT", ".EXT", ".2EX")]
        return {str(f.relative_to(self.home)): sha(f) for f in files}

    def backups(self) -> set[str]:
        here = self.nml.parent.glob("collection.nml.before-*") if self.app == "traktor" else (self.data / "rekordbox-backups").glob("*")
        return {p.name for p in here if not p.name.endswith("-sha1")}

    def side_files(self) -> list[str]:
        """master.db's -wal and -shm that a command left (the ones Rekordbox itself left in the real folder come with the copy)."""
        return [p.name for p in self.db.parent.glob("master.db-*") if p.name not in self.sides] if self.db else []


def clone(a: Path, b: Path) -> None:
    subprocess.run(["cp", "-cR", str(a), str(b)], check=True)


# ---- reading both libraries without the app ---------------------------------------------------------------------------

COLOURS = ("Red", "Orange", "Yellow", "Green", "Blue", "Violet", "Magenta")
RB_COLOUR = {1: 7, 2: 1, 3: 2, 4: 3, 5: 4, 6: 5, 7: 5, 8: 6}  # Rekordbox's ColorID on Traktor's 1-7
RB_SLOT = {k: i for i, k in enumerate((1, 2, 3, 5, 6, 7, 8, 9))}
NAMES = {n: i for i, ns in enumerate(("c b#", "c# db", "d", "d# eb", "e fb", "f e#", "f# gb", "g", "g# ab", "a", "a# bb", "b cb"))
         for n in ns.split()}


def camelot(semitone: int, minor: bool) -> str:
    return f"{((5 if minor else 8) + 7 * semitone - 1) % 12 + 1}{'A' if minor else 'B'}"


def key_text(s: str) -> str | None:
    """Rekordbox's key name (Camelot, Open Key or musical) as Camelot."""
    s = s.strip()
    if m := re.fullmatch(r"(\d{1,2})([AaBb])", s):
        return f"{int(m[1])}{m[2].upper()}"
    if m := re.fullmatch(r"(\d{1,2})([MmDd])", s):
        return f"{(int(m[1]) + 6) % 12 + 1}{'A' if m[2] in 'Mm' else 'B'}"
    if m := re.fullmatch(r"([A-Ga-g][#b♯♭]?)\s*(m|min|minor|maj|major)?", s):
        n = NAMES.get(m[1].lower().replace("♯", "#").replace("♭", "b"))
        return None if n is None else camelot(n, (m[2] or "").startswith("mi") or m[2] == "m")
    return None


def tk_path(e) -> str:
    loc = e.find("LOCATION")
    rel = loc.get("DIR", "").replace("/:", "/") + loc.get("FILE", "")
    other = f"/Volumes/{loc.get('VOLUME')}{rel}"
    return nfc(rel if os.path.exists(rel) or not os.path.exists(other) else other)


def read_tk(nml: Path) -> tuple[dict, dict, object]:
    """({path: track}, {playlist: [paths]}, the XML) of a collection.nml."""
    root = ET.parse(nml).getroot()
    out, dup = {}, 0
    by_key = {}
    for e in root.find("COLLECTION").findall("ENTRY"):
        loc = e.find("LOCATION")
        if loc is None:
            continue
        p = tk_path(e)
        by_key[f"{loc.get('VOLUME', '')}{loc.get('DIR', '')}{loc.get('FILE', '')}"] = p
        info = e.find("INFO") if e.find("INFO") is not None else {}
        k = e.find("MUSICAL_KEY")
        k = int(k.get("VALUE", -1)) if k is not None else -1
        bpm = e.find("TEMPO")
        cues, marks, grid = [], [], None
        for c in e.findall("CUE_V2"):
            ms, hot = float(c.get("START", 0)), int(c.get("HOTCUE", -1))
            if c.get("TYPE") == "4":
                if grid is None:
                    g = c.find("GRID")
                    grid = (float((g if g is not None else bpm).get("BPM", 0)), ms)
                if hot < 0:
                    continue  # the grid's own marker
            (marks if c.get("TYPE") in ("1", "2", "3") else cues).append(
                (hot, ms, float(c.get("LEN", 0)) if c.get("TYPE") == "5" else 0.0, c.get("NAME", "")))
        dup += p in out
        out[p] = {"title": e.get("TITLE", ""), "artist": e.get("ARTIST", ""), "genre": info.get("GENRE", ""), "comment": info.get("COMMENT", ""),
                  "colour": int(info.get("COLOR", 0)), "stars": round(int(info.get("RANKING", 0)) / 51),
                  "key": camelot(k % 12, k >= 12) if 0 <= k < 24 else None, "bpm": float(bpm.get("BPM", 0)) if bpm is not None else 0.0,
                  "cues": sorted(cues), "marks": marks, "grid": grid, "rate": None}
    lists = {}

    def walk(node, at: str) -> None:
        for n in node.findall("NODE"):
            name = f"{at}/{n.get('NAME')}" if at else n.get("NAME", "")
            name = "" if name == "$ROOT" else name
            if n.get("TYPE") == "FOLDER":
                walk(n.find("SUBNODES"), name)
            elif n.get("TYPE") == "PLAYLIST":
                keys = [x.find("PRIMARYKEY").get("KEY", "") for x in n.find("PLAYLIST").findall("ENTRY") if x.find("PRIMARYKEY") is not None]
                lists[name] = [by_key.get(x, "?" + x) for x in keys]
            else:
                lists[name] = [ET.tostring(n, encoding="unicode").strip()]
    walk(root.find("PLAYLISTS"), "")
    return out, lists, (root, dup)


_MAGIC = b"513ge593d49928d46ggb9ggc9d8e:4254c85:f8e426eg8b92843b2gg547195:8"  # crates/library/src/rekordbox.rs key()


def rb_open(db: Path):
    import sqlcipher3
    c = sqlcipher3.connect(str(db))
    c.execute("PRAGMA key='%s'" % "".join(chr(b - 1) for b in _MAGIC))
    c.execute("PRAGMA query_only=ON")
    c.row_factory = sqlcipher3.Row
    return c


def beats(dat: Path) -> list[tuple[int, float, int]]:
    """An ANLZ .DAT's PQTZ: (beat in bar, BPM, ms) per beat."""
    if not dat.is_file():
        return []
    d, i = dat.read_bytes(), 28
    while i + 12 <= len(d):
        n = struct.unpack(">I", d[i + 8:i + 12])[0]
        if d[i:i + 4] == b"PQTZ":
            k = struct.unpack(">I", d[i + 20:i + 24])[0]
            return [(b, t / 100, ms) for b, t, ms in struct.iter_unpack(">HHI", d[i + 24:i + 24 + 8 * k])]
        i += max(n, 12)
    return []


def read_rb(db: Path) -> tuple[dict, dict, object]:
    """The same from a master.db; cue and grid times moved onto Traktor's timeline (an MP3's are one frame early)."""
    c = rb_open(db)
    live = lambda t: c.execute(f"SELECT * FROM {t} WHERE coalesce(rb_local_deleted, 0) = 0").fetchall()
    genre = {r["ID"]: r["Name"] for r in live("djmdGenre")}
    keys = {r["ID"]: r["ScaleName"] for r in live("djmdKey")}
    artist = {r["ID"]: r["Name"] for r in live("djmdArtist")}
    out, ids, dup, unread = {}, {}, 0, collections.Counter()
    for r in live("djmdContent"):
        p = nfc(r["FolderPath"] or "")
        sh = 1152000 / (r["SampleRate"] or 44100) if p.lower().endswith(".mp3") else 0.0
        a = (r["AnalysisDataPath"] or "").lstrip("/")
        bs = beats(db.parent / "share" / a) if a else []
        one = next((b for b in bs if b[0] == 1), None)
        name = keys.get(r["KeyID"])
        if name and key_text(name) is None:
            unread[name] += 1
        dup += p in out
        ids[r["ID"]] = p
        out[p] = {"title": r["Title"] or "", "artist": artist.get(r["ArtistID"], ""), "genre": genre.get(r["GenreID"], "") or "",
                  "comment": r["Commnt"] or "", "colour": RB_COLOUR.get(int(r["ColorID"] or 0), 0), "stars": r["Rating"] or 0,
                  "key": key_text(name) if name else None, "bpm": (r["BPM"] or 0) / 100, "cues": [], "marks": [],
                  "grid": (one[1], one[2] + sh) if one else None, "rate": sh, "steady": len({b[1] for b in bs}) <= 1}
    for r in live("djmdCue"):
        p = ids.get(r["ContentID"])
        if p is None or r["InMsec"] is None:
            continue
        ln = r["OutMsec"] - r["InMsec"] if (r["OutMsec"] or -1) > r["InMsec"] else 0
        out[p]["cues"].append((RB_SLOT.get(r["Kind"], -1), r["InMsec"] + out[p]["rate"], float(ln), r["Comment"] or ""))
    for t in out.values():
        t["cues"].sort()
    nodes = {r["ID"]: r for r in live("djmdPlaylist")}

    def name_of(i) -> str:
        n, seen = [], set()
        while i in nodes and i not in seen:
            seen.add(i)
            n.append(nodes[i]["Name"] or "")
            i = nodes[i]["ParentID"]
        return "/".join(reversed(n))
    lists = {name_of(i): [r["SmartList"] or ""] if r["Attribute"] == 4 else [] for i, r in nodes.items() if r["Attribute"] != 1}
    for r in sorted(live("djmdSongPlaylist"), key=lambda r: r["TrackNo"] or 0):
        if r["PlaylistID"] in nodes and nodes[r["PlaylistID"]]["Attribute"] == 0:
            lists[name_of(r["PlaylistID"])].append(ids.get(r["ContentID"], f"?{r['ContentID']}"))
    c.close()
    return out, lists, (unread, dup)


def read(lab: Lab, app: str | None = None):
    app = app or lab.app
    return read_tk(lab.nml) if app == "traktor" else read_rb(lab.db)


# ---- what a write changed, down to the attribute / column -------------------------------------------------------------

def raw(lab: Lab) -> dict:
    """{(kind, row): {attribute: value}} of the whole library, so nothing a write touches goes unseen."""
    out = {}
    if lab.app == "traktor":
        root = ET.parse(lab.nml).getroot()
        for e in root.find("COLLECTION").findall("ENTRY"):
            p = tk_path(e) if e.find("LOCATION") is not None else "?"
            row = {f"ENTRY.{k}": v for k, v in e.attrib.items()}
            cues = []
            for x in e:
                if x.tag == "CUE_V2":
                    cues.append(ET.tostring(x, encoding="unicode").strip())
                else:
                    row |= {f"{x.tag}.{k}": v for k, v in x.attrib.items()}
            out["track", p] = row | {"CUE_V2": sorted(cues)}
        for i, x in enumerate(root):
            if x.tag not in ("COLLECTION", "PLAYLISTS"):
                out["nml", f"{x.tag} {i}"] = {"xml": ET.tostring(x, encoding="unicode").strip()}
        for n, files in read_tk(lab.nml)[1].items():
            out["playlist", n] = {"tracks": files}
        return out
    c = rb_open(lab.db)
    for (t,) in c.execute("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'").fetchall():
        for r in c.execute(f'SELECT rowid AS _rowid_, * FROM "{t}"').fetchall():
            row = dict(r)
            rid = row.pop("_rowid_")
            out[t, str(row.get("ID") or row.get("registry_id") or rid)] = row
    c.close()
    return out


def delta(a: dict, b: dict) -> collections.Counter:
    """{kind.attribute: rows changed}, plus kind +added and kind -gone."""
    n = collections.Counter()
    for k in a.keys() | b.keys():
        if k not in a:
            n[f"{k[0]} +added"] += 1
        elif k not in b:
            n[f"{k[0]} -gone"] += 1
        elif a[k] != b[k]:
            for f in a[k].keys() | b[k].keys():
                if a[k].get(f) != b[k].get(f):
                    n[f"{k[0]}.{f}"] += 1
    return n


# What a sync, copy or tempo view may change (`harm` checks each cue, and that only
# the app's own playlists change). Anything else in `delta` is a finding: look at why before adding it here.
MAY = re.compile(r"""track\.(ENTRY\.MODIFIED_(DATE|TIME)|INFO\.(GENRE|COMMENT|COLOR|FILESIZE|FLAGS)|CUE_V2)
    |djmdContent\.(GenreID|ColorID|Commnt|BPM|updated_at|usn|rb_local_usn|rb_data_status|rb_local_data_status|CueUpdated|AnalysisUpdated|TrackInfoUpdated)
    |playlist(\ \+added|\ -gone|\.tracks)
    |track\ \+added|(djmdContent|djmdArtist|djmdAlbum|djmdKey|djmdCue|djmdGenre|contentCue|djmdPlaylist|djmdSongPlaylist)\ \+added
    |(djmdCue|djmdPlaylist|contentCue)\.(updated_at|usn|rb_local_usn|Cues|rb_cue_count|Seq|InMsec|OutMsec|Kind|CueMicrosec)
    |(djmdPlaylist|djmdSongPlaylist)\ -gone
    |agentRegistry\.(int_1|updated_at|str_1|date_1)""", re.X)


KEY_AT = re.compile(r"INFO\.KEY|MUSICAL_KEY\.VALUE|KeyID")  # a track's key: may change only where one was chosen on the copy


def keys_chosen(a: dict, b: dict, paths) -> collections.Counter:
    """`delta`'s key fields on the tracks in `paths` (a key chosen on the copy): they may change there, nowhere else."""
    n = collections.Counter()
    for k in a.keys() & b.keys():
        p = k[1] if k[0] == "track" else nfc(a[k].get("FolderPath") or "") if k[0] == "djmdContent" else None
        if p in paths:
            n.update(f"{k[0]}.{f}" for f in a[k].keys() | b[k].keys() if KEY_AT.fullmatch(f) and a[k].get(f) != b[k].get(f))
    return n


SHIFT = 12.0  # ms the seeded grid fixes move


def as_approved(a: dict, b: dict, plan: str) -> bool:
    """A seeded track's cues after the sync: exactly what was approved (slots may renumber: a new cue goes in time order)."""
    # a move takes the hot cue only: a memory cue on the same spot (Lexicon writes both) stays, and must
    x, y = (sorted(c[1] for c in t["cues"] + t["marks"] if c[0] >= 0 or plan == "grid") for t in (a, b))
    if plan != "grid" and [c for c in a["cues"] if c[0] < 0] != [c for c in b["cues"] if c[0] < 0]:
        return False
    here = lambda ms, into: any(abs(ms - o) <= 1 for o in into)
    if plan == "grid":
        return len(x) == len(y) and all(here(ms + SHIFT, y) for ms in x)
    lost, new = [ms for ms in x if not here(ms, y)], [ms for ms in y if not here(ms, x)]
    return (len(lost), len(new)) == {"add": (0, 1), "move": (1, 1)}[plan]


def harm(was, now, moved: dict[str, str], copy: bool) -> list[str]:
    """What a write took from the user: tracks, cues, colours, stars, their own comment text, their own playlists."""
    bad = []
    strip = lambda s: re.sub(r"\s*(?:[|·;,-]\s*)?Hype \d+\s*", " ", s).strip()
    for p, a in was[0].items():
        b = now[0].get(p)
        if b is None:
            bad.append(f"track gone: {Path(p).name}")
            continue
        for f in ("title", "artist", "stars", "key"):
            if f == "key" and moved.get(p, "").startswith("key:"):  # chosen on the copy: c_roundtrip checks it went in
                continue
            if a[f] != b[f]:
                bad.append(f"{f} changed: {Path(p).name}: {a[f]!r} → {b[f]!r}")
        if strip(a["comment"]) != strip(b["comment"]):
            bad.append(f"your comment text changed: {Path(p).name}: {a['comment']!r} → {b['comment']!r}")
        if a["colour"] and a["colour"] != b["colour"] and not copy:
            bad.append(f"colour changed: {Path(p).name}: {COLOURS[a['colour'] - 1]} → {b['colour'] and COLOURS[b['colour'] - 1]}")
        if p in moved and not moved[p].startswith("key:"):
            if not as_approved(a, b, moved[p]):
                bad.append(f"approved {moved[p]} not written as approved: {Path(p).name}")
        elif lost := [c for c in a["cues"] + a["marks"] if c not in b["cues"] + b["marks"]]:
            bad.append(f"cue gone or moved: {Path(p).name}: {some(lost, 2)}")
    for n, files in was[1].items():
        if OURS not in n and not n.endswith("Track Analyzer stems") and now[1].get(n) != files:  # the Stems step's own playlist
            bad.append(f"your playlist changed: {n} ({len(files)} → {len(now[1].get(n, []))})")
    return bad


# ---- checks -----------------------------------------------------------------------------------------------------------

def apps(arg: str | None, need_both: bool = False) -> list[str]:
    have = [a for a, p in (("traktor", real_nml()), ("rekordbox", real_db())) if p]
    for a in APPS:
        if a not in have and arg in (None, a):
            say("skip", a, "its library isn't on this Mac")
    return [] if need_both and len(have) < 2 else [a for a in have if arg in (None, a)]


def writable(app: str, check: str) -> bool:
    """The app refuses to write while the DJ app runs (and it must: never confirm it closed for it here)."""
    if running(app):
        say("skip", check, f"{app} is running: quit it and run `{check.split()[0]}` again")
        return False
    if (DATA / VIEW).is_file():
        say("info", check, "a tempo view is loaded for real: each copy is switched back to normal first (the real library keeps its view)")
    return True


def c_read(arg) -> None:
    """Each library read without the app, then compared with what the page says of the same tracks."""
    for app in apps(arg):
        lab = Lab(app)
        tracks, lists, (extra, dup) = read(lab)
        n = len(tracks)
        gone = [p for p in tracks if not os.path.isfile(p)]
        say("info", f"read {app}", f"{n} tracks, {len(lists)} playlists, {sum(len(t['cues']) for t in tracks.values())} cues, "
            f"{sum(t['grid'] is not None for t in tracks.values())} with a grid, {sum(t['key'] is None for t in tracks.values())} without a key")
        say("info" if gone else "ok", f"read {app}", f"{len(gone)} files not on disk{': ' + some(map(lambda p: Path(p).name, gone)) if gone else ''}")
        if dup:
            say("info", f"read {app}", f"{dup} tracks listed twice under one path")
        if app == "rekordbox" and extra:
            say("FINDING", f"read {app}", f"key names in no known notation: {dict(extra)}")
        lost = {n: sum(f.startswith("?") for f in fs) for n, fs in lists.items()}
        if any(lost.values()):
            say("info", f"read {app}", f"{sum(lost.values())} playlist entries point at no track ({sum(v > 0 for v in lost.values())} playlists)")
        web = lab.web()
        page = {nfc(t["path"]): t for t in web("/api/tracks")["tracks"]}
        both = [p for p in page if p in tracks]
        bpm = [p for p in both if page[p].get("traktor_bpm") and tracks[p]["bpm"] and abs(page[p]["traktor_bpm"] - tracks[p]["bpm"]) > 0.51]
        key = [p for p in both if page[p].get("traktor_camelot") and tracks[p]["key"] and page[p]["traktor_camelot"] != tracks[p]["key"]]
        for what, bad, f in (("BPM", bpm, "bpm"), ("key", key, "key")):
            pf = {"bpm": "traktor_bpm", "key": "traktor_camelot"}[f]
            # the page shows the last scan's: a few are edits since, many are a misread
            say("ok" if not bad else "FINDING" if len(bad) > len(both) // 20 else "info", f"read {app}",
                f"{what} on the page = the library's on {len(both) - len(bad)}/{len(both)}"
                + (f": {some(f'{Path(p).name} {page[p][pf]} / {tracks[p][f]}' for p in bad)}" if bad else ""))
        hot = {p: [c for c in tracks[p]["cues"]] for p in both}
        bare = [p for p in both if tracks[p]["grid"] is None and hot[p]]
        if bare:
            say("info", f"read {app}", f"{len(bare)} tracks with cues but no beat grid: the page shows no cues for them: {some(Path(p).name for p in bare)}")
        both = [p for p in both if p not in bare]
        count = [p for p in both if (page[p].get("own_cues") or 0) != len(hot[p])]
        twins = sum(len(hot[p]) - len({round(c[1]) for c in hot[p]}) for p in both)
        say("ok" if not count else "FINDING", f"read {app}", f"cue counts on the page = the library's on {len(both) - len(count)}/{len(both)}"
            + (f": {some(f'{Path(p).name} {page[p].get(OWN)} / {len(hot[p])}' for p in count)}" if count else ""))
        if twins:
            say("info", f"read {app}", f"{twins} cues sit on another cue of the same track (hot cue + memory cue): counted twice")
        pick = [p for p in both if hot[p]][:: max(1, len(both) // SAMPLE)]
        bad = []
        for p in pick:
            mine = sorted((c[0], round(c[1])) for c in hot[p])
            theirs = web("/api/cues?path=" + urllib.parse.quote(page[p]["path"]))
            its = sorted((c["hotcue"] if c["hotcue"] is not None else -1, round(c["ms"])) for c in theirs.get("yours", []))
            if len(mine) != len(its) or any(a[0] != b[0] or abs(a[1] - b[1]) > 1 for a, b in zip(mine, its)):
                bad.append(f"{Path(p).name}: {some(mine, 2)} / {theirs.get('error') or some(its, 2)}")
        say("ok" if not bad else "FINDING", f"read {app}", f"cue slots and times = the library's on {len(pick) - len(bad)}/{len(pick)} sampled" + (f": {some(bad)}" if bad else ""))
        lab.stop()
        if app == "rekordbox" and lab.side_files():
            say("FINDING", f"read {app}", f"reading left {lab.side_files()} next to master.db")


def c_match(arg) -> None:
    """Which tracks each side has, and pairs that only differ in spelling."""
    if not apps(arg):
        return
    import sqlite3
    lab = Lab("traktor")
    c = sqlite3.connect(lab.data / "collection.db")
    sides = {"analyzer": {nfc(p) for (p,) in c.execute("SELECT path FROM tracks")}}
    c.close()
    for app in apps(None):
        sides[app] = set(read(lab, app)[0])
    names = list(sides)
    for i, a in enumerate(names):
        for b in names[i + 1:]:
            A, B = sides[a], sides[b]
            only, other = sorted(A - B), sorted(B - A)
            say("info", "match", f"{a} and {b}: {len(A & B)} in both, {len(only)} only in {a}, {len(other)} only in {b}")
            fold = {unicodedata.normalize("NFKC", p).casefold(): p for p in other}
            near = [(p, fold[k]) for p in only if (k := unicodedata.normalize("NFKC", p).casefold()) in fold]
            if near:
                say("FINDING", "match", f"{len(near)} tracks are in both {a} and {b} but spelled differently: {some(near, 2)}")
            at = collections.defaultdict(list)
            for p in other:
                at[Path(p).name.casefold()].append(p)
            moved = [p for p in only if at.get(Path(p).name.casefold())]
            if moved:
                say("info", "match", f"{len(moved)} of them have a file of the same name in another folder (moved?): {some(Path(p).name for p in moved)}")


def key_pick(tracks: dict, page: dict, skip=()) -> tuple[str, str] | None:
    """A track whose key the app and the page agree on, not in `skip`: (its path, the next key round the Camelot wheel)."""
    ok = sorted(p for p, t in tracks.items() if p in page and p not in skip and t.get("key") and os.path.isfile(p)
                and page[p].get("traktor_camelot") == t["key"])
    if not ok:
        return None
    p = ok[len(ok) // 2]
    k = tracks[p]["key"]
    return p, f"{int(k[:-1]) % 12 + 1}{k[-1]}"


def seed(lab: Lab) -> dict[str, str]:
    """Approve one new cue, one moved cue and two grid shifts on the copy's page, and choose another key for one track
    (the keys step: KeyID in Rekordbox), so a sync has every kind of work. {path: "add" / "move" / "grid" / "key:<to>"}"""
    tracks, web = read(lab)[0], lab.web()
    listing = {nfc(t["path"]): t for t in web("/api/tracks")["tracks"]}
    page = {p: t["path"] for p, t in listing.items()}
    ok = [p for p, t in tracks.items() if p in page and t["grid"] and t["grid"][0] > 0 and t.get("steady", True) and os.path.isfile(p)
          and 2 <= len({c[0] for c in t["cues"] if c[0] >= 0}) < 8]
    used, err = {}, []
    for i, p in enumerate(ok[:: max(1, len(ok) // 4)][:4]):
        t, beat = tracks[p], 60000 / tracks[p]["grid"][0]
        if i < 2:
            at = t["grid"][1] + 4 * beat * 9
            hot = next(c for c in t["cues"] if c[0] >= 0)
            plan = {"add": [{"ms": at, "name": "Audit", "type": "cue"}]} if i == 0 else \
                {"move": [{"from_ms": hot[1], "to_ms": hot[1] + 4 * beat, "hotcue": hot[0]}]}
            r = web("/api/cues/approve", {"path": page[p], "plan": plan})
        else:
            r = web("/api/grid/approve", {"path": page[p], "shift_ms": SHIFT})
        if "error" in r:
            err.append(f"{Path(p).name}: {r['error']}")
        else:
            used[p] = ("add", "move", "grid", "grid")[i]
    if pick := key_pick(tracks, listing, used):
        p, to = pick
        r = web("/api/key/decide", {"path": page[p], "key": to})
        if "error" in r:
            err.append(f"{Path(p).name}: {r['error']}")
        else:
            used[p] = f"key:{to}"
    lab.stop()
    if err:
        say("info", f"seed {lab.app}", f"approvals refused on the copy: {some(err)}")
    return used


def approvals(lab: Lab) -> dict[str, list]:
    """The approved cues and grid fixes on the copy, and the cues written before, which a sync puts back if they're gone."""
    con = sqlite3.connect(f"file:{lab.data / 'collection.db'}?mode=ro", uri=True)
    try:
        have = {n for (n,) in con.execute("SELECT name FROM sqlite_master WHERE type='table'")}
        return {t: sorted(con.execute(f"SELECT * FROM {t}").fetchall()) if t in have else []
                for t in ("cue_plan", "grid_plan", "cue_written", "key_plan")}
    finally:
        con.close()


def steps(j: dict | None) -> str:
    return ", ".join(f"{k}{'' if v.get('changed') else ' –'}" for k, v in (j or {}).get("steps", {}).items())


# name: (arguments that write, arguments that preview, arguments that undo, undo is byte for byte, is a copy)
JOBS = {
    "sync": (["sync", "--json"], ["sync", "--dry-run", "--json"], ["sync", "--undo"], True, False),
    "copy": (["sync", "--copy", "--json"], ["sync", "--copy", "--dry-run", "--json"], ["sync", "--copy", "--undo"], True, True),
    "genres": (["traktor", "--genres-from-analysis"], ["traktor", "--genres-from-analysis", "--dry-run"], ["traktor", "--undo"], True, False),
    "set": (["set", "--traktor", "--name", "Audit", "--json"], ["set", "--traktor", "--name", "Audit", "--dry-run", "--json"], ["set", "--remove", "Audit"], False, False),
    "view": (["tempo", "load"], ["tempo", "load", "--dry-run"], ["tempo", "native"], False, False),
    # Traktor only: each entry's MODIFIED back to its file's time where the tags still match
    "restamp": (["traktor", "--restamp"], ["traktor", "--restamp", "--dry-run"], ["traktor", "--undo"], True, False),
    # a key set by hand (the track panel), for one track c_roundtrip picks: `edit <path> --key <key>` (KeyID in Rekordbox)
    "edit": (["edit"], ["edit", "--dry-run"], ["traktor", "--undo"], True, False),
}


def view_bpm() -> str | None:
    v = [p.name[3:] for p in DATA.glob("at-*") if (p / "cache.db").is_file() and (p / "collection.db").is_file()]
    return "145" if "145" in v else v[0] if v else None


def c_roundtrip(arg) -> None:
    """Each kind of write: the preview writes nothing, the write changes only what it may, undo puts it all back."""
    for app in apps(arg):
        if not writable(app, f"roundtrip {app}"):
            continue
        for job, (write, dry, undo, exact, copy) in JOBS.items():
            name = f"roundtrip {app}"
            if copy and len(apps(None)) < 2:
                continue
            if job == "restamp" and app != "traktor":
                continue
            if job == "view":
                if not (bpm := view_bpm()):
                    say("skip", name, "no tempo view has been scanned")
                    continue
                write, dry = write + ["--bpm", bpm, "--force"], dry + ["--bpm", bpm, "--force"]
            step(f"{app}: {job}")
            lab = Lab(app, normal=True)
            moved = seed(lab) if job == "sync" else {}
            if job == "edit":
                web = lab.web()
                listing = {nfc(t["path"]): t for t in web("/api/tracks")["tracks"]}
                lab.stop()
                if not (pick := key_pick(read(lab)[0], listing)):
                    say("skip", name, "edit: no track with the same key in the app and on the page")
                    continue
                moved = {pick[0]: f"key:{pick[1]}"}
                write, dry = ["edit", listing[pick[0]]["path"], "--key", pick[1]], ["edit", listing[pick[0]]["path"], "--key", pick[1], "--dry-run"]
            if job == "restamp":  # a few entries with an old date, as a sync tool's touch leaves them: something to fix
                t, n = lab.nml.read_text(encoding="utf-8"), 0
                def old(m):
                    nonlocal n
                    n += 1
                    return 'MODIFIED_DATE="2020/1/1"' if n <= 5 else m.group(0)
                lab.nml.write_text(re.sub(r'MODIFIED_DATE="[^"]*"', old, t), encoding="utf-8")
            before, was, rows = lab.state(), read(lab), raw(lab)
            mine = approvals(lab) if moved and job == "sync" else None
            code, told, said = lab.run(*dry)
            if lab.state() != before:
                say("FINDING", name, f"{job}: the preview wrote")
                continue
            code, j, said = lab.run(*write)
            if code:
                say("FINDING", name, f"{job}: exit {code}: {said[-300:]}")
                continue
            after = lab.state()
            if after == before:
                say("info", name, f"{job}: nothing to write ({steps(j) or said.strip()[-120:]})")
                continue
            other = [f for f in before if before[f] != after.get(f) and ("collection.nml" in f) != (app == "traktor")]
            if other:
                say("FINDING", name, f"{job}: wrote into the other DJ app's library: {some(other)}")
            keyed = {p: m[4:] for p, m in moved.items() if m.startswith("key:")}
            now_rows = raw(lab)
            d = delta(rows, now_rows)
            odd = {k: n for k, n in (d - keys_chosen(rows, now_rows, keyed)).items() if not MAY.fullmatch(k)}
            for p, to in keyed.items():
                got = read(lab)[0].get(p, {}).get("key")
                say("ok" if got == to else "FINDING", name, f"{job}: the chosen key went in: {Path(p).name} "
                    f"{was[0][p]['key']} → {got}" + ("" if got == to else f" (chose {to})"))
            say("ok" if not odd else "FINDING", name, f"{job} wrote ({steps(j) or 'one step'}); changed "
                + ", ".join(f"{k} {n}" for k, n in d.most_common(9)) + (f"; NOT EXPECTED: {odd}" if odd else ""))
            if job in ("sync", "genres"):  # a genre's Smartlist goes when no file has the genre any more
                now, f = read(lab)[1], f"Genres {OURS}/"
                went = {n.split(f, 1)[1] for n in was[1].keys() - now.keys() if f in n}
                parts = (told or {}).get("steps", {"": told or {}}).values()
                named = {x for p in parts for x in p.get("smartlists_removed", [])}
                say("ok" if went <= named else "FINDING", name, f"{job}: {len(went)} Smartlists went, the preview names {len(went & named)} of them"
                    + (f": {some(sorted(went), 12)}" if went else ""))
            if job != "view":  # the view swaps genres, colours and Hype on purpose
                bad = harm(was, read(lab), moved, copy)
                say("ok" if not bad else "FINDING", name, f"{job}: " + (f"{len(bad)} of your values changed: {some(bad)}" if bad
                    else "your cues, colours, stars, comments and playlists kept"))
            if lab.side_files():
                say("FINDING", name, f"{job}: left {lab.side_files()} next to master.db")
            code, _, said = lab.run(*undo)
            if code:
                say("FINDING", name, f"{job}: undo exit {code}: {said[-300:]}")
                continue
            if mine:
                lost = {t: len([r for r in rs if r not in approvals(lab)[t]]) for t, rs in mine.items()}
                more = {t: len([r for r in rs if r not in mine[t]]) for t, rs in approvals(lab).items()}
                bad = any(lost.values()) or any(more.values())
                say("FINDING" if bad else "ok", name, f"{job}: the approvals after undo: " + (f"lost {lost}, new {more}" if bad
                    else f"all back ({len(mine['cue_plan'])} cues, {len(mine['grid_plan'])} grids)"))
            back = lab.state()
            diff = [f for f in before if before[f] != back.get(f)]
            if not diff:
                say("ok", name, f"{job}: undo is byte for byte")
            elif exact:
                say("FINDING", name, f"{job}: undo left {len(diff)} files different: {some(diff)}")
            else:
                left = delta(rows, raw(lab))
                left = {k: n for k, n in left.items() if not re.search(r"MODIFIED_|updated_at|usn|agentRegistry|djmdGenre \+added|Seq", k)}
                end = read(lab)[1]
                lists = {n for n in was[1].keys() | end.keys() if was[1].get(n) != end.get(n)}
                say("ok" if not left and not lists else "FINDING", name, f"{job}: taken out again"
                    + (f", but left {left or ''} {some(sorted(lists)) if lists else ''}" if left or lists else " (only dates and counters differ)"))


def as_traktor_saves(nml: Path) -> None:
    """The playlist tree spelled as Traktor 4 saves it (indented, empty elements closed in their tag, ">" raw): a write
    that compares it with our own text would count it as changed."""
    t = nml.read_bytes().decode()
    i, e = t.index("<PLAYLISTS>"), t.index("</PLAYLISTS>") + len("</PLAYLISTS>")
    tree = re.sub(r"></(SEARCH_EXPRESSION|PRIMARYKEY|PLAYLIST)>", "/>", t[i:e].replace("&gt;", ">"))
    tree = re.sub(r"\s*\n\s*", "", tree).replace("><", ">\n  <")
    nml.write_bytes((t[:i] + tree + t[e:]).encode())


def c_twice(arg) -> None:
    """A second sync or copy has nothing left to write, also once Traktor has saved what the first wrote."""
    for app in apps(arg):
        if not writable(app, f"twice {app}"):
            continue
        for job in ("sync", "copy"):
            write, *_, copy = JOBS[job]
            if copy and len(apps(None)) < 2:
                continue
            step(f"{app}: {job}, twice")
            lab = Lab(app, normal=True)
            lab.run(*write)
            if app == "traktor":
                as_traktor_saves(lab.nml)
            one, kept = lab.state(), lab.backups()
            code, j, said = lab.run(*write)
            again = [k for k, v in (j or {}).get("steps", {}).items() if v.get("changed")]
            same = lab.state() == one
            if code:
                say("FINDING", f"twice {app}", f"{job}: exit {code}: {said[-300:]}")
            else:
                say("ok" if not again and same else "FINDING", f"twice {app}", f"{job}: "
                    + ("the second run writes nothing" if not again and same else
                       f"the second run says it changed {again or 'nothing'} and {'left the files the same' if same else 'wrote again'}"
                       f" ({len(lab.backups() - kept)} backups made for it)"))


def c_agree(arg) -> None:
    """After a copy into each app, both libraries read here say the same."""
    for app in apps(arg, need_both=True):
        if not writable(app, f"agree {app}"):
            continue
        step(f"copy into {app}, then compare")
        name, lab = f"agree {app}", Lab(app, normal=True)
        src_app = APPS[1 - APPS.index(app)]
        src, old = read(lab, src_app), read(lab)
        code, j, said = lab.run(*JOBS["copy"][0])
        if code:
            say("FINDING", name, f"copy: exit {code}: {said[-300:]}")
            continue
        now = read(lab)
        both = [p for p in src[0] if p in now[0]]
        miss = [p for p in src[0] if p not in now[0] and os.path.isfile(p)]
        say("info", name, f"{len(both)} tracks in both; {len(miss)} of {src_app}'s on disk not copied (recordings, stems, samples)"
            + (f": {some(Path(p).name for p in miss)}" if miss else ""))
        S, N = src[0], now[0]
        for f in ("genre", "colour"):
            want = [p for p in both if S[p][f]]
            bad = [p for p in want if S[p][f] != N[p][f]]
            say("ok" if not bad else "FINDING", name, f"{f} the same on {len(want) - len(bad)}/{len(want)}"
                + (f": {some(f'{Path(p).name} {S[p][f]!r} / {N[p][f]!r}' for p in bad)}" if bad else ""))
        # a hot cue goes over when its slot was free and no cue sat there already
        gone, off, n = [], [], 0
        for p in both:
            if "/Sampler/" in p:
                continue  # Rekordbox's own samples: added as samples, without cues
            o = old[0].get(p, {"cues": [], "marks": []})
            had = {c[0] for c in o["cues"] + o["marks"]}
            at = {c[0]: c for c in N[p]["cues"] if c[0] >= 0}
            spots = sorted(c[1] for c in N[p]["cues"])
            for c in S[p]["cues"]:
                if c[0] < 0 or c[0] in had:
                    continue
                n += 1
                i = bisect.bisect_left(spots, c[1] - 30)
                if c[0] not in at:
                    if not (i < len(spots) and spots[i] <= c[1] + 30):
                        gone.append(f"{Path(p).name} slot {c[0] + 1}")
                elif abs(at[c[0]][1] - c[1]) > 1.5 or abs(at[c[0]][2] - c[2]) > 15:
                    off.append(f"{Path(p).name} slot {c[0] + 1}: {c[1]:.0f}+{c[2]:.0f} / {at[c[0]][1]:.0f}+{at[c[0]][2]:.0f} ms")
        say("ok" if not gone and not off else "FINDING", name, f"{n} hot cues had a free slot: {len(gone)} not copied, {len(off)} more than 1.5 ms off"
            + (f": {some(gone + off)}" if gone or off else ""))
        if app == "rekordbox":
            bad, frame, n = [], [], 0
            for p in both:
                a, b = S[p]["grid"], N[p]["grid"]
                if not a or not b or not a[0]:
                    continue
                n += 1
                bar = 240000 / a[0]
                ph = (b[1] - a[1] + bar / 2) % bar - bar / 2
                if abs(a[0] - b[0]) > 0.011 or abs(ph) > 2:
                    # one MP3 frame apart (library::cues::one_frame_apart): the copy leaves these for checking by ear
                    beat = 60000 / a[0]
                    d = (b[1] - a[1]) % beat
                    if p.lower().endswith(".mp3") and any(abs(min(d, beat - d) - f) < 1 for f in (1152 / 44.1, 1152 / 48)):
                        frame.append(Path(p).name)
                    else:
                        bad.append(f"{Path(p).name}: {a[0]:.3f} / {b[0]:.2f} BPM, beat 1 off by {ph:.1f} ms")
            say("ok" if not bad else "FINDING", name, f"grids on the same beat 1 and BPM on {n - len(bad) - len(frame)}/{n}"
                + (f", {len(frame)} one MP3 frame apart, left to check by ear" if frame else "") + (f": {some(bad)}" if bad else ""))
            if frame:
                say("info", name, f"one MP3 frame apart (the copy leaves them): {some(frame)}")
        folder = f"From {src_app.capitalize()} {OURS}"
        # Traktor's own lists (crates/library/src/traktor.rs TRAKTOR_LISTS) aren't copied: they're its recorder's and its loops'
        theirs = {n: [f for f in fs if f in N] for n, fs in src[1].items()
                  if OURS not in n and fs and not fs[0].startswith("<") and n.rsplit("/", 1)[-1].strip() not in ("_RECORDINGS", "_LOOPS")}
        flat = lambda n: re.sub(r"\s*/\s*", "/", n)  # the copy has one folder: "Folder / Playlist"
        ours = {flat(n.split(folder + "/", 1)[1]): fs for n, fs in now[1].items() if folder + "/" in n}
        bad = [n for n, fs in theirs.items() if fs and ours.get(flat(n)) != fs]
        say("ok" if not bad else "FINDING", name, f"playlists with the same tracks in order: {len(theirs) - len(bad)}/{len(theirs)}" + (f"; not: {some(bad, 6)}" if bad else ""))


def c_locks(arg) -> None:
    """With a tempo view loaded, only playlists go in (sets, and a sync's crates, the view's own); switching back still works."""
    if not (bpm := view_bpm()):
        return say("skip", "locks", "no tempo view has been scanned")
    for app in apps(arg):
        if not writable(app, f"locks {app}"):
            continue
        step(f"{app}: the {bpm} BPM view, then every other write")
        lab = Lab(app, normal=True)
        lab.run("sync", "--only", "crates")
        crates = lambda: {n: fs for n, fs in read(lab)[1].items() if f"Crates {OURS}/" in n and "@" not in n}
        before, was, normal = lab.state(), raw(lab), crates()
        code, _, said = lab.run("tempo", "load", "--bpm", bpm, "--force")
        if code or lab.state() == before:
            say("FINDING", f"locks {app}", f"the view didn't load: {said[-300:]}")
            continue
        view, rows = lab.state(), raw(lab)
        lists = re.compile(r"(playlist|djmdPlaylist|djmdSongPlaylist|agentRegistry)\b.*")
        for args in (["sync", "--json"], ["sync", "--copy", "--json"], ["traktor", "--genres-from-analysis"], ["hype", "--traktor", "--force"],
                     ["crates", "--traktor", "--tempo", bpm],
                     ["set", "--traktor", "--tempo", bpm, "--name", "Audit"], ["colors", "apply"]):
            if "--copy" in args and len(apps(None)) < 2:
                continue
            code, j, said = lab.run(*args)
            wrote = lab.state() != view
            what = " ".join(args[:2] if args[1].startswith("--copy") or args[0] in ("crates", "set", "colors", "hype") else args[:1])
            may = args[0] in ("crates", "set") or args == ["sync", "--json"]
            if wrote:
                d = delta(rows, raw(lab))
                odd = {k: n for k, n in d.items() if not (may and lists.fullmatch(k))}
                say("ok" if not odd else "FINDING", f"locks {app}", f"`{what}` wrote {'only playlists' if not odd else f'into the view: {odd}'} "
                    f"({steps(j) or 'exit ' + str(code)})")
                view, rows = lab.state(), raw(lab)
            else:  # a sync right before wrote the same crates
                say("ok" if not may or code == 0 else "FINDING", f"locks {app}", f"`{what}` wrote nothing (exit {code}: {' '.join(said.split())[-110:]})")
        # undo: the set just written over the view comes out of Rekordbox again (Traktor's sets have no undo), nothing under the view
        code, _, said = lab.run("traktor", "--undo", "--force")
        d = delta(rows, raw(lab))
        odd = {k: n for k, n in d.items() if not lists.fullmatch(k)}
        say("ok" if not odd and (code == 0) == (app == "rekordbox") else "FINDING", f"locks {app}",
            f"undo over the view: {odd or ('only the last playlist' if code == 0 else 'refused')} (exit {code}: {' '.join(said.split())[-110:]})")
        say("ok" if normal and crates() == normal else "FINDING", f"locks {app}", f"the {len(normal)} normal crates are as they were, next to the view's")
        code, _, said = lab.run("tempo", "native")
        left = {k: n for k, n in delta(was, raw(lab)).items()
                if not lists.fullmatch(k) and not re.search(r"MODIFIED_|updated_at|usn|djmdGenre \+added", k)}
        say("ok" if not code and not left else "FINDING", f"locks {app}", f"switched back: {left or 'your values are back, the playlists stay'}"
            + (f" (exit {code}: {said[-200:]})" if code else ""))
        end = lab.state()
        code, _, said = lab.run("traktor", "--undo")
        say("ok" if code and lab.state() == end else "FINDING", f"locks {app}",
            f"undo after the switch back: {'refused' if code else 'went through'} (exit {code}: {' '.join(said.split())[-150:]})")


def c_stems(arg) -> None:
    """The sync's Stems step: Traktor's stems of two tracks exported as DJ tools on the copy, then added to the DJ app."""
    for app in apps(arg):
        name = f"stems {app}"
        if not writable(app, name):
            continue
        step(f"{app}: DJ tools from Traktor's stems, then sync --only stems")
        lab = Lab(app, normal=True)
        memo = lab.data / "traktor-stems.json"  # the tracks whose stem file in Traktor is lined up (no model needed)
        lined = list(json.loads(memo.read_text())) if memo.is_file() else []
        picks = [p for p in lined if p in read(lab)[0] and os.path.isfile(p)][:2]
        if not picks:
            say("skip", name, "no track has Traktor's stems lined up (Make stems, Traktor's, on a track or two)")
            continue
        out = lab.dir / "exports"
        code, _, said = lab.run("stems-export", "--profile", "dj-tools", "--quality", "traktor", "--format", "aiff16", "--to", str(out), *picks)
        files = sorted(out.rglob("*.aiff"))
        if code or len(files) != 4 * len(picks):
            say("FINDING", name, f"the export: exit {code}, {len(files)} files for {len(picks)} tracks: {said[-300:]}")
            continue
        before, was, rows = lab.state(), read(lab), raw(lab)
        code, told, said = lab.run("sync", "--only", "stems", "--dry-run", "--json")
        if lab.state() != before:
            say("FINDING", name, "the preview wrote")
            continue
        code, j, said = lab.run("sync", "--only", "stems", "--json")
        after = lab.state()
        if code or after == before:
            say("FINDING", name, f"exit {code}, {'nothing written' if after == before else 'written'}: {said[-300:]}")
            continue
        other = [f for f in before if before[f] != after.get(f) and ("collection.nml" in f) != (app == "traktor")]
        if other:
            say("FINDING", name, f"wrote into the other DJ app's library: {some(other)}")
        d = delta(rows, raw(lab))
        odd = {k: n for k, n in d.items() if not MAY.fullmatch(k)}
        say("ok" if not odd else "FINDING", name, "wrote; changed " + ", ".join(f"{k} {n}" for k, n in d.most_common(9))
            + (f"; NOT EXPECTED: {odd}" if odd else ""))
        now = read(lab)
        bad = harm(was, now, {}, False)
        say("ok" if not bad else "FINDING", name, f"{len(bad)} of your values changed: {some(bad)}" if bad
            else "your cues, colours, stars, comments and playlists kept")
        added = [p for p in now[0] if p not in was[0]]
        ours = {n: fs for n, fs in now[1].items() if was[1].get(n) != fs}
        fits = len(added) == len(files) and list(ours) == ["Track Analyzer stems"] and all(now[0][p]["bpm"] and now[0][p]["key"] for p in added)
        say("ok" if fits else "FINDING", name, f"{len(added)} stems added with a BPM and a key, in {some(ours) or 'no playlist'}"
            + ("" if app == "rekordbox" else f"; {sum(now[0][p]['grid'] is not None for p in added)} with their track's grid"))
        one, kept = lab.state(), lab.backups()
        code, j, said = lab.run("sync", "--only", "stems", "--json")
        again = [k for k, v in (j or {}).get("steps", {}).items() if v.get("changed")]
        same = lab.state() == one
        say("ok" if not code and not again and same else "FINDING", name, "the second run writes nothing" if not code and not again and same
            else f"the second run: exit {code}, says it changed {again or 'nothing'}, {'the same files' if same else 'wrote again'}")
        code, _, said = lab.run("sync", "--undo")
        back = lab.state()
        diff = [f for f in before if before[f] != back.get(f)]
        say("ok" if not code and not diff else "FINDING", name, "undo is byte for byte" if not code and not diff
            else f"undo: exit {code}, {len(diff)} files different: {some(diff)} {said[-200:]}")
        if lab.side_files():
            say("FINDING", name, f"left {lab.side_files()} next to master.db")


def c_backups(arg) -> None:
    """The real backups, looked at only: is the last write undoable, how many are kept."""
    for app in apps(arg):
        rec = DATA / "sync-last.json"
        if rec.is_file() and (r := json.loads(rec.read_text())).get("app") == app:
            gone = [s["backup"] for s in r["steps"] if not Path(s["backup"]).exists()]
            say("ok" if not gone else "FINDING", f"backups {app}", f"the last sync's backups are there ({len(r['steps'])})" if not gone
                else f"`sync --undo` would miss {some(gone)}")
        if app == "traktor":
            lib = real_nml()
            all_ = sorted(p for p in lib.parent.glob("collection.nml.before-*") if not p.name.endswith((".restored", "-sha1")))
            kinds = collections.Counter(re.sub(r"-\d{8}-.*", "", p.name.split(".before-")[1]) for p in all_)
            mark = lambda p: next(iter(lib.parent.glob(p.name + "*sha1")), None)
            last = [p for p in all_ if ".before-track-analyzer-" in p.name][-1:]
        else:
            lib = real_db()
            all_ = sorted(p for p in (DATA / "rekordbox-backups").glob("*") if p.is_dir() and not p.name.endswith(".restored"))
            kinds = {"sets": len(all_)}
            mark = lambda p: p / "written-sha1"
            last = all_[-1:]
        mb = sum(f.stat().st_size for p in all_ for f in ([p] if p.is_file() else p.rglob("*")) if f.is_file()) / 1e6
        say("info", f"backups {app}", f"{len(all_)} kept ({dict(kinds)}), {mb:.0f} MB")
        if last:
            m = mark(last[0])
            same = bool(m) and m.is_file() and m.read_text().strip().split("+")[0] == sha(lib)
            say("info", f"backups {app}", f"latest {last[0].name}: " + ("undo works as it is" if same else
                "no mark: undo asks for --force" if not m or not m.is_file() else f"{app} saved since: undo asks first"))


CHECKS = {"read": c_read, "match": c_match, "roundtrip": c_roundtrip, "twice": c_twice, "agree": c_agree, "locks": c_locks, "stems": c_stems,
          "backups": c_backups}


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("checks", nargs="*", metavar="CHECK", help=", ".join(CHECKS))
    ap.add_argument("--app", choices=APPS)
    ap.add_argument("--keep", action="store_true", help="leave the copies on disk")
    a = ap.parse_args()
    if bad := [c for c in a.checks if c not in CHECKS]:
        ap.error(f"no check named {', '.join(bad)} (there are: {', '.join(CHECKS)})")
    if sys.platform != "darwin" or not shutil.which("sandbox-exec"):
        raise SystemExit("macOS only: the copies are run under sandbox-exec so nothing real can be written")
    if not EXE.is_file():
        raise SystemExit(f"no binary at {EXE}: build it (sh scripts/app-build.sh)")
    src = max(p.stat().st_mtime for d in ("crates", "dsp") for p in (ROOT / d).rglob("*.rs"))
    if src > EXE.stat().st_mtime:
        print("note: the sources are newer than the built binary; this checks the binary", flush=True)
    before = fingerprint()
    Lab.start(a.keep)
    try:
        for c in a.checks or CHECKS:
            CHECKS[c](a.app)
    finally:
        now = fingerprint()
        bad = [f for f in before if before[f] != now.get(f)]
        if bad:
            say("FINDING", "real files", f"CHANGED while this ran (by a DJ app, the page or a scan? the sandbox allows no write of ours): {some(bad, 9)}")
        else:
            say("ok", "real files", "unchanged (hashed before and after)")
    print(f"\n{len(FOUND)} findings" + "".join(f"\n  - {f}" for f in FOUND), flush=True)
    sys.exit(bool(FOUND))


if __name__ == "__main__":
    main()
