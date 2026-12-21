# Tempo view, Lexicon, clips, mix reports, tracklists

- A mix's `peak` {db (highest sample), true_db (BS.1770, 4x; = FFmpeg's ebur128 to 0.1 dB on three sets), at, clipping: [{start, end, ms}],
  at_limit (share of its seconds at full level)} (`crates/analysis/src/peaks.rs`). Traktor's limiter holds every set's `db` at 0.0 without
  clipping, so true_db (+0.4 to +1.9) and at_limit (4-97%) are what tell sets apart. Measured in the
  analysis, or later by `mixes --peaks` (`crates/app/src/peaks.rs`, the page's job `mix_peaks`), which keeps the file's date since the
  Mixes list sorts by it. Clipping = 4+ samples in a row at full level with an edge (`EDGE`): without it a clean 40 Hz tone at 0 dB
  counted. An MP3 is decoded to 16 bits, so its `db` is 0.0 at most. `/api/saved`'s `peak`: true, false (can be measured), "gone" (no recording);
  `unmeasured`: its transcoded files without levels. `mix_peaks` takes `ids` (the mixes shown, or all that lack something: `fillMixes`).
- A mix's transcoded files (`crates/app/src/mixcopies.rs`, `data/mix-copies.json`; `copies` in `/api/saved-file`; POST `/api/mix-copies`): found beside the
  recording by name, or chosen; not in the analysis, which Reanalyse replaces. Levels hold while size and date match.
  Their loudness is `analysis::peaks::lufs` (BS.1770 in doubles): the analysis' own, Essentia's in floats, read a -14.00 LUFS set (FFmpeg's ebur128) as -13.9.
  It's left alone there, as models are trained on it.
- `mixes --transcode` (`crates/app/src/transcode.rs`, job `mix_transcode`): the passes of a shell script it replaces, its FLAC and MP3 bit for bit:
  silencedetect, loudnorm (measuring), then one ffmpeg with an output per format, each its own `-af` (an asplit would share
  one sample format). The gain is plain `volume` when it fits under the ceiling, else loudnorm limits (aiming 0.5 dB under it).
  WAV and FLAC keep a 16-bit recording's 16 bits (TPDF-dithered after a gain; a plain silence cut stays bit-exact), else 24-bit:
  a 24-bit FLAC of a gained 16-bit hour came out 14% bigger than Traktor's WAV (820 vs 720 MB), the 16-bit one ~470 MB (2026-12-10).
  LAME raises the true peak (0.6 dB on a limited hour at 320 kbps), so the MP3 can have its own levels (`--mp3-lufs`, `--mp3-ceiling`; the dialog's default
  is 0.4 dB under the rest's, the command's the same as the rest's). One over the higher of the two ceilings gets `again` in `mix-copies.json`: the job's
  options to make it with (`lower`: limited lower by what it was over plus 0.1 dB, which cost 0.1 LUFS; a plain gain that much quieter), and the page asks
  (`lowerDialog`; never made again by itself, the user's choice). Without `again`, `MIXPAIR.again` guesses from its levels.
  The first two passes are kept in `mix-copies.json` (`heard`: while the recording's size and date, the silence, loudness and ceiling are the same), as they're half of an hour's 4 minutes: the file is the same without them. To compare
  with ffmpeg by hand, unset DYLD_LIBRARY_PATH: the tests' value swaps Homebrew's LAME for PyAV's, and the MP3 differs.
  `--recording` (CLI only, 2026-12-18; the page's Transcode… is on a saved mix and passes `--mix=<its analysis>`): a recording not analysed
  yet, by its path, its file name in the Recordings folder, or its name without the ending = `webread::recording_picks`' pick (Analyse a mix…'s
  rule: the analysed one, else lossless first, never a transcoded copy). Its files go in mix-copies.json under `media::resolve_audio`'s path,
  what `analyze` saves as `file`, so they're the mix's once it's analysed; one analysed already goes under its analysis' `file`. Every
  recording (`--mix` too) is found before any is made.

Detail moved out of CLAUDE.md so it loads only when needed. Code is the source of truth.
The Python files and functions named here are 1.x's: CLAUDE.md's table has the Rust files, and a Rust function
names the Python one it ports in its doc comment (`grep -rn resolve_audio crates/`).

- `tempo.py`: `tempo` command, the catalogue as heard at one tempo (default 145, `--bpm` for any).
- `lexicon.py`: `tempo load/native --lexicon` via Lexicon's Local API.
- `clips.py`: `clips <analysis.json> --video <final.mp4>`: cuts `analyze --highlights --offset` suggestions (video
  times from the JSON; highlights carry `rank`, 1 = best score) out of the finished video with ffmpeg: 720p previews
  in /tmp/clip-previews/<json stem>/, or `--pick` (numbers or M:SS-M:SS ranges) at 1440p30 h264_videotoolbox 16M
  next to the video as `<video>-clip-N.mp4` (N = suggestion number; own ranges `-clip-7m35s-8m15s`), no overwrite
  without --force. All clips are checked against the video's length before any is cut. Re-encodes (exact cuts; `-ss` before `-i`). Previews also measure
  movement in the same decode (64x36 grey at 2 fps, mean frame diff) → overall rank = mean(audio rank, movement
  rank) among the clips; files named "#overall clip-N MmSSs.mp4" (a new preview run deletes the old ones), --pick still takes N. Test set: audio #2 was at
  the 6th percentile of movement (checked: static), audio #4 at the 97th (lively).
- `mixreport.py`: `mixes` command + /api/mixes-report (Mixes tab `#mixes/~all`, `renderMixReport`; in snapshots): saved mix
  JSONs (newest per recording) added up: `keys` (heard = our CNN key ≠ Traktor's, key lock on, any heard model), `view`
  (heard_mood vs own_mood / view_mood, mean and mean abs distance; genre as heard = view's / own), `shape` (each set in 20 equal slices: hype time-weighted over the tracks playing via
  `web.played_tracks` + blend lag, colour played longest, LUFS; per mix and mean, drawn by `shapeTimeline`), `arc` (timeline segment
  mood by fifth, each mix once), transitions (CNN-keyed mixes only). Read-only.
- `tracklist.py`: `analyze <mix> --tracklist`: Traktor history NML (COLLECTION entries joined to PLAYLIST
  ENTRY/PRIMARYKEY KEY = VOLUME+DIR+FILE; EXTENDEDDATA STARTDATE = y<<16|m<<8|d, STARTTIME = seconds of day,
  DURATION = deck run time, which includes faded-out tails, so plays overlap ~70% of a mix). Recording start from
  Traktor's `Recording_YYYY-MM-DD_HHhMMmSSs` name or `--start`. No start or no covering history with `--tracklist` auto → `NoHistory` (a SystemExit): `analyze`
  carries on without the check and saves `tracklist_skipped` (the reason; summary line), `tracklist_skipped_kind` (start / history:
  the page's own wording, `skippedNote`) and `recording_start`; the page's **Started at** (one recording) = `--start`; a named file or `--chapters` still stops. Main stretch = start → next start, shifted by a
  measured blend lag (0-150 s, the one where most keys match), middle 60% judged. Key lock on unless off wins by
  ≥2 tracks. Sped >4%: genre = mix acts at played BPM with PSY_GATE vs native acts per track
  (speed-up and stems/effects both really change the genre, only the psy shortcut is
  removed; earlier "native + (mix − view)" and "library genres by time" were dropped). `mixing` = mix − view
  acts. Fields `*_uncorrected` = no gate. Since 2026-11-01 also `key_model: "cnn"`, `keylock.matches_per_lag`, per track
  `library_camelot`, `heard_mood` (mood_patches over the judged window), `own_mood`, `view_mood`/`view_genre` (the view
  db near the played tempo), `transition` (`camelot_step` from the previous heard key) + `transitions` totals.
  Highlights carry `energy` (`mood_energy`: mean of party + aggressive heads per second); `--clip-mood W` adds W × energy
  to the score (default 0 = the same picks as before, checked). `--chapters`/`--highlights`/`--offset`: video time = recording time −
  first track's start (`anchor()`; `first_sound_seconds` without a tracklist) + offset, offset read off the
  finished video by the user (required for --chapters; never guessed from the audio); highlights from 1 s means
  of EBU short-term loudness, level + 0.5·rise (capped 8 LU), windows touching < −45 LUFS skipped. Missing data → SystemExit saying how to get it.
  In Rust (crates/library `mixes.rs`, docs/RUST.md stage 12a): the key/placing parts and `_runs`, `parse_offset`,
  `anchor`, `to_video`, `chapters`, `mood_energy`, `highlights`, `describe_highlights`, `tracks_heard`; each takes
  `python=True` (the reference), and input Rust doesn't take runs in Python. `highlights` relies on numpy's
  pairwise-sum `mean`: a numpy change there would show in the `tracklist` gate step.
  The pure parts of mixreport.py, clips.py, clipdesc.py and standalone.py's helpers are in `mixtools.rs` (stage
  12a-2a), the same way (`python=True`; gate step `mixtools`); `mixreport.summarise(mixes)` is `report` without
  `load`. Their I/O (loading, the library reads, ffmpeg, Demucs) stays Python's. standalone's
  `bands`, `_stretch`, `Mix` and `_nnls` (scipy's nnls) are in `standalone.rs` (stage 12a-2b-1; gate step
  `standalone`, synthetic audio): values to float rounding, decisions equal. `find` itself (from the tracks on) is in `standalone_find.rs`
  (stage 12a-2b-2): load/load_stems/split/grid/say hook back into Python; `find(python=True)` is the reference.
  Stage 12b (12b-1 to 12b-7) moved the rest of the Mixes routes to Rust: tracklist's history reads and `check`
  (the mix's measuring and groove windows on threads, `_mix_steps`), mixreport's `load`/`report`, clips (same ffmpeg
  argv) and clipdesc (`decode`, `Recording.match` via realfft, `describe`, `save`). Each keeps `python=True` as the
  reference. Python keeps argparse, `jobs.py`, `web.played_tracks`, `NoHistory` and the ffmpeg/ffprobe binaries.
  Stage 12 closing run (2026-11-29): steps tracklist, tracklist-history, tracklist-check, mixtools, mixreport,
  clips, groove, standalone and clipdesc all identical; `tracklist-real` 15 of 15 mixes identical; `standalone-real`
  14 of 15, the one miss being the accepted near-silent bar at 2096.75 s of Recording_2026-11-23 (-37.4 vs -37.2 dB,
  ill-conditioned NNLS, see docs/RUST.md); pytest 413 passed, 6 skipped. The real gates crash on a recording that
  vanishes mid-run (an external drive dropping out), so keep the drive connected directly.
- `standalone.py` (`result.standalone`, with a tracklist; off with `--no-standalone`): long blends that work as
  their own track. Each original is lined up with the mix (speed searched ±1.5% around played/own BPM, lineup
  points every 12 s, ≥60% agreeing to 1 s), then each bar of a change is unmixed by NNLS on a 96-band log
  spectrogram (8 blocks per bar). Stem file (`gridfix.find_stem`) → per-stem fit, a track plays in a bar when ANY
  stem is within 12 dB of that stem's solo level (first 20 s of its window); no stem file → whole-track fit, or
  Demucs over the played stretch with `--standalone-separate` (`separate()`; never run for real yet). Rule: both
  tracks ≥ 32 bars in a row, single off bars allowed; key clash only noted in Why. Fixed bar, no quota: no pick →
  `closest_miss`. Output: `picks`, `changes`, `closest_miss`, `measured_with`, `rule` (+ `near_db`, `min_bars`, `gap` for the page's wording), `names`, `timestamps`
  (chapters at offset 0 for the full-set description). Page: `standalonePanel(d)` in web/js/mixes.js: level strip per change from `bars`, preview via
  `/api/mix-audio?id=<saved id>` (web.mix_audio: only the `file` a saved dj_mix names; Range for seeking), timeline row
  `saTimelineRow`.

### Tempo view (`tempo.py`)
- `analysis.stretch()` = Rubber Band CLI R2 `-c 6 --centre-focus` for the scan (`brew install rubberband`, 4.0; R3 only for the player, `listen=True`). R3 moved style scores 0.52-0.68 at +0.6 % vs 0.16-0.22 for a plain resample (flipped genres), R2 0.20-0.26 (2026-11-12); `tempo.VIEW_STRETCH` in the view cache version; `analyze_file(tempo=(src, target),
  genre_bpm=target)`. Source BPM = Traktor's, else ours. BPM is set to the target, not measured on stretched audio.
  The scan's stretch has `--no-threads` (2026-12-07): identical audio in 15 of 15 (5 tracks × 3 tempos), 20 % less CPU and 25 % less wait
  measured during a scan. The player's R3 pieces keep their threads (not measured).
  It's turned down 18 dB first and up again after (`webmedia::headroom`, 2026-12-07; `VIEW_STRETCH` is now `r2c6cf-rms`): Rubber Band starts
  again with less gain when its output would clip. Same audio but for that gain (the rest at -152 dB), 2 s instead of 6-9 s a track
  (3 tracks at 145: 1.1-1.3 dB louder). R2 itself loses another 0.8-1.7 dB, about evenly over the bands, so `stretch_analysis` then
  brings the output's RMS up to the input's.
  A track already at the view's BPM isn't stretched (`stretch` returns the audio as is; neither engine is a passthrough at ratio 1: R3 is up to
  -55 dBFS off), so its view analysis equals its own (11 tracks over the 135/145 views, colour shift 0.0).
  The colour model gets OUR BPM measured at the track's own tempo (`analyze_file(own_bpm=…)`, `refresh_predictions(own_bpm=…)`),
  as the native position does, so the shift is the tempo's alone (with Traktor's BPM, tracks 1-2 BPM apart shifted ~+0.13 extra on a test collection).
- Separate data in `data/at-<bpm>/` (cache.db with CACHE_VERSION + "|tempo-<bpm>", collection.db with
  extra `source_bpm`, `native_color_position`; `traktor_bpm` = target, so BPM_SQL gives the target). A changed source
  BPM drops that track's view cache. Models + colour model shared, never retrained on the view.
- The view's cache stores the STRETCHED duration: `analysis.STRETCH` {path: bpm/source_bpm} (filled by
  `tempo.view_db`, replaced per view) scales the expected length for `_recover_key`, only while CACHE_VERSION is a
  view's (`|tempo-`): `base_cache()` and `web.library()` leave STRETCH filled, and dividing the native duration by it
  made native recovery fail (psy gate and native colour position silently skipped). `tempo scan` only updates
  size/mtime for files whose cache recovers instead of re-stretching them.
  A row whose analysis isn't in the current cache version is done again (`tempscan::plan`), and a view's hype is scored with all its tracks or left as it was.
- Psy gate: sped up, the models hear Psy-Trance 0.6-0.9 in house that scores 0.0-0.1 at its own tempo (a tempo
  shortcut, not the BPM rules). In a view Psy-Trance/Goa are capped at 1.5 × the track's own-tempo psy
  (`tempo.view_genres`, in the scan loop and `tempo refresh`).
- Juke hold (mix tracklist only, 2026-11-11): house played at ~163 came out Footwork on Juke 0.12-0.13 once psy
  was capped. `tracklist.corrected()` caps Juke/Footwork at 1.5 × own-tempo too (`tempo.JUKE_STYLES`).
- `load`/`native` = carry-over swap: only INFO GENRE/COLOR/COMMENT (views loaded before 2026-10-28 remembered RATING; `native` restores whatever field is stored), the genre Smartlist folder (@<bpm> folder takes
  the native folder's place, `traktor.swap_root_folder`), each changed entry's MODIFIED_DATE/TIME and the clock
  change. State in `data/tempo-loaded.json` as {VOLUME|DIR|FILE: {field: [yours, view]}}; `native`
  restores a field only if it still holds the view's value (clock always). Colour in view = user's colour +
  (view position − native position), both from the current model, the view position without the stretch's own shift: `colors::straighten`
  (in `refresh_view`, after predicting) fits shift = base + slope × native over the view's tracks (`library::tempo::stretch_line`, 30 or more; not
  those already at its BPM) and stores the view's color, color_position and confidence without it, so every reader gets it. The average shift is
  about 0 by design: a view shows which tracks move more than the rest. Test collection at 145 (the old, quieter audio): line +1.09 − 0.35 × native,
  Red +0.36 → +0.05, Magenta −0.88 → −0.10, on another colour 230 → 159 of 489; what's left still goes harder with more speed (−0.36 a +10 %).
  Rescanned with the track's own level (2026-12-08, 490 tracks at 135 / 145 / 165): every colour within 0.1 of 0, `tempo report` has 91 / 125 / 143
  on another colour (held ones stay), −0.35 / −0.34 / −0.30 a +10 %, LUFS within 0.1 of the track's on average; 28-29 min a tempo. Round trip byte-identical (except an old "Hype NN" in INFO RATING, which `load` strips for good); real Traktor 4
  opened, rewrote and closed a loaded NML and `native` still matched every value.
- Switch (2026-12-09; Rekordbox 2026-12-21): `tempo load --switch` = native then load in one write (`native.rs::switch_views`:
  `unload_text` then `build_view` on its result, so the preview is the real change and one backup holds the collection
  before); the clock keeps yours from the state. The state's `previous` (a list, a stack) gets the view it came from;
  `tempo load --previous` (job `tempo_switch_undo`, the undo of `tempo_switch`) pops it. Rekordbox does it too (2026-12-21): `rbsync::tempo_switch` runs
  the unload and the load in one master.db session, so one backup and a real preview. Not `--back`: `tempo … --b 2.5` was an abbreviation of `--bpm` (CLI goldens).
  A plain load while a view is loaded refuses, naming the Tempo view tab's buttons (`already_loaded`). The page's header
  line (libNote) offers Load / Switch / back to normal when the page shows another tempo than the DJ app has
  (`tempoMatch`); never writes by itself.
- Backups: `collection.nml.before-tempo-view-…`, `Traktor Settings.tsi.before-tempo-view-…` (`traktor --undo`
  ignores them). `traktor.refuse_if_tempo_view` blocks sync/write_hype/set_colors/undo while loaded.
- Traktor re-reads file tags on deck load / Check Consistency when the file's mtime ≠ ENTRY MODIFIED_DATE/TIME
  (UTC date + seconds into that day); the file's genre/colour then replace INFO GENRE/COLOR (and COMMENT, from the file comment tag).
  So `load` stamps changed entries with the file's mtime (`traktor.file_stamp`, field "MODIFIED") and refuses while
  `FileAccess.TagsSerialization` ≠ 0 in Traktor Settings.tsi (`--force` overrides). Confirmed in real Traktor 4.5
  (2026-12-12): Syncthing touched ~440 files each morning (bytes the same) after a load; each track loaded into a deck
  got its file's genre/comment back and MODIFIED = the file's new mtime, so it left the view's genre Smartlists.
  `traktor --restamp` (`tt::restamp_pass`, page: the `#stampnote` banner, `/api/restamp`, job `restamp`) stamps every
  entry again by `stamp_if_unchanged`'s rule and, with a view loaded, gives the view's value back to a field that is
  yours again (a comment: equal without its "Hype NN"). A re-read entry's stamp already matches, so those are found by
  value, not time. Each stamped entry is named with why (`RestampPass::stamped_tracks`): "file" (the file is later),
  "traktor" (the entry's date is later: Traktor changed the entry itself, the file untouched, e.g. 2026-12-15 on a
  file last changed 12-12) or "none" (no date). Whether Traktor re-reads on deck load when its date is the later one
  isn't verified (only the file-later case was). Backup = `tk::BACKUP_PREFIX`; `traktor --undo` takes it back over a loaded view when the newest
  backup holds that view's folder (as set playlists).
- `load` sets `Status.Master Tempo` in the .tsi to the view BPM (`traktor.set_setting`). Traktor saves no deck Sync
  state and no clock-master state.


### Lexicon (`lexicon.py`)
- Local API localhost:48624/v1 (off by default; spec lexicondj.com/developer/api-docs.yaml): GET /tracks,
  PATCH /track, POST /playlist (type 1 folder, 3 smartlist), DELETE /playlists. Locations come as
  `/Volumes/Macintosh HD/Users/…` (prefix stripped to match).
- Changes genre, colour (same shift; non-main shades left alone), comment ("Hype NN" appended) and energy (view
  hype 1-10; empty energy is 0, not ""). Smartlists use StringRegExpMatch on whole "; " entries.
- State `data/tempo-loaded-lexicon.json` {lexicon id: {field: [yours, view]}}, written before editing.
  Before each real load/native: SQLite backup API copy of `~/Library/Application Support/lexicon/main.db`
  (ro URI, integrity_check) → `data/lexicon-backups/` (keep 10).
- Real load tested (smartlist counts exact); `native --lexicon` only against a mock API so far.
