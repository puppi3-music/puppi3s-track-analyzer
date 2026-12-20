//! Traktor's stem file (`.stem.mp4`, NI's layout; 2.1, Phase 5; docs/notes/stems.md "Stem files"), written from a
//! track's stems as Traktor's own separation and NUO Stems write theirs (checked on both, 2026-12-19):
//!
//! - **Five AAC streams**: the mix (the stems' sum: the track as the app decodes it, so the original audio), then
//!   Drums, Bass, Other and Vocals (a model's other stems, SW's guitar and piano, are part of Other). 320 kbps (NUO's
//!   rate; Traktor's own are ~250), no noise substitution (`audio::EncodeOptions::no_pns`), the track's level as it is
//!   (no gain: AAC keeps a peak over full scale, as NUO's files do).
//! - **Lead-in**: each stream states 2112 samples (`PRIMING`), Traktor's own files' figure (Apple's AAC delay, in the
//!   MP4's edit list): FFmpeg's encoder delay plus silence to make it up. A player that goes by the edit list and one
//!   that assumes Apple's delay start at the same sample.
//! - **Traktor's time**: sample 0 of each stream (after the lead-in) is Traktor's time 0 of the track, the decoder's
//!   time plus `grids::audio_offset` (`Options::offset`): an MP3 track's stems start its encoder delay later, as
//!   Traktor's own do.
//! - **The `stem` atom** (`moov/udta/stem`, `stem_atom`): NI's JSON, version 2, the four stems' names and colours,
//!   the mastering DSP's compressor and limiter off, so Traktor plays the stems as they are.
//! - **Tags**: the track's (title, artist, genre, BPM, key, cover) and this app's JSON in the encoder atom (`©too`,
//!   where NUO Stems puts its own): who made it, with which model, from which version of the track.
//! - **Layout as NUO Stems'** (whose files Traktor plays): `M4A ` brand (FFmpeg's ipod muxer), the index (moov) before
//!   the audio, only the mix's track enabled, and no alternate group (FFmpeg puts same-kind tracks in group 1, as
//!   alternatives; NUO's and Traktor's own are in none).
//! - Written into `<name>.part` (its streams first as `<name>.parts/<k>.m4a`) and renamed at the end: a stopped or
//!   failed write leaves nothing under the final name.

use crate::Entry;
use crate::export::{self, Source, Track, Written, STOPPED};
use std::path::{Path, PathBuf};

/// The AAC bit rate (NUO Stems' "aac-320-cbr").
pub const KBPS: u32 = 320;

/// The lead-in each stream states, in samples (Traktor's own stem files' edit list).
pub const PRIMING: usize = 2112;

/// Traktor's stems in its order, with NI's colours (Traktor's and NUO Stems' files have these).
pub const STEMS: [(&str, &str); 4] = [("Drums", "#FD6C38"), ("Bass", "#D232F4"), ("Other", "#00FFAC"), ("Vocals", "#45DAFD")];

