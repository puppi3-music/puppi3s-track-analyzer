// ---------- hype ----------
const HF = { colour: "", bpm: "", tolerance: 4, key: "", gems: false, least: false };
const HYPE_TOP = 25;  // rows the Hype list shows on Simple before its "All … tracks" fold
// the Hype list's columns (right-click its headers to pick more, from the Tracks tab too)
const colourSort = n => n ? COLOURS.indexOf(n) + 1 || 98 : 99;
// say: the line above the table when you sort by it, then the other way (a column from the Tracks tab: hypeOrder words it)
const HSPEC = { store: "ta-cols-hype", sortKey: "hypeSort", def: ["hype", "stars", "plays", "colour", "track", "bpm", "key"],
  groups: [["main", "Columns <span class=\"dim\">· drag a header to move it</span>"], ...TRACKS_GROUPS],
  cols: {
    hype: { h: "Hype", r: 1, hi: 1, say: ["most hype first", "least hype first"], sort: t => -(t.hype ?? -1), cell: t => hypeBadge(t.hype) },
    stars: { h: "Stars", hi: 1, say: ["most stars first", "fewest stars first"], sort: t => -(t.stars || 0), cell: t => t.stars ? "★".repeat(t.stars) : `<span class="dim">–</span>` },
    plays: { h: "Plays", r: 1, hi: 1, say: ["most played first", "least played first"], sort: t => -(t.plays ?? -1), cell: t => fmt(t.plays) },
    colour: { h: "Colour", say: ["sorted by colour, Red to Magenta", "sorted by colour, Magenta to Red"], sort: t => colourSort(t.colour),
      cell: t => colour(t.colour, !t.colour_is_yours) + (t.tr?.colour_guess ? guessMark() : "") },  // the app's own guess isn't your colour yet
    track: { h: "Track", fixed: 1, say: ["sorted by track, A to Z", "sorted by track, Z to A"], sort: SORTS.track, cell: trackName },
    bpm: { h: "BPM", r: 1, say: ["slowest first", "fastest first"], sort: t => t.bpm ?? 1e9, cell: t => fmt(t.bpm) },
    key: { h: "Key", get say() { const e = keysInOrder(); return [`sorted by key, from ${keyName(e[0])}`, `sorted by key, from ${keyName(e.at(-1))}`]; },
      sort: t => SORTS.key({ mix_camelot: t.camelot }), cell: t => esc(keyName(t.camelot) || "–") },
    ...trackCols(["hype", "colour", "track", "bpm", "key", "dj_rating", "dj_plays"]),
  } };
