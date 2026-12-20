//! Exports (2.1, Phase 4; docs/notes/stems.md, "Exports"): a track's cached stems written as files for a DAW, a DJ app
//! or a player. What's written comes from two tables: a profile says which stems each file sums, a format how it's
//! stored.
//! - At the source's rate, or 44.1 kHz (crates/resample); Opus is 48 kHz.
//! - Float formats get the sums as they are. Fixed-point and lossy ones get one gain for all of the track's files when
//!   any of them would clip (16-bit: room for the dither; lossy: 1 dB for the encoder's overshoot), in 0.01 dB steps
//!   and written to a tag (`TRACK_ANALYZER_STEM_GAIN`), so the files still add up to the gain times the track.
//! - 16-bit gets TPDF dither, the same on every run (seeded by the track and the file); 24-bit is rounded (the cache's
//!   stems are on its grid already, so a 24-bit export at gain 1 is exact).
//! - Each file gets the track's artist, title (with the stem's name: "… (Drums)"), genre, BPM, key and cover, and the
//!   stem's name (`TRACK_ANALYZER_STEM`). Its name comes from a template, made safe for any drive.
//! - Read and written a block at a time, so memory stays flat whatever the length; each file is written as
//!   `<name>.part`, tagged, then renamed: a stopped or failed export leaves no file under its final name.
//! - The stems come from the cache, or from a stem file Traktor reads (`Source::StemFile`: made by Traktor or NUO
//!   Stems), lined up with the track by the caller and cut to its length.
use crate::{Cache, Entry};
use std::path::{Path, PathBuf};

/// The tag that names a file's stem ("Drums"), and the one with the shared gain ("-1.23 dB"; none: 0 dB).
pub const STEM_TAG: &str = "TRACK_ANALYZER_STEM";
pub const GAIN_TAG: &str = "TRACK_ANALYZER_STEM_GAIN";
/// The file names' template: the parts between " - " that come out empty are left out.
pub const TEMPLATE: &str = "{artist} - {title} - {bpm} - {camelot} - {stem}";
/// What `export` answers when `cancel` said stop.
pub const STOPPED: &str = "stopped";
const BLOCK: usize = 1 << 16;

/// How the files are stored.
#[derive(Debug)]
pub struct Format {
    pub key: &'static str,
    pub label: &'static str,
    pub ext: &'static str,
    /// FFmpeg's muxer
    pub muxer: &'static str,
    /// with the default bit rate for the lossy ones
    pub codec: audio::Codec,
    /// offered on the page's Full view only (the lossy ones: their stems add up only approximately)
    pub full_only: bool,
}

use audio::Codec::{Aac, Alac, Flac, Mp3, Opus, Pcm};

pub const FORMATS: &[Format] = &[
    Format { key: "wav16", label: "WAV 16-bit", ext: "wav", muxer: "wav", codec: Pcm { bits: 16, float: false, big_endian: false }, full_only: false },
    Format { key: "wav24", label: "WAV 24-bit", ext: "wav", muxer: "wav", codec: Pcm { bits: 24, float: false, big_endian: false }, full_only: false },
    Format { key: "wav32f", label: "WAV 32-bit float", ext: "wav", muxer: "wav", codec: Pcm { bits: 32, float: true, big_endian: false }, full_only: false },
    Format { key: "aiff16", label: "AIFF 16-bit", ext: "aiff", muxer: "aiff", codec: Pcm { bits: 16, float: false, big_endian: true }, full_only: false },
    Format { key: "aiff24", label: "AIFF 24-bit", ext: "aiff", muxer: "aiff", codec: Pcm { bits: 24, float: false, big_endian: true }, full_only: false },
    Format { key: "flac16", label: "FLAC 16-bit", ext: "flac", muxer: "flac", codec: Flac { bits: 16 }, full_only: false },
    Format { key: "flac24", label: "FLAC 24-bit", ext: "flac", muxer: "flac", codec: Flac { bits: 24 }, full_only: false },
    Format { key: "alac16", label: "ALAC 16-bit (.m4a)", ext: "m4a", muxer: "ipod", codec: Alac { bits: 16 }, full_only: false },
    Format { key: "alac24", label: "ALAC 24-bit (.m4a)", ext: "m4a", muxer: "ipod", codec: Alac { bits: 24 }, full_only: false },
    Format { key: "aac", label: "AAC (.m4a)", ext: "m4a", muxer: "ipod", codec: Aac { kbps: 256 }, full_only: true },
    Format { key: "mp3", label: "MP3", ext: "mp3", muxer: "mp3", codec: Mp3 { kbps: 320 }, full_only: true },
    Format { key: "opus", label: "Opus", ext: "opus", muxer: "opus", codec: Opus { kbps: 256 }, full_only: true },
    // the traktor profile's only format, and that profile's only (`fits`): stems::stemfile
    Format { key: "stem", label: "Traktor stem file (AAC)", ext: "stem.mp4", muxer: "ipod", codec: Aac { kbps: 320 }, full_only: false },
];