/// The `stem` atom's JSON, as Traktor 4.5 writes it (key order and the DSP's values from its own file), the compressor
/// and limiter off.
pub fn stem_atom() -> String {
    let stems: Vec<String> = STEMS.iter().map(|(n, c)| format!(r#"{{"color":"{c}","name":"{n}"}}"#)).collect();
    format!(
        concat!(
            r#"{{"mastering_dsp":{{"compressor":{{"attack":0.003000000026077032,"dry_wet":50,"enabled":false,"hp_cutoff":300,"#,
            r#""input_gain":6,"output_gain":0,"ratio":3,"release":0.300000011920929,"threshold":0}},"#,
            r#""limiter":{{"ceiling":0,"enabled":false,"release":0.001000000047497451,"threshold":0}}}},"#,
            r#""offset":0,"stems":[{}],"version":2}}"#
        ),
        stems.join(",")
    )
}

/// How a stem file is written.
pub struct Options<'a> {
    /// AAC's bit rate (`KBPS`)
    pub kbps: u32,
    /// samples (at the track's rate) put first, or below 0 left out, so the file's sample 0 is Traktor's time 0 of the
    /// track: `grids::audio_offset` of the track
    pub offset: i64,
    /// this app's JSON for the encoder atom (`maker`)
    pub maker: &'a str,
    /// replace a file that's there (else that's an error)
    pub replace: bool,
}

/// The encoder atom's JSON: this app, its version, the model and quality, when, and the track's version the stems
/// are of (Traktor's AUDIO_ID when known, the length), so a stem check can tell a stem of an older version of the track.
pub fn maker(app_version: &str, model: &str, quality: &str, made: &str, audio_id: Option<&str>, samples: usize, rate: u32) -> String {
    let q = |s: &str| store::pyjson::dumps_web(&store::pyjson::Json::Str(s.to_string()));
    let id = audio_id.map_or("null".to_string(), q);
    format!(
        r#"{{"trackAnalyzerVersion":{},"model":{},"quality":{},"datetime":{},"traktorAudioId":{id},"samples":{samples},"rate":{rate}}}"#,
        q(app_version), q(model), q(quality), q(made)
    )
}

/// The rate a stem file is written at: the track's, up to 48 kHz (AAC's highest common rate).
pub fn rate_for(entry: &Entry) -> u32 {
    entry.rate.min(48_000)
}

/// About how many bytes `entry`'s stem file takes.
pub fn estimate_bytes(entry: &Entry, kbps: u32) -> u64 {
    let secs = entry.samples as f64 / f64::from(entry.rate.max(1));
    (secs * f64::from(kbps) * 125.0 * 5.0) as u64
}

fn parts_dir(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(".parts");
    PathBuf::from(s)
}

/// The five streams: the mix (every stem), then Traktor's four (the four-stem profile's Drums, Bass, Music, Vocals).
fn streams(entry: &Entry) -> Result<Vec<(String, Vec<usize>)>, String> {
    let four = export::profile("four").expect("the four-stem profile");
    let outs = export::outputs(four, &entry.stems);
    let get = |n: &str| outs.iter().find(|(s, _)| s == n).map(|(_, v)| v.clone());
    let mut out = vec![("Mix".to_string(), (0..entry.stems.len()).collect::<Vec<_>>())];
    for ((name, _), from) in STEMS.iter().zip(["Drums", "Bass", "Music", "Vocals"]) {
        let src = get(from).ok_or_else(|| format!("the model's stems ({}) have no {}", entry.stems.join(", "), name.to_lowercase()))?;
        out.push((name.to_string(), src));
    }
    Ok(out)
}

/// The lead-in the stem file at `path` states (tags::mp4_lead_in): None for NUO Stems' files.
pub fn stated_lead(path: &Path) -> Option<i64> {
    tags::mp4_lead_in(path)
}

/// Whether this app wrote the stem file at `path`: its encoder tag is `maker`'s JSON (NUO Stems' names nuoStemsVersion;
/// Traktor's own files have none).
pub fn is_ours(path: &Path) -> bool {
    let too = tags::TagFile::open(path, false).ok().flatten().and_then(|t| t.raw_first("\u{a9}too").ok().flatten());
    too.is_some_and(|t| matches!(store::pyjson::loads(t.trim()), Ok(store::pyjson::Json::Object(v)) if v.iter().any(|(k, _)| k == "trackAnalyzerVersion")))
}

/// `entry`'s stems from `src` written as a stem file at `path` (its folder made when missing). `cancel` is asked
/// between blocks: then nothing is left under the final name, and the error is `STOPPED`.
pub fn write(src: &Source, entry: &Entry, track: &Track, o: &Options, path: &Path, cancel: &dyn Fn() -> bool) -> Result<Written, String> {
    if !o.replace && path.exists() {
        return Err(format!("{} is there already", path.display()));
    }
    let outs = streams(entry)?;
    let rate = rate_for(entry);
    let offset = (o.offset as f64 * f64::from(rate) / f64::from(entry.rate.max(1))).round() as i64;
    let part = export::part_of(path);
    let dir = parts_dir(path);
    let done = (|| -> Result<Written, String> {
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
        }
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let files: Vec<PathBuf> = (0..outs.len()).map(|k| dir.join(format!("{k}.m4a"))).collect();
        let opts = audio::EncodeOptions { no_pns: true, priming: Some(PRIMING) };
        let codec = audio::Codec::Aac { kbps: o.kbps };
        // the five encoders at once, a thread each (FFmpeg's AAC encoder runs on one core): the same bytes as one
        // after another, about a fifth of the time
        let opts = &opts;
        std::thread::scope(|sc| -> Result<(), String> {
            let mut sends = vec![];
            let mut jobs = vec![];
            for f in &files {
                let (tx, rx) = std::sync::mpsc::sync_channel::<(Vec<f32>, Vec<f32>)>(4);
                sends.push(tx);
                jobs.push(sc.spawn(move || -> Result<(), String> {
                    let mut e = audio::Encoder::create_with(f, "ipod", codec, rate, opts).map_err(|e| format!("{}: {e}", f.display()))?;
                    for (l, r) in rx {
                        e.push(&l, &r).map_err(|e| e.to_string())?;
                    }
                    e.finish().map_err(|e| e.to_string())
                }));
            }
            // an encoder that failed has dropped its end: the send fails, and its error is the one given
            let sent = (|| -> Result<(), String> {
                if offset > 0 {
                    let z = vec![0f32; offset as usize];
                    for tx in &sends {
                        tx.send((z.clone(), z.clone())).map_err(|_| "an encoder stopped".to_string())?;
                    }
                }
                let mut skip = vec![(-offset).max(0) as usize; outs.len()];
                export::run(src, entry, &outs, rate, cancel, &mut |k, l, r| {
                    let s = skip[k].min(l.len());
                    skip[k] -= s;
                    sends[k].send((l[s..].to_vec(), r[s..].to_vec())).map_err(|_| "an encoder stopped".to_string())
                })
            })();
            drop(sends);
            let mut first = None;
            for j in jobs {
                if let Err(e) = j.join().unwrap_or_else(|_| Err("an encoder failed".into())) {
                    first.get_or_insert(e);
                }
            }
            // stopped first (the encoders then end with what they had); then an encoder's own error over the
            // failed send it caused
            match (first, sent) {
                (_, Err(e)) if e == STOPPED => Err(e),
                (Some(e), _) | (None, Err(e)) => Err(e),
                (None, Ok(())) => Ok(()),
            }
        })?;
        if cancel() {
            return Err(STOPPED.into());
        }
        let inputs: Vec<&Path> = files.iter().map(PathBuf::as_path).collect();
        audio::mux_with(&part, "ipod", &inputs, true).map_err(|e| format!("{}: {e}", part.display()))?;
        no_alternate_group(&part)?;
        tag(&part, track, o.maker)?;
        tags::set_mp4_udta_atom(&part, b"stem", Some(stem_atom().as_bytes())).map_err(|e| format!("the stem atom: {e}"))?;
        std::fs::rename(&part, path).map_err(|e| format!("{}: {e}", path.display()))?;
        let bytes = std::fs::metadata(path).map_or(0, |m| m.len());
        Ok(Written { path: path.to_path_buf(), stem: String::new(), bytes })
    })();
    let _ = std::fs::remove_dir_all(&dir);
    if done.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    done
}

