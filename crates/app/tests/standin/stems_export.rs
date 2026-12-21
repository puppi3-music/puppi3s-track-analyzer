//! `stems-export` as the app runs it (stemexport.rs), on the separator's stand-in network (stems_cache.rs's) on the
//! CPU: stems made first where missing, then written; each track's files pass the null test against the track as the
//! app decodes it (a 3 s track shorter than one chunk, a 48 kHz one, an MP3 with its encoder delay); names from the
//! template with the collection's BPM and key once scanned; tags; the dry run (also for tracks without stems yet); an
//! export again replaces its own files and never someone else's; undo, run by run, keeping a file changed since; the
//! words for a wrong bit rate or template.

use crate::common;
use common::*;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use store::pyjson::Json;

fn model(lib: &Lib) -> PathBuf {
    separate::stand_in::write(&lib.data.join("stand-in-model"), "scformer", &separate::stand_in::shares(4))
}

fn run(lib: &Lib, m: &Path, args: &[&str]) -> (i32, String) {
    let r = lib.command(&[&["stems-export"][..], args].concat()).env("TRACK_ANALYZER_STEMS_MODEL", m).env("TRACK_ANALYZER_DEVICE", "cpu")
        .output().unwrap();
    (r.status.code().unwrap_or(-1), String::from_utf8_lossy(&r.stdout).into_owned() + &String::from_utf8_lossy(&r.stderr))
}

fn ok(lib: &Lib, m: &Path, args: &[&str]) -> String {
    let (code, out) = run(lib, m, args);
    assert_eq!(code, 0, "stems-export {args:?}: {out}");
    out
}

/// A tone with a slow beat, `secs` long at `rate`, written by `codec`.
fn write_tone(path: &Path, muxer: &str, codec: audio::Codec, rate: u32, secs: f64) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let n = (secs * f64::from(rate)) as usize;
    let x = |c: usize| -> Vec<f32> {
        (0..n).map(|i| {
            let t = i as f64 / f64::from(rate);
            (0.3 * (std::f64::consts::TAU * (180.0 + 40.0 * c as f64) * t).sin() * (0.6 + 0.4 * (std::f64::consts::TAU * 2.0 * t).sin())) as f32
        }).collect()
    };
    let mut e = audio::Encoder::create(path, muxer, codec, rate).unwrap();
    e.push(&x(0), &x(1)).unwrap();
    e.finish().unwrap();
}

/// The files in `dir` and under it, sorted.
fn files(dir: &Path) -> Vec<PathBuf> {
    let mut v = vec![];
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() { v.extend(files(&p)) } else { v.push(p) }
        }
    }
    v.sort();
    v
}

/// The null test of a track's files (the shared gain from their tag): dBFS RMS.
fn null(track: &Path, outs: &[PathBuf]) -> f64 {
    let t = audio::decode(track).unwrap();
    let f = tags::TagFile::open(&outs[0], true).unwrap().unwrap();
    let gain = f.get_custom(stems::export::GAIN_TAG).map_or(0.0, |g| g.trim_end_matches(" dB").parse::<f64>().unwrap());
    stems::export::residual(&t.stereo, outs, gain, 0).unwrap()
}

fn tag(p: &Path, k: &str) -> Option<String> {
    tags::TagFile::open(p, true).unwrap().unwrap().get(k)
}