// the order the list is in: a clicked header's, else the one it came in (`came`)
function hypeOrder(came) {
  const s = S.hypeSort, c = HSPEC.cols[s?.key];
  return !c ? came : c.say ? c.say[s.dir > 0 ? 0 : 1] : `sorted by ${colHead(c)}${s.dir > 0 ? "" : ", the other way round"}`;
}
// The filters as the server takes them, and what's wrong with a field ({field: hint}): a wrong one isn't asked for
function hypeAsk(F) {
  const bad = {}, text = v => String(v ?? "").trim();
  const typed = text(F.key), key = keyCode(typed) || "", bpm = text(F.bpm), tol = text(F.tolerance);  // any notation (query.js); the server takes Camelot
  if (typed && !key) bad.key = `Key: type a key such as ${keyName("8A")} (Camelot 8A, Open Key 1m and Musical Am all work).`;
  if (bpm && !(+bpm > 0)) bad.bpm = "BPM: type a number above 0, such as 128.";
  if (tol && !(+tol >= 0)) bad.tolerance = "±%: type 0 or more, such as 4.";
  return { bad, q: { colour: F.colour, bpm: bad.bpm ? "" : bpm, tolerance: bad.tolerance ? "" : tol, key: bad.key ? "" : key, gems: F.gems ? 1 : 0, least: F.least ? 1 : 0 } };
}
async function pageHype(main) {
  for (const k of ["bpm", "tolerance"]) if (isNaN(HF[k])) HF[k] = "";  // half a number, which the field can't show again
  main.innerHTML = `
    <div class="page-head"><div><h2>Hype</h2><div class="muted">1-10 within your collection: rave sound and energy. Uses the scores from the last scan.</div></div>
      <div class="spacer"></div>${SNAP ? "" : `<button id="h-write" data-tip="Adds 'Hype 07' to Comment in ${DJ()}, after your own text (shows what changes first)">Write to ${DJ()}'s Comment…</button>`}</div>
    <div class="filters">
      <select id="h-colour" aria-label="Colour"><option value="">Any colour</option>${COLOURS.map(c => `<option ${c === HF.colour ? "selected" : ""}>${c}</option>`).join("")}</select>
      <label class="inline">BPM <input type="number" id="h-bpm" min="1" aria-describedby="h-hint" value="${esc(HF.bpm)}" placeholder="any"> ± <input type="number" id="h-tol" min="0" aria-label="How far from that BPM, in %" aria-describedby="h-hint" value="${esc(HF.tolerance)}" style="width:56px">%</label>
      <label class="inline">Mixes with key <input type="text" id="h-key" aria-describedby="h-hint" value="${esc(keyCode(HF.key) ? keyName(keyCode(HF.key)) : HF.key)}" placeholder="${keyName("8A")}" style="width:56px"></label>
      <label class="inline" data-tip="hype 8+ but 4 stars or fewer, or played at most once"><input type="checkbox" id="h-gems" ${HF.gems ? "checked" : ""}> gems</label>
      <label class="inline"><input type="checkbox" id="h-least" ${HF.least ? "checked" : ""}> least hype first</label>
    </div><div id="h-hint" class="small" role="status"></div><div id="h-behind"></div><div id="hres">${skeleton("rows")}</div>`;
  const box = $("#hres"), hint = $("#h-hint"), behind = $("#h-behind");
  const num = el => el.validity.badInput ? "?" : el.value;  // half a number ("-", "1e"): the field's value is empty
  const read = () => { HF.colour = $("#h-colour").value; HF.bpm = num($("#h-bpm")); HF.tolerance = num($("#h-tol")); HF.key = $("#h-key").value; HF.gems = $("#h-gems").checked; HF.least = $("#h-least").checked; load(); };
  main.querySelectorAll(".filters select, .filters input").forEach(el => el.addEventListener("change", read));
  $("#h-least").addEventListener("input", () => { S.hypeSort = null; });  // its order, not a clicked header's ("input" comes before "change")
  $("#h-write")?.addEventListener("click", () => writeDialog("hype_traktor"));
  let seq = 0, d = null, waiting = false;  // d: the answer shown
  const draw = () => {
    if (!d || !box.isConnected) return;
    // Simple: the first 25 rows (in the order picked), a fold below the table shows the rest in the same table
    const rows = d.tracks, cut = SIMPLE() && rows.length > HYPE_TOP ? HYPE_TOP : 0;
    const at = box.contains(document.activeElement) && document.activeElement.closest("tr[data-path]")?.dataset.path, left = box.querySelector(".tablewrap")?.scrollLeft;
    box.innerHTML = `<div class="muted small" style="margin-bottom:8px">${d.filters.join() === "none" ? `${d.scored} tracks` : `${d.matches} of ${d.scored} tracks match (${esc(keysIn(d.filters.join(", ")))})`}; ${esc(hypeOrder(d.order))}</div>
      <div class="card" style="padding:0">${colTable(HSPEC, colSort(HSPEC, [...rows]), { rowAttr: (t, i) => `class="click${cut && i >= cut ? " past" : ""}" data-path="${esc(t.path)}"`, cards: CARD_COLS, edge: t => t.colour })}</div>
      ${cut ? `<details class="more rest" data-more="hype" ${FOLDS.has("hype") ? "open" : ""}><summary><span class="nowrap">All ${rows.length} tracks</span>
        <span class="hint">the first ${cut} are shown; the filters above still search all of them</span></summary></details>` : ""}`;
    wireColHead(box.querySelector("thead"), HSPEC, draw);
    if (left) box.querySelector(".tablewrap").scrollLeft = left;
    const tr = at && [...box.querySelectorAll("tr[data-path]")].find(r => r.dataset.path === at);
    if (tr) { tr.tabIndex = -1; tr.focus({ preventScroll: true }); }  // J / K go on from there
    if (panelOpen()) panelSteps();
  };
  const join = () => { if (d) { const now = d; joinTracks(now.tracks, () => { if (now === d) draw(); }); } };  // the Tracks tab's columns
  // quiet: the same list after something changed its tracks. It stays as it is until the new one is here, or if that fails
  async function load(quiet = false) {
    const ask = ++seq, { q, bad } = hypeAsk(HF);  // a later filter change wins; leaving the tab drops the answer
    hint.textContent = Object.values(bad).join(" ");
    for (const [k, id] of [["bpm", "#h-bpm"], ["tolerance", "#h-tol"], ["key", "#h-key"]]) bad[k] ? $(id).setAttribute("aria-invalid", "true") : $(id).removeAttribute("aria-invalid");
    const keep = quiet && !waiting;  // the list shown is already the one these filters ask for
    waiting = !keep;
    getTracks().then(() => { const h = viewBehind(); if (ask === seq && behind.isConnected && behind._is !== h) behind.innerHTML = behind._is = h; }, () => {});
    let n;
    try { n = await api("hype", { lib: S.lib, ...q }); }
    catch (e) { if (ask === seq && box.isConnected && !keep) { waiting = false; d = null; box.innerHTML = errBox(e); } return; }
    if (ask !== seq || !box.isConnected) return;
    waiting = false;
    if (!n.scored) { d = null; box.innerHTML = empty("No hype scores yet", "Hype ranks every track 1-10 by rave sound and energy within your collection. It needs 20 scanned tracks and takes seconds.", toSetup("Score hype")); return; }
    if (!n.matches) { d = null; box.innerHTML = empty("No tracks match", `None of the ${n.scored} scored tracks match ${esc(keysIn(n.filters.join(", ")))}.`); return; }
    if (d) { const was = new Map(d.tracks.map(t => [t.path, t.tr])); for (const t of n.tracks) t.tr = was.get(t.path); }  // those columns don't blink while the Tracks list comes
    d = n; join(); draw();
  }
  box.onclick = e => { const tr = e.target.closest("tr[data-path]"); if (tr) openTrack(tr.dataset.path); };
  S.redrawHype = () => { join(); draw(); };  // the phone width crossed, a guessed colour checked: the rows again, no new answer
  S.reloadHype = () => box.isConnected ? load(true) : undefined;  // an edit, an undo or a job changed the tracks
  load();
}

// ---------- colours ----------
// the colour review's columns (right-click its headers to pick more, from the Tracks tab too)
const reviewStatus = t => (t.meets_apply_threshold ? `<span class="chip warn">over threshold</span> ` : "") + (t.kept ? `<span class="chip">kept</span>` : "")
  + (t.recoloured ? `<span class="chip good" data-tip="You recoloured it since training. Retrain to learn from it; it then leaves this list.">recoloured&nbsp; ${sw(t.recoloured)}${esc(t.recoloured)}</span>` : "")
  + (t.colour_removed ? `<span class="chip" data-tip="You took its colour off in ${DJ()} since training. Retrain, and it leaves this list.">colour removed</span>` : "");
const reviewDone = t => t.kept || t.recoloured || t.colour_removed;  // nothing left to mark
// The list is drawn whole at every mark: gives the keyboard focus back to what had it (a row's Approve is then its ✕)
function keepFocus(box) {
  const f = document.activeElement;
  if (!f || !box.contains(f) || f.matches(".term")) return () => {};
  const path = f.closest("tr[data-path]")?.dataset.path, heads = [...box.querySelectorAll("[data-ckall]")].indexOf(f);
  return () => {
    const tr = path != null && [...box.querySelectorAll("tr[data-path]")].find(r => r.dataset.path === path);
    const to = tr ? (f.matches("tr") ? tr : f.matches("input") ? tr.querySelector("[data-ck]") : tr.querySelector(`button[data-mark="${f.dataset.mark}"]`) || tr.querySelector("button[data-mark]")) || tr
      : heads >= 0 ? box.querySelectorAll("[data-ckall]")[heads] : f.id ? box.querySelector(`#${f.id}`) : f.dataset.sel ? box.querySelector(`[data-sel="${f.dataset.sel}"]`) : f.matches("summary") ? box.querySelector("summary") : null;
    const el = to || box.querySelector("#c-write:not(:disabled)") || box.querySelector("[data-ckall]");  // a bar that's gone: Write, else the list
    if (el === tr && tr && !tr.hasAttribute("tabindex")) tr.tabIndex = -1;
    el?.focus({ preventScroll: true });
  };
}
const CSPEC = { store: "ta-cols-colours", sortKey: "colourSort", def: ["track", "yours", "sounds", "gap", "confidence", "status"],
  groups: [["main", "Columns <span class=\"dim\">· drag a header to move it</span>"], ...TRACKS_GROUPS],
  cols: {
    track: { h: "Track", fixed: 1, sort: t => `${t.artist || ""} ${t.title || t.file}`.toLowerCase(), cell: trackName },  // as Tracks sorts; the file on hover (L4)
    yours: { h: "Yours", sort: t => colourSort(t.colour_removed ? null : t.your_colour), cell: t => colour(t.colour_removed ? null : t.your_colour) },
    sounds: { h: "Sounds like", sort: t => colourSort(t.sounds_like), cell: t => colour(t.sounds_like, false, "What it sounds like to the colour model") },
    gap: { h: "Gap", r: 1, hi: 1, sort: t => -(t.gap ?? -1), cell: t => fmt(t.gap) },
    confidence: { h: "Confidence", r: 1, hi: 1, sort: t => -(t.confidence ?? -1),
      cell: t => t.confidence == null ? "–" : `<span class="nowrap">${pct(t.confidence)} <span class="dim small">${esc(nearRange(t.sounds_like))}</span></span>` },
    position: { h: "Position on your scale", r: 1, sort: t => t.position ?? 99, cell: t => fmt(t.position) },
    status: { h: "Status", sort: t => -(2 * !!t.meets_apply_threshold + !!t.kept + 4 * !!(t.recoloured || t.colour_removed)), cell: reviewStatus },
    ...trackCols(["track", "colour"]),
  } };
