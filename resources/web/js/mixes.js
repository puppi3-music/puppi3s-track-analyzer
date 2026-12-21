// ---------- mixes ----------
let LOGS = null;
async function getLogs(force) { if (!LOGS || force) LOGS = await api("saved"); return LOGS; }
const ago = t => new Date(t * 1000).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });
// Traktor names its recordings Recording_2026-10-27_14h57m24s: show when the set was played, then the file only if it says more.
const REC_NAME = /Recording_(\d{4})-(\d\d)-(\d\d)_(\d\d)h(\d\d)m/, VDJ_NAME = /VDJ-(\d{4})-(\d\d)-(\d\d)-(\d\d)_(\d\d) ?([AP]M)/i;
function recDate(name) {  // the date and time in a recording's name (Traktor's or VirtualDJ's), else null
  let m = (name || "").match(REC_NAME);
  if (m) return new Date(+m[1], m[2] - 1, +m[3], +m[4], +m[5]);
  m = (name || "").match(VDJ_NAME);
  return m ? new Date(+m[1], m[2] - 1, +m[3], m[4] % 12 + (m[6].toUpperCase() === "PM" ? 12 : 0), +m[5]) : null;
}
function mixTitle(f) {
  const t = recDate(f.recording);
  return t ? t.toLocaleString(undefined, { weekday: "short", day: "numeric", month: "short", year: "numeric", hour: "2-digit", minute: "2-digit" }) : f.recording || f.name;
}
const baseName = p => (p || "").split(/[\\/]/).pop();  // a path's last part, also a Windows one
const mixFile = f => { const stem = n => (n || "").replace(/\.[^.]+$/, ""); return recDate(f.recording) && stem(f.name) === stem(f.recording) ? "" : f.name; };
// The order of the Mixes list (kept in this browser): the server sends newest analysed first
const MIX_SORTS = { analysed: "Newest analysed", played: "Played, newest first", "played-old": "Played, oldest first", long: "Longest first", short: "Shortest first" };
const mixSort = () => { try { const v = localStorage.getItem("ta-mix-sort"); return MIX_SORTS[v] ? v : "analysed"; } catch (e) { return "analysed"; } };
const secs = t => (t || "").split(":").reduce((s, x) => s * 60 + (+x || 0), 0);  // "1:02:33" → seconds
function sortMixes(mixes, by) {  // a copy; ties (and mixes without a date or length) keep the newest analysed first
  const played = f => recDate(f.recording)?.getTime() ?? f.modified * 1000, k = {
    analysed: f => -f.modified, played: f => -played(f), "played-old": f => played(f), long: f => -secs(f.duration), short: f => secs(f.duration) || Infinity }[by];
  return k ? mixes.map((f, i) => [k(f), i, f]).sort((a, b) => a[0] - b[0] || a[1] - b[1]).map(x => x[2]) : mixes;
}
// A mix in the list as a thin strip, start to end (docs/UX.md A8): height = hype, colour = the track's; without a
// tracklist, the loudness in grey. f.strip comes with /api/saved: { at, end, hype, colour } or { at, end, lufs }.
const stripColour = c => typeof c === "string" ? c : c ? S.libs?.colours?.[Math.abs(c) - 1] || "" : "";
function mixStrip(f) {
  const p = f.strip; if (!p?.at?.length) return "";
  const v = p.hype ? p.hype.map(h => h == null ? null : h * 10) : (() => {
    const l = p.lufs.filter(x => x != null), lo = Math.min(...l) - 2, hi = Math.max(...l);
    return p.lufs.map(x => x == null ? null : (x - lo) / (hi - lo || 1) * 100);
  })();
  return `<div class="fp" aria-hidden="true">${v.map((h, i) => { const c = p.colour?.[i], name = stripColour(c);
    return `<i class="${h == null ? "none" : c < 0 ? "pred" : ""}" style="flex-grow:${Math.max(1, (p.at[i + 1] ?? p.end) - p.at[i])};${h == null ? "" : `height:${Math.round(Math.max(6, h))}%;`}${name && h != null ? `background:var(--c-${name.toLowerCase()})` : ""}"></i>`; }).join("")}</div>`;
}
function stripSums(p) {  // { mean, top, at (seconds), colours: the ones there longest, most first } of a strip with hype, else null
  if (!p?.hype) return null;
  const d = p.at.map((a, i) => Math.max(0, (p.at[i + 1] ?? p.end) - a)), by = {};
  let w = 0, sum = 0, top = null, at = 0;
  p.hype.forEach((h, i) => { if (h == null) return; w += d[i]; sum += h * d[i]; if (top == null || h > top) { top = h; at = p.at[i]; } });
  p.colour.forEach((c, i) => { const n = stripColour(c); if (n) by[n] = (by[n] || 0) + d[i]; });
  const all = Object.values(by).reduce((a, b) => a + b, 0);
  return { mean: w ? sum / w : top, top, at, colours: Object.entries(by).sort((a, b) => b[1] - a[1]).filter(([, n], i) => i < 2 && n >= all / 5).map(x => x[0]) };
}
const stripWords = f => {  // what the strip shows, in words: the row's tip, and read out with it
  const s = stripSums(f.strip); if (!s) return f.strip ? `Its loudness from start to end (no tracklist, so no hype or colours)${f.tracklist_skipped ? `\n${skippedText(f)}` : ""}` : "";
  return `Hype ${s.mean.toFixed(1)} on average, highest (${s.top.toFixed(1)}) at ${clockS(s.at)}${s.colours.length ? `\nMostly ${s.colours.join(" and ")}` : ""}`;
};
// Two mixes ticked in the list: side by side at #mixes/~compare/<id>/<id> (an id is "<folder number>/<file name>")
let MIX_TICKS = [], MIX_FOCUS = null;  // MIX_FOCUS: the tick to focus when the page is drawn again
const mixLink = id => `#mixes/${encodeURIComponent(id)}`;
const comparing = id => (id || "").match(/^~compare\/(\d+\/[^/]+)\/(\d+\/[^/]+)$/)?.slice(1) || null;
// The palette's way in: the mix, at track n's row of its tracklist (mixGo, once it's drawn)
let MIX_GO = null;
function openMix(id, n) {
  const h = mixLink(id);
  MIX_GO = n == null ? null : { id, n }; MIX_TAP = id;
  if (location.hash === h) route(); else location.hash = h;
}
function mixGo() {
  const go = MIX_GO; MIX_GO = null;
  const tr = go?.id === MIX_ID && go && document.querySelector(`#mix tr[data-mixn="${CSS.escape(String(go.n))}"]`); if (!tr) return;
  setupFolds(); tr.closest(".card").classList.remove("folded");  // also when you've folded the tracklist (that choice is kept)
  tr.classList.add("found"); tr.tabIndex = -1; tr.focus({ preventScroll: true }); tr.scrollIntoView({ block: "center" });
}
function mixTapped(id) {
  if (MIX_TAP === id && PHONE.matches) $("#mix").scrollIntoView({ block: "start" });
  MIX_TAP = null;
}
function tickMix(id, on) {
  const was = MIX_TICKS.length;
  MIX_TICKS = MIX_TICKS.filter(x => x !== id);
  if (on) MIX_TICKS = [...MIX_TICKS, id].slice(-2);  // a third takes the place of the one ticked first
  MIX_FOCUS = id;
  if (MIX_TICKS.length === 2) location.hash = `#mixes/~compare/${MIX_TICKS.map(encodeURIComponent).join("/")}`;
  else if (was === 2) location.hash = mixLink(MIX_TICKS[0]);
  else tickHint();
}
function tickHint() {
  document.querySelectorAll("[data-mixtick]").forEach(x => { x.checked = MIX_TICKS.includes(x.dataset.mixtick); });
  const h = $("#mx-hint"); if (h) h.textContent = MIX_TICKS.length === 1 ? "Tick one more to see the two side by side." : "";
}
let MIX_LIST = null;  // the list on the Mixes page: { files (its rows), ids (what's beside it), draw(L), swap(id), update(L, beside) }
let MIX_TAP = null;  // the mix tapped in it on a phone, scrolled to once it's drawn: the list is above it there
let MIX_LIST_Y = null;  // the list's own scroll (it scrolls on its own beside the mix on a wide screen), kept when the page is drawn anew
// An analysis ended: the list shows it. What's being looked at stays, unless it was that mix
async function refreshMixes() {
  if (S.page !== "mixes") return;
  const me = S.routeId, M = MIX_LIST; if (!M) return;
  let L; try { L = await getLogs(true); } catch (e) { return; }
  if (me !== S.routeId || M !== MIX_LIST) return;
  const what = MIXRUN.redraw(M.files, L.files, M.ids);
  if (what === "page" && !M.files.some(f => f.kind === "mix")) route();  // the first one: the page drawn anew
  else if (what) M.update(L, what === "page");  // the rows; what's beside them too if it was re-analysed
}
async function pageMixes(main, id) {
  MIX_LIST = null;
  const me = S.routeId, first = await getLogs(true);
  if (me !== S.routeId) return;
  let mixes = sortMixes(first.files.filter(f => f.kind === "mix"), mixSort()), pair = null, all = false, asked = id, shownDrop = false, lastL = first;
  // what's beside the list for the address's id: one mix, two compared, or All mixes (a link to a deleted one: the first)
  const pick = to => {
    let p = comparing(to);
    if (p && (p[0] === p[1] || !p.every(x => mixes.some(f => f.id === x)))) p = null;  // one was deleted
    MIX_TICKS = p || (MIX_TICKS.length === 2 ? [] : MIX_TICKS.filter(x => mixes.some(f => f.id === x)));
    MIX_PAIR = null; MIX_ID = null;
    if (!p && (!to || to !== "~all" && !mixes.some(f => f.id === to)) && mixes.length) to = mixes[0].id;
    pair = p; id = to; all = to === "~all";
    if (MIX_LIST) MIX_LIST.ids = pair || [id];
  };
  pick(id);
  main.innerHTML = `<div class="split">
    <div class="card list" id="drop" style="padding:8px"></div><div id="mix">${id ? skeleton("cards") : empty("No mix analysed yet",
      `Analyse a recorded DJ mix to see its genre, mood, a loudness timeline, a tracklist check against ${DJ()}'s history and clip ideas.
      ${SNAP ? "" : `<div style="margin:12px 0"><button class="primary" id="mx-new2">Analyse a mix…</button></div>`}`)}</div></div>`;
  $("#mx-new2")?.addEventListener("click", () => mixDialog());
  const box = $("#drop");
  // one part of the list (its head, rows, foot), replaced only when what's in it changes: the rest keeps its state and focus
  const part = (k, html) => {
    let el = box.querySelector(`:scope > [data-part="${k}"]`);
    if (!el) { el = document.createElement("div"); el.dataset.part = k; box.appendChild(el); }
    if (el._html !== html) el.innerHTML = el._html = html;
  };
  // what's open, on what's drawn: the row(s) beside, All mixes, the ticks
  const mark = () => {
    box.querySelectorAll(".mixrow a").forEach(a => a.classList.toggle("on", !shownDrop && (a.dataset.id === id || !!pair?.includes(a.dataset.id))));
    $("#mx-all")?.classList.toggle("on", all);
    tickHint();
  };
  const reveal = () => {  // the open mix in view in the list, the window left alone
    const on = box.querySelector(".mixrow a.on"); if (!on) return;
    const r = on.getBoundingClientRect(), b = box.getBoundingClientRect(); if (r.top < b.top || r.bottom > b.bottom) box.scrollTop += r.top - b.top - 40;
  };
  const drawList = L => {
    lastL = L;
    const byAnalysed = L.files.filter(f => f.kind === "mix"), sort = mixSort();
    mixes = sortMixes(byAnalysed, sort);
    MIX_LIST.files = L.files;
    const sets = new Set(mixes.map(f => f.recording || f.id)).size;  // the overview counts each recording once
    const seen = new Set(), older = new Set(byAnalysed.filter(f => f.recording && (seen.has(f.recording) || !seen.add(f.recording))).map(f => f.id));  // newest first: a later save of the same recording
    part("head", `<div class="filters" style="padding:4px 10px 8px;margin:0"><h3 style="margin:0">Mixes</h3><div class="spacer"></div>
        ${sets > 1 ? `<button id="mx-all" data-tip="What your mixes add up to: keys to check, mood as played, your sets by fifth">All ${sets} mixes</button>` : ""}
        ${SNAP ? "" : `<button class="primary" id="mx-new">Analyse a mix…</button>`}</div>
      ${mixes.length > 1 ? `<label class="inline small" style="padding:0 10px 6px">Sort <select id="mx-sort">${Object.entries(MIX_SORTS).map(([k, v]) => `<option value="${k}">${v}</option>`).join("")}</select></label>` : ""}
      <div class="small muted" id="mx-hint" role="status"></div>`);
    part("rows", mixes.map(f => `<div class="mixrow"><a href="${mixLink(f.id)}" data-id="${esc(f.id)}" ${f.strip ? `data-tip="${esc(stripWords(f))}"` : ""}><div>${esc(mixTitle(f))}${older.has(f.id) ? ` <span class="chip warn small" data-tip="The same recording is saved again, newer: All ${sets} mixes counts that one. Open this one and delete it if you don't need it.">older copy</span>` : ""}</div><div class="k">${esc([f.duration, mixFile(f)].filter(Boolean).join(" · "))}</div>${mixStrip(f)}${skippedLine(f) ? `<div class="k">${esc(skippedLine(f))}</div>` : ""}${f.strip ? `<span class="vh">${esc(stripWords(f))}</span>` : ""}</a>${mixes.length > 1 ? `<label class="mixtick" data-tip="Tick two mixes to see them side by side"><input type="checkbox" data-mixtick="${esc(f.id)}" aria-label="Compare ${esc(mixTitle(f))}"></label>` : ""}</div>`).join("") || `<div class="dim small" style="padding:10px">No mixes yet.</div>`);
    part("foot", `<div class="small dim" style="padding:10px">Saved in ${L.folders.map(f => `<span class="mono" title="${esc(f)}">${esc(baseName(f))}/</span>`).join(", ")}${SNAP ? "" : ` · <a href="#" id="pick" style="display:inline;padding:0">Open a saved result…</a>`}<input type="file" id="file" accept=".json,.txt" hidden></div>`);
    if ($("#mx-sort")) $("#mx-sort").value = sort;  // set, not drawn: the menu stays, and its focus
    mark();
    dropZone(box, $("#file"), $("#pick"), data => {
      shownDrop = true; MIX_ID = null; MIX_LIST.ids = null;  // not a saved analysis: nothing of another mix's to play or export
      mark();
      $("#mix").innerHTML = data.type === "dj_mix" ? renderMix(data) : `<div class="card tree">${tree(data)}</div>`;
    }, SNAP ? null : mixDialog);  // a recording dropped on the list: analyse it
  };
  // the list's controls, once: they keep working when a part is drawn again
  box.addEventListener("click", e => {
    if (e.target.closest("#mx-new")) mixDialog();
    if (e.target.closest("#mx-all")) { MIX_TAP = all ? null : "~all"; location.hash = all && mixes.length ? mixLink(mixes[0].id) : "#mixes/~all"; }
    const a = e.target.closest(".mixrow a");
    if (a) { MIX_TAP = a.dataset.id; if (a.getAttribute("href") === location.hash) mixTapped(a.dataset.id); }  // it's open already
  });
  box.addEventListener("change", e => {
    if (e.target.id === "mx-sort") { try { localStorage.setItem("ta-mix-sort", e.target.value); } catch (err) {} drawList(lastL); reveal(); }  // the rows only
    else if (e.target.dataset.mixtick) tickMix(e.target.dataset.mixtick, e.target.checked);
  });
  box.onscroll = () => { MIX_LIST_Y = box.scrollTop; };
  // what's beside the list drawn again, the list as it is (shown: false when it isn't a saved mix's place to go)
  const showAgain = () => {
    shownDrop = false; mark();
    $("#mix").setAttribute("aria-busy", "true");
    if (!PHONE.matches) scrollTo({ top: 0, behavior: "instant" });  // from its top; on a phone mixTapped scrolls to it
    show().finally(() => $("#mix")?.removeAttribute("aria-busy"));
  };
  // Another address on the Mixes page (route() asks before drawing the page anew): another mix, two compared or All
  // mixes beside the list, which stays as it is. false: the page is drawn anew (the same address again: a refresh;
  // no mixes yet)
  const swap = to => {
    if (to === asked || !mixes.length) return false;
    asked = to; MIX_FOCUS = null; pick(to); showAgain();  // a tick ticked keeps its focus: it's still there
    return true;
  };
  // the list read again (an analysis ended, one deleted): its rows drawn again, and what's beside it if it changed
  const update = (L, beside) => { drawList(L); pick(asked); mark(); if (beside) showAgain(); };
  MIX_LIST = { files: first.files, ids: pair || [id], draw: drawList, swap, update };
  drawList(first);
  if (MIX_LIST_Y != null) box.scrollTop = MIX_LIST_Y;
  reveal();
  if (MIX_FOCUS) { [...main.querySelectorAll("[data-mixtick]")].find(x => x.dataset.mixtick === MIX_FOCUS)?.focus({ preventScroll: true }); MIX_FOCUS = null; }
  await show();
  async function show() {  // the mix (or two, or All mixes) beside the list
    if (!id) return;
    const me = S.routeId;  // a newer click wins over a slower earlier answer
    if (pair) {
      try {
        const two = await Promise.all(pair.map(async x => ({ f: mixes.find(m => m.id === x), d: await api("saved-file", { id: x }) })));
        if (me !== S.routeId || shownDrop) return;
        MIX_PAIR = two; MIX_ID = null;
        $("#mix").innerHTML = renderPair();
        if (PHONE.matches) $("#mix").scrollIntoView({ block: "start" });
      } catch (e) { if (me === S.routeId && !shownDrop) $("#mix").innerHTML = errBox(e); }
      return;
    }
    let d; try { d = all ? await api("mixes-report") : await api("saved-file", { id }); if (me === S.routeId && !shownDrop) MIX_ID = id, $("#mix").innerHTML = all ? renderMixReport(d) : renderMix(d); }
    catch (e) { if (me === S.routeId && !shownDrop) $("#mix").innerHTML = errBox(e); }
    const f = mixes.find(x => x.id === id), head = $("#mix .page-head");
    if (f && head && !SNAP && me === S.routeId && !shownDrop) {
      head.insertAdjacentHTML("beforeend", `<div class="head-btns">${d?.type === "dj_mix" ? peakBtn() : ""}${d?.copies ? `<button data-mixtrans="${esc(id)}" data-tip="Makes a WAV, FLAC or MP3 of the recording, ready to upload">Transcode…</button>` : ""}${f.recording ? `<button id="mx-again" data-tip="Analyse ${esc(f.recording)} again with today's models and options: ${f.name === f.recording.replace(/\.[^.]+$/, "") + ".json" ? "the new result replaces this one" : "the new result is saved as well, and this one shows as an older copy"}">Reanalyse…</button>` : ""}<button id="mx-del" data-tip="Moves ${esc(f.name)} to ${esc(baseName(f.folder))}/deleted/: gone from this list, and you can move it back">Delete…</button></div>`);
      $("#mx-again")?.addEventListener("click", () => mixDialog(null, id, MIXRUN.was(d)));
      $("#mx-del").onclick = async () => {
        if (!confirm(`Delete this analysis of ${mixTitle(f)}?\n\n${f.name} moves to ${f.folder}${/\\/.test(f.folder) ? "\\" : "/"}deleted. The recording itself isn't touched.`)) return;
        try { await postJSON("/api/saved-file/delete", { id }); } catch (e) { $("#mix").insertAdjacentHTML("afterbegin", errBox(e)); return; }
        LOGS = null;
        const L = await getLogs(true).catch(() => null);
        if (!L?.files.some(x => x.kind === "mix") || MIX_LIST?.draw !== drawList) { MIX_LIST = null; route(); return; }  // none left: the page drawn anew
        drawList(L);  // the rows without it; the first one left beside them
        if (location.hash === mixLink(mixes[0].id)) update(L, true); else location.hash = mixLink(mixes[0].id);
      };
    }
    if (me === S.routeId && !shownDrop) { mixTapped(id); mixGo(); }
  }
}
// Pick one of Traktor's recordings and analyse it as a job; the result is saved where the Mixes tab looks.
// again: the id of a saved analysis, whose recording comes ticked (Reanalyse on a mix's page);
// was: what that analysis was made with (MIXRUN.was), so its options come as they were
async function mixDialog(file, again, was = {}) {
  const dlg = document.createElement("dialog"); dlg.className = "write"; document.body.appendChild(dlg);
  dlg.addEventListener("close", () => dlg.remove());
  dlg.innerHTML = `<h3>Analyse a mix</h3><div class="loading">Looking for your recordings…</div>`; dlg.showModal();
  let R;
  try { R = await api("recordings"); } catch (e) { dlg.innerHTML = `<h3>Analyse a mix</h3>${errBox(e)}<div class="filters" style="margin-top:12px"><button data-close>Close</button></div>`; dlg.querySelector("[data-close]").onclick = () => dlg.close(); return; }
  const recs = R.recordings, mine = again ? recs.findIndex(r => r.saved.includes(again)) : -1,
    first = again ? mine : recs.findIndex(r => !r.saved.length);
  const rec = again && (LOGS?.files || []).find(x => x.id === again)?.recording || "", noExt = n => n.replace(/\.[^.]+$/, "");
  const gone = mine < 0 ? rec : "";  // not in a DJ app's Recordings folder
  dlg.innerHTML = `<h3>${again ? "Analyse again" : "Analyse a mix"}</h3>
    ${gone ? `<div class="note">${esc(gone)} isn't in Traktor's or Rekordbox's Recordings folder: drop it below or choose its file to analyse it again.</div>` : ""}
    <div class="small muted" title="${esc(R.folders.join("\n"))}">${R.folders.length ? "Recordings longer than 12 minutes (Traktor's and Rekordbox's Recordings folders)" : "No Traktor or Rekordbox Recordings folder found: drop your mix below or choose its file"}; tick several to analyse them one after another${recs.some(r => !r.saved.length) ? ` · <a href="#" id="mx-new-all">tick all not analysed yet</a>` : ""}</div>
    <div class="list" style="max-height:300px;overflow-y:auto;margin:6px 0">${recs.map((r, i) => `<label class="inline" style="display:flex;padding:4px 2px;white-space:normal">
      <input type="checkbox" name="mx-rec" value="${i}" ${i === (again ? first : Math.max(first, 0)) ? "checked" : ""}><span style="overflow-wrap:anywhere">${esc(mixTitle({ recording: r.name }))}
      ${r.saved.length ? `<span class="chip good">analysed</span>` : ""}<br><span class="dim small">${r.seconds ? mmss(r.seconds) + " · " : ""}${esc(r.name)}</span></span></label>`).join("") || `<div class="dim small">No recordings found.</div>`}</div>
    <div class="drop" id="mx-drop" style="margin-top:8px;padding:12px">Or drop a mix here, or <a href="#" id="mx-pick">choose a file</a></div><input type="file" id="mx-file" accept="audio/*,${[...AUDIO_EXTS].join(",")}" hidden>
    <div style="margin-top:10px"><label class="inline" style="white-space:normal"><input type="checkbox" id="mx-tl" checked> Check each against ${DJ()}'s history of that session <span class="dim small">(skipped, with a note, when there's none)</span></label><br>
      <div id="mx-startrow" style="margin:2px 0 4px 22px"><label class="inline" style="white-space:normal;flex-wrap:wrap">Started at <input type="datetime-local" step="1" id="mx-start"> <span class="dim small">only for a recording whose name doesn't say (Traktor's do)</span></label></div>
      <div id="mx-sarow" style="margin:2px 0 4px 0"><label class="inline" style="white-space:normal"><input type="checkbox" id="mx-sa" checked> Find possible sub-mixes: long blends where both tracks play near full level, to post as their own track</label><br>
        <div class="inline" style="flex-wrap:wrap;gap:4px 12px;margin:2px 0 2px 22px" id="mx-sast"><span>How you mix:</span>
          <label class="inline" style="white-space:normal"><input type="radio" name="mx-sast" value="blend"${was.clean ? "" : " checked"}> I blend most of the time <span class="dim small">(a track counts as playing up to 12 dB below full level)</span></label>
          <label class="inline" style="white-space:normal"><input type="radio" name="mx-sast" value="clean"${was.clean ? " checked" : ""}> Clean changes <span class="dim small">(up to 6 dB: only blends with both tracks near full level)</span></label></div>
        <label class="inline" style="white-space:normal;margin-left:22px"><input type="checkbox" id="mx-sas"${was.separated ? " checked" : ""}> Separate tracks without a stem file <span class="dim small">(slow: a few minutes per track; without it they're measured whole)</span></label><br>
        <label class="inline" style="white-space:normal;margin-left:22px"><input type="checkbox" id="mx-sar" checked> Also solo reworks <span class="dim small">(one track alone, played changed: EQ, stems, re-arranged)</span></label></div>
      <label class="inline" style="white-space:normal"><input type="checkbox" id="mx-hl" checked> Suggest clips for social media: the 2 best 40-second stretches, where a drop lands after a build</label></div>
    <div class="note">Takes a minute or two per hour of music. It only reads the recordings; each result is added to your mixes when it's done${jobRunning() && JOB.job.action === "analyze_mix" ? ", after the mix being analysed now" : ""}.</div>
    <div class="filters" style="margin-top:12px"><button class="primary" id="mx-go">Analyse</button><button data-close>Close</button><span class="small" id="mx-msg"></span></div>`;
  dlg.querySelector("[data-close]").onclick = () => dlg.close();
  let dropped = null;  // a File from the drop zone (the browser gives its contents, never its path)
  // Closed while it's copied over: stop. `copied`: where a copy is that no job has taken yet, deleted again
  let copied = "";
  const stop = new AbortController(), dropCopy = () => { if (copied) postJSON("/api/mix-upload/discard", { path: copied }).catch(() => {}); copied = ""; };
  dlg.addEventListener("close", () => { stop.abort(); dropCopy(); });
  const zone = $("#mx-drop"), input = $("#mx-file"), zoneText = zone.innerHTML;
  const choose = f => {
    if (!f) return;
    if (!isAudio(f)) { $("#mx-msg").innerHTML = `<span class="err">${esc(f.name)} isn't an audio file</span>`; return; }
    dropped = f; $("#mx-msg").textContent = "";
    dlg.querySelectorAll("input[name=mx-rec]").forEach(r => { r.checked = false; });
    count();
    zone.innerHTML = `✓ <b>${esc(f.name)}</b> <span class="dim small">${(f.size / 1e6).toFixed(0)} MB</span> · <a href="#" id="mx-pick">choose another</a>`;
    $("#mx-pick").onclick = e => { e.preventDefault(); input.click(); };
  };
  $("#mx-pick").onclick = e => { e.preventDefault(); input.click(); };
  input.onchange = () => choose(input.files[0]);
  zone.ondragover = e => { e.preventDefault(); zone.classList.add("over"); };
  zone.ondragleave = () => zone.classList.remove("over");
  zone.ondrop = e => { e.preventDefault(); zone.classList.remove("over"); choose(e.dataTransfer.files[0]); };
  const picked = () => [...dlg.querySelectorAll("input[name=mx-rec]:checked")].map(r => recs[+r.value].path);
  const count = () => {
    const n = dropped ? 1 : picked().length;
    $("#mx-go").textContent = n > 1 ? `Analyse ${n} mixes` : "Analyse"; $("#mx-go").disabled = !n;
    $("#mx-startrow").hidden = n !== 1 || !$("#mx-tl").checked;  // one start time is for one recording
    const own = !!was.start && n === 1 && (dropped ? noExt(dropped.name) === noExt(rec) : mine >= 0 && picked()[0] === recs[mine].path);
    const box = $("#mx-start");  // when the analysis says it started, unless you type another; not for another recording
    if (own && !box.value) box.value = was.start; else if (!own && box.value && box.value === was.start) box.value = "";
    $("#mx-sarow").hidden = !$("#mx-tl").checked;  // the pieces are found from the tracklist
    $("#mx-sas").disabled = $("#mx-sar").disabled = !$("#mx-sa").checked;
    dlg.querySelectorAll("input[name=mx-sast]").forEach(r => { r.disabled = !$("#mx-sa").checked; });
  };
  $("#mx-tl").addEventListener("change", count); $("#mx-sa").addEventListener("change", count);
  dlg.querySelectorAll("input[name=mx-rec]").forEach(r => r.addEventListener("change", () => {
    if (dropped) { dropped = null; zone.innerHTML = zoneText; $("#mx-pick").onclick = e => { e.preventDefault(); input.click(); }; }
    count();
  }));
  choose(file); count();
  if (again && mine >= 0) dlg.querySelectorAll("input[name=mx-rec]")[mine].scrollIntoView({ block: "nearest" });
  $("#mx-new-all")?.addEventListener("click", e => {
    e.preventDefault();
    dlg.querySelectorAll("input[name=mx-rec]").forEach(r => { r.checked = !recs[+r.value].saved.length; });
    if (dropped) { dropped = null; zone.innerHTML = zoneText; $("#mx-pick").onclick = ev => { ev.preventDefault(); input.click(); }; }
    count();
  });
  $("#mx-go").onclick = async () => {
    const files = dropped ? [] : picked(), go = $("#mx-go"), msg = $("#mx-msg");
    if (!dropped && !files.length) return;
    go.disabled = true; msg.textContent = "Starting…";
    let file = files[0] || "";
    if (dropped) {
      try {
        file = (await postJSON("/api/recordings/find", { name: dropped.name, size: dropped.size })).path;
        if (!file && dlg.open) file = copied = await uploadMix(dropped, pct => { msg.textContent = `Copying it over… ${pct}%`; }, stop.signal);
      } catch (e) { go.disabled = false; msg.innerHTML = `<span class="err">${esc(e.message)}</span>`; return; }
      if (!dlg.open) return dropCopy();  // closed meanwhile: nothing to analyse
    }
    let j;
    const queued = jobRunning() && JOB.job.action === "analyze_mix";  // goes after the one running: no waiting here
    const start = $("#mx-startrow").hidden ? "" : $("#mx-start").value;
    const opts = { ...(files.length > 1 ? { files } : { file, start }), tracklist: $("#mx-tl").checked, highlights: $("#mx-hl").checked,
      standalone: $("#mx-sa").checked, standalone_separate: $("#mx-sa").checked && $("#mx-sas").checked,
      standalone_solo: $("#mx-sar").checked, standalone_style: dlg.querySelector("input[name=mx-sast]:checked")?.value || "blend" };
    if (queued) {
      try { await postJSON("/api/jobs/start", { action: "analyze_mix", options: opts }); copied = ""; await jobPoll(); dlg.close(); }
      catch (e) { go.disabled = false; msg.innerHTML = `<span class="err">${esc(e.message)}</span>`; }
      return;
    }
    const ran = closeOnRun(dlg);
    try { j = await startJob("analyze_mix", opts, false, id => { copied = ""; ran(id); }); }
    catch (e) { go.disabled = false; msg.innerHTML = `<span class="err">${esc(e.message)}</span>`; return; }
    if (j.error) { go.disabled = false; msg.innerHTML = `<span class="err">${esc(forPage(j.error))}</span>`; return; }  // shown here if it failed at once
    dlg.close();  // one that was done before it was seen running
    if (S.page !== "mixes") return;
    const stem = n => n.replace(/\.[^.]+$/, ""), name = stem(baseName(file)), L = await getLogs(true);
    if (S.page !== "mixes") return;  // went to another tab while the list loaded
    const f = L.files.find(x => x.kind === "mix" && stem(x.recording || "") === name), to = f ? `#mixes/${encodeURIComponent(f.id)}` : "#mixes";
    if (location.hash === to) route(); else location.hash = to;
  };
}
const AUDIO_EXTS = new Set([".mp3", ".wav", ".flac", ".aiff", ".aif", ".m4a", ".ogg", ".opus", ".wma"]);  // = analysis.AUDIO_EXTS
// A mix that isn't one of Traktor's recordings, copied to the server for the analysis
const uploadMix = (file, onPct, signal) => uploadFile("/api/mix-upload", file, onPct, signal);
// A file copied to the server (XHR: fetch reports no upload progress); gives the copy's path
function uploadFile(url, file, onPct, signal) {
  return new Promise((ok, fail) => {
    const x = new XMLHttpRequest();
    signal.addEventListener("abort", () => x.abort());
    x.onabort = () => fail(new Error("The upload was stopped"));
    x.open("POST", `${url}?name=${encodeURIComponent(file.name)}`);
    x.setRequestHeader("X-Track-Analyzer", "upload");
    x.upload.onprogress = e => e.lengthComputable && onPct(Math.round(e.loaded / e.total * 100));
    x.onload = () => { let d; try { d = JSON.parse(x.responseText); } catch (e) { d = { error: `The server answered ${x.status}` }; } d.path ? ok(d.path) : fail(new Error(forPage(d.error || "Upload failed"))); };
    x.onerror = () => fail(new Error("The upload was cut off"));
    x.send(file);
  });
}
const isAudio = f => AUDIO_EXTS.has((f.name.match(/\.[^.]+$/) || [""])[0].toLowerCase());
function dropZone(zone, input, pick, onData, onAudio) {
  const read = file => { if (isAudio(file)) { onAudio ? onAudio(file) : alert(`${file.name} is audio, not a saved JSON result`); return; } const fr = new FileReader(); fr.onload = () => { try { const txt = fr.result, i = txt.indexOf("{"); onData(JSON.parse(txt.slice(i, findEnd(txt, i)))); } catch (e) { alert("Not a JSON file: " + e.message); } }; fr.readAsText(file); };
  if (pick) pick.onclick = e => { e.preventDefault(); input.click(); };
  input.onchange = () => input.files[0] && read(input.files[0]);
  zone.ondragover = e => { e.preventDefault(); zone.classList.add("over"); };
  zone.ondragleave = () => zone.classList.remove("over");
  zone.ondrop = e => { e.preventDefault(); zone.classList.remove("over"); e.dataTransfer.files[0] && read(e.dataTransfer.files[0]); };
}
function findEnd(txt, i) { // end of the first JSON object (stderr may follow it in a teed file)
  let depth = 0, str = false;
  for (let k = i; k < txt.length; k++) {
    const c = txt[k];
    if (str) { if (c === "\\") k++; else if (c === '"') str = false; continue; }
    if (c === '"') str = true; else if (c === "{" || c === "[") depth++; else if ((c === "}" || c === "]") && --depth === 0) return k + 1;
  }
  return txt.length;
}
const toSec = s => { if (s == null) return null; const p = String(s).split(":").map(Number); return p.reduce((a, b) => a * 60 + b, 0); };
function keyChip(t) {
  const k = t.key_check; if (!k) return "";
  const cls = k === "match" ? "good" : /one step|neighbour|close/.test(k) ? "warn" : /short|unknown/.test(k) ? "" : "bad";
  return `<span class="chip ${cls}">${esc(k)}</span>`;
}
// Which of the set's tracks plays in each timeline segment, from the tracklist: a track is the main one from its start
// (+ the measured blend lag) to the next one's. Per segment: hype weighted by time, the colour of the track there longest.
function trackSpans(d) {
  const tracks = d.tracklist?.tracks || [], lib = d.library || {}, lag = d.tracklist?.keylock?.blend_lag_seconds || 0;
  return tracks.map((t, i) => ({ t, lib: lib[t.n], a: toSec(t.start) + lag, b: i + 1 < tracks.length ? toSec(tracks[i + 1].start) + lag : Infinity }));
}
function segmentPlays(d) {
  const spans = trackSpans(d);
  return (d.timeline || []).map(s => {
    const a = toSec(s.start), b = toSec(s.end);
    const here = spans.map(x => ({ ...x, o: Math.min(b, x.b) - Math.max(a, x.a) })).filter(x => x.o > 0 && x.lib);
    const rated = here.filter(x => x.lib.hype != null), w = rated.reduce((n, x) => n + x.o, 0);
    const main = here.slice().sort((x, y) => y.o - x.o)[0];
    return { hype: w ? rated.reduce((n, x) => n + x.o * x.lib.hype, 0) / w : null, colour: main?.lib.colour, guessed: main?.lib.guessed,
      tracks: here.sort((x, y) => x.a - y.a).map(x => `${x.t.title || ""}${x.lib.hype != null ? ` · hype ${x.lib.hype}` : ""}${x.lib.colour ? ` · ${x.lib.colour}${x.lib.guessed ? "?" : ""}` : ""}`) };
  });
}
let MIX_PAIR = null;  // the two mixes side by side: [{ f: the list's row, d: the analysis }]
let MIX_SHOWN = null;  // the mix on screen, drawn again when the timeline's view changes
let MIX_SEL = null;  // the genre, style or mood clicked in it: {kind: "genre" | "style" | "mood", label}
const toMax = v => { const m = Math.max(0, ...v.filter(x => x != null)); return v.map(x => x == null ? null : m ? x / m : 0); };
// How strongly each timeline segment has it, 0-1 against the strongest segment (null: not measured there): genre = the
// segment's own; style = its score among the segment's top 3; mood = the share of the segment that sounds it
const segSelValue = (s, sel) => sel.kind === "genre" ? (s.dj_genre ? +(s.dj_genre === sel.label) : null)
  : sel.kind === "mood" ? s.mood?.[sel.label] ?? null
  : s.styles ? +((s.styles.map(x => x.match(/^(.*) ([\d.]+)$/)).find(m => m && m[1] === sel.label) || [])[2] || 0) : null;
