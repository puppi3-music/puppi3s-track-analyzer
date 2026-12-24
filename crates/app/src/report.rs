//! The log on the page, and "Report a problem": what a bug report needs in one text (version, system, the last job, the
//! log's end), for a public GitHub issue. The page shows it to read and change before anything is copied; nothing is
//! sent from here. Tracks', folders' and the user's names are hidden unless asked for: `hide` takes too much rather
//! than too little.

use super::webjobs::{install_kind, installed_version, last_job, page_mode};
use super::webread::{obj, s};
use super::*;
use crate::debuglog;
use crate::web::{Ctx, Query};
use regex::{Captures, Regex};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

type J = Result<Json, Error>;

/// The most of a log that is read: its end.
const VIEW_BYTES: u64 = 512 * 1024;
/// In a report: lines of the log, of a run before that ended badly, of the last job; and the characters of each. A
/// GitHub issue takes 65,536 in all.
const LOG_LINES: usize = 200;
const BEFORE_LINES: usize = 40;
const JOB_LINES: usize = 60;
const PART_CHARS: usize = 18_000;

fn before(log: &Path) -> PathBuf {
    log.with_file_name("web-previous.log")
}

/// The end of a log, and whether its start was left out.
pub(crate) fn end_of(p: &Path) -> std::io::Result<(String, bool)> {
    let mut f = std::fs::File::open(p)?;
    let from = f.metadata()?.len().saturating_sub(VIEW_BYTES);
    f.seek(SeekFrom::Start(from))?;
    let mut b = vec![];
    f.take(VIEW_BYTES).read_to_end(&mut b)?;
    let text = String::from_utf8_lossy(&b).into_owned();
    Ok(if from > 0 { (text.split_once('\n').map(|x| x.1.to_string()).unwrap_or(text), true) } else { (text, false) })
}

/// GET /api/log (`?previous=1`: the run before's): {file, text, cut, previous: there is one}. `file` is null when the
/// analyzer was started in a terminal: its lines are there.
pub fn log(_: &Ctx, q: &Query) -> J {
    let Some(now) = debuglog::file() else {
        return Ok(obj(vec![("file", Json::Null), ("text", s("")), ("cut", Json::Bool(false)), ("previous", Json::Bool(false))]));
    };
    let old = before(&now);
    let there = old.is_file();
    let f = if q.get("previous") == Some("1") { old } else { now };
    let (text, cut) = end_of(&f).unwrap_or_else(|e| (format!("Couldn't read {}: {e}", f.display()), false));
    Ok(obj(vec![("file", s(f.display().to_string())), ("text", s(text)), ("cut", Json::Bool(cut)), ("previous", Json::Bool(there))]))
}

/// GET /api/report (`?names=1`: with every name as it is): {text}, Markdown.
pub fn report(_: &Ctx, q: &Query) -> J {
    let clean = |t: &str, job| if q.get("names") == Some("1") { t.to_string() } else { hide(t, job) };
    let mut o = vec![
        format!("- Version: {} ({})", installed_version().unwrap_or_else(|_| "unknown".into()), install_kind()),
        format!("- System: {} ({})", system(), std::env::consts::ARCH),
        format!("- DJ app: {}, page: {}, debug log: {}", tk::app().unwrap_or_else(|_| "unknown".into()),
                page_mode().unwrap_or("unknown"), if debuglog::on() { "on" } else { "off" }),
    ];
    let mut part = |title: String, text: &str, job: bool, lines: usize| {
        if !text.trim().is_empty() {
            o.push(format!("\n**{title}**\n```text\n{}\n```", tail(&clean(text, job), lines).replace("```", "'''")));
        }
    };
    if let Some(j) = last_job() {
        part(format!("Last job: {} ({})", j.label, j.end), &format!("{}\n{}", j.command, j.lines.join("\n")), true, JOB_LINES);
    }
    match debuglog::file() {
        Some(f) => {
            if let Ok((t, _)) = end_of(&before(&f)) && !t.trim_end().ends_with(debuglog::STOPPED) {
                part("The run before this one didn't stop normally. Its log's end".into(), &t, false, BEFORE_LINES);
            }
            part("Log".into(), &end_of(&f).map(|x| x.0).unwrap_or_else(|e| format!("not readable: {e}")), false, LOG_LINES);
        }
        None => part("Log".into(), "Started in a terminal: the log lines are in that window.", false, 1),
    }
    Ok(obj(vec![("text", s(o.join("\n")))]))
}

/// The last `lines` lines, PART_CHARS characters at most.
fn tail(t: &str, lines: usize) -> String {
    let all: Vec<&str> = t.trim_end().lines().collect();
    let mut left = PART_CHARS;
    let from = all.iter().rposition(|l| {
        let n = l.chars().count() + 1;
        let full = n > left;
        left = left.saturating_sub(n);
        full
    }).map_or(0, |i| i + 1).max(all.len().saturating_sub(lines));
    let cut = if from > 0 { format!("({from} lines before)\n") } else { String::new() };
    cut + &all[from..].join("\n")
}