async function pageColours(main) {
  const me = S.routeId, viewOn = S.libs.loaded_view, viewTip = viewOn ? `${S.libs.loaded_app || DJ()} has the ${viewOn} BPM view loaded. Switch back first (Tempo view tab), then write` : "";
  const RSEL = new Set();  // ticked review rows (paths)
  const markCell = t => t.colour_set
    ? `<span class="nowrap"><span class="chip warn" data-tip="The colour you picked on the Tracks tab: happens when you press Write">will recolour to&nbsp; ${sw(t.colour_set)}${esc(t.colour_set)}</span> <button class="mini" data-mark="" data-p="${esc(t.path)}" data-tip="Leave its colour as it is">✕</button></span>`
    : reviewDone(t) ? "" : t.marked
    ? `<span class="nowrap"><span class="chip ${t.marked === "approve" ? "warn" : ""}" data-tip="Marked: happens when you press Write">${t.marked === "approve"
        ? `will recolour to&nbsp; ${sw(t.sounds_like)}${esc(t.sounds_like)}` : `will keep&nbsp; ${sw(t.your_colour)}${esc(t.your_colour)} always`}</span> <button class="mini" data-mark="" data-p="${esc(t.path)}" data-tip="Unmark">✕</button></span>`
    : `<span class="nowrap"><button class="mini" data-mark="approve" data-p="${esc(t.path)}" data-tip="Mark: recolour it ${esc(t.sounds_like)} when you press Write">Approve ${esc(t.sounds_like)}${t.confidence_exact != null ? ` (${pct(t.confidence_exact)})` : ""}</button> <button class="mini" data-mark="keep" data-p="${esc(t.path)}" data-tip="Mark: keep your ${esc(t.your_colour)} always when you press Write">Keep ${esc(t.your_colour)}</button></span>`;
  const reviewTable = rows => colTable(CSPEC, rows, {
    lead: SNAP ? [] : [{ h: `<input type="checkbox" data-ckall aria-label="Tick every track in this list">`, raw: 1,
      f: t => reviewDone(t) ? "" : `<input type="checkbox" data-ck="${esc(t.path)}" aria-label="Tick" ${RSEL.has(t.path) ? "checked" : ""}>` }],
    tail: SNAP ? [] : [{ h: "", r: 1, f: markCell }], rowAttr: t => `class="click" data-path="${esc(t.path)}"` });
  main.innerHTML = `<div class="page-head"><div><h2>Colours</h2><div class="muted">What your colour scale means, and where the model disagrees with you.</div></div></div>
    <div id="c-learn"></div><div id="c-model">${skeleton("card", "Loading the colour model…")}</div><div id="c-explain">${skeleton("card", `Loading the profile (reads ${DJ()}'s collection and History)…`)}</div>`;
  const [rv, ex, kp] = await Promise.allSettled([api("colours/review", { limit: 200 }), api("colours/explain"), api("colours/kept")]);
  const m = $("#c-model"); if (!m || me !== S.routeId) return;  // left the tab (or came back to it) while it loaded
  m.className = "";
  let newReview = null, kept = kp.value?.always_kept || [];  // newReview: takes the review read again, once there is one
  // nothing learned from your own colours yet: said once, not as the errors the command line gives
  const unlearned = rv.status === "rejected" && /^No colour model yet|the starter model learned/.test(rv.reason.message);
  if (unlearned) m.innerHTML = empty("Your colours aren't learned yet", `Colour 30 or more tracks in ${DJ()}, and the app learns what your colours mean. This tab then shows your colour scale, and the tracks that sound like a different colour.`, toSetup("Learn your colours", "colours"));
  else if (rv.status === "rejected") m.innerHTML = errBox(rv.reason);
  else {
    let r, byPath, picks;  // picks: the tracks with a colour picked on the Tracks tab (A5), most not in this list
    const take = n => { r = n; byPath = new Map(r.tracks.map(t => [t.path, t])); picks = new Set(r.picked_paths || []); };
    take(rv.value);
    const draw = () => {
      const refocus = keepFocus(m);
      const a = r.accuracy || {};
      const retrain = r.recoloured_since_training;
      const list = colSort(CSPEC, [...r.tracks]);  // sorted as you clicked; at first biggest gap first
      const marks = r.tracks.filter(t => t.marked), approve = marks.filter(t => t.marked === "approve").length, nK = marks.length - approve,
        picked = picks.size, nA = approve + picked;
      m.innerHTML = `<div class="tiles">
        <div class="tile"><div class="v">${fmt(a.average_error_per_colour)}</div><div class="l">average error per colour (in colours)</div></div>
        <div class="tile"><div class="v">${pct(a.within_one_colour)}</div><div class="l">within one colour</div></div>
        <div class="tile"><div class="v">${pct(a.exact)}</div><div class="l">exactly right</div></div>
        <div class="tile"><div class="v" style="font-size:15px;padding-top:6px">${esc(r.trained_at)}</div><div class="l">trained · ${esc(r.model || "")}</div></div>
      </div>
      <div class="card"><h3>Tracks that disagree with their colour <span class="dim small">(cross-validated: predicted without seeing the track)</span></h3>
        <div class="note" style="margin:0 0 10px">${r.apply_threshold.tracks_meeting_it} meet the recolour threshold (${term("gap")} ≥ ${r.apply_threshold.min_gap}, ${term("confidence")} ≥ ${pct(r.apply_threshold.min_confidence)}).
        ${r.always_kept ? `${r.always_kept} you chose to keep always.` : ""}
        ${retrain ? `${plural(retrain, "track")} you recoloured since training ${retrain === 1 ? "is" : "are"} marked <b>recoloured</b> (or <b>colour removed</b>) until you retrain.` : ""}
        ${SNAP ? "" : `<button class="mini" id="c-recolour" style="margin-left:4px" ${viewOn ? `disabled title="${viewTip}"` : ""}>Recolour them in ${DJ()}…</button>`}
        ${SNAP ? "" : `<br>Or mark tracks one by one (or tick several): <b>Approve</b> recolours to what it sounds like, <b>Keep</b> keeps your colour always. Nothing changes until you press Write.`}</div>
        ${(marks.length || picked) && !SNAP ? `<div class="selbar"><b>Marked: ${[nA && `${nA} to recolour`, nK && `${nK} to keep`].filter(Boolean).join(", ")}</b>
          <button class="primary" id="c-write" ${viewOn && nA ? `disabled title="${viewTip}"` : `data-tip="Preview first; ${DJ()} closed${nA ? "" : ` isn't needed: keeping writes nothing to ${DJ()}`}"`}>Write…</button>
          <button id="c-unmark">Unmark all</button><span class="small muted" id="c-markmsg"></span></div>` : ""}
        <div id="c-sel"></div>
        ${reviewTable(list.slice(0, 25))}
        ${r.tracks.length > 25 ? `<details ${m.dataset.more ? "open" : ""}><summary class="small muted" style="margin-top:8px;cursor:pointer">Show ${r.tracks.length - 25} more</summary>${reviewTable(list.slice(25))}</details>` : ""}
      </div>`;
      m.querySelectorAll("thead").forEach(th => wireColHead(th, CSPEC, draw));
      m.querySelector("details")?.addEventListener("toggle", e => { m.dataset.more = e.target.open ? "1" : ""; });
      $("#c-recolour")?.addEventListener("click", e => { e.stopPropagation(); writeDialog("colors_recolour", {}, () => route()); });
      $("#c-write")?.addEventListener("click", () => writeDialog("colors_write_marked", {}, () => route()));
      $("#c-unmark")?.addEventListener("click", () => mark([...marks.map(t => t.path), ...picks], null));
      selbar(); refocus();
    };
    const mark = async (paths, action) => {
      try {
        await postJSON("/api/colours/mark", { paths, action });
        RSEL.clear(); colourMarked(paths, action);  // draws the list too (S.colourMarked)
      } catch (err) { const el = $("#c-markmsg") || $("#c-selmsg") || $("#c-sel"); if (el) el.textContent = err.message; }  // a row's button with no bar yet: #c-sel
    };
    S.colourMarked = (paths, action) => {  // marked here, in the track panel, or by the Undo of a Set colour on the Tracks tab
      if (me !== S.routeId || !m.isConnected) return;
      if (COLOURS.includes(action)) { S.reloadColours(); return; }
      for (const p of paths) { picks.delete(p); const t = byPath.get(p); if (t) { delete t.colour_set; if (action) t.marked = action; else delete t.marked; } }
      draw();
    };
    const selbar = () => {
      const box = $("#c-sel"), n = RSEL.size;
      m.querySelectorAll("table").forEach(tb => {  // each list's header box: ticked when all its rows are
        const all = tb.querySelector("[data-ckall]"), cks = [...tb.querySelectorAll("[data-ck]")];
        if (all) { all.checked = cks.length > 0 && cks.every(c => c.checked); all.indeterminate = !all.checked && cks.some(c => c.checked); }
      });
      if (!box) return;
      if (!n) { box.innerHTML = ""; return; }
      box.innerHTML = `<div class="selbar"><b>${plural(n, "track")} ticked</b>
        <button data-sel="approve" data-tip="Mark them: recolour to what they sound like when you press Write">Approve</button>
        <button data-sel="keep" data-tip="Mark them: keep your colours always when you press Write">Keep</button>
        <button data-sel="unmark">Unmark</button>
        <button data-sel="clear">Clear</button><span class="small muted" id="c-selmsg"></span></div>`;
      box.querySelector('[data-sel="clear"]').onclick = () => { RSEL.clear(); m.querySelectorAll("[data-ck]").forEach(c => { c.checked = false; }); selbar(); };
      box.querySelector('[data-sel="approve"]').onclick = () => mark([...RSEL], "approve");
      box.querySelector('[data-sel="keep"]').onclick = () => mark([...RSEL], "keep");
      box.querySelector('[data-sel="unmark"]').onclick = () => mark([...RSEL], null);
    };
    m.onchange = e => {
      const ck = e.target.closest("[data-ck], [data-ckall]");
      if (!ck) return;
      const boxes = ck.dataset.ckall != null ? [...ck.closest("table").querySelectorAll("[data-ck]")] : [ck];
      for (const b of boxes) { b.checked = ck.checked; if (ck.checked) RSEL.add(b.dataset.ck); else RSEL.delete(b.dataset.ck); }
      selbar();
    };
    // ⌘-click (Ctrl-click off a Mac) ticks a row, Shift-click every one from the last row clicked, as on the Tracks tab
    let anchor = null;
    const tick = (ck, range) => {
      const boxes = [...ck.closest("table").querySelectorAll("[data-ck]")];
      const paths = range ? PICKED.range(boxes.map(b => b.dataset.ck), anchor, ck.dataset.ck) : [ck.dataset.ck];
      const on = range || !ck.checked;
      for (const b of boxes) if (paths.includes(b.dataset.ck)) { b.checked = on; if (on) RSEL.add(b.dataset.ck); else RSEL.delete(b.dataset.ck); }
      if (!range || !boxes.some(b => b.dataset.ck === anchor)) anchor = ck.dataset.ck;
      selbar();
    };
    m.onclick = e => {
      const tr = e.target.closest("tr[data-path]"), ck = tr?.querySelector("[data-ck]"), how = SNAP ? null : PICKED.click(e, MAC);
      if (ck && e.target === ck) { if (how === "range") tick(ck, true); else anchor = ck.dataset.ck; return; }  // its own change event does the rest
      if (e.target.closest("input, button:not([data-mark])")) return;  // a tick box or a bar button, not the row
      const mk = e.target.closest("button[data-mark]");
      if (mk) return mark([mk.dataset.p], mk.dataset.mark || null);
      if (!tr || how === "menu") return;
      if (how && ck) return tick(ck, how === "range");
      anchor = tr.dataset.path; openTrack(tr.dataset.path);
    };
    m.onmousedown = e => { if (e.shiftKey && !SNAP && e.target.closest("tr[data-path]")) e.preventDefault(); };
    const learn = () => retrainBars($("#c-learn"), ["colours"], { colours: r.recoloured_since_training && `${r.recoloured_since_training} of them on the list below` });
    joinTracks(r.tracks, () => { if (m.isConnected) draw(); }); draw(); learn();
    newReview = n => {
      take(n);
      for (const p of [...RSEL]) if (!byPath.has(p) || reviewDone(byPath.get(p))) RSEL.delete(p);
      joinTracks(r.tracks, () => { if (m.isConnected) draw(); }); draw(); learn();
    };
  }
  // a hand edit or Hold in the track panel, or a Forget: list the track as recoloured / kept, or not, straight away
  let asked = 0;
  S.reloadColours = async () => {
    if (!m.isConnected) return;
    const n = ++asked, [r, k] = await Promise.allSettled([newReview && api("colours/review", { limit: 200 }), api("colours/kept")]);
    if (!m.isConnected || n !== asked) return;
    if (r.value) newReview(r.value);  // one that failed: the list stays as it was
    if (k.value) { kept = k.value.always_kept; drawKept(); }
  };
  const x = $("#c-explain"); x.className = "";
  if (ex.status === "rejected") x.innerHTML = `${unlearned ? "" : `<div class="card"><h3>Colour profile</h3>${errBox(ex.reason)}</div>`}<div id="c-kept"></div>`;
  else x.innerHTML = colourProfile(ex.value);
  const k = $("#c-kept");
  const drawKept = (msg = "") => {
    k.innerHTML = kept.length ? `<div class="card"><h3>Kept always <span class="dim small">(Recolour them… skips these)</span></h3>
      ${table([{ h: "Track", f: trackName }, { h: "Your colour", f: t => colour(t.your_colour) }, { h: "Since", f: t => esc(t.kept_since) },
        ...(SNAP ? [] : [{ h: "", f: t => `<button class="mini" data-forget="${esc(t.path)}" data-tip="Take it off this list, so the review can suggest a new colour for it again">Forget</button>` }])], kept)}
      <div class="small muted" id="c-keptmsg">${esc(msg)}</div></div>` : "";
  };
  k.onclick = async e => {
    const b = e.target.closest("button[data-forget]"); if (!b) return;
    const path = b.dataset.forget;
    b.disabled = true;
    try {
      kept = (await postJSON("/api/colours/forget", { paths: [path] })).always_kept;
      drawKept(); colourHeld(); S.reloadColours();  // the review list drops its "kept" chip
      if (panelOpen() && $("#drawer").dataset.path === path) reopen(path).catch(() => {});
    } catch (err) { b.disabled = false; const el = $("#c-keptmsg"); if (el) el.textContent = err.message; }
  };
  drawKept();
}
// what the colours mean (colours/explain)
function colourProfile(e) {
  const names = e.colours;
  const profRows = Object.entries(e.profile).map(([feat, per]) => {
    const vals = names.map(n => per[n]).filter(v => v != null), lo = Math.min(...vals), hi = Math.max(...vals);
    return `<tr><td>${esc(feat)}${e.correlations[feat] != null ? ` <span class="dim small" data-tip="Spearman correlation with Red=1 … Magenta=7">ρ ${e.correlations[feat] > 0 ? "+" : ""}${e.correlations[feat]}</span>` : ""}</td>${names.map(n => {
      const v = per[n], s = v == null || hi === lo ? 0 : (v - lo) / (hi - lo);
      return `<td class="h" style="background:color-mix(in srgb, var(--bar) ${Math.round(s * 50)}%, transparent)" data-tip="${esc(feat)} · ${n}: ${v ?? "–"}">${v == null ? "–" : Math.abs(v) >= 100 ? v.toFixed(0) : Math.abs(v) >= 10 ? v.toFixed(1) : v.toFixed(2)}</td>`;
    }).join("")}</tr>`;
  }).join("");
  const sets = e.sets.by_colour;
  return `
    <div class="card"><h3>Profile per colour <span class="dim small">(${e.tracks} coloured tracks; darker = highest of the row)</span></h3>
      <div class="tablewrap"><table class="heat"><thead><tr><th>Feature</th>${names.map(n => `<th class="r">${colour(n)}<div class="dim small">${e.tracks_per_colour[n]}</div></th>`).join("")}</tr></thead><tbody>${profRows}</tbody></table></div>
      <div class="note">${e.notes.map(esc).join("<br>")}</div></div>
    ${SIMPLE() ? `<div id="c-kept"></div>` : ""}
    ${details("colours", ["Strongest links to the scale", "Where in a set", "Playlists", "Artists"], `<div class="grid two">
      <div class="card"><h3>Strongest links to the scale</h3>${bars(e.strongest_links.map(l => ({ label: l.feature, value: Math.abs(l.correlation), valText: (l.correlation > 0 ? "+" : "") + l.correlation + (l.correlation > 0 ? " → Magenta" : " → Red") })), { max: 1 })}</div>
      <div class="card"><h3>Where in a set <span class="dim small">(${e.sets.sessions} History sessions)</span></h3>
        ${table([{ h: "Colour", f: n => colour(n) }, { h: "Plays", r: 1, f: n => sets[n].plays },
          ...["first_third", "middle_third", "last_third"].map(k => ({ h: k.replace("_", " "), r: 1, f: n => `<span style="display:inline-block;width:${Math.round(sets[n][k] * 60)}px;height:8px;background:var(--bar);border-radius:0 3px 3px 0;margin-right:6px"></span>${pct(sets[n][k])}` }))],
          names.filter(n => sets[n]))}</div>
    </div>
    <div class="grid two">
      <div class="card"><h3>Playlists <span class="dim small">(3+ coloured tracks, hardest first)</span></h3>
        ${table([{ h: "Playlist", f: p => esc(p.playlist) }, { h: "Tracks", r: 1, f: p => p.tracks }, { h: "Avg", r: 1, f: p => p.average },
          { h: "Mix", f: p => `<div class="stack">${names.filter(n => p.counts[n]).map(n => `<div class="sw-${n}" style="flex:${p.counts[n]}" data-tip="${n}: ${p.counts[n]}"></div>`).join("")}</div>` },
          { h: "Stands out", f: p => p.stands_out.map(n => colour(n)).join(" ") }], e.playlists)}</div>
      <div class="card"><h3>Artists</h3>${e.artists ? `<div class="muted small" style="margin-bottom:8px">${e.artists.artists_with_3_plus} artists with 3+ tracks. Their tracks sit ${e.artists.spread_within_artist} colours from the artist's average, random groups ${e.artists.spread_random_groups}.</div>
        ${table([{ h: "Artist", f: a => esc(a.artist) }, { h: "Tracks", r: 1, f: a => a.tracks }, { h: "Average", f: a => `${colour(a.average_colour)} <span class="dim small">${a.average}</span>` }], e.artists.top)}` : `<div class="dim">Not enough artists with 3+ tracks.</div>`}</div>
    </div>`)}
    ${SIMPLE() ? "" : `<div id="c-kept"></div>`}`;
}

// ---------- tempo ----------
// a tempo view into the DJ app, and back (a preview first): this tab's buttons and the palette
const tempoLoad = bpm => writeDialog("tempo_load", { bpm });  // the DJ app only: Lexicon has its own button on the Setup tab
const tempoNative = () => writeDialog("tempo_native", { lexicon: !!S.libs.lexicon_view });
const tempoSwitch = bpm => writeDialog("tempo_switch", { bpm });  // Traktor or Rekordbox: from the view it has straight to another, one undo back
// What makes the DJ app hold `want` (a BPM; null: each track's own tempo) when L.loaded_view isn't it: the button's
// action and words. Traktor and Rekordbox go straight from one view to another; Lexicon goes back to normal first.
function tempoMatch(want, L, dj, viewApp) {
  if (!want) return { act: "native", text: `Switch ${viewApp} back to normal…` };
  if (!L.loaded_view) return { act: "load", text: `Load ${want} BPM into ${dj}…` };
  return viewApp === "Traktor" || viewApp === "Rekordbox" ? { act: "switch", text: `Switch ${viewApp} to ${want} BPM…` } : { act: "native", text: `Switch ${viewApp} back to normal…` };
}
const tempoMatchBtn = (want, cls = "") => { const m = tempoMatch(want, S.libs, DJ(), VIEWAPP());  // libNote's (cls "mini": its 12 px line) and the Tempo view tab's (data-tv-match: the handler below)
  return `<button${cls ? ` class="${cls}"` : ""} data-tv-match="${m.act}" data-bpm="${want || ""}" data-tip="Shows what changes first; nothing is written until you say so">${esc(m.text)}</button>`; };
document.addEventListener("click", e => {
  const b = e.target.closest("[data-tv-match]"), bpm = b && +b.dataset.bpm;
  if (b) ({ native: tempoNative, load: () => tempoLoad(bpm), switch: () => tempoSwitch(bpm) })[b.dataset.tvMatch]?.();
});
// the apps holding a tempo view right now: Lexicon's may be the only one (the DJ app's was switched back without it)
const viewApps = L => [L.loaded_view && VIEWAPP(), L.lexicon_view && "Lexicon"].filter(Boolean);
// #tempo without a BPM: the view the other tabs show (this tab's menu picks it for them too: setLib), then the one the DJ app has, then 145 (the app's own default), then any
const tempoPick = (views, L, lib) => [views.find(v => v.id === lib)?.bpm, L.loaded_view, 145].find(b => b && views.some(v => v.bpm === +b)) ?? views[0].bpm;
async function pageTempo(main, bpmArg) {
  const views = S.libs.libraries.filter(l => l.bpm);
  if (!views.length) {
    main.innerHTML = `<div class="page-head"><div><h2>Tempo view</h2></div></div>` + empty("No tempo view scanned yet",
      "A tempo view hears your catalogue stretched to the tempo you play at, with key lock, and shows which genres, colours and hype change.",
      toSetup("Scan a tempo view", "tempo"));
    return;
  }
  const bpm = +(bpmArg || tempoPick(views, S.libs, S.lib)), me = S.routeId;
  let d;
  try { d = await api("tempo/report", { bpm, limit: 25 }); }
  catch (e) { if (me === S.routeId) main.innerHTML = `<div class="page-head"><div><h2>Tempo view</h2></div></div>${errBox(e)}`; return; }
  if (me !== S.routeId) return;  // another tab, or another view picked, meanwhile
  const orNone = (rows, none, html) => rows.length ? html() : `<div class="dim small">${none}</div>`;  // not a table's bare headers
  const brief = (rows, none) => orNone(rows, none, () => table([{ h: "Track", f: r => esc(r.track) }, { h: "BPM", r: 1, f: r => fmt(r.bpm) }, { h: "Genres", f: r => esc(r.genres) },
    { h: "Colour", f: r => esc(r.colour || "–") }, { h: "Hype", f: r => `<span style="white-space:nowrap">${esc(r.hype)}</span>` }], rows));
  const toBars = o => Object.entries(o).map(([k, v]) => ({ label: k, value: v }));
  const max = Math.max(1, ...Object.values(d.genres_native), ...Object.values(d.genres_at_bpm));  // 1: a view with no genres or colours yet
  const cmax = Math.max(1, ...Object.values(d.colours_native), ...Object.values(d.colours_at_bpm));
  const ordered = o => COLOURS.filter(c => o[c]).map(c => ({ label: c, value: o[c] }));
  // the cards, laid out per mode: Simple keeps your colours and most hype open, the rest in a Details fold
  const gOwn = `<div class="card"><h3>Genres at own tempo</h3>${bars(toBars(d.genres_native), { max })}</div>`;
  const gAt = `<div class="card"><h3>Genres at ${d.bpm} BPM</h3>${bars(toBars(d.genres_at_bpm), { max })}</div>`;
  const flips = `<div class="card"><h3>Most common genre changes</h3>${orNone(d.genre_flips, `No track's top genre changes at ${d.bpm} BPM.`, () => table([{ h: "From", f: f => esc(f.from) }, { h: "", f: () => "→" }, { h: "To", f: f => esc(f.to) }, { h: "Tracks", r: 1, f: f => f.tracks }], d.genre_flips))}</div>`;
  // none: the files changed since the view was scanned (or there was no colour model), so nothing heard at this BPM is kept
  const yours = !d.colours_coloured_tracks ? `<div class="card"><h3>Your colours at ${d.bpm} BPM</h3><div class="dim small">No colours heard at ${d.bpm} BPM yet. If you've learned your colours, scan this view again${SNAP ? "." : ` on <a href="#setup">Setup</a>, under Tempo view.`}</div></div>`
    : `<div class="card"><h3>Your colours at ${d.bpm} BPM</h3>
        ${table([{ h: "Yours", f: ([n]) => colour(n) }, { h: "Tracks", r: 1, f: ([, v]) => v.tracks }, { h: "Mean shift", r: 1, f: ([, v]) => (v.mean_shift > 0 ? "+" : "") + v.mean_shift },
          { h: `Now`, f: ([, v]) => `<div class="stack">${COLOURS.filter(c => v.now[c]).map(c => `<div class="sw-${c}" style="flex:${v.now[c]}" data-tip="${c}: ${v.now[c]}"></div>`).join("")}</div>` }],
          COLOURS.filter(c => d.by_your_colour[c]).map(c => [c, d.by_your_colour[c]]))}
        <div class="grid" style="margin-top:12px;grid-template-columns:1fr 1fr;gap:12px"><div><div class="small muted">own tempo</div>${bars(ordered(d.colours_native), { max: cmax, colourLabels: true })}</div>
        <div><div class="small muted">at ${d.bpm} BPM</div>${bars(ordered(d.colours_at_bpm), { max: cmax, colourLabels: true })}</div></div></div>`;
  const noShift = `No colours heard at ${d.bpm} BPM yet.`, heard = d.colour_mean_shift != null, noHype = `No hype scored at ${d.bpm} BPM yet.`;
  const hardest = `<div class="card"><h3>Turn hardest at ${d.bpm} BPM</h3>${brief(d.hardest_turns, heard ? `No track turns harder at ${d.bpm} BPM.` : noShift)}</div>`;
  const prettiest = `<div class="card"><h3>Turn prettiest at ${d.bpm} BPM</h3>${brief(d.prettiest_turns, heard ? `No track turns prettier at ${d.bpm} BPM.` : noShift)}</div>`;
  const most = `<div class="card"><h3>Most hype at ${d.bpm} BPM</h3>${brief(d.most_hype, noHype)}</div>`;
  const risers = `<div class="card"><h3>Biggest hype risers</h3>${brief(d.hype_risers, d.most_hype.length ? `No track gains hype at ${d.bpm} BPM.` : noHype)}</div>`;
  const behind = d.view_missing ? ` <b>${plural(d.view_missing, "track")} of your normal library ${d.view_missing === 1 ? "isn't" : "aren't"} in this view yet</b>${SNAP ? "" : `: scan them in <a href="#setup/tempo">Setup's Tempo view step</a>`}.` : "";
  const apps = viewApps(S.libs);
  main.innerHTML = `
    <div class="page-head"><div><h2>Tempo view: ${d.bpm} BPM</h2><div class="muted">Your catalogue as heard stretched to ${d.bpm} BPM with key lock, compared with each track at its own tempo.${behind}</div></div>
      <div class="spacer"></div>${views.length > 1 ? `<select aria-label="Which tempo view" data-tip="Overview, Tracks and Hype show the one you pick too. To go back: View → This page shows → Own BPM" onchange="setLib(this.value)">${views.map(v => `<option value="${esc(v.id)}" ${v.bpm === bpm ? "selected" : ""}>${v.bpm} BPM</option>`).join("")}</select>` : ""}
      ${!SNAP && apps.length ? `<button id="tv-native">Switch ${esc(apps.join(" and "))} back to normal…</button>` : ""}
      ${SNAP ? "" : !S.libs.loaded_view ? `<button id="tv-load" data-tip="${DJ()}'s genres, colours and hype as heard at ${d.bpm} BPM (shows what changes first; switch back any time)">Load into ${DJ()}…</button>`
        : +S.libs.loaded_view !== d.bpm && ["Traktor", "Rekordbox"].includes(VIEWAPP()) ? tempoMatchBtn(d.bpm) : ""}</div>
    <div class="tiles">
      <div class="tile"><div class="v">${d.tracks}</div><div class="l">tracks compared</div></div>
      <div class="tile"><div class="v">${d.tempo_change.median_pct > 0 ? "+" : ""}${d.tempo_change.median_pct}%</div><div class="l">median tempo change (${d.tempo_change.min_pct > 0 ? "+" : ""}${d.tempo_change.min_pct}% … ${d.tempo_change.max_pct > 0 ? "+" : ""}${d.tempo_change.max_pct}%)</div></div>
      <div class="tile"><div class="v">${d.genre_changed}</div><div class="l">top genre changed</div></div>
      <div class="tile"><div class="v">${d.colours_coloured_tracks ? `${d.colour_changed} <span class="dim" style="font-size:14px">/ ${d.colours_coloured_tracks}</span>` : "–"}</div><div class="l">colour changed</div></div>
      <div class="tile"><div class="v">${d.colour_mean_shift > 0 ? "+" : ""}${fmt(d.colour_mean_shift)}</div><div class="l">mean colour shift (+ = prettier)</div></div>
    </div>
    ${SIMPLE() ? `${yours}${most}${details("tempo", [`Genres at own tempo`, `Genres at ${d.bpm} BPM`, `Most common genre changes`, `Biggest hype risers`, `Turn hardest at ${d.bpm} BPM`, `Turn prettiest at ${d.bpm} BPM`],
      `<div class="grid two">${gOwn}${gAt}</div><div class="grid two">${flips}${risers}</div>${hardest}${prettiest}`)}`
      : `<div class="grid two">${gOwn}${gAt}</div><div class="grid two">${flips}${yours}</div>${hardest}${prettiest}<div class="grid two">${most}${risers}</div>`}`;
  $("#tv-load")?.addEventListener("click", () => tempoLoad(d.bpm));
  $("#tv-native")?.addEventListener("click", tempoNative);
}

