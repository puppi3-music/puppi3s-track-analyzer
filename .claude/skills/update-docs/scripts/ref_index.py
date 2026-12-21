"""Build docs/commands/search-index.js, the data behind the search box of the guide and the command reference.

The search runs in the browser, also from a page opened straight from disk (file://), where a page
may not fetch its neighbours; so the index ships as a script that sets window.REF_INDEX.

Entries: every <h2>/<h3 id> section of docs/GUIDE.html and of its pages here, tabs.html (what's on each tab) and terminal.html (the command line), with the words of its text, and every folded part of it
(<details id>; the section keeps its folds' words too, and search.js shows the fold when both match); then every area page of the
command reference, every section there (commands, "Before you start", ...) and every row of its "All options" table.

    python3 .claude/skills/update-docs/scripts/ref_index.py           # rewrite the index
    python3 .claude/skills/update-docs/scripts/ref_index.py --check   # exit 1 if it's stale
"""
import html
import json
import re
import sys
from pathlib import Path

DOCS = Path(__file__).resolve().parents[4] / "docs" / "commands"
OUT = DOCS / "search-index.js"
GUIDE = DOCS.parent / "GUIDE.html"
# The guide's <h2> parts whose sections are something other than plain "guide" in the search (search.js names the page)
GUIDE_KIND = {"tasks": "task"}
STOP = set("a about all also an and any are as at be by can do does each for from has have how if in into is it its more "
           "no not of on once one only or so that the their them then there they this to too up use what when where "
           "which while with you your".split())
# The guide's own pages (searched by their words too): what's on each tab, the command line. Then the command reference: overview first, then the areas in the order of the reference's own contents
ORDER = ["tabs", "terminal", "index", "colours", "library", "genres", "hype-sets", "cues-grids-sync", "tempo", "mixes", "app"]
GUIDE_PAGES = {"tabs": "tab", "terminal": "term"}  # and the kind of their entries
SKIP = {"all-options", "areas"}  # the options table is indexed row by row; "areas" is the list of pages


def text(fragment: str) -> str:
    return " ".join(html.unescape(re.sub(r"<[^>]+>", "", fragment)).split())


def first_sentence(fragment: str, limit: int = 150) -> str:
    t = text(fragment)
    m = re.match(r"(.{12,}?[.!?])(\s|$)", t)
    t = m.group(1) if m else t
    return t if len(t) <= limit else t[: limit - 1].rsplit(" ", 1)[0] + "…"


def words(body: str, seen: str) -> str:
    """The words of a piece of the guide, each once, without the everyday ones and those in `seen` (its title and description)."""
    spaced = re.sub(r"(?=</?(?:li|p|td|th|div|h3|ul|ol|a|br|summary|details)\b)", " ", body)
    found = dict.fromkeys(re.findall(r"[^\W_][\w.+#-]*\w|\d", text(spaced).lower()))
    return " ".join(w for w in found if w not in STOP and w not in seen.lower())


def guide_entries(page: Path = GUIDE, url: str = "../GUIDE.html", only: str = "") -> list[dict]:
    """The sections of the guide, or of a page of it that is all of one kind (`only`). "w" is the section's remaining words, so a button or a message is found by its name."""
    src = re.sub(r"<(script|style|svg)\b.*?</\1>|<!--.*?-->|<p class=\"(?:ref-link|glance|lookup)\">.*?</p>|<span class=\"pad\".*?</span>", "", page.read_text(encoding="utf-8"), flags=re.S)
    src = src.split('<footer class="legal">')[0]
    out, part, part_title = [], "", ""
    for m in re.finditer(r'<h([23]) id="([^"]+)"[^>]*>(.*?)</h\1>(.*?)(?=<h[23] id=|$)', src, re.S):
        level, sid, title, body = m.groups()
        title = re.sub(r"^\d+\. ", "", text(title))
        if level == "2":
            part, part_title = sid, title
        p = re.search(r"<p[^>]*>(.*?)</p>|<li[^>]*>(.*?)(?=</li>|<[uo]l)", body, re.S)
        d = first_sentence(p.group(1) or p.group(2), 110) if p else ""
        kind = only or GUIDE_KIND.get(part, "guide")
        area = "" if level == "2" else part_title
        out.append({"k": kind if level == "3" or kind != "task" else "guide", "t": title, "a": area, "d": d,
                    "u": f"{url}#{sid}", "w": words(body, f"{title} {d}")})
        for fid, name, inner in re.findall(r'<details id="([^"]+)"[^>]*><summary>(.*?)</summary>(.*?)</details>', body, re.S):
            p = re.search(r"<p[^>]*>(.*?)</p>|<li[^>]*>(.*?)(?=</li>|<[uo]l)", inner, re.S)
            d = first_sentence(p.group(1) or p.group(2), 110) if p else ""
            out.append({"k": kind, "t": text(name), "a": title, "d": d, "u": f"{url}#{fid}", "f": sid,
                        "w": words(inner, f"{title} {name} {d}")})
    return out


