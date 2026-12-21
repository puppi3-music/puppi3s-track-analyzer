// ---------- jobs: the CLI's own commands, run by the server one at a time (jobs.py) ----------
const JOB = { job: null, lines: [], since: 0, timer: 0, listeners: new Set(), waiters: [], seenEnd: undefined, flash: null, hidden: null,
  endedId: undefined, failed: [],  // endedId: the last job seen in job.ended; failed: queued mixes that failed meanwhile
  startErr: "" };  // why the last job a button started couldn't (the Setup tab's job panel)
async function jobPoll() {
  clearTimeout(JOB.timer);
  const ran = jobRunning() ? JOB.job : null, waited = new Set(JOB.waiters);  // before asking: an answer can be older than a job started meanwhile
  let d;
  try { d = await api("jobs", { since: JOB.since }); } catch (e) { JOB.timer = setTimeout(jobPoll, 3000); return; }
  const j = d.job;
  // jobs that ended while the page didn't look (a queued mix starts at once): end them as if seen; the first poll replays none
  for (const e of j?.ended || []) {
    if (JOB.endedId !== undefined && e.id > JOB.endedId && e.id !== j.id && JOB.seenEnd !== e.id) {
      JOB.seenEnd = e.id;
      if (e.error && e.error !== "Stopped.") JOB.failed.push(e);
      JOB.waiters = JOB.waiters.filter(w => w.id !== e.id || (w.ok(e), false));
      jobEnded(e);
    }
  }
  if (j) JOB.endedId = Math.max(JOB.endedId ?? 0, ...(j.ended || []).map(e => e.id));
  const known = id => j && (j.id <= id || (j.ended || []).some(e => e.id === id));
  // ids only go up, so an answer about an older job is one from before, not a server that lost this one
  if (ran && JOB.job?.id === ran.id && !known(ran.id)) jobLost(ran, j);
  JOB.waiters = JOB.waiters.filter(w => !waited.has(w) || known(w.id) || (w.ok(lostJob({ id: w.id })), false));
  if (j && JOB.job && JOB.job.id !== j.id && JOB.since) { JOB.since = 0; JOB.job = null; return jobPoll(); }  // a newer job: its log from the start
  if (j) {
    if (!JOB.job || JOB.job.id !== j.id) JOB.lines = [];
    JOB.lines.push(...j.lines);
    if (JOB.lines.length > 3000) JOB.lines.splice(0, JOB.lines.length - 3000);
    JOB.since = j.line_to; JOB.job = j;
    if (!j.running) {
      if (JOB.seenEnd !== j.id) {
        if (JOB.seenEnd !== undefined) jobEnded(j);
        if (j.error && j.error !== "Stopped." && j.queued?.length) JOB.failed.push(j);  // the next one's bar replaces this
        JOB.seenEnd = j.id;
      }
      JOB.waiters = JOB.waiters.filter(w => w.id !== j.id || (w.ok(j), false));
    }
  }
  JOB.listeners.forEach(f => f());
  jobBar();
  if (j && (j.running || j.queued?.length)) JOB.timer = setTimeout(jobPoll, 1000);
}
// A job the server doesn't know: it was started again (or crashed) while the job ran, and how it ended can't be told
const lostJob = j => ({ ...j, running: false, stopping: false, queued: [], error: "Interrupted: the analyzer was started again while this ran. Check what it did, then run it again if it isn't done." });
function jobLost(was, now) {
  const j = JOB.job = lostJob(was);
  JOB.seenEnd = j.id;
  if (now) JOB.failed.push(j); else JOB.since = 0;  // the new server's job has the bar, and jobPoll reads its log from the start
  JOB.waiters = JOB.waiters.filter(w => w.id !== j.id || (w.ok(j), false));
  jobEnded(j);
}
// Start a job; resolves with the finished job (its result, or its error message). begun(id): called when it has started.
async function startJob(action, options = {}, dry_run = false, begun = null) {
  const d = await postJSON("/api/jobs/start", { action, options, dry_run });
  begun?.(d.job.id);
  if (JOB.seenEnd === undefined) JOB.seenEnd = null;
  JOB.flash = null; JOB.failed = []; JOB.startErr = "";
  const done = new Promise(ok => { JOB.waiters.push({ id: d.job.id, ok }); });
  await jobPoll();
  rerenderSetup();  // its buttons wait while a job runs
  return done;
}
const jobRunning = () => !!JOB.job?.running;
// startJob's `begun` for a dialog that closes once its own job runs (the bar at the top shows it from there). Another job of
// the same kind doesn't close it: the dialog says "Busy with…"
function closeOnRun(dlg) {
  let mine = null;
  const look = () => { if (mine != null && JOB.job?.id === mine && JOB.job.running) dlg.close(); };
  JOB.listeners.add(look); dlg.addEventListener("close", () => JOB.listeners.delete(look));
  return id => { mine = id; };
}
// a job a button or the palette starts: one that can't start says why, in the Setup tab's job panel or a toast
const runJob = (action, opts) => startJob(action, opts).catch(e => { const m = forPage(e.message); if ($("#jobpanel")) { JOB.startErr = m; jobPanel(); } else toast(esc(m)); });
// The track list on screen after something changed its tracks: read again and drawn in place (Colours: S.reloadColours)
function reloadList() { if (S.page === "tracks") S.reloadTracks?.(); else if (S.page === "hype") S.reloadHype?.(); else redrawOverview(); }
const redrawList = () => { if (S.page === "tracks") S.redrawTracks?.(); else if (S.page === "hype") S.redrawHype?.(); };  // the same tracks, drawn again
// Reanalyse (the track panel, the selection bar): a scan of just these tracks. Nothing is written to the files or the DJ
// app. One track: the message says what changed instead of the usual end
let AGAIN = null;  // that one track, as it was
async function reanalyse(list) {
  const was = list.length === 1 ? list[0] : null, paths = list.map(t => t.path);
  if (jobRunning()) return toast(`Wait for <b>${esc(JOB.job.label)}</b> to finish first.`);
  AGAIN = was;
  let j; try { j = await startJob("reanalyse", { paths }); } catch (e) { AGAIN = null; return toast(esc(e.message)); }
  AGAIN = null;
  if (j.error) return;  // the job bar says it
  const all = await getTracks("native").catch(() => null), now = was && all?.find(t => t.path === was.path);
  reloadList();
  const open = $("#drawer").dataset.path;
  if (S.lib === "native" && panelOpen() && paths.includes(open) && S.editing !== open) await reopen(open, true);
  if (!was) return;
  const name = `<b>${esc(was.title || was.filename)}</b>`, ran = j.result?.this_run?.analyzed;
  if (!now || !ran) return toast(`${name} wasn't reanalysed.`);
  if (now.error && !now.error.startsWith("tags:")) return toast(`${name} couldn't be analysed: ${esc(now.error)}`);
  const what = HISTORY.changed(was, now);
  toast(`✓ ${name} reanalysed: ${what.length ? esc(what.join(", ")) : "nothing changed"}.`, [], true);
}
// No stems model downloaded yet: a line that says so, with a way to the Setup tab's Download buttons (#setup/stems)
const noModelLine = more => `<div class="small" data-nomodel style="margin-top:6px"><b>No stems model yet.</b> Fast and Best need one: <button class="mini" data-gpu>Go to Stems on the GPU</button>${more || ""}</div>`;
const toGpu = dlg => { const b = dlg.querySelector("[data-gpu]"); if (b) b.onclick = () => { dlg.close(); location.hash = "#setup/stems"; }; };
// how long making stems takes: minutes of audio × the seconds a minute of it takes at this quality (both stems dialogs)
const stemsSecs = (minutes, quality) => minutes * quality.secs_per_minute;
const aboutTime = s => s < 90 ? `${Math.max(5, Math.round(s / 5) * 5)} s` : s < 5400 ? `${Math.round(s / 60)} min` : `${(s / 3600).toFixed(1)} h`;
// How many of the tracks (or of every scanned one) have a stem file in Traktor (its own or NUO Stems'), and the choice
// that uses them, a quality of its own ("traktor": read where they are, lined up, or exported; no model)
async function traktorStems(sel) {
  let TK = { have: 0 };
  try { TK = await postJSON("/api/stems/traktor-stems", sel.all ? { all: true } : { paths: sel.tracks.map(t => t.path) }); } catch (e) { /* none */ }
  return { key: "traktor", label: "Traktor's", ready: TK.have > 0, stems: 4, secs_per_minute: 0.25, have: TK.have, total: TK.total };  // lining up: 1.7 s for an 8-minute MP3 (M1 Pro)
}
const traktorRadio = (TQ, name, checked, n) => `<label class="inline" data-tip="${TQ.ready ? "The stem files Traktor already has for these tracks (made by Traktor or NUO Stems), lined up with each track: no model needed. AAC, so they add up to the track only approximately" : `${n === 1 ? "This track has" : "None of these tracks has"} no stem file in Traktor`}"><input type="radio" name="${name}" value="traktor" ${checked ? "checked" : ""} ${TQ.ready ? "" : "disabled"}> Traktor's <span class="small muted">${!TQ.ready ? "(none)" : n === 1 ? "" : `(${TQ.have} of ${TQ.total} tracks)`}</span></label>`;
// Make stems (stemcache.rs): the Tracks tab's selection, or the Setup tab's "all". The quality (Simple: Fast and Best;
// Full: Best+ too, the overlap and the add-up step) or Traktor's (lined up and read where they are, nothing made or
// copied), what it would take (the
// tracks' minutes at the quality's speed on this computer, and the disk), whether the DJ app is open (stems wait for
// it, track by track, unless made anyway; a copy doesn't wait) and the battery (a long batch on battery is asked about
// first). Tracks with stems already are skipped by the job. From the player's Remake… (sel.now: the quality of the
// stems the track has, "traktor" for Traktor's), only what would take their place there can be picked: the player
// uses Best+, then Best, then Traktor's, then Fast (stemcache.rs for_parts)
const STEM_RANK = { fast: 0, traktor: 1, best: 2, "best+": 3 };
// What the dialog can pick (Q: the qualities shown; TQ: Traktor's): ok(q) when q is ready and would take the place of
// `now`'s, why(q) when not, tk when Traktor's can, first the pick it opens with (the saved quality, unless its model
// has gone or it can't: then the first that can, else Traktor's)
function stemPicks(SC, Q, TQ, now) {
  if (!(now in STEM_RANK)) now = null;  // stems of a model it doesn't rank: as Make stems
  const over = k => now == null || STEM_RANK[k] > STEM_RANK[now], ok = q => q.ready && over(q.key);
  const nowLabel = now === "traktor" ? "Traktor's" : SC.qualities.find(q => q.key === now)?.label || now;
  const why = q => !q.ready ? q.why || "" : q.key === now ? "The stems it has now" : `Wouldn't take their place: ${nowLabel} stems come first in the player`;
  const tk = over("traktor");
  const first = (Q.find(q => q.key === SC.quality && ok(q)) || Q.find(ok) || (TQ.ready && tk ? TQ : null))?.key;
  return { ok, why, tk, first, nowLabel };
}
async function makeStemsDialog(sel, count = 0) {
  if (jobRunning()) return toast(`Wait for <b>${esc(JOB.job.label)}</b> to finish first.`);
  let st; try { st = await getSetup(true); } catch (e) { return toast(esc(e.message)); }
  const SC = st.stems_cache; if (!SC) return toast("Stems need the app's decoder, which this build doesn't have.");
  const simple = SIMPLE(), Q = SC.qualities.filter(q => !simple || q.key !== "best+" || q.ready);
  const tracks = sel.tracks || [], n = sel.all ? count : tracks.length;
  const mins = sel.all ? null : tracks.reduce((a, t) => a + (t.duration_sec || 0), 0) / 60;
  const [running, TQ] = await Promise.all([api("app-running").then(r => r.running).catch(() => false), traktorStems(sel)]);
  const dlg = document.createElement("dialog"); dlg.className = "write"; document.body.append(dlg);
  const now = sel.now in STEM_RANK ? sel.now : null, { ok, why, tk: tkShown, first, nowLabel } = stemPicks(SC, Q, TQ, now);
  const pick = Q.map(q => `<label class="inline" ${ok(q) ? "" : `data-tip="${esc(why(q))}"`}><input type="radio" name="sd-q" value="${esc(q.key)}" ${q.key === first ? "checked" : ""} ${ok(q) ? "" : "disabled"}> ${esc(q.label)}${q.model ? ` <span class="small muted">(${!q.ready ? `needs ${esc(q.model)}` : ok(q) ? `${esc(q.model)}, ${q.stems} stems${q.stems > 4 && DJ() === "Traktor" ? "; 4 in Traktor" : ""}` : q.key === now ? "the stems it has now" : `wouldn't play: ${esc(nowLabel)} come first`})</span>` : ""}</label>`).join(" ");
  dlg.innerHTML = `<h3>${now != null ? "Remake this track's stems" : `Make stems for ${sel.all ? "every scanned track" : plural(n, "track")}`}</h3>
    ${now != null ? `<div class="small muted" style="margin-bottom:6px">It has ${esc(nowLabel)} stems now. New ones take their place in the player, loop parts and exports${now === "traktor" ? "; Traktor keeps its own stem file" : ""}.${first ? "" : " They're the best this app makes for it already."}</div>` : ""}
    <div>Quality: ${pick} ${tkShown ? traktorRadio(TQ, "sd-q", first === "traktor", n) : ""}</div>
    ${Q.some(q => q.ready) ? "" : noModelLine(TQ.ready ? " Traktor's stems work without one." : "")}
    ${simple ? "" : `<div class="small" data-modelopts style="margin-top:6px"><label class="inline" data-tip="Chunks per window: more is slower and a little smoother">Overlap <select data-ov>${[1, 2, 3, 4].map(v => `<option ${v === 2 ? "selected" : ""}>${v}</option>`).join("")}</select></label>
      <label class="inline" data-tip="The stems are made to add up to the track exactly; off keeps them as the model gives them"><input type="checkbox" data-addup checked> add up to the track</label></div>`}
    <div class="small muted" data-est style="margin-top:8px"></div>
    ${running ? `<div class="small" data-running style="margin-top:6px"><b>${esc(DJ())} is open.</b> Stems wait for it to close, track by track, so your set isn't slowed down. <label class="inline"><input type="checkbox" data-anyway> make them now anyway</label></div>` : ""}
    <div class="small" data-batt style="margin-top:6px" hidden></div>
    <div class="filters" style="margin-top:12px"><button class="primary" data-go>Make stems</button><button data-close>Cancel</button><span class="small" data-msg role="status"></span></div>`;
  const q = s => dlg.querySelector(s), go = q("[data-go]"), msg = q("[data-msg]");
  const chosen = () => { const k = q('input[name="sd-q"]:checked')?.value; return k === "traktor" ? TQ : SC.qualities.find(x => x.key === k); };
  dlg.addEventListener("close", () => dlg.remove());
  q("[data-close]").onclick = () => dlg.close();
  const est = () => {
    const c = chosen(), batt = q("[data-batt]"), tk = c?.key === "traktor";
    go.disabled = !c?.ready;
    go.textContent = tk ? "Use Traktor's stems" : "Make stems";
    // Traktor's have no overlap or add-up, and don't wait for the DJ app
    for (const sel of ["[data-modelopts]", "[data-running]"]) { const el = q(sel); if (el) el.hidden = tk; }
    if (!c) { q("[data-est]").textContent = ""; batt.hidden = true; return; }
    const secs = mins == null ? null : stemsSecs(mins, c), disk = mins == null ? null : mins * c.stems * SC.mb_per_stem_minute * 1e6;
    const lacking = tk ? TQ.total - TQ.have : 0;
    q("[data-est]").textContent = tk
      ? "Lines up the stems Traktor already has with each track, and reads them where they are: nothing is copied, no disk used. The player, loop parts and exports use them (before Fast stems; Best and Best+ come first). They're AAC, so they add up to the track only approximately. "
        + (secs == null ? "" : `About ${aboutTime(secs)}. `)
        + (lacking ? `${plural(lacking, "track")} ${lacking === 1 ? "has" : "have"} no stem file in Traktor: skipped (Fast or Best makes theirs). ` : "")
        + "Tracks lined up already are skipped."
      : (secs == null ? "The job says how long it takes before it starts. " : `About ${aboutTime(secs)} and ${mega(disk)} on disk at most. `)
        + `Tracks that have their stems already are skipped. The cache keeps up to ${mega(SC.limit_gb * 1e9)}${SC.free != null ? `; the drive has ${mega(SC.free)} free` : ""}.`;
    const long = !tk && SC.on_battery && (secs == null || secs > SC.battery_minutes * 60);
    batt.hidden = !long;
    if (long) {
      const was = q("[data-onbatt]")?.checked;
      batt.innerHTML = `<b>On battery.</b> ${secs == null ? "A batch this size takes a while" : `About ${aboutTime(secs)}`}: plug in, or <label class="inline"><input type="checkbox" data-onbatt ${was ? "checked" : ""}> go on on battery</label>`;
      q("[data-onbatt]").onchange = est;
      go.disabled = !q("[data-onbatt]").checked;
    }
  };
  dlg.querySelectorAll('input[name="sd-q"]').forEach(r => r.onchange = est);
  go.onclick = async () => {
    const c = chosen(), ov = q("[data-ov]"), add = q("[data-addup]");
    const opts = { quality: c.key, ...(sel.all ? { all: true } : { paths: tracks.map(t => t.path) }) };
    if (c.key !== "traktor") {
      if (ov && +ov.value !== 2) opts.overlap = +ov.value;
      if (add && !add.checked) opts.no_add_up = true;
      if (q("[data-anyway]")?.checked) opts.run_anyway = true;
      if (q("[data-onbatt]")?.checked) opts.on_battery = true;
    }
    go.disabled = true; msg.textContent = "Starting…";
    let j;
    try { j = await startJob("stems_make", opts, false, closeOnRun(dlg)); }
    catch (e) { go.disabled = false; msg.innerHTML = `<span class="err">${esc(forPage(e.message))}</span>`; return; }
    if (j.error) { go.disabled = false; msg.innerHTML = `<span class="err">${esc(forPage(j.error))}</span>`; return; }
    dlg.close();
  };
  toGpu(dlg); est(); dlg.showModal();
}
// Export stems (stemexport.rs): the Tracks tab's selection or the panel's track written as files. The profile (four
// stems, every stem, an Ableton folder, DJ tools), the format (Simple: the profile's and one smaller; Full: every format,
// the lossy ones marked, their bit rate, the rate and the names' template), where (the exports folder, set on the Setup
// tab; Full: elsewhere for this export), the first track's file names and about how much in all, then the job. Stems
// not made yet are made first, at the quality picked (the DJ app and the battery as for Make stems); or "Traktor's":
// the stem files Traktor has (its own or NUO Stems'), lined up with each track, nothing made. The choices are kept for
// next time. Undo last export takes the last one back
let EXPORT_PICK = {};
try { EXPORT_PICK = JSON.parse(localStorage.getItem("ta-export") || "{}") || {}; } catch (e) {}
async function exportStemsDialog(tracks) {
  if (jobRunning()) return toast(`Wait for <b>${esc(JOB.job.label)}</b> to finish first.`);
  let st; try { st = await getSetup(true); } catch (e) { return toast(esc(e.message)); }
  const SC = st.stems_cache, EX = st.stems_exports; if (!SC || !EX) return toast("Stems need the app's decoder, which this build doesn't have.");
  const simple = SIMPLE(), Q = SC.qualities.filter(q => !simple || q.key !== "best+" || q.ready), P = EX.profiles, F = EX.formats;
  const fmt = k => F.find(f => f.key === k), prof = k => P.find(p => p.key === k);
  const fits = (p, f) => (p.key === "traktor") === (f.key === "stem");  // a Traktor stem file only for its own profile (export.rs fits)
  // the DJ app open (stems made only while it's closed), and how many of the tracks have stem files in Traktor
  const [running, TQ] = await Promise.all([api("app-running").then(r => r.running).catch(() => false), traktorStems({ tracks })]);
  TQ.secs_per_minute = 0;  // nothing to make: an export reads them as they are
  const dlg = document.createElement("dialog"); dlg.className = "write"; document.body.append(dlg);
  const pick = EXPORT_PICK;
  const firstQ = (pick.quality === "traktor" && TQ.ready ? TQ : Q.find(q => q.key === SC.quality && q.ready) || Q.find(q => q.ready) || (TQ.ready ? TQ : null))?.key;
  let to = "";  // Full's "Elsewhere…": this export only
  const one = tracks.length === 1 ? tracks[0] : null;
  dlg.innerHTML = `<h3>Export stems${one ? `: ${esc(one.title || one.filename)}` : ` for ${plural(tracks.length, "track")}`}</h3>
    <div class="small muted" style="margin-bottom:8px">Each track's stems as files for a DAW, a DJ app or a player. Stems not made yet are made first.</div>
    <div data-profiles>${P.map(p => `<label class="inline" style="display:block"><input type="radio" name="ex-p" value="${esc(p.key)}" ${p.key === (prof(pick.profile) ? pick.profile : "four") ? "checked" : ""}> ${esc(p.label)}</label>`).join("")}</div>
    <div class="small muted" data-pnote style="margin-top:4px"></div>
    <div data-formats style="margin-top:8px"></div>
    <div style="margin-top:8px">Stems: ${Q.map(q => `<label class="inline" ${q.ready ? "" : `data-tip="${esc(q.why || "")}"`}><input type="radio" name="ex-q" value="${esc(q.key)}" ${q.key === firstQ ? "checked" : ""} ${q.ready ? "" : "disabled"}> ${esc(q.label)}${q.model ? ` <span class="small muted">(${q.ready ? esc(q.model) : `needs ${esc(q.model)}`})</span>` : ""}</label>`).join(" ")}
      ${traktorRadio(TQ, "ex-q", firstQ === "traktor", tracks.length)}</div>
    ${Q.some(q => q.ready) ? "" : noModelLine(TQ.ready ? " Traktor's stems work without one." : "")}
    <div class="small" data-where style="margin-top:8px"></div>
    <div class="small muted" data-plan style="margin-top:6px" role="status">…</div>
    ${running ? `<div class="small" data-running style="margin-top:6px" hidden><b>${esc(DJ())} is open.</b> Stems are made only while it's closed, track by track, so your set isn't slowed down. <label class="inline"><input type="checkbox" data-anyway> make them now anyway</label></div>` : ""}
    <div class="small" data-batt style="margin-top:6px" hidden></div>
    <div class="filters" style="margin-top:12px"><button class="primary" data-go>Export</button><button data-close>Cancel</button>
      ${EX.last ? `<button data-undo data-tip="Delete the files of the last export (${esc(EX.last.when)}, ${plural(EX.last.files, "file")}); a file changed since is kept">Undo last export</button>` : ""}
      <span class="small" data-msg role="status"></span></div>`;
  const q = s => dlg.querySelector(s), go = q("[data-go]"), msg = q("[data-msg]");
  dlg.addEventListener("close", () => dlg.remove());
  q("[data-close]").onclick = () => dlg.close();
  const profile = () => prof(q('input[name="ex-p"]:checked').value);
  const quality = () => { const k = q('input[name="ex-q"]:checked')?.value; return k === "traktor" ? TQ : SC.qualities.find(x => x.key === k); };
  // the formats: Simple the profile's and its smaller one; Full every one, with a lossy one's bit rate, the rate and the names
  const drawFormats = () => {
    const p = profile(), box = q("[data-formats]");
    const own = [...new Set([p.format, p.smaller])], FF = F.filter(f => fits(p, f));
    const want = own.includes(pick.format) || (!simple && FF.some(f => f.key === pick.format)) ? pick.format : p.format;
    if (simple) {
      box.innerHTML = `Format: ${own.map(k => `<label class="inline"><input type="radio" name="ex-f" value="${esc(k)}" ${k === want ? "checked" : ""}> ${esc(fmt(k).label)}${k === p.smaller ? ' <span class="small muted">(smaller files)</span>' : ""}</label>`).join(" ")}`;
    } else {
      const rates = [96, 128, 160, 192, 256, 320];
      box.innerHTML = `<label class="inline">Format <select data-f>${FF.map(f => `<option value="${esc(f.key)}" ${f.key === want ? "selected" : ""}>${esc(f.label)}${f.key === p.format ? " (the profile's)" : ""}${f.lossy && f.key !== "stem" ? " · adds up only approximately" : ""}</option>`).join("")}</select></label>
        <label class="inline" data-kbps style="display:none"> at <select data-b>${rates.map(r => `<option>${r}</option>`).join("")}</select> kbps</label>
        <div class="small" style="margin-top:6px"><label class="inline" data-rate ${p.key === "traktor" ? "hidden" : ""} data-tip="The track's own rate keeps the files adding up to it exactly">Rate <select data-r><option value="source">the track's own</option><option value="44100" ${pick.rate === "44100" ? "selected" : ""}>44.1 kHz</option></select></label>
        <label class="inline" style="margin-left:1.5em" data-tip="{artist}, {title}, {bpm}, {camelot}, {key}, {stem}, {profile}: the parts between &quot; - &quot; that come out empty are left out">Names <input type="text" data-t value="${esc(pick.template || "")}" placeholder="${esc(EX.template)}" style="width:24em" spellcheck="false"></label></div>`;
      const kb = () => { const f = fmt(q("[data-f]").value); q("[data-kbps]").style.display = f.lossy ? "" : "none"; if (f.lossy) q("[data-b]").value = String(pick.format === f.key && pick.bitrate || f.kbps); };
      q("[data-f]").onchange = () => { kb(); plan(); }; kb();
      [q("[data-b]"), q("[data-r]")].forEach(el => el.onchange = plan);
      let typing; q("[data-t]").oninput = () => { clearTimeout(typing); typing = setTimeout(plan, 350); };
    }
    box.querySelectorAll('input[name="ex-f"]').forEach(r => r.onchange = plan);
  };
  const opts = () => {
    const o = { profile: profile().key, paths: tracks.map(t => t.path) }, c = quality();
    if (c) o.quality = c.key;
    if (simple) o.format = q('input[name="ex-f"]:checked').value;
    else {
      o.format = q("[data-f]").value;
      if (fmt(o.format).lossy) o.bitrate = +q("[data-b]").value;
      if (q("[data-r]").value !== "source" && !q("[data-rate]").hidden) o.rate = q("[data-r]").value;
      if (q("[data-t]").value.trim()) o.template = q("[data-t]").value;
      if (to) o.to = to;
    }
    return o;
  };
  // where and what: the first track's names, about how much, the stems still to make (the DJ app and the battery then)
  let seq = 0, need = 0, needSecs = 0;
  const plan = async () => {
    const me = ++seq, o = opts(), p = profile();
    q("[data-where]").innerHTML = `Into <span class="mono">${esc(to ? `${to}/${p.folder}` : `${EX.shown}/${p.folder}`)}</span>${simple ? ` <span class="muted">(the Setup tab sets the folder)</span>` : ` <button class="mini" data-else>${to ? "Back to the exports folder" : "Elsewhere…"}</button>`}`;
    q("[data-else]")?.addEventListener("click", async () => {
      if (to) { to = ""; return plan(); }
      let r; try { r = await postJSON("/api/stems/pick-folder", { for: "exports" }); } catch (e) { msg.textContent = forPage(e.message); return; }
      if (!r.cancelled) { to = r.path; plan(); }
    });
    if (!quality()?.ready) { go.disabled = true; q("[data-plan]").textContent = ""; return; }
    let r; try { r = await postJSON("/api/stems/export-plan", o); } catch (e) { if (me === seq) { go.disabled = true; q("[data-plan]").innerHTML = `<span class="err">${esc(forPage(e.message))}</span>`; } return; }
    if (me !== seq) return;
    need = r.need; needSecs = stemsSecs(r.need_minutes, quality());
    const names = r.names.map(n => `<div class="mono" style="margin-left:1em">${esc(n)}</div>`).join("");
    q("[data-plan]").innerHTML = `${one ? "Its files" : "The first track's files"}:${names}About ${mega(r.bytes)} in all${r.free != null ? `; the drive has ${mega(r.free)} free` : ""}.`
      + (r.there ? ` ${plural(r.there, "file")} there already ${r.there === 1 ? "is" : "are"} replaced when the app wrote ${r.there === 1 ? "it" : "them"}; a track whose name is taken by another file is skipped.` : "")
      + (r.need ? ` <b>${plural(r.need, "track")} ${r.need === 1 ? "has" : "have"} no ${esc(r.quality)} stems yet:</b> made first, about ${aboutTime(needSecs)}.` : "")
      + (r.no_traktor ? ` <b>${plural(r.no_traktor, "track")} ${r.no_traktor === 1 ? "has" : "have"} no stem file in Traktor:</b> skipped; pick Fast or Best for ${r.no_traktor === 1 ? "it" : "them"}.` : "")
      + (o.format === "stem" ? "" : fmt(o.format).lossy ? ` <b>${esc(fmt(o.format).label)} adds up to the track only approximately:</b> for a remix or a set, pick a lossless format.`
        : o.quality === "traktor" ? ` <b>Traktor's stems are AAC:</b> they add up to the track only approximately, whatever the format.` : "");
    const run = q("[data-running]"); if (run) run.hidden = !need;
    const batt = q("[data-batt]"), long = need && SC.on_battery && needSecs > SC.battery_minutes * 60;
    batt.hidden = !long; go.disabled = false;
    if (long) {
      const was = q("[data-onbatt]")?.checked;
      batt.innerHTML = `<b>On battery.</b> Making the stems takes about ${aboutTime(needSecs)}: plug in, or <label class="inline"><input type="checkbox" data-onbatt ${was ? "checked" : ""}> go on on battery</label>`;
      q("[data-onbatt]").onchange = () => { go.disabled = !q("[data-onbatt]").checked; };
      go.disabled = !q("[data-onbatt]").checked;
    }
  };
  // what the profile is for: the DJ tools with the DJ app at hand (Rekordbox, Serato and Engine DJ split stems live
  // or render their own, and none reads stem files: the parts go in as tracks of their own; docs/notes/stems.md)
  const pnote = () => {
    const k = profile().key, tk = DJ() === "Traktor";
    q("[data-pnote]").textContent = k === "four" || k === "full" ? "Files that add up to the track: for a DAW, a remix or a stem player."
      : k === "ableton" ? "A folder per track: drag it into Live's Arrangement, the stems line up from the start."
      : k === "traktor" ? `One .stem.mp4 per track: the track and its four stems, to take elsewhere (another computer's Traktor, Mixxx). Not added to ${DJ()}: it would be the track twice.${tk ? " To give your tracks these stems in Traktor, use Make stems for Traktor (Upkeep tab, Stem links in Traktor)." : " Only Traktor reads stem files."}`
      : `Tracks of their own to mix like any other. Sync everything's Stems step adds them to ${DJ()} with the track's ${tk ? "BPM, key and beat grid (locked)" : "BPM and key, and its beat grid once Rekordbox has analysed them (the next sync)"}, in a "Track Analyzer stems" playlist.${tk ? "" : ` ${DJ()}'s own stems mode splits a track live; it doesn't read stem files.`}`;
  };
  dlg.querySelectorAll('input[name="ex-p"]').forEach(r => r.onchange = () => { pnote(); drawFormats(); plan(); });
  dlg.querySelectorAll('input[name="ex-q"]').forEach(r => r.onchange = plan);
  q("[data-undo]")?.addEventListener("click", async () => {
    const L = EX.last;
    if (!confirm(`Delete the ${plural(L.files, "file")} exported ${L.when} into ${L.folder}?\n\nA file changed since is kept.`)) return;
    try { await startJob("stems_export_undo", {}, false, closeOnRun(dlg)); } catch (e) { msg.innerHTML = `<span class="err">${esc(forPage(e.message))}</span>`; }
  });
  go.onclick = async () => {
    const o = opts();
    if (need && q("[data-anyway]")?.checked) o.run_anyway = true;
    if (need && q("[data-onbatt]")?.checked) o.on_battery = true;
    EXPORT_PICK = { profile: o.profile, format: o.format, bitrate: o.bitrate, rate: o.rate, template: o.template, quality: o.quality === "traktor" ? "traktor" : undefined };
    try { localStorage.setItem("ta-export", JSON.stringify(EXPORT_PICK)); } catch (e) {}
    go.disabled = true; msg.textContent = "Starting…";
    let j;
    try { j = await startJob("stems_export", o, false, closeOnRun(dlg)); }
    catch (e) { go.disabled = false; msg.innerHTML = `<span class="err">${esc(forPage(e.message))}</span>`; return; }
    if (j.error) { go.disabled = false; msg.innerHTML = `<span class="err">${esc(forPage(j.error))}</span>`; return; }
    dlg.close();
  };
  toGpu(dlg); pnote(); drawFormats(); plan(); dlg.showModal();
}
// Resume a stopped batch: the DJ app open (make them now, or wait for it) and the battery asked about first
async function stemsGo(action, opts = {}) {
  let running = false; try { running = (await api("app-running")).running; } catch { /* the job asks again */ }
  if (running) opts.run_anyway = confirm(`${DJ()} is open. Make the stems now anyway?\n\nOK: now (it may slow ${DJ()} down). Cancel: they wait until ${DJ()} is closed, then go on by themselves.`);
  if (SETUP?.stems_cache?.on_battery) opts.on_battery = confirm("This computer is on battery. Go on on battery?");
  runJob(action, opts);
}
async function jobEnded(j) {
  S.tracks = {}; SETUP = null; LOGS = null; G_TRAKTOR = null;  // a sync or write changes the playlists and genres to learn from
  if (S.page === "tracks" && $("#ttable")) S.reloadTracks?.().catch(() => {});  // a preview too: the table draws from the list just dropped, so a hold or a colour set now wouldn't show
  if (!j.dry_run) JOB.flash = j;
  if (!j.dry_run && !j.error && !j.queued?.length && !document.querySelector("dialog[open]")) endToast(j);  // a dialog says it itself; a failure keeps its bar
  try { await loadLibs(); } catch (e) {}
  await refreshSetupNote();
  rerenderSetup();
  S.refreshRetrain?.();  // a write or a training changes what there is to learn
  if (!j.dry_run) trayDraw();  // what's still waiting for the DJ app
  if (!j.dry_run && S.page === "hype") S.reloadHype?.();  // a scan or a scoring: every rank can move
  if (!j.dry_run) redrawOverview();
  if (!j.dry_run && /^tempo_/.test(j.action)) rerenderTempo();  // a stopped scan too: it keeps the tracks it did
  if (j.action === "analyze_mix" && !j.error) refreshMixes();  // also a queued one, or the 2nd of several
  // the panel's player: its stems now (an export makes the stems it lacks; a link repaired or undone changes what it says of Traktor's)
  if (/^(tk_)?stems_(make|resume|clear|folder|export|fix|undo|trash|keep|sound)$/.test(j.action) && DECK.path) stemsLoad(DECK.path);
}
// A job that ended well: what it did (or its warning), and where to see it. It waits for someone to be there
function endToast(j) {
  if (AGAIN && j.action === "reanalyse") return;  // reanalyse() says what changed
  const n = j.result?.this_run?.analyzed, see = HISTORY.see(j.action, j.writes), there = see && location.hash.startsWith(see[1]);
  const w = j.result?.warning;  // it worked, with something to know (gpu --check: a GPU passed over)
  toast(w ? `⚠ <b>${esc(j.label)}</b>: ${esc(forPage(w))}` : `✓ <b>${esc(j.label)}</b> finished${n ? `: ${plural(n, "track")} analysed` : ""}.`,
    see && !there ? [[see[0], () => { location.hash = see[1]; }]] : [], true);
}
// Draw the Setup page again in place (no "Loading…", so it doesn't jump).
function rerenderSetup() {
  const me = S.routeId;
  const draw = S.page === "setup" ? pageSetup : S.page === "upkeep" ? pageUpkeep : null;  // Upkeep draws from the same /api/setup
  if (draw) draw($("#main")).catch(e => { if (me === S.routeId) $("#main").innerHTML = errBox(e); });  // not over another tab
}
// The Tempo view tab, the same way: after a load, a switch back or a scan its button and numbers are the old ones
function rerenderTempo() {
  const me = S.routeId;
  if (S.page === "tempo") pageTempo($("#main"), location.hash.slice(1).split("/")[1]).catch(e => { if (me === S.routeId) $("#main").innerHTML = errBox(e); });
}
// The job's counter (its marks: done, total and the time left, B7) where it's ahead of its log lines' count, or the
// job has none: finer than the lines (a download counts every MB, and logs a line every 10 %). A scan's counter says
// the tracks done while its line names the one under way: there the line's number stays.
const jobCounter = j => {
  const p = j.progress;
  return j.total && (!p || (!p.steps && p.total === j.total && j.done >= p.done)) ? { done: j.done, total: j.total } : null;
};
function progressBar(j, width) {
  const p = jobCounter(j) || j.progress;
  return p && p.total ? `<div class="progress" style="${width ? `width:${width}` : ""}"><div style="width:${Math.round(p.done / p.total * 100)}%"></div></div>`
    // the bar is redrawn on every poll: start the sweep where the clock says it is, so it doesn't restart
    : `<div class="progress indet" style="${width ? `width:${width}` : ""}"><div style="animation-delay:-${Math.round(performance.now() % 1400)}ms"></div></div>`;
}
// `browse`: the job bar's "you can keep browsing", before what can be cut off
const progressText = (j, browse = "") => {
  const p = j.progress, c = jobCounter(j), unit = p?.unit ? ` ${esc(p.unit)}` : "";
  const eta = j.eta_s != null && c ? ` · ${HISTORY.left(j.eta_s)}` : "";  // the counter's own numbers (B7)
  if (c) return `${c.done} of ${c.total}${unit}${eta}${browse}${p?.what ? ` · ${esc(p.what)}` : ""}`;
  if (p && p.total && !p.steps) return `${p.done} of ${p.total}${unit}${browse}${p.what ? ` · ${esc(p.what)}` : ""}`;
  const stage = j.stage ? j.stage[0].toUpperCase() + j.stage.slice(1) : "";
  return `${p && p.total ? `Step ${p.done + 1} of ${p.total}: ` : ""}${esc(stage)}${stage ? " · " : ""}${mmss(j.elapsed)} so far${browse}`;
};
// Queued mixes that failed before this one (their own bar was never shown): how many, and why on hover
const failedNote = () => JOB.failed.length ? `<span class="err" data-tip="${esc(JOB.failed.map(e => `${e.label}: ${forPage(e.error)}`).join("\n"))}">${JOB.failed.length} before this failed</span>` : "";
// Stopped, it goes on from there next time; a transcode starts over
const jobResumes = j => j.action !== "mix_transcode";
// The job's latest log line, when the progress text doesn't already say it (a stage, a counted step's "what")
const jobLast = j => {
  const raw = (j.last || "").trim();
  if (/^\[\d+\/\d+/.test(raw)) return "";  // the progress line itself: progressText says it
  const l = raw.replace(/^\[[^\]]*\]\s*/, "");
  return j.stage && l.startsWith(j.stage) ? "" : l;
};
function jobBar() {
  nextStep();
  const bar = $("#jobbar"), j = JOB.job;
  if (SNAP || !j) { bar.hidden = true; return; }
  if (j.running) {
    bar.className = "jobbar"; bar.hidden = false;
    bar.innerHTML = `<b>${esc(j.label)}${j.dry_run ? " (preview)" : ""}</b>${j.queued?.length ? `<span class="muted" data-tip="${esc(["Then:", ...j.queued].join("\n"))}">${j.queued.length} more to go</span>` : ""}${failedNote()}${progressBar(j)}<span class="muted jobnow" data-tip="${esc(j.live?.trim() || jobLast(j) || "")}">${progressText(j, j.dry_run || /^update/.test(j.action) ? "" : " · you can keep browsing")}${j.live ? ` · ${esc(j.live.trim())}` : jobLast(j) ? ` · ${esc(jobLast(j))}` : ""}</span>
      ${S.page !== "setup" && S.page !== "upkeep" ? `<a href="#setup">Show</a>` : ""}<button id="jb-stop" ${j.stopping ? "disabled" : ""}>${j.stopping ? "Stopping…" : j.queued?.length ? "Stop all" : "Stop"}</button>`;
    $("#jb-stop").onclick = () => postJSON("/api/jobs/stop", {}).then(jobPoll, jobPoll);  // ended meanwhile: the bar catches up
  } else if (JOB.flash && JOB.flash.id === j.id && (j.error || JOB.failed.length)) {  // one that ended well has a toast
    bar.className = `jobbar ${j.error ? "bad" : "good"}`; bar.hidden = false;
    bar.innerHTML = `<span>${j.error === "Stopped." ? `<b>${esc(j.label)}</b> stopped.${jobResumes(j) ? " It carries on where it stopped next time." : ""}` : j.error ? `<b>${esc(j.label)}</b> stopped: ${esc(forPage(j.error))}` : `<b>✓ ${esc(j.label)}</b> finished`}</span>${failedNote()}
      ${S.page !== "setup" && S.page !== "upkeep" ? `<a href="#setup">Details</a>` : ""}<button id="jb-x">OK</button>`;
    $("#jb-x").onclick = () => { JOB.flash = null; JOB.failed = []; jobBar(); };
  } else bar.hidden = true;
}