#[test]
fn stems_export_command() {
    let lib = library();
    std::fs::create_dir_all(&lib.data).unwrap();
    let m = model(&lib);
    let f: Vec<&str> = lib.files.iter().map(|p| p.to_str().unwrap()).collect();
    // a 48 kHz track and an MP3 (its decode drops LAME's delay), outside the scanned folder; the MP3 tagged
    let hi = lib.data.join("in").join("High Rate.flac");
    write_tone(&hi, "flac", audio::Codec::Flac { bits: 24 }, 48_000, 6.0);
    let mp3 = lib.data.join("in").join("song.mp3");
    write_tone(&mp3, "mp3", audio::Codec::Mp3 { kbps: 320 }, 44_100, 5.0);
    {
        let mut t = tags::TagFile::open(&mp3, true).unwrap().unwrap();
        t.add_tags();
        t.set("artist", Some("Some Artist")).unwrap();
        t.set("title", Some("A Song")).unwrap();
        t.save(&mp3).unwrap();
    }
    let (hi_s, mp3_s) = (hi.to_str().unwrap(), mp3.to_str().unwrap());
    let root = lib.home.join("Music").join("Track Analyzer Stems");
    let four = root.join("Four stems");

    // the words: a bit rate for a lossless format, a template field it doesn't know, nothing picked
    let (code, out) = run(&lib, &m, &[f[0], "--quality", "fast", "--bitrate", "320"]);
    assert!(code != 0 && out.contains("--bitrate is for aac, mp3 and opus, not flac24"), "{out}");
    let (code, out) = run(&lib, &m, &[f[0], "--quality", "fast", "--format", "mp3", "--bitrate", "400"]);
    assert!(code != 0 && out.contains("--bitrate for mp3 takes 32 to 320"), "{out}");
    let (code, out) = run(&lib, &m, &[f[0], "--quality", "fast", "--template", "{artist} {nope}"]);
    assert!(code != 0 && out.contains("--template: {nope} isn't a name's field"), "{out}");
    let (code, out) = run(&lib, &m, &["--quality", "fast"]);
    assert!(code != 0 && out.contains("No tracks to export"), "{out}");

    // a dry run with no stems made yet: what it would make, then the files it would write; nothing written
    let out = ok(&lib, &m, &[f[0], mp3_s, "--quality", "fast", "--dry-run"]);
    assert!(out.contains("2 of them have no Fast stems yet: making them first.") && out.contains("Dry run: nothing made."), "{out}");
    assert!(out.contains("song.mp3: 4 files, about") && out.contains("Some Artist - A Song - Drums.flac"), "{out}");
    assert!(out.contains("Dry run: would write 2 tracks' files"), "{out}");
    assert!(files(&root).is_empty() && stems::Cache::new(lib.data.join("stems")).entries().is_empty());
    // two tracks named alike (a copy elsewhere, the same tags): the second would write over the first's files in the
    // same run, so it's left out and said
    let twin = lib.data.join("in2").join("song.mp3");
    std::fs::create_dir_all(twin.parent().unwrap()).unwrap();
    std::fs::copy(&mp3, &twin).unwrap();
    let out = ok(&lib, &m, &[mp3_s, twin.to_str().unwrap(), "--quality", "fast", "--dry-run"]);
    assert!(out.contains("song.mp3: skipped, its files would have the same names as song.mp3's"), "{out}");
    assert!(out.contains("Dry run: would write 1 track's files"), "{out}");
    std::fs::remove_dir_all(twin.parent().unwrap()).unwrap();

    // four stems, FLAC 24-bit (the default), made first; each track's four files add up to it. A stopped Make stems
    // batch stays as it was for its Resume (the export's making isn't queued)
    let queue = lib.data.join("stems-queue.json");
    let stopped = r#"{"quality": "fast", "overlap": null, "add_up": true, "total": 5, "done": 2, "paths": ["/elsewhere/a.mp3"], "failed": []}"#;
    std::fs::write(&queue, stopped).unwrap();
    let out = ok(&lib, &m, &[f[0], hi_s, mp3_s, "--quality", "fast"]);
    assert!(out.contains("3 of them have no Fast stems yet: making them first.") && out.contains("Made stems for 3 tracks"), "{out}");
    assert_eq!(std::fs::read_to_string(&queue).unwrap(), stopped, "Make stems' stopped batch");
    std::fs::remove_file(&queue).unwrap();
    assert!(out.contains("Exported 3 tracks (12 files,") && out.contains("Undo last export takes them back."), "{out}");
    let got = files(&four);
    assert_eq!(got.len(), 12, "{got:?}");
    let of = |name: &str| -> Vec<PathBuf> { got.iter().filter(|p| p.file_name().unwrap().to_string_lossy().starts_with(name)).cloned().collect() };
    for (src, name) in [(&lib.files[0], "Café del Mar - Été (Extended Mix) - "), (&hi, "High Rate - "), (&mp3, "Some Artist - A Song - ")] {
        let outs = of(name);
        assert_eq!(outs.len(), 4, "{name}: {got:?}");
        let r = null(src, &outs);
        assert!(r <= -130.0, "{name}: {r:.1} dBFS");
        let d = audio::decode(&outs[0]).unwrap();
        assert_eq!(d.sample_rate, audio::decode(src).unwrap().sample_rate, "the source's rate");
    }
    let drums = of("Some Artist - A Song - Drums").remove(0);
    assert_eq!((tag(&drums, "title").as_deref(), tag(&drums, "artist").as_deref()), (Some("A Song (Drums)"), Some("Some Artist")));
    assert_eq!(tags::TagFile::open(&drums, true).unwrap().unwrap().get_custom(stems::export::STEM_TAG).as_deref(), Some("Drums"));

    // once scanned, the names have the collection's BPM and key (the template's parts between " - ")
    lib.scan();
    // the stand-in analysis gives no key: one set by hand (Traktor's, which the list shows first)
    lib.cli(&["edit", f[1], "--key", "8A"]);
    let out = ok(&lib, &m, &[f[1], "--quality", "fast", "--profile", "dj-tools"]);
    assert!(out.contains("Exported 1 track (4 files"), "{out}");
    let dj: Vec<PathBuf> = files(&root.join("DJ tools"));
    assert_eq!(dj.len(), 4, "{dj:?}");
    let row = lib.cli(&["edit", f[1]]).json();
    let (bpm, key) = (format!("{}", num(at(&row, "bpm"))), match at(&row, "key") { store::pyjson::Json::Str(k) => k.clone(), k => panic!("{k:?}") });
    let want = format!("東京 Night - ナイト - {bpm} - {key} - Acapella.aiff");
    assert!(dj.iter().any(|p| p.file_name().unwrap().to_string_lossy() == want), "{want} in {dj:?}");
    assert_eq!(key, "8A");
    assert!(dj.iter().all(|p| tag(p, "bpm").as_deref() == Some(bpm.as_str()) && tag(p, "initialkey").as_deref() == Some("Am")),
            "BPM and key tagged");

    // again: the app's own files are replaced; a file of that name it didn't write skips the track
    let out = ok(&lib, &m, &[f[1], "--quality", "fast", "--profile", "dj-tools"]);
    assert!(out.contains("(4 replaced)") && files(&root.join("DJ tools")).len() == 4, "{out}");
    let theirs = four.join("Plain Track - Drums.flac");
    std::fs::write(&theirs, b"someone else's").unwrap();
    let (code, out) = run(&lib, &m, &[f[2], "--quality", "fast", "--template", "{title} - {stem}"]);
    assert!(code != 0 && out.contains("Nothing was exported") && out.contains("the app didn't write it: left alone"), "{out}");
    assert_eq!(std::fs::read(&theirs).unwrap(), b"someone else's");
    std::fs::remove_file(&theirs).unwrap();

    // an Ableton folder per track, 32-bit float: exact
    let out = ok(&lib, &m, &[hi_s, "--quality", "fast", "--profile", "ableton", "--template", "{stem}"]);
    assert!(out.contains("Exported 1 track (4 files"), "{out}");
    let ab = files(&root.join("Ableton").join("High Rate"));
    assert_eq!(ab.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect::<Vec<_>>(),
               ["Bass.wav", "Drums.wav", "Other.wav", "Vocals.wav"]);
    assert_eq!(null(&hi, &ab), f64::NEG_INFINITY);

    // undo, the last run first: its files and the folders it made go; a file changed since stays
    let out = ok(&lib, &m, &["--undo", "--dry-run"]);
    assert!(out.contains("Dry run, would undo the export of") && out.contains(": 4 files deleted"), "{out}");
    assert_eq!(files(&root.join("Ableton")).len(), 4);
    let out = ok(&lib, &m, &["--undo"]);
    assert!(out.contains("Undid the export of") && out.contains("4 files deleted") && out.contains("2 empty folders it made removed"), "{out}");
    assert!(!root.join("Ableton").exists());
    let keep = files(&root.join("DJ tools")).remove(0);
    std::fs::OpenOptions::new().append(true).open(&keep).unwrap().write_all_at_end();
    let out = ok(&lib, &m, &["--undo"]);
    assert!(out.contains("3 files deleted (1 changed since and kept)"), "{out}");
    assert_eq!(files(&root.join("DJ tools")), [keep.clone()]);
    // the first dj-tools run's files: three gone with the second's, one changed since
    let out = ok(&lib, &m, &["--undo"]);
    assert!(out.contains("0 files deleted (1 changed since and kept; 3 already gone)"), "{out}");
    // the four stems: their folder goes, the exports folder stays (the changed file is in it)
    let out = ok(&lib, &m, &["--undo"]);
    assert!(out.contains("12 files deleted (1 empty folder it made removed)"), "{out}");
    assert!(!four.exists() && root.exists());
    assert!(ok(&lib, &m, &["--undo"]).contains("No export to undo."));

    // the page: Setup's export choices, the folder saved, what the dialog shows before the job, the job and its undo
    let web = lib.web_with(&[], &[("TRACK_ANALYZER_STEMS_MODEL", m.as_os_str()), ("TRACK_ANALYZER_DEVICE", std::ffi::OsStr::new("cpu"))]);
    let ex = at(&web.get("/api/setup"), "stems_exports").clone();
    assert_eq!(str_of(at(&ex, "folder")), root.display().to_string());
    assert!(at(&ex, "default_folder").truthy() && matches!(at(&ex, "last"), Json::Null), "{ex:?}");
    assert_eq!(list(at(&ex, "profiles")).iter().map(|p| format!("{}:{}:{}", str_of(at(p, "key")), str_of(at(p, "format")), str_of(at(p, "smaller"))))
                   .collect::<Vec<_>>(), ["four:flac24:flac16", "full:flac24:flac16", "ableton:wav32f:wav24", "dj-tools:aiff24:aiff16", "traktor:stem:stem"]);
    let formats = list(at(&ex, "formats"));
    assert_eq!(formats.len(), 13);
    assert!(formats.iter().all(|f| at(f, "lossy").truthy() == (at(f, "full_only").truthy() || str_of(at(f, "key")) == "stem")),
            "lossy formats are Full's only, but for the Traktor stem file");
    let elsewhere = lib.data.join("exports");
    let (code, r) = web.post("/api/stems/settings", &body(vec![("export_folder", Json::Str(elsewhere.display().to_string()))]));
    assert_eq!(code, 200, "{r:?}");
    let (code, r) = web.post("/api/stems/settings", &body(vec![("export_folder", Json::Str("Stems".into()))]));
    assert_eq!(code, 400, "{r:?}");
    let ex = at(&web.get("/api/setup"), "stems_exports").clone();
    assert!(str_of(at(&ex, "folder")) == elsewhere.display().to_string() && !at(&ex, "default_folder").truthy());
    // the plan: the first track's names, about how much, one track without stems yet; a wrong template is its error
    let fresh = lib.data.join("in").join("Fresh.flac");
    write_flac(&fresh, 330.0, 4.0);
    let plan = |more: Vec<(&str, Json)>| {
        let mut v = vec![("paths", Json::List(vec![Json::Str(f[2].into()), Json::Str(fresh.display().to_string())])), ("quality", Json::Str("fast".into()))];
        v.extend(more);
        web.post("/api/stems/export-plan", &body(v))
    };
    let (code, r) = plan(vec![("profile", Json::Str("dj-tools".into()))]);
    assert_eq!(code, 200, "{r:?}");
    assert_eq!(str_of(at(&r, "folder")), elsewhere.join("DJ tools").display().to_string());
    let names: Vec<&str> = list(at(&r, "names")).iter().map(str_of).collect();
    assert!(names.len() == 4 && names.iter().all(|n| n.starts_with("Plain Track - ") && n.ends_with(".aiff")), "{names:?}");
    assert_eq!((int(at(&r, "tracks")), int(at(&r, "need")), int(at(&r, "there"))), (2, 1, 0));
    assert!(num(at(&r, "need_minutes")) > 0.06 && num(at(&r, "bytes")) > 1e6, "{r:?}");
    let (code, r) = plan(vec![("template", Json::Str("{nope}".into()))]);
    assert!(code == 409 && str_of(at(&r, "error")).contains("{nope} isn't a name's field"), "{code} {r:?}");
    // named as the dialog names it, not as the command line's option
    assert!(str_of(at(&r, "error")).starts_with("Names: ") && !str_of(at(&r, "error")).contains("--template"), "{r:?}");
    // names too long for the stem's name to show: said as that (it was "put {stem} in it", with {stem} there)
    let (code, r) = plan(vec![("template", Json::Str(format!("{} {{stem}}", "x".repeat(300))))]);
    assert!(code == 409 && str_of(at(&r, "error")).contains("too long"), "{code} {r:?}");
    let (code, r) = plan(vec![("format", Json::Str("mp3".into())), ("bitrate", Json::Int(999))]);
    assert!(code == 409 && str_of(at(&r, "error")).contains("takes 32 to 320"), "{code} {r:?}");
    // a folder for this export is a full path (a relative one would be read from wherever the page was started)
    let (code, r) = plan(vec![("to", Json::Str("Stems".into()))]);
    assert!(code == 409 && str_of(at(&r, "error")).contains("a full path"), "{code} {r:?}");
    // a track whose file got a new date since its stems were made (a tag written, a sync tool's touch) still has
    // them: it isn't counted as one to make first (its audio is read again once, and is the same)
    let touched = std::fs::File::options().append(true).open(f[2]).unwrap();
    touched.set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(90)).unwrap();
    drop(touched);
    let (code, r) = plan(vec![]);
    assert!(code == 200 && int(at(&r, "need")) == 1, "only the fresh track's stems are to make: {code} {r:?}");
    // the job: the fresh track's stems made first, then every stem as 16-bit WAV; Setup shows it as the last export
    let opts = Json::Object(vec![("paths".into(), Json::List(vec![Json::Str(fresh.display().to_string())])), ("quality".into(), Json::Str("fast".into())),
                                 ("profile".into(), Json::Str("full".into())), ("format".into(), Json::Str("wav16".into()))]);
    let j = job(&web, "stems_export", opts, false);
    let log = list(at(&j, "lines")).iter().map(|l| str_of(l).to_string()).collect::<Vec<_>>().join("\n");
    assert!(log.contains("Made stems for 1 track ") && log.contains("Exported 1 track (4 files"), "{j:?}");
    let wavs = files(&elsewhere.join("Every stem"));
    assert_eq!(wavs.len(), 4, "{wavs:?}");
    assert!(null(&fresh, &wavs) <= -85.0, "16-bit, dithered");
    let last = at(&web.get("/api/setup"), "stems_exports").clone();
    assert_eq!(int(at(at(&last, "last"), "files")), 4, "{last:?}");
    // the panel's player plays what Traktor has or is about to get, never the cache's for their own sake: a track
    // with made stems but no stem file in Traktor has none to play
    let plain = lib.files[2].display().to_string();
    let info = web.get(&format!("/api/stems/info?path={}", qs(&plain)));
    assert!(at(&info, "stems") == &Json::Null && !at(&info, "traktor").truthy(), "{info:?}");
    let (st, _, body) = web.request_bytes("", "GET", &format!("/api/loop?path={}&start=1&len=1&stem=drums", qs(&plain)), None);
    assert!(st == 400 && String::from_utf8_lossy(&body).contains("Traktor has no stems for this track"), "{st} {}", String::from_utf8_lossy(&body));
    // ...until a `stems --make` run is waiting to write its stem file (Traktor open): its stems then, as four, and a
    // stretch of each, which add up to the track. The run's waiting list, as stemsmake.rs's Waiting saves it
    let c = stems::Cache::new(lib.data.join("stems"));
    let sc = separate::Sidecar::beside(&m).unwrap();
    let k = stems::key(&c, &lib.files[2], &sc, "stand-in", &separate::Options::default()).unwrap();
    let waiting = Json::Object(vec![("tracks".into(), Json::List(vec![Json::Object(vec![
        ("path".into(), Json::Str(plain.clone())), ("audio".into(), Json::Str(k.audio.clone())), ("model".into(), Json::Str(k.model.clone())),
        ("model_sha".into(), Json::Str(k.model_sha.clone())), ("overlap".into(), Json::Int(k.overlap as i64)), ("add_up".into(), Json::Bool(k.add_up))])]))]);
    std::fs::write(lib.data.join("stems-waiting.json"), store::pyjson::dumps(&waiting)).unwrap();
    let info = web.get(&format!("/api/stems/info?path={}", qs(&plain)));
    assert!(at(&info, "waiting").truthy() && !at(&info, "traktors_own").truthy(), "{info:?}");
    let names: Vec<String> = list(at(&info, "stems")).iter().map(|n| str_of(n).to_string()).collect();
    assert_eq!(names, ["drums", "bass", "other", "vocals"], "a stem file's four, in its order: {info:?}");
    // who made them, for the player's "made by" line
    let made = at(&info, "made");
    assert!(at(made, "here").truthy() && str_of(at(made, "by")) == "Fast (SC-Former)" && matches!(at(made, "when"), Json::Int(t) if *t > 1_700_000_000), "{info:?}");
    assert!(str_of(at(&info, "quality")) == "fast" && !at(&info, "lost").truthy(), "{info:?}");
    let track = audio::decode(&lib.files[2]).unwrap().stereo;
    let (a, n) = (44_100usize, 44_100usize);  // 1 s in, 1 s long
    let mut sum = vec![0f64; 2 * n];
    for stem in &names {
        let (st, head, wav) = web.request_bytes("", "GET", &format!("/api/loop?path={}&start=1&len=1&stem={stem}", qs(&plain)), None);
        assert_eq!(st, 200, "{head}\n{}", String::from_utf8_lossy(&wav));
        assert!(wav.starts_with(b"RIFF") && &wav[8..12] == b"WAVE" && u16::from_le_bytes([wav[20], wav[21]]) == 3, "float WAV");
        assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), 44_100);
        let data = &wav[58..];
        assert_eq!(data.len(), 2 * n * 4);
        for (s, b) in sum.iter_mut().zip(data.chunks_exact(4)) {
            *s += f64::from(f32::from_le_bytes(b.try_into().unwrap()));
        }
    }
    let worst = sum.iter().zip(&track[2 * a..2 * (a + n)]).map(|(s, t)| (s - f64::from(*t)).abs()).fold(0.0, f64::max);
    assert!(worst < 1e-6, "the stems add up to the track: {worst}");
    // past the end (the track is 3 s): silence after its last sample
    let (st, _, wav) = web.request_bytes("", "GET", &format!("/api/loop?path={}&start=2.5&len=1&stem=drums", qs(&plain)), None);
    assert!(st == 200 && wav[58..].len() == 44_100 * 8 && wav[58 + 22_050 * 8..].iter().all(|b| *b == 0), "{st}");
    // at a tempo view's BPM: stretched as it plays (Rubber Band, when it's installed), `len` × the ratio long; two
    // overlapping cuts are the same where they overlap (the same pieces), so the player's cuts join
    let ratio = web.get(&format!("/api/deck/ratio?path={}&bpm=145", qs(&plain)));
    let k = match at(&ratio, "ratio") { Json::Float(k) => *k, r => panic!("{r:?}") };
    let src: f64 = rusqlite::Connection::open(lib.data.join("collection.db")).unwrap()
        .query_row("SELECT COALESCE(traktor_bpm, bpm) FROM tracks WHERE path = ?", [&plain], |r| r.get(0)).unwrap();
    assert!((k - src.round() / 145.0).abs() < 1e-9, "{k} {src}");
    let cut = |start: f64, len: f64| web.request_bytes("", "GET", &format!("/api/loop?path={}&start={start}&len={len}&stem=drums&bpm=145", qs(&plain)), None);
    let (st, head, wav) = cut(0.0, 2.0);
    if st != 200 && String::from_utf8_lossy(&wav).contains("Rubber Band isn't installed") {
        eprintln!("stems at a tempo: skipped, Rubber Band isn't installed");
    } else {
        assert_eq!(st, 200, "{head}\n{}", String::from_utf8_lossy(&wav));
        let frames = |w: &[u8]| w[58..].len() / 8;
        assert_eq!(frames(&wav), (2.0 * k * 44_100.0).round() as usize);
        let (st, _, later) = cut(1.0, 1.5);
        assert_eq!((st, frames(&later)), (200, (1.5 * k * 44_100.0).round() as usize));
        let from = (1.0 * k * 44_100.0).round() as usize;
        let same = (frames(&wav) - from).min(frames(&later));
        assert!(same > 10_000 && wav[58 + from * 8..58 + (from + same) * 8] == later[58..58 + same * 8], "overlapping cuts agree");
        assert!(wav[58..].chunks_exact(4).any(|b| f32::from_le_bytes(b.try_into().unwrap()).abs() > 1e-3), "not silence");
    }
    // a run gone (its list not saved for two minutes): nothing to play again
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(300);
    std::fs::File::options().write(true).open(lib.data.join("stems-waiting.json")).unwrap().set_modified(old).unwrap();
    assert!(matches!(at(&web.get(&format!("/api/stems/info?path={}", qs(&plain))), "stems"), Json::Null));
    std::fs::remove_file(lib.data.join("stems-waiting.json")).unwrap();
    // a track whose stems aren't there: null, and the words for the page
    assert!(c.remove(&stems::key(&c, &lib.files[1], &sc, "stand-in", &separate::Options::default()).unwrap()));
    let other = lib.files[1].display().to_string();
    assert!(matches!(at(&web.get(&format!("/api/stems/info?path={}", qs(&other))), "stems"), Json::Null));
    let (st, _, body) = web.request_bytes("", "GET", &format!("/api/loop?path={}&start=0&len=1&stem=drums", qs(&other)), None);
    assert!(st == 400 && String::from_utf8_lossy(&body).contains("Traktor has no stems for this track"), "{st} {}", String::from_utf8_lossy(&body));
    let j = job(&web, "stems_export_undo", Json::Object(vec![]), false);
    let log = list(at(&j, "lines")).iter().map(|l| str_of(l).to_string()).collect::<Vec<_>>().join("\n");
    assert!(log.contains("4 files deleted"), "{j:?}");
    assert!(!elsewhere.exists(), "the folders it made went with them");
    drop(web);
}

