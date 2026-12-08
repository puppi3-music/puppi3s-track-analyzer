//! /guide/: the guide and the command reference (docs/GUIDE.html, docs/commands/, docs/img/) as this copy ships them, so
//! they match its version and open offline. Only those files: docs/ in a checkout holds private ones too.

use std::path::Path;

/// The guide online, for a copy without docs/.
pub const ONLINE: &str = "https://puppi3-music.github.io/puppi3s-track-analyzer/";

pub enum Guide {
    File(&'static str, Vec<u8>),
    Redirect(&'static str),
    None,
}

/// The answer for `path` (percent-decoded), None when it isn't the guide's. `docs` is the app's docs/.
pub fn guide(docs: &Path, path: &str) -> Option<Guide> {
    let rest = path.strip_prefix("/guide")?;
    Some(match rest.strip_prefix('/') {
        None if rest.is_empty() => Guide::Redirect("/guide/GUIDE.html"),
        None => return None, // /guidebook
        Some("") => Guide::Redirect("/guide/GUIDE.html"),
        Some(rel) => file(docs, rel),
    })
}

fn file(docs: &Path, rel: &str) -> Guide {
    let Some(ctype) = allowed(rel) else { return Guide::None };
    match std::fs::read(docs.join(rel)) {
        Ok(b) if rel.ends_with(".html") => Guide::File(ctype, local(b)),
        Ok(b) => Guide::File(ctype, b),
        Err(_) if rel == "GUIDE.html" => Guide::Redirect(ONLINE),
        Err(_) => Guide::None,
    }
}

/// A shipped file's content type; None for anything else, `..` and odd names included.
fn allowed(rel: &str) -> Option<&'static str> {
    if rel == "GUIDE.html" {
        return Some("text/html; charset=utf-8");
    }
    let (dir, name) = rel.split_once('/')?;
    let (stem, ext) = name.split_once('.')?;
    if stem.is_empty() || !stem.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
        return None;
    }
    match (dir, ext) {
        ("commands", "html") => Some("text/html; charset=utf-8"),
        ("commands", "css") => Some("text/css; charset=utf-8"),
        ("commands", "js") => Some("text/javascript; charset=utf-8"),
        ("img", "png") => Some("image/png"),
        _ => None,
    }
}

/// Without the web fonts' lines: the analyzer's own pages ask no one for anything (and offline they'd wait for it).
fn local(html: Vec<u8>) -> Vec<u8> {
    let web_font = |l: &[u8]| l.starts_with(b"<link ") && (l.windows(20).any(|w| w == b"fonts.googleapis.com") || l.windows(17).any(|w| w == b"fonts.gstatic.com"));
    html.split_inclusive(|b| *b == b'\n').filter(|l| !web_font(l)).flatten().copied().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_shipped_files() {
        for ok in ["GUIDE.html", "commands/index.html", "commands/hype-sets.html", "commands/ref.css", "commands/ref.js", "img/cues-dark.png"] {
            assert!(allowed(ok).is_some(), "{ok}");
        }
        for no in ["POSTING.local.html", "IDEAS.md", "notes/bugs.md", "../README.md", "commands/../GUIDE.html", "commands/..", "img/a.local.png",
                   "commands/.html", "commands\\x.html", "commands/..\\..\\x.html", "commands/a/b.html", "img/x.html", "/etc/passwd", "C:/x.html", ""] {
            assert!(allowed(no).is_none(), "{no}");
        }
    }

    #[test]
    fn without_docs_the_guide_is_the_one_online() {
        let none = Path::new("/no/such/docs");
        assert!(matches!(guide(none, "/guide/GUIDE.html"), Some(Guide::Redirect(ONLINE))));
        assert!(matches!(guide(none, "/guide/commands/index.html"), Some(Guide::None)));
        assert!(guide(none, "/guidebook").is_none() && guide(none, "/").is_none());
    }

    #[test]
    fn web_fonts_are_left_out() {
        let html = b"<head>\r\n<link rel=\"preconnect\" href=\"https://fonts.gstatic.com\" crossorigin>\r\n<link href=\"https://fonts.googleapis.com/css2\">\r\n<link href=\"ref.css\">\r\n</head>".to_vec();
        assert_eq!(local(html), b"<head>\r\n<link href=\"ref.css\">\r\n</head>");
    }
}
