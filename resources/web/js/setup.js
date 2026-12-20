// ---------- setup ----------
let SETUP = null;
async function getSetup(force) { if (!SETUP || force) SETUP = await api("setup"); return SETUP; }
const setupReady = st => st.models.ready && st.scan.tracks > 0;
async function refreshSetupNote() {
  if (SNAP) return;
  let st; try { st = await getSetup(); } catch (e) { return; }
  const todo = !setupReady(st);
  setupDot("setup", todo && "Not set up yet");
  setupDot("learn", todo ? "" : learnKinds(st).map(k => `${plural(learnCount(st[k].new), RETRAIN[k].what)} to learn from since the ${RETRAIN[k].model} was trained (optional): retrain, or Not now, at the top of Setup`).join("\n"));
  if (UPD) updateDot(); else getUpdate(false, true).then(updateDot, () => {});
  nextStep();
  if (LEX_DUE) { LEX_DUE = false; lexNote(); }
}
// The strip under the header until the first sync (docs/UX.md B1; nextstep.js says which step): drawn from the last
// Setup checks on every poll of a job, so only what changed touches the page (a focused button stays). Not on the Setup
// tab, which has the steps themselves. Its × is kept in settings.json.
const STEP_JOB = { models: "setup", scan: "scan", sync: "sync" };
let STRIP = "";
function nextStep() {
  newNote();
  const n = $("#setupnote"), p = !SNAP && SETUP && S.page !== "setup" ? NEXT.plan(SETUP) : null;
  if (!p) { STRIP = n.innerHTML = ""; n.hidden = true; return; }
  const j = jobRunning() ? JOB.job : null, mine = j && j.action === STEP_JOB[p.id];
  const html = `<ol>${p.steps.map((s, i) => `<li class="${s.state}"${s.state === "now" ? ` aria-current="step"` : ""}><span class="ic" aria-hidden="true">${s.state === "done" ? "✓" : i + 1}</span><span class="lb">${esc(s.label)}</span>${s.state === "done" ? `<span class="vh"> (done)</span>` : ""}</li>`).join("")}</ol>
    <span class="say">${mine ? "Under way: the bar above shows how far it is." : esc(p.say)}</span>
    ${mine ? "" : p.go ? `<a class="btnlike" href="#setup" data-next>${esc(p.button)}</a>` : `<button class="primary" data-next ${j ? `disabled title="Wait for the job that's running"` : ""}>${esc(p.button)}</button>`}
    <button class="banner-x" data-next-x aria-label="Hide these steps" data-tip="Hide these steps for good (the Setup tab keeps them)">×</button>`;
  n.hidden = false;
  if (html === STRIP) return;
  const had = n.contains(document.activeElement) ? document.activeElement.hasAttribute("data-next-x") ? "[data-next-x]" : "[data-next]" : "";
  STRIP = html; n.innerHTML = html;
  if (had) (n.querySelector(`${had}:not(:disabled)`) || n.querySelector("[data-next-x]")).focus();
  const b = n.querySelector("button[data-next]"); if (b) b.onclick = () => DO[p.id]();
  n.querySelector("[data-next-x]").onclick = () => hideNextStep(true);
}
// New tracks in the DJ app that aren't scanned yet (nextstep.js `fresh`), then those without a colour (`colours`). Not on Setup, whose scan step says it, nor while
// a scan runs. Drawn on every poll of a job like the strip, so only a change touches the page.
let NEWNOTE = "";
// Scanned files the DJ app doesn't have (a folder's scan): writes to it leave them out. Counted only when its library was read.
function notInApp(sc) {
  const n = sc.scanned_not_in_app || 0, names = sc.scanned_not_in_app_names || [];
  if (!n || !sc.app_tracks) return "";
  const app = DJ(), one = n === 1;
  return ` <b>${plural(n, "scanned file")} ${one ? "isn't" : "aren't"} in ${app}</b>${names.length ? ` (${names.map(esc).join(", ")}${n > names.length ? ", …" : ""})` : ""}:
    writes to ${app} leave ${one ? "it" : "them"} out. ${app === "Traktor" ? `Add ${one ? "it" : "them"} to Traktor, let it analyse ${one ? "it" : "them"}, then quit Traktor.` : `Add ${one ? "it" : "them"} to Rekordbox and let it analyse ${one ? "it" : "them"}.`}`;
}
function newNote() {
  const n = $("#newnote");
  if (!SNAP && !SETUP) return;  // being read again: what's there stays until then
  const f = SNAP || S.page === "setup" ? null : NEXT.fresh(SETUP), j = jobRunning() ? JOB.job : null;
  let gone = false; try { gone = !!f && localStorage.getItem("ta-newnote-x") === f.key; } catch (e) {}
  let seen = 0; try { seen = +localStorage.getItem("ta-colournote-x") || 0; } catch (e) {}
  if (SETUP && !SNAP) { const now = NEXT.hiddenColours(SETUP, seen); if (now !== seen) { seen = now; try { localStorage.setItem("ta-colournote-x", now); } catch (e) {} } }
  const c = SNAP || S.page === "setup" || S.lib !== "native" || j?.action === "scan" ? null : NEXT.colours(SETUP, seen);
  if (c) {
    const html = `<span><b>${plural(c.count, "track")} ${c.count === 1 ? "has" : "have"} no colour in ${c.app} yet</b>, and one suggested here. Tick the ones you like, then <b>Accept suggestions</b>.</span>
      <a class="btnlike primary" href="#tracks?q=colour:suggested">Review ${c.count === 1 ? "it" : "them"}</a>
      <button class="banner-x" title="Hide until there are more" aria-label="Hide">×</button>`;
    n.hidden = false;
    if (html === NEWNOTE) return;
    NEWNOTE = n.innerHTML = html;
    n.querySelector(".banner-x").onclick = () => { try { localStorage.setItem("ta-colournote-x", c.count); } catch (e) {} n.hidden = true; };
    return;
  }
  if (!f || gone || j?.action === "scan") { NEWNOTE = n.innerHTML = ""; n.hidden = true; return; }
  const one = f.count === 1, html = `<span><b>${plural(f.count, "track")} in ${f.app} ${one ? "isn't" : "aren't"} scanned yet</b>${f.names.length ? ` (${f.names.map(esc).join(", ")}${f.count > f.names.length ? ", …" : ""})` : ""}.</span>
    <button class="primary" data-scan ${j ? `disabled title="Wait for the job that's running"` : ""}>Scan now</button>
    <button class="banner-x" title="Hide until there are other new tracks" aria-label="Hide">×</button>`;
  n.hidden = false;
  if (html === NEWNOTE) return;
  NEWNOTE = n.innerHTML = html;
  n.querySelector("[data-scan]").onclick = () => DO.scan();
  n.querySelector(".banner-x").onclick = () => { try { localStorage.setItem("ta-newnote-x", f.key); } catch (e) {} n.hidden = true; };
}
async function hideNextStep(hidden) {
  tip.style.display = "none";
  try { await postJSON("/api/next-step", { hidden }); }
  catch (e) { toast(esc(e.message)); return; }
  if (SETUP?.next_step) SETUP.next_step.hidden = hidden;
  nextStep(); rerenderSetup();
  if (hidden) toast("Hidden. The Setup tab has the steps.", [["Undo", () => hideNextStep(false)]]);
}
// The Setup link's dot, with a line per reason (not set up, an update, new labels to learn from). A notice is a dot
// first; a box only when it's worth the interruption (docs/UX.md B5: Tracks' retrain box from LEARN_BOX_AT on).
const DOT_WHY = {};
function setupDot(part, why) {
  DOT_WHY[part] = why || "";
  const link = document.querySelector('#nav a[href="#setup"]'); if (!link) return;
  link.querySelector(".dot")?.remove();
  const all = Object.values(DOT_WHY).filter(Boolean);
  if (all.length) link.insertAdjacentHTML("beforeend", `<span class="dot" data-tip="${esc(all.join("\n"))}"></span>`);
  tabbarSync();  // the phone's More carries it
}
const LEARN_BOX_AT = 20;
let G_TRAKTOR = null;  // the Setup tab's Traktor choices for learning genres (/api/genres/traktor), read once per visit
const SF = { folder: "", nmlPath: "", nmlPick: false, rbPath: "", rbPick: false, gfolder: "", gsrc: "", gpl: null, ggenres: null, bpm: "", noMaest: false, multi: true, colours: true, onlyTraktor: false, scanGrids: true };
function step(state, n, title, body, actions = "") {
  return `<div class="step ${state}"><div class="ic">${state === "done" ? "✓" : n}</div><div><div class="st">${title}</div><div class="small muted">${body}</div></div><div class="act">${actions}</div></div>`;
}
const plural = (n, w) => `${n} ${w}${n === 1 ? "" : "s"}`;
const mega = b => b >= 1e9 ? `${(b / 1e9).toFixed(1)} GB` : `${Math.max(1, Math.round(b / 1e6))} MB`;
// How many old backups of Traktor's collection to keep (tidy.rs): what each choice deletes, then that choice saved
function backupsDialog(b) {
  const dlg = document.createElement("dialog"); dlg.className = "write"; document.body.append(dlg);
  dlg.addEventListener("close", () => dlg.remove());
  dlg.innerHTML = `<h3>Old backups of Traktor's collection</h3>
    <div>Each write to Traktor leaves a backup in <span class="mono" style="overflow-wrap:anywhere">${esc(b.folder)}</span>. Undo only needs the newest.</div>
    <div style="margin:12px 0"><label class="inline">Keep <select id="bk-keep">${b.choices.map(n => `<option value="${n}" ${n === b.keep ? "selected" : ""}>the newest ${n} of each kind</option>`).join("")}<option value="all" ${b.keep === "all" ? "selected" : ""}>all of them</option></select></label></div>
    <div id="bk-what"></div>
    <div class="note">The kinds: writes, crates and sets, tempo view switches, and Traktor's settings. The backups the last sync or copy needs for its undo always stay. Copies you made yourself aren't touched.</div>
    <div class="filters" style="margin-top:12px"><button class="primary" id="bk-go" disabled>Save</button><button data-close>Cancel</button></div>`;
  const keep = dlg.querySelector("#bk-keep"), what = dlg.querySelector("#bk-what"), go = dlg.querySelector("#bk-go");
  const value = () => keep.value === "all" ? "all" : +keep.value, day = t => HISTORY.when(t).replace(/ \d\d:\d\d$/, "");
  const fail = e => { what.innerHTML = `<span class="err">${esc(e.message)}</span>`; };
  let asked = 0;
  async function look() {
    const mine = ++asked; go.disabled = true;
    try {
      const r = await postJSON("/api/traktor/backups", { keep: value(), dry_run: true });
      if (mine !== asked) return;
      what.innerHTML = r.spare ? `<b>Deletes ${plural(r.spare, "backup")}</b> (${mega(r.spare_bytes)}), made ${day(r.from) === day(r.to) ? esc(day(r.from)) : `${esc(day(r.from))} to ${esc(day(r.to))}`}. They can't be brought back.${r.keep === "all" ? "" : " After this, every write deletes the ones past that number by itself."}`
        : r.keep === "all" ? "Deletes nothing, now or later." : "Deletes nothing now. Every write deletes the ones past that number by itself.";
      go.textContent = r.spare ? `Delete ${plural(r.spare, "backup")}` : "Save"; go.disabled = false;
    } catch (e) { if (mine === asked) fail(e); }
  }
  keep.onchange = look;
  dlg.querySelector("[data-close]").onclick = () => dlg.close();
  go.onclick = async () => {
    go.disabled = keep.disabled = true;
    try {
      const r = await postJSON("/api/traktor/backups", { keep: value() });
      dlg.close(); toast(r.deleted ? `Deleted ${plural(r.deleted, "old backup")}` : "Saved");
      await getSetup(true); rerenderSetup();
    } catch (e) { fail(e); go.disabled = keep.disabled = false; }
  };
  dlg.showModal(); look();
}
// Traktor's generated stems (stems.rs): the check, a tick per stem to relink (clear ones ticked), a pick where more than
// one track fits (none picked: no forced picks), then the write dialog with the ticks as `only`. Left-over stems go to
// the Trash only when ticked, by their own button.
async function stemsDialog() {
  const dlg = document.createElement("dialog"); dlg.className = "write"; document.body.append(dlg);
  dlg.addEventListener("close", () => dlg.remove());
  const show = (html, buttons = "") => {
    dlg.innerHTML = `<h3>Stem links in Traktor</h3>${html}<div class="filters" style="margin-top:12px">${buttons}<button data-close>Close</button></div>`;
    dlg.querySelector("[data-close]").onclick = () => dlg.close();
  };
  show(`<div class="muted">Checking the stems folder…</div>`);
  dlg.showModal();
  let c;
  try { c = await api("stems"); } catch (e) { return show(`<div class="err">${esc(forPage(e.message))}</div>`, `<button data-again>Check again</button>`), again(); }
  function again() { dlg.querySelector("[data-again]")?.addEventListener("click", () => { dlg.close(); stemsDialog(); }); }
  const stem = o => `<b>${esc(o.artist || "no artist")} – ${esc(o.title || "no title")}</b> <span class="muted">${o.length != null ? mmss(o.length) : ""}</span>`;
  const files = ts => ts.map(t => `<span class="fname" title="${esc(t.path)}">${esc(t.file)}</span>`).join(", ");
  const id = o => `<div class="mono small dim" style="overflow-wrap:anywhere">${esc(o.from.split(/[\\/]/).slice(-2).join("/"))}</div>`;
  const moves = c.moves.map(m => `<li><label class="inline"><input type="checkbox" data-move="${esc(`${m.id}=${m.to_id}`)}" checked> <span>${stem(m)} → ${files(m.tracks)}${id(m)}</span></label></li>`).join("");
  const amb = c.ambiguous.map((a, i) => `<li>${stem(a)}${id(a)}<div style="margin:4px 0 0 12px">${a.ways.map(w =>
      `<label class="inline"><input type="radio" name="st-amb-${i}" value="${esc(`${a.id}=${w.to_id}`)}"> → ${files(w.tracks)}</label><br>`).join("")}
    <label class="inline"><input type="radio" name="st-amb-${i}" value="" checked> <span class="muted">leave it</span></label></div></li>`).join("");
  const why = l => l.why === "replaced" ? `Traktor has made a new stem for ${files(l.tracks)} since` : "no track in the collection has this artist, title and length";
  const left = c.leftovers.map(l => `<li><label class="inline"><input type="checkbox" data-trash="${esc(l.id)}"> <span>${stem(l)} <span class="small muted">· ${why(l)}</span>${id(l)}</span></label></li>`).join("");
  const flags = c.flag_missing.length;
  const head = `<div>${c.linked + flags} of ${plural(c.tracks, "track")} have their stems${c.no_audio_id ? ` (${c.no_audio_id} not analysed by Traktor yet)` : ""}.
      ${c.no_stem_flagged ? `${plural(c.no_stem_flagged, "track")} ${c.no_stem_flagged === 1 ? "is" : "are"} flagged as having stems, but the file is missing.` : ""}</div>
    <div class="small muted" style="margin-top:4px">Traktor names a stem file after the track's audio, so when a file is rewritten (its tags changed) its stem is no longer found. A stem nobody uses is matched to its track by artist, title and length.</div>`;
  const nothing = !c.moves.length && !c.ambiguous.length && !flags;
  show(`${head}
    ${flags ? `<div style="margin-top:10px">${plural(flags, "track")} ${flags === 1 ? "has its" : "have their"} stem but not Traktor's stems flag: the repair sets it.</div>` : ""}
    ${moves ? `<div style="margin-top:10px"><b>Stems to relink</b> <span class="small muted">(renamed to the name the track has now)</span></div><ul class="stems">${moves}</ul>` : ""}
    ${amb ? `<div style="margin-top:10px"><b>More than one track fits</b> <span class="small muted">(pick one, or leave it)</span></div><ul class="stems">${amb}</ul>` : ""}
    ${nothing ? `<div style="margin-top:10px"><b>Nothing to repair:</b> every stem Traktor made is where its track looks for it.</div>` : ""}
    ${left ? `<div style="margin-top:10px"><b>Stems no track uses</b> <span class="small muted">(${plural(c.leftovers.length, "file")}; kept unless you tick them and send them to the Trash)</span></div><ul class="stems">${left}</ul>` : ""}
    ${soundSection(c.sound)}
    ${await makeSection(c.make)}`,
    `${nothing ? "" : `<button class="primary" data-go>Preview…</button>`}${left ? `<button data-trash-go disabled>Send to Trash…</button>` : ""}`);
  makeWire(dlg, c.make);
  dlg.querySelector("[data-snd-go]")?.addEventListener("click", async e => {
    const b = e.target; b.disabled = true;
    try { const j = await startJob("stems_sound", {}, false, closeOnRun(dlg)); if (j.error) throw new Error(j.error); dlg.close(); }
    catch (x) { b.disabled = false; dlg.querySelector("[data-snd-msg]").innerHTML = `<span class="err">${esc(forPage(x.message))}</span>`; }
  });
  const picks = () => [...dlg.querySelectorAll("[data-move]:checked")].map(b => b.dataset.move)
    .concat([...dlg.querySelectorAll('input[type="radio"]:checked')].map(b => b.value).filter(Boolean));
  const trash = () => [...dlg.querySelectorAll("[data-trash]:checked")].map(b => b.dataset.trash);
  const go = dlg.querySelector("[data-go]"), bin = dlg.querySelector("[data-trash-go]");
  const ticked = () => { if (go) go.disabled = !picks().length && !flags; if (bin) bin.disabled = !trash().length; };
  dlg.querySelectorAll("input").forEach(b => b.onchange = ticked);
  ticked();
  const reload = () => getSetup(true).then(route);
  go?.addEventListener("click", () => { const only = picks(); dlg.close(); writeDialog("stems_fix", { only }, reload); });
  bin?.addEventListener("click", () => { const only = trash(); dlg.close(); writeDialog("stems_trash", { only }); });
}
// How the stems sound (stemsmake.rs, `stems --sound`): each linked track's stem file listened to against the track,
// kept per track until either file changes: fine, off Traktor's time of the track (a stem that drops its lead-in plays
// late or early against the grid), or not matching it (made from another version). Only listed: remade where they
// were made.
function soundSection(S) {
  if (!S) return "";
  const APP = DJ();
  const n = S.fine + S.off.length + S.unfit.length, all = n + S.unchecked;
  if (!all) return "";
  const row = (r, what) => `<li><span class="fname" title="${esc(r.path)}">${esc(r.file)}</span> <span class="small">${what}</span> <span class="small muted">· ${esc(r.maker)}</span></li>`;
  const off = S.off.map(r => row(r, `${r.ms > 0 ? "late" : "early"} by ${Math.abs(r.ms).toFixed(1)} ms`)).join("");
  const unfit = S.unfit.map(r => row(r, esc(r.why))).join("");
  return `<div data-sound style="margin-top:14px;border-top:1px solid var(--line);padding-top:10px"><b>How they sound</b>
    <div class="small muted">Each stem file played against its track: does it line up on ${APP}'s grid, and is it made from this version of the track? Judged by the sound, not by file dates.</div>
    <div style="margin-top:6px">${n ? `${S.fine} of ${plural(n, "stem")} checked ${S.fine === 1 ? "is" : "are"} fine.${S.unchecked ? ` <span class="muted">${S.unchecked} more not checked yet, or changed since.</span>` : ""}`
      : `${plural(S.unchecked, "stem")} not checked yet.`}</div>
    ${off ? `<div style="margin-top:6px"><b>Off the track's time</b> <span class="small muted">(the stems play against the grid this far out)</span></div><ul class="stems">${off}</ul>` : ""}
    ${unfit ? `<div style="margin-top:6px"><b>Not matching the track</b> <span class="small muted">(made from another version of it?)</span></div><ul class="stems">${unfit}</ul>` : ""}
    ${off || unfit ? `<div class="small muted">Remake them where they were made: NUO Stems' in NUO Stems; ${APP}'s own with Make stems for ${APP} below (also replace ${APP}'s own).</div>` : ""}
    ${S.unchecked ? `<div style="margin-top:6px"><button data-snd-go data-tip="The app plays each stem file against its track and measures it: nothing for you to listen to, and nothing is changed">Check them all</button> <span class="small muted">about ${aboutTime(S.unchecked * 1.3)}, in the jobs tray; the app measures each, nothing is changed</span> <span class="small" data-snd-msg role="status"></span></div>` : ""}</div>`;
}
// Make stems for Traktor (stemsmake.rs, `stems --make`): our stem files where Traktor looks for each track's stems,
// for the tracks without one; Traktor's own replaced when ticked (each original kept in "Stems backup" until Keep);
// NUO Stems' and ours never touched. Made at the best quality there (Best+, else Best); a run of the next few tracks or
// all of them, in the jobs tray: it waits while Traktor is open, and one undo takes it back.
let MAKE_Q = [];
async function makeSection(M) {
  if (!M) return "";
  const APP = DJ();
  let st; try { st = await getSetup(); } catch (e) { st = null; }
  MAKE_Q = (st?.stems_cache?.qualities || []).filter(q => q.key !== "traktor");
  const first = (MAKE_Q.find(q => q.key === "best+" && q.ready) || MAKE_Q.find(q => q.key === "best" && q.ready))?.key;
  const left = [M.nuo && `${M.nuo} by NUO Stems`, M.ours && `${M.ours} made here`, M.other && `${M.other} by another app`,
    M.in_folders && `${M.in_folders} in ${APP}'s samples or recordings folders`].filter(Boolean);
  const none = !M.fill && !M.traktor_own;
  return `<div data-make style="margin-top:14px;border-top:1px solid var(--line);padding-top:10px"><b>Make stems for ${APP}</b>
    <div class="small muted">Stems made here, written where ${APP} looks for each track's stems: they load in a stem deck like its own.</div>
    <div style="margin-top:6px">${M.fill ? `${plural(M.fill, "track")} ${M.fill === 1 ? "has" : "have"} no stem file.` : `Every track ${APP} has analysed has a stem file.`}
      ${M.relink_first ? `<span class="small muted">(${plural(M.relink_first, "more")} only ${M.relink_first === 1 ? "needs its" : "need their"} stem relinked: above.)</span>` : ""}</div>
    ${M.fill_tracks?.length ? `<ul class="stems">${M.fill_tracks.map(t => `<li><span class="fname" title="${esc(t.path)}">${esc(t.file)}</span></li>`).join("")}${M.fill > M.fill_tracks.length ? `<li class="small muted">and ${M.fill - M.fill_tracks.length} more</li>` : ""}</ul>` : ""}
    ${M.traktor_own ? `<label class="inline" style="display:block;margin-top:4px"><input type="checkbox" data-mk-replace ${M.fill ? "" : "checked"}> also replace ${APP}'s own stems on ${plural(M.traktor_own, "track")}</label>
      <div class="small muted" style="margin-left:1.6em">In a blind test ours scored 4.1 of 5, ${APP}'s own 1.9. Each original waits in "Stems backup" until you press Keep the new stems.</div>` : ""}
    ${left.length ? `<div class="small muted" style="margin-top:4px">Left alone: ${left.join(", ")}.</div>` : ""}
    ${M.kept ? `<div class="small" style="margin-top:4px">${plural(M.kept, "original")} from an earlier run ${M.kept === 1 ? "waits" : "wait"} in "Stems backup".</div>` : ""}
    ${none ? "" : `<div style="margin-top:8px">Stems: ${MAKE_Q.map(q => `<label class="inline" ${q.ready ? "" : `data-tip="${esc(q.why || "")}"`}><input type="radio" name="mk-q" value="${esc(q.key)}" ${q.key === first ? "checked" : ""} ${q.ready ? "" : "disabled"}> ${esc(q.label)}${q.model ? ` <span class="small muted">(${q.ready ? esc(q.model) : `needs ${esc(q.model)}`})</span>` : ""}</label>`).join(" ")}</div>
    <div class="small" data-mk-note style="margin-top:4px"></div>
    <div style="margin-top:8px">This run: <select data-mk-limit><option value="">all of them</option><option value="25">the next 25</option><option value="5">the next 5</option></select>
      <button data-mk-go>Make stems</button> <span class="small" data-mk-msg role="status"></span></div>`}</div>`;
}
function makeWire(dlg, M) {
  const APP = DJ();
  const box = dlg.querySelector("[data-make]"); if (!box || !M) return;
  const q = s => box.querySelector(s), go = q("[data-mk-go]"); if (!go) return;
  const note = () => {
    const k = box.querySelector('input[name="mk-q"]:checked')?.value, Q = MAKE_Q.find(x => x.key === k);
    const n = M.fill + (q("[data-mk-replace]")?.checked ? M.traktor_own : 0), lim = +q("[data-mk-limit]").value || n, run = Math.min(n, lim);
    const mins = n ? M.fill_minutes / Math.max(1, M.fill) * run : 0;  // the tracks without stems' average length
    go.disabled = !Q || !run;
    q("[data-mk-note]").innerHTML = !Q ? `<span class="err">Download SW or SubRoformer on the Setup tab, under "Stems on the GPU", first.</span>`
      : `${plural(run, "track")}: about ${aboutTime(stemsSecs(mins, Q) + mins * 3)} and ${mega(mins * 12e6)}, track by track in the jobs tray. ${APP} can stay open while the stems are made; the files are written once it's closed.`
        + (k === "fast" ? " <b>Fast stems are the roughest:</b> Best or Best+ are worth the wait for stems you play out." : "");
  };
  box.querySelectorAll("input, select").forEach(el => el.onchange = note);
  note();
  go.onclick = async () => {
    const o = { quality: box.querySelector('input[name="mk-q"]:checked').value };
    if (q("[data-mk-replace]")?.checked) o.replace = true;
    if (q("[data-mk-limit]").value) o.limit = +q("[data-mk-limit]").value;
    go.disabled = true; q("[data-mk-msg]").textContent = "Starting…";
    try { const j = await startJob("tk_stems_make", o, false, closeOnRun(dlg)); if (j.error) throw new Error(j.error); dlg.close(); }
    catch (e) { go.disabled = false; q("[data-mk-msg]").innerHTML = `<span class="err">${esc(forPage(e.message))}</span>`; }
  };
}
// The same for one track, from its player (deck.js): stems for a track Traktor has none for, or (`better`) in place of
// Traktor's own, its file kept in "Stems backup" until Keep the new stems
async function makeForTraktorDialog(t, better) {
  if (jobRunning()) return toast(`Wait for <b>${esc(JOB.job.label)}</b> to finish first.`);
  let st; try { st = await getSetup(); } catch (e) { return toast(esc(e.message)); }
  const Q = (st?.stems_cache?.qualities || []).filter(q => q.key !== "traktor");
  const first = (Q.find(q => q.key === "best+" && q.ready) || Q.find(q => q.key === "best" && q.ready))?.key;
  const dlg = document.createElement("dialog"); dlg.className = "write"; document.body.append(dlg);
  dlg.innerHTML = `<h3>${better ? "Better stems" : "Stems"} for Traktor: ${esc(t.title || t.path.split(/[\\/]/).pop())}</h3>
    <p class="small">Made here and written where Traktor looks for this track's stems: a stem deck loads them like its own, on the track itself (no second entry).${better
      ? ` Traktor's own stem file for it waits in "Stems backup" until you press <b>Keep the new stems</b> (Setup tab, Stem links in Traktor). In a blind test ours scored 4.1 of 5, Traktor's own 1.9.` : ""} One undo takes it back.</p>
    <div>Stems: ${Q.map(q => `<label class="inline" ${q.ready ? "" : `data-tip="${esc(q.why || "")}"`}><input type="radio" name="mt-q" value="${esc(q.key)}" ${q.key === first ? "checked" : ""} ${q.ready ? "" : "disabled"}> ${esc(q.label)}</label>`).join(" ")}</div>
    <div class="small" data-note style="margin-top:6px"></div>
    <div class="filters" style="margin-top:12px"><button class="primary" data-go>Make stems</button><button data-close>Cancel</button> <span class="small" data-msg role="status"></span></div>`;
  const q = s => dlg.querySelector(s), go = q("[data-go]"), msg = q("[data-msg]");
  dlg.addEventListener("close", () => dlg.remove());
  q("[data-close]").onclick = () => dlg.close();
  const note = () => {
    const k = q('input[name="mt-q"]:checked')?.value, P = Q.find(x => x.key === k), mins = (t.duration_sec || 360) / 60;
    go.disabled = !P;
    q("[data-note]").innerHTML = !P ? `<span class="err">Download SW or SubRoformer on the Setup tab, under "Stems on the GPU", first.</span>`
      : `About ${aboutTime(stemsSecs(mins, P) + mins * 3)}, in the jobs tray. Traktor can stay open while the stems are made; the file is written once it's closed.`
        + (k === "fast" ? " <b>Fast stems are the roughest:</b> Best or Best+ are worth the wait for stems you play out." : "");
  };
  dlg.querySelectorAll('input[name="mt-q"]').forEach(el => el.onchange = note);
  note();
  go.onclick = async () => {
    const o = { quality: q('input[name="mt-q"]:checked').value, paths: [t.path] };
    if (better) o.replace = true;
    go.disabled = true; msg.textContent = "Starting…";
    try { const j = await startJob("tk_stems_make", o, false, closeOnRun(dlg)); if (j.error) throw new Error(j.error); dlg.close(); }
    catch (e) { go.disabled = false; msg.innerHTML = `<span class="err">${esc(forPage(e.message))}</span>`; }
  };
  dlg.showModal();
}
// The user's own stems model (gpu.rs, BS-RoFormer SW: no licence; Download SW fetches it from its uploader's page):
// the one file it takes, dropped or chosen, copied to the server and built into a model there by a job, which deletes
// the copy
function ownModelDialog(O) {
  const dlg = document.createElement("dialog"); dlg.className = "write"; document.body.append(dlg);
  const mb = n => `${Math.round(n / 1e6)} MB`;
  dlg.innerHTML = `<h3>Add ${esc(O.name)}</h3>
    <div>If you already have its file, add it here (<b>Download SW</b> on the Setup tab fetches it for you instead):</div>
    <div style="margin:8px 0"><b class="mono">${esc(O.ckpt)}</b> <span class="small muted">(${mb(O.ckpt_size)})</span>
      <div class="small muted" style="overflow-wrap:anywhere">SHA-256 <span class="mono">${esc(O.ckpt_sha256)}</span></div></div>
    <div class="small muted">Only this exact file works. The app makes its own copy of the model from it: ${mb(O.bytes)} on disk${O.coreml_mb ? `, and ${mega(O.coreml_mb * 1e6)} more once CoreML compiles it` : ""}. Your file isn't changed, and you can delete it afterwards.</div>
    <div class="drop" style="margin-top:10px;padding:12px"></div><input type="file" accept=".ckpt" hidden>
    <div class="filters" style="margin-top:12px"><button class="primary" data-go disabled>Add</button><button data-close>Close</button><span class="small" data-msg role="status"></span></div>`;
  const q = s => dlg.querySelector(s), zone = q(".drop"), input = q("input"), go = q("[data-go]"), msg = q("[data-msg]");
  const fail = m => { msg.innerHTML = `<span class="err">${esc(forPage(m))}</span>`; };
  // Closed while it's copied over: stop. `copied`: where a copy is that no job has taken yet, deleted again
  let file = null, copied = "";
  const stop = new AbortController(), dropCopy = () => { if (copied) postJSON("/api/mix-upload/discard", { path: copied }).catch(() => {}); copied = ""; };
  dlg.addEventListener("close", () => { stop.abort(); dropCopy(); dlg.remove(); });
  q("[data-close]").onclick = () => dlg.close();
  const draw = () => {
    zone.innerHTML = file ? `✓ <b>${esc(file.name)}</b> <span class="dim small">${mb(file.size)}</span> · <a href="#">choose another</a>` : `Drop the file here, or <a href="#">choose it</a>`;
    zone.querySelector("a").onclick = e => { e.preventDefault(); input.click(); };
    go.disabled = !file;
  };
  const choose = f => {
    if (!f || stop.signal.aborted) return;
    const wrong = ownFileWrong(O, f);
    file = wrong ? null : f; msg.textContent = ""; draw();
    if (wrong) fail(wrong);
  };
  input.onchange = () => { choose(input.files[0]); input.value = ""; };
  let busy = false;
  zone.ondragover = e => { e.preventDefault(); zone.classList.add("over"); };
  zone.ondragleave = () => zone.classList.remove("over");
  zone.ondrop = e => { e.preventDefault(); zone.classList.remove("over"); if (!busy) choose(e.dataTransfer.files[0]); };
  go.onclick = async () => {
    const still = on => { busy = on; go.disabled = on || !file; zone.style.pointerEvents = on ? "none" : ""; };
    still(true); msg.textContent = "Copying it over…";
    try { copied = await uploadFile("/api/own-model-upload", file, pct => { msg.textContent = `Copying it over… ${pct}%`; }, stop.signal); }
    catch (e) { still(false); return fail(e.message); }
    if (!dlg.open) return dropCopy();  // closed meanwhile
    msg.textContent = "Starting…";
    const ran = closeOnRun(dlg);
    let j;
    try { j = await startJob("own_model", { file: copied }, false, id => { copied = ""; ran(id); }); }
    catch (e) { still(false); return fail(e.message); }
    if (j.error) { still(false); return fail(j.error); }  // shown here if it failed at once
    dlg.close();  // one that was done before it was seen running
  };
  draw(); dlg.showModal();
}
// Why a chosen file can't be the own model's (its size; the bytes are checked on the server), "" when it may be
const ownFileWrong = (O, f) => f.size === O.ckpt_size ? ""
  : `${f.name} isn't the ${O.ckpt} this app accepts: it has ${f.size} bytes, not ${O.ckpt_size}`;
