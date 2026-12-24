//! The installed app's starter (docs/RUST.md stage 15b): what the Start menu, the Dock and the desktop's app menu run.
//! It has no window. If the page already answers, it opens it in the browser. Otherwise it runs `dj-track-analyzer web`
//! (beside it) with no window, its output in the data folder's `logs/web.log`, and starts it again when it stops for a
//! restart (exit 75, after an update), as the launchers' loop does. Meanwhile the puppy in the tray (Windows, Linux)
//! or the menu bar (Mac) shows it runs, opens the page and quits it (tray.rs). If the page stops
//! with an error, a message box says so with the log's last lines.
//! `--icon-only`: just the puppy, beside a zip's launcher window (follow.rs).
#![cfg_attr(windows, windows_subsystem = "windows")]

mod follow;
mod page;
mod tray;

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const DEFAULT_PORT: u16 = 8766;
/// The page's port: a launcher's `--port` changes it (follow.rs).
static PORT: AtomicU16 = AtomicU16::new(DEFAULT_PORT);
/// webjobs::RESTART_CODE: the page stopped to be started again with the new version.
const RESTART_CODE: i32 = 75;
const TITLE: &str = "Puppi3's Track Analyzer";
const EXE: &str = if cfg!(windows) { "dj-track-analyzer.exe" } else { "dj-track-analyzer" };

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    if args.first().is_some_and(|a| a == follow::SWITCH) {
        return follow::main(&args[1..]);
    }
    // `--no-open`: the page is open already and reloads itself (the Windows setup an update ran starts this again)
    let no_open = args.iter().any(|a| a == "--no-open");
    if page_answers() {
        if !no_open {
            open_page();
        }
        return ExitCode::SUCCESS;
    }
    if detached() {
        return ExitCode::SUCCESS;
    }
    let Some(exe) = analyzer() else {
        alert(&format!("{EXE} isn't beside this program. Install Puppi3's Track Analyzer again."));
        return ExitCode::from(1);
    };
    let log = match log_file(&exe) {
        Ok(l) => l,
        Err(e) => {
            alert(&format!("Couldn't start: {e}"));
            return ExitCode::from(1);
        }
    };
    let run = Arc::new(Run { log: Some(log.clone()), ..Run::default() });
    ExitCode::from(tray::beside(&run.clone(), move || supervise(&exe, &log, no_open, &run)))
}

/// The analyzer's process, as the supervising loop and the tray share it.
#[derive(Default)]
struct Run {
    /// None: the lines are only in the launcher's window (its log couldn't be written)
    log: Option<PathBuf>,
    /// the launcher's analyzer, whose icon this is: `child` stays empty
    follows: Option<Arc<follow::Server>>,
    child: Mutex<Option<Child>>,
    /// Quit ended the process itself: its exit code is no error
    killed: AtomicBool,
    /// how often it was started: 2 after its first restart
    starts: AtomicU32,
}

