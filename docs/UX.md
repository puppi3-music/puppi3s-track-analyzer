# 2.0.0: easier to use and better looking

The plan for the web page's usability and visual pass: friendlier for beginners, faster for advanced users,
better looking and quicker for both. It is separate from the Rust port ([RUST.md](RUST.md)) but required for 2.0.0:
it is RUST.md's last stage (17), and the 2.0.0 version bump PR ([RELEASING.md](RELEASING.md)) waits for every item
here. The Simple / Full switch that comes before it is described in RUST.md's "2.0.0: easier to use".

Written 2026-12-04 from screenshots of every tab (Simple mode, light and dark, 1280 px and 400 px) on the test
collection of about 470 tracks, and from the page source in `resources/web/`. Mock-ups of most items were made at
the same time (`logs/ux/UX-PLAN.html`, gitignored; stage 17-1 adds an impersonal copy as `docs/UX-mockups.html`).
Reviewed the same day against the source: stages split to one session each and reordered by what depends on what,
speed measured first, accessibility and security rules added (see the Log).

## Decisions (December 2026)
- **Its own branch, `ux-2.0`** (renamed `release-2.0.0` on 2026-12-13: everything for 2.0.0 goes there), cut from `rust-rewrite` (the page in `resources/web/` and the Rust server exist only
  there; `main` is the 1.x layout). Port work stays on `rust-rewrite`.
