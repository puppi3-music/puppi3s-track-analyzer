//! Audio file tags read and written as mutagen 1.48.1 does, byte for byte (docs/RUST.md stage 5), for the formats the
//! track analyzer reads (`AUDIO_EXTS`): MP3 and WAV/AIFF (ID3), FLAC (Vorbis comments), MP4 (M4A and Traktor's
//! .stem.mp4), Ogg Vorbis, Opus and FLAC, ASF (WMA), and their audio length as mutagen computes it. The type of a file is chosen as `mutagen.File` chooses it: every type's score, the highest
//! wins, ties to the last name in sort order; a winner this crate doesn't port is reported as unsupported.
//!
//! The API follows the Python app's use of mutagen (collection.py `_open_tags`/`_get_tag`/`_set_tag`, `read_tags`,
//! traktor.py `file_tags`, analysis.py `_audio_length`): `easy` keys (genre, bpm, initialkey, artist, title, album)
//! as mutagen's Easy classes map them, or ID3 frames directly for WAV/AIFF ("id3" mode).

pub mod cover;
pub mod flac;
pub mod id3;
pub mod iff;
pub mod mp3;
pub mod mp4;
pub mod ogg;
pub mod asf;
pub mod printable;
pub mod util;
pub mod vorbis;

use id3::frames::{Frame, V};
use id3::{Id3, LoadErr};
use iff::Form;
use std::path::Path;

