# Bugs found and fixed: don't reintroduce

Detail moved out of CLAUDE.md so it loads only when needed. Code is the source of truth.
The Python files and functions named here are 1.x's: CLAUDE.md's table has the Rust files, and a Rust function
names the Python one it ports in its doc comment (`grep -rn resolve_audio crates/`).

- MAEST graph input is `melspectrogram`, NOT Essentia's default `serving_default_melspectrogram`: pass `input=`
  explicitly (`maest_input_name()`). Outputs: `PartitionedCall/Identity_13` = 519 predictions,
  `PartitionedCall/Identity_7` = layer-7 embeddings (768).
- Tag writes change file size/mtime → cache keys are re-keyed (`_rekey_cache`) so analysis isn't lost. For edits
  by Traktor, other taggers or file sync, a key miss falls back to the same path + `ver` = CACHE_VERSION + duration
  within 0.25 s of mutagen's audio length (`_recover_key`; mutagen vs decoded differ ≤ 0.05 s in practice).
  A scan puts the new key's emb row before it asks for MAEST's deep row, so recovery found that row itself, moved nothing
  and MAEST ran again for every file with a new date (1.x too, until 2.0.0b1: 10 tracks 87 s, now 31 s). With a row under
  the current key, the deep row of an older key with byte-identical embedding and styles moves (`store::recover_key`).
  That's only for a track without a fingerprint: with one, a new date or new tags analyse nothing (2.0.0b1; core.md, "Audio
  fingerprints"). Before, size and date alone chose what to analyse, so Syncthing giving 420 files new dates meant a whole scan.
  `analysis.prune_cache` (start of `scan` / `tempo scan`, before workers) drops emb/deep rows nothing can reach:
  other versions, gone-for-good files, older keys once the current key has a row, Syncthing conflict copies
  (`never_read` = `collection.sync_conflict`) and decomposed spellings of a path whose composed one has rows; a file
  whose current key has no row keeps its old ones for recovery. Recordings run through `analyze` keep theirs
  (2026-10-25: 383 native rows → 469 tracks + 10 recordings, 14 at-145, all 469 tracks still hit).
- `refine_bpm` (line fit through the beat grid) was REMOVED: off-grid beats in breakdowns were counted as beats and
  pushed tempos up to 5 BPM high. Vs Traktor on 80 tracks: raw 96% within 1 BPM, with the fit 50%. A robust
  re-anchored fit was no better. Today's fit (2026-12-10, `dsp::bpmfit`) never uses the beats, only the onsets over the whole track:
  don't feed it the ticks.
