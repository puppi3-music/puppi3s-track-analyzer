---
name: audit-web
description: Audit the web page (`web` command: crates/app web*.rs + resources/web/index.html, style.css, js/*.js) for bugs, slow endpoints, security gaps of a local server, and visual problems in light/dark and at phone width. Use when asked to review, audit, check, speed up or polish the web interface or page.
---

# Audit the web page

Goal: find what breaks, misleads, leaks or looks wrong in the page, not style nits. Read-only: report findings,
then ask the user before fixing (they prefer to decide; see CLAUDE.md).

## 1. Run the live checks (real data on this Mac)

```
python3 .claude/skills/audit-web/scripts/checks.py 2>&1 | grep -vi warn | tee logs/audit-web.txt
python3 .claude/skills/audit-web/scripts/checks.py shots <scratch dir>     # screenshots, ~5 min
python3 .claude/skills/audit-web/scripts/checks.py export                  # snapshot time/size, slow
```

The script starts the page's own app (`web.build_app`) on a spare port in-process and calls it, so it works
whether or not the user's server runs on 8766. It never starts jobs or writes to Traktor/files; the server's own
caches may fill as in normal use. Checks: `endpoints` (every read endpoint per library, cold then warm: status,
ms, KB), `tracks` (a track panel: /api/cues twice, suggest, wave; `_saved_db` alone), `errors` (bad input must
give a 4xx JSON `{error}`: the page calls `.json()` on every answer, so a 500 text page shows as a JSON parse
error), `hosts` (DNS rebinding: a foreign Host header must be refused), `static` (`node --check` on the script,
hard-coded hex colours outside the theme tokens, global listeners), `overflow` (pages that scroll sideways at
390 px and the elements sticking out), `shots` (every tab + one track's panel, light/dark × 1400/390 px), `export`.
`overflow` and `shots` drive Chrome over the DevTools protocol (`scripts/overflow.mjs`, node 22+) with real
phone emulation: Chrome's own `--window-size` stops at ~500 px, so a CLI screenshot at 390 is a wider page cropped. Compare with the baselines; a change is a finding.

Look at the screenshots yourself (Read the PNGs). Known artefacts of the whole-page capture, not bugs: the sticky footer drawn
across the middle, greyed filters in light (the theme fading over), a track panel caught narrow while it slides in, the right margin 15 px short
(the scrollbar). Check a suspect one in a 1400 × 900 viewport without `captureBeyondViewport`. Chrome follows macOS dark mode unless forced, so check the
"light" shots are really light.

Baselines (2026-10-28 after the fixes, 473 tracks, views at-135 and at-145; rechecked 2026-11-01, unchanged):
- 2026-12-10 (509 tracks, views 135/145/165): tracks 30-40 ms / 775-805 KB per library (more columns), setup ~130 ms, colours/explain ~90 ms,
  /api/cues 60-100 ms, wave 0.4-0.9 s, no sideways scroll at 390-1400 px, `/export` 37 s / 23 MB (with other checks running).
  Fixed the same day (docs/notes/bugs.md, "The page's audit" and the three after it; don't reintroduce): an unknown `?lib=` made
  `data/at-<n>` (a server built before that still does: never probe one on the real data); nan/inf in a query number gave a 500; a job
  stayed "running" after a restart, and job ids started again at 1; Recent changes' Undo named no backup; errors with terminal wording.
  Writes, undo and odd POST bodies: only on audit-sync's `Lab` (a sandboxed copy; `/api/cues/write` needs `dry_run: false`). The older numbers:
- endpoints warm: tracks 20-35 ms / ~540 KB per library (60 ms when `gridfix.results` re-classified every grid each call), hype ~20-40 ms, colours/explain ~250 ms (reads the NML +
  History every call), setup ~85 ms (~850 cold: the new-labels count), everything else < 25 ms. Cold hype 450 ms (module load).
- tracks: /api/cues 30-70 ms warm; `_saved_db` 3 ms (the sample-folder walk runs once per server run, was
  29 ms per call); whole-track /api/wave 0.7-1.6 s, 180-310 KB (decode; first zoom only); suggest < 15 ms.
- errors: all ok (JSON 4xx). hosts: all refused (400), foreign Origin 403.
- static: node ok; the 9 CSS hex colours left are white text on accent buttons and the yellow corrections box
  (fine in both themes); no per-render global listener (drawWave's mouseup has an AbortController `signal`).
- overflow: no page scrolls sideways at 390 px.
- Fixed 2026-10-25 (don't reintroduce): DNS rebinding answered; 500 text pages on bad bodies; drawWave leaked a
  window listener per render; the corrections poll re-rendered the Tracks tab (lost focus/scroll) and re-fetched
  the wrong library; Escape/deck keys acted behind dialogs; white-on-white cue pads and legend in light mode; white
  hype-badge text; Mixes/Setup scrolled sideways at phone width; a crashed correction count re-polled forever;
  deck-audio cleanup could delete another request's .tmp.flac; `saved_file` accepted `..\` (Windows);
  /api/tempo/report?bpm=<no view> created an empty data/at-<bpm> (a new library in the menu).
- Fixed 2026-10-28: Tick all corrections ticked moves of cues ticked for deletion and didn't update pads/slots
  (set `checked` in code → dispatch `change` on `#approve`); an ignore/rescan/loop-length save reset an unsaved
  Number cues in order (`RENUM` cleared only in `save`); two requests both recounted corrections (`_fixes_lock`).
- Fixed 2026-11-01: a queued mix starts the moment the one before ends, so the page never saw that one end (no result
  opened, no refresh, a failure lost): `job.ended` + `jobPoll`; deleting the only mix at `#mixes` didn't redraw;
  "Busy with" named the finished job between two queued mixes; timeline time labels clipped to one bar's width
  (`tlAxis`); the no-tracklist note gave terminal flags on the page (`skippedNote`, **Started at**).

- 2026-12-20 (2.1 build, 517 tracks): endpoints as on 12-18, but /api/setup 230-260 ms warm and 2.4 s cold: 1.5 s of it is
  `gpu::status` hashing the downloaded stems models on the first call of each server run; fixed the same day (`.checked` in each model
  folder): 0.27 s cold from the second run on.
  /api/restamp 7 ms, lexicon/missing 27-38 ms (both now in `endpoints`); `overflow` visits #upkeep too: no sideways scroll; errors and
  hosts ok.
- 2026-12-18 (517 tracks, views 135/145/165, with the stems cache and the stems exports in): endpoints as on 12-10 (tracks 40 ms /
  778 KB, setup ~150 ms, /api/cues 60-90 ms, wave 0.4-0.9 s), errors all ok with eight stems cases added (`stems/lineup`,
  `stems/export-plan`), hosts refused, no sideways scroll, node ok. An unknown track's `stems/info` and `stems/traktor-stems`
  answer 200 with nothing in them on purpose.
  Fixed the same day (docs/notes/bugs.md, "Bug check of the stems exports and the player's stems"; don't reintroduce): the Export
  dialog's "made first, about …" 60 times too long (`need_minutes` × the quality's seconds per minute); the player's stems row not
  drawn anew after an export, fix, undo or trash job (`jobEnded`'s list of stems actions); a looped stem clip kept after the stems
  were made anew (its key holds the model and the made time); `--template` in the dialog's Names error; a playlist name or names
  template starting with "-" read as an option by the job (`--playlist=`, `--template=`: free text goes as `--opt=value`).
- Fixed 2026-12-06 (docs/UX.md 17-15): terminal commands in errors the page shows (`forPage`; check every new `exit` message a
  page endpoint can give); Colours as two errors before any colours are learned; `route()` on a width change (Hype);
  form fields without an accessible name; small text under 4.5:1 on a highlighted row.
- Themes sweep 2026-12-20 (8 looks × light/dark, every tab, panel, View menu, dialogs): every text ≥ 4.5:1; the only colours the same
  in every look are meant to be (--c-* swatches, waveform, pads, loop orange, logo, Theme tiles). Fixed: `.fixbox` was a fixed yellow
  (now --warn); url, datetime-local and type-less inputs kept the browser's box (the input rule is `input:not([type=checkbox], …)`,
  one :not list so its weight stays (0,1,1)); heat cells at 55% were 4.47:1 in High contrast dark (now 50%). Disabled buttons ~3.3:1 (exempt).
- Fixed 2026-12-06 (bug check before 2.0.0b1): covers drawn over the Tracks table's sticky head (`th` needs a z-index); a menu
  left on screen when its page was drawn anew, or its button needing two clicks (close menus with `closeMenus()`, never
  `.remove()`); a `//` comment that swallowed the statement after it (the panel's BPM ±); a long bar list widening a phone's panel.

## 2. Read the code with this checklist

**Server (crates/app web.rs, webread.rs, webwrite.rs, webjobs.rs, webmedia.rs)**
- Every endpoint answers JSON on failure via `failed()`: SystemExit (CLI advice) → 409, bad input → 400, else
  500 + logged. New endpoints go in `routes()` (a `Route` of the right `Kind`), not one-off handlers.
- Host check (`allowed_hosts`) stays on; POSTs also need `from_this_page`.
- GETs only read: nothing a URL can name may create data (tempo_report checks the view exists first).
- Globals swapped by `library()` (collection.DB, cache) are only read inside it; module caches (`_grids`,
  `_fixes`, `_wave_src`, deck-audio files) are reset where data changes (`_after_job`, rescan, write/undo).
- Background work (`correction_counts`): one track's exception is logged and skipped (the rest still count); any
  other exception still sets the key (partial counts), or every
  /api/tracks restarts it and the page re-polls every 4 s forever.
- Files served or revealed: only from the scanned library (`playable`) or the sample root; `saved_file` takes
  a bare file name only (`Path(name).name == name`, no `\`: Windows).
- Cache cleanup (`_prune_deck_audio`) skips `*.tmp.flac`, which another request may be writing, and files another
  track's cleanup deletes mid-sort (the locks are per file).
- Header (docs/UX.md L2): one row at 1024 px and up (`fitHeader()` folds the name to the logo when it would wrap); phone: logo, search and View on one line, the tabs scrolling below. The View menu: ↑ ↓ / ← → / Escape.
- Work repeated per request that could be cached by mtime (NML, Settings.tsi); the sample folder walk is once per run.

**Page (web/style.css, web/js/*.js; index.html is the shell they are put into)**
- Every `innerHTML` value from data goes through `esc()` (track tags are user data); `data-tip` too.
- Listeners on `window`/`document` only at top level or removable (`WAVE_UP` AbortController); per-render ones on
  replaced elements.
- Async races: an answer for an older track/route/library must not draw (`S.routeId`, `d.dataset.path`,
  `DECK.asked`). Background refreshes redraw in place (`S.refreshTracks`), never `route()`, which wipes focus
  and scroll while the user may be typing; `getTracks(lib)` fetches the library it was asked for.
- Keys: Escape and Space/1-8/C must not act behind an open `<dialog>` or menu (`overlayOpen()`).
- Answers read with `readJSON` (a non-JSON answer becomes its status), never a bare `r.json()`.
- Snapshot mode (`SNAP`): every write control hidden, every `api()` path the page calls has a `snapApi` case.
- Numbers with signs: a "+" only on positive values (never glued in front of one that can be negative).
- Overview links (`data-go` → `showTracks`): each opens Tracks with the same rule `collection.summary` counts by,
  so the counts match (genre = top genre only via `TF.genreTop`, colour = yours else predicted, Traktor's BPM/key,
  errors not `tags:`). Filters with no control of their own show as `.fchip` chips with ✕.
- Track panel: the sticky `.drawer-head` (its negative `top`/margins equal the drawer's padding, both widths);
  wide mode redraws the waveform on `transitionend` (the canvas measures itself only when it draws); help folds
  (`helpFold`, `S.helpOpen`) stay open across redraws.

**Visual**
- Light and dark: only theme tokens on page surfaces (`.pads` sit on the panel, not the waveform: `var(--text)`,
  `--good`, `--bad`); fixed colours only inside the dark waveform box and as legend swatches.
- Contrast: text on tinted backgrounds (hype badges keep `var(--text)` on every shade).
- Phone width (390): no sideways page scroll (`overflow` check); grid columns `minmax(0, 1fr)`, long names
  `overflow-wrap: anywhere`; tables scroll inside `.tablewrap`; drawer full width.
- Keyboard: track rows and tooltips are mouse-only (`tr.click` has no tabindex; `data-tip` on hover only).

**Efficiency**
- Payloads: /api/tracks sends every column for every track (~540 KB per library) and is fetched again after
  each job and corrections poll; GZip or fewer columns if it grows.
- `snapshot` calls `track_cues` for every track (minutes; `export` check).

## 3. Report

One list, most severe first: security, then bugs that lose or mis-show data, then speed, then visuals. For
each: file:line, what goes wrong for whom, evidence (a check's line, a screenshot, or "read in code"), and the
fix. Update the baselines above when they move, and CLAUDE.md if a finding changes a documented behaviour.
