# Rekordbox: what's in master.db and the ANLZ files (stage 0 spike, 2026-11-02)

Read-only findings, so the Rekordbox code (1.x's `rekordbox.py`, now `crates/library/rekordbox.rs`) doesn't have to guess. Checked with pyrekordbox 0.5.0 on a copy of a
Rekordbox 7.2.18 library (about 470 tracks, synced from Traktor by Lexicon, so the same files exist in both apps),
in the Docker test image. Nothing has been written to Rekordbox yet. Plan: stages 1–4 in the `rekordbox` branch.

## Opening the database
- `pyrekordbox.MasterDatabase(path=…/master.db, db_dir=<folder holding share/>)` unlocks the database itself (no
  key from the user). It works on Linux too: it warns "OS linux not supported" but reads a copied database fine.
- SQLite needs a writable folder even for reads (journal files): a read-only mount fails with "unable to open
  database file". Read from a copy, or from the real folder.
- Rows with `rb_local_deleted = 1` are deleted tracks (here, Rekordbox's own sampler one-shots): skip them.
- `masterPlaylists6.xml` sits next to master.db; pyrekordbox warns if it's missing.
- History tables were empty in this library (it was never played in Rekordbox), so tracklists are still unchecked.
- Processes: only `rekordbox` means the app is open. `rekordboxAgent` can run on its own and must not count.

## Track fields (`djmdContent`)
- `FolderPath`: the full POSIX path of the file. 447 of 471 rows matched Traktor's LOCATION paths after NFC
  normalisation.
- `BPM`: an integer, BPM × 100 (12800 = 128.00). It matched Traktor's TEMPO on every track but one (161.38 vs 121).
- `KeyID` → `djmdKey.ScaleName`: **free text**, in whatever notation was imported. Here it's Open Key in a
  Rekordbox-ish spelling: `1M` = Am, `1D` = C (`M` = minor = Open Key "m", `D` = major = "d"), all 24 seen.
  Rekordbox's own analysis writes names like `Am` / `Db` (flats but F#). A reader has to parse all three notations (classic,
  Open Key, Camelot) and must not trust the ID numbers.
- `ColorID` → `djmdColor`: 8 fixed colours, IDs 1–8 = Pink, Red, Orange, Yellow, Green, Aqua, Blue, Purple; 0 = none.
- `GenreID` → `djmdGenre.Name`, `Commnt` = the comment text, `Rating` 0–5 (0 = none).
- `AnalysisDataPath`: the ANLZ path, relative to `share/` (`/PIONEER/USBANLZ/xxx/<uuid>/ANLZ0000.DAT`).

## Playlists (`djmdPlaylist`)
- `Attribute`: 0 = playlist, 1 = folder, 4 = smart playlist. `ParentID` = "root" or a folder's ID.
- A smart playlist's rules are XML in `SmartList`:
  `<NODE Id="…" AutomaticUpdate="0" LogicalOperator="1"><CONDITION Operator="1" PropertyName="rating" ValueLeft="5" …/></NODE>`.
  The genre condition still needs checking (which `PropertyName`/`Operator` means "genre contains").

## Cues (`djmdCue`)
- `InMsec` / `OutMsec` in milliseconds; `OutMsec` = -1 for a plain cue, > 0 for a loop.
- `Kind`: 0 = memory cue; hot cues A–H are **1, 2, 3, 5, 6, 7, 8, 9** (4 is skipped). Checked against Traktor's
  HOTCUE 0–7 on the same tracks. Lexicon wrote every hot cue twice (hot cue + memory cue at the same spot), so
  counts from a Lexicon-synced library are doubled.
- `Comment` = the cue name; `Color` / `ColorTableIndex` = the cue colour.
- **The cues live in the database.** The tracks' ANLZ PCOB/PCO2 sections were empty while `djmdCue` had their cues.
  So Rekordbox 7 shows cues from the DB, and writing cues means `djmdCue` rows. The ANLZ copies only matter for USB
  exports, and Rekordbox writes those itself.
- MP3 timing: for the same cue, Traktor's position minus Rekordbox's has a **median of +26.5 ms** (5,740 cues,
  range -10 to +95 ms). That is about one MP3 frame (1,152 samples ≈ 26 ms at 44.1 kHz), the usual decoder-delay
  difference. Compare with `traktor.audio_offset` per file before writing cues. This library had only MP3s:
  FLAC/WAV/AIFF are unchecked.

## Beat grid (ANLZ `.DAT` → PQTZ)
- One entry per beat: (bar position 1–4, BPM, time in seconds). Examples: 628 beats at 126.00, first beat at
  0.191 s; another track starts on beat 4 at 0.066 s. A constant-tempo track repeats one BPM. A grid can hold
  several tempos, which Traktor's single anchor + BPM can't.
- The grid exists **only** in ANLZ (no DB table), so fixing grids means rebuilding PQTZ. That's not tried yet:
  stays optional and experimental, off by default (see the plan).
- Each live track had all three files: `.DAT` (PPTH, PVBR, PQTZ, PWAV, PWV2, PCOB×2), `.EXT` (PWV3, PCOB×2,
  PCO2×2, PWV5, PWV4), `.2EX` (PWV7, PWV6, PWVC). pyrekordbox 0.5.0 parsed all of them.

## Rust (stage 10, docs/RUST.md)
- master.db opens in Rust with SQLCipher and the fixed key (`crates/library/src/rekordbox.rs`); pyrekordbox stays the
  reference and the fallback. Values come as SQLite stores them: on this library pyrekordbox's rows and ours match.
- rbox 0.3.1's models don't fit this app: they sort playlists, and real rows have NULLs its models refuse.

## Stage 3: cues and grids (2026-11-03)
- `rekordbox.grids()` gives `cues.grids()`'s shape: BPM from djmdContent (÷ 100), `grid_ms` = first beat 1 in PQTZ,
  cues from djmdCue (memory cues hotcue -1). MP3 times get +1 frame (1,152 samples at the file's SampleRate) to land
  on Traktor's timeline, from the median above; not checked per file.
- `cues apply` writes plans as djmdCue rows (new rows: generated ID, UUID, ContentUUID; frame/MPEG fields 0,
  Color -1), backup + undo as in stage 2. Whether Rekordbox 7 shows the new rows unchanged is for the user's first
  test on a copy.
- `grids apply` was refused at first; it now rewrites PQTZ and moves the cues (see Checked later).

## Stage 4: sets, History, tempo view
- `set --traktor` / `set --remove` and `crates` write plain playlists into "Sets (Track Analyzer)" /
  "Crates (Track Analyzer)" (`rekordbox.write_playlists`: same name replaced in its place, left alone when its tracks and order are the same, empty
  folder removed), backup + undo.
- History: `rekordbox.histories()` reads djmdHistory/djmdSongHistory. Rekordbox stores only the order and each
  row's created_at (written at load), no deck or play length: a play's length runs to the next row's time (the
  last gets 7 min). `analyze --tracklist auto` picks the History playlist overlapping the recording most;
  `set --arc mine` learns from these too. mixreport reads only our saved mix analyses, so it needed nothing.
- Tempo view (`tempo load` / `native`): the same swap as Traktor's, in master.db: the view's genre, your colour
  moved by the model's shift, and Hype in Comments; the values replaced are kept in data/tempo-loaded.json
  (`"app": "rekordbox"`), and `native` puts back only fields still holding the view's value. No master clock or
  genre folder to switch (the genre smart playlists follow the genres).
- OneLibrary USB export: left out.

## Checked in real Rekordbox 7
- Our writes (sync, cues apply, set/crates) open cleanly in Rekordbox 7; genre smart playlists show the right tracks.
- Added `djmdCue` rows load; a FLAC's cues land on the beat (no offset for non-MP3 files).
- Real History rows: `--tracklist auto` picks the right session and places the tracks (a 12+ min Audacity recording
  with the start time typed on the page; recordings under 12 min are treated as tracks, by design).

## Checked later
- Windows paths and `grids apply` (PQTZ rewriting): checked by the user 2026-11-03.

## Still open
- Do synced loops show in Rekordbox's sampler ("All Samples")? If not, IDEAS stage B (sampler tree).
- MP3 +1-frame cue offset: from a median, not checked per file.

## Rekordbox's own files (2026-12-21)
- `rekordbox3.settings` (`~/Library/Application Support/Pioneer/rekordbox6/` on a Mac, `%APPDATA%\Pioneer\rekordbox6\` on
  Windows; Rekordbox 7 keeps the rekordbox6 folder) is XML, one `<VALUE name="…" val="…"/>` a line. Its folders:
  `RecordSaveDirectory` (mix recordings, default `~/Music/rekordbox/Recording`), `SamplerSaveDirectory` and
  `DrumCaptureSaveDirectory` (both `~/Music/rekordbox/Sampler/Capture` on a real Rekordbox 7: inside the Sampler folder,
  so that folder stays the samples root), also `masterDbDirectory`, `MovedFromCloudDir`, `downloadFolderInflyte`.
- Demo tracks: `~/Music/PioneerDJ/Demo Tracks`, installed with Rekordbox.
- `library::find::rekordbox_own_dirs` reads them (a missing file: the defaults); `tk::left_out` = both apps' own files,
  which every list of either app's tracks leaves out (scan, Upkeep's counts, colours apply, the Lexicon check, stems).

## Stage 1b: what reads Rekordbox now
- Setup tab, step 2: "DJ app: Traktor / Rekordbox" (`POST /api/dj-app`, saved as `dj_app`), and for Rekordbox its
  master.db (`POST /api/rekordbox/database`: Browse…, pasted path, or find automatically). `jobs.dj_app_status()`.
- Through `library`: scan's DJ-app tracks (`--traktor`), the BPM/key comparison (`load_traktor_info`), learning
  genres from playlists or the Genre field (mygenres). A `--nml` path is Traktor's: with Rekordbox it's ignored.
- (At 1b, writes, colours, cues, grids, tempo view and set plans were still Traktor only; stages 2–4 added them all.)
- `pyrekordbox>=0.5.0` is a main dependency; CI now also runs the tests on macOS (macos-latest, Apple Silicon).

## Real-library check (2026-11-03, copy of the user's Rekordbox 7 master.db, 455 tracks)
- Reads: all 455 paths exist, keys all map to Camelot (8 without a key), 6239 cues on 450 tracks, 100 genre rows of
  free-form Beatport/Lexicon text. History was empty (0 rows): plays had not been saved into master.db (mtime Sep 16).
- pyrekordbox's `close()` leaves the engine's connection open: a commit may not be in master.db yet, so the undo
  mark was the old sha1 and undo refused. `close_database()` disposes the engine too; use it, never `master.close()`.
- Every write (sync, set, crates, tempo load → native) re-read correctly and undid byte-for-byte (master.db and
  masterPlaylists6.xml), no journal files left. Tempo native leaves the view's extra genre rows (unused) in djmdGenre.

## Writes in Rust (stage 10b-1)
- `_write(..., rs=True)` writers run their `change(master)` on `_RsMaster` (crates/library `rbwrite.rs`), which
  leaves the tables, USNs and masterPlaylists6.xml as pyrekordbox would; the details are in docs/RUST.md 10b-1.
- Rekordbox 7 keeps many playlists out of masterPlaylists6.xml (about 50 in a real library): deleting one is not an
  error. `rekordbox.fixed(now, seed)` fixes a write's clock and IDs (the gate uses it).

## Parity with Traktor (audit 2026-12-21, code read on release-2.1.0 at 822d201)
Rule: Rekordbox works as much like Traktor as it can. Each Traktor behaviour, its Rekordbox counterpart and a verdict:
**matches**, **gap** (what's missing, where), **can't match** (why). Read in the code; the live checks
(`.claude/skills/audit-sync`) weren't run for this: their last baseline (2026-12-20) has sync, copy, locks, stems and undo
right on both apps.

| Area | Traktor | Rekordbox | Verdict |
|---|---|---|---|
| Scan | the collection's tracks, `forget_unlisted`, own files left out | master.db's, the same rules (`scanhost::dj_tracks`, `tk::left_out`) | matches |
| Sync: tracks, colours, genres + Smartlists, genre picks, hype, crates, samples | `native::sync` steps | `rbsync` steps, smart playlists, sampler folder | matches |
| Sync: keys chosen by ear | step `keys` writes MUSICAL_KEY + INFO KEY (`keypicks::step`) | step `keys` writes djmdContent.KeyID, finding or making the djmdKey row in Rekordbox's own notation (`rbsync::set_keys`, `keypicks::step`) | **matches** (fixed 2026-12-21) |
| Sync: cues | free slots, approvals | djmdCue rows, Kind 1-3, 5-9, MP3 +1 frame | matches (the MP3 offset is from a median, still open) |
| Sync: grids | anchor + BPM | PQTZ rewrite, cues moved; needs the track's ANLZ (analysed in Rekordbox once), else skipped with the reason | matches |
| Sync: stems as DJ tools | BPM, key and the track's grid, locked | BPM and key on the first sync; once Rekordbox has analysed them a later sync writes the track's grid and BPM into each (`rbsync::stem_grid`, `stem_grids`) | **matches** from the sync after Rekordbox's analysis (no ANLZ to write into before); no lock in Rekordbox, so the track's grid goes back whenever they differ (fixed 2026-12-21) |
| Copy, the other app into the chosen one | Rekordbox → Traktor: tracks, genres, colours, cues, playlists, samples | Traktor → Rekordbox: the same and grids; Rekordbox → Traktor grids too (`copy_grids`, `library::cues::grid_set`) | **matches**, steady grids; a multi-tempo one is listed as left out with the reason (can't match: Traktor's grid is one tempo) (fixed 2026-12-21) |
| Crates, sets, Smartlists | folders in the NML, undo | playlists in "Crates/Sets (Track Analyzer)", smart playlists for genres, undo | matches |
| Cues and grids by hand (approve, apply, undo) | `cues`, `grids`, gridcheck.js | the same, backup of master.db and the ANLZ files | matches; errors say "Traktor" (below) |
| Tempo view: load, back to normal, with Lexicon | `tempo load` / `native`, `--lexicon` | `tempo_load_rb`, the same state file, `--lexicon` too (lexicon.rs:458) | matches |
| Tempo view: switch straight to another | `tempo load --switch`, `--previous` | `rbsync::tempo_switch`: back to normal and the new view in one write, one backup (`native::switch_views_rb`) | **matches** (fixed 2026-12-21) |
| Tempo view: master clock | Settings.tsi's clock switched | none | can't match: no Rekordbox setting known to hold a master tempo |
| Colours apply, explain, train | `colorapply`, `colors` | `rb_colours`, the same, refused under a view | matches; `colors` explain's error says "Traktor" |
| Tags in files (`tag`, `untag`) | files only | files only | matches |
| Names fixed in the files (`names`) | Traktor's entries corrected too, or it reads the old tags back (native.rs:655) | djmdContent.Title and its djmdArtist row set, where Rekordbox still shows the old name (`rbsync::set_names`) | **matches** (fixed 2026-12-21) |
| File times (`traktor --restamp`, the header warning) | Traktor re-reads tags when a file's date moves | refused: Rekordbox doesn't (native.rs:4099) | not needed |
| Upkeep counts | tracks, missing, coloured, cued (+ with_grid, unused by the page) | tracks, missing, coloured, cued (`rb_status`) | matches |
| Upkeep: old backups | the user picks how many (10/20/50/all), the last sync's and copy's undo backups always kept (tidy.rs) | the same choice (`tidy::rb_keep`), the last sync's backups kept (`rbwrite::backup`'s `needed`), the dialog worded per app | **matches** (fixed 2026-12-21) |
| Upkeep: "not verified yet" note | `TESTED_TRAKTOR` / `TESTED_FORMATS`, `untested_note` on every write | `TESTED_REKORDBOX` (7.3.0) against `find::rekordbox_version` (rekordbox3.settings' LaunchedVersion), noted on every write and on Setup/Upkeep | **matches** (fixed 2026-12-21) |
| Upkeep: stem links, stem check, Make stems for Traktor | stems.rs, stemsmake.rs | no row; the dialog says Rekordbox splits live | can't match: Rekordbox reads no stem files (stems.md "Other DJ apps") |
| Lexicon check (header: tracks not in Lexicon yet) | `lexicon_missing` | master.db's live paths, minus the apps' own files | **matches** (fixed 2026-12-21) |
| Player's stems | Traktor's stem file, or a `stems --make` run's | none (stemcache.rs `for_player`, deck.js:95) | can't match, by design: the player plays only what the DJ app will |
| Mixes: the recordings list | `Browser.Dir.Recordings` (webread.rs:800 `recording_folders`) | both apps' recordings folders, the chosen app's first (`find::rekordbox_own_dirs`) | **matches**; a Rekordbox recording's start time from its name still unchecked on a real file (fixed 2026-12-21) |
| Mixes: tracklist from the history, `set --arc mine` | History/*.nml | djmdSongHistory (`mix::rb_prepare`, `histories`) | matches |
| Backups and undo | timestamped backups, `--undo`, the Upkeep history | rekordbox-backups/, undo, the same history (webhistory.rs) | matches |
| Undo's preview | `/api/undo/preview` compares the NML with the backup | `rbsync::undo_changes`: copies of master.db and the backup compared (tracks and playlists) | **matches** (fixed 2026-12-21) |
| Hand edits on the track panel | colour, genre, hype, key into Traktor | colour, genre, hype and key (`rbsync::set_track`) | **matches** (fixed 2026-12-21) |
| Tracks tab columns | Catalog no., Comment 2, Last played | Original artist, Lyricist, Sample rate; Last played from djmdSongHistory | can't match for Catalog and Comment 2 (no such fields); Last played **matches** (fixed 2026-12-21) |
| "App is running" refusals, tempo-view refusals | `tk::check_closed`, `refuse_if_tempo_view` | `rbsync::check_closed`, its own | matches |
| Errors' wording | — | `native::app_read` / `app_name`: the chosen app's name | **matches** (fixed 2026-12-21) |

### Gaps, ranked (most useful first): all 12 fixed 2026-12-21 (tests named in each row's code)
1. **Copy Rekordbox's grids into Traktor** (native.rs:6063): the only copy step one way only; a Rekordbox user moving to
   Traktor loses their grids. Steady grids only; multi-tempo PQTZ skipped with the reason.
2. **Keys into Rekordbox** (rbsync.rs:2193, native.rs:1145, keycheck.js:99): the key check's choices and hand edits never
   reach Rekordbox. Needs a decision: which notation to write (Rekordbox's own `Am`, or the library's existing one).
3. **Mixes' recordings from Rekordbox's RecordSaveDirectory** (webread.rs:800, mixes.js:239-248): small; the folder is
   read already. A real Rekordbox recording's file name is needed for the start time.
4. **Lexicon check with Rekordbox** (webread.rs:194, library-overview.js:73): small.
5. **Names fixed into Rekordbox's Title and artist** (native.rs:655): medium (djmdArtist rows, backup, undo).
6. **Undo's preview for Rekordbox** (webhistory.rs:271): medium (compare master.db with the backup an undo restores).
7. **Tempo view switch on Rekordbox** (native.rs:3720, 4010): medium; two writes instead of one stacked preview.
8. **Old backups on Rekordbox follow the user's choice**, the last sync's kept (rbsync.rs:18, tidy.rs): small.
9. **Errors that say "Traktor" with Rekordbox chosen** (four lines above): tiny.
10. **Stems DJ tools get their track's grid on a later sync**, once Rekordbox has analysed them: small to medium.
11. **A tested Rekordbox version and a "not verified yet" note**: small, after finding where its version is kept.
12. **Last played column for Rekordbox** from djmdSongHistory: small.

Decisions for the fixes (2026-12-21, the user): all 12 gaps fixed. Keys go into Rekordbox under the djmdKey row that already means
the key, in any notation (`9m`, `4A`, `Fm`); only when there's none, one in Rekordbox's own spelling (`Am`, `Db`, `F#m`: flats but
F#; the audit of 2026-12-21). A grid one MP3 frame from the other app's is left in both directions, listed "check it by ear". A multi-tempo Rekordbox grid isn't copied into Traktor: the preview lists it as left out, with the reason. New
Rekordbox writes are on wherever their Traktor counterparts are, with the same preview, backup and undo.