- Recordings aren't known by folder alone: when the Recordings folder's drive isn't mounted, Traktor saves the mix
  elsewhere (2026-12-21: three in /Users/Shared) and the scan analysed them as tracks. The files in Traktor's
  `_RECORDINGS` and `_LOOPS` lists are left out too (`traktor::own_list_files`, `tk::recording_files`), earlier results
  removed; the page's counts, the Lexicon check and stems skip them the same way. `--include-recordings` keeps them.
  Rekordbox's side (fixed 2026-12-21): only `~/Music/rekordbox/Sampler` was left out, and only from Rekordbox's own list.
  Its folders come from its settings file (`find::rekordbox_own_dirs`: `RecordSaveDirectory`, `SamplerSaveDirectory`,
  `DrumCaptureSaveDirectory` in rekordbox3.settings, plus the defaults and `~/Music/PioneerDJ/Demo Tracks`), and every
  list of either app's tracks leaves out both apps' own files (`tk::left_out`; the scan's `reads` and `dj_tracks`). The
  copy (`native::rb_sorted_out`, both ways) missed Traktor's `_RECORDINGS`/`_LOOPS` files and Rekordbox's recordings:
  recordings are counted as left out, loops and drum captures go to the samples step. Tests: collection_write.rs
  `rekordboxs_own_files_are_left_out_whichever_app_is_chosen`, sync.rs `copy_leaves_out_both_apps_own_files`, find.rs
  `rekordbox_own_folders`, plans.rs `sorted_out_both_apps_own_files`.
- Colour confidence used to be 1 − 2·|pos − round(pos)|, which gave the model's hedges (pos ≈ 4.0) confidence 1.0.
- Smartlist exclusions match the other genre's full name ("Techno" excludes "Melodic House & Techno").
- `scan --write-tags`: Traktor's BPM/key must be attached to the row before tags are written.
- `store_traktor_info` clears Traktor's BPM/key on rows Traktor no longer lists (else a stale value wins in BPM_SQL).
- `save_row` is `INSERT OR REPLACE` over `NAMES`: columns not in the scan result are wiped until recomputed
  (view-only `source_bpm`/`native_color_position`; `hype` is in `KEEP_ON_RESCAN`).
- NFC vs NFD paths create duplicate rows (`_drop_decomposed_duplicates`). Syncthing `*.sync-conflict-*` copies are
  skipped by `scan` (and earlier rows dropped). >2-channel files (Essentia's AudioLoader rejects them) are mixed down to
  stereo by PyAV's resampler (`decode`; = the `ffmpeg -ac 2` bits). Rows for files that are gone are dropped by every scan unless they're on
  a drive that isn't mounted (/Volumes/<disk>; Linux /media, /run/media, /mnt via ismount). `nfc()` composes a
  path on macOS always, on Linux only if that spelling exists (ext4 compares bytes).
- `scan` recomputes hype after analysing anything (it's a rank within the collection), and on any scan (even with nothing new: the early return too) while no track has hype yet (a first scan used to leave the column empty until `hype` ran); `hype` is also kept on rescan.
- `refresh_predictions` clears a track's prediction when the current model can't place it (no stale colours).
- `stretch` writes 32-bit float WAV for Rubber Band (16-bit input clipped peaks above full scale; R3 output then
  differs in phase only: style scores ±0.004, same key, LUFS ±0.001). (Measured with R3; the scan uses R2 since 2026-11-12, the player still R3.)
- Edge fades (`web.EDGE_FADE` = 64 samples, gain √(n/64) in, mirrored out; pads and saved samples): copied from a
  Traktor 4 Remix Deck capture (drag the track's title from a deck with an active loop onto a cell → 16-bit WAV in
  Browser.Dir.Loops, exact loop length, no tail, NML LOOPINFO ORIGINAL_LOOP_SIZE). Ours then matches that capture
  within 2 16-bit steps. Without them a loop ending at full level clicked in Traktor (deck loop and Remix Deck, any
  sample rate, perfect BPM/grid; a 0.5 s tail also fixed it). `saved_sample.format` 2 = with fades (comment ", edge
  fades"); older samples no longer count as saved.
- Traktor's MP3 timeline (`traktor.audio_offset`): Traktor time = decoded time (ffmpeg = Essentia, checked to the
  sample) + 1152 if the MP3 has a Xing/Info frame (`_mp3_info_frame`) + round(ffmpeg start_time × sr) (the LAME delay
  ffmpeg skips). Verified to the sample with quantized Remix Deck captures (16-bit, edge fades, clipped at 1.0, else
  identical to the decode) of one track per kind: 2257 (413 MP3s, LAME 3.100 and Lavc/Lavf), 1152 (31), 1681 (5),
  0 (19, and FLAC). m4a with an edit list (AAC priming; ffmpeg trims it): minus its length (-1024 for an ffmpeg-made
  AAC), Traktor plays it that much earlier. Seen on one track only: its grid (right by eye in Traktor) read +18 ms and
  its NUO 4.1.4 stem -23.2 ms with 0, both on (-5 ms, 0) with -1024. Negative offsets cut from the front instead of
  padding; `traktor.offset_key` adds them to the bars/wave/gridcheck cache keys (old MP3/FLAC keys unchanged).
  Onset matching against Traktor's Transients files (version byte, uint32 count, records <f8 time s,
  <f4, <f4>) agreed only on average: periodic onsets make single tracks ambiguous; don't use it per track.
  Used everywhere audio meets Traktor's grid: loop cuts (`_render_loop`, `saved_sample.format` 3), cue bars and
  waveform (`cues._on_traktor_time`, BARS_VERSION bars-2 / wave-2), the page's player (`web.deck_audio`: MP3s with an
  offset are served as a 24-bit FLAC copy with the offset in front, data/deck-audio, last 6 kept, ≈5 s to make).
- Smooth loop point (`web._render_loop`, `?smooth=1` / save `smooth`, page checkbox in localStorage `ta-smooth-loop`):
  the last SMOOTH_MS (5) raised-cosine crossfaded with the whole samples just before the start; all other samples
  identical to the exact cut; `saved_sample.smooth`, comment ", 5 ms crossfade". User heard a faint click at a clean
  (0.025 step) loop point in the page and in Traktor's Remix Deck, 2026-10-24.
- Loop cuts (`web._cut`, page loops and saved samples): `-ss` straight to the loop start starts the MP3 decoder cold and
  its first ~660 samples (15 ms) came out wrong, a click every time round. Decode from 0.5 s earlier and cut with an
  output `-ss`: identical to the whole decoded track (0 diff, MP3 + FLAC, also at 0.2 s).
- LoudnessEBUR128 (Essentia, so also our bit-identical Rust copy) reads 96 kHz as silence (-70 LUFS, range 0) and 192 kHz
  ~3 LU loud; 22.05-88.2 kHz are right. `analysis.loudness` resamples above `LOUDNESS_MAX_SR` (88.2k) to 48 kHz first
  (`resample_medium`). Found on a 96 kHz Traktor recording (2026-10-31); no collection track was affected.
- `mix_suggestions` same genre = exact genre name (genre/genre_2/my_genre, the columns it always searched), as the Smartlists; `search(genre=)`
  stays a substring search over genres, styles and the genre tag.
- `label_scores` looped over `set(e) | set(m)` and summed the EffNet/MAEST ratio over a set: string hashes are random
  per process, so MAEST-only styles' scores changed in their last bits from run to run, and exactly tied scores in
  `top_styles` came out in a random order. Fixed order now: EffNet's classes, then MAEST's (docs/RUST.md stage 4).
- Backups within one second (`_save`, `set_setting`; Python and Rust alike): the `-n` loop skips a name whose
  `.restored` exists (undo freed it; reusing it made the newest backup sort before an older `-2`), and `undo` sorts
  `-n` as a number (`_backup_order`; by string, `-10` came before `-9`). Either one made undo restore the wrong
  file (2026-11-28; `tests/test_backup_names.py`).
- Rekordbox `_grids` (Python and Rust alike): two djmdContent rows with one FolderPath (a duplicate in the collection)
  kept only the later row's cues: the earlier row's id still pointed at its own dict, no longer in the result. Now one
  entry with the cues of both; the later row's grid wins unless it has none and the earlier one has (2026-11-28;
  `test_grids_merge_tracks_sharing_a_path`, `--steps rb`'s odd copy).
- Rekordbox `sync` with smart playlists (Python and Rust alike): replacing the "Genres (Track Analyzer)" folder
  failed on a real library with `ValueError: Playlist with ID ... not found`: Rekordbox 7 leaves playlists out of
  masterPlaylists6.xml, and pyrekordbox's `MasterPlaylistXml.remove` raises for a missing node. A playlist not in
  the file is now skipped (`_open_write`'s lenient remove; `rbwrite::delete_playlist`) (2026-11-28;
  `test_sync_replaces_smartlists_missing_from_the_playlist_file`, `--steps rb` writers).
- pyrekordbox's change tracking is one switch for the whole process: an error inside `delete_playlist` (above) left
  it off, so every later write in the same process (the web server) bumped no USN and set no `updated_at`.
  `_write` turns it back on before and after each write (2026-11-28; `test_tracking_back_on_after_a_failed_write`).
- Rekordbox write clock: SQLAlchemy keeps the default/onupdate callable it first ran, so a clock swapped per write
  stamped every later write with the first one's time; the columns now get one callable (`_column_now`) that reads
  the write in progress. pyrekordbox's `datetime_to_str` writes "2026-11-28 1 +00:00" for a time on a whole second
  (no fraction in isoformat, then 9 characters cut): `write_clock` never hands out microsecond 0 (2026-11-28).
- rusqlite's bundled SQLite has foreign keys on by default, pyrekordbox's sqlcipher3 off: `rekordbox::open` turns
  them off (a schema with FK declarations failed with "foreign key mismatch") (2026-11-28).
- `write_cues`: a djmdCue row with no InMsec on a planned track made the cue lookup raise (`None + shift`), so the
  whole cue write failed. Rows with no time are skipped there, as `_grids` already skips them (2026-11-28;
  `test_write_cues_steps_over_a_cue_with_no_time`, both sides; `--steps rb` writers plant one).
- Grid writes rebuilt the ANLZ files with pyrekordbox's parse + build: an exported .EXT's garbled (XOR-masked) PSSI
  was written back unmasked, and a file header past 28 bytes made the build raise after master.db was already
  edited. Both sides now splice: the PQTZ section swapped, PQT2 taken out, every other byte kept; a file it can't
  rebuild counts as not analysed (2026-11-28; `tests/test_anlz_splice.py`, both sides; on the 526 real .DAT files
  the splice and pyrekordbox's build give the same bytes).
- `sync_tracks`' added tracks got DateCreated / StockDate from the wall clock: `_pyrekordbox_clock` swapped
  `datetime.datetime` in pyrekordbox but not `datetime.date`, so a write's day could differ from its time stamps
  (a write at midnight, or under `fixed()`). The write's own day now, on both sides (2026-11-28).

- **Rust reads left master.db-wal/-shm behind (2026-11-28, stage 10b-2b).** crates/library opened master.db read-only
  for reads; master.db is in WAL mode, and a read-only connection can't remove the -wal and -shm it made when it
  closes. sync_tracks reads right before its backup, so the backup took an empty -wal and a -shm along (and undo
  would have put them back). Reads now open read-write with `PRAGMA query_only`, as pyrekordbox's do.
  Test: `test_read_leaves_no_wal_files` (both sides).

- **unload's "kept your change" lines named colours out of range (2026-11-28, stage 11b).** `show` did
  `COLOR_NAMES[int(v) - 1]` for any digit string: a COLOR of "0" (set by another tool) showed as Magenta, "8" or
  more raised IndexError and the whole unload failed, and "²" (a digit, not a decimal) raised ValueError. Now only
  1-7 (`isdecimal()`) get a name, anything else is shown as it is. Test: `tests/test_tempo_unload_colours.py`
  (both sides).
- **A mix track's speed hung on an inf or negative BPM (2026-11-28, stage 12a-1a).** `tracklist._speed` halved
  or doubled played / own BPM until it sat in 0.7-1.4: a Traktor BPM of `inf` (float() takes it) made the ratio 0
  and a negative one made it negative, and the doubling loop never ended, so `analyze --tracklist` hung. A NaN BPM
  gave a NaN speed, which `_off_key` then failed on (int(round(nan))). Now anything but a positive finite ratio is
  no speed. Test: `tests/test_tracklist_speed_ties.py` (both sides).
- **Tied styles in a mix track's "mixing" line came out in a build-dependent order (2026-11-28, stage 12a-1a).**
  `mixing_effect` took numpy's default argsort (introsort, not stable) over 400 styles, so styles with the same
  change could be named in a different order by another numpy version or CPU. Now a stable sort: ties in class
  order (the highest index first among the ups, as the reversed order gives). Same test.
- **One odd attribute in a Traktor history file stopped the whole mix lookup (2026-11-29, stage 12b-1).**
  `read_history` read STARTDATE, DURATION, DECK and BPM outside its `try`, which caught only `ValueError` (a
  date past 9999 raises `OverflowError`), and `find_history` caught only `ParseError`. So one unreadable value, a
  NaN/inf/huge DURATION (later in `_overlap`), an unreadable file or a folder named like one in History stopped
  `analyze --tracklist auto` with a traceback. The same held for impossible dates in a name: `Recording_2026-13-01_…`
  (`recording_start`) or `history_2026y02m30d_…` (`find_history`) raised `ValueError`. Now such a play is left out,
  a bad BPM reads as none, an impossible name date is no date, `find_history` passes over files it can't read
  (`OSError` too), and `prepare` turns an unreadable `--tracklist` file into its message. Fixed in Python and Rust.
  Tests: `tests/test_history_find.py` (both sides).
- **A library under a path with `#` or `?` read as empty (fixed 2026-11, stage 12b-2).** mixreport's
  `_library_keys`, tracklist's `_library`, web's `played_tracks` and two Lexicon reads opened SQLite as
  `file:<path>?mode=ro`. In a URI a `#` or `?` ends the file name, so a data folder such as `DJ #2` opened another
  (empty) file: no tracks found, or "no such table". Now `collection.ro_uri` builds the URI from `Path.as_uri()`
  (percent-encoded), on both sides. Test: `tests/test_ro_uri.py`; the `mixreport` gate step reads a library copy
  under `lib#1?x`.
- **Rust's JSON reader took `\u+041` (fixed 2026-11, stage 12b-2; Rust only).** `store::pyjson` read a `\u` escape
  with `u32::from_str_radix`, which accepts a leading `+`; Python's scanner wants four hex digits and raises. Now
  each digit is checked. Test: `pyjson`'s unit tests; the `mixreport` gate step has such a file.
- **A NaN style score made Rust's sort panic (fixed 2026-11, stage 12b-3; Rust only).** `analysis::top_styles` and
  `dj_genre` sorted with `partial_cmp(..).unwrap_or(Equal)`, which is not a total order with a NaN, and Rust's sort
  may panic on that (a groove with a NaN BPM gives NaN adjusted scores). Now they sort with `analysis::desc` (total,
  -0.0 equal to 0.0), and a score dict with a NaN runs Python's code, because CPython's order for NaN keys isn't
  reproduced. Test: `tests/test_groove_rust.py::test_nan_score_does_not_panic`. Still with the same pattern, not
  on this route: pipeline.rs (lines ~518, ~803, `unwrap_or(Equal)`), mixtools.rs (~894, 908, 1109, 1195),
  mixes.rs (~367, 674) and tempo.rs (~51) with `unwrap()`/`expect` (a NaN panics there), tempo.rs ~269 and
  py/rekordbox.rs ~95.
- **A tempo-view folder whose name isn't a number crashed the tracklist check (fixed 2026-11, stage 12b-4; both
  sides).** `tracklist._sound_references` matched `at-([\d.]+)` and called `float()` on it, so a folder such as
  `at-1.2.3` (with a cache.db) raised ValueError. Now such a name is skipped (Python's regex wants one dot at most,
  Rust's `mixes::views` likewise). Test: `tests/test_tracklist_check.py`; the `tracklist-check` gate step has one.
- **A segment led by a play with no title and no path crashed `_rejudge_genres` (fixed 2026-11, stage 12b-4; both
  sides).** `Path(p.get("path", "")).stem` got None for a history entry without a location. Now
  `Path(p.get("path") or "")`, an empty name. Test: `tests/test_tracklist_check.py`.
- **A rejudged mix with no BPM said "at None BPM" (fixed 2026-11, stage 12b-4; both sides).** When every sped-up
  track's slot was too short at the fitted blend lag, `genre_basis.dj_genre` read "the mix as heard at None BPM".
  Now the BPM part is left out. Test: `tests/test_tracklist_check.py`.
- **`_in_view` left `analysis.STRETCH` as the view's and wrote the view's collection.db (fixed 2026-11, stage
  12b-4; both sides).** It called `tempo.view_db`, which adds missing columns to (or creates) the view's
  collection.db and fills STRETCH, and restored only the cache and DB paths. Now it reads the stretch ratios
  read-only and restores STRETCH; Rust passes the view's cache.db and version in directly and changes no global.
  Test: `tests/test_tracklist_check.py::test_in_view_restores_stretch_and_writes_nothing`.
- **`clips` crashed with a traceback on odd input (fixed 2026-11, stage 12b-6; both sides).** An analysis that
  wasn't a dict, had `highlights` that weren't a list of dicts, a video time not `start-end`, or bytes that weren't
  UTF-8 raised AttributeError/ValueError; now a SystemExit naming the file ("can't read"). ffprobe's "nan"/"inf"
  passed as a length (every clip then "fit"); now "no duration". ffmpeg output that isn't UTF-8 (`-encoders`,
  ffprobe) raised UnicodeDecodeError; now decoded with errors="replace". A partial last raw frame made numpy's
  reshape fail; only whole frames count now. A folder named like a preview (`clip-1.mp4`) made the cleanup fail;
  it is kept. Tests: `tests/test_clips_main.py`.
- **`clips describe` took a folder named like a video for a clip (fixed 2026-11, stage 12b-7; both sides).** In a
  folder of clips, a subfolder such as `old.mov` passed the extension test and ffmpeg then failed on it ("can't
  read the sound of old.mov"). Only files count now. Test: `tests/test_clipdesc_main.py::test_clip_files_order`.
- **A wrong type in settings.json crashed the app choice and the chosen paths (fixed 2026-11, stage 13-1; both
  sides).** `{"dj_app": ["x"]}` raised TypeError in `library.app()` (`[] in APPS`), and a number as
  `traktor_collection` or `rekordbox_database` raised TypeError in `Path()`. Only a non-empty string counts now;
  anything else is "not chosen". Test: `tests/test_find_library.py::test_wrong_types_in_settings_count_as_not_chosen`.
- **`auto_collection` took a folder or a broken link named collection.nml (fixed 2026-11, stage 13-1; both
  sides).** In a newer `Traktor x` folder a folder of that name was returned as the collection, and a broken link
  crashed getmtime. Only files count now. Test: `tests/test_find_library.py::test_auto_collection_takes_only_files`.
- **`camelot_to_key` read any letter but A as major (fixed 2026-11, stage 13-3; both sides).** "8C" became a C
  major key tag. Only A and B count now (any case); anything else is no key. Test:
  `tests/test_colledit_rust.py::test_fixed_bugs`.
- **A key without its scale crashed tag writing (fixed 2026-11, stage 13-3; both sides).** `_wanted` split
  `cnn_key`/`key` on a space and raised ValueError on "A", stopping `tag` half way. Such a key gives no key tag now.
  Test: `tests/test_colledit_rust.py::test_fixed_bugs`.
- **A hand value for a track not scanned raised TypeError (fixed 2026-11, stage 13-3; both sides).** `set_manual`
  did `list(None)`; it now raises ValueError "… is not in the collection; scan it first" and writes nothing.
  Test: `tests/test_colledit_rust.py::test_fixed_bugs`.
- **Mix suggestions showed the seed's Essentia key, the results the CNN's (fixed 2026-11, stage 13-3; both
  sides).** The seed now shows our key (`cnn_key`, else `key`) as search does. Checked by dsp/check_colledit.py.
- **Tag writing opened the hold table once per file (fixed 2026-11, stage 13-3; both sides; speed only).** `_wanted`
  called `held("genre")` for every row in `tag` and `scan --write-tags`; the set is read once now and passed in.
- **An infinite BPM hung `fold_bpm` (fixed 2026-11, stage 13-4; both sides).** It doubled/halved infinity forever
  (a DJ app's BPM read as "inf" froze a scan in `load_traktor_info`); a BPM that isn't finite is left as it is now,
  and `load_traktor_info` gives no BPM for one (NaN raised ValueError there). Tests:
  `tests/test_scanloop_rust.py::test_fold_bpm_infinity_returns`, `::test_traktor_info_not_finite_is_none`.
- **`scan --write-tags` listed the wrong fields in a set's order (fixed 2026-11, stage 13-4; Python).** The
  message changed order from run to run (string hashing); it lists them in the order typed, once each, now. Test:
  `tests/test_scanloop_rust.py::test_write_tags_check_in_order_typed`.
- **Rust turned SQLite errors into ValueError (fixed 2026-11, stage 13-4; Rust side of 13-2/13-3).** collection.rs
  and colledit.rs raised `ValueError("sqlite3.Error: …")` for an error on Python's connection, so web.py's
  `except sqlite3.Error` missed it and a Ctrl-C during a query came out as ValueError; the exception passes through
  with its own type now (`Error::Raised`). Test: `tests/test_scanloop_rust.py::test_sqlite_errors_keep_their_type`.
- **`save_row` raised TypeError on a value Rust can't take (fixed 2026-11, stage 13-4; Rust side of 13-2).** The
  binding didn't answer NotImplementedError for e.g. a numpy float32, so Python's save_row never ran and the scan
  stopped; it does now. Checked by dsp/check_scanloop.py ("rescan odd").
- **A tempo-view folder named like "at-1.2.3" broke the Setup tab (fixed 2026-11, stage 13-5; both sides).** An
  `at-…` folder of digits and dots with a collection.db whose name `float()` can't read raised ValueError out of
  `setup_status`; such a folder is left out now. Test: `tests/test_jobs_rust.py::test_tempo_view_name_float_cant_read`.
- **`setup_status` raised AttributeError on a sync record that isn't a JSON object (fixed 2026-11, stage 13-5; both
  sides).** `_sync_undoable` called `.get` on whatever sync-last.json / copy-last.json held (`[]`, `null`); that's
  "nothing to undo" now. Test: `tests/test_jobs_rust.py::test_sync_record_not_an_object`.
- **Rekordbox's Setup counts were read again on every poll (fixed 2026-11, stage 13-5; Python).** `_rekordbox_files`
  and `dj_app_status` shared one `_rb_cache` dict with keys of different shapes, so each one's key wiped the other's
  and master.db was read twice per Setup poll; they have a cache each now. Test:
  `tests/test_jobs_rust.py::test_rekordbox_caches_apart`.
- **`app_label` had dead code (tidied 2026-11, stage 13-5; Python).** An unreachable `return` and a copy branch
  that could never run; the labels are unchanged. Test: `tests/test_jobs_rust.py::test_app_label`.
- **The keys report raised on an odd Camelot code (fixed 2026-11, stage 13-6; both sides).** `keys.index_of` ran
  `int()` on whatever came before the A/B ("xA" raised ValueError) and took "13A" or "0A" as other keys (13A came
  out as 1B); anything but 1-12 with A or B is no key now, and an odd CNN key no longer reaches `compare` (it raised
  TypeError on None). Tests: `tests/test_edits_rust.py::test_odd_camelot_is_no_key`, `::test_report_skips_odd_cnn_key`.
- **`edit` let "²" through to int() (fixed 2026-11, stage 13-6; both sides).** Colour, hype and Camelot numbers were
  checked with `isdigit`, which "²" passes, and `int("²")` then raised its own ValueError instead of the field's
  message; `isdecimal` now. Test: `tests/test_edits_rust.py::test_superscript_digit_is_our_error`.
- **`edit` refused "A Minor" and "Eb Major" (fixed 2026-11, stage 13-6; both sides).** `removesuffix("minor")` is
  case-sensitive, so a capital Minor/Major stayed in the root; the suffix is taken off in any case now ("m" stays
  lower case only: "AM" isn't A minor). Test: `tests/test_edits_rust.py::test_key_suffix_any_case`.
- **`edit`'s undo came in a random order (fixed 2026-11, stage 13-6; both sides).** It walked
  `changes.keys() | set(clear)`, a set whose order changed with PYTHONHASHSEED; it goes in FIELDS order now. Test:
  `tests/test_edits_rust.py::test_undo_in_field_order`.
- **A tempo state file that isn't a JSON object broke "Learn your genres" (fixed 2026-11, stage 13-6; both sides).**
  `mygenres._tempo_view_loaded` called `.get` on whatever tempo-loaded.json held (`[]`, `null`); that's "not
  loaded" now. Test: `tests/test_edits_rust.py::test_tempo_state_not_an_object`.
- **A warning with a lone surrogate in its text broke the run (fixed 2026-11, stage 13-7; both sides).**
  `_warnings`' log writer opened warnings.log with `encoding="utf-8"` and caught only OSError, so a warning naming
  a file from `os.listdir` (undecodable bytes become lone surrogates) raised UnicodeEncodeError out of
  `warnings.warn`. Python escapes them now (`errors="backslashreplace"`); such a text never crosses into Rust, which
  hands it back to Python. Test: `tests/test_smalls_rust.py::test_warning_with_lone_surrogate_is_logged`.
- **A model download cut short was kept as the model (fixed 2026-11, stage 13-7; Python only: the download stays
  Python).** `model_files._fetch`'s urllib fallback renamed whatever arrived to the model's name, and every later
  run took the truncated file as there ("ok"). Its size must now match Content-Length (and not be 0). Test:
  `tests/test_smalls_rust.py::test_cut_short_download_is_not_kept`.
- **`-h` listed the hidden `clips-describe` as "==SUPPRESS==" (fixed 2026-11, stage 14-1; both sides).** cli.py
  added it with `help=argparse.SUPPRESS`, and argparse 3.11 prints a subcommand's help marker literally. It's now
  added without `help=`, so -h leaves it out of the list (it stays in the `{...}` choices; it's typed as
  `clips describe`). The Rust CLI's spec is generated from cli.py's parser, so it has the fix too. Tests:
  `tests/test_cli.py::test_hidden_clips_describe_is_not_listed_as_suppress`, crates/app's
  `hidden_clips_describe_is_not_listed`.
- **The `Library:` line printed twice (Rust CLI, stage 14-2).** A command the binary starts natively prints
  pick_library's `Library: …` note first; when it then hands the run to Python (a case it doesn't cover), Python's
  pick_library printed it again. The binary now sets DJTA_NOTE_SAID=1 for that hand-off and cli.pick_library skips
  the line (still switching to a tempo view where it would), popping the variable so nothing it starts inherits it.
  Test: `tests/test_cli.py::test_library_note_said_once_when_rust_hands_over`.
- **`hype` raised KeyError on a hand hype for a track gone from the library (fixed 2026-11, stage 14-2; both
  sides).** hype.compute put every hand-set hype from the manual table over the scores, also for a path no longer in
  `tracks` (moved or deleted after `edit --hype`), and find then looked that path up in the library's rows. Only
  paths still in the library take their hand value now. Test:
  `tests/test_traktor_write.py::test_hype_hand_value_for_a_gone_track`.
- **`crates --limit` below 0 showed the wrong tracks and count (fixed 2026-11, stage 14-2; both sides).**
  crates_text sliced `tracks[:limit]`, so `--limit -3` showed all but the last 3 and then said "… and count+3
  more". A negative limit shows none now, and the "… and N more" line counts the tracks not shown. Test:
  `tests/test_traktor_write.py::test_crates_text_negative_limit_shows_none`.
- **`tempo report --limit` below 0 showed all but the last tracks (fixed 2026-11, stage 14-2; both sides).** report
  sliced every list with `[:limit]` (and `most_common(limit)`), so `--limit -2` listed everything except the last 2
  genre changes and turns. A negative limit shows none now, as `crates --limit`. Test:
  `tests/test_tempo_lexicon_rs.py::test_report_negative_limit_shows_none`.
- **`sync --undo` stopped at a crates step that wrote (fixed 2026-11, stage 14-2; both sides).** The crates step
  backs up with setplan's prefix (`collection.nml.before-set-…`), but the undo restored traktor's newest
  `before-track-analyzer-` backup, so it put back the wrong file and stopped with "Undo stopped: restored …,
  expected the sync's …". A crates step restores setplan's backup now (traktor.undo takes the prefix). Test:
  `tests/test_sync.py::test_undo_puts_back_the_crates`.
- **The sync's text called a cues or grids step that ran "skipped" (fixed 2026-11, stage 14-2; both sides).**
  Those steps list the tracks they left alone under `skipped`, and sync.text took any `skipped` key as the step
  being skipped: "cues: skipped ([])", or "grids: skipped (['… beat grid changed …'])" after a grid write. Only a
  str `skipped` (the step's SystemExit) is a skip now, as the page already read it. Test:
  `tests/test_sync.py::test_text_tells_a_step_that_ran_from_a_skipped_one`.
- **A copy with --nml (or --db) checked the free hot-cue slots of the chosen library (fixed 2026-11, stage 14-2;
  both sides).** cues.other_app_plans read the chosen app's cues with `grids(ungridded=True)`, which ignores the
  `--nml` / `--db` given: `sync --copy --nml other.nml` put Rekordbox's cues into slots measured on the Setup
  tab's collection, so a cue could land on a slot that's taken in the one written (or one free there was left
  out). The plans now read the library given. Test:
  `tests/test_sync.py::test_copy_cues_count_the_free_slots_of_the_collection_given`.
- **A sync's samples or copy step said "already in" when the library wasn't found (fixed 2026-11, stage 14-2; both
  sides).** sync._samples, _copy_tracks and _copy_samples reworded every SystemExit from sync_tracks as "every …
  is already in …", so a collection.nml or master.db gone (or any other reason sync_tracks stopped) read as
  nothing to add. Only trackfiles.NothingToSync (nothing to add or relink) is reworded now; the rest says what it
  is. Test: `tests/test_sync.py::test_samples_and_copy_say_when_the_library_is_gone`.
- **Rekordbox backups sorted by name (fixed 2026-11, stage 14-2; both sides).** Writes within one second get
  `<stamp>`, `<stamp>-2`, … and _backups / the prune sorted by name, which puts `-10` before `-2`: from ten writes
  in a second on, undo restored the wrong backup ("changed since" or "Undo stopped") and the prune deleted newer
  ones. They sort by stamp, then n (rekordbox._backup_order, rbwrite::backup_order). Test:
  `tests/test_sync.py::test_rekordbox_backups_in_time_order`.
- **`set` / `crates --playlist` read Traktor's playlists with Rekordbox chosen (fixed 2026-11, stage 14-2; both
  sides).** setplan.playlist_paths always parsed Traktor's collection.nml, so in Rekordbox mode the filter used a
  stale Traktor playlist of that name, or stopped with "Traktor collection not found" when there was none. It reads
  Rekordbox's playlists now (rekordbox.playlists: any folder but this app's own, empty ones left out; the name in
  any case). Test: `tests/test_rekordbox_sets.py::test_playlist_filter_reads_rekordbox`.
- **`keys --show` with a negative number crashed (2026-11-30, stage 14-3a-1, fixed on both sides).** Since stage
  13-6 the report goes through Rust, whose `show` is unsigned: `keys --show -2` stopped with "OverflowError: can't
  convert negative int to unsigned" after the backfill had run (the older Python slice `least[:-2]` would have
  hidden the two most confident instead). A negative `--show` now lists no tracks, in keys.report and in the
  binary. Test: `tests/test_edits_rust.py::test_report_negative_show_lists_none`.
