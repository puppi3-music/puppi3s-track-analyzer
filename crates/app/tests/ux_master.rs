//! Not a test: the Rekordbox master.db for `scripts/ux.py make`'s "rekordbox" state (docs/UX.md, the shot list),
//! made as the tests make theirs (SQLCipher with Rekordbox's key, `common::make_master_db`), and
//! Rekordbox chosen in the state's settings.json as the Setup tab does. Ignored unless ux.py runs it:
//!
//!   UX_MASTER_STATE=<state> UX_MASTER_FILES=<list> cargo test --release -p app --features tf,stand-in \
//!     --test ux_master -- --ignored

mod common;

use std::path::PathBuf;

#[test]
#[ignore = "run by scripts/ux.py make"]
fn ux_master_db() {
    let state = PathBuf::from(std::env::var("UX_MASTER_STATE").expect("UX_MASTER_STATE: the state's folder"));
    let list = std::env::var("UX_MASTER_FILES").expect("UX_MASTER_FILES: a file with one track path per line");
    let files: Vec<PathBuf> = std::fs::read_to_string(list).unwrap().lines().filter(|l| !l.is_empty()).map(PathBuf::from).collect();
    // Rekordbox's colours (djmdColor IDs 1-8) on most tracks, every track at 126 BPM
    let colours: Vec<(usize, i64)> = (0..files.len()).filter(|i| i % 5 != 4).map(|i| (i, 1 + (i as i64 % 8))).collect();
    let db = common::make_master_db(&state.join("rekordbox"), &files, &colours, Some(12600), &[]);
    let settings = state.join("data").join("settings.json");
    library::find::choose_app(&settings, "rekordbox").unwrap();
    library::find::choose_database(&settings, Some(db.to_str().unwrap())).unwrap();
    println!("{}: {} tracks", db.display(), files.len());
}
