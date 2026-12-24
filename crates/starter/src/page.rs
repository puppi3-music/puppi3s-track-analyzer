//! What the tray icon asks the analyzer's page server (crates/app/src/trayicon.rs), and Quit.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::{Duration, Instant};

use crate::{Run, port};

/// GET /api/tray-icon's answer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    /// the Setup tab's switch
    pub show: bool,
    pub busy: bool,
    /// the running job's line, "Scan: 132 of 470"
    pub line: String,
    /// what a Quit now would stop, for the question
    pub ask: String,
    /// the debug log is on
    pub debug: bool,
    /// the server's process
    pub pid: Option<u32>,
    /// where its lines are saved
    pub log: String,
}

/// The status now. None: no answer. A version before the tray icon (gone back to) has no such route: shown, not busy.
pub fn status() -> Option<Status> {
    ask("/api/tray-icon")
}

/// The same from the icon's own polls: `seen` false when the desktop shows no icons, so the page doesn't speak of one.
pub fn poll(seen: bool) -> Option<Status> {
    ask(if seen { "/api/tray-icon" } else { "/api/tray-icon?seen=0" })
}

fn ask(path: &str) -> Option<Status> {
    match http("GET", path, "", Duration::from_secs(5))? {
        (200, body) => Some(Status { show: flag(&body, "show"), busy: flag(&body, "busy"), line: text(&body, "line"),
                                     ask: text(&body, "ask"), debug: flag(&body, "debug"), pid: number(&body, "pid"),
                                     log: text(&body, "log") }),
        (404, _) => Some(Status { show: true, ..Status::default() }),
        _ => None,
    }
}

pub enum Quit {
    Done,
    /// a job runs: ask first
    Ask(Status),
    Failed(String),
}

/// Stops the analyzer as the page's Quit button does; `stop`: its running job first (the page's Stop). When the
/// server doesn't answer, the process itself is ended, so Quit always works.
pub fn quit(run: &Run, stop: bool) -> Quit {
    if stop && http("POST", "/api/jobs/stop", "{}", Duration::from_secs(10)).is_some() {
        // Ctrl-C first, harder after 20 s (webjobs::stop_job)
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(40) && status().is_some_and(|s| s.busy) {
            std::thread::sleep(Duration::from_millis(300));
        }
    }
    match http("POST", "/api/quit", "{}", Duration::from_secs(10)) {
        Some((200, _)) => Quit::Done,
        Some((code, body)) => match status() {
            Some(s) if s.busy && !stop => Quit::Ask(s),
            _ => {
                let why = text(&body, "error");
                Quit::Failed(if why.is_empty() { format!("The analyzer answered {code}.") } else { why })
            }
        },
        None => {
            run.kill();
            Quit::Done
        }
    }
}

/// The Setup tab's debug log switch; the next poll says how it is now.
pub fn debug_log(on: bool) {
    http("POST", "/api/debug-log", &format!("{{\"on\": {on}}}"), Duration::from_secs(5));
}

/// One request to the page's server: the status code and the body.
fn http(method: &str, path: &str, body: &str, wait: Duration) -> Option<(u16, String)> {
    let port = port();
    let mut s = TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], port)), Duration::from_secs(1)).ok()?;
    s.set_read_timeout(Some(wait)).ok()?;
    s.set_write_timeout(Some(wait)).ok()?;
    s.write_all(format!("{method} {path} HTTP/1.0\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\
                         Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len()).as_bytes()).ok()?;
    let mut all = Vec::new();
    s.take(1 << 20).read_to_end(&mut all).ok()?;
    answer(&String::from_utf8_lossy(&all))
}

fn answer(all: &str) -> Option<(u16, String)> {
    let (head, body) = all.split_once("\r\n\r\n")?;
    let code = head.strip_prefix("HTTP/1.")?.get(2..5)?.parse().ok()?;
    Some((code, body.to_string()))
}

/// What follows `"key":` in a flat JSON object. A quote inside a string is escaped, so no string's text looks like a key.
fn after<'a>(json: &'a str, key: &str) -> Option<&'a str> {
    json.split_once(&format!("\"{key}\":")).map(|(_, r)| r.trim_start())
}

fn flag(json: &str, key: &str) -> bool {
    after(json, key).is_some_and(|r| r.starts_with("true"))
}

fn number(json: &str, key: &str) -> Option<u32> {
    let r = after(json, key)?;
    r[..r.find(|c: char| !c.is_ascii_digit()).unwrap_or(r.len())].parse().ok()
}

fn text(json: &str, key: &str) -> String {
    let Some(r) = after(json, key).and_then(|r| r.strip_prefix('"')) else { return String::new() };
    let (mut units, mut it): (Vec<u16>, _) = (vec![], r.chars());
    while let Some(c) = it.next() {
        let c = match c {
            '"' => break,
            '\\' => match it.next() {
                Some('n') => '\n',
                Some('t') => '\t',
                Some('u') => {
                    // a surrogate pair is two of these: put together as UTF-16 below
                    let hex: String = it.by_ref().take(4).collect();
                    units.push(u16::from_str_radix(&hex, 16).unwrap_or(0xFFFD));
                    continue;
                }
                Some(c) => c,
                None => break,
            },
            c => c,
        };
        units.extend_from_slice(c.encode_utf16(&mut [0; 2]));
    }
    String::from_utf16_lossy(&units)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_is_its_code_and_body() {
        assert_eq!(answer("HTTP/1.0 200 OK\r\nA: b\r\n\r\n{\"a\": 1}"), Some((200, "{\"a\": 1}".into())));
        assert_eq!(answer("HTTP/1.1 404 Not Found\r\n\r\n"), Some((404, String::new())));
        assert_eq!(answer("nonsense"), None);
    }

    #[test]
    fn the_status_fields_are_read() {
        let j = r#"{"show": true, "busy":false, "line": "Say \"busy\": 1\u00e9 \ud83d\udc36 of é", "ask": "", "pid": 4711, "log": "C:\\Data\\web.log"}"#;
        assert!(flag(j, "show") && !flag(j, "busy") && !flag(j, "gone"));
        assert_eq!(text(j, "line"), "Say \"busy\": 1é 🐶 of é");
        assert_eq!((number(j, "pid"), number(j, "line"), number(j, "gone")), (Some(4711), None, None));
        assert_eq!(text(j, "log"), "C:\\Data\\web.log");
        assert_eq!((text(j, "ask"), text(j, "gone")), (String::new(), String::new()));
    }
}
