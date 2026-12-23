"""The tray icon (Windows' notification area, the Mac's menu bar): the puppi3 puppy simplified for 16 to 24 px, with a
white outline so the headphones show on a dark bar, and a green dot while a job runs.

Run by hand when it changes; the files it writes are checked in, so a build needs no image tools:
    python3 packaging/icon/make_tray.py
Needs rsvg-convert (Homebrew's librsvg). Writes crates/starter/icons/tray.rgba and tray-busy.rgba: every size of
SIZES one after another, as plain RGBA bytes (the starter has no image decoder; tray.rs has the same SIZES).
"""
import pathlib
import struct
import subprocess
import tempfile
import zlib

OUT = pathlib.Path(__file__).resolve().parents[2] / "crates" / "starter" / "icons"
SIZES = [16, 20, 24, 28, 32, 36, 40, 48]  # Windows at 100 to 300 %; 36: the Mac's 18 points at 2x

EARS = '<path d="M14 20C5 22 3 42 8 48c4 5 9 2 10-4zM50 20c9 2 11 22 6 28-4 5-9 2-10-4z"/>'
CUPS = '<rect x="5" y="24" width="13" height="19" rx="6"/><rect x="46" y="24" width="13" height="19" rx="6"/>'
BAND = "M12 31C12 0 52 0 52 31"
PUPPY = f"""
<g fill="#fff" stroke="#fff" stroke-width="5" stroke-linejoin="round">{EARS}<circle cx="32" cy="36" r="19"/>{CUPS}
<path d="{BAND}" fill="none" stroke-width="10.5"/></g>
<g fill="#8a4b2a">{EARS}</g>
<path d="{BAND}" fill="none" stroke="#24142f" stroke-width="5.5"/><g fill="#24142f">{CUPS}</g>
<g fill="#ff3f8b"><rect x="7.6" y="26.6" width="7.8" height="13.8" rx="3.9"/><rect x="48.6" y="26.6" width="7.8" height="13.8" rx="3.9"/></g>
<circle cx="32" cy="36" r="19" fill="#f2b56d"/><ellipse cx="32" cy="46" rx="11" ry="8.5" fill="#fff1df"/>
<g fill="#24142f"><circle cx="25" cy="34" r="3.6"/><circle cx="39" cy="34" r="3.6"/>
<path d="M27 41.5h10c0 4-3 5.5-5 5.5s-5-1.5-5-5.5z"/></g>"""
DOT = '<circle cx="51" cy="51" r="13" fill="#fff"/><circle cx="51" cy="51" r="10" fill="#1fa35a"/>'


def rgba(png: bytes) -> bytes:
    """The pixels of an 8-bit RGBA PNG (what rsvg-convert writes)."""
    at, data, size = 8, b"", (0, 0)
    while at < len(png):
        n, kind = struct.unpack(">I4s", png[at:at + 8])
        body = png[at + 8:at + 8 + n]
        if kind == b"IHDR":
            w, h, depth, colour, _, _, interlace = struct.unpack(">IIBBBBB", body)
            assert (depth, colour, interlace) == (8, 6, 0), "not a plain RGBA PNG"
            size = (w, h)
        elif kind == b"IDAT":
            data += body
        at += 12 + n
    raw, (w, h), out, above = zlib.decompress(data), size, bytearray(), bytes(size[0] * 4)
    for y in range(h):
        kind, line = raw[y * (w * 4 + 1)], bytearray(raw[y * (w * 4 + 1) + 1:(y + 1) * (w * 4 + 1)])
        for i in range(w * 4):
            a, b, c = line[i - 4] if i >= 4 else 0, above[i], above[i - 4] if i >= 4 else 0
            p = a + b - c
            paeth = min((abs(p - a), 0, a), (abs(p - b), 1, b), (abs(p - c), 2, c))[2]
            line[i] = (line[i] + [0, a, b, (a + b) // 2, paeth][kind]) & 255
        out += line
        above = bytes(line)
    return bytes(out)


def main() -> None:
    OUT.mkdir(exist_ok=True)
    for name, art in (("tray", PUPPY), ("tray-busy", PUPPY + DOT)):
        svg = f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">{art}</svg>'
        with tempfile.NamedTemporaryFile(suffix=".svg") as f:
            f.write(svg.encode())
            f.flush()
            pixels = [rgba(subprocess.run(["rsvg-convert", "-w", str(s), "-h", str(s), f.name], check=True,
                                          capture_output=True).stdout) for s in SIZES]
        assert [len(p) for p in pixels] == [s * s * 4 for s in SIZES]
        (OUT / f"{name}.rgba").write_bytes(b"".join(pixels))
    print("tray.rgba and tray-busy.rgba written in", OUT)


if __name__ == "__main__":
    main()