/// Whether `f` is a format of `p`: a stem file only for the traktor profile, which takes nothing else.
pub fn fits(p: &Profile, f: &Format) -> bool {
    (p.key == "traktor") == (f.key == "stem")
}

pub fn format(key: &str) -> Option<&'static Format> {
    FORMATS.iter().find(|f| f.key == key)
}

impl Format {
    /// The codec at `kbps` (lossy formats; others ignore it).
    pub fn codec_at(&self, kbps: Option<u32>) -> audio::Codec {
        match (self.codec, kbps) {
            (Aac { .. }, Some(k)) => Aac { kbps: k },
            (Mp3 { .. }, Some(k)) => Mp3 { kbps: k },
            (Opus { .. }, Some(k)) => Opus { kbps: k },
            (c, _) => c,
        }
    }

    pub fn lossy(&self) -> bool {
        self.codec.lossy()
    }
}

/// Which stems one file sums.
#[derive(Debug)]
pub enum Pick {
    /// one file per stem, named after it
    Each,
    /// these stems (all of them must be there)
    Only(&'static [&'static str]),
    /// every stem but these (at least one of them must be there)
    AllBut(&'static [&'static str]),
    /// the stems no `Only` file of the profile takes
    Rest,
}

#[derive(Debug)]
pub struct Out {
    pub name: &'static str,
    pub pick: Pick,
}

/// What an export writes.
#[derive(Debug)]
pub struct Profile {
    pub key: &'static str,
    pub label: &'static str,
    pub outs: &'static [Out],
    /// the files in a folder of their own per track (a DAW's set)
    pub folder_per_track: bool,
    /// the format it starts with
    pub format: &'static str,
    /// its files add up to the track (else: single versions, like an instrumental)
    pub set: bool,
}

pub const PROFILES: &[Profile] = &[
    Profile {
        key: "four",
        label: "Four stems: drums, bass, music, vocals",
        outs: &[
            Out { name: "Drums", pick: Pick::Only(&["drums"]) },
            Out { name: "Bass", pick: Pick::Only(&["bass"]) },
            Out { name: "Music", pick: Pick::Rest },
            Out { name: "Vocals", pick: Pick::Only(&["vocals"]) },
        ],
        folder_per_track: false,
        format: "flac24",
        set: true,
    },
    Profile { key: "full", label: "Every stem the model makes", outs: &[Out { name: "", pick: Pick::Each }], folder_per_track: false, format: "flac24", set: true },
    Profile { key: "ableton", label: "Ableton Live: a folder per track", outs: &[Out { name: "", pick: Pick::Each }], folder_per_track: true, format: "wav32f", set: true },
    Profile {
        key: "dj-tools",
        label: "DJ tools: instrumental, acapella, drums + bass, drumless",
        outs: &[
            Out { name: "Instrumental", pick: Pick::AllBut(&["vocals"]) },
            Out { name: "Acapella", pick: Pick::Only(&["vocals"]) },
            Out { name: "Drums + Bass", pick: Pick::Only(&["drums", "bass"]) },
            Out { name: "Drumless", pick: Pick::AllBut(&["drums"]) },
        ],
        folder_per_track: false,
        format: "aiff24",
        set: false,
    },
    Profile {
        key: "traktor",
        label: "Traktor stem file: the track and its four stems in one .stem.mp4",
        outs: &[Out { name: "", pick: Pick::Rest }],
        folder_per_track: false,
        format: "stem",
        set: true,
    },
];

pub fn profile(key: &str) -> Option<&'static Profile> {
    PROFILES.iter().find(|p| p.key == key)
}

/// "other" -> "Other".
fn title_case(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

/// The files of `p` for a model's `stems`: each one's name and the stems it sums (indexes into `stems`). A file whose
/// stems the model doesn't make is left out, as is one that would be the whole track.
pub fn outputs(p: &Profile, stems: &[String]) -> Vec<(String, Vec<usize>)> {
    let idx = |n: &str| stems.iter().position(|s| s == n);
    let taken: Vec<usize> = p.outs.iter().filter_map(|o| match o.pick {
        Pick::Only(names) => Some(names.iter().filter_map(|n| idx(n)).collect::<Vec<_>>()),
        _ => None,
    }).flatten().collect();
    let mut out = vec![];
    for o in p.outs {
        match o.pick {
            Pick::Each => out.extend(stems.iter().enumerate().map(|(i, s)| (title_case(s), vec![i]))),
            Pick::Only(names) => {
                let got: Vec<usize> = names.iter().filter_map(|n| idx(n)).collect();
                if got.len() == names.len() {
                    out.push((o.name.to_string(), got));
                }
            }
            Pick::AllBut(names) => {
                let left: Vec<usize> = (0..stems.len()).filter(|i| !names.contains(&stems[*i].as_str())).collect();
                if left.len() < stems.len() && !left.is_empty() {
                    out.push((o.name.to_string(), left));
                }
            }
            Pick::Rest => {
                let left: Vec<usize> = (0..stems.len()).filter(|i| !taken.contains(i)).collect();
                if !left.is_empty() {
                    out.push((o.name.to_string(), left));
                }
            }
        }
    }
    out
}

/// What a track's files are tagged and named with.
#[derive(Clone, Debug, Default)]
pub struct Track {
    pub artist: String,
    pub title: String,
    /// more tags, by the tags crate's easy keys: genre, bpm, initialkey
    pub tags: Vec<(String, String)>,
    /// more template fields: bpm, camelot, key
    pub fields: Vec<(String, String)>,
    /// JPEG or PNG
    pub cover: Option<Vec<u8>>,
}

/// What to write, and how.
pub struct Options<'a> {
    pub profile: &'static Profile,
    pub format: &'static Format,
    /// the lossy formats' bit rate (None: the format's)
    pub kbps: Option<u32>,
    /// None: the source's rate
    pub rate: Option<u32>,
    pub template: &'a str,
    /// replace a file that's there (else that's an error)
    pub replace: bool,
    /// a stem file (the traktor profile): the samples put first so its time is Traktor's (`stemfile::Options::offset`)
    pub offset: i64,
    /// a stem file: this app's encoder JSON (`stemfile::maker`)
    pub maker: &'a str,
}