- **Simple / Full moves to `ux-2.0`** as its first commit, so `rust-rewrite` stays the port only.
- **All three phases gate 2.0.0.**
- **The design choices** (each stage still shows before/after screenshots first, so any of them can change then):
  - Q1: Simple / Full moves into a View menu in the header, with the current mode shown beside View.
  - Q2: hype badges use one hue from light (1) to deep (10), the number kept readable ("option A").
  - Q3: the changes tray shows on Simple and Full; on Full the separate Write buttons stay too.
  - Q4: cover art on by default with a setting to turn it off; thumbnails cached in the data folder.
  - Q5: phones get a bottom tab bar.
  - Q6: build roughly in phase order 1 → 2 → 3, but measure speed first (17-2) and check the budgets in every
    stage; where an item needs another, the other comes first (the [Stages](#stages) table). Changed on review,
    2026-12-04: speed was last, and its likely fix (drawing only the rows on screen) changes how keys, ticks,
    phone cards and the docked panel work.

### Settled along the way
(L7's small collection was settled in 17-4: under 100 tracks nothing folds. B3's words were settled in 17-7:
compared with the top score, see the Log. A3's `bpm:` was settled in 17-9: the BPM shown, `ownbpm:` the track's own. B2's "keys with few tracks" was settled in 17-12 as
proposed: a Camelot key with under 3 tracks while both its neighbours on the wheel have 10 or more.)

## Ground rules
- **The seven colours belong to the user.** Red to Magenta is the user's own scale. Nothing else on the page gets a
  rainbow: chrome stays neutral, the accent stays blue, hype uses one hue. A red mark always means Red.
- **Fold, never hide** (from Simple / Full). Beginner help lives on Simple. Power features work on both but stay
  out of sight until used (keys, palette, typed filters). Method detail moves into a fold; it never disappears.
- **Writes keep their safety.** Every new way to write (palette, tray, selection bar) opens the existing preview
  dialog and runs the existing job: backup and undo included. No new write paths.
- **Works everywhere the page works.** One document, vanilla JS, no CDN. Each feature works in an exported
  snapshot (read-only) or hides itself there; works at 400 px, in light and dark, and with reduced motion.
- **Works without a mouse.** Every control is a real button, link or field, reachable by keyboard with a visible
  focus ring; tooltips show on focus and on tap, not only on hover. Nothing is said by colour alone: a colour's
  name stays beside its swatch or edge, phone cards included. Text 4.5:1, swatches, bars and the focus ring 3:1.
- **Inputs are checked.** Anything read from the address (`#tracks?q=…`, saved views) goes through `esc()` before
  it reaches the page. A server endpoint that takes a path serves only tracks in the collection.
- **New behaviour gets a setting**, and everything is reachable from the page (no command line needed).

## What to keep
The waveform cue editor, the mix timeline's coloured bars, Setup's numbered steps with ticks, the preview-then-write
dialogs, the `data-tip` tooltips, and the plain explanation under each tab's title.

## Findings
| # | Where | What | Item |
|---|---|---|---|
| F1 | Header | Two rows at 1280 px; five rows at 400 px before any content, and the nav scrolls sideways with "Tempo…" cut off | L2, B6 |
| F2 | Overview, Hype, Tracks | Every bar is the same blue, including the Colours card where each row is a Traktor colour. Hype 1 and 10 look alike apart from the digit | L1 |
| F3 | Colours | "Tracks that disagree" lists file names while Tracks and Hype show title and artist | L4 |
| F4 | Mixes on Simple | Method detail on Simple: raw scores ("0.15"), "psy and juke held to 1.5x…", "range 6.4 LU", the blend-lag row | B3 |
| F5 | Tracks | Three "Write … to Traktor" buttons and a full-width "track to learn from" box above the table; on a phone they fill the first screen | B4, B5 |
| F6 | Tracks at 400 px | Only Colour and Track fit; BPM, key, hype and length are off-screen | B6 |
| F7 | Banner (`setup.js:12`) | "Nothing is set up yet … nothing is scanned" shows whenever the models are missing, even with every track scanned (a moved data folder, a new machine) | B1 (fix in 17-4) |
| F8 | Colour tokens | `--text-3` on `--bg` (light) is 3.98:1, under AA's 4.5. White on the dark accent `#5b9ef0` is 2.77:1 (filled buttons, the Simple switch, Play); white on the light accent 4.42:1 | L5 |
| F9 | Track panel, Tracks | Space, 1–8, C and ←/→ work in the panel and a right-click on the table head picks columns, but nothing says so; `/` doesn't reach the search | A2, A9 |
| F10 | Mixes list | Rows of a date and a length only: sets can't be told apart without opening each | A8 |
| F11 | Overview | Genres lists every genre; the long tail of 1–5 track genres pushes the other cards down | L7 |
| F12 | Mixes tracklist | "124 → 144 +16%" wraps over three lines; the Mixing column runs to nine lines | B3 |
| F13 | Every tab | `data-tip` shows on mouse hover only (`core.js:197`): nothing by keyboard, nothing on a phone, where B3's glossary and B6 need it | L5 |
| F14 | Links (light) | `--accent` text is 4.08:1 on `--bg` and 4.30:1 on cards, under 4.5 | L5 |
| F15 | Tables | Rows can't take focus (no `tabindex` on the page), so a focus ring on rows would never show and `J`/`K` would have nothing to move | L5, 17-3 |
| F16 | Colour swatches (light) | Yellow 1.65:1, orange 2.45, green 2.78 against the card (graphics need 3:1); `--line-strong` as an outline is 1.63, no help | L5 |

## Items
Effort: S = a few hours, M = about a session. Every item's "done" is in [Each stage](#each-stage).

### The look (both)
- **L1 Colour means data** (S). The Colours bars take the Traktor colours (`--c-*`); every other bar stays the
  accent. Hype gets ten tokens `--h1…--h10` per theme (dark reverses the ramp so 10 is brightest), and
  `hypeBadge(n)` in `core.js` (today an alpha of `--bar`) changes to use them; Tracks, Hype, the track panel and
  Mixes already call it. The light swatch outlines are in L5. Files: `style.css`, `core.js`,
  `library-overview.js`, `tracks.js`, `hype-colours-tempo.js`, `mixes.js`.
- **L2 A one-row header** (S–M). Brand, nav, a "Search tracks…" field, and a **View** menu holding what the second
  row has today: the tempo view ("page shows"), Simple / Full (Q1), theme, row density (A9) and Export snapshot.
  On Tracks the field is the table's filter; on the other tabs it opens the palette (A1, 17-10; ⌘K everywhere). The "Traktor tempo view" chip shows
  only when a view is on. The menu is a positioned box like `.usemenu`, but its items are real `<button>`s with
  arrow keys and Escape (`.usemenu`'s items are `div`s, which a keyboard can't reach, and Simple / Full, theme and
  Export are keyboard-reachable today). Check that eight tabs, the field and View fit on one row at 1024 px.
  Files: `index.html`, `core.js`, `style.css`.
- **L3 Number tiles that show** (S). Each top tile gets a small inline SVG (tracks added over time, the genre split,
  the BPM spread, scans), a relative time ("9 days ago", the date on hover), and becomes a link. Data Overview
  already loads; no new endpoint. Files: `library-overview.js`.
- **L4 Tracks look like tracks** (S + M). Names: title and artist on every table, the file name on hover; the
  Colours review rows need artist/title in their JSON (as `web.tracks` fills them, `dj_meta()` included). Cover art
  (Q4): `GET /api/art?path=` reads the embedded picture (ID3 APIC, MP4 covr, FLAC's PICTURE block; the tags crate
  parses all three) for a path in the collection only (anything else: 404), decodes and re-encodes it resized
  (never passes the embedded bytes through), cached once under the data folder by the file's cache key,
  `loading="lazy"`; tracks without art and snapshots get a tile in the track's colour with its initials. A colour
  edge on each row's left. Files: `crates/app/src/web*.rs`, the tags crate, `tracks.js`, `hype-colours-tempo.js`.
- **L5 Contrast, focus, hit areas** (S–M).
  - `--text-3` (light) `#7b7a74` → `#6b6a64` (5.0:1 on `--bg`). Muted text on `--accent-soft` (the job bar,
    `.fchip`) uses `--text-2`: `--text-3` there is 4.41:1 light, 4.12 dark.
  - A new `--on-accent` for text on filled buttons: `#fff` in light, `#0b1a2e` in dark (6.3:1).
  - A new `--accent-strong` `#2466b8` in light for filled buttons (white on it 5.7:1) and link text (5.3:1 on
    `--bg`, 5.6 on cards, 4.65 on `--accent-soft`). `--accent` stays for bars, rings and fills. (The first pick,
    `#2f6fc4`, left links at 4.07–4.63.)
  - Light swatches and bars for yellow, orange and green get a 1 px `--text-3` outline (5.3:1).
  - A `:focus-visible` ring (2 px `--accent`, 2 px offset; 4.1:1 on `--bg`) on buttons, rows and chips. Table rows
    take focus: one tab stop per table (`tabindex` on the current row), arrow keys and `J`/`K` move it, Enter opens
    the panel (built with the table in 17-3).
  - Tips on focus and tap: `#tip` also follows `focusin`, and a tap on a `[data-tip]` element shows it (a second
    tap or a tap elsewhere hides it).
  - `button.mini` and the Approve / Keep buttons at least 28 px tall.
  - Files: `style.css` (all three theme blocks), `core.js`, `button.primary`, `.seg-toggle button.on`.
- **L6 Loading that looks like the page** (S). Grey blocks shaped like the tab's cards in place of the "Loading…"
  line, keeping the live `.doing` step text; 150 ms fades, none with reduced motion. A `skeleton(kind)` helper in
  `core.js` ("tiles + cards", "table", "panel"); every `.loading` box still drops its class before refill.
- **L7 Long tails fold** (S). Overview's Genres shows genres with at least 6 tracks (a fixed bar, not a top-N),
  then "+ N genres with 1–5 tracks" opening in place. Same for keys. A small collection: under 100 tracks nothing folds.
  Files: `library-overview.js`.

### Beginners (Simple)
- **B1 A next-step strip** (S–M). Under the header until set-up is done: Models → Collection → Scan → Sync, ticked as
  Setup's checks pass, one button for the next step and how long it takes (seconds per track from the last scan's
  log, else a fixed guess). Replaces the "New here?" banner; its text follows the state, so with tracks scanned but
  models missing it says to download the models again. Shows on Simple and Full until the first sync; with no DJ
  app to sync to (Linux, or none chosen) it ends at Scan. A × hides it for good (saved in `settings.json` like
  Simple / Full; Setup keeps the steps). Wording follows the chosen DJ app (`DJ()`), never "Traktor" fixed.
  Files: `setup.js`, `index.html`, `crates/app/src/webjobs.rs`.
- **B2 Overview that answers questions** (M, Simple only). A row of sentences above the charts, each linking to the
  filtered tracks. Each finding passes a fixed bar or isn't shown, so the row can be empty. Starting set: a tempo
  band (≥ 50% of tracks within 10 BPM), colour ↔ genre (≥ 60% of a colour in two genres), tracks without cues (≥ 5),
  tracks the colour model disagrees with (at the recolour threshold), keys with few tracks (under 3, both neighbours 10 or more).
  Computed in the server: the stats answer gains `findings`, each with its sentence and the Tracks filter it links
  to, so `page_*.rs` tests every bar (passing and not) and snapshots carry them in `stats` for free.
  Files: `crates/app/src/web*.rs`, `library-overview.js`.
- **B3 Words before numbers, and a glossary** (S–M). On Simple, scores read as words ("mostly", "a lot", "some", "a
  little", fixed cut-offs on the share of the top score) beside the bars; decimals and method notes
  go into a "How this was measured" fold. A `GLOSSARY` map and `term()` helper in `core.js` give jargon a dotted
  underline and a short definition through `#tip` (focus and tap from L5): Camelot, LUFS, LU, hype, held, gap,
  confidence, tempo view. Mixes tracklist: BPM on one line ("124→144", the % in the tooltip), the Mixing column
  into the row's fold on Simple. Files: `core.js`, `mixes.js`, `hype-colours-tempo.js`.
- **B4 One tray for changes waiting** (M). Approved cues, grid fixes, Traktor's names, recolours and holds collect in
  one tray at the bottom of every tab ("5 changes ready for Traktor · Review & write…", the app's name from `DJ()`).
  It adds up the counts the Write buttons already use, opens the existing `writeDialog` with a group per kind, and
  writes through the same sync steps (one undo). A toast after the write offers Undo. Shown on Simple and Full
  (Q3); hidden in snapshots. Built before B6, which moves the phone's Write buttons into it.
  Files: `tracks.js`, `jobs-update.js`, `setup.js`.
- **B5 Quieter notices** (S). The "track to learn from since the cue model was trained" box becomes a line in Setup
  and the Setup tab's dot; the box comes back only at 20 or more new tracks. Same rule for future notices: dot
  first, box only when worth the interruption. Files: `tracks.js`.
- **B6 Phone: tracks first, tabs at the bottom** (M). Under 760 px (the stylesheet's phone width; one breakpoint for
  the page, not a second at 600): Tracks rows become cards (colour edge and the colour's name, title, artist,
  BPM · key · hype) by CSS grid on the same `<tr>`; filters in one "Filters (n)" sheet (`<dialog>`); the Write
  buttons in the tray (B4); a bottom tab bar (Overview, Tracks, Hype, Mixes, More) (Q5). From the bottom up: the
  tab bar (with the safe-area inset), the tray, the selection bar while rows are ticked; `main` gets bottom padding
  for all three so none covers content. The track panel full-screen with a back arrow; the header keeps the name
  and View. Every tab checked at 400 px. Files: `style.css`, `tracks.js`, `index.html`.
- **B7 Jobs that feel finite, and a changes history** (S–M). The job bar adds "about N min left · you can keep
  browsing" and an end toast with a link to what changed. The job's JSON gains `done`, `total` and `eta_s` from the
  counter that prints the `[n/total ~eta left]` lines (the page doesn't parse printed text). Setup gets "Recent
  changes": the last ten writes with time and size, the newest with its Undo (the only one that can be undone, said
  plainly), from the backups and `job.ended` (a small `/api/history` if needed). Files: `jobs-update.js`,
  `setup.js`, `crates/app/src/webjobs.rs`.

### Advanced users (both modes, out of sight until used)
- **A1 Command palette** (M). ⌘K / Ctrl+K, or a click on the header field on any tab but Tracks (there it stays A3's
  typed filters). Finds tracks
  (title, artist, file), tabs, actions (Scan, Sync preview, Retrain cues, Analyse a mix…, Export snapshot, tempo
  view, Simple / Full, theme) and saved views. Each action calls the same function its button calls (moved out of
  the tab's drawing code where needed), so it works from any tab and with the button's fold closed; writes still
  open the preview first. A small fuzzy match (subsequence + word-start bonus), no library. Snapshots: tracks and
  tabs only. Files: new `js/palette.js` (+ its include line in `index.html`), the tabs whose actions move.
- **A2 Keyboard map and a `?` sheet** (S, setting to turn off). New: `/` search, `J`/`K` next and previous row
  (moving the row focus from L5; with the panel open it follows, so `J` + Space auditions down a list), Enter opens
  the panel, `G` then O/T/H/C/V/M/F/S switches tab (V Tempo view, F Files), `X` ticks the row, `?` shows the
  sheet. `⌘K` comes with A1. The sheet also lists the panel's existing keys (Space, 1–8, C, ←/→, Esc). Keys do
  nothing while typing and never take ⌘/Ctrl/Alt combos (as `deck.js` already does). One keydown router in
  `core.js`; a "? keys" link in the panel head and the footer.
- **A3 Filters you can type** (M). The Tracks search also takes `field:value` terms: `bpm:124-128`, `key:8A~`
  (~ = mixes with), `colour:red,orange`, `hype:>=7`, `genre:"tech house"`, `stars`, `cues:<3`, `held`, `lufs`,
  `len`, `added`, `-` to exclude. Terms become removable chips (`.fchip`) and the dropdowns follow; the query goes
  into the address (`#tracks?q=…`, beside `hashTrack`'s open track) so a view can be bookmarked; a `?q=` in the
  address wins over the filter kept for the tab (`ta-tf`). Every term and hint is escaped (`esc()`). Unknown terms
  show as an outlined chip with a hint. Client-side, so snapshots work. The parser is its own pure file
  (`js/query.js`, no DOM, its own include line), tested by `node --test` on its own (a test that loads it with
  `vm`), run in CI with the other tests. Files: `tracks.js`, `js/query.js`, its test.
- **A4 Saved views** (S, after A3). "☆ Save view" names the query and sort; saved views appear in the palette and
  as chips above the table. Stored server-side like the Simple / Full setting; snapshots keep them read-only.
  Files: `tracks.js`, `crates/app/src/web*.rs`.
- **A5 More on the selection bar** (S–M). Ticked rows add: Set colour… (into the tray as recolours), Approve
  suggested cues, Copy as text (Title – Artist · BPM · key, one per line), Export CSV of those rows. Copy and CSV
  are client-side; the rest goes through the existing endpoints into the tray. Files: `tracks.js` (`selbar()`).
- **A6 Dock the track panel** (M, setting Dock / Float). At 1440 px and wider, the panel can sit beside the table
  with a drag handle, and ‹ › in its head for the previous and next row; with `J`/`K` that makes a keyboard loop for
  auditioning and approving. `.drawer.docked` turns `main` into two columns; width remembered; "Wide" stays for
  float. Check that the grid check's canvases redraw on resize, and that ‹ › and `J`/`K` work with the table's
  drawing from 17-3 (rows not drawn yet). Files: `style.css`, `tracks.js`, `gridcheck.js`.
- **A7 A Camelot wheel you can click** (M, both). Overview's "Most common keys" becomes a wheel of 24 sectors shaded
  by track count in one hue; a click filters Tracks to `key:<key>~`; arrow keys go round it. The track panel gets a
  small one marking the track's key and the keys it mixes with. An SVG built in JS (about 60 lines). Files:
  `library-overview.js`, `tracks.js`.
- **A8 Mix fingerprints, and two mixes side by side** (M). Each mix in the list gets its timeline as a thin strip
  (colour per segment, height = hype); tick two to stack their timelines on one time axis. The list endpoint returns
  each saved mix's segment colours and hype (a few hundred bytes each), and `/export` puts the same in the snapshot.
  Files: `crates/app/src/webread.rs`, the export, `mixes.js`.
- **A9 Columns and density in the open** (S). A "Columns" button at the end of the filters row opens the existing
  `colMenu`; Comfortable / Compact rows (52 / 34 px; compact moves the second line to a tooltip) in the View menu
  (so it comes with L2), saved with the columns (`saveCols`). Files: `tracks.js`, `style.css`.

### Speed
- **S1 Measure first** (17-2). On the test collection and on a made-up 5,000-track data folder (a script makes it;
  made-up names), read the Performance API in headless Chrome. Budgets: a tab shows content in under 300 ms;
  Tracks at 5,000 tracks shows its first rows in under 500 ms; a filter keystroke takes under 50 ms. The budget
  script is committed and runs in every stage's Check from then on.
- **S2 Fix what misses a budget, nothing else.** The Tracks table's drawing is settled in 17-3, before the keys,
  ticks, phone cards and dock build on it: it draws every row today (`tracks.js:284`); likely in chunks or only
  the rows on screen, with ticks, `J`/`K`, the row focus and ‹ › working on rows not drawn yet. Debounce filter
  typing. The rest (keep API answers between tab switches until a job ends, …) in 17-15 if a budget still misses.
- **S3 An `/audit-web` pass** over every tab: slow endpoints, light and dark, phone width.

## Stages
Each stage is one session, planned to end under ~150k context, and one commit on `ux-2.0` naming its item IDs.
Numbered as RUST.md's 15-x (UX.md is its stage 17); "was" is the stage in the first draft. If a stage nears 150k,
split it at an item and hand off.

| Stage | Was | Items | Notes |
|---|---|---|---|
| 17-1 | A | Branch `ux-2.0`; commit Simple / Full; commit this plan + `docs/UX-mockups.html` | first the port files, then `goldens_cli` (below) |
| 17-2 | G | S1: the 5,000-track folder, the budget script, the shot list (below); baseline numbers in the Log | no page change |
| 17-3 | G | S2's table drawing + typing debounce; row focus (L5's rows) | budgets for Tracks met |
| 17-4 | B | F7, L5, L1, L7 | page, plus every key in `/api/stats` for L7 |
| 17-5 | B | A2 (without ⌘K), B5, L3, L6, L4 names | colours review JSON gains artist/title |
| 17-6 | C | L2 (+ Q1), A9 | 1024 px fits one row |
| 17-7 | D | B4 (+ Q3), B3 | before B6 |
| 17-8 | C | B6 (+ Q5) | every tab at 400 px |
| 17-9 | D | A3 + A4 | settings endpoint for saved views; `node --test` in CI |
| 17-10 | E | A1 (+ ⌘K), A7 | header field becomes the palette |
| 17-11 | E | A8, B1 | mix list endpoint grows; B1's × setting |
| 17-12 | F | B2, A5 | `findings` in the stats answer |
| 17-13 | F | A6, B7 | job JSON gains `done`/`total`/`eta_s`; `/api/history` |
| 17-14 | F | L4 cover art (+ Q4) | `/api/art` |
| 17-15 | G | S2's rest, S3; GUIDE text for keys, palette, tray, typed filters, View, the next step, mixes side by side, the Overview's sentences, the selection bar, the docked panel and Recent changes; `docs/img` re-shot with `scripts/readme_shots.py`; docs/commands for any new setting | then the version bump PR |

**Stage 17-1 in detail.**
0. Leave the port's files on `rust-rewrite`: `scripts/gate_1x_update.py` (15-10's gate, modified),
   `docs/RUST-15-10-plan.md` and `docs/RUST-15-9-checklist.md` (untracked) would otherwise come along to `ux-2.0`.
   Commit them on `rust-rewrite` first (with the maintainer's OK) or stash them.
1. `git switch -c ux-2.0` from `rust-rewrite` (the uncommitted Simple / Full files come along).
2. Fix `goldens_cli`: with Simple / Full, 108 of 4,286 cases fail. `page_mode()` (`crates/app/src/webjobs.rs`)
   picks Simple in the test's fresh data folders (no `settings.json`, no `cache.db`), so `main.rs` prints the short
   `-h`, while the goldens are the full command list.
   - Run it once and group the failures by folder label and argv.
   - In the test's `homes()` (`crates/app/tests/goldens_cli.rs`), write `{"mode": "full"}` to `settings.json` in
     each folder it creates.
   - If the folders that don't exist (`parse`, `under ~`) still fail, skip the Simple help under
     `DJTA_PARSE_ONLY=1`. Check no other case changed.
   - Make sure `crates/app/tests/cli.rs` covers the Simple `-h` (a fresh folder: the everyday commands and the
     "22 more" line; `"mode": "full"`: every command). Then the whole suite.
3. Commit Simple / Full (the page, the CLI help, `/api/mode`, docs/commands, the test fix).
4. Commit this plan with `docs/UX-mockups.html` (from `logs/ux/UX-PLAN.html`):
   - made impersonal: no local paths, ports or real track names
   - the open-decisions section rewritten as settled, the stage names as in this plan
   - a link back here
5. Check that `git switch rust-rewrite` gives a clean tree, then go back to `ux-2.0`.

**The shot list** (17-2). The screenshots move into the repo: a shot list (`scripts/ux_shots.json`, no paths or
ports; the runner, `scripts/ux.mjs`, takes the base URL and output folder as arguments) beside
`scripts/readme_shots.py`. `python3 scripts/ux.py make DIR --models <a models folder>` makes the states once (a
gitignored folder such as `logs/ux/states`); `python3 scripts/ux.py shots DIR OUT [--state …] [--tab …] [--width …]`
starts the built binary on each state and shoots it; `python3 scripts/ux.py budget DIR` measures S1's budgets. It
covers:
- **States:** a fresh data folder (nothing downloaded or scanned), about 20 tracks, the test collection, and
  Rekordbox as the DJ app.
- **Widths:** 400, 1024, 1280 and 1512 px (the last for the dock), light and dark, at 2×.
- A stage shoots the tabs and states it changes, always including 400 px and the fresh folder when beginners see
  the change.

## Each stage
1. **Before:** `git status`, on `ux-2.0`; the DJ apps closed before any `cargo test` that touches a test collection.
2. **Build** in the main checkout. Page: `resources/web/` (`index.html`, `style.css`, `js/*.js`; a new js file needs
   an include line). Server: `crates/app/src/web*.rs`.
3. **See it:**
   - Run the checkout's build (`sh scripts/app-build.sh`) against a scratch data folder (its own `HOME` and
     `TRACK_ANALYZER_HOME`).
   - On macOS, start the binary directly rather than through `nohup`: system binaries drop `DYLD_*` variables.
   - Screenshot before and after from the shot list (states and widths above):
     `python3 scripts/ux.py shots DIR OUT --state … --tab …` (it runs the binary on each state itself).
   - Go through the change with the keyboard only (Tab, Enter, Escape, the new keys).
   - **The look is OK'd from the screenshots before the commit.**
4. **Check:**
   - The budget script (from 17-2), `python3 scripts/ux.py budget DIR`: no budget newly missed, no number much
     worse than the Log's baseline
   - `/audit-web` on the changed tabs
   - Export snapshot opens and works offline
   - Contrast of any new colour token against the backgrounds it sits on (4.5:1 text, 3:1 graphics)
   - `APP_PROFILE=release-test sh scripts/app-build.sh suite` when Rust changed, with tests for any new endpoint;
     `node --test` when the page's pure files changed
   - `ref_coverage.py` and `doc_drift.py` when a setting or option changed
5. **Commit** on `ux-2.0`, then mark the items ✅ in the [Status](#status) table and add a [Log](#log) line. New
   helpers (`skeleton()`, `term()`, the key router, the tray, `js/query.js`, …) get a line in `docs/notes/web.md`,
   since the next session starts without this one's context.

## Branch workflow
Work on `release-2.0.0` (was `ux-2.0`) in the main checkout. When port work on `rust-rewrite` touches the same files, merge
`rust-rewrite` into `release-2.0.0` (a merge commit, never a rebase). When every item is done, `release-2.0.0` merges into
`rust-rewrite` before the single 2.0.0 PR to `main`, so PRs aren't stacked. Pushes and PRs only when the maintainer
says so.

## Status
| Stage | State |
|---|---|
| 17-1 | ✅ 2026-12-05 |
| 17-2 | ✅ 2026-12-05 |
| 17-3 | ✅ 2026-12-05 |
| 17-4 | ✅ 2026-12-05 |
| 17-5 | ✅ 2026-12-05 |
| 17-6 | ✅ 2026-12-05 |
| 17-7 | ✅ 2026-12-06 |
| 17-8 | ✅ 2026-12-06 |
| 17-9 | ✅ 2026-12-06 |
| 17-10 | ✅ 2026-12-06 |
| 17-11 | ✅ 2026-12-06 |
| 17-12 | ✅ 2026-12-06 |
| 17-13 | ✅ 2026-12-06 |
| 17-14 | ✅ 2026-12-06 |
| 17-15 | ✅ 2026-12-06 |

## Log
- **2026-12-04:** plan written (12 findings, 23 items in three phases plus 3 for speed, decisions settled). Nothing built yet;
  Simple / Full is done but uncommitted on `rust-rewrite`.
- **2026-12-04, review:** checked against the source (every named helper exists where stated; F8's contrast figures
  recompute). Changes:
  - Seven stages (A–G) split into fifteen (17-1 to 17-15), one session each.
  - Reordered by dependency: density with the View menu, the tray before the phone layout, ⌘K with the palette.
  - Speed measured in 17-2, the table's drawing settled in 17-3, budgets checked every stage (Q6 updated).
  - Findings F13–F16 added: mouse-only tips, link contrast, rows without focus, light swatches.
  - New ground rules for keyboard use and checked inputs; L5 widened (`--accent-strong` `#2466b8`).
  - B2 computed server-side; A3's parser in its own tested file; B7's ETA as job JSON fields.
  - B1 gets a ×; B6 at the page's 760 px with its stacking order; `/api/art` limited to collection paths.
  - The shot list committed, with a fresh folder, 20 tracks and Rekordbox as states and 1024 and 1512 px as widths.
  - Step 0 of 17-1 keeps the port's files off `ux-2.0`.
  - Four values left to settle.
- **2026-12-05, stage 17-1 done.** The port work was committed on `rust-rewrite` first, split by hunk: the bug check's
  two passes, the Windows terminal `update` fix, 15b-5b's install docs, and the 15-9 checklist and 15-10 plan (made
  impersonal). Whole suite green there (467 tests). Then `ux-2.0`, with Simple / Full and this plan.
  - `goldens_cli`'s 108 failures had two causes: its fresh folders were on Simple, and the new `help` command showed
    in Full's `-h`, the usage's {…} and "invalid choice" lists, where 1.x had none. Fixed: the test's folders say
    `"mode": "full"` (the parse-only one is now made, with just that file), and `help` runs everywhere but only
    Simple's last line names it (argparse's `unnamed`; the maintainer's choice). So Simple says "22 more", and
    `help --all` lists 28. `cli.rs` `help_lists_the_everyday_commands_on_simple` covers both modes.
  - `docs/UX-mockups.html` is `logs/ux/UX-PLAN.html` made impersonal: no local paths or ports, a Stage column, the
    decisions written as settled, links back here. It also lets the maintainer pick on the page: a choice per idea,
    decision and open value (the plan's selected), notes, and "Your picks", which copies only the changes as text
    (kept in the browser's localStorage). Every pick was left as planned. At 400 px the page no longer scrolls sideways
    (grid items may shrink: `.layout > *, .phase > * { min-width: 0 }`).
- **2026-12-05, stage 17-2 done (S1: the states, the shot list, the budget script).** No page change.
  - `scripts/ux.py make DIR` makes the states, each with its own `home/` (where the DJ app is found), `data/` and
    `music/`. **fresh** is empty. **small** has 20 made-up tracks with short audio. **big** has 5,000 made-up rows
    with empty files. **rekordbox** is the 20 with Rekordbox chosen and a made-up `master.db`, which
    `crates/app/tests/ux_master.rs` writes (ignored; SQLCipher needs the tests' Rust). `--copy-data` and
    `--copy-traktor` add **collection**, a scratch copy of a real library (its shots show real names: they stay out of
    the repo). The names are seeded and made up, and the columns are read from `collection.rs`.
  - `--models` links a downloaded models folder in, and `ux.py` gives the server the checkout's TensorFlow
    (`target/tf-*`), so every state but fresh counts as set up.
  - `ux.py shots DIR OUT` starts the built binary on each state (its own `HOME` and data folder, a spare port) and
    runs `scripts/ux.mjs` over `scripts/ux_shots.json`: 9 shots (the 8 tabs and the drawer) × 4 widths × 2 themes,
    at 2×. The baseline set was taken.
  - `ux.py budget DIR` (big and collection by default) exits 1 on a miss. It measures in the page with
    `performance.now()`:
    - a tab: from the address change to `#main` holding no "Loading…"
    - cold: the same from a fresh load
    - Tracks' first rows: a fresh load of `#tracks` to the first row
    - a keystroke: a real key in Tracks' search, until the table has changed and painted (5 keys)
    - median of 3 runs, plus the slowest `/api/` call per tab.
  - Baseline (an M1 Pro Mac, release build, 1280 px at 2×; median ms, misses in bold):

    | | big (5,000 tracks, Full) | test collection (491, Full) |
    |---|---|---|
    | Tracks' first rows, cold (500) | **1,212** | 430 |
    | a search keystroke (50) | **447** | **57** |
    | switch to Tracks (300) | **438** | 51 |
    | switch to Setup | **397** (`/api/setup` 415) | 268 |
    | Overview | 59 | 217 (`/api/stats` 241) |
    | Colours | 196 | 118 |
    | Hype | 136 | 34 (worst run 409: `/api/hype` 398) |
    | Mixes, Files, Tempo view | 131, 54, 1 | 82, 37, 23 |

    Small and fresh meet every budget. Tracks is 17-3's: it draws every row, and the keystroke redraws them all.
    Setup's misses come from `/api/setup` (about 400 ms at 5,000 tracks): 17-15 (S2's rest), unless 17-3 finds it
    cheap.
- **2026-12-05, stage 17-3 done (S2's table drawing and typing; L5's row focus).**
  - Measured first: at 5,000 tracks, building the rows' HTML took 10 ms, putting them in the page 360 ms. And
    `/api/tracks` itself took ~390 ms (776 ms on a fresh load): it read and parsed collection.nml about four times
    per request (names, beat grids twice, colours).
  - The table draws 200 rows, and 200 more when the end comes within a screen of the bottom (the maintainer's pick
    over drawing only the rows on screen, or the rest in background chunks). A line at the end says "Showing 200 of
    4800: more as you scroll." with **Show all**. Ticks, Select all and the counts use every row that passes the
    filters, drawn or not. A key, the open track (`markOpen` → `S.trackRow`) or a kept scroll draws down to the row
    it needs.
  - Each row's sort key is worked out once, not once per comparison (same stable order). A tick changes its row in
    place instead of redrawing the table.
  - Typing redraws once per frame with the latest value (`drawSoon`), not after a fixed delay. A delay would add its
    own length to every keystroke, and the redraw is now well under the budget.
  - Row focus (L5's rows): one tab stop per table (`tabindex="0"` on the current row; the tick boxes are out of the
    Tab order). ↑ ↓ or J K move, Page Up / Down a screen, Home / End the ends, Enter opens the panel, X ticks. The
    ring is 2 px `--accent`, drawn inside the row so the scroll box doesn't clip it. The panel following the focus
    is left to A2.
  - Server: `tk::memo` keeps each NML reader's answer (`tk_grids`, `track_meta`, Traktor colours) while the file's
    size, modified time, inode and change time stay the same. `tk_grids` also finds a path's earlier entry through a
    map, not a scan (same answer).
  - Visible change: the columns are sized from the drawn rows, so on a big list they sit a few pixels differently,
    and can shift a little as more rows come in. Small, fresh and Rekordbox shots are byte-identical to 17-2's.
  - Budget (same Mac and settings as the baseline; median ms):

    | | big (5,000) | test collection (491) |
    |---|---|---|
    | Tracks' first rows, cold (500) | 1,212 → **441** | 430 → 303 |
    | a search keystroke (50) | 447 → **37** | 57 → **33** |
    | switch to Tracks (300) | 438 → **35** | 51 → 33 |
    | switch to Setup | 397 → **200** (`/api/setup` 197) | 268 → 164 |
    | Overview, Colours, Hype | 59, 196, 136 → 27, 173, 93 | 217, 118, 34 → 8, 69, 34 |

    Every budget is met. `/api/update` (~380 ms, at times 1.3 s: the release check) and the 6.5 MB tracks answer
    are left for 17-15.
- **2026-12-05, stage 17-4 done (F7, L5's rest, L1, L7).** The maintainer picked on `logs/ux/17-4-options.html`
  (gitignored): every planned option.
  - F7: with tracks scanned but no models in the data folder, the banner says the models are missing and links to
    download them again; "New here?" only when nothing is scanned either. B1 (17-11) replaces the banner.
  - L5 tokens, in all three theme blocks: `--text-3` light `#6b6a64` (5.0:1 on `--bg`); `--accent-strong`
    (`#2466b8` light, `#5b9ef0` dark) for links, accent text and filled buttons; `--on-accent` (`#fff` light,
    `#0b1a2e` dark: 5.7 and 6.3:1) for text on them. On `--accent-soft` (job bar, filter chips, picked rows, the
    current tab) `--text-3` is redefined as `--text-2` (6.5:1). `--sw-edge`: a 1 px inside outline on yellow,
    orange and green in light (`--text-3`, 5.3:1 on cards; transparent in dark, where they are 6–10:1).
  - L5 focus: one `:focus-visible` ring (2 px `--accent`, 2 px out) on links, buttons, fields, summaries and
    anything with `tabindex`; inside `.seg-toggle` it is drawn inside (the box clips). Bar labels that act
    (Overview's genres, colours and keys; a mix's genre, style and mood) take focus, and Enter or Space clicks them.
  - L5 tips: `#tip` shows under the element on keyboard focus and on a tap (a second tap or one elsewhere hides it),
    Escape and scrolling hide it, and the mouse events a tap also fires are ignored. A tap on something that acts
    still acts. `button.mini` is at least 28 px tall (the Colours review list grows about 10%).
  - L1: the Colours bars (Overview, Tempo view) take the Traktor colours. Hype badges use `--h1…--h10` as in the
    mock-up's option A, but the digit's ink changes where it reads best (1–7 `--text`, 8–10 `--on-accent`) and dark's
    step 7 is `#336cb3`, not `#3873bd`: the mock-up's switch points left 6 and 7 at 2.9 and 3.7:1. Every digit is
    now 4.6:1 or more.
  - L7: `bars()` takes `fold: {from, what, id}`; Overview's genres and keys with under 6 tracks fold under
    "+ N genres with 1–5 tracks" (open state kept while the page is open), on 100 tracks or more. The server sent only
    the top 8 keys, so `/api/stats` gains `camelot_keys` (every key, `colledit::camelot_counts`;
    `crates/app/tests/page_stats.rs`); the CLI's `stats` keeps `top_camelot_keys`. The card is "Keys" now, and on the
    test collection shows 17 keys plus "+ 7 keys with 1–4 tracks".
  - Checks: every budget met (big: a keystroke 36–45 ms, Tracks' first rows 442–458; the collection: 39–41 and
    295). A keyboard pass over CDP (Tab through Overview and Setup, the fold, Enter/Space on bars, Escape, taps)
    found one bug, fixed: a tap's focus hid the tip it had just shown. Shots in `logs/ux/17-4-before`,
    `17-4-after`, `17-4-compare`.
- **2026-12-05, stage 17-5 done (A2 without ⌘K, L3, L6, L4's names, B5).** The maintainer kept every choice as built
  (`logs/ux/17-5-review.html`, gitignored).
  - A2: one keydown router in `core.js`: `/` focuses the Tracks search, `G` then O/T/H/C/V/M/F/S switches tab, `J`/`K`
    walk the list on screen (Tracks through every shown row, other tabs through their `tr[data-path]` rows) and an
    open panel follows (also on ↑/↓ in Tracks), `?` opens the list of keys, the panel's included. Nothing while
    typing, over a dialog or with ⌘/Ctrl/Alt; `deck.js` skips a key the router took (`G` `C` adds no cue). The list's
    switch turns the page-wide keys off, kept per browser (`ta-keys`); the rows' and the panel's keys stay.
    "Keyboard keys" in the footer, a `?` button in the panel head.
  - L3: the tiles show the files added over 12 months (the DJ app's Date added, else when scanned) with "+N in 30
    days", the genre split (the top 3 in the accent, as the label counts them), the 10 BPM holding the most tracks
    (opens Tracks filtered to it) and scans per week; the last scan as "10 days ago" (the date on hover) with "scan
    new music →". The errors tile shows only when there are errors. The two charts that need the tracks list draw
    when it arrives. A first try gave the genre split six shades; the light ones were under 3:1.
  - L6: `skeleton(kind)` (tiles, cards, table, rows, card, panel) in place of every "Loading…" line in `#main` and
    the panel; the blocks fade in after 120 ms and pulse gently, a tab's content fades in over 150 ms, none with
    reduced motion.
  - L4: `/api/colours/review`, `/kept` and `/forget` gain `artist`/`title` (`webread::add_names`: collection.db, an
    empty one from the DJ app as `/api/tracks` fills it); `trackName()` shows the file on hover everywhere.
  - B5: Tracks' retrain box from `LEARN_BOX_AT` (20) new labels; the Colours tab keeps its box from 1. The Setup
    tab's dot lists each reason (not set up, an update, labels to learn from: `setupDot`).
  - Checks: every budget met (big: a keystroke 46 ms, Tracks' first rows 440; the collection: 40 and 290; Colours
    69 → 81 ms from the names). Keyboard pass over CDP with real keys (tiles, `/`, `G`, J/K/↓ with the panel, `?`,
    Escape, the switch) and the exported snapshot offline: no problems left. The key list's columns didn't line up
    and it opened scrolled down at 400 px: fixed. `cargo test -p app`: 256 passed. Shots in `logs/ux/17-5-after`
    (the shot list gains `keys` and `loading`).
- **2026-12-05, stage 17-6 done (L2 with Q1, A9).** The maintainer kept every choice as built
  (`logs/ux/17-6-review.html`, gitignored).
  - L2: one header row: logo and name, the tabs, a "Search tracks…" field and **View · Simple/Full**. The field is
    the Tracks search (the filters row lost its own): typing on another tab opens Tracks, `/` focuses it, Enter or ↓
    goes to the first row, Escape clears it. View holds This page shows (shown when a tempo view exists), Simple /
    Full, Track rows, Theme (System / Light / Dark), Export snapshot and Keyboard keys: rows of real buttons, ↑ ↓
    between rows, ← → along one, Escape back to View, Tab on. When the row would wrap (1024 px, 8 tabs) the name folds
    to the logo (`fitHeader()`, measured, since Simple has 7 tabs and a snapshot 6). The tempo-view chip shows only
    while a view is loaded, at the start of the note line under the header (in the row it wrapped it at 1024 px); the
    note's sentence after it was shortened. Phone: logo, field and View on one line, the tabs scrolling under it (two
    lines, was five).
  - A9: **Columns** at the end of the filters row opens the column menu, now by keyboard too (focus in, ↑ ↓, Space,
    Escape back). Comfortable rows measure 52 px (a two-line row; three lines 75), compact 34–36: one line, the
    artist, 2nd genre and the other key in the cell's tooltip; kept per browser (`ta-rows`, beside `ta-cols`).
  - Docs: README, GUIDE and `docs/commands/tempo.html` name View → This page shows / Export snapshot; the audit-web
    skill's header line. The shot list gains `header`, `view`, `viewon` and `compact`.
  - Checks: every budget met (big: a keystroke 44 ms, Tracks' first rows 439; the collection: 42 and 290). The header
    is one row (53 px) in every state at 1024, 1280 and 1512 px, the exported snapshot too (its label folds to
    "· snapshot"); 400 px two lines. Keyboard pass over CDP with real keys (`/`, typing on Overview, ↓ to the first
    row, Escape, the menu's arrows, Home / End, Enter, Escape and Tab, `J` inside it, Columns) and the snapshot
    offline: no problems left. Fixed on the way: the field's fixed width wrapped the snapshot's row (it now wraps at
    130 px and grows to 240); compact rows with a chip or a guessed colour measured 35–36 px. No new colours (the
    field's `/` hint is 4.7:1). No Rust change. Shots in `logs/ux/17-6-after`, the header's before set in
    `17-6-before`.
- **2026-12-06, stage 17-7 done (B4 with Q3, B3).** The maintainer kept every choice as built
  (`logs/ux/17-7-review.html`, gitignored).
  - B4: `#tray` at the bottom of every tab counts what waits for the DJ app from the normal library's tracks list:
    approved cues, approved grid fixes, the DJ app's names for files without tags, recolours marked on Colours.
    Cues and grids are sync steps, so **Review & write…** opens the sync preview with only those ticked (one write,
    one backup, one undo; the dialog is titled "Write the changes waiting for …"). Names and marked recolours are
    separate jobs: each has its own button and opens its own preview and undo (the maintainer's pick over adding
    two sync steps in Rust). After a write from the tray a toast offers Undo… for 10 s. Holds aren't counted: a
    hold writes nothing by itself. Not in snapshots or a tempo view. No new write path; no Rust change.
  - Q3: on Simple the tray replaces Tracks' three Write buttons; Full keeps them and shows the tray too.
  - B3's words: the planned cut-offs (share of the top score) read "mostly" on 103 of 115 genre bars of the 45
    analysed mixes, where the top three genres sit close. Kept instead: compared with the top one, the top "mostly",
    or "mainly" when the next is within 60% of it; the others "nearly as much" (85%+), "a lot" (60%+), "some"
    (30%+), "a little". On Simple: Mixes' genre and style bars and the track panel's, a sentence above a mix's
    genres, decimals and method notes (genre basis, the psy limit, approachability, loudness range, blend lag) in
    "How this was measured" folds. `term()` gives Camelot, LUFS, LU, hype, gap, confidence and tempo view a
    definition (`held` left out: the lock's tip and the panel's Hold note say it). The tracklist's BPM is one line
    on both modes ("124→144", the speed in the tip); on Simple its Mixing column is a fold in the Genre cell.
  - Checks: every budget met (big: a keystroke 41 ms, Tracks' first rows 447; the collection: 42 and 288). A real
    write on a scratch copy of small, by keyboard over CDP: a grid fix approved, Tab to the tray, Enter, the
    preview with only Grid fixes, Write it, the toast, Undo: the collection and the approval came back. Simple
    shows no Write buttons on Tracks, Full all of them; the snapshot opens offline with no tray; a term takes
    focus and shows its tip, Escape hides it. Contrast: the toast's text 19 and 15:1, its button edges 7.2 and
    4.4:1, and its focus ring takes the toast's text colour (the accent ring was under 3:1 on it in dark). Fixed
    on the way: the toast covered the wrapped tray at 400 px (it now sits above the tray's measured height). No
    Rust change. Shots in `logs/ux/17-7-after` (the shot list gains `tray`, `traytracks`, `toast`, `mixsimple`).
- **2026-12-06, stage 17-8 done (B6 with Q5).** The maintainer kept every choice as built
  (`logs/ux/17-8-review.html`, gitignored).
  - Under 760 px a bottom tab bar (`#tabbar`: Overview, Tracks, Hype, Mixes, More) replaces the header's scrolling
    tabs; the header keeps the logo, the search field and View on one line. More opens a bottom sheet with the other
    tabs, built from `#nav`, so Simple's (no Files), a snapshot's (Colours, Tempo view) and the Setup dot carry over.
  - From the bottom up: the tab bar, the tray, the selection bar while rows are ticked (one row that scrolls
    sideways, its right edge fading); the toast above them all. `stack()` measures each, and `main`'s page is padded
    for all three.
  - Tracks rows are cards on the same `<tr>` (CSS grid): colour edge and the colour's name, title, artist,
    BPM · key, the hype badge, whatever columns are picked; the heads become a row of sort buttons and the page
    scrolls instead of the table (5,000 tracks: 200 drawn, more as you scroll). Hype, one of the bar's four tabs,
    gets the same cards: at 400 px its Stars and Plays pushed the track names off the screen (they stay on a
    computer). Filters in one "Filters (n)" sheet (Simple's folded ones included); Full's Write buttons are hidden
    there (the tray holds them).
  - The track panel fills the screen with a ← back button; closing it (←, ✕) returns the focus to the track's row
    (it stayed on a button in the hidden panel before, on every width).
  - Checks: no tab wider than the screen at 400 px, light and dark, Simple and Full. Keyboard only over CDP with
    real keys: Filters and More open, Tab goes in, Escape closes and returns the focus, ← back to the row, a More
    link changes tab. Every budget met (big: Tracks' first rows 454 ms, a keystroke 47; the collection: 293 and 43).
    The snapshot opens offline with the bar and cards. Contrast: the selection bar's text 16.5 and 12.6:1, the bar's
    labels 7.7 and 9.7:1, the current tab 5.6:1 (4.7 on its pill); yellow, orange and green card edges in light
    get their swatches' 5.3:1 outline. No Rust change. Shots in `logs/ux/17-8-after` (before: `17-8-before`; the
    shot list gains `phone-tracks`, `phone-hype`, `phone-overview`, `phone-filters`, `phone-more`, `phone-stack`,
    `phone-drawer`: a 400 × 900 screen).
- **2026-12-06, stage 17-9 done (A3 with A4).** Kept as built (`logs/ux/17-9-review.html`, gitignored).
  - The Tracks search takes typed filters. They filter while typed; a space, Enter or leaving the field turns one into
    a chip above the table (click to edit, ✕ to remove). Every filter in use is a chip, the menus' picks too, and the
    menus follow what's typed. `bpm:` is the BPM shown, `ownbpm:` the track's own. Plain words: every one has to match,
    anywhere; quotes are a phrase. `held` is typed `held:any`, so the word can still be searched.
  - A value a filter doesn't take filters nothing and says how to write it; a name no filter has is searched as text.
    An example shows under the field while a filter is typed; the `?` list has a section.
  - The address holds the filters and sort (`#tracks?q=…&sort=…`). An Overview genre's chip now takes the genre off
    (before, its ✕ widened to 2nd genres).
  - "☆ Save view" (while a filter is on; not for words alone, so the list doesn't jump while searching) names the
    filters and sort. Views sit above the table (one sideways row on a phone); clicking the one that's on clears it; ⋯
    changes, renames or removes it, with Undo. In settings.json through `POST /api/views`; read-only in a snapshot.
  - Checks: 37 steps in Chrome with real keys and clicks; the snapshot offline; every budget met (big: Tracks' first
    rows 448 ms, a keystroke 39; the collection: 294 and 38). The Rust suite passes; `node --test web-tests/*.test.mjs`
    is new, in CI on Linux. Shots in `logs/ux/17-9-after` (the shot list gains `typed` and five more like it).
- **2026-12-06, stage 17-10 done (A1 with ⌘K, A7).** The look OK'd as built.
  - The header's field, settled: on Tracks it stays 17-9's filter, with a small ⌘K button; on every other tab it is a
    button that opens the palette, and `/` does the same. On a phone: that button, or More → Search or do….
  - The palette lists saved views, tabs and actions; typing adds tracks, with the best match's group first, and a last
    row "Filter Tracks by …". Places come before actions, so ⌘K then Enter starts no job. A track opens its panel on the
    tab you're on. An action that can't run now says why. A snapshot has tracks and tabs.
  - Actions and Setup's buttons share one function and one condition each (`DO`, `canCues`, …); a job that can't start
    from another tab says so in a toast.
  - Overview's Keys card is the wheel, shaded with the hype ramp (its text contrast is already checked), the counts in
    it. A key shows its tracks and the ones that mix with it. Colours moved under Genres, to balance the wheel's height.
    The panel's small wheel is one link to the same list, the keys written under it. (Later, before 2.0: a click locks the
    key first, and the small wheel goes to a full one in "Mixes well with".)
  - Checks: 66 steps in Chrome with real keys and clicks, at 1024, 1280 and 400 px, the snapshot offline; no script
    errors; every budget met (big: Tracks' first rows 449 ms, a keystroke 39; the collection: 296 and 37). In the
    palette, a keystroke over 5,000 tracks takes 2–18 ms. `node --test` gains `fuzzy.test.mjs`. No Rust change.
    Shots in `logs/ux/17-10-after` (the shot list gains `palette` and `palette-find`).
- **2026-12-06, stage 17-11 done (A8, B1).** The look OK'd as built.
  - The next step (B1): hidden on the Setup tab, which has the steps themselves. A scan counts as done once 90% of the DJ
    app's tracks are scanned, so one stopped early says "Scan the rest". Without a DJ app's library, its step can be
    passed over by scanning a folder. "First sync": a sync job that ended well, or the traces of an earlier write (a
    backup, a sync's record). After it the strip comes back only if the models are missing or nothing is scanned.
    After its ×, a toast with Undo, and a link on Setup while there are steps left.
  - Time: 4.2 s a track until a scan of 10 or more tracks has run; then that scan's own pace.
  - Mix strips (A8): the same hype and colours as the mix's timeline (439 segments of 18 mixes compared, none differ).
    A mix without hype shows its loudness in grey. The strip is also in words: the row's tip, read out with the row.
  - Two ticked: `#mixes/~compare/…`, so Back and a reload work; a third tick takes the first one's place. Under the
    timelines, a table of both (length, tracks, hype, colours, genre, mood, loudness).
  - Checks: 106 steps in Chrome with real keys and clicks, at 400, 1024 and 1280 px, the snapshot offline; no script
    errors; the suite; every budget met (Mixes: a switch 105 ms, `/api/saved` 57 ms). `node --test` gains
    `nextstep.test.mjs`. Shots in `logs/ux/17-11-after` (the shot list gains `nextstep`, `nextstep-scan`,
    `nextstep-models` and `mixes-compare`). The suite needs `TRACK_ANALYZER_TENSORFLOW` set to
    `target/tf-2.15/libtensorflow.dylib` on a Mac, or `nets`' three tests fail.
- **2026-12-06, stage 17-12 done (B2, A5).**
  - The sentences (B2): bars as planned, with three additions. Two genres in a colour must also hold 1.25 times their share
    of every track (on the test collection three colours passed 60% only because those genres are 53% of everything; one is
    left); tempo needs 20 tracks with a BPM, a colour 10 tracks. The tempo window is the tile's (two 5-BPM bins), so
    the two agree. Recordings count in none. `colour:differs` is a new typed filter (and an entry in the All tracks menu).
  - Set colour (A5): any of the seven colours on any ticked track in the DJ app, marked as a recolour and written by the existing
    marked-colours job (backup, preview, undo), also without a colour model of one's own. A track recoloured elsewhere
    since loses its mark. "Leave as it is" takes it back. Not in a tempo view, which has no tray.
  - Approve suggested cues: only new cues into free slots, the best first; never a move, a loop or a track with cues
    approved already. About 80 ms a track, with a count and Stop; Undo clears them.
  - The four hold buttons became one Hold menu, so the bar fits one row at 1024 px.
  - Fixed on the way: Tracks showed both header search fields since 17-10 (a CSS rule beat `hidden`); pressing "Write it" in a
    preview threw a harmless script error; the recolour preview listed the colour model's accuracy.
  - Checks: 34 steps in Chrome with real keys and clicks on a throwaway copy of the test collection, a real write and
    its undo included, 400 to 1280 px, the snapshot; no script errors; the suite (491 tests); every budget met
    (`/api/stats` 9 → 36 ms on the test collection). `node --test` gains `selection.test.mjs`. Shots in
    `logs/ux/17-12-after` (the shot list gains `findings`, `findings-all` and `selection`).
- **2026-12-06, stage 17-13 done (A6, B7).**
  - The dock (A6): floats until Dock is pressed (decided), from 1440 px, on every tab with a track list. It starts 600 px wide,
    at least 440, and leaves the page 700; drag the handle, or ← → Home End on it, double-click for 600. A click on the
    page keeps it open; another tab, ✕ or Esc closes it. ‹ › are in the floating panel and on phones too (where "?" gave its place).
  - Jobs (B7): the counters hand the server numbers (a marked line, as errors already did); the time left runs down between
    them. A job that ended well has a toast instead of the green bar; it stays until someone uses the page, then 10 s.
  - Recent changes: the page's own writes with their size, and any other write by the backup it left (terminal, or from before
    this stage: "A change to Traktor"). Undone by whatever way, a row says so, and the one before it gets the Undo when its own is still possible.
    App updates aren't listed (their card has its own way back). Four rows show, the rest fold.
  - Fixed on the way: a toast on a phone was half as wide as it could be; the phone's job bar cut off the time left.
  - Checks: in Chrome with real keys and clicks, the dock (27 steps, also on 5,000 tracks and in a snapshot), the canvases' redraw while
    dragging, the toast, a phone, and on a throwaway copy a real sync and an edit, each undone from Recent changes; no script errors; the suite
    (503 tests, 12 of them new, most in `page_history.rs` and `webhistory.rs`); `node --test` gains `history.test.mjs`; every budget met. Shots in `logs/ux/17-13-after`
    (the shot list gains `docked`, `docked-tray`, `jobleft`, `jobend` and `changes`).
- **2026-12-06, stage 17-14 done (L4's cover art, Q4).**
  - Covers on Tracks, Hype, Colours, "Mixes well with" and the track panel: 36 px, 20 in compact rows, 48 in the panel.
    No cover (or a snapshot): the title's initials on a tint of the track's colour. View (and the palette) has Cover art: Show / Hide,
    per browser as the rows and theme are. Not on a mix report's tracklist (its tracks may not be in the collection).
  - The colour edge is on desktop rows too (Tracks, Hype), only while the Colour column is shown: never colour alone.
  - Reads MP3, WAV, AIFF, FLAC and MP4; Ogg, Opus and WMA get the tile. No new dependency (the `image` crate came with Rekordbox).
  - Speed: the first pass took a keystroke to 50 ms on 5,000 tracks, so Tracks draws 120 rows at a time, not 200: now 37 ms
    (the collection 32), Tracks' first rows 450 and 299. A thumbnail takes about 10 ms to make and 0.5 to serve; 490 tracks take 4 MB.
  - Checks: the suite (512 tests); `node --test` gains `art.test.mjs`; every budget met; in Chrome, the setting by keys
    and across a reload, a redraw, a snapshot offline, no script errors; the tile's text at least 7.3:1. `ux.py shots` of Hype comes out empty
    from 17-8 on (a full-page capture flips the phone query, and Hype reloads): the page itself is fine.
- **2026-12-06, stage 17-15 done (S2's rest, S3, the guide).**
  - S2's rest: nothing to do. Every budget was met before and after (5,000 tracks: Tracks' first rows 439 ms, a keystroke 38,
    Setup 206), so `/api/update` and the size of the tracks answer stay as they are.
  - S3, what the audit of every tab found, all fixed:
    - Colours greeted anyone who hadn't learned their colours with two errors naming terminal commands: now one message with a
      link to that step on Setup (`#setup/colours`). More of the command line's hints are reworded (`forPage`, in `errBox` too).
    - The track panel's "Run: dj-track-analyzer cues scan" is a **Listen to this track** button.
    - Hype reloaded itself whenever the window crossed 760 px (so `ux.py shots` of it came out blank): it redraws in place.
    - A tempo view with no colours heard showed an empty table and "0 / 0": now it says to scan the view again.
    - Contrast under 4.5:1: the count on the open tab, small text on the open row, a done step's tick in dark, Setup's blocked
      steps, the grid view's yellow words, dark `--text-3`. About 20 fields had no name for a screen reader.
    - Small: cut-off genre names got their "…", Mixes' Delete… no longer drops under the title, its Mixing column isn't a
      word wide, bigger tick boxes on a phone, "1 matches", "match (none)", a cue training's file called a colour model.
  - Nothing found: security (hosts, origins, bad input), sideways scrolling at 390 px, script errors on any tab, quick
    switching between tabs, an offline snapshot.
  - The guide has Finding anything, Simple / Full and View, Keyboard keys, and the rest of 17-4 to 17-14's features where they're used.
    `docs/img` is re-shot. `readme_shots` keeps real covers and remixers' names out (covers came with 17-14; a title kept what it had
    in brackets) and follows the panel's new order. No new setting, so docs/commands is unchanged.
  - Checks: the suite (513 tests, one new), `node --test` (35), `ref_coverage.py`, `doc_drift.py`.
- **2026-12-06, after 17-15: mixes in the palette (asked for while trying 2.0).** The look OK'd.
  - Found by date or name, or by a track played in one, which opens at that track's row; "rain nov" narrows by both. Newest first.
  - `/api/saved` gives each mix's tracks. Tests: `mixfind.test.mjs`, and `page_mix.rs`' list test has the tracks.
    The shot list gains `palette-mixes`, `palette-dates` and `mix-found`.