// what training your own model again would learn that it hasn't: {added, changed, removed} since it was trained
function learnNew(n, what) {
  if (!n) return { text: "", any: false, none: false };  // unknown (a starter or an older model): the button stays on
  const k = n.added + n.changed + n.removed;
  if (!k) return { text: "", any: false, none: true };
  const parts = [n.added && `${n.added} new`, n.changed && `${n.changed} changed`, n.removed && `${n.removed} gone`].filter(Boolean).join(", ");
  return { text: `<b>${plural(k, what)} to learn from since then</b> (${parts}): update training to use them.`, any: true, none: false };
}
// A tab offers to retrain a model that has new labels to learn from: your recolours and hand edits, your new cues
const RETRAIN = {
  colours: { what: "colour", model: "colour model", job: "colors_train", opts: { views: true }, button: "Retrain colours",
    does: "Retraining learns them, lists the tracks the new model disagrees with, and refreshes your tempo views' colours (a minute or two)." },
  cues: { what: "track", model: "cue model", job: "cues_train", opts: {}, button: "Retrain cues",
    does: "Retraining learns from their cues and updates the suggestions and corrections in each track's panel." },
};
const learnCount = n => n ? n.added + n.changed + n.removed : 0;
// Not now (Setup's bars): no bar or dot for these labels until there's another one to learn from
const learnSig = n => [n.trained_at, n.added, n.changed, n.removed].join("|");
let LEARN_LATER = {}; try { LEARN_LATER = JSON.parse(localStorage.getItem("ta-learn-later")) || {}; } catch (e) {}
const learnKinds = st => Object.keys(RETRAIN).filter(k => learnCount(st[k]?.new) && LEARN_LATER[k] !== learnSig(st[k].new));  // what the Setup dot is about
// `min`: the box shows from that many new labels on (fewer: the Setup tab's dot says it). `st`: the Setup tab's, with
// /api/setup's numbers: the dot's reason, with the dot itself and Not now
async function retrainBars(box, kinds, extra = {}, min = 1, st = null) {
  if (!box?.isConnected || SNAP) return;  // also an earlier tab's bar, gone since
  let n = st && { colours: st.colours?.new, cues: st.cues?.new };
  if (!st) {
    S.refreshRetrain = () => retrainBars(box, kinds, extra, min);
    try { n = await api("to-learn"); } catch (e) { return; }
  }
  if (!box.isConnected) return;
  box.innerHTML = kinds.filter(k => n[k] && n[k].added + n[k].changed + n[k].removed >= min).map(k => {
    const r = RETRAIN[k], m = n[k], parts = [m.added && `${m.added} new`, m.changed && `${m.changed} changed`, m.removed && `${m.removed} gone`, extra[k]].filter(Boolean).join(", ");
    return `<div class="selbar"><span>${st ? WHYDOT : ""}<b>${plural(m.added + m.changed + m.removed, r.what)} to learn from since the ${r.model} was trained</b> (${parts}). ${st ? "Optional. " : ""}${r.does}</span>
      <button class="primary" data-retrain="${k}" ${jobRunning() ? `disabled title="Wait for the job that's running"` : ""}>${r.button}</button>${st ? `<button data-learnlater="${k}" data-tip="Clears the dot on Setup until there's something else to learn from">Not now</button>` : ""}<span class="small muted" data-retrainmsg="${k}"></span></div>`;
  }).join("");
  box.querySelectorAll("[data-learnlater]").forEach(b => b.onclick = () => {
    const k = b.dataset.learnlater; LEARN_LATER[k] = learnSig(n[k]); tip.style.display = "none";
    try { localStorage.setItem("ta-learn-later", JSON.stringify(LEARN_LATER)); } catch (e) {}
    refreshSetupNote(); retrainBars(box, kinds.filter(x => x !== k), extra, min, st);
  });
  box.querySelectorAll("[data-retrain]").forEach(b => b.onclick = async () => {
    const k = b.dataset.retrain, r = RETRAIN[k], page = S.page;
    b.disabled = true; b.textContent = "Retraining…";
    try { const j = await startJob(r.job, r.opts); if (j?.error) throw new Error(j.error); if (S.page === page) await retrained(); }
    catch (err) { b.disabled = false; b.textContent = r.button; const m = box.querySelector(`[data-retrainmsg="${k}"]`); if (m) m.textContent = forPage(err.message); }
  });
}
// The tab after its Retrain button's job: drawn again in place, not from the top (Setup draws itself when a job ends)
async function retrained() {
  if (S.page === "tracks") {
    await S.reloadTracks?.();
    const open = panelOpen() && $("#drawer").dataset.path;
    if (open && S.editing !== open) await reopen(open, true);  // its suggestions
  } else if (S.page === "colours") {
    const main = $("#main"), me = S.routeId;
    main.style.minHeight = `${main.offsetHeight}px`;  // as tall while it loads, so it doesn't scroll
    try { await pageColours(main); }
    catch (e) { if (me === S.routeId) main.innerHTML = errBox(e); }
    finally { main.style.minHeight = ""; }
  }
}
// Another DJ app (`app`), or another library of it: nothing read from the one before stays
async function djChanged(app) {
  G_TRAKTOR = null; SETUP = null; S.tracks = {}; SF.nmlPath = SF.rbPath = ""; SF.nmlPick = SF.rbPick = false;
  if (app) { SF.gsrc = ""; SF.gpl = SF.ggenres = null; }
  await loadLibs().catch(() => {});
  if (app || S.page === "setup") return route();  // redraw even if the library list didn't reload
  refreshSetupNote(); trayDraw();  // a long file dialog: you may be on another tab by now
  reloadList();
}
// What's ticked to learn genres from, of what the DJ app lists now (a playlist can be gone since)
const gPicked = kind => { const have = new Set(kind === "gpl" ? G_TRAKTOR.playlists.map(p => p.path) : G_TRAKTOR.genres.map(g => g.genre)); return SF[kind].filter(x => have.has(x)); };
// What Setup's buttons need, from /api/setup: the palette (A1) offers the same actions under the same conditions
const swNeedsTraining = sw => !!sw?.trained && (!sw.measured || sw.stale);  // Update training measures it, even with nothing new
const djApp = st => st.dj_app?.app || "traktor", djLib = st => djApp(st) === "rekordbox" ? st.dj_app.rekordbox?.database : st.traktor.collection;
const djLibName = st => djApp(st) === "rekordbox" ? "Rekordbox's library" : "Traktor's collection";
const djCounts = st => djApp(st) === "rekordbox" ? { coloured: st.dj_app.rekordbox?.coloured ?? 0, cued: st.dj_app.rekordbox?.cued ?? 0 } : st.traktor;  // the chosen app's own colours and cues
const canColours = st => !!djLib(st) && djCounts(st).coloured >= 30 && st.scan.tracks >= 30, canCues = st => !!djLib(st) && djCounts(st).cued >= 30;
const scanOpts = () => SF.scanGrids ? {} : { no_grid_check: true };  // Setup's "Check beat grids too", unticked
const DO = {  // what a Setup button does, from any tab
  models: () => runJob("setup", { no_maest: SF.noMaest }),
  scan: () => runJob("scan", { traktor: true, ...scanOpts() }),
  colours: () => runJob("colors_train", RETRAIN.colours.opts),  // also refreshes the tempo views' colours
  cues: () => runJob("cues_train"),
  sync: () => writeDialog("sync", {}, () => getSetup(true).then(route)),
};
// The rows another tab's "do it in Setup" link opens (#setup/<name>): an element of the row, by id
const SETUP_AT = { tempo: "su-bpm", genres: "su-gtrain", colours: "su-at-colours", stems: "su-gpu-check", stemlinks: "wr-stems" };
// the button that row is about: it flashes on arrival, so the link isn't taken for the "Scan" at the top
const SETUP_FLASH = { tempo: "su-tempo", genres: "su-gtrain", colours: "su-colours", stems: "su-gpu-dl-scformer", stemlinks: "wr-stems" };
// the tempo row's button names its BPM: "Scan new tracks" alone reads like the library's scan
const tempoBtn = (have, bpm) => have ? `Scan new tracks at ${bpm} BPM` : `Scan ${bpm} BPM view`;
async function pageSetup(main, at) {
  const me = S.routeId, st = await getSetup(true);
  if (me !== S.routeId) return;  // a newer page was picked meanwhile
  const b = jobRunning() ? "disabled" : "", tk = st.traktor, sc = st.scan;
  // tip: what the button does, shown on hover or tap (why: why it's disabled)
  const jb = (id, text, primary, disabled, why, tip) => `<button id="${id}" class="${primary ? "primary" : ""}" ${disabled || b} ${disabled && why ? `title="${esc(why)}"` : ""} ${tip && !disabled ? `data-tip="${esc(tip)}"` : ""}>${text}</button>`;
  // Simple: a row's checkboxes and fields fold under a small "Options" link under its buttons; Full: before them, as they are
  const simple = SIMPLE();
  const opt = (key, fields) => !fields ? "" : `<details class="help opts" data-more="setup-opt-${key}" ${FOLDS.has(`setup-opt-${key}`) ? "open" : ""}><summary>Options</summary><div class="opts-box">${fields}</div></details>`;
  const act = (key, fields, buttons) => simple ? buttons + opt(key, fields) : fields + buttons;
  const models = st.models.ready
    ? step("done", 1, "Analysis models", `Downloaded${st.models.maest ? "" : ", without MAEST: genres come from the smaller EffNet model only"}. <span class="mono">${esc(st.models.folder)}</span>`,
        st.models.maest ? "" : jb("su-maest", "Download MAEST too"))
    : step("todo", 1, "Download the analysis models", "A few hundred MB, mostly MAEST (the better genre model). Only once.",
        act("models", `<label class="inline small"><input type="checkbox" id="su-nomaest" ${SF.noMaest ? "checked" : ""}> skip MAEST (smaller, less accurate genres)</label>`, jb("su-setup", "Download", true)));
  // Where collection.nml is: found automatically, or chosen here (the system's file dialog via the server, or a pasted path).
  const nmlPick = `<span id="su-nml-pick" style="display:${tk.collection && !SF.nmlPick ? "none" : "contents"}">
      ${tk.can_browse ? jb("su-nml-browse", "Browse…", !tk.collection) : ""}
      <input type="text" id="su-nml-path" aria-label="Where collection.nml is" placeholder="${tk.can_browse ? "or paste its path" : "paste the path of collection.nml"}" value="${esc(SF.nmlPath)}">${jb("su-nml-use", "Use")}</span>`;
  const nmlAct = `${tk.collection && !SF.nmlPick ? jb("su-nml-change", "Change…") : ""}${tk.chosen ? jb("su-nml-auto", "Find automatically") : ""}${nmlPick}`;
  const newer = tk.newer ? `<div class="small" style="margin-top:6px"><b>Traktor has a newer collection</b> (it makes a new folder when it updates): <span class="mono">${esc(tk.newer)}</span>
      ${jb("su-nml-newer", "Use the newer one", true)}</div>` : "";
  const V = tk.version || {}, issue = `<a href="https://github.com/puppi3-music/puppi3s-track-analyzer/issues" target="_blank" rel="noopener">report it</a>`;
  const untested = V.untested === "format"
    ? `<b>This collection's file format is new to the analyzer</b> (NML version ${esc(V.format ?? "unknown")}; tested: ${esc(V.tested_formats.join(", "))}${V.traktor ? `, Traktor ${esc(V.traktor)}` : ""}). Reading it may go wrong in places: check each change in Traktor before relying on it. Every write is backed up and can be undone. If something looks wrong, ${issue}.`
    : V.untested === "newer"
    ? `<b>Traktor ${esc(V.traktor)} isn't verified with the analyzer yet</b> (tested up to ${esc(V.tested_traktor)}). Its collection file format is the same, so it should work fine; you might still run into issues. Every write is backed up and can be undone. If something looks wrong, ${issue}.`
    : "";
  // The DJ app the analyzer works with (one at a time). With Rekordbox, step 2 is its database (master.db) instead.
  const dj = st.dj_app || { app: "traktor", apps: { traktor: "Traktor", rekordbox: "Rekordbox" } }, rb = dj.rekordbox || {};
  const APP = dj.apps[dj.app] || "Traktor", OTHER = dj.app === "rekordbox" ? "Traktor" : "Rekordbox", APPLIB = djLibName(st), LISTS = dj.app === "rekordbox" ? "smart playlists" : "Smartlists", LIB = djLib(st);
  const appPick = `<span class="small">DJ app: ${Object.entries(dj.apps).map(([k, n]) =>
      `<label class="inline"><input type="radio" name="su-app" value="${k}" ${dj.app === k ? "checked" : ""} ${b}> ${esc(n)}</label>`).join(" ")}</span>`;
  const traktorStep = tk.collection
    ? step("done", 2, "Traktor's collection", `${appPick}<br>${tk.chosen ? "Using" : "Found"} <span class="mono">${esc(tk.collection)}</span>${tk.chosen ? " (chosen here)" : ""}: ${plural(sc.traktor_tracks, "track")} on disk${tk.missing ? `, ${tk.missing} listed but missing (moved, or on a drive that isn't connected)` : ""}.
        ${tk.coloured} coloured by you, ${tk.cued} with 3+ of your own cue points.${untested ? `<div class="note" style="margin:6px 0 0">${untested}</div>` : ""}${newer}<div id="su-nml-msg" class="small" hidden></div>`, nmlAct)
    : step("blocked", 2, "Traktor's collection", `${appPick}<br>${esc(tk.why)} It's the file <span class="mono">collection.nml</span> in Documents › Native Instruments › Traktor <i>version</i>.
        Without Traktor you can still scan folders below; the colour and cue steps learn from Traktor and need it.<div id="su-nml-msg" class="small" hidden></div>`, nmlAct);
  const rbPick = `<span id="su-rb-pick" style="display:${rb.database && !SF.rbPick ? "none" : "contents"}">
      ${tk.can_browse ? jb("su-rb-browse", "Browse…", !rb.database) : ""}
      <input type="text" id="su-rb-path" aria-label="Where master.db is" placeholder="${tk.can_browse ? "or paste its path" : "paste the path of master.db"}" value="${esc(SF.rbPath)}">${jb("su-rb-use", "Use")}</span>`;
  const rbAct = `${rb.database && !SF.rbPick ? jb("su-rb-change", "Change…") : ""}${rb.chosen ? jb("su-rb-auto", "Find automatically") : ""}${rbPick}`;
  const libStep = dj.app === "rekordbox"
    ? (rb.database
      ? step("done", 2, "Rekordbox's library", `${appPick}<br>${rb.chosen ? "Using" : "Found"} <span class="mono">${esc(rb.database)}</span>${rb.chosen ? " (chosen here)" : ""}: ${plural(rb.tracks, "track")} on disk${rb.missing ? `, ${rb.missing} listed but missing (moved, or on a drive that isn't connected)` : ""}.${rb.coloured != null ? ` ${rb.coloured} coloured by you, ${rb.cued} with 3+ of your own cue points.` : ""}
          Scanning, BPM/key comparison and learning genres from its playlists read it; the Write steps below write back to it (Rekordbox closed).<div id="su-nml-msg" class="small" hidden></div>`, rbAct)
      : step("blocked", 2, "Rekordbox's library", `${appPick}<br>${esc(rb.why || "Not found.")} It's the file <span class="mono">master.db</span> in Rekordbox's folder (Library › Pioneer › rekordbox on a Mac, AppData › Roaming › Pioneer › rekordbox on Windows).
          <div id="su-nml-msg" class="small" hidden></div>`, rbAct))
    : traktorStep;
  const scanBody = !sc.tracks ? `Listens to every track once: BPM, key, genre, mood, loudness, instruments. On a test collection of about 470 tracks this took 33 minutes on an M1 Pro.
      You can stop any time: it keeps what's done and carries on next time.`
    : `${plural(sc.tracks, "file")} scanned${sc.errors ? `, ${sc.errors} with errors (see the Tracks tab)` : ""}.${sc.app_tracks ? sc.app_not_scanned ? ` <b>${plural(sc.app_not_scanned, `${DJ()} track`)} not scanned yet.</b>` : ` Every ${DJ()} track is scanned.` : ""}${notInApp(sc)}
      ${DJ() === "Traktor" ? `<span id="su-tk-saves" ${st.traktor_running ? "" : "hidden"}>Traktor is open: tracks you add in it show up here once it saves its collection, which it does when you quit it.</span>` : ""}
      ${sc.changed_since_scan ? ` <b>${plural(sc.changed_since_scan, "file")} changed on disk since the scan</b> (another tagger, ${APP} or a sync app): scan again so tags and ${APP} get their current results (quick: only those whose sound changed are analysed again).` : ""}
      Scan again after adding music: only new tracks and those whose sound changed are analysed.`;
  const notScanned = sc.app_not_scanned || 0;  // counted from the chosen DJ app's library
  const scanState = !st.models.ready ? "blocked" : sc.tracks && !notScanned && !sc.changed_since_scan ? "done" : "todo";
  const scanFolder = `<input type="text" id="su-folder" aria-label="A folder to scan" placeholder="or a folder: ~/Music/Tracks" value="${esc(SF.folder)}">${jb("su-scan-dir", "Scan folder", !LIB && scanState === "todo", !st.models.ready && "disabled")}`;
  // once grids are checked, a scan checks those of the tracks it analyses (scan --no-grid-check when unticked)
  const scanGrids = st.grids?.checked ? `<label class="inline small" data-tip="After the scan, listens to the tracks it analysed for cue points and checks their beat grids. Nothing is written to ${APP}: fixes wait for your approval in the track's panel."><input type="checkbox" id="su-scan-grids" ${SF.scanGrids ? "checked" : ""}> Check beat grids too</label>` : "";
  // How our own BPM is measured: switching to Essentia's is instant, back to the fitted one takes a scan
  const bp = st.bpm, B_MODES = { fitted: "Fitted to the whole track", essentia: "Essentia's" };
  const bpmBox = !sc.tracks || !bp ? "" : `<div class="sw-row"><span class="small">BPM measured:</span><div class="seg-toggle" id="su-bmode">${Object.entries(B_MODES).map(([m, label]) =>
      `<button data-mode="${m}" class="${bp.mode === m ? "on" : ""}" ${jobRunning() ? "disabled" : ""}>${label}</button>`).join("")}</div></div>
    <div class="small" style="margin-top:6px">${bp.mode === "fitted"
      ? `Essentia's BPM, then the one near it that fits the beat of the whole track best. On a test collection of 509 tracks it gave 506 the BPM Traktor has; Essentia's alone gave 449.${bp.waiting ? ` <b>${plural(bp.waiting, "track")} still ${bp.waiting === 1 ? "has" : "have"} Essentia's: scan again to fit ${bp.waiting === 1 ? "it" : "them"}</b> (about a minute for 500 tracks; nothing else is analysed again).` : ""}`
      : "The BPM as Essentia finds it, often 1 or 2 off on a track with a steady beat. After switching to the fitted one, scan again to fit your tracks."}${LIB ? ` Where ${APP} has a BPM, that one is used.` : ""}</div><div id="su-bmode-msg" class="small err" hidden></div>`;
  const scanStep = step(scanState, 3, sc.tracks ? "Your music, scanned" : "Scan your music", scanBody + (st.models.ready ? "" : " <b>Download the models first.</b>") + (simple && bpmBox ? `<details class="help" data-more="setup-opt-bpm" ${FOLDS.has("setup-opt-bpm") ? "open" : ""}><summary>How BPM is measured</summary>${bpmBox}</details>` : bpmBox),
    !LIB ? scanFolder  // without a DJ app, the folder is the only way in: never folded
      : simple ? jb("su-scan-tk", `Scan ${APPLIB}`, scanState === "todo", !st.models.ready && "disabled") + opt("scan", scanGrids + scanFolder)
      : `${scanGrids}${jb("su-scan-tk", `Scan ${APPLIB}`, scanState === "todo", !st.models.ready && "disabled")}
     ${scanFolder}`);
  const hypeStep = sc.hype ? step("done", 4, "Hype scores", `${plural(sc.hype, "track")} scored 1-10 within your collection. New scans keep them up to date.`,
      LIB ? jb("su-hype-write", `Write to ${APP}…`) : "")
    : sc.tracks >= 20 ? step("todo", 4, "Score hype", "Ranks every track 1-10 by rave sound and energy within your collection. Takes seconds.", jb("su-hype", "Score hype", true))
    : step("blocked", 4, "Hype scores", "Needs 20 scanned tracks.");
  const LC = djCounts(st);
  const cm = st.colours, colourOk = canColours(st);
  const colourStarter = cm.starter ? ` Until then a starter scale learned from another DJ's colours (Red = hard … Magenta = pretty) predicts them${cm.predicted ? ` (${plural(cm.predicted, "track")} so far)` : ""}.` : "";
  const colourNew = learnNew(cm.new, "colour"), cueNew = learnNew(st.cues.new, "track");
  // The colours / cues switch, as the genres': Auto (the best training measured) or one of the three, each with its measured number
  const SW_MODES = { starter: "Starter", both: "Both", mine: "Mine only" };
  const SW = {
    colours: { label: "Colours used:", id: "su-cmode", model: "colour scale", tracks: "coloured", num: e => e.average_error_per_colour.toFixed(2),
      what: "average error per colour, lower is better",
      effect: `Switching recolours your scanned tracks here (a short job); ${APP} gets them the next time colours are written.` },
    cues: { label: "Cue points used:", id: "su-qmode", model: "cue model", tracks: "cued", num: e => `${Math.round(e.cue_points_exact_bar.f1 * 100)}%`,
      what: "how well it finds your cue points to the bar, higher is better",
      effect: "Suggestions in each track's panel follow at once." },
  };
  const swBox = (sw, kind) => {
    if (!sw?.trained) return "";
    const k = SW[kind], m = sw.measured, e = m?.errors, w = Math.round((sw.both_weight ?? 0.5) * 100);
    const name = mode => mode === "both" ? `Both (${w}% yours)` : SW_MODES[mode];
    const btn = (mode, label) => `<button data-mode="${mode}" class="${sw.chosen === mode ? "on" : ""}" ${jobRunning() ? "disabled"
      : mode !== "mine" && mode !== "auto" && !sw.starter ? `disabled title="There's no starter ${k.model} in this copy of the app"` : ""}>${label}</button>`;
    const choice = mode => btn(mode, `${name(mode)}${e ? ` <span class="sw-num">${k.num(e[mode])}</span>` : ""}${e && sw.auto === mode ? ` <span class="sw-best" title="The best measured: Auto uses it">best</span>` : ""}`);
    const why = !m ? `<b>Not measured:</b> your ${k.model} was learned before the app could compare the three. Update training to measure them (it trains again); until then Auto uses Mine only.`
      : !e ? esc(m.note || "Starter and Both couldn't be measured on your tracks; Auto uses Mine only.")
      : `Measured on ${m.measured_on} of your ${k.tracks} tracks the starter didn't learn from (${k.what}). Auto uses the best one.`
        + (sw.stale ? ` <b>The starter has changed since</b> (an app update): update training to measure it again.` : "");
    return `<div class="sw-row"><span class="small">${k.label}</span><div class="seg-toggle" id="${k.id}">${btn("auto", `Auto: ${name(sw.auto || "mine")}`)}${["starter", "both", "mine"].map(choice).join("")}</div></div>
      <div class="small" style="margin-top:6px"><b>Now: ${name(sw.mode)}.</b> ${why} ${k.effect}</div><div id="${k.id}-msg" class="small err" hidden></div>`;
  };
  const colourStep = cm.model ? step("done", 5, "Your colour scale", `<span id="su-at-colours"></span>Learned ${esc(cm.model)}; ${plural(cm.predicted, "track")} have a predicted colour. ${colourNew.text || `Update training after recolouring tracks in ${APP}.`} See the Colours tab.${swBox(cm.switch, "colours")}`, jb("su-colours", "Update training", colourNew.any || swNeedsTraining(cm.switch), colourNew.none && !swNeedsTraining(cm.switch) && "disabled", "Updating wouldn't change anything: no colour is new or changed since the last training"))
    : step(colourOk ? "todo" : "blocked", 5, "Learn your colours", colourOk
        ? `<span id="su-at-colours"></span>Learns what your ${APP} colours mean from the tracks you've coloured, and predicts a colour for the rest. The first time it also listens again for moods and instruments (long, but only once, and resumable). Only reads ${APPLIB}.` + colourStarter
        : `<span id="su-at-colours"></span>Optional. Needs 30+ tracks you've coloured in ${APP} that are also scanned${LIB ? ` (you have ${LC.coloured} coloured)` : ""}.` + colourStarter,
      colourOk ? jb("su-colours", "Learn your colours", true) : "");
  const cueOk = canCues(st);
  const cueStarter = st.cues.starter ? " Until then a starter model learned from another DJ's cues suggests them: listen to your tracks first, then see each track's panel (Tracks tab)." : "";
  const cueStep = st.cues.model ? step("done", 6, "Your cue points", `Learned ${esc(st.cues.model)}. Suggestions show in each track's panel (Tracks tab); approve them there and write them to ${APP}. Listen to the other tracks to get suggestions for those too. ${cueNew.text}${swBox(st.cues.switch, "cues")}`,
        `${jb("su-cues-scan", "Listen to the other tracks")}${jb("su-cues", "Update training", cueNew.any || swNeedsTraining(st.cues.switch), cueNew.none && !swNeedsTraining(st.cues.switch) && "disabled", "Updating wouldn't change anything: no cues are new or changed since the last training")}`)
    : step(cueOk ? "todo" : "blocked", 6, "Learn your cue points", cueOk
        ? `Learns where you put cue points and your mix loop from the tracks you've cued, then suggests them for any track. About 13 minutes the first time for 450 tracks. Only reads ${APPLIB}.` + cueStarter
        : `Optional. Needs 30+ tracks with 3+ of your own cue points in ${APP}${LIB ? ` (you have ${LC.cued})` : ""}.` + cueStarter,
      `${st.cues.starter && LIB ? jb("su-cues-scan", "Listen to your tracks") : ""}${cueOk ? jb("su-cues", "Learn your cue points", true) : ""}`);
  // Your own genres: learned from example folders + "everything else" (the rest of your scanned music), used only when switched on
  const GN = st.genres, GR = GN.report || {}, pc = v => v == null ? "–" : `${Math.round(v * 100)}%`;
  const genreOk = sc.tracks >= 30;
  const gFolder = `<input type="text" id="su-gfolder" aria-label="Folder with one subfolder per genre" size="35" placeholder="folder: one subfolder per genre" value="${esc(SF.gfolder || GN.source || "")}">${tk.can_browse ? jb("su-gbrowse", "Browse…") : ""}`;
  // Where the examples come from: a folder on disk, a Traktor playlist folder (a playlist per genre) or Traktor's Genre field
  const G_SRC = { folder: "A folder", folder_tags: "Genre tags in a folder", traktor_playlists: `${APP} playlists`, traktor_genres: `${APP}'s Genre field` };
  const lastSrc = GN.source_kind || {};
  if (!G_SRC[SF.gsrc]) SF.gsrc = G_SRC[lastSrc.kind] && (lastSrc.kind.startsWith("folder") || LIB) ? lastSrc.kind : "folder";
  if (!SF.gpl) SF.gpl = lastSrc.kind === "traktor_playlists" ? [...(lastSrc.playlists || [])] : [];
  if (!SF.ggenres) SF.ggenres = lastSrc.kind === "traktor_genres" ? [...(lastSrc.genres || [])] : [];
  const gSource = `<div style="margin-top:8px;display:flex;gap:8px;align-items:center;flex-wrap:wrap"><span class="small">Learn from:</span>
    <div class="seg-toggle" id="su-gsrc">${Object.entries(G_SRC).map(([k, label]) => `<button data-gsrc="${k}" class="${SF.gsrc === k ? "on" : ""}"
      ${!k.startsWith("folder") && !LIB ? `disabled title="Choose ${APPLIB} first (above)"` : ""}>${label}</button>`).join("")}</div></div>
    <div id="su-gsrcbox" style="margin-top:6px;display:flex;gap:8px;align-items:center;flex-wrap:wrap"></div>`;
  const gHow = `Pick the examples: a folder with one subfolder (or one playlist) per genre, a folder of tracks whose genre tags say their genre, ${APP} playlists (each one a genre named after it), or genres from ${APP}'s Genre field. 20–50 example tracks per genre, at least two genres.
    It also learns what the rest of your scanned music sounds like, so a track only gets one of your genres when it clearly sounds like it; every other track keeps its built-in genre.`;
  const G_MODES = { starter: "Starter", both: "Both", mine: "Mine only" };
  const gSwitchRow = `<div style="margin-top:8px;display:flex;gap:8px;align-items:center;flex-wrap:wrap"><span class="small">Genres used:</span>
    <div class="seg-toggle" id="su-gmode">${Object.entries(G_MODES).map(([m, label]) => `<button data-gmode="${m}" class="${GN.mode === m ? "on" : ""}"
      ${m !== "starter" && GN.not_ready ? `disabled title="${esc(GN.not_ready)}"` : ""}>${label}</button>`).join("")}</div></div>`;
  const gWhere = `the Tracks tab, mix suggestions, sets and the LLM show them; your files and ${APP} get them the next time you write genres (below)`;
  const gUse = !GN.trained ? ""
    : `${gSwitchRow}<div class="small" style="margin-top:6px">${GN.not_ready ? `<b>Your genres can't be used yet.</b> ${esc(GN.not_ready)}`
      : GN.mode === "both" ? `<b>Both:</b> your genre on the ${plural(GN.tracks_with_yours, "track")} that clearly sound like one; every other track keeps its built-in genre. ${gWhere[0].toUpperCase() + gWhere.slice(1)}.`
      : GN.mode === "mine" ? `<b>Mine only:</b> every track gets the closest of your genres, also tracks that sound like none of them. ${gWhere[0].toUpperCase() + gWhere.slice(1)}.`
      : `<b>Starter:</b> the built-in genres only. ${plural(GN.tracks_with_yours, "scanned track")} clearly sound like one of yours. Pick <b>Both</b> (yours where one fits, built-in elsewhere) or <b>Mine only</b> (yours on every track) to see what would change first; Starter puts the built-in genres back at any time.`}</div>`;
  const genreStep = GN.trained
    ? step(GN.in_use ? "done" : "todo", 7, "Your genres",
        `Learned ${esc(Object.entries(GN.counts).map(([g, n]) => `${g} (${n})`).join(", "))} on ${esc(GN.trained_at || "")}.
         ${GR.cross_validated_accuracy != null ? `Tested on your tracks: it recognised ${pc(GR.cross_validated_accuracy)} of the examples${GR.others_given_yours != null ? ` and gave one of your genres to ${pc(GR.others_given_yours)} of your other tracks` : ""}.` : ""}
         ${GR.most_confused && Object.keys(GR.most_confused).length ? `Mix-ups: ${esc(Object.entries(GR.most_confused).map(([k, n]) => `${k} ${n}`).join(", "))}.` : ""}
         ${gUse}<div id="su-gprev"></div>${gSource}<div id="su-gmsg" class="small" hidden></div>`,
        jb("su-gtrain", "Learn again"))
    : step(genreOk ? "todo" : "blocked", 7, "Learn your own genres",
        `Optional. Teaches it genres the built-in ones don't have (like Hyperpop), or your own way of splitting them. ${gHow}
         ${genreOk ? gSource : ` <b>Needs 30 scanned tracks first</b> (you have ${sc.tracks}).`}<div id="su-gmsg" class="small" hidden></div>`,
        genreOk ? jb("su-gtrain", "Learn your own genres", true) : "");
  const tool = (n, name, what) => st.tools[name] ? step("done", n, name, `Installed. ${what}`)
    : step("todo", n, name, `${what} ${st.install[name] ? "" : st.mac ? `Install <a href="https://brew.sh" target="_blank" rel="noopener">Homebrew</a> first, then come back here.`
        : `Install it in a terminal: <code>${esc(st.install_hint[name])}</code>, then reload this page.`}`,
      st.install[name] ? jb(`su-install-${name}`, st.install[name]) : "");
  // the BPM box, as the Tempo tab picks (tempoPick): the view the other tabs show (their "missing tracks" notes link
  // here to scan it), then the one the DJ app has, then 145, then any; was the lowest, so "Scan new tracks" scanned another view
  const T = st.tempo, shown = +(S.lib || "").replace(/^at-/, "");
  const bpm = SF.bpm || ([shown, T.loaded, 145].find(b => b && T.views.includes(+b)) ?? T.views[0] ?? 145), haveView = T.views.includes(+bpm);
  const tempoOk = st.tools.rubberband && sc.tracks && st.models.ready;
  const tempoStep = step(!tempoOk ? "blocked" : haveView ? "done" : "todo", 10, "Tempo view",
    `Optional: your catalogue as heard stretched to the tempo you play at, with key lock: which genres, colours and hype change.
     About half an hour the first time for 490 tracks, resumable; later only new tracks. ${T.views.length ? `Scanned: ${T.views.map(v => `${v} BPM`).join(", ")}.` : ""}
     ${!st.tools.rubberband ? "<b>Needs rubberband (above).</b>" : ""} ${st.models.ready ? "" : "<b>Download the models first.</b>"} ${T.loaded ? `<b>${esc(T.loaded_app || APP)} has the ${T.loaded} BPM view loaded.</b>` : ""}`,
    `<label class="inline small">BPM <input type="number" id="su-bpm" value="${esc(bpm)}" min="60" max="250"></label>
     ${jb("su-tempo", tempoBtn(haveView, esc(bpm)), !haveView && tempoOk, !tempoOk && "disabled")}
     ${T.loaded ? `<button id="su-native">Switch ${esc(T.loaded_app || APP)} back…</button>` : ""}
     ${T.lexicon_loaded ? `<button id="su-native-lex">Switch ${T.loaded ? `${esc(T.loaded_app || APP)} and ` : ""}Lexicon back…</button>` : ""}
     ${!T.loaded && T.views.length ? `<button id="su-load">Load into ${APP}…</button>` : ""}
     ${S.libs?.lexicon && T.views.length && !T.lexicon_loaded ? `<button id="su-load-lex">${T.loaded ? "Load into Lexicon too…" : `Load into ${APP} and Lexicon…`}</button>` : ""}`);
  const G = st.grids || {};
  const gridStep = !LIB ? "" : step(!sc.tracks ? "blocked" : G.checked && G.checked >= (G.tracks || 0) ? "done" : "todo", 11, "Beat grids",
    `Optional: checks that ${APP}'s grid sits on the kicks, track by track. Grids that are off get a fix to approve in the track's panel (Tracks tab), with a click on the old and new grid to compare by ear; your cues move with the grid. About 3 minutes for 470 tracks; later only changed grids. Once checked, each scan checks the grids of the tracks it analyses.
     ${G.checked ? `Checked ${G.checked} of ${G.tracks}: <b>${G.off} off</b>${G.drift ? `, ${G.drift} with a BPM that drifts (not fixable by moving the grid)` : ""}${G.approved ? `, ${G.approved} fix${G.approved > 1 ? "es" : ""} approved, not written yet` : ""}.` : ""}`,
    jb("su-grids", G.checked ? "Update beat-grids" : "Check the beat grids", !G.checked && !!sc.tracks,
      (!sc.tracks || (G.checked && G.checked >= (G.tracks || 0))) && "disabled", !sc.tracks ? "" : "Checking again wouldn't change anything: every grid is checked already, none is new or changed"));
  // Stems on the GPU (gpu.rs; docs/notes/stems.md): the device line from what the app remembers (nothing is opened to
  // draw it), the choice (an environment variable wins), the stems models (download, CoreML's copy and licence said
  // before the Download button; nothing else downloads them), the user's own model (its own check: CoreML's first compile
  // of it takes minutes), the GPU plugin (Linux, Windows) and the compiled models (macOS)
  // seconds per minute of audio (Check now times each model), in words
  const perMin = s => !s ? "" : ` About ${Math.round(s)} s per minute of audio on this computer (a 6-minute track: ${aboutSecs(6 * s)}).`;
  const GP = st.gpu, gpuStep = !GP ? "" : (() => {
    const known = !!GP.device, C = GP.caches, cached = C ? C.ours + C.macos : 0;
    const M = GP.models || [], missing = M.filter(m => !m.ready);
    const modelRows = M.map(m => `<div>${esc(m.name)} (${esc(m.used_for)}): ${m.ready ? `downloaded.${perMin(m.speed)}`
      : `not downloaded yet: a ${m.mb} MB download${m.coreml_mb ? `, then CoreML compiles a copy of about ${mega(m.coreml_mb * 1e6)} the first time it's used` : ""}.
         Licence: <a href="${esc(m.licence_url)}" target="_blank" rel="noopener">${esc(m.licence)}</a>.`}</div>`).join("");
    const O = GP.own, ownRow = !O ? "" : `<div>${esc(O.name)} (Best+, 6 stems): ${O.ready ? `downloaded, ${mega(O.bytes)}; Best+ stems use it (Stems cache, below). ${O.device ? `Runs ${esc(O.line)}.${perMin(O.speed)}` : "Not checked on this computer yet: <b>Check SW…</b> does that."}${O.why.map(w => `<br>${esc(w)}`).join("")}`
      : `not downloaded yet: a ${mega(O.ckpt_size)} download, built into a ${mega(O.bytes)} model${O.coreml_mb ? `, then CoreML compiles a copy of about ${mega(O.coreml_mb * 1e6)} the first time it's used` : ""}.
         Licence: none given (from its uploader's page, <a href="https://${esc(O.source)}" target="_blank" rel="noopener">${esc(O.source)}</a>).
         <button class="linkish" id="su-own-add">Have the file already? Add it instead</button>`}</div>`;
    const names = { auto: "Auto", cpu: "CPU only", gpu: `GPU (${esc(GP.gpu)})` };
    const pick = Object.keys(names).map(v => `<label class="inline"><input type="radio" name="su-gpu" value="${v}" ${GP.choice === v ? "checked" : ""} ${GP.env ? "disabled" : ""}> ${names[v]}</label>`).join(" ");
    const tip = GP.db ? ` data-tip="${esc(`Its stems against the CPU's: ${GP.db.toFixed(1)} dB (the GPU is used from ${GP.min_db} dB)`)}"` : "";
    const body = `${known ? `Stems run <b${tip}>${esc(GP.line)}</b>.` : `Stems: <b>${esc(GP.line)}</b>.`}${GP.why.map(w => `<br>${esc(w)}`).join("")}
      <br>A track's loop parts (Tracks tab) are made from stems. Auto uses the GPU when its stems match the CPU's (checked once per model, driver and app version), else the CPU.
      <b>Check now</b> makes sure each downloaded model gives the same stems on the GPU as on the CPU (a short test sound on each) and times it, for Make stems' time estimates; <b>Check SW…</b> does the same for SW. Nothing in your library changes.
      <div style="margin-top:6px">${pick}</div>
      ${GP.env ? `<div>Set by <span class="mono">${esc(GP.env)}</span>, which wins over this choice.</div>` : ""}
      ${GP.plugin ? `<div>GPU plugin (WebGPU ${esc(GP.plugin.version)}, ${GP.plugin.mb} MB download): ${GP.plugin.installed ? "downloaded" : "not downloaded yet. Auto downloads it the first time stems are made"}.</div>` : ""}
      ${C ? `<div>Compiled models: ${cached ? `${mega(cached)} (ours ${mega(C.ours)}, macOS's copy ${mega(C.macos)})` : "none yet"}. CoreML compiles each model the first time it's used.</div>` : ""}
      ${modelRows}${ownRow}
      ${GP.loop_model === "Demucs" && missing.some(m => m.key === "scformer") ? `<div>Loop parts use Demucs until you download SC-Former.</div>` : ""}
      <div id="su-gpu-msg" class="err" hidden></div>`;
    return step(known ? "done" : "todo", 12, "Stems on the GPU", body,
      missing.map(m => jb(`su-gpu-dl-${m.key}`, `Download ${esc(m.name)}`, !GP.model_ready, "", "",
        `Downloads ${m.name} (${m.mb} MB), checked against its SHA-256: ${m.key === "scformer" ? "loop parts and Fast stems use it" : "Best stems use it"}.`)).join("")
      + (GP.plugin && !GP.plugin.installed ? jb("su-gpu-plugin", "Download plugin", false, "", "", `Downloads the WebGPU plugin (${GP.plugin.mb} MB), so stems can be made on this computer's GPU.`) : "")
      + jb("su-gpu-check", "Check now", !known && GP.model_ready, !GP.model_ready && "disabled", "Download SC-Former first",
        "Makes sure each downloaded stems model gives the same stems on the GPU as on the CPU, so the GPU is only used when they come out right, and times it for Make stems' estimates. Nothing in your library changes.")
      + (!O ? "" : O.ready ? jb("su-own-check", "Check SW…", false, "", "", `The same check for ${O.name}: is the GPU right for it, and how fast is it.${O.coreml_mb ? " The first time, macOS compiles it for the GPU: about 4 minutes." : ""}`)
          + jb("su-own-remove", "Remove SW…", false, "", "", `Deletes ${O.name} (${mega(O.bytes)})${O.coreml_mb ? " and its compiled copy" : ""}. Best+ stems already made stay.`)
        : jb("su-own-dl", "Download SW…", false, "", "", `Downloads ${O.name}'s file (${mega(O.ckpt_size)}) from its uploader's page and builds the model Best+ stems use from it.`))
      + (cached ? jb("su-gpu-clear", "Clear compiled models…", false, "", "", `Deletes the copies of the models compiled for this Mac's GPU (${mega(cached)}). They're compiled again the next time each model is used.`) : ""));
  })();
  // The stems cache (stemcache.rs; docs/notes/stems.md): each track's stems made once and kept. What it holds, its
  // folder (moving it is a job), its limit (lower: the least recently used tracks' stems go, asked first), the quality
  // stems are made at, a batch that was stopped (Resume never starts by itself), Clear. Stems are made from the Tracks
  // tab's selection, or here for every scanned track
  const SC = st.stems_cache, EXP = st.stems_exports, cacheStep = !SC ? "" : (() => {
    const Q = SC.qualities || [], ready = Q.filter(q => q.ready), q0 = Q.find(q => q.key === SC.quality);
    const qPick = Q.map(q => `<label class="inline" ${q.ready ? "" : `data-tip="${esc(q.why || "")}"`}><input type="radio" name="su-sq" value="${esc(q.key)}" ${q.key === SC.quality ? "checked" : ""} ${q.ready ? "" : "disabled"}> ${esc(q.label)}${q.model ? ` <span class="muted">(${q.ready ? `${esc(q.model)}, ${q.stems} stems` : `needs ${esc(q.model)}`})</span>` : ""}</label>`).join(" ");
    const QUEUE = SC.queue, free = SC.free != null ? `; ${mega(SC.free)} free on the drive` : "";
    const body = `Each track's stems, made once and kept, losslessly: loop parts and exports use them, and later stem files.
      ${SC.tracks ? `<b>${plural(SC.tracks, "track")}</b>, ${mega(SC.bytes)}` : "Empty"} of ${mega(SC.limit_gb * 1e9)}${free}. <span class="mono">${esc(SC.folder)}</span>
      ${SC.traktor ? `<div>Traktor's stems in use for <b>${plural(SC.traktor, "track")}</b>, read where they are (nothing copied).</div>` : ""}
      <div style="margin-top:6px">Quality: ${qPick}</div>
      ${ready.length ? "" : `<div>Download SC-Former or SubRoformer (Stems on the GPU, above) first.</div>`}
      <div style="margin-top:6px"><label class="inline small">Keep up to <input type="number" id="su-sc-limit" value="${esc(String(SC.limit_gb))}" min="1" max="100000" step="1" style="width:6em"> GB</label>
        ${simple ? "" : `<label class="inline small" style="margin-left:1.5em" data-tip="On battery, a batch that would take longer asks first">Ask on battery after <input type="number" id="su-sc-batt" value="${esc(String(SC.battery_minutes))}" min="0" max="1440" style="width:4em"> min</label>`}</div>
      ${QUEUE ? `<div><b>Stopped with ${plural(QUEUE.left, "track")} of ${QUEUE.total} left</b> (${esc(QUEUE.quality)}). Resume goes on with them; nothing starts by itself.</div>` : ""}
      ${EXP ? `<div style="margin-top:6px">Exports go to <span class="mono">${esc(EXP.shown)}</span> <button class="mini" id="su-ex-move">Change…</button>${EXP.default_folder ? "" : ` <button class="mini" id="su-ex-reset">Back to Music</button>`}
        ${EXP.last ? `<div class="small">Last export: ${esc(EXP.last.when)}, ${plural(EXP.last.files, "file")}. <button class="mini" id="su-ex-undo" data-tip="Delete its files; a file changed since is kept">Undo it…</button></div>` : ""}</div>` : ""}
      <div id="su-sc-msg" class="small" hidden></div>`;
    return step(SC.tracks ? "done" : "todo", 13, "Stems cache", body,
      (QUEUE ? jb("su-sc-resume", "Resume", true) + jb("su-sc-forget", "Forget them…") : "")
      + jb("su-sc-all", "Make for all scanned tracks…", false, (!q0?.ready || !sc.tracks) && "disabled", "Download a stems model and scan your music first")
      + jb("su-sc-move", "Move folder…") + (SC.tracks ? jb("su-sc-clear", "Clear…") : ""));
  })();
  // a write row: `fields` (checkboxes) fold under Options on Simple; `extra` (its other buttons) stays beside Preview;
  // `more` (the rest of what it does) waits behind an ⓘ, so each row reads in one line
  const info = more => more ? ` <span class="info" tabindex="0" role="note" aria-label="${esc(more)}" data-tip="${esc(more)}">i</span>` : "";
  const w = (id, title, body, extra = "", disabled, fields = "", more = "") => `<div class="step"><div class="ic">→</div><div><div class="st">${title}</div><div class="small muted">${body}${info(more)}</div></div>
    <div class="act">${act(id, fields, `${extra}<button id="${id}" ${disabled || ""}>Preview…</button>`)}</div></div>`;
  // an undo sits in its section's header, as a small button; what it puts back is its tip
  const undo = (id, label, tip) => `<button class="mini" id="${id}" data-tip="${esc(tip)}">${label}</button>`;
  const noScan = !sc.tracks && "disabled";
  const W = {
    tag: w("wr-tag", "Genre tags in your files", `Writes each track's genre into the file, for Lexicon, other players and the next row.`,
        st.tags.tagged_files ? `<button id="wr-untag">Put original tags back…</button>` : "", noScan,
        `<label class="inline small"><input type="checkbox" id="wr-multi" ${SF.multi ? "checked" : ""}> close runner-up genres too ("Acid Trance; Hard Trance")</label>`,
        `Not needed if you only want genres in ${APP}: tick "only in ${APP}" on the next row instead.`),
    copy: dj.other_found ? w("wr-copy", `Copy ${OTHER} into ${APP}`, `Tracks, genres, colours, hot cues, playlists and samples ${APP} lacks.`,
        "", !LIB && "disabled", "",
        `${OTHER}'s genres and colours win where it has one; empty ones never erase. Hot cues go into free slots${dj.app === "rekordbox" ? ", Traktor's beat grids if you tick them" : ""}. Its playlists land in a "From ${OTHER} (Track Analyzer)" folder. Recordings are never copied. A preview comes first: tick which steps to write. One undo for all of it, separate from the sync's.`) : "",
    traktor: w("wr-traktor", `Genres, colours and ${LISTS} in ${APP}`, `Genre tags, colours for uncoloured tracks, and a "Genres (Track Analyzer)" folder of ${LISTS}.`,
        "", (noScan || !LIB) && "disabled",
        `<label class="inline small"><input type="checkbox" id="wr-colours" ${SF.colours ? "checked" : ""}> colours too</label>
         <label class="inline small" data-tip="The analyzer's genres go straight into ${APP}; your files keep their own genre tags. ${APP} may put a file's own genre back when it re-reads that file's tags (after another program changes the file); writing again fixes it."><input type="checkbox" id="wr-only-traktor" ${SF.onlyTraktor ? "checked" : ""}> only in ${APP} (leave my files' tags as they are)</label>`,
        "Colours you set are never changed."),
    hype: w("wr-hype", `Hype in ${APP}'s Comment`, `Adds "Hype 07" after anything already in Comment, so you can sort and search by it.`,
        `<button id="wr-hype-rm" ${LIB ? "" : "disabled"}>Take it out…</button>`, (!sc.hype || !LIB) && "disabled", "",
        dj.app === "rekordbox" ? "" : "An old Hype in Comment 2 is moved."),
    capply: cm.model || cm.starter ? w("wr-capply", "Colour new tracks", `Scans tracks that are new in ${APP} and colours the uncoloured ones${cm.model ? "" : " (from the starter scale)"}.`, "", !LIB && "disabled", "",
        "Colours you set are never changed.") : "",
    recolour: cm.model ? w("wr-recolour", "Recolour clear disagreements", "The few tracks whose colour clearly disagrees with how they sound.", "", !LIB && "disabled", "",
        "Gap 2.5+ colours, confidence 75%+; the Colours tab lists them. Tracks you keep always are skipped.") : "",
    stems: st.stems ? `<div class="step"><div class="ic">→</div><div><div class="st">Stem links in ${APP}</div><div class="small muted">Finds stems ${APP} lost track of and links them back, with a tick for each.${info(`After a file's tags change, its stem stays in the folder under the old name. Stem files are renamed, never deleted, unless you send ones no track uses to the Trash. It also makes stems for tracks without any, in ${APP}'s own place for them.`)}</div></div>
      <div class="act"><button id="wr-stems">Check and repair…</button></div></div>` : "",
    syncUndo: st.sync_undo ? undo("wr-sync-undo", "Undo the last sync…", "Puts back every step of the last sync at once.") : "",
    copyUndo: st.copy_undo ? undo("wr-copy-undo", "Undo the last copy…", `Puts back every step of the last copy from ${OTHER} at once.`) : "",
    stemsUndo: !st.stems?.undo ? "" : st.stems.undo_kind === "make"
      ? undo("wr-stems-undo", "Undo the stems made…", `Deletes the stem files it made (one changed since is kept), moves ${APP}'s own back and clears the stems flags it set.`)
      : undo("wr-stems-undo", "Undo the stem repair…", "Gives the stem files their old names back and puts the collection back as it was before."),
    stemsKeep: st.stems?.kept ? undo("wr-stems-keep", "Keep the new stems…", `${st.stems.kept} of ${APP}'s own stem file${st.stems.kept === 1 ? "" : "s"} replaced by ours ${st.stems.kept === 1 ? "waits" : "wait"} in "Stems backup" in case you undo. Keeping the new stems deletes ${st.stems.kept === 1 ? "it" : "them"}.`) : "",
    undo: st.traktor_backup ? undo("wr-undo", "Undo the last change…", `Puts ${APPLIB} back as it was before the last write. Last backup: ${st.traktor_backup}`) : "",
  };
  // the old backups: in sight until the choice is made, if there are any to delete; then a row of the Backups section
  const bk = st.backups, bkAsk = bk && bk.keep == null && bk.spare > 0;
  const bkRow = !bk || (bk.keep == null && !bk.spare) ? ""
    : `<div class="step"><div class="ic">${bkAsk ? "○" : "✓"}</div><div><div class="st">Old backups of ${APPLIB}</div><div class="small muted">${bkAsk
        ? `${plural(bk.count, "backup")} from the analyzer ${bk.count === 1 ? "takes" : "take"} ${mega(bk.bytes)} in Traktor's folder. Undo only needs the newest. Choose how many to keep: nothing is deleted until you do.`
        : `${bk.keep === "all" ? "Keeps all of them." : `Keeps the newest ${bk.keep} of each kind; every write deletes older ones.`}`}</div></div>
      <div class="act"><button id="wr-backups">${bkAsk ? "Tidy up…" : "Change…"}</button></div></div>`;
  // a section: a small heading, where it stands, its undo buttons on the right; left out when it has nothing
  const sec = (title, state, tail, rows) => !rows && !tail ? "" : `<div class="wsec"><div class="wsec-h"><h4>${title}</h4>${state ? `<span class="small muted">${state}</span>` : ""}${tail ? `<span class="tail">${tail}</span>` : ""}</div>${rows ? `<div class="steps">${rows}</div>` : ""}</div>`;
  // Sync everything on top, with what it covers: most of the sections below are its parts, one at a time
  const syncBox = `<div class="wsync"><div><div class="ws-t">Sync everything into ${APP}</div>
      <div class="small muted">Everything below in one go. A preview comes first: tick which steps to write. One undo for all of it.${info(`Steps with nothing to transfer are listed, not written. Approved cues deleted in ${APP} since are put back.`)}</div>
      <div class="ws-chips">${["New and moved tracks", "Genres", "Colours", "Hype", "Approved cues", "Grid fixes", "Crates", "Loop samples", "Stems as DJ tools"].map(c => `<span class="chip">${c}</span>`).join("")}</div></div>
    <div class="act">${W.syncUndo}<button id="wr-sync" class="primary" ${(noScan || !LIB) ? "disabled" : ""}>Preview…</button></div></div>`;
  const backups = sec("Backups", bk?.count ? `${plural(bk.count, "backup")}, ${mega(bk.bytes)}` : "", W.undo, bkRow);
  const sections = sec("Genres", st.tags.tagged_files ? `${plural(st.tags.tagged_files, "file")} tagged, original tags saved` : "", "", W.tag + W.traktor)
    + sec("Colours", cm.model ? "Your own colour scale" : cm.starter ? "The starter scale" : "", "", W.capply + W.recolour)
    + sec("Hype", sc.hype ? `${plural(sc.hype, "track")} with a hype score` : "", "", W.hype)
    + sec("Stems", "", W.stemsUndo + W.stemsKeep, W.stems)
    + sec(`From ${OTHER}`, "", W.copyUndo, W.copy);
  // Simple: Sync everything (and the backups question, while it's open) in sight; the sections under "More ways to write", named in its line
  const moreWrites = html => {
    const names = [...html.matchAll(/<div class="st">(.*?)<\/div>/g)].map(m => m[1]);
    return !names.length ? "" : `<details class="fold" data-more="setup-writes" ${FOLDS.has("setup-writes") ? "open" : ""}><summary><span class="nowrap">More ways to write</span> <span class="hint">${names.join(" · ")}</span></summary>${html}</details>`;
  };
  const writes = simple ? `${syncBox}${bkAsk ? backups : ""}${moreWrites(sections + (bkAsk ? "" : backups))}` : syncBox + sections + backups;
  const intoApp = `<div class="card"><h3>Into your files and ${APP}</h3>
      <div class="note" style="margin:0 0 6px">Every change shows a preview first and nothing is written until you press Write. ${APPLIB} is backed up before each write, and you can undo it.</div>
      ${untested && dj.app !== "rekordbox" ? `<div class="note" style="margin:8px 0">${untested}</div>` : ""}
      <div id="app-open-warn" class="err" style="margin:8px 0" ${st.traktor_running ? "" : "hidden"}>${APP} is open. Previews work, but quit ${APP} before writing to it: it saves its collection when it quits and would undo the changes.</div>
      ${writes}</div>`;
  const learnExtra = `<div class="card"><h3>Learn from your own work <span class="dim small">(optional)</span></h3><div class="steps">${colourStep}${cueStep}${genreStep}</div></div>
    <div class="card"><h3>Extra tools <span class="dim small">(optional)</span></h3><div class="steps">
      ${tool(8, "ffmpeg", "Plays loops and saves samples in a track's panel, keeps MP3 timing exact, and cuts mix clips.")}
      ${tool(9, "rubberband", "Time-stretches tracks for the tempo view.")}${tempoStep}${gridStep}${gpuStep}${cacheStep}</div></div>`;
  const changes = `<div class="card" id="changes" hidden></div>`;
  const f = main.contains(document.activeElement) ? document.activeElement : null, had = f?.id && { id: f.id, from: f.selectionStart, to: f.selectionEnd };  // a redraw in place keeps the focus
  main.innerHTML = `<div class="page-head"><div><h2>Setup</h2><div class="muted">From a fresh install to everything in ${APP}. Each button runs the same command as in a terminal (shown as it runs), in the background: you can use the other tabs meanwhile.</div></div></div>
    <div id="jobpanel"></div>
    <div id="updatecard"></div>
    <div id="su-learn"></div>
    <div class="card"><h3>Get started</h3>${setupReady(st) ? "" : `<div class="small" style="margin-bottom:8px">${WHYDOT}<b>Not set up yet:</b> ${[!st.models.ready && "download the analysis models", !st.scan.tracks && "scan your music"].filter(Boolean).join(", then ")}.</div>`}<div class="steps">${models}${libStep}${scanStep}${hypeStep}</div>${st.next_step?.hidden && NEXT.plan(st, true) ? `<div class="note"><button class="linkish" id="su-strip">Show the next step at the top of the other tabs</button> (you hid it)</div>` : ""}</div>
    ${simple ? intoApp + changes + details("setup", ["Learn from your own work", "Extra tools"], learnExtra, "More") : learnExtra + intoApp + changes}
    <div class="note">Data folder: <span class="mono" style="overflow-wrap:anywhere">${esc(st.home)}</span> <button class="mini" id="su-quit" title="Stops the analyzer: the page stops answering until you start it again">Quit the analyzer</button></div>`;
  const on = (id, fn) => { const el = $("#" + id); if (el) el.onclick = fn; };
  on("su-quit", quitApp);
  if (setupReady(st)) retrainBars($("#su-learn"), learnKinds(st), {}, 1, st);
  const changesShown = recentChanges();
  const go = runJob;
  const bindVal = (id, key, prop = "value") => { const el = $("#" + id); if (el) el.addEventListener("input", () => { SF[key] = el[prop]; }); };
  bindVal("su-nml-path", "nmlPath"); bindVal("su-rb-path", "rbPath"); bindVal("su-folder", "folder"); bindVal("su-bpm", "bpm"); bindVal("su-nomaest", "noMaest", "checked"); bindVal("wr-multi", "multi", "checked");
  bindVal("wr-colours", "colours", "checked"); bindVal("wr-only-traktor", "onlyTraktor", "checked"); bindVal("su-scan-grids", "scanGrids", "checked");
  const nml = async (body, btn) => {
    const msg = $("#su-nml-msg"), label = btn?.textContent;
    msg.hidden = true;
    if (btn) { btn.disabled = true; if (body.browse) btn.textContent = "Waiting for the file dialog…"; }
    try { const r = await postJSON("/api/traktor/collection", body); if (!r.cancelled) await djChanged(); }
    catch (e) { msg.hidden = false; msg.className = "small err"; msg.textContent = e.message; }
    finally { if (btn && document.contains(btn)) { btn.disabled = false; btn.textContent = label; } }
  };
  on("su-nml-change", () => { SF.nmlPick = true; $("#su-nml-pick").style.display = "contents"; $("#su-nml-change").style.display = "none"; ($("#su-nml-browse") || $("#su-nml-path")).focus(); });
  on("su-nml-browse", e => nml({ browse: true }, e.currentTarget));
  on("su-nml-use", e => { const p = $("#su-nml-path").value.trim(); p ? nml({ path: p }, e.currentTarget) : $("#su-nml-path").focus(); });
  $("#su-nml-path")?.addEventListener("keydown", e => { if (e.key === "Enter") $("#su-nml-use").click(); });
  on("su-nml-auto", e => nml({ auto: true }, e.currentTarget));
  const rbDb = async (body, btn) => {
    const msg = $("#su-nml-msg"), label = btn?.textContent;
    msg.hidden = true;
    if (btn) { btn.disabled = true; if (body.browse) btn.textContent = "Waiting for the file dialog…"; }
    try { const r = await postJSON("/api/rekordbox/database", body); if (!r.cancelled) await djChanged(); }
    catch (e) { msg.hidden = false; msg.className = "small err"; msg.textContent = e.message; }
    finally { if (btn && document.contains(btn)) { btn.disabled = false; btn.textContent = label; } }
  };
  document.querySelectorAll('input[name="su-app"]').forEach(r => r.onchange = async () => {
    try { await postJSON("/api/dj-app", { app: r.value }); }
    catch (e) { const was = document.querySelector(`input[name="su-app"][value="${dj.app}"]`); if (was) was.checked = true;  // didn't change
      const msg = $("#su-nml-msg"); msg.hidden = false; msg.className = "small err"; msg.textContent = e.message; return; }
    await djChanged(true);
  });
  on("su-rb-change", () => { SF.rbPick = true; $("#su-rb-pick").style.display = "contents"; $("#su-rb-change").style.display = "none"; ($("#su-rb-browse") || $("#su-rb-path")).focus(); });
  on("su-rb-browse", e => rbDb({ browse: true }, e.currentTarget));
  on("su-rb-use", e => { const p = $("#su-rb-path").value.trim(); p ? rbDb({ path: p }, e.currentTarget) : $("#su-rb-path").focus(); });
  $("#su-rb-path")?.addEventListener("keydown", e => { if (e.key === "Enter") $("#su-rb-use").click(); });
  on("su-rb-auto", e => rbDb({ auto: true }, e.currentTarget));
  on("su-nml-newer", e => nml({ path: tk.newer }, e.currentTarget));
  on("su-setup", DO.models);
  on("su-strip", () => hideNextStep(false));
  on("su-maest", () => go("setup", {}));
  on("su-scan-tk", DO.scan);
  on("su-scan-dir", () => SF.folder.trim() ? go("scan", { folders: [SF.folder.trim()], ...scanOpts() }) : $("#su-folder").focus());
  on("su-hype", () => go("hype"));
  on("su-colours", DO.colours);
  on("su-cues", DO.cues);
  on("su-cues-scan", () => go("cues_scan"));
  const swMsg = (id, text) => { const m = $(`#${id}-msg`); if (m) { m.hidden = !text; m.textContent = text || ""; } };
  document.querySelectorAll("#su-cmode button[data-mode]").forEach(b => b.onclick = () => {
    if (!b.classList.contains("on")) go("colors_switch", { mode: b.dataset.mode });  // recolours: a job, with progress
  });
  document.querySelectorAll("#su-qmode button[data-mode]").forEach(b => b.onclick = async () => {
    if (b.classList.contains("on")) return;
    b.disabled = true; swMsg("su-qmode", "");
    try { await postJSON("/api/cues/use", { mode: b.dataset.mode }); S.tracks = {}; SETUP = null; route(); }
    catch (err) { b.disabled = false; swMsg("su-qmode", err.message); }
  });
  document.querySelectorAll("#su-bmode button[data-mode]").forEach(b => b.onclick = async () => {
    if (b.classList.contains("on")) return;
    b.disabled = true; swMsg("su-bmode", "");
    try { await postJSON("/api/bpm/use", { mode: b.dataset.mode }); S.tracks = {}; SETUP = null; route(); }
    catch (err) { b.disabled = false; swMsg("su-bmode", err.message); }
  });
  const gmsg = (text, bad) => { const m = $("#su-gmsg"); if (!m) return; m.hidden = !text; m.className = `small${bad ? " err" : ""}`; m.textContent = text || ""; };
  const gBox = async () => {
    const box = $("#su-gsrcbox"); if (!box) return;
    if (SF.gsrc.startsWith("folder")) {
      box.innerHTML = SF.gsrc === "folder" ? gFolder : gFolder.replace("folder: one subfolder per genre", "folder of tracks: each file's genre tag is its genre");
      bindVal("su-gfolder", "gfolder");
      on("su-gbrowse", async e => {
        const btn = e.currentTarget, label = btn.textContent;
        btn.disabled = true; btn.textContent = "Waiting for the folder dialog…"; gmsg("");
        try { const r = await postJSON("/api/genres/browse", {}); if (r.path) { SF.gfolder = r.path; $("#su-gfolder").value = r.path; } }
        catch (err) { gmsg(err.message, true); }
        finally { if (document.contains(btn)) { btn.disabled = false; btn.textContent = label; } }
      });
      return;
    }
    const src = SF.gsrc;
    if (!G_TRAKTOR) {
      box.innerHTML = `<span class="small muted">Reading ${DJ() === "Rekordbox" ? "Rekordbox's library" : "Traktor's collection"}…</span>`;
      try { G_TRAKTOR = await api("genres/traktor"); } catch (err) { box.innerHTML = ""; gmsg(err.message, true); return; }
      if (!document.contains(box) || SF.gsrc !== src) return;  // another source was picked meanwhile
    }
    const T = G_TRAKTOR, few = n => n < T.min_each ? ` <span class="dim">· under ${T.min_each}</span>` : "";
    const again = `<button id="su-greread" class="mini" title="Read ${DJ() === "Rekordbox" ? "Rekordbox's library" : "Traktor's collection"} again (after changing it in ${DJ()} and saving)">↻</button>`;
    // a tick list (playlists or genres): rows {key, label, tracks, note}, the ticked keys kept in SF[keyOf]
    const ticks = (rows, keyOf, intro) => {
      const ticked = new Set(SF[keyOf]);
      box.innerHTML = `<div style="flex-basis:100%"><div class="small">${intro} ${again}</div>
        <div class="table-wrap" style="max-height:220px;overflow:auto;margin-top:4px">${rows.map(r => `<label class="inline" style="display:block"><input type="checkbox" data-tk="${esc(r.key)}" ${ticked.has(r.key) ? "checked" : ""}>
          ${esc(r.label)} <span class="dim">${r.tracks}</span>${few(r.tracks)}${r.note ? ` <span class="dim">· ${r.note}</span>` : ""}</label>`).join("")}</div></div>`;
      box.querySelectorAll("input[data-tk]").forEach(cb => cb.onchange = () => {
        SF[keyOf] = [...box.querySelectorAll("input[data-tk]:checked")].map(x => x.dataset.tk);
      });
    };
    if (SF.gsrc === "traktor_playlists") {
      if (!T.playlists.length) box.innerHTML = `<div class="small">No playlists with tracks in ${DJ() === "Rekordbox" ? "Rekordbox's library" : "Traktor's collection"} yet. ${again}</div>`;
      else ticks(T.playlists.map(p => ({ key: p.path, label: p.path, tracks: p.tracks })), "gpl",
        "Tick at least two playlists: each one is a genre, named after the playlist (like <b>Hyperpop</b>). A track in two of them is left out.");
    } else if (T.tempo_view_loaded) {
      box.innerHTML = `<div class="small"><b>A tempo view is loaded in ${DJ()}</b>, so its Genre field holds the view's genres. Switch it back to normal first: <b>Switch ${DJ()} back…</b> under Tempo view, below.</div>`;
    } else if (!T.genres.length) {
      box.innerHTML = `<div class="small">No genres in ${DJ()}'s Genre field yet. ${again}</div>`;
    } else {
      ticks(T.genres.map(g => ({ key: g.genre, label: g.genre, tracks: g.tracks, note: g.built_in ? "built-in name" : "" })), "ggenres",
        `Tick at least two genres. Tracks with several genres in the field${T.multi ? ` (${T.multi})` : ""} are left out. Genres with a built-in name may have been written by this app, not by you.`);
    }
    on("su-greread", () => { G_TRAKTOR = null; gBox(); });
  };
  document.querySelectorAll("#su-gsrc button[data-gsrc]").forEach(b => b.onclick = () => {
    SF.gsrc = b.dataset.gsrc; gmsg("");
    document.querySelectorAll("#su-gsrc button").forEach(x => x.classList.toggle("on", x === b));
    gBox();
  });
  gBox();
  on("su-gtrain", () => {
    if (!SF.gsrc.startsWith("folder")) {
      if (!G_TRAKTOR) return gBox();  // not read yet: nothing is listed to tick
      const pl = SF.gsrc === "traktor_playlists", picked = gPicked(pl ? "gpl" : "ggenres");
      return picked.length >= 2 ? go("genres_train", pl ? { playlists: picked } : { genres: picked }) : gmsg(`Tick at least two ${pl ? "playlists" : "genres"} first.`, true);
    }
    const f = ($("#su-gfolder")?.value || "").trim(); f ? go("genres_train", { folder: f, ...(SF.gsrc === "folder_tags" ? { by_tag: true } : {}) }) : $("#su-gfolder")?.focus();
  });
  const gSwitch = async (mode, btn) => {
    btn.disabled = true; gmsg("");
    try { await postJSON("/api/genres/use", { mode }); S.tracks = {}; SETUP = null; route(); }
    catch (err) { btn.disabled = false; gmsg(err.message, true); }
  };
  // Starter switches straight back; Both / Mine only show what would change first, then switch on a click
  let gAsked = null;  // the mode clicked last: an older preview answer doesn't draw
  document.querySelectorAll("#su-gmode button[data-gmode]").forEach(b => b.onclick = async () => {
    const mode = b.dataset.gmode, box = $("#su-gprev");
    gAsked = mode;
    if (mode === GN.mode) { box.innerHTML = ""; return; }
    if (mode === "starter") return gSwitch("starter", b);
    b.disabled = true; gmsg(""); box.innerHTML = `<div class="small muted">Loading…</div>`;
    try {
      const p = await api(`genres/preview?mode=${mode}`);
      if (gAsked !== mode || !document.contains(box)) return;
      const by = Object.entries(p.by_genre).map(([g, n]) => `${esc(g)} ${n}`).join(", ");
      const rest = mode === "both" ? "Every other track keeps its built-in genre"
        : "<b>Every track gets one of your genres</b>, also tracks that sound like none of them (best when your genres cover all your music)";
      box.innerHTML = `<div class="small" style="margin-top:8px"><b>${G_MODES[mode]}: ${plural(p.changes, "track")} would change</b>${by ? ` (${by})` : ""}${p.same ? `; ${p.same} already show that genre` : ""}. ${rest}, and genres you set by hand stay.</div>
        ${p.tracks.length ? `<div class="table-wrap" style="max-height:320px;overflow:auto;margin-top:6px"><table class="small"><thead><tr><th>Track</th><th>Now</th><th>Would be</th><th>Sure</th></tr></thead><tbody>
          ${p.tracks.map(t => `<tr><td>${esc(t.artist && t.title ? `${t.artist} – ${t.title}` : t.filename)}</td><td>${esc(t.genre || "–")}</td><td><b>${esc(t.would_be)}</b></td><td>${pc(t.confidence)}</td></tr>`).join("")}
          </tbody></table></div>${p.changes > p.tracks.length ? `<div class="small muted">The first ${p.tracks.length} shown.</div>` : ""}` : ""}
        <div style="margin-top:8px"><button id="su-guse" class="primary" ${jobRunning() ? "disabled" : ""}>Switch to ${G_MODES[mode]}</button></div>`;
      $("#su-guse").onclick = ev => gSwitch(mode, ev.currentTarget);
    } catch (err) { if (gAsked === mode) { box.innerHTML = ""; gmsg(err.message, true); } }
    finally { if (document.contains(b)) b.disabled = false; }
  });
  on("su-grids", () => go("grids_check"));
  on("su-install-ffmpeg", () => go("install", { tool: "ffmpeg" }));
  on("su-install-rubberband", () => go("install", { tool: "rubberband" }));
  on("su-gpu-plugin", () => go("install", { tool: "webgpu" }));
  on("su-gpu-check", () => go("gpu_check", {}));
  (st.gpu?.models || []).forEach(m => on(`su-gpu-dl-${m.key}`, () => go("gpu_download", { model: m.key })));
  on("su-own-add", () => ownModelDialog(st.gpu.own));
  on("su-own-dl", () => {
    const O = st.gpu.own;
    if (confirm(`Download ${O.name}?\n\n${mega(O.ckpt_size)} from ${O.source}, its uploader's page on Hugging Face. The model comes with no licence: it's for your own use.\n\nThe app checks it's the exact file, builds the model from it (${mega(O.bytes)} on disk), then deletes the download.`)) go("gpu_download", { model: O.key });
  });
  on("su-own-check", () => {
    const O = st.gpu.own;
    const what = `This makes sure ${O.name}'s stems come out the same on the GPU as on the CPU (a short test sound on each), so Best+ uses the GPU only when they're right, and times it for Make stems' estimates. Nothing in your library changes.`;
    // it compares the GPU with the CPU again even when that was done before (a GPU that failed then is tried again), so
    // it always asks; only with the CPU chosen is there nothing to compare, and it opens in seconds
    const again = "It compares them again even if it was checked before, so a GPU that failed then is tried again.";
    if (st.gpu.choice === "cpu" || confirm(O.coreml_mb
      ? `Check ${O.name} on this Mac?\n\n${what} ${again}\n\nComparing takes about 30 s and up to 8 GB of memory. The first time, macOS also compiles it for the GPU: about 4 minutes, up to 11 GB of memory, and ${mega(O.coreml_mb * 1e6)} on disk.`
      : `Check ${O.name} on this computer?\n\n${what} ${again}\n\nComparing the GPU with the CPU takes up to 11 GB of memory, and a minute or more.`)) go("own_check", {});
  });
  on("su-own-remove", () => {
    const O = st.gpu.own;
    if (confirm(`Remove ${O.name}?\n\nThis deletes the model the app made from your file (${mega(O.bytes)})${O.coreml_mb ? " and its compiled copy" : ""}. Your own file isn't touched. To use the model again, add the file again.`)) go("own_remove", {});
  });
  // the stems cache's choices: saved as they change; a lower limit than what it holds asks first
  const SCn = st.stems_cache, scMsg = t => { const m = $("#su-sc-msg"); if (m) { m.textContent = t; m.hidden = !t; } };
  const scSave = async body => { try { const r = await postJSON("/api/stems/settings", body); getSetup(true).then(route); if (r.removed) toast(`${plural(r.removed, "track")}' stems deleted to fit the limit.`); } catch (e) { scMsg(e.message); } };
  main.querySelectorAll('input[name="su-sq"]').forEach(r => r.onchange = () => scSave({ quality: r.value }));
  const lim = $("#su-sc-limit");
  if (lim) lim.onchange = () => {
    const v = +lim.value;
    if (!(v >= 1)) return scMsg("The limit is 1 GB or more.");
    if (v * 1e9 < SCn.bytes && !confirm(`The cache holds ${mega(SCn.bytes)}. Keep up to ${v} GB?\n\nThe least recently used tracks' stems are deleted now to fit; they're made again when asked for.`)) { lim.value = SCn.limit_gb; return; }
    scSave({ limit_gb: v });
  };
  const batt = $("#su-sc-batt");
  if (batt) batt.onchange = () => scSave({ battery_minutes: +batt.value });
  on("su-sc-resume", () => stemsGo("stems_resume", {}));
  on("su-sc-forget", () => { if (confirm(`Forget the ${plural(SCn.queue.left, "track")} left? Their stems aren't made; the ones made stay.`)) go("stems_forget", {}); });
  on("su-sc-all", () => makeStemsDialog({ all: true }, sc.tracks));
  on("su-sc-clear", () => { if (confirm(`Delete every track's stems (${mega(SCn.bytes)})?\n\nThey're made again when asked for.`)) go("stems_clear", {}); });
  on("su-ex-move", async () => {
    let r; try { r = await postJSON("/api/stems/pick-folder", { for: "exports" }); } catch (e) { return scMsg(e.message); }
    if (!r.cancelled) scSave({ export_folder: r.path });
  });
  on("su-ex-reset", () => scSave({ export_folder: "" }));
  on("su-ex-undo", () => { const L = st.stems_exports.last; if (confirm(`Delete the ${plural(L.files, "file")} exported ${L.when} into ${L.folder}?\n\nA file changed since is kept.`)) go("stems_export_undo", {}); });
  on("su-sc-move", async () => {
    let r; try { r = await postJSON("/api/stems/pick-folder", {}); } catch (e) { return scMsg(e.message); }
    if (r.cancelled) return;
    if (confirm(`Move the stems cache (${mega(SCn.bytes)}) to ${r.path}?\n\nAn empty folder, e.g. on another drive. The stems go with it.`)) go("stems_folder", { path: r.path });
  });
  on("su-gpu-clear", () => {
    const C = st.gpu.caches;
    if (confirm(`Delete the compiled models (${mega(C.ours + C.macos)})?\n\nThe next stems made compile each model again: about 35-50 s, once.`)) go("gpu_clear", {});
  });
  main.querySelectorAll('input[name="su-gpu"]').forEach(r => r.onchange = async () => {
    const msg = $("#su-gpu-msg");
    try { await postJSON("/api/gpu/device", { device: r.value }); getSetup(true).then(route); }
    catch (e) { msg.hidden = false; msg.textContent = forPage(e.message); }
  });
  $("#su-bpm")?.addEventListener("input", e => {  // the button follows the BPM typed: a new view or new tracks for a scanned one
    const btn = $("#su-tempo"), have = T.views.includes(+e.target.value);
    if (!btn || btn.disabled) return;
    btn.textContent = tempoBtn(have, +e.target.value || "…"); btn.classList.toggle("primary", !have);
  });
  on("su-tempo", () => go("tempo_scan", { bpm: +($("#su-bpm").value || 145) }));
  // Lexicon has its own buttons: with the view already in the DJ app, only Lexicon is switched (it takes that view)
  on("su-load", () => writeDialog("tempo_load", { bpm: +($("#su-bpm").value || 145) }));
  on("su-load-lex", () => writeDialog("tempo_load", { bpm: +(st.tempo.loaded || $("#su-bpm").value || 145), lexicon: true }));
  on("su-native", () => writeDialog("tempo_native", {}));
  on("su-native-lex", () => writeDialog("tempo_native", { lexicon: true }));
  on("wr-tag", () => writeDialog("tag", { multi: SF.multi }));
  on("wr-untag", () => writeDialog("untag"));
  on("wr-traktor", () => writeDialog("traktor", { colours: SF.colours, only_traktor: SF.onlyTraktor }));
  for (const id of ["wr-hype", "su-hype-write"]) on(id, () => writeDialog("hype_traktor"));
  on("wr-hype-rm", () => writeDialog("hype_remove"));
  on("wr-capply", () => writeDialog("colors_apply"));
  on("wr-recolour", () => writeDialog("colors_recolour"));
  on("wr-undo", () => writeDialog("traktor_undo"));
  on("wr-backups", () => backupsDialog(st.backups));
  on("wr-stems", stemsDialog);
  on("wr-stems-undo", () => writeDialog("stems_undo", {}, () => getSetup(true).then(route)));
  on("wr-stems-keep", () => writeDialog("tk_stems_keep", {}, () => getSetup(true).then(route)));
  on("wr-sync", DO.sync);
  on("wr-sync-undo", () => writeDialog("sync_undo", {}, () => getSetup(true).then(route)));
  on("wr-copy", () => writeDialog("copy", {}, () => getSetup(true).then(route)));
  on("wr-copy-undo", () => writeDialog("copy_undo", {}, () => getSetup(true).then(route)));
  // another tab's link to a row (#setup/tempo): open the folds around it and show it, once (the address drops the row)
  const row = SETUP_AT[at] && $("#" + SETUP_AT[at])?.closest(".step");
  if (at === "changes") history.replaceState(null, "", "#setup");  // the end toast's "See what changed"
  if (row) {
    for (let d = row.closest("details"); d; d = d.parentElement.closest("details")) d.open = true;
    history.replaceState(null, "", "#setup");
  }
  Promise.all([updateCard(), changesShown]).then(() => { if (at === "changes") $("#changes")?.scrollIntoView({ block: "start" }); if (row?.isConnected) { row.scrollIntoView({ block: "center" }); $("#" + SETUP_FLASH[at])?.classList.add("jump"); } });  // once the card above it has its height
  jobPanel();
  const back = had && document.getElementById(had.id);
  if (back && !back.disabled) { back.focus({ preventScroll: true }); if (had.from != null) back.setSelectionRange(had.from, had.to); }
}
// What takes a log from `was` to `now` (lines cut off its start, others added at its end): [characters to cut, text to add].
// null: another log
function logEdit(was, now) {
  for (let cut = 0; cut < was.length;) {
    if (now.startsWith(was.slice(cut))) return [cut, now.slice(was.length - cut)];
    const nl = was.indexOf("\n", cut);
    if (nl < 0) break;
    cut = nl + 1;
  }
  return null;
}
// The running (or last) job on the Setup page: progress, live log, result.
let STOP_ERR = null;  // why the last Stop failed: {id, text}, kept across the panel's redraws
function jobPanel() {
  const box = $("#jobpanel"), j = JOB.job;
  if (!box || S.page !== "setup") return;
  const shown = j && !(j.dry_run && !j.running) && JOB.hidden !== j.id, key = shown ? String(j.id) : "none";
  // drawn anew for another job only: a poll changes just the parts that differ, so Stop keeps its focus and the log what's selected
  if (box.dataset.job !== key) {
    box.dataset.job = key;
    box.innerHTML = `<div data-jp="start"></div>${shown ? `<div class="card" style="margin-bottom:16px"><div class="filters" style="margin-bottom:8px"><h3 style="margin:0" data-jp="label"></h3><div class="spacer"></div><span data-jp="button" style="display:contents"></span><span data-jp="stoperr" style="display:contents"></span></div>
      <div class="mono small dim" style="margin-bottom:8px">${esc(j.command)}</div><div data-jp="status"></div><div data-jp="note"></div><pre class="log"></pre></div>` : ""}`;
  }
  const put = (part, html, wire) => {
    const el = box.querySelector(`[data-jp="${part}"]`);
    if (el.drawn === html) return;
    el.drawn = html; el.innerHTML = html; wire?.(el);
  };
  put("start", JOB.startErr && `<div class="err" style="margin-bottom:16px">${esc(JOB.startErr)} <button style="margin-left:8px" id="jp-starterr">Hide</button></div>`,
    el => { const x = el.querySelector("button"); if (x) x.onclick = () => { JOB.startErr = ""; jobPanel(); }; });
  if (!shown) return;
  put("label", `${esc(j.label)}${j.dry_run ? " (preview)" : ""}`);
  put("button", !j.running ? `<button id="jp-x">Hide</button>` : `<button id="jp-stop" ${j.stopping ? "disabled" : ""}>${j.stopping ? "Stopping…" : "Stop"}</button>`, el => {
    const btn = el.querySelector("button");
    btn.onclick = btn.id === "jp-x" ? () => { JOB.hidden = j.id; JOB.flash = null; jobPanel(); jobBar(); } : () => {
      btn.disabled = true; STOP_ERR = null; jobPanel();
      postJSON("/api/jobs/stop", {}).then(jobPoll, err => { STOP_ERR = { id: j.id, text: forPage(err.message) }; btn.disabled = false; if (btn.isConnected) btn.focus(); jobPanel(); });
    };
  });
  put("stoperr", j.running && STOP_ERR?.id === j.id ? `<span class="small err">${esc(STOP_ERR.text)}</span>` : "");
  put("status", j.running ? `${progressBar(j, "100%")}<div class="small muted" style="margin-top:6px">${progressText(j)}${j.live ? ` · <span class="mono">${esc(j.live)}</span>` : ""}</div>`
    : j.error === "Stopped." ? `<div class="muted"><b>Stopped</b> after ${mmss(j.elapsed)}.${jobResumes(j) ? " It carries on where it stopped next time." : ""}</div>`
    : j.error ? `<div class="err">${esc(forPage(j.error))}</div>`
    : `${j.result?.warning ? `<div class="warnbox">${esc(forPage(j.result.warning))}</div>` : ""}<div style="color:var(--good)"><b>✓ Finished</b> in ${mmss(j.elapsed)}.${j.result?.this_run ? ` Analysed ${plural(j.result.this_run.analyzed, "track")}${j.result.this_run.errors ? `, ${j.result.this_run.errors} errors` : ""}.` : ""}</div>
      ${j.result ? `<details style="margin-top:6px"><summary class="small muted" style="cursor:pointer">Everything it reported</summary><div class="tree">${tree(j.result)}</div></details>` : ""}`);
  put("note", j.running ? `<div class="note">Stopping is safe: ${jobResumes(j) ? "it keeps what's done and carries on next time" : "nothing half-made is left, and it starts over next time"}. Closing this page doesn't stop it; stopping the web server does.</div>` : "");
  const pre = box.querySelector("pre.log"), text = JOB.lines.slice(-400).join("\n") || "…", t = pre.firstChild;
  if (t?.data === text) return;
  const atEnd = !t || pre.scrollTop + pre.clientHeight >= pre.scrollHeight - 30, top = pre.scrollTop, e = t && logEdit(t.data, text);
  if (e) { t.appendData(e[1]); if (e[0]) t.deleteData(0, e[0]); } else pre.textContent = text;
  pre.scrollTop = atEnd ? pre.scrollHeight : top;
}
JOB.listeners.add(jobPanel);


// Is the DJ app open? A cheap check every 5 s while the page is visible, so the "quit it first" warning on the Setup
// tab follows the app opening or closing. Writes still check for themselves just before they write.
setInterval(async () => {
  if (document.hidden || !SETUP) return;
  let r; try { r = await api("app-running"); } catch { return; }
  if (r.running === SETUP.traktor_running) return;
  SETUP.traktor_running = r.running;
  for (const id of ["app-open-warn", "su-tk-saves"]) { const w = document.getElementById(id); if (w) w.hidden = !r.running; }  // just these, no redraw
}, 5000);
