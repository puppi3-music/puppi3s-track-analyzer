//! The commands and options of the CLI: its source, edited by hand since docs/RUST.md stage 15-6 (before that
//! scripts/gen_cli_spec.py wrote it from the Python app's cli.py).

use crate::argparse::{Arg, Nargs, Parser, Ty};
use store::pyjson::Json;

#[rustfmt::skip]
pub fn parser(prog: &str) -> Parser {
    let mut ap = Parser::new(prog, Some("Local track analyzer"));
    ap.subparsers("cmd");
    {
        let p = ap.add_parser("setup", Some("download the style models"), None, None);
        p.add(Arg::flag(&["--no-maest"], "no_maest").help("skip the larger MAEST genre model"));
    }
    {
        let p = ap.add_parser("install", Some("install a tool the analyzer needs (Windows: Rubber Band's own build; Linux and Windows: webgpu, the GPU plugin for stems)"), None, None);
        p.add(Arg::pos("tool").choices(&["rubberband", "webgpu"]));
    }
    {
        let p = ap.add_parser("gpu", Some("the device stems are made on: say which, and why not the GPU; choose Auto, the CPU or the GPU"), None, None);
        p.add(Arg::opt(&["--use"], "use").choices(&["auto", "cpu", "gpu"]).help("save the choice (an environment variable TRACK_ANALYZER_DEVICE still wins)"));
        p.add(Arg::opt(&["--download"], "download").choices(&["scformer", "subroformer", "sw"]).help("download a stems model (says its size, the compiled copy CoreML keeps and its licence first): scformer for loop parts, subroformer for the best stems, sw for Best+ (BS-RoFormer SW: its checkpoint from its uploader's page, no licence given; the model is built from it, then the download deleted)"));
        p.add(Arg::flag(&["--check"], "check").help("open each stems model that's downloaded as stems would (downloading the GPU plugin if missing, never a model) and check the GPU against the CPU if that isn't known yet"));
        p.add(Arg::flag(&["--clear-cache"], "clear_cache").help("macOS: delete the compiled CoreML models (ours and macOS's copy); the next stems compile again"));
        p.add(Arg::opt(&["--own-model"], "own_model").metavar("FILE").help("add BS-RoFormer SW from your own BS-Rofo-SW-Fixed.ckpt (--download sw fetches it instead). The file is only read; the model built from it (700 MB) goes in the models folder"));
        p.add(Arg::flag(&["--check-own"], "check_own").help("open your own model as stems would (--check leaves it out); on macOS the first time compiles it: about 4 minutes, up to 11 GB of memory, 2.6 GB on disk"));
        p.add(Arg::flag(&["--remove-own"], "remove_own").help("delete the model built from your own file, and its compiled copy; your file isn't touched"));
    }
    {
        let p = ap.add_parser("stems-cache", Some("make each track's stems once and keep them (the stems cache): Fast, Best or Best+ quality; with no option, what the cache holds"), None, None);
        p.add(Arg::flag(&["--make"], "make").help("make stems for the tracks given (files, --playlist or --all); tracks that have them already are skipped"));
        p.add(Arg::pos("files").nargs(Nargs::Star).metavar("FILE").help("--make: these tracks"));
        p.add(Arg::opt(&["--playlist"], "playlist").help("--make: the tracks of this playlist (Traktor's or Rekordbox's)"));
        p.add(Arg::flag(&["--all"], "all").help("--make: every scanned track"));
        p.add(Arg::opt(&["--quality"], "quality").choices(&["fast", "best", "best+", "traktor"]).help("fast: SC-Former. best: SubRoformer. best+: BS-RoFormer SW (gpu --download sw, or your own file). Alone: save it as the default (else Best when SubRoformer is downloaded, else Fast). traktor, with --make: line up the stem files Traktor already has (its own or NUO Stems') with each track, so the player, loop parts and exports read them where they are (nothing copied); no model needed"));
        p.add(Arg::opt(&["--overlap"], "overlap").ty(Ty::Int).help("--make: chunks per window (default: the model's, 2); more is slower and a little smoother"));
        p.add(Arg::flag(&["--no-add-up"], "no_add_up").help("--make: keep the stems as the model gives them (by default they're made to add up to the track)"));
        p.add(Arg::flag(&["--resume"], "resume").help("go on with the batch that was stopped"));
        p.add(Arg::flag(&["--forget"], "forget").help("forget the stopped batch (Resume then has nothing to go on with)"));
        p.add(Arg::flag(&["--run-anyway"], "run_anyway").help("--make / --resume: don't wait while Traktor or Rekordbox is open"));
        p.add(Arg::flag(&["--on-battery"], "on_battery").help("--make / --resume: go on on battery even when it takes longer than the set minutes"));
        p.add(Arg::opt(&["--nml"], "nml").help("--playlist: path to collection.nml"));
        p.add(Arg::flag(&["--clear"], "clear").help("delete every track's stems in the cache"));
        p.add(Arg::opt(&["--folder"], "folder").metavar("PATH").help("move the cache to this folder (an empty one, e.g. on another drive) and keep it there"));
        p.add(Arg::opt(&["--limit"], "limit").ty(Ty::Float).metavar("GB").help("the most the cache keeps (default 50): the least recently used tracks' stems go to make room"));
        p.add(Arg::flag(&["--dry-run"], "dry_run").help("--make / --resume: say what it would take, make nothing"));
    }
    {
        let p = ap.add_parser("stems-export", Some("write tracks' stems as files: four stems, every stem, an Ableton folder or DJ tools, in WAV, AIFF, FLAC, ALAC, AAC, MP3 or Opus (stems not made yet are made first)"), None, None);
        p.add(Arg::pos("files").nargs(Nargs::Star).metavar("FILE").help("these tracks"));
        p.add(Arg::opt(&["--playlist"], "playlist").help("the tracks of this playlist (Traktor's or Rekordbox's)"));
        p.add(Arg::flag(&["--all"], "all").help("every scanned track"));
        p.add(Arg::opt(&["--profile"], "profile").choices(&["four", "full", "ableton", "dj-tools", "traktor"]).default(Json::Str("four".into())).help("four (default): drums, bass, music, vocals. full: every stem the model makes. ableton: every stem, a folder per track. dj-tools: an instrumental, an acapella, drums + bass and a drumless version, one file each. traktor: a Traktor stem file (.stem.mp4) per track, the track and its four stems"));
        p.add(Arg::opt(&["--format"], "format").choices(&["wav16", "wav24", "wav32f", "aiff16", "aiff24", "flac16", "flac24", "alac16", "alac24", "aac", "mp3", "opus", "stem"]).help("how the files are stored (default: the profile's: FLAC 24-bit for four and full, 32-bit float WAV for ableton, AIFF 24-bit for dj-tools, stem for traktor). aac, mp3 and opus add up to the track only approximately; stem (AAC 320 in a Traktor stem file) is traktor's only format"));
        p.add(Arg::opt(&["--bitrate"], "bitrate").ty(Ty::Int).metavar("KBPS").help("aac, mp3, opus: the bit rate (default 256, 320, 256)"));
        p.add(Arg::opt(&["--rate"], "rate").choices(&["source", "44100"]).default(Json::Str("source".into())).help("source (default): each track's own sample rate, so the files add up to it; 44100: 44.1 kHz (opus is always 48 kHz)"));
        p.add(Arg::opt(&["--to"], "to").metavar("FOLDER").help("write into this folder (default: the exports folder, Music/Track Analyzer Stems), in a subfolder per profile"));
        p.add(Arg::opt(&["--template"], "template").metavar("TEXT").help("the files' names (default \"{artist} - {title} - {bpm} - {camelot} - {stem}\"; also {key} and {profile}): the parts between \" - \" that come out empty are left out"));
        p.add(Arg::opt(&["--quality"], "quality").choices(&["fast", "best", "best+", "traktor"]).help("which stems: fast (SC-Former), best (SubRoformer) or best+ (BS-RoFormer SW: gpu --download sw, or your own file), made first where missing (default: the stems cache's); traktor: the stem files Traktor already has (its own or NUO Stems'), AAC, so they add up only approximately"));
        p.add(Arg::flag(&["--undo"], "undo").help("delete the files the last export wrote (those not changed since)"));
        p.add(Arg::flag(&["--run-anyway"], "run_anyway").help("don't wait while Traktor or Rekordbox is open"));
        p.add(Arg::flag(&["--on-battery"], "on_battery").help("go on on battery even when making the stems takes longer than the set minutes"));
        p.add(Arg::opt(&["--nml"], "nml").help("--playlist: path to collection.nml"));
        p.add(Arg::flag(&["--dry-run"], "dry_run").help("say what it would make and write, write nothing"));
    }
    {
        let p = ap.add_parser("update", Some("install the newest release (keeps data/), or go back with --undo"), None, None);
        p.add(Arg::flag(&["--check"], "check").help("only say whether a newer release is out, and what's new"));
        p.add(Arg::flag(&["--undo"], "undo").help("go back to the version before the last update"));
        p.add(Arg::flag(&["--dry-run"], "dry_run").help("show what would change, change nothing"));
    }
    {
        let _ = ap.add_parser("styles", Some("list the 400 Discogs style names and check dj_genres.json"), None, None);
    }
    {
        let p = ap.add_parser("analyze", Some("analyze one file and print JSON"), None, None);
        p.add(Arg::pos("file"));
        p.add(Arg::opt(&["--segments"], "segments").ty(Ty::Float).help("timeline segment length in seconds"));
        p.add(Arg::opt(&["--tracklist"], "tracklist").nargs(Nargs::Opt).konst(Json::Str("auto".into())).metavar("HISTORY.nml").help("for a recorded mix: check it against Traktor's history file of that session (default: found from the recording's date; when none is found, the mix is analysed without it)"));
        p.add(Arg::flag(&["--chapters"], "chapters").help("with --tracklist: YouTube chapter lines for the video's description (needs --offset), and the same from the audio's start for SoundCloud (the JSON's soundcloud)"));
        p.add(Arg::opt(&["--offset"], "offset").metavar("SECONDS").help("how far into the finished video the first track starts (14 or 0:14; read it off the video), for --chapters and --highlights times"));
        p.add(Arg::opt(&["--highlights"], "highlights").nargs(Nargs::Opt).ty(Ty::Int).default(Json::Int(0)).konst(Json::Int(2)).metavar("N").help("for a mix: suggest the N best stretches for short clips (default 2)"));
        p.add(Arg::opt(&["--clip-length"], "clip_length").ty(Ty::Float).default(Json::Float(40.0_f64)).metavar("SECONDS").help("length of each --highlights clip (default 40)"));
        p.add(Arg::opt(&["--clip-mood"], "clip_mood").ty(Ty::Float).default(Json::Float(0.0_f64)).metavar("LU").help("with --highlights: also favour clips that sound party / aggressive, worth up to this many LU of loudness (default 0: loudness and rise only; try 3)"));
        p.add(Arg::flag(&["--json-only"], "json_only").help("for a mix: leave out the readable summary after the JSON"));
        p.add(Arg::opt(&["--out"], "out").metavar("FILE.json").help("save the JSON in this file instead of printing it (replaced once the analysis is done)"));
        p.add(Arg::flag(&["--no-standalone"], "no_standalone").help("with --tracklist: don't look for standalone pieces (long blends that work as their own track)"));
        p.add(Arg::flag(&["--standalone-separate"], "standalone_separate").help("with --tracklist: tracks without a stem file are split into stems by Demucs over the stretch where they play, for the standalone pieces (slow; Demucs's model, about 175 MB, is downloaded the first time)"));
        p.add(Arg::opt(&["--standalone-style"], "standalone_style").choices(&["blend", "clean"]).default(Json::Str("blend".into())).help("with --tracklist: how you mix, for the standalone pieces. blend (default: you blend most of the time): a track counts as playing up to 12 dB below its own level. clean (clean changes): up to 6 dB, so only blends with both tracks near full level count"));
        p.add(Arg::flag(&["--standalone-pairs-only"], "standalone_pairs_only").help("with --tracklist: measure only the two tracks of each change, not also the track before and after (then a run of 3+ tracks, or two that aren't neighbours, isn't seen)"));
        p.add(Arg::flag(&["--no-solo-rework"], "no_solo_rework").help("with --tracklist: don't look for solo reworks (one track alone, played changed: EQ, stems or re-arranged)"));
        p.add(Arg::opt(&["--start"], "start").metavar("HH:MM:SS").help("with --tracklist: when the recording started (read from Traktor's recording name if left out)"));
    }
    {
        let p = ap.add_parser("clips", Some("previews of a mix's clip suggestions from the finished video, then the chosen clips; `clips describe` for clips someone else made"), None, None);
        p.add(Arg::pos("analysis").help("the JSON from analyze --highlights N --offset M:SS"));
        p.add(Arg::opt(&["--video"], "video").required().help("the finished video the offset was read off"));
        p.add(Arg::opt(&["--pick"], "pick").nargs(Nargs::Plus).metavar("N").help("make these clips at full quality: suggestion numbers (1 4) or own ranges (7:35-8:15); without it: 720p previews of every suggestion"));
        p.add(Arg::opt(&["--previews"], "previews").metavar("DIR").help("folder for previews; they go in a subfolder named after the analysis (default: /tmp/clip-previews)"));
        p.add(Arg::opt(&["--out"], "out").metavar("DIR").help("where --pick clips go (default: next to the video)"));
        p.add(Arg::opt(&["--height"], "height").ty(Ty::Int).default(Json::Int(1440)).help("--pick clips' height in pixels (default 1440)"));
        p.add(Arg::opt(&["--bitrate"], "bitrate").default(Json::Str("16M".into())).help("--pick clips' video bitrate (default 16M)"));
        p.add(Arg::flag(&["--force"], "force").help("replace --pick clips that are already there"));
        p.add(Arg::flag(&["--dry-run"], "dry_run").help("list what would be made, write nothing"));
    }
    {
        let p = ap.add_parser("clips-describe", None, Some("dj-track-analyzer clips describe"), Some("Clips someone else cut from the finished video: where each sits in the mix (found by its sound), the track playing, LUFS, rise, energy, and its own genre and moods, for the posts that go with them."));
        p.add(Arg::pos("analysis").help("the mix's JSON from analyze (with --tracklist for the track names)"));
        p.add(Arg::pos("files").nargs(Nargs::Plus).metavar("CLIP").help("the clip files (videos), or a folder of them"));
        p.add(Arg::opt(&["--recording"], "recording").help("the recording the analysis was made from (default: the file named in the JSON)"));
        p.add(Arg::opt(&["--offset"], "offset").metavar("SECONDS").help("how far into the finished video the first track starts, for video times (default: worked out from the JSON's clip suggestions, if it has video times)"));
        p.add(Arg::opt(&["--at"], "at").append().metavar("CLIP=TIME").help("place a clip by hand where its sound isn't found (repeat for several): clip number = its start in the video, e.g. 2=41:20 (a mix time if there's no offset)"));
        p.add(Arg::flag(&["--save"], "save").help("also keep the result in the analysis' JSON (shown on the page)"));
        p.add(Arg::flag(&["--json"], "json").help("print JSON instead of the readable lines"));
    }
    {
        let p = ap.add_parser("scan", Some("analyze a whole collection (resumable), save to database + spreadsheet"), None, None);
        p.add(Arg::pos("folders").nargs(Nargs::Star).help("folders (or files) to scan"));
        p.add(Arg::flag(&["--traktor"], "traktor").help("scan every track in every DJ app found (Traktor and Rekordbox; can be combined with folders)"));
        p.add(Arg::opt(&["--nml"], "nml").help("path to Traktor's collection.nml (default: found automatically)"));
        p.add(Arg::opt(&["--exclude"], "exclude").append().default(Json::List(vec![])).metavar("FOLDER").help("leave this folder out (repeat for several)"));
        p.add(Arg::flag(&["--include-recordings"], "include_recordings").help("also scan your DJ apps' own mix recordings (Traktor's and Rekordbox's; skipped by default)"));
        p.add(Arg::opt(&["--workers"], "workers").ty(Ty::Int).help("parallel analyzers (default: half your CPU cores, max 5)"));
        p.add(Arg::flag(&["--rescan"], "rescan").help("re-analyze files even if already scanned"));
        p.add(Arg::flag(&["--no-grid-check"], "no_grid_check").help("don't check the beat grids of the tracks this scan analyses (and listen to them for cue points), which it does once grids have been checked (grids check)"));
        p.add(Arg::opt(&["--write-tags"], "write_tags").metavar("FIELDS").help("also write results into the files' tags, e.g. genre or genre,bpm,camelot (fields: genre,bpm,key,camelot)"));
        p.add(Arg::opt(&["--csv"], "csv").help("where to write the spreadsheet (default data/collection.csv)"));
    }
    {
        let p = ap.add_parser("tag", Some("write scanned genres (and optionally BPM/key) into your files' tags"), None, None);
        p.add(Arg::pos("folders").nargs(Nargs::Star).help("limit to these folders (default: everything scanned)"));
        p.add(Arg::opt(&["--fields"], "fields").default(Json::Str("genre".into())).help("genre (default), or e.g. genre,bpm,camelot  (fields: genre,bpm,key,camelot)"));
        p.add(Arg::opt(&["--min-score"], "min_score").ty(Ty::Float).default(Json::Float(0.0_f64)).help("skip tracks whose genre score is below this (e.g. 0.2)"));
        p.add(Arg::flag(&["--use-my-genre"], "use_my_genre").help("write your trained genres instead, where one fits (the Setup tab's genre switch on Both or Mine does this always)"));
        p.add(Arg::flag(&["--dry-run"], "dry_run").help("show what would change without touching any file"));
        p.add(Arg::flag(&["--multi"], "multi").help("also add close runner-up genres, e.g. \"Acid Trance; Hard Trance\""));
        p.add(Arg::opt(&["--multi-ratio"], "multi_ratio").ty(Ty::Float).default(Json::Float(0.7_f64)).help("a runner-up needs at least this share of the top score (default 0.7)"));
        p.add(Arg::opt(&["--max-genres"], "max_genres").ty(Ty::Int).default(Json::Int(3)).help("most genres per track with --multi (default 3)"));
    }
    {
        let p = ap.add_parser("untag", Some("restore the genre/BPM/key tags files had before tagging"), None, None);
        p.add(Arg::pos("folders").nargs(Nargs::Star));
        p.add(Arg::flag(&["--dry-run"], "dry_run"));
    }
    {
        let p = ap.add_parser("names", Some("copy the DJ app's artist and title into files whose tags have none (only empty fields)"), None, None);
        p.add(Arg::flag(&["--dry-run"], "dry_run").help("show what would change without touching anything"));
        p.add(Arg::flag(&["--undo"], "undo").help("take the names this wrote out of the files again"));
    }
    {
        let p = ap.add_parser("traktor", Some("put tagged genres into Traktor's collection and create genre Smartlists"), None, None);
        p.add(Arg::opt(&["--nml"], "nml").help("path to collection.nml (default: newest Traktor folder in Documents/Native Instruments; on Windows also the real and OneDrive Documents folders)"));
        p.add(Arg::flag(&["--dry-run"], "dry_run").help("show what would change without touching anything"));
        p.add(Arg::flag(&["--smartlists-only"], "smartlists_only").help("only (re)create the Smartlists, don't update genres"));
        p.add(Arg::flag(&["--no-smartlists"], "no_smartlists").help("only update genres in the collection"));
        p.add(Arg::flag(&["--restamp"], "restamp").help("save each file's current modified time in the collection again, so Traktor doesn't re-read tags a sync tool (Syncthing) only touched; with a tempo view loaded, also gives back the view's values Traktor re-read away (Traktor closed; undo: --undo)"));
        p.add(Arg::flag(&["--undo"], "undo").help("restore collection.nml from before the last run"));
        p.add(Arg::flag(&["--genres-from-analysis"], "genres_from_analysis").help("genres straight from the analysis (as tag --multi picks them), leaving the files' tags alone"));
        p.add(Arg::flag(&["--force"], "force").help("with --undo: restore even if Traktor changed the collection since (loses those changes)"));
        p.add(Arg::flag(&["--no-colors"], "no_colors").help("don't set predicted colours"));
        p.add(Arg::flag(&["--overwrite-colors"], "overwrite_colors").help("also replace colours you set yourself (not recommended)"));
        p.add(Arg::opt(&["--color-min-confidence"], "color_min_confidence").ty(Ty::Float).default(Json::Float(0.0_f64)).help("only set predicted colours at or above this confidence"));
    }
    {
        let p = ap.add_parser("colors", Some("learn your Traktor colour scale from tracks you've coloured"), None, None);
        p.add(Arg::pos("action").choices(&["train", "review", "explain", "apply", "guessed", "switch"]).help("train: learn your scale. switch: which model colours your tracks, as the Setup tab's switch shows it (with --use: change it, no training). review: tracks that disagree with their colour (--apply recolours the clearest ones in Traktor). explain: what each colour means in your collection. apply: scan new Traktor tracks and colour the uncoloured ones. guessed: the colours apply / traktor wrote that nobody has checked (train leaves them out)"));
        p.add(Arg::opt(&["--nml"], "nml").help("path to collection.nml"));
        p.add(Arg::opt(&["--workers"], "workers").ty(Ty::Int).help("parallel workers for the deep listening pass"));
        p.add(Arg::flag(&["--no-deep"], "no_deep").help("skip the MAEST/mood features (faster, less accurate)"));
        p.add(Arg::flag(&["--dry-run"], "dry_run").help("apply / review --apply: show which colours would be set, change nothing"));
        p.add(Arg::opt(&["--min-confidence"], "min_confidence").ty(Ty::Float).help("apply: only set predicted colours at or above this confidence (0-1, default 0). review --apply: only recolour tracks at or above it (default 0.75)"));
        p.add(Arg::flag(&["--apply"], "apply").help("review: recolour the tracks over the thresholds in Traktor (Traktor closed; backup + traktor --undo)"));
        p.add(Arg::flag(&["--yes"], "yes").help("review --apply: recolour every track over the thresholds without asking about each one"));
        p.add(Arg::opt(&["--min-gap"], "min_gap").ty(Ty::Float).default(Json::Float(2.5_f64)).help("review --apply: only recolour tracks this many colours away from yours or more (default 2.5)"));
        p.add(Arg::opt(&["--track"], "track").append().metavar("PATH").help("review --apply: recolour only this track (its full path, as review lists it), whatever the thresholds, without asking; repeat for several"));
        p.add(Arg::flag(&["--planned"], "planned").help("review --apply: write what's marked on the web page's Colours tab (approved tracks recoloured, kept ones on the keep-always list)"));
        p.add(Arg::opt(&["--use"], "use").choices(&["starter", "both", "mine", "auto"]).help("switch (no training) or train (afterwards): set the Setup tab's colour switch: starter = the starter model shipped with the app; both = a mix of yours and the starter's (the share of yours measured best on your tracks); mine = yours only; auto (the default) = the lowest error measured on your tracks"));
        p.add(Arg::flag(&["--refresh-views"], "refresh_views").help("train: afterwards redo every tempo view's colours with the new model (tempo refresh)"));
        p.add(Arg::flag(&["--kept"], "kept").help("review: list the tracks you answered [k]eep always for (review --apply skips them)"));
        p.add(Arg::opt(&["--keep"], "keep").metavar("TEXT").help("review --kept: add the coloured tracks whose path contains TEXT to the keep-always list"));
        p.add(Arg::opt(&["--forget"], "forget").metavar("TEXT").help("review --kept: take tracks whose path contains TEXT off the keep-always list"));
        p.add(Arg::opt(&["--accept"], "accept").metavar("TEXT").help("guessed: these guessed colours are right, learn from them: the tracks whose path contains TEXT (at most 10), or `all`"));
        p.add(Arg::flag(&["--json"], "json").help("explain: print JSON instead of tables"));
    }
    {
        let p = ap.add_parser("hype", Some("find tracks by how hype they are (1-10), optionally write it to Traktor's Comment"), None, None);
        p.add(Arg::flag(&["--least"], "least").help("least hype (chill) first"));
        p.add(Arg::opt(&["--colour", "--color"], "colour").help("only this colour (yours, else predicted)"));
        p.add(Arg::opt(&["--bpm"], "bpm").ty(Ty::Float).help("only tracks near this BPM"));
        p.add(Arg::opt(&["--bpm-tolerance"], "bpm_tolerance").ty(Ty::Float).default(Json::Float(4.0_f64)).help("BPM window in %% (default 4)"));
        p.add(Arg::opt(&["--key"], "key").help("only tracks that mix with this Camelot key, e.g. 8A"));
        p.add(Arg::flag(&["--gems"], "gems").help("hype 8+ but rated 4 stars or less, or played at most once"));
        p.add(Arg::opt(&["--limit"], "limit").ty(Ty::Int).default(Json::Int(25)));
        p.add(Arg::flag(&["--traktor"], "traktor").help("write 'Hype NN' into Comment (Traktor closed)"));
        p.add(Arg::flag(&["--remove"], "remove").help("with --traktor: take the Hype part out of Comment again"));
        p.add(Arg::flag(&["--clean-comment2"], "clean_comment2").help("with --traktor: only take old 'Hype NN' out of Comment 2 (your own text there stays)"));
        p.add(Arg::flag(&["--dry-run"], "dry_run").help("with --traktor: show what would change"));
        p.add(Arg::flag(&["--force"], "force").help("with --traktor: write even though Traktor is set to write tags into your files"));
        p.add(Arg::opt(&["--nml"], "nml").help("path to collection.nml"));
        p.add(Arg::flag(&["--native"], "native").help("use the normal library even while a tempo view is loaded"));
        p.add(Arg::flag(&["--json"], "json").help("print JSON instead of a table"));
    }
    {
        let p = ap.add_parser("set", Some("plan a set along an arc of colour (hard ↔ pretty) and hype, with keys that mix"), None, None);
        p.add(Arg::opt(&["--arc"], "arc").default(Json::Str("warmup".into())).help("warmup (default), peak, journey, closing, mine (learned from your Traktor History), or points like Magenta/3,Red/9,Violet/6 (colour/hype, evenly spaced)"));
        p.add(Arg::opt(&["--tracks"], "tracks").ty(Ty::Int).default(Json::Int(20)).help("how many tracks (default 20)"));
        p.add(Arg::opt(&["--tempo"], "tempo").ty(Ty::Float).help("plan with colours and hype as heard at this BPM (its tempo view; you play every track there)"));
        p.add(Arg::opt(&["--bpm-step"], "bpm_step").ty(Ty::Float).help("each next track within this many %% of the last one's BPM"));
        p.add(Arg::opt(&["--bpm"], "bpm").help("only tracks in this BPM range, e.g. 124-132 (with --bpm-step: the set's BPM rises from the first to the second)"));
        p.add(Arg::opt(&["--genre"], "genre").help("only tracks with this genre (any of their top three)"));
        p.add(Arg::opt(&["--playlist"], "playlist").help("only tracks in this Traktor playlist (your crate)"));
        p.add(Arg::opt(&["--min-stars"], "min_stars").ty(Ty::Int).help("only tracks rated this many stars or more"));
        p.add(Arg::opt(&["--start"], "start").metavar("TEXT").help("open with the track matching TEXT"));
        p.add(Arg::opt(&["--end"], "end").metavar("TEXT").help("end with the track matching TEXT"));
        p.add(Arg::opt(&["--exclude"], "exclude").append().metavar("TEXT").help("leave out tracks matching TEXT (repeatable)"));
        p.add(Arg::flag(&["--traktor"], "traktor").help("also write the set as a playlist in Traktor's 'Sets (Track Analyzer)' folder (Traktor closed)"));
        p.add(Arg::opt(&["--name"], "name").help("with --traktor: the playlist's name (default 'Set <date> <arc>'); a playlist of that name in the folder is replaced"));
        p.add(Arg::opt(&["--remove"], "remove").metavar("NAME").help("take the playlist NAME out of the 'Sets (Track Analyzer)' folder again"));
        p.add(Arg::flag(&["--dry-run"], "dry_run").help("with --traktor / --remove: show what would change"));
        p.add(Arg::opt(&["--nml"], "nml").help("path to collection.nml"));
        p.add(Arg::flag(&["--json"], "json").help("print JSON instead of a table"));
    }
    {
        let p = ap.add_parser("crates", Some("warm-up, peak and closing crates from colour and hype, optionally as Traktor playlists"), None, None);
        p.add(Arg::opt(&["--tempo"], "tempo").ty(Ty::Float).help("use colours and hype as heard at this BPM (its tempo view); playlists get ' @<BPM>' in their name"));
        p.add(Arg::opt(&["--warmup-max-hype"], "warmup_max_hype").ty(Ty::Int).default(Json::Int(5)).help("Warm-up: Green…Magenta with hype up to this (default 5)"));
        p.add(Arg::opt(&["--peak-min-hype"], "peak_min_hype").ty(Ty::Int).default(Json::Int(8)).help("Peak: Red…Yellow with hype from this (default 8)"));
        p.add(Arg::opt(&["--closing-min-hype"], "closing_min_hype").ty(Ty::Int).default(Json::Int(6)).help("Closing: Blue…Magenta with hype from this (default 6)"));
        p.add(Arg::opt(&["--bpm"], "bpm").help("only tracks in this BPM range, e.g. 124-132"));
        p.add(Arg::opt(&["--genre"], "genre").help("only tracks with this genre (any of their top three)"));
        p.add(Arg::opt(&["--playlist"], "playlist").help("only tracks in this Traktor playlist"));
        p.add(Arg::opt(&["--min-stars"], "min_stars").ty(Ty::Int).help("only tracks rated this many stars or more"));
        p.add(Arg::opt(&["--exclude"], "exclude").append().metavar("TEXT").help("leave out tracks matching TEXT (repeatable)"));
        p.add(Arg::opt(&["--limit"], "limit").ty(Ty::Int).default(Json::Int(15)).help("tracks shown per crate (all are written; default 15)"));
        p.add(Arg::flag(&["--traktor"], "traktor").help("write the crates as playlists in Traktor's 'Crates (Track Analyzer)' folder (Traktor closed); re-running replaces them"));
        p.add(Arg::flag(&["--remove"], "remove").help("take the crate playlists (of --tempo's view, if given) out again"));
        p.add(Arg::flag(&["--dry-run"], "dry_run").help("with --traktor / --remove: show what would change"));
        p.add(Arg::opt(&["--nml"], "nml").help("path to collection.nml"));
        p.add(Arg::flag(&["--json"], "json").help("print JSON instead of tables"));
    }
    {
        let p = ap.add_parser("tempo", Some("your catalogue as heard at one tempo with key lock (default 145 BPM)"), None, None);
        p.add(Arg::pos("action").choices(&["scan", "report", "export", "nml", "load", "native", "refresh", "status"]).help("scan: analyse every track stretched to --bpm (cached, resumable). report: what changes. export: the view's spreadsheet. nml: a standalone collection.nml of the view. load: switch Traktor to the view (Traktor closed). native: switch back. refresh: redo genres/colours/hype from the cache. status"));
        p.add(Arg::opt(&["--bpm"], "bpm").ty(Ty::Float).default(Json::Float(145.0_f64)).help("the tempo you play at (default 145)"));
        p.add(Arg::flag(&["--all"], "all").help("scan: every tempo view you have, one after the other, instead of --bpm"));
        p.add(Arg::opt(&["--workers"], "workers").ty(Ty::Int).help("scan: parallel analyzers (default: half your CPU cores, max 5)"));
        p.add(Arg::flag(&["--rescan"], "rescan").help("scan: analyse again even if cached"));
        p.add(Arg::opt(&["--nml"], "nml").help("path to Traktor's collection.nml"));
        p.add(Arg::opt(&["--out"], "out").help("export / nml: where to write (default data/at-<bpm>/)"));
        p.add(Arg::flag(&["--dry-run"], "dry_run").help("load / native: show what would change"));
        p.add(Arg::flag(&["--force"], "force").help("load: even while Traktor is set to write tags to your files"));
        p.add(Arg::flag(&["--lexicon"], "lexicon").help("load / native: switch Lexicon too (Lexicon open, Settings → Integrations → Local API on)"));
        p.add(Arg::flag(&["--switch"], "switch").help("load: go straight from the view Traktor has loaded to this one, in one step"));
        p.add(Arg::flag(&["--previous"], "previous").help("load: the view loaded before the last --switch again (its undo)"));
        p.add(Arg::opt(&["--limit"], "limit").ty(Ty::Int).default(Json::Int(15)).help("report: tracks per list"));
        p.add(Arg::flag(&["--json"], "json").help("report: print JSON"));
    }
    {
        let p = ap.add_parser("cues", Some("cue points and a mix loop per track, learned from the cues you set yourself"), None, None);
        p.add(Arg::pos("action").choices(&["train", "scan", "show", "apply", "switch"]).help("train: learn from your own cues (listens to the cued tracks first). switch: which model suggests, as the Setup tab's switch shows it (with --use: change it). scan: listen to every track with a beat grid. show: suggestions for one track. apply: write the cues you approved in the web page into Traktor (Traktor closed)"));
        p.add(Arg::pos("track").nargs(Nargs::Opt).help("show: part of the track's file name"));
        p.add(Arg::opt(&["--nml"], "nml").help("path to collection.nml"));
        p.add(Arg::opt(&["--workers"], "workers").ty(Ty::Int).help("parallel listeners (default: half your CPU cores, max 5)"));
        p.add(Arg::flag(&["--rescan"], "rescan").help("scan: listen again even if measured"));
        p.add(Arg::flag(&["--dry-run"], "dry_run").help("apply: show what would be written, change nothing"));
        p.add(Arg::opt(&["--use"], "use").choices(&["starter", "both", "mine", "auto"]).help("switch (no training) or train (afterwards): set the Setup tab's cue switch: starter = the starter model shipped with the app; both = a mix of yours and the starter's (the share of yours measured best on your tracks); mine = yours only; auto (the default) = the lowest error measured on your tracks"));
    }
    {
        let p = ap.add_parser("grids", Some("check that Traktor's beat grids sit on the kicks, and move the ones you approve"), None, None);
        p.add(Arg::pos("action").choices(&["check", "show", "apply"]).help("check: measure every track with a beat grid (cached). show: one track's measurement and its stem file. apply: move the grids you approved in the web page, with your cues (Traktor closed)"));
        p.add(Arg::pos("track").nargs(Nargs::Opt).help("show: part of the track's file name"));
        p.add(Arg::opt(&["--nml"], "nml").help("path to collection.nml"));
        p.add(Arg::opt(&["--workers"], "workers").ty(Ty::Int).help("check: parallel workers (default: half your CPU cores, max 6)"));
        p.add(Arg::flag(&["--rescan"], "rescan").help("check: measure again even if measured"));
        p.add(Arg::flag(&["--dry-run"], "dry_run").help("apply: show what would be written, change nothing"));
    }
    {
        let p = ap.add_parser("stems", Some("check Traktor's generated stems: tracks whose stem is missing or not flagged, and stem files no track names (orphans); relink orphans to their tracks"), None, None);
        p.add(Arg::opt(&["--nml"], "nml").help("path to collection.nml"));
        p.add(Arg::flag(&["--fix"], "fix").help("move each orphan that matches one track (artist, title, length) to that track's stem name and set the track's stems flag, also where only the flag is missing (Traktor closed; undo: --undo)"));
        p.add(Arg::opt(&["--only"], "only").help("--fix: only these moves, OLD=NEW pairs of stem IDs (comma-separated), also ones with more than one way; --trash: only these left-over stem IDs"));
        p.add(Arg::flag(&["--trash"], "trash").help("send left-over orphans (no track to go to, or their track has a new stem) to the Trash"));
        p.add(Arg::flag(&["--make"], "make").help("write our stem files where Traktor looks for each track's stems, for tracks without one, and set their stems flag: stems not made yet are made first; the files and flags are written while Traktor is closed (undo: --undo)"));
        p.add(Arg::pos("files").nargs(Nargs::Star).metavar("FILE").help("--make, --sound: only these tracks (default: every track in the collection)"));
        p.add(Arg::opt(&["--playlist"], "playlist").help("--make: only this playlist's tracks"));
        p.add(Arg::opt(&["--quality"], "quality").choices(&["fast", "best", "best+"]).help("--make: which stems (default: best+ when BS-RoFormer SW is there, else best)"));
        p.add(Arg::flag(&["--replace-traktors"], "replace_traktors").help("--make: also replace the stem files Traktor made itself (never NUO Stems' or this app's), each moved to \"Stems backup\" beside the stems folder first"));
        p.add(Arg::opt(&["--limit"], "limit").ty(Ty::Int).help("--make: at most this many tracks this run"));
        p.add(Arg::flag(&["--run-anyway"], "run_anyway").help("--make: make the stems even while Traktor or Rekordbox is open (the files are still written only while Traktor is closed)"));
        p.add(Arg::flag(&["--on-battery"], "on_battery").help("--make: go on on battery"));
        p.add(Arg::flag(&["--sound"], "sound").help("listen to each linked track's stem file against the track: fine, off in time, or not matching it (another version of the track); nothing is changed"));
        p.add(Arg::flag(&["--replace-flagged"], "replace_flagged").help("--make: also replace the stem files --sound found off in time or not matching their track, whoever made them (NUO Stems', Traktor's own or this app's, never another app's), each moved to \"Stems backup\" first"));
        p.add(Arg::flag(&["--keep"], "keep").help("delete the originals --make --replace-traktors or --replace-flagged kept in \"Stems backup\" (the last run can't be undone then)"));
        p.add(Arg::flag(&["--undo"], "undo").help("take back the last fix (its stems moved back, collection.nml put back) or --make (our files deleted, the originals moved back, the flags it set cleared)"));
        p.add(Arg::flag(&["--force"], "force").help("with --undo: put collection.nml back even if Traktor changed it since (loses those changes)"));
        p.add(Arg::flag(&["--dry-run"], "dry_run").help("show what would change without touching anything"));
    }
    {
        let _ = ap.add_parser("regenre", Some("recompute the genres of scanned tracks from the cache (after editing dj_genres.json)"), None, None);
    }
    {
        let p = ap.add_parser("keys", Some("MusicalKeyCNN's key for scanned tracks without one, compared with Essentia's and Traktor's keys"), None, None);
        p.add(Arg::flag(&["--rescan"], "rescan").help("measure every track again, not only those without a CNN key"));
        p.add(Arg::opt(&["--workers"], "workers").ty(Ty::Int).help("tracks measured at once (default: all cores but two)"));
        p.add(Arg::opt(&["--show"], "show").ty(Ty::Int).default(Json::Int(20)).help("how many least confident CNN keys to list (default 20)"));
        p.add(Arg::flag(&["--json"], "json").help("print JSON instead of the report"));
    }
    {
        let p = ap.add_parser("export", Some("write the scanned collection to a CSV spreadsheet"), None, None);
        p.add(Arg::pos("out").nargs(Nargs::Opt));
        p.add(Arg::flag(&["--native"], "native").help("use the normal library even while a tempo view is loaded"));
    }
    {
        let p = ap.add_parser("stats", Some("summary of the scanned collection"), None, None);
        p.add(Arg::flag(&["--native"], "native").help("use the normal library even while a tempo view is loaded"));
    }
    {
        let p = ap.add_parser("train", Some("train your own genres from a folder (the Setup tab's Learn your own genres)"), None, None);
        p.add(Arg::pos("folder").nargs(Nargs::Opt).help("one subfolder or .m3u8 playlist per genre, 20-50 example tracks each"));
        p.add(Arg::flag(&["--by-tag"], "by_tag").help("the folder's files are grouped by the genre in their own tags (ID3 etc.) instead of by subfolder; subfolders are searched too"));
        p.add(Arg::opt(&["--traktor-playlist"], "traktor_playlist").append().metavar("PLAYLIST").help("learn from Traktor playlists instead: each is a genre named after it (repeat for each, at least 2; in folders as \"DJ / Hyperpop\")"));
        p.add(Arg::opt(&["--traktor-genre"], "traktor_genre").append().metavar("GENRE").help("learn from Traktor's Genre field instead: the tracks with this genre (repeat for each genre, at least 2)"));
        p.add(Arg::opt(&["--use"], "use").choices(&["starter", "both", "mine"]).help("the Setup tab's genre switch: starter = built-in genres only; both = yours where one fits, built-in elsewhere; mine = the nearest of yours on every track"));
    }
    {
        let p = ap.add_parser("web", Some("browse everything in a local web page (also holds, cue approvals, loop samples)"), None, None);
        p.add(Arg::opt(&["--host"], "host").default(Json::Str("127.0.0.1".into())));
        p.add(Arg::opt(&["--port"], "port").ty(Ty::Int).default(Json::Int(8766)));
        p.add(Arg::opt(&["--logs"], "logs").append().metavar("FOLDER").help("folder with saved JSON output, e.g. analyze results of mixes (default logs/; repeat for several)"));
        p.add(Arg::flag(&["--no-open"], "no_open").help("don't open the browser"));
        p.add(Arg::opt(&["--export"], "export").metavar("FILE.html").help("save a read-only snapshot of the page as one HTML file instead of serving it"));
    }
    {
        let p = ap.add_parser("mixes", Some("what your analysed recorded mixes add up to: keys Traktor may have wrong, mood as played vs the tempo view, your sets by fifth, key changes"), None, None);
        p.add(Arg::opt(&["--logs"], "logs").append().metavar("FOLDER").help("folder with the saved mix analyses (default logs/; repeat for several)"));
        p.add(Arg::flag(&["--json"], "json").help("print the report as JSON"));
        p.add(Arg::flag(&["--peaks"], "peaks").help("measure the recordings' highest peaks and where they clip (distort), and the levels of their transcoded files, for the mixes without them yet"));
        p.add(Arg::flag(&["--again"], "again").help("with --peaks: the mixes measured before too"));
        p.add(Arg::opt(&["--transcode"], "transcode").metavar("FORMATS").help("make files to upload of a mix's recording: wav, flac and/or mp3 (e.g. flac,mp3), at a set loudness and without the silence at its ends; the recording isn't touched"));
        p.add(Arg::opt(&["--mix"], "mix").append().metavar("NAME").help("with --peaks or --transcode: only this mix, by its recording's name or its saved analysis (repeat for several)"));
        p.add(Arg::opt(&["--recording"], "recording").append().metavar("FILE").help("with --transcode: a recording that isn't analysed yet, by its path or its name in the DJ app's Recordings folder (repeat for several)"));
        p.add(Arg::opt(&["--to"], "to").metavar("FOLDER").help("with --transcode: write there (default: beside the recording)"));
        p.add(Arg::opt(&["--target-lufs"], "target_lufs").ty(Ty::Float).default(Json::Float(-14.0)).metavar("LUFS").help("with --transcode: how loud (default -14)"));
        p.add(Arg::opt(&["--ceiling"], "ceiling").ty(Ty::Float).default(Json::Float(-1.0)).metavar("DB").help("with --transcode: the highest true peak (default -1)"));
        p.add(Arg::opt(&["--mp3-lufs"], "mp3_lufs").ty(Ty::Float).metavar("LUFS").help("with --transcode: how loud the MP3 is (default: as --target-lufs)"));
        p.add(Arg::opt(&["--mp3-ceiling"], "mp3_ceiling").ty(Ty::Float).metavar("DB").help("with --transcode: the MP3's highest true peak before it's encoded, which raises it a little (default: as --ceiling)"));
        p.add(Arg::flag(&["--no-limit"], "no_limit").help("with --transcode: never limit the peaks; where they'd go over the ceiling it ends up quieter"));
        p.add(Arg::flag(&["--no-loudness"], "no_loudness").help("with --transcode: leave the loudness as it is"));
        p.add(Arg::opt(&["--silence"], "silence").ty(Ty::Float).default(Json::Float(-60.0)).metavar("DB").help("with --transcode: quieter than this is silence (default -60)"));
        p.add(Arg::flag(&["--no-trim"], "no_trim").help("with --transcode: keep the silence at the start and end"));
        p.add(Arg::opt(&["--bitrate"], "bitrate").ty(Ty::Int).default(Json::Int(320)).metavar("KBPS").help("with --transcode: the MP3's (default 320)"));
        p.add(Arg::flag(&["--replace"], "replace").help("with --transcode: replace files that are there already (default: keep them)"));
        p.add(Arg::flag(&["--dry-run"], "dry_run").help("with --peaks: measure, but save nothing; with --transcode: say which files it would write"));
    }
    {
        let p = ap.add_parser("hold", Some("keep tracks' genre or colour as they are when writing to files, Traktor or Lexicon"), None, None);
        p.add(Arg::opt(&["--genre"], "genre").metavar("TEXT").help("hold the genre of the scanned tracks whose path contains TEXT"));
        p.add(Arg::opt(&["--colour", "--color"], "colour").metavar("TEXT").help("hold the colour of the scanned tracks whose path contains TEXT"));
        p.add(Arg::flag(&["--release"], "release").help("with --genre/--colour: take those tracks off the hold list"));
    }
    {
        let p = ap.add_parser("edit", Some("set a track's colour, key, genre, hype or BPM by hand (into Traktor too)"), None, None);
        p.add(Arg::pos("track").nargs(Nargs::Opt).help("the track's path, or text in it (one match); none = list the tracks edited by hand"));
        p.add(Arg::opt(&["--colour", "--color"], "colour").help("Red … Magenta, or 1-7"));
        p.add(Arg::opt(&["--key"], "key").help("Camelot (8A) or a key like Am, F#, Eb minor"));
        p.add(Arg::opt(&["--genre"], "genre").help("genre (held, so tag / traktor / tempo load keep it)"));
        p.add(Arg::opt(&["--hype"], "hype").help("1-10 (kept when hype is scored again)"));
        p.add(Arg::opt(&["--bpm"], "bpm").help("whole BPM the analyzer uses; Traktor's own BPM and grid stay"));
        p.add(Arg::opt(&["--clear"], "clear").append().choices(&["colour", "genre", "hype", "bpm"]).default(Json::List(vec![])).help("back to the analysis (colour: off the keep-always list); repeat for several"));
        p.add(Arg::flag(&["--no-traktor"], "no_traktor").help("change the analyzer only, not Traktor"));
        p.add(Arg::flag(&["--dry-run"], "dry_run").help("show what would change, write nothing"));
    }
    {
        let p = ap.add_parser("sync", Some("everything into your DJ app in one go: genres, colours, hype, cues, grid fixes, crates"), None, None);
        p.add(Arg::opt(&["--nml"], "nml").help("path to collection.nml (Traktor; Rekordbox uses the Setup tab's database)"));
        p.add(Arg::flag(&["--dry-run"], "dry_run").help("preview each step, write nothing"));
        p.add(Arg::opt(&["--only"], "only").help("comma-separated steps: tracks,colours,genres,genre_picks,keys,hype,cues,grids,crates,samples,stems (with --copy: tracks,genres,colours,cues,grids,playlists,samples)"));
        p.add(Arg::flag(&["--copy"], "copy").help("copy the other DJ app's library (Traktor <-> Rekordbox) into the chosen one: tracks, genres, colours, hot cues, grids, playlists, samples; with --undo: undo the last copy"));
        p.add(Arg::flag(&["--undo"], "undo").help("put back the library from before the last sync"));
        p.add(Arg::flag(&["--force"], "force").help("with --undo: restore even if your DJ app changed the library since"));
        p.add(Arg::flag(&["--json"], "json").help("full result as JSON"));
    }
    {
        let names: Vec<String> = ap.subs.iter().filter(|s| s.help.is_some()).map(|s| s.name.clone()).chain(["help".to_string()]).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let p = ap.add_parser("help", Some("list every command (--all), or show one command's options"), None, None);
        p.add(Arg::pos("command").nargs(Nargs::Opt).choices(&names).metavar("COMMAND").help("the command whose options to show (same as COMMAND -h)"));
        p.add(Arg::flag(&["--all"], "all").help("list every command, also on Simple"));
        // it runs everywhere, but only Simple's last line names it: Full's lists stay 1.x's (tests/goldens_cli.rs)
        ap.unnamed.push("help".into());
    }
    ap
}

/// The commands `-h` lists on Simple (stage 16, docs/RUST.md "2.0.0: easier to use"): the everyday path.
pub const EVERYDAY: &[&str] = &["web", "setup", "scan", "sync", "update", "stats"];

/// Simple's `-h`: only the everyday commands, then how to see the rest. Every command still runs.
pub fn simple(ap: &mut Parser) {
    let more = ap.subs.iter().filter(|s| s.help.is_some() && !EVERYDAY.contains(&s.name.as_str()) && !ap.unnamed.contains(&s.name)).count();
    let epilog = format!("{more} more: {} help --all", ap.prog);
    ap.list_only(EVERYDAY, &epilog);
}