// What a writer reported, readably: the counts, notes, a few examples, and everything else folded away.
const HIDE = new Set(["dry_run", "app", "undone", "changed", "collection", "examples", "changes", "smartlists", "backup", "undo", "fields", "note", "warning",
  "now_loaded", "switched", "clock", "track_changes", "list_changes", "smartlist_folder", "kept", "restored_from", "restart", "after_steps", "moved_to", "moved", "not_moved"]);
const LABELS = { would_write: "files that would get a new tag", written: "files tagged", would_restore: "files that would get their old tags back",
  would_mark_up_to_date: "files that have their names already, so only the analyzer and your DJ app catch up", marked_up_to_date: "files that had their names already: the analyzer and your DJ app caught up",
  restored: "files given their old tags back", skipped_changed_since_scan: "skipped: changed on disk since the scan (scan again first)",
  unchanged: "already right", missing: "files no longer there", get traktor_tracks() { return `tracks in ${DJ()}`; }, matched_scanned_tracks: "of them scanned",
  new_files: "new files", changed_files: "files changed", removed_files: "files removed", commits: "new commits",
  files_put_back: "files put back", files_removed: "files taken out", traktor: "In Traktor", rekordbox: "In Rekordbox", lexicon: "In Lexicon",
  genre_held: "tracks that keep the genre you gave them", colour_held: "tracks that keep the colour you gave them", colours_kept: "tracks that keep the colour they have", kept_your_text: "comments where your own text stays too",
  skipped_changed_since: "left alone: changed in the meantime", changed_since: "left alone: changed in the meantime", skipped_file_tags_changed: "left alone: their files' tags were edited since Traktor read them",
  get not_in_collection() { return `left out: not in ${DJ()}`; }, not_in_rekordbox: "left out: not in Rekordbox", get not_in_this_app() { return `left out: not in ${DJ()}`; }, errors: "files that couldn't be written",
  file_times_refreshed: "tracks whose file time Traktor gets again, so a deck load doesn't re-read their tags", view_values_back: "tracks given the tempo view's values back",
  view_values_back_tracks: "given back", flags_set: "stems flags set", moved_back: "stem files back under their old names",
  would_trash: "stem files that go to the Trash", trashed: "stem files sent to the Trash", left_alone_file_tags_edited: "left alone: their files' tags were edited since Traktor read them", left_alone_tracks: "left alone" };