trait AppendByte {
    fn write_all_at_end(self);
}

impl AppendByte for std::fs::File {
    fn write_all_at_end(mut self) {
        use std::io::Write;
        self.write_all(b"\0").unwrap();
    }
}

/// An export into a folder of one's own (`--to`) stays out of scans after its run is dropped from stems-exports.json
/// (only the last 20 runs are kept there): every folder an export wrote into is kept apart.
#[test]
fn old_exports_stay_out_of_scans() {
    let lib = library();
    let m = model(&lib);
    let mine = lib.home.join("Music").join("Mine");
    ok(&lib, &m, &[lib.files[0].to_str().unwrap(), "--quality", "fast", "--to", mine.to_str().unwrap()]);
    assert_eq!(files(&mine).len(), 4);
    let runs = lib.data.join("stems-exports.json");
    let Json::Object(mut o) = store::pyjson::loads(&std::fs::read_to_string(&runs).unwrap()).unwrap() else { panic!() };
    for (k, v) in o.iter_mut() {
        if k == "runs" {
            *v = Json::List(vec![]); // as after 20 newer exports
        }
    }
    std::fs::write(&runs, store::pyjson::dumps(&Json::Object(o))).unwrap();
    let scan = lib.cli(&["scan", lib.home.join("Music").to_str().unwrap(), "--workers", "1", "--nml", lib.nml.to_str().unwrap()]);
    assert!(scan.both().contains("Skipping 4 files in excluded folders"), "{}", scan.both());
    let n: i64 = lib.db().query_row("SELECT count(*) FROM tracks WHERE path LIKE '%Mine%'", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 0);
}

