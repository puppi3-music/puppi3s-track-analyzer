//! /guide/: the guide and command reference this copy ships. What it may serve is unit tests in src/webguide.rs.

mod common;
use common::*;

#[test]
fn the_page_serves_its_guide() {
    let lib = library();
    let web = lib.web();
    let get = |path: &str| {
        let (st, head, body) = web.request_bytes("http://127.0.0.1", "GET", path, None);
        (st, head.to_lowercase(), body)
    };
    for path in ["/guide", "/guide/"] {
        let (st, head, _) = get(path);
        assert_eq!(st, 307, "{path}");
        assert!(head.contains("location: /guide/guide.html"), "{head}");
    }
    let (st, head, body) = get("/guide/GUIDE.html");
    assert!(st == 200 && head.contains("text/html"), "{st} {head}");
    let html = String::from_utf8(body).unwrap();
    assert!(!html.contains("fonts.googleapis.com") && !html.contains("fonts.gstatic.com"));
    // every picture and page it links is there
    let re = regex::Regex::new(r##"(?:src|srcset|href)="((?:img|commands)/[^"#]+)"##).unwrap();
    let links: std::collections::BTreeSet<String> = re.captures_iter(&html).map(|c| c[1].to_string()).collect();
    assert!(links.len() > 10, "{links:?}");
    for l in &links {
        assert_eq!(get(&format!("/guide/{l}")).0, 200, "{l}");
    }
    for f in ["ref.css", "ref.js", "search.js", "search-index.js"] {
        assert_eq!(get(&format!("/guide/commands/{f}")).0, 200, "{f}");
    }
    // nothing else of docs/, however it's spelled
    for path in ["/guide/IDEAS.md", "/guide/notes/bugs.md", "/guide/../Cargo.toml", "/guide/commands/..%2f..%2fCargo.toml", "/guide/commands/%2e%2e/IDEAS.md", "/guidebook"] {
        assert_eq!(get(path).0, 404, "{path}");
    }
    let (st, page) = web.request("GET", "/", None);
    assert!(st == 200 && page.contains("data-guide href=\"/guide/\""));
}

/// No other page may show this one in a frame (and lay its own over the buttons): every answer says so, a refused one too.
#[test]
fn no_answer_goes_in_a_frame() {
    let lib = library();
    let web = lib.web();
    for (method, path) in [("GET", "/"), ("HEAD", "/"), ("GET", "/guide/GUIDE.html"), ("GET", "/api/setup"), ("GET", "/nope"), ("GET", "/api/jobs/start")] {
        let (_, head, _) = web.request_bytes("http://127.0.0.1", method, path, None);
        let head = head.to_lowercase();
        assert!(head.contains("x-frame-options: deny") && head.contains("content-security-policy: frame-ancestors 'none'"), "{method} {path}: {head}");
    }
}
