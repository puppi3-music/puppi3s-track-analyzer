//! /api/art: a track's cover thumbnail (docs/UX.md L4). How one is made is unit tests in src/webart.rs.

use crate::common;
use common::*;
use std::path::Path;

fn png(rgb: [u8; 3]) -> Vec<u8> {
    let mut out = std::io::Cursor::new(vec![]);
    image::RgbImage::from_pixel(300, 300, image::Rgb(rgb)).write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

/// Puts a front cover into a FLAC: a PICTURE block after the first one (STREAMINFO).
fn embed(flac: &Path, pic: &[u8]) {
    let mut b = 3u32.to_be_bytes().to_vec();
    b.extend(9u32.to_be_bytes());
    b.extend(b"image/png");
    b.extend([0; 20]);
    b.extend((pic.len() as u32).to_be_bytes());
    b.extend(pic);
    let f = std::fs::read(flac).unwrap();
    assert_eq!(&f[..4], b"fLaC");
    let mut out = f[..42].to_vec();
    let last = out[4] & 0x80;
    out[4] &= 0x7f;
    out.push(6 | last);
    out.extend(&(b.len() as u32).to_be_bytes()[1..]);
    out.extend(&b);
    out.extend(&f[42..]);
    std::fs::write(flac, out).unwrap();
}

fn art(web: &Web, path: &str) -> (u16, String, Vec<u8>) {
    web.request_bytes("", "GET", &format!("/api/art?path={}", qs(path)), None)
}

fn middle(jpeg: &[u8]) -> [u8; 3] {
    let i = image::load_from_memory_with_format(jpeg, image::ImageFormat::Jpeg).unwrap().into_rgb8();
    assert_eq!(i.dimensions(), (160, 160));
    i.get_pixel(80, 80).0
}

#[test]
fn a_tracks_cover_small_and_kept() {
    let lib = library();
    let (blue, red) = (png([0, 0, 255]), png([255, 0, 0]));
    embed(&lib.files[0], &blue);
    embed(&lib.recording, &blue);
    lib.scan();
    let web = lib.web();
    let path = lib.files[0].to_str().unwrap();
    let (st, head, body) = art(&web, path);
    assert_eq!(st, 200, "{head}");
    let head = head.to_lowercase();
    assert!(head.contains("content-type: image/jpeg") && head.contains("nosniff"), "{head}");
    let [r, _, b] = middle(&body);
    assert!(r < 20 && b > 235);
    let kept = || std::fs::read_dir(lib.data.join("art")).unwrap().count();
    assert_eq!(kept(), 1);
    assert_eq!(art(&web, path).2, body);

    // the file changes: its picture is read again, into the same place
    embed(&lib.files[0], &red); // before the blue one: the first front cover
    let [r, _, b] = middle(&art(&web, path).2);
    assert!(r > 235 && b < 20);
    assert_eq!(kept(), 1);

    // no picture: nothing, and remembered
    assert_eq!(art(&web, lib.files[1].to_str().unwrap()).0, 204);
    assert_eq!(kept(), 2);

    // the file gone for now: nothing, and not remembered
    let away = lib.files[2].with_extension("away");
    std::fs::rename(&lib.files[2], &away).unwrap();
    assert_eq!(art(&web, lib.files[2].to_str().unwrap()).0, 204);
    assert_eq!(kept(), 2);
}

/// Only a track in the collection: not any other file, with a picture or not.
#[test]
fn anything_else_is_not_found() {
    let lib = library();
    let other = lib.tmp.0.join("other.flac");
    std::fs::copy(&lib.files[0], &other).unwrap();
    embed(&other, &png([0, 0, 255]));
    let web = lib.web();
    assert_eq!(art(&web, other.to_str().unwrap()).0, 404); // before any scan
    lib.scan();
    for p in [other.to_str().unwrap(), "/etc/hosts", "", ".."] {
        assert_eq!(art(&web, p).0, 404, "{p}");
    }
    assert!(!lib.data.join("art").exists());
    assert_eq!(web.request("POST", "/api/art", Some("{}")).0, 405);
}
