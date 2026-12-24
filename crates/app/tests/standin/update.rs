//! Updating the app through the command line and the page, and the launchers that start it again after an update
//! (tests/test_update.py's update_says_so_when_already_newest, the_page_runs_update_as_a_previewed_writer,
//! the_channel_setting and the launcher tests ported, docs/RUST-tests.md; installing, undoing and the releases are
//! appcmds.rs's and webjobs.rs's unit tests). GitHub is never asked: TRACK_ANALYZER_RELEASES holds its answers and
//! TRACK_ANALYZER_APP is a made-up app folder.

use crate::common;
use common::*;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// A made-up installed app at version 1.0.1, and GitHub's release list saying 1.0.1 is the newest.
fn installed(lib: &Lib) -> (PathBuf, PathBuf) {
    let app = lib.tmp.0.join("app");
    std::fs::create_dir_all(&app).unwrap();
    std::fs::write(app.join("pyproject.toml"), "name = \"x\"\nversion = \"1.0.1\"\n").unwrap();
    let releases = lib.tmp.0.join("releases");
    std::fs::create_dir_all(&releases).unwrap();
    std::fs::write(releases.join("puppi3-music__puppi3s-track-analyzer.json"), r#"[{"tag_name": "v1.0.1", "assets": []}]"#).unwrap();
    (app, releases)
}

fn env<'a>(app: &'a Path, releases: &'a Path) -> [(&'static str, &'a OsStr); 2] {
    [("TRACK_ANALYZER_APP", app.as_os_str()), ("TRACK_ANALYZER_RELEASES", releases.as_os_str())]
}

#[test]
fn update_says_so_when_already_newest() {
    let lib = library();
    let (app, releases) = installed(&lib);
    let r = lib.command(&["update"]).envs(env(&app, &releases)).output().unwrap();
    let out = String::from_utf8(r.stdout).unwrap();
    assert!(r.status.success(), "{out}{}", String::from_utf8_lossy(&r.stderr));
    let res = store::pyjson::loads(&out[out.find('{').unwrap()..]).unwrap();
    assert_eq!(at(&res, "changed"), &Json::Bool(false));
    assert!(str_of(at(&res, "note")).contains("Already the newest"), "{out}");
}

#[test]
fn the_page_runs_update_as_a_previewed_writer() {
    let lib = library();
    let (app, releases) = installed(&lib);
    let web = lib.web_with(&[], &env(&app, &releases));
    let args = |j: &Json| str_of(at(j, "command")).split_once("dj-track-analyzer ").unwrap().1.to_string();
    let empty = Json::Object(vec![]);
    assert_eq!(args(&job(&web, "update", empty.clone(), true)), "update --dry-run"); // previewed: it writes
    assert_eq!(args(&job(&web, "update_undo", empty, false)), "update --undo");
    assert_eq!(str_of(at(at(&web.get("/api/setup"), "undo"), "update")), "update_undo");
}

#[test]
fn the_channel_setting() {
    let lib = library();
    let (app, releases) = installed(&lib);
    let web = lib.web_with(&[], &env(&app, &releases));
    let channel = || str_of(at(&web.get("/api/update"), "channel")).to_string();
    assert_eq!(channel(), "stable");
    let set = |c: &str| web.post("/api/update/settings", &body(vec![("channel", Json::Str(c.into()))]));
    assert_eq!(set("dev").0, 200);
    assert_eq!(channel(), "dev");
    let (st, r) = set("nightly");
    assert!(st >= 400 && store::pyjson::dumps(&r).contains("nightly"), "{st}");
    assert_eq!(channel(), "dev");
    assert_eq!(set("stable").0, 200);
    assert_eq!(channel(), "stable");
}

// ---- the launchers ----

fn launcher(ext: &str) -> Vec<u8> {
    std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../Start Puppi3's Track Analyzer.{ext}"))).unwrap()
}

