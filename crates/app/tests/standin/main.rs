//! The app's tests on the made-up library with the analysis stood in for (the `stand-in` feature), in one test
//! binary: each file here was a test binary of its own, which compiled tests/common and linked the whole
//! dependency tree again (36 binaries).

#[path = "../common/mod.rs"]
mod common;

mod backups;
mod cli;
mod clips;
mod collection_write;
mod mygenres;
mod names;
mod offsets;
mod page_art;
mod page_bad_input;
mod page_colours;
mod page_debug_log;
mod page_doing;
mod page_history;
mod page_hype;
mod page_jobs;
mod page_mix;
mod page_quit;
mod page_setup;
mod page_stats;
mod page_sync;
mod page_tracks;
mod page_tray_icon;
mod rekordbox;
mod rekordbox_cues;
mod rekordbox_grids;
mod rekordbox_sets;
mod rekordbox_write;
mod stamp;
mod switches;
mod sync;
mod update;
