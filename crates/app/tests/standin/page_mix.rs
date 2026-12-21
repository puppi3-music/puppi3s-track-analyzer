//! The Mixes tab's standalone pieces on the page: the mix job's ticks, the recording a saved mix plays, and a piece
//! cut out of it (tests/test_standalone.py's page tests ported, docs/RUST-tests.md; the measuring is part f).

use crate::common;
use common::*;
use std::path::{Path, PathBuf};

/// A folder of saved analyses the page lists (`web --logs`), and the page on it.
fn page(lib: &Lib) -> (PathBuf, Web) {
    let logs = lib.tmp.0.join("logs");
    std::fs::create_dir_all(&logs).unwrap();
    let web = lib.web_with(&["--logs", logs.to_str().unwrap()], &[]);
    (logs, web)
}

fn saved(logs: &Path, name: &str, v: Json) {
    std::fs::write(logs.join(name), store::pyjson::dumps(&v)).unwrap();
}

fn mix(file: &Path, extra: Vec<(&str, Json)>) -> Json {
    let mut o = vec![("type".to_string(), Json::Str("dj_mix".into())), ("file".to_string(), Json::Str(file.display().to_string()))];
    o.extend(extra.into_iter().map(|(k, v)| (k.to_string(), v)));
    Json::Object(o)
}

