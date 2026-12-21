//! Cover thumbnails for the page's track lists (docs/UX.md L4): GET /api/art.
//! The picture embedded in a track's file is decoded, cut square, made small and written as a new JPEG: the file's own
//! bytes never reach the browser. Kept in the data folder's art/, one file a track: its cache key on the first line (a
//! file that changed is read again), then the JPEG, or nothing for a track without a picture.

use super::*;
use crate::web::{Ctx, Query};
use image::{ImageFormat, imageops};
use std::io::Cursor;
use std::sync::atomic::{AtomicU64, Ordering};

/// A thumbnail's side: the panel's 72 px on a 2x screen, and some.
const SIDE: u32 = 160;
const QUALITY: u8 = 82;
/// Names how a thumbnail is made: change it when that changes, and every one is made again.
const VERSION: &str = "art1";

pub enum Art {
    /// not a track in the collection: 404
    NotATrack,
    /// nothing to show (no picture in the file, or the file isn't there now): 204, so the browser's console stays quiet
    None,
    Jpeg(Vec<u8>),
}

pub fn art(_: &Ctx, q: &Query) -> Result<Art, Error> {
    let path = q.need("path")?;
    if !db_path().is_file() {
        return Ok(Art::NotATrack);
    }
    let mut con = Con::open(&db_path()).map_err(sql)?;
    if con.query("SELECT 1 FROM tracks WHERE path=?", &[Value::Text(path.into())]).map_err(sql)?.is_empty() {
        return Ok(Art::NotATrack);
    }
    drop(con);
    let Ok(key) = store::cache_key(path, VERSION) else { return Ok(Art::None) };
    let kept = host::home().join("art").join(grids::sha1(path));
    let jpeg = match read_kept(&kept, &key) {
        Some(j) => j,
        None => {
            // a file that can't be read now (a drive going away) isn't remembered as one without a picture
            let found = match tags::cover::cover(Path::new(path)) {
                Err(tags::Error::Io(_)) => return Ok(Art::None),
                r => r.ok().flatten(),
            };
            let j = found.and_then(|b| thumbnail(&b)).unwrap_or_default();
            keep(&kept, &key, &j); // a folder that can't be written: made again next time
            j
        }
    };
    Ok(if jpeg.is_empty() { Art::None } else { Art::Jpeg(jpeg) })
}

fn read_kept(kept: &Path, key: &str) -> Option<Vec<u8>> {
    let mut b = std::fs::read(kept).ok()?;
    b.strip_prefix(key.as_bytes())?.strip_prefix(b"\n")?;
    Some(b.split_off(key.len() + 1))
}

/// Two requests may make the same one: each writes its own file, then moves it into place.
fn keep(kept: &Path, key: &str, jpeg: &[u8]) {
    static N: AtomicU64 = AtomicU64::new(0);
    let tmp = kept.with_extension(format!("{}-{}.tmp", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    let ok = kept.parent().is_none_or(|d| std::fs::create_dir_all(d).is_ok())
        && std::fs::write(&tmp, [key.as_bytes(), b"\n", jpeg].concat()).is_ok()
        && std::fs::rename(&tmp, kept).is_ok();
    if !ok {
        let _ = std::fs::remove_file(&tmp);
    }
}

/// The picture as a small square JPEG, its middle when it isn't square. None: not a picture this reads, or a huge one.
/// The bytes come from anyone's file: only these formats, a size limit, and a decoder that panics is a "no".
fn thumbnail(bytes: &[u8]) -> Option<Vec<u8>> {
    std::panic::catch_unwind(|| {
        let mut r = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?;
        if !matches!(r.format()?, ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::Gif | ImageFormat::WebP | ImageFormat::Bmp) {
            return None;
        }
        let mut limits = image::Limits::default();
        (limits.max_image_width, limits.max_image_height, limits.max_alloc) = (Some(10_000), Some(10_000), Some(512 << 20));
        r.limits(limits);
        let img = r.decode().ok()?;
        let side = img.width().min(img.height());
        let img = img.crop_imm((img.width() - side) / 2, (img.height() - side) / 2, side, side).into_rgba8();
        let small = SIDE.min(side);
        let img = if small < side { imageops::thumbnail(&img, small, small) } else { img };
        // see-through parts on white
        let rgb = image::RgbImage::from_fn(small, small, |x, y| {
            let [r, g, b, a] = img.get_pixel(x, y).0;
            image::Rgb([r, g, b].map(|c| ((u32::from(c) * u32::from(a) + 255 * (255 - u32::from(a)) + 127) / 255) as u8))
        });
        let mut out = vec![];
        rgb.write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, QUALITY)).ok()?;
        Some(out)
    })
    .ok()
    .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32, f: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
        let mut out = Cursor::new(vec![]);
        image::RgbaImage::from_fn(w, h, |x, y| image::Rgba(f(x, y))).write_to(&mut out, ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn a_wide_picture_gives_its_middle() {
        let t = thumbnail(&png(600, 300, |x, _| if (150..450).contains(&x) { [0, 0, 255, 255] } else { [255, 0, 0, 255] })).unwrap();
        let t = image::load_from_memory_with_format(&t, ImageFormat::Jpeg).unwrap().into_rgb8();
        assert_eq!(t.dimensions(), (SIDE, SIDE));
        for p in [(1, 1), (80, 80), (158, 158)] {
            let [r, _, b] = t.get_pixel(p.0, p.1).0;
            assert!(r < 20 && b > 235, "{p:?}");
        }
    }

    #[test]
    fn a_small_one_stays_small_and_clear_parts_are_white() {
        let t = thumbnail(&png(20, 30, |_, _| [0, 0, 0, 0])).unwrap();
        let t = image::load_from_memory(&t).unwrap().into_rgb8();
        assert_eq!(t.dimensions(), (20, 20));
        assert!(t.get_pixel(10, 10).0.iter().all(|c| *c > 250));
    }

    #[test]
    fn what_isnt_a_picture_gives_none() {
        let whole = png(50, 50, |_, _| [1, 2, 3, 255]);
        assert!(thumbnail(b"").is_none());
        assert!(thumbnail(b"<svg onload=alert(1)>").is_none());
        assert!(thumbnail(&whole[..40]).is_none());
        assert!(thumbnail(&png(10_001, 1, |_, _| [0; 4])).is_none());
    }

    #[test]
    fn a_kept_one_is_only_used_for_its_own_key() {
        let d = std::env::temp_dir().join(format!("djta-art-{}", std::process::id()));
        let f = d.join("x");
        keep(&f, "key1", b"JPEG\n\n");
        assert_eq!(read_kept(&f, "key1").unwrap(), b"JPEG\n\n");
        assert_eq!(read_kept(&f, "key"), None);
        assert_eq!(read_kept(&f, "key2"), None);
        keep(&f, "key2", b"");
        assert_eq!(read_kept(&f, "key2").unwrap(), b"");
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