/// `template` for one file, from {artist}, {title}, {stem}, {profile} and the track's fields ({bpm}, {camelot},
/// {key}): the parts between " - " that come out empty are left out. Err: a placeholder it doesn't know, or a `{`
/// left open.
pub fn name(template: &str, track: &Track, stem: &str, profile: &str) -> Result<String, String> {
    let field = |k: &str| -> Option<String> {
        match k {
            "artist" => Some(track.artist.clone()),
            "title" => Some(track.title.clone()),
            "stem" => Some(stem.to_string()),
            "profile" => Some(profile.to_string()),
            _ => track.fields.iter().find(|(f, _)| f == k).map(|(_, v)| v.clone())
                .or_else(|| ["bpm", "camelot", "key"].contains(&k).then(String::new)),
        }
    };
    let mut parts = vec![];
    for part in template.split(" - ") {
        let mut out = String::new();
        let mut rest = part;
        while let Some(a) = rest.find('{') {
            out.push_str(&rest[..a]);
            let b = rest[a..].find('}').ok_or_else(|| format!("a {{ without its }} in {template:?}"))? + a;
            let k = &rest[a + 1..b];
            out.push_str(&field(k).ok_or_else(|| format!("{{{k}}} isn't a name's field: use {{artist}}, {{title}}, {{bpm}}, {{camelot}}, {{key}}, {{stem}} or {{profile}}"))?);
            rest = &rest[b + 1..];
        }
        out.push_str(rest);
        if !out.trim().is_empty() {
            parts.push(out.trim().to_string());
        }
    }
    Ok(parts.join(" - "))
}

/// The longest name `safe` gives, in bytes (without the file's ending).
const NAME_BYTES: usize = 150;

/// `name` with what no drive takes swapped out (Windows and FAT rules, so a USB stick takes it too): `<>:"/\|?*` and
/// control characters become "-" (a run of them one), no spaces or dots at either end. As long as it comes.
fn clean(name: &str) -> String {
    let mut out = String::new();
    let mut run = false;
    for c in name.chars() {
        if "<>:\"/\\|?*".contains(c) || (c as u32) < 0x20 {
            if !run {
                out.push('-');
            }
            run = true;
        } else {
            out.push(c);
            run = false;
        }
    }
    out.trim_matches(|c: char| c == ' ' || c == '.').to_string()
}

/// A name any drive takes: `clean`, at most 150 bytes, not a name Windows reserves.
pub fn safe(name: &str) -> String {
    let mut s = clean(name);
    if s.len() > NAME_BYTES {
        let mut end = NAME_BYTES;
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        s.truncate(end);
        s = s.trim_end_matches([' ', '.']).to_string();
    }
    let stem = s.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str())
        || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.as_bytes()[3].is_ascii_digit());
    if s.is_empty() {
        "Track".into()
    } else if reserved {
        format!("_{s}")
    } else {
        s
    }
}

/// One file's name from `template`, safe for any drive. A name over `safe`'s length has its title cut short, then its
/// artist, so what comes after them stays: cut at the end, the stem's name would go and a track's files would all
/// get one name.
fn fitted(template: &str, track: &Track, stem: &str, profile: &str) -> Result<String, String> {
    let n = name(template, track, stem, profile)?;
    if clean(&n).len() <= NAME_BYTES {
        return Ok(safe(&n));
    }
    let mut t = Track { artist: track.artist.clone(), title: track.title.clone(), fields: track.fields.clone(), ..Default::default() };
    loop {
        let n = name(template, &t, stem, profile)?;
        let over = clean(&n).len().saturating_sub(NAME_BYTES);
        let cut = if t.title.len() >= t.artist.len() { &mut t.title } else { &mut t.artist };
        if over == 0 || cut.is_empty() {
            return Ok(safe(&n)); // it fits, or the rest of the template alone is too long
        }
        let mut end = cut.len().saturating_sub(over);
        while !cut.is_char_boundary(end) {
            end -= 1;
        }
        cut.truncate(end);
        let kept = cut.trim_end().len();
        cut.truncate(kept);
    }
}