- **`cues show` on a file that can't be decoded crashed with a traceback (2026-11-30, stage 14-3a-3, fixed on both
  sides).** `show` measures a track's bars when they aren't cached; an undecodable file raised out of it (an MP3:
  "ValueError: can't open …", while `cues scan` lists the same file as an error line), and a junk .flac, which FFmpeg
  opens and finds no audio in (no samples, rate 0), died in `_on_traktor_time` with "ZeroDivisionError: float
  division by zero". No audio decoded is now "ValueError: can't open <path>: no audio in it" (cues._spectra,
  WaveSource, cues.rs traktor_time), and `show` answers "Couldn't listen to <file>: <error>" (SystemExit) instead
  of a traceback. Test: `tests/test_cues_show.py::test_show_unreadable_file`; the binary in check_native's `cues`
  group (`cues show` on a junk .flac).
- **`colors train` saved each disagreement's gap as a numpy float (2026-11-30, stage 14-3b-2, fixed on both
  sides).** `round(abs(float(ps) - a), 2)` with `a` from the numpy array of your colours is an np.float64, so the
  bundle (my_colors.json) tagged every gap `{"__np__": "<f8", "value": …}` while the position beside it was a plain
  number. Both read the same, but the file depended on numpy's types. The gap is a plain float now
  (colors._disagreements); the binary writes it as one. Test:
  `tests/test_model_switches.py::test_disagreements_are_plain_numbers`; the binary in check_native's `colortrain`
  group (each train's bundle compared).
- **`colors explain` placed History plays by the history file's collection order, not by when they were played
  (2026-11-30, stage 14-3b-3, fixed on both sides).** "Where in a set" read each Traktor History file's COLLECTION
  entries and sorted them by EXTENDEDDATA's start, but those entries never carry EXTENDEDDATA (0 of 2459 on the test
  collection): every session fell back to the order Traktor lists the tracks in, each track once, previews counted.
  On the test collection that showed 56% of Magenta plays in a set's first third; read by play time it is 35%. The
  plays now come from the HISTORY playlist's entries by their start (date, then time), public plays only, a track
  repeated back to back once, as setplan's learned arc reads them (colors._history_colours,
  colorexplain::history_colours). Test: `tests/test_colour_explain.py::test_history_plays_in_play_order` (the binary's
  unit test reads the same file); the binary in check_native's `colexplain` group.
