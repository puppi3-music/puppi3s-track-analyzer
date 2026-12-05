# Stage 15-10: the 1.x update path (plan, untracked, 2026-12-04, waiting for approval)

Row 15-10 in docs/RUST.md. Read-only findings at bb44672; nothing below is done yet.

## What 1.5.0 does when its page installs the 2.0 zip (update.py at v1.5.0)

- `read_zip`: needs one top folder, a `pyproject.toml` and a file under `src/dj_track_analyzer/` (the shim's 2 files
  give both). release.yml ships one zip for all three systems, and 1.x takes a release's first `.zip`: fine.
- `plan`: every zip file outside `data/ data-docker/ logs/ .venv/ .git/` is added or replaced (through a rename, so
  a running launcher keeps its old copy); removed are only files **under `src/`** the zip lacks (53: all of 1.5's
  Python), plus `COMMIT`. Backup of what changed in `data/app-backups/1.5.0-to-<v>-<time>/` with `update.json`.
- **Left behind: 41 files of 1.5 outside src/** (zip lists compared: 1.5's 187 vs 2.0's 429): `uv.lock`,
  `dsp/{pyproject.toml,uv.lock,Cargo.lock,check.py,tools/×3}`, `scripts/{make_starter,convert_keynet}.py`, 30
  `tests/*.py`. 2.0 never reads them. 2.0's own update (appcmds.rs) removes missing files under `src/` and
  `resources/` only, so they stay for good.
- Then the page exits 75. The 1.5 launcher loop (bash: still reading its old copy) runs `uv sync --inexact`: 1.5's
  stale `uv.lock` doesn't match the stub, so uv relocks it (overwritten; 1.x's backup doesn't have it since the zip
  has no uv.lock). Build backend the same as 1.5's (`uv_build>=0.9,<0.14`, cached). Then
  `uv run dj-track-analyzer web --no-open` reaches the shim, which execs `bin/<system>/dj-track-analyzer`.
- The binary's data folder is `TRACK_ANALYZER_HOME`, else `<app>/data` (main.rs `home()`): the same folder as 1.x.
- `_start_again` (no launcher, macOS/Linux): `uv sync --inexact`, then exec `uv run dj-track-analyzer web --no-open`:
  also the shim. `python -m dj_track_analyzer` is only reached when uv can't be found (the shim has no `__main__.py`).

## Found problems

1. **Windows: the 1.5 .bat loop breaks into 2.0's .bat.** cmd.exe re-reads a batch file by name; after the update
   its `goto :run` finds 2.0's `:run` label and goes on with 2.0's lines, where `%APP%` was never set (it's set above
   `:run`). It runs `web --no-open` as a command, fails (9009) and the window closes. Fix: 2.0's .bat sets APP (and
   its message) after `:run`, so a 1.x session entering there runs the binary.
2. **v1.5.0 isn't an ancestor of rust-rewrite.** main has 4 commits the branch lacks: #89 (1.5.0: scan forgets
   tracks taken out of Traktor and Rekordbox, `forget_unlisted`, `library.dj_app_tracks` with its "unread" guard;
   colors.py passes `forget_unlisted=False`) and #90 (release.yml waits only for Windows/Linux tests). Rust has
   neither. A 1.x clone on main can only fast-forward to a 2.0 commit that contains main, and 2.0 can't land on
   main without this merge anyway (conflicts: pyproject.toml, uv.lock, the deleted .py files, both workflows,
   CHANGELOG, docs/notes/core.md, docs/commands/library.html).
3. The stub says version 1.4.3 (main's 1.5.0 bump isn't merged). The gate's zip gets 2.0.0 written into its own
   copy only; the real bump is RELEASING's.
4. A 1.x user's TensorFlow is in `.venv`; 2.0 wants it in the data folder ("TensorFlow 2.15.0 isn't downloaded
   yet: run Download the models…"). Nothing new is needed for `scan` with no new tracks. An AFTER step "models" for
   2.0.0 would be in webjobs.rs, which stage 16 changed (uncommitted): not touched without asking.

## Steps (a commit each on rust-rewrite)

1. Merge main into rust-rewrite (prerequisite of the clone gate) and port #89 to Rust (scan's `forget_unlisted`,
   colors train passing false; tests from #89's test_traktor_write cases), #90's release.yml change, the CHANGELOG
   and notes, the stub at 1.5.0. *Needs the user's go (decision Q2).*
2. The shim (`src/dj_track_analyzer/cli.py`): Intel Mac check (`sysctl -n hw.optional.arm64` != 1) with the
   launcher's message (Q1 decides whether it also puts 1.5 back); the "no binary" message as now. Tested from
   crates/app/tests/update.rs with python3 when present (it execs a stand-in binary with the same arguments and exit
   code; 75 passes through).
3. The .bat fix (problem 1) and a test that the lines after `:run` set APP; the .command needs nothing (bash keeps
   the old file).
4. Gate tooling: `scripts/gate_1x_update.sh` (or .py on plain python3) that builds the candidate zip (git archive of
   HEAD + `bin/<system>/` from a build of HEAD, version 2.0.0 in its pyproject), installs v1.5.0's real release zip
   into a temp folder with its own HOME (stub `open` in `$HOME/.local/bin`, which the launcher puts first;
   `UV_CACHE_DIR`/`UV_PYTHON_INSTALL_DIR` the real ones so nothing is downloaded again), a copy of a data folder
   (`cp -c`; each `.joblib`'s `.json` twin removed so the conversion shows), Traktor's collection.nml copied into
   the temp HOME (probe isolation), and a `.pth` hook in its `.venv` that answers api.github.com from the fixture
   (zip URL `file://…`, digest the zip's SHA-256), active only with `DJTA_GATE_RELEASES` set. 1.5's code runs
   unchanged.
5. Gate run, macOS here: the real 1.5 launcher; the update job started through the page's API; then the loop
   restarts into the binary. Checks: the page answers from the binary, `scan` finds nothing new, `my_cues.json`
   appears beside the kept `.joblib`, 1.x's backup record, the 41 leftovers and nothing else, `uv.lock` relocked.
   Then the clone: a bare copy of this repo (main = origin/main), a 1.x clone of it with `track-analyzer/data`, a
   `logs/` file and a `*.local.md`; main moved to the candidate commit; its page's update; checks that they followed
   to the root, `.venv` left, and the note "start it again … there".
6. Linux container and Windows CI (Q4), then the RUST.md log and row 15-10 done.

Port 8766 must be free during step 5 (the 1.5 launcher has it fixed): stop your own page first.

## Decisions (my recommendation first)

- **Q1 Intel Mac in the shim.** (a) Print the launcher's message **and put 1.5 back** from the update's own backup
  (what 1.x's `update --undo` does: remove added files, restore changed/removed ones), then exit 75 so the 1.5
  loop starts 1.5 again right away; needs a stub `uv.lock` in the 2.0 zip so 1.x's backup keeps 1.5's lock
  (else the relock loses it and 1.5's packages get re-resolved). (b) Message only, as RUST.md decided: the user
  downloads the 1.5 zip and copies `data/` in by hand. In both cases the 2.0 release notes, which 1.x's card shows,
  should say Intel Macs stay on 1.5 (15-11/RELEASING).
- **Q2 main's 1.5.0 into rust-rewrite.** (a) Step 1 above, inside 15-10. (b) A separate stage before 15-10.
- **Q3 the 41 leftovers.** (a) Leave them (never read; a line in docs/notes). (b) 2.0's own update removes a fixed
  list of 1.x leftovers (backed up, undoable).
- **Q4 gate on Linux and Windows.** (a) The mechanics only there (zip update, the restart loop into the binary, the
  clone's move; the Windows .bat fix is exactly what CI must show), made-up data, a workflow_dispatch job; the full
  data checks (scan, joblib) on macOS with a copy of the real data. (b) The full gate everywhere (1.5's TF and
  Essentia models downloaded in CI and the container: about 1.5 GB each run).
- **Q5 which data folder to copy for macOS.** (a) the `data/` of a 1.5.0 install beside the checkout (a 1.5
  install, 1 GB; it already has a `my_cues.json` from Nov 27, removed in the copy). (b) The repo's `data/` (the live
  one, already used by 2.0).
- **Q6 candidate binary.** (a) Built from committed HEAD in a scratch export (stage 16 not in it). (b) The working
  tree's (stage 16's Simple/Full included; it would show which mode an updated 1.x user lands in).