#[derive(Debug)]
pub enum Error {
    Io(std::io::Error),
    /// what mutagen raises (its message, roughly)
    Format(String),
    /// a type mutagen.File would pick that this crate doesn't port
    Unsupported(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Io(e) => write!(f, "{e}"),
            Error::Format(m) => write!(f, "{m}"),
            Error::Unsupported(k) => write!(f, "{k} files are not supported by the Rust tags"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

impl From<String> for Error {
    fn from(m: String) -> Self {
        Error::Format(m)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// The type mutagen.File picks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Mp3,
    Flac,
    Wave,
    Aiff,
    Mp4,
    OggVorbis,
    OggOpus,
    OggFlac,
    Asf,
    Other(&'static str),
}

const ASF_GUID: [u8; 16] = [0x30, 0x26, 0xb2, 0x75, 0x8e, 0x66, 0xcf, 0x11, 0xa6, 0xd9, 0x00, 0xaa, 0x00, 0x62, 0xce, 0x6c];

/// mutagen.File's choice: each type's score from the file name and first 128 bytes (APEv2 also looks at the last
/// 160), the highest above 0, ties to the name that sorts last. None: no type scores.
pub fn detect(name: &str, file: &[u8], easy: bool) -> Option<Kind> {
    let h = &file[..file.len().min(128)];
    let lower = name.to_lowercase();
    let ends = |e: &str| lower.ends_with(e) as i64;
    let starts = |p: &[u8]| h.starts_with(p) as i64;
    let has = |p: &[u8]| h.windows(p.len()).any(|w| w == p) as i64;
    let ogg = starts(b"OggS");
    let footer = &file[file.len().saturating_sub(160)..];
    let ape = footer.windows(8).any(|w| w == b"APETAGEX") as i64;
    let mp3_start = [&b"ID3"[..], b"\xff\xf2", b"\xff\xf3", b"\xff\xfa", b"\xff\xfb"].iter().any(|p| h.starts_with(p)) as i64;
    let (mp3, tta, mp4, id3f) =
        if easy { ("EasyMP3", "EasyTrueAudio", "EasyMP4", "EasyID3FileType") } else { ("MP3", "TrueAudio", "MP4", "ID3FileType") };
    let scores: Vec<(i64, &'static str)> = vec![
        (mp3_start * 2 + ends(".mp3") + ends(".mp2") + ends(".mpg") + ends(".mpeg"), mp3),
        (starts(b"ID3") + starts(b"TTA") + ends(".tta") * 2, tta),
        (ogg * (has(b"\x80theora") + has(b"\x81theora")) * 2, "OggTheora"),
        (ogg * has(b"Speex   "), "OggSpeex"),
        (ogg * has(b"\x01vorbis"), "OggVorbis"),
        (ogg * (has(b"FLAC") + has(b"fLaC")), "OggFLAC"),
        (starts(b"fLaC") + ends(".flac") * 3, "FLAC"),
        (starts(b"FORM") * 2 + ends(".aif") + ends(".aiff") + ends(".aifc"), "AIFF"),
        (ape - starts(b"ID3"), "APEv2File"),
        (has(b"ftyp") + has(b"mp4"), mp4),
        (starts(b"ID3"), id3f),
        (starts(b"wvpk") * 2, "WavPack"),
        (starts(b"MP+") + starts(b"MPCK") + ends(".mpc"), "Musepack"),
        (starts(b"MAC ") + ends(".ape"), "MonkeysAudio"),
        (starts(b"OFR") + ends(".ofr") + ends(".ofs"), "OptimFROG"),
        (starts(&ASF_GUID) * 2, "ASF"),
        (ogg * has(b"OpusHead"), "OggOpus"),
        ((ends(".aac") | ends(".adts") | ends(".adif")) + has(b"ADIF"), "AAC"),
        (starts(b"\x0b\x77") * 2 + (ends(".ac3") | ends(".eac3")), "AC3"),
        (starts(b"MThd") & (ends(".mid") | ends(".midi")), "SMF"),
        (starts(b"tBaK") + ends(".tak"), "TAK"),
        (starts(b"DSD ") * 2 + ends(".dsf"), "DSF"),
        (starts(b"FRM8") * 2 + name.ends_with(".dff") as i64, "DSDIFF"),
        (starts(b"RIFF") + (h.get(8..12) == Some(b"WAVE")) as i64 + ends(".wav") + ends(".wave"), "WAVE"),
    ];
    let (score, best) = scores.into_iter().max_by(|a, b| a.cmp(b))?;
    if score <= 0 {
        return None;
    }
    Some(match best {
        "EasyMP3" | "MP3" => Kind::Mp3,
        "FLAC" => Kind::Flac,
        "WAVE" => Kind::Wave,
        "AIFF" => Kind::Aiff,
        "EasyMP4" | "MP4" => Kind::Mp4,
        "OggVorbis" => Kind::OggVorbis,
        "OggOpus" => Kind::OggOpus,
        "OggFLAC" => Kind::OggFlac,
        "ASF" => Kind::Asf,
        other => Kind::Other(other),
    })
}

/// The tags of a loaded file.
#[derive(Clone, Debug)]
pub enum Tags {
    Id3(Option<Id3>),
    Flac(flac::Flac),
    Mp4(Option<mp4::Mp4Tags>),
    Ogg(ogg::Ogg),
    Asf(asf::Asf),
}

/// A file as mutagen.File(path, easy) loads it.
#[derive(Clone, Debug)]
pub struct TagFile {
    pub kind: Kind,
    pub tags: Tags,
    pub length: f64,
    data: Vec<u8>,
}

/// The EasyID3 keys that map straight to a text frame (and "initialkey", which collection.py registers).
const EASY_TEXT: &[(&str, &str)] = &[
    ("album", "TALB"), ("bpm", "TBPM"), ("compilation", "TCMP"), ("composer", "TCOM"), ("copyright", "TCOP"),
    ("encodedby", "TENC"), ("lyricist", "TEXT"), ("length", "TLEN"), ("media", "TMED"), ("mood", "TMOO"),
    ("grouping", "TIT1"), ("title", "TIT2"), ("version", "TIT3"), ("artist", "TPE1"), ("albumartist", "TPE2"),
    ("conductor", "TPE3"), ("arranger", "TPE4"), ("discnumber", "TPOS"), ("organization", "TPUB"),
    ("tracknumber", "TRCK"), ("author", "TOLY"), ("albumartistsort", "TSO2"), ("albumsort", "TSOA"),
    ("composersort", "TSOC"), ("artistsort", "TSOP"), ("titlesort", "TSOT"), ("isrc", "TSRC"),
    ("discsubtitle", "TSST"), ("language", "TLAN"), ("initialkey", "TKEY"),
];

/// EasyID3's TXXX keys: the descriptions.
const EASY_TXXX: &[&str] = &[
    "MusicBrainz Artist Id", "MusicBrainz Album Id", "MusicBrainz Album Artist Id", "MusicBrainz TRM Id",
    "MusicIP PUID", "MusicMagic Fingerprint", "MusicBrainz Album Status", "MusicBrainz Album Type",
    "MusicBrainz Album Release Country", "MusicBrainz Disc Id", "ASIN", "PERFORMER", "BARCODE", "CATALOGNUMBER",
    "MusicBrainz Release Track Id", "MusicBrainz Release Group Id", "MusicBrainz Work Id", "Acoustid Fingerprint",
    "Acoustid Id",
];

/// collection._FRAMES: the frames of "id3" mode (WAV/AIFF).
fn id3_frame(key: &str) -> Option<&'static str> {
    Some(match key {
        "genre" => "TCON",
        "bpm" => "TBPM",
        "initialkey" => "TKEY",
        "artist" => "TPE1",
        "title" => "TIT2",
        _ => return None,
    })
}

fn easy_frame(key: &str) -> Option<&'static str> {
    if key == "genre" {
        return Some("TCON");
    }
    EASY_TEXT.iter().find(|(k, _)| *k == key).map(|(_, f)| *f)
}

impl TagFile {
    /// mutagen.File(path, easy=easy). Ok(None): no type scores.
    pub fn open(path: &Path, easy: bool) -> Result<Option<TagFile>> {
        let data = std::fs::read(path)?;
        let name = path.to_string_lossy();
        let Some(kind) = detect(&name, &data, easy) else { return Ok(None) };
        let (tags, length) = match kind {
            Kind::Mp3 => {
                let tags = match Id3::load(&data, 0) {
                    Ok(t) => Some(t),
                    Err(LoadErr::NoHeader(_)) => None,
                    Err(LoadErr::Other(e)) => return Err(Error::Format(e)),
                };
                (Tags::Id3(tags), mp3::length(&data)?)
            }
            Kind::Wave => {
                let length = iff::length(Form::Wave, &data)?;
                (Tags::Id3(iff::load_id3(Form::Wave, &data)?), length)
            }
            Kind::Aiff => {
                let tags = iff::load_id3(Form::Aiff, &data)?;
                (Tags::Id3(tags), iff::length(Form::Aiff, &data)?)
            }
            Kind::Flac => {
                let f = flac::Flac::load(&data)?;
                let l = f.length;
                (Tags::Flac(f), l)
            }
            Kind::Mp4 => {
                let (l, t) = mp4::load(&data)?;
                (Tags::Mp4(t), l)
            }
            Kind::OggVorbis | Kind::OggOpus | Kind::OggFlac => {
                let codec = match kind {
                    Kind::OggVorbis => ogg::Codec::Vorbis,
                    Kind::OggOpus => ogg::Codec::Opus,
                    _ => ogg::Codec::Flac,
                };
                let o = ogg::Ogg::load(&data, codec)?;
                let l = o.length;
                (Tags::Ogg(o), l)
            }
            Kind::Asf => {
                let a = asf::Asf::load(&data)?;
                let l = a.length;
                (Tags::Asf(a), l)
            }
            Kind::Other(k) => return Err(Error::Unsupported(k.to_string())),
        };
        Ok(Some(TagFile { kind, tags, length, data }))
    }

    /// collection._open_tags' mode: "id3" for WAV/AIFF (tags that are an ID3 object), else "easy".
    pub fn mode(&self) -> &'static str {
        match self.kind {
            Kind::Wave | Kind::Aiff => "id3",
            _ => "easy",
        }
    }

    /// `f.tags is not None`.
    pub fn has_tags(&self) -> bool {
        match &self.tags {
            Tags::Id3(t) => t.is_some(),
            Tags::Flac(f) => f.tags.is_some(),
            Tags::Mp4(t) => t.is_some(),
            Tags::Ogg(_) | Tags::Asf(_) => true,
        }
    }

    /// add_tags(): empty tags where there are none.
    pub fn add_tags(&mut self) {
        match &mut self.tags {
            Tags::Id3(t @ None) => *t = Some(Id3::new()),
            Tags::Flac(f) => {
                f.tags_mut();
            }
            Tags::Mp4(t @ None) => *t = Some(mp4::Mp4Tags::default()),
            _ => {}
        }
    }

    /// `not f.tags` with easy=True: no tags, or none of the keys the Easy class lists.
    pub fn easy_empty(&self) -> Result<bool> {
        match &self.tags {
            Tags::Id3(None) => Ok(true),
            Tags::Id3(Some(id3)) => {
                let t = &id3.tags;
                if self.mode() == "id3" {
                    return Ok(t.frames.is_empty());
                }
                if let Some(f) = t.get("UFID:http://musicbrainz.org") {
                    if !f.f[1].bytes().is_ascii() {
                        return Err(Error::Format("'ascii' codec can't decode".into()));
                    }
                    return Ok(false);
                }
                let any = EASY_TEXT.iter().any(|(_, id)| t.contains(id))
                    || ["TCON", "TDRC", "TDOR", "RVA2:*"].iter().any(|k| t.contains(k))
                    || t.get("TMCL").is_some_and(|f| matches!(&f.f[1], V::Pairs(p) if !p.is_empty()))
                    || !t.getall("WOAR").is_empty()
                    || !t.getall("RVA2").is_empty()
                    || EASY_TXXX.iter().any(|d| t.contains(&format!("TXXX:{d}")));
                Ok(!any)
            }
            Tags::Flac(f) => Ok(f.tags().is_none_or(|vc| vc.items.is_empty())),
            Tags::Mp4(t) => Ok(t.as_ref().is_none_or(|t| t.easy_empty())),
            Tags::Ogg(o) => Ok(o.tags.items.is_empty()),
            Tags::Asf(a) => Ok(a.tags.is_empty()),
        }
    }

    /// The first value of an easy key (`f.tags.get(key)[0]`), None where it's missing or the key isn't one.
    pub fn easy_first(&self, key: &str) -> Option<String> {
        if self.mode() == "id3" {
            return None; // WAV/AIFF tags are a plain ID3 object: keyed by frame id, so no easy key is found
        }
        match &self.tags {
            Tags::Id3(None) => None,
            Tags::Id3(Some(id3)) => {
                let f = id3.tags.get(easy_frame(key)?)?;
                if key == "genre" {
                    id3::genres_of(f).into_iter().next()
                } else {
                    f.values().into_iter().next()
                }
            }
            Tags::Flac(f) => f.tags()?.get(key)?.into_iter().next(),
            Tags::Mp4(t) => t.as_ref()?.easy_get(key)?.into_iter().next(),
            Tags::Ogg(o) => o.tags.get(key)?.into_iter().next(),
            Tags::Asf(a) => a.get(key).map(|v| v[0].to_str()),
        }
    }

    /// collection._get_tag(f, mode, key).
    pub fn get(&self, key: &str) -> Option<String> {
        if self.mode() == "id3" {
            let Tags::Id3(Some(id3)) = &self.tags else { return None };
            return id3.tags.get(id3_frame(key)?)?.values().into_iter().next();
        }
        self.easy_first(key)
    }

    /// collection._set_tag(f, mode, key, value): set one tag, or with None remove it. Err(KeyError message) where
    /// the format has no such field. The tags must be there (add_tags).
    pub fn set(&mut self, key: &str, value: Option<&str>) -> Result<()> {
        let mode = self.mode();
        match &mut self.tags {
            Tags::Id3(None) => Err(Error::Format("no tags".into())),
            Tags::Id3(Some(id3)) => {
                let t = &mut id3.tags;
                if mode == "id3" {
                    let id = id3_frame(key).ok_or_else(|| Error::Format(format!("KeyError: {key:?}")))?;
                    t.delall(id);
                    if let Some(v) = value {
                        t.add(Frame::text(id, 3, vec![v.to_string()]));
                    }
                    return Ok(());
                }
                let id = easy_frame(key).ok_or_else(|| Error::Format(format!("KeyError: {key:?} is not a valid key")))?;
                match value {
                    None => {
                        t.pop(id);
                    }
                    Some(v) => match t.get_mut(id) {
                        Some(f) => {
                            f.f[0] = V::U(3);
                            if let Some(texts) = f.texts_mut() {
                                *texts = vec![v.to_string()];
                            }
                        }
                        None => t.add(Frame::text(id, 3, vec![v.to_string()])),
                    },
                }
                Ok(())
            }
            Tags::Flac(f) => {
                let vc = f.tags_mut();
                vc.set(key, value).map_err(Error::Format)
            }
            Tags::Mp4(None) => Err(Error::Format("no tags".into())),
            Tags::Mp4(Some(t)) => t.easy_set(key, value).map_err(Error::Format),
            Tags::Ogg(o) => o.tags.set(key, value).map_err(Error::Format),
            Tags::Asf(a) => {
                a.set(key, value);
                Ok(())
            }
        }
    }

    /// A tag of the app's own, named `name` as given: ID3's TXXX:name (MP3, WAV, AIFF), MP4's
    /// ----:com.apple.iTunes:name, a Vorbis comment (FLAC, Ogg). None removes it. The tags must be there (add_tags).
    pub fn set_custom(&mut self, name: &str, value: Option<&str>) -> Result<()> {
        match &mut self.tags {
            Tags::Id3(None) | Tags::Mp4(None) => Err(Error::Format("no tags".into())),
            Tags::Id3(Some(id3)) => {
                id3.tags.delall(&format!("TXXX:{name}"));
                if let Some(v) = value {
                    id3.tags.add(Frame { id: "TXXX".into(), f: vec![V::U(3), V::S(name.into()), V::Texts(vec![v.into()])],
                                         opt: vec![], salt: String::new() });
                }
                Ok(())
            }
            Tags::Mp4(Some(t)) => {
                let key = format!("----:com.apple.iTunes:{name}");
                match value {
                    None => t.del(&key),
                    Some(v) => t.set(&key, mp4::Val::Free(vec![mp4::Free { data: v.as_bytes().to_vec(), form: None }])),
                }
                Ok(())
            }
            Tags::Flac(f) => f.tags_mut().set(name, value).map_err(Error::Format),
            Tags::Ogg(o) => o.tags.set(name, value).map_err(Error::Format),
            Tags::Asf(_) => Err(Error::Unsupported("ASF".into())),
        }
    }

    /// An MP4 text atom by its own name (e.g. "\u{a9}too", the encoder, where NUO Stems and this app say who made a
    /// stem file), or with None without it. Only MP4; the tags must be there (add_tags).
    pub fn set_mp4_text(&mut self, atom: &str, value: Option<&str>) -> Result<()> {
        match &mut self.tags {
            Tags::Mp4(Some(t)) => {
                match value {
                    None => t.del(atom),
                    Some(v) => t.set(atom, mp4::Val::Text(vec![v.to_string()])),
                }
                Ok(())
            }
            Tags::Mp4(None) => Err(Error::Format("no tags".into())),
            _ => Err(Error::Format("only MP4 has these atoms".into())),
        }
    }

    /// The value `set_custom` wrote under `name`, if any.
    pub fn get_custom(&self, name: &str) -> Option<String> {
        match &self.tags {
            Tags::Id3(t) => t.as_ref()?.tags.get(&format!("TXXX:{name}"))?.texts()?.first().cloned(),
            Tags::Mp4(t) => match t.as_ref()?.get(&format!("----:com.apple.iTunes:{name}"))? {
                mp4::Val::Free(v) => v.first().map(|f| String::from_utf8_lossy(&f.data).into_owned()),
                _ => None,
            },
            Tags::Flac(f) => f.tags()?.get(name)?.into_iter().next(),
            Tags::Ogg(o) => o.tags.get(name)?.into_iter().next(),
            Tags::Asf(_) => None,
        }
    }

    /// The front cover, in place of any picture there: JPEG or PNG bytes (anything else is refused). ID3's APIC, MP4's
    /// covr, a FLAC PICTURE block, Ogg's METADATA_BLOCK_PICTURE. The tags must be there (add_tags).
    pub fn set_cover(&mut self, image: &[u8]) -> Result<()> {
        let (mime, mp4_type) = if image.starts_with(&[0xff, 0xd8, 0xff]) {
            ("image/jpeg", 13)
        } else if image.starts_with(b"\x89PNG\r\n\x1a\n") {
            ("image/png", 14)
        } else {
            return Err(Error::Format("a cover that isn't JPEG or PNG".into()));
        };
        match &mut self.tags {
            Tags::Id3(None) | Tags::Mp4(None) => Err(Error::Format("no tags".into())),
            Tags::Id3(Some(id3)) => {
                id3.tags.delall("APIC");
                id3.tags.add(Frame { id: "APIC".into(),
                                     f: vec![V::U(3), V::S(mime.into()), V::U(3), V::S(String::new()), V::B(image.to_vec())],
                                     opt: vec![], salt: String::new() });
                Ok(())
            }
            Tags::Mp4(Some(t)) => {
                t.set("covr", mp4::Val::Covers(vec![(image.to_vec(), mp4_type)]));
                Ok(())
            }
            Tags::Flac(f) => {
                f.blocks.retain(|(code, _)| *code != 6);
                f.blocks.push((6, flac::Block::Picture { data: flac_picture(mime, image), overflow: None }));
                f.tags = f.blocks.iter().position(|(code, _)| *code == 4);
                Ok(())
            }
            Tags::Ogg(o) => o.tags.set("METADATA_BLOCK_PICTURE", Some(&base64(&flac_picture(mime, image)))).map_err(Error::Format),
            Tags::Asf(_) => Err(Error::Unsupported("ASF".into())),
        }
    }

    /// traktor.file_tags: title, artist, album and comment the way it reads them (mutagen.File without easy).
    pub fn file_tags(&self) -> Option<[Option<String>; 4]> {
        match &self.tags {
            Tags::Id3(None) => None,
            Tags::Id3(Some(id3)) => {
                let t = &id3.tags;
                let first = |id: &str| t.get(id).and_then(|f| f.values().into_iter().next());
                let comm = t.getall("COMM").into_iter().find(|f| f.f[2].s().is_empty() && !f.values().is_empty());
                Some([first("TIT2"), first("TPE1"), first("TALB"), comm.and_then(|f| f.values().into_iter().next())])
            }
            Tags::Flac(f) => {
                let vc = f.tags()?;
                let first = |k: &str| vc.get(k).and_then(|v| v.into_iter().next());
                Some([first("title"), first("artist"), first("album"), first("comment").or_else(|| first("description"))])
            }
            Tags::Mp4(t) => {
                let t = t.as_ref()?;
                let first = |k: &str| t.get(k).and_then(|v| v.first_str());
                Some([first("\u{a9}nam"), first("\u{a9}ART"), first("\u{a9}alb"), first("\u{a9}cmt")])
            }
            Tags::Ogg(o) => {
                let first = |k: &str| o.tags.get(k).and_then(|v| v.into_iter().next());
                Some([first("title"), first("artist"), first("album"), first("comment").or_else(|| first("description"))])
            }
            Tags::Asf(a) => {
                let first = |k: &str| a.get(k).map(|v| v[0].to_str());
                Some([first("title"), first("artist"), first("album"), first("comment").or_else(|| first("description"))])
            }
        }
    }

    /// `((mutagen.File(path) or {}).get(key) or [None])[0]` without easy (gridfix's .stem.mp4 index reads the MP4 keys
    /// "\u{a9}ART" and "\u{a9}nam"): None where the key is missing. Err: the ValueError a Vorbis comment raises for
    /// a key it can't hold.
    pub fn raw_first(&self, key: &str) -> Result<Option<String>> {
        Ok(match &self.tags {
            Tags::Id3(_) => None, // ID3 keys are frame ids
            Tags::Mp4(t) => t.as_ref().and_then(|t| t.get(key)).and_then(|v| v.first_str()),
            // `mutagen.File(f) or {}`: a file whose tags have no keys is falsy, so nothing is looked up
            Tags::Flac(f) => match f.tags() {
                None => None,
                Some(vc) if vc.items.is_empty() => None,
                Some(_) if !vorbis::valid_key(key) => return Err(Error::Format(format!("{key:?} is not a valid key"))),
                Some(vc) => vc.get(key).and_then(|v| v.into_iter().next()),
            },
            Tags::Ogg(o) if o.tags.items.is_empty() => None,
            Tags::Ogg(o) => {
                if !vorbis::valid_key(key) {
                    return Err(Error::Format(format!("{key:?} is not a valid key")));
                }
                o.tags.get(key).and_then(|v| v.into_iter().next())
            }
            Tags::Asf(a) => a.get(key).map(|v| v[0].to_str()),
        })
    }

    /// The name of the type mutagen.File picked.
    pub fn kind_name(&self) -> &'static str {
        match self.kind {
            Kind::Mp3 => "MP3",
            Kind::Flac => "FLAC",
            Kind::Wave => "WAVE",
            Kind::Aiff => "AIFF",
            Kind::Mp4 => "MP4",
            Kind::OggVorbis => "OggVorbis",
            Kind::OggOpus => "OggOpus",
            Kind::OggFlac => "OggFLAC",
            Kind::Asf => "ASF",
            Kind::Other(k) => k,
        }
    }

    /// f.save(): the file rewritten in place.
    pub fn save(&mut self, path: &Path) -> Result<()> {
        let new = match (&self.tags, self.kind) {
            (Tags::Id3(Some(id3)), Kind::Mp3) => id3.save_start(&self.data)?,
            (Tags::Id3(Some(id3)), Kind::Wave) => iff::save_id3(Form::Wave, id3, &self.data)?,
            (Tags::Id3(Some(id3)), Kind::Aiff) => iff::save_id3(Form::Aiff, id3, &self.data)?,
            (Tags::Flac(f), _) => f.save(&self.data)?,
            (Tags::Mp4(Some(t)), _) => partial(path, &self.data, t.save(&self.data))?,
            (Tags::Ogg(o), _) => partial(path, &self.data, o.save(&self.data))?,
            (Tags::Asf(a), _) => {
                let mut a = a.clone();
                let new = a.save(&self.data)?;
                self.tags = Tags::Asf(a);
                new
            }
            _ => return Err(Error::Format("no tags to save".into())),
        };
        write_in_place(path, &self.data, &new)?;
        self.data = new;
        Ok(())
    }
}

/// The payload of an MP4 file's `moov/udta/<name>` atom (NI's `stem` atom), if it has one.
pub fn mp4_udta_atom(path: &Path, name: &[u8; 4]) -> Result<Option<Vec<u8>>> {
    let data = std::fs::read(path)?;
    mp4::udta_child(&data, name).map_err(Error::Format)
}

/// An MP4 file with its `moov/udta/<name>` atom set to `payload` (None: removed), rewritten in place.
pub fn set_mp4_udta_atom(path: &Path, name: &[u8; 4], payload: Option<&[u8]>) -> Result<()> {
    let old = std::fs::read(path)?;
    let new = mp4::set_udta_child(&old, name, payload).map_err(Error::Format)?;
    Ok(write_in_place(path, &old, &new)?)
}

/// A save that mutagen can fail half-way through: the file gets what mutagen had written by then.
fn partial(path: &Path, old: &[u8], r: std::result::Result<Vec<u8>, (Option<Vec<u8>>, String)>) -> Result<Vec<u8>> {
    match r {
        Ok(v) => Ok(v),
        Err((Some(written), e)) => {
            write_in_place(path, old, &written)?;
            Err(Error::Format(e))
        }
        Err((None, e)) => Err(Error::Format(e)),
    }
}

/// Write the new bytes into the same file (as mutagen does: same inode, so links, permissions and extended
/// attributes stay), only from the first byte that differs from `old` (the bytes read at open): the same length
/// writes just the changed range; longer grows the file first, then writes the tail from the change; shorter writes
/// the tail, then cuts the file. A save that is stopped part-way leaves the bytes before the change as they were,
/// a tag change in a WAV/AIFF whose size doesn't move doesn't rewrite the audio, and bytes outside the changed range
/// that another app changed since the open aren't written back.
fn write_in_place(path: &Path, old: &[u8], new: &[u8]) -> std::io::Result<()> {
    use std::io::{Seek, SeekFrom, Write};
    let start = old.iter().zip(new).position(|(a, b)| a != b).unwrap_or(old.len().min(new.len()));
    if start == new.len() && new.len() == old.len() {
        return Ok(());
    }
    let mut f = std::fs::OpenOptions::new().read(true).write(true).open(path)?;
    let end = if new.len() == old.len() {
        // the last differing byte + 1 (one exists: start < len)
        new.len() - old.iter().rev().zip(new.iter().rev()).position(|(a, b)| a != b).unwrap_or(0)
    } else {
        new.len()
    };
    if new.len() > old.len() {
        f.set_len(new.len() as u64)?;
    }
    f.seek(SeekFrom::Start(start as u64))?;
    f.write_all(&new[start..end])?;
    if new.len() < old.len() {
        f.set_len(new.len() as u64)?;
    }
    f.flush()
}

/// analysis._audio_length: mutagen.File(p).info.length, None where mutagen fails or no type scores.
pub fn audio_length(path: &Path) -> Option<f64> {
    TagFile::open(path, false).ok().flatten().map(|f| f.length)
}

/// A FLAC PICTURE block's bytes (also Ogg's METADATA_BLOCK_PICTURE, base64): the front cover, no description, its
/// size and depth read from the image's header (0 where it doesn't say).
fn flac_picture(mime: &str, image: &[u8]) -> Vec<u8> {
    let (w, h, depth) = image_size(image).unwrap_or((0, 0, 0));
    let mut out = Vec::with_capacity(image.len() + 64);
    for x in [3u32, mime.len() as u32] {
        out.extend(x.to_be_bytes());
    }
    out.extend(mime.as_bytes());
    for x in [0u32, w, h, depth, 0, image.len() as u32] {
        out.extend(x.to_be_bytes());
    }
    out.extend(image);
    out
}

/// A PNG's or JPEG's width, height and bits per pixel.
fn image_size(b: &[u8]) -> Option<(u32, u32, u32)> {
    let be32 = |i: usize| b.get(i..i + 4).map(|x| u32::from_be_bytes([x[0], x[1], x[2], x[3]]));
    let be16 = |i: usize| b.get(i..i + 2).map(|x| u32::from(u16::from_be_bytes([x[0], x[1]])));
    if b.starts_with(b"\x89PNG") {
        let (bits, kind) = (u32::from(*b.get(24)?), *b.get(25)?);
        let channels = match kind { 2 => 3, 4 => 2, 6 => 4, _ => 1 };
        return Some((be32(16)?, be32(20)?, bits * channels));
    }
    // JPEG: the first start-of-frame marker (C0-CF but C4, C8, CC)
    let mut i = 2;
    while i + 9 < b.len() {
        if b[i] != 0xff {
            return None;
        }
        let m = b[i + 1];
        if (0xc0..=0xcf).contains(&m) && ![0xc4, 0xc8, 0xcc].contains(&m) {
            return Some((be16(i + 7)?, be16(i + 5)?, u32::from(b[i + 9]) * 8));
        }
        i += 2 + be16(i + 2)? as usize;
    }
    None
}

/// Standard base64 back to bytes (padding optional); None on any other character.
pub(crate) fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let val = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    };
    let s = s.trim_end_matches('=').as_bytes();
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    for c in s.chunks(4) {
        let mut n = 0u32;
        for (k, &ch) in c.iter().enumerate() {
            n |= val(ch)? << (18 - 6 * k);
        }
        let bytes = n.to_be_bytes();
        out.extend(&bytes[1..c.len()]);
    }
    Some(out)
}