impl Run {
    fn child(&self) -> std::sync::MutexGuard<'_, Option<Child>> {
        self.child.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Starts `cmd` and waits for its end. The lock is free in between, so `kill` can get at it.
    fn wait(&self, cmd: &mut Command) -> std::io::Result<ExitStatus> {
        *self.child() = Some(cmd.spawn()?);
        self.starts.fetch_add(1, Ordering::SeqCst);
        loop {
            if let Some(c) = self.child().as_mut()
                && let Some(s) = c.try_wait()?
            {
                return Ok(s);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    fn kill(&self) {
        self.killed.store(true, Ordering::SeqCst);
        if let Some(s) = &self.follows {
            s.end();
        }
        if let Some(c) = self.child().as_mut() {
            let _ = c.kill();
        }
    }
}

/// Runs the analyzer, again after each restart it asks for, until it ends: this program's exit code.
fn supervise(exe: &Path, log: &Path, no_open: bool, run: &Run) -> u8 {
    let mut first = !no_open;
    loop {
        let out = match std::fs::OpenOptions::new().append(true).create(true).open(log) {
            Ok(f) => f,
            Err(e) => {
                alert(&format!("Couldn't write {}: {e}", log.display()));
                return 1;
            }
        };
        let mut cmd = Command::new(exe);
        cmd.arg("web");
        if !first {
            cmd.arg("--no-open"); // the page is open already: it reloads itself
        }
        cmd.env("TRACK_ANALYZER_LAUNCHER", "1").stdin(Stdio::null());
        match out.try_clone() {
            Ok(err) => cmd.stdout(out).stderr(err),
            Err(_) => cmd.stdout(Stdio::null()).stderr(Stdio::null()),
        };
        no_window(&mut cmd);
        let status = match run.wait(&mut cmd) {
            Ok(s) => s,
            Err(e) => {
                alert(&format!("Couldn't start {}: {e}", exe.display()));
                return 1;
            }
        };
        match status.code() {
            _ if run.killed.load(Ordering::SeqCst) => return 0,
            Some(RESTART_CODE) => first = false,
            Some(0) | None => return 0, // Quit, Ctrl-C, or stopped by a signal (logging out)
            Some(c) if quiet_end(c) => return 0,
            Some(c) => {
                // two starts at once: the other one's page took the port
                if page_answers() {
                    open_page();
                    return 0;
                }
                alert(&format!("The analyzer stopped with an error (exit {c}). To report it, start it again and choose \
                                Report a problem in the page's View menu: the report has this run's end.\n\nThe last \
                                lines of {}:\n\n{}", log.display(), tail(log, 12)));
                return 1;
            }
        }
    }
}

/// macOS: the loop goes on in a copy of this program in its own process group, and this one ends. While the program
/// the .app started runs, a second double-click on the app only activates it (LaunchServices starts no second copy),
/// so it could never open the page; with this one gone, each double-click starts it again (checked 2026-12-05 with an
/// LSUIElement bundle). True when the copy started.
#[cfg(target_os = "macos")]
fn detached() -> bool {
    use std::os::unix::process::CommandExt;
    const MARK: &str = "DJTA_STARTER_DETACHED";
    if std::env::var_os(MARK).is_some() {
        return false;
    }
    let Ok(me) = std::env::current_exe() else { return false };
    Command::new(me).args(std::env::args_os().skip(1)).env(MARK, "1").process_group(0)
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().is_ok()
}

#[cfg(not(target_os = "macos"))]
fn detached() -> bool {
    false
}

/// Windows' STATUS_CONTROL_C_EXIT (Ctrl-C, logging off, shutting down): not an error.
fn quiet_end(code: i32) -> bool {
    cfg!(windows) && code as u32 == 0xC000_013A
}

/// The analyzer binary beside this one (its links followed: the .deb's /usr/bin link).
fn analyzer() -> Option<PathBuf> {
    let me = std::env::current_exe().ok()?;
    let me = std::fs::canonicalize(&me).unwrap_or(me);
    let exe = me.parent()?.join(EXE);
    exe.is_file().then_some(exe)
}

/// `<data folder>/logs/web.log` (the folder as the analyzer finds it, after it moved a zip's data/ there), its last
/// run's copy kept as web-previous.log. The analyzer's note about that move starts the new log.
fn log_file(exe: &Path) -> std::io::Result<PathBuf> {
    let mut cmd = Command::new(exe);
    cmd.env("DJTA_PRINT_HOME", "1").stdin(Stdio::null());
    no_window(&mut cmd);
    let out = cmd.output()?;
    let home = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if !out.status.success() || home.is_empty() {
        return Err(std::io::Error::other(format!("{} didn't say where its data folder is: {}", exe.display(),
                                                 String::from_utf8_lossy(&out.stderr).trim())));
    }
    let dir = PathBuf::from(home).join("logs");
    std::fs::create_dir_all(&dir)?;
    let log = dir.join("web.log");
    if log.exists() {
        let _ = std::fs::rename(&log, dir.join("web-previous.log"));
    }
    let mut f = std::fs::File::create(&log)?;
    f.write_all(&out.stderr)?;
    Ok(log)
}

fn port() -> u16 {
    PORT.load(Ordering::SeqCst)
}

/// The page answers (the launchers' `curl -f …/api/libraries`).
fn page_answers() -> bool {
    let port = port();
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let Ok(mut s) = TcpStream::connect_timeout(&addr, Duration::from_millis(500)) else { return false };
    let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = s.set_write_timeout(Some(Duration::from_secs(2)));
    let ask = format!("GET /api/libraries HTTP/1.0\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
    if s.write_all(ask.as_bytes()).is_err() {
        return false;
    }
    let mut head = [0u8; 16];
    let mut got = 0;
    while got < head.len() {
        match s.read(&mut head[got..]) {
            Ok(0) | Err(_) => break,
            Ok(n) => got += n,
        }
    }
    let line = String::from_utf8_lossy(&head[..got]);
    line.starts_with("HTTP/1.") && line.get(9..12) == Some("200")
}

fn open_page() {
    open_at("");
}

/// The page at `hash`.
fn open_at(hash: &str) {
    open_any(&format!("http://127.0.0.1:{}/{hash}", port()));
}

/// A page or a file, in the program that shows it.
fn open_any(what: &str) {
    let mut cmd = if cfg!(target_os = "macos") {
        Command::new("open")
    } else if cfg!(windows) {
        // explorer may show a folder instead of a page whose address has a # or a ?
        let mut c = Command::new("rundll32");
        c.arg("url.dll,FileProtocolHandler");
        c
    } else {
        Command::new("xdg-open")
    };
    cmd.arg(what).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    no_window(&mut cmd);
    let _ = cmd.status();
}

/// The log's last `n` lines.
fn tail(log: &Path, n: usize) -> String {
    let text = std::fs::read(log).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

#[cfg(windows)]
fn no_window(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn no_window(_: &mut Command) {}

/// A message box: there's no window to print to.
#[cfg(windows)]
fn alert(msg: &str) {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBoxW(hwnd: *mut std::ffi::c_void, text: *const u16, caption: *const u16, kind: u32) -> i32;
    }
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (text, caption) = (wide(msg), wide(TITLE));
    const MB_ICONERROR: u32 = 0x10;
    // SAFETY: both strings are NUL-terminated UTF-16 that outlive the call; no owner window
    unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), caption.as_ptr(), MB_ICONERROR) };
}

#[cfg(target_os = "macos")]
fn alert(msg: &str) {
    let q = |s: &str| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""));
    let script = format!("display alert {} message {} as critical", q(&format!("{TITLE} couldn't start")), q(msg));
    if Command::new("osascript").arg("-e").arg(script).stdout(Stdio::null()).stderr(Stdio::null()).status().is_err() {
        eprintln!("{msg}");
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
fn alert(msg: &str) {
    let tries: [(&str, Vec<String>); 3] = [
        ("zenity", vec!["--error".into(), format!("--title={TITLE}"), "--no-markup".into(), format!("--text={msg}")]),
        ("kdialog", vec!["--title".into(), TITLE.into(), "--error".into(), msg.into()]),
        ("notify-send", vec![TITLE.into(), msg.into()]),
    ];
    for (prog, args) in tries {
        if Command::new(prog).args(&args).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success()) {
            return;
        }
    }
    eprintln!("{msg}");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The log's last lines, blank ones skipped.
    #[test]
    fn the_alert_shows_the_logs_last_lines() {
        let f = std::env::temp_dir().join(format!("starter-tail-{}.log", std::process::id()));
        std::fs::write(&f, "a\n\nb\nc\n\nd\n").unwrap();
        assert_eq!(tail(&f, 2), "c\nd");
        assert_eq!(tail(&f, 9), "a\nb\nc\nd");
        std::fs::remove_file(&f).unwrap();
        assert_eq!(tail(&f, 3), "");
    }

    /// Only Windows' Ctrl-C/log-off code ends quietly; other codes are errors.
    #[test]
    fn a_ctrl_c_end_is_quiet_on_windows_only() {
        assert_eq!(quiet_end(0xC000_013Au32 as i32), cfg!(windows));
        assert!(!quiet_end(1));
    }
}
