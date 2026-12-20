//! The cover picture embedded in a file: ID3's APIC (MP3, WAV, AIFF), MP4's covr, FLAC's PICTURE block. The bytes are
//! the file's own, unchecked: whoever shows them decodes them first.

use crate::id3::Id3;
use crate::id3::frames::V;
use crate::{Error, Kind, Result, detect, flac, iff, mp4};
use std::io::{Read, Seek};
use std::path::Path;

/// A file this big is left alone (it would be read whole; one that starts with an ID3 tag isn't).
const MAX_FILE: u64 = 1 << 30;
const FRONT: u64 = 3;

/// The front cover, else the first picture. None: no picture, or a type of file this doesn't read them from.
pub fn cover(path: &Path) -> Result<Option<Vec<u8>>> {
    let mut f = std::fs::File::open(path)?;
    let mut head = Vec::new();
    f.by_ref().take(10).read_to_end(&mut head)?;
    // an ID3 tag at the start (nearly every MP3): the audio after it needn't be read
    if head.len() == 10 && head.starts_with(b"ID3") {
        let size = head[6..10].iter().fold(0u64, |a, b| a << 7 | u64::from(b & 0x7f));
        f.take(size).read_to_end(&mut head)?;
        return Ok(match Id3::load(&head, 0) {
            Ok(t) => of_id3(&t),
            Err(_) => None,
        });
    }
    if f.metadata()?.len() > MAX_FILE {
        return Ok(None);
    }
    f.rewind()?;
    let mut data = Vec::new();
    f.read_to_end(&mut data)?;
    Ok(match detect(&path.to_string_lossy(), &data, false) {
        Some(Kind::Wave) => iff::load_id3(iff::Form::Wave, &data)?.as_ref().and_then(of_id3),
        Some(Kind::Aiff) => iff::load_id3(iff::Form::Aiff, &data)?.as_ref().and_then(of_id3),
        Some(Kind::Flac) => {
            let blocks = flac::Flac::load(&data).map_err(Error::Format)?.blocks;
            pick(blocks.iter().filter_map(|(_, b)| match b {
                flac::Block::Picture { data, .. } => of_block(data),
                _ => None,
            }))
        }
        Some(Kind::Mp4) => match mp4::load(&data)?.1.as_ref().and_then(|t| t.get("covr")) {
            Some(mp4::Val::Covers(c)) => pick(c.iter().map(|(d, _)| (FRONT, d.as_slice()))),
            _ => None,
        },
        // Ogg (Opus, Vorbis): METADATA_BLOCK_PICTURE comments, FLAC PICTURE blocks in base64
        Some(Kind::OggOpus | Kind::OggVorbis) => match crate::TagFile::open(path, false)?.map(|f| f.tags) {
            Some(crate::Tags::Ogg(o)) => {
                let blocks: Vec<Vec<u8>> = o.tags.get("metadata_block_picture").unwrap_or_default().iter()
                    .filter_map(|v| crate::base64_decode(v)).collect();
                pick(blocks.iter().filter_map(|b| of_block(b)))
            }
            _ => None,
        },
        _ => None,
    })
}

fn of_id3(t: &Id3) -> Option<Vec<u8>> {
    pick(t.tags.getall("APIC").into_iter().filter_map(|f| match (f.f.get(2), f.f.last()) {
        (Some(V::U(ty)), Some(V::B(d))) => Some((*ty, d.as_slice())),
        _ => None,
    }))
}

/// A PICTURE block's (type, picture).
fn of_block(d: &[u8]) -> Option<(u64, &[u8])> {
    let n = |p: usize| Some(u32::from_be_bytes(d.get(p..p + 4)?.try_into().ok()?) as usize);
    let desc = 8 + n(4)?;
    let start = desc + 4 + n(desc)? + 20;
    Some((n(0)? as u64, d.get(start..start + n(start - 4)?)?))
}

fn pick<'a>(pics: impl Iterator<Item = (u64, &'a [u8])>) -> Option<Vec<u8>> {
    let pics: Vec<_> = pics.filter(|p| !p.1.is_empty()).collect();
    pics.iter().find(|p| p.0 == FRONT).or(pics.first()).map(|p| p.1.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("djta-cover-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join(name);
        std::fs::write(&p, bytes).unwrap();
        p
    }

    fn apic(ty: u8, desc: &str, pic: &[u8]) -> Vec<u8> {
        let mut b = [&[0][..], b"image/png\0", &[ty], desc.as_bytes(), &[0], pic].concat();
        let mut f = b"APIC".to_vec();
        f.extend((b.len() as u32).to_be_bytes()); // under 128: the same as syncsafe
        f.extend([0, 0]);
        f.append(&mut b);
        f
    }

    fn id3(frames: &[Vec<u8>]) -> Vec<u8> {
        let body = frames.concat();
        let n = body.len();
        [&b"ID3\x04\0\0"[..], &[0, 0, (n >> 7) as u8, (n & 127) as u8], &body].concat()
    }

    #[test]
    fn id3_gives_the_front_cover_first() {
        let p = file("a.mp3", &[id3(&[apic(4, "back", b"BACK"), apic(3, "front", b"FRONT")]), vec![0xff; 64]].concat());
        assert_eq!(cover(&p).unwrap().unwrap(), b"FRONT");
        let p = file("b.mp3", &id3(&[apic(4, "back", b"BACK")]));
        assert_eq!(cover(&p).unwrap().unwrap(), b"BACK");
        let p = file("c.mp3", &id3(&[]));
        assert_eq!(cover(&p).unwrap(), None);
    }

    #[test]
    fn flac_picture_block() {
        let pic = |ty: u32, data: &[u8]| {
            let mut b = ty.to_be_bytes().to_vec();
            b.extend(9u32.to_be_bytes());
            b.extend(b"image/png");
            b.extend(1u32.to_be_bytes());
            b.extend(b"x");
            b.extend([0; 16]);
            b.extend((data.len() as u32).to_be_bytes());
            b.extend(data);
            b
        };
        assert_eq!(of_block(&pic(3, b"FRONT")), Some((3, &b"FRONT"[..])));
        assert_eq!(of_block(&pic(3, b"FRONT")[..40]), None);
        let mut info = vec![0u8; 34];
        info[10..14].copy_from_slice(&[0x0a, 0xc4, 0x42, 0xf0]); // 44100 Hz, stereo, 16 bits
        let p = pic(3, b"FRONT");
        let f = [&b"fLaC\0\0\0\x22"[..], &info, &[0x86, 0, 0, p.len() as u8], &p].concat();
        assert_eq!(cover(&file("a.flac", &f)).unwrap().unwrap(), b"FRONT");
    }

    #[test]
    fn a_file_cut_short_or_empty_has_none() {
        let whole = id3(&[apic(3, "front", b"FRONT")]);
        assert_eq!(cover(&file("cut.mp3", &whole[..30])).unwrap(), None);
        assert_eq!(cover(&file("empty.mp3", b"")).unwrap(), None);
        assert!(cover(Path::new("/no/such/file.mp3")).is_err());
    }
}
