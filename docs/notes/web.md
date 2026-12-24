# Web page: resources/web/, jobs, update (1.x: web.py, jobs.py, update.py)

Detail moved out of CLAUDE.md so it loads only when needed. Code is the source of truth.
The Python files and functions named here are 1.x's: CLAUDE.md's table has the Rust files, and a Rust function
names the Python one it ports in its doc comment (`grep -rn resolve_audio crates/`).

Page source layout (in `resources/`, beside `bin/`, since docs/RUST.md stage 15-6): `web/index.html` is the shell (head, header, nav); `web.page_html()` replaces its
`/* include: … */` and `// include: …` lines with `web/style.css` and `web/js/*.js`, in the shell's order, so the
browser (and Export snapshot) still gets one document with one script scope. Edit the part you need:
`core.js` (constants, helpers), `library-overview.js` (library, router, Overview), `tracks.js` (Tracks, drawer),
`gridcheck.js` (the track panel, its cues and beat grid check), `deck.js` (deck player), `hype-colours-tempo.js`, `jobs-update.js`, `setup.js`,
`upkeep.js` (Upkeep tab), `mixes.js`, `files-init.js` (Files tab, `init()`). A new file needs an include line in index.html.

- Upkeep tab (2.0.0, `upkeep.js`; was Setup's "Into your files" card): every write, from `/api/setup` like Setup (so
  `rerenderSetup` and the job panel serve both). Buttons go by `data-w` (`UPKEEP_DO`), not ids: an undo or take-back sits
  twice, in its section's heading and in Fix and tidy. Status line: `last_sync` (sync-last.json's time while it's this
  app's record; gone after its undo) and `upkeepWaiting` (scan.scanned_not_in_app, uncoloured once there's a colour
  scale). The tab's dot + count (`upkeepMark`, setup.js) counts only the tracks a sync would add and the old-backups
  question, never the uncoloured: a track kept uncoloured on purpose would keep it lit. `#setup/changes` redirects to
  `#upkeep/changes`.