/// One file to write: its stem's name, the stems it sums, where.
#[derive(Clone, Debug)]
pub struct Planned {
    pub stem: String,
    pub sources: Vec<usize>,
    pub path: PathBuf,
}

/// The files an export of `entry` writes into `dir` (a profile with a folder per track: into its folder there).
pub fn plan(entry: &Entry, track: &Track, o: &Options, dir: &Path) -> Result<Vec<Planned>, String> {
    let outs = outputs(o.profile, &entry.stems);
    if outs.is_empty() {
        return Err(format!("the model's stems ({}) make none of {}'s files", entry.stems.join(", "), o.profile.key));
    }
    let dir = if o.profile.folder_per_track { dir.join(safe(&name("{artist} - {title}", track, "", "")?)) } else { dir.to_path_buf() };
    let mut out: Vec<Planned> = vec![];
    for (stem, sources) in outs {
        let n = fitted(o.template, track, &stem, o.profile.key)?;
        let path = dir.join(format!("{n}.{}", o.format.ext));
        if out.iter().any(|p| p.path == path) {
            // with {stem} in it, only its own text can have pushed the stem's name past the cut
            return Err(if o.template.contains("{stem}") {
                format!("the name template is too long: names are cut at {NAME_BYTES} bytes, and its own text leaves no room for the \
                         stem's name. Shorten it")
            } else {
                format!("the name template gives two files the same name ({n}): put {{stem}} in it")
            });
        }
        out.push(Planned { stem, sources, path });
    }
    Ok(out)
}

/// The rate the files are written at.
fn rate_of(entry: &Entry, o: &Options) -> u32 {
    match o.format.codec {
        Opus { .. } => 48_000,
        _ => o.rate.unwrap_or(entry.rate),
    }
}

/// About how many bytes an export of `entry` takes (for the page's preview; FLAC and ALAC at 60 % of PCM).
pub fn estimate_bytes(entry: &Entry, o: &Options, files: usize) -> u64 {
    let secs = entry.samples as f64 / f64::from(entry.rate);
    let rate = f64::from(rate_of(entry, o));
    let per_sec = match o.format.codec_at(o.kbps) {
        Pcm { bits, .. } => rate * 2.0 * f64::from(bits) / 8.0,
        Flac { bits } | Alac { bits } => rate * 2.0 * f64::from(bits) / 8.0 * 0.6,
        Aac { kbps } | Mp3 { kbps } | Opus { kbps } => f64::from(kbps) * 125.0,
        audio::Codec::WavPackFloat => rate * 8.0 * 0.6,
    };
    // a stem file holds five streams: the mix and four stems
    let streams = if o.format.key == "stem" { 5.0 } else { 1.0 };
    (secs * per_sec * streams * files as f64) as u64
}

/// The largest sample a format takes without clipping, after the gain: None for float.
fn ceiling(c: audio::Codec) -> Option<f64> {
    match c.int_bits() {
        Some(16) => Some(1.0 - 2.0 / 32768.0), // the dither adds up to 1 step either way
        Some(b) => Some(1.0 - 1.0 / f64::from(1u32 << (b - 1))),
        None if c.lossy() => Some(10f64.powf(-1.0 / 20.0)),
        None => None,
    }
}

/// The shared gain in dB for a peak: 0 when it fits under `top`, else just enough, rounded down to 0.01 dB (so the
/// tag's value undoes it exactly).
fn gain_for(peak: f32, top: f64) -> f64 {
    let p = f64::from(peak);
    if p <= top {
        return 0.0;
    }
    (20.0 * (top / p).log10() * 100.0).floor() / 100.0
}

/// TPDF dither: the difference of two uniform numbers, from a seed (splitmix64), so a file is the same every time.
struct Dither(u64);

impl Dither {
    fn new(track: &str, stem: &str) -> Dither {
        // FNV-1a
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in track.bytes().chain([0]).chain(stem.bytes()) {
            h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        }
        Dither(h)
    }

    fn uniform(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }

    fn tpdf(&mut self) -> f64 {
        self.uniform() - self.uniform()
    }
}

/// The gain, then for integer formats the dither (16-bit) and the format's grid.
fn shape(x: &[f32], g: f64, bits: Option<u32>, d: &mut Dither) -> Vec<f32> {
    match bits {
        None if g == 1.0 => x.to_vec(),
        None => x.iter().map(|&v| (f64::from(v) * g) as f32).collect(),
        Some(b) => {
            let full = f64::from(1u32 << (b - 1));
            x.iter().map(|&v| {
                let mut y = f64::from(v) * g * full;
                if b == 16 {
                    y += d.tpdf();
                }
                (y.round().clamp(-full, full - 1.0) / full) as f32
            }).collect()
        }
    }
}