/// The track's tags and this app's encoder JSON.
fn tag(path: &Path, track: &Track, maker: &str) -> Result<(), String> {
    let e = |x: tags::Error| format!("tags: {x}");
    let mut f = tags::TagFile::open(path, true).map_err(e)?.ok_or("tags: a file the tags can't read")?;
    if !f.has_tags() {
        f.add_tags();
    }
    if !track.artist.is_empty() {
        f.set("artist", Some(&track.artist)).map_err(e)?;
    }
    if !track.title.is_empty() {
        f.set("title", Some(&track.title)).map_err(e)?;
    }
    for (k, v) in &track.tags {
        f.set(k, Some(v)).map_err(e)?;
    }
    f.set_mp4_text("\u{a9}too", Some(maker)).map_err(e)?;
    if let Some(c) = &track.cover {
        let _ = f.set_cover(c); // a cover that isn't JPEG or PNG is left out
    }
    f.save(path).map_err(e)
}

/// Every track's `tkhd` alternate group set to 0 (none), in place.
fn no_alternate_group(path: &Path) -> Result<(), String> {
    let e = |x: std::io::Error| format!("{}: {x}", path.display());
    let mut d = std::fs::read(path).map_err(e)?;
    let top = tags::mp4::atoms(&d).map_err(|x| format!("{}: {x}", path.display()))?;
    let mut at = vec![];
    for moov in top.iter().filter(|a| &a.name == b"moov") {
        for trak in moov.children.iter().flatten().filter(|a| &a.name == b"trak") {
            for tkhd in trak.children.iter().flatten().filter(|a| &a.name == b"tkhd") {
                let o = tkhd.data_offset as usize;
                // after version/flags, the times, id and duration (32-bit in version 0, else 64), 8 reserved, the layer
                let skip = if d.get(o) == Some(&0) { 34 } else { 46 };
                at.push(o + skip);
            }
        }
    }
    if at.is_empty() {
        return Err(format!("{}: no tracks", path.display()));
    }
    for i in at {
        if i + 2 > d.len() {
            return Err(format!("{}: a short tkhd", path.display()));
        }
        d[i..i + 2].copy_from_slice(&[0, 0]);
    }
    std::fs::write(path, &d).map_err(e)
}