#[test]
fn launchers_run_the_binary_with_its_own_ffmpeg() {
    // FFmpeg's libraries sit beside the binary (docs/RUST.md 15-5c): the .venv's PyAV folders on the library path
    // would be found first by file name, so they stay off it; the binary finds TensorFlow itself (15-5d), so nothing
    // goes on the library path or PATH for it
    let mac = String::from_utf8(launcher("command")).unwrap();
    assert!(mac.contains("bin/$SYS/dj-track-analyzer") && mac.contains("\"$APP\" web $OPEN"));
    // no Python and no uv since 2.0 (stage 15-9): the binary is the app
    assert!(!mac.contains("uv ") && !mac.contains("TRACK_ANALYZER_PYTHON") && !mac.contains(".venv"));
    for no in ["av/.dylibs", "av.libs", "LIBRARY_PATH", "tensorflow"] {
        assert!(!mac.contains(no), "{no}");
    }
    assert!(mac.contains("hw.optional.arm64")); // Intel Macs stay on 1.5, told so
    let win = String::from_utf8(launcher("bat")).unwrap();
    assert!(win.contains("bin\\windows-x86_64\\dj-track-analyzer.exe") && win.contains("%APP% web %OPEN% %*"));
    assert!(!win.contains("uv ") && !win.contains("TRACK_ANALYZER_PYTHON") && !win.contains(".venv"));
    assert!(!win.contains("av.libs") && !win.contains("tensorflow"));
}

#[test]
fn launchers_restart_after_an_update() {
    let mac = String::from_utf8(launcher("command")).unwrap();
    assert!(mac.contains("export TRACK_ANALYZER_LAUNCHER=window") && mac.contains("= 75 ]") && !mac.contains("exec uv run"));
    let win = String::from_utf8(launcher("bat")).unwrap();
    assert!(win.contains("TRACK_ANALYZER_LAUNCHER=window") && win.contains("errorlevel 75"));
    // the page exits with 75 to be started again: webjobs.rs's restart_code_is_the_launchers
}

/// cmd.exe reads a running batch file line by line from its byte offset, also after the file was replaced. The
/// launchers of 1.0.1 and before were still running `uv run … web` when an update replaced them, and read on at byte
/// 1817 (1863 with CRLF) once it ended. A new launcher shorter than that ends there instead of running half a line of
/// itself.
#[test]
fn windows_launcher_stays_short() {
    let win = launcher("bat");
    assert!(win.len() < 1800);
    assert!(String::from_utf8(win).unwrap().replace("\r\n", "\n").len() < 1800);
}