/// Where an export's stems are read from.
pub enum Source<'a> {
    /// the stems cache (`entry` is one of its entries)
    Cache(&'a Cache),
    /// a stem file (stream 0 the mix, then `STEM_FILE_STEMS`) lined up with the track: `lead` samples dropped from
    /// its start (below 0: that much silence put first), then cut, or filled with silence, to `entry.samples`
    StemFile { path: &'a Path, lead: i64 },
}

/// A stem file's stems, streams 1 to 4 in order: NI's layout, which Traktor and NUO Stems write.
pub const STEM_FILE_STEMS: [&str; 4] = ["drums", "bass", "other", "vocals"];

/// One stem as `run` reads it: the cache's file as it is, or a stem file's stream lined up and cut to the track.
struct Src {
    r: audio::Reader,
    /// silence still to give first
    pad: usize,
    /// samples still to give (None: what the file holds)
    left: Option<usize>,
}

impl Src {
    fn read(&mut self, n: usize) -> Result<[Vec<f32>; 2], String> {
        let Some(left) = self.left else { return self.r.read(n).map_err(|e| e.to_string()) };
        let n = n.min(left);
        let z = self.pad.min(n);
        let mut out = [vec![0f32; z], vec![0f32; z]];
        self.pad -= z;
        if n > z {
            let [l, r] = self.r.read(n - z).map_err(|e| e.to_string())?;
            out[0].extend(l);
            out[1].extend(r);
            // a stream that ends before the track: silence
            out[0].resize(n, 0.0);
            out[1].resize(n, 0.0);
        }
        self.left = Some(left - n);
        Ok(out)
    }
}

/// A stem file's four stems (streams 1 to 4), each lined up by `lead` and cut or filled to `samples`.
fn stem_file_srcs(path: &Path, lead: i64, samples: usize) -> Result<Vec<Src>, String> {
    STEM_FILE_STEMS.iter().map(|s| stem_file_src(path, s, lead, samples, 0)).collect()
}

/// One stem of a stem file, lined up by `lead` and cut or filled to `samples`, from the track's sample `from`.
fn stem_file_src(path: &Path, stem: &str, lead: i64, samples: usize, from: usize) -> Result<Src, String> {
    let i = STEM_FILE_STEMS.iter().position(|s| *s == stem).ok_or_else(|| format!("a stem file has no {stem} stem"))?;
    let mut r = audio::Reader::open_nth(path, i + 1).map_err(|e| format!("the {stem} stem: {e}"))?;
    let at = lead + from as i64; // the file's sample where the track's `from` is
    if at > 0 {
        r.seek(at as usize).map_err(|e| format!("the {stem} stem: {e}"))?;
    }
    Ok(Src { r, pad: (-at).max(0) as usize, left: Some(samples.saturating_sub(from)) })
}

/// A stem of a stem file Traktor has, read where it is (no copy), lined up with its track as `Source::StemFile` is:
/// the player and loop parts read the stems Traktor made this way.
pub struct StemFileReader(Src);

impl StemFileReader {
    /// `stem` of the file at `path` (one of `STEM_FILE_STEMS`), from the track's sample `from`; `lead` and `samples`
    /// as `Source::StemFile` has them.
    pub fn open(path: &Path, stem: &str, lead: i64, samples: usize, from: usize) -> Result<Self, String> {
        stem_file_src(path, stem, lead, samples, from).map(Self)
    }

    /// The next `n` samples (fewer at the track's end), left and right.
    pub fn read(&mut self, n: usize) -> Result<[Vec<f32>; 2], String> {
        self.0.read(n)
    }

    /// The file's rate.
    pub fn rate(&self) -> u32 {
        self.0.r.rate()
    }
}

/// Each file's samples at `rate`, a block at a time, to `each(file, left, right)`: the stems read from `src` and
/// summed in f64 (so a sum of stems on the 2^-23 grid stays exact), then resampled when `rate` isn't the source's.
pub(crate) fn run(src: &Source, entry: &Entry, outs: &[(String, Vec<usize>)], rate: u32, cancel: &dyn Fn() -> bool,
       each: &mut dyn FnMut(usize, &[f32], &[f32]) -> Result<(), String>) -> Result<(), String> {
    let mut readers = match src {
        Source::Cache(cache) => entry.stems.iter().map(|s| {
            let r = audio::Reader::open(&cache.stem_file(entry, s)).map_err(|e| format!("the {s} stem: {e}"))?;
            Ok(Src { r, pad: 0, left: None })
        }).collect::<Result<Vec<_>, String>>()?,
        Source::StemFile { path, lead } => stem_file_srcs(path, *lead, entry.samples)?,
    };
    for (one, s) in readers.iter().zip(&entry.stems) {
        if one.r.rate() != entry.rate {
            return Err(format!("the {s} stem is at {} Hz, not {}", one.r.rate(), entry.rate));
        }
    }
    let rs = (rate != entry.rate).then(|| resample::ResampleFrac::new(entry.rate, rate));
    let mut streams: Vec<[resample::Stream; 2]> = match &rs {
        Some(r) => outs.iter().map(|_| [r.stream(), r.stream()]).collect(),
        None => vec![],
    };
    let mut total = 0usize;
    loop {
        if cancel() {
            return Err(STOPPED.into());
        }
        let mut blocks = Vec::with_capacity(readers.len());
        for r in &mut readers {
            blocks.push(r.read(BLOCK)?);
        }
        let n = blocks[0][0].len();
        if blocks.iter().any(|b| b[0].len() != n) {
            return Err("the stems' files differ in length".into());
        }
        if n == 0 {
            break;
        }
        total += n;
        for (k, (_, src)) in outs.iter().enumerate() {
            let sum = |c: usize| -> Vec<f32> {
                (0..n).map(|i| src.iter().map(|&s| f64::from(blocks[s][c][i])).sum::<f64>() as f32).collect()
            };
            let (l, r) = (sum(0), sum(1));
            match streams.get_mut(k) {
                Some([a, b]) => each(k, &a.push(&l), &b.push(&r))?,
                None => each(k, &l, &r)?,
            }
        }
    }
    if total != entry.samples {
        return Err(format!("the stems' files hold {total} samples, not {}", entry.samples));
    }
    for (k, [a, b]) in streams.into_iter().enumerate() {
        each(k, &a.finish(), &b.finish())?;
    }
    Ok(())
}

pub(crate) fn part_of(p: &Path) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(".part");
    PathBuf::from(s)
}