// the counts a table of the changes doesn't say: what was left alone, and what went wrong
const LEFT = /^((would_)?mark(ed)?_up_to_date$|errors$|missing$|skipped|left_alone|not_in|kept_|changed_since$|colours_kept$|(genre|colour)_held$)/;
const human = k => LABELS[k] || k.replace(/_/g, " ");
function exampleText(x) {
  return typeof x === "string" ? x : Object.entries(x).map(([k, v]) => k === "file" ? v : `${k}: ${v}`).join(" · ");
}
// a recolour's result without what the colour review says about the model
// a stem repair's result without the check's counts (the dialog before it showed them): what it changes
const STEMS_SAID = { stems_fix: ["track_changes", "relinked", "flags_set"], stems_undo: ["moved_back", "deleted", "kept", "flags_cleared"], stems_trash: ["would_trash", "trashed"],
  tk_stems_keep: ["deleted"] };
const stemsResult = (act, r) => {
  if (!STEMS_SAID[act] || !r) return r;
  const out = Object.fromEntries(Object.entries(r).filter(([k]) => STEMS_SAID[act].includes(k) || ["dry_run", "changed", "backup"].includes(k)));
  if (r.failed?.length) out.warning = `Couldn't move ${r.failed.length === 1 ? "this one" : "these"} to the Trash: ${r.failed.join("; ")}`;
  return out;
};
const colourResult = (act, r) => { if (!/^colors_(write_marked|recolour)$/.test(act) || !r) return r; const { note, accuracy, apply_threshold, always_kept, marked, ...rest } = r; return rest; };
function resultSummary(r, depth = 0, act = "", dry = true) {
  if (!r || typeof r !== "object") return r ? `<div>${esc(r)}</div>` : "";
  const table = changesTable(r, act, dry);
  const nums = Object.entries(r).filter(([k, v]) => typeof v === "number" && v && !HIDE.has(k) && (!table || LEFT.test(k)));
  const nested = Object.entries(r).filter(([k, v]) => v && typeof v === "object" && !Array.isArray(v) && !HIDE.has(k));
  const ex = table ? [] : (r.examples || r.changes || []).slice(0, 300);
  const left = Array.isArray(r.skipped) ? r.skipped : [];
  const { track_changes, list_changes, ...rest } = r;
  return `${table}
    ${nums.length ? `<ul style="max-height:none">${nums.map(([k, v]) => `<li>${esc(human(k))}: <b>${v}</b></li>`).join("")}</ul>` : ""}
    ${r.warning ? `<div class="warnbox">${esc(forPage(r.warning))}</div>` : ""}
    ${[typeof r.skipped === "string" && r.skipped && `Skipped: ${r.skipped}`, r.skipped_why, r.undone && `Put back: ${r.undone.join(", ")}`, r.switched && `Switched: ${r.switched}`, r.note, r.clock && `Clock: ${r.clock}`, r.now_loaded && `Now loaded: ${r.now_loaded}`, !list_changes && r.smartlist_folder && `Smartlist folder: ${r.smartlist_folder}`]
      .filter(Boolean).map(t => `<div class="small">${esc(forPage(t))}</div>`).join("")}
    ${left.length ? `<div class="small" style="margin-top:6px"><b>Left alone</b></div><ul>${left.map(x => `<li>${esc(x)}</li>`).join("")}</ul>` : ""}
    ${!list_changes && Array.isArray(r.smartlists) && r.smartlists.length ? `<div class="small muted">${r.smartlists.length} Smartlists: ${esc(r.smartlists.join(", "))}</div>` : ""}
    ${ex.length ? `<div class="small" style="margin-top:6px"><b>${r.commits ? "What's new" : r.changes || ex.length < 10 ? "What changes" : "Some of what changes"}</b></div><ul>${ex.map(x => `<li>${esc(exampleText(x))}</li>`).join("")}</ul>` : ""}
    ${depth ? "" : nested.map(([k, v]) => `<div class="small" style="margin-top:8px"><b>${esc(human(k))}</b></div>${resultSummary(v, 1, act, dry)}`).join("")}
    ${depth ? "" : `<details style="margin-top:8px"><summary class="small muted" style="cursor:pointer">Everything it reported</summary><div class="tree">${tree(rest)}</div></details>`}`;
}
// What a write changes (js/changes.js): a row per track with a column per field, old → new, then the playlists. "" when
// the result has none. The names and covers are the Tracks list's, which a preview loads first.
function changesTable(r, act = "", dry = true) {
  const lists = r?.list_changes || [], at = new Map();
  for (const t of r?.track_changes || []) { const had = at.get(t.path); if (had) had.changes = had.changes.concat(t.changes); else at.set(t.path, { ...t }); }
  const rows = [...at.values()];
  if (!rows.length && !lists.length) return "";
  const cols = CHANGES_SAID.columns(rows), known = new Map((S.tracks?.native || []).map(t => [t.path, t])), names = act === "names" || act === "names_undo";
  const none = { artist: "empty", title: "empty", comment: "empty", comment2: "empty" };
  const val = (f, v, b = "b") => !v ? `<span class="muted">${none[f] || "none"}</span>` : f === "colour" ? `<span class="nowrap">${sw(v)}<${b}>${esc(v)}</${b}></span>`
    : f === "hype" && +v >= 1 && +v <= 10 ? hypeBadge(+v) : `<${b}>${esc(v)}</${b}>`;
  const arrow = ` <span class="muted" aria-label="becomes">→</span> `;
  const says = c => {
    if (c.field === "cues") { const [mark, words] = CHANGES_SAID.cue(c); return `<span class="mk ${esc(c.do)}" aria-hidden="true">${mark}</span>${c.do === "remove" ? "<span class=\"muted\">Deleted:</span> " : ""}${esc(words)}`; }
    if (c.field === "track") return c.to ? `<span class="chip good">added</span>` : `<span class="chip warn">taken out</span>`;
    if (c.field === "grid" && c.to && c.to !== "set") return `Moved <b>${esc(c.to)}</b>, with its cues`;
    const [a, b] = c.field === "file" ? CHANGES_SAID.moved(c.from, c.to) : c.field === "key" ? keyChange(c.from, c.to) : [c.from, c.to];
    return `${c.in && c.in !== "file" ? `<span class="muted">In ${esc(c.in)}:</span> ` : ""}${val(c.field, a, "span")}${arrow}${val(c.field, b)}`;
  };
  const cell = (t, f) => t.changes.filter(c => c.field === f).map(c => `<div>${says(c)}</div>`).join("") || `<span class="dim">${names ? "not changed" : "–"}</span>`;
  const who = t => { const k = known.get(t.path); return names || !k ? `<span class="fname">${esc(t.file)}</span>` : trackName({ ...k, file: t.file }); };
  const find = t => { const k = known.get(t.path) || {}; return esc([t.file, k.artist, k.title, ...t.changes.flatMap(c => [c.from, c.to, c.name])].filter(Boolean).join(" ").toLowerCase()); };
  const n = rows.length, many = `${n} ${names ? "music file" : "track"}${n === 1 ? "" : "s"}`;
  const say = names && !rows.some(t => t.changes.some(c => c.in === "file")) ? `${n} name${n === 1 ? "" : "s"} ${dry ? (n === 1 ? "changes" : "change") : "changed"} in ${DJ()}:`
    : act === "names" ? (dry ? `${many} ${n === 1 ? "is missing its" : "are missing their"} Artist or Title tag. ${DJ()}'s names go into the empty tags:` : `Written into the Artist and Title tags of ${many}:`)
    : act === "names_undo" ? (dry ? `The names the analyzer wrote come out of ${many} again:` : `The names are out of ${many} again:`)
    : `${act === "undo" ? `${many} ${n === 1 ? "goes" : "go"} back` : `${many} ${dry ? (n === 1 ? "changes" : "change") : "changed"}`}: ${CHANGES_SAID.counts(rows).join(", ")}`;
  const tag = /^(names|tag|untag)/.test(act) ? " tag" : "";
  const listed = what => lists.filter(l => l.do === what).map(l => `<span class="chip">${esc(l.name)}${l.tracks != null ? ` <span class="muted">${l.was != null && l.was !== l.tracks ? `${l.was} → ` : ""}${l.tracks} track${l.tracks === 1 ? "" : "s"}</span>` : ""}</span>`).join(" ");
  return `<div class="chg">${n ? `<div class="chgsay">${esc(say)}</div>
    ${n > 20 ? `<input type="search" class="chgfind" placeholder="Find in these ${n}…" aria-label="Find in these changes">` : ""}
    <div class="chgtab c${Math.min(cols.length, 4)}" tabindex="0" role="region" aria-label="What changes"><table><thead><tr><th>${names ? "File" : "Track"}</th>${cols.map(f => `<th>${esc(CHANGES_SAID.label(f) + tag)}</th>`).join("")}</tr></thead>
    <tbody>${rows.map(t => `<tr data-find="${find(t)}"><td>${who(t)}</td>${cols.map(f => `<td data-f="${esc(f)}" data-l="${esc(CHANGES_SAID.label(f) + tag)}"${t.changes.some(c => c.field === f) ? "" : ` class="same"`}>${cell(t, f)}</td>`).join("")}</tr>`).join("")}</tbody></table></div>` : ""}
    ${[["new", "New playlists"], ["changed", "Playlists that change"], ["removed", "Playlists taken out"]].map(([what, label]) => { const l = listed(what); return l && `<div class="chglists"><b class="small">${label}</b><div>${l}</div></div>`; }).join("")}</div>`;
}
document.addEventListener("input", e => {
  if (!e.target.matches?.(".chgfind")) return;
  const q = e.target.value.toLowerCase().trim();
  e.target.closest(".chg").querySelectorAll("tr[data-find]").forEach(tr => { tr.hidden = !!q && !tr.dataset.find.includes(q); });
});
// What an undo of the last change to the DJ app puts back, into `box` once it's read
async function undoTable(action, box) {
  try {
    const [r] = await Promise.all([api("undo/preview", { action }), getTracks("native").catch(() => null)]);
    if (box?.isConnected) box.innerHTML = changesTable(r, "undo");
  } catch (e) {}
}
// The sync's preview: each step that would change something, ticked, to choose what is written; the rest listed after
const SYNC_STEPS = { tracks: "Tracks: relink moved files, add analysed tracks it doesn't have", colours: "Colours you accepted or picked", genres: "Genres, and colours for tracks without one", genre_picks: "Genres you accepted (as the Tracks tab shows them; files' tags left as they are)", keys: "Keys you chose", hype: "Hype", cues: "Approved cues", grids: "Grid fixes", crates: "Crates", samples: "Loops saved on this page", stems: "Stems you exported for DJ tools (acapellas, instrumentals), in a \"Track Analyzer stems\" playlist" };
const COPY_STEPS = { tracks: "Tracks the other DJ app has and this one doesn't", genres: "Genres (the other DJ app's, where it has one)", colours: "Colours (the other DJ app's, where it has one)", cues: "Hot cues from the other DJ app (free slots only)", grids: "Beat grids from the other DJ app (replaces this one's; one tempo only into Traktor; new, check a few tracks first)", playlists: "Playlists, in a \"From the other DJ app\" folder", samples: "Samples from the other DJ app (its sampler or loops folder)" };
function syncSteps(r, st, copy) {
  const other = st?.dj_app?.app === "rekordbox" ? "Traktor" : "Rekordbox";
  const name = s => ((copy ? COPY_STEPS : SYNC_STEPS)[s] || s).replaceAll("the other DJ app", other);
  const steps = Object.entries(r?.steps || {}), todo = steps.filter(([, v]) => v.changed), rest = steps.filter(([, v]) => !v.changed);
  return `<div class="small muted" style="margin-top:6px">Tick what to write into ${esc(r.app || "your DJ app")}:</div>
    ${todo.map(([s, v]) => `<div style="margin-top:6px"><label class="inline"><input type="checkbox" data-step="${esc(s)}" ${copy && s === "grids" ? "" : "checked"}> <b>${esc(name(s))}</b></label>
      <details ${(v.track_changes || []).length <= 12 ? "open" : ""}><summary class="small muted" style="cursor:pointer">${v.track_changes?.length ? `What changes (${v.track_changes.length} track${v.track_changes.length === 1 ? "" : "s"})` : "What changes"}</summary>${resultSummary(v, 1)}</details></div>`).join("")}
    ${rest.length ? `<div class="small muted" style="margin-top:8px">Nothing to write for:</div><ul class="small muted">${rest.map(([s, v]) => `<li><b>${esc(name(s))}</b>: ${typeof v.skipped === "string" && v.skipped ? esc(v.skipped) : "already in place"}</li>`).join("")}</ul>` : ""}`;
}
function nothingToDo(r) {  // as the CLI's say_if_nothing
  if (!r) return false;
  const parts = "changed" in r ? [r] : Object.values(r).filter(v => v && typeof v === "object" && !Array.isArray(v));
  const flags = parts.filter(d => "changed" in d).map(d => d.changed);
  const counts = ["written", "would_write", "would_mark_up_to_date", "marked_up_to_date", "restored", "would_restore", "top_genre_changed"].filter(k => k in r).map(k => r[k]);
  return (flags.length && !flags.some(Boolean)) || (!flags.length && counts.length && !counts.some(Boolean));
}
const TOUCHES_TRAKTOR = new Set(["restamp", "stems_fix", "stems_undo", "names", "names_undo", "sync", "sync_undo", "copy", "copy_undo", "traktor", "traktor_undo", "hype_traktor", "hype_remove", "colors_apply", "colors_recolour", "colors_write_marked", "tempo_load", "tempo_native", "tempo_switch", "tempo_switch_undo"]);
const NAMES = new Set(["names", "names_undo"]);  // file tags, plus Traktor's stamps
const NO_PREVIEW = new Set(["traktor_undo", "sync_undo", "copy_undo"]);
const MULTI = new Set(["sync", "copy"]);  // several steps: the preview ticks which to write
const ONE_UNDO = { sync_undo: "last sync (all of its steps at once)", copy_undo: "last copy from the other DJ app (all of its steps at once)" };
const OPEN_WARN = `<div class="warnbox"><b>Your DJ app is open.</b> Quit it first: it saves its library when it quits and would undo these changes. Then press Check again.</div>`;