- `web.py` + `web/index.html`: `web` command, Starlette/uvicorn (direct deps) on 127.0.0.1:8766, one
  vanilla-JS page (no CDN). Reads through the CLI's own functions (`collection.summary/mix_suggestions`,
  `hype.find(rescore=False)`, `colors.review/kept`, `colors.explain(extract=False)`, `tempo.report/status`).
  `web.library()` swaps collection.DB + cache globals per request under a lock (tempo.view_db sets them) and
  restores them (the saved globals are read inside the lock, or a view's stayed for good). In a view the Tracks tab,
  Overview colours and hype show `tempo.view_colours` (your colour from the NATIVE db + the model's shift, as `tempo
  load` writes it; held stays yours; `web.colours`, `hype.find(colours=)`), not the view db's unshifted copy. Mixes/Files tabs read run output JSON from `logs/` (`--logs`; endpoints are /api/saved*, since
  tracker blockers block `/api/log?`); `_json_in` tolerates teed stderr. Mixes' **Analyse a mix…** = job `analyze_mix` (`analyze <file> --out
  <first logs folder>/<stem>.json`, `jobs.MIX_DIR`; replaces an earlier one, via a .part file so a failed run keeps it), its list from /api/recordings (`web.recordings`: Browser.Dir.Recordings
  + the default folder, one row per stem, lossless preferred, > MIX_THRESHOLD_SEC). A dropped file: POST /api/recordings/find
  (name + size → that recording's path, no copy), else /api/mix-upload streams it to data/uploads/ (header
  X-Track-Analyzer: upload + Origin check instead of a JSON body; refused while a job runs), deleted when the job ends, the upload is cut off, or its dialog closes first (/api/mix-upload/discard). Timeline: hype view (default, `ta-mix-view`) = per 2-min segment the
  library hype (time-weighted) + Traktor colour (longest) of the tracks playing, from `web.played_tracks` (saved_file adds
  `library`, by path, which tracklist output carries since 2026-10-31, else artist+title; native db) and the tracks'
  start + blend lag; not measured from the mix audio (at 145 the models hear psy, as in the psy gate). Clicking a mix genre/style/mood
  bar (`MIX_SEL`) fades the segments without it (style/mood against the strongest segment) and tints tracklist rows (genre = the
  track's heard genre, else its main stretch's segments time-weighted); segment `mood` = the mood heads over its patches
  (`mood_patches`, analyses since 2026-11-01; whole-mix `mood` unchanged). Writes: POST /api/hold, cue/sample endpoints (all JSON
  body + Origin check against CSRF, `from_this_page`), and jobs (below). Host header must be 127.0.0.1/localhost
  (TrustedHostMiddleware, `allowed_hosts`; any with --host 0.0.0.0, except in a container: + TRACK_ANALYZER_HOSTS): against DNS rebinding, which passes the Origin check.
  Every failure answers JSON {error} (`failed()`: SystemExit 409, bad input 400, else 500 + logged); the page's
  `readJSON` copes with a non-JSON answer. A view that isn't there is a 409 everywhere (`view_there`, webread.rs: `view_db` would create
  an empty data/at-<bpm>), and the page then goes back to Own BPM (`loadLibs`). The `/audit-web` skill checks all of this live, plus phone width and light/dark. `--export` / /export = snapshot: page + `window.SNAPSHOT` (every tab's data,
  hype in 3 orders filtered client-side as hype.find does, default-rule mix suggestions per track, mix JSONs only). The Tracks filters/sort/scroll survive a refresh in sessionStorage (`ta-tf`, `ta-scroll`), the open track in the address (`#tracks/<path>`, `hashTrack`).
- `/guide/` (webguide.rs): the docs/GUIDE.html, docs/commands/ and docs/img/ this copy ships (zip: all of docs/; installers:
  package.sh's `app_folder`), by an allowlist, since a checkout's docs/ holds private files too; nothing else of docs/ is
  served. A copy without docs/ is sent to the guide online. Links: footer, View, ⌘K.
- `jobs.py`: the web page's Setup tab. `setup_status()` (models, tools, Traktor counts cached per NML mtime, scanned /
  not-scanned / changed-on-disk-since-scan, models' mtimes, tempo views, last `traktor --undo` backup) and a one-at-a-time
  job runner: `python -m dj_track_analyzer.jobs <cli args>` (= cli.main; a str SystemExit is sent as one ERROR_MARK
  stderr line) in its own process group, stdin DEVNULL (so `colors review --apply` never asks; the page passes `--yes`
  after a dry-run preview). Only `ACTIONS` (name → label, argv builder that validates options, writes?) can run; writers
  get `--dry-run` for the preview; `UNDO` maps writer → undo action. Stop = SIGINT to the group (scans save), SIGTERM
  after 20 s; `web.serve` stops a running job on exit. `analyze_mix` queues: `options.files` = several recordings, run one
  after another by `_wait` (also past a failure); an analyze_mix started while one runs joins `_queue`; `busy()` counts
  the queue; Stop clears it; `state()` lists it as `job.queued`, and the last jobs that ended as `job.ended` (a queued mix starts
  the moment the one before ends, so the page's poll may never see that one end: `jobPoll` ends them from this list, `JOB.failed`). Log = stderr lines (`[n/total ~eta left] what` or `[n/total] what` → progress with `what`; the page's bar falls back to
  `job.last`, the latest log line, so every action says what it's doing; `\r`
  segments → `live`, curl's meter); result = the JSON on stdout. Routes /api/setup, /api/jobs?since=, /api/jobs/start,
  /api/jobs/stop; /api/saved-file/delete (`web.delete_saved`: moves a listed saved file to its folder's deleted/, which
  `saved_files` doesn't read); `write_cues`/`undo_write` refuse while a job runs. `Start Puppi3's Track Analyzer.command` (repo folder):
  stops on an Intel Mac (keep 1.5) or Linux not on x86_64, then loops `bin/<system>/dj-track-analyzer web` (a checkout:
  `target/release/`'s) while it exits 75 (restart after an update); opens the page if 8766 already answers. Both launchers pass their switches to `web` (`--no-open` and `--port` also steer that check; `--export`/`-h` skip it; relative paths are the app folder's, as they cd there). `Start Puppi3's Track Analyzer.bat` is its Windows twin (CRLF via `.gitattributes`; `APP` is set below `:run`, so a 1.x .bat an update replaced mid-run goes on in 2.0's). A 1.x launcher's `uv run dj-track-analyzer` lands in the shim (`pyproject.toml` + `src/dj_track_analyzer/cli.py`), which starts the binary. Setup's Update training / Update beat-grids buttons are disabled when `learnNew().none` / every grid is checked; a real `cues_train` job recounts the proposed corrections in the background (`web._after_job`).
- `update.py`: `update [--check|--dry-run|--undo]` + the Setup tab's update card (/api/update: `web.update_status`,
  GitHub's releases API cached `UPDATE_EVERY` 6 h, `update_check` setting = "check when the page opens"; `update_channel` (stable/dev, `update.pick`): Dev offers the rolling `dev` prerelease when its commit ≠ the app's COMMIT file, never one based on an older version; a beta (`is_beta`: v2.0.0b1, a GitHub prerelease) is offered only to a copy on a beta of the same version (`offered`), and `release_key` puts it before its release, while the `AFTER` steps compare `version_key` (no beta part); a release zip removes COMMIT; jobs
  `update` / `update_undo`, previewed in writeDialog). Zip installs: the newest `v…` release's zip (SHA-256 from the
  API's asset `digest`), only the app's files (`PROTECTED` data/, logs/, .venv, .git never), each written via a temp
  file + rename, files gone from src/ removed (nothing deleted elsewhere); old copies + update.json in
  data/app-backups/ (last 3) first, a failure halfway restores them. The gate (`dsp/check_native.py`, group `appcmds`) points `TRACK_ANALYZER_APP` at a
  stand-in app folder and `TRACK_ANALYZER_RELEASES` at a release list whose zips are file:// URLs. Clones: `git pull --ff-only` on clean main,
  undo = `git reset --keep`; a pull that moves the app out of track-analyzer/ (no pyproject.toml left, one in
  the parent) → `_moved_to_root` moves the untracked files up (not .venv, caches deleted), no backup/undo, no
  restart (the old launcher is gone). `REPOS` = old name then puppi3s-track-analyzer, first answer wins
  (sets `REPO`/`RELEASES_PAGE`); drop the old one once the rename has shipped. `AFTER` {version: step keys} = steps a release needs afterwards
  (add a line when a release changes the genre list, analysis or models; `views` = `tempo scan --all`, left out with no tempo view: `steps_here`); `pending_steps` vs setting
  `app_version_seen` (missing + a collection.db = 1.0.1) → the card's Run buttons. Restart: POST /api/restart →
  server exits `RESTART_CODE` 75 under a launcher (env `TRACK_ANALYZER_LAUNCHER`), whose loop starts it again
  with --no-open; without one (1.0.1's launchers, a terminal) the binary replaces itself with the new one's `web`
  (`webjobs::start_again`: exec on Mac/Linux, a child it waits for on Windows). The .bat must stay under 1800 bytes: cmd.exe
  re-reads a running batch file by byte offset, and 1.0.1's launcher reads on at byte 1817 after an update replaced
  it (past the end it just stops; `tests/test_update.py`); its own loop is one parenthesized block, parsed whole.
- Starter and Quit (stage 15b): `crates/starter` builds `puppi3s-track-analyzer` (~1.3 MB, on Linux ~6, beside the
  binary in `bin/<system>/` and app-build.sh's `target/app-dist/`; Windows subsystem "windows", so no console). It is
  what the installers start: page answers on 8766 → open it, exit; else it asks the binary for the data folder
  (`DJTA_PRINT_HOME=1`, after `host::settle_home`'s move, whose note starts the log), runs `web` with
  `TRACK_ANALYZER_LAUNCHER=1` and CREATE_NO_WINDOW (its jobs share that hidden console), output to
  `<data>/logs/web.log` (the last run's as web-previous.log), loops on 75 with --no-open, exits on 0/signal/Windows'
  0xC000013A; another code → if the page answers now (two starts at once) open it, else a message box (MessageBoxW,
  osascript, zenity/kdialog/notify-send) with the log's last 12 lines. POST /api/quit (`webjobs::quit`, refused while
  a job runs) stops the server with 0 (`web::wind_down` then waits for the writes into the DJ app that run in this process and gives every other request on the blocking pool 2 s, `rt.shutdown_timeout`: dropping the runtime waited for all of them, and one asking a share that stopped answering kept the process alive minutes after Quit or a restart, 2026-12-24. **A handler that writes into Traktor or Rekordbox itself, not in a job, holds `web::writing()?` from just before the write until its Recent changes row is noted**, taken after `lib_lock`: `write_cues`, `write_grids`, `app_undo`, `edit_track`; without it Quit cuts the write off, master.db saved and its ANLZ files not. Tests: web.rs, standin/page_quit.rs); the Setup tab's footer has its button (`quitApp`, jobs-update.js), and the page
  then shows a "stopped" card with the tabs hidden.
- **The log's own lines** (`app/debuglog.rs`, 2026-12-23): only the `web` command's process writes them (stderr, so
  the launcher's web.log; a job's or a worker's output is the page's job panel, a terminal command prints what it
  always did). `<date time>  slow: …` whatever the switch says, for anything of 5 s or more
  (`TRACK_ANALYZER_SLOW_MS` moves the bar; the tests use 0): a request (`web::handle`), a named step (`web::Doing`:
  each `say` ends the step before it; a step still running is said after 1 min, 10 min, then every 30, by a thread
  that looks every 5 s), a wait for the library lock with the request that held it (`webread::lib_lock`, names from
  `web::work`'s thread-local), and a run of file checks (`debuglog::Files` around `cues::one_path_each`,
  `grids::tracks` and `grids::warm_offsets`: count, total, the slowest one's disk or share by `root_of`, never its
  folders or name). `<date time>  debug: …` with the debug log on: the same things from 0.1 s (requests: all but
  /api/doing and /api/jobs when they answer at once), the slowest file's full path, and each job's lines
  (`webjobs::Job::add`). Always, without a word before the text (`debuglog::say`): `webread::start_facts` (version,
  system, data folder, the DJ app's library and its tracks per disk or share, a mapped drive with its share; read
  without the lock and without looking at a track's file), the run's first /api/setup step by step as each begins (a
  stuck one is the last line), and each job's start and end with its time. On: `web --debug` (`debuglog::flag`, that
  run only; kept over the page's restart, which passes the arguments on), `TRACK_ANALYZER_DEBUG` (not
  empty, 0, false, no, off) or `"debug_log": true` in settings.json, read once; POST /api/debug-log {on} saves the
  key (left out when off) and takes effect at once (`debuglog::set`; the variable keeps it on), {reveal: true} shows
  the log's file; /api/setup's `debug_log` {on, env, file} (`file` null in a terminal run). The Setup tab's row:
  `debugLogRow`, `debugLogBind` (setup.js). Tests: debuglog.rs, tests/standin/page_debug_log.rs.
  **Why:** a Windows report (2.0.2, a 7,179-track collection) of the Setup checks sitting about two hours on
  "counting your new colours and cues", then on "checking the beat grids", with no CPU or disk use and a one-line
  web.log. Its cause is the next entry.
- **Tabs on a network share** (2026-12-24, the same report: 2.0.3's Setup took 5 minutes to open, every switch of tabs
  hung). Four causes, all of them asking a slow share about 7,179 files, two while holding `lib_lock`, which every tab
  needs: (1) Setup, Upkeep, Tracks and to-learn asked about every file on every visit; (2) the Colours tab's
  `colour_explain` took each coloured track's size and date (`store::cache_key`) one by one under the lock, so one visit
  froze the tabs after it; (3) the cue corrections' count read the cue model and opened a file per track, under the
  lock; (4) `/api/restamp` started over with every load of the page. Now: the server keeps a slow look's answers
  (`ondisk::keep_slow`; a disk that answers in under 0.7 s is asked every time, as before). Found files stay found and are
  asked for again behind the answer after 2 minutes, missing ones after 1; `ondisk::forget` when a job that isn't a
  preview ends. `store::known_files` gives a cache key the look's size and date. The count reads the model once, skips
  tracks with no bars in the cache (`cues::heard`), takes the lock only for the approvals, and saves every 30 s.
  - The page has one `/api/setup` on its way and at most one waiting (`getSetup`, setup.js): each visit of Setup or
    Upkeep, each return to the window and each start sent its own, and an abandoned one runs on in the server. The
    reporter's 2.0.3 asked about 41 million files overnight that way.
  - Never ask about a track's file while holding `lib_lock`: `look_at_tracks()` first, then the lock.
  - Measured with 7,179 made-up tracks at 13 ms a question, in a real browser: 2.0.3's Tracks tab wasn't open after 50 s;
    now 2.5 s the first time, then 0.1 to 0.3 s for every tab and no file asked about (also while the count runs).
- **Every long loop says how far it is** (2026-12-24, the same report: a scan silent for 9 minutes after "7179 tracks
  found on disk"). `library::counter::Counter` (`new(total, what)`, `at(done)`): nothing in the first second, then a
  line every 2 s, `[1200/7179  ~2:10 left] what`, and the page's numbers (`host::counted`, installed in `main`; the
  web server's own process says nothing). `host::item` for one item after another with a name. A new loop over tracks
  gets one of them. `counter::show` / `PROGRESS inf` = no time yet, which also drops the loop before's numbers
  (`Job::counted`; `Job::at` keeps the count). `[0/N] analysing` is said before a scan's first track, with the time at
  `scan_pace` when there is one. A job without a counter shows how long it took last time (`job_seconds` in
  settings.json, `before_s`). The log says a running job's count and time left after 10 s, then every minute
  (`webjobs::note_job`), never a track's name.
  - **Is the file there?** In a job, `ondisk::exists` / `is_file` make one counted look at every track's file once
    asking has cost 0.7 s (`present_when_slow`, armed in `native::run`), and keep only that a file is there, for 10
    minutes; sizes and dates are always the disk's, or a `look_counted` kept to one loop. Use them for a track's file,
    not `Path::exists`.
  - `/api/tracks`, `/api/to-learn` and the cue corrections' count look at the gridded tracks' files first
    (`look_at_grids`). The page's time left was dropped beside an item's own number ("3 of 12 · name", every stems
    job): `progressText`.
  - To check: a dylib that sleeps 13 ms in `stat`, `open`, … for the test's music folder (`DYLD_INSERT_LIBRARIES`; not
    through `timeout` or another system program, which drops it), 1,500 made-up tracks, the stand-in analysis. Before:
    names, traktor, sync, regenre, grids check, cues scan and tempo scan silent for 20 to 40 s and more, /api/tracks
    over 25 s. After: no silence over about 4 s, /api/tracks 1.8 s. Still one by one: `/api/restamp` opens each file
    whose date differs from Traktor's (in the background; it holds nothing up, and runs once, not per page load).
- **The Setup checks on a network share** (fixed 2026-12-23): that collection is on a mapped share, where one file
  check took 13 ms with the share answering well. One /api/setup asked about every track's file four or five times
  (`collection_tracks`, `scan_counts`, `one_path_each`, `grids::tracks`, `warm_offsets`), one after another, under
  the library lock: minutes at best, hours on a slow share, with /api/tracks and /api/stats waiting behind it. Now
  `webread::look_at_tracks` asks once per file, 32 at a time, before the lock (`library::ondisk::look`), and those
  steps read its answers through `ondisk::metadata` / `exists` / `is_file`. The answers belong to that thread and
  that call, so the next call sees the disk again, and writes, scans and jobs never use them. The header's file-times
  notice (`restamp_status`) does the same. Keep a new per-track file check in these calls on `ondisk`. Also:
  `grids::results_of` opened every MP3 and M4A to make its cache key, checked or not (one commit each the first
  time); it now does that only for tracks with a `gridcheck` row. **2.0.3 had this but for one check** (the same
  report, 2026-12-24: still stuck on "reading Traktor's collection"): `tk::left_out` → `own_list_files_of` →
  `collection_files` asked the disk itself about every track, to find the few in `_RECORDINGS` and `_LOOPS`. It now
  takes the lists' keys first and asks about those only, through `ondisk`; that also spares the scan, `colors apply`
  and stems, which call it without a look. `genres_traktor` and `lexicon_missing` make a look too. To count what is
  asked, interpose `stat`/`open` with a small dylib (`DYLD_INSERT_LIBRARIES`) and call the page: 300 tracks were 600
  questions in 2.0.3 and are 300 now. A test of the answers alone can't see it. Not measured on a real share yet.
- Tray icon (2.0.3; `crates/starter/src/tray.rs`, crate tray-icon): the icon loop has the starter's main thread, the supervising loop (`supervise`) its own. It asks
  GET /api/tray-icon every 2 s (`trayicon.rs`: show, busy, line, ask; one path per route, so the switch posts to
  `/api/tray-icon/set`), with a small JSON reader (`page.rs`). Quit asks while a job runs, then stops it (≤ 40 s) and
  quits; a server that doesn't answer in 10 s is killed. macOS: with an icon, LaunchServices knows the detached starter
  as the running app, so a second double-click arrives as `applicationShouldHandleReopen` (it opens the page); the menu
  is set on the NSStatusItem itself (`attach`), as tray-icon's own way opens it for a mouse only, not VoiceOver.
  Linux: its `ksni` feature (StatusNotifierItem over D-Bus, no GTK; ~6 MB starter). GNOME shows none without an
  extension: the poll then says `?seen=0` (no `IsStatusNotifierHostRegistered`) and the page doesn't mention an icon; one
  shows when a panel comes later. A left click only sends an event there, so it opens the page. The question is zenity's or
  kdialog's, else the page's (`#quit`, which only asks). Hidden = the icon is dropped (KDE lists a passive one).
  Its menu also has Logging ▸ View log (the file itself, so it works with a hung page) and Debugging, the debug log's switch (`debug` in the poll;
  the starter keeps the state itself: a tick read at the click may be old or new) and Report a problem (`#report`; no
  answer: the log and GitHub's new issue page).
  The zip's launchers run `web` in their window and start `puppi3s-track-analyzer --icon-only <their switches>` beside it
  before each run (`follow.rs`): it waits for the page (≤ 5 min, no icon until then), takes the server's `pid` from the
  poll and goes when that process ends, so a restart gets a new icon from the new version. A lock file per port in the
  temp folder keeps it to one. A hung page: Quit ends that process. The .bat has ~45 bytes left under its 1800 limit.
  They set `TRACK_ANALYZER_LAUNCHER=window` (the starter: 1): any value means "restart with 75"; 1: the starter saves
  `logs/web.log`; `window`: the server does (`debuglog::keep`; before, View log and a report showed an installed copy's
  old log, or none). Every line of the server goes through `debuglog::out` (`host::log`, `line`, `say`), so a plain
  `eprintln!` there is missing from that file. It is opened once the port is ours, goes on in the same file after a
  restart, has panics, and ends with "Stopped." also when the window is closed (SIGHUP, Windows' close event), which is
  how a report tells a crash. The starter's icon learns the path from the poll (`log`).
  Settings `tray_icon` (false: hidden), `tray_icon_met` (the page's one hello was shown). Art:
  `packaging/icon/make_tray.py` writes `crates/starter/icons/*.rgba`. The page's `#tray` is the changes tray, not this.
- Report a problem (2.0.3; `report.rs`: /api/log, /api/report; `reportSheet`, `logSheet` in jobs-update.js): Markdown for
  a public GitHub issue, copied by the user, never sent. `hide` takes out names: data and home folder, paths, a command's
  words, a counted line's track, titles (" - "), quoted words in a job's output. New kinds of log lines with names need a
  case in its test. A run before that didn't end with "Stopped." adds its log's end.
- Updates per install kind (stage 15b-4): a release lists `zip`, `setup`, `dmg` and `deb` (`webjobs::ASSETS`);
  `check` gives a package its `download` and why not; packages stay on Stable. win-installer: the `update` job
  downloads and checks setup.exe and writes `updates/install.json`; /api/restart then stops the server, which runs it
  `/SILENT … /starterargs=--no-open` detached (`run_setup`, the SHA-256 checked again, only while the installed
  version is the marker's `from`) and ends with 0; setup.iss starts the starter after it. A terminal's `update` writes the same marker: `web`'s start (`setup_at_start`, before the runtime) runs a pending one that passes those checks instead of starting the page, when nothing answers on its port, without `/starterargs=--no-open` unless `web` had it (nothing reloads a page then). mac-app: the job swaps the
  `.dmg`'s app in (hdiutil, ditto; the old one in app-backups, only the newest kept; `appcmds::mac_update`, undo swaps
  it back); a translocated or read-only copy gets a why-not. deb: the card links the `.deb` with the apt line; `running`
  (the version the server started with, when the disk has another) offers Restart; `version_ran`/`version_before`
  settings give the version to go back to. core.js' `INSTALL_KIND` (written in by `page_html`) and `START_HOW` word
  "start it again" for the kind: Start menu, Applications, apps menu, or the launcher.
- "Loading…" line: `web.doing(text)` names a step while it runs (the yielded `say` renames it for progress), and
  `respond()` names the requests in `ASKED` as "Getting …". `/api/doing` is a plain async route (not the thread
  pool), so it answers while the pool's threads are busy; `core.js` asks it every 700 ms only while a `.loading`
  box shows, and writes the steps into a `.doing` line inside each one. A new slow step or endpoint: wrap it in
  `doing()` or add it to `ASKED`. Every `.loading` box must drop its class before it's refilled (all do).
- Names from the DJ app: `web.tracks` fills an empty artist/title from `dj_meta()` (both apps' `track_meta` carry
  `artist`/`title`; a Traktor TITLE equal to the file stem is its filler, not a name; a name Traktor
  cut at a letter like ū comes whole from the file's name, `names::uncut`, and the write corrects it in Traktor too, or Traktor
  would read the file's tags again) and lists the fields in
  `names_from_dj`; the track cell marks them and the head shows the `names` job button. `names.py` writes them into
  the files' empty tags only (record data/names-written.json, cumulative until undone), refreshes the row's
  artist/title/size/mtime + cache key, then with Traktor stamps the entries (`stamp_if_unchanged`, NML backup via
  `traktor._save`). `names_undo` removes only values still equal to what was written, and stamps again.
  A file named some other way since its scan is in the plan too (`Nameless.have`): the tray counts it from the scan's
  row, so the write brings the row and Traktor up to date ("nothing would change" left the tray's count there for good).
- UX checks (docs/UX.md, 17-2): `scripts/ux.py make DIR --models …` makes the made-up states (fresh, small, big
  = 5,000 rows, rekordbox via the ignored `crates/app/tests/ux_master.rs`, optional collection copy); `ux.py shots`
  runs `scripts/ux.mjs` over `scripts/ux_shots.json`; `ux.py budget` measures S1's budgets (the baseline is in
  UX.md's Log). `ux.mjs` counts a tab as settled when `#main` holds no `.loading` after the address changed: a new
  tab that loads in parts needs a `.loading` box while it waits, or its time reads short.
- Tracks table (docs/UX.md, 17-3): `draw()` (tracks.js) filters and sorts every row into `shown`, then draws
  `BATCH` (120) rows. `drawMore(upTo)` adds more when an IntersectionObserver on `#tmore` sees the end within a screen,
  when a key moves past the drawn rows, for **Show all**, or for the open track (`markOpen` asks `S.trackRow(path)`).
  Anything that acts on "every shown track" must use `shown`, not the DOM. Rows: one tab stop (`tabindex="0"` on
  `focusPath`'s row). The keys are on the tbody: ↑↓/JK/Page/Home/End move, Enter opens, X ticks. Typing goes through
  `drawSoon` (one draw per frame).
  `all` must be `S.tracks[S.lib]`'s own list (holds and colours are set on that one): whatever empties `S.tracks` on this
  tab calls `S.reloadTracks()`, as `jobEnded` does. A phone's redraw draws the rows down to the screen's bottom at once
  (the page scrolls, not the table). A column that sorts its highest first needs `hi: 1`, or its ▲/▼ and `aria-sort` are
  the wrong way round. A head is a `th[aria-sort]` with a `span[role=button]` in it.
- `tk::memo(what, path, read)` (crates/app/src/tk.rs) keeps a reader's answer while the file's stamp (size, mtime,
  inode, ctime) is unchanged. `rbsync::tk_grids`, `dj_meta`'s Traktor `track_meta` and `colors::read_traktor_colors`
  use it, so `/api/tracks` and `/api/setup` parse collection.nml once per change, not on every request. Errors aren't
  kept. A new NML reader on a hot path should use it too.
  The trained models too: `colors::Bundles::read` (shared, `Arc<Cb>`) and `cues::mode_and_starter` (only the keys the mode
  needs), so `/api/tracks` doesn't parse my_cues.json (megabytes) and my_colors.json on every request.
- Look and focus (docs/UX.md, 17-4): text on a filled button uses `--on-accent`, the button `--accent-strong` (also
  links and accent-coloured text); `--accent` is for bars, rings and fills. Hype badges are `hypeBadge(n)` → class
  `hype h<n>` (`--h1…--h10`, the ink in style.css). A Traktor colour drawn as a fill: class `sw-<Colour>` (yellow,
  orange and green get `--sw-edge` in light). One `:focus-visible` ring for everything; an element that acts but isn't
  a link or button needs `tabindex="0"`, a role, and `data-go`/`data-mixsel` (core.js' keydown clicks it on Enter or
  Space). `#tip` (core.js) follows the mouse, keyboard focus and taps. `bars(items, {fold: {from, what, id}})` folds
  the items from `from` on under a "+ N …" button (Overview: `OVER.foldFrom`, js/overview.js, pure: under 6 tracks, from 100
  tracks on, never every genre).

- Keys, loading, tiles (docs/UX.md, 17-5): core.js' one keydown router takes the page-wide keys (`/` → `focusSearch`,
  `G` + O/T/H/C/V/M/F/S → `goTab`, `J`/`K` → `stepRow`, `?` → `keySheet`); it skips fields, open dialogs and
  ⌘/Ctrl/Alt, and runs before deck.js', which skips a key the router took (`e.defaultPrevented`). The sheet's switch
  (`ta-keys` = `off` in localStorage) turns the page-wide keys off; the rows' (tracks.js) and the panel's (deck.js)
  stay. `stepRow` asks `S.stepRow` (the Tracks table, through `shown`) and else walks `#main tr[data-path]`; an open
  panel follows. A new key: add it to the router and to `KEY_LIST`. `skeleton(kind, say)` draws a `.loading` box
  (tiles, cards, table, rows, card, panel; `SKELS` picks a tab's); the `.doing` line still lands in it. The Setup
  link's dot is `setupDot(part, why)` (not set up, update, labels to learn from). Every dot's reason is on its tab,
  beside a `WHYDOT` (the update card, Get started, Tracks' `#t-why` = everything to decide, `TODO` in query.js, Setup's bars for labels, `#su-learn`; Not now = `ta-learn-later` in localStorage, per
  model the counts dismissed, so any other count shows it again). Tracks' retrain box shows from
  `LEARN_BOX_AT` (20) new labels. Overview tiles: `overviewTiles(d)` from `/api/stats`, then `tileSparks(list)` when
  the tracks list arrives. Overview reads the list again with the numbers (`getTracks(lib, true)`: the old list stays until the new
  one comes, so the tray doesn't blink). After a job, a write or a return to the window: `redrawOverview()` (also from `reloadList()`),
  never `route()`: no skeleton, and `inPlace()` keeps the scroll and the focus. In a tempo view nothing about BPM shows. The Colours review and kept lists carry `artist`/`title` (`webread::add_names`).
- Themes (View → Theme, 2026-12-20): eight looks, each light and dark: Midnight (the default: no `ta-look`, or one this
  version doesn't know), Graphite (1.x–2.0's colours, exactly), Puppi3, Studio, Goth Girl, Goth Baddie, Bubblegum, High contrast. `<html
  data-look>` (localStorage `ta-look`, `LOOKS` and `setLook` in core.js) picks the look; `data-theme` (`ta-theme`,
  `setTheme`) stays the mode (View shows the looks as tiles, `lookHtml`: each `LOOKS` row carries a light and a
  dark swatch, the look's --bg --surface --bar --h3 --h6 --h9, so a new look needs its row there too; rows as even as they
  go, `lookRows`: ceil(n/4) rows, the longer first, 8 → 4 4, 9 → 3 3 3, 10 → 4 3 3, 17 → 4 4 3 3 3; each row a centred
  flex strip `.lrow`, a tile one column of the longest row wide, so short rows centre under long ones; ← → walk all the
  tiles as one row), so stored "light"/"dark" from before still work. style.css: one block per look and mode,
  each setting every themed variable (the most specific match wins whole); dark twice, in `prefers-color-scheme` (System)
  and under `[data-theme="dark"]`. Never `data-palette` for this: `[data-palette]` anywhere up the tree opens the
  command palette (palette.js' click handler uses `closest`). The colours come from a generator kept outside the repo
  (hype ramps built by luminance so the digit passes 4.5:1, 7:1 aimed at for High contrast); `--c-*`, the waveform
  and the cue pads are the same in every look. Native controls take the look through `html { accent-color: var(--accent) }`;
  Setup's done ticks are the accent (filled on its steps, soft in the strip so the filled one is the step you're on), while
  --good stays the status green ("Finished", good chips) in every look. The guide and docs/commands/ (ref.css: the same blocks, its own
  variable names) read `ta-look` and `ta-theme` in each page's head: served by the app they follow the page, opened as
  a file they use Midnight. Adding a look: a light and a dark block in style.css and ref.css, and a `LOOKS` entry.
- Header and rows (docs/UX.md, 17-6): one row: brand, tabs, `#q` (the Tracks search; typing on another tab opens
  Tracks, Enter or ↓ goes to the first row via `S.firstRow`, Escape clears; `TF.q` is its state and `draw()` writes it
  back after Clear filters or an Overview link) and `#viewbtn`. `fitHeader()` adds `.tight` (the name folds to the
  logo) only when the row would wrap; it runs on resize and when the nav changes size. The View menu (`viewOpen`,
  `viewHtml`, `viewFill` keeps the focus across a redraw) is a `.usemenu.viewmenu` built on open: rows of
  `menuitemradio` buttons calling `setLib`, `setMode`, `setRows`, `setLook`, `setTheme`, then Export and Keyboard keys; its
  capture-phase keydown takes ↑↓ (rows), ←→ (along one), Home/End, Escape (back to View) and Tab. No `data-tip` in
  it (a tip on keyboard focus would cover the next row). The key router skips anything inside a `.usemenu`. The
  tempo-view chip (`#loaded`) leads the `#libnote` line, only while a view is loaded. The Tempo view tab's menu calls
  `setLib` too (on that tab it also sets the address to `#tempo/<bpm>`). Colours doesn't follow `S.lib`: its review
  compares your colours with a model of each track at its own tempo, and its Write changes them for good. Rows: `ROWS`
  (`ta-rows` in localStorage, beside `ta-cols`), `COMPACT()`; `#ttable.compact` keeps one line per row (`trackName(t,
  true)` and the genre cell move the second line into `data-tip`). `colMenu(x, y, redraw, spec, opener)`: with an
  opener (Tracks' **Columns** button) the focus goes in, ↑↓/Home/End move, Escape gives it back.
- What a preview shows: `track_changes` and `list_changes` (shape: `library::changes`), drawn by `changesTable`
  (jobs-update.js; its words: js/changes.js). Traktor: `tk::save` compares the collection before and after, so a new
  writer is covered without doing anything. Rekordbox: `rbsync::write` compares master.db inside the session (grids
  live in ANLZ files, so they still come as `changes`, in words). `tag`, `untag` and `names` list their files
  themselves. The terminal's JSON leaves the rows out (`for_terminal`): only a job (`DJTA_JOB`) prints them.
  `/api/undo/preview` compares Traktor's collection with the backup an undo would restore (nothing for Rekordbox).
- The tray counts only what a write would write: `cues_wait` (webread.rs) is "done" for approved cues Traktor has
  already, else why they can't be written (shown as a chip); `names_wait` is a file that isn't there. A preview from the
  tray that finds nothing anyway takes that kind out of the count (`TRAY_NONE`) until what it counted changes.
- Tray and words (docs/UX.md, 17-7): `#tray` (jobs-update.js) counts what waits for the DJ app from the normal
  library's tracks list (`TRAY_KINDS`: `cues_approved`, `grid_approved`, `names_from_dj`, `colour_review.marked` =
  approve); `trayDraw()` runs from `navCounts()`, `route()`, `colourMarked()`, a cue approval, a write's end and
  wherever `S.tracks` is cleared (it fetches the list again when it's gone). Not in a snapshot or a tempo view; holds
  aren't counted (a hold writes nothing). Colours, cues and grids: Review & write… = `writeDialog("sync",
  { only })`, one undo (the sync's `colours` step is `colors::sync_marked`); names open their own job. `writeDialog(action, options, onDone, after)`: `after(j)` runs when
  the dialog closes after `action` was written and not undone there (the tray's `toast()` with Undo). `toast(html,
  [[label, fn]])` (one at a time, 10 s unless hovered or focused, Escape). Simple hides Tracks' Write buttons; Full
  keeps them (Q3). `body.has-tray` pads the page so the tray covers nothing at the end. B3: `worded(items)` gives
  bar items their word on Simple (`scoreWords`, `wordsOf`), `scoreSentence(items)` the line above them,
  `measured(html)` folds method notes on Simple ("How this was measured"), `term(key)` a `GLOSSARY` word with its
  definition in `#tip` (a tab stop: focus and tap show it). Mixes' tracklist BPM is `playedBpm` ("124→144", the
  speed in the tip); on Simple the Mixing column is a fold in the Genre cell.
- Typed filters and saved views (docs/UX.md, 17-9): `js/query.js` is pure (tests: `node --test web-tests/*.test.mjs`)
  and holds `TF0`, `CHECKS`, `colourOf`, `camelotNeighbours` and `QUERY`. One state, `TF`: the menus' keys, `terms` (typed
  filters no menu can show, as typed) and `q` (the field's text). `QUERY.commit` moves the field's finished filters into
  it (`takeTerms()`, tracks.js: at a space; Enter, ↓ or leaving the field take the last one too), `tests(TF, env)` gives
  the row tests, `chips()` every filter in use (the menus' too), `toText` / `fromText` the whole state as a line and
  back. `env` = `queryEnv(list)`: the list's genre names, which `genre:` needs (a whole name is that genre, part of one any
  with it), so nothing is committed before the list is in. A new field: one line in `FIELDS` (its `eg` is the hint and
  is tested as an example). The address is `#tracks/<path>?q=…&sort=-bpm` (`hashTrack`, `hashSoon` from `draw()`);
  `route()` leaves the query in `S.hashQuery` and `pageTracks` applies it unless the address is the one this page wrote
  last (`ownHash`), so a re-route can't bring back older filters. Replace `TF.terms`, never change it in place (TF0's
  array is shared). `#tquery` is drawn by `queryRow()` only when its html changed, and not while a view is being named.
  The list and its menus come from `QUERY.filter()` (pure): the rows, and per menu how many tracks each choice would show
  with the other filters as they are; `fillMenus()` drops the choices with none (never the one in use). Those menus
  are drawn by `js/pickmenu.js` from hidden `<select>`s, so they look alike in every browser: set the select, then
  `pickSync()`.
  Views: `"views"` in settings.json, sent with `/api/libraries` (so a snapshot has them, read-only); `POST /api/views`
  takes one change at a time (save / rename / remove). `smallMenu(button, [[label, fn]])` is a keyboard menu for reuse.
  Any `.usemenu` is closed with `closeMenus()` (core.js; a menu's `_close` also tells its button), which `route()` calls: all but View's and the panel's (`.inpanel`).
- Reanalyse (the track panel, the selection bar; the normal library only): job `reanalyse` = `scan --rescan <files>`
  (jobs.rs), so it also drops entries of files gone from disk, as any scan. `reanalyse()` (jobs-update.js) refreshes the list
  and the open panel; for one track the toast says what changed (`HISTORY.changed`). Not the panel's **Rescan track**, which
  measures the audio for cues only.
- Palette and wheel (docs/UX.md, 17-10): `headerField()` (from `route()`) shows `#qwrap` + `#qk` on Tracks and `#qopen`
  elsewhere; any `[data-palette]` click, ⌘K / Ctrl+K (a capture listener, also while typing, not over a dialog) and `/`
  off Tracks call `openPalette()` (`js/palette.js`, a `<dialog id="palette">` made on open, removed on close). A new
  action: one `add()` in `paletteActions()` (**To decide** is `paletteTodo()`: the `todo:` filters with their counts) (`also` = more words that find it, `off` = why it can't run now); a job or
  write goes in `DO` (setup.js) or beside its button as a function both call. `runJob` is `startJob` with its error shown.
  `js/fuzzy.js` is pure: `FUZZY.match(query, text)` gives the score and the places to mark. Mixes: `js/mixfind.js` (pure)
  searches `LOGS` (`/api/saved`: each mix's `tracks`, `mix_tracks` in webread.rs); `openMix(id, n)` opens one at track n
  (`mixGo()`, after `renderMix`). A view sets `ownHash = null`
  first, or Tracks would take its address for one it wrote itself. `js/wheel.js`: `keyWheel(counts)` (Overview) and
  `miniWheel(key)` (the panel); sectors are SVG links with one tab stop (SVG has no `.click()`, so no `data-go` on them).
  Both full wheels are `wheelSvg()` + `wheelLock()`: Overview's lock is `S.wheelLock` (kept until a reload, drawn by
  `wheelOverview()`), the panel's (`#mixwheel`, gridcheck.js) is always the track's key and its click narrows the list.
  `/api/suggest` takes `keys=1` (adds `keys`, the count of every key within the BPM range and genre) and `key` (list that
  one key); a snapshot works both out in `snapApi`. The panel's folds have a `data-fold` too: select Overview's folded
  bars as `.bars-more[data-fold]` (a bare `[data-fold]` once wiped a fold on any click inside it). `camelotAlso` (query.js) is the dashed outline, "bigger change":
  drawn only, never in `key:7A~` or the count.
- Next step and mix strips (docs/UX.md, 17-11): `js/nextstep.js` is pure (`NEXT.plan(st)`: which step, its words and
  button, or null). `nextStep()` (setup.js) draws it in `#setupnote` from `SETUP`; `jobBar()` calls it on every poll, so
  it only touches the page when its HTML changed. `/api/setup` has `next_step` {hidden, synced, linux, pace};
  settings.json `next_step_hidden` (POST /api/next-step), `synced_once` and `scan_pace` (`note_step`, when a job ends).
  `/api/saved` (and `/export`) give each mix a `strip` (`mix_strip` in webread.rs): keep it the same as `segmentPlays`
  in mixes.js. `mixBar()` draws a timeline's segment for one mix (`renderMix`) and for two (`renderPair`, `MIX_PAIR`).
  What two mixes' numbers say: `js/mixpair.js`, pure. A difference is said only past its bar in `BARS` (none is fine); keys are
  the saved `transition` of each track (as heard); tracks in both match by file, else artist and title.
- Traktor folder notice (2.0.2): `/api/setup`'s `traktor.folder_note` ({kind: moved, newer, from, to, from_folder,
  to_folder, undo, left} or {kind: several, count, to, to_folder}, else null; docs/notes/core.md; `undo`: "kept"
  when every undo backup next to the old collection is next to the new one too, as after a Traktor update, "left"
  with `left` = how many aren't, null without any: the notice says which) and `traktor.folders` (how many
  Traktor folders have a collection: Setup's step says "the newest of N"). `tkNote()` (setup.js) draws it in `#tknote`
  on every tab, from `nextStep()`, not with Rekordbox as the DJ app; its × posts {seen} to /api/traktor/collection
  (not refused while a job runs), so it is kept in settings.json, not in the browser.
- Mixes page state: `MIX_ID` is the saved analysis on screen (Mixes or Files), null for a file opened from disk; set it
  before `renderMix`. `saLive()` (it, and no snapshot) decides whether sub-mixes can be heard and exported. `redrawMix` keeps
  `.head-btns` and `#sa` as the same elements. A dialog that closes when its job runs passes `closeOnRun(dlg)` as `startJob`'s
  `begun`: only its own job closes it. An analysis that ends redraws only the list (`refreshMixes`; what to redraw:
  `js/mixrun.js`, pure), and what's beside it only if it was that mix or All mixes (`MIX_LIST.update`).
- Mixes list, drawn in place: its head, rows and foot are `[data-part]` boxes replaced only when their HTML changes; the
  open row, All mixes' `.on`, the ticks and the sort's value are set on the elements (`mark()`), never in the HTML, so
  picking or sorting keeps the elements and the focus. Its controls are delegated from `#drop`, wired once. Another
  address on the Mixes tab (a mix, `~all`, `~compare/…`) goes through `MIX_LIST.swap` from `route()`: only `#mix` is
  drawn again; the same address again (a retry, Simple/Full, a saved-file change) still draws the page anew. Sort and
  delete redraw the rows, never `route()`. On a wide screen the list is sticky with its own scroll (`MIX_LIST_Y`).
  /api/saved gives a mix without a tracklist `tracklist_skipped(_kind)` and `recording_start`, for the line under its
  strip (`skippedLine`; the full words: `skippedText`, also the mix's own note). /api/recordings leaves out transcoded copies and keeps the file that was analysed over a lossless copy.
- Findings and the selection bar (docs/UX.md, 17-12): `/api/stats` has `findings` [{id, text, q, n, colour?}]
  (`webfindings.rs`; every bar in `from()`, unit-tested there), shown on Simple by `findings(d)` (library-overview.js) as links to
  `#tracks?q=`; `n` must be what that filter lists. `colour:differs` = a track's `colour_review.meets` (the recolour threshold) with
  nothing marked. Ticked rows: `js/selection.js` is pure (`PICKED.text/csv/cues`); `setColours`, `approveSuggested` (tracks.js) only
  mark: `colour_set` on a track (native list only) and `cues_approved` feed the tray. `colourMarked(paths, action)` keeps the cached
  lists right for a colour's name too. `smallMenu` items take a third entry, a colour (its swatch). A dialog's `[data-go]` button has
  no value: the Overview's `[data-go]` listener skips those.
- **Accept suggestions ▾** (Tracks' selection bar; tracks.js `takeColours`, `acceptSuggested`): each ticked track's own suggested colour
  (query.js `suggestedColour`: none in the DJ app, none picked, not held), new cues, or both; marked through /api/colours/mark like
  Set colour, so they wait in the tray and count as yours once written. `colour:suggested` lists them; /api/setup's `scan.uncoloured`
  counts the same tracks for the notice under the header (nextstep.js `colours`: only with your own colour model).
- Both directions of "missing" on the Setup tab's scan step: `scan.app_not_scanned` (+ `_names`, first five) is the DJ
  app's tracks never scanned (also the header notice); `scan.scanned_not_in_app` (+ `_names`) the scanned files the DJ
  app lacks (a folder's scan), which writes leave out: setup.js `notInApp` says to add them there. Not counted when the
  app's library wasn't read (none chosen, master.db locked that poll). While Traktor is open, `#su-tk-saves` says new
  tracks show once it saves its collection (on quit); the 5 s app-running poll shows/hides it with `#app-open-warn`.
  Its **Genres** (2026-12-09, `takeGenres`): POST /api/genres/mark {paths, on} → `set_genre_picks` (collection.db
  `genre_pick`, paths only; only tracks `analysed_genres` has a genre for); /api/tracks gives those rows `genre_set`
  (the genre to write: hand genre, else my_genre, else multi_genre, as `traktor --genres-from-analysis`), the Genre
  cell a "to write" chip, the tray a `genres` kind → sync step `genre_picks` (`genre_picks_step`, both apps: genres
  only, Smartlists rebuilt, no colours, files' tags untouched; marks cleared after a real write, marked again by the sync's undo from genres-last-written.json).
  It runs after `genres`, which takes the files' tags: a later full sync with Genres ticked puts a file's own tag back.
- The docked panel, jobs' time left and Recent changes (docs/UX.md, 17-13). Dock (tracks.js): `docked()` = the Dock button's
  choice (`ta-dock`, `ta-dock-w` in localStorage) and 1440 px; `dockSync()` sets `body.docked` while the panel is open there, and
  `--dock-w`; `stack()` also sets `--head-h`. Docked, a click outside doesn't close the panel, another tab does. ‹ › call
  `stepRow(dir, start)`; `S.rowAt(path)` = [its place, how many]. Progress: a counter calls `host::progress(done, total, seconds
  left)` before its `[n/total  ~eta left]` line (a new counter must too): in a job a marked line, `done` / `total` / `eta_s` in
  the job's JSON. `toast(html, buttons, patient)`: patient waits for someone to use the page; `endToast(j)` is one, for a job
  that ended well with no dialog open (a failure keeps the job bar). `/api/history` (`webhistory.rs`): `history.json` has the page's
  writes (a new write endpoint calls `webhistory::note`), a backup in none of their spans is a row of its own, `.restored` = undone;
  the row with an Undo has the `backup` that undo must find as the newest, and the card sends it.
  `js/history.js` is pure (`HISTORY.left/when/see`).
- Cover art (docs/UX.md, 17-14): `GET /api/art?path=` (`webart.rs`): a 160 px JPEG made from the file's own picture
  (`tags::cover`), never its bytes; 404 for a path not in collection.db, 204 for no picture (no console error). Kept in the data
  folder's `art/`, named by the path's sha1, the cache key on its first line; change `VERSION` when how one is made changes. The
  browser keeps one for an hour. `trackName()` draws `artTile(t)` (core.js; pure parts in `js/art.js`); `COVER` remembers which
  loaded (no flash of initials on a redraw) and which have none. View's Cover art: `ta-art`, `data-art="off"` on `<html>`, CSS only.
- View → Keys (`ta-keynote`: camelot, open, musical; `KEYNOTE` in query.js): only names change. Every key underneath stays a
  Camelot code (data, `TF.key`, `data-wheel`, what's sent to the server); `keyName(code)` shows one, `keyCode(text)` reads one
  typed in any notation (query, Tracks and Hype Key boxes), `keysIn()` rewords the server's "Camelot 8A, 7A" sentences (the
  suggest rule, Hype's filters), `keyRank()` sorts round the wheel from the notation's 1. The wheel turns so its own 1 is at one
  o'clock (`wheelDeg`; Musical: C at the top); neighbours, outlines, arrow keys and counts are the Camelot ones. Changing it
  redraws the tab and the open panel. Pure parts tested in web-tests/query.test.mjs.
  `rowEdge(colour)`: a row's colour edge, drawn only while its Colour column shows (the name beside it).
- The audit's fixes (docs/UX.md, 17-15): a message the command line also prints reaches the page through `forPage()` (core.js;
  `api()`, `postJSON()` and `errBox` call it; a job's `j.error` needs it where it's shown): a new one that names a command needs a line there, or a state of its own. `/api/cues` gives `need`
  ("listen" or "model") beside `note` when the cue model has nothing to say; `renderCues` words it. `S.redrawHype` redraws Hype's
  rows (the phone width crossed): never `route()` for that, it fetches again. `S.reloadHype` reads them again and draws in
  place. After a change to tracks call `reloadList()` (or `redrawList()`: the same tracks), which picks Tracks' or Hype's;
  never `S.reloadTracks` alone (web-tests/hype.test.mjs checks). /api/hype without `limit` is every track. `#setup/<row>` takes `colours` too (`SETUP_AT`).
- The Setup tab's state (2026-12-07; tests: web-tests/setup.test.mjs): another DJ app or library goes through `djChanged()`, which
  clears everything read from the one before. `jobPanel()` draws the panel once per job; a poll only `put()`s the parts that differ and
  edits the log's one text node (`logEdit`), so Stop keeps its focus and a selection stays. A job that can't start: `JOB.startErr`.
  `jobResumes(j)`: whether a stopped job may say it carries on. `rerenderSetup()` keeps the focused element (by id); a field's typed text
  must live in `SF`. After a Retrain button's job: `retrained()`, never `route()` (it jumps to the top).
- Phone (docs/UX.md, 17-8): under 760 px (`PHONE`, core.js) `#nav` hides and `#tabbar` shows (`TABBAR`'s four
  tabs + More, `tabbarSync()` from `route()`, `navCounts()` and `setupDot()` copies the `.on` and the dots).
  `sheet(title, body, foot)` is a bottom `<dialog>` (Escape, ✕, a tap outside or a `#` link closes it); More's lists
  `#nav`'s other links, Tracks' Filters (n) moves the real `#tfilters` into one and back on close. `stack()` sets
  `--tab-h`, `--tray-h`, `--sel-h` from the tab bar, the tray and `#selbar .selbar` (ResizeObservers on the first
  two; `selbar()` and `route()` call it); the tray, the selection bar, the toast and the body's bottom padding use
  them (desktop: only `--tray-h`, for the toast). Cards: `colTable(spec, rows, { cards, edge })` and Tracks' `draw()`
  use `CARD_COLS` with `cardHeads()` (sort buttons, through `wireColHead`) and `cardEdge(colour)`; every cell carries
  `data-c`, and `.tcards` lays the row out. Card mode: the page scrolls, so Tracks' IntersectionObserver uses the
  viewport. A change of width redraws Tracks or Hype. `closeDrawer()` returns the focus to the row.
  The track panel's head is one line there (title and artist cut with …, Edit as ✎); `headCut()` (gridcheck.js) shows
  `.drawer-name`, the two written out under it, only when one is cut. It's `aria-hidden`: the head's `h2` has the full text.