/// The track's tags, the stem's name and the shared gain in a written file.
fn tag(path: &Path, track: &Track, stem: &str, gain_db: f64) -> Result<(), String> {
    let e = |x: tags::Error| format!("tags: {x}");
    let mut f = tags::TagFile::open(path, true).map_err(e)?.ok_or("tags: a file the tags can't read")?;
    if !f.has_tags() {
        f.add_tags();
    }
    if !track.artist.is_empty() {
        f.set("artist", Some(&track.artist)).map_err(e)?;
    }
    let title = if track.title.is_empty() { stem.to_string() } else { format!("{} ({stem})", track.title) };
    f.set("title", Some(&title)).map_err(e)?;
    for (k, v) in &track.tags {
        f.set(k, Some(v)).map_err(e)?;
    }
    f.set_custom(STEM_TAG, Some(stem)).map_err(e)?;
    if gain_db != 0.0 {
        f.set_custom(GAIN_TAG, Some(&format!("{gain_db:.2} dB"))).map_err(e)?;
    }
    if let Some(c) = &track.cover {
        let _ = f.set_cover(c); // a cover that isn't JPEG or PNG is left out
    }
    f.save(path).map_err(e)
}

/// A written file.
#[derive(Clone, Debug)]
pub struct Written {
    pub path: PathBuf,
    pub stem: String,
    pub bytes: u64,
}

#[derive(Clone, Debug)]
pub struct Exported {
    pub files: Vec<Written>,
    /// the shared gain (0: none)
    pub gain_db: f64,
    pub rate: u32,
}

/// `entry`'s stems from `cache` written as `o` says into `dir` (made when missing). `cancel` is asked between
/// blocks: then nothing is left under a final name, and the error is `STOPPED`.
pub fn export(cache: &Cache, entry: &Entry, track: &Track, o: &Options, dir: &Path, cancel: &dyn Fn() -> bool) -> Result<Exported, String> {
    export_from(&Source::Cache(cache), entry, track, o, dir, cancel)
}