- **The `native` gate's `tags` group untagged the real library (fixed 2026-11-30, a gate bug, not the app's).**
  Its mini-library copies of data/ kept collection.db's `original_tags` rows with the real files' paths, so the
  group's `untag` (no folder: every saved row) put the pre-tool genre/BPM/key back into the real files on every run
  (412 files, same size, new mtime; the morning's "412 files rewritten" was this). `_home` now keeps only the copied
  tracks' rows, under their copies' paths, and every gate run compares the real library's files (size and mtime)
  before and after and fails if one changed (`_real_files`). Any new gate copying collection.db: map or drop every
  path-holding table, not just `tracks`.
- **`analyze --out` into a folder that doesn't exist crashed** (fixed 2026-11-30, both sides): the `.part` file was
  written before anything made the folder, so a new folder ended in a FileNotFoundError traceback after the whole
  analysis. The folder is made first now, as scan's `--csv` does (`tests/test_cli.py::test_analyze_out_makes_its_folder`;
  the Rust side: the `native` gate's `analyze` group).
- **`analyze --tracklist` crashed after the whole analysis when one track played** (fixed 2026-11-30, both sides):
  `standalone.find` gives None for a tracklist of under 2 tracks heard, and `_standalone_steps` called `.get` on it
  (AttributeError). None is kept as the result's `standalone` (as before) and the timestamps step skips it
  (`tests/test_cli.py::test_one_track_mix_keeps_going`; the Rust side: the `native` gate's `mix` group).
- **A bad `analyze --offset` stopped the run only after the analysis** (fixed 2026-11-30, both sides): `--offset` was
  read after an hour-long mix had been analysed, so a typo threw the work away. It is read before anything is decoded
  now, for any file (`tests/test_cli.py::test_bad_offset_stops_first`; the Rust side: the `mix` gate group).
- **Demucs gave different stems for the same loop on every run** (fixed 2026-12-01, stage 8b, both sides): the loop
  parts and `analyze --standalone-separate` called `apply_model(..., shifts=1)`, and Demucs then moves the input by a
  random 0-0.5 s (unseeded `random.randint`) before separating, so a loop's per-beat levels, and at the edges its
  label, could change between runs. One shift averages nothing, so it is `shifts=0` now, in one helper both callers
  use (`cues.demucs_stems`); the cached `parts` rows stay (they are within that run-to-run spread). Test:
  `tests/test_demucs.py::test_same_stems_every_run`; the Rust side (ONNX) has no random shift.
- **Demucs' CoreML cache grew by 625 MB for every new data folder** (fixed 2026-12-03, Rust only): ONNX Runtime names
  its compiled-model cache (`$TMPDIR/track-analyzer-demucs-coreml`) after the model file's path, so each temp data
  folder (tests, probes, gate runs) compiled the same model again (~45 s instead of an 11 s load) and left a 625 MB
  folder; 20 piled up in three days (12 GB). The folder is named by the model's SHA-1 now, the model is loaded from
  memory so the path plays no part, and folders of any other model are removed on open (`demucs::coreml_session`).
  Checked with `demucs-probe` from two paths: one compile, one folder, stems byte-identical to before.
  Since 2.1 (`accel::coreml_cache`) the cache is `~/Library/Caches/track-analyzer/coreml/<model>/<SHA-1, 16 hex>`:
  macOS clears the temp folder after three days unused (a 38 s recompile on the next loop part), and each model
  removes only its own older folders. The old temp folder is removed on first use.
- **ort 2.0.0-rc.15's `api-22` feature ran every "CPU" session on the Neural Engine** (found 2026-12-16 in 2.1's
  GPU layer, before any release): with `api-22` on, ort's `SessionBuilder::new` sets ONNX Runtime's device policy to
  MaxEfficiency, which on a Mac picks CoreML's fp16-only Neural Engine. htdemucs then took 19 s to open and gave
  all NaN. Adding the CPU provider by hand doesn't undo the policy; choosing the device does (`with_devices` with
  the environment's CPU device, or `with_auto_device(PreferCPU)`). Every accel session names its device
  (`accel::open_cpu`, CoreML's explicit provider, WebGPU's device). After the fix, CPU stems on rc.15 match rc.11 to
  122 dB and the loop-part numbers match (one of 576 values a rounding step apart).
- **The `gpu` jobs' log was empty on the page** (fixed 2026-12-17, 2.1 stems, before any release): a page job's stdout is
  read for a JSON result only, and Check now, Download, Clear compiled models, Check SW… and the rest `println!`ed what
  they had to say, so a 4-minute check showed nothing. They go through `gpu.rs`'s `say!` now: stdout in a terminal,
  stderr (the job's log) in a job. A command a page button runs must write its lines with `host::log` or `say!`.
  Test: page_setup.rs `own_stems_model`.
- **A test that looks for an upload's copy right after its job** (2026-12-17, test only): the job is shown as ended
  just before `after_job` deletes the copy, so wait for it to go (`copy_gone` in `own_stems_model`).
- **A loop at the very start of an MP3 was cut late** (fixed 2026-12-18; 1.x too): the DJ app's time starts before an
  MP3's decoded audio does (`grids::audio_offset`: 47 to 51 ms). `render_loop` (the player's loop clip, a saved loop)
  clamped a start in that lead-in to the audio's first sample, so the loop held what plays up to 51 ms later, and
  didn't line up with the track's stems (2,257 samples apart on a test collection's 44.1 kHz MP3s, measured through
  `/api/loop` with and without `stem`). It starts with that much silence now (`webwrite::loop_window`), as the
  player's audio, the waveform and the stems do. Loop parts had the same case: an idea that starts in the lead-in
  gave an empty window (a negative Python slice start counts from the end), every level NaN; `parts::window` puts the
  silence first, for parts separated now and from kept stems. Anything that turns the DJ app's time into samples must
  allow for a time before sample 0. Tests: webwrite.rs `a_loop_before_the_audio_starts_with_silence`, parts.rs
  `numpy_round_and_slices`, `parts_from_cached_stems`.
- **`colors apply` refused a loaded tempo view only after its scan** (fixed 2026-12-18): the refusal came from the sync
  at the end, after the scan of new and changed files (7 minutes on a test collection where a sync tool had touched
  440 files' dates). What the scan reads is read first, and its refusal is returned then (`colorapply::run`). Checked by
  audit-sync's `locks` (the step's time).
- **Undo last export on Windows** (2026-12-20, PR #98's Windows CI): a file the undo couldn't delete (open in
  another app: Windows won't delete an open file; in the test, its own audio::Reader) was counted as "changed since
  and kept" and dropped from the record, so no undo could take it back. It's said as "couldn't be deleted" now and stays
  in the record for an undo again. Test: stems_export.rs `a_traktor_stem_file` closes its reader first.
- **Bug check of Make stems for Traktor** (2026-12-20, 2.1 stems, before any release). Keep each:
  - a `stems --make` run that wrote nothing (stopped while waiting for Traktor, or every track skipped) saved an empty
    record over the last run's: that run's undo was lost, its originals left in `Stems backup/`. The record is saved
    only when the run wrote or replaced a file.
  - a failed write whose original couldn't be moved back dropped it from the record; an undo whose original couldn't be
    moved back deleted the record (and Keep would then delete that original). Both keep it recorded now.
  - `stems --make` ended with the link check's counts, all zeros ("Stems: 0 of N tracks linked…"): they're said only
    for an answer with the check's own `linked`. Test: stems_export.rs `stems_made_for_traktor`.
  - a track named that isn't in Traktor's collection (the player's Make stems for Traktor…) gave "Nothing to write."
    with no reason: counted as `not_in_collection` and said. Test: the same.
- **Bug check of the stems engine, the GPU layer, the cache and the model files** (2026-12-20, 2.1 stems, before any
  release; crates/separate, accel, stems' cache, own_model.rs, model_files.rs, gpu.rs, parts.rs). The engine (front
  ends, chunks, add-up) held up. Keep each:
  - a stems cache move that stopped halfway (a drive unplugged, a copy the wrong size) couldn't be done again: the new
    folder "isn't empty", so the entries already there sat where the app doesn't look. `Cache::move_to` takes a folder
    holding only a stems cache now, skips entries already whole there and replaces a stopped copy; it also takes a new
    folder with Finder's `.DS_Store` (or Explorer's `desktop.ini`, `Thumbs.db`), which was refused, and refuses itself
    or a folder inside it (its entries would count as moved and be deleted). Test: stems `put_read_evict_clear_move`.
  - Download SW stopped while building left the 700 MB checkpoint in `models/`, seen nowhere (`add_own` ends the
    process, so `download_own` never deleted it): it's deleted there now.
  - devices.json was written through one `devices.json.part` for every process, so the page and a terminal's batch
    writing at once could rename a mix of both, read as nothing remembered (every GPU checked again). Each process
    has its own temporary file now.
  - loop parts on Demucs kept a failed open for the process (every loop part failed until the page restarted); only
    an opened separator is kept now, as SC-Former's already was.
  - smaller: Clear compiled models said "about 35-50 s per model" with SW added (about 4 minutes); a stale comment.
- **Bug check of the stems exports and the player's stems** (2026-12-18, 2.1 stems, before any release). Keep each:
  - a long artist and title cut the stem's name off the file names, so a track's files had one name ("put {stem} in
    it"): the title, then the artist, is cut to leave room (`export::fitted`); a template whose own text leaves none
    says it's too long. Tests: export.rs `names_from_the_template`, stems_export.rs `stems_export_command`.
  - stems weren't found after a tag write or a touched date (the audio id was remembered per size and date, and only
    Make stems read the file again): `Cache::remembered_audio_id` reads a file once more when its path had an id
    before; a path never seen is not read. The player, loop parts and the export's plan use it. Tests: stems
    tests/make.rs `tracks_into_the_cache`, stems_export.rs `stems_export_command` (the plan after a touch).
  - a track that failed or was stopped left the folders made for it (`stemexport::unmake`); a relative `to` was taken
    by the page's plan and `--to` kept relative in the run's record (read from another folder later): both are full
    paths now; the dialog's Names error said `--template` (`Asked::check`'s `names`).
  - the player kept the old stems' loop clips and stretched pieces after stems were made again with the same model:
    their keys hold when the stems were made (deck.js's clip key, `Found::version` in `stem_stretched`'s pieces), and
    the stems row is drawn again after an export, a stem repair, its undo or a trash (`jobEnded`).
  - Export stems' "made first, about …" was 60 times too long (minutes × 60 × seconds per minute of audio), which
    also asked the battery question for a single track. Both stems dialogs now take the time from one function
    (`stemsSecs`; `need_minutes` is in minutes). Test: `web-tests/jobs.test.mjs` ("the stems dialogs' time").
  - a playlist or a names template that starts with "-" was read as an option by the job's command line ("expected
    one argument"): `--playlist=…` and `--template=…` in one argument, as `--to=` and `--mix=` already were. Free
    text from the page never goes in as an argument of its own. Test: library jobs.rs (`--warm-up--`).
  - smaller ones: `Cache::clear` could underflow when another process added stems meanwhile; "Stopped: N of M tracks
    have their stems" counted the failed ones; `stems-speed.json` was written in place (now a temporary file and a
    rename); the sync's Stems step counted as locked the stems it couldn't add (a drive Traktor has no tracks from).
- Rust rewrite stage 14-3c-3c: `rekordbox.histories` set each play's length before leaving out the rows without a
  start time (`created_at`), so a play whose next row had none got 0 seconds (and the play before a last row without
  one never got its 420 s): `analyze --tracklist` with Rekordbox chosen never placed it. The plays without a start are
  left out first now, on both sides (`library::mixes::rb_histories`). Test:
  `tests/test_rekordbox_sets.py::test_history_play_before_a_row_without_a_time`.
- Rust rewrite stage 14-3c-3c: `rekordbox.key_camelot` told minor from major by `group(3).lower() in ("m", "min",
  "minor")`, but the pattern matches with re.I, which also takes "İ" and "ı" for "i", and "İ".lower() is two
  characters: a key name "Amİn" was read as A major (11B). It goes by which word matched now (`ma…` is major), on both
  sides (`library::rekordbox::key_camelot`). Test: `tests/test_rekordbox_sets.py::test_key_camelot_folded_minor`.