/// The sync's Stems step: the DJ-tools exports go into Traktor with their track's key, tempo and beat grid (locked; the
/// track's cues stay out), in a "Track Analyzer stems" playlist; a track with no grid gives its stems none, and no
/// lock; the preview writes nothing, a sync again has nothing to add, one undo puts the collection back; a scan
/// leaves the exports out; the page's preview has a row per stem and the new playlist. Then into Rekordbox: each stem
/// with its track's BPM and key from Rekordbox's row.
#[test]
fn the_sync_adds_dj_tools_stems() {
    let lib = library();
    if traktor_running() || rekordbox_running() {
        eprintln!("skipped: Traktor or Rekordbox is running on this computer");
        return;
    }
    lib.scan();
    let m = model(&lib);
    let sync = |more: &[&str]| {
        let mut a = vec!["sync", "--json", "--only", "stems"];
        a.extend(more);
        lib.cli(&a).json()
    };
    let stems = |j: &Json| at(at(j, "steps"), "stems").clone();
    let said = |j: &Json| store::pyjson::dumps(j);
    let j = sync(&["--dry-run"]);
    assert!(str_of(at(&stems(&j), "skipped")).contains("no DJ-tools stems exported yet"), "{}", said(&j));

    // Traktor's key, grid and a hot cue on the first track (its entry comes first)
    let tempo = "FILESIZE=\"200\"></INFO>\n<TEMPO BPM=\"124.000000\" BPM_QUALITY=\"100.000000\"></TEMPO>\n</ENTRY>";
    let text = std::fs::read_to_string(&lib.nml).unwrap().replacen(tempo, &format!("KEY=\"Am\" {}<MUSICAL_KEY VALUE=\"21\"></MUSICAL_KEY>\n\
        <CUE_V2 NAME=\"AutoGrid\" DISPL_ORDER=\"0\" TYPE=\"4\" START=\"250.000000\" LEN=\"0.000000\" REPEATS=\"-1\" HOTCUE=\"-1\"><GRID BPM=\"124.000000\"></GRID>\n</CUE_V2>\n\
        <CUE_V2 NAME=\"Drop\" DISPL_ORDER=\"0\" TYPE=\"0\" START=\"1000.000000\" LEN=\"0.000000\" REPEATS=\"-1\" HOTCUE=\"0\"></CUE_V2>\n</ENTRY>",
        tempo.trim_end_matches("</ENTRY>")), 1);
    std::fs::write(&lib.nml, &text).unwrap();
    let f: Vec<&str> = lib.files.iter().map(|p| p.to_str().unwrap()).collect();
    ok(&lib, &m, &[f[0], f[2], "--quality", "fast", "--profile", "dj-tools"]);
    let root = lib.home.join("Music").join("Track Analyzer Stems");
    let dj = files(&root.join("DJ tools"));
    assert_eq!(dj.len(), 8, "{dj:?}");

    let before = std::fs::read(&lib.nml).unwrap();
    let prev = sync(&["--dry-run"]);
    let s = stems(&prev);
    assert!(int(at(&s, "added")) == 8 && int(at(&s, "locked")) == 4 && at(&s, "changed").truthy(), "{}", said(&prev));
    assert!(str_of(at(&s, "note")).contains("4 without a grid to copy"), "{}", said(&s));
    assert_eq!(std::fs::read(&lib.nml).unwrap(), before);
    // the page's preview: a row per stem added, and the new playlist
    {
        let web = lib.web_with(&[], &[]);
        let j = job(&web, "sync", Json::Object(vec![("only".into(), Json::List(vec![Json::Str("stems".into())]))]), true);
        let s = at(at(at(&j, "result"), "steps"), "stems");
        let rows = list(at(s, "track_changes"));
        assert!(rows.len() == 8 && said(&rows[0]).contains("{\"field\": \"track\", \"from\": \"\", \"to\": \"added\"}"), "{}", said(s));
        assert!(said(at(s, "list_changes")).contains("{\"name\": \"Track Analyzer stems\", \"kind\": \"playlist\", \"do\": \"new\", \"was\": null, \"tracks\": 8}"), "{}", said(s));
    }
    assert_eq!(std::fs::read(&lib.nml).unwrap(), before);

    let out = sync(&[]);
    assert!(at(&stems(&out), "backup").truthy() && at(&out, "undo").truthy(), "{}", said(&out));
    let now = std::fs::read_to_string(&lib.nml).unwrap();
    let entries = library::traktor::entries(&now);
    let of = |p: &Path| *entries.iter().find(|e| e.contains(&format!("FILE=\"{}\"", library::traktor::esc(&p.file_name().unwrap().to_string_lossy())))).unwrap();
    let (mine, plain): (Vec<&PathBuf>, Vec<&PathBuf>) = dj.iter().partition(|p| p.file_name().unwrap().to_string_lossy().contains("Caf"));
    assert_eq!((mine.len(), plain.len()), (4, 4), "{dj:?}");
    for p in &mine {
        let e = of(p);
        assert!(e.contains("LOCK=\"1\" LOCK_MODIFICATION_TIME=\"") && e.contains("KEY=\"Am\"") && e.contains("<MUSICAL_KEY VALUE=\"21\">"), "{e}");
        assert!(e.contains("TYPE=\"4\" START=\"250.000000\"") && e.contains("<TEMPO BPM=\"124.000000\"") && !e.contains("Drop"), "{e}");
        assert!(e.contains(" (Extended Mix) ("), "{e}"); // the stem's own title: "Title (Acapella)"
    }
    for p in &plain {
        let e = of(p);
        assert!(!e.contains("LOCK=") && !e.contains("CUE_V2") && e.contains("<TEMPO BPM=\"124.000000\""), "{e}");
    }
    assert!(now.contains("<NODE TYPE=\"PLAYLIST\" NAME=\"Track Analyzer stems\"><PLAYLIST ENTRIES=\"8\""), "{now}");
    let count = |t: &str| t.split("<COLLECTION ENTRIES=\"").nth(1).and_then(|r| r.split('"').next()).and_then(|n| n.parse::<usize>().ok()).unwrap();
    assert_eq!(count(&now), count(&String::from_utf8_lossy(&before)) + 8);
    assert!(library::write::check_xml(&now).is_ok());
    let again = sync(&["--dry-run"]);
    assert!(str_of(at(&stems(&again), "skipped")).contains("every DJ-tools stem is in Traktor already (8)"), "{}", said(&again));

    // a scan of the folder above them, with Traktor's tracks: the exports stay out
    let scan = lib.cli(&["scan", lib.home.join("Music").to_str().unwrap(), "--workers", "1", "--nml", lib.nml.to_str().unwrap()]);
    assert!(scan.both().contains("Skipping 8 files in excluded folders (recordings, samples, exported stems, --exclude)"), "{}", scan.both());
    let n: i64 = lib.db().query_row("SELECT count(*) FROM tracks WHERE path LIKE '%Track Analyzer Stems%'", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 0);

    let u = lib.cli(&["sync", "--undo"]).json();
    assert_eq!(list(at(&u, "undone")).iter().map(|s| str_of(s).to_string()).collect::<Vec<_>>(), ["stems"], "{}", said(&u));
    assert_eq!(std::fs::read(&lib.nml).unwrap(), before);

    // MP3 and AAC stems: Traktor plays an MP3 later by its decoder delay (LAME's header, about 51 ms), so its grid
    // moves with it; an .m4a's AAC lead-in Traktor leaves out, as the decoder keeps it in, so its grid doesn't
    ok(&lib, &m, &[f[0], "--quality", "fast", "--profile", "dj-tools", "--format", "mp3"]);
    ok(&lib, &m, &[f[0], "--quality", "fast", "--profile", "dj-tools", "--format", "aac"]);
    let out = sync(&[]);
    assert_eq!(int(at(&stems(&out), "added")), 16, "{}", said(&out));
    let now = std::fs::read_to_string(&lib.nml).unwrap();
    let start = |ext: &str| -> Vec<f64> {
        library::traktor::entries(&now).iter().filter(|e| e.contains("<LOCATION") && e.contains(&format!("Acapella.{ext}\""))).map(|e| {
            let c = e.split("TYPE=\"4\" START=\"").nth(1).unwrap();
            c.split('"').next().unwrap().parse::<f64>().unwrap()
        }).collect()
    };
    let (mp3, aac) = (start("mp3"), start("m4a"));
    assert!(mp3.len() == 1 && (mp3[0] - 301.179).abs() < 0.01, "{mp3:?}");
    assert_eq!(aac, [250.0]);
    lib.cli(&["sync", "--undo"]);
    assert_eq!(std::fs::read(&lib.nml).unwrap(), before);

    // Rekordbox: the first track has BPM 124 and Am there, the third none
    let db = lib.master_db(&[], Some(12400), &[]);
    {
        let c = rb_open(&db);
        rb_insert(&c, "djmdKey", &[("ID", rusqlite::types::Value::Text("5".into())), ("ScaleName", rusqlite::types::Value::Text("Am".into()))]);
        c.execute("UPDATE djmdContent SET KeyID = '5' WHERE ID = '1'", []).unwrap();
        c.execute("UPDATE djmdContent SET BPM = NULL WHERE ID = '3'", []).unwrap();
    }
    lib.choose_rekordbox(&db);
    let before = std::fs::read(&db).unwrap();
    let prev = sync(&["--dry-run"]);
    let s = stems(&prev);
    assert!(int(at(&s, "added")) == 16 && at(&s, "changed").truthy(), "{}", said(&prev));
    assert!(str_of(at(&s, "note")).contains("the next sync gives each one its track's grid") && str_of(at(&s, "note")).contains("4 without a BPM"), "{}", said(&s));
    assert_eq!(std::fs::read(&db).unwrap(), before);
    let out = sync(&[]);
    assert!(at(&stems(&out), "backup").truthy(), "{}", said(&out));
    let rows = rb_query(&db, "SELECT FileNameL, BPM, KeyID FROM djmdContent WHERE FolderPath LIKE '%DJ tools%' ORDER BY FileNameL");
    assert_eq!(rows.len(), 16, "{rows:?}");
    for r in &rows {
        let want = if r[0].contains("Caf") { ["12400", "5"] } else { ["", ""] };
        assert_eq!([r[1].as_str(), r[2].as_str()], want, "{rows:?}");
    }
    let n = rb_query(&db, "SELECT count(*) FROM djmdSongPlaylist s JOIN djmdPlaylist p ON p.ID = s.PlaylistID \
                           WHERE p.Name = 'Track Analyzer stems' AND p.ParentID = 'root'");
    assert_eq!(n[0][0], "16");
    let again = sync(&["--dry-run"]);
    assert!(str_of(at(&stems(&again), "skipped")).contains("every DJ-tools stem is in Rekordbox already (16)"), "{}", said(&again));

    // Rekordbox analyses them (its own grid: 120 BPM from 5 s) and the track (124 BPM from 0.3 s): the next sync gives
    // each stem of a track with a grid that track's grid and BPM, as Traktor's are locked to it
    grid_all(&db, 5.0);
    let anlz = |id: &str| db.parent().unwrap().join("share/PIONEER/USBANLZ").join(id).join("ANLZ0000.DAT");
    write_dat(&anlz("1"), 0.3, &[124.0], 60);
    let caf: Vec<PathBuf> = rb_query(&db, "SELECT ID FROM djmdContent WHERE FolderPath LIKE '%DJ tools%' AND BPM = 12400")
        .iter().map(|r| anlz(&r[0])).collect();
    assert_eq!(caf.len(), 12);
    let analysed: Vec<Vec<u8>> = caf.iter().map(|d| std::fs::read(d).unwrap()).collect();
    let before = std::fs::read(&db).unwrap();
    let prev = sync(&["--dry-run"]);
    assert!(int(at(&stems(&prev), "gridded")) == 12 && int(at(&stems(&prev), "added")) == 0, "{}", said(&prev));
    assert_eq!(std::fs::read(&db).unwrap(), before);
    let out = sync(&[]);
    assert_eq!(int(at(&stems(&out), "gridded")), 12, "{}", said(&out));
    for d in &caf {
        let g = library::anlz::read_grid(d).unwrap();
        assert!(g.iter().all(|b| b.1 == 12400) && g.iter().any(|b| b.0 == 1), "{g:?}");
    }
    let again = sync(&["--dry-run"]);
    assert!(str_of(at(&stems(&again), "skipped")).contains("every DJ-tools stem is in Rekordbox already (16)"), "{}", said(&again));
    lib.cli(&["sync", "--undo"]);
    assert_eq!(std::fs::read(&db).unwrap(), before);
    assert_eq!(caf.iter().map(|d| std::fs::read(d).unwrap()).collect::<Vec<_>>(), analysed);
    assert_eq!(rb_query(&db, "SELECT count(*) FROM djmdContent WHERE FolderPath LIKE '%DJ tools%'")[0][0], "16");
}

/// `--profile traktor`: one Traktor stem file per track (stems::stemfile), and the words for what doesn't fit it.
/// The sync leaves it out: stems for Traktor go on the track itself (`stems --make`), never a second entry.
#[test]
fn a_traktor_stem_file() {
    let lib = library();
    if traktor_running() || rekordbox_running() {
        eprintln!("skipped: Traktor or Rekordbox is running on this computer");
        return;
    }
    lib.scan();
    let m = model(&lib);
    let f: Vec<&str> = lib.files.iter().map(|p| p.to_str().unwrap()).collect();
    for (args, want) in [
        (&["--profile", "traktor", "--format", "flac24"][..], "--profile traktor writes Traktor stem files only"),
        (&["--format", "stem"][..], "--format stem is for --profile traktor"),
        (&["--profile", "traktor", "--rate", "44100"][..], "a Traktor stem file keeps the track's own rate"),
        (&["--profile", "traktor", "--quality", "traktor"][..], "Traktor's stems are a Traktor stem file already"),
    ] {
        let (code, out) = run(&lib, &m, &[&[f[0], "--quality", "fast"][..], args].concat());
        assert!(code != 0 && out.contains(want), "{args:?}: {out}");
    }

    let out = ok(&lib, &m, &[f[0], "--quality", "fast", "--profile", "traktor", "--dry-run"]);
    assert!(out.contains(".stem.mp4"), "{out}");
    let out = ok(&lib, &m, &[f[0], "--quality", "fast", "--profile", "traktor"]);
    assert!(out.contains("Exported 1 track (1 file,") && out.contains("takes it back"), "{out}");
    // again: the app's own stem file (its encoder tag says so) is replaced
    let out = ok(&lib, &m, &[f[0], "--quality", "fast", "--profile", "traktor"]);
    assert!(out.contains("Exported 1 track (1 file,"), "{out}");
    let root = lib.home.join("Music").join("Track Analyzer Stems");
    let got = files(&root.join("Traktor stem files"));
    assert!(got.len() == 1 && got[0].to_string_lossy().ends_with(".stem.mp4"), "{got:?}");
    let stem = &got[0];
    let atom = tags::mp4_udta_atom(stem, b"stem").unwrap().expect("the stem atom");
    assert!(String::from_utf8_lossy(&atom).contains("\"name\":\"Vocals\""));
    let too = tags::TagFile::open(stem, true).unwrap().unwrap().raw_first("\u{a9}too").unwrap().unwrap();
    assert!(too.contains("\"trackAnalyzerVersion\"") && too.contains("\"quality\":\"Fast\""), "{too}");
    // the track's title (its file's name, as it has no tags), as the other exports name it
    assert_eq!(tag(stem, "title").as_deref(), lib.files[0].file_stem().and_then(|n| n.to_str()));
    // as long as the track: the edit list's lead-in left out; its end (the track's length, which FFmpeg's own tool
    // stops at) the Reader doesn't apply, so up to an AAC frame (1024) of the encoder's padding comes after
    let t = audio::decode(&lib.files[0]).unwrap();
    let mut r = audio::Reader::open_nth(stem, 0).unwrap();
    let mut n = 0;
    loop {
        let [l, _] = r.read(1 << 16).unwrap();
        if l.is_empty() {
            break;
        }
        n += l.len();
    }
    drop(r); // closed: Windows won't delete an open file (the undo below)
    assert!((0..1024).contains(&(n - t.stereo.len() / 2)), "{n} vs {}", t.stereo.len() / 2);

    let sync = |more: &[&str]| {
        let mut a = vec!["sync", "--json", "--only", "stems"];
        a.extend(more);
        lib.cli(&a).json()
    };
    let stems = |j: &Json| at(at(j, "steps"), "stems").clone();
    let said = |j: &Json| store::pyjson::dumps(j);
    // never given to the sync: as a track of its own it would be the track twice in the collection (`stems --make`
    // puts stems on the track itself). One an earlier version remembered for it is left out as well.
    let runs = lib.data.join("stems-exports.json");
    let text = std::fs::read_to_string(&runs).unwrap();
    assert!(!text.contains(".stem.mp4\",\"source\""), "{text}");
    let old = format!("\"dj_tools\": [{{\"path\": {:?}, \"source\": {:?}, \"shift_ms\": 0.0}}]", stem.display().to_string(), f[0]);
    let with = text.replacen("\"dj_tools\": []", &old, 1);
    assert!(with != text, "{text}");
    std::fs::write(&runs, with).unwrap();
    let before = std::fs::read(&lib.nml).unwrap();
    let out = sync(&[]);
    assert!(str_of(at(&stems(&out), "skipped")).contains("no DJ-tools stems exported yet"), "{}", said(&out));
    assert_eq!(std::fs::read(&lib.nml).unwrap(), before);

    let db = lib.master_db(&[], Some(12400), &[]);
    lib.choose_rekordbox(&db);
    let j = sync(&["--dry-run"]);
    assert!(str_of(at(&stems(&j), "skipped")).contains("no DJ-tools stems exported yet"), "{}", said(&j));

    // undo, the last export first: the file goes; the one before it then finds it gone
    let out = ok(&lib, &m, &["--undo"]);
    assert!(out.contains("1 file deleted"), "{out}");
    ok(&lib, &m, &["--undo"]);
    assert!(files(&root.join("Traktor stem files")).is_empty());
}

