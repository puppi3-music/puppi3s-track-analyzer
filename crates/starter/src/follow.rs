//! `--icon-only`: the puppy beside the zip's launchers (`Start Puppi3's Track Analyzer.command` and `.bat`). They run
//! the analyzer in their window themselves; this shows the icon for that run and goes with it. The launcher starts it
//! before each run, so after an update the new version's icon comes with the new version's page.
//! It takes the launcher's own switches (`web`'s): `--port` says where the page is, and there's no icon with
//! `--no-open`, or where no page is started (`--export`, `-h`).

use std::fs::File;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use crate::{PORT, Run, page, tray};

pub const SWITCH: &str = "--icon-only";
/// How long the page may take to answer first (a slow disk, a virus check of a new version).
const FIRST: Duration = Duration::from_secs(300);
const EVERY: Duration = Duration::from_millis(300);

pub fn main(args: &[String]) -> ExitCode {
    let Some(port) = port(args) else { return ExitCode::SUCCESS };
    PORT.store(port, Ordering::SeqCst);
    let end = Instant::now() + FIRST;
    let Some(_one) = only_one(port, end) else { return ExitCode::SUCCESS };
    // no icon before the page answers: a start that fails says why in the window
    let Some((server, log)) = first_answer(end) else { return ExitCode::SUCCESS };
    let server = Arc::new(server);
    let run = Arc::new(Run { log, follows: Some(server.clone()), ..Run::default() });
    ExitCode::from(tray::beside(&run, move || {
        while server.runs() {
            std::thread::sleep(EVERY);
        }
        0
    }))
}

/// The page's port, as the launchers read it. None: no icon for this run.
fn port(args: &[String]) -> Option<u16> {
    let (mut port, mut next) = (Some(crate::DEFAULT_PORT), false);
    for a in args {
        if std::mem::take(&mut next) {
            port = a.parse().ok(); // not a port: `web` says so in the window
        } else if a == "--port" {
            next = true;
        } else if let Some(p) = a.strip_prefix("--port=") {
            port = p.parse().ok();
        } else if ["--no-open", "--export", "-h", "--help"].contains(&a.as_str()) || a.starts_with("--export=") {
            return None;
        }
    }
    port
}

/// One icon for each port: held until this process ends. A start that failed leaves its icon waiting for a page, and
/// the next start's would come beside it; after an update the old version's icon is there for a moment longer. None:
/// another one has it all the time. Without a file to lock (another user's), as if there were no other.
fn only_one(port: u16, end: Instant) -> Option<Option<File>> {
    let path = std::env::temp_dir().join(format!("puppi3s-track-analyzer-icon-{port}.lock"));
    // read too: Windows doesn't lock a file that is open only for appending
    let Ok(f) = File::options().create(true).read(true).append(true).open(path) else { return Some(None) };
    loop {
        match f.try_lock() {
            Ok(()) => return Some(Some(f)),
            Err(std::fs::TryLockError::Error(_)) => return Some(None),
            Err(std::fs::TryLockError::WouldBlock) if Instant::now() >= end => return None,
            Err(std::fs::TryLockError::WouldBlock) => std::thread::sleep(EVERY),
        }
    }
}

/// The analyzer's process and its log, once the page answers.
fn first_answer(end: Instant) -> Option<(Server, Option<PathBuf>)> {
    loop {
        if let Some(s) = page::status()
            && let Some(server) = s.pid.and_then(Server::of)
        {
            return Some((server, (!s.log.is_empty()).then(|| s.log.into())));
        }
        if Instant::now() >= end {
            return None;
        }
        std::thread::sleep(EVERY);
    }
}

/// The analyzer's process, which the launcher started.
#[cfg(unix)]
pub struct Server(i32);

#[cfg(unix)]
unsafe extern "C" {
    fn kill(pid: i32, signal: i32) -> i32;
}