- Rust rewrite stage 14-3c-4: `train` let what the examples lack reach the terminal as a Python traceback: fewer than
  2 genres, no example readable, too few scanned tracks besides them (mygenres.train's ValueError) and a folder that
  isn't one (NotADirectoryError). cli.py's branch says the message and exits 1 now, as the binary does
  (`genretrain.rs`). Test: `tests/test_mygenres.py::test_cli_says_what_the_examples_lack_without_a_traceback`.
- Rust rewrite stage 14-3d: `clips describe` on a clip with no audio track (or a recording ffmpeg can't read) ended in
  a Python traceback (clipdesc.decode's ValueError). decode raises `SoundError` now and main says
  "clips describe: can't read the sound of …" and exits 1; crates/py's clipdesc_main and the binary (`clips.rs`) the
  same. Test: `tests/test_clipdesc_main.py::test_a_clip_with_no_sound_is_a_message`; gate group `clips` (silent.mp4).
- Rust rewrite stage 14-4b: the page's Undo after writing cues (`/api/cues/undo`, web.undo_write) always called
  `traktor.undo()`, also with Rekordbox chosen: after a cue write into master.db it put back Traktor's collection.nml
  from its last backup (or failed) and left master.db as written. It undoes the chosen app's library now, as
  gridfix.undo_write does, on both sides (`webwrite.rs` app_undo). Test:
  `tests/test_rekordbox_grids.py::test_page_undo_puts_back_rekordbox`; gate group `webwrite` (the Rekordbox part).
- Rust rewrite stage 14-4d: a page job whose program couldn't be started (`jobs._launch`: Popen raising, e.g. brew
  removed since the Setup tab looked) was recorded as running before the start was tried, so the job stayed
  "running" with no process, every write route and job refused "Busy with: …" and only restarting the page freed it.
  The process is started first now, on both sides (`webjobs.rs` launch). Test:
  `tests/test_jobs.py::test_a_job_that_wont_start_leaves_the_page_free`.
- Rust rewrite stage 14-4d (binary only): `analyze` on a file the decoder can't open reported
  `RuntimeError: Audio(Other("can't open …"))`, a Rust debug string, where Python's `_av_decode` raises
  `ValueError: can't open …` (and FileNotFoundError for a missing file); the page's job showed that string as the
  error. `analyze.rs` maps the decoder's errors as crates/py's `audio_err` does. Gate group `webjobs` (two queued
  mixes that aren't audio).
- Rust rewrite stage 14-5 (binary only): `colors::read_traktor_colors` always read Traktor's collection.nml, where
  Python's `colors.read_traktor_colors` reads Rekordbox's master.db when Rekordbox is chosen. With Rekordbox chosen
  the page's guessed-colour marks (`/api/tracks`, `/api/colours/accept`'s `still_guessed`) were counted from
  Traktor's colours. It reads the chosen app's now (`colors.rs` rb_colours). Gate group `webwrite` (the Rekordbox
  part: /api/tracks, /api/colours/accept, /api/to-learn, /api/setup).
- Rust rewrite stage 14-6d (both sides): an update writes each file through a temporary file and a rename, which
  Windows refuses for a running program. Once the launcher runs the binary, a release changing
  `bin/windows-x86_64/dj-track-analyzer.exe` would have failed halfway (and been put back) every time. `update._replace`
  and `appcmds.rs` `replace` now move the running file aside to `<name>.old` and retry. Tests:
  test_update.py `test_a_running_program_is_moved_aside_on_windows`, appcmds.rs `a_running_program_is_moved_aside`
  (Windows only, run by CI).
- Rust rewrite, the 2.0 benchmark (binary only): the Rust `cues` read and wrote cache.db's `bars` and `wave`
  tables without making them first, where Python's `cues._bars_db()` runs `CREATE TABLE IF NOT EXISTS` for both
  before every use (Rust made them only on the grids path). On a fresh data folder `cues scan` raised `no such
  table: bars` and, like any error in a native command, went to Python whole, which hid it. Every bars/wave use
  now goes through `grids::with_bars_db`. Found by scripts/bench.py, whose new side can't reach Python. Test:
  tests/test_cues_scan_fresh.py (the binary with no Python on a fresh data folder).
- Rust rewrite, the 2.0 benchmark (binary only): `media::resolve_audio` resolved the path with `canonicalize()`,
  which is realpath(3): on macOS it spells each name as the disk stores it, so an accented file (stored decomposed)
  came back decomposed. Python's `Path.resolve()` keeps the spelling given. The binary's scan and `analyze` saved
  `emb`/`deep` under the decomposed path's key while collection.db holds the composed one, so every later lookup
  missed: hype left those tracks out (12 of 492 with none, 19 more ranked one or more lower), and `colors train`
  found deep-pass work and went to Python. It uses `pathpy::posix_realpath` (Python's realpath) now, outside
  Windows. Stage 13's full-scan gate compared collection.db and the CSV, not cache.db, so it missed this. Test:
  media.rs `resolve_audio_keeps_the_spelling_given` (macOS).
- **Data of another shape crashed with a traceback** (fixed 2026-12-01, stage 15-3, Rust only): a settings.json,
  collection.db, cache row, model file or request value of a type the app doesn't write made Python print a
  traceback (often a TypeError or KeyError that says nothing useful). The binary now prints one line, Python's
  exception type with what was wrong and where (`ValueError: a stored value of a type or shape this version doesn't
  write (file:line)`), and exits 1; the page shows it as its error. Don't let a new reader `unwrap` or hand such a
  value on: return `fail::bad_value()` (or `shape()`, `nan()`, `internal()`). Test: crates/app fail.rs `tests`.

- **`cues train` crashed when your loops were under half a bar** (fixed 2026-12-02, stage 15-4a, Rust only): the
  suggested loop length was the most common of your loops' lengths rounded to whole bars, so a 1/4-bar loop counted
  as 0 bars and `loopability(F, 0)` raised IndexError. A loop under half a bar now counts as 1 bar. Test: cuetrain.rs
  `loops_under_half_a_bar_count_as_one`.
- **masterPlaylists6.xml saved in the locale's encoding on Windows** (fixed 2026-12-02, stage 15-4a, Rust only):
  pyrekordbox writes the file with `open(path, "w")`, so on Windows a playlist name outside ASCII went out as cp1252
  under an `encoding="utf-8"` declaration (or failed with UnicodeEncodeError), and Rekordbox and the next read saw
  garbage. The binary saves UTF-8 on every system. Test: rbwrite.rs `playlist_xml_as_elementtree_reads_it` (the
  reader and writer with non-ASCII text).
- **A name that isn't UTF-8 (Linux) failed `scan` only after analysing it** (fixed 2026-12-02, stage 15-4b, Rust
  only): Python carries such names as surrogates, analyses the file, then fails storing it in collection.db
  (UnicodeEncodeError, a traceback, the files before it stored). The binary stops before the first analysis with
  Python's error line and the file's name ("… (…/d\udce9/x.mp3: a name that isn't UTF-8; rename it to use it)").
  The same message where Python fails later anyway (the Setup tab's newest Traktor backup, which the page's JSON
  can't hold; `train`'s report in a UTF-8 locale whose stdout is strict, after the model was saved) and where the
  binary doesn't carry the name (Traktor's own folder or a history file, a genre folder or playlist: these go on in
  Python). Names Python skips (not audio, hidden, not matching) are skipped. Tests: pathpy.rs
  `surrogateescape_like_python`, `link_target_not_utf8` (Linux), and the Linux gate (dsp/check_native_linux.py).
- **The Setup tab's "undo the last sync" read its record in the locale's encoding on Windows** (fixed 2026-12-02,
  stage 15-4c, Rust only): `jobs._sync_undoable` read `sync-last.json` / `copy-last.json` with `read_text()`, the
  ANSI code page there, so a record holding a character whose UTF-8 bytes that code page lacks (cp1252 has no 0x81,
  e.g. "Á") read as "nothing to undo". sync.py writes the record as ASCII, so only an edited record met it. The
  binary reads it as UTF-8 everywhere. Test: jobs.rs `sync_record_read_as_utf8`.
- **An answer to "Is Traktor closed?" that isn't UTF-8 gave a traceback** (fixed 2026-12-02, stage 15-4d, Rust
  only): traktor.check_closed read the terminal's answer with `sys.stdin.readline()`, which raised
  UnicodeDecodeError on bytes the locale's encoding can't decode. The binary takes it as a no (ConfirmClosed, as for
  any other answer). Test: tk.rs `closed_answer_like_python`.
- **Arguments that aren't UTF-8 (Rust binary)**: main.rs read argv with `to_string_lossy`, so a path argument with
  bytes that aren't UTF-8 (Linux/macOS) or a lone UTF-16 surrogate (Windows) was silently turned into a different
  path. The binary now stops with exit 2 and names the argument. Test: main.rs `non_utf8_argument_refused_not_mangled`.
- **A tempo view's scan brought back the old tempo's analysis (Python, fixed in Rust only)**: with one worker,
  `tempo scan` ran the analysis in its own process, where analysis.STRETCH held the view's *previous* source BPMs. A
  file whose tags and Traktor BPM both changed missed its cache key, and the key recovery (stretched length over that
  old ratio) matched the old stretch's cached row: the track kept the analysis at its old tempo. The binary's job
  carries this run's ratio (view BPM / new source BPM). Test: tempscan.rs `recovery_ratio_is_this_runs_stretch`.
- **`tempo scan` with no BPM anywhere (Python, fixed in Rust only)**: when no scanned track had a BPM (Traktor's, set
  by hand or measured), the tempo-change line took min() of nothing and the scan stopped with ValueError. The binary
  says "0 tracks, played at N BPM." and goes on. Test: tempscan.rs `tempo_line_like_python_and_without_tracks`.
- **A stalled model download hung `setup` for good (Python, fixed in Rust only)**: `_fetch`'s curl had a connect
  timeout but no stall limit, so a server that connected and then sent nothing (essentia.upf.edu, seen 2026-12-03)
  left "Download the models" waiting forever. curl now drops a transfer slower than 1 KB/s for 30 s and its retries
  resume the `.part`. Test: model_files.rs `curl_drops_a_stalled_download`; check_smalls.py's Python side adds the flags.
- **Setup hung on essentia.upf.edu alone and kept any file it fetched (fixed 2026-12-04, Rust only)**: a down host
  failed every new install's Setup and CI's Linux build (run 47426634170, twice), and nothing checked the model files'
  bytes. They're mirrored unchanged on the `models-essentia-1` release, tried first, essentia.upf.edu second; each
  download lands under `<name>.download` and takes its name only when it matches `MODEL_SHA256`, else it's deleted
  and the next source tried. Changed model files go up under a new tag with new pins, never over the old ones.
  Test: model_files.rs `every_model_file_is_pinned_and_mirrored`.
- **The mix check failed on a collection.db with no tracks table when it had nothing to look up (Rust only)**:
  `mixes::library` / `library_at` prepared `SELECT … FROM tracks` before the loop over the paths, so a played list
  with no paths (or an empty collection.db file) raised "no such table: tracks", where Python's query per path never
  ran. Both return early with no paths. Test: mixes.rs `no_tracks_table_read_only_when_asked`; found by CI
  (tests/test_tracklist_check.py after another test left an empty collection.db in the shared test home).
- **The release zip's binary looked for its files on the build machine (Rust only)**: `host::project()` and the
  default data folder were `CARGO_MANIFEST_DIR/../..`, fixed when the binary was compiled, so a binary from CI found
  the page, the starters and `data/` only in the CI runner's checkout. Since stage 15-6 the app folder is found from
  the running binary (`host::app_of`: the nearest of its 3 parent folders with `resources/dj_genres.json`), the
  build folder only as the fallback for test binaries. Never use a compile-time path for something the app ships.
  Test: host.rs `the_app_folder_is_found_from_the_binary`.