fn atom(name: &[u8; 4], body: &[u8]) -> Vec<u8> {
    [&((body.len() + 8) as u32).to_be_bytes()[..], name, body].concat()
}

/// A small MP4 as a stem file in Traktor's folder is to `stems --make`: no encoder tag (Traktor's own), or NUO Stems'.
fn tk_stem(path: &Path, too: Option<&str>) {
    let text = |name: &[u8; 4], v: &str| atom(name, &atom(b"data", &[&[0, 0, 0, 1, 0, 0, 0, 0][..], v.as_bytes()].concat()));
    let mvhd = atom(b"mvhd", &[&[0u8; 12][..], &1000u32.to_be_bytes(), &3000u32.to_be_bytes(), &[0u8; 80]].concat());
    let ilst = atom(b"ilst", &[text(b"\xa9nam", "x"), too.map(|t| text(b"\xa9too", t)).unwrap_or_default()].concat());
    let hdlr = atom(b"hdlr", &[&[0u8; 8][..], b"mdirappl", &[0u8; 9]].concat());
    let meta = atom(b"meta", &[&[0u8; 4][..], &hdlr, &ilst].concat());
    let moov = atom(b"moov", &[mvhd, atom(b"udta", &meta)].concat());
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, [atom(b"ftyp", b"isom\0\0\x02\0isomiso2mp41"), moov].concat()).unwrap();
}

/// `stems` with the stand-in model: its exit code, its words, and its JSON (the lines from the first "{").
fn stems_cmd(lib: &Lib, m: &Path, args: &[&str]) -> (i32, String, Json) {
    let r = lib.command(&[&["stems"][..], args].concat()).env("TRACK_ANALYZER_STEMS_MODEL", m).env("TRACK_ANALYZER_DEVICE", "cpu")
        .output().unwrap();
    let out = String::from_utf8_lossy(&r.stdout).into_owned();
    let all = out.clone() + &String::from_utf8_lossy(&r.stderr);
    let j = out.find("\n{").map(|i| &out[i + 1..]).or_else(|| out.starts_with('{').then_some(out.as_str()))
        .and_then(|t| store::pyjson::loads(t).ok()).unwrap_or(Json::Null);
    (r.status.code().unwrap_or(-1), all, j)
}