/// A mono 16-bit WAV of a constant level.
fn write_wav(path: &Path, seconds: usize, rate: u32, level: f64) {
    let n = seconds * rate as usize;
    let mut b = b"RIFF".to_vec();
    b.extend((36 + 2 * n as u32).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend(1u16.to_le_bytes()); // PCM
    b.extend(1u16.to_le_bytes());
    b.extend(rate.to_le_bytes());
    b.extend((rate * 2).to_le_bytes());
    b.extend(2u16.to_le_bytes());
    b.extend(16u16.to_le_bytes());
    b.extend(b"data");
    b.extend((2 * n as u32).to_le_bytes());
    let v = (level * 32767.0) as i16;
    for _ in 0..n {
        b.extend(v.to_le_bytes());
    }
    std::fs::write(path, b).unwrap();
}

/// A WAV's length in seconds, from its fmt and data chunks.
fn wav_seconds(path: &Path) -> f64 {
    let b = std::fs::read(path).unwrap();
    let (mut i, mut rate_bytes, mut data) = (12, 0u32, 0u32);
    while i + 8 <= b.len() {
        let size = u32::from_le_bytes(b[i + 4..i + 8].try_into().unwrap());
        match &b[i..i + 4] {
            b"fmt " => rate_bytes = u32::from_le_bytes(b[i + 16..i + 20].try_into().unwrap()),
            b"data" => data = size,
            _ => {}
        }
        i += 8 + size as usize + size as usize % 2;
    }
    data as f64 / rate_bytes as f64
}

#[test]
fn mix_job_passes_the_standalone_ticks() {
    let lib = library();
    let web = lib.web();
    let f = lib.tmp.0.join("mix.wav");
    std::fs::write(&f, b"").unwrap();
    let args = |extra: Vec<(&str, Json)>| -> String {
        let mut o = vec![("file".to_string(), Json::Str(f.display().to_string())), ("tracklist".to_string(), Json::Bool(true))];
        for (k, v) in extra {
            o.retain(|x| x.0 != k);
            o.push((k.to_string(), v));
        }
        str_of(at(&job(&web, "analyze_mix", Json::Object(o), false), "command")).to_string()
    };
    let (t, no, clean) = (Json::Bool(true), Json::Bool(false), Json::Str("clean".into()));
    let base = args(vec![]);
    assert!(!base.contains("--no-standalone") && !base.contains("--standalone-separate"), "{base}");
    assert!(args(vec![("standalone", no.clone())]).contains("--no-standalone"));
    assert!(args(vec![("standalone_separate", t.clone())]).contains("--standalone-separate"));
    assert!(!args(vec![("standalone", no.clone()), ("standalone_separate", t.clone())]).contains("--standalone-separate"));
    assert!(!args(vec![("tracklist", no.clone()), ("standalone", no.clone())]).contains("--no-standalone"));
    assert!(!base.contains("--standalone-style")); // blend: the CLI's default
    assert!(!args(vec![("standalone_style", Json::Str("blend".into()))]).contains("--standalone-style"));
    assert!(args(vec![("standalone_style", clean.clone())]).contains("--standalone-style clean"));
    assert!(!args(vec![("standalone", no), ("standalone_style", clean)]).contains("--standalone-style"));
}

#[test]
fn preview_plays_only_the_recording_a_saved_mix_names() {
    let lib = library();
    let (logs, web) = page(&lib);
    let rec = logs.join("Recording_2026-10-27_14h57m24s.wav");
    std::fs::write(&rec, b"RIFF").unwrap();
    saved(&logs, "mix.json", mix(&rec, vec![]));
    saved(&logs, "other.json", Json::Object(vec![("type".into(), Json::Str("track".into())),
                                                  ("file".into(), Json::Str(rec.display().to_string()))]));
    let audio = |id: &str| web.request("GET", &format!("/api/mix-audio?id={}", qs(id)), None);
    assert_eq!(audio("0/mix.json"), (200, "RIFF".to_string()));
    for (id, why) in [("0/other.json", "not a mix"), ("0/../mix.json", "unknown file")] {
        let (st, b) = audio(id);
        assert!(st >= 400 && b.contains(why), "{id}: {st} {b}");
    }
    std::fs::remove_file(&rec).unwrap();
    let (st, b) = audio("0/mix.json");
    assert!(st >= 400 && b.contains("Reanalyse"), "{st} {b}");
}

/// Export: the run moved by whole bars, a WAV in '<recording> pieces/' with the title as file name and tags; a piece
/// shorter than 8 bars is refused; Show only finds files in that folder.
#[test]
fn export_cuts_the_piece_as_adjusted_with_tags() {
    if std::process::Command::new("ffmpeg").arg("-version").output().is_err() {
        eprintln!("skipped: no ffmpeg");
        return;
    }
    let lib = library();
    let (logs, web) = page(&lib);
    let rec = logs.join("Recording.wav");
    write_wav(&rec, 120, 8000, 0.1);
    let bars = Json::List((0..40).map(|i| Json::List(vec![Json::Float(10.0 + 2.0 * i as f64), Json::Float(0.0), Json::Float(0.0)])).collect());
    let run = Json::Object(vec![("bars".into(), Json::Int(16)), ("from".into(), Json::Str("0:20".into())), ("to".into(), Json::Str("0:52".into()))]);
    let change = Json::Object(vec![("at".into(), Json::Str("1:00".into())), ("bars".into(), bars), ("run".into(), run)]);
    let standalone = Json::Object(vec![("changes".into(), Json::List(vec![change]))]);
    saved(&logs, "mix.json", mix(&rec, vec![("standalone", standalone)]));
    let export = |lead: i64, tail: i64| web.post("/api/standalone/export", &body(vec![
        ("id", Json::Str("0/mix.json".into())), ("at", Json::Str("1:00".into())), ("lead", Json::Int(lead)), ("tail", Json::Int(tail)),
        ("fade", Json::Bool(false)), ("title", Json::Str("A / B (Edit)".into())), ("credits", Json::Str("Originals:\n• A".into()))]));
    let (st, d) = export(4, 8);
    assert_eq!(st, 200, "{}", store::pyjson::dumps(&d));
    let out = logs.join("Recording pieces").join("A _ B (Edit).wav");
    assert_eq!(str_of(at(&d, "saved")), out.to_str().unwrap());
    assert_eq!((str_of(at(&d, "from")), str_of(at(&d, "to")), int(at(&d, "bars"))), ("0:12", "1:08", 28));
    assert!((wav_seconds(&out) - 56.0).abs() < 0.01, "{}", wav_seconds(&out));
    let bytes = std::fs::read(&out).unwrap();
    assert!(bytes.windows(12).any(|w| w == b"A / B (Edit)")); // the title tag
    // the run as piece_bounds moves it: 8 bars earlier, 4 bars shorter at the end
    let (st, d) = export(8, -4);
    assert_eq!(st, 200, "{}", store::pyjson::dumps(&d));
    assert_eq!((str_of(at(&d, "from")), str_of(at(&d, "to"))), ("0:04", "0:44"));
    let (st, d) = export(0, -9);
    assert!(st >= 400 && store::pyjson::dumps(&d).contains("8 bars"), "{st}");
    let (st, d) = web.post("/api/standalone/reveal", &body(vec![("id", Json::Str("0/mix.json".into())), ("file", Json::Str("../mix.json".into()))]));
    assert!(st >= 400 && store::pyjson::dumps(&d).contains("isn't exported"), "{st}");
}

/// The Mixes list's strips (docs/UX.md A8): each segment's hype and colour, from the tracks as the library has them now;
/// and each mix's tracks, for the search.
#[test]
fn the_list_has_each_mixs_strip() {
    let lib = library();
    let logs = lib.tmp.0.join("logs");
    std::fs::create_dir_all(&logs).unwrap();
    lib.scan();
    let con = open_db(lib.data.join("collection.db"));
    let paths: Vec<String> = con.prepare("SELECT path FROM tracks ORDER BY path LIMIT 2").unwrap()
        .query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
    assert_eq!(paths.len(), 2);
    let names = [("Ann".to_string(), "Rain".to_string()), ("Bo".to_string(), "Snow".to_string())];
    for (i, (a, t)) in names.iter().enumerate() {
        con.execute("UPDATE tracks SET hype = ?1, color = 'Blue', artist = ?2, title = ?3 WHERE path = ?4",
                    rusqlite::params![[4, 8][i], a, t, paths[i]]).unwrap();
    }
    drop(con);
    // the first one coloured Orange in Traktor since the scan
    let nml = std::fs::read_to_string(&lib.nml).unwrap();
    std::fs::write(&lib.nml, nml.replacen("<INFO ", "<INFO COLOR=\"2\" ", 1)).unwrap();
    let track = |n: usize, start: &str, (a, t): &(String, String)| format!(r#"{{"n": {n}, "start": "{start}", "artist": "{}", "title": "{t}"}}"#, a.to_uppercase());
    let timeline = r#""timeline": [{"start": "0:00", "end": "2:00", "lufs": -9.04}, {"start": "2:00", "end": "4:00", "lufs": -8}, {"start": "4:00", "end": "1:05:30", "lufs": null}]"#;
    let save = |name: &str, rest: &str| std::fs::write(logs.join(name), format!(r#"{{"type": "dj_mix", "file": "x.wav"{rest}}}"#)).unwrap();
    // the first track to 3:00 (the second starts at 2:45, 15 s of blend lag), so 2:00-4:00 is half and half (the first
    // counts); then the second, with the model's Blue, and from 5:00 one the library doesn't have
    save("a.json", &format!(r#", {timeline}, "tracklist": {{"keylock": {{"blend_lag_seconds": 15}}, "tracks": [{}, {}, {{"n": 3, "start": "4:45", "title": "Unknown"}}]}}"#,
                            track(1, "0:00", &names[0]), track(2, "2:45", &names[1])));
    save("b.json", &format!(", {timeline}"));
    save("c.json", "");
    save("d.json", r#", "timeline": [{"start": 3}]"#); // hand-edited: the list still opens
    save("e.json", r#", "tracklist": {"tracks": [{"n": 1, "title": 5}, 7]}"#);
    let web = lib.web_with(&["--logs", logs.to_str().unwrap()], &[]);
    let l = web.get("/api/saved");
    let field = |n: &str, key: &str| {
        let f = list(at(&l, "files")).iter().find(|f| str_of(at(f, "name")) == n).unwrap();
        let Json::Object(o) = f else { panic!() };
        o.iter().find(|(k, _)| k == key).map_or("none".into(), |(_, v)| store::pyjson::dumps(v))
    };
    let strip = |n: &str| field(n, "strip");
    assert_eq!(field("a.json", "tracks"), r#"[{"n": 1, "start": "0:00", "title": "Rain", "artist": "ANN"}, {"n": 2, "start": "2:45", "title": "Snow", "artist": "BO"}, {"n": 3, "start": "4:45", "title": "Unknown", "artist": null}]"#);
    assert_eq!((field("b.json", "tracks"), field("e.json", "tracks")), ("none".to_string(), "[]".to_string()));
    assert_eq!(strip("a.json"), r#"{"at": [0, 120, 240], "end": 3930, "hype": [4.0, 6.0, 8.0], "colour": [2, 2, -5]}"#);
    assert_eq!(strip("b.json"), r#"{"at": [0, 120, 240], "end": 3930, "lufs": [-9.0, -8.0, null]}"#);
    assert_eq!((strip("c.json"), strip("d.json")), ("none".to_string(), "none".to_string()));
}

#[test]
fn peaks_of_mixes_analysed_before_they_were_measured() {
    let lib = library();
    let (logs, web) = page(&lib);
    let (loud, quiet) = (logs.join("loud.wav"), logs.join("quiet.wav"));
    write_wav(&loud, 2, 44100, 1.0);
    write_wav(&quiet, 2, 44100, 0.5);
    let loudness = || ("loudness", Json::Object(vec![("integrated_lufs".into(), Json::Float(-9.0))]));
    saved(&logs, "a.json", mix(&loud, vec![loudness(), ("note", Json::Str("é".into()))]));
    saved(&logs, "b.json", mix(&quiet, vec![]));
    saved(&logs, "track.json", Json::Object(vec![("type".into(), Json::Str("track".into())), ("file".into(), Json::Str(loud.display().to_string()))]));
    let long_ago = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
    std::fs::File::options().write(true).open(logs.join("a.json")).unwrap().set_modified(long_ago).unwrap();
    let dir = logs.to_str().unwrap().to_string();
    let read = |f: &str| store::pyjson::loads(&std::fs::read_to_string(logs.join(f)).unwrap()).unwrap();
    let listed = || list(at(&web.get("/api/saved"), "files")).iter().filter_map(|f| get(f, "peak").cloned()).collect::<Vec<_>>();
    assert_eq!(listed(), [Json::Bool(false), Json::Bool(false)]);

    let dry = lib.run(&["mixes", "--peaks", "--dry-run", "--logs", &dir]);
    assert!(dry.both().contains("Measured 2 mixes (dry run: nothing saved)"), "{}", dry.both());
    assert!(get(&read("a.json"), "peak").is_none());

    // the page's job: the folder it lists
    let j = job(&web, "mix_peaks", Json::Object(vec![]), false);
    assert_eq!(at(&j, "error"), &Json::Null, "{j:?}");
    let a = read("a.json");
    let peak = at(&a, "peak");
    assert!(num(at(peak, "db")).abs() < 0.05 && list(at(peak, "clipping")).len() == 1, "{peak:?}");
    assert_eq!(num(at(&list(at(peak, "clipping"))[0], "ms")), 2000.0);
    assert_eq!(str_of(at(&a, "note")), "é");
    let Json::Object(keys) = &a else { panic!() };
    assert_eq!(keys.iter().map(|k| k.0.as_str()).collect::<Vec<_>>(), ["type", "file", "loudness", "peak", "note"]);
    assert_eq!(std::fs::metadata(logs.join("a.json")).unwrap().modified().unwrap(), long_ago, "still listed by when it was analysed");
    let b = read("b.json");
    assert!((num(at(at(&b, "peak"), "db")) + 6.0).abs() < 0.05 && list(at(at(&b, "peak"), "clipping")).is_empty(), "{b:?}");
    assert!(get(&read("track.json"), "peak").is_none());
    assert_eq!(listed(), [Json::Bool(true), Json::Bool(true)]);

    // measured: nothing to do; a recording that's gone, and one that isn't audio
    assert_eq!(num(at(peak, "at_limit")), 1.0);
    assert!(lib.run(&["mixes", "--peaks", "--logs", &dir]).both().contains("already measured"));
    std::fs::remove_file(&quiet).unwrap();
    let again = lib.run(&["mixes", "--peaks", "--again", "--logs", &dir]).both();
    assert!(again.contains("Measured 1 mix.") && again.contains("1 recording wasn't found, e.g. "), "{again}");
    std::fs::write(&loud, b"not audio").unwrap();
    let none = lib.run(&["mixes", "--peaks", "--again", "--logs", &dir]);
    assert!(none.code != 0 && none.both().contains("1 couldn't be measured"), "{}", none.both());
    assert_eq!(read("a.json"), a, "what it had stays");
}

/// A stereo 16-bit WAV: silence, a 1 kHz tone, silence (seconds each).
fn write_tone(path: &Path, parts: (f64, f64, f64), level: f64) {
    let sound = |t: f64| if t >= parts.0 && t < parts.0 + parts.1 { level * (t * 1000.0 * std::f64::consts::TAU).sin() } else { 0.0 };
    write_sound(path, parts.0 + parts.1 + parts.2, sound);
}

/// `sound`: -1 to 1 at a second.
fn write_sound(path: &Path, seconds: f64, sound: impl Fn(f64) -> f64) {
    let rate = 44100.0;
    let total = (seconds * rate) as usize;
    let mut b = b"RIFF".to_vec();
    b.extend((36 + 4 * total as u32).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    for x in [1u16, 2] {
        b.extend(x.to_le_bytes());
    }
    b.extend(44100u32.to_le_bytes());
    b.extend((44100u32 * 4).to_le_bytes());
    for x in [4u16, 16] {
        b.extend(x.to_le_bytes());
    }
    b.extend(b"data");
    b.extend((4 * total as u32).to_le_bytes());
    for i in 0..total {
        let v = (sound(i as f64 / rate) * 32767.0) as i16;
        b.extend([v, v].iter().flat_map(|x| x.to_le_bytes()));
    }
    std::fs::write(path, b).unwrap();
}

fn copies(web: &Web, id: &str) -> Vec<(String, bool, Json)> {
    list(at(at(&web.get(&format!("/api/saved-file?id={}", qs(id))), "copies"), "files")).iter()
        .map(|f| (Path::new(str_of(at(f, "file"))).file_name().unwrap().to_string_lossy().into_owned(), at(f, "chosen").truthy(), at(f, "lufs").clone())).collect()
}

#[test]
fn a_mix_s_transcoded_files_found_chosen_and_measured() {
    let lib = library();
    let (logs, web) = page(&lib);
    let dir = lib.tmp.0.join("rec");
    std::fs::create_dir_all(dir.join("else")).unwrap();
    let f = |n: &str| dir.join(n);
    for (n, level) in [("a.wav", 0.9), ("b.wav", 0.9), ("else/x.flac", 0.2)] {
        write_tone(&f(n), (0.0, 5.0, 0.0), level);
    }
    write_tone(&f("a.flac"), (0.0, 5.0, 0.0), 0.4); // named so: FFmpeg goes by what's in it
    write_tone(&f("a.mp3"), (0.0, 5.0, 0.0), 0.2);
    saved(&logs, "a.json", mix(&f("a.wav"), vec![]));
    saved(&logs, "b.json", mix(&f("b.wav"), vec![]));
    let missing = || { let r = web.get("/api/saved"); list(at(&r, "files")).iter().map(|x| (str_of(at(x, "name")).to_string(), at(x, "peak") == &Json::Bool(false), int(at(x, "unmeasured")))).collect::<std::collections::BTreeSet<_>>() };
    assert_eq!(missing().into_iter().collect::<Vec<_>>(), [("a.json".to_string(), true, 2), ("b.json".to_string(), true, 0)]);

    // just one mix: its recording and both its files
    let ids = |l: &[&str]| Json::Object(vec![("ids".into(), Json::List(l.iter().map(|x| Json::Str(x.to_string())).collect()))]);
    let j = job(&web, "mix_peaks", ids(&["0/a.json"]), false);
    assert_eq!(at(&j, "error"), &Json::Null, "{j:?}");
    assert_eq!(missing().into_iter().collect::<Vec<_>>(), [("a.json".to_string(), false, 0), ("b.json".to_string(), true, 0)]);
    let got = copies(&web, "0/a.json");
    assert_eq!(got.iter().map(|x| (x.0.as_str(), x.1)).collect::<Vec<_>>(), [("a.flac", false), ("a.mp3", false)]);
    assert!((num(&got[0].2) - num(&got[1].2) - 6.0).abs() < 0.11, "{got:?}");

    // choosing one, with "Fill in" the rest; a file that changed is measured again; taking one off
    let ask = |v: Vec<(&str, Json)>| web.post("/api/mix-copies", &body(v));
    let st = |x: &str| Json::Str(x.into());
    let path = |n: &str| Json::Str(f(n).display().to_string());
    assert_eq!(ask(vec![("id", st("0/b.json")), ("do", st("choose")), ("path", path("else/x.flac"))]).0, 200);
    for (bad, why) in [("b.wav", "the recording itself"), ("nope.flac", "No such file")] {
        let (code, r) = ask(vec![("id", st("0/b.json")), ("do", st("choose")), ("path", path(bad))]);
        assert!(code == 400 && str_of(at(&r, "error")).contains(why), "{r:?}");
    }
    assert_eq!(missing().into_iter().collect::<Vec<_>>(), [("a.json".to_string(), false, 0), ("b.json".to_string(), true, 1)]);
    write_tone(&f("a.mp3"), (0.0, 6.0, 0.0), 0.4);
    assert_eq!(copies(&web, "0/a.json")[1].2, Json::Null);
    assert_eq!(at(&job(&web, "mix_peaks", Json::Object(vec![]), false), "error"), &Json::Null);
    assert!(missing().iter().all(|x| !x.1 && x.2 == 0));
    assert!(copies(&web, "0/b.json")[0].1 && copies(&web, "0/a.json")[1].2 == copies(&web, "0/a.json")[0].2);
    for (id, n) in [("0/a.json", "a.flac"), ("0/b.json", "else/x.flac")] {
        assert_eq!(ask(vec![("id", st(id)), ("do", st("forget")), ("file", path(n))]).0, 200);
        assert!(f(n).is_file());
    }
    assert_eq!((copies(&web, "0/a.json").len(), copies(&web, "0/b.json").len()), (1, 0));
    assert_eq!(ask(vec![("id", st("0/a.json")), ("do", st("choose")), ("path", path("a.flac"))]).0, 200);
    assert!(!copies(&web, "0/a.json")[0].1, "found by its name again");
}

#[test]
fn transcoding_a_mix() {
    if std::process::Command::new("ffmpeg").arg("-version").output().is_err() {
        eprintln!("skipped: no ffmpeg");
        return;
    }
    let lib = library();
    let (logs, web) = page(&lib);
    let dir = lib.tmp.0.join("rec");
    let other = lib.tmp.0.join("other");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(&other).unwrap();
    let f = |n: &str| dir.join(n);
    write_tone(&f("a.wav"), (2.0, 10.0, 1.0), 0.9);
    let before = std::fs::read(f("a.wav")).unwrap();
    saved(&logs, "a.json", mix(&f("a.wav"), vec![]));
    let d = logs.to_str().unwrap().to_string();
    let opts = |formats: &str, more: Vec<(&str, Json)>| {
        let mut o = vec![("ids".to_string(), Json::List(vec![Json::Str("0/a.json".into())])), ("formats".to_string(), Json::Str(formats.into()))];
        o.extend(more.into_iter().map(|(k, v)| (k.to_string(), v)));
        Json::Object(o)
    };
    let names = |d: &Path| { let mut v: Vec<String> = std::fs::read_dir(d).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect(); v.sort(); v };

    let dry = lib.run(&["mixes", "--transcode", "flac,mp3", "--mix", "a", "--dry-run", "--logs", &d]);
    assert!(dry.code == 0 && dry.both().contains("Would write"), "{}", dry.both());
    assert_eq!(names(&dir), ["a.wav"]);

    // all three beside the recording, the WAV under another name; the silence gone, at -14 LUFS, measured
    let j = job(&web, "mix_transcode", opts("wav,flac,mp3", vec![]), false);
    assert_eq!(at(&j, "error"), &Json::Null, "{j:?}");
    assert_eq!(list(at(at(&j, "result"), "made")).len(), 3);
    assert_eq!(names(&dir), ["a transcoded.wav", "a.flac", "a.mp3", "a.wav"]);
    let got = copies(&web, "0/a.json");
    assert!(got.len() == 3 && got.iter().all(|x| !x.1 && (num(&x.2) + 14.0).abs() < 0.15), "{got:?}");
    assert!((wav_seconds(&f("a transcoded.wav")) - 10.0).abs() < 0.05);
    // a 16-bit recording: 16-bit files (24-bit FLACs came out bigger than the recording)
    let wav = std::fs::read(f("a transcoded.wav")).unwrap();
    let fmt = wav.windows(4).position(|w| w == b"fmt ").unwrap();
    assert_eq!(u16::from_le_bytes([wav[fmt + 22], wav[fmt + 23]]), 16);
    let fl = std::fs::read(f("a.flac")).unwrap(); // STREAMINFO, the first block
    assert_eq!((((fl[20] & 1) << 4) | (fl[21] >> 4)) + 1, 16);

    // again: what's there stays unless asked
    let flac = std::fs::read(f("a.flac")).unwrap();
    let j = job(&web, "mix_transcode", opts("flac", vec![("lufs", Json::Int(-20))]), false);
    assert!(str_of(at(&j, "error")).contains("already there"), "{j:?}");
    assert_eq!(std::fs::read(f("a.flac")).unwrap(), flac);
    let j = job(&web, "mix_transcode", opts("flac", vec![("lufs", Json::Int(-20)), ("no_trim", Json::Bool(true)), ("replace", Json::Bool(true))]), false);
    assert_eq!(at(&j, "error"), &Json::Null, "{j:?}");
    assert!((num(&copies(&web, "0/a.json")[1].2) + 20.0).abs() < 0.15);

    // another folder: chosen; never over a recording that was analysed
    let j = job(&web, "mix_transcode", opts("mp3", vec![("to", Json::Str(other.display().to_string()))]), false);
    assert_eq!(at(&j, "error"), &Json::Null, "{j:?}");
    assert_eq!(copies(&web, "0/a.json").iter().filter(|x| x.1).count(), 1);
    saved(&logs, "b.json", mix(&f("a.flac"), vec![]));
    let j = job(&web, "mix_transcode", opts("flac", vec![("replace", Json::Bool(true))]), false);
    assert!(str_of(at(&j, "error")).contains("isn't replaced"), "{j:?}");

    // wrong options, what there would be, and FFmpeg failing: nothing half done
    for (o, why) in [(opts("", vec![]), "Tick"), (opts("flac", vec![("lufs", Json::Str("x".into()))]), "LUFS")] {
        let (code, r) = web.post("/api/jobs/start", &body(vec![("action", Json::Str("mix_transcode".into())), ("options", o)]));
        assert!(code == 400 && str_of(at(&r, "error")).contains(why), "{r:?}");
    }
    let (_, p) = web.post("/api/mix-copies", &body(vec![("id", Json::Str("0/a.json".into())), ("do", Json::Str("plan".into())), ("formats", Json::Str("flac,mp3".into())), ("folder", Json::Str(other.display().to_string()))]));
    assert_eq!(list(at(&p, "files")).iter().map(|x| (str_of(at(x, "name")), at(x, "exists").truthy())).collect::<Vec<_>>(), [("a.flac", false), ("a.mp3", true)]);
    assert_eq!(std::fs::read(f("a.wav")).unwrap(), before);

    // an MP3 comes out with higher peaks than what it's made of: what would lower it, and made again with that
    write_sound(&f("a.wav"), 12.0, |t| {
        let notes: f64 = [110.0, 311.1, 587.3, 1318.5, 3322.0, 7902.0].iter().map(|hz| (hz * t * std::f64::consts::TAU + hz).sin()).sum();
        (notes * 0.67).clamp(-0.5, 0.5) * if t % 1.0 < 0.06 { 1.0 } else { 0.1 }
    });
    let hot = lib.tmp.0.join("hot");
    let to = hot.display().to_string();
    let mp3 = || list(at(at(&web.get(&format!("/api/saved-file?id={}", qs("0/a.json"))), "copies"), "files")).iter()
        .find(|x| Path::new(str_of(at(x, "file"))).ends_with("hot/a.mp3")).expect("the MP3").clone();
    let first = vec![("to", Json::Str(to)), ("lufs", Json::Int(-10)), ("bitrate", Json::Int(128))];
    let j = job(&web, "mix_transcode", opts("flac,mp3", first), false);
    assert_eq!(list(at(at(&j, "result"), "over")).len(), 1, "{j:?}");
    let was = mp3();
    let Json::Object(again) = at(&was, "again").clone() else { panic!("{was:?}") };
    assert!(num(at(&was, "true_db")) > -1.0 && num(at(at(&was, "again"), "mp3_ceiling")) < -1.0 && num(at(at(&was, "again"), "mp3_lufs")) == -10.0, "{was:?}");
    let flac = std::fs::read(hot.join("a.flac")).unwrap();
    let again = again.into_iter().chain([("ids".to_string(), Json::List(vec![Json::Str("0/a.json".into())]))]).collect();
    let j = job(&web, "mix_transcode", Json::Object(again), false);
    let lines = |j: &Json| list(at(j, "lines")).iter().map(|x| format!("{x:?}\n")).collect::<String>();
    assert!(lines(&j).contains("as measured before") && !lines(&j).contains("Measuring its loudness"), "{j:?}");
    assert!(list(at(at(&j, "result"), "over")).is_empty(), "{j:?}");
    let now = mp3();
    assert!(num(at(&now, "true_db")) <= -1.0 && at(&now, "again") == &Json::Null, "{now:?}");
    assert_eq!(std::fs::read(hot.join("a.flac")).unwrap(), flac);
    // what was measured before makes the same file; another loudness, or a recording that changed, is measured anew
    let o = |lufs: i64| opts("flac", vec![("to", Json::Str(hot.display().to_string())), ("lufs", Json::Int(lufs)), ("replace", Json::Bool(true))]);
    let j = job(&web, "mix_transcode", o(-10), false);
    assert!(lines(&j).contains("as measured before"), "{j:?}");
    assert_eq!(std::fs::read(hot.join("a.flac")).unwrap(), flac);
    assert!(lines(&job(&web, "mix_transcode", o(-11), false)).contains("Measuring its loudness"));
    write_tone(&f("a.wav"), (2.0, 9.0, 1.0), 0.8);
    assert!(lines(&job(&web, "mix_transcode", o(-11), false)).contains("Measuring its loudness"));
    assert_eq!(names(&hot), ["a.flac", "a.mp3"]);

    std::fs::write(f("a.wav"), b"not audio").unwrap();
    let j = job(&web, "mix_transcode", opts("flac", vec![("to", Json::Str(other.display().to_string()))]), false);
    assert!(at(&j, "error").truthy());
    assert_eq!(names(&other), ["a.mp3"]);
}

/// `--recording`: a recording transcoded before it's analysed, by its name in the Recordings folder (the one Analyse a mix… lists,
/// not a copy beside it) or its path; its files then belong to the mix once it's analysed.
#[test]
fn transcoding_a_recording_not_analysed_yet() {
    if std::process::Command::new("ffmpeg").arg("-version").output().is_err() {
        eprintln!("skipped: no ffmpeg");
        return;
    }
    let lib = library();
    let (logs, web) = page(&lib);
    let d = logs.to_str().unwrap().to_string();
    let dir = lib.recording.parent().unwrap().to_path_buf();
    let f = |n: &str| dir.join(n);
    write_tone(&f("set.wav"), (2.0, 10.0, 1.0), 0.9);
    let before = std::fs::read(f("set.wav")).unwrap();
    std::fs::write(f("set.flac"), b"not audio").unwrap(); // made of it before: never taken for the recording
    let run = |a: &[&str]| {
        let mut v = vec!["mixes"];
        v.extend_from_slice(a);
        v.extend(["--logs", d.as_str()]);
        lib.run(&v)
    };

    let gone = f("gone.wav").display().to_string();
    for (a, why) in [(vec!["--transcode", "mp3", "--mix", "set"], "No saved mix is called set. Not analysed yet? Name it with --recording"),
                     (vec!["--peaks", "--recording", "set"], "--recording goes with --transcode"),
                     (vec!["--transcode", "mp3", "--recording", "nothing"], "No recording is called nothing in"),
                     (vec!["--transcode", "mp3", "--recording", &gone], "No such file")] {
        let r = run(&a);
        assert!(r.code != 0 && r.both().contains(why), "{a:?}: {}", r.both());
    }
    let dry = run(&["--transcode", "mp3", "--recording", "set", "--dry-run"]);
    assert!(dry.code == 0 && dry.both().contains("Would write") && dry.both().contains("set.mp3"), "{}", dry.both());
    assert!(!f("set.mp3").exists());

    // by its name: the WAV, not the FLAC beside it (which isn't audio: FFmpeg would stop)
    let r = run(&["--transcode", "mp3", "--recording", "set"]);
    assert_eq!(r.code, 0, "{}", r.both());
    assert!(f("set.mp3").is_file());
    assert_eq!(std::fs::read(f("set.flac")).unwrap(), b"not audio");
    // by its path, somewhere else
    let other = lib.tmp.0.join("other");
    let r = run(&["--transcode", "flac", "--recording", &f("set.wav").display().to_string(), "--to", other.to_str().unwrap()]);
    assert_eq!(r.code, 0, "{}", r.both());
    assert!(other.join("set.flac").is_file());

    // analysed now, under its path as the analysis writes it: the files made before are the mix's, the one elsewhere as chosen
    let spelled = if cfg!(unix) { std::fs::canonicalize(f("set.wav")).unwrap() } else { f("set.wav") };
    saved(&logs, "set.json", mix(&spelled, vec![]));
    let got = copies(&web, "0/set.json");
    assert!(got.iter().any(|x| x.0 == "set.mp3" && !x.1 && (num(&x.2) + 14.0).abs() < 0.15), "{got:?}");
    if cfg!(unix) {
        assert!(got.iter().any(|x| x.0 == "set.flac" && x.1), "{got:?}");
    }
    // and --recording of one that's analysed goes under its analysis
    let more = lib.tmp.0.join("more");
    let r = run(&["--transcode", "mp3", "--recording", "set.wav", "--to", more.to_str().unwrap()]);
    assert_eq!(r.code, 0, "{}", r.both());
    assert!(copies(&web, "0/set.json").iter().any(|x| x.0 == "set.mp3" && x.1), "{:?}", copies(&web, "0/set.json"));
    assert_eq!(std::fs::read(f("set.wav")).unwrap(), before);
}

/// Analyse a mix…'s list: not the files transcoded from a recording, and a FLAC made of an MP3 recording doesn't replace it.
#[test]
fn recordings_without_their_transcoded_copies() {
    let lib = library();
    let logs = lib.tmp.0.join("logs");
    std::fs::create_dir_all(&logs).unwrap();
    let dir = lib.recording.parent().unwrap();
    std::fs::remove_file(&lib.recording).unwrap();
    let file = |n: &str| dir.join(n);
    for n in ["new.wav", "new transcoded.wav", "old.mp3", "old.flac", "gone transcoded.wav", "only transcoded.wav", "done transcoded.wav", "done.wav", "for the web.wav"] {
        write_wav(&file(n), 2, 8000, 0.1); // the content decides nothing here
    }
    saved(&logs, "old.json", mix(&file("old.mp3"), vec![]));
    saved(&logs, "gone.json", mix(&file("gone.wav"), vec![]));
    saved(&logs, "done transcoded.json", mix(&file("done transcoded.wav"), vec![])); // analysed as if it were a mix: Reanalyse finds it
    let web = lib.web_with(&["--logs", logs.to_str().unwrap()], &[("TRACK_ANALYZER_MIX_THRESHOLD", std::ffi::OsStr::new("1"))]);
    let (st, _) = web.post("/api/mix-copies", &body(vec![("id", Json::Str("0/old.json".into())), ("do", Json::Str("choose".into())),
                                                         ("path", Json::Str(file("for the web.wav").display().to_string()))]));
    assert_eq!(st, 200);
    let l = web.get("/api/recordings");
    let mut got: Vec<(String, usize)> = list(at(&l, "recordings")).iter().map(|r| (str_of(at(r, "name")).to_string(), list(at(r, "saved")).len())).collect();
    got.sort();
    let want = [("done transcoded.wav", 1), ("done.wav", 0), ("new.wav", 0), ("old.mp3", 1), ("only transcoded.wav", 0)];
    assert_eq!(got, want.map(|(n, k)| (n.to_string(), k)));
}

/// Analyse a mix… lists both DJ apps' recordings, whichever app is chosen: Rekordbox's RecordSaveDirectory too, its folder
/// first once Rekordbox is chosen (a dropped mix kept goes into the first one).
#[test]
fn recordings_of_both_dj_apps() {
    let lib = library();
    let rb_rec = lib.tmp.0.join("rb mixes").join("rb set.wav");
    std::fs::create_dir_all(rb_rec.parent().unwrap()).unwrap();
    write_wav(&rb_rec, 2, 8000, 0.1);
    write_wav(&lib.recording, 2, 8000, 0.1);
    lib.rb_settings(&[("RecordSaveDirectory", rb_rec.parent().unwrap())]);
    let names = |l: &Json| { let mut v: Vec<String> = list(at(l, "recordings")).iter().map(|r| str_of(at(r, "name")).to_string()).collect(); v.sort(); v };
    let first = |l: &Json| str_of(&list(at(l, "folders"))[0]).to_string();
    let env = [("TRACK_ANALYZER_MIX_THRESHOLD", std::ffi::OsStr::new("0.01"))];
    let tk_name = lib.recording.file_name().unwrap().to_string_lossy().into_owned();
    let l = lib.web_with(&[], &env).get("/api/recordings");
    assert_eq!(names(&l), { let mut v = vec![tk_name.clone(), "rb set.wav".to_string()]; v.sort(); v });
    assert_eq!(first(&l), lib.recording.parent().unwrap().display().to_string());
    let db = lib.master_db(&[], None, &[]);
    lib.choose_rekordbox(&db);
    let l = lib.web_with(&[], &env).get("/api/recordings");
    assert_eq!(names(&l).len(), 2);
    assert_eq!(first(&l), rb_rec.parent().unwrap().display().to_string());
}

/// A dropped mix whose dialog is closed while it's copied over, or before a job takes it: the copy goes.
#[test]
fn a_closed_upload_leaves_no_copy() {
    use std::io::{Read, Write};
    let lib = library();
    let web = lib.web();
    let uploads = lib.data.join("uploads");
    let send = |length: usize| {
        let mut s = std::net::TcpStream::connect(("127.0.0.1", web.port)).unwrap();
        write!(s, "POST /api/mix-upload?name=a.wav HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nX-Track-Analyzer: upload\r\nConnection: close\r\nContent-Length: {length}\r\n\r\n", web.port).unwrap();
        s.write_all(&[7; 1000]).unwrap();
        s
    };
    let wait = |what: &str, ok: &dyn Fn() -> bool| {
        let t = std::time::Instant::now();
        while !ok() {
            assert!(t.elapsed() < std::time::Duration::from_secs(20), "{what}");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    };
    let s = send(1_000_000);
    wait("the upload started", &|| uploads.join("a.wav.part").is_file());
    drop(s);
    wait("a cut-off upload is removed", &|| !uploads.exists());

    let mut answer = String::new();
    send(1000).read_to_string(&mut answer).unwrap();
    assert!(answer.starts_with("HTTP/1.1 200") && uploads.join("a.wav").is_file(), "{answer}");
    let discard = |p: &Path| {
        let (st, d) = web.post("/api/mix-upload/discard", &body(vec![("path", Json::Str(p.display().to_string()))]));
        assert_eq!(st, 200);
        at(&d, "discarded").truthy()
    };
    assert!(!discard(&lib.files[0]) && lib.files[0].is_file(), "only a copy made by dropping");
    assert!(!discard(&uploads.join("..").join("collection.db")));
    assert!(uploads.join("a.wav").is_file() && discard(&uploads.join("a.wav")) && !uploads.exists());
}

/// A mix opens while the DJ app's library can't be read (it's saving it), as the list does.
#[test]
fn a_mix_opens_without_the_dj_app_s_library() {
    let lib = library();
    let (logs, web) = page(&lib);
    lib.scan();
    let track = Json::Object(vec![("n".into(), Json::Int(1)), ("start".into(), Json::Str("0:00".into())), ("path".into(), Json::Str(lib.files[0].display().to_string()))]);
    saved(&logs, "a.json", mix(&logs.join("x.wav"), vec![("tracklist", Json::Object(vec![("tracks".into(), Json::List(vec![track]))]))]));
    std::fs::write(&lib.nml, "<NML half saved").unwrap();
    let (st, b) = web.request("GET", "/api/saved-file?id=0/a.json", None);
    assert!(st == 200 && b.contains("\"library\""), "{st} {b}");
}

/// Preview and export find a recording moved to the DJ app's Recordings folder; one that was dropped on the page says so.
#[test]
fn preview_of_a_moved_or_dropped_recording() {
    let lib = library();
    let (logs, web) = page(&lib);
    let moved = lib.recording.parent().unwrap().join("moved.wav");
    std::fs::write(&moved, b"RIFF").unwrap();
    saved(&logs, "moved.json", mix(&logs.join("moved.wav"), vec![]));
    saved(&logs, "dropped.json", mix(&lib.data.join("uploads").join("dropped.wav"), vec![]));
    let audio = |id: &str| web.request("GET", &format!("/api/mix-audio?id={}", qs(id)), None);
    assert_eq!(audio("0/moved.json"), (200, "RIFF".to_string()));
    let (st, b) = audio("0/dropped.json");
    assert!(st == 400 && b.contains("dropped.wav was dropped on this page") && !b.contains("ValueError"), "{st} {b}");
    let dropped = |id: &str| at(at(&web.get(&format!("/api/saved-file?id={id}")), "copies"), "dropped").truthy();
    assert_eq!((dropped("0/moved.json"), dropped("0/dropped.json")), (false, true));
}

/// A run's output saved as .txt is in the list, so it's measured too; what's around its JSON stays.
#[test]
fn peaks_of_a_mix_saved_as_text() {
    let lib = library();
    let (logs, web) = page(&lib);
    let rec = logs.join("a.wav");
    write_wav(&rec, 2, 44100, 0.5);
    let text = format!("[  1.0s] decoding\n{}\nwrote é\n", store::pyjson::dumps(&mix(&rec, vec![])));
    std::fs::write(logs.join("a.txt"), text).unwrap();
    let peak = || list(at(&web.get("/api/saved"), "files")).iter().map(|f| at(f, "peak").clone()).collect::<Vec<_>>();
    assert_eq!(peak(), [Json::Bool(false)]);
    let j = job(&web, "mix_peaks", Json::Object(vec![("ids".into(), Json::List(vec![Json::Str("0/a.txt".into())]))]), false);
    assert_eq!(at(&j, "error"), &Json::Null, "{j:?}");
    assert_eq!(peak(), [Json::Bool(true)]);
    let after = std::fs::read_to_string(logs.join("a.txt")).unwrap();
    assert!(after.starts_with("[  1.0s] decoding\n") && after.ends_with("\nwrote é\n"), "{after}");
}