- **The Tracks tab failed with "no such table: genre_keep" on a library only the binary had scanned (Rust only)**:
  Python's `held()` opens the normal library's database through `_hold_db`, which makes the `genre_keep` and
  `color_keep` tables first; the page's track list (`webread::tracks`, the colours of a tempo view) and the scan's
  held genres (`scanhost`'s `held_genre`) read them on a plain connection, so with no Python scan ever run the page
  answered 500 and a second scan stopped. They read through `hold_db()` now (the normal library's database, as
  Python's `NATIVE_DB`, also while a view is loaded). Test: crates/app/tests/standin/names.rs (the first test through the
  page on a library scanned by the binary, stage 15-7).
- **`clips` on an analysis that isn't UTF-8 or isn't JSON said "ValueError: a stored value of a type or shape this
  version doesn't write" (Rust only)**: clips.py catches both (`Couldn't read the analysis <path>: <why>`), and the
  in-process Rust side handed them to Python, which worded them; the binary has no Python, so its hand-off became
  the generic line. `suggestions` reads through `read_json_why` now: the UnicodeDecodeError or JSONDecodeError
  worded as Python's (`py::utf8_error`, `web::json_error`). Test: crates/app/tests/standin/clips.rs
  `broken_analyses_stop_cleanly` (stage 15-7f).
- **A playlist with a backslash in its name stopped the Traktor write on a collection with no playlists yet
  (Python only)**: `insert_root_node` put the new tree in with `re.sub(r"<PLAYLISTS\s*/>", block, ...)`, which reads
  `block` as a template: a `\` in a playlist's or folder's name raised re.error (and `\1` or `\n` would have changed
  the text). The Rust code handed that case back to Python; it now puts the node in as it is. Found by stage 15-8's
  goldens. Test: library traktor.rs `backslash_node_goes_in_as_it_is`, tests/goldens_nml.rs.
- **A scan whose workers all died ended as if it had finished (Rust only)**: workers.rs's pool didn't replace a dead
  worker; with none left it read the closed channel as the end, and the tracks never handed out were dropped without
  a line (exit 0, "analyzed" short). A dead worker is now replaced while tracks are left (one replacement a track at
  most); if none can start, each track left gets an error row. Test: collection_write.rs
  `tracks_left_when_every_worker_died_are_still_analysed` (the stand-in's "die").
- **A scan that failed mid-run analysed every track left before saying so** (Python's `finally: pool.close();
  pool.join()`, carried over): the scan loop's error now stops the pool at once (`imap_unordered_until`'s cancel flag,
  set by the scan hooks' `stop`). Test: collection_write.rs `a_scan_error_stops_the_workers_at_once`.
- **Errors named core's ops/function.rs instead of their line (Rust only)**: `.map_or_else(bad_value, Ok)` passed the
  #[track_caller] bad_value as a function value. 35 sites now use `fail::OrBad::or_bad()`; a Traktor number that isn't
  one says `invalid literal for int() with base 10: '…' (Traktor's collection)`. Test: fail.rs
  `or_bad_says_where_it_was_called`.
- **Windows update could leave a file missing (Rust only)**: replace()'s move-aside renamed the running file to `.old`;
  when the new file then couldn't be renamed in, the target was gone and the restore skipped it. `.old` now goes back.
  Test: appcmds.rs `a_file_moved_aside_comes_back_when_the_new_one_cant_go_in`.
- **Multipart Range answers on Windows had a boundary of 26 zeros (Rust only)**: read from /dev/urandom, the error
  ignored. Now std's randomly seeded hasher. Test: web.rs `multipart_boundaries_are_random_hex`.
- **`styles` before setup said only "No such file or directory"**: now "Style models missing. Run `dj-track-analyzer
  setup` first." Test: cli.rs `styles_before_setup_says_to_run_it`.
- **`cargo clippy --workspace` stopped at deny-by-default lints** (analysis groove.rs's percentile `1.0 - 1.0 - 1.0`,
  library setplan.rs's `b != b`, standalone.rs's `n <= 0` on a usize), so the crates after them were never linted.
  Rewritten to the same bits. `audio` (ffmpeg-next's default features name codecs FFmpeg 8.1 dropped) is linted only
  through app-build.sh's build, so lint with `--exclude audio`.
- **Tag saves rewrote the whole audio file (Rust only)**: tags' `write_in_place` wrote every byte from 0, so a kill or
  full disk mid-save left a corrupt file, a WAV/AIFF tag change rewrote 50-100 MB, and bytes another app changed
  since the open were written back. It now writes from the first byte that differs from what was read: same length,
  only the changed range; longer, the file grows first and the tail is written; shorter, the tail then a cut. Still
  byte for byte mutagen 1.48.1's result (checked on all nine types, tag and untag). Test: tags lib.rs
  `a_save_writes_only_from_the_first_changed_byte`.
- **.ogg files holding FLAC weren't tagged (Rust only)**: stage 5 left mutagen's oggflac out ("OggFLAC files are not
  supported", an error in `tag`), but ffmpeg writes FLAC into .ogg by default and 1.x tagged them. Ported
  (`ogg::Codec::Flac`: the comment packet behind a 4-byte FLAC block header, no padding, new pages; the length from
  STREAMINFO or the last page). Byte for byte mutagen's. Test: tags ogg.rs `ogg_flac_reads_and_saves_its_comment`.
- **"Nothing to change: everything is already up to date." after a run with errors** (Python's say_if_nothing counted
  only): it now says nothing when the output has errors. Test: cli.rs `a_tag_run_with_errors_isnt_up_to_date`.
- **The page's grid undo restored the backup, then failed on a malformed grids-last-written.json** (Python's order
  too): `undo_write_n` reads it before restoring. Test: rekordbox_grids.rs `grid_fix_into_rekordbox_and_undo`.
- **rbsync's `norm` sliced `&p[1..3]` (Rust only, Windows)**: "C:" before a non-ASCII character panicked; now
  `p.get(1..3)`. Test: rbsync.rs `a_drive_letter_before_a_non_ascii_character_doesnt_panic`.
- **The dev build's zip had no binaries (Rust only, not shipped)**: dev.yml zipped `git archive HEAD`, as for 1.x, while
  release.yml adds app.yml's `bin/<system>/`. Once 2.0 was on main, a copy on the Dev channel would have updated the
  page's files and kept its old binary. dev.yml now calls app.yml and adds `bin/` as release.yml does. The restart
  dialog also still said 1.x's "installing its packages first". Found while settling 15b-4.
- **A zip's data/ could stay half behind after 2.0's move to the per-user folder (Rust only, Windows)**: the launcher's
  hidden `-h` check ran the move; its rename failed (a file held open: in gate-fresh by the gate's own sqlite3
  connection; for a user, an antivirus or indexer can do the same), so it copied, and removing the old folder left
  part of it. The next start then said "data isn't used … move what you need by
  hand", though all of it had moved. Now `-h` doesn't move; a rename or removal failing because a file is in use is
  retried for about 5 s (`retry_in_use`); after a whole copy whose old folder can't go yet, `.moved-from` in the data
  folder names it and the next start removes the rest. Found by gate-fresh run 47542157331. Test: host.rs
  `a_data_folder_left_after_its_copy_goes_at_the_next_start`.
- **A Windows install's `update` from a terminal never installed (Rust only, not shipped)**: it downloaded and checked
  setup.exe and wrote `updates/install.json`, but only the page's POST /api/restart ran it; starting the app again
  started the old version, and the marker waited. Now `web`'s start runs a pending setup that passes the same checks
  (installed = its `from`, the SHA-256 again) when nothing answers on its port (`webjobs::setup_at_start`), and the
  CLI's note says to start the app again (Quit the analyzer first if the page is open). Tests: update.rs
  `a_waiting_setup_installs_when_the_app_starts`, `a_setup_from_another_version_doesnt_run_at_start`.
- **A cut-off page upload left its .part file (2026-12-07, Rust only)**: when the browser closes the connection, hyper drops
  the handler's future, so code after its `await`s doesn't run. Clean up in a `Drop` (`web.rs` `Part`). Test: page_mix.rs
  `a_closed_upload_leaves_no_copy`.
- **The Mixes page used another mix's recording (2026-12-07)**: a mix opened in Files or from disk kept the `MIX_ID` of the mix
  seen before, so Preview and Export cut that one. Test: web-tests/mixes.test.mjs.
- **`mixes --peaks` and `--transcode` skipped analyses saved as .txt (2026-12-07)**, which the Mixes list shows. `peaks::save` keeps
  the text around the JSON. Test: page_mix.rs `peaks_of_a_mix_saved_as_text`.
- **The Setup tab didn't open when Rekordbox's grids couldn't be read (2026-12-07)**: the new-labels count's ValueError wasn't caught
  there, only in `/api/to-learn`. Both use `labels_skipped` now. Its "app is open" warning also asked about Traktor with Rekordbox
  chosen (`running_now`). Tests: rekordbox.rs `setup_opens_when_rekordboxs_cues_cant_be_read`, rekordbox_write.rs `refuses_while_rekordbox_runs`.
- **The Hype page (2026-12-07; tests: web-tests/hype.test.mjs, page_hype.rs)**: its list stayed as it was after a track panel edit or
  undo, or a job (only Tracks and Colours were reloaded: now `reloadList()`). After a header sort, "least hype first" did nothing
  and the line above the table named the wrong order (`hypeOrder`; ticking it clears `S.hypeSort`). Gems with least hype first came
  most hype first (the server, so `hype --gems --least` too, and `snapHype`). `limit: 500` cut a bigger library, unsaid. The app's
  guessed colours looked like your own (`guessMark`). A tempo view didn't say which tracks it misses (`viewBehind`, its button now
  `data-native`, wired for every page). Key "abc" showed a ValueError, 13A was taken, a negative BPM or % found nothing (`hypeAsk`: a
  hint, and that filter is left out). J / K and the panel's ‹ › went into rows folded away on Simple (`stepRow` opens the fold;
  Colours' "Show … more" too).
- **A tempo view's scan called rows done whose analysis was gone (2026-12-07, Rust only)**: it compared size, date and source BPM only,
  so after `VIEW_STRETCH` joined the cache version (or a stopped scan) every old row counted as analysed while the cache had nothing:
  no colours at that tempo, old genres. A row is done only with its analysis in the cache version used now:
  all of it (`Cache::whole`), as a scan stopped between a track's emb and deep rows left it with no colour for good.
  Tests: tempscan.rs `a_row_without_its_analysis_is_done_again`, colors.rs `emb_alone_is_not_a_whole_analysis`.
- **A part-scanned tempo view got hype ranked on that part, and none for the rest (2026-12-07, Rust only)**: with 20+ tracks in the cache
  `hype::compute` scored those and cleared the others. A view is scored with all its tracks or keeps what it had (`HypeHooks::all_or_none`);
  the normal library still scores what it has. Test: hype.rs `a_view_part_analysed_keeps_its_hype`.
- **The tempo report moved held colours, and filled its lists (2026-12-07, Rust only)**: `tempo::compare` didn't know the holds, which the view
  loaded and the Tracks tab respect; a hype that isn't known counted as 0; Turn hardest, Turn prettiest (was "Stay prettiest / turn prettier")
  and the risers were filled to the limit with tracks going the other way. Fixed bars now: a list can be empty. A held colour is in neither Turn list
  (it showed as "Green → Green (-2.06)"). Tests: library/tempo.rs `a_held_colour_stays_yours`, `lists_have_fixed_bars`.
- **A tempo view's audio was quieter than the track (2026-12-07, Python too)**: Rubber Band's command line starts again with less gain when its
  output would clip. With what R2 loses by itself (0.8-1.7 dB), stretched audio was a median 3.7 dB down: colours about 0.5 harder, hype off. `--ignore-clipping` is no way out (it cuts
  at 0 dBFS). `stretch_analysis` turns the audio down first and up to the track's own RMS after. Tests: webmedia.rs `the_stretch_keeps_the_loudness`, `headroom_is_…`.
- **A tempo view pulled every colour to the middle (2026-12-07, Python too)**: the colour model, trained on unstretched audio, keeps 65-70 % of the
  scale on stretched audio, so Reds turned prettier and Magentas harder whatever the track. The line is taken out of the stored view position
  (`colors::straighten`); don't take it out again where a shift is read. Fixing only the loudness made it worse (Red +0.71).
  Tests: library/tempo.rs `the_stretchs_own_shift_is_taken_out`, colors.rs `a_views_colours_lose_the_stretchs_shift`.
- **The Colours page (2026-12-07; tests: page_colours.rs; the page's script only by hand in Chrome)**:
  "Recolour them" (`review --apply` without `--planned`) recoloured tracks marked Keep and ones with a picked colour, over the marks
  (`decided`; `--track` refuses them). `tracks_meeting_it` / `meets_apply_threshold` counted kept tracks, which --apply skips. A colour
  taken off in the DJ app (None now) counted as unchanged in the review, its marks and `webread::review_marks`: `colour_changed`
  (`colour_removed` on the row). A failed colours/explain (a view loaded) returned before Kept always was drawn. Unmark all and
  its count took picked colours from `S.tracks.native`, not there on a tempo view: the review sends `picked_paths`. The panel's Hold
  colour and Forget left the review, the Kept card and the cached tracks (`held_colour`, `colour_review`) as they were
  (`S.reloadColours` reads both, `colourHeld`); ticks of tracks that became kept or recoloured stayed, so a mark took them along.
  `forPage` left "or: dj-track-analyzer tempo native" in, "Sounds like" had your colour's tooltip, each mark lost the keyboard
  focus (`keepFocus`). Hold / Release colour on ticked tracks left `colour_review` and an open panel as they were (tracks.js `held`).
  Marks past `limit` are listed all the same (can't happen while training saves 100 disagreements).
- **The track panel (2026-12-07; the page's script only by hand in Chrome; page_stats.rs for the mix rule)**: a failed save showed nothing
  (`check()` cleared its message). ✎ Edit, Hold and the colour buttons drew the cue box anew, and Ignore, Rescan, smooth loops and an
  approved cue's slot, kind or length drew the list anew: unapproved ticks and the zoom were lost. `openTrack` on the open track keeps
  its `#cuebox`; `redrawCues` puts back what differs from how it was drawn; only Approve ticked and Clear start over. What changed on the
  server (reanalyse, a grid write, cues approved from the list, retrained) must ask with `reopen(path, true)`. Closing the panel or opening another track
  let a play still starting start (`deckStop`). A handler that finished after you moved on took its track back: `reopen` does nothing
  unless `openWant` is that track, and a handler's `check()` nothing once its fields are gone. Edits not saved stay until you come back (`EDITS`, in memory). + Cue on
  a loop idea's beat ticked it as a loop, a hand-set cue dragged onto a suggestion vanished (`tickAdd`), "move my cue here" didn't reach the waveform or
  pads (a change event that doesn't bubble). Late slot answers of an older drawing landed on the newer (`box._slotAsk`). "genre None" in the mix rule.
- Traktor and Rekordbox audit (2026-12): a Rekordbox write that failed after its backup left the backup unmarked as
  the latest one, so the next undo refused ("can't check…") and the failed write counted toward the 10 kept: now
  `rbwrite::drop_if_unchanged` removes it when nothing was written, else marks it. Undo's check is
  `state_sha1` (master.db, plus the -wal when its first frame's salts match the header: Rekordbox quit without a
  checkpoint); before, undo passed and deleted that -wal. The prune counts only the same master.db's backups, and
  undone (`.restored`) ones apart from ones to undo. Cue plans skip an MP3 cue in the first frame (~26 ms): its
  Rekordbox time would be negative (rounded to 0 it would be added again on each run, the plan matching within
  1 ms). Rows with `rb_local_deleted` are left out of playlists, playlist songs, cues and history too, and the
  writer's playlist lookup. Traktor: `sync --genres-from-analysis` stamps the entries it changes
  (`stamp_if_unchanged`, as hype does), or Traktor's re-read of a file whose mtime moved put the file's genre back.
  The NML version note says older/newer/unreadable (it called Traktor 3's 19 "newer"). The factory-content skip
  (`traktor::in_traktor_content`) takes backslash paths. The tempo-view lock also matches the collection by
  resolved path.
- **Rekordbox audit, pass 2 (2026-12-09, Rust only)**: a tempo view loaded in Rekordbox locked only the one-track
  edit: a sync, the copy, crates, set playlists, cue and colour writes went into master.db over the view (and the
  sync read the view's colours back into the analyzer as yours), and colour training read them. `rbsync::write`
  refuses now (`refuse_if_tempo_view`, matched by master.db's path, as Traktor's lock is), but for the view's own
  load and switch back (`VIEW_WRITES`); sync and copy refuse up front (`view_lock`), `read_traktor_colors` too. Test:
  rekordbox_sets.rs `tempo_view_swap_and_back`. Windows: the copy keyed Rekordbox's paths with nfc ("C:/Music/a.mp3")
  and Traktor's location ("C:\Music\a.mp3"), so genres and colours matched nothing: `rb_values` keys with
  `rbsync::norm`, and set_colors / set_genres look rows up by `norm` too. The tests' master.db held backslash
  FolderPaths, which hid it: `make_master_db` writes forward slashes as Rekordbox does (`rb_path`, `from_rb`), so
  sync.rs `copy_traktor_into_rekordbox` covers it on Windows CI. `sync` / `sync --copy` with Rekordbox chosen
  passed `--nml` (Traktor's collection, per its help) as master.db to probe, cues, grids, playlists and the copy's
  reads, and the copy read Traktor from the Setup tab's collection: `--nml` is the Traktor collection copied from now,
  master.db always the Setup tab's. Test: sync.rs `copy_into_rekordbox_reads_the_collection_given`. Two samples
  with one file name: the second mapped to the first's copy in the sampler and was never added, without a word;
  `sample_copies` names it "name (2).ext" (a copy with the same bytes is used again). Test: sync.rs
  `samples_rekordbox_with_one_name`. `sync_tracks` counted refused adds as added and reported a change (and kept a
  backup) when every add failed: only what went in counts now. Test: sync.rs `tracks_rekordbox_counts_only_what_went_in`. The writer's
  `Session::cues` and `genre_first` read rows marked rb_local_deleted: a deleted cue in the slot of one to move was
  moved instead, and a track could be given a deleted genre (`add_genre`'s check skips them too). Tests:
  rekordbox_cues.rs `write_cues_leaves_deleted_rows_alone`, rekordbox_write.rs `sync_skips_deleted_genre_rows`.
  The page's Undo after writing cues restored the newest backup, whoever wrote it: it sends its write's `backup`,
  and `/api/cues/undo` refuses when that isn't the one undo would put back (`rbsync::next_undo`,
  `write::latest_backup`). Test: rekordbox_cues.rs `page_cue_undo_refuses_after_another_write`. A playlist gone
  from Traktor stayed in "From Traktor (Track Analyzer)" for good: the copy prunes the folder's others
  (`write_playlists`' `prune`). Test: sync.rs `copy_removes_playlists_gone_from_traktor`. Traktor too: relinking a
  moved file rewrote playlist KEYs spelled with `&gt;`, but Traktor writes ">" raw in attributes (checked on a real
  collection.nml: no `&gt;` at all), so a playlist kept a moved track's old key: both spellings are rewritten
  (library/tracks.rs `a_move_rewrites_playlist_keys_traktor_wrote_raw`). Left as is: `rbsync::info` (hype's stars,
  plays, colour) reads a loaded view as Traktor's `hype_traktor_info` does.
- **The copy into Traktor kept playlists gone from Rekordbox (fixed 2026-12-09, Rust only)**: "From Rekordbox (Track
  Analyzer)" was only added to, so a playlist deleted or renamed in Rekordbox stayed for good (the old name beside
  the new). The copy prunes the folder's other children now (`setplan::prune_folder`; "removed" and "…: removed" in
  its changes), as the copy into Rekordbox does. Not when Rekordbox has no playlists at all: the step stops first,
  on both sides. `with_playlist` (sets, crates, the copy) found a playlist by our own spelling of its NAME, `&gt;`,
  but Traktor writes ">" raw, so one Traktor had saved again got a twin on the next write: children are matched by
  the parsed tag now (`node_name`, `search_tag`: a plain `find('>')` stops inside the quoted name). Test: sync.rs
  `copy_removes_playlists_gone_from_rekordbox`.
- **A changed BPM left the genres of the old one (fixed 2026-12-10, Rust only)**: the genre rules go by
  COALESCE(traktor_bpm, bpm), but a scan (`store_traktor_info`) and `edit --bpm` / `--clear bpm` changed only
  `traktor_bpm`: a track moved from 126 to 130 in Traktor stayed Melodic House & Techno until `regenre`. Both compare that
  BPM before and after, and work out genre, genre_2, genre_3 and their scores again from the cache for the tracks where it
  changed (`regenre_at_new_bpm`, `regenre`'s maths: `cached_genres`), then put the hand genres back (`apply_manual`). A
  track whose file or cached scores aren't there keeps its genres and the scan says so: the new BPM is saved by then, so
  no later scan sees a change, only `regenre` does. Anything else that writes `traktor_bpm` or `bpm` must do this too.
  On a copy of the test collection: 12 tracks changed, then `regenre` changed none. Test: collection_write.rs
  `a_new_bpm_works_the_genres_out_again`.
- **Recolouring with a drive unplugged cleared its tracks' colours (fixed 2026-12-10, Rust only)**: `refresh_predictions`
  (the colour switch, training, `colors apply`, the views) set color, color_position and color_confidence to NULL for
  a file that doesn't exist, as for one with no cache row. A file that can't be reached keeps them now; one that's there with
  no cache row, or that the model can't place, is still cleared. Test: switches.rs
  `recolouring_keeps_the_colours_of_files_not_there`.
- **Tracks scanned before the CNN key never got one from a scan (fixed 2026-12-10, Rust only)**: only `keys` filled in
  cnn_key, so 7 tracks of the test collection still showed Essentia's key. A scan does it at the end (`missing_keys`), not
  for those it just analysed, and says nothing when none is missing. Test: collection_write.rs
  `a_scan_fills_in_missing_keys`.
- **`regenre` and learning your genres with a drive unplugged cleared its tracks' genres of yours (fixed 2026-12-10, Rust
  only)**: `refresh_my_genres` set trained_genre, nearest_genre and their confidences to NULL on every row, then filled in
  only the tracks found in the cache, and my_genre follows those two. Both callers had it (`regenre`'s `Memo::refresh`,
  genretrain.rs `refresh_one`, which the tempo views use too). A file that can't be reached keeps them now, as its colour does
  (`refresh_predictions`); one that's there without a cached sound is still cleared. What's kept is the older model's
  until the drive is back and `regenre` or a training runs again, so it can be a genre you've since taken out. Test: mygenres.rs
  `your_genres_stay_for_files_not_there`.
- **A partly unreadable file was analysed without a word (fixed 2026-12-10, Rust only)**: `audio::decode` counted the packets
  it skipped as damaged and nothing read the count. It isn't the measure either: a 35 s hole in an MP3 skips 1 packet, in a
  FLAC none, a file cut short none, and 3 of 515 healthy files skip 1 to 16 and lose nothing. `Decoded::lost` is what's
  short of the length the file's header states (FFmpeg's duration from the stream, not its guess from the bit rate), else the
  skipped packets' seconds. From 1 s lost the track gets `audio_note` (a column of its own: `error` with anything but
  "tags:" means not analysed, and is tried again each scan). The healthy files were all within 0.05 s. An MP3 cut short that
  has no Xing header can't be told. Tracks scanned before get the note when they're analysed again. Tests: audio
  `lost_seconds`, `a_file_cut_short_says_so`, pipeline.rs `a_note_for_a_second_lost_or_more`, collection_write.rs
  `a_partly_unreadable_file_gets_a_note`.
- **Undoing a sync could undo someone else's write (fixed 2026-12-10, Rust only)**: `sync_undo` put back the newest backup, then
  compared its name with the sync's record and stopped ("Undo stopped"): the later write was gone by then. It checks every
  step's backup first (`only_the_syncs`, also with --force): the newest ones not put back yet must be the sync's own, step for
  step, per backup name on Traktor (crates have setplan's). Setup and Recent changes offer the undo by the same rule
  (`sync_undoable` in native.rs; `library::jobs::sync_record_of` only says whose record it is), also not after a later write
  under another name (a set, a tempo view), unless the collection is still as the sync left it. A later crates or set write
  has no undo of its own, so it ends the undo of a sync with crates. `/api/grid/undo` takes the write's `backup` as
  `/api/cues/undo` does. Tests: sync.rs `undo_refuses_after_*`, rekordbox_grids.rs `page_grid_undo_refuses_after_another_write`.
- **Undoing a sync lost the accepted genres (fixed 2026-12-10, Rust only)**: `genre_picks_step` deletes the marks once written. They
  go to genres-last-written.json with the write's backup, and `sync_undo` marks them again. Test: sync.rs `genre_picks_*`.
- **A sync with nothing new rewrote the library and made a backup (fixed 2026-12-10, Rust only)**: Rekordbox keeps 10
  backups, so repeated syncs pushed out the one worth undoing to. Rekordbox: `rbsync::write_playlists` (crates, sets, `sync
  --copy`) deleted and made every playlist again and always said changed. One that holds the same tracks in the same order is
  left alone now; one that changed keeps its place in the folder (made again last, it would have moved to the end), a new one
  goes after the one before it in the list, and the copy makes them all again when Traktor has them in another order.
  Traktor: `install_smartlists` took the genres folder out and put it in first, before the crates the same sync had put there:
  it's replaced in its place now. Text compared equal only until Traktor saved the collection (it indents the tree, closes
  empty elements in their tag and writes ">" raw), so the Smartlists, crates, sets and the copy's playlists are compared parsed
  (`traktor::same_node`): don't compare our playlist nodes with the collection as text. Tests: sync.rs
  `a_second_sync_writes_nothing_traktor` (also as Traktor saves it) and `_rekordbox`, `copy_leaves_playlists_already_the_same`,
  traktor.rs `smartlists_keep_their_place`.
- **Sets and crates with a tempo view loaded (2026-12-10, Rust only)**: Traktor took them, Rekordbox refused them with every
  other write (pass 2 above). They're wanted: playlists for playing the view. `rbsync::VIEW_WRITES` lets them in (they hold
  tracks, not the view's values, and `tempo native` puts back fields, not a backup). A sync with the view loaded wrote the normal
  crates in Traktor and nothing in Rekordbox; both write the view's own now ("Warm-up @145", `view_tempo`) and skip the other
  steps with the reason. The crates go with the view: a sync takes out every other view's (`view_crate`; `Prune::ViewCrates`),
  so after `tempo native` it leaves only the normal ones, which stay as they are next to the view's while it's loaded; loading or
  switching a view leaves the crates to the next sync (both the user's choice). Sets have names of their own and stay. Traktor's `sync --undo` refused
  while a view was loaded, also for crates written over it: not when their backup holds the view (`traktor_undo`). A copy, and a Rekordbox sync without the crates step, still refuse up front. Tests: rekordbox_sets.rs
  `tempo_view_swap_and_back`, collection_write.rs `switch_between_tempo_views_and_back`.
- **Genre Smartlists went without a word, also ones still wanted (fixed 2026-12-10, Rust only)**: the genres step makes the folder
  from the genres it has just seen, so a list goes when no file's tag has its genre (wanted, the user's choice), but only Traktor's
  page preview said so. `smartlists_removed` names them now (the terminal's JSON and the sync's text, both apps), and Rekordbox's
  preview has the folder's `list_changes` (`smart_folder`). Two ways it took out lists still in use: `genre_picks` has genres for
  the accepted tracks only, so accepting one genre left just that Smartlist; and a file that can't be reached counted as
  having no genre. Both keep the genre the DJ app has for the track (`write::keeps_genre`). A file that's there without a genre
  tag doesn't hold a list. Tests: sync.rs `smartlists_follow_the_tags_*`, plans.rs `text_tells_*`.
- **The page's audit (fixed 2026-12-10, Rust only; tests: page_bad_input.rs, web-tests/jobs.test.mjs)**: any `?lib=` on /api/stats,
  /api/tracks, /api/hype and /api/suggest made an empty `data/at-<n>` (`lib_con` → `view_db`), a library in the View menu from then on.
  `view_there` is asked first (also for nan, inf, 0 and below), and /api/libraries lists only folders a view is read from: ask it before any new
  `view_db` call with a number from outside. A view deleted while the page shows it: `api()` reads the libraries again on a 409,
  and `loadLibs` goes back to Own BPM. Query numbers: `Query::num` refuses NaN and infinity with a 400 (limit, n and since gave an
  OverflowError 500; the suggestions' tolerance a panic, `fmt_g` of a NaN).
- **A server started again while a job ran (fixed 2026-12-10)**: /api/jobs then says `{"job": null}`, and the page kept the job running for
  good: the bar stuck, buttons disabled, `startJob` never resolved. `jobPoll` ends a job the server doesn't know as "Interrupted"
  (`jobLost`). Job ids started at 1 again, so an open tab took the new server's job 1 for the old one (no `jobEnded`, the old log kept):
  an id is now at least the time in ms (`webjobs.rs` launch), so ids only go up, also across restarts, and `jobPoll` relies on it.
  Tests: web-tests/jobs.test.mjs, page_jobs.rs `job_ids_go_up_across_restarts`.
- **Recent changes' Undo could undo a later write (fixed 2026-12-10)**: it sent `{}` to `/api/cues/undo` and `/api/grid/undo`, and its
  `traktor_undo` job named no backup either, so a card drawn before another write put that one back. /api/history gives the row's
  `backup` (no Undo when the newest backup isn't the row's), the card sends it, and `check_next_undo` runs for the job as well, also
  with force. Test: page_history.rs `an_undo_from_an_old_list_leaves_a_later_write_alone`.
- **Errors named the terminal on the page (fixed 2026-12-10)**: about 40 places showed `e.message` without `forPage()` ("Run again with
  --force" in the cue and grid write dialogs). `api()` and `postJSON()` word their errors when they throw them, so `e.message` is ready to
  show; a job's `j.error` isn't, that still needs `forPage()`. Test: web-tests/jobs.test.mjs.
- **A write's own Undo and Setup's could undo a later write (fixed 2026-12-10)**: the Undo in a write's dialog and Setup's "Undo the last
  change" (`#wr-undo`) started `traktor_undo` without a backup, so a write made since (the terminal, another tab) went instead. The dialog
  also named the backup from before its own write (Setup's answer, read when it opened). It names and sends the write's own now (`backupOf`:
  a colour write's is inside `result.traktor`), and Setup's the one it names: /api/setup's `undo_backup`, from `next_undo` like the check,
  since `traktor_backup` is only its file name, which the check never matches. Setup took the last name in plain order, so with ten
  backups in one second not the one undo takes. A write that made no backup offers no undo. Tests: page_history.rs
  `a_write_and_setup_name_the_backup_the_undo_takes`, web-tests/jobs.test.mjs.
- **A replaced file kept the old one's MAEST scores (fixed 2026-12-10, 1.x too)**: other audio of the same length, and anything that reads the
  cache before the scan (`regenre`, the colours) has `recover_key` move the old `emb` and `deep` rows to the new file's key. The scan then
  wrote its own `emb` and took the old `deep` row for a hit: genres from the old track's scores, `--rescan` too. Two guards, both needed:
  a scan that finds another fingerprint drops the file's rows (`ScanHooks::forget`, `store::forget`), and `store::emb_put` drops the
  `deep` row under its key when the embedding there is another one (`--rescan` and tracks without a fingerprint). The same audio gives the same
  bytes, so a new date, new tags or `--rescan` still don't run MAEST again. A track scanned wrong before this fix can't be told from a
  right one, and `--rescan` keeps it. Checked with the real models: scores bit for bit a fresh library's. Tests: store_tests.rs
  `another_embedding_drops_the_maest_scores_moved_with_it`, collection_write.rs `a_replaced_files_cached_analysis_is_dropped`.
- **A tempo view kept a replaced file as "the same audio" (fixed 2026-12-10, 1.x too)**: for a new date or size, `tempscan::plan` asked only
  for the same BPM and a cached analysis, which `Cache::whole` finds by length. It compares the fingerprint now (`scanloop::same_sounds`,
  core.md "Audio fingerprints") and asks the cache last, since asking moves the rows. Tests: tempscan.rs
  `a_replaced_file_is_not_the_same_audio`, collection_write.rs `a_tempo_view_sees_a_replaced_file`.
- **Our BPM was 1 or 2 off on one track in nine (fixed 2026-12-10, Rust only)**: Essentia's beat tracker gave 449 of 509 tracks the BPM
  Traktor has, also where the beat is steady throughout. It's fitted to the whole track now (pipeline.md "Our BPM is fitted"), on by
  default. Keep: no CACHE_VERSION change (the cached scores don't depend on the BPM); tracks scanned before are fitted once by the next
  scan (`bpmfit::catch_up`), and their genres worked out again only where the DJ app has no BPM, also after a stop or an error, since a
  later scan sees no change; `bpm` and `bpm_essentia` are written in one UPDATE that checks the BPM is still the one read. Predicted
  colours aren't worked out again for a changed BPM (shifts of 0.001 with a trained model, 0.011 with the starter's, in steps of the scale),
  and a model needn't be trained again: trained on the old and on the new BPMs the best one's error is the same (1.16 per colour).
  A tempo view stretches from COALESCE(traktor_bpm, bpm), so its next scan redoes the tracks whose own BPM moved and that the DJ app has none for.
  Tests: dsp bpmfit.rs, collection_write.rs `a_scan_fits_the_bpm_of_tracks_scanned_before`.
- **Undo after a tempo view in Rekordbox put the view back (fixed 2026-12-10, Rust only)**: a view's load and switch back make
  ordinary backups in rekordbox-backups/ (Traktor's have a name of their own), and `rbsync::undo` didn't look at views: after `tempo
  native` it restored the view's values with tempo-loaded.json gone, and while a view was loaded it took it out but left the record. A
  backup says now what it has to do with a view (its `tempo-view` file, `rw::mark_view`): the view's own are never put back
  (`rw::backups` leaves them out), one made over a view (sets, crates) only while that view is still loaded, any other only with none
  loaded (`undo_allowed`, also with --force). Traktor's `traktor_undo` refuses a crates backup that holds a view switched back since.
  Setup and Recent changes ask `offered_undo`, `sync_undoable` also `view_came_after`. Backups from before this have no mark: a switch
  back's still goes as an ordinary one. Test: rekordbox_sets.rs `undo_keeps_out_of_tempo_views`.
- **`sync --undo` went over changes saved since (fixed 2026-12-10, Rust only)**: with one step already undone by itself it forced the
  first restore too. Only the steps after the first are forced (they start from the backup just put back). `--force` didn't reach the grids
  step, which then refused: it does now. Test: sync.rs `undo_checks_after_one_step_was_undone_*`.
- **Undoing a write lost its approvals (fixed 2026-12-10, Rust only)**: only the page's own cue Undo brought cues back, and only
  `undo_write` the grid fixes: after `sync --undo` approved cue moves and deletions were gone (new cues went in again from cue_written,
  also once cleared), after `traktor --undo` both. Every undo goes through `undo_last` now: the library, then the approvals kept for that
  backup in {cues,grids,genres}-last-written.json. Each write keeps its own there (`keep_written`: "earlier" holds up to 9 before it), cues
  with the cue_written rows from before, which go back too. Anything that writes approvals into a DJ app must keep them this way. Tests: sync.rs
  `undo_brings_back_approvals_*`, rekordbox_cues.rs `undoing_two_cue_writes_brings_back_both_approvals`.
- **The copy skipped playlists called "From …" (fixed 2026-12-10, 1.x too)**: it left out every top-level playlist or folder whose name
  starts with "From ", both ways. Only the copies' own two folders are (`COPY_FOLDERS`, `copied_from_the_other`). Test: sync.rs
  `copy_takes_playlists_of_yours_called_from`.
- **A track with MAEST's scores cached failed its whole analysis when MAEST couldn't load (fixed 2026-12-20, Rust only)**: with the
  model not downloaded (data copied from 1.x before **Download the new analysis models**) or failing to load, `maest_classes()` was empty,
  and `style_step` stopped with "ValueError: MAEST classes and scores differ in length", so the track got no result at all. Cached scores
  whose classes can't be read now leave the genre to EffNet, as with MAEST off (a log line says so; `genre_basis.maest` says why), and the
  cache keeps them. No unit test (it needs the models): checked on the binary with a copy of the cache and MAEST's graph left out.
- **The sync's Stems step failed on a Traktor collection where its playlist was empty (fixed 2026-12-20, 2.1 only)**: Traktor saves a
  playlist with no tracks as `<PLAYLIST ENTRIES="0" … />`, and `tracks::into_playlist` only knew `</PLAYLIST>`: "the playlist Track
  Analyzer stems has no </PLAYLIST>" on every run. It's opened for the new keys; with none, nothing changes. Found by audit-sync's
  `stems` check on the real collection. Test: tracks.rs `the_stems_playlist_saved_empty_by_traktor`.
- **`sync --copy` put Rekordbox's coarser BPM into Traktor's grids (fixed 2026-12-21, 2.1 only)**: the copy's grids step from
  Rekordbox (`library::cues::grid_set`) took a grid as the same only within 0.005 BPM, finer than Rekordbox holds it (hundredths,
  rounded or cut off: Traktor's 129.999893 is 129.99 there). On a real library it wrote 288 tracks' BPM, up to 0.01 off,
  so up to 47 ms off by the end of a track. Now `same_hundredth` takes Traktor's BPM as Rekordbox's when Rekordbox's could
  hold it, and where only beat 1 differs the copy moves beat 1 and keeps Traktor's BPM. 115 MP3s had their two grids one
  1,152-sample frame apart (the two decoders' offset, which the fixed one didn't match on those files): now
  `one_frame_apart` leaves such a grid in both directions and lists it "check it by ear". Found by audit-sync's
  `roundtrip` (`TEMPO.BPM` outside `MAY`). Tests: sync.rs `copy_rekordbox_grid_keeps_traktors_finer_bpm`, cues.rs
  `copy_grid_tests`.
- **Rekordbox key writes added a second djmdKey row for a key already there (fixed 2026-12-21, 2.1 only)**: keys went in
  under `classic_name`, spelled with sharps (`G#`, `C#m`), and a row was reused only under that exact name. A library
  in Open Key (`9m`) or spelled as Rekordbox spells (`Ab`, `Dbm`: flats but F#) got a new row beside its own. Now
  `rbwrite::key_row` reuses the row that means the key in any notation (the one most tracks have), `classic_name` spells
  as Rekordbox does, and a hand edit to the key a track already has in another notation changes nothing. Found by
  audit-sync's new `edit` job on a real library. Tests: sync.rs `key_picks_rekordbox`, `key_edit_into_rekordbox`.