/// "macOS 14.5", "Ubuntu 24.04 LTS", "Microsoft Windows [Version 10.0.22631]".
fn system() -> String {
    let said = |prog: &str, args: &[&str]| {
        let mut c = std::process::Command::new(prog);
        c.args(args).stdin(std::process::Stdio::null());
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000); // CREATE_NO_WINDOW
        c.output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).filter(|t| !t.is_empty())
    };
    let name = if cfg!(target_os = "macos") {
        said("sw_vers", &["-productVersion"]).map(|v| format!("macOS {v}"))
    } else if cfg!(windows) {
        said("cmd", &["/C", "ver"])
    } else {
        std::fs::read_to_string("/etc/os-release").ok()
            .and_then(|t| t.lines().find_map(|l| l.strip_prefix("PRETTY_NAME=").map(|v| v.trim_matches('"').to_string())))
    };
    name.unwrap_or_else(|| std::env::consts::OS.into())
}

// ---- hiding names ------------------------------------------------------------------------------------------------------

const EXT: &str = "mp3|wav|flac|aiff?|m4a|ogg|opus|wma|mp4|mov|mkv|nml|xml|m3u8?|jpe?g|png|json|db|csv|log|tsi|kdenlive";

fn re(p: &str) -> Regex {
    Regex::new(p).expect("a fixed pattern")
}

/// `t` without the names in it: the data folder and the home folder by what they are, other paths by their disk and the
/// file's kind, files named without a folder, a command's own words, titles, and the user's name. `job`: a job's
/// output, where a quoted word is a playlist's or a track's (the log's own lines quote the page's steps).
fn hide(t: &str, job: bool) -> String {
    let home = std::env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default();
    hide_as(t, job, &host::home().display().to_string(), home.trim_end_matches(['/', '\\']))
}