/// `export` with the stems read from `src`.
pub fn export_from(src: &Source, entry: &Entry, track: &Track, o: &Options, dir: &Path, cancel: &dyn Fn() -> bool) -> Result<Exported, String> {
    if !fits(o.profile, o.format) {
        return Err(format!("{} isn't a format of {}", o.format.key, o.profile.key));
    }
    let planned = plan(entry, track, o, dir)?;
    if o.profile.key == "traktor" {
        let so = crate::stemfile::Options { kbps: o.kbps.unwrap_or(crate::stemfile::KBPS), offset: o.offset, maker: o.maker, replace: o.replace };
        let w = crate::stemfile::write(src, entry, track, &so, &planned[0].path, cancel)?;
        if let Source::Cache(cache) = src {
            cache.mark_used(entry);
        }
        return Ok(Exported { files: vec![w], gain_db: 0.0, rate: crate::stemfile::rate_for(entry) });
    }
    if !o.replace
        && let Some(p) = planned.iter().find(|p| p.path.exists())
    {
        return Err(format!("{} is there already", p.path.display()));
    }
    let codec = o.format.codec_at(o.kbps);
    let rate = rate_of(entry, o);
    let outs: Vec<(String, Vec<usize>)> = planned.iter().map(|p| (p.stem.clone(), p.sources.clone())).collect();
    let gain_db = match ceiling(codec) {
        None => 0.0,
        Some(top) => {
            let mut peak = 0f32;
            run(src, entry, &outs, rate, cancel, &mut |_, l, r| {
                peak = l.iter().chain(r).fold(peak, |m, x| m.max(x.abs()));
                Ok(())
            })?;
            gain_for(peak, top)
        }
    };
    let g = 10f64.powf(gain_db / 20.0);
    let parts: Vec<PathBuf> = planned.iter().map(|p| part_of(&p.path)).collect();
    let written = (|| -> Result<Vec<Written>, String> {
        if let Some(d) = planned[0].path.parent() {
            std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
        }
        let mut encs = vec![];
        for p in &parts {
            encs.push(audio::Encoder::create(p, o.format.muxer, codec, rate).map_err(|e| format!("{}: {e}", p.display()))?);
        }
        let mut dither: Vec<Dither> = planned.iter().map(|p| Dither::new(&entry.id, &p.stem)).collect();
        let bits = codec.int_bits();
        run(src, entry, &outs, rate, cancel, &mut |k, l, r| {
            let (l, r) = (shape(l, g, bits, &mut dither[k]), shape(r, g, bits, &mut dither[k]));
            encs[k].push(&l, &r).map_err(|e| e.to_string())
        })?;
        for e in encs {
            e.finish().map_err(|e| e.to_string())?;
        }
        if cancel() {
            return Err(STOPPED.into());
        }
        for (p, part) in planned.iter().zip(&parts) {
            tag(part, track, &p.stem, gain_db)?;
        }
        let mut out: Vec<Written> = vec![];
        for (p, part) in planned.iter().zip(&parts) {
            if let Err(e) = std::fs::rename(part, &p.path) {
                // the ones renamed already go too: a failed export leaves no file under its final name
                for w in &out {
                    let _ = std::fs::remove_file(&w.path);
                }
                return Err(format!("{}: {e}", p.path.display()));
            }
            let bytes = std::fs::metadata(&p.path).map_or(0, |m| m.len());
            out.push(Written { path: p.path.clone(), stem: p.stem.clone(), bytes });
        }
        Ok(out)
    })();
    match written {
        Ok(files) => {
            if let Source::Cache(cache) = src {
                cache.mark_used(entry);
            }
            Ok(Exported { files, gain_db, rate })
        }
        Err(e) => {
            for p in &parts {
                let _ = std::fs::remove_file(p);
            }
            Err(e)
        }
    }
}

/// The samples decode keeps before a file's audio: AAC's priming and Opus's pre-skip (as PyAV does); none else.
pub fn decode_delay(c: audio::Codec) -> usize {
    match c {
        Aac { .. } => 1024,
        Opus { .. } => 312,
        _ => 0,
    }
}