/// Standard base64 with padding.
fn base64(d: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(d.len().div_ceil(3) * 4);
    for c in d.chunks(3) {
        let n = (u32::from(c[0]) << 16) | (u32::from(*c.get(1).unwrap_or(&0)) << 8) | u32::from(*c.get(2).unwrap_or(&0));
        for k in 0..4 {
            out.push(if k <= c.len() { A[(n >> (18 - 6 * k) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::write_in_place;

    fn file(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("tags-wip-{}-{name}", std::process::id()));
        std::fs::write(&p, bytes).unwrap();
        p
    }

    #[test]
    fn a_save_writes_only_from_the_first_changed_byte() {
        let old = b"HEADtag1AUDIOAUDIOAUDIO".to_vec();
        // same length: only the changed range; a byte another app changed outside it since the open stays
        let p = file("same", &old);
        let mut disk = old.clone();
        disk[20] = b'x';
        std::fs::write(&p, &disk).unwrap();
        write_in_place(&p, &old, b"HEADtag2AUDIOAUDIOAUDIO").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"HEADtag2AUDIOAUDIOAUxIO");
        // nothing changed: nothing written
        std::fs::write(&p, &disk).unwrap();
        write_in_place(&p, &old, &old).unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), disk);
        // longer: the head before the change isn't rewritten, the tail moves
        std::fs::write(&p, b"HEAZtag1AUDIOAUDIOAUDIO").unwrap();
        write_in_place(&p, &old, b"HEADtag1++AUDIOAUDIOAUDIO").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"HEAZtag1++AUDIOAUDIOAUDIO");
        // shorter: the tail moves back and the file is cut
        std::fs::write(&p, &old).unwrap();
        write_in_place(&p, &old, b"HEADtagAUDIOAUDIOAUDIO").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"HEADtagAUDIOAUDIOAUDIO");
        std::fs::remove_file(&p).unwrap();
    }
}