fn hide_as(t: &str, job: bool, data: &str, home: &str) -> String {
    /// the log's own start of a line, kept: "2026-12-23 16:26:45  debug: job scan: "
    static START: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:\d{4}-\d\d-\d\d \d\d:\d\d:\d\d\s+)?(?:(?:debug|slow): )?(job \w+: )?"));
    /// a command line: its words that aren't options may be a playlist, a genre or a track
    static COMMAND: LazyLock<Regex> = LazyLock::new(|| re(r"dj-track-analyzer(?:\.exe)? [^`]*"));
    /// a job's line about one track: "[5/40  ~0:10 left] Ann - Song (Orig   124.0   -  Red"; its columns stay
    static COUNTED: LazyLock<Regex> = LazyLock::new(|| re(r"^(\s*\[\s*\d+\s*/\s*\d+[^\]]*\]\s*)\S.*?(\s{2,}(?:\d|-\s).*)?$"));
    static BARE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(.*[^\s>])\.(mp3|wav|flac|aiff?|m4a|ogg|opus|wma|mp4|mov|mkv)\b"));
    static TITLE: LazyLock<Regex> = LazyLock::new(|| re(r"[^\s\d]\S* +[-–—] +[^\s\d]"));
    static QUOTED: LazyLock<Regex> = LazyLock::new(|| re(r#""[^"]+"|“[^”]+”|'[^']+'"#));

    let user = home.rsplit(['/', '\\']).next().filter(|u| u.chars().count() > 2)
        .map(|u| re(&format!(r"(?i)\b{}\b", regex::escape(u))));
    let line = |l: &str| -> String {
        let start = START.captures(l);
        let (start, job) = start.map_or(("", job), |c| (c.get(0).map_or("", |m| m.as_str()), job || c.get(1).is_some()));
        let mut l = l[start.len()..].to_string();
        if data.len() > 3 {
            l = l.replace(data, "<data folder>");
        }
        if home.len() > 3 {
            l = l.replace(home, "~");
        }
        if let Some(c) = COUNTED.captures(&l) {
            l = format!("{}<track>{}", &c[1], c.get(2).map_or("", |m| m.as_str()));
        } else {
            l = paths(&COMMAND.replace_all(&l, |c: &Captures| command(&c[0])));
            l = BARE.replace(&l, |c: &Captures| if c[1].ends_with("<file") { c[0].to_string() } else { format!("<file>.{}", &c[2]) }).into_owned();
            if job {
                l = QUOTED.replace_all(&l, "\"…\"").into_owned();
            }
            if TITLE.is_match(&l) {
                l = "(a line with a name)".into();
            }
        }
        if let Some(u) = &user {
            l = u.replace_all(&l, "<you>").into_owned();
        }
        format!("{start}{l}")
    };
    t.lines().map(line).collect::<Vec<_>>().join("\n")
}

/// Every path in `l` by its disk and the file's kind. A path has no sure end, so the last file ending on the line is
/// taken for its own, and a folder ends where a message usually goes on.
fn paths(l: &str) -> String {
    /// where a path begins: at the line's or a word's start, or after a quote, a bracket, a = or a :
    static PATH: LazyLock<Regex> = LazyLock::new(|| re(concat!(r#"(^|[\s"'(\[=,:`])"#,
        r"(~[\\/]|[A-Za-z]:[\\/]|\\\\|/(?:Users|home|root|Volumes|mnt|media|srv|opt|run|private|tmp|var|data|music)/)(.*)$")));
    static LAST_EXT: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"(?i)^.*\.({EXT})\b")));
    static AFTER: LazyLock<Regex> = LazyLock::new(|| re(r#"["'`)]|: | took | \(|, \d"#));
    let Some(c) = PATH.captures(l) else { return l.to_string() };
    let rest = &c[3];
    let (what, after) = match LAST_EXT.captures(rest) {
        Some(m) => (format!("…/<file>.{}", &m[1]), &rest[m[0].len()..]),
        None => ("…".into(), AFTER.find(rest).map_or("", |m| &rest[m.start()..])),
    };
    format!("{}{}{}{what}{}", &l[..c.get(0).map_or(0, |m| m.start())], &c[1], &c[2], paths(after))
}

/// The command with its options, numbers and nothing else:
/// "dj-track-analyzer scan <folder> --playlist Friday" → "dj-track-analyzer scan … --playlist …".
fn command(c: &str) -> String {
    let mut out: Vec<&str> = vec![];
    for (i, w) in c.split_whitespace().enumerate() {
        let option = w.starts_with("--") && w[2..].bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
        let keep = i < 2 && !w.contains(['/', '\\']) || option || w.parse::<f64>().is_ok();
        if keep {
            out.push(w);
        } else if out.last() != Some(&"…") {
            out.push("…");
        }
    }
    out.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(t: &str) -> String {
        hide_as(t, true, "/Users/robin/Library/Application Support/Analyzer", "/Users/robin")
    }

    #[test]
    fn names_of_tracks_folders_and_the_user_are_hidden() {
        for (line, want) in [
            ("GET /api/tracks took 6.1 s (200)", "GET /api/tracks took 6.1 s (200)"),
            ("this log: /Users/robin/Library/Application Support/Analyzer/logs/web.log", "this log: <data folder>/logs/web.log"),
            ("Couldn't read /Users/robin/Music/Sets/Ann (Live) - Secret Song (Original Mix).mp3: No such file (os error 2)",
             "Couldn't read ~/…/<file>.mp3: No such file (os error 2)"),
            ("looking at /Volumes/Gigs/New took 12 s", "looking at /Volumes/… took 12 s"),
            (r"Z:\DJ Music\Ann - Secret.flac took 9 s", r"Z:\…/<file>.flac took 9 s"),
            (r"open \\nas\music\Ann (os error 53)", r"open \\… (os error 53)"),
            ("[5/40] Ann - Secret Song.wav  126.0  -  Red", "[5/40] <track>  126.0  -  Red"),
            ("[5/40] Ann - Secret Song  126 BPM  House", "[5/40] <track>  126 BPM  House"),
            ("2026-12-23 16:26:45  debug: job scan: [4/5  ~0:00 left] Ann & Bo - Velvet Turbine (Original   124.0   -  Red (0.90)     House",
             "2026-12-23 16:26:45  debug: job scan: [4/5  ~0:00 left] <track>   124.0   -  Red (0.90)     House"),
            ("[3/5] Glass: Part 2 [Extended]: couldn't be read", "[3/5] <track>"),
            ("Skipped Ann – Secret Song, no file", "(a line with a name)"),
            ("Playlist \"Friday Night\": 12 tracks", "Playlist \"…\": 12 tracks"),
            ("Traktor's library /Users/robin/Documents/collection.nml: 518 tracks (518 on /Volumes/My Disk)",
             "Traktor's library ~/…/<file>.nml: 518 tracks (518 on /Volumes/…)"),
            ("web page on http://127.0.0.1:8766/  (Ctrl-C to stop)", "web page on http://127.0.0.1:8766/  (Ctrl-C to stop)"),
            ("Run `dj-track-analyzer setup` to download it.", "Run `dj-track-analyzer setup` to download it."),
            ("Job started: dj-track-analyzer sync --playlist Friday Night --limit 5", "Job started: dj-track-analyzer sync --playlist … --limit 5"),
            ("Robin's Mac answered", "<you>'s Mac answered"),
            (r#"File "/Users/robin/x/y.py", line 3"#, r#"File "…", line 3"#),
        ] {
            assert_eq!(h(line), want);
        }
        // the log's own lines keep the page's steps, which are quoted
        let step = "2026-12-23 16:26:45  slow: \"Checking stem files\" took 12 s";
        assert_eq!(hide_as(step, false, "/x/data", "/Users/robin"), step);
        let all = h("a /Users/robin/Music/One.mp3 and /Users/robin/Music/Two.mp3 b");
        assert!(!all.contains("One") && !all.contains("Two") && all.ends_with(" b"), "{all}");
    }

    #[test]
    fn a_report_keeps_the_end() {
        assert_eq!(tail("a\nb\nc\n", 2), "(1 lines before)\nb\nc");
        assert_eq!(tail("a\nb", 9), "a\nb");
        let long = format!("start\n{}\nend", "x".repeat(PART_CHARS));
        assert_eq!(tail(&long, 9), "(2 lines before)\nend");
    }
}