/// The null test, in dBFS RMS over both channels: `track` (interleaved stereo at the files' rate, as the app
/// decodes it) against the files summed, each decoded with its first `delay` samples dropped and the shared gain
/// undone. -inf: the same to the bit.
pub fn residual(track: &[f32], files: &[PathBuf], gain_db: f64, delay: usize) -> Result<f64, String> {
    let mut sum = vec![0f64; track.len()];
    for f in files {
        let d = audio::decode(f).map_err(|e| format!("{}: {e}", f.display()))?;
        let got = d.stereo.get(2 * delay..2 * delay + track.len())
            .ok_or_else(|| format!("{}: {} samples, short of {}", f.display(), d.stereo.len() / 2, track.len() / 2 + delay))?;
        for (s, x) in sum.iter_mut().zip(got) {
            *s += f64::from(*x);
        }
    }
    let undo = 10f64.powf(-gain_db / 20.0);
    let err: f64 = sum.iter().zip(track).map(|(s, t)| (s * undo - f64::from(*t)).powi(2)).sum();
    Ok(10.0 * (err / track.len().max(1) as f64).log10())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn profiles_pick_their_stems() {
        let four = names(&["vocals", "bass", "drums", "other"]);
        let six = names(&["bass", "drums", "other", "vocals", "guitar", "piano"]);
        let p = |k: &str, s: &[String]| outputs(profile(k).unwrap(), s);
        assert_eq!(p("four", &four), vec![("Drums".into(), vec![2]), ("Bass".into(), vec![1]), ("Music".into(), vec![3]), ("Vocals".into(), vec![0])]);
        assert_eq!(p("four", &six)[2], ("Music".into(), vec![2, 4, 5]), "music: everything but drums, bass and vocals");
        assert_eq!(p("full", &six).iter().map(|o| o.0.as_str()).collect::<Vec<_>>(), ["Bass", "Drums", "Other", "Vocals", "Guitar", "Piano"]);
        assert_eq!(p("dj-tools", &four), vec![("Instrumental".into(), vec![1, 2, 3]), ("Acapella".into(), vec![0]),
                                              ("Drums + Bass".into(), vec![2, 1]), ("Drumless".into(), vec![0, 1, 3])]);
        // a model without vocals: no acapella, and no "instrumental" (it would be the track)
        let nov = names(&["bass", "drums", "other"]);
        assert_eq!(p("dj-tools", &nov).iter().map(|o| o.0.as_str()).collect::<Vec<_>>(), ["Drums + Bass", "Drumless"]);
        assert_eq!(p("four", &nov).iter().map(|o| o.0.as_str()).collect::<Vec<_>>(), ["Drums", "Bass", "Music"]);
        for pr in PROFILES {
            assert!(format(pr.format).is_some(), "{}'s format", pr.key);
        }
    }

    #[test]
    fn names_from_the_template() {
        let t = Track { artist: "A/B".into(), title: "Song: Mix?".into(), fields: vec![("bpm".into(), "128".into()), ("camelot".into(), "8A".into())],
                        ..Default::default() };
        assert_eq!(safe(&name(TEMPLATE, &t, "Drums", "four").unwrap()), "A-B - Song- Mix- - 128 - 8A - Drums");
        let bare = Track { title: "T".into(), ..Default::default() };
        assert_eq!(name(TEMPLATE, &bare, "Bass", "four").unwrap(), "T - Bass", "empty parts left out");
        assert_eq!(name("{stem} ({profile})", &bare, "Bass", "four").unwrap(), "Bass (four)");
        assert!(name("{nope}", &bare, "Bass", "four").unwrap_err().contains("{nope} isn't"));
        assert!(name("{stem", &bare, "Bass", "four").is_err());
        assert_eq!(safe("  con.flac "), "_con.flac");
        assert_eq!(safe("COM1"), "_COM1");
        assert_eq!(safe("COMA"), "COMA");
        assert_eq!(safe("..."), "Track");
        assert_eq!(safe("a\u{1}\u{2}b <x> | \"y\"."), "a-b -x- - -y-");
        let long = "é".repeat(100);
        assert!(safe(&long).len() <= 150 && safe(&long).chars().all(|c| c == 'é'));
        // a long title is cut, not the stem after it: each of the track's files keeps its own name
        let long = Track { artist: "An Artist".into(), title: format!("{} (Extended Mix)", "Só ".repeat(60)), fields: t.fields.clone(), ..Default::default() };
        let drums = fitted(TEMPLATE, &long, "Drums", "four").unwrap();
        let bass = fitted(TEMPLATE, &long, "Bass", "four").unwrap();
        assert!(drums.len() <= 150 && drums.starts_with("An Artist - Só Só") && drums.ends_with(" - 128 - 8A - Drums"), "{drums}");
        assert!(bass.ends_with(" - 128 - 8A - Bass") && bass != drums, "{bass}");
        // the artist too when the title alone isn't enough; a template with no room left is cut as it is
        let both = Track { artist: "a".repeat(200), title: "b".repeat(100), ..Default::default() };
        let n = fitted(TEMPLATE, &both, "Vocals", "four").unwrap();
        assert!(n.len() <= 150 && n.ends_with(" - Vocals") && n.starts_with("aaa") && n.contains(" - b"), "{n}");
        assert_eq!(fitted(&"x".repeat(200), &both, "Vocals", "four").unwrap().len(), 150);
        assert_eq!(fitted(TEMPLATE, &t, "Drums", "four").unwrap(), "A-B - Song- Mix- - 128 - 8A - Drums", "a short one as before");
        // two files with one name: why, in words that fit (no {stem}, or a template too long for it to show)
        let e = Entry { id: "x".into(), key: crate::Key { audio: "a".into(), model: "m".into(), model_sha: "s".into(), overlap: 2, add_up: true },
                        stems: names(&["vocals", "bass", "drums", "other"]), rate: 44_100, samples: 44_100, bytes: 0, made: 0 };
        let o = |template| Options { profile: profile("four").unwrap(), format: format("flac24").unwrap(), kbps: None, rate: None, offset: 0, maker: "", template, replace: false };
        assert!(plan(&e, &t, &o("{artist}"), Path::new("out")).unwrap_err().contains("put {stem} in it"));
        let wide = format!("{} {{stem}}", "x".repeat(300));
        assert!(plan(&e, &t, &o(&wide), Path::new("out")).unwrap_err().contains("too long"));
        assert_eq!(plan(&e, &long, &o(TEMPLATE), Path::new("out")).unwrap().len(), 4, "a long title: four files, each with its own name");
    }

    #[test]
    fn the_gain_is_shared_and_undoable() {
        assert_eq!(gain_for(0.5, 0.9), 0.0);
        let g = gain_for(1.7, 1.0 - 2.0 / 32768.0);
        assert!(g < 0.0 && (g * 100.0).fract().abs() < 1e-9, "0.01 dB steps: {g}");
        assert!(10f64.powf(g / 20.0) * 1.7 <= 1.0 - 2.0 / 32768.0, "fits after the gain");
        assert!(10f64.powf((g + 0.01) / 20.0) * 1.7 > 1.0 - 2.0 / 32768.0, "and no more than needed");
        let (mut a, mut b) = (Dither::new("t", "Drums"), Dither::new("t", "Drums"));
        let x: Vec<f64> = (0..1000).map(|_| a.tpdf()).collect();
        assert!(x.iter().zip((0..1000).map(|_| b.tpdf())).all(|(p, q)| *p == q), "the same every time");
        assert!(x.iter().all(|v| v.abs() < 1.0));
        let mean = x.iter().sum::<f64>() / 1000.0;
        let var = x.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / 1000.0;
        assert!(mean.abs() < 0.05 && (var - 1.0 / 6.0).abs() < 0.03, "TPDF: mean 0, variance 1/6: {mean} {var}");
    }
}