/// `stems --make` (stemsmake.rs): track 0 has no stem file, track 1 Traktor's own, track 2 NUO Stems'. The dry run
/// counts them; the run makes track 0's and (asked to) replaces track 1's, the original kept in "Stems backup", and
/// sets track 0's stems flag; NUO's is never touched. Undo puts all of it back; a second run's Keep deletes the
/// original and with it the undo.
#[test]
fn stems_made_for_traktor() {
    let lib = library();
    if traktor_running() {
        eprintln!("skipped: Traktor is running on this computer");
        return;
    }
    let m = model(&lib);
    let tk = lib.nml.parent().unwrap().to_path_buf();
    let root = lib.tmp.0.join("Stems");
    std::fs::create_dir_all(&root).unwrap();
    let settings = tk.join("Traktor Settings.tsi");
    let tsi = std::fs::read_to_string(&settings).unwrap().replace("</TraktorSettings>",
        &format!("<Entry Name=\"Browser.Dir.GeneratedStems\" Type=\"3\" Value=\"{}\"></Entry></TraktorSettings>", esc(&settings_path(&root))));
    std::fs::write(&settings, tsi).unwrap();
    let ids: Vec<(String, String)> = (0..3u8).map(|i| {
        let a = b64(&[i + 1; 64]);
        let id = library::stems::stem_id(&a).unwrap().1;
        (a, id)
    }).collect();
    let mut nml = std::fs::read_to_string(&lib.nml).unwrap();
    for (a, _) in &ids {
        nml = nml.replacen("<ENTRY MODIFIED_DATE=", &format!("<ENTRY AUDIO_ID=\"{a}\" MODIFIED_DATE="), 1);
    }
    std::fs::write(&lib.nml, &nml).unwrap();
    let at_id = |id: &str| root.join(library::stems::shard_of_id(id).unwrap()).join(format!("{id}.stem.mp4"));
    let (t0, t1, t2) = (at_id(&ids[0].1), at_id(&ids[1].1), at_id(&ids[2].1));
    tk_stem(&t1, None);
    tk_stem(&t2, Some(r#"{"nuoStemsVersion":"4.2.0","algorithm":"mel_vocals_bs_others"}"#));
    let (own, nuo) = (std::fs::read(&t1).unwrap(), std::fs::read(&t2).unwrap());
    let backup = root.parent().unwrap().join("Stems backup").join(library::stems::shard_of_id(&ids[1].1).unwrap())
        .join(format!("{}.stem.mp4", ids[1].1));
    let flags = |i: usize| attr(info_of(&entries(&lib.nml), &lib.files[i]), "FLAGS").and_then(|f| f.parse::<i64>().ok()).unwrap_or(0);
    let before = std::fs::read(&lib.nml).unwrap();
    let num = |j: &Json, k: &str| int(at(j, k));

    let (code, out, j) = stems_cmd(&lib, &m, &["--make", "--quality", "fast", "--dry-run"]);
    assert_eq!(code, 0, "{out}");
    assert!([num(&j, "fill"), num(&j, "traktor_own"), num(&j, "nuo"), num(&j, "tracks")] == [1, 1, 1, 1], "{out}");
    assert!(out.contains("with Traktor's own stems: kept (--replace-traktors replaces them)") && out.contains("left alone: 1 by NUO Stems"), "{out}");
    assert!(!t0.exists() && std::fs::read(&lib.nml).unwrap() == before);
    assert!(!out.contains("tracks linked"), "the link check's counts aren't --make's: {out}");
    // a track named that isn't in Traktor's collection: said why nothing is written
    let elsewhere = lib.tmp.0.join("not in Traktor.mp3");
    std::fs::copy(&lib.files[0], &elsewhere).unwrap();
    let (code, out, j) = stems_cmd(&lib, &m, &["--make", elsewhere.to_str().unwrap(), "--quality", "fast", "--dry-run"]);
    assert!(code == 0 && num(&j, "tracks") == 0 && num(&j, "not_in_collection") == 1 && out.contains("not in Traktor's collection"), "{out}");
    std::fs::remove_file(&elsewhere).unwrap();
    // tracks in Traktor's samples folder (Browser.Dir.Loops) get no stems, but one named on its own (the player's
    // Make stems for Traktor…) does
    let tsi = std::fs::read_to_string(&settings).unwrap();
    let samples = settings_path(lib.files[0].parent().unwrap());
    let moved = regex::Regex::new(r#"Name="Browser\.Dir\.Loops" Type="3" Value="[^"]*""#).unwrap()
        .replace(&tsi, format!("Name=\"Browser.Dir.Loops\" Type=\"3\" Value=\"{}\"", esc(&samples))).into_owned();
    assert!(moved != tsi);
    std::fs::write(&settings, &moved).unwrap();
    let (code, out, j) = stems_cmd(&lib, &m, &["--make", "--quality", "fast", "--dry-run"]);
    assert!(code == 0 && num(&j, "tracks") == 0 && num(&j, "in_folders") >= 1 && out.contains("among your DJ apps' samples, recordings or demo tracks"), "{out}");
    let f0 = lib.files[0].to_str().unwrap();
    let (code, out, j) = stems_cmd(&lib, &m, &["--make", f0, "--quality", "fast", "--dry-run"]);
    assert!(code == 0 && num(&j, "tracks") == 1 && num(&j, "in_folders") == 0, "{out}");
    std::fs::write(&settings, &tsi).unwrap();
    let (code, out, _) = stems_cmd(&lib, &m, &["--make", "--quality", "traktor"]);
    assert!(code != 0 && out.contains("--quality"), "{out}");

    let (code, out, j) = stems_cmd(&lib, &m, &["--make", "--quality", "fast", "--replace-traktors"]);
    assert!(!lib.data.join("stems-waiting.json").exists(), "the player's waiting list goes when the run ends");
    assert_eq!(code, 0, "{out}");
    assert!([num(&j, "written"), num(&j, "replaced_files"), num(&j, "flags_set")] == [2, 1, 1], "{out}");
    assert!(stems::stemfile::is_ours(&t0) && stems::stemfile::is_ours(&t1), "ours at both names");
    assert_eq!(std::fs::read(&backup).unwrap(), own, "Traktor's own kept in the backup");
    assert_eq!(std::fs::read(&t2).unwrap(), nuo, "NUO's untouched");
    assert!(flags(0) & 64 != 0);
    let too = tags::TagFile::open(&t0, true).unwrap().unwrap().raw_first("\u{a9}too").unwrap().unwrap();
    assert!(too.contains(&format!("\"traktorAudioId\":\"{}\"", ids[0].0)), "{too}");
    // the page: the check's counts, Setup's row (undo of a make, one original kept)
    {
        let web = lib.web_with(&[], &[("TRACK_ANALYZER_STEMS_MODEL", m.as_os_str()), ("TRACK_ANALYZER_DEVICE", std::ffi::OsStr::new("cpu"))]);
        let c = at(&web.get("/api/stems"), "make").clone();
        assert!([int(at(&c, "fill")), int(at(&c, "ours")), int(at(&c, "nuo")), int(at(&c, "kept"))] == [0, 2, 1, 1], "{c:?}");
        let row = at(&web.get("/api/setup"), "stems").clone();
        assert!(str_of(at(&row, "undo_kind")) == "make" && int(at(&row, "kept")) == 1, "{row:?}");
    }
    // again: nothing left to do (ours and NUO's are left alone)
    let (_, out, j) = stems_cmd(&lib, &m, &["--make", "--quality", "fast", "--replace-traktors", "--dry-run"]);
    assert!(num(&j, "tracks") == 0 && out.contains("Nothing to write."), "{out}");

    let (code, out, _) = stems_cmd(&lib, &m, &["--undo", "--dry-run"]);
    assert!(code == 0 && out.contains("would undo the stems made for Traktor: 2 stem files deleted"), "{out}");
    let (code, out, _) = stems_cmd(&lib, &m, &["--undo"]);
    assert!(code == 0 && out.contains("2 stem files deleted") && out.contains("1 original moved back") && out.contains("1 stems flag cleared"), "{out}");
    assert!(!t0.exists() && !backup.exists());
    assert_eq!(std::fs::read(&t1).unwrap(), own);
    assert_eq!(flags(0) & 64, 0);

    // a run of one (--limit): track 0 only; then one more, which replaces Traktor's own; Keep deletes the original
    let (_, out, j) = stems_cmd(&lib, &m, &["--make", "--quality", "fast", "--replace-traktors", "--limit", "1"]);
    assert!(num(&j, "written") == 1 && t0.exists() && !backup.exists(), "{out}");
    let (_, out, j) = stems_cmd(&lib, &m, &["--make", "--quality", "fast", "--replace-traktors"]);
    assert!(num(&j, "written") == 1 && backup.exists(), "{out}");
    let (code, out, _) = stems_cmd(&lib, &m, &["--keep", "--dry-run"]);
    assert!(code == 0 && out.contains("would delete 1 original stem file") && backup.exists(), "{out}");
    let (code, out, _) = stems_cmd(&lib, &m, &["--keep"]);
    assert!(code == 0 && out.contains("Kept the new stems: 1 original deleted") && !backup.exists(), "{out}");
    let (code, out, _) = stems_cmd(&lib, &m, &["--undo"]);
    assert!(code != 0 && out.contains("nothing to undo"), "{out}");
}

/// The file without its edit lists, as NUO Stems writes them: each `edts` in moov renamed `free` (sizes unchanged).
fn no_edit_list(p: &Path) {
    let mut d = std::fs::read(p).unwrap();
    let mut at = 0;
    while at + 8 <= d.len() {
        let n = u32::from_be_bytes(d[at..at + 4].try_into().unwrap()) as usize;
        if &d[at + 4..at + 8] == b"moov" {
            let end = at + n;
            let mut i = at + 8;
            while i + 4 <= end {
                if &d[i..i + 4] == b"edts" {
                    d[i..i + 4].copy_from_slice(b"free");
                }
                i += 1;
            }
            break;
        }
        at += n.max(8);
    }
    std::fs::write(p, d).unwrap();
}

/// The sound check's three tracks of noise, each with a stem file in Traktor's folder written as NUO Stems' are (no
/// lead-in stated): track 0's in Traktor's time, track 1's 2112 samples early (48 ms), track 2's another track's audio.
/// The stem files and the tracks' audio.
fn sound_files(lib: &Lib) -> (Vec<PathBuf>, Vec<[Vec<f32>; 2]>) {
    let root = lib.tmp.0.join("Stems");
    let settings = lib.nml.parent().unwrap().join("Traktor Settings.tsi");
    let tsi = std::fs::read_to_string(&settings).unwrap().replace("</TraktorSettings>",
        &format!("<Entry Name=\"Browser.Dir.GeneratedStems\" Type=\"3\" Value=\"{}\"></Entry></TraktorSettings>", esc(&settings_path(&root))));
    std::fs::write(&settings, tsi).unwrap();
    let mut nml = std::fs::read_to_string(&lib.nml).unwrap();
    let mut stems = vec![];
    for i in 0..3u8 {
        let a = b64(&[i + 20; 64]);
        let (shard, id) = library::stems::stem_id(&a).unwrap();
        nml = nml.replacen("<ENTRY MODIFIED_DATE=", &format!("<ENTRY AUDIO_ID=\"{a}\" MODIFIED_DATE="), 1);
        stems.push(root.join(shard).join(format!("{id}.stem.mp4")));
    }
    std::fs::write(&lib.nml, nml).unwrap();
    let n = 12 * 44_100;
    let x: Vec<[Vec<f32>; 2]> = (0..3u64).map(|t| [noise(t * 2 + 31, n), noise(t * 2 + 32, n)]).collect();
    for t in 0..3 {
        let mut e = audio::Encoder::create(&lib.files[t], "flac", audio::Codec::Flac { bits: 24 }, 44_100).unwrap();
        e.push(&x[t][0], &x[t][1]).unwrap();
        e.finish().unwrap();
    }
    let nuo = Some(r#"{"nuoStemsVersion":"4.2.0","algorithm":"mel_vocals_bs_others"}"#);
    stem_file(&stems[0], &x[0], 2112, 1000, ("T", "0"));
    stem_file(&stems[1], &x[1], 0, 1000, ("T", "1"));
    stem_file(&stems[2], &x[0], 2112, 1000, ("T", "2"));
    for st in &stems {
        no_edit_list(st);
        made_by(st, nuo);
        assert_eq!(tags::mp4_lead_in(st), None, "written as NUO's are: no lead-in stated");
    }
    (stems, x)
}

/// `stems --sound`: three tracks of noise and their stem files in Traktor's folder, written as NUO Stems' are (no
/// lead-in stated, so Traktor drops AAC's 2112 where the reader doesn't): track 0's in Traktor's time (2112 late as
/// read), track 1's 2112 early (the lead-in left out: 48 ms off), track 2's another track's audio. The check lists
/// them; the page's dialog shows what was kept, and a stem file changed since as not checked.
#[test]
fn the_stems_sound_check() {
    let lib = library();
    if traktor_running() {
        eprintln!("skipped: Traktor is running on this computer");
        return;
    }
    let m = model(&lib);
    let (stems, x) = sound_files(&lib);
    let (code, out, j) = stems_cmd(&lib, &m, &["--sound"]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(int(at(&j, "fine")), 1, "{out}");
    let off = list(at(&j, "off"));
    assert!(off.len() == 1 && str_of(at(&off[0], "path")) == lib.files[1].to_str().unwrap(), "{out}");
    assert!((num(at(&off[0], "ms")) + 47.9).abs() < 0.05, "{out}");
    assert!(str_of(at(&off[0], "maker")).starts_with("NUO Stems 4.2.0"), "{out}");
    let unfit = list(at(&j, "unfit"));
    assert!(unfit.len() == 1 && str_of(at(&unfit[0], "why")).contains("stem file"), "{out}");
    assert!(out.contains("1 fine, 1 off in time, 1 not matching their track"), "{out}");
    // again: nothing measured (kept), the same verdicts
    let (_, out, _) = stems_cmd(&lib, &m, &["--sound"]);
    assert!(out.contains("(3 measured before and unchanged") && out.contains("1 fine, 1 off in time, 1 not matching"), "{out}");
    // the dialog: what was kept; a stem file made again since: not checked
    stem_file(&stems[1], &x[1], 2112, 500, ("T", "1"));
    let web = lib.web_with(&[], &[]);
    let snd = at(&web.get("/api/stems"), "sound").clone();
    assert!(int(at(&snd, "fine")) == 1 && int(at(&snd, "unchecked")) == 1 && list(at(&snd, "off")).is_empty()
            && list(at(&snd, "unfit")).len() == 1, "{snd:?}");
}

/// The stem check by itself (5-6, stemsmake.rs): the page's server measures the stem files when it starts and keeps
/// the two it finds wrong (track 1's 48 ms early, track 2's another track's) for the notice, Upkeep's row and the
/// player. Fix's "replace with ours" (`stems --make --replace-flagged`) replaces only a flagged one (NUO's good one
/// never), the original kept in "Stems backup"; then it isn't flagged any more. Undo puts NUO's back, flagged again.
/// The check turned off on the page is saved.
#[test]
fn the_stem_check_by_itself_and_fix() {
    let lib = library();
    if traktor_running() {
        eprintln!("skipped: Traktor is running on this computer");
        return;
    }
    let m = model(&lib);
    let (stems, _) = sound_files(&lib);
    let originals: Vec<Vec<u8>> = stems.iter().map(|p| std::fs::read(p).unwrap()).collect();
    lib.scan(); // the player plays scanned tracks
    let web = lib.web_with(&[], &[("TRACK_ANALYZER_STEM_CHECK", std::ffi::OsStr::new("1"))]);
    let flagged = |web: &Web| -> Vec<Json> {
        let t = Instant::now();
        loop {
            let d = web.get("/api/stems/flagged");
            if *at(&d, "checking") == Json::Null && lib.data.join("stems-flagged.json").exists() {
                return list(at(&d, "flagged")).to_vec();
            }
            assert!(t.elapsed() < Duration::from_secs(90), "the check didn't end: {d:?}");
            std::thread::sleep(Duration::from_millis(300));
        }
    };
    let f = flagged(&web);
    let path = |r: &Json| str_of(at(r, "path")).to_string();
    let p = |i: usize| lib.files[i].to_str().unwrap().to_string();
    assert!(f.len() == 2 && f.iter().any(|r| path(r) == p(1) && str_of(at(r, "what")) == "off" && str_of(at(r, "kind")) == "nuo")
            && f.iter().any(|r| path(r) == p(2) && str_of(at(r, "what")) == "unfit"), "{f:?}");
    let row = at(&web.get("/api/setup"), "stems").clone();
    assert!(list(at(&row, "flagged")).len() == 2 && at(&row, "auto").truthy(), "{row:?}");
    let info = web.get(&format!("/api/stems/info?path={}", qs(&p(1))));
    let flag = at(&info, "flag");
    assert!(str_of(at(flag, "what")) == "off" && (num(at(flag, "ms")) + 47.9).abs() < 0.05, "{info:?}");
    assert_eq!(*at(&web.get(&format!("/api/stems/info?path={}", qs(&p(0)))), "flag"), Json::Null, "track 0's is fine");

    // Fix: ours in place of the flagged ones; a dry run first, then track 1's alone
    let (code, out, j) = stems_cmd(&lib, &m, &["--make", "--quality", "fast", "--replace-flagged", "--dry-run"]);
    assert!(code == 0 && int(at(&j, "flagged")) == 2 && int(at(&j, "tracks")) == 2, "{out}");
    assert!(out.contains("2 tracks whose stem file the check found off or not matching: replaced"), "{out}");
    let (code, out, j) = stems_cmd(&lib, &m, &["--make", "--quality", "fast", "--replace-flagged", &p(1)]);
    assert!(code == 0 && int(at(&j, "written")) == 1 && int(at(&j, "replaced_files")) == 1, "{out}");
    assert!(stems::stemfile::is_ours(&stems[1]), "ours in place of NUO's: {out}");
    let backup = stems[1].parent().unwrap().parent().unwrap().parent().unwrap().join("Stems backup")
        .join(stems[1].parent().unwrap().file_name().unwrap()).join(stems[1].file_name().unwrap());
    assert_eq!(std::fs::read(&backup).unwrap(), originals[1], "NUO's kept in the backup");
    assert!(std::fs::read(&stems[0]).unwrap() == originals[0] && std::fs::read(&stems[2]).unwrap() == originals[2], "the others untouched");
    let f = list(at(&web.get("/api/stems/flagged"), "flagged")).to_vec();
    assert!(f.len() == 1 && path(&f[0]) == p(2), "track 1's isn't flagged any more: {f:?}");
    let (_, out, j) = stems_cmd(&lib, &m, &["--make", "--quality", "fast", "--replace-flagged", "--dry-run", &p(1)]);
    assert!(int(at(&j, "tracks")) == 0 && out.contains("none whose stem file the check found off"), "ours isn't flagged: {out}");
    // without --replace-flagged nothing of NUO's is touched
    let (_, out, j) = stems_cmd(&lib, &m, &["--make", "--quality", "fast", "--dry-run"]);
    assert!(int(at(&j, "tracks")) == 0 && int(at(&j, "flagged")) == 0, "{out}");

    let (code, out, _) = stems_cmd(&lib, &m, &["--undo"]);
    assert!(code == 0 && out.contains("1 original moved back"), "{out}");
    assert_eq!(std::fs::read(&stems[1]).unwrap(), originals[1]);
    assert_eq!(list(at(&web.get("/api/stems/flagged"), "flagged")).len(), 2, "NUO's back as it was: flagged again");

    // off on the page: saved
    let (st, d) = web.post("/api/stems/auto", &body(vec![("on", Json::Bool(false))]));
    assert!(st == 200 && !at(&d, "auto").truthy(), "{d:?}");
    assert!(std::fs::read_to_string(lib.data.join("settings.json")).unwrap().contains("\"stems_auto_check\": false"));
}

const B64: &[u8; 64] =b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn b64(d: &[u8]) -> String {
    let mut out = String::new();
    for c in d.chunks(3) {
        let n = c.iter().enumerate().fold(0u32, |n, (i, &b)| n | (b as u32) << (16 - 8 * i));
        for i in 0..4 {
            out.push(if i <= c.len() { B64[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

/// Noise on the 24-bit grid (k / 2^20, about ±0.25), so an eighth of it is still on the grid.
fn noise(seed: u64, n: usize) -> Vec<f32> {
    let mut s = seed;
    (0..n).map(|_| {
        s = s.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        ((s >> 40) as i64 % (1 << 18)) as f32 / (1 << 20) as f32
    }).collect()
}

fn set_names(p: &Path, artist: &str, title: &str) {
    let mut f = tags::TagFile::open(p, true).unwrap().unwrap();
    if !f.has_tags() {
        f.add_tags();
    }
    f.set("artist", Some(artist)).unwrap();
    f.set("title", Some(title)).unwrap();
    f.save(p).unwrap();
}

/// A stem file as Traktor reads one: the mix, then drums, bass, other and vocals (halves, quarters, eighths of the
/// track), ALAC; its index `shift` samples after the track's (below 0: the track's first samples left out), and
/// `tail` samples of silence at its end.
fn stem_file(path: &Path, x: &[Vec<f32>; 2], shift: i64, tail: usize, names: (&str, &str)) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut parts = vec![];
    for (k, share) in [1.0f32, 0.5, 0.25, 0.125, 0.125].into_iter().enumerate() {
        let ch = |c: usize| -> Vec<f32> {
            let mut v = vec![0f32; shift.max(0) as usize];
            v.extend(x[c][(-shift).max(0) as usize..].iter().map(|s| s * share));
            v.extend(vec![0f32; tail]);
            v
        };
        let p = path.with_extension(format!("{k}.m4a"));
        let mut e = audio::Encoder::create(&p, "ipod", audio::Codec::Alac { bits: 24 }, 44_100).unwrap();
        e.push(&ch(0), &ch(1)).unwrap();
        e.finish().unwrap();
        parts.push(p);
    }
    audio::mux(path, "mp4", &parts.iter().map(PathBuf::as_path).collect::<Vec<_>>()).unwrap();
    for p in parts {
        std::fs::remove_file(p).unwrap();
    }
    set_names(path, names.0, names.1);
}

/// `--quality traktor`: Traktor's stem files exported as they are, lined up with the track. Track 0's stem has the
/// name its AUDIO_ID gives and starts 2257 samples late (as NUO Stems left an MP3's lead-in in); track 1's entry
/// has no AUDIO_ID, so its stem is found by artist, title and length, and it starts 300 samples early; track 2 has
/// none and is skipped. Each export is exactly its stem's share of the track, the track's length, silence where the
/// stem file had nothing. Also the page's count, its plan, the dry run and undo; then Make stems' line-up of them
/// (remembered, nothing copied into the cache), which the player plays from Traktor's files, and forgets when a stem
/// file changes.
#[test]
fn the_export_takes_traktors_stems() {
    let lib = library();
    if traktor_running() {
        eprintln!("skipped: Traktor is running on this computer");
        return;
    }
    let m = model(&lib);
    let root = lib.tmp.0.join("Stems");
    let settings = lib.nml.parent().unwrap().join("Traktor Settings.tsi");
    let tsi = std::fs::read_to_string(&settings).unwrap().replace("</TraktorSettings>",
        &format!("<Entry Name=\"Browser.Dir.GeneratedStems\" Type=\"3\" Value=\"{}\"></Entry></TraktorSettings>", esc(&settings_path(&root))));
    std::fs::write(&settings, tsi).unwrap();
    let a = b64(&[7u8; 64]);
    let (shard, id) = library::stems::stem_id(&a).unwrap();
    let nml = std::fs::read_to_string(&lib.nml).unwrap().replacen("<ENTRY MODIFIED_DATE=", &format!("<ENTRY AUDIO_ID=\"{a}\" MODIFIED_DATE="), 1);
    std::fs::write(&lib.nml, nml).unwrap();
    // two 12 s tracks of noise, their stem files
    let n = 12 * 44_100;
    let x: Vec<[Vec<f32>; 2]> = (0..2u64).map(|t| [noise(t * 2 + 1, n), noise(t * 2 + 2, n)]).collect();
    for (t, title) in ["Noise A", "Noise B"].into_iter().enumerate() {
        let mut e = audio::Encoder::create(&lib.files[t], "flac", audio::Codec::Flac { bits: 24 }, 44_100).unwrap();
        e.push(&x[t][0], &x[t][1]).unwrap();
        e.finish().unwrap();
        set_names(&lib.files[t], "Tester", title);
    }
    let stem_a = root.join(&shard).join(format!("{id}.stem.mp4"));
    stem_file(&stem_a, &x[0], 2257, 1000, ("Tester", "Noise A"));
    made_by(&stem_a, Some(r#"{"nuoStemsVersion":"4.2.0","algorithm":"mel_vocals_bs_others","datetime":"2026-02-20T15:16:09.127Z"}"#));
    let stem_b = root.join("042").join("ZZZZZZAZZZZZZBZZZZZZCZZZZZZD.stem.mp4");
    stem_file(&stem_b, &x[1], -300, 1000, ("Tester", "Noise B"));
    made_by(&stem_b, None);
    let f: Vec<&str> = lib.files.iter().map(|p| p.to_str().unwrap()).collect();

    // the page: how many have stems in Traktor, and the plan
    {
        let web = lib.web_with(&[], &[]);
        let paths = || ("paths", Json::List(f.iter().map(|p| Json::Str(p.to_string())).collect()));
        let (code, r) = web.post("/api/stems/traktor-stems", &body(vec![paths()]));
        assert_eq!(code, 200, "{r:?}");
        assert_eq!((int(at(&r, "have")), int(at(&r, "total"))), (2, 3), "{r:?}");
        let (code, r) = web.post("/api/stems/export-plan", &body(vec![paths(), ("quality", Json::Str("traktor".into())), ("profile", Json::Str("four".into()))]));
        assert_eq!(code, 200, "{r:?}");
        assert_eq!((int(at(&r, "tracks")), int(at(&r, "need")), int(at(&r, "no_traktor"))), (2, 0, 1), "{r:?}");
        let names: Vec<&str> = list(at(&r, "names")).iter().map(str_of).collect();
        assert_eq!(names, ["Tester - Noise A - Drums.flac", "Tester - Noise A - Bass.flac", "Tester - Noise A - Music.flac", "Tester - Noise A - Vocals.flac"]);
    }

    let out = ok(&lib, &m, &[f[0], f[1], f[2], "--quality", "traktor", "--dry-run"]);
    assert!(out.contains("Dry run: would write 2 tracks' files") && out.contains("Plain Track.flac: skipped, it has no stems in Traktor"), "{out}");
    let dir = lib.home.join("Music").join("Track Analyzer Stems").join("Four stems");
    assert!(!dir.exists());
    let out = ok(&lib, &m, &[f[0], f[1], f[2], "--quality", "traktor"]);
    assert!(out.contains("from Traktor's stems") && out.contains("Traktor's stems are AAC") && out.contains("Exported 2 tracks (8 files"), "{out}");
    assert!(out.contains("Skipped Plain Track.flac: it has no stems in Traktor (pick Fast or Best for it)"), "{out}");
    for (t, title, from) in [(0usize, "Noise A", 0usize), (1, "Noise B", 300)] {
        for (stem, share) in [("Drums", 0.5f32), ("Bass", 0.25), ("Music", 0.125), ("Vocals", 0.125)] {
            let p = dir.join(format!("Tester - {title} - {stem}.flac"));
            let d = audio::decode(&p).unwrap();
            assert_eq!(d.stereo.len(), 2 * n, "{}", p.display());
            assert!(tag(&p, "TRACK_ANALYZER_STEM_GAIN").is_none());
            let worst = (0..n).flat_map(|i| (0..2).map(move |c| (i, c)))
                .map(|(i, c)| (d.stereo[2 * i + c] - if i < from { 0.0 } else { share * x[t][c][i] }).abs()).fold(0f32, f32::max);
            assert!(worst < 1e-6, "{}: off by {worst}", p.display());
        }
    }
    assert!(ok(&lib, &m, &["--undo"]).contains("8 files"));
    assert!(files(&dir).is_empty());
    // the export remembered both line-ups
    let lined = lib.data.join("traktor-stems.json");
    let Json::Object(kept) = store::pyjson::loads(&std::fs::read_to_string(&lined).unwrap()).unwrap() else { panic!() };
    assert_eq!(kept.len(), 2);
    std::fs::remove_file(&lined).unwrap();

    // Make stems with Traktor's: lined up and remembered, nothing copied; the player plays them from Traktor's files;
    // again: nothing to line up
    let make = |more: &[&str]| {
        let r = lib.command(&[&["stems-cache", "--make", "--quality", "traktor"][..], more].concat()).output().unwrap();
        (r.status.code().unwrap_or(-1), String::from_utf8_lossy(&r.stdout).into_owned() + &String::from_utf8_lossy(&r.stderr))
    };
    let (code, out) = make(&[f[0], f[1], f[2]]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("Traktor's stems, read where they are (nothing copied): 2 tracks to line up") && out.contains("1 without a stem file in Traktor"), "{out}");
    assert!(out.contains("Lined up Traktor's stems for 2 tracks") && out.contains("Traktor's stems in use for 2 tracks, read where they are"), "{out}");
    let cached: Vec<PathBuf> = files(&lib.data.join("stems")).into_iter().filter(|p| !p.ends_with("audio-ids.json")).collect();
    assert!(cached.is_empty() && out.contains("Stems cache: 0 tracks"), "nothing copied into the cache: {cached:?}\n{out}");
    let (code, out) = make(&[f[0], f[1]]);
    assert!(code == 0 && out.contains("Nothing to line up: every track that has stems in Traktor is lined up already."), "{out}");
    let r = lib.command(&["stems-cache", "--quality", "traktor"]).output().unwrap();
    assert!(!r.status.success() && String::from_utf8_lossy(&r.stderr).contains("--quality traktor goes with --make"));
    lib.scan(); // the player plays scanned tracks
    let web = lib.web_with(&[], &[]);
    for (t, from) in [(0usize, 0usize), (1, 300)] {
        let info = web.get(&format!("/api/stems/info?path={}", qs(f[t])));
        assert_eq!(str_of(at(&info, "model")), "traktor", "{info:?}");
        // who made them, from the stem file: NUO Stems names itself (track 0's); a file with no maker is Traktor's.
        // Track 1's entry has no AUDIO_ID, so Traktor itself doesn't link the stem file the app found by its names
        let made = at(&info, "made");
        let by = if t == 0 { "NUO Stems 4.2.0 (mel_vocals_bs_others)" } else { "Traktor (no maker recorded)" };
        assert!(!at(made, "here").truthy() && str_of(at(made, "by")) == by && str_of(at(&info, "quality")) == "traktor", "{info:?}");
        assert!(if t == 0 { str_of(at(made, "when")) == "2026-02-20T15:16:09.127Z" } else { matches!(at(made, "when"), Json::Int(_)) }, "{info:?}");
        assert_eq!(at(&info, "lost").truthy(), t == 1, "{info:?}");
        // Traktor's own (no maker): the player offers better ones; NUO Stems' never
        assert_eq!(at(&info, "traktors_own").truthy(), t == 1, "{info:?}");
        let names: Vec<&str> = list(at(&info, "stems")).iter().map(str_of).collect();
        assert_eq!(names, ["drums", "bass", "other", "vocals"]);
        for (stem, share) in [("drums", 0.5f32), ("bass", 0.25), ("other", 0.125), ("vocals", 0.125)] {
            let (st, head, wav) = web.request_bytes("", "GET", &format!("/api/loop?path={}&start=0&len=1&stem={stem}", qs(f[t])), None);
            assert_eq!(st, 200, "{head}\n{}", String::from_utf8_lossy(&wav));
            let data: Vec<f32> = wav[58..].chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
            assert_eq!(data.len(), 2 * 44_100);
            let worst = (0..44_100).flat_map(|i| (0..2).map(move |c| (i, c)))
                .map(|(i, c)| (data[2 * i + c] - if i < from { 0.0 } else { share * x[t][c][i] }).abs()).fold(0f32, f32::max);
            assert!(worst < 1e-6, "{} {stem}: off by {worst}", f[t]);
        }
    }
    // new tags on track 1 (its audio the same): still lined up
    set_names(&lib.files[1], "Tester", "Noise B (retagged)");
    assert_eq!(str_of(at(&web.get(&format!("/api/stems/info?path={}", qs(f[1]))), "model")), "traktor");
    // Traktor made track 0's stems again (its file changed): forgotten until it's lined up again
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
    std::fs::File::options().write(true).open(&stem_a).unwrap().set_modified(later).unwrap();
    let info = web.get(&format!("/api/stems/info?path={}", qs(f[0])));
    assert!(at(&info, "stems") == &Json::Null && at(&info, "traktor").truthy(), "Traktor has a stem file for it: {info:?}");
    assert!(make(&[f[0]]).1.contains("1 track to line up"));
    assert_eq!(str_of(at(&web.get(&format!("/api/stems/info?path={}", qs(f[0]))), "model")), "traktor");
    // the player opening a track whose Traktor stems aren't lined up: lined up then (the player asks), once
    std::fs::remove_file(&lined).unwrap();
    let info = web.get(&format!("/api/stems/info?path={}", qs(f[0])));
    assert!(at(&info, "stems") == &Json::Null && at(&info, "traktor").truthy(), "{info:?}");
    let (code, r) = web.post("/api/stems/lineup", &body(vec![("path", Json::Str(f[0].into()))]));
    assert_eq!(code, 200, "{r:?}");
    assert_eq!((str_of(at(&r, "model")), list(at(&r, "stems")).len()), ("traktor", 4), "{r:?}");
    let name = stem_a.file_name().unwrap().to_string_lossy().into_owned();
    assert!(std::fs::read_to_string(&lined).unwrap().contains(&name), "remembered");
    // a track Traktor has no stems for: nothing to line up, and the player doesn't try
    let info = web.get(&format!("/api/stems/info?path={}", qs(f[2])));
    assert!(at(&info, "stems") == &Json::Null && !at(&info, "traktor").truthy(), "{info:?}");
    let (code, r) = web.post("/api/stems/lineup", &body(vec![("path", Json::Str(f[2].into()))]));
    assert!(code != 200 && store::pyjson::dumps(&r).contains("Traktor has no stem file for this track"), "{code} {r:?}");
    // Traktor's stem file for track 0 is now another track's: it doesn't fit, and that's kept, so the player says so at
    // once (no measuring each time it opens the track) and Make stems skips it; until the stem file changes
    let tone: Vec<f32> = (0..n).map(|i| (i as f32 * 0.05).sin() * 0.3).collect();
    stem_file(&stem_a, &[tone.clone(), tone], 0, 1000, ("Tester", "Noise A"));
    let info = web.get(&format!("/api/stems/info?path={}", qs(f[0])));
    assert!(at(&info, "stems") == &Json::Null && at(&info, "traktor").truthy() && at(&info, "unfit") == &Json::Null, "{info:?}");
    let (code, r) = web.post("/api/stems/lineup", &body(vec![("path", Json::Str(f[0].into()))]));
    assert_eq!((code, str_of(at(&r, "error"))), (400, "its stem file doesn't match the track (another version of it?)"), "not a bug");
    assert!(std::fs::read_to_string(&lined).unwrap().contains("\"unfit\""), "kept");
    let info = web.get(&format!("/api/stems/info?path={}", qs(f[0])));
    assert!(!at(&info, "traktor").truthy() && str_of(at(&info, "unfit")).contains("doesn't match the track"), "{info:?}");
    let (code, out) = make(&[f[0]]);
    assert!(code != 0 && out.contains("No stems were lined up") && out.contains("its stem file doesn't match the track"), "{out}");
    let setup = web.get("/api/setup");
    assert_eq!(int(at(at(&setup, "stems_cache"), "traktor")), 0, "kept, but not as lined up (the Setup tab's count)");
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(10);
    std::fs::File::options().write(true).open(&stem_a).unwrap().set_modified(later).unwrap();
    let info = web.get(&format!("/api/stems/info?path={}", qs(f[0])));
    assert!(at(&info, "traktor").truthy() && at(&info, "unfit") == &Json::Null, "measured again: {info:?}");

    // Why a track has none (the player says it in place of "None made yet"): two of Traktor's stem files could be
    // track 2's (same artist, title and length: Check and repair… asks which); then Traktor flags it as having stems
    // and none is there. The page's server keeps Traktor's stem list while the collection file stays as it was, so
    // the collection is touched after each change to the folder
    let touch = |s: u64| {
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(s);
        std::fs::File::options().write(true).open(&lib.nml).unwrap().set_modified(later).unwrap();
    };
    let mut e = audio::Encoder::create(&lib.files[2], "flac", audio::Codec::Flac { bits: 24 }, 44_100).unwrap();
    e.push(&x[1][0], &x[1][1]).unwrap();
    e.finish().unwrap();
    set_names(&lib.files[2], "Tester", "Noise C");
    let twins = [root.join("043").join("YYYYYYAYYYYYYBYYYYYYCYYYYYYD.stem.mp4"), root.join("044").join("XXXXXXAXXXXXXBXXXXXXCXXXXXXD.stem.mp4")];
    for t in &twins {
        stem_file(t, &x[1], 0, 0, ("Tester", "Noise C"));
    }
    touch(20);
    let info = web.get(&format!("/api/stems/info?path={}", qs(f[2])));
    assert!(at(&info, "stems") == &Json::Null && int(at(&info, "several")) == 2 && !at(&info, "traktor").truthy() && !at(&info, "gone").truthy(), "{info:?}");
    for t in &twins {
        std::fs::remove_file(t).unwrap();
    }
    let flagged = std::fs::read_to_string(&lib.nml).unwrap();
    let name = lib.files[2].file_name().unwrap().to_str().unwrap();
    let at_entry = flagged.find(&format!("FILE=\"{}\"", esc(name))).expect("track 2's entry");
    let info_at = at_entry + flagged[at_entry..].find("<INFO ").unwrap();
    let v = info_at + flagged[info_at..].find("FLAGS=\"").unwrap() + "FLAGS=\"".len();
    let end = v + flagged[v..].find('"').unwrap();
    let flags = flagged[v..end].parse::<i64>().unwrap() | library::stems::HAS_STEMS;
    std::fs::write(&lib.nml, format!("{}{flags}{}", &flagged[..v], &flagged[end..])).unwrap();
    touch(30);
    let info = web.get(&format!("/api/stems/info?path={}", qs(f[2])));
    assert!(at(&info, "stems") == &Json::Null && at(&info, "gone").truthy() && at(&info, "several") == &Json::Null, "{info:?}");

    // Rekordbox as the DJ app: it makes its stems live on the deck and reads no stem file, so the player has none
    // (not Traktor's, which Rekordbox won't play), and says why
    if rekordbox_running() {
        eprintln!("Rekordbox's player check skipped: Rekordbox is running on this computer");
        return;
    }
    let db = lib.master_db(&[], Some(12400), &[]);
    lib.choose_rekordbox(&db);
    let info = web.get(&format!("/api/stems/info?path={}", qs(f[1])));
    assert!(at(&info, "stems") == &Json::Null && str_of(at(&info, "app")) == "rekordbox", "{info:?}");
    let (st, _, _) = web.request_bytes("", "GET", &format!("/api/loop?path={}&start=0&len=1&stem=drums", qs(f[1])), None);
    assert_eq!(st, 400);
}

/// A stem file's encoder tag, which names the app that made it (NUO Stems: its version, algorithm and the time it
/// made it, as JSON), or none (as Traktor's own separation writes them; the test's files have FFmpeg's).
fn made_by(p: &Path, too: Option<&str>) {
    let mut f = tags::TagFile::open(p, true).unwrap().unwrap();
    let tags::Tags::Mp4(Some(m)) = &mut f.tags else { panic!("{}: no MP4 tags", p.display()) };
    m.items.retain(|(k, _)| k != "\u{a9}too");
    if let Some(t) = too {
        m.set("\u{a9}too", tags::mp4::Val::Text(vec![t.into()]));
    }
    f.save(p).unwrap();
}
