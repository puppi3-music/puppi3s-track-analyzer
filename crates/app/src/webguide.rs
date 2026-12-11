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
}