const mixSelStrength = (d, sel) => toMax((d.timeline || []).map(s => segSelValue(s, sel)));
// Each tracklist row's: its heard genre for a genre, else the segments' values over its main stretch, time-weighted
// (`value`, as in the segments), against the strongest track (`strength`)
function trackSelStrength(d, sel) {
  const tl = d.timeline || [];
  const value = trackSpans(d).map(({ t, a, b }) => {
    if (sel.kind === "genre") return +((t.genre || t.library_genre) === sel.label);
    let w = 0, n = 0;
    tl.forEach(s => { const o = Math.min(b, toSec(s.end)) - Math.max(a, toSec(s.start)), v = segSelValue(s, sel); if (o > 0 && v != null) { w += o; n += o * v; } });
    return w ? n / w : null;
  });
  return { value, strength: toMax(value) };
}
const mixView = () => { try { return localStorage.getItem("ta-mix-view") || "hype"; } catch (e) { return "hype"; } };
// Draw the mix again in place: its buttons (pageMixes adds them) and the sub-mixes (edges moved, names and link picked, a
// preview playing) stay the same elements, the other folds stay open or closed, and the clicked element's tip goes
function redrawMix(b) {
  const box = b.closest("#mix, #fview"); if (!box) return;
  const open = [...box.querySelectorAll("details")].map(x => x.open), btns = box.querySelector(".head-btns"), sa = box.querySelector("#sa");
  box.innerHTML = MIX_PAIR ? renderPair() : renderMix(MIX_SHOWN);
  if (btns) box.querySelector(".page-head")?.append(btns);
  if (sa) box.querySelector("#sa")?.replaceWith(sa);
  box.querySelectorAll("details").forEach((x, i) => { x.open = open[i] ?? x.open; });
  if (b.dataset.mixview) box.querySelector(`[data-mixview="${b.dataset.mixview}"]`)?.focus();
  tip.style.display = "none";
}
document.addEventListener("click", e => {
  const b = e.target.closest("[data-mixview]"); if (!b || !MIX_SHOWN && !MIX_PAIR) return;
  try { localStorage.setItem("ta-mix-view", b.dataset.mixview); } catch (err) {}
  redrawMix(b);
});
document.addEventListener("click", e => {
  const b = e.target.closest("[data-mixsel]"); if (!b || !MIX_SHOWN) return;
  const sel = JSON.parse(b.dataset.mixsel);
  MIX_SEL = MIX_SEL && MIX_SEL.kind === sel.kind && MIX_SEL.label === sel.label ? null : sel;
  redrawMix(b);
});
// A track's mood as played (top two), with the tempo view's and its own-tempo moods in the tip
function moodCell(t) {
  const h = t.heard_mood; if (!h) return "";
  const top = Object.entries(h).sort((a, b) => b[1] - a[1]).slice(0, 2);
  const line = (name, m) => m ? `\n${name}: ${Object.entries(m).map(([k, v]) => `${k} ${pct(v)}`).join(" · ")}` : "";
  return `<span class="small" data-tip="${esc(`Mood as played${line("as played", h)}${line(`tempo view${t.view_bpm ? ` (${t.view_bpm} BPM)` : ""}`, t.view_mood)}${line("own tempo", t.own_mood)}${t.view_genre ? `\nview genre: ${t.view_genre}` : ""}`)}">${top.map(([k, v]) => `${esc(k)} ${pct(v)}`).join("<br>")}</span>`;
}
// Time labels under a timeline: marks = [[0..1, text]], end = the label at the right edge. A label runs over the empty
// space after it; on a phone every other one hides, and those near the end (they'd overlap it).
function tlAxis(marks, end) {
  const keep = marks.filter(([x]) => x < 0.9);
  return `<div class="tl-x">${keep.map(([x, t], k) => `<span class="${[k % 2 ? "alt" : "", x > 0.75 ? "late" : ""].join(" ").trim()}" style="left:${(x * 100).toFixed(2)}%">${esc(t)}</span>`).join("")}${end != null ? `<span class="end">${esc(end)}</span>` : ""}</div>`;
}
// Your sets stretched to the same length (mixreport.shape): bars = the mean per slice, a faint line per mix
let SHAPE_SHOWN = null, SHAPE_PICK = null;  // SHAPE_PICK: the set whose own line is drawn (its file)
function shapeTimeline(sh) {
  const n = sh.slices, canHype = sh.hype.some(x => x.value != null), view = canHype ? mixView() : "loudness";
  const key = view === "hype" ? "hype" : "lufs", all = [...sh[key].map(x => x.value), ...sh.mixes.flatMap(m => m[key] || [])].filter(v => v != null);
  const lo = Math.min(...all) - 2, hi = Math.max(...all);
  const h = v => v == null ? null : view === "hype" ? v * 10 : (v - lo) / (hi - lo || 1) * 100;
  const step = 100 / n, val = v => v == null ? "–" : view === "hype" ? fmt(v, 1) : `${fmt(v, 1)} LUFS`;
  const name = m => mixTitle({ recording: m.file });
  // per slice the sets, highest first; with many, the 3 highest and 3 lowest
  const perSet = i => {
    const rows = sh.mixes.filter(m => m[key]?.[i] != null).sort((a, b) => b[key][i] - a[key][i])
      .map(m => `${name(m)}: ${val(m[key][i])}${m.colour[i] && view === "hype" ? ` · ${m.colour[i]}` : ""}`);
    return rows.length > 8 ? [...rows.slice(0, 3), `… ${rows.length - 6} more …`, ...rows.slice(-3)] : rows;
  };
  const bar = (x, i) => {
    const c = sh.colour[i], tip = `${Math.round(i * step)}–${Math.round((i + 1) * step)}% of the set\n${view === "hype" ? "hype" : "loudness"} ${val(x.value)} · average of ${x.mixes} ${x.mixes === 1 ? "set" : "sets"}${c ? `\nmostly ${c}` : ""}\n`
      + perSet(i).join("\n");
    return x.value == null ? `<div class="seg none" data-tip="${esc(tip)}"></div>`
      : `<div class="seg" style="height:${h(x.value)}%;${c ? `background:var(--c-${c.toLowerCase()});` : ""}" data-tip="${esc(tip)}"></div>`;
  };
  // per slice, a line from the lowest set to the highest, with caps; a halo keeps it readable on any bar colour
  const range = i => {
    const v = sh.mixes.map(m => m[key]?.[i]).filter(x => x != null);
    if (v.length < 2) return "";
    const y0 = 100 - h(Math.max(...v)), y1 = 100 - h(Math.min(...v)), x = i + 0.5;
    const d = `<line x1="${x}" y1="${y0}" x2="${x}" y2="${y1}"/><line x1="${x - 0.12}" y1="${y0}" x2="${x + 0.12}" y2="${y0}"/><line x1="${x - 0.12}" y1="${y1}" x2="${x + 0.12}" y2="${y1}"/>`;
    return `<g class="halo">${d}</g><g class="range">${d}</g>`;
  };
  // the picked set's own line, broken where it has no value (before the first track, or only unknown tracks)
  const pick = sh.mixes.find(m => m.file === SHAPE_PICK);
  const line = m => (m[key] || []).reduce((runs, v, i) => { if (v == null) runs.push([]); else runs[runs.length - 1].push(`${i + 0.5},${100 - h(v)}`); return runs; }, [[]])
    .filter(r => r.length > 1).map(r => `<polyline class="halo" points="${r.join(" ")}"/><polyline class="one" points="${r.join(" ")}"/>`).join("");
  const used = [...new Set(sh.colour.filter(Boolean))].slice(0, 4);
  return `<div class="filters" style="margin-bottom:2px"><h3 style="margin:0">Your sets start to end <span class="dim small">(${sh.mixes.length} ${sh.mixes.length === 1 ? "set" : "sets"} stretched to the same length)</span></h3><div class="spacer"></div>
      ${canHype ? `<div class="seg-toggle"><button data-shapeview="hype" class="${view === "hype" ? "on" : ""}">Hype</button><button data-shapeview="loudness" class="${view === "loudness" ? "on" : ""}">Loudness</button></div>` : ""}</div>
    <div class="dim small" style="margin-bottom:8px">${view === "hype" ? "Hype 1-10" : "Loudness"} per ${Math.round(step)}% of the set: 50% is the middle of every set, whatever its length. Hover a bar for each set.</div>
    <div class="tl-wrap"><div class="timeline">${sh[key].map(bar).join("")}</div>
      <svg viewBox="0 0 ${n} 100" preserveAspectRatio="none" aria-hidden="true">${sh[key].map((x, i) => range(i)).join("")}${pick ? line(pick) : ""}</svg></div>
    ${tlAxis([0, 0.25, 0.5, 0.75].map(x => [x, `${x * 100}%`]), "100%")}
    <div class="tl-key">
      <div class="sw">${(used.length ? used : [null]).map((c, i) => `<i style="height:${[60, 100, 75, 45][i]}%;background:${c ? `var(--c-${c.toLowerCase()})` : "var(--bar)"}"></i>`).join("")}</div>
      <div><b>Bar</b>: the average ${view === "hype" ? "hype" : "loudness"} of your sets there${used.length ? `; its colour is the ${DJ()} colour played there most` : ""}</div>
      <svg viewBox="0 0 26 16" aria-hidden="true"><g class="halo"><line x1="13" y1="2" x2="13" y2="14"/><line x1="9" y1="2" x2="17" y2="2"/><line x1="9" y1="14" x2="17" y2="14"/></g><g class="range"><line x1="13" y1="2" x2="13" y2="14"/><line x1="9" y1="2" x2="17" y2="2"/><line x1="9" y1="14" x2="17" y2="14"/></g></svg>
      <div><b>Range</b>: from your lowest set to your highest there. Short: your sets agree; long: they don't, so read the bar loosely</div>
      <svg viewBox="0 0 26 16" aria-hidden="true"><polyline points="1,12 9,5 17,10 25,3" style="fill:none;stroke:var(--accent);stroke-width:2.5"/></svg>
      <div class="sets"><span>Show one set:</span>${sh.mixes.map(m => `<button data-shapepick="${esc(m.file)}" class="${m.file === SHAPE_PICK ? "on" : ""}">${esc(name(m))}</button>`).join("")}</div>
    </div>`;
}
document.addEventListener("click", e => {
  const b = e.target.closest("[data-shapeview], [data-shapepick]"); if (!b || !SHAPE_SHOWN) return;
  if (b.dataset.shapeview) try { localStorage.setItem("ta-mix-view", b.dataset.shapeview); } catch (err) {}
  if (b.dataset.shapepick) SHAPE_PICK = SHAPE_PICK === b.dataset.shapepick ? null : b.dataset.shapepick;
  b.closest("#shape").innerHTML = shapeTimeline(SHAPE_SHOWN);
  tip.style.display = "none";
});
// What the analysed mixes add up to (mixreport.py)
function renderMixReport(r) {
  const old = r.mixes.filter(m => !m.mood_timeline).length, k = r.keys, v = r.view, a = r.arc;
  const moodRows = Object.entries(v.moods);
  SHAPE_SHOWN = r.shape?.mixes.length ? r.shape : null;
  // on Simple under Keys, before the Details fold; on Full at the end
  const changes = `<div class="card" data-foldable><h3>Changes of track <span class="dim small">(key to key as heard)</span></h3>
      ${Object.keys(r.transitions).length ? `<div>${Object.entries(r.transitions).map(([t, n]) => `<span class="chip ${t === "clash" ? "bad" : t === "two steps" ? "warn" : "good"}">${n} ${esc(t)}</span>`).join(" ")}</div>` : `<div class="dim">Nothing yet.</div>`}
      ${table([{ h: "Mix", f: m => esc(mixTitle({ recording: m.file })) }, { h: "Tracks", r: 1, f: m => m.tracks }, { h: "Key lock", f: m => esc(m.keylock || "–") },
        { h: "Blend lag", f: m => m.blend_lag_seconds == null ? "–" : `${m.blend_lag_seconds} s${m.matches_per_lag ? ` <span class="dim small">${Object.entries(m.matches_per_lag).map(([l, n]) => `${l}:${n}`).join(" ")}</span>` : ""}` },
        { h: "Changes", f: m => m.transitions ? esc(Object.entries(m.transitions).map(([t, n]) => `${n} ${t}`).join(", ")) : "–" }, { h: "Keys heard by", f: m => m.key_model ? esc(m.key_model) : `<span class="dim small" data-tip="Analysed before the model was saved with it: Essentia before 1 Nov 2026, the CNN since">not saved</span>` }], r.mixes)}</div>`;
  return `
    <div class="page-head"><div><h2>All your mixes</h2><div class="muted">${r.mixes.length} recorded mixes${old ? ` · ${old} analysed before the CNN key and per-segment mood: analyse them again to count them in` : ""}</div></div></div>
    ${SHAPE_SHOWN ? `<div class="card" id="shape">${shapeTimeline(SHAPE_SHOWN)}</div>` : ""}
    <div class="card" data-foldable><h3>Keys ${DJ()} may have wrong <span class="dim small">(heard in your mixes = our key, not ${DJ()}'s; ${k.tracks} tracks heard in ${k.mixes} mixes)</span></h3>
      ${k.flags.length ? table([{ h: "Track", f: f => `${esc(f.title || baseName(f.path))}<div class="dim small">${esc(f.artist || "")}</div>` },
        { h: DJ(), f: f => esc(f.traktor) }, { h: "Ours", f: f => esc(f.ours) }, { h: "Heard", f: f => `${f.agree} of ${f.heard.length} ${f.heard.length === 1 ? "mix" : "mixes"}` }], k.flags)
        : `<div class="dim">None${k.mixes ? "" : " yet: needs mixes analysed with the CNN reading the heard key, played with key lock on"}.</div>`}
      <div class="note">A track heard in one mix only is a hint; the same key in several mixes is a good reason to check it in ${DJ()}.</div></div>
    ${SIMPLE() ? changes : ""}
    ${details("mixes-all", ["Mood as played vs the track alone", "Mood by fifth of the set"], `<div class="card" data-foldable><h3>Mood as played vs the track alone <span class="dim small">(${v.tracks} tracks)</span></h3>
      ${moodRows.length ? table([{ h: "Mood", f: ([m]) => esc(m) }, { h: "As played", r: 1, f: ([, x]) => pct(x.heard) },
        { h: "Tempo view", r: 1, f: ([, x]) => `${pct(x.view)} <span class="dim small">off by ${pct(x.view_error)}</span>` },
        { h: "Own tempo", r: 1, f: ([, x]) => `${pct(x.own)} <span class="dim small">off by ${pct(x.own_error)}</span>` }, { h: "Tracks", r: 1, f: ([, x]) => x.tracks }], moodRows)
        : `<div class="dim">Nothing yet: needs mixes analysed with this version, and a tempo view scanned near the tempo you played.</div>`}
      ${v.genre.tracks ? `<div class="note">Genre as played is the tempo view's on ${v.genre.same_as_view} of ${v.genre.tracks} tracks, the track's own on ${v.genre.same_as_own}.</div>` : ""}
      <div class="note">"Off by": the mean distance from what was heard in the mix. The smaller one predicts what you play better. The mix has blends, the other deck and your effects in it, so expect some distance either way.</div></div>
    <div class="card" data-foldable${SHAPE_SHOWN && !SIMPLE() ? `="closed"` : ""}><h3>Mood by fifth of the set <span class="dim small">(measured in ${a.mixes} recordings, each counted once)</span></h3>
      ${a.parts.length ? table([{ h: "Part", f: p => `<span class="nowrap">${p.part} of 5</span>` }, ...[...new Set(a.parts.flatMap(p => Object.keys(p.mood)))].map(m => ({ h: m, r: 1, f: p => pct(p.mood[m]) })), { h: "LUFS", r: 1, f: p => fmt(p.lufs, 1) }, { h: "Mixes", r: 1, f: p => p.mixes }], a.parts)
        : `<div class="dim">Nothing yet: needs mixes analysed with this version.</div>`}
      <div class="note">At the tempo you play, the models may hear sped-up tracks as more aggressive or party than they are alone; compare with the table above before reading much into it.</div></div>`)}
    ${SIMPLE() ? "" : changes}`;
}
const skippedKind = d => d.tracklist_skipped_kind || (/^Can't tell when/.test(d.tracklist_skipped) ? "start" : /^No Traktor history/.test(d.tracklist_skipped) ? "history" : "");  // saved before the kind was
const skippedRb = d => /Rekordbox/.test(d.tracklist_skipped || "");  // the app it was checked against, maybe not today's
function skippedText(d) {  // why a mix has no tracklist check, as plain text
  const kind = skippedKind(d), at = d.recording_start ? ` (it started ${new Date(d.recording_start.replace(" ", "T")).toLocaleString()})` : "";
  if (kind === "start") return `Its name doesn't say when it started, so ${DJ()}'s history of that session can't be found. If you played it in ${DJ()}, analyse it again with its start time (Analyse a mix… → Started at).`;
  if (kind === "history" && skippedRb(d)) return `No Rekordbox History playlist covers it${at}. Rekordbox writes one per session as you play: check its History folder, and if the start is wrong, analyse the mix again with the right one (Analyse a mix… → Started at).`;
  if (kind === "history") return `No ${DJ()} history covers it${at}. ${DJ()} saves a session's history when it closes: quit ${DJ()} once after the set, then analyse the mix again.`;
  return d.tracklist_skipped || "";
}
const skippedNote = d => esc(skippedText(d));
function skippedLine(f) {  // the list's short line under a mix's strip when it has no tracklist check
  if (!f.tracklist_skipped) return "";
  const kind = skippedKind(f);
  return `No tracklist: ${kind === "start" ? "its start time is unknown" : kind === "history" && skippedRb(f) ? "no Rekordbox History covers it" : kind === "history" ? `quit ${DJ()}, then analyse again` : "see the mix"}`;
}
// Standalone pieces (standalone.py): long blends that work as their own track, ready to post on SoundCloud
let SA_SHOWN = null;
let SA_MISS = null;  // the closest miss shown when nothing qualifies (has a player too)
const COPY_BTN = `<button class="small" data-sa-copy>Copy</button>`;
const copyBox = (ta) => `<div class="copybox">${ta}${COPY_BTN}</div>`;  // Copy sits in the box's top-right corner
function saFill(card) {  // the chosen name and the full-set link, written into each pick's title and credits
  const link = card.querySelector("#sa-link")?.value.trim() || "<link>";
  card.querySelectorAll("[data-sa-at]").forEach(el => {
    const c = SA_SHOWN.find(x => x.at === el.dataset.saAt), name = el.querySelector("[data-sa-name]").value;
    el.querySelector(".sa-title").value = c.title.replace(/\([^()]*\)$/, `(${name})`);
    el.querySelector(".sa-credits").value = c.credits.replace("<link>", link);
  });
}
const SA_FIT = "min-height:0;field-sizing:content";  // as tall as the text (rows= where field-sizing isn't supported)
// Each change's per-bar levels as a strip: both tracks against their own level, the near_db line, the qualifying run
// shaded; click it to hear the mix recording from there (preview player below)
const SA_TOP = 6, SA_LOW = -30;  // dB at the strip's top and bottom
function saRunIdx(c) {  // [first bar, bars] of the run in c.bars (run.from is rounded to the second)
  const t = toSec(c.run.from), bars = c.bars || [];
  let i = 0; bars.forEach((b, k) => { if (Math.abs(b[0] - t) < Math.abs(bars[i][0] - t)) i = k; });
  return [i, c.run.bars || 0];
}
const SA_ADJ = {};  // per piece: {lead, tail} bars added before / after the measured run (− / + on the page)
const saAdj = c => SA_ADJ[c.at] = SA_ADJ[c.at] || { lead: c.run?.lead || 0, tail: c.run?.tail || 0 };  // starts widened to whole phrases
function saRun(c) {  // [start, bars, bar length] of the piece as adjusted; bars 0 when there's no run
  const [i0, n] = saRunIdx(c), [t0, , L] = saSpan(c), j = saAdj(c);
  return n ? [c.bars[i0][0] - j.lead * L, n + j.lead + j.tail, L] : [t0, 0, L];
}
function saSpan(c) {  // [start, end] mix seconds of the strip
  const bars = c.bars, L = c.bar || (bars.length > 1 ? (bars[bars.length - 1][0] - bars[0][0]) / (bars.length - 1) : 2);
  return [bars[0][0], bars[bars.length - 1][0] + L, L];
}
const SA_MORE = ["var(--good)", "var(--text-2)"];  // lines of the other tracks around a change
function saStrip(c, nameA, nameB, near, others = []) {  // others: titles of c.others (bars columns 3+)
  if (!c.bars?.length) return "";
  const [a, n] = saRun(c), [s0, s1, L] = saSpan(c);
  const t0 = n ? Math.min(s0, a) : s0, t1 = n ? Math.max(s1, a + n * L) : s1;  // the piece always fits, past the measured bars too
  const W = 1000, H = 100, x = t => ((t - t0) / (t1 - t0) * W).toFixed(1);
  const y = db => ((SA_TOP - Math.max(SA_LOW, Math.min(SA_TOP, db ?? SA_LOW))) / (SA_TOP - SA_LOW) * H).toFixed(1);
  const line = k => c.bars.map((b, i) => `${i ? "L" : "M"}${x(b[0] + L / 2)} ${y(b[k])}`).join("");
  const run = n ? `<rect x="${x(a)}" width="${x(a + n * L) - x(a)}" y="0" height="${H}" fill="var(--accent-soft)"/>` : "";
  return `<div class="sa-strip" ${saLive() ? `data-sa-strip="${esc(c.at)}" data-t0="${t0}" data-t1="${t1}" data-tip="Click to hear the mix from there"` : ""}>
    <svg viewBox="0 0 ${W} ${H}" preserveAspectRatio="none" role="img" aria-label="Level of both tracks per bar">${run}
      <line x1="0" x2="${W}" y1="${y(0)}" y2="${y(0)}" stroke="var(--line-strong)" vector-effect="non-scaling-stroke"/>
      <line x1="0" x2="${W}" y1="${y(-near)}" y2="${y(-near)}" stroke="var(--text-3)" stroke-dasharray="4 4" vector-effect="non-scaling-stroke"/>
      <path d="${line(1)}" fill="none" stroke="var(--accent)" stroke-width="2" vector-effect="non-scaling-stroke"/>
      <path d="${line(2)}" fill="none" stroke="var(--warn)" stroke-width="2" vector-effect="non-scaling-stroke"/>
      ${others.map((_, q) => `<path d="${line(3 + q)}" fill="none" stroke="${SA_MORE[q % SA_MORE.length]}" stroke-width="1.5" stroke-dasharray="6 3" vector-effect="non-scaling-stroke"/>`).join("")}
      <line class="sa-head" x1="-10" x2="-10" y1="0" y2="${H}" stroke="var(--text)" stroke-width="2" vector-effect="non-scaling-stroke"/></svg>
    <div class="sa-x"><span>${esc(clockS(t0))}</span><span>${esc(clockS(t1))}</span></div></div>
    <div class="legend small"><span><i style="background:var(--accent)"></i>${nameA}</span><span><i style="background:var(--warn)"></i>${nameB}</span>${others.map((t, q) => `<span><i style="background:${SA_MORE[q % SA_MORE.length]}"></i>${t}</span>`).join("")}
      <span>dashed: ${near} dB below its own level · line above: its own level${n ? " · shaded: the run" : ""}</span></div>`;
}
const clockS = t => { t = Math.max(0, Math.round(t)); const h = Math.floor(t / 3600), m = Math.floor(t / 60) % 60, s = String(t % 60).padStart(2, "0"); return h ? `${h}:${String(m).padStart(2, "0")}:${s}` : `${m}:${s}`; };
function saPlayer(c) {  // ▶ from a few bars before the run; jumps into it; stops at the piece's end (but "After the end")
  if (!saLive()) return "";
  const [a, n, L] = saRun(c);
  const jump = (label, t, tip, on) => `<button class="small" data-sa-play="${esc(c.at)}" data-t="${Math.max(0, t).toFixed(1)}"${on ? ' data-on="1"' : ""} data-tip="${esc(tip)}">${label}</button>`;
  return `<div class="filters sa-player" data-sa-player="${esc(c.at)}" style="margin:6px 0">
    <button class="small" data-sa-play="${esc(c.at)}" data-t="${Math.max(0, a - 4 * L).toFixed(1)}" data-toggle="1" data-tip="Play the mix recording from 4 bars before ${n ? "the run" : "the change"}">▶ Preview</button>
    ${n ? jump("Lead-in", a - 16 * L, "Play the 16 bars before the run: hear whether the lead-in belongs in the piece")
      + jump("Run start", a, "Jump to where the run starts") + jump("Middle", a + n * L / 2, "Jump to the middle of the run")
      + jump("Last 8 bars", a + (n - 8) * L, "Jump to 8 bars before the piece ends; it stops at the end")
      + jump("After the end", a + (n - 1) * L, "Play from the piece's last bar on into what follows, without stopping: hear whether the piece should run longer", 1) : ""}
    <span class="dim small sa-time"></span></div>`;
}
let SA_NAMES = null;  // [track title by number, near dB] of the panel on screen, to redraw a piece's strip
function saExportRow(c) {  // move the piece's edges in 8-bar steps, fades on/off, export as WAV beside the recording
  if (!saLive()) return "";
  const step = (k, d, tip) => `<button class="small" data-sa-adj="${esc(c.at)}" data-k="${k}" data-d="${d}" data-tip="${esc(tip)}">${d < 0 ? "−" : "+"}${Math.abs(d)}</button>`;
  const here = (k, label) => `<button class="small" data-sa-here="${esc(c.at)}" data-k="${k}" data-tip="${esc(`Move the ${k === "lead" ? "start" : "end"} to the bar nearest where the preview is (play or click the strip first)`)}">${label}</button>`;
  return `<div class="filters" style="margin:8px 0 0">
    <span class="small">Start ${step("lead", 8, "Start 8 bars earlier")}${step("lead", 1, "Start 1 bar earlier")}${step("lead", -1, "Start 1 bar later")}${step("lead", -8, "Start 8 bars later")} ${here("lead", "Start here")}</span>
    <span class="small">End ${step("tail", -8, "End 8 bars earlier")}${step("tail", -1, "End 1 bar earlier")}${step("tail", 1, "End 1 bar later")}${step("tail", 8, "End 8 bars later")} ${here("tail", "End here")}</span>
    <label class="inline small" data-tip="1 bar fade in, 2 bars fade out; off: a hard cut on the bar"><input type="checkbox" data-sa-fade checked> Fades</label>
    <button class="small" data-sa-export="${esc(c.at)}" data-tip="Save this piece as a WAV in a 'pieces' folder next to the mix recording, with the title and credits above as tags">Export WAV</button>
    <span class="small" data-sa-out></span></div>`;
}
function saHead(c) {  // [span, bars] of the piece as adjusted
  const [a, n, L] = saRun(c), j = saAdj(c), r = c.run, phrased = (r.lead || r.tail) && j.lead === r.lead && j.tail === r.tail;
  return [`${clockS(a)}–${clockS(a + n * L)}`,
    `${n} bars · ${clockS(n * L)} long` + (j.lead || j.tail ? ` (found: ${r.bars}${phrased ? ", widened to whole phrases" : ""})` : "")];
}
function saAdjust(at, k, d) {
  const c = SA_SHOWN.find(x => x.at === at), j = saAdj(c);
  if (c.run.bars + j.lead + j.tail + d < 8) return;  // a piece keeps 8 bars or more
  j[k] += d;
  const el = document.querySelector(`[data-sa-at="${CSS.escape(at)}"]`), [a, n, L] = saRun(c), [title, near] = SA_NAMES;
  [el.querySelector("[data-sa-span]").textContent, el.querySelector("[data-sa-bars]").textContent] = saHead(c);
  el.querySelector("[data-sa-view]").innerHTML = saPlayer(c) + (c.solo ? saStrip(c, title(c.solo), c.others?.length ? title(c.others[0]) : "", near, (c.others || []).slice(1).map(title))
    : saStrip(c, title(c.from), title(c.to), near, (c.others || []).map(title)));
  el.querySelector("[data-sa-out]").textContent = "";
  if (SAP.at === at && SAP.end != null) SAP.end = a + n * L;  // the preview playing now stops at the new end
  saUi();
}
function saHere(at, k) {  // move the start (lead) or end (tail) to the bar nearest the preview's playhead
  const c = SA_SHOWN.find(x => x.at === at), a = SAP.audio;
  if (!c || SAP.at !== at || !a || !(a.currentTime > 0)) return;
  const [i0, n] = saRunIdx(c), [, , L] = saSpan(c), j = saAdj(c), r0 = c.bars[i0][0], t = a.currentTime;
  const want = k === "lead" ? Math.round((r0 - t) / L) : Math.round((t - (r0 + n * L)) / L);
  saAdjust(at, k, want - j[k]);
}
// For SoundCloud: genre, BPM and key of a stretch of the set, from the tracklist (genre as heard, tempo as played)
const tGenre = t => t?.genre || t?.library_genre || "", tBpm = t => Math.round(+(t?.played_bpm || t?.bpm) || 0) || null;
const tKey = t => t?.heard_camelot || t?.camelot || "";
const GENRE_PARENT = { "Darkpsy": "Psytrance", "Hi-Tech": "Psytrance" };  // tempo splits of one style: tag the wider genre too, for listeners browsing it
function scInfo(ts, extraTags = []) {
  const g = [...new Set(ts.map(tGenre).filter(Boolean))], b = ts.map(tBpm).filter(Boolean), k = ts.map(tKey).filter(Boolean);
  const lo = Math.min(...b), hi = Math.max(...b);
  const tags = [...new Set([...g, ...g.map(x => GENRE_PARENT[x]).filter(Boolean), ...extraTags, "DJ mix"])].map(x => /\s/.test(x) ? `"${x}"` : x);
  return [`Genre: ${g.join(" / ") || "–"}`, `BPM: ${b.length ? (lo === hi ? lo : `${lo}–${hi}`) : "–"}`,
    ...(k.length ? [`Key: ${k.map(x => keyName(x)).join(" → ")}`] : []), `Tags: ${tags.join(" ")}`].join("\n");
}
async function saExport(b) {
  const at = b.dataset.saExport, el = b.closest("[data-sa-at]"), out = el.querySelector("[data-sa-out]"), j = saAdj(SA_SHOWN.find(x => x.at === at));
  b.disabled = true; out.style.color = ""; out.textContent = "exporting…";
  try {
    const d = await postJSON("/api/standalone/export", { id: MIX_ID, at, lead: j.lead || 0, tail: j.tail || 0,
      fade: el.querySelector("[data-sa-fade]").checked, title: el.querySelector(".sa-title").value, credits: el.querySelector(".sa-credits").value });
    out.style.color = "var(--good)";
    out.innerHTML = `✓ ${esc(d.from)}–${esc(d.to)} saved as ${esc(baseName(d.saved))} <button class="mini" data-sa-reveal="${esc(d.saved)}">Show in ${esc(d.file_manager || "file manager")}</button>`;
  } catch (err) { out.style.color = "var(--bad)"; out.textContent = err.message; }
  finally { b.disabled = false; }
}
let MIX_ID = null;  // the saved analysis on screen; null: none, or a file opened from disk
const saLive = () => !SNAP && !!MIX_ID;  // whether the sub-mixes can be heard and exported: the server finds the recording by MIX_ID
const SAP = { audio: null, id: null, at: null, raf: 0 };  // the preview player: the mix recording of the mix on screen
function saAudio() {
  if (SAP.audio) return SAP.audio;
  const a = SAP.audio = new Audio(); a.preload = "none";
  ["play", "pause", "ended"].forEach(ev => a.addEventListener(ev, saUi));
  a.addEventListener("loadedmetadata", () => { if (SAP.seekTo != null) { a.currentTime = SAP.seekTo; SAP.seekTo = null; } });
  a.addEventListener("error", async () => {  // the server says why (moved recording, …)
    let msg = "can't play the recording";
    try { const r = await fetch(a.src, { headers: { Range: "bytes=0-0" } }); if (!r.ok) msg = forPage((await r.json()).error || msg); } catch (e) {}
    SAP.err = msg; a.pause(); saUi();
  });
  DECK.audio.addEventListener("play", () => a.pause());  // one player at a time
  return a;
}
function saPieceEnd(at) {  // mix seconds where the piece (as adjusted) ends
  const c = (SA_SHOWN || []).find(x => x.at === at) || SA_MISS;
  if (!c || c.at !== at) return null;
  const [a, n, L] = saRun(c); return n ? a + n * L : null;
}
function saPlay(at, t, toggle, playOn) {  // playOn: carry on past the piece's end
  const a = saAudio(), id = MIX_ID;
  if (toggle && SAP.at === at && !a.paused) { a.pause(); return; }
  if (toggle && SAP.at === at && SAP.id === id && a.currentTime > 0 && !SAP.err
      && !(SAP.end != null && a.currentTime >= SAP.end - 0.1)) { a.play(); return; }  // ▶ again: carry on (from the start once it reached the end)
  const end = playOn ? null : saPieceEnd(at);
  SAP.end = end != null && t < end - 0.1 ? end : null;  // started past the end (strip click): play on
  if (SAP.id !== id || SAP.err) { SAP.err = null; a.src = `/api/mix-audio?id=${encodeURIComponent(id)}`; SAP.id = id; }
  DECK.audio.pause(); if (DECK.src) deckStopLoop();
  a.volume = deckVolume(); SAP.at = at;
  if (a.readyState >= 1) a.currentTime = t; else SAP.seekTo = t;  // before the file's length is known a seek can be lost
  a.play().catch(e => { if (e.name !== "AbortError") { SAP.err = SAP.err || e.message; saUi(); } });
  saUi();
}
function saUi() {
  const a = SAP.audio, playing = a && !a.paused && !SAP.err;
  document.querySelectorAll("[data-sa-player]").forEach(p => {
    const me = p.dataset.saPlayer === SAP.at;
    p.querySelector("[data-toggle]").textContent = me && playing ? "⏸ Pause" : "▶ Preview";
    p.querySelector(".sa-time").textContent = me && SAP.err ? SAP.err : me && a?.currentTime ? clockS(a.currentTime) : "";
  });
  cancelAnimationFrame(SAP.raf);
  const tick = () => {
    document.querySelectorAll("[data-sa-strip]").forEach(st => {
      const t0 = +st.dataset.t0, t1 = +st.dataset.t1, t = a?.currentTime ?? -1, on = st.dataset.saStrip === SAP.at && t >= t0 && t <= t1;
      const x = on ? ((t - t0) / (t1 - t0) * 1000).toFixed(1) : -10;
      st.querySelector(".sa-head")?.setAttribute("x1", x); st.querySelector(".sa-head")?.setAttribute("x2", x);
    });
    if (playing && SAP.end != null && a.currentTime >= SAP.end) { a.pause(); a.currentTime = SAP.end; return; }  // the piece's end
    const p = document.querySelector(`[data-sa-player="${CSS.escape(SAP.at || "")}"] .sa-time`);
    if (p && a && !SAP.err) p.textContent = clockS(a.currentTime);
    if (playing) SAP.raf = requestAnimationFrame(tick);
  };
  tick();
}
addEventListener("hashchange", () => { if (SAP.audio && !location.hash.startsWith("#mixes/" + encodeURIComponent(SAP.id || ""))) SAP.audio.pause(); });
function saRule(sa) {
  if (sa.near_db == null) return `<div class="small muted">${esc(sa.rule)}</div>`;  // analysed before the page worded it
  return `<div class="small muted" style="margin-bottom:4px">Picked when ${sa.multi ? "two or more tracks around a change" : "both tracks"} stay up together ${sa.min_seconds ? `for ${clockS(sa.min_seconds)} or more (long enough to release as a track; short edits: ${sa.min_bars} bars in whole phrases)` : `for ${sa.min_bars} bars or more (whole phrases)`}: each no more than ${sa.near_db} dB
    below how loud it is on its own (with a stem file: its stems that play there, weighted by how loud each is, so a stem cut isn't read as a fade)${sa.steady_db != null ? `, or lower (down to ${-sa.steady_db} dB below) but steady, its level changing by ${sa.steady} dB or less from bar to bar, as when it plays bass-down or filtered` : ""}${sa.gap ? `; ${sa.gap === 1 ? "a single bar" : `up to ${sa.gap} bars`} below doesn't break the run` : ""}. Nothing picked is a valid answer.</div>`;
}
const SA_FIRST = 5;  // pieces shown per section; the rest behind "Show N more"
function saFull(c) {  // mean dB below full level over the run (0: at full level): a blend by the second-nearest track of
  // each bar (both tracks up), a solo rework by the track itself
  const [i0, n] = saRunIdx(c), rows = (c.bars || []).slice(i0, i0 + n), db = x => x == null ? 99 : Math.abs(x);
  if (!rows.length) return 99;
  return rows.reduce((s, r) => s + (c.solo ? db(r[1]) : (r.slice(1).map(db).sort((a, b) => a - b)[1] ?? 99)), 0) / rows.length;
}
function saTop(cs) {  // [shown, more]: the longest runs first, at most SA_FIRST; the fullest blend always among the shown,
  // in the last place when it isn't in the top SA_FIRST. A fixed order, not a quota: fewer (or none) is fine
  const full = new Map(cs.map(c => [c, saFull(c)]));
  const by = [...cs].sort((a, b) => b.run.bars - a.run.bars || full.get(a) - full.get(b));
  if (by.length <= SA_FIRST) return [by, []];
  const best = by.reduce((m, c) => full.get(c) < full.get(m) ? c : m), top = by.slice(0, SA_FIRST);
  if (!top.includes(best)) top[SA_FIRST - 1] = best;
  return [top, by.filter(c => !top.includes(c))];
}
function standalonePanel(d) {
  const sa = d.standalone; if (!sa) return "";
  const byAt = Object.fromEntries(sa.changes.map(c => [c.at, c])), tracks = Object.fromEntries((d.tracklist?.tracks || []).map(t => [t.n, t]));
  const title = n => esc(tracks[n]?.title || `track ${n}`), picks = sa.picks.map(at => byAt[at]), shorts = (sa.shorts || []).map(at => byAt[at]), near = sa.near_db ?? 12;
  const bySolo = Object.fromEntries((sa.solos || []).map(c => [c.at, c]));
  const soloPicks = (sa.solo_picks || []).map(at => bySolo[at]).filter(Boolean), soloShorts = (sa.solo_shorts || []).map(at => bySolo[at]).filter(Boolean);
  SA_SHOWN = picks.concat(shorts, soloPicks, soloShorts); SA_NAMES = [title, near];
  const how = Object.entries(sa.measured_with || {}), whole = how.filter(([, h]) => h === "whole").map(([n]) => title(+n));
  const skipped = sa.changes.filter(c => c.status !== "measured"), miss = sa.closest_miss && byAt[sa.closest_miss];
  SA_MISS = miss || null;
  const strip = c => c.solo ? saStrip(c, title(c.solo), c.others?.length ? title(c.others[0]) : "", near, (c.others || []).slice(1).map(title))
    : saStrip(c, title(c.from), title(c.to), near, (c.others || []).map(title));
  const head = c => c.solo ? `${title(c.solo)} alone, played changed (solo rework${(sa.solo_shorts || []).includes(c.at) ? ", short edit" : ""})`
    : `${title(c.from)} into ${title(c.to)}${(c.with || []).map(n => ` with ${title(n)}`).join("")}`;
  const card = (c, i) => `<details class="sa-piece" open data-sa-at="${esc(c.at)}">
        <summary><span class="sa-num">${i + 1}</span><b data-sa-span>${esc(saHead(c)[0])}</b> · ${head(c)} <span class="dim small" data-sa-bars>${esc(saHead(c)[1])}</span></summary>
        <div class="sa-body"><div class="small muted" style="margin:0 0 6px">Why: ${esc(keysIn(c.why))}</div>
        <div data-sa-view>${saPlayer(c)}${strip(c)}</div>
        ${saExportRow(c)}
        <div class="filters" style="flex-wrap:wrap;margin-top:8px"><label class="inline">Name <select data-sa-name>${sa.names.map(n => `<option>${esc(n)}</option>`).join("")}</select></label>
          <span class="dim small">your call: pick what fits how much you changed it</span></div>
        <div style="margin-top:6px">${copyBox(`<textarea class="sa-title" aria-label="Title" readonly rows="2" style="${SA_FIT};font:inherit;resize:none">${esc(c.title)}</textarea>`)}</div>
        <div style="margin-top:6px"><div class="small muted">Credits</div>${copyBox(`<textarea class="sa-credits" aria-label="Credits" readonly rows="${c.credits.split("\n").length + 1}" style="${SA_FIT}">${esc(c.credits)}</textarea>`)}</div>
        <div style="margin-top:6px"><div class="small muted">Genre, BPM, key and tags</div>${copyBox(`<textarea aria-label="Genre, BPM, key and tags" readonly rows="5" style="${SA_FIT}">${esc(scInfo([...new Set([c.from, c.to, ...(c.with || [])])].map(n => tracks[n]).filter(Boolean)))}</textarea>`)}</div></div></details>`;
  let num = 0;
  const section = (cs, head) => {  // a heading, the top SA_FIRST cards, the rest folded under "Show N more"
    if (!cs.length) return "";
    const [top, more] = saTop(cs), cards = list => list.map(c => card(c, num++)).join("");
    return head + cards(top) + (more.length ? `<details class="sa-more"><summary class="small"><span class="sa-m-show">Show ${more.length} more</span><span class="sa-m-hide">Show fewer</span></summary>${cards(more)}</details>` : "");
  };
  const soloHead = short => `<h4 style="margin:12px 0 4px">${short ? "Short solo reworks" : "Solo reworks"} <span class="dim small">one track alone, played changed in ${Math.round((sa.rework_share ?? 0.5) * 100)}%+ of its bars: EQ, stems or re-arranged${short ? "; too short to be a track of its own" : ""}</span></h4>`;
  return `<div class="card" id="sa" data-foldable><h3>Possible sub-mixes <span class="dim small">long blends that work as their own track</span></h3>${saRule(sa)}
    ${SA_SHOWN.length ? (picks.length ? section(picks, "") : `<div style="font-weight:600;color:var(--text);margin:4px 0 2px">No blend long enough to release as a track.</div>`)
      + section(shorts, `<h4 style="margin:12px 0 4px">Short edits <span class="dim small">a moment from the set, too short to be a track of its own</span></h4>`)
      + section(soloPicks, soloHead(false)) + section(soloShorts, soloHead(true))
      + `<div class="filters" style="border-top:1px solid var(--line);padding-top:10px;margin-top:8px"><label class="inline" style="flex:1 1 260px">Full set link <input id="sa-link" type="url" placeholder="https://soundcloud.com/…" style="flex:1;min-width:0"></label>
        <span class="dim small">goes into each piece's credits above</span></div>`
      : `<div>Nothing qualifies in this mix, not even as a short edit.${miss ? ` Closest miss: the change at ${esc(miss.at)} into ${title(miss.to)}, ${esc(keysIn(miss.why))}.` : ""}</div>
        ${miss ? `<div data-sa-at="${esc(miss.at)}" style="margin-top:6px">${saPlayer(miss)}${saStrip(miss, title(miss.from), title(miss.to), near, (miss.others || []).map(title))}</div>` : ""}`}
    ${whole.length && whole.length < how.length ? `<div class="note">Measured without stems (no stem file): ${whole.join(", ")}. Tick "Separate tracks without a stem file" when you analyse it again to measure these by stem.</div>` : ""}
    ${skipped.length ? `<details style="margin-top:8px"><summary class="small muted">Couldn't measure ${skipped.length} ${skipped.length === 1 ? "change" : "changes"}</summary>
      <ul class="small">${skipped.map(c => `<li>${esc(c.at)} ${title(c.to)}: ${esc(c.status)}</li>`).join("")}</ul></details>` : ""}
    </div>
`;
}
document.addEventListener("click", e => {
  const b = e.target.closest("[data-sa-play]");
  if (b) { saPlay(b.dataset.saPlay, +b.dataset.t, !!b.dataset.toggle, !!b.dataset.on); return; }
  const adj = e.target.closest("[data-sa-adj]");
  if (adj) { saAdjust(adj.dataset.saAdj, adj.dataset.k, +adj.dataset.d); return; }
  const hr = e.target.closest("[data-sa-here]");
  if (hr) { saHere(hr.dataset.saHere, hr.dataset.k); return; }
  const ex = e.target.closest("[data-sa-export]");
  if (ex) { saExport(ex); return; }
  const rv = e.target.closest("[data-sa-reveal]");
  if (rv) { postJSON("/api/standalone/reveal", { id: MIX_ID, file: rv.dataset.saReveal }).catch(err => { rv.textContent = err.message; }); return; }
  const st = e.target.closest("[data-sa-strip]");
  if (st) { const r = st.getBoundingClientRect(), f = (e.clientX - r.left) / r.width; saPlay(st.dataset.saStrip, +st.dataset.t0 + f * (st.dataset.t1 - st.dataset.t0)); return; }
  const go = e.target.closest("[data-sa-go]");
  if (go) {  // also out of the folds around it: Simple's Details, a folded card, "Show N more"
    const el = document.querySelector(`[data-sa-at="${CSS.escape(go.dataset.saGo)}"]`); if (!el) return;
    for (let p = el; p; p = p.parentElement?.closest("details, .card.folded")) p.tagName === "DETAILS" ? p.open = true : p.classList.remove("folded");
    el.scrollIntoView({ behavior: "smooth", block: "center" });
  }
});
// The pieces on the main timeline: segments that overlap one, click to go to it
function saTimelineRow(d, tl) {
  const picks = MIXRUN.pieces(d);
  if (!picks.length) return "";
  const runs = picks.map(c => [toSec(c.run.from), toSec(c.run.to), c.at]);
  return `<div class="tl-clips tl-sa">${tl.map(s => { const r = runs.find(([a, b]) => toSec(s.start) < b && toSec(s.end) > a);
    return r ? `<span class="on" data-sa-go="${esc(r[2])}" data-tip="Possible sub-mix ${esc(clockS(r[0]))}–${esc(clockS(r[1]))}: click to go to it"></span>` : "<span></span>"; }).join("")}</div>`;
}
document.addEventListener("input", e => { if (e.target.closest("#sa-link, [data-sa-name]")) saFill(e.target.closest("#sa")); });
document.addEventListener("click", e => {
  const b = e.target.closest("[data-sa-copy]"); if (!b) return;
  const box = b.closest(".copybox").querySelector("textarea");
  navigator.clipboard.writeText(box.value).then(() => { b.textContent = "Copied"; setTimeout(() => { b.textContent = "Copy"; }, 1500); });
});
// A recording's highest peak and whether it clips (d.peak); a mix analysed before that was measured has none
const peakDb = p => { const v = p.true_db ?? p.db; return v == null ? "–" : `${v > 0 && p.true_db != null ? "+" : ""}${v.toFixed(1)} dB`; };  // the true peak, once measured
const UPLOAD_PEAK = -1;  // the highest true peak streaming guides recommend, in dB
const peakClips = p => p.clipping?.length ? `<span class="chip bad">clips in ${p.clipping.length} ${p.clipping.length === 1 ? "place" : "places"}</span>` : "no clipping";
// Its transcoded files (d.copies, mixcopies.rs): their levels, in brackets after the recording's; more of them in the tip
const copyFiles = d => d.copies?.files || [], dbSign = v => `${v > 0 ? "+" : ""}${v.toFixed(1)}`;
function inCopy(d, k) {
  const l = MIXPAIR.copies(d).filter(f => f[k] != null); if (!l.length) return "";
  return ` <span class="muted" tabindex="0" data-tip="${esc(`Transcoded:\n${l.map(f => `${f.label} ${dbSign(f[k])} ${k === "lufs" ? "LUFS" : "dB"}`).join("\n")}`)}">(${dbSign(l[0][k])})</span>`;
}
function copyCell(d, links) {
  const l = MIXPAIR.copies(d), row = f => `<div><span data-tip="${esc(f.file)}" tabindex="0">${esc(f.label)}</span> ${f.lufs != null ? `${dbSign(f.lufs)} LUFS${f.true_db == null ? "" : `, peak ${dbSign(f.true_db)} dB`}${f.gone ? ` <span class="muted">(not found now)</span>` : ""}` : `<span class="muted">${f.gone ? "not found" : "not measured yet"}</span>`}</div>`;
  return l.map(row).join("") + (links && saLive() ? `<a href="#" data-mixcopies class="small">${l.length ? "Change…" : "Choose a file…"}</a>` : l.length ? "" : "–");
}
function uploadCell(d, links) {  // a line per file
  const u = MIXPAIR.upload(d, UPLOAD_PEAK), v = d.peak?.true_db, line = (f, say) => `<div class="upl">${esc(f.label)} ${say}</div>`;
  const asks = f => links && saLive() && MIXPAIR.again(d, f, UPLOAD_PEAK);
  const lines = [...u.ready.map(f => line(f, `<span class="chip good">ready</span>`)), ...u.over.map(f => line(f, `<span class="chip warn">peak ${(f.true_db - UPLOAD_PEAK).toFixed(1)} dB too high</span>${asks(f) ? ` <a href="#" class="small" data-mixlower="${esc(f.file)}">Lower it…</a>` : ""}`))].join("");
  if (lines) return `${lines}${u.ready.length || u.over.some(asks) ? "" : `<div class="small muted">Transcode it again with lower peaks</div>`}`;
  const own = v == null ? "" : v > UPLOAD_PEAK ? `turn it down ${(v - UPLOAD_PEAK).toFixed(1)} dB` : "fine as it is";
  return [own, u.unknown.length ? `${u.unknown.map(f => esc(f.label)).join(" and ")} not measured yet` : ""].filter(Boolean).join("; ") || "–";
}
// What mixes lack that a full analysis isn't needed for (the list's `peak` and `unmeasured`; undefined: an app from before them). The
// button shows only where a mix shown lacks something; it does those, or all that lack something.
const lacks = f => f.kind === "mix" && (f.peak === false || f.unmeasured > 0), mixesLacking = () => (LOGS?.files || []).filter(lacks).map(f => f.id);
const mixesGone = () => (LOGS?.files || []).filter(f => f.kind === "mix" && f.peak === "gone" && !lacks(f)).map(f => f.id);  // its recording isn't there
const mixesShown = () => MIX_PAIR ? MIX_PAIR.map(x => x.f.id) : MIX_ID && MIX_ID !== "~all" ? [MIX_ID] : [];
function peakBtn() {
  const l = mixesLacking(), here = mixesShown(), mine = l.filter(x => here.includes(x)).length, more = l.length - mine; if (SNAP || !mine) return "";
  const tip = `Measures what ${here.length > 1 ? "these two mixes don't" : "this mix doesn't"} have yet: the peak level, how often it's at the limit, and its transcoded files' levels. Less than a minute, not a full analysis.${more ? ` You can do the ${more} other${more === 1 ? " mix" : " mixes"} that lack${more === 1 ? "s" : ""} something too.` : ""}`;
  return `<button data-mixpeaks aria-haspopup="menu" data-tip="${esc(tip)}">Fill in what's missing</button>`;
}
function peakNote(p) {
  const n = p?.clipping?.length; if (!n) return "";
  const l = MIXPAIR.places(p);
  return `<div class="note" style="margin-bottom:12px"><b>This recording clips (distorts)</b>${n > l.length ? `, worst` : ""} at ${l.map(esc).join(", ")}: it's too loud there, and the sound is cut off. Recording a little quieter next time avoids it.</div>`;
}
document.addEventListener("click", async e => {
  const b = e.target.closest("[data-mixpeaks]"); if (!b) return;
  if (jobRunning()) return toast(`Wait for <b>${esc(JOB.job.label)}</b> to finish first.`);
  const here = mixesShown();
  try { await getLogs(true); } catch (err) { return toast(esc(err.message)); }  // a drive may have been connected since the list was read
  const l = mixesLacking(), mine = l.filter(x => here.includes(x)), n = l.length, mixes = k => `${k} ${k === 1 ? "mix" : "mixes"}`;
  if (mine.length && n === mine.length) return fillMixes(mine);
  if (mine.length) return smallMenu(b, [[here.length < 2 ? "Just this mix" : mine.length < 2 ? "The one here that lacks something" : "Just these two mixes", () => fillMixes(mine)], [`All ${mixes(n)} with something missing`, () => fillMixes(l)]]);
  const gone = mixesGone().filter(x => !here.length || here.includes(x)).length, why = gone ? `Nothing to measure now: ${here.length > 1 && gone > 1 ? "the recordings weren't" : "the recording wasn't"} found. If it's on another drive, connect it and try again.` : `Nothing is missing ${here.length ? "here" : "now"}.`;
  toast(n ? `${why} ${n === 1 ? "1 other mix lacks" : `${n} other mixes lack`} something.` : why, n ? [[n === 1 ? "Fill it in" : `Fill in all ${n}`, () => fillMixes(l)]] : []);
});
async function fillMixes(ids) {
  try { if ((await startJob("mix_peaks", { ids })).error) return; } catch (err) { return toast(esc(err.message)); }  // a job that failed: the job bar says why
  await getLogs(true);
  const left = mixesLacking().filter(x => ids.includes(x)).length;
  if (left) toast(`${left === 1 ? "1 mix" : `${left} mixes`} couldn't be measured in full.`);
  if (S.page === "mixes") route();
}
// What the transcode dialogs' boxes take: [from, to, what it is]
const TC_NUM = { lufs: [-70, -5, "The loudness"], ceiling: [-8, 0, "The highest peak"], mp3_lufs: [-70, -5, "The MP3's loudness"], mp3_ceiling: [-8, 0, "The MP3's highest peak"], silence: [-120, -20, "What counts as silence"] };
const tcNum = (k, v, unit, label) => `<span class="nowrap"><input type="text" class="tcnum" id="tc-${k}" value="${v}" aria-label="${label}"> ${unit}</span>`;
const tcVal = t => { t = t.trim().replace("−", "-").replace(",", "."); return t ? +t : NaN; };  // a real minus, a decimal comma
// The boxes' numbers into opts, or what's wrong with one
function tcRead(dlg, keys, opts) {
  for (const k of keys) {
    const el = dlg.querySelector(`#tc-${k}`), [lo, hi, what] = TC_NUM[k], v = tcVal(el.value);
    if (!(v >= lo && v <= hi)) { el.focus(); return `${what}: a number from ${lo} to ${hi}.`; }
    opts[k] = v;
  }
}
// The job, from either dialog; an MP3 that came out too high is asked about
async function tcRun(dlg, id, opts) {
  const go = dlg.querySelector("#tc-go"), msg = dlg.querySelector("#tc-msg"), say = m => { go.disabled = false; msg.innerHTML = `<span class="err">${esc(m)}</span>`; };
  go.disabled = true; msg.textContent = "Starting…";
  let j; try { j = await startJob("mix_transcode", { ...opts, ids: [id] }, false, closeOnRun(dlg)); } catch (e) { return say(e.message); }
  if (dlg.isConnected) { if (j.error) return say(forPage(j.error)); dlg.close(); }
  if (j.error) return;  // the job bar says why
  LOGS = null;
  if (j.result?.kept?.length) toast(`✓ Made ${j.result.made.map(x => `<b>${esc(baseName(x))}</b>`).join(" and ")}. ${j.result.kept.map(x => esc(baseName(x))).join(" and ")} stayed as ${j.result.kept.length === 1 ? "it was" : "they were"}.`, [], true);
  if (S.page === "mixes" || S.page === "files") route();
  if (j.result?.over?.length && !document.querySelector("dialog[open]")) lowerDialog(id, j.result.over[0]);  // in the middle of something else: the mix's Lower it… is there for it
}
// Make an MP3 again whose peak came out too high? With what's recommended for it
async function lowerDialog(id, file) {
  let d; try { d = await api("saved-file", { id }); } catch (e) { return toast(esc(e.message)); }
  const f = copyFiles(d).find(x => x.file === file), o = f && MIXPAIR.again(d, f, UPLOAD_PEAK); if (!o) return;
  const dlg = document.createElement("dialog"); dlg.className = "write trans"; document.body.appendChild(dlg);
  dlg.addEventListener("close", () => dlg.remove());
  dlg.innerHTML = `<h3>Lower the MP3's peak?</h3>
    <p>${esc(baseName(f.file))} came out at <b>${dbSign(f.true_db)} dB</b>, ${(f.true_db - o.ceiling).toFixed(1)} dB over ${o.ceiling}&nbsp;dB. MP3s run a little hot, and a streaming site converting it again can make it distort.</p>
    <p><b>Recommended:</b> ${tcNum("mp3_lufs", o.mp3_lufs, "LUFS", "How loud, in LUFS")}, peaks up to ${tcNum("mp3_ceiling", o.mp3_ceiling, "dB", "The highest peak before it's an MP3, in dB")}</p>
    <div class="small muted">Makes it again from the recording and replaces this MP3. Your other files stay as they are.</div>
    <div class="filters" style="margin-top:12px"><button class="primary" id="tc-go">Lower it</button><button data-close>Keep it as it is</button><span class="small" id="tc-msg" role="status"></span></div>`;
  dlg.querySelector("[data-close]").onclick = () => dlg.close();
  dlg.querySelector("#tc-go").onclick = () => {
    const opts = { ...o }, wrong = tcRead(dlg, ["mp3_lufs", "mp3_ceiling"], opts);
    if (wrong) dlg.querySelector("#tc-msg").innerHTML = `<span class="err">${esc(wrong)}</span>`; else tcRun(dlg, id, opts);
  };
  dlg.showModal(); dlg.querySelector("#tc-go").focus();
}
// A mix's files to upload, made from its recording as a job (transcode.rs). Its defaults are the command's, but for the MP3's own levels: its peaks
// this much lower than the rest's, as an MP3's come out higher
const MP3_LESS = 0.4;
async function transcodeDialog(id) {
  let d; try { d = await api("saved-file", { id }); } catch (e) { return toast(esc(e.message)); }
  if (d.copies?.dropped) return toast(`${esc(baseName(d.file))} was dropped on this page, so the recording wasn't kept. Put it in ${DJ()}'s Recordings folder and try again.`);
  if (!d.copies?.there) return toast(`The recording wasn't found: ${esc(d.file)}. If it's on another drive, connect it and try again.`);
  const C = d.copies, dlg = document.createElement("dialog"); dlg.className = "write trans"; document.body.appendChild(dlg);
  dlg.addEventListener("close", () => dlg.remove());
  dlg.innerHTML = `<h3>Transcode ${esc(mixTitle({ recording: baseName(d.file) }))}</h3>
    <div class="small muted">Makes files to upload from ${esc(baseName(d.file))}. The recording itself isn't touched.</div>
    <div class="tc"><span>Make</span><div class="row"><label class="inline"><input type="checkbox" name="tc-f" value="wav"> WAV</label><label class="inline"><input type="checkbox" name="tc-f" value="flac" checked> FLAC</label><span class="mp3"><label class="inline"><input type="checkbox" name="tc-f" value="mp3" checked> MP3</label>
        <span>at</span> <select id="tc-bitrate" aria-label="The MP3's bitrate">${[320, 256, 192, 128].map(k => `<option value="${k}">${k} kbps</option>`).join("")}</select></span></div>
      <label for="tc-to">In</label><div class="row"><input type="text" id="tc-to" value="${esc(C.folder)}">${C.can_browse ? `<button id="tc-browse">Browse…</button>` : ""}</div>
      <span>Loudness</span><div><label class="inline"><input type="checkbox" id="tc-loud" checked> Set it to</label> ${tcNum("lufs", -14, "LUFS", "How loud, in LUFS")}, peaks up to ${tcNum("ceiling", -1, "dB", "The highest peak, in dB")}
        <div class="own"><label class="inline"><input type="checkbox" id="tc-own" checked> Different for the MP3:</label> ${tcNum("mp3_lufs", -14, "LUFS", "How loud the MP3 is, in LUFS")}, peaks up to ${tcNum("mp3_ceiling", -1 - MP3_LESS, "dB", "The MP3's highest peak, in dB")}</div>
        <label class="inline block"><input type="checkbox" id="tc-limit" checked> Limit the loudest peaks to get there <span class="dim small">(off: the whole mix is turned down instead)</span></label></div>
      <span>Silence</span><div><label class="inline"><input type="checkbox" id="tc-trim" checked> Cut it off the start and end</label>, quieter than ${tcNum("silence", -60, "dB", "What counts as silence, in dB")}</div></div>
    <div id="tc-plan" class="note" role="status"></div>
    <label class="inline" id="tc-reprow" hidden><input type="checkbox" id="tc-replace"> Replace what's there already <span class="dim small">(for good)</span></label>
    <div class="filters" style="margin-top:12px"><button class="primary" id="tc-go">Transcode</button><button data-close>Close</button><span class="small" id="tc-msg" role="status"></span></div>`;
  dlg.querySelector("[data-close]").onclick = () => dlg.close();
  const el = k => dlg.querySelector(`#tc-${k}`), formats = () => [...dlg.querySelectorAll("[name=tc-f]:checked")].map(x => x.value);
  let asked = 0, plan = null;
  const draw = () => {
    const f = formats(), there = plan?.files?.filter(x => x.exists) || [], fresh = plan?.files?.filter(x => !x.exists) || [], rep = el("replace").checked, names = l => l.map(x => `<b>${esc(x.name)}</b>`).join(" and ");
    el("bitrate").disabled = !f.includes("mp3"); el("limit").disabled = el("lufs").disabled = el("ceiling").disabled = !el("loud").checked; el("own").disabled = !el("loud").checked || !f.includes("mp3"); el("mp3_lufs").disabled = el("mp3_ceiling").disabled = el("own").disabled || !el("own").checked; el("silence").disabled = !el("trim").checked;
    el("reprow").hidden = !there.length;
    el("plan").innerHTML = !f.length ? "Tick at least one format." : plan?.error ? `<span class="err">${esc(plan.error)}</span>` : [fresh.length ? `Makes ${names(fresh)}.` : "", there.length ? `${names(there)} ${there.length === 1 ? "is" : "are"} already there${rep ? ": replaced." : `, and ${there.length === 1 ? "stays as it is" : "stay as they are"}.`}` : ""].filter(Boolean).join(" ");
    el("go").disabled = !f.length || !!plan?.error || !!plan?.files && !fresh.length && !rep;
  };
  const look = async () => {  // what's there already
    const n = ++asked, f = formats(); if (!f.length) { plan = null; return draw(); }
    let p; try { p = await postJSON("/api/mix-copies", { id, do: "plan", formats: f.join(","), folder: el("to").value.trim() }); } catch (e) { p = { error: e.message }; }
    if (n === asked && dlg.isConnected) { plan = p; draw(); }
  };
  let typing = 0;
  el("to").oninput = () => { clearTimeout(typing); typing = setTimeout(look, 300); };
  dlg.querySelectorAll("[name=tc-f]").forEach(x => x.onchange = look);
  for (const k of ["loud", "own", "trim", "replace"]) el(k).onchange = draw;
  for (const [k, less] of [["lufs", 0], ["ceiling", MP3_LESS]]) {  // the MP3's go along with the rest's, until they're typed in
    const own = el(`mp3_${k}`); let typed = false;
    own.oninput = () => { typed = true; };
    el(k).addEventListener("input", () => { const v = tcVal(el(k).value); if (!typed && !isNaN(v)) own.value = Math.max(TC_NUM[k][0], Math.round((v - less) * 100) / 100); });
  }
  el("browse")?.addEventListener("click", async e => {
    const b = e.currentTarget, was = b.textContent; b.disabled = true; b.textContent = "Waiting…";
    try { const r = await postJSON("/api/mix-copies", { id, do: "folder", folder: el("to").value.trim() }); if (r.path) { el("to").value = r.path; look(); } } catch (err) { el("msg").innerHTML = `<span class="err">${esc(err.message)}</span>`; }
    b.disabled = false; b.textContent = was;
  });
  el("go").onclick = () => {
    const f = formats(), loud = el("loud").checked, own = loud && f.includes("mp3") && el("own").checked;
    const opts = { formats: f.join(","), to: el("to").value.trim(), bitrate: +el("bitrate").value, no_loudness: !loud, no_limit: !el("limit").checked, no_trim: !el("trim").checked, replace: !el("reprow").hidden && el("replace").checked };
    const wrong = tcRead(dlg, [...(loud ? ["lufs", "ceiling"] : []), ...(own ? ["mp3_lufs", "mp3_ceiling"] : []), ...(el("trim").checked ? ["silence"] : [])], opts);
    if (wrong) el("msg").innerHTML = `<span class="err">${esc(wrong)}</span>`; else tcRun(dlg, id, opts);
  };
  draw(); dlg.showModal(); look();
}
// Which files are a mix's transcoded ones
async function copiesDialog(id) {
  let d; try { d = await api("saved-file", { id }); } catch (e) { return toast(esc(e.message)); }
  let C = d.copies, changed = false; if (!C) return;
  const dlg = document.createElement("dialog"); dlg.className = "write trans"; document.body.appendChild(dlg);
  dlg.addEventListener("close", () => { dlg.remove(); if (changed) { LOGS = null; if (S.page === "mixes" || S.page === "files") route(); } });
  const send = async (b, body) => {
    const was = b.textContent; b.disabled = true; if (body.browse) b.textContent = "Waiting for the file dialog…";
    try { const r = await postJSON("/api/mix-copies", { id, ...body }); if (r.files) { C = r; changed = true; return draw(); } } catch (e) { dlg.querySelector("#cp-msg").innerHTML = `<span class="err">${esc(e.message)}</span>`; }
    b.disabled = false; b.textContent = was;
  };
  const draw = () => {
    const l = MIXPAIR.copies({ copies: C });
    dlg.innerHTML = `<h3>Transcoded files</h3><div class="small muted">What you made of ${esc(baseName(d.file))} to upload. A FLAC or MP3 of the same name beside it is found by itself.</div>
      <div class="cp">${l.map((f, i) => `<div><span class="p"><b>${esc(f.kind)}</b> ${esc(f.file)}${f.gone ? ` <span class="err">not found</span>` : ""}</span><button data-cp="${i}" data-tip="Not this mix's: take it off the list. The file itself stays." aria-label="Take ${esc(baseName(f.file))} off the list">✕</button></div>`).join("") || `<div class="dim small">None yet.</div>`}</div>
      <div class="filters" style="margin-top:8px">${C.can_browse ? `<button id="cp-browse">Choose a file…</button>` : ""}<input type="text" id="cp-path" aria-label="The file's path" placeholder="${C.can_browse ? "or paste its path" : "paste the file's path"}"><button id="cp-use">Add</button></div>
      ${l.some(f => f.lufs == null && !f.gone) ? `<div class="note">Fill in what's missing measures the ones not measured yet.</div>` : ""}
      <div class="filters" style="margin-top:12px"><button data-close>Close</button><span class="small" id="cp-msg" role="status"></span></div>`;
    dlg.querySelector("[data-close]").onclick = () => dlg.close();
    dlg.querySelectorAll("[data-cp]").forEach(b => b.onclick = () => send(b, { do: "forget", file: l[+b.dataset.cp].file }));
    dlg.querySelector("#cp-browse")?.addEventListener("click", e => send(e.currentTarget, { do: "choose", browse: true }));
    const path = dlg.querySelector("#cp-path"), use = dlg.querySelector("#cp-use");
    use.onclick = () => send(use, { do: "choose", path: path.value });
    path.onkeydown = e => { if (e.key === "Enter") { e.preventDefault(); use.click(); } };
  };
  draw(); dlg.showModal();
}
document.addEventListener("click", e => {
  const a = e.target.closest("[data-mixcopies]"), t = e.target.closest("[data-mixtrans]"), l = e.target.closest("[data-mixlower]");
  if (l) { e.preventDefault(); if (MIX_ID) lowerDialog(MIX_ID, l.dataset.mixlower); return; }
  if (a) { e.preventDefault(); if (MIX_ID) copiesDialog(MIX_ID); } else if (t) transcodeDialog(t.dataset.mixtrans);
});
// One segment of a mix's timeline. view: "hype" or "loudness" (from lo to hi LUFS); fade: a style that fades it (a genre,
// style or mood picked, solid = one is), picked: that one's line in the tip; grow: its width, against the others'
function mixBar(s, pl, { view, lo, hi, fade = "", solid = false, picked = "", grow }) {
  const tip = `${s.start}–${s.end}${picked ? `\n${picked}` : ""}\n${pl.hype != null ? `hype ${pl.hype.toFixed(1)} · ` : ""}${s.lufs} LUFS\n${s.dj_genre || "–"} · ${s.bpm ?? "–"} BPM · ${keyName(s.camelot) || "–"}${KEYNOTE === "musical" ? "" : ` (${s.key || ""})`}\n${(s.styles || []).join(", ")}${s.mood ? `\nmood: ${Object.entries(s.mood).sort((x, y) => y[1] - x[1]).map(([k, v]) => `${k} ${pct(v)}`).join(" · ")}` : ""}${pl.tracks.length ? "\n♪ " + pl.tracks.join("\n♪ ") : s.tracks?.length ? "\n♪ " + s.tracks.join("\n♪ ") : ""}`;
  const none = view === "hype" && pl.hype == null, height = view === "hype" ? pl.hype * 10 : ((s.lufs ?? lo) - lo) / (hi - lo || 1) * 100;
  return `<div class="seg ${none ? "none" : pl.guessed && !solid ? "pred" : ""}" style="${none ? "" : `height:${height}%;${pl.colour ? `background:var(--c-${pl.colour.toLowerCase()});` : ""}`}${fade}${grow ? `flex-grow:${grow};` : ""}" data-tip="${esc(tip)}"></div>`;
}
// A mix's numbers, for one (renderMix, whose genre and mood have their own cards) and for two side by side: [label, cell,
// what of `diffs` it shows, its tip]. xs: [{ d: the analysis, n: MIXPAIR.sums, sums: stripSums, tracks }]
function mixFacts(xs, diffs, moods) {
  const one = !diffs, most = (l, k, n = 2) => (l || []).slice(0, n).map(g => esc(g[k])).join(", ") || "–";
  const keys = k => k ? [`${k.close} of ${k.all} changes in key`, ...(k.two ? [`${k.two} two steps away`] : []), ...(k.clash ? [`${k.clash} ${k.clash === 1 ? "clashes" : "clash"}`] : [])].join(", ") : "–";
  return [["Length", x => esc(x.d.duration || "–")], ["Tracks", x => x.tracks.length || "–"],
    [term("hype", "Hype"), x => x.sums ? `${x.sums.mean.toFixed(1)} on average, highest ${x.sums.top.toFixed(1)} at ${clockS(x.sums.at)}` : "–", "hype"],
    ["Colours", x => x.sums?.colours.length ? `Mostly ${x.sums.colours.map(c => `${sw(c)} ${esc(c)}`).join(" and ")}` : "–"],
    ...(one ? [] : [["Genre", x => most(x.d.dj_genre, "genre"), "genre"]]),
    ...(one || diffs.some(x => x.key === "bpm") ? [["Tempo", x => x.n.bpm ? `${Math.round(x.n.bpm)} BPM` : "–", "bpm"]] : []),
    ...(one ? [] : [["Mood", x => moods.map(m => `${esc(m)} ${pct(x.n.mood[m])}`).join(", ") || "–", ...(moods.filter(m => diffs.some(x => x.key === m)).slice(0, 1))]]),
    ["Vocals", x => x.n.vocals == null ? "–" : `${pct(x.n.vocals)} of the mix`, "vocals"],
    ...(xs.some(x => x.tracks.length) ? [["Keys", x => keys(x.n.keys), "inKey", `Each change of track, key to key as heard. In key: the same key or one step on the ${KEYNOTE === "musical" ? "circle of fifths" : `${KEYNOTES[KEYNOTE]} wheel`}.`],
      ["A new track", x => x.n.pace ? `every ${clockS(x.n.pace.usual)} or so (from ${clockS(x.n.pace.min)} to ${clockS(x.n.pace.max)})` : "–", "pace", "How long after one track starts the next one does: the middle value, the shortest and the longest."]] : []),
    ["Loudness", x => x.n.lufs == null ? "–" : `${x.n.lufs.toFixed(1)} ${term("lufs")}${inCopy(x.d, "lufs")}`, "lufs"],
    [term("peak"), x => `${x.d.peak ? peakDb(x.d.peak) : "not measured"}${inCopy(x.d, "true_db")}${x.d.peak ? `, ${peakClips(x.d.peak)}` : ""}`, "clips"],
    ...(xs.some(x => one ? x.d.copies && saLive() || copyFiles(x.d).length : copyFiles(x.d).length) ? [["Transcoded", x => copyCell(x.d, one), "", "The files you made of the recording to upload: the FLAC and MP3 of the same name beside it, what Transcode… made, and any you choose. Their loudness and highest peak."]] : []),
    ...(xs.some(x => x.d.peak?.true_db != null || copyFiles(x.d).length) ? [["Before uploading", x => uploadCell(x.d, one), "", `Streaming sites convert what you upload, and peaks over ${UPLOAD_PEAK} dB can distort then. Transcode… makes a file that's ready, or turn the finished recording down this much in your editor.`]] : []),
    ...(xs.some(x => x.d.peak?.at_limit != null) ? [["At the limit", x => x.d.peak?.at_limit == null ? "–" : `${pct(x.d.peak.at_limit)} of the mix`, "limit", "How much of the mix, second by second, reaches the highest level a file can hold. A limiter keeps it from clipping there, but the more it has to, the less punch the kicks have: turn the master down a little to give it room."]] : [])];
}
const factLabel = ([l, , , tip]) => tip ? `<span class="term" tabindex="0" data-tip="${esc(tip)}">${l}</span>` : l;
// One mix's numbers in a card
function mixNums(d, plays) {
  const tl = d.timeline || [], end = tl.length ? toSec(tl.at(-1).end) : 0, r1 = h => h == null ? null : Math.round(h * 10) / 10;
  const x = { d, tracks: d.tracklist?.tracks || [], sums: plays.some(p => p.hype != null) ? stripSums({ at: tl.map(s => toSec(s.start)), end, hype: plays.map(p => r1(p.hype)), colour: plays.map(p => p.colour) }) : null };
  x.n = MIXPAIR.sums(d, x.sums?.mean);
  const rows = mixFacts([x]).map(r => [factLabel(r), r[1](x)]).filter(r => r[1] !== "–");
  return `<div class="card" data-foldable><h3>In numbers</h3><dl class="nums">${rows.map(([l, v]) => `<div><dt>${l}</dt><dd>${v}</dd></div>`).join("")}</dl></div>`;
}
// Two mixes' timelines under each other, on one time axis (A8), what differs, their numbers and tracklists (mixpair.js)
function renderPair() {
  const two = MIX_PAIR.map(x => ({ ...x, tl: x.d.timeline || [], plays: segmentPlays(x.d), name: mixTitle(x.f), sums: stripSums(x.f.strip), tracks: x.d.tracklist?.tracks || [] }));
  for (const x of two) x.end = x.tl.length ? toSec(x.tl.at(-1).end) : secs(x.d.duration);
  const canHype = two.some(x => x.plays.some(p => p.hype != null)), view = canHype ? mixView() : "loudness";
  const lufs = two.flatMap(x => x.tl.map(s => s.lufs ?? -40)), lo = Math.min(...lufs) - 2, hi = Math.max(...lufs), end = Math.max(...two.map(x => x.end), 1);
  const every = end <= 2700 ? 300 : end <= 9000 ? 900 : 1800, marks = Array.from({ length: Math.ceil(end / every) }, (_, i) => [i * every / end, clockS(i * every)]);
  const row = x => `<div class="pair-row"><div class="pair-h"><a href="${mixLink(x.f.id)}">${esc(x.name)}</a> <span class="dim small">${esc(x.d.duration || "")}</span></div>
      ${!x.tl.length ? `<div class="dim small">This analysis has no timeline: analyse the mix again.</div>`
        : `<div class="timeline" style="width:${(x.end / end * 100).toFixed(2)}%">${x.tl.map((s, i) => mixBar(s, x.plays[i], { view, lo, hi, grow: Math.max(1, toSec(s.end) - toSec(s.start)) })).join("")}</div>
        ${view === "hype" && !x.plays.some(p => p.hype != null) ? `<div class="dim small">No hype: nothing of its tracklist is in your library. Loudness shows both.</div>` : ""}`}</div>`;
  for (const x of two) x.n = MIXPAIR.sums(x.d, x.sums?.mean);
  const [a, b] = two, diffs = MIXPAIR.differs(a.n, b.n), said = MIXPAIR.words(diffs, pairNames(two)), moods = MIXPAIR.moods(a.n, b.n);
  const facts = mixFacts(two, diffs, moods);
  const label = r => diffs.some(x => x.key === r[2]) ? `<b>${factLabel(r)}</b>` : `<span class="muted">${factLabel(r)}</span>`;

  return `<div class="page-head"><div><h2>Two mixes side by side</h2><div class="muted">Untick one in the list to go back to the other.</div></div></div>
    <div class="card"><h3>What differs</h3>${said.map(w => `<div><b>${esc(w.name)}</b> ${esc(w.text)}</div>`).join("") || `<div>Not much: nothing measured in both is far apart.</div>`}</div>
    <div class="card"><div class="filters" style="margin-bottom:2px"><h3 style="margin:0">Timelines</h3><div class="spacer"></div>
        ${canHype ? `<div class="seg-toggle"><button data-mixview="hype" class="${view === "hype" ? "on" : ""}">Hype</button><button data-mixview="loudness" class="${view === "loudness" ? "on" : ""}">Loudness</button></div>` : ""}</div>
      ${two.map(row).join("")}
      ${tlAxis(marks, clockS(end))}
      <div class="legend"><span>height = ${view === "hype" ? `${term("hype")} 1-10` : "loudness"}${two.some(x => x.plays.some(p => p.colour)) ? ` · colour = your ${DJ()} colour of the track playing longest${two.some(x => x.plays.some(p => p.guessed)) ? " (faded: the model's guess)" : ""}` : ""}</span>${view === "hype" && two.some(x => x.plays.some(p => p.hype == null)) ? `<span><i style="background:var(--line-strong)"></i>track not in your library</span>` : ""}</div></div>
    <div class="card pair-nums"><h3>In numbers</h3>${table([{ h: "", f: label }, ...two.map(x => ({ h: x.name, f: r => r[1](x) }))], facts)}${facts.some(r => diffs.some(x => x.key === r[2])) ? `<div class="note">Bold: what differs most.</div>` : ""}${peakBtn()}</div>
    ${two.some(x => x.tracks.length) ? pairTracks(two) : ""}`;
}
// The two mixes' names in a sentence: the day, with the time when it's the same one (and the year when that differs)
function pairNames(two) {
  const t = two.map(x => recDate(x.f.recording)), full = two.map(x => x.name);
  if (full[0] === full[1]) return ["The first", "The second"];  // the same recording analysed twice
  if (!t[0] || !t[1]) return full;
  const o = { day: "numeric", month: "short", ...(t[0].getFullYear() !== t[1].getFullYear() ? { year: "numeric" } : {}) };
  return t.map(x => x.toLocaleString(undefined, t[0].toDateString() === t[1].toDateString() ? { ...o, hour: "2-digit", minute: "2-digit" } : o));
}
// Their tracklists next to each other, the tracks in both marked: "also at" goes to it in the other
function pairTracks(two) {
  const both = MIXPAIR.shared(two[0].tracks, two[1].tracks), twin = [new Map(both), new Map(both.map(([i, j]) => [j, i]))];
  const key = t => { const k = tKey(t); if (!k) return "–";
    const tip = [t.transition ? `From the track before, key to key as heard: ${t.transition}` : "", t.heard_camelot && t.camelot && t.heard_camelot !== t.camelot ? `Its own key is ${keyName(t.camelot)}` : ""].filter(Boolean).join("\n");
    return `<span class="chip ${t.transition === "clash" ? "bad" : t.transition === "two steps" ? "warn" : t.transition ? "good" : ""}" ${tip ? `data-tip="${esc(tip)}"` : ""}>${esc(keyName(k))}</span>`; };
  const side = (x, s) => { const lib = x.d.library || {}, rows = x.tracks.map((t, i) => ({ t, i, at: twin[s].get(i) }));
    return `<div><div class="pair-h"><a href="${mixLink(x.f.id)}">${esc(x.name)}</a></div>${!rows.length ? `<div class="dim small">This mix has no tracklist.</div>`
      : table([{ h: "Start", f: r => esc(r.t.start) },
        { h: "Track", f: r => trackName(r.t, false, false) + (r.at == null ? "" : `<button class="chip" data-pairgo="${1 - s}/${r.at}" data-tip="Go to it in the other mix">in both · there at ${esc(two[1 - s].tracks[r.at].start)}</button>`) },
        { h: "Hype", r: 1, f: r => lib[r.t.n] ? `<span class="nowrap">${sw(lib[r.t.n].colour, lib[r.t.n].guessed)} ${lib[r.t.n].hype ?? "–"}</span>` : "–" }, { h: "Key", f: r => key(r.t) }], rows,
        { rowAttr: r => `data-pairrow="${s}/${r.i}" ${r.at == null ? "" : `class="both"`}` })}</div>`; };
  const n = both.length, lists = two.every(x => x.tracks.length);
  return `<div class="card"><h3>Tracklists ${lists ? `<span class="dim small">${n ? `(${n} ${n === 1 ? "track" : "tracks"} in both, marked)` : "(no track in both)"}</span>` : ""}</h3>
    <div class="pair-lists">${two.map(side).join("")}</div><div class="note">Key as heard in the mix: green = in key with the track before, yellow = two steps away, red = a clash, grey = not known.</div></div>`;
}
document.addEventListener("click", e => {
  const b = e.target.closest("[data-pairgo]"), tr = b && document.querySelector(`[data-pairrow="${b.dataset.pairgo}"]`); if (!tr) return;
  document.querySelectorAll("#mix tr.found").forEach(x => x.classList.remove("found"));
  tr.classList.add("found"); tr.tabIndex = -1; tr.focus({ preventScroll: true }); tr.scrollIntoView({ block: "center" });
  tip.style.display = "none";
});
function renderMix(d) {
  const tl = d.timeline || [], tlist = d.tracklist, hl = d.highlights || [];
  const lufs = tl.map(s => s.lufs ?? -40), lo = Math.min(...lufs) - 2, hi = Math.max(...lufs);
  const hlSecs = hl.map(h => [toSec(h.start), toSec(h.end)]);
  const segHl = s => hlSecs.some(([a, b]) => toSec(s.start) < b && toSec(s.end) > a);
  const clipSecs = (d.peak?.clipping || []).map(c => [toSec(c.start), toSec(c.end)]), segClips = s => clipSecs.some(([a, b]) => toSec(s.start) <= b && toSec(s.end) > a);
  const everyX = Math.ceil(tl.length / 10);
  const segLength = s => { const n = Math.round(toSec(s.end) - toSec(s.start)); return n % 60 ? `${n}-second` : `${n / 60}-minute`; };
  const kl = tlist?.keylock;
  if (MIX_SHOWN !== d) {
    MIX_SEL = null;
    for (const k in SA_ADJ) delete SA_ADJ[k];  // another mix: its sub-mixes as found
  }
  MIX_SHOWN = d; MIX_PAIR = null;
  const sel = MIX_SEL, isOn = (kind, label) => !!sel && sel.kind === kind && sel.label === label;
  const genreBars = (d.dj_genre || []).map(g => ({ label: g.genre, value: g.score, sel: { kind: "genre", label: g.genre }, on: isOn("genre", g.genre) }));
  const str = sel ? mixSelStrength(d, sel) : null, trackStr = sel && tlist ? trackSelStrength(d, sel) : null;
  const segMood = tl.some(s => s.mood);
  const selName = sel ? `${sel.label}${sel.kind === "mood" ? " (mood)" : ""}` : "";
  // a segment without it fades; with it, fully there (a style or mood in proportion)
  const fade = i => !str || str[i] == null ? "" : `opacity:${(0.12 + 0.88 * str[i] ** 2).toFixed(2)};`;
  const plays = segmentPlays(d), canHype = plays.some(x => x.hype != null), view = canHype ? mixView() : "loudness";
  const lib = d.library || {};
  const segBar = (s, i) => mixBar(s, plays[i], { view, lo, hi, fade: fade(i), solid: !!str,
    picked: str?.[i] != null && sel.kind !== "genre" ? `${selName}: ${sel.kind === "mood" ? pct(s.mood[sel.label]) : `${Math.round(str[i] * 100)}% of its strongest segment`}` : "" });
  return `
    <div class="page-head"><div><h2>${esc(mixTitle({ recording: baseName(d.file) }))}</h2><div class="muted">${recDate(d.file) ? `${esc(baseName(d.file))} · ` : ""}${esc(d.duration)} · ${fmt(d.loudness?.integrated_lufs, 1)} ${term("lufs")}${SIMPLE() ? "" : ` · range ${fmt(d.loudness?.loudness_range_lu, 1)} ${term("lu")}`}${d.analysed_at ? ` · analysed ${esc(new Date(d.analysed_at).toLocaleString(undefined, { day: "numeric", month: "short", year: "numeric", hour: "2-digit", minute: "2-digit" }))}` : ""}${d.analysis_seconds ? (d.analysed_at ? ` (took ${Math.round(d.analysis_seconds)} s)` : ` · analysed in ${Math.round(d.analysis_seconds)} s`) : ""}</div></div></div>
    ${peakNote(d.peak)}
    ${mixNums(d, plays)}
    ${d.tracklist_skipped ? `<div class="note" style="margin-bottom:12px"><b>No tracklist check.</b> ${skippedNote(d)}</div>` : ""}
    <div class="grid">
      <div class="card"><h3>Genre of the mix</h3>${SIMPLE() ? scoreSentence(genreBars) : ""}${bars(worded(genreBars))}
        ${measured(`${SIMPLE() ? `<div class="note">Scores: ${(d.dj_genre || []).map(g => `${esc(g.genre)} ${fmt(g.score, 2)}`).join(", ")}</div>` : ""}
        ${d.genre_basis?.dj_genre ? `<div class="note">${esc(d.genre_basis.dj_genre)}</div>` : ""}
        ${d.dj_genre_uncorrected ? `<div class="note">As heard, without the psy limit: ${d.dj_genre_uncorrected.map(g => `${esc(g.genre)} ${g.score}`).join(", ")} (sped up, the models hear psy in most music)</div>` : ""}`)}</div>
      <div class="card"><h3>Mood</h3>${bars(Object.entries(d.mood || {}).map(([k, v]) => ({ label: k, value: v, ...(segMood ? { sel: { kind: "mood", label: k }, on: isOn("mood", k) } : {}) })), { max: 1, fmtVal: pct })}
        ${tl.length && !segMood ? `<div class="note">Analyse the mix again to see its moods along the timeline.</div>` : ""}
        ${SIMPLE() ? "" : `<div class="note">approachability ${fmt(d.approachability)}</div>`}
        ${SIMPLE() ? measured(`<div class="note">approachability ${fmt(d.approachability)} · loudness range ${fmt(d.loudness?.loudness_range_lu, 1)} ${term("lu")}</div>`) : ""}</div>
      <div class="card"><h3>Styles</h3>${bars(worded((d.discogs_styles_limited || d.discogs_styles || []).map(s => ({ label: s.style, value: s.score, sel: { kind: "style", label: s.style }, on: isOn("style", s.style) }))))}
        ${d.mixing ? `<div class="note">What the mixing (effects, stems, overlap) added: ${[...(d.mixing.up || []), ...(d.mixing.down || [])].map(esc).join(", ") || "nothing notable"}</div>` : ""}
        ${measured(`${SIMPLE() ? `<div class="note">Scores: ${(d.discogs_styles_limited || d.discogs_styles || []).map(s => `${esc(s.style)} ${fmt(s.score, 2)}`).join(", ")}</div>` : ""}
        ${d.discogs_styles_limited ? `<div class="note">Psy limited, as in the genre. As heard: ${(d.discogs_styles || []).slice(0, 4).map(s => `${esc(s.style)} ${s.score}`).join(", ")}</div>` : ""}`)}
</div>
    </div>
    ${tl.length ? `<div class="card" data-foldable><div class="filters" style="margin-bottom:2px"><h3 style="margin:0">Timeline</h3><div class="spacer"></div>
        ${sel ? `<button class="chip" data-mixsel="${esc(JSON.stringify(sel))}" data-tip="Stop showing it">${esc(selName)} ✕</button>` : ""}
        ${canHype ? `<div class="seg-toggle"><button data-mixview="hype" class="${view === "hype" ? "on" : ""}">Hype</button><button data-mixview="loudness" class="${view === "loudness" ? "on" : ""}">Loudness</button></div>` : ""}</div>
      <div class="dim small" style="margin-bottom:8px">${view === "hype" ? "Hype" : "Loudness"}${plays.some(x => x.colour) ? ` and ${DJ()} colour of the tracks you played` : ""} per ${segLength(tl[0])} segment; hover for more, click a genre, style or mood above to show where it is</div>
      <div class="timeline">${tl.map(segBar).join("")}</div>
      ${str ? `<div class="tl-clips tl-sel">${tl.map((s, i) => `<span style="opacity:${str[i] ?? 0}"></span>`).join("")}</div>` : ""}
      ${hl.length ? `<div class="tl-clips">${tl.map(s => `<span class="${segHl(s) ? "on" : ""}"></span>`).join("")}</div>` : ""}
      ${saTimelineRow(d, tl)}
      ${clipSecs.length ? `<div class="tl-clips tl-peak">${tl.map(s => `<span class="${segClips(s) ? "on" : ""}"></span>`).join("")}</div>` : ""}
      ${tlAxis(tl.flatMap((s, i) => i % everyX ? [] : [[i / tl.length, s.start]]), tl[tl.length - 1].end)}
      <div class="legend">${sel ? `<span><i style="background:var(--accent)"></i>${esc(selName)}: ${sel.kind === "genre" ? "the segment's genre" : sel.kind === "mood" ? "brighter = more of the segment sounds it, against the most" : "brighter = higher among the segment's top 3 styles, against the highest"}${str.every(v => !v) ? " (in no segment)" : ""}</span>` : ""}
        ${view === "hype" || plays.some(x => x.colour) ? `<span>height = ${view === "hype" ? `${term("hype")} 1-10` : "loudness"}${plays.some(x => x.colour) ? ` · colour = your ${DJ()} colour of the track playing longest${plays.some(x => x.guessed) ? " (faded: the model's guess)" : ""}` : ""}</span>` : ""}
        ${view === "hype" && plays.some(x => x.hype == null) ? `<span><i style="background:var(--line-strong)"></i>track not in your library</span>` : ""}
        ${hl.length ? `<span><i style="background:var(--text)"></i>contains a video clip suggestion</span>` : ""}${clipSecs.length ? `<span><i style="background:var(--bad)"></i>the recording distorts</span>` : ""}${MIXRUN.pieces(d).length ? `<span><i style="background:var(--good)"></i>possible sub-mix (click to go to it)</span>` : ""}${canHype || d.tracklist ? "" : `<span>${d.tracklist_skipped ? "No tracklist check (see above), so no hype or colours of what you played." : "Analyse it with the tracklist check to see the hype and colours of what you played."}</span>`}</div>
      <details style="margin-top:10px"><summary class="small muted">Table</summary>${table([{ h: "Time", f: s => `${esc(s.start)}–${esc(s.end)}` }, { h: "BPM", r: 1, f: s => fmt(s.bpm) }, { h: "Key", f: s => esc(keyName(s.camelot) || "–") },
        { h: "LUFS", r: 1, f: s => fmt(s.lufs, 1) }, ...(canHype ? [{ h: "Hype", r: 1, f: s => { const pl = plays[tl.indexOf(s)]; return pl.hype == null ? "–" : `${sw(pl.colour, pl.guessed)} ${fmt(pl.hype, 1)}`; } }] : []), { h: "Genre", f: s => esc(s.dj_genre || "–") }, { h: "Styles", f: s => `<span class="small">${esc((s.styles || []).join(", "))}</span>` }, { h: "Tracks", f: s => `<span class="small">${esc((s.tracks || []).join(" · "))}</span>` }], tl)}</details></div>` : ""}
    ${tlist ? `<div class="card" data-foldable><h3>Tracklist check <span class="dim small">against ${DJ()}'s history</span></h3>
      <dl class="facts"><dt>History</dt><dd class="mono" style="word-break:break-all">${esc(tlist.history)}</dd><dt>Recording start</dt><dd>${esc(tlist.recording_start)}</dd>
      ${kl ? `<dt>Key lock</dt><dd><b>${esc(kl.verdict)}</b> · ${esc(kl.summary)}${SIMPLE() ? "" : ` <span class="dim small">(${esc(kl.basis)}; blend lag ${kl.blend_lag_seconds} s)</span>`}</dd>` : ""}
      ${kl?.matches_per_lag && !SIMPLE() ? `<dt>Blend lag</dt><dd>${Object.entries(kl.matches_per_lag).map(([lag, n]) => `<span class="${+lag === kl.blend_lag_seconds ? "" : "dim"}">${lag} s: ${n}</span>`).join(" · ")} <span class="dim small">keys matching at each lag; a clear winner means the tracks' stretches are placed right</span></dd>` : ""}
      ${tlist.transitions ? `<dt>Changes</dt><dd>${Object.entries(tlist.transitions).map(([k, n]) => `${n} ${esc(k)}`).join(", ")} <span class="dim small">key to key as heard, on the ${term("camelot", KEYNOTE === "musical" ? "circle of fifths" : `${KEYNOTES[KEYNOTE]} wheel`)}</span></dd>` : ""}
      ${tlist.overlap_share != null ? `<dt>Overlap</dt><dd>${pct(tlist.overlap_share)} of the mix has two or more decks playing</dd>` : ""}</dl>
      ${kl && SIMPLE() ? measured(`<div class="note">Key lock judged on ${esc(kl.basis)}. Blend lag ${kl.blend_lag_seconds} s${kl.matches_per_lag ? `: keys matching at each lag ${Object.entries(kl.matches_per_lag).map(([lag, n]) => `${lag} s: ${n}`).join(" · ")}; a clear winner means the tracks' stretches are placed right` : ""}.</div>`) : ""}
      ${table([{ h: "#", r: 1, f: t => t.n }, { h: "Start", f: t => esc(t.start) }, { h: "Deck", f: t => esc(t.deck || "") }, { h: "Track", f: t => trackName(t, false, false) },
        ...(canHype ? [{ h: "Hype", r: 1, f: t => lib[t.n] ? `<span class="nowrap">${sw(lib[t.n].colour, lib[t.n].guessed)} ${lib[t.n].hype ?? "–"}</span>` : "–" }] : []),
        { h: "BPM", f: playedBpm },
        { h: "Key", f: t => `${esc(keyName(t.camelot) || "–")}${t.heard_camelot && t.heard_camelot !== t.camelot ? ` <span class="dim small">heard ${esc(keyName(t.heard_camelot))}</span>` : ""} ${keyChip(t)}`
          + (t.library_camelot && t.library_camelot !== t.camelot ? `<div class="dim small" data-tip="Our key (the CNN's, of the track alone) differs from ${DJ()}'s">ours ${esc(keyName(t.library_camelot))}</div>` : "")
          + (t.transition ? `<div class="small"><span class="chip ${t.transition === "clash" ? "bad" : t.transition === "two steps" ? "warn" : "good"}" data-tip="From the track before, key to key as heard">${esc(t.transition)}</span></div>` : "") },
        ...(tlist.tracks?.some(t => t.heard_mood) ? [{ h: "Mood", f: moodCell }] : []),
        { h: "Genre", f: t => `${esc(t.library_genre || "–")}${t.genre && t.genre !== t.library_genre ? ` → <b>${esc(t.genre)}</b>` : ""}${t.genre_uncorrected && t.genre_uncorrected !== t.genre ? `<div class="dim small">ungated ${esc(t.genre_uncorrected)}</div>` : ""}${SIMPLE() && mixingOf(t) ? `<details class="cellfold"><summary class="small muted">Mixing</summary><span class="small">${mixingOf(t)}</span></details>` : ""}` },
        ...(SIMPLE() ? [] : [{ h: "Mixing", f: t => t.mixing ? `<div class="small" style="min-width:150px">${mixingOf(t)}</div>` : "" }]),
        { h: "Judged on", f: t => `<span class="small dim">${esc(t.judged_on || t.note || "")}</span>` }], tlist.tracks || [],
        { rowAttr: (t, i) => { const n = `data-mixn="${esc(t.n)}" `, k = trackStr?.strength[i]; if (k == null) return n; const v = trackStr.value[i];
          return n + (k < 0.5 ? `style="opacity:.45"` : `style="background:color-mix(in srgb, var(--accent) ${Math.round(k ** 2 * 35)}%, transparent)" data-tip="${esc(`${selName}: ${sel.kind === "genre" ? "its genre as heard" : sel.kind === "mood" ? `${pct(v)} over its stretch of the mix` : `${fmt(v, 2)} over its stretch of the mix`}`)}"`); } })}</div>` : ""}
    ${details("mix", [...(hl.length ? ["Video clip suggestions"] : []), ...(d.standalone ? ["Possible sub-mixes"] : []), "Raw JSON"],
      `${hl.length ? `<div class="card" data-foldable><h3>Video clip suggestions</h3>${table([{ h: "Rank", r: 1, f: h => h.rank }, { h: "Mix time", f: h => `${esc(h.start)}–${esc(h.end)}` },
        { h: "Video time", f: h => esc(h.video || "–") }, { h: "LUFS", r: 1, f: h => fmt(h.lufs, 1) }, { h: "Rise", r: 1, f: h => `${fmt(h.rise_lu, 1)} LU` }, ...(hl.some(h => h.energy != null) ? [{ h: "Energy", r: 1, f: h => pct(h.energy) }] : []), { h: "Track(s)", f: heardCell }], hl)}</div>` : ""}
    ${standalonePanel(d)}
    <details class="card"><summary class="muted">Raw JSON</summary><div class="tree" style="margin-top:8px">${tree(d)}</div></details>`)}`;
}

// A tracklist row's BPM on one line (F12): "124 → 144", the speed change in the tip
const playedBpm = t => !t.played_bpm ? fmt(t.bpm)
  : `<span class="nowrap" data-tip="${esc(`Its own ${fmt(t.bpm)} BPM, played at ${t.played_bpm}${t.speed ? ` (${t.speed})` : ""}`)}">${fmt(t.bpm)}→${t.played_bpm}</span>`;
const mixingOf = t => t.mixing ? [...(t.mixing.up || []), ...(t.mixing.down || [])].map(esc).join(", ") : "";

// The big sections on a mix's page and the all-mixes page fold (cards marked data-foldable; small ones don't, nor the
// cards side by side in a grid row, which stay as tall as their neighbours): click the heading. The choice is
// remembered per section name; data-foldable="closed" starts folded until opened.
const FOLD_KEY = "ta-mix-folded", OPEN_KEY = "ta-mix-unfolded";
const foldSet = k => { try { return new Set(JSON.parse(localStorage.getItem(k) || "[]")); } catch (e) { return new Set(); } };
const foldName = h => (h.firstChild?.textContent || h.textContent).trim();
function setupFolds() {
  const folded = foldSet(FOLD_KEY), opened = foldSet(OPEN_KEY);
  document.querySelectorAll("#mix .card[data-foldable], #fview .card[data-foldable]").forEach(card => {
    const h = card.querySelector(":scope > h3, :scope > .filters > h3");
    if (!h || h.dataset.fold) return;
    h.dataset.fold = "1"; h.classList.add("foldable");
    (h.parentElement === card ? h : h.parentElement).classList.add("fold-head");
    const name = foldName(h);
    card.classList.toggle("folded", card.dataset.foldable === "closed" ? !opened.has(name) : folded.has(name));
  });
}
new MutationObserver(setupFolds).observe(document.body, { childList: true, subtree: true });
document.addEventListener("click", e => {
  const h = e.target.closest("h3.foldable"); if (!h || e.target.closest("button, a, input, select, label, textarea")) return;
  const card = h.closest(".card"), name = foldName(h), now = card.classList.toggle("folded");
  for (const [k, add] of [[FOLD_KEY, now], [OPEN_KEY, !now]]) {
    const set = foldSet(k); add ? set.add(name) : set.delete(name);
    try { localStorage.setItem(k, JSON.stringify([...set])); } catch (e) { /* not remembered */ }
  }
});

// A clip's tracks: the one heard longest in bold, the others under it with their seconds in the clip.
function heardCell(c) {
  const ts = c.tracks || (c.track ? [{ name: c.track }] : []);
  if (ts.length < 2) return esc(ts[0]?.name || "");
  return `<b>${esc(ts[0].name)}</b> <span class="dim small">${ts[0].seconds} s</span>`
    + ts.slice(1).map(t => `<div class="dim small">+ ${esc(t.name)} · ${t.seconds} s</div>`).join("");
}