def guide_page(name: str, kind: str) -> list[dict]:
    """A page of the guide of its own: the page itself, then its sections."""
    page = DOCS / f"{name}.html"
    h1, lede = re.search(r"<h1[^>]*>(.*?)</h1>\s*<p[^>]*>(.*?)</p>", page.read_text(encoding="utf-8"), re.S).groups()
    return [{"k": kind, "t": text(h1), "a": "", "d": first_sentence(lede, 110), "u": f"{name}.html"},
            *guide_entries(page, f"{name}.html", kind)]


def page_entries(name: str) -> list[dict]:
    if name in GUIDE_PAGES:
        return guide_page(name, GUIDE_PAGES[name])
    src = (DOCS / f"{name}.html").read_text(encoding="utf-8")
    h1 = text(re.search(r"<h1[^>]*>(.*?)</h1>", src, re.S).group(1))
    area = "Overview" if name == "index" else h1
    lede = re.search(r"<h1.*?</h1>\s*<p[^>]*>(.*?)</p>", src, re.S)
    out = [{"k": "area", "t": h1, "a": "Command reference" if name != "index" else "",
            "d": first_sentence(lede.group(1)) if lede else "", "u": f"{name}.html"}]
    for m in re.finditer(r'<h([23]) id="([^"]+)"[^>]*>(.*?)</h\1>(.*?)(?=<h[23][ >]|<script|$)', src, re.S):
        level, sid, title, body = m.groups()
        if sid in SKIP:
            continue
        p = re.search(r"<p[^>]*>(.*?)</p>", body, re.S)
        is_cmd = title.strip().startswith("<code>")
        out.append({"k": "cmd" if is_cmd else "sec", "t": text(title), "a": area,
                    "d": first_sentence(p.group(1)) if p else "", "u": f"{name}.html#{sid}"})
    table = re.search(r'<table id="opt-table">(.*?)</table>', src, re.S)
    for row in re.findall(r"<tr>(.*?)</tr>", table.group(1) if table else "", re.S):
        cells = re.findall(r"<td[^>]*>(.*?)</td>", row, re.S)
        if len(cells) < 2:
            continue
        opt = text(cells[0])
        d = "With " + text(cells[1]) + (f" · default {text(cells[2])}" if len(cells) > 2 and text(cells[2]) else "")
        flag = opt.split()[0]
        out.append({"k": "opt", "t": opt, "a": area, "d": d,
                    "u": f"{name}.html?opt={flag}#all-options"})
    return out


def build() -> str:
    missing = sorted({p.stem for p in DOCS.glob("*.html")} - set(ORDER))
    if missing:
        sys.exit(f"ref_index.py: add {missing} to ORDER")
    entries = guide_entries() + [e for name in ORDER for e in page_entries(name)]
    lines = ",\n".join(json.dumps(e, ensure_ascii=False) for e in entries)
    return ("// Generated by .claude/skills/update-docs/scripts/ref_index.py from docs/GUIDE.html and the pages in\n"
            "// this folder. Don't edit by hand: rerun the script after changing a page.\n"
            f"window.REF_INDEX = [\n{lines}\n];\n")


if __name__ == "__main__":
    new = build()
    if "--check" in sys.argv:
        stale = not OUT.exists() or OUT.read_text(encoding="utf-8") != new
        print("search index:", "STALE, rerun ref_index.py" if stale else "up to date")
        sys.exit(1 if stale else 0)
    OUT.write_text(new, encoding="utf-8")
    print(f"wrote {OUT.relative_to(DOCS.parents[1])}: {new.count(chr(10)) - 3} entries")