// The backup a write made: in its own report, or a colour write's part for the DJ app
const backupOf = r => r?.backup || r?.traktor?.backup || "";

// Preview → write → undo for one of the CLI's writers, in a dialog. `after(j)` runs when the dialog closes after
// `action` was written (not taken back in it): the tray's toast offers its Undo then. `seen(result)`: its preview's.
async function writeDialog(action, options = {}, onDone, after, seen) {
  const st = await getSetup().catch(() => null), label = a => st?.actions?.[a] || a;
  const dlg = document.createElement("dialog"); dlg.className = "write"; document.body.appendChild(dlg);
  let wrote = null;
  dlg.addEventListener("close", () => { dlg.remove(); JOB.listeners.delete(live); if (wrote) after?.(wrote); });
  let title = label(action);
  const show = (html, buttons = "") => {
    dlg.innerHTML = `<h3>${esc(title)}</h3>${html}<div class="filters" style="margin-top:12px">${buttons}<button data-close>Close</button><span class="small muted" id="wd-msg"></span></div>`;
    dlg.querySelector("[data-close]").onclick = () => dlg.close();
  };
  const live = () => { const el = dlg.querySelector("#wd-live"), j = JOB.job; if (el && j?.running) el.textContent = j.live || j.lines.at(-1) || ""; };
  JOB.listeners.add(live);
  const busy = text => show(`<div class="muted">${esc(text)}</div><div class="mono small dim" id="wd-live" style="margin-top:6px;white-space:pre-wrap"></div>`);
  async function run(act, opts, dry) {
    try { const j = await startJob(act, opts, dry); if (j.result) await getTracks("native").catch(() => null); return j; } catch (e) { return { error: e.message, command: "" }; }
  }
  async function preview(act, opts) {
    title = act === "sync" && opts.only ? `Write the changes waiting for ${DJ()}` : label(act);  // the tray's: just those steps
    if (NO_PREVIEW.has(act)) {
      const rb = st?.dj_app?.app === "rekordbox", app = rb ? "Rekordbox" : "Traktor";
      // the backup it names is the one it sends: the server refuses when another write was made since
      const its = act === "traktor_undo" ? opts.backup || st?.undo_backup : "";
      if (its) opts = { ...opts, backup: its };
      show(`<div>Puts ${rb ? "master.db" : "collection.nml"} back to how it was before the analyzer's ${ONE_UNDO[act] || "last change"}${its ? ` (backup <span class="mono">${esc(its.split(/[\\/]/).pop())}</span>)` : ""}.
        It refuses if ${app} saved ${rb ? "its library" : "the collection"} since then, so nothing of yours is lost. ${app} must be closed.</div><div data-back></div>`,
        `<button class="primary" data-go>Undo it</button>`);
      undoTable(act, dlg.querySelector("[data-back]"));
      dlg.querySelector("[data-go]").onclick = () => write(act, opts);
      return;
    }
    busy("Checking what would change…");
    const j = await run(act, opts, true);
    if (j.error) return show(`<div class="err">${esc(forPage(j.error))}</div>`, `<button data-again>Check again</button>`), again(act, opts);
    const open = j.traktor_running && TOUCHES_TRAKTOR.has(act), nothing = nothingToDo(j.result);
    if (act === action) seen?.(j.result);
    show(`${nothing ? `<div><b>Nothing would change:</b> everything is already up to date.</div>` : `<div class="small muted">Preview, nothing written yet:</div>`}
      ${MULTI.has(act) && !nothing ? syncSteps(j.result, st, act === "copy") : resultSummary(colourResult(act, stemsResult(act, j.result)), 0, act)}${open && !nothing ? OPEN_WARN : ""}
      ${!nothing && j.result?.from && j.result?.to ? `<div><b>${act === "update_undo" ? "Back to" : "From"} version ${esc(j.result.from)} to ${esc(j.result.to)}.</b></div>` : ""}
      ${nothing ? "" : `<div class="note">${NAMES.has(act) ? `${act === "names" ? "Tags that already have something in them are left alone, and you can undo this here afterwards." : "Names you changed since are left alone."}${` ${DJ() === "Rekordbox" ? "Rekordbox's library" : "Traktor's collection"} is backed up first.${j.result?.track_changes?.some(f => f.changes.some(c => c.in === DJ())) ? ` The names ${DJ()} shows change only where the table says <b>In ${DJ()}</b>.` : ` The names ${DJ()} shows stay as they are.`}`}`
        : act === "stems_fix" ? "The stem files are renamed in their folder, never copied or deleted, and Traktor's collection is backed up first: you can undo both here afterwards."
        : act === "stems_undo" ? (st?.stems?.undo_kind === "make" ? "The stem files it made are deleted (one changed since is kept), the ones it replaced go back from \"Stems backup\", and only the stems flags it set are cleared. Traktor must be closed."
          : "The stem files get their old names back and Traktor's collection goes back to before the repair. It refuses if Traktor saved the collection since.")
        : act === "tk_stems_keep" ? "The stem files ours replaced, waiting in \"Stems backup\", are deleted for good; the stems made here stay. The last run of Make stems for Traktor can't be undone after this."
        : act === "stems_trash" ? "They go to the Trash, where you can drag one back out if you need it. Traktor's collection doesn't change."
        : TOUCHES_TRAKTOR.has(act) ? `A backup of ${(act === "tempo_native" && st?.tempo?.loaded_app ? st.tempo.loaded_app === "Rekordbox" : st?.dj_app?.app === "rekordbox") ? "Rekordbox's library" : "Traktor's collection"} is made first, and you can undo it here afterwards.`
        : act === "update" ? "Your data folder (scans, models, training, settings) isn't touched. The app's own files are backed up first, so you can go back to this version. The page then starts again with the new version."
        : act === "update_undo" ? "The page then starts again with that version." : "The files' original tags are saved first, so you can put them back."}</div>`}`,
      nothing ? "" : open ? `<button class="primary" data-again>Check again</button>` : `<button class="primary" data-go>Write it</button>`);
    again(act, opts);
    const go = dlg.querySelector("[data-go]");
    go?.addEventListener("click", () => {
      if (!MULTI.has(act)) return write(act, opts);
      const only = [...dlg.querySelectorAll("[data-step]:checked")].map(b => b.dataset.step);
      if (only.length) write(act, { ...opts, only });  // never an empty list: the server reads no --only as every step
    });
    // sync: write only the ticked steps; nothing ticked, nothing to write (also at first: a copy's grids start unticked)
    const ticked = () => { if (go && MULTI.has(act)) go.disabled = !dlg.querySelector("[data-step]:checked"); };
    dlg.querySelectorAll("[data-step]").forEach(b => b.onchange = ticked);
    ticked();
  }
  function again(act, opts) { dlg.querySelector("[data-again]")?.addEventListener("click", () => preview(act, opts)); }
  async function write(act, opts) {
    busy("Writing…");
    const j = await run(act, opts, false);
    // An undo refused because Traktor saved the collection since: offer to restore anyway, losing what it saved
    const forceable = (act === "traktor_undo" || act === "stems_undo" || act in ONE_UNDO) && !opts.force && /--force/.test(j.error || "");
    if (j.error) {
      if (opts.backup) { SETUP = null; rerenderSetup(); recentChanges(); }  // another write since: the card and Setup's row show it
      show(`<div class="err">${esc(forPage(j.error))}</div>`,
        `${forceable ? `<button data-force>Undo anyway</button>` : ""}<button data-again>Try again</button>`);
      dlg.querySelector("[data-force]")?.addEventListener("click", () => {
        if (confirm(`Put the backup back anyway?\n\nEverything ${DJ()} saved since the analyzer's change is lost: plays, cue points, new tracks, your own edits.`)) write(act, { ...opts, force: true });
      });
      return again(act, opts);
    }
    wrote = act === action ? j : null;  // an undo written from here takes the write back: no toast for it
    const r = j.result || {}, backup = backupOf(r);
    // this write's own: one that made no backup left the DJ app alone, and the plain undo would take an earlier change back
    const undo = (act === "colors_write_marked" && !r.undo) || (j.undo === "traktor_undo" && !backup) ? null : j.undo;
    if (r.restart) return restartApp((html, buttons) => show(html, buttons), r);
    show(`<div style="color:var(--good)"><b>✓ Done.</b></div>${resultSummary(colourResult(act, stemsResult(act, r)), 0, act, false)}
      ${backup ? `<div class="note">Backup: <span class="mono">${esc(backup)}</span>${undo === "traktor_undo" || undo === "stems_undo" || undo in ONE_UNDO ? (DJ() === "Rekordbox" ? "<br>Undo works until Rekordbox changes master.db again." : "<br>Undo works until Traktor saves its collection again (it does when it quits).") : ""}</div>` : ""}
      ${r.restored_from ? `<div class="note">Restored from <span class="mono">${esc(r.restored_from)}</span>.</div>` : ""}`,
      undo ? `<button data-undo>${esc(label(undo))}…</button>` : "");
    dlg.querySelector("[data-undo]")?.addEventListener("click", () => preview(undo, undo === "traktor_undo" ? { backup } : opts));
    onDone?.(j);
  }
  dlg.showModal();
  preview(action, options);
}

