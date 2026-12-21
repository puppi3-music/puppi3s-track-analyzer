# Core: analysis, CLI, scan, Traktor (1.x: analysis.py, cli.py, collection.py, traktor.py)

Detail moved out of CLAUDE.md so it loads only when needed. Code is the source of truth.
The Python files and functions named here are 1.x's: CLAUDE.md's table has the Rust files, and a Rust function
names the Python one it ports in its doc comment (`grep -rn resolve_audio crates/`).

- `analysis.py`: config, model loading, caches, `analyze_file`, custom genre training. `find_tool()` (PATH + Homebrew
  folders), `install_hint()` (brew on a Mac, apt on Linux), `rubberband()` (refuses < 3.0: the R3 engine).
  `color_model()` aliases `sys.modules["colors"]` because bundles trained before the package move pickled
  `colors.BlockWeights` under that name.
- `cli.py`: argparse CLI (`main`; no command prints the help). The MCP server (`serve`) was dropped 2026-12-01.
  No Essentia at run time (stage 7): `essentia-tensorflow` is only in the `check` dependency group, for dsp/check.py.
- `collection.py`: `scan` (resumable, parallel spawn workers, SQLite `collection.db`), CSV export,
  `tag`/`untag` (crates/tags, mutagen's bytes; mutagen with python=True; originals backed up in `original_tags` table), search, mix suggestions, `regenre`
  (genres again from cached scores + current dj_genres.json; reproduces scan exactly).
  Its scan side (schema, find_audio, to_row, save_row, Traktor's BPM/key on rows, the CSV) runs in Rust
  (crates/library collection.rs, docs/RUST.md stage 13-2); holds, hand values, feedback, colour guesses, tag/untag,
  summary, search and mix suggestions too (colledit.rs, stage 13-3); the scan loop too (scanloop.rs, stage 13-4: the
  worker pool, `analyze_file`, hype and the genre models are hooks back into Python until the Rust shell).
  Scan forgets a row when its file is gone for good (`missing_for_good`: an unplugged drive's rows stay), when it's
  under a scanned folder and not found, and (with `--traktor`, `ScanOpts::forget_unlisted`, 1.5.0's #89) when it's in
  no DJ app and under no scanned folder, file still there: the apps are the source of truth. Skipped while an app
  that's here can't be read (scanhost.rs `dj_tracks`' unread list) and by `colors apply`'s folderless scan
  (colorapply.rs: folder-only tracks would go).
- **What a scan redoes for tracks already scanned** (scanloop.rs hooks `bpm_changed`, `unfitted_bpms`, `missing_keys`): the genres of those
  whose COALESCE(traktor_bpm, bpm) changed, from the cached scores (native.rs `regenre_at_new_bpm`, also after
  `edit --bpm` / `--clear bpm`), the fitted BPM of tracks without one (`unfitted_bpms` → app/bpmfit.rs `catch_up`: decoded and
  fitted on worker processes, no models; pipeline.md "Our BPM is fitted"), and the CNN key of those without one (`fill_keys`, shared with `keys`).
- **Audio fingerprints** (scanloop.rs `keep_same_sound`): collection.db's `audio_print` (path, scanned_at, print) is SHA-1 of the
  first audio stream's format and packets, not decoded (`audio::audio_bytes`): no tags, cover or date. A scanned file with
  another size or date and the same print isn't analysed: its row gets the new size, date and tags, its cache rows the new
  key. A print counts only while its scanned_at is the row's; a scan saves the missing ones for files still as their rows say;
  a file without one and with only a new date counts as the same sound by its size (not WAV or AIFF: size is only length).
  Checked on copies of 490 MP3s and one each of FLAC, WAV, AIFF, M4A, OGG, Opus, retagged and redated: 8 s, 3 analysed for
  nothing (an ID3v1 tag's change can reach the last packet), every changed sound caught.
  Another print drops the file's cached analysis. A tempo view's collection.db has its own `audio_print` (`same_sounds`); for a view from
  before that (2026-12-10), the normal library's print counts when it's older than the view's row, then the size as above.
- **Old Traktor backups** (`app/tidy.rs`, `write::spare_backups`): `tk::save` and the tempo view's settings write call `tidy::after_write`,
  which keeps the newest N of each kind (writes, `before-set-`, `before-tempo-view-`, Traktor Settings.tsi's), undone ones counted apart, plus
  every backup named in sync-last.json and copy-last.json. N is settings.json's `traktor_backups` (10, 20, 50 or "all"); without it
  nothing is deleted and Setup asks (POST /api/traktor/backups, `dry_run` = what would go). Only names that are exactly prefix + stamp count,
  so a user's renamed copy stays. `webhistory::settle` first saves "undone" for writes known as undone only by their `.restored` backup.
- `traktor.py`: `traktor` command. `find_collection()`: `--nml`, else the Setup tab's choice (`data/settings.json` via
  `analysis.app_setting`; POST /api/traktor/collection: `web.pick_file` = the system's file dialog run by the server,
  osascript / PowerShell / zenity, or a pasted path, `check_collection`), else the newest in `documents_dirs()` (on
  Windows also the real Documents folder via SHGetKnownFolderPath and OneDrive's); `newer_collection()` offers a newer
  Traktor version's. `TESTED_TRAKTOR` / `TESTED_FORMATS` (NML VERSION): above them Setup says "not verified yet"
  (`collection_version`) and `_save` logs `untested_note` on every write and preview; raise them after checking a new
  Traktor version for real. A "Traktor 4.5.0 copy" folder loses to "Traktor 4.5.0" (`_version_key`). The NML text helpers, reads and the writers sync, write_hype, set_track, set_colors and set_genres run in Rust (crates/library, docs/RUST.md stage 9; `python=True` / `python_only()` is the Python reference). Surgical text edits of collection.nml (never a full XML rewrite),
  timestamped backups (old ones: `tidy.rs`, below) + `--undo` (refuses if the NML changed since our write, via a `.written-sha1` file next to
  the backup; `--force` overrides), refuses while Traktor runs (`check_closed(dry_run)`, used by every NML writer;
  `running_state()`: pgrep, on Windows tasklist's list read through the process snapshot API (`library::write::tasklist`;
  the tasklist command took 0.4 s a call on CI, and is only the fallback), None when it can't tell. Never assumed closed: in a container
  (`CONTAINER` = TRACK_ANALYZER_CONTAINER=1, pgrep can't see Traktor) or when the check fails, it needs a y in a terminal,
  TRACK_ANALYZER_TRAKTOR_CLOSED=1, or the page's answer (`page_answer`; else `ConfirmClosed` → web 409
  {confirm: "traktor_closed"}, the page's `postJSON` asks and resends with traktor_closed; jobs check before starting). Sets INFO GENRE (from the files' tags; `--genres-from-analysis` / the page's "only in Traktor": `multi_genre` of the DB row, a hand genre as typed, files untouched), INFO COLOR (only where
  missing unless `--overwrite-colors`), and a "Genres (Track Analyzer)" Smartlist folder, only for
  `known_genres()` = dj_genres.json names + trained genres (shop tags like "melodic techno, indie dance" would
  otherwise become ~100 Smartlists). A list whose genre no file's tag has any more goes (`smartlists_removed`, and in the preview). `track_info()` reads Traktor's TEMPO BPM and MUSICAL_KEY (0-11 = C..B major,
  12-23 = C..B minor; INFO KEY is Open Key display text). Also `collection_tracks()` for `scan --traktor` and
  `recording_dirs()` (skips recordings + samples; with it `own_list_files()`: the files in Traktor's `_RECORDINGS`
  and `_LOOPS` lists, wherever they are, via `tk::recording_files`; Rekordbox's own folders too, rekordbox.md; `mac_path()` converts the .tsi's colon-style paths like
  `"Macintosh HD:Users:Shared:Traktor:Samples:"`; Windows Traktor's plain `C:\…` paths pass through).
  `location_paths()`: a drive-letter VOLUME (`"C:"`, Windows Traktor) gives `C:\…`; folder checks go through
  `collection.under()` (any case and `/` or `\` on Windows).

## Traktor NML facts (verified on real Traktor 4 files)
- Smartlist node: `<NODE TYPE="SMARTLIST" NAME="X"><SMARTLIST UUID="hex"><SEARCH_EXPRESSION VERSION="1" QUERY="$GENRE % &quot;X&quot;"></SEARCH_EXPRESSION></SMARTLIST></NODE>`.
  `%` contains, `!%` not contains, `&` and, `|` or. Brackets reportedly don't work.
- LOCATION: `DIR="/:Users/:me/:Music/:" FILE="x.mp3" VOLUME="Macintosh HD"`; other drives → /Volumes/<VOLUME>.
- Playlists point at tracks by PRIMARYKEY KEY = VOLUME+DIR+FILE: relinking a moved file (sync step `tracks`, `trackfiles.py`) rewrites those keys too; a new ENTRY bumps COLLECTION ENTRIES. VOLUMEID is copied from a track already on that volume (none → left for Traktor to import).
- Real Traktor format uses explicit close tags and `standalone="no"`; keep edits textual.
- **Generated stems (Traktor 4, found 2026-12-12):** a track's stem is `<stems folder>/<shard>/<ID>.stem.mp4`; nothing in
  the NML points at it. ID = Traktor's MD5 variant of the entry's AUDIO_ID (base64-decoded, 256 bytes): MD5's
  compression over the four 64-byte blocks, then one more compression of an all-zero 64-byte block instead of MD5's
  padding (0x80 + length). The four state words are written each as 7 characters of `A–Z0–5`, low 5 bits first (so
  characters 7, 14, 21 and 28 are A–D). Shard = first word & 127, 3 digits. The same ID names the track's
  `Transients/` and `Stripes/` files. INFO `FLAGS` bit 64 = "has stems". So a stem's link breaks when Traktor
  re-reads a changed file and gets a different AUDIO_ID; the stem stays on disk under the old ID. Source:
  TraktorBuddy's `TraktorHash.py` (GPL-3; algorithm only, no code taken); checked on all 515 entries of the test
  collection against NUO-STEMS 4's own result.
  The repair (2.1.0): `stems` (crates/app/src/stems.rs, library/src/stems.rs). Stems folder = Traktor's setting
  `Browser.Dir.GeneratedStems`. An orphan = a stem file no entry's ID names (also one in the wrong shard folder);
  matched to entries by artist, title and length: one fit = a clear move, more = picked by hand (`--only OLD=NEW`),
  none (or the track has a new stem) = left over. `--fix` renames (never deletes) and sets bit 64 (never clears it),
  also where only the flag is missing; backup `collection.nml.before-stems-*` (its own prefix: `traktor --undo`
  wouldn't move the files back) + `stems-last.json` for `--undo`, which refuses unless that backup is still the
  newest of its kind. `--trash`: left-overs to the Trash / Recycle Bin, no NML change, not undone. Fix and undo
  refuse while Traktor runs; the check and trash don't. Page side: Setup's "Stem links in Traktor" row and dialog,
  jobs stems_fix / stems_undo / stems_trash, GET /api/stems: docs/notes/web.md "Stem links".
