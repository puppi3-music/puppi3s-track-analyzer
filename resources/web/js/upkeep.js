// ---------- upkeep ----------
// The Upkeep tab: everything that changes the DJ app or the files, once setup is done (was Setup's "Into your files"
// card). Two cards: Sync (Sync everything, then each part on its own) and Fix and tidy (backups, every undo, the rows
// that take a write back), then Recent changes. The undos and take-backs stay in their own sections too, beside what
// they put back. Simple: the Sync box in sight, its parts folded; Fix and tidy folded unless it asks something.

// The writes, by data-w: a button can sit in two places (its section and Fix and tidy), so it's found by that, not an id
const UPKEEP_DO = {
  tag: () => writeDialog("tag", { multi: SF.multi }),
  untag: () => writeDialog("untag"),
  traktor: () => writeDialog("traktor", { colours: SF.colours, only_traktor: SF.onlyTraktor }),
  hype: () => writeDialog("hype_traktor"),
  hype_rm: () => writeDialog("hype_remove"),
  capply: () => writeDialog("colors_apply"),
  recolour: () => writeDialog("colors_recolour"),
  undo: () => writeDialog("traktor_undo"),
  backups: () => backupsDialog(SETUP?.backups),
  sync: () => DO.sync(),
  sync_undo: () => writeDialog("sync_undo", {}, () => getSetup(true).then(route)),
  copy: () => writeDialog("copy", {}, () => getSetup(true).then(route)),
  copy_undo: () => writeDialog("copy_undo", {}, () => getSetup(true).then(route)),
  stems: () => stemsDialog(),
  stems_undo: () => writeDialog("stems_undo", {}, () => getSetup(true).then(route)),
  stems_keep: () => writeDialog("tk_stems_keep", {}, () => getSetup(true).then(route)),
  stems_flagged: () => stemFixDialog(SETUP?.stems?.flagged),
};
async function pageUpkeep(main, at) {
  const me = S.routeId, st = await getSetup(true);
  if (me !== S.routeId) return;  // a newer page was picked meanwhile
  const sc = st.scan, simple = SIMPLE(), cm = st.colours;
  const dj = st.dj_app || { app: "traktor", apps: { traktor: "Traktor", rekordbox: "Rekordbox" } };
  const APP = dj.apps[dj.app] || "Traktor", OTHER = dj.app === "rekordbox" ? "Traktor" : "Rekordbox", APPLIB = djLibName(st), LISTS = dj.app === "rekordbox" ? "smart playlists" : "Smartlists", LIB = djLib(st);
  // a write row: `fields` (checkboxes) fold under Options on Simple; `extra` (its other buttons) stays beside Preview;
  // `more` (the rest of what it does) waits behind an ⓘ, so each row reads in one line
  const info = more => more ? ` <span class="info" tabindex="0" role="note" aria-label="${esc(more)}" data-tip="${esc(more)}">i</span>` : "";
  const w = (key, title, body, extra = "", disabled, fields = "", more = "") => `<div class="step"><div class="ic">→</div><div><div class="st">${title}</div><div class="small muted">${body}${info(more)}</div></div>
    <div class="act">${suAct(`wr-${key}`, fields, `${extra}<button data-w="${key}" ${disabled || ""}>Preview…</button>`)}</div></div>`;
  // an undo in its section's header: a small button, what it puts back in its tip
  const mini = (key, label, tip) => `<button class="mini" data-w="${key}" data-tip="${esc(tip)}">${label}</button>`;
  // a row of Fix and tidy: what it puts back, and its button
  const back = (key, title, body, label) => `<div class="step"><div class="ic">↺</div><div><div class="st">${title}</div><div class="small muted">${body}</div></div>
    <div class="act"><button data-w="${key}">${label}</button></div></div>`;
  const noScan = !sc.tracks && "disabled", hypeIn = LIB && sc.hype;
  const T = {  // the undos and take-backs: what each puts back, said once for both places
    sync_undo: st.sync_undo && ["Undo the last sync…", "The last sync", "Puts back every step of the last sync at once."],
    undo: st.traktor_backup && ["Undo the last change…", "The last change", `Puts ${APPLIB} back as it was before the last write. Last backup: ${st.traktor_backup}`],
    copy_undo: st.copy_undo && ["Undo the last copy…", `The last copy from ${OTHER}`, `Puts back every step of the last copy from ${OTHER} at once.`],
    untag: st.tags.tagged_files && ["Put original tags back…", "Original tags in your files", "Puts each file's tags back as they were before the analyzer first wrote to it."],
    hype_rm: hypeIn && ["Take it out…", `Hype out of ${APP}'s Comment`, `Takes "Hype 07" out of Comment again; the rest of Comment stays.`],
    stems_undo: st.stems?.undo && (st.stems.undo_kind === "make"
      ? ["Undo the stems made…", "The last stems made for " + APP, `Deletes the stem files it made (one changed since is kept), moves the ones it replaced back and clears the stems flags it set.`]
      : ["Undo the stem repair…", "The last stem repair", "Gives the stem files their old names back and puts the collection back as it was before."]),
    stems_keep: st.stems?.kept && ["Keep the new stems…", "Stem files, replaced", `${st.stems.kept} stem file${st.stems.kept === 1 ? "" : "s"} replaced by ours ${st.stems.kept === 1 ? "waits" : "wait"} in "Stems backup" in case you undo. Keeping the new stems deletes ${st.stems.kept === 1 ? "it" : "them"}.`],
  };
  const tail = key => T[key] ? mini(key, T[key][0], T[key][2]) : "";
  const FL = st.stems?.flagged || [];  // the stem files the check found off (stems.rs row)
  const W = {
    tag: w("tag", "Genre tags in your files", `Writes each track's genre into the file, for Lexicon, other players and the next row.`,
        T.untag ? `<button data-w="untag">${T.untag[0]}</button>` : "", noScan,
        `<label class="inline small"><input type="checkbox" id="wr-multi" ${SF.multi ? "checked" : ""}> close runner-up genres too ("Acid Trance; Hard Trance")</label>`,
        `Not needed if you only want genres in ${APP}: tick "only in ${APP}" on the next row instead.`),
    copy: dj.other_found ? w("copy", `Copy ${OTHER} into ${APP}`, `Tracks, genres, colours, hot cues, playlists and samples ${APP} lacks.`,
        "", !LIB && "disabled", "",
        `${OTHER}'s genres and colours win where it has one; empty ones never erase. Hot cues go into free slots${dj.app === "rekordbox" ? ", Traktor's beat grids if you tick them" : ""}. Its playlists land in a "From ${OTHER} (Track Analyzer)" folder. Recordings are never copied. A preview comes first: tick which steps to write. One undo for all of it, separate from the sync's.`) : "",
    traktor: w("traktor", `Genres, colours and ${LISTS} in ${APP}`, `Genre tags, colours for uncoloured tracks, and a "Genres (Track Analyzer)" folder of ${LISTS}.`,
        "", (noScan || !LIB) && "disabled",
        `<label class="inline small"><input type="checkbox" id="wr-colours" ${SF.colours ? "checked" : ""}> colours too</label>
         <label class="inline small" data-tip="The analyzer's genres go straight into ${APP}; your files keep their own genre tags. ${APP} may put a file's own genre back when it re-reads that file's tags (after another program changes the file); writing again fixes it."><input type="checkbox" id="wr-only-traktor" ${SF.onlyTraktor ? "checked" : ""}> only in ${APP} (leave my files' tags as they are)</label>`,
        "Colours you set are never changed."),
    hype: w("hype", `Hype in ${APP}'s Comment`, `Adds "Hype 07" after anything already in Comment, so you can sort and search by it.`,
        `<button data-w="hype_rm" ${LIB ? "" : "disabled"}>Take it out…</button>`, (!sc.hype || !LIB) && "disabled", "",
        dj.app === "rekordbox" ? "" : "An old Hype in Comment 2 is moved."),
    capply: cm.model || cm.starter ? w("capply", "Colour new tracks", `Scans tracks that are new in ${APP} and colours the uncoloured ones${cm.model ? "" : " (from the starter scale)"}.`, "", !LIB && "disabled", "",
        "Colours you set are never changed.") : "",
    recolour: cm.model ? w("recolour", "Recolour clear disagreements", "The few tracks whose colour clearly disagrees with how they sound.", "", !LIB && "disabled", "",
        "Gap 2.5+ colours, confidence 75%+; the Colours tab lists them. Tracks you keep always are skipped.") : "",
    // 2.1: Traktor's stem links (stems.rs; docs/notes/stems.md), with Make stems for Traktor and the stem check in its dialog
    stems: st.stems ? `<div class="step"><div class="ic">→</div><div><div class="st">Stem links in ${APP}</div><div class="small muted">Finds stems ${APP} lost track of and links them back, with a tick for each.${info(`After a file's tags change, its stem stays in the folder under the old name. Stem files are renamed, never deleted, unless you send ones no track uses to the Trash. It also makes stems for tracks without any, in ${APP}'s own place for them.`)}</div></div>
      <div class="act"><button data-w="stems">Check and repair…</button></div></div>` : "",
    // 5-6: each new or changed stem file measured against its track by itself (stemsmake.rs); Fix… for those found off
    stemcheck: st.stems ? `<div class="step"><div class="ic">${FL.length ? "!" : "✓"}</div><div><div class="st">Stem files in time</div><div class="small muted">${FL.length
        ? `<span class="warn-text">${FL.slice(0, 3).map(r => `${esc(stemTrack(r))} (${esc(stemShort(r))})`).join("; ")}${FL.length > 3 ? "; …" : ""}</span>`
        : st.stems.auto ? `Each new or changed stem file is checked against its track, so one that plays off the beat grid in ${APP} is found.`
        : `Off: stem files are checked only when you press <b>Check them all</b> in Check and repair….`}${info(`Measured while ${APP} is closed and no job runs, about a second a file: when the page opens, and after a scan, a sync or a stems job. Nothing is changed until you press Fix….`)}</div>
        <label class="inline small"><input type="checkbox" id="wr-stemauto" ${st.stems.auto ? "checked" : ""}> check new stem files by themselves</label></div>
      <div class="act">${FL.length ? `<button data-w="stems_flagged">Fix…</button>` : ""}</div></div>` : "",
  };
  // the old backups: in sight until the choice is made, if there are any to delete; then a row of the Backups section
  const bk = st.backups, bkAsk = upkeepAsks(st);
  const bkRow = !bk || (bk.keep == null && !bk.spare) ? ""
    : `<div class="step"><div class="ic">${bkAsk ? "○" : "✓"}</div><div><div class="st">Old backups of ${APPLIB}</div><div class="small muted">${bkAsk
        ? `${plural(bk.count, "backup")} from the analyzer ${bk.count === 1 ? "takes" : "take"} ${mega(bk.bytes)} in ${APP}'s folder. Undo only needs the newest. Choose how many to keep: nothing is deleted until you do.`
        : `${bk.keep === "all" ? "Keeps all of them." : `Keeps the newest ${bk.keep} of each kind; every write deletes older ones.`}`}</div></div>
      <div class="act"><button data-w="backups">${bkAsk ? "Tidy up…" : "Change…"}</button></div></div>`;
  // a section: a small heading, where it stands, its undo buttons on the right; left out when it has nothing
  const sec = (title, state, tl, rows) => !rows && !tl ? "" : `<div class="wsec"><div class="wsec-h"><h4>${title}</h4>${state ? `<span class="small muted">${state}</span>` : ""}${tl ? `<span class="tail">${tl}</span>` : ""}</div>${rows ? `<div class="steps">${rows}</div>` : ""}</div>`;
  // where things stand: when the last sync wrote, and what a sync would bring over now
  const W8 = upkeepWaiting(st), last = st.last_sync && timeAgo(st.last_sync);
  const status = [last && `<span data-tip="${esc(st.last_sync)}">Last synced <b>${esc(last)}</b></span>`,
    W8.tracks && `<span class="wait"><b>${plural(W8.tracks, "scanned track")}</b> not in ${APP} yet</span>`,
    W8.uncoloured && `<span><b>${W8.uncoloured}</b> without a colour</span>`].filter(Boolean).join("");
  // Sync everything on top, with what it covers: most of the sections below are its parts, one at a time
  const syncBox = `<div class="wsync"><div><div class="ws-t">Sync everything into ${APP}</div>
      ${status ? `<div class="ws-status">${status}</div>` : ""}
      <div class="small muted">Everything below in one go. A preview comes first: tick which steps to write. One undo for all of it.${info(`Steps with nothing to transfer are listed, not written. Approved cues deleted in ${APP} since are put back.`)}</div>
      <div class="ws-chips"><span class="ws-lbl">Covers</span>${["New and moved tracks", "Genres", "Colours", "Hype", "Approved cues", "Grid fixes", "Crates", "Loop samples", "Stems as DJ tools"].map(c => `<span class="nowrap">${c}</span>`).join(" · ")}</div></div>
    <div class="act">${tail("sync_undo")}<button data-w="sync" class="primary" ${(noScan || !LIB) ? "disabled" : ""}>Preview…</button></div></div>`;
  const parts = sec("Genres", st.tags.tagged_files ? `${plural(st.tags.tagged_files, "file")} tagged, original tags saved` : "", "", W.tag + W.traktor)
    + sec("Colours", cm.model ? "Your own colour scale" : cm.starter ? "The starter scale" : "", "", W.capply + W.recolour)
    + sec("Hype", sc.hype ? `${plural(sc.hype, "track")} with a hype score` : "", "", W.hype)
    + sec(`From ${OTHER}`, "", tail("copy_undo"), W.copy);
  const fix = sec("Backups", bk?.count ? `${plural(bk.count, "backup")}, ${mega(bk.bytes)}` : "", tail("undo"), bkRow)
    + sec("Stems", FL.length ? `<span class="warn-text">${plural(FL.length, "stem file")} to fix</span>` : "", tail("stems_undo") + tail("stems_keep"), W.stemcheck + W.stems)
    + sec("Undo", "", "", ["sync_undo", "undo", "copy_undo", "stems_undo"].map(k => T[k] ? back(k, T[k][1], T[k][2], "Undo…") : "").join(""))
    + sec("Take back", "", "", ["untag", "hype_rm"].map(k => T[k] ? back(k, T[k][1], T[k][2], T[k][0]) : "").join(""));
  const names = html => [...html.matchAll(/<h4>(.*?)<\/h4>/g)].map(m => m[1]).join(" · ");
  const fold = (key, title, html) => !html ? "" : `<details class="fold" data-more="${key}" ${FOLDS.has(key) ? "open" : ""}><summary><span class="nowrap">${title}</span> <span class="hint">${names(html)}</span></summary>${html}</details>`;
  const fixBody = fix || `<div class="small muted">Nothing to tidy or undo yet: backups and undos show here after the first write.</div>`;
  const syncCard = `<div class="card"><h3>Sync</h3>${syncBox}${simple ? fold("upkeep-parts", "One part at a time", parts) : parts}</div>`;
  // Simple: folded, but open when it asks something (the old backups; Traktor's own stems waiting in "Stems backup", or
  // a link to Stem links); a fold you opened stays open
  const fixOpen = !simple || bkAsk || T.stems_keep || FL.length || at === "stemlinks" || at === "stemcheck" || FOLDS.has("upkeep-fix");
  const fixCard = simple
    ? `<details class="card" data-more="upkeep-fix" ${fixOpen ? "open" : ""}><summary><h3 style="display:inline">Fix and tidy</h3>${fix ? ` <span class="hint small muted">${names(fix)}</span>` : ""}</summary>${fixBody}</details>`
    : `<div class="card"><h3>Fix and tidy</h3>${fixBody}</div>`;
  const untested = untestedNote(st);
  main.innerHTML = `<div class="page-head"><div><h2>Upkeep</h2><div class="muted">Keep ${APP} in step with the analysis: after new tracks, new genres or new colours.</div></div></div>
    <div id="jobpanel"></div>
    ${untested && dj.app !== "rekordbox" ? `<div class="note" style="margin:0 0 12px">${untested}</div>` : ""}
    <div id="app-open-warn" class="err" style="margin:0 0 12px" ${st.traktor_running ? "" : "hidden"}>${APP} is open. Previews work, but quit ${APP} before writing to it: it saves its collection when it quits and would undo the changes.</div>
    ${!sc.tracks ? `<div class="note" style="margin:0 0 12px">Scan your music on the <a href="#setup">Setup</a> tab first: the writes here send what the scan found.</div>` : ""}
    ${syncCard}${fixCard}<div class="card" id="changes" hidden></div>`;
  const bindVal = (id, key) => { const el = $("#" + id); if (el) el.addEventListener("input", () => { SF[key] = el.checked; }); };
  bindVal("wr-multi", "multi"); bindVal("wr-colours", "colours"); bindVal("wr-only-traktor", "onlyTraktor");
  main.querySelectorAll("[data-w]").forEach(b => b.onclick = () => UPKEEP_DO[b.dataset.w]());
  $("#wr-stemauto")?.addEventListener("change", async e => {
    try { await postJSON("/api/stems/auto", { on: e.target.checked }); await getSetup(true); route(); }
    catch (x) { e.target.checked = !e.target.checked; toast(esc(forPage(x.message))); }
  });
  const changesShown = recentChanges();
  if (at === "stemlinks") {  // the player's "Check and repair…" link: show the row, once
    history.replaceState(null, "", "#upkeep");
    const b = main.querySelector('[data-w="stems"]'); b?.closest(".step")?.scrollIntoView({ block: "center" }); b?.classList.add("jump");
  }
  if (at === "stemcheck") {  // the notice's or the player's link: the stem check's row
    history.replaceState(null, "", "#upkeep");
    main.querySelector("#wr-stemauto")?.closest(".step")?.scrollIntoView({ block: "center" });
  }
  if (at === "changes") { history.replaceState(null, "", "#upkeep"); changesShown.then(() => $("#changes")?.scrollIntoView({ block: "start" })); }  // the end toast's "See what changed"
  jobPanel();
}
