---
name: audit-sync
description: Audit the Traktor and Rekordbox connection (reading collection.nml and master.db, sync, sync --copy, crates and sets, cues, grids, tempo views, backups and undo) on isolated copies of the real libraries. Use when asked to review, audit or check the sync, the copy between Traktor and Rekordbox, playlists, cue or grid writes or undo, and after changing traktor.rs, write.rs, rekordbox.rs, rbwrite.rs, anlz.rs, rbsync.rs or tk.rs.
---

# Audit the Traktor and Rekordbox connection

Goal: find anything that loses or changes what the user has in their DJ apps, or that one app gets and the other
doesn't. Report findings, then ask before fixing (the user decides; see CLAUDE.md).

The Rust tests (`sync.rs`, `rekordbox_*.rs`, `collection_write.rs`, `backups.rs`) cover made-up libraries. This runs the
same writes on copies of real ones, which hold what nobody thinks of making up.

## Never touch the real libraries

- Only run writers through `scripts/checks.py`. It clones both libraries and `data/`, points HOME and
  TRACK_ANALYZER_HOME at the clone, and runs the binary under `sandbox-exec`, which refuses file writes outside the
  clone and outgoing connections (Lexicon's API). TRACK_ANALYZER_HOME alone isolates nothing: the DJ apps' libraries
  are found through HOME.
- Never set TRACK_ANALYZER_TRAKTOR_CLOSED or answer "it's closed" for the user. With Traktor or Rekordbox open the write
  checks say `skip`: ask the user to quit it.
- macOS only. The last line must be `real files unchanged`; if it isn't, stop and tell the user first.

## 1. Run the live checks

```
sh scripts/app-build.sh          # if the sources are newer than the binary (the script says so)
.venv/bin/python .claude/skills/audit-sync/scripts/checks.py > logs/audit-sync.log 2>&1
```

About 4 minutes for everything (give the user the `tail -f` line). Check names run only those; `--app traktor` or
`--app rekordbox` one side; `--keep` leaves the copies and prints where (delete them afterwards).

| Check | What it proves |
|---|---|
| `read` | Both libraries read without the app (XML, SQLCipher, ANLZ) match what the page says: BPM, key, cue counts, cue slots and times. |
| `match` | Which tracks each side has; pairs that differ only in spelling (Unicode form, case). |
| `roundtrip` | Sync, copy, genres, a set, a tempo view: the preview writes nothing, the write changes only the fields in `MAY`, the user's cues, colours, stars, comment text and playlists stay, a genre's Smartlist goes only if the preview names it, undo is byte for byte. The sync has a cue add, a cue move, two grid fixes and a key choice approved on the copy; its undo brings them back. `edit` sets one track's key by hand (`edit --key`). Key fields (`KeyID`, Traktor's `INFO.KEY`, `MUSICAL_KEY`) may change only on those tracks. |
| `twice` | A second sync or copy writes nothing, for Traktor also after its playlist tree is spelled as Traktor saves it. |
| `agree` | After a copy, genre, colour, hot cues, grids and playlists are the same in both apps. |
| `locks` | With a tempo view loaded only playlists go in (sets, the view's crates); every other write refuses, the normal crates stay as they were, and switching back restores the rest. Undo takes out a playlist written over the view (Rekordbox) and never brings the view back. |
| `stems` | The sync's Stems step: two tracks' stems exported as DJ tools on the copy (from Traktor's stem files, so no model runs), then `sync --only stems`: the preview writes nothing, the files go in with a BPM and a key into "Track Analyzer stems" (Traktor: with their track's grid), nothing of the user's changes, a second run writes nothing, undo is byte for byte. `skip` when no track has Traktor's stems lined up (`data/traktor-stems.json`: **Make stems**, Traktor's, on a track or two). |
| `backups` | The real backups, looked at only: the last sync's are there, whether undo would go through. |

With a tempo view loaded for real, each write check switches its copy back to normal first (`Lab(app, normal=True)`, an `info` line
says so); the real library keeps its view. `locks` loads a view on its copy itself.

`ok` passed, `info` is for judging, `skip` didn't run, `FINDING` needs a look. Before reporting a FINDING, look at the
track or row (`--keep`): it can be the checker. `NOT EXPECTED` = a field outside `MAY`: find out why it's written
before adding it there.

Not covered: what Rekordbox and Traktor make of the files when they open them (the user's check, on a copy);
Windows paths (CI); Lexicon; tags in audio files. MP3 times: `agree` applies the same one-frame offset (1,152 samples)
as the app, so it can't show that the offset itself is right for every file.

Baselines (2026-12-10, Traktor 520 tracks, Rekordbox 505, about 3.5 min):
- read: keys, cue counts, slots and times all match; BPM differs on 3 tracks (Traktor and Rekordbox have half the
  page's BPM on purpose). Half of Rekordbox's cues are a memory cue on a hot cue's spot (Lexicon writes both), so "your
  cues" counts them twice there.
- match: 509 of 509 scanned tracks in Traktor, 490 in Rekordbox, no spelling pairs.
- roundtrip: nothing of the user's lost, every undo byte for byte on both apps. A sync takes out the 13 genre Smartlists whose
  genre no file's tag has (the user's choice), and the preview names all 13. Only dates and counters differ after
  `tempo native` and (Rekordbox) `set --remove`.
- twice: the second run writes nothing, sync and copy, both apps.
- locks: with a tempo view loaded only playlists go in, in both apps (the user's choice: they're for playing the view);
  a sync writes the view's crates ("@145") and skips the rest, and `tempo native` puts everything else back.
- agree: all genres, colours, free-slot hot cues (110 into Rekordbox), grids (496) and playlists (44 into Traktor, 21 into Rekordbox) the same.
- 2026-12-18 (Traktor 518 tracks, Rekordbox 611, a tempo view loaded for real; about 3.5 min): every check as above, 0 findings.
  agree: 45 playlists into Traktor, 23 into Rekordbox, grids on 515/515, no hot cue had a free slot left to copy. stems: 8 stem
  files of 2 tracks went in on both apps, second run nothing, undo byte for byte. Under a view `colors apply` refuses in about a
  second (it scanned first, 7 minutes on this library, then refused: docs/notes/bugs.md). The checker itself: master.db's `-wal`
  and `-shm` count as left behind only when a command made them (Rekordbox's own come with the copy); Traktor's `_RECORDINGS` and
  `_LOOPS` lists are left out of `agree` (Traktor's own, never copied).
- 2026-12-20 (2.1 build, Traktor 518 tracks, Rekordbox 611, about 5.5 min): read, match, roundtrip, twice, locks as above; agree: 0
  hot cues had a free slot (the libraries were already in step). `roundtrip` has a `restamp` job (Traktor: 5 entries' dates set old on
  the copy first; only MODIFIED_DATE changes, undo byte for byte). `stems`: 8 DJ tools each side, second run writes nothing, undo byte
  for byte (Traktor's failed on an empty playlist Traktor saved self-closing: fixed). Backups: Traktor 113 kept, 143 MB.
- 2026-12-21 (2.1 build with the Rekordbox-parity writes, Traktor 518 tracks, Rekordbox 611, about 5 min): read, match, twice,
  locks, agree, stems as above; Rekordbox: no field outside `MAY`. The new KeyID, Title and ArtistID writes didn't run on the real
  libraries: the sync's keys step had no key choices waiting and no name fixes were pending.
- Rerun the same day, with a key choice seeded and the `edit` job: 0 findings. Each app's chosen key went in (KeyID on
  Rekordbox) and every undo was byte for byte. After the grid fix, the copy into Traktor changes `CUE_V2` (beat 1) on 158 tracks
  and no `TEMPO.BPM`.
- Fixed the same day (docs/notes/bugs.md): the one-frame grids are left in both directions, and keys reuse the row that
  means them in any notation (this library: about 470 of 600 tracks in Open Key, `12M`, `9D`; classic spelled with flats but F#).
  Rerun: 0 findings. The copy into Traktor changes `CUE_V2` on 43 tracks, and `agree` lists 115 MP3s one frame apart as `info`
  (left to check by ear). The Rekordbox `edit` adds no djmdKey row. Names (Title, ArtistID) can't be seeded: the `names` command
  writes the audio files first, which the sandbox refuses; the Rust tests cover them.
- Known findings, not fixed yet: none.

## 2. Read the code with this checklist

Read docs/notes/bugs.md's "Traktor and Rekordbox audit" entries first: each line below was a real bug.

**Rekordbox rows** (rekordbox.rs, rbwrite.rs, rbsync.rs)
- Every query skips `rb_local_deleted` rows, in lookups before a write too (a deleted cue or genre was reused).
- Hot cue `Kind` is 1, 2, 3, 5–9 (4 is skipped); key names are free text in three notations.
- Since 2026-12-21 Rekordbox gets what Traktor gets (docs/notes/rekordbox.md "Parity with Traktor"): chosen keys and hand-edited
  keys under the djmdKey row that means the key in any notation, else one made in Rekordbox's spelling (`Am`, `Db`), fixed names (Title, ArtistID, only
  where Rekordbox still shows the old name), a stem's grid and BPM from its track's once Rekordbox has analysed it, and
  steady Rekordbox grids into Traktor by `--copy`. A roundtrip on a library with key choices waiting writes `KeyID`.
- Master.db's `-wal` counts as part of it: in the undo mark, the backup, and nothing left behind after a read.

**Traktor's XML** (traktor.rs, write.rs, setplan.rs)
- Traktor writes `>` raw in attributes, we write `&gt;`: match names and KEYs parsed, never as text.
- Load and fade markers (`TYPE` 1–3) hold a hot cue slot: free slots count them.
- An entry whose genre, comment or colour changes gets its stamp (`stamp_if_unchanged`), or Traktor re-reads the file
  and puts the old tag back.

**Which library** (tk.rs, rbsync.rs, find.rs)
- `--nml` is always Traktor's collection; master.db always the Setup tab's, in every step of `sync` and `--copy`.
- Every writer but sets' and crates' playlists goes through `refuse_if_tempo_view`, and so do reads that would take a view's colours as the user's.
- Paths compare NFC (`norm`), on Windows with either slash.

**Reports and undo**
- `changed` and the counts say what went in, not what was tried; a write that changed nothing leaves no backup.
- What's already in the collection is compared parsed (`same_node`), never as text: Traktor respells it on each save.
- A failed write's backup is removed or marked, or the next undo refuses.
- The page's Undo names the backup it means to restore. `sync --undo` undoes the steps newest first, the first one checked like any undo.
- Every undo goes through `undo_last`, which brings the write's approvals back; a write that uses approvals up keeps them (`keep_written`).
- A tempo view's own backups are never put back (`undo_allowed`, `rw::mark_view`).
- The Stems step's counts ("locked", "without a grid") are of the stems that went in, not of every file found.

**Times**
- MP3: Rekordbox = Traktor − 1,152 samples; other files 0. A cue that would land before 0 is skipped.
- A grid write moves the cues with it and drops PQT2; a grid changed since the approval is skipped.

## 3. Report

One list, most severe first: what the user would lose or see, on which app, file:line, the evidence (a check's line),
the fix. Say what a check confirmed and what was only read in the code. Update the baselines above when they moved,
take fixed findings out of "Known findings", and put fixed bugs in docs/notes/bugs.md with their test.