/// The lead-in the first track of the MP4 at `path` states (its edit list's media time: Traktor's own files and ours
/// say 2112, AAC's lead-in), None when it states none (NUO Stems' files: Traktor's decoder then drops 2112 anyway, as
/// Apple's do, while FFmpeg keeps them; docs/notes/cues-grids.md "Stems"). Only the atoms' headers are read.
pub fn mp4_lead_in(path: &std::path::Path) -> Option<i64> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    // a top-level atom's (start of its body, its end), by name
    let mut at = 0u64;
    let moov = loop {
        if at + 8 > len {
            return None;
        }
        f.seek(SeekFrom::Start(at)).ok()?;
        let mut h = [0u8; 16];
        f.read_exact(&mut h[..8]).ok()?;
        let mut size = u64::from(u32::from_be_bytes(h[..4].try_into().ok()?));
        let mut body = at + 8;
        if size == 1 {
            f.read_exact(&mut h[8..]).ok()?;
            size = u64::from_be_bytes(h[8..].try_into().ok()?);
            body += 8;
        } else if size == 0 {
            size = len - at;
        }
        if size < 8 {
            return None;
        }
        if &h[4..8] == b"moov" {
            if size > 64 << 20 {
                return None;
            }
            let mut m = vec![0u8; (at + size - body) as usize];
            f.read_exact(&mut m).ok()?;
            break m;
        }
        at += size;
    };
    // the children of `d` (an atom's body): (name, body)
    fn kids(d: &[u8]) -> Vec<(&[u8], &[u8])> {
        let mut out = vec![];
        let mut i = 0;
        while i + 8 <= d.len() {
            let n = u32::from_be_bytes(d[i..i + 4].try_into().unwrap()) as usize;
            if n < 8 || i + n > d.len() {
                break;
            }
            out.push((&d[i + 4..i + 8], &d[i + 8..i + n]));
            i += n;
        }
        out
    }
    let trak = kids(&moov).into_iter().find(|(n, _)| *n == b"trak")?.1;
    let edts = kids(trak).into_iter().find(|(n, _)| *n == b"edts")?.1;
    let elst = kids(edts).into_iter().find(|(n, _)| *n == b"elst")?.1;
    let (v, count) = (*elst.first()?, u32::from_be_bytes(elst.get(4..8)?.try_into().ok()?));
    if count == 0 {
        return None;
    }
    let t = if v == 1 { i64::from_be_bytes(elst.get(16..24)?.try_into().ok()?) } else { i64::from(i32::from_be_bytes(elst.get(12..16)?.try_into().ok()?)) };
    (t >= 0).then_some(t)
}
