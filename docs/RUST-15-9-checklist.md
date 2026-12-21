# Stages 15-9 and 15-9b: checklist (untracked, prepared 2026-12-03)

Made from `rust-rewrite` at 6ea70a8, before 15-7f and 15-8 merge (worktrees `dj-tools-15-7f` on `s15-7f`, `dj-tools-15-8`
on `s15-8`). Counts are from that commit; **re-run the grep after the merges** before trusting a number. Every site is
named by file + symbol; line numbers are hints only. Rows: docs/RUST.md "Stage 15: plan", rows 15-9 and 15-9b.

---------------------------------------------------------------------------------------------------------------------

## 0. Before 15-9 starts

- [ ] 15-7f and 15-8 merged into `rust-rewrite`; 15-8's goldens committed (real-data ones in their gitignored folder).
- [ ] Re-count with the greps in each section (crates/app may have grown sites in 15-7f/15-8).
- [ ] Traktor closed (`pgrep -x "Traktor"`) before any `cargo test` that touches the test library.
- [ ] Decisions D1 to D9 below settled with the user.

### Found while preparing (problems that already exist; fix in 15-9 or before)

- **P1 `crates/ml/tests/data/` is not in git.** `track-analyzer/.gitignore`'s unanchored `data/` ignores it, but the
  tracked `crates/ml/tests/joblib.rs` (`zlib_protocol_5`, the protocol-2 test) `include_bytes!`/`include_str!`s
  `data/bundle-zlib.joblib`, `data/bundle-p2.joblib` and `data/bundle.json` (12 KB, synthetic). From a fresh clone,
  `cargo test -p ml` doesn't compile. Fix: `data/` becomes `/data/` (and `data-docker/` becomes `/data-docker/`), then
  `git add crates/ml/tests/data/`. This matters for 15-9b's gate ("from a fresh clone").
- **P2 The FFmpeg licence texts aren't in git.** The `*.txt` rule ignores the 14 files in `licenses/ffmpeg/*.txt` (SVT-AV1,
  dav1d, libvpx, opus, …; 37 KB), which `licenses/ffmpeg/README.md` says are "in this folder". The zip is a
  `git archive`, so releases ship without them. Fix: add `!licenses/**/*.txt` after `*.txt` and commit them.
- **P3 `colorexplain.rs` reads a pytest file at compile time.** Test `history_plays_in_play_order` does
  `include_str!("../../../tests/test_colour_explain.py")` and cuts out `HISTORY = """…"""`. Deleting `tests/*.py`
  breaks `cargo test -p app`. Inline the History XML in the test, or move it to `crates/app/tests/fixtures/`,
  **before** deleting `tests/`.
- **P4 Two hand-offs no row lists, still reached:**
  - `dj-track-analyzer` with no command: `native::run` has no arm for `""`, so `main` falls to `hand_off`, and cli.py's
    `ap.print_help()` prints the help (exit 0). Rust needs its own: print the parser's help, exit 0.
  - A `tempo-loaded.json` that can't be read: `main.rs::library_note` returns `None` (bytes that aren't UTF-8, JSON
    that doesn't parse, a non-object, a `bpm` that isn't finite or a number), and both callers then `hand_off`.
    These need 15-3-style one-line messages (Python's JSONDecodeError / UnicodeDecodeError / … worded), with unit
    tests.
- **P5 `resources/dj_genres.json` is already stale.** Its notes say "run `uv run server.py styles`". The command is
  `styles`; fix it with D2.

### Settled with the user 2026-12-03 (after the merges, at ec6fb6f)

D1 keep the variants (gap meaning out, docs fixed). D2 in step 10: every hint becomes `dj-track-analyzer …` (75 Rust
lines, jobs.rs::command_line, core.js regex, 84 hints in `goldens/cli.json.gz`). D3: keep `demucs_export.py` as
provenance; **port** `readme_shots.py` to the binary's `web`; keep `dsp-rust-mac.sh` with `app` mode only. D4 drop the
wheel mode. D5 one-line exit, `tf` stays optional. D6 the stub in step 6. D7 keep (forced: `goldens_cli.rs` uses
`DJTA_PARSE_ONLY` and sets `TRACK_ANALYZER_PYTHON`; drop only the latter). D8 GUIDE at the Pages root. D9 yes, rename
the folder in 15-9b.
Re-count at ec6fb6f: 14 `gap(` sites (new: `grids.rs` ~1052, `native.rs` ~1442, "a build without the decoder");
75 `uv run` Rust lines (lexicon.rs 3, webjobs.rs 1). Someone else's uncommitted page work (web.rs, webjobs.rs,
webread.rs, RUST.md, core.js, index.html, style.css, 2 js) stays uncommitted: each step stages only its own hunks.

### Progress (2026-12-03): steps 1-8 committed on rust-rewrite

d87645f (1) · ac3876a (2) · 1a88b4f (3) · 8dc547e (4) · 6ca6cc5 (5) · f082fac (6) · d94f847 (7) · 3f9a75c (8) · 678f2e5 (9) · 83f7af7 (10) · step 11's RUST.md commit. Left: push the branch and run tests.yml
(workflow_dispatch: its push trigger is main/windows-port only), app.yml and docker.yml; `docker compose build test &&
docker compose run --rm test` here; §8 by hand (keep .venv for the replay). Found on
the way (follow these in steps 9-11):
- **Kept, unlike §2/§8 say**: `dsp/check_native.py`, `check_rekordbox.py` and `check_traktor.py` (only for `Cmp`):
  RUST.md row 15-9 keeps them for the real-data goldens' replay (`NATIVE_GOLDEN=1`, frozen app in
  `goldens-local/app/`), which runs on the local `.venv`. So §8 must **not** `rm -rf .venv` while that replay is wanted.
