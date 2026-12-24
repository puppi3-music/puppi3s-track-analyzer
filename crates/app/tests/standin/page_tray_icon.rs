//! The tray icon's routes (crates/app/src/trayicon.rs): what the icon asks for every 2 s, the
//! Setup tab's switch and the page's one hello.

use crate::common;
use common::*;

fn yes(j: &Json, k: &str) -> bool {
    at(j, k) == &Json::Bool(true)
}

#[test]
fn the_icon_is_shown_until_the_switch_hides_it() {
    let lib = library();
    let web = lib.web();
    // no icon has asked: the page has nothing to say about one
    assert!(!yes(&web.get("/api/tray-icon?page=1"), "there"));
    let icon = web.get("/api/tray-icon");
    assert!(yes(&icon, "show") && !yes(&icon, "busy"), "{icon:?}");
    assert_eq!(at(&icon, "line"), &Json::Str(String::new()));
    assert!(matches!(at(&icon, "pid"), Json::Int(p) if *p > 1), "{icon:?}"); // the icon beside a launcher goes with it
    // a desktop that shows no icons (GNOME without its extension): nothing to speak of either
    web.get("/api/tray-icon?seen=0");
    assert!(!yes(&web.get("/api/tray-icon?page=1"), "there"));
    web.get("/api/tray-icon");
    let page = web.get("/api/tray-icon?page=1");
    assert!(yes(&page, "there") && yes(&page, "show") && !yes(&page, "met"), "{page:?}");
    assert_eq!(web.post("/api/tray-icon/set", r#"{"show": false}"#).0, 200);
    assert_eq!(web.post("/api/tray-icon/set", r#"{"met": true}"#).0, 200);
    assert!(!yes(&web.get("/api/tray-icon"), "show"));
    let page = web.get("/api/tray-icon?page=1");
    assert!(yes(&page, "met") && !yes(&page, "show"), "{page:?}");
    // the menu's tick follows the Setup tab's debug log switch
    assert!(!yes(&web.get("/api/tray-icon"), "debug"));
    web.post("/api/debug-log", r#"{"on": true}"#);
    assert!(yes(&web.get("/api/tray-icon"), "debug"));
    // back on: the default, so nothing is kept in settings.json
    assert_eq!(web.post("/api/tray-icon/set", r#"{"show": true}"#).0, 200);
    assert!(yes(&web.get("/api/tray-icon"), "show"));
    assert!(!std::fs::read_to_string(lib.data.join("settings.json")).unwrap().contains("\"tray_icon\""));
    assert_ne!(web.post("/api/tray-icon/set", r#"{"show": "no"}"#).0, 200);
}

/// Report a problem: the version, the last job and its end, without the tracks' and folders' names unless asked for.
#[test]
fn a_report_has_the_last_job_and_hides_names() {
    let lib = library();
    let web = lib.web();
    let text = |q: &str| match at(&web.get(q), "text") { Json::Str(t) => t.clone(), x => panic!("{x:?}") };
    let first = text("/api/report");
    assert!(first.contains("- Version: ") && first.contains("- System: ") && !first.contains("Last job"), "{first}");
    let folder = lib.music.join("Secret Folder");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("Ann - Hidden Song.wav"), b"not audio").unwrap();
    let options = format!(r#"{{"action": "scan", "options": {{"folders": [{:?}]}}}}"#, folder.display().to_string());
    assert_eq!(web.post("/api/jobs/start", &options).0, 200);
    let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while at(at(&web.get("/api/jobs"), "job"), "running").truthy() {
        assert!(std::time::Instant::now() < end, "the scan didn't end");
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let (hidden, all) = (text("/api/report"), text("/api/report?names=1"));
    assert!(hidden.contains("**Last job: Scan your music (") && all.contains("Secret Folder"), "{hidden}\n---\n{all}");
    assert!(!hidden.contains("Secret") && !hidden.contains("Hidden Song"), "{hidden}");
    // started without a launcher: no log file
    assert_eq!(at(&web.get("/api/log"), "file"), &Json::Null);
}