/// An update replaces a running 1.x .bat; once its page exits with 75, its `goto :run` finds this file's `:run`
/// (cmd.exe looks a label up in the file as it is now) and goes on from there with only the variables 1.x set. So
/// every variable the lines below `:run` use is set below it, but OPEN, which every 1.x launcher sets (otherwise
/// `%APP% web` was just `web`, and the window closed).
#[test]
fn windows_launcher_runs_from_its_label() {
    let win = String::from_utf8(launcher("bat")).unwrap().replace("\r\n", "\n").replace("%*", ""); // none under 1.x
    let (_, after) = win.split_once("\n:run\n").unwrap();
    let used: std::collections::BTreeSet<&str> = after.split('%').skip(1).step_by(2)
        .filter(|v| !v.is_empty() && v.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')).collect();
    for v in used {
        assert!(v == "OPEN" || after.contains(&format!("set \"{v}=")), "%{v}% isn't set below :run");
    }
    assert!(after.find("set \"APP=bin\\windows-x86_64\\").unwrap() < after.find("%APP% web").unwrap());
    let old = String::from_utf8(std::process::Command::new("git").args(["show", "v1.5.0:track-analyzer/Start Puppi3's Track Analyzer.bat"])
        .current_dir(env!("CARGO_MANIFEST_DIR")).output().map(|o| o.stdout).unwrap_or_default()).unwrap();
    if !old.is_empty() {
        assert!(old.contains("set \"OPEN=\"") && old.contains("goto :run")); // what the test leans on
    }
}

/// The .command in a made-up app folder whose binary prints the arguments it was run with (one per line, in brackets)
/// and, the first time one of them is `restart`, asks to be started again.
#[cfg(unix)]
fn run_launcher(lib: &Lib, args: &[&str]) -> String {
    use std::os::unix::fs::PermissionsExt;
    let app = lib.tmp.0.join("launched");
    let script = app.join("Start Puppi3's Track Analyzer.command");
    for system in ["macos-arm64", "linux-x86_64"] {
        let bin = app.join("bin").join(system);
        std::fs::create_dir_all(&bin).unwrap();
        let exe = bin.join("dj-track-analyzer");
        std::fs::write(&exe, "#!/bin/sh\nprintf '[%s]\\n' \"$@\"\n\
            case \"$*\" in *restart*) [ -e again ] || { : > again; exit 75; } ;; esac\n").unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    std::fs::write(&script, launcher("command")).unwrap();
    let r = std::process::Command::new("bash").arg(&script).args(args).stdin(std::process::Stdio::null()).output().unwrap();
    assert!(r.status.success(), "{}{}", String::from_utf8_lossy(&r.stdout), String::from_utf8_lossy(&r.stderr));
    String::from_utf8(r.stdout).unwrap()
}

/// The .command's switches are `web`'s, spaces and all, also after a restart; --export starts no page.
#[cfg(unix)]
#[test]
fn the_launcher_passes_its_switches_on() {
    let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port().to_string(); // closed again
    let lib = library();
    let out = run_launcher(&lib, &["--port", &free, "--logs", "my logs"]);
    assert!(out.contains(&format!("[web]\n[--port]\n[{free}]\n[--logs]\n[my logs]\n")), "{out}");
    assert!(out.contains("opens in your browser"), "{out}");
    let out = run_launcher(&lib, &["--no-open", &format!("--port={free}")]);
    assert!(out.contains(&format!("[--no-open]\n[--port={free}]\n")) && !out.contains("opens in your browser"), "{out}");
    let out = run_launcher(&lib, &["--export", "a b.html"]);
    assert_eq!(out, "[web]\n[--export]\n[a b.html]\n");
    let out = run_launcher(&lib, &["--port", &free, "--logs", "restart"]);
    let again = out.split_once("Restarting").unwrap().1;
    assert!(again.contains(&format!("[web]\n[--no-open]\n[--port]\n[{free}]\n[--logs]\n[restart]\n")), "{out}");
}

/// The puppy beside the launcher's window (crates/starter's follow.rs): one for each run of the page, with the
/// launcher's own switches (its port), and none with --no-open.
#[cfg(unix)]
#[test]
fn the_launcher_starts_the_icon_beside_its_window() {
    use std::os::unix::fs::PermissionsExt;
    let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port().to_string(); // closed again
    let lib = library();
    let app = lib.tmp.0.join("launched");
    for system in ["macos-arm64", "linux-x86_64"] {
        let bin = app.join("bin").join(system);
        std::fs::create_dir_all(&bin).unwrap();
        let exe = bin.join("puppi3s-track-analyzer");
        std::fs::write(&exe, "#!/bin/sh\necho \"$*\" >> icons\n").unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let icons = || std::fs::read_to_string(app.join("icons")).unwrap_or_default();
    run_launcher(&lib, &["--no-open", "--port", &free]);
    run_launcher(&lib, &["--port", &free, "restart"]); // the page asks for one restart
    let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while icons().lines().count() < 2 && std::time::Instant::now() < end {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let line = format!("--icon-only --port {free} restart\n");
    assert_eq!(icons(), line.repeat(2));
}

/// The .bat starts it from below `:run`, so also after an update; the icon itself reads the switches.
#[test]
fn the_windows_launcher_starts_the_icon_beside_its_window() {
    let win = String::from_utf8(launcher("bat")).unwrap();
    let (_, after) = win.split_once("\r\n:run\r\n").unwrap();
    assert!(after.contains("if exist %ICON% start \"\" %ICON% --icon-only %*\r\n"));
    assert!(after.find("--icon-only").unwrap() < after.find("%APP% web").unwrap());
}

/// A page already on --port's port: --no-open leaves the browser closed and starts nothing.
#[cfg(unix)]
#[test]
fn the_launcher_finds_the_page_on_its_port() {
    use std::io::{Read, Write};
    let page = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = page.local_addr().unwrap().port();
    std::thread::spawn(move || for s in page.incoming() {
        let mut s = s.unwrap();
        let _ = s.read(&mut [0; 4096]);
        let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n[]");
    });
    let out = run_launcher(&library(), &["--port", &port.to_string(), "--no-open"]);
    assert_eq!(out, format!("Puppi3's Track Analyzer is already running: http://127.0.0.1:{port}/\n"));
}

// ---- the 1.x shim (src/dj_track_analyzer/cli.py: a 1.x launcher's `uv run dj-track-analyzer`) ----

/// A Python to run the shim with, as a 1.x install's uv would (None: those tests are skipped).
fn python() -> Option<&'static str> {
    ["python3", "python"].into_iter().find(|p| {
        std::process::Command::new(p).arg("--version").output().is_ok_and(|o| o.status.success())
    })
}

/// The shim in a made-up app folder (`tmp/app/src/dj_track_analyzer/`), with `bin/<system>/` made but empty.
fn shim_app(lib: &Lib) -> (PathBuf, PathBuf) {
    let app = lib.tmp.0.join("app");
    let pkg = app.join("src").join("dj_track_analyzer");
    std::fs::create_dir_all(&pkg).unwrap();
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/dj_track_analyzer");
    for f in ["__init__.py", "cli.py"] {
        std::fs::copy(src.join(f), pkg.join(f)).unwrap();
    }
    let system = if cfg!(windows) { "windows-x86_64" } else if cfg!(target_os = "macos") { "macos-arm64" } else { "linux-x86_64" };
    let bin = app.join("bin").join(system);
    std::fs::create_dir_all(&bin).unwrap();
    (app, bin)
}

/// The shim's console script, as `uv run dj-track-analyzer <args>` runs it.
fn shim(py: &str, app: &Path, args: &[&str]) -> std::process::Command {
    let mut c = std::process::Command::new(py);
    c.arg("-c").arg("import sys; sys.path.insert(0, sys.argv.pop(1)); sys.argv[0] = 'dj-track-analyzer'; \
                     from dj_track_analyzer.cli import main; main()")
        .arg(app.join("src")).args(args).stdin(std::process::Stdio::null());
    c
}

#[test]
fn the_shim_runs_the_binary_with_the_same_arguments_and_exit_code() {
    let Some(py) = python() else { return eprintln!("skipped: no python3 here") };
    let lib = library();
    let (app, bin) = shim_app(&lib);
    let out = shim(py, &app, &["web", "--no-open"]).output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("No dj-track-analyzer binary in"));
    #[cfg(windows)]
    {
        // a stand-in binary: cmd.exe, which ends with the code it's given
        let cmd = Path::new(&std::env::var("SystemRoot").unwrap()).join("System32").join("cmd.exe");
        std::fs::copy(cmd, bin.join("dj-track-analyzer.exe")).unwrap();
        for code in ["75", "3"] {
            let out = shim(py, &app, &["/c", &format!("exit {code}")]).output().unwrap();
            assert_eq!(out.status.code().unwrap().to_string(), code);
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // a stand-in binary that says its arguments and ends with SHIM_CODE (75: the page asks to be started again)
        let exe = bin.join("dj-track-analyzer");
        std::fs::write(&exe, "#!/bin/sh\nprintf '%s\\n' \"$@\"\nexit \"${SHIM_CODE:-0}\"\n").unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        for code in [0, 75] {
            let out = shim(py, &app, &["web", "--no-open", "two words"]).env("SHIM_CODE", code.to_string()).output().unwrap();
            assert_eq!(out.status.code(), Some(code));
            assert_eq!(String::from_utf8_lossy(&out.stdout), "web\n--no-open\ntwo words\n");
        }
    }
}

/// An Intel Mac (no hw.optional.arm64) is told to stay on 1.5, and the arm64 binary isn't started: the 1.x
/// launcher's loop stops on any code but 75.
#[cfg(target_os = "macos")]
#[test]
fn the_shim_tells_an_intel_mac_to_stay_on_1_5() {
    let Some(py) = python() else { return eprintln!("skipped: no python3 here") };
    let lib = library();
    let (app, bin) = shim_app(&lib);
    let exe = bin.join("dj-track-analyzer");
    std::fs::write(&exe, "#!/bin/sh\necho started\n").unwrap();
    let fake = lib.tmp.0.join("intel");
    std::fs::create_dir_all(&fake).unwrap();
    std::fs::write(fake.join("sysctl"), "#!/bin/sh\necho 'sysctl: unknown oid' >&2\nexit 1\n").unwrap();
    use std::os::unix::fs::PermissionsExt;
    for f in [&exe, &fake.join("sysctl")] {
        std::fs::set_permissions(f, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let path = format!("{}:{}", fake.display(), std::env::var("PATH").unwrap());
    let out = shim(py, &app, &["web", "--no-open"]).env("PATH", path).output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("Apple silicon") && err.contains("version 1.5") && err.contains("data/"), "{err}");
}

// ---- a Windows install's setup, waiting after a terminal's update (A, after stage 15b-5) ----

/// A made-up Windows install at 1.0.1 whose `update` left a checked setup for 1.0.2 waiting (`from` = the marker's),
/// the setup a stand-in that writes its arguments to `ran.txt` beside it. A shell script: Unix only, the start's
/// logic is the same on every system.
#[cfg(unix)]
fn setup_waiting(lib: &Lib, from: &str) -> (PathBuf, PathBuf, PathBuf) {
    use std::os::unix::fs::PermissionsExt;
    let (app, releases) = installed(lib);
    std::fs::write(app.join("INSTALL_KIND"), "win-installer\n").unwrap();
    let dir = lib.data.join("updates");
    std::fs::create_dir_all(&dir).unwrap();
    let setup = dir.join("puppi3s-track-analyzer-1.0.2-setup.exe");
    std::fs::write(&setup, "#!/bin/sh\necho \"$@\" > \"$(dirname \"$0\")/ran.txt\"\n").unwrap();
    std::fs::set_permissions(&setup, std::fs::Permissions::from_mode(0o755)).unwrap();
    let sha = library::model_files::sha256_file(&setup).unwrap();
    let mark = Json::Object(vec![("setup".into(), Json::Str(setup.to_string_lossy().into())), ("sha256".into(), Json::Str(sha)),
                                 ("from".into(), Json::Str(from.into())), ("to".into(), Json::Str("1.0.2".into()))]);
    std::fs::write(dir.join("install.json"), store::pyjson::dumps(&mark)).unwrap();
    (app, releases, dir)
}

#[cfg(unix)]
#[test]
fn a_waiting_setup_installs_when_the_app_starts() {
    let lib = library();
    let (app, releases, dir) = setup_waiting(&lib, "1.0.1");
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port().to_string();
    let mut child = lib.command(&["web", "--no-open", "--port", &port]).envs(env(&app, &releases))
        .stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn().unwrap();
    let t = std::time::Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait().unwrap() {
            break s;
        }
        if t.elapsed().as_secs() > 60 {
            let _ = child.kill();
            panic!("the page started instead of the setup");
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    };
    let out = child.wait_with_output().unwrap();
    let log = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(status.success(), "{log}");
    assert!(log.contains("installs version 1.0.2") && !log.contains("web page on"), "{log}");
    assert!(!dir.join("install.json").exists(), "the marker is used once");
    let ran = dir.join("ran.txt");
    while !ran.exists() && t.elapsed().as_secs() < 60 {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    // --no-open asked: the setup's start of the app doesn't open the page either
    assert_eq!(std::fs::read_to_string(&ran).unwrap().trim(), "/SILENT /SUPPRESSMSGBOXES /NORESTART /starterargs=--no-open");
}

#[cfg(unix)]
#[test]
fn a_setup_from_another_version_doesnt_run_at_start() {
    // the marker says it was downloaded from 1.0.0: this copy is 1.0.1 by now, so it must never run again
    let lib = library();
    let (app, releases, dir) = setup_waiting(&lib, "1.0.0");
    let web = lib.web_with(&[], &env(&app, &releases));
    assert_eq!(str_of(at(&web.get("/api/update"), "installed")), "1.0.1");
    assert!(!dir.join("ran.txt").exists());
}

/// Updating to 2.0.0 asks for the tempo views to be scanned again, only with a view there; its Run button scans them all.
#[test]
fn tempo_views_are_scanned_again_after_2_0() {
    let lib = library();
    let (app, releases) = installed(&lib);
    std::fs::write(app.join("pyproject.toml"), "name = \"x\"\nversion = \"2.0.0\"\n").unwrap();
    std::fs::create_dir_all(&lib.data).unwrap();
    std::fs::write(lib.data.join("settings.json"), r#"{"app_version_seen": "1.5.0"}"#).unwrap();
    let web = lib.web_with(&[], &env(&app, &releases));
    let steps = || match at(at(&web.get("/api/update"), "pending"), "steps") {
        Json::List(l) => l.iter().map(|x| str_of(at(x, "key")).to_string()).collect::<Vec<_>>(),
        j => panic!("{j:?}"),
    };
    assert_eq!(steps(), ["models"]);
    std::fs::create_dir_all(lib.data.join("at-145")).unwrap();
    std::fs::write(lib.data.join("at-145").join("collection.db"), "").unwrap();
    assert_eq!(steps(), ["models", "views"]);
    let j = job(&web, "tempo_scan", Json::Object(vec![("all".into(), Json::Bool(true))]), false);
    assert!(str_of(at(&j, "command")).ends_with("dj-track-analyzer tempo scan --all"), "{j:?}");
}