- The .bat keeps `set "PYTHONUTF8=1"`: `host::py_stdout_escapes` reads it (Windows stdout of names that aren't UTF-8).
- `fail::gap` is now `fail::not_built(what)` (a SystemExit "This build has no …: build it with scripts/app-build.sh").
- dsp's two FFTW-plan doctests failed (never run before); fenced as text in step 5. `cargo test --workspace
  --exclude app` now passes (213), but crates/nets' tests need `TRACK_ANALYZER_TENSORFLOW`: tests.yml must give them
  TensorFlow (e.g. a `setup` download, as tf-check.sh does, then point the variable at the library).
- This Mac's data folder has no TensorFlow download (it used the .venv wheel): after step 4 `analyze`/`scan` need the
  Setup tab's models step (the binary says so). For tests: `TRACK_ANALYZER_TENSORFLOW=$PWD/.venv/lib/python3.11/site-packages/tensorflow/libtensorflow_cc.2.dylib`.
- A plain `cargo test`/`cargo build` relinks target/release/dj-track-analyzer without the install-name fix: before
  running the launcher or the binary by hand, `sh scripts/dsp-rust-mac.sh app` (or set DYLD_LIBRARY_PATH=target/release).
- `cargo check` in the debug profile fails on a stale FFmpeg binding; use `cargo check --release …`.
- `cargo clippy -- -D warnings` never passed (store, features, rbwrite lints): compare warnings per changed file.
- `scripts/readme_shots.mjs` was already broken: "Beat grid" is a `details.fold` now, not a `.section h3` (15-11).
- The old audit-analysis `cache` check wasn't read-only (Python's cache_get re-keys rows); the new one is.
- Another session edits the checkout at the same time (crates/demucs, docs/notes/bugs.md, Cargo.lock's sha1_smol
  line, the page files, RUST.md's top, web.rs/webjobs.rs/webread.rs): stage only 15-9's hunks (blob into the index).

### Decisions to settle (my recommendation first)

- **D1 "the `Unsupported` variants".** Since 15-3, a non-gap `Unsupported(m)` is a worded error
  (`fail.rs::unsupported_line` adds `ValueError: `). Only `library::GAP` messages still mean "hand off". Seven enums
  carry the variant: `library::traktor::Error` (the app's `Error`), `library::xml::XmlError`, `library::rbwrite::WErr`,
  `library::mixes::HistErr`, `tags::Error`, `tags::id3::HeaderErr`, `ml::joblib::Error`. Outside crates/py that's
  **215 lines in 45 files** (app 102, library 93, tags 12, ml 8), plus the helpers that build it: `unsup`
  (colledit, hype, collection, setplan, scanloop, ml::joblib), `cues.rs::unsupported`, `jobs.rs::uns`, `un`
  (native.rs, cuetrain.rs, colors.rs, rbwrite.rs), `scanhost.rs::not_here`.
  *Recommend:* remove only the gap meaning (§1.2) and keep the variants, fixing the doc comments (`library/src/lib.rs`
  top, `fail.rs` module doc). A rename (e.g. `Unsupported` → `Value`) is 215 lines of churn with no change in
  behaviour; if wanted, do it as its own commit after 15-9 passes. Either way, reword RUST.md's row to match.
- **D2 The `uv run dj-track-analyzer …` hints.** There are 70 Rust lines in 19 files (native.rs 26, colors.rs 7, rbsync.rs 5,
  main.rs 5, cues.rs 5, colorapply.rs 4, library/jobs.rs 3, tempscan.rs 2, colorexplain.rs 2, appcmds.rs 2, one each
  in hype.rs, clipcore.rs, webread.rs, webmedia.rs, tk.rs, lexicon.rs, grids.rs, colortrain.rs, analyze.rs), and
  `library/jobs.rs::command_line`, which the page shows (its tests too). The page's `resources/web/js/core.js`
  (line ~34) matches on `Switch back first: uv run dj-track-analyzer tempo native`, so changing the message breaks
  that regex. With uv gone, the hints are wrong for every new install.
  *Recommend:* one commit at the end of 15-9: settle the wording (e.g. `dj-track-analyzer …` and a README line on
  where the binary is), change all of them plus core.js's regex plus the 15-8 goldens that hold them. Or leave it
  all to 15-11 (2.0 ships after it either way). Not before 15-8's goldens are in.
- **D3 The dev tools at the edge** (the row says: keep only what runs on plain `python3` without importing the app):
  - `dsp/check_windows_paths.py`: stdlib only, compares the binary with `ntpath` on Windows CI (tests.yml). It
    matches `dsp/check_*.py`, but it doesn't import the app. *Keep*, run with the runner's python3.
  - `dsp/tools/gen_{bpm,key,musicnn}_tables.py`: import `dj_track_analyzer.analysis`. *Delete*, and change the headers
    of `dsp/src/{bpm,key,musicnn}_tables.rs` ("Generated by … Do not edit by hand") to say they were generated
    before 2.0 by a script now gone, so they're frozen. Also fix `dsp/NOTICE.md`, `docs/notes/dsp.md` and
    `docs/WINDOWS.md` (15-11). `gen_fftw_codelets.py` and `gen_third_party.py` don't import the app: keep.
  - `dsp/demucs_export.py`: torch + demucs, no app import; it's where `htdemucs.onnx` comes from (cited in
    `crates/demucs/src/lib.rs` and `library/model_files.rs`). *Keep* as provenance (it needs its own `uv run --with`),
    or delete and point the comments at the commit. User's call.
  - `dsp/lbfgsb_ref/` (only `check_train.py` uses it): delete.
  - `scripts/probes/` (`ffmpeg/`, `tf-c/`: 15-5 experiments; `dump.py` imports the app): delete.
  - `scripts/readme_shots.py` imports the app to run its server. *Port* to start the binary's `web` (the `.mjs` stays),
    or delete and redo it at 15-11.
  - `scripts/linux-gate.sh` and `dsp/check_native_linux.py` (the Python-vs-Rust container gate): delete.
  - `scripts/dsp-rust-mac.sh`: the module build (maturin into `.venv`) goes; `app` mode stays (app-build.sh runs it).
    Or fold `app` mode into app-build.sh.
  - Keep: `scripts/bench.py` (but its `TRACK_ANALYZER_PYTHON` line ~238 and comment ~25 are dead; line ~72 reads
    a 1.x install, fine), `scripts/make_fixtures.py` (numpy; Docker), `scripts/docker_smoke.py` (stdlib),
    `scripts/gen_library_tables.py` (stdlib; its docstring "Run with the app's Python" becomes "python3.11:
    unicodedata's version must match"), `scripts/app-build.sh`, `scripts/tf-check.sh`.
- **D4 The TF wheel comparison.** `scripts/tf-check.sh … wheel` checks the downloaded TF against the PyPI wheel. On
  Windows it needs `nets::venv_python_dll` and app.yml's `actions/setup-python` step. `model_files` already pins each
  archive's sha256. *Recommend:* drop the `wheel` mode, `venv_python_dll` and its test `python_dll_from_pyvenv_cfg`,
  and the setup-python step. Keep the download check.
- **D5 The build rows** (the 12 `gap(` sites in §1.2 plus `native::run`'s `#[cfg(feature = "tf")]` arms for
  `clips-describe`/`analyze`/`scan`). Only a build without `tf`/`ffmpeg` reaches them, and none ships.
  *Recommend:* `fail::gap` becomes a one-line exit (`"this build has no TensorFlow/decoder: build it with
  scripts/app-build.sh"`), and the missing arms answer the same way. Don't make `tf` non-optional: it would make
  `cargo check` need TF on every machine.
- **D6 The shim's first form, at 15-9 or 15-10.** 15-9 deletes `src/` "but the shim", and 15-10 writes and tests it. What
  2.0 itself needs from the shim files:
  - `appcmds.rs::version_at` reads the binary's own version from `pyproject.toml` (`version = "…"`).
  - release.yml and dev.yml read the same line.
  - `appcmds.rs` (the zip check before "isn't Puppi3's Track Analyzer") wants `pyproject.toml` **and**
    `src/dj_track_analyzer/` in any update zip.
  - A 1.x launcher runs `uv sync --inexact` and then `uv run dj-track-analyzer web`.

  *Recommend:* 15-9 commits the stub right away: `pyproject.toml` with `[project]` (name, version, requires-python, no
  dependencies), `[project.scripts] dj-track-analyzer = "dj_track_analyzer.cli:main"` and `[build-system]`. Add
  `src/dj_track_analyzer/__init__.py`, plus a `cli.py` that execs `bin/<system>/dj-track-analyzer` (else
  `target/release/…`) with the same arguments. Keep `.python-version`. 15-10 adds the Intel-Mac stop and the gate.
  Note: Cargo's `crates/app` version is 0.5.0 and pyproject's is 1.4.3; the version lives in pyproject until the shim
  goes.
- **D7 `DJTA_PARSE_ONLY`** (main.rs, prints the parsed namespace). Python users (check_cli.py, cli_side.py,
  check_native*.py) go, but `guide_commands.py` can use it in place of `cli.build_parser()` (§5). *Keep*; check
  whether 15-8's CLI goldens use it.
- **D8 Pages after the rename.** The site moves to `puppi3-music.github.io/puppi3s-track-analyzer/`; the old
  address dies, with no redirect. *Recommend:* the GUIDE at the Pages root (`index.html`) with `img/` and `commands/`
  beside it. The guide's internal `../GUIDE.html` links then need a look.
- **D9 Rename the local folder** (the old checkout folder → `puppi3s-track-analyzer`)? If yes, see §9.

---------------------------------------------------------------------------------------------------------------------

## 15-9: remove Python

### 1. Rust sites

Grep to re-count: `grep -rn 'hand_off\|TRACK_ANALYZER_PYTHON\|DJTA_WHY\|DJTA_NATIVE\|DJTA_NOTE_SAID\|NOTE_SAID\|is_gap\|Said::Gap\|TRACK_ANALYZER_NO_VENV\|venv_library\|warnlog' crates --include='*.rs'`

#### 1.1 crates/app/src/main.rs
- [ ] `fn hand_off` (whole): reads `TRACK_ANALYZER_PYTHON` (1), the `../../.venv` default (1), the two
      `dj_track_analyzer` strings (`from dj_track_analyzer.cli import main`, `-m dj_track_analyzer.jobs`), and sets
      `DJTA_NOTE_SAID` (1).
- [ ] `fn exec` (its only user is `hand_off`; check that before deleting).
- [ ] The 3 `hand_off(&prog, &args)` calls in `main`:
  - in the `Next::Stop` branch, when `library_note` is `None`: give P4's message instead;
  - the `!with_note || note.is_some()` guard: `None` becomes P4's message;
  - the final fall-through: an empty command prints the help (P4); a command without its cfg arm answers as D5 says.
- [ ] `std::env::var("DJTA_NATIVE")` (1): the native path always runs.
- [ ] `enum Next::HandOff` (4 uses: `checks` returns it for "go on"): rename it (`Go`), since it no longer hands off.
- [ ] `use` lines that only hand_off/exec needed (`Path` for `.venv`, …): let `cargo check` and clippy say.
- [ ] Doc comments that say "hands off / Python app" in main.rs.

#### 1.2 The gap plumbing (the "not in Rust yet" path)
- [ ] `crates/library/src/lib.rs`: `pub const GAP`, `fn gap`, `fn is_gap` and their doc block (lines ~4–16).
- [ ] `crates/app/src/fail.rs`: `enum Said::Gap` (1 variant). Then in `fn said`, the 3 `library::is_gap` arms (under
      `Error::Unsupported`, `Error::Py`, `Error::Raised`): non-gap answers only. Also `fn gap` (D5: becomes the
      build-row exit), the test `gaps_still_go_to_python`, and the module doc ("Only a class C case … still goes to
      the Python app").
- [ ] `crates/app/src/web.rs`: the `Error::Unsupported(m) if library::is_gap(&m) => error_json(501, …)` arm and the
      `crate::fail::Said::Gap => error_json(501, …)` arm.
- [ ] `crates/app/src/native.rs::run`: the `Said::Gap => None` arm, the `_ => return None` arm (D5 / P4), the return
      type `Option<ExitCode>` (once nothing returns `None`, make it `ExitCode`; its caller in main.rs follows), and the
      `DJTA_WHY` block (`eprintln!("native: {e:?}")`, 1).
- [ ] `native.rs`: `static NOTE_SAID` (3 uses: decl, `say_note`'s store, main.rs's load). It only told Python the note
      was said, so it goes.
- [ ] The 12 `gap(` call sites (all build rows, D5):
  - `colordeep.rs` (1), `colortrain.rs` (1), `tempscan.rs` (1), `colorapply.rs` (1), `genretrain.rs` (3),
    `cues.rs` (2: "a build without the decoder or TF"): "a build without TF";
  - `scanhost.rs` via `super::gap` (1, "tracks to analyse without the models in the binary");
  - the definitions in `fail.rs::gap` and `library::gap`.

#### 1.3 D1: the `Unsupported` variants
- [ ] As decided in D1. With the narrow option, only the doc comments change: `library/src/lib.rs`'s top doc ("hands
      those to the Python app until stage 15-4") and `fail.rs`'s module doc.

#### 1.4 TensorFlow without the .venv
- [ ] `crates/app/src/tflib.rs`: `fn venv_library` (whole, with its `TRACK_ANALYZER_NO_VENV` check; 3 mentions), the
      `.or_else(venv_library)` in `fn find`, and the module doc (lines 1–4) plus `find`'s doc ("else the .venv's").
- [ ] `crates/nets/src/lib.rs`:
  - `pub fn venv_library` (only tflib.rs and the test `fn tf` use it): delete.
  - `pub fn venv_python_dll` and its use in the library search (the "python311.dll for tensorflow-intel's .pyd"
    branch), plus the test `python_dll_from_pyvenv_cfg`: per D4.
  - Test helper `fn tf()`: drop the `../../.venv` fallback. Use `TRACK_ANALYZER_TENSORFLOW` only (or the data
    folder's download), and change the expect message to "set TRACK_ANALYZER_TENSORFLOW (setup downloads it)".
- [ ] Comments only: `analyze.rs` (~41, "the checkout's .venv wheel until 15-9") and `appcmds.rs` (~110, "a checkout has
      the .venv's").
- [ ] `scripts/tf-check.sh` line ~20: drop `TRACK_ANALYZER_NO_VENV=1 TRACK_ANALYZER_PYTHON=… DJTA_WHY=1` from the
      `export` (keep HOME/USERPROFILE). Drop the `wheel` mode per D4.

#### 1.5 Restart after an update, without uv
- [ ] `crates/app/src/webjobs.rs::start_again`: delete the `uv` lookup (`which("uv")`, `~/.local/bin/uv`,
      `~/.cargo/bin/uv`) and the `uv sync --inexact` block. Keep the exec of `current_exe()` in the app folder. Fix the
      doc ("it installs the new packages first").

#### 1.6 crates/py and warnlog
- [ ] `git rm -r crates/py` (27 files).
- [ ] `Cargo.toml` (workspace): drop `"crates/py"` from `members` **and** `default-members`. `Cargo.lock` loses pyo3
      and numpy (`cargo tree -i pyo3` should then fail: "did not match any packages").
- [ ] `git rm crates/library/src/warnlog.rs`, and `pub mod warnlog;` in `crates/library/src/lib.rs` (only crates/py's
      `smalls.rs` called it; RUST-tests.md "warnings" row).
- [ ] Comments naming crates/py (8, one each): `crates/analysis/Cargo.toml` (~19, "with crates/py's `core` feature"),
      `analyze.rs`, `mix.rs`, `rbsync.rs`, `webread.rs`, `library/clipcore.rs`, `library/colledit.rs`,
      `dsp/src/lib.rs`. Also `dsp/Cargo.toml`'s "the Python bindings are in crates/py".
- [ ] `crates/app/Cargo.toml` `[features]` comment on `ffmpeg` ("handed to Python"): reword per D5.

#### 1.7 Tests (crates/app/tests)
- [ ] `tests/common/mod.rs`: `.env("TRACK_ANALYZER_PYTHON", …no-python)` (1) and `"DJTA_WHY"` in the env-clearing list
      (1). The module doc's "as conftest.py's fake_analysis did" can stay (history).
- [ ] `tests/update.rs`, the launcher assertions:
  - `mac.contains("TRACK_ANALYZER_PYTHON=") && mac.contains("uv sync --inexact")` and
    `win.contains("TRACK_ANALYZER_PYTHON=")`: assert their absence (`!…contains("uv ")`) instead.
  - `!mac.contains("exec uv run")` is still right.
  - Keep the .bat size limit (< 1800 bytes) test; its comment cites `tests/test_update.py`, so point it here.
- [ ] P3 (`colorexplain.rs::history_plays_in_play_order`).
- [ ] `crates/app/src/spec.rs` header: "until stage 15-9 removes cli.py it only reports where the two differ" becomes
      "the CLI's source".

#### 1.8 Leave alone (they look like Python but serve 1.x data or 1.x installs)
- `ml/src/joblib.rs` (~910): the `dj_track_analyzer.` module name inside 1.x pickles.
- `appcmds.rs`: `PROTECTED` (`.venv`), `CACHES`/`.venv` handling, `version_at`/`pyproject.toml`, the zip check
  (`src/dj_track_analyzer/`), `moved_to_root`, and the tests that build 1.x-shaped folders. All of these are the 1.x
  update path (15-10).
- `host.rs`'s `CARGO_MANIFEST_DIR/../..` root and the other `../../resources/...` test paths: still right after 15-9b
  (the workspace moves as a whole).
- About 344 Rust comment lines cite `.py` files (what a port mirrors). That's 15-11 at most, not 15-9.

### 2. Files to delete (`git rm`)

- [ ] `src/dj_track_analyzer/`, all but the shim (D6). That's 39 tracked files: every `*.py` module (`analysis.py`
      … `web.py`, `__main__.py`, `_warnings.py`), `groove_genre/` (4: README.md, `__init__.py`, `__main__.py`,
      `groove_genre.py`) and `starter/colors.joblib`, `starter/cues.joblib`. `cli.py` and `__init__.py` are rewritten
      as the shim.
- [ ] `uv.lock`; `pyproject.toml` replaced by the stub (D6). Keep `.python-version` (D6).
- [ ] `crates/py/` (27), `crates/library/src/warnlog.rs` (§1.6).
- [ ] `dsp/pyproject.toml`, `dsp/uv.lock`.
- [ ] `.github/workflows/dsp-wheels.yml` and `.github/actions/dsp-wheel/action.yml` (only dsp-wheels.yml uses the
      action). The `dsp-v…` **releases** on GitHub stay: 1.x's uv index needs them.
- [ ] `tests/`: 63 `*.py` (incl. `conftest.py`, `tests/groove_genre/test_*.py`) and
      `tests/groove_genre/puppi3_sets.json` (only `test_groove_genre.py` and a note use it). Do P3 first.
- [ ] `dsp/check.py`, the `dsp/check_*.py` gates (28, but `check_windows_paths.py` per D3), `dsp/cli_side.py`,
      `dsp/fullscan_side.py`.
- [ ] `dsp/lbfgsb_ref/` (4), `dsp/tools/gen_{bpm,key,musicnn}_tables.py` (D3), maybe `dsp/demucs_export.py` (D3).
- [ ] `scripts/gen_cli_spec.py`, `scripts/export_models.py`, `scripts/convert_keynet.py`, `scripts/make_starter.py`
      (the row's "scripts above").
- [ ] D3: `scripts/probes/` (16), `scripts/linux-gate.sh`, `scripts/readme_shots.py` (or port it).
- [ ] `docs/RUST-handoffs.md` ("goes away with the hand-offs in 15-9"); fix RUST.md's 3 links to it.
- [ ] Root `.ignore`: the line `track-analyzer/src/dj_track_analyzer/starter/`.

### 3. CI (15-9)

**tests.yml** (pytest becomes cargo):
- [ ] `on.push.paths`: drop `"!track-analyzer/dsp/**"` (dsp is a Rust crate the tests now build).
- [ ] Delete steps:
  - `astral-sh/setup-uv@v6` (+ `cache-dependency-glob: track-analyzer/uv.lock`);
  - "Install" (`uv sync --frozen --group test`);
  - "Build the Python module" (maturin);
  - "Tests" (`uv run … pytest -v -n auto --dist loadfile`);
  - "Tests without Python (Windows)" (`DJTA_TEST_PYTHON`, pytest).
- [ ] Add "Tests":
  - `cargo test --release -p app --features tf,stand-in` (the harness's command, `tests/common/mod.rs` header);
  - `cargo test --release --workspace --exclude app` for the other crates' tests (needs P1);
  - `python3 .claude/skills/update-docs/scripts/ref_index.py --check` (RUST-tests.md's ref_index row).
- [ ] "Windows path rules (Windows)": `uv run --frozen --no-sync python dsp/check_windows_paths.py` becomes
      `python dsp/check_windows_paths.py` (D3); keep the `cargo test … canonical_as_python name_rules_like_python` line.
- [ ] "Build the app" stays (`sh scripts/app-build.sh`; the launchers need the binary). Its comment "it finds the
      .venv's TensorFlow itself" goes. The tests need TF: `app-build.sh` or a `setup` step gives the data folder's
      download (check how app.yml's tf-check gets it).
- [ ] Launcher steps: keep. The comments "not the Python fallback" become "the binary the build step made".
- [ ] Header comment (lines 1–2: "tests/conftest.py").

**app.yml**:
- [ ] Both `paths` lists: drop `"track-analyzer/uv.lock"`. Drop `"…/scripts/dsp-rust-mac.sh"` only if D3 folds it away.
- [ ] `actions/setup-python@v5` step (Windows) and the `wheel` argument of `tf-check.sh` (D4).
- [ ] Header comment ("with no .venv": now there is none to have).

**release.yml / dev.yml**:
- [ ] The version still comes from `pyproject.toml` (the stub keeps `version = "…"`, D6), so these lines stay:
      release.yml `grep -qx "version = \"$v\"" track-analyzer/pyproject.toml`, and dev.yml's
      `sed -n 's/^version = …' track-analyzer/pyproject.toml`.
- [ ] Nothing else in them is Python (they call tests.yml and app.yml).

**docker.yml**:
- [ ] `paths` (both lists): drop the exclusions `"!track-analyzer/dsp/**"`, `"!track-analyzer/crates/**"` and
      `"!track-analyzer/Cargo…"`. The image builds the binary now (§5).

### 4. Launchers without uv

`Start Puppi3's Track Analyzer.command`:
- [ ] Delete the `if ! command -v uv … fi` block (uv's install from astral.sh).
- [ ] In the `while :` loop:
  - drop `echo "Getting Python and the analyzer ready…"` and `uv sync --inexact || fail "Couldn't install the analyzer's
    Python packages."`;
  - drop `export TRACK_ANALYZER_PYTHON="$PWD/.venv/bin/python"`;
  - replace `if [ ! -x "$APP" ]; then uv run dj-track-analyzer web $OPEN else …` with a check before the loop:
    `[ -x "$APP" ] || fail "No dj-track-analyzer binary here: use the release zip, or build it (sh scripts/app-build.sh)."`.
- [ ] Rewrite the comment block above `SYS=` ("What it hasn't moved from Python yet runs in the .venv's Python.
      Without a binary, the Python app runs as before.").
- [ ] Keep: the already-running check, the Intel/Linux arch checks (Intel's URL changes in 15-9b),
      `TRACK_ANALYZER_LAUNCHER=1`, `xattr`, the 75 restart loop.

`Start Puppi3's Track Analyzer.bat` (CRLF via `.gitattributes`; must stay < 1800 bytes):
- [ ] Delete:
  - `set "UV_PYTHON=cpython-3.11-windows-x86_64-none"` (the ARM64 line);
  - `where uv … install.ps1 | iex`, `set "MSG=Couldn't install uv…"` and `where uv >NUL 2>&1 || goto :fail`;
  - `set "PYTHONUTF8=1"` (Python only; check the binary doesn't read it: `grep -rn PYTHONUTF8 crates`, which
    common/mod.rs clears, so it's test-only);
  - `set "TRACK_ANALYZER_PYTHON=…"`;
  - `set "MSG=Couldn't install the analyzer's Python packages."` and `uv sync --inexact || goto :fail`.
- [ ] `if not exist %APP% set "APP=uv run dj-track-analyzer"` becomes `if not exist %APP%` → `:fail` with "No binary:
      use the release zip".
- [ ] Line 3's comment "Runs the binary, else Python"; the `:fail` text "README.md, section 1" (15-11 checks the
      section).
- [ ] After both: `crates/app/tests/update.rs`'s launcher tests (§1.7), and tests.yml's launcher steps on CI.

### 5. Docker test image on Rust

`Dockerfile` (stages `uv`, `deps`, `code`, `models`, `fixtures`, `test`, `smoke`):
- [ ] Drop the `uv` stage, the `COPY --from=uv`, the `UV_*`, `VIRTUAL_ENV` and `PATH=/opt/venv/bin` env, and both
      `uv sync` lines.
- [ ] New `build` stage: a Rust image (pinned) running `sh scripts/app-build.sh`, giving `target/app-dist/` with
      `bin/linux-x86_64/` (binary + FFmpeg libs from the pinned PyAV wheel, as on CI).
- [ ] `models` stage: `COPY src/dj_track_analyzer/model_files.py` + `python /tmp/model_files.py /models` is gone.
      Use the binary's `setup` (models + TF into `/data/models`). To keep "a code change doesn't download them
      again", use a BuildKit `--mount=type=cache` for the download folder, or a `setup` stage that copies only the
      binary (it changes on every code change, so the cache mount is what saves the download).
- [ ] `fixtures` stage: keep `make_fixtures.py`. It needs python3 + numpy + ffmpeg, so base it on `python:3.11-slim`
      + `pip install numpy==<pinned>` + apt ffmpeg, no longer on `deps`.
- [ ] `test` stage: Debian slim + `rubberband-cli` + `python3` (stdlib, for `docker_smoke.py`). Copy the binary dir,
      `resources/`, `scripts/`. Put `dj-track-analyzer` on PATH (symlink to `bin/linux-x86_64/dj-track-analyzer`;
      `docker_smoke.py` calls it by name). Keep `TRACK_ANALYZER_HOME=/data`, `TRACK_ANALYZER_CONTAINER=1`,
      `HOME=/home/dj`, the chmods and `RUN dj-track-analyzer setup`.
- [ ] `CMD ["python", …]` and `RUN python scripts/docker_smoke.py` become `python3`.
- [ ] Header comment.
- [ ] `compose.yaml`: the `dev` service mounts `./src:/app/src`; change it to `./resources` (and the built
      `target/app-dist`?), and reword "with ./src and ./scripts live from here".
- [ ] `.dockerignore`: now needs `crates/`, `dsp/`, `Cargo.*`, `resources/` and `scripts/` in the context, and must
      exclude `target/`. Rewrite its first line ("pyproject.toml, uv.lock, src/, scripts/") and drop `dsp`.
- [ ] Check: `docker compose build test && docker compose run --rm test` (heavy: ask first; it's the Linux
      container gate too).

### 6. Skills' scripts (`track-analyzer/.claude/skills/`)

- [ ] `update-docs/scripts/doc_drift.py`: `from dj_track_analyzer import cli` (in a function, ~24). Read the
      binary's help instead (`target/release/dj-track-analyzer --help` and `<cmd> --help`), as the row says.
- [ ] `update-docs/scripts/guide_commands.py`: `from dj_track_analyzer import cli` (~10). Parse each guide command
      with `DJTA_PARSE_ONLY=1 target/release/dj-track-analyzer …` (D7): exit 2 + stderr = rejected.
- [ ] `update-docs/scripts/ref_coverage.py`: `from dj_track_analyzer import cli` (~26). Use the binary's help, or read
      `crates/app/src/spec.rs`'s `add_parser`/`Arg::` lines.
- [ ] `update-docs/scripts/guide_labels.py` (~9) reads `src/dj_track_analyzer/web.py` for labels; read
      `crates/app/src/web*.rs` instead.
- [ ] `update-docs/scripts/ref_index.py`: stdlib already; its docstring `uv run python …` (lines ~9–10) becomes `python3`.
- [ ] `audit-analysis/scripts/checks.py`: `from dj_track_analyzer import analysis, collection` (~20). Rewrite on the
      binary (`analyze`, `export`) + `sqlite3` reads of `collection.db`.
- [ ] `audit-web/scripts/checks.py`: `from dj_track_analyzer import collection, web` (~28). Start the binary's `web`
      and talk HTTP.
- [ ] SKILL.md command lines, `uv run python` becomes `python3`:
  - audit-analysis (~14);
  - audit-web (~14–16);
  - commit (~32);
  - update-docs (~28, ~67, ~70). Its rule at ~112 ("`uv run dj-track-analyzer …`") follows D2.
- [ ] Skill descriptions (frontmatter) that name `web.py`, `cli.py`, … (audit-web: "web.py + web/index.html"): name the
      Rust files.
- [ ] The untracked local skill doesn't import the app. Nothing for 15-9.

### 7. Other files touched in 15-9

- [ ] `track-analyzer/.gitignore`: P1 (`/data/`, `/data-docker/`), P2 (`!licenses/**/*.txt`), and
      `.pytest_cache/` out. Keep `.venv/` and `__pycache__/` (old installs and the shim leave them).
- [ ] `docs/RUST.md`: the 15-9 log entry; reword row 15-9 per D1/D3/D6.
- [ ] Left for 15-11 (don't start them here): README's install without uv, GUIDE, CLAUDE.md's file table,
      `docs/notes/*.md`, `docs/WINDOWS.md`, `dsp/NOTICE.md`, THIRD-PARTY.md, RELEASING.md (its `update.py`/`AFTER`
      lines now mean `webjobs.rs::AFTER`; its `git add … uv.lock`), CHANGELOG.

### 8. Local clean-up after 15-9 (untracked, by hand, nothing to commit)

- [ ] `rm -rf .venv dsp/.venv .pytest_cache .ruff_cache` and every `__pycache__/` (`src/`, `tests/`, `scripts/`,
      `dsp/`, `dsp/tools/`, `dsp/lbfgsb_ref/`, `.claude/skills/update-docs/scripts/`).
- [ ] `target/maturin`, `target/lbfgsb-ref`: delete. Keep `target/gate-cache` until 15-8's goldens no longer need it.
      Check before deleting `target/pyav-18.1.0` (app-build.sh's `AV_DYLIBS`?).
- [ ] The 1.5.0 install beside the checkout stays (15-10's update gate).

### Step order for 15-9 (a commit per step; checks after each)

| # | Step | Check after |
|---|---|---|
| 1 | P1 + P2 (.gitignore, add ml test data and licence texts) | `git status` shows the 3 + 14 files; `cargo test --release -p ml` |
| 2 | P3: the History fixture out of `tests/test_colour_explain.py` | `cargo test --release -p app --features tf colorexplain` |
| 3 | P4: the help with no command, `library_note`'s messages (+ unit tests). Python is still there to compare against | each case against `.venv/bin/python -m dj_track_analyzer.cli …` once; `cargo test --release -p app --features tf,stand-in` |
| 4 | §1.1–1.5 Rust: `hand_off`, gap plumbing, DJTA_*, NOTE_SAID, `TRACK_ANALYZER_PYTHON`, tflib/nets .venv, `start_again`'s uv; D1, D5 | `cargo check --workspace --all-targets` (and `--features tf`); `cargo clippy --workspace --all-targets --features tf -- -D warnings`; `grep -rn 'hand_off\|TRACK_ANALYZER_PYTHON\|DJTA_WHY\|DJTA_NATIVE\|NOTE_SAID\|is_gap\|Said::Gap\|NO_VENV' crates` is empty; the full Rust suite |
| 5 | §1.6 crates/py + warnlog out of the workspace | `cargo tree -i pyo3` fails (no such package); `cargo check --workspace --all-targets`; `cargo test --release --workspace --exclude app` |
| 6 | §2: `git rm` of the Python files; the shim (D6) | `git ls-files '*.py'` lists only the kept tools (check_windows_paths, bench, make_fixtures, docker_smoke, gen_library_tables, gen_fftw_codelets, gen_third_party, the shim, skills' scripts, demucs_export if kept); `cargo test` again (nothing read the deleted files: P3 done); a fresh `uv sync --inexact` in a temp copy builds the stub; `uv run dj-track-analyzer --help` runs the binary through the shim |
| 7 | §4 launchers | `crates/app/tests/update.rs`; on this Mac `./"Start Puppi3's Track Analyzer.command"` opens the page with `uv` moved off PATH; the .bat on Windows CI |
| 8 | §6 skills' scripts | each script runs on `python3` with no `.venv` (`env -u VIRTUAL_ENV python3 …`); `doc_drift.py` and `ref_coverage.py` report what they did before |
| 9 | §3 CI + §5 Docker | push the branch: tests.yml (3 systems), app.yml (3), docker.yml green; `docker compose run --rm test` here (heavy: ask) |
| 10 | D2 hints (if done in 15-9) + core.js regex + goldens | `grep -rn 'uv run' crates resources` empty; the page's tempo-view message still swapped (stand-in page test) |
| 11 | RUST.md log + row wording; §8 by hand | `git status` clean but the checklist |

---------------------------------------------------------------------------------------------------------------------

## 15-9b: the repo becomes `puppi3s-track-analyzer`, `track-analyzer/*` at the root

Starts right after 15-9, with the user's rename on GitHub (Settings → rename `puppi3s-dj-tools` →
`puppi3s-track-analyzer`). **No repo may ever be created under the old name.**

### 9. Before the move

- [x] User renames the repo on GitHub. Then `git remote set-url origin https://github.com/puppi3-music/puppi3s-track-analyzer.git`
      (all worktrees share it).
- [x] Redirects work (curl after the rename; each should be a 301/302 to the new name):
  - `curl -sI https://github.com/puppi3-music/puppi3s-dj-tools | head -3`;
  - `curl -sI https://api.github.com/repos/puppi3-music/puppi3s-dj-tools/releases/latest | head -3`
    (1.x's update check);
  - `curl -sIL https://github.com/puppi3-music/puppi3s-dj-tools/releases/expanded_assets/dsp-v0.5.0 | grep -i '^HTTP\|^location'`
    (1.x's uv index).
- [x] Worktrees: merge or drop `dj-tools-15-7f`/`dj-tools-15-8` first (a move under an open branch makes its merge
      a rename-conflict). `git worktree prune` for the 5 marked prunable.
- [x] D9, if the local folder is renamed (the old folder moved to `puppi3s-track-analyzer`):
  - Claude Code's project memory folder (named after the checkout's path) moves with it;
  - `git worktree repair` from the new folder;
  - fix the paths in the local notes (outside the repo, and the gitignored `CLAUDE.local.md`) that name the old folder.
  - 2026-12-04, before the move: the local notes' text is done (left as history: old worktree names and
    folders that keep the old name). `.venv` replay baseline: the frozen app imports. Left: the move, `git worktree repair`,
    `cargo clean -p` per profile, the suite, the replay smoke from the new folder.
  - 2026-12-04, done: the folder moved; `git worktree list` shows the new path, and `dj-tools-webfix`'s links point
    both ways. Only two build-script outputs still named the old folder (ffmpeg-sys-next and libsqlite3-sys in
    target/release-test; dev and release were already clean) and two in target/x86_64-pc-windows-gnu/debug
    (libsqlite3-sys, openssl-sys): `cargo clean -p` per profile and `--target`, then no `output` names `dj-tools`.
    `APP_PROFILE=release-test sh scripts/app-build.sh suite` with `TRACK_ANALYZER_TENSORFLOW` (the .venv's
    libtensorflow_cc): everything passes, nets' 3 tests included, except goldens_cli's 108 (stage 16's). Replay smoke
    (`NATIVE_GOLDEN=1 NATIVE_UPTO=3`) runs from the new folder (goldens-local and the frozen app found). Its
    differences aren't the move's: without `TRACK_ANALYZER_TENSORFLOW` the TF cases stop on "TensorFlow 2.15.0 isn't
    downloaded yet" (set, analyze/mix/mixsep/rbmix match); 768 inputs changed since the goldens of 12-03 (490 tracks,
    not 491: hype, sync, keys; colour training picks "scale, sound" for "scale, styles, calibrated"); and with
    UPTO=3 the end-state files are compared with a full run's. A clean replay needs goldens saved again.

### 10. The move

- [ ] `git mv track-analyzer/<each tracked entry> .` (19 entries: `.claude`, `.dockerignore`, `.gitattributes`,
      `.python-version`, `CHANGELOG.md`, `CLAUDE.md`, `Cargo.lock`, `Cargo.toml`, `Dockerfile`, both launchers,
      `THIRD-PARTY.md`, `compose.yaml`, `crates`, `docs`, `dsp`, `find_latest_log.sh`, `licenses`, `logs`,
      `pyproject.toml` (the stub), `resources`, `scripts`, `src` (the shim), `tests` if anything is left).
      These collide with tracked root files and need a decision first:
  - `README.md`: the root one (the "DJ tools" index) gives way. `git rm README.md`, then `git mv track-analyzer/README.md .`.
    Its first line `<img src="../puppi3-icon.png">` becomes `puppi3-icon.png` (the icon stays at the root).
  - `.gitignore`: merge. The root's only lines are `.DS_Store` and `/.claude/` (the skill links): drop `/.claude/` and
    take the app's lines. Anchor `logs/*` and `!logs/.gitkeep` to `/logs/…`; `/data/` and `/target/` are already
    anchored (P1). `*.local.*` stays unanchored.
  - `.claude/`: the root's is **untracked and gitignored** (4 symlinks into `track-analyzer/.claude/skills/` plus
    `scheduled_tasks.lock`). First `rm .claude/skills/{audit-analysis,audit-web,commit,update-docs}` (links only) and
    leave the lock, then `git mv track-analyzer/.claude/skills .claude/skills`. That merges "the two skills": the root
    copy is links, and the tracked set has the 4.
- [ ] `site/index.html`: delete (the "DJ tools" landing page). Pages per D8.
- [ ] `LICENSE` stays at the root (now beside the app), and `puppi3-icon.png` stays.
- [ ] `.ignore` (root): drop `track-analyzer/` from its 8 paths (the 15-9 starter line is already gone).
- [ ] The stub `pyproject.toml` is now at the root (15-10's `moved_to_root` looks for it there).

### 11. Untracked files to move by hand (`mv track-analyzer/X X`, then `rmdir track-analyzer`)

- [ ] `data/` (the real data folder: models, collection.db, … **copy-check before removing anything**), `logs/` (198 files
      and folders), `target/` (or just delete: cargo rebuilds it; moving keeps the gate cache).
- [ ] The gitignored `*.local.*` notes and a local icon file.
- [ ] A local skill under `.claude/skills/` excluded in `.git/info/exclude` (change that line to the new path).
- [ ] `crates/ml/tests/data/` only if P1 wasn't done (then it moves untracked).
- [ ] `licenses/ffmpeg/*.txt` only if P2 wasn't done.
- [ ] `.DS_Store`s: ignore. `.venv/`, `.pytest_cache/`, `.ruff_cache/`: gone in §8.
- [ ] Afterwards: `ls track-analyzer` is empty; `git status --ignored` shows nothing under `track-analyzer/`.

### 12. Paths in CI (`track-analyzer/` removed)

- [ ] **tests.yml**: `paths: ["track-analyzer/**", …, "!track-analyzer/docs/**"]` becomes `["**", "!docs/**", …]` (or
      list what matters). Drop `defaults.run.working-directory: track-analyzer`. `Swatinem/rust-cache`
      `workspaces: track-analyzer` becomes `.` (or drop it). Header comment.
- [ ] **app.yml**: both `paths` lists (every `track-analyzer/…` entry); `working-directory: track-analyzer`;
      `workspaces: track-analyzer`; `path: track-analyzer/target/app-dist/`; header ("track-analyzer/crates/app").
- [ ] **release.yml**:
  - `track-analyzer/pyproject.toml` (2 lines) and `track-analyzer/CHANGELOG.md` (2) lose the prefix;
  - `git archive … "HEAD:track-analyzer"` becomes `HEAD`, **and** `--add-file=LICENSE` goes (LICENSE is in the tree now;
    adding it twice gives a duplicate entry);
  - with `HEAD`, the zip would also get `.github/` and `site/`. Add `.gitattributes` `export-ignore` lines for
    `.github`, and for `.claude` and `docs/img` if they shouldn't ship (compare with today's zip, which has the old
    folder's `.claude` and `docs`);
  - header comment.
- [ ] **dev.yml**: `paths: ["track-analyzer/**", "LICENSE", …]` (any change now); the version `sed` on
      `track-analyzer/pyproject.toml` (2 lines); `git archive … --add-file=LICENSE … "HEAD:track-analyzer"` (as
      release.yml); `git log … -- track-analyzer LICENSE` becomes a log of the whole tree (or `-- . ':!.github'`);
      header ("the track-analyzer folder plus LICENSE").
- [ ] **docker.yml**: `paths` (both lists, every `track-analyzer/` entry); `context: track-analyzer` becomes `.`;
      header comment. The root `.dockerignore` must now also keep `.github`, `site` and `.claude` out.
- [ ] **pages.yml**: `paths: ["site/**", "track-analyzer/docs/**", …]` becomes `["docs/**", …]`, and the `_site` build
      steps (`mkdir -p _site/track-analyzer`, the 3 `cp track-analyzer/docs/…`, `cp -R …/img`, `…/commands`) per D8.
- [ ] dsp-wheels.yml / the dsp-wheel action: already gone in 15-9.

### 13. URLs to the new name

- [ ] `crates/app/src/webjobs.rs`:
  - `const REPOS`: today `["puppi3-music/puppi3s-dj-tools", "puppi3-music/puppi3s-track-analyzer"]`; put the new name
    first;
  - `RELEASES_PAGE`'s default (`REPOS[0]`) follows by itself;
  - the tests around `REPOS` (`asked == REPOS`, `page() == … REPOS[1]`, `asked == [REPOS[0]]`, `page() == … REPOS[0]`)
    encode which one answers first: re-read them.
- [ ] `crates/app/tests/update.rs`: the fixture file name `puppi3-music__puppi3s-dj-tools.json` becomes the new name's
      (a release answer for the first repo asked).
- [ ] `crates/library/src/model_files.rs`: `pub const DEMUCS_URL` (`…/puppi3s-dj-tools/releases/download/models-demucs-1/htdemucs.onnx`).
      **Upload `models-demucs-1` under the new name first** (user's step or approval), then
      `curl -sIL <new DEMUCS_URL> | grep -i '^HTTP'` gives a final 200.
- [ ] `resources/web/js/setup.js` (~71): the "report it" link `…/puppi3s-dj-tools/issues`.
- [ ] `resources/web/index.html` (~32): the footer's source link `https://github.com/puppi3-music/puppi3s-dj-tools`.
- [ ] `Start Puppi3's Track Analyzer.command` (~31): the Intel message `…/puppi3s-dj-tools/releases`. Point it at the
      new name's releases (the 1.5 zips are there after the rename).
- [ ] `README.md`:
  - `…/puppi3s-dj-tools/releases/latest` (2: ~55, ~145);
  - the guide's `puppi3-music.github.io/puppi3s-dj-tools/track-analyzer/` (2: ~5, ~246, per D8);
  - ~80 ("If a pull moves the app from `track-analyzer/`…" stays: it's about 1.x clones);
  - ~1076's tree `dj-track-analyzer/` (check).
- [ ] `docs/GUIDE.html`:
  - ~179 `releases/latest`;
  - ~184 and ~517 `blob/main/track-analyzer/README.md#…` become `blob/main/README.md#…`;
  - ~1065 the repo link and `blob/main/track-analyzer/THIRD-PARTY.md`.
- [ ] `docs/RELEASING.md`:
  - "Run the commands from the `dj-tools` folder (the repository root)";
  - the 5 `track-analyzer/…` paths (CHANGELOG, "Edit two files in `track-analyzer/`", the `update.py` line (now
    `webjobs.rs::AFTER`, 15-9 already), the `git add track-analyzer/pyproject.toml track-analyzer/uv.lock …` line,
    the `update.py` hint).
- [ ] `.claude/skills/commit/SKILL.md`: lines ~13–14 ("The git root is `dj-tools/`, one level above `track-analyzer/`…
      paths like `track-analyzer/src/...`. Changes outside `track-analyzer/` belong to other tools") and ~28–29 become
      "the repo is the app".
- [ ] Skills' docstrings "Run from track-analyzer/": `guide_commands.py`, `guide_labels.py`, `ref_coverage.py`
      (`ref_index.py` too if it says so).
- [ ] `scripts/bench.py` ~72 (`dest / "track-analyzer/.venv/bin/dj-track-analyzer"`): that's a 1.x install's layout,
      keep. Check the zip root its "new" side unpacks.
- [ ] `CLAUDE.md`, `docs/notes/web.md` (~58, about 1.x clones: keep), `docs/notes/groove-genre/brief.md` (3 old URLs,
      history: leave, or fix if the links matter), `CHANGELOG.md` (history: leave).
- [ ] Not changed (1.x relies on them through the redirect): `pyproject.toml` of **1.x** (its uv index
      `releases/expanded_assets/dsp-v0.5.0`). The `dsp-v…` releases stay.
- [ ] Re-grep: `git grep -n 'puppi3s-dj-tools\|track-analyzer/'` lists only history (CHANGELOG, notes, RUST.md's log,
      1.x-path code and tests).

### Progress (2026-12-04): steps 1-4 committed on rust-rewrite (not pushed)

Renamed on GitHub by the user; origin set to the new URL; the three redirects answer 301 (1.x's uv index ends 200);
PR #91 fast-forwarded first (46be0de); 5 dead worktrees pruned (`dj-tools-webfix`, a 1.x branch, left).
6f5405a removes the root README/.gitignore/site (so the move is renames only) · b359636 `git mv`, 427 × R100 ·
6fa50af CI paths + URLs (§12, §13; zip = old contents + puppi3-icon.png, checked with `git archive | tar -t`).
§11 by hand: data, target, goldens-local, .venv, *.local.md; the local skill moved inside `.claude` (exclude line updated);
`tests/` (only `__pycache__`) and the pytest/ruff caches deleted. `stats` from the root reads the real data folder.
Found on the way:
- Moving target/ broke linking: ffmpeg-sys-next, libsqlite3-sys, openssl-sys and nets keep the old folder in their
  build-script output (`grep -l dj-tools/track-analyzer target/*/build/*/output`); `cargo clean -p` those per
  profile, plus `rm -rf` of 3 leftover nets dirs in target/release. D9 (renaming the folder) needs the same again.
- `sh scripts/app-build.sh suite` (release-test): all green except goldens_cli (108 top-level `-h`/usage cases: stage
  16's uncommitted Simple mode, chosen by `page_mode()` in a fresh home with no cache.db; the goldens need Full) and
  nets' 3 tests (no TensorFlow library on this Mac: `TRACK_ANALYZER_TENSORFLOW` unset, CI downloads one).
- The Demucs asset is 404 under both names (never uploaded); `target/demucs/htdemucs.onnx` matches DEMUCS_SHA256.
  Upload as a prerelease with `--latest=false` (1.x's update check reads `releases/latest`).
- Pages: build type workflow; pages.yml deploys only from main, so the guide moves to the site's root when 2.0 lands
  on main. The old address `…/puppi3s-dj-tools/track-analyzer/` is already a 404 (GitHub doesn't redirect Pages).

Later the same day: 2aabaad (release-test from the CI lane), a27036e (every CI build threaded, goldens_cli pool),
eef6f00 (the tests' page helper: CI Ubuntu's race), f4ee8dd (release itself threaded, after timing it), bb44672 (RUST.md
log). models-demucs-1 uploaded and checked; fresh clone passed; CI green. Left: D9 (local folder rename, by hand).

### Step order for 15-9b (checks after each)

| # | Step | Check after |
|---|---|---|
| 1 | §9: rename on GitHub, remote URL, redirects curl'd; worktrees settled | the three curls redirect; `git fetch` works |
| 2 | §10: `git mv` (one commit, nothing else in it, so `git log --follow` and blame stay clean), root README/.gitignore/.claude/site | `git status` shows renames only (`R`); `git ls-files track-analyzer` empty |
| 3 | §11: the untracked folders by hand | `ls track-analyzer` empty, `rmdir` works; the app at the root sees its data: `target/release/dj-track-analyzer stats` (normal library, the real data folder) |
| 4 | §12 CI paths + §13 URLs (a commit) | `cargo test --release -p app --features tf,stand-in` and `--workspace --exclude app`; `grep` from §13 |
| 5 | Demucs asset uploaded under the new name (user) | `curl -sIL` gives 200 on `DEMUCS_URL`; `setup` with stems downloads it into a temp data folder |
| 6 | Push | every workflow green from the new paths (tests ×3, app ×3, docker, pages); the Pages site at the new address |
| 7 | Fresh clone | `git clone https://github.com/puppi3-music/puppi3s-track-analyzer /tmp/x && cd /tmp/x && sh scripts/app-build.sh && ./"Start Puppi3's Track Analyzer.command"` opens the page (temp HOME / `TRACK_ANALYZER_HOME`, per the probe-isolation note: never the real Traktor); `cargo test` passes there (P1 makes ml's tests compile) |
| 8 | RUST.md log "Stage 15-9b" | — |