// ---------- updating the app (update.py) ----------
let UPD = null;
async function getUpdate(force = false, auto = false) { UPD = await api("update", { force: force ? 1 : "", auto: auto ? 1 : "" }); return UPD; }
// Release notes are a little Markdown: bold, code, "- " lists, "## " headings
function notesHtml(md) {
  const inline = t => esc(t).replace(/\*\*(.+?)\*\*/g, "<b>$1</b>").replace(/`([^`]+)`/g, '<span class="mono">$1</span>');
  let out = "", list = false;
  for (const raw of md.split(/\r?\n/)) {
    const line = raw.trimEnd(), li = line.match(/^\s*[-*] (.*)/);
    if (li) { if (!list) { out += "<ul>"; list = true; } out += `<li>${inline(li[1])}</li>`; continue; }
    if (list && /^\s+\S/.test(line)) { out = out.replace(/<\/li>$/, ` ${inline(line.trim())}</li>`); continue; }  // a list item's next line
    if (list) { out += "</ul>"; list = false; }
    if (/^#+ /.test(line)) out += `<div class="small" style="margin-top:8px"><b>${inline(line.replace(/^#+ /, ""))}</b></div>`;
    else if (line.trim()) out += `<div class="small">${inline(line)}</div>`;
  }
  return out + (list ? "</ul>" : "");
}
// After an update (or going back): the server stops and its launcher starts the new version; reload when it answers again
async function restartApp(show, r = {}) {
  const st = UPD || await getUpdate(false, true).catch(() => null);
  const to = r.to && r.to !== "main" ? ` ${esc(r.to)}` : "";
  const steps = (r.after_steps || []).length ? `<div class="note">After it starts, the Setup tab offers what this update needs: ${esc(r.after_steps.join("; "))}.</div>` : "";
  // a Windows setup installs it after the page stops (stage 15b-4): its own small window shows the progress
  const setup = INSTALL_KIND === "win-installer" && r.installer;
  const done = setup ? `✓ Version${to} is downloaded and checked.` : `✓ Version${to} is installed.`;
  const manual = why => show(`<div style="color:var(--good)"><b>${done}</b></div><div style="margin-top:8px">${esc(why)}</div>${steps}`);
  if (st && !st.restart && !setup) return manual(PACKAGED ? `To start it, quit the analyzer (Quit, at the bottom of the Setup tab) and ${START_HOW}.`
    : `To start it, close the analyzer's window and ${START_HOW} again.`);
  show(`<div style="color:var(--good)"><b>${done}</b></div><div class="muted" style="margin-top:8px">${setup
    ? "The analyzer stops now and the setup installs it (a small window shows its progress), then starts it again. This page reloads by itself in a minute or so…"
    : "Starting the page again with it…"}</div>${steps}`);
  try { await postJSON("/api/restart", {}); } catch (e) { return manual(e.message); }
  let gone = false;
  for (const t0 = Date.now(); Date.now() - t0 < 5 * 60e3;) {
    await new Promise(ok => setTimeout(ok, 1000));
    try { const res = await fetch("/api/libraries", { cache: "no-store" }); if (res.ok && gone) { location.hash = "setup"; location.reload(); return; } gone ||= !res.ok; }
    catch (e) { gone = true; }
  }
  manual(setup ? `It's taking a while. If the setup's window is gone and this page doesn't come back, ${START_HOW}.`
    : PACKAGED ? `It's taking a while. If this page doesn't come back, ${START_HOW}.`
    : `It's taking a while. Look at the analyzer's window for what it's doing; if it stopped, ${START_HOW} again.`);
}
// The Setup tab's Quit (stage 15b): an installed copy has no window to close. The server refuses while a job runs.
async function quitApp() {
  const btn = $("#su-quit"); if (btn) btn.disabled = true;
  try { await postJSON("/api/quit", {}); }
  catch (e) { if (btn) btn.disabled = false; $("#jobpanel").innerHTML = `<div class="err" style="margin-bottom:16px">${esc(e.message)}</div>`; return; }
  document.querySelector("main").innerHTML = `<div class="card" style="max-width:560px;margin:40px auto"><h3>The analyzer has stopped</h3>
    <div class="muted">Your data is saved. To start it again, ${esc(START_HOW)}: the page opens by itself.</div></div>`;
  for (const n of [$("#nav"), $("#tabbar")]) if (n) n.style.display = "none";  // the tabs lead nowhere now (CSS display beats [hidden])
  stack();
}
// What each step after an update runs (update.STEPS' keys)
const AFTER_JOBS = { models: ["setup", {}], regenre: ["regenre", {}], rescan: ["scan", { traktor: true, rescan: true }], views: ["tempo_scan", { all: true }], train: ["colors_train", { views: true }] };
async function updateCard(force = false) {
  const box = $("#updatecard");
  if (!box || SNAP) return;
  let u;
  try { u = await getUpdate(force, !force); } catch (e) { box.innerHTML = `<div class="card"><div class="err">${esc(e.message)}</div></div>`; return; }
  if (!box.isConnected) return;
  const b = jobRunning() ? "disabled" : "";
  const P = u.pending || { steps: [] };
  const pending = P.steps.length ? `<div class="warnbox" style="margin-top:10px">${u.newer ? "" : WHYDOT}<b>After updating to version ${esc(P.version)}</b> (from ${esc(P.since)}), do these once:
      <div class="steps" style="margin-top:6px">${P.steps.map(x => `<div class="step todo"><div class="ic">→</div><div><div class="st">${esc(x.label)}</div></div>
        <div class="act"><button class="primary" data-after="${esc(x.key)}" ${b}>Run</button></div></div>`).join("")}</div>
      <div class="filters" style="margin-top:6px"><button id="up-seen">Done, hide this</button></div></div>` : "";
  // Simple folds What's new (opened, it stays open while the card redraws); Full opens it when there's one
  const notes = (u.notes || []).map(n => `<details ${!SIMPLE() ? (u.notes.length === 1 ? "open" : "") : `data-more="news-${esc(n.version)}" ${FOLDS.has(`news-${n.version}`) ? "open" : ""}`} style="margin-top:6px"><summary style="cursor:pointer"><b>What's new in ${esc(n.version)}</b></summary><div style="margin:4px 0 0 4px">${notesHtml(n.notes)}</div></details>`).join("");
  const kind = u.kind === "git" ? " (a git clone: updates with git pull)"
    : u.kind === "win-installer" ? " (installed with its Windows setup)" : u.kind === "mac-app" ? " (the Mac app)" : u.kind === "deb" ? " (installed from its .deb)"
    : u.commit ? ` (dev build ${u.commit.slice(0, 7)})` : "";
  // a .deb is installed with apt (it needs sudo): the card links it and shows the line to type (stage 15b-4)
  const dl = u.download?.url ? `<a href="${esc(u.download.url)}" target="_blank" rel="noopener">Download ${esc(u.download.name)}</a>` : "";
  const aptLine = name => `<div class="filters" style="margin-top:4px"><span class="mono small" style="user-select:all;overflow-wrap:anywhere;min-width:0">sudo apt install ./${esc(name)}</span><button class="mini" data-copy="sudo apt install ./${esc(name)}">Copy</button></div>`;
  const deb = u.kind === "deb" && u.newer && u.download?.name ? `<div class="note" style="margin-top:8px">${dl}, then install it in a terminal, in the folder it went to (usually Downloads):${aptLine(u.download.name)}
      <div class="small muted">Your scans, models and training stay. Then press Restart here to use it.</div></div>` : "";
  // installed while this page runs (the .deb, by apt): it runs the version it started with until it starts again
  const running = u.running ? `<div class="warnbox" style="margin-top:8px">Version ${esc(u.installed)} is installed, but this page still runs ${esc(u.running)}.
      <button class="primary" id="up-restart" ${b}>Restart</button></div>` : "";
  const prevDeb = `puppi3s-track-analyzer_${u.previous}_amd64.deb`;
  const back = !u.previous ? "" : u.kind === "deb"
    ? `<div class="small muted" style="margin-top:8px">Updated from ${esc(u.previous)}. To go back, download ${esc(prevDeb)} from <a href="${esc(u.page.replace(/\/?$/, `/tag/v${u.previous}`))}" target="_blank" rel="noopener">release ${esc(u.previous)}</a> and install it the same way:${aptLine(prevDeb)}</div>`
    : `<div class="small muted" style="margin-top:8px">Updated from ${esc(u.previous)}. <a href="#" id="up-back">Go back to ${esc(u.previous)}…</a></div>`;
  // Stable or Dev: only a release-zip install chooses (a clone follows main anyway)
  const dev = u.channel === "dev";
  const chan = u.kind !== "zip" ? "" : `<div class="filters" style="margin-top:8px"><span class="small">Updates:</span>
      <div class="seg-toggle"><button data-chan="stable" class="${dev ? "" : "on"}">Stable</button><button data-chan="dev" class="${dev ? "on" : ""}">Dev</button></div>
      <span class="small muted">${dev ? "Dev: the newest work in progress, rebuilt after every change. New things arrive first, but may have bugs. Go back to Stable any time: you stay on this build until the next release is out, nothing is undone."
        : `Stable: ${u.beta ? "newer betas and release candidates of this version, then " : ""}only finished releases. Choose Dev to try new things before they're released (they may have bugs).`}</span></div>`;
  const state = u.error ? `<span class="err">${esc(u.error)}</span>`
    : u.newer && u.target?.dev ? `${WHYDOT}<b>A newer dev build is out: ${esc(u.latest)}</b> <span class="muted">(based on ${esc(u.target.version)}${u.published ? `, ${esc(u.published)}` : ""})</span>.`
    : u.newer ? `${WHYDOT}<b>Version ${esc(u.latest)} is out</b>${u.published ? ` <span class="muted">(${esc(u.published)})</span>` : ""}.`
    : u.latest ? `Up to date${u.checked ? ` <span class="muted">(checked ${esc(u.checked)})</span>` : ""}.`
    : !u.auto ? `<span class="muted">Checking for updates when the page opens is off.</span>` : "";
  box.innerHTML = `<div class="card${u.newer ? " hl" : ""}"><div class="filters" style="margin-bottom:4px"><h3 style="margin:0">Puppi3's Track Analyzer ${esc(u.installed)}<span class="dim small">${esc(kind)}</span></h3><div class="spacer"></div>
      <label class="inline small" data-tip="Asks GitHub for the newest release at most every 6 hours; nothing else is sent"><input type="checkbox" id="up-auto" ${u.auto ? "checked" : ""}> check when the page opens</label>
      <button id="up-check">Check now</button></div>
    <div>${state}</div>${chan}
    ${u.newer && u.can_update ? `<div class="filters" style="margin-top:8px"><button class="primary" id="up-go" ${b}>Update now…</button><span class="small muted">Shows what changes first. Your scans, models and training stay.</span></div>` : ""}
    ${u.newer && !u.can_update && u.why_not ? `<div class="note">${esc(u.why_not)} ${dl ? dl + " · " : ""}<a href="${esc(u.url || u.page)}" target="_blank" rel="noopener">The release on GitHub</a></div>` : ""}
    ${deb}${running}${notes}${pending}${back}</div>`;
  const on = (id, fn) => { const el = $("#" + id); if (el) el.onclick = fn; };
  on("up-check", async e => { e.currentTarget.disabled = true; e.currentTarget.textContent = "Checking…"; await updateCard(true); updateDot(); });
  on("up-go", () => writeDialog("update"));
  on("up-back", e => { e.preventDefault(); writeDialog("update_undo"); });
  on("up-restart", () => {  // in a dialog like the update's, which shows the restart's progress
    const dlg = document.createElement("dialog"); dlg.className = "write"; document.body.appendChild(dlg);
    dlg.addEventListener("close", () => dlg.remove());
    const show = (html, buttons = "") => { dlg.innerHTML = `<h3>Restart</h3>${html}<div class="filters" style="margin-top:12px">${buttons}<button data-close>Close</button></div>`;
      dlg.querySelector("[data-close]").onclick = () => dlg.close(); };
    dlg.showModal(); restartApp(show, { to: u.installed });
  });
  box.querySelectorAll("[data-copy]").forEach(el => el.onclick = () => navigator.clipboard.writeText(el.dataset.copy)
    .then(() => { el.textContent = "Copied"; setTimeout(() => { el.textContent = "Copy"; }, 1500); }));
  const saved = async (body, el) => {  // a setting that didn't save says so instead of looking saved
    try { await postJSON("/api/update/settings", body); await updateCard(); updateDot(); }
    catch (err) { if (el.type === "checkbox") el.checked = !el.checked; box.querySelectorAll("[data-chan]").forEach(x => { x.disabled = false; }); el.closest(".card").insertAdjacentHTML("beforeend", `<div class="err small">${esc(err.message)}</div>`); }
  };
  on("up-seen", e => saved({ seen: true }, e.currentTarget));
  box.querySelectorAll("[data-chan]").forEach(el => el.onclick = () => {
    if (el.classList.contains("on")) return;
    el.parentElement.querySelectorAll("button").forEach(x => x.disabled = true);
    saved({ channel: el.dataset.chan }, el);
  });
  $("#up-auto").onchange = e => saved({ auto: e.target.checked }, e.target);
  box.querySelectorAll("[data-after]").forEach(el => el.onclick = () => {
    const [action, opts] = AFTER_JOBS[el.dataset.after];
    runJob(action, opts);
  });
}
// The Setup link's dot: an update is out, or steps after one are left
function updateDot() {
  const u = UPD;
  if (!u) return;
  // from the latest check: gone once the update or its steps are done
  setupDot("update", u.newer ? (u.target?.dev ? `Dev build ${u.latest.replace("dev ", "")} is out` : `Version ${u.latest} is out`) : u.pending?.steps?.length ? "Steps left after the update" : "");
}


// ---------- the changes tray (docs/UX.md B4) ----------
// What is approved or marked on this page but not in the DJ app yet, counted from the normal library's tracks list.
// Colours, cues and grid fixes are sync steps: Review & write… opens the sync preview with just those (one write, one
// undo). Names go into the files, with their own preview and undo. Not in a snapshot or a tempo view.
const TRAY_KINDS = [
  { id: "recolours", step: "colours", has: t => t.colour_review?.marked === "approve" || !!t.colour_set, say: n => `${n} colour${n === 1 ? "" : "s"}` },
  { id: "genres", step: "genre_picks", has: t => !!t.genre_set, say: n => `${n} genre${n === 1 ? "" : "s"}` },
  { id: "keys", step: "keys", has: t => !!t.key_set, say: n => `${n} key${n === 1 ? "" : "s"}` },
  { id: "cues", step: "cues", has: t => !!t.cues_approved && !t.cues_wait, say: n => `cues on ${n} track${n === 1 ? "" : "s"}` },
  { id: "grids", step: "grids", has: t => t.grid_approved != null, say: n => `${n} grid fix${n === 1 ? "" : "es"}` },
  { id: "names", act: "names", has: t => !!t.names_from_dj && !t.names_wait, say: n => `${n} name${n === 1 ? "" : "s"} from ${DJ()}`,
    tip: () => `Files with no artist or title tags: writes ${DJ()}'s names into them (shows what changes first)` },
];
// A preview that found nothing to write: kind → what the bar counted then. It leaves them out until that changes.
const TRAY_NONE = {};
const traySig = (k, list) => JSON.stringify(list.filter(k.has).map(t => [t.path, t.cues_approved, t.grid_approved, t.names_from_dj, t.colour_set, t.colour_review?.marked, t.genre_set, t.key_set && t.key_pick]));
// Approved cues a write would leave alone, with a reason (webread.rs cues_wait). "done": they're in the DJ app already.
const trayStuck = list => list.filter(t => t.cues_approved && t.cues_wait && t.cues_wait !== "done");
function trayDraw() {
  const box = $("#tray"); if (!box) return;
  const list = S.tracks?.native;
  if (SNAP || S.lib !== "native" || !list) {
    if (!SNAP && S.lib === "native" && !list) getTracks("native").then(trayDraw, () => {});  // cleared by a write: count again
    return trayShow(false);
  }
  corrSync(list);
  const kinds = TRAY_KINDS.map(k => ({ ...k, n: list.filter(k.has).length })).filter(k => k.n && TRAY_NONE[k.id] !== traySig(k, list));
  const total = kinds.reduce((a, k) => a + k.n, 0), stuck = trayStuck(list);
  if (!total && !stuck.length) return trayShow(false);
  const sync = kinds.filter(k => k.step), own = kinds.filter(k => k.act);
  const key = JSON.stringify([kinds.map(k => [k.id, k.n]), stuck.map(t => [t.path, t.cues_wait])]);
  if (box.dataset.key !== key || box.hidden) {  // redrawn only when a count changed: the focus stays on its button
    box.dataset.key = key;
    box.innerHTML = `<span class="count" aria-hidden="true">${total || stuck.length}</span>
      <div class="what"><b>${total ? `${total} change${total === 1 ? "" : "s"} ready for ${esc(DJ())}` : `${stuck.length} track${stuck.length === 1 ? "" : "s"} to look at again`}</b>
        <div class="kinds">${kinds.map(k => `<span class="chip">${esc(k.say(k.n))}</span>`).join("")}${stuck.length ? `<a class="chip warn" href="#tracks?q=cues:approved" data-tip="${esc(stuck.slice(0, 6).map(t => `${t.title || t.filename}: ${t.cues_wait}`).join("\n"))}">cues on ${stuck.length} track${stuck.length === 1 ? "" : "s"}: ${stuck.every(t => /beat grid changed/.test(t.cues_wait)) ? "beat grid changed, approve again" : "can't be written, see why"}</a>` : ""}</div></div>
      ${total ? `<span class="small muted note-safe">Backed up first · undo after</span>` : ""}
      <span class="acts">${sync.length ? `<button class="primary" data-tray="sync" data-tip="${esc(`Shows what changes in ${DJ()} first (quit ${DJ()} to write): ${sync.map(k => k.say(k.n)).join(", ")}. One undo for all of it`)}">Review &amp; write…</button>` : ""}${own.map((k, i) =>
        `<button class="${!sync.length && !i ? "primary" : ""}" data-tray="${k.id}" data-tip="${esc(k.tip())}">${sync.length || own.length > 1 ? `Write ${esc(k.say(k.n))}…` : "Review &amp; write…"}</button>`).join("")}</span>`;
  }
  trayShow(true);
}
function trayShow(on) {
  const box = $("#tray");
  if (box.hidden === !on) return;
  box.hidden = !on; document.body.classList.toggle("has-tray", on);
}
// after a write from the tray: count again (the tracks list and Setup's counts changed), and offer Undo for a while
function trayAfter() { S.tracks = {}; SETUP = null; if (S.page === "colours") route(); else reloadList(); trayDraw(); }
// a preview from the bar found nothing for these kinds: count again, and what's still counted isn't there to write
async function trayNone(kinds) {
  if (!kinds.length) return;
  S.tracks = {};
  const list = await getTracks("native").catch(() => null); if (!list) return;
  for (const k of kinds) TRAY_NONE[k.id] = traySig(k, list);
  reloadList();
  trayDraw();
}
function trayToast(j) {
  toast(`Written to ${esc(DJ())}.`, j.undo ? [[`Undo…`, () => writeDialog(j.undo, {}, trayAfter)]] : []);
}
document.addEventListener("click", e => {
  const b = e.target.closest("[data-tray]"); if (!b) return;
  const kind = b.dataset.tray, list = S.tracks?.native || [];
  if (kind === "sync") {
    const ks = TRAY_KINDS.filter(k => k.step && list.some(k.has)), only = ks.map(k => k.step);
    // a step with nothing to do says so; any other reason it was skipped (a library it can't read) isn't "nothing"
    const none = s => s && !s.changed && (typeof s.skipped !== "string" || /^nothing/i.test(s.skipped));
    if (only.length) writeDialog("sync", { only }, trayAfter, trayToast, r => trayNone(ks.filter(k => none(r?.steps?.[k.step]))));
  } else {
    const k = TRAY_KINDS.find(x => x.id === kind);
    if (k) writeDialog(k.act, {}, trayAfter, trayToast, r => { if (nothingToDo(r)) trayNone([k]); });
  }
});
// A short message at the bottom with buttons, e.g. Undo after a write. It stays while the mouse or the focus is on it,
// goes after 10 s (or Escape, or ×). One at a time. `patient`: the 10 s start when someone uses the page.
function toast(html, buttons = [], patient = false) {
  document.querySelector(".toast")?.remove();
  const t = document.createElement("div"); t.className = "toast"; t.setAttribute("role", "status");
  t.innerHTML = `<span>${html}</span>${buttons.map(([label], i) => `<button data-t="${i}">${esc(label)}</button>`).join("")}<button class="x" aria-label="Close" data-t="x">×</button>`;
  document.body.appendChild(t);  // above the tray (and on a phone the tab bar and selection bar): style.css, from stack()
  let timer = 0;
  const go = () => { clearTimeout(timer); t.remove(); };
  const wait = () => { clearTimeout(timer); timer = setTimeout(() => { if (!t.matches(":hover, :focus-within")) go(); else wait(); }, 10000); };
  t.addEventListener("click", e => { const b = e.target.closest("[data-t]"); if (!b) return; go(); if (b.dataset.t !== "x") buttons[+b.dataset.t][1](); });
  t.addEventListener("keydown", e => { if (e.key === "Escape") { e.stopPropagation(); go(); } });
  if (patient) {
    const there = new AbortController();
    for (const k of ["pointermove", "pointerdown", "keydown", "wheel"]) addEventListener(k, () => { there.abort(); wait(); }, { signal: there.signal, passive: true });
  } else wait();
  return t;
}
// Setup's Recent changes: the last ten writes, the newest with its Undo (webhistory.rs)
let CHANGES = null;  // the last answer, shown at once when Setup draws again
async function recentChanges() {
  changesCard();
  try { CHANGES = (await api("history")).changes; } catch (e) { return; }
  changesCard();
}
function changesCard() {
  const box = $("#changes"); if (!box) return;
  box.hidden = !CHANGES?.length; if (box.hidden) return;
  const undo = CHANGES.find(c => c.undo);
  const row = c => `<li class="${c.undone ? "undone" : ""}"><span class="when num">${esc(HISTORY.when(c.at))}</span><span class="what">${esc(c.label)}${c.size ? ` <span class="muted">· ${esc(c.size)}</span>` : ""}${c.undone ? ` <span class="chip">undone</span>` : ""}</span>${c.undo ? `<button id="ch-undo" ${jobRunning() ? "disabled" : ""}>Undo…</button>` : ""}</li>`;
  box.innerHTML = `<h3>Recent changes</h3><div class="note" style="margin:0 0 6px">What the analyzer wrote into ${esc(DJ())} and your files. ${undo ? "Only the newest one can be undone." : "None of these can be undone here any more."}</div>
    <ul class="changes">${CHANGES.slice(0, 4).map(row).join("")}</ul>
    ${CHANGES.length > 4 ? `<details class="fold" data-more="changes" ${FOLDS.has("changes") ? "open" : ""}><summary>${CHANGES.length - 4} before that</summary><ul class="changes">${CHANGES.slice(4).map(row).join("")}</ul></details>` : ""}`;
  const b = $("#ch-undo"); if (b) b.onclick = () => undoChange(undo);
}
// Every way back is one the page has already: a job's own dialog, or what the cue, grid or edit undo sends
function undoChange(c) {
  const after = () => { S.tracks = {}; SETUP = null; trayDraw(); rerenderSetup(); reloadList(); };  // the dialog may end on another tab
  const its = c.backup ? { backup: c.backup } : {};  // this change's: the server refuses when another write was made since
  const way = { cues: ["/api/cues/undo", its], grids: ["/api/grid/undo", its], edit: ["/api/track/edit", { ...c.edit, undo: true }] }[c.undo];
  if (!way) return writeDialog(c.undo, its, after);
  const dlg = document.createElement("dialog"); dlg.className = "write"; document.body.appendChild(dlg);
  dlg.addEventListener("close", () => dlg.remove());
  dlg.innerHTML = `<h3>Undo</h3><div>${esc(c.label)}${c.size ? ` (${esc(c.size)})` : ""}, ${esc(HISTORY.when(c.at))}: put back as it was before.${c.undo === "edit" ? "" : ` What you approved waits to be written again.`} ${esc(DJ())} must be closed.</div>
    <div data-back></div><div class="err" hidden style="margin-top:8px"></div><div class="filters" style="margin-top:12px"><button class="primary" data-go>Undo it</button><button data-close>Close</button></div>`;
  dlg.querySelector("[data-close]").onclick = () => dlg.close();
  const go = dlg.querySelector("[data-go]"), err = dlg.querySelector(".err");
  go.onclick = async () => {
    go.disabled = true; err.hidden = true;
    try { await postJSON(way[0], way[1]); dlg.close(); after(); toast("Undone."); }
    catch (e) { go.disabled = false; err.textContent = forPage(e.message); err.hidden = false; recentChanges(); }  // another write since: the card shows it
  };
  if (c.undo !== "edit") undoTable("traktor_undo", dlg.querySelector("[data-back]"));
  dlg.showModal();
}