#[cfg(unix)]
impl Server {
    /// `pid`: what the page's server says of itself.
    fn of(pid: u32) -> Option<Server> {
        // 0 and below mean groups of processes to kill()
        i32::try_from(pid).ok().filter(|p| *p > 1).map(Server).filter(Server::runs)
    }

    pub fn runs(&self) -> bool {
        // SAFETY: signal 0 only asks whether the process is there
        unsafe { kill(self.0, 0) == 0 }
    }

    pub fn end(&self) {
        const SIGKILL: i32 = 9;
        // SAFETY: takes two numbers; `of` keeps groups out
        unsafe { kill(self.0, SIGKILL) };
    }
}

/// The analyzer's process, which the launcher started: its handle, so no later process with its number is meant.
#[cfg(windows)]
pub struct Server(std::os::windows::io::OwnedHandle);

#[cfg(windows)]
mod kernel32 {
    use std::ffi::c_void;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        pub fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
        pub fn WaitForSingleObject(handle: *mut c_void, ms: u32) -> u32;
        pub fn TerminateProcess(handle: *mut c_void, code: u32) -> i32;
    }
}

#[cfg(windows)]
impl Server {
    /// `pid`: what the page's server says of itself.
    fn of(pid: u32) -> Option<Server> {
        use std::os::windows::io::{FromRawHandle, OwnedHandle};
        const SYNCHRONIZE: u32 = 0x0010_0000;
        const PROCESS_TERMINATE: u32 = 1;
        // SAFETY: takes numbers; a handle it gives is ours to close
        let h = unsafe { kernel32::OpenProcess(SYNCHRONIZE | PROCESS_TERMINATE, 0, pid) };
        (!h.is_null()).then(|| Server(unsafe { OwnedHandle::from_raw_handle(h) })).filter(Server::runs)
    }

    fn handle(&self) -> *mut std::ffi::c_void {
        use std::os::windows::io::AsRawHandle;
        self.0.as_raw_handle()
    }

    pub fn runs(&self) -> bool {
        const WAIT_TIMEOUT: u32 = 258;
        // SAFETY: the handle is open as long as `self`
        unsafe { kernel32::WaitForSingleObject(self.handle(), 0) == WAIT_TIMEOUT }
    }

    pub fn end(&self) {
        // SAFETY: the handle is open as long as `self`
        unsafe { kernel32::TerminateProcess(self.handle(), 1) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn port_of(args: &[&str]) -> Option<u16> {
        port(&args.iter().map(|a| a.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn the_icon_follows_the_launchers_switches() {
        assert_eq!(port_of(&[]), Some(8766));
        assert_eq!(port_of(&["--port", "8800", "--debug"]), Some(8800));
        assert_eq!(port_of(&["--host", "0.0.0.0", "--port=9000"]), Some(9000));
        assert_eq!(port_of(&["--port", "many"]), None);
        for none in [&["--no-open"][..], &["--port", "8800", "--no-open"], &["--export", "a.html"], &["--export=a.html"], &["-h"], &["--help"]] {
            assert_eq!(port_of(none), None, "{none:?}");
        }
    }

    #[test]
    fn a_server_runs_until_it_ends() {
        let long = if cfg!(windows) { ("ping", ["-n", "60", "127.0.0.1"].as_slice()) } else { ("sleep", ["60"].as_slice()) };
        let mut c = std::process::Command::new(long.0).args(long.1).stdout(std::process::Stdio::null()).spawn().unwrap();
        let s = Server::of(c.id()).unwrap();
        assert!(s.runs());
        s.end();
        c.wait().unwrap();
        assert!(!s.runs());
        assert!(Server::of(0).is_none());
    }

    #[test]
    fn a_port_has_one_icon() {
        let port = 60_000 + (std::process::id() % 5000) as u16;
        let now = Instant::now();
        let first = only_one(port, now).unwrap();
        assert!(first.is_some());
        assert!(only_one(port, now).is_none());
        drop(first);
        // a program another test starts right now holds a copy of the file until it runs
        assert!(only_one(port, now + Duration::from_secs(10)).is_some());
    }
}
