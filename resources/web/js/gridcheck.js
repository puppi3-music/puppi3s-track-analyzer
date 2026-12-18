// ---------- beat grid check (gridfix.py): does Traktor's grid sit on the kicks? ----------
// A row under the panel's waveform (box._gridRow; box = #cuebox): the reading, a close look on that waveform, and the fix.
// It's kept as an element and put back by drawCues, since every cue change draws the box again.
const gridMs = v => `${v > 0 ? "+" : ""}${(+v).toFixed(Math.abs(v) < 10 ? 1 : 0)} ms`;
const gridShift = box => +(box?._gridRow?.querySelector("#gr-shift")?.value || 0);  // ms the fix would move it; 0 without one
const gridLineAt = (g, ms) => { const beat = 60000 / g.bpm; return g.grid_ms + Math.round((ms - g.grid_ms) / beat) * beat; };  // the grid line nearest a time
const gridSpot = g => gridLineAt(g, g.preview_ms ?? (g.section_starts_ms || [])[Math.floor((g.section_starts_ms || []).length / 2)] ?? g.grid_ms);  // where the kick was measured
function renderGrid(g) {
  const n = g.agreeing ?? (g.sections || []).filter(x => x != null).length;  // the stretches that agreed with the reading
  const appr = g.approved != null;  // an approved fix stays visible (and can be taken back) whatever the check reads now
  const ign = !appr && g.ignored && g.state === "off";  // you clicked "The grid is right": said so, with Take back
  const fix = appr || g.state === "off", chip = (cls, text) => `<span class="chip ${cls}">${text}</span>`;
  const say = appr && g.offset_ms == null ? [chip("warn", "fix approved"), `The check now reads ${g.state === "drift" ? `a BPM drift (${gridMs(g.drift_ms)} from start to end)` : "no steady kick"} on this grid, so it can't confirm the approved move: check it by ear, or take it back.`]
    : fix ? [chip(ign ? "good" : "warn", appr ? "fix approved" : ign ? "✓ marked as right" : `kick ${gridMs(g.offset_ms)}`), `The kick lands <b>${gridMs(g.offset_ms)}</b> ${g.offset_ms > 0 ? "after" : "before"} ${DJ()}'s grid lines, the same in ${n} stretches across the track.${g.lead_in ? ` That's the size of an MP3's lead-in (51.2 ms), what you get from a grid set on a stem file made without it, so the fix is set to exactly that.` : ""}${ign ? " You said the grid is right, so it won't be proposed again (unless the grid changes in " + DJ() + ")." : ""}`]
    : g.state === "drift" ? [chip("warn", "BPM drifts"), `The kick moves ${gridMs(g.drift_ms)} against the grid from the start of the track to the end: ${DJ()}'s BPM looks slightly off. Moving the grid can't fix that; check the BPM in ${DJ()}.`]
    : g.state === "on" ? [chip("good", "on the kicks"), `The kick lands ${gridMs(g.offset_ms)} from the grid lines (${n} stretches measured).`]
    : [chip("", "couldn't tell"), "No steady kick to measure against the grid."];
  const stem = fix && !ign ? g.stem : null;
  const stemNote = !stem ? "" : stem.matches === false
    ? `<div class="warnbox small" style="margin:0"><b>Its stem file is ${gridMs(stem.shift_ms)} off the track.</b> Traktor uses one grid for both, so they can't both be right: remake the stem first, then close and reopen this track to check again. <span class="mono dim">${esc(stem.stem.split(/[\\/]/).slice(-2).join("/"))}</span></div>`
    : stem.matches ? `<div class="small muted">Its stem file lines up with the track, so the moved grid fits both.</div>`
    : `<div class="small dim">Stem file: ${esc(stem.why || "not compared")}.</div>`;
  const spots = (g.section_starts_ms || []).map((t, i) => [t, (g.sections || [])[i]]);
  const read = v => v == null ? "no clear kick" : `kick ${gridMs(v)}`;
  const look = `<div class="gridpart small needwave" id="gr-lookbox" hidden>${spots.length ? `<select id="gr-at" aria-label="Where to look" data-tip="The stretches the check measured, with where it read the kick in each">${spots.map(([t, v]) =>
      `<option value="${t}" ${t === g.preview_ms ? "selected" : ""}>${mmss(t / 1000)} · ${read(v)}</option>`).join("")}</select>` : ""}
      <span class="muted say">White lines: ${DJ()}'s grid.${fix && !ign ? " <b>Yellow dashed</b>: the grid moved by the amount below." : ""} The kick's attack (red) should start on the line.</span></div>`;
  const fixes = !fix ? "" : ign ? `<div class="gridpart small">
      <button type="button" class="mini needwave" data-click="now" data-label="▶ Click on the grid now" data-tip="Four bars where the kick plays, looped, with a click on each of ${DJ()}'s grid lines">▶ Click on the grid now</button>
      <button type="button" id="gr-unignore" data-tip="Not right after all: show the proposed fix again">Take back</button></div>` : `<div class="gridpart small">
      <button type="button" class="mini needwave" data-click="now" data-label="▶ Click on the grid now" data-tip="Four bars where the kick plays, looped, with a click on each of ${DJ()}'s grid lines as they are now">▶ Click on the grid now</button>
      <button type="button" class="mini needwave" data-click="moved" data-label="▶ Click on the moved grid" data-tip="The same bars with the click on the moved grid lines: it should land on the kick">▶ Click on the moved grid</button>
      <label class="inline">move it <input type="number" id="gr-shift" step="0.1" value="${esc(g.approved ?? g.suggested_ms)}" style="width:72px"> ms ${g.offset_ms > 0 ? "later" : "(negative: earlier)"}</label>
      ${appr ? `<span class="chip good">✓ approved: ${gridMs(g.approved)}, not in ${DJ()} yet</span><button type="button" id="gr-write" class="primary">Write grid fixes to ${DJ()}…</button><button type="button" id="gr-unapprove">Take back</button>`
        : `<button type="button" id="gr-approve" class="primary" data-tip="Your cues, loops and markers on this track move by the same amount, so they stay on the beat">Approve</button><button type="button" id="gr-ignore" data-tip="Leave this grid as it is: it won't be proposed again unless the grid changes">The grid is right</button>`}</div>`;
  return `<div class="gridpart small"><b>Beat grid</b> ${say[0]} <span class="muted say">${say[1]}</span>
      <button type="button" class="mini needwave" id="gr-look" aria-pressed="false" data-tip="Zooms the waveform in to two beats where the kick was measured, with the grid lines bright">Check it closely</button>
      <span id="gr-msg" class="muted" role="status"></span></div>${look}${stemNote}${fixes}`;
}
async function loadGrid(t, g) {
  const box = $("#cuebox"), row = box?._gridRow; if (!row) return;
  try { g ??= await api("grid", { path: t.path }); } catch (e) { row.innerHTML = `<div class="gridpart small"><b>Beat grid</b> <span class="dim">${esc(e.message)}</span></div>`; return; }
  if ($("#drawer").dataset.path !== t.path) return;
  box._grid = g; row.innerHTML = renderGrid(g);
  const q = s => row.querySelector(s), shift = () => gridShift(box), msg = m => { const e = q("#gr-msg"); if (e) e.textContent = m; };
  const after = async (d, text) => { await loadGrid(t, d); msg(text); S.tracks = {}; trayDraw(); reloadList(); };
  const moved = () => { box._wave?.redraw(); if (CLICK.moved) deckClick(); };  // the dashed lines and the click follow the amount
  q("#gr-look").onclick = () => gridLook(box, !box._look);
  q("#gr-at")?.addEventListener("change", e => gridLook(box, true, +e.target.value));
  row.querySelectorAll("[data-click]").forEach(b => b.onclick = () => gridHear(box, b.dataset.click === "moved"));
  q("#gr-shift")?.addEventListener("input", moved);
  q("#gr-approve")?.addEventListener("click", async () => { try { await after(await postJSON("/api/grid/approve", { path: t.path, shift_ms: shift() }), "Approved"); } catch (e) { msg(e.message); } });
  q("#gr-unapprove")?.addEventListener("click", async () => { try { await after(await postJSON("/api/grid/approve", { path: t.path, shift_ms: null }), "Taken back"); } catch (e) { msg(e.message); } });
  q("#gr-ignore")?.addEventListener("click", async () => { try { await after(await postJSON("/api/grid/ignore", { path: t.path, on: true }), ""); } catch (e) { msg(e.message); } });
  q("#gr-unignore")?.addEventListener("click", async () => { try { await after(await postJSON("/api/grid/ignore", { path: t.path, on: false }), "Taken back"); } catch (e) { msg(e.message); } });
  q("#gr-write")?.addEventListener("click", () => writeGrids(async () => { S.tracks = {}; trayDraw(); await reopen(t.path, true); reloadList(); }));
  if (!q("#gr-shift")) CLICK.moved = false;  // no fix any more: the click is on the grid as it is
  drawCorr(box); moved(); deckClick(); gridLookUi(box); deckUi();
}
// the close look: the panel's waveform at two beats, with bright grid lines (and the moved ones, dashed); off puts the view back
function gridLook(box, on, ms) {
  const w = box._wave, g = box._grid; if (!w || !g) return;
  if (on) {
    const beat = 60000 / g.bpm, at = ms != null ? gridLineAt(g, ms) : gridSpot(g);
    box._look ??= { v0: w.st.v0, v1: w.st.v1 };
    w.setView((at - beat / 4) / 1000, (at + 2.25 * beat) / 1000);
    deckSeek(at / 1000, deckPlaying() || !!DECK.waiting, DECK.loop ? [at / 1000, (at + 16 * beat) / 1000] : null);  // Play starts here
  } else { const { v0, v1 } = box._look; box._look = null; w.setView(v0, v1); }
  gridLookUi(box);
}
function gridLookUi(box) {
  const row = box._gridRow, b = row?.querySelector("#gr-look"); if (!b) return;
  b.textContent = box._look ? "Done checking" : "Check it closely"; b.setAttribute("aria-pressed", String(!!box._look)); b.classList.toggle("on", !!box._look);
  row.querySelector("#gr-lookbox").hidden = !box._look;
}
// ▶ Click on the grid now / the moved grid: four bars looped in the deck. The other one while it plays only moves the click
function gridHear(box, moved) {
  const g = box._grid, beat = 60 / g.bpm, sel = box._look && box._gridRow.querySelector("#gr-at");
  const a = (sel ? gridLineAt(g, +sel.value) : gridSpot(g)) / 1000, same = DECK.loop && Math.abs(DECK.loop[0] - a) < 0.01 && Math.abs(DECK.loop[1] - a - 16 * beat) < 0.01;
  if (same && CLICK.on && CLICK.moved === moved) return deckToggle();  // its ⏸
  CLICK.on = true; CLICK.moved = moved;
  const tick = box.querySelector("#dk-click"); if (tick) tick.checked = true;
  if (same) { deckClick(); deckUi(); } else deckSeek(a, true, [a, a + 16 * beat]);
}
// the panel's cue box: deck, waveform, the beat grid's row under it, the approve list
function corrPlace(box) {  // under the waveform; after everything else without one
  drawCorr(box);
  const slot = box.querySelector("#gridslot"); box._gridRow?.classList.toggle("nowave", !slot);
  if (!box._corr) return;
  if (slot) slot.replaceWith(box._corr); else box.append(box._corr);
}
function drawCues(c, box, t) {
  box._c = c;
  box.innerHTML = renderCues(c); drawWave(c, box);
  corrPlace(box);
  if (SNAP) return;
  bindApprove(c, box, t); deckAttach(c, box); gridLookUi(box);
}
// drawn again (the same cues, or just read): what you ticked, picked, typed and opened stays, and the scroll. Only what
// differs from how it was drawn, as what's approved may be another now; a row that can't be ticked any more stays unticked
function redrawCues(c, box, t, after) {
  if (!after && !box.querySelector("#approve")) return drawCues(c, box, t);  // nothing ticked yet
  const q = sel => [...box.querySelectorAll(sel)], KINDS = ["target", "slot", "as", "nm"];
  const ticks = q("#approve input[data-key]").filter(i => i.checked !== i.defaultChecked).map(i => [i.dataset.key, i.checked]);
  const was = e => e.options ? ([...e.options].find(o => o.defaultSelected) || e.options[0])?.value : e.defaultValue;
  const vals = KINDS.flatMap(k => q(`#approve [data-${k}]`).filter(e => e.value !== was(e)).map(e => [k, e.dataset[k], e.value]));
  const open = new Map(q("#approve details").map(d => [d.id, d.open])), shown = q("#approve [data-hand]:not([hidden])").map(e => e.dataset.hand), scroll = [];
  for (let e = box; e; e = e.parentElement) scroll.push([e, e.scrollTop]);
  drawCues(c, box, t);
  const find = (k, v) => box.querySelector(`#approve [data-${k}="${CSS.escape(v)}"]`);
  ticks.forEach(([k, on]) => { const i = find("key", k); if (i && !i.disabled) i.checked = on; });
  vals.forEach(([k, key, v]) => { const e = find(k, key); if (e && (!e.options || [...e.options].some(o => o.value === v && !o.disabled))) e.value = v; });
  q("#approve details").forEach(d => { if (open.has(d.id)) d.open = open.get(d.id); });
  shown.forEach(k => { const e = find("hand", k); if (e) { e.hidden = false; const g = box.querySelector("#byhand"); if (g) g.hidden = false; } });  // moves you opened by hand stay open
  scroll.forEach(([e, y]) => { e.scrollTop = y; });
  after?.();
  box.querySelector("#approve")?.dispatchEvent(new Event("change"));  // the pads, waveform and slot labels follow the ticks
}
// Write every approved grid fix into the chosen DJ app (= `grids apply`): a preview first, then the write, then Undo.
async function writeGrids(onDone) {
  const dlg = document.createElement("dialog"); dlg.className = "write"; document.body.appendChild(dlg);
  dlg.addEventListener("close", () => dlg.remove());
  const show = (html, buttons) => {
    dlg.innerHTML = `<h3>Write grid fixes to ${DJ()}</h3>${html}<div class="filters" style="margin-top:12px">${buttons}<button data-close>Close</button><span class="small muted" id="wr-msg"></span></div>`;
    dlg.querySelector("[data-close]").onclick = () => dlg.close();
  };
  const fail = e => { const m = dlg.querySelector("#wr-msg"); if (m) m.textContent = e.message; else show(errBox(e), ""); };
  const list = items => items.length ? `<ul>${items.slice(0, 300).map(x => `<li>${esc(x)}</li>`).join("")}</ul>` : "";
  show(`<div class="muted">Checking what would change…</div>`, ""); dlg.showModal();
  let d; try { d = await postJSON("/api/grid/write", { dry_run: true }); } catch (e) { return show(errBox(e), ""); }
  if (d.nothing_approved) return show(`<div>Nothing approved yet.</div>`, "");
  const running = d.traktor_running ? `<div class="warnbox"><b>Quit ${DJ()} first.</b> It would overwrite or clash with this.</div>` : "";
  show(`${running}<div>${d.tracks} track${d.tracks === 1 ? "" : "s"}: grid moved${d.cues_moved ? `, with ${d.cues_moved} cues, loops and markers` : ""}.</div>${changesTable(d) || list(d.changes || [])}
    ${(d.tempo_changes || []).length ? `<div class="warnbox"><b>${d.tempo_changes.length} track${d.tempo_changes.length === 1 ? "" : "s"} with tempo changes in ${DJ()}'s grid left alone</b> (the fix writes one steady tempo): ${esc(d.tempo_changes.join(", "))}</div>` : ""}
    ${(d.skipped || []).length ? `<div class="small"><b>Left alone:</b>${list(d.skipped)}</div>` : ""}
    <div class="note small">A backup of the collection${DJ() === "Rekordbox" ? " (master.db and the grid files)" : ""} is made first; Undo puts it back.</div>`,
    d.changed ? `<button class="primary" data-write ${d.traktor_running ? "disabled" : ""}>Write to ${DJ()}</button>` : "");
  dlg.querySelector("[data-write]")?.addEventListener("click", async e => {
    const btn = e.currentTarget;  // currentTarget is null once the handler awaits
    btn.disabled = true; btn.textContent = "Writing…";
    let r; try { r = await postJSON("/api/grid/write", { dry_run: false }); } catch (err) { btn.disabled = false; btn.textContent = `Write to ${DJ()}`; return fail(err); }
    show(`<div style="color:var(--good)"><b>✓ Written:</b> ${r.tracks} grid${r.tracks === 1 ? "" : "s"} moved${r.cues_moved ? `, with ${r.cues_moved} cues, loops and markers` : ""}.</div>
      <div class="note">Your approved cues on these tracks moved with them. Backup: <span class="mono">${esc(r.backup || "")}</span><br>${DJ() === "Rekordbox" ? "Undo works until Rekordbox changes master.db again." : "Undo works until Traktor saves the collection again (it does when it quits)."}</div>`, `<button data-undo>Undo</button>`);
    dlg.querySelector("[data-undo]").onclick = async ev => {
      const btn = ev.currentTarget; btn.disabled = true;
      try { const u = await postJSON("/api/grid/undo", { backup: r.backup || "" }); show(`<div><b>Undone.</b> ${DJ() === "Rekordbox" ? "master.db and the grid files are" : "collection.nml is"} back to how it was${u.approvals_restored ? `, and your ${u.approvals_restored} grid fix${u.approvals_restored > 1 ? "es are" : " is"} approved again` : ""}.</div>`, ""); onDone?.(); }
      catch (err) { btn.disabled = false; fail(err); }
    };
    onDone?.();
  });
}
// the panel's facts: BPM agreement, and what's said beside the colour (yours at its own tempo, what the model hears)
const bpmAgree = t => t.traktor_bpm != null && t.bpm != null && t.mix_bpm != null
  && Math.round(t.traktor_bpm) === Math.round(t.bpm) && Math.round(t.bpm) === Math.round(t.mix_bpm);
function colourNotes(t) {
  const near = t.color_confidence_near != null ? nearRange(t.color).split("–") : null;
  const model = t.traktor_color && t.color ? `<span${t.colour_unbiased ? ` data-tip="${UNBIASED_TIP}"` : ""}>model says ${esc(t.color)}${t.color_confidence != null
    ? ` (${pct(t.color_confidence)} sure${near ? `; ${pct(t.color_confidence_near)} sure it's ${near.length > 1 ? `between ${esc(near[0])} and ${esc(near[1])}` : esc(near[0])}` : ""})` : ""}</span>` : "";
  const parts = [t.your_colour && `yours at its own tempo: ${esc(t.your_colour)}`, model].filter(Boolean);
  return parts.length ? ` <span class="dim small">· ${parts.join(" · ")}</span>` : "";
}
// a guessed colour: the "?" mark and the button to say it's right, straight after the colour itself (same look as the table)
const guessOk = t => !t.colour_guess ? "" : guessMark() + (SNAP ? "" : ` <button type="button" class="mini" data-cguess data-tip="${GUESS_TIP()}">It's right</button>`);
// the colour review (Colours tab) lists this track: mark it here the same way; Write stays on the Colours tab
function colourReview(t) {
  const r = t.colour_review;
  if (t.colour_set && !SNAP && S.lib === "native") return `<div class="small" style="margin-top:4px"><span class="chip warn">will recolour to&nbsp; ${sw(t.colour_set)}${esc(t.colour_set)}</span>
    <button type="button" class="mini" data-cmark="" data-tip="Leave its colour as it is">✕</button></div>`;
  if (t.colour_guess) return "";  // the guess button sits next to the colour (guessOk)
  if (SNAP || S.lib !== "native") return "";
  if (!t.traktor_color && t.color && canEdit(t)) return `<div class="small" style="margin-top:4px"><span class="dim">No colour in ${DJ()} yet; the model says ${esc(t.color)}:</span>
    <button type="button" class="mini" data-cuse="${esc(t.color)}" data-tip="Write ${esc(t.color)} into ${DJ()} as your colour (quit ${DJ()} first; a backup is made, and Undo puts it back)">Use ${esc(t.color)}</button></div>`;
  if (!r) return "";
  const write = `<a href="#colours" data-tip="Marks are written together from the Colours tab">Write on the Colours tab</a>`;
  if (r.marked) return `<div class="small" style="margin-top:4px"><span class="chip warn">${r.marked === "approve"
    ? `will recolour to&nbsp; ${sw(r.sounds_like)}${esc(r.sounds_like)}` : `will keep&nbsp; ${sw(r.your_colour)}${esc(r.your_colour)} always`}</span>
    <button type="button" class="mini" data-cmark="" data-tip="Unmark">✕</button> ${write}</div>`;
  return `<div class="small" style="margin-top:4px"><span class="dim">Sounds like ${esc(r.sounds_like)}${r.confidence_exact != null ? ` (${pct(r.confidence_exact)} sure)` : ""}:</span>
    <button type="button" class="mini" data-cmark="approve" data-tip="Mark: recolour it ${esc(r.sounds_like)} when you press Write on the Colours tab">Approve ${esc(r.sounds_like)}</button>
    <button type="button" class="mini" data-cmark="keep" data-tip="Mark: keep your ${esc(r.your_colour)} always when you press Write on the Colours tab">Keep ${esc(r.your_colour)}</button></div>`;
}
// A phone's panel head is one line (style.css): a title or artist it cuts is written out under it, and scrolls away
function headCut() {
  const name = $("#drawer .drawer-name"); if (!name) return;
  name.hidden = !PHONE.matches || ![...document.querySelectorAll("#drawer .drawer-head :is(h2, .muted)")].some(e => e.scrollWidth > e.clientWidth);
}
const headWatch = new ResizeObserver(headCut);  // the phone turned, or its width crossed
let openSeq = 0;  // each openTrack call; a slower earlier call or its cue reply doesn't land over a newer one
let openWant = null;  // the track the panel shows or is opening (null: closed)
const panelPath = () => panelOpen() ? $("#drawer").dataset.path : null;
async function openTrack(path, fresh = false) {  // fresh: the open track's cues are read again (they changed on the server)
  const seq = ++openSeq; openWant = path;
  if (fresh && panelPath() === path && $("#cuebox")) $("#cuebox")._stale = true;
  prepFor(path);
  if (DECK.path && DECK.path !== path) deckStop();
  const stay = () => { if (seq === openSeq) openWant = panelPath(); };  // it can't open: the panel stays as it is
  const all = await getTracks().catch(e => { stay(); throw e; }), t = all.find(x => x.path === path);
  if (!t) return stay();
  if (seq !== openSeq) return;
  markOpen(path); hashTrack(path);
  const d = $("#drawer"), body = $("#drawer-body");
  if (EDITS.has(path) && canEdit(t)) S.editing = path;  // fields changed and not saved: as you left them
  // the same track again (✎ Edit, Hold, a colour): its cue box stays, with what's ticked in it and the zoom
  const cuesFor = `${S.lib}|${S.libs?.app}`, kept = panelPath() === path && (b => b && b._for === cuesFor && !b._failed ? b : null)($("#cuebox"));
  const moods = ["aggressive", "happy", "party", "relaxed", "sad"].filter(m => t["mood_" + m] != null).map(m => ({ label: m, value: t["mood_" + m] }));
  const genreScores = [[t.genre, t.genre_score], [t.genre_2, t.genre_2_score], [t.genre_3, t.genre_3_score]].filter(g => g[0]).map(([g, s]) => ({ label: g, value: s }));
  const yourG = t.trained_genre || t.nearest_genre;  // your genre where one fits, else the closest of yours ("Mine only" uses it)
  body.innerHTML = `
    <div class="drawer-head"><button id="dr-back" class="backbtn" aria-label="Back to the list">←</button>${artTile(t, "lg")}<div><h2>${esc(t.title || t.filename)}</h2><div class="muted">${esc(t.artist || "")}</div></div>
      <div class="acts"><span class="seg"><button id="dr-prev" aria-label="Previous track" data-tip="The track before it in the list (K)">‹</button><button id="dr-next" aria-label="Next track" data-tip="The next track in the list (J)">›</button></span><button data-keys aria-label="Keyboard keys" data-tip="The keyboard keys (?): Space plays, 1–8 jump to the cues, J / K the next or previous track">?</button>${canEdit(t) ? `<button id="dr-edit" class="${editing(t) ? "on" : ""}" aria-pressed="${editing(t)}" aria-label="Edit" data-tip="${editing(t) ? "Stop editing without saving" : "Change this track's BPM, key, colour, genre or hype by hand"}">✎<span class="word"> Edit</span></button>` : ""}<button class="wide-btn" id="dr-wide" aria-pressed="${drawerWide()}" data-tip="${drawerWide() ? "Narrow the panel again" : "Widen the panel: more room for the waveform and cues"}">${drawerWide() ? "⇥ Narrow" : "⇤ Wide"}</button>
      <button class="dock-btn" id="dr-dock"></button><button id="dr-close" aria-label="Close" data-tip="Close (Esc)">✕</button></div></div>
    <div class="drawer-name" aria-hidden="true" hidden><b>${esc(t.title || t.filename)}</b><div class="muted">${esc(t.artist || "")}</div></div>
    <div class="factsbox"><dl class="facts">
      <dt>BPM</dt><dd>${ed(t, "bpm", fmt(t.mix_bpm))}${t.traktor_bpm != null ? ` <span class="dim small">${bpmAgree(t) ? `${DJ()} and ours agree` : `${DJ()} ${fmt(Math.round(t.traktor_bpm))} · ours ${fmt(t.bpm != null ? Math.round(t.bpm) : null)}`}</span>` : ""}${t.source_bpm ? ` <span class="dim small">· own tempo ${Math.round(t.source_bpm)}</span>` : ""}</dd>
      <dt>Key</dt><dd>${ed(t, "key", esc(keyName(t.mix_camelot) || "–"))} <span class="dim small">${t.traktor_camelot && t.traktor_camelot === t.camelot && t.camelot === t.mix_camelot
        ? `${KEYNOTE === "musical" ? "" : `${esc(t.key || "–")} · `}${DJ()} and ours agree` : `${t.traktor_camelot ? `${DJ()} ${esc(keyName(t.traktor_camelot))} · ` : ""}ours ${esc(keyName(t.camelot) || "–")}${KEYNOTE === "musical" ? "" : ` (${esc(t.key || "–")})`}`}</span></dd>
      <dt>Colour</dt><dd>${ed(t, "colour", colour(colourOf(t), !t.traktor_color) + guessOk(t) + (t.held_colour ? lock("Colour") : ""))}${colourNotes(t)}${t.kept ? ` <span class="chip">kept always</span>` : ""}${colourToDecide(t) ? "" : colourReview(t)}</dd>
      <dt>Genre</dt><dd>${ed(t, "genre", esc(t.my_genre || t.genre || "–") + (t.held_genre ? lock("Genre") : ""), all)}</dd>
      <dt>Hype</dt><dd>${ed(t, "hype", hypeBadge(t.hype))} <span class="dim small">${t.hype != null ? "of 10, " : ""}compared with your collection</span></dd>
      <dt>Loudness</dt><dd>${t.lufs != null ? `${fmt(t.lufs, 1)} ${term("lufs")}${t.loudness_range != null ? ` · range ${fmt(t.loudness_range, 1)} ${term("lu")}` : ""}` : "–"}</dd>
      <dt>Length</dt><dd>${mmss(t.duration_sec)}</dd>
      ${t.type === "track" && !SNAP && S.lib === "native" ? `<dt>Stems</dt><dd><button class="mini" id="dr-mkstems" data-tip="Split it into stems (drums, bass, vocals, the rest) and keep them: made once, used by loop parts and exports">Make…</button> <button class="mini" id="dr-export" data-tip="Its stems as files: four stems, every stem, an Ableton folder or DJ tools, in WAV, AIFF, FLAC and more">Export…</button></dd>` : ""}
      ${t.scanned_at ? `<dt>Analysed</dt><dd>${esc(HISTORY.scanned(t.scanned_at) || t.scanned_at)}${!SNAP && S.lib === "native" ? ` <button class="mini" id="dr-again" data-tip="Listen to this track again: BPM, key, genre, mood, colour, hype and loudness. What you set by hand stays, and nothing is written to ${DJ()} or the file">Reanalyse</button>` : ""}</dd>` : ""}
      ${t.audio_note ? `<dt>File</dt><dd class="small">${esc(t.audio_note)}</dd>` : ""}
      ${t.error ? `<dt>Note</dt><dd class="small">${esc(t.error)}</dd>` : ""}
    </dl>${t.type === "track" ? miniWheel(t.mix_camelot) : ""}</div>${editBar(t)}
    ${t.type === "track" ? fold("mixes", "Mixes well with", `${keyDoubt(t)}<div class="filters small"><label class="inline"><input type="checkbox" id="sg-same" ${S.mixSame === false ? "" : "checked"} ${SNAP ? "disabled" : ""}> same genre</label>
      <label class="inline">BPM ± <input type="number" id="sg-tol" value="${S.mixTol ?? 4}" min="0" max="50" style="width:56px" ${SNAP ? "disabled" : ""}>%</label></div><div class="mixwrap"><div class="mixbox"><div id="mixwheel" hidden></div><div id="sugg">${skeleton("rows")}</div></div></div>`) : ""}
    ${t.type === "track" ? `<div class="section"><h3>Player, cues and stems</h3><div id="cuebox">${skeleton("panel")}</div></div>` : ""}
    ${genreScores.length || t.styles || yourG || t.tag_genre ? fold("genre", "Genre and style", `
      ${genreScores.length ? `<div class="sub">Genres</div>${bars(worded(genreScores), { max: Math.max(...genreScores.map(g => g.value || 0), 0.01) })}` : ""}
      ${t.styles ? `<div class="sub">Discogs styles</div>${bars(worded(parseScores(t.styles)))}` : ""}
      ${yourG || t.tag_genre ? `<dl class="facts">${yourG ? `<dt>Your genre</dt><dd>${esc(yourG)} <span class="dim small">${pct(t.trained_genre ? t.trained_genre_confidence : t.nearest_genre_confidence)}
        ${t.trained_genre ? "" : "· closest of yours, doesn't clearly fit "}${t.my_genre === yourG ? "· in use" : t.my_genre ? "· your hand-set genre is used" : SNAP ? "· not in use" : `· not in use: <a href="#setup/genres">Setup › Genres used</a>`}</span></dd>` : ""}${t.tag_genre ? `<dt>Genre tag</dt><dd>${esc(t.tag_genre)}</dd>` : ""}</dl>` : ""}`,
      hint(genreScores[0]?.label)) : ""}
    ${moods.length || t.instruments ? fold("mood", "Mood and instruments", `
      ${moods.length ? `<div class="sub">Mood</div>${bars(moods, { max: 1, fmtVal: v => pct(v) })}` : ""}
      ${t.instruments ? `<div class="sub">Instruments <span class="dim">(compare tracks, not absolute)</span></div>${bars(parseScores(t.instruments), { max: 1 })}` : ""}`,
      hint(moods.length ? moods.reduce((a, b) => b.value > a.value ? b : a).label : "")) : ""}
    ${t.color_position != null || t.traktor_color ? fold("scale", "Colour scale", `<div class="small dim" style="margin-bottom:6px">Red = hardest … Magenta = prettiest</div>${scaleView(t)}`,
      hint(colourOf(t) + (t.colour_guess ? " · guessed" : ""))) : ""}
    ${t.type === "track" ? fold("hold", "Hold genre or colour", `<div class="holds">
      ${["genre", "colour"].map(k => `<span>${k === "genre" ? "Genre" : "Colour"}</span><span>${SNAP ? (t["held_" + k] ? `${LOCK} held` : `<span class="dim">not held</span>`)
        : `<button data-hold="${k}" class="${t["held_" + k] ? "on" : ""}">${t["held_" + k] ? `${LOCK} Held · release` : "Hold"}</button>`}</span>`).join("")}</div>
      <div class="note">A held genre or colour stays as it is in your files, ${DJ()} and Lexicon: writing tags, writing to ${DJ()},
      applying colours and loading a tempo view all skip it. Holding only changes the analyzer's list; nothing is written now.</div>`,
      hint([t.held_genre && "genre held", t.held_colour && "colour held"].filter(Boolean).join(" · "))) : ""}
    ${fold("file", "File", `<dl class="facts" style="margin:0">${t.album ? `<dt>Album</dt><dd>${esc(t.album)}</dd>` : ""}<dt>Path</dt><dd class="mono" style="word-break:break-all">${esc(t.path)}</dd></dl>`,
      hint(t.path.split(/[\\/]/).pop()))}`;
  if (kept) $("#cuebox")?.replaceWith(kept);
  headCut(); headWatch.disconnect(); headWatch.observe(body.querySelector(".drawer-head h2"));
  $("#dr-close").onclick = $("#dr-back").onclick = closeDrawer;  // ← is a phone's close (the panel fills the screen there)
  $("#dr-wide").onclick = () => {
    const wide = !drawerWide();
    try { localStorage.setItem("ta-drawer-wide", wide ? "1" : "0"); } catch (e) {}
    S.drawerWide = wide; d.classList.toggle("wide", wide);
    const b = $("#dr-wide"); b.textContent = wide ? "⇥ Narrow" : "⇤ Wide"; b.setAttribute("aria-pressed", wide);
    b.dataset.tip = wide ? "Narrow the panel again" : "Widen the panel: more room for the waveform and cues"; tip.style.display = "none";
  };
  d.classList.toggle("wide", drawerWide());
  $("#dr-dock").onclick = dockToggle;
  [["#dr-prev", -1], ["#dr-next", 1]].forEach(([q, dir]) => { $(q).onclick = e => panelStep(dir, !e.detail); });
  if (S.panelFocus) { $(S.panelFocus).focus({ preventScroll: true }); S.panelFocus = null; }
  body.querySelectorAll("[data-cguess]").forEach(acc => acc.onclick = async () => {
    try { await acceptColours([t.path]); await reopen(t.path); redrawList(); }
    catch (e) { acc.insertAdjacentHTML("afterend", ` <span class="small" style="color:var(--bad)">${esc(e.message)}</span>`); }
  });
  $("#dr-edit")?.addEventListener("click", () => { const stop = editing(t); S.editing = stop ? null : t.path; if (stop) EDITS.delete(t.path); else S.editMsg = null; reopen(t.path); });
  bindEdit(t);
  $("#dr-again")?.addEventListener("click", () => reanalyse([t]));
  $("#dr-mkstems")?.addEventListener("click", () => makeStemsDialog({ tracks: [t] }));
  $("#dr-export")?.addEventListener("click", () => exportStemsDialog([t]));
  body.querySelectorAll("[data-cuse]").forEach(b => b.onclick = async () => {  // as ✎ Edit's Save with only the colour
    b.disabled = true;
    try {
      const r = await postJSON("/api/track/edit", { path: t.path, changes: { colour: b.dataset.cuse } });
      const tk = typeof r.traktor === "string" ? r.traktor : r.traktor?.changed ? `${DJ()}: ${r.traktor.changed_fields.join(", ")} written` : `${DJ()} already had it`;
      S.editMsg = { path: t.path, text: `Colour set to ${b.dataset.cuse} · ${tk}${r.traktor?.warning ? ` · ${r.traktor.warning}` : ""}`, undo: r.undo };
      S.tracks = {}; trayDraw(); SETUP = null;
      await reopen(t.path);
      reloadList();
      if (S.page === "tracks") S.refreshRetrain?.();
      if (S.page === "colours") S.reloadColours?.().catch(() => {});
    } catch (e) { b.disabled = false; b.parentElement.querySelector(".err")?.remove(); b.parentElement.insertAdjacentHTML("beforeend", ` <span class="small err" style="color:var(--bad)">${esc(e.message)}</span>`); }
  });
  bindColourMarks(body, t);
  $("#sg-key")?.addEventListener("click", () => keyRowShow($("#cuebox")));
  body.querySelectorAll("[data-hold]").forEach(b => b.onclick = async () => {
    const k = b.dataset.hold;
    try {
      await hold([t.path], k, !t["held_" + k]);
      if (k === "colour") { colourHeld(); reloadList(); if (S.page === "colours") S.reloadColours?.(); }
      await reopen(t.path); redrawList();
    } catch (e) { b.nextElementSibling?.remove(); b.insertAdjacentHTML("afterend", ` <span class="small" style="color:var(--bad)">${esc(e.message)}</span>`); }
  });
  const keepScroll = d.classList.contains("open") && d.dataset.path === t.path;
  d.dataset.path = t.path;
  d.classList.add("open"); d.setAttribute("aria-hidden", "false"); if (!keepScroll) d.scrollTop = 0;
  dockSync(); panelSteps();
  if (t.type !== "track") return;
  const b = $("#cuebox"); b._keyT = t; if (kept && b._corr) drawCorr(b);  // a key or a colour decided, or set by hand
  const prep = () => { if (!SNAP) { deckPrefetch(); loadParts(b._c, b, path); } };
  if (!kept || b._stale) {
    b._for = cuesFor; b._stale = false;
    if (!SNAP) {
      if (!b._gridRow) {
        const row = b._gridRow = document.createElement("div"); row.className = "gridrow";
        row.innerHTML = `<div class="gridpart small"><b>Beat grid</b> <span class="dim">Checking where the kicks land…</span></div>`;
      }
      loadGrid(t);
    }
    const ask = b._ask = (b._ask || 0) + 1, here = () => b.isConnected && b._ask === ask && openWant === path;
    api("cues", { path }).then(c => { if (here()) { b.className = ""; redrawCues(c, b, t); prep(); } })
      .catch(e => { if (here()) { b._failed = true; b.className = ""; b.innerHTML = `<div class="dim small">${esc(e.message)}</div>`; corrPlace(b); } });
  } else if (b._c) prep();  // another track's opening may have stopped them
  let sgSeq = 0, mixKey = null, mixCounts = "";  // mixKey: the one key the list is narrowed to
  const own = wheelKey(t.mix_camelot), wheel = $("#mixwheel");
  const pickKey = k => { mixKey = k; load(); };
  // the full wheel, locked to the track's key; drawn again only when its counts changed, so the focus stays on it
  const drawWheel = keys => {
    if (!own || !keys) { wheel.hidden = true; return 0; }
    const n = {}; for (const [k, v] of Object.entries(keys)) { const w = wheelKey(k); if (w) n[w] = (n[w] || 0) + v; }
    const all = wheelSum(n, camelotNeighbours(own)), was = JSON.stringify(n);
    if (was !== mixCounts) {
      const at = wheel.contains(document.activeElement) ? document.activeElement.dataset.wheel : null;
      wheel.innerHTML = wheelSvg(n, `Tracks in each key: ${keyName(own)} and the keys that work with it are outlined. ← → go round, ↑ ↓ change ring`, at || own) + wheelScale("tracks") + `<div class="small muted wheel-note">${wheelLegend()}<br>Click one to list just that key.</div>`;
      mixCounts = was; if (at) wheel.querySelector(`[data-wheel="${at}"]`).focus({ preventScroll: true });
    }
    wheel.hidden = false;
    wheelLock(wheel.querySelector("svg"), own, { sel: mixKey, big: mixKey || own, small: mixKey ? plural(n[mixKey] || 0, "track") : `${all} mix with it`, mid: mixKey ? "Show all" : "" });
    return all;
  };
  wheel.onclick = e => {
    if (e.metaKey || e.ctrlKey || e.shiftKey) return;
    if (e.target.closest(".mid.can")) return pickKey(null);
    const a = e.target.closest("[data-wheel]"); if (!a) return;
    e.preventDefault();
    const k = a.dataset.wheel; if (wheelWorks(own).includes(k)) pickKey(k === mixKey ? null : k);  // the same key again: all of them
  };
  const load = async () => {
    const box = $("#sugg"), k = ++sgSeq;
    const fresh = () => k === sgSeq && box.isConnected && d.dataset.path === t.path;  // a slower earlier reply, or another track's, doesn't land here
    try {
      const v = $("#sg-tol").value, tol = Math.min(Math.max(v === "" ? 4 : +v, 0), 50);  // 0 is a range too
      $("#sg-tol").value = S.mixTol = tol; S.mixSame = $("#sg-same").checked;  // the next track's too
      const r = await api("suggest", { lib: S.lib, path: t.path, same_genre: $("#sg-same").checked ? 1 : 0, tolerance: tol, keys: 1, ...(mixKey ? { key: mixKey } : {}) });
      if (!fresh()) return;
      box.className = "";
      const all = drawWheel(r.keys);
      box.innerHTML = `<div class="dim small" style="margin-bottom:6px">${esc(keysIn(r.rule))} · ${r.matches} match${r.matches === 1 ? "" : "es"}${mixKey ? ` · <button class="linkish" data-mixall>Show all ${all}</button>` : ""}</div>` + (r.tracks.length ? table([
        { h: "", f: s => sw(s.traktor_color || s.color, !s.traktor_color) }, { h: "Track", f: trackName },
        { h: "BPM", r: 1, f: s => fmt(s.bpm) }, { h: "Key", f: s => esc(keyName(s.camelot) || "–") }, { h: "Genre", f: s => esc(s.genre || "–") },
      ], r.tracks, { rowAttr: s => `class="click" data-path="${esc(s.path)}"` }) : "");
      box.onclick = e => { if (e.target.closest("[data-mixall]")) { pickKey(null); return; } const tr = e.target.closest("tr[data-path]"); if (tr) openTrack(tr.dataset.path); };
    } catch (e) { if (fresh()) { box.className = ""; box.innerHTML = errBox(e); } }
  };
  $("#sg-same").onchange = load; $("#sg-tol").onchange = load; load();
}

// Edit by hand (✎ Edit in the panel's head turns its facts into fields): colour, key and genre go into Traktor too
// (edit.edit); genre, hype and BPM stay yours over rescans. Only in the normal library.
const CAMELOTS = [...Array(12)].flatMap((_, i) => [`${i + 1}A`, `${i + 1}B`]);
const canEdit = t => !SNAP && t.type === "track" && S.lib === "native";
const editing = t => canEdit(t) && S.editing === t.path;
const editNow = t => ({ colour: t.traktor_color || "", key: t.mix_camelot || "", genre: t.my_genre || t.genre || "",
  hype: t.hype != null ? String(t.hype) : "", bpm: t.mix_bpm != null ? String(t.mix_bpm) : "" });
const EDITS = new Map();  // path -> { field: what you typed }: changed in ✎ Edit and not saved, kept until you come back to the track
// the open track's panel again after something changed it; not once another track is opening or it was closed
const reopen = async (path, fresh = false) => { if (openWant !== path) return; const d = $("#drawer"), top = d.scrollTop; await openTrack(path, fresh); if (openWant === path) d.scrollTop = top; };
// a fact as shown, or (editing) its field; a value set by hand says so, and while editing ↺ takes it back to the analysis
function ed(t, f, shown, all = []) {
  const mine = (t.by_hand || {})[f] != null, mark = mine ? ` <span class="chip" data-tip="Set by hand: stays when the analysis runs again">by hand</span>` : "";
  if (!editing(t)) return shown + mark;
  const now = editNow(t)[f], v = EDITS.get(t.path)?.[f] ?? now;
  const opts = (list, cur) => `${now ? "" : `<option value="">–</option>`}${list.map(x => `<option${x === cur ? " selected" : ""}>${esc(x)}</option>`).join("")}`;
  const reset = mine ? ` <button type="button" class="mini" data-clear="${f}" aria-label="${f === "bpm" ? "BPM" : f[0].toUpperCase() + f.slice(1)} back to the analysis" data-tip="Back to the analysis">↺</button>` : "";
  if (f === "colour") return `<select data-ed="colour" id="ed-colour" aria-label="Colour">${now ? "" : `<option value="">–</option>`}${COLOURS.map(c => `<option data-sw="${c}"${c === v ? " selected" : ""}>${c}</option>`).join("")}</select>`;  // pickMenu draws it, with its swatches
  if (f === "key") return `<select data-ed="key" aria-label="Key">${now ? "" : `<option value="">–</option>`}${CAMELOTS.map(x => `<option value="${x}"${x === v ? " selected" : ""}>${esc(keyName(x))}</option>`).join("")}</select>`;  // the value stays Camelot
  if (f === "hype") return `<select data-ed="hype" aria-label="Hype">${opts([...Array(10)].map((_, i) => String(i + 1)), v)}</select>${reset}`;
  if (f === "bpm") return `<input data-ed="bpm" type="number" aria-label="BPM" min="40" max="300" step="1" value="${esc(v)}" style="width:80px">${reset}`;
  const genres = [...new Set(all.flatMap(x => [x.genre, x.genre_2, x.genre_3, x.my_genre]).filter(Boolean))].sort();
  return `<input data-ed="genre" type="text" aria-label="Genre" list="ed-genres" value="${esc(v)}" style="width:min(220px,100%)"><datalist id="ed-genres">${genres.map(g => `<option value="${esc(g)}">`).join("")}</datalist>${reset}`;
}
// under the facts: Save / Cancel while editing, and after a save what was written and Undo
function editBar(t) {
  if (!canEdit(t)) return "";
  const msg = S.editMsg?.path === t.path ? S.editMsg : null;
  if (!editing(t)) return msg ? `<div class="filters small" id="ed-bar">${msg.undo ? `<button type="button" id="ed-undo">Undo</button>` : ""}<span class="muted" id="ed-msg">${esc(msg.text)}</span></div>` : "";
  return `<div class="filters" id="ed-bar"><button type="button" class="primary" id="ed-save" disabled>Save</button><button type="button" id="ed-cancel">Cancel</button><span class="small muted" id="ed-msg"></span></div>
    <div class="note">${DJ() === "Rekordbox" ? "Colour and genre are written into Rekordbox as well (the key stays in the analyzer; quit Rekordbox first;" : "Colour, key and genre are written into Traktor as well (quit Traktor first;"} a backup is made, and Undo puts it back).
      A colour you set is kept always and teaches the colour model; a genre you set is held. Genre, hype and BPM stay yours when the
      analysis runs again (↺ goes back to it). BPM changes only what the analyzer uses: ${DJ()}'s BPM goes with its beat grid.</div>`;
}
function bindEdit(t) {
  const box = $("#drawer-body");
  if (!canEdit(t) || !box.querySelector("#ed-bar")) return;
  const now = editNow(t), save = box.querySelector("#ed-save"), msg = box.querySelector("#ed-msg");
  const same = (f, x) => f === "bpm" ? x !== "" && now[f] !== "" && +x === +now[f] : x === now[f];
  const fields = () => [...box.querySelectorAll("[data-ed]")].map(e => [e.dataset.ed, e.value.trim()]).filter(([f, x]) => !same(f, x));
  const changes = () => Object.fromEntries(fields().filter(([, x]) => x));
  const clears = () => fields().filter(([f, x]) => !x && f === "genre" && (t.by_hand || {}).genre != null).map(([f]) => f);  // an emptied hand-set genre goes back to the analysis
  const badBpm = () => { const b = changes().bpm; return b != null && !(+b >= 40 && +b <= 300); };
  const check = () => { if (!save.isConnected) return;  // a late answer: the panel shows another track's fields
    const f = Object.fromEntries(fields()); if (Object.keys(f).length) EDITS.set(t.path, f); else EDITS.delete(t.path);
    save.disabled = !(Object.keys(changes()).length || clears().length) || badBpm(); msg.textContent = badBpm() ? "BPM must be 40–300" : ""; };
  box.querySelectorAll("[data-ed]").forEach(e => e.addEventListener("input", check));
  const col = box.querySelector("#ed-colour"); if (col) pickMenu(col);
  if (save) check();  // edits kept from before
  const send = async (body, done, only = null) => {  // only: the one field it changes (↺); the others' edits stay
    if (save) save.disabled = true;
    msg.textContent = "Saving…";
    try {
      const d = await postJSON("/api/track/edit", { path: t.path, ...body });
      const tk = typeof d.traktor === "string" ? d.traktor : d.traktor?.changed ? `${DJ()}: ${d.traktor.changed_fields.join(", ")} written${d.traktor.key ? ` (${d.traktor.key})` : ""}` : `${DJ()} already had it`;
      S.editMsg = { path: t.path, text: `${done} · ${tk}${d.traktor?.warning ? ` · ${d.traktor.warning}` : ""}${d.traktor?.hype_comment_skipped ? ` · ${d.traktor.hype_comment_skipped}` : ""}`,
        undo: body.undo ? null : d.undo };
      const left = only && EDITS.get(t.path); if (left) delete left[only];
      if (!left || !Object.keys(left).length) EDITS.delete(t.path);
      if (S.editing === t.path) S.editing = null;
      S.tracks = {}; trayDraw(); SETUP = null;
      await reopen(t.path);
      reloadList();
      if (S.page === "tracks") S.refreshRetrain?.();
      if (S.page === "colours") S.reloadColours?.().catch(() => {});
    } catch (e) { if (save) check(); msg.textContent = e.message; if (!msg.isConnected) toast(`<b>${esc(t.title || t.filename)}</b> wasn't saved: ${esc(e.message)}`); }  // after check(), which clears it; on another track by now: a toast
  };
  if (save) save.onclick = () => send({ changes: changes(), clear: clears() }, "Saved");
  box.querySelector("#ed-cancel")?.addEventListener("click", () => { S.editing = null; EDITS.delete(t.path); reopen(t.path); });
  box.querySelectorAll("[data-clear]").forEach(b => b.onclick = () => send({ changes: {}, clear: [b.dataset.clear] }, `${b.dataset.clear === "bpm" ? "BPM" : b.dataset.clear[0].toUpperCase() + b.dataset.clear.slice(1)} back to the analysis`, b.dataset.clear));
  box.querySelector("#ed-undo")?.addEventListener("click", () => send({ ...S.editMsg.undo, undo: true }, "Undone"));
}

// The loop-idea buttons, in track order; each says what plays in it once the stems model has listened (parts: vocals,
// synth, drums + bass only); with no stems model downloaded, a link to Setup's Download button instead
const bestLoop = c => c.starter ? "best match" : "most like yours";  // the starter model learned from another DJ's loops
function loopPads(c) {
  if (!(c.loop_ideas || []).length) return "";
  const parts = l => l.parts ? ` · drums ${Math.round(l.parts.drums * 100)}%, bass ${Math.round(l.parts.bass * 100)}%, synth ${Math.round(l.parts.synth * 100)}%, vocals ${Math.round(l.parts.vocals * 100)}% of its beats` : "";
  const wait = c.parts_pending && !SNAP;
  return `<div class="padrow"><span class="small muted">Loop ideas</span><div class="pads${wait ? " listening" : ""}" id="loop-pads">${CUELIST.loops(c.loop_ideas).map(({ l, id, best }) =>
    `<button class="lp${best ? " best" : ""}" data-t="${l.ms / 1000}" data-loop="${l.len_ms / 1000}" data-tip="${id}: ${esc(l.kind)} · ${l.bars} bars from bar ${barLabel(c, l.bar).n} · ${best ? bestLoop(c) : esc(l.why)}${parts(l)}. Plays looped, gapless.">${id} ${esc(CUELIST.short(l))}</button>`).join("")}${wait ? `<span class="small dim parts-wait" id="parts-wait" data-tip="Separating each loop into drums, bass, synths and vocals: about 8 seconds, once per track">Listening for vocals, synths and kicks…</span>` : ""}${c.parts_model === false && !SNAP ? `<span class="small dim">What plays in each loop: <a href="#setup/stems">download SC-Former on Setup</a></span>` : ""}</div></div>`;
}
// what the approve list says about a loop idea
const loopWhy = (c, l, best) => `${best ? `<span class="chip good">${bestLoop(c)}</span> ` : ""}${esc(CUELIST.short(l))}${best ? " · slot 8 when free" : ` · ${esc(l.why)}`}`;
const loopTip = (c, l, best) => `${l.kind} · ${best ? `${bestLoop(c)} · slot 8 when free` : l.why}`;  // in full

// What plays in each loop idea, separated on the server (~8 s the first time per track); updates the buttons in place
function loadParts(c, b, path) {
  if (!c.parts_pending || SNAP) return;
  const signal = prepFor(path); if (b._parts === signal) return;  // asked already, and not stopped since
  b._parts = signal;
  api("cues/parts", { path }, { signal }).then(r => {
    if (!b.isConnected || $("#drawer")?.dataset.path !== path) return;
    for (const x of new Set([c, b._c || c])) { x.loop_ideas = r.loop_ideas; x.parts_pending = false; }  // b._c: read again meanwhile
    const row = b.querySelector("#loop-pads"), now = document.createElement("template"); now.innerHTML = loopPads(c);
    const pads = now.content.querySelector("#loop-pads");
    if (row && pads) { row.className = pads.className; row.replaceChildren(...pads.childNodes); deckUi(); } else row?.closest(".padrow").remove();  // in the same row: the hover is bound to it
    CUELIST.loops(c.loop_ideas).forEach(({ l, best }) => { const w = b.querySelector(`#approve [data-why="l${l.ms}"]`); if (w) { w.innerHTML = loopWhy(c, l, best); w.dataset.tip = loopTip(c, l, best); } });  // the list says it too
  }).catch(e => { if (b._parts === signal) b._parts = null;
    if (aborted(e)) return;  // left the track: it asks again when you come back
    const w = b.querySelector("#parts-wait"); if (w) { w.classList.add("failed"); w.textContent = `Couldn't listen for vocals: ${e.message}`; }
    b.querySelector("#loop-pads")?.classList.remove("listening"); });
}

// your cue pads; with cues ticked in the approve panel (pend), those too, dashed, and yours at the slots they'd move to
const pendSlot = (y, p) => {  // the slot one of your (or an approved) cue ends up in once the ticked ones are approved, when that changes
  if (!p?.slots || y.hotcue < 0 || !["yours", "moved", "new"].includes(y.status)) return undefined;
  const to = y.status === "new" ? p.slots.new.find(g => Math.abs(g.ms - y.ms) < 1)?.slot ?? -1 : (h => p.slots.up.get(h) ?? h)(y.was_hotcue ?? y.hotcue);  // -1: approved, but pushed out by the ticked ones
  return to !== y.hotcue ? to : undefined;
};
const yourPads = (c, pend) => [...myCues(c).map(y => { const to = pendSlot(y, pend); return to === -1 ? { ...y, hotcue: -1, nofit: true } : to != null ? { ...y, hotcue: to, was_hotcue: y.was_hotcue ?? y.hotcue, renum: true } : y; }),
    ...(pend?.adds || []).map(a => ({ ...a, status: "pending", bars: a.type === "loop" && a.len_ms ? a.len_ms / 1000 / c.bar_seconds : 0, hotcue: a.nofit || a.hotcue == null ? -1 : a.hotcue }))].sort((a, b) => (a.hotcue < 0) - (b.hotcue < 0) || a.hotcue - b.hotcue || a.ms - b.ms)
      .map(y => { const del = isDel(y, pend), was = origOf(y).hotcue, rn = was >= 0 && y.hotcue >= 0 && was !== y.hotcue;  // rn: pushed to another slot, the pad reads "2→3"
        const x = SNAP || y.status === "new" ? "" : y.status === "pending" ? `<button class="padx" type="button" data-unadd="${y.ms}" data-tip="Take it out: untick it (a cue you set by hand is dropped)">✕</button>`
        : `<button class="padx" type="button" data-del="${esc(delKey(y))}" data-tip="${del ? "Keep it: untick its deletion" : `Delete your ${esc(cueKind(y).toLowerCase())}${was >= 0 ? " " + (was + 1) : ""}${rn ? ` (shown as ${y.hotcue + 1} ${y.renum ? "once the ticked cues are approved" : "after the approved changes"})` : ""} from ${DJ()} (ticks it under Delete your cues; written when you approve and write)`}">${del ? "↺" : "✕"}</button>`;
        return `<span class="pad">` + `<button class="mine${y.type === "loop" ? " loop" : ""}${del ? " del" : y.status === "new" ? " new" + (y.nofit ? " nofit" : "") : y.status === "pending" ? " pend" + (y.nofit ? " nofit" : "") : ""}" data-t="${y.ms / 1000}" ${y.type === "loop" && y.bars ? `data-loop="${y.bars * c.bar_seconds}"` : ""} data-tip="${del ? `Marked for deletion: ${y.status === "deleted" ? "approved, " : ""}not deleted in ${DJ()} yet · ` : ""}${y.status === "pending" ? (y.nofit ? `Ticked ${esc(y.name || y.type)}: no free slot, won't be written` : `Ticked ${esc(y.name || y.type)}, not approved yet`) : y.status === "new" ? (y.nofit ? `Approved ${esc(y.name || y.type)}, but with the ticked cues there's no slot left for it` : `Approved ${esc(y.name || y.type)}, not written yet`) : y.status === "moved" ? "Your cue, approved to move here, not written yet" : "Your " + cueKind(y).toLowerCase()}${y.hotcue >= 0 ? " · slot " + (y.hotcue + 1) : ""}${y.was_hotcue != null ? ` (was slot ${y.was_hotcue + 1}, renumbered${y.renum ? " once the ticked cues are approved" : ""})` : ""} · ${barLabel(c, Math.round((y.ms / 1000 - c.first_bar_s) / c.bar_seconds)).text}${y.type === "loop" ? " (plays looped)" : ""}">${y.nofit ? "✕" : y.hotcue >= 0 ? (rn ? `${was + 1}→` : "") + (y.hotcue + 1) : y.type === "loop" ? "L" : "•"}${y.status === "moved" ? "→" : ""}</button>${x}</span>`; }).join("") || `<span class="dim small">none</span>`;
function renderCues(c) {
  // not listened to yet: this track's button here, every track's on Setup; no cue model: Setup
  const listen = SNAP ? "" : ` <button id="dk-rescan" class="mini" data-busy="Listening…" data-tip="Listens to this track's audio for its phrases (a few seconds)">Listen to this track</button>`;
  const need = { listen: () => `This track hasn't been listened to for phrases yet.${listen}${SNAP ? "" : ` All of them at once: <a href="#setup">Setup</a>, under your cue points.`}`,
    model: () => `No cue model yet${SNAP ? "." : `: learn your cue points on <a href="#setup">Setup</a>.`}` }[c.need];
  if (!c.bars) return `<div class="dim small">${need ? need() : esc(c.note || "No suggestions yet.")}</div>` + ((c.yours || []).length ? cueTable(c, []) : "");
  if (!c.wave) return `<div class="dim small">No waveform for this track yet.${listen}</div>` + cueTable(c, c.cues);
  const sug = c.cues.filter(q => !sugHidden(c, q) && !haveCue(c, q));  // the ones on a cue of yours: that cue's pad plays them
  const deck = SNAP ? "" : `<div class="deck"><button class="primary" id="dk-play" style="min-width:84px">▶ Play</button><span class="time" id="dk-time">0:00.0</span>
      <label class="vol small" data-tip="Playback volume (here only: not the track or ${DJ()})">Vol <input type="range" id="dk-vol" min="0" max="100" step="1" value="${Math.round(deckVolume() * 100)}"></label>
      ${deckViewBpm() ? `<label class="inline small" data-tip="Hear the track as the ${deckViewBpm()} BPM tempo view does: stretched with key lock by Rubber Band, the same way its scan heard it. A few seconds the first time for a track, started when you open it"><input type="checkbox" id="dk-stretch" ${deckBpm() ? "checked" : ""}> at ${deckViewBpm()} BPM</label><span class="small dim parts-wait" id="dk-stretching" hidden data-tip="Rubber Band stretches the track in pieces on every core: a few seconds, once per track (the last few are kept)">Stretching to ${deckViewBpm()} BPM…</span>` : ""}
      <label class="inline small"><input type="checkbox" id="dk-follow" checked> follow when zoomed</label>
      <label class="inline small" data-tip="A click on every beat of ${DJ()}'s grid while it plays (higher on the first beat of the bar), with the music turned down: each click should land on the kick"><input type="checkbox" id="dk-click" ${CLICK.on ? "checked" : ""}> click on the beat</label>
      <button id="dk-cue" data-tip="Set a cue where the playhead is, on the nearest beat (C): it's ticked under New cues and loops; Approve ticked keeps it, Write to ${DJ()} writes it">+ Cue</button>
      <button id="dk-rescan" data-tip="Measure this track's audio again and re-read its beat grid and cues from ${DJ()} (${DJ()} saves them when it quits)">Rescan track</button></div>
    <div class="padrow"><span class="small muted">${c.approved_view ? "Yours, with approved" : "Yours"}</span><div class="pads"><span id="your-pads" style="display:contents">${yourPads(c, null)}</span></div></div>
    <div class="padrow"><span class="small muted">Suggested</span><div class="pads">${sug.map(q => `<button class="sug" data-t="${q.ms / 1000}" data-tip="Suggested: ${esc(q.name)} · ${q.time} · bar ${barLabel(c, q.bar).n}">${esc(q.name)} ${barLabel(c, q.bar).n}</button>`).join("") || `<span class="dim small">${c.cues.some(q => haveCue(c, q)) ? "only where you have a cue already" : "none"}</span>`}</div></div>${loopPads(c)}
    <div class="padrow" hidden><span class="small muted">Stems</span><div class="pads" id="dk-stems"></div></div>`;  // under the cue pads, over the zoom buttons
  return `${deck}<div class="filters" style="margin:0 0 6px"><button data-zoom="in" data-tip="Zoom in, down to a single beat (or pinch / ${MAC ? "⌘" : "Ctrl"}+scroll on the waveform, double-click)">+</button><button data-zoom="out" data-tip="Zoom out (or pinch / ${MAC ? "⌘" : "Ctrl"}+scroll on the waveform, shift+double-click)">−</button><button data-zoom="fit" data-tip="Show the whole track">Fit</button>
    <span class="small muted" id="wavezoom"></span><span class="small dim" id="wavemove" hidden>drag or scroll sideways to move</span></div>
    <div class="wavewrap"><div class="wavehl" id="wavehl"></div><div class="wavebeat" id="wavebeat"></div><div class="playhead" id="ph"></div><div class="playhead ov" id="phov"></div><canvas id="wave" aria-label="Waveform with your cues (white, top) and suggested cues (blue, bottom)"></canvas></div>
    ${SNAP ? "" : `<div id="gridslot"></div>`}
    <div style="display:flex;gap:16px;flex-wrap:wrap;align-items:flex-start">${SNAP ? "" : helpFold("keys", "Keys", `<div class="small dim">Space play/pause · 1–8 your cues · C cue here · ←/→ 1 bar · shift+←/→ 8 bars · click the waveform to jump · ${MAC ? "⌘" : "Ctrl"}+scroll or pinch to zoom, double-click zooms in (shift: out)</div>`)}
    ${helpFold("legend", "Legend", `<div class="legend" style="margin-top:0"><span><i style="background:var(--text)"></i>your cues (numbered, top; fades and load named)</span><span><i style="background:#f08a24"></i>your loops (number in orange, shaded over their length)</span><span><i style="background:#6fb4ff"></i>suggested (named, bottom)</span>
    <span><i style="background:#f08a24;opacity:.6"></i>loop ideas (L1 is the first in the track; thick edges = ${bestLoop(c)})</span>${(c.corrections || []).some(f => !fixSettled(c, f)) ? `<span><i style="background:#ffd23f"></i>proposed correction</span>` : ""}<span><i style="background:#ffd23f"></i>your cue moved (ticked or approved; grey = where it was)</span><span>colour: <i style="background:#ff5a4f"></i>lows · <i style="background:#5fe36b"></i>mids · <i style="background:#5aa8ff"></i>highs · grid: beat, bar, every 4 bars, 8-bar phrase, 32 bars</span></div>`)}</div>
    ${SNAP ? cueTable(c, c.cues) : approveBox(c)}<div class="note">${c.starter ? "Suggestions come from the starter model, learned from another DJ's cues. Learn your own in Setup to get suggestions like yours." : `Suggestions are learned from the cues you set yourself (trained ${esc(c.trained_at || "")}).`}</div>`;
}
// your cues as they'll be in Traktor: with an approval, moved ones at their new place and new ones in their slot
// plus your fade-in, fade-out and load markers (never moved or added by an approval)
const myCues = c => (c.approved_view ? c.approved_view.cues.slice()  // the approval's view lists your markers too (deleted ones as "deleted")
  : [...(c.yours || []), ...(c.marks || [])].map(y => ({ ...y, status: "yours" }))).sort((a, b) => a.ms - b.ms);
// a cue of yours as it is in Traktor now (before any approved move or renumbering): what a deletion names
const origOf = y => ({ hotcue: y.was_hotcue ?? y.hotcue, type: y.type, ms: y.status === "moved" ? y.from_ms : y.ms });
const sameCue = (a, b) => a.hotcue === b.hotcue && a.type === b.type && Math.abs(a.ms - b.ms) < 1;
const delKey = y => { const o = origOf(y); return `r${o.hotcue}:${o.type}:${o.ms}`; };
// marked for deletion: ticked in the approve panel (pend), or without the panel, approved
const isDel = (y, pend) => y.status !== "new" && y.status !== "pending" && (pend ? pend.removes.some(r => sameCue(r, origOf(y))) : y.status === "deleted");
// your cues as the waveform draws them: the approve panel's ticked moves (box._moves, even before Approve) win
const moveKey = (hotcue, ms) => `${hotcue}:${Math.round(ms)}`;
function shownCues(c, box) {
  const mv = box._movesPath === c.path ? box._moves : null, pend = box._pending?.path === c.path ? box._pending : null;
  return myCues(c).map(y => ({ ...y, del: isDel(y, pend) })).map(y => {
    if (!mv || y.status === "new") return y;
    const orig = y.status === "moved" ? y.from_ms : y.ms, k = moveKey(y.was_hotcue ?? y.hotcue, orig);
    if (!mv.has(k)) return y;
    const to = mv.get(k);
    return to == null || Math.abs(to - orig) < 1 ? { ...y, ms: orig, status: "yours" } : { ...y, ms: to, from_ms: orig, status: "moved" };
  });
}
const pickedMove = (box, f) => box._movesPath === box._view?.path && box._moves?.get(moveKey(f.hotcue, f.from_ms)) != null;
const CUE_KIND = { cue: "Cue", loop: "Loop", "fade-in": "Fade in", "fade-out": "Fade out", load: "Load" };
const cueKind = y => y.type === "loop" && y.bars ? `Loop ${y.bars} bar${y.bars === 1 ? "" : "s"}` : CUE_KIND[y.type] || y.type;
const cueName = y => y.name && !/^(Cue|n\.n\.)\s*\d*$/.test(y.name) ? y.name : "";  // not the DJ app's own "n.n." or "Cue 3"
const renumOn = c => RENUM.has(c.path) ? RENUM.get(c.path) : !!c.approved?.renumber;
// a cue of yours that's moved off its spot (approved, or ticked in the panel), which frees the spot for a new cue
const movedAway = (c, ms) => c._movedAway ? c._movedAway.some(m => Math.abs(m - ms) < 1) : (c.approved?.move || []).some(m => Math.abs(m.from_ms - ms) < 1);
const isApprovedAdd = (c, ms) => !!c.approved_view && c.approved_view.cues.some(y => y.status === "new" && Math.abs(y.ms - ms) < 1);
const isApprovedMove = (c, f) => !!c.approved_view && c.approved_view.cues.some(y => y.status === "moved" && (y.was_hotcue ?? y.hotcue) === f.hotcue && Math.abs(y.from_ms - f.from_ms) < 1);
const sameFix = (f, g) => f.hotcue === g.hotcue && Math.abs(f.from_ms - g.from_ms) < 1 && Math.abs(f.to_ms - g.to_ms) < 1;
// a deleted cue (approved, or ticked under Delete your cues) has nothing left to correct
const cueGone = (c, f) => (c.approved_view?.cues || []).some(y => y.status === "deleted" && (y.was_hotcue ?? y.hotcue) === f.hotcue && Math.abs(y.ms - f.from_ms) < 1)
  || (c._delTicked || []).some(r => r.hotcue === f.hotcue && Math.abs(r.ms - f.from_ms) < 1);
const fixSettled = (c, f) => f.ignored || isApprovedMove(c, f) || cueGone(c, f);  // approved, ignored or its cue deleted: no longer a pending correction
const sugHidden = (c, q) => isApprovedAdd(c, q.ms) || (q.moves != null && (c.corrections || []).some(f => f.hotcue === q.moves && Math.abs(f.to_ms - q.ms) < 1 && fixSettled(c, f)));
// a folded help text in the track panel; stays open or shut across the panel's redraws
// the track panel's folding sections: open or closed as you last left them, from track to track
const FOLD_DEFAULT = { mixes: true };
const foldOpen = key => { if (!S.folds) { try { S.folds = JSON.parse(localStorage.getItem("ta-folds") || "{}"); } catch (e) { S.folds = {}; } } return S.folds[key] ?? FOLD_DEFAULT[key] ?? false; };
const hint = text => text ? `<span class="hint">${esc(text)}</span>` : "";
const fold = (key, title, html, summaryExtra = "") => `<details class="fold" data-fold="${key}" ${foldOpen(key) ? "open" : ""}><summary>${title}${summaryExtra}</summary>${html}</details>`;
document.addEventListener("toggle", e => { const k = e.target.dataset?.fold; if (!k) return; foldOpen(k); S.folds[k] = e.target.open; try { localStorage.setItem("ta-folds", JSON.stringify(S.folds)); } catch (err) {} }, true);
const helpFold = (key, title, html) => `<details class="help" data-help="${key}" ${S.helpOpen?.[key] ? "open" : ""}><summary>${title}</summary>${html}</details>`;
document.addEventListener("toggle", e => { const k = e.target.dataset?.help; if (k) (S.helpOpen ??= {})[k] = e.target.open; }, true);  // toggle doesn't bubble
const clock = t => { const d = Math.round(t * 10); return `${Math.floor(d / 600)}:${((d % 600) / 10).toFixed(1).padStart(4, "0")}`; };  // 59.96 s is 1:00.0, not 0:60.0
// the track list's approved chip: "+3 approved", "+2 · 1 moved · −1 approved"; long: in words, for its tip
function approvedText(n, long = false) {
  if (n === true) n = { add: 0, move: 0, remove: 0 };  // an older server: no counts
  const pl = (k, w) => `${k} ${w}${k > 1 ? "s" : ""}`;
  if (long) return [n.add && pl(n.add, "new cue"), n.move && pl(n.move, "move"), n.remove && pl(n.remove, "deletion"), n.renumber && "renumbered"].filter(Boolean).join(", ") || "nothing";
  return ([n.add && `+${n.add}`, n.move && `${n.move} moved`, n.remove && `−${n.remove}`, n.renumber && "renumbered"].filter(Boolean).join(" · ") || "") + " approved";
}
function barLabel(c, bar) {  // bar: index into the track's bars; bar 1 = Traktor's grid marker
  const n = bar - c.grid_bar + 1, ph = Math.floor((n - 1) / 8) + 1, inph = ((n - 1) % 8 + 8) % 8 + 1;
  return { n, text: `bar ${n}`, phrase: n < 1 ? "before the grid marker" : inph === 1 ? `first bar of phrase ${ph} (8-bar grid)` : `bar ${inph} of phrase ${ph}` };
}
// a suggestion on a cue you have (that isn't moved away): its slot's number; "loop" where your loop is. Nothing to add there
const haveCue = (c, q) => { const mine = q.matches != null && (c.yours || []).find(y => y.hotcue === q.matches && y.type === "cue");
  return q.matches != null && !(mine && movedAway(c, mine.ms)) ? q.matches + 1 : q.at_your_loop ? "loop" : null; };
function approveItems(c) {  // loop ideas best first, as the server ranks them; the list shows everything in track order
  const items = [];
  const free = c.free_slots > 0;
  (c.cues || []).forEach(q => {  // none when the track isn't measured yet (the panel shows c.note)
    if (q.moves != null && !free) return;  // offered below as a correction of your cue; with a free slot, also as a new cue
    const at = haveCue(c, q);
    items.push({ key: "a" + q.ms, kind: "add", also: q.moves != null, at, time: q.time, bar: barLabel(c, q.bar).n, name: q.name, why: q.moves != null ? `or move your cue ${q.moves + 1} here (correction)` : "",
      disabled: at === "loop" ? "your loop is here" : at ? `✓ matches your cue ${at}` : "", data: { ms: q.ms, name: q.name, type: "cue", len_ms: 0 } });
  });
  if (free) (c.more_cues || []).forEach(q => items.push({ key: "a" + q.ms, kind: "add", extra: true,  // the next-best bars, for a free slot
    time: q.time, bar: barLabel(c, q.bar).n, name: q.name, why: `scores ${q.score}`, disabled: "", data: { ms: q.ms, name: q.name, type: "cue", len_ms: 0 } }));
  const ids = new Map(CUELIST.loops(c.loop_ideas).map(x => [x.l, x.id]));
  (c.loop_ideas || []).forEach((l, k) => {
    const barMs = l.len_ms / l.bars, mine = (c.approved?.add || []).find(a => a.type === "loop" && Math.abs(a.ms - l.ms) < 1);
    const picked = l.suggested_bars ?? l.bars;  // the length you'd likely give it (cues train learns it), else your most common
    const bars = loopLen(c.path).get("l" + l.ms) ?? (mine ? Math.round(mine.len_ms / barMs * 4) / 4 : picked);  // chosen here, else as approved, else suggested
    items.push({ key: "l" + l.ms, kind: "add", lenOf: { picked, learned: l.suggested_bars != null, bars, room: c.bars - l.bar },  // room: bars left before the track ends
      time: l.time, bar: barLabel(c, l.bar).n, name: `${ids.get(l)} loop`, whyHtml: loopWhy(c, l, k === 0), whyTip: loopTip(c, l, k === 0),
      sample: { bar: barLabel(c, l.bar).n, kind: `${ids.get(l)} ${l.kind.split(" · ")[0]}` },
      asCue: { ms: l.ms, name: (k => k.charAt(0).toUpperCase() + k.slice(1))(l.kind.split(" · ")[0] || "Loop").slice(0, 40), type: "cue", len_ms: 0 },  // "as cue point": a hot cue at its start
      data: { ms: l.ms, name: `Loop ${bars}`, type: "loop", len_ms: +(barMs * bars).toFixed(3) } });
  });
  (c.alternatives || []).forEach(y => {  // each of your cues: move it to a bar you choose (the model's pick first)
    if (cueGone(c, y)) return;  // deleted: nothing to move
    const same = (a, b) => a.hotcue === b.hotcue && Math.abs(a.from_ms - b.from_ms) < 1;
    const fx = (c.corrections || []).filter(f => same(f, y)), pend = fx.filter(f => !f.ignored);
    const mv = (c.approved?.move || []).find(m => same(m, y));
    const opts = y.options.slice(), barOf = ms => Math.round((ms / 1000 - c.first_bar_s) / c.bar_seconds) - c.grid_bar + 1;
    const addOpt = ms => { if (!opts.some(o => Math.abs(o.to_ms - ms) < 1)) opts.push({ to_ms: ms, to_bar: barOf(ms), to_time: clock(ms / 1000), score: null }); };
    fx.forEach(f => addOpt(f.to_ms)); if (mv) addOpt(mv.to_ms);
    const dragged = DRAGMV.get(c.path)?.get(`m${y.hotcue}:${y.from_ms}`); if (dragged != null) addOpt(dragged);  // where you dropped it on the waveform
    opts.sort((a, b) => a.to_ms - b.to_ms);
    const proposed = o => fx.some(f => Math.abs(f.to_ms - o.to_ms) < 1);
    const best = opts.reduce((a, o) => (o.score ?? -1) > (a.score ?? -1) ? o : a, opts[0]);
    const chosen = mv ? mv.to_ms : (pend[0] || fx[0] || best).to_ms, key = `m${y.hotcue}:${y.from_ms}`;
    const optLabel = o => { const d = o.to_bar - y.from_bar;
      return `${d ? `bar ${o.to_bar} (${d > 0 ? "+" : ""}${d})` : `bar ${o.to_bar}, onto the downbeat`} · ${o.to_time}${o.score != null ? ` · scores ${o.score}` : ""}${o.name ? ` · suggested: ${o.name}` : ""}${o.phrase_grid ? " · on the 8-bar grid" : ""}${proposed(o) ? " · ★ proposed" : ""}`; };
    const select = `<select class="target" aria-label="Where the cue goes" data-target="${esc(key)}">${opts.map(o => `<option value="${o.to_ms}" ${Math.abs(o.to_ms - chosen) < 1 ? "selected" : ""}>${esc(optLabel(o))}</option>`).join("")}</select>`;
    const label = `<span class="move">Cue ${y.hotcue + 1}${cueName(y) ? ` <span class="small dim">${esc(y.name)}</span>` : ""}: bar ${y.from_bar} →</span> ${select}
      <div class="why">${pend.length ? `Scores ${y.score_here} at your spot; ★ = what the model proposes.` : `Scores ${y.score_here} at your spot.`} Pick any bar the model found (a higher score is more like where you put cues) and listen before ticking: some off-grid cues are on purpose.</div>`;
    items.push({ key, kind: "move", cue: y, opts, fixes: fx, ignored: !pend.length && fx.length > 0, group: pend.length ? "fix" : fx.length ? "ignored" : "other",
      label, tip: `The model never saw your cues on this track. About half of your off-grid cues are on purpose, so only tick a move if it was a slip.`,
      data: { from_ms: y.from_ms, to_ms: chosen, hotcue: y.hotcue, name: y.name } });
  });
  [...(c.yours || []), ...(c.marks || [])].sort((a, b) => (a.hotcue < 0) - (b.hotcue < 0) || a.hotcue - b.hotcue || a.ms - b.ms).forEach(y => {  // delete any of yours
    const to = `<span data-renum="${y.hotcue}"></span>`;  // " → 3" once the ticked or approved cues push it to another slot (showSlots fills it)
    const what = y.hotcue >= 0 ? (y.type === "cue" ? `Cue ${y.hotcue + 1}${to}` : `${esc(cueKind(y))} (slot ${y.hotcue + 1}${to})`) : esc(cueKind(y));
    items.push({ key: delKey({ ...y, status: "yours" }), kind: "remove",
      label: `<b>${what}</b>${cueName(y) ? ` <span class="small dim">${esc(y.name)}</span>` : ""} · ${clock(y.ms / 1000)} · ${barLabel(c, Math.round((y.ms / 1000 - c.first_bar_s) / c.bar_seconds)).text}`,
      data: { ms: y.ms, hotcue: y.hotcue, type: y.type, name: y.name || "", len_ms: y.type === "loop" && y.bars ? y.bars * c.bar_seconds * 1000 : 0 } });
  });
  // cues you set by hand (+ Cue), and approved cues the lists above no longer offer
  const known = ms => items.some(i => i.kind === "add" && (Math.abs(i.data.ms - ms) < 1 || (i.asCue && Math.abs(i.asCue.ms - ms) < 1)));
  const hand = [...(c.approved?.add || []).filter(a => a.type === "cue"), ...(HAND.get(c.path) || [])];
  hand.filter((h, k) => !known(h.ms) && !(c.yours || []).some(y => Math.abs(y.ms - h.ms) < 1 && !movedAway(c, y.ms)) && hand.findIndex(g => Math.abs(g.ms - h.ms) < 1) === k).sort((a, b) => a.ms - b.ms).forEach(h => {
    const k = Math.round((h.ms - c.grid_ms) / (60000 / c.bpm)), n = Math.floor(k / 4) + 1, beat = ((k % 4) + 4) % 4 + 1;
    items.push({ key: "h" + h.ms, kind: "add", hand: true, disabled: "",
      time: clock(h.ms / 1000), bar: n, beat, name: "By hand", why: "",
      data: { ms: h.ms, name: h.name || "Cue", type: "cue", len_ms: 0, hand: true } });
  });
  return items;
}
function approveBox(c) {
  const items = approveItems(c), ap = c.approved;
  const isOn = it => !!ap && (it.kind === "add" ? ap.add.some(a => Math.abs(a.ms - it.data.ms) < 1) : it.kind === "remove" ? (ap.remove || []).some(r => sameCue(r, it.data))
    : ap.move.some(m => m.hotcue === it.data.hotcue && Math.abs(m.from_ms - it.data.from_ms) < 1));
  if (!items.length) return cueTable(c, c.cues);
  const approvedOk = it => isOn(it) && !(ap && ap.grid_changed) && !(c.approved_view?.skipped_ms || []).some(m => Math.abs(m - (it.kind === "move" ? it.data.from_ms : it.data.ms)) < 1);
  const approved = items.filter(approvedOk), pending = items.filter(it => !approvedOk(it));
  const fixes = pending.filter(i => i.group === "fix"), ignoredFixes = pending.filter(i => i.group === "ignored"), others = pending.filter(i => i.group === "other"),
    adds = pending.filter(i => i.kind === "add" && !i.extra), more = pending.filter(i => i.extra), byTime = (a, b) => a.data.ms - b.data.ms,
    loops = adds.filter(i => i.data.type === "loop"), listed = adds.filter(i => !i.disabled).sort(byTime), newCues = listed.length - loops.length,  // cues and loops together, as they come in the track
    have = CUELIST.folded(adds.filter(i => i.disabled).map(i => i.at), listed.length > 0),
    dels = pending.filter(i => i.kind === "remove");
  const held = new Map([...(c.yours || []), ...(c.marks || [])].filter(y => y.hotcue >= 0).map(y => [y.hotcue, y]));  // slot → your cue
  const row = it => {
    const dim = it.disabled && !it.disabled.startsWith("✓") ? "opacity:.5;" : "";
    const tipAttr = it.tip ? `data-tip="${esc(it.tip)}"` : it.disabled ? `data-tip="${esc(it.disabled)}"` : "";
    const play = it.kind === "remove" ? `<button class="mini" data-t="${it.data.ms / 1000}" ${it.data.len_ms ? `data-loop="${it.data.len_ms / 1000}"` : ""} data-tip="Play from it">▶</button>`
      : it.kind === "move"
      ? `<div style="margin-top:3px"><button class="mini" data-t="${it.data.from_ms / 1000}" data-tip="Play from your cue">▶ yours</button><button class="mini" data-t="${it.data.to_ms / 1000}" data-there="${esc(it.key)}" data-tip="Play from the bar picked in the list">▶ there</button></div>`
      : `<button class="mini" data-t="${it.data.ms / 1000}" ${it.data.type === "loop" ? `data-loop="${it.data.len_ms / 1000}"` : ""} data-tip="Play from here">▶</button>`;
    const had = it.sample && (c.saved_samples || []).find(x => Math.abs(x.start - it.data.ms / 1000) < 0.002 && Math.abs(x.len - it.data.len_ms / 1000) < 0.002 && !!x.smooth === smoothLoops());
    const save = !it.sample || SNAP ? "" : had ? `<span class="small" style="color:var(--good)" data-saved="${esc(it.key)}"> ✓ saved in ${esc(had.folder)} ${showBtn(had.file, c.file_manager)}</span>`
      : `<button class="mini" type="button" data-save="${esc(it.key)}" data-tip="Save this loop as a WAV sample (exact samples, gapless) in the folder chosen above">Save sample</button><span class="small" style="color:var(--good)" data-saved="${esc(it.key)}"></span>`;
    const ign = it.kind === "move" && it.fixes.length && !SNAP && !isOn(it) ? `<button class="mini" type="button" data-ignore="${esc(it.key)}" data-tip="${it.ignored ? "Show this correction again" : "Your cue is right: hide this correction (it comes back only if the cue moves). You can still pick another bar for it"}">${it.ignored ? "Restore" : "Ignore"}</button>` : "";
    const mine = it.kind === "add" && it.data.type === "cue" && !SNAP ? items.filter(m => m.kind === "move" && m.opts.some(o => Math.abs(o.to_ms - it.data.ms) < 1)) : [];
    const useAs = mine.length ? `<button type="button" class="useas" data-useas="${it.data.ms}" data-add="${esc(it.key)}" data-mine="${esc(mine.map(m => m.key).join(" "))}" data-tip="Move one of your cues here instead of adding a new one (point at one in the list to see it on the waveform)">move my cue here… ▾</button>` : "";
    const mySlot = it.kind === "add" && ap ? ap.add.find(a => Math.abs(a.ms - it.data.ms) < 1)?.slot : undefined;
    const slot = it.kind === "add" && !it.disabled && !SNAP && c.free_slots > 0 ? `<select class="slot" aria-label="Hot-cue slot" data-slot="${esc(it.key)}" data-tip="Which hot-cue slot it goes in. Auto: a free one, keeping your cues in time order when they are. A slot your cue holds: that cue and the ones after it move up one">
      <option value="">slot: auto</option>${[0, 1, 2, 3, 4, 5, 6, 7].map(n => { const y = held.get(n);
        return `<option value="${n}" ${mySlot === n ? "selected" : ""} ${y && y.type !== "cue" ? "disabled" : ""}>slot ${n + 1}${!y ? " · free" : y.type === "cue" ? ` · yours move up` : ` · your ${cueKind(y).toLowerCase()}`}</option>`; }).join("")}</select>` : "";
    const asCue = it.asCue && ap?.add.some(a => Math.abs(a.ms - it.data.ms) < 1 && a.type === "cue");
    const as = it.asCue && !SNAP ? `<select class="as" aria-label="Write as" data-as="${esc(it.key)}" data-tip="Write it as a loop, or as a plain hot cue at the loop's start (it then goes in the cue slots 1–7 with your other cues, in time order)">
      <option value="loop" ${asCue ? "" : "selected"}>as loop</option><option value="cue" ${asCue ? "selected" : ""}>as cue point</option></select>` : "";
    const len = it.lenOf && !SNAP ? `<select class="len" aria-label="Loop length" data-len="${esc(it.key)}" data-tip="How long the loop is. ${it.lenOf.learned ? `Suggested: ${it.lenOf.picked} bar${it.lenOf.picked === 1 ? "" : "s"}, the length you'd likely give a loop here (learned from your loops by cues train)` : `Suggested: ${it.lenOf.picked} bars, your most common loop length`}. Press ▶ to hear another length before approving (★ = suggested)">
      ${[...new Set([...LOOP_BARS.filter(n => n <= it.lenOf.room), it.lenOf.picked, it.lenOf.bars])].sort((a, b) => a - b).map(n => `<option value="${n}" ${n === it.lenOf.bars ? "selected" : ""}>${n} bar${n === 1 ? "" : "s"}${n === it.lenOf.picked ? " ★" : ""}</option>`).join("")}</select>` : "";
    const nm = it.hand && !SNAP ? `<input class="nm" data-nm="${esc(it.key)}" value="${esc(it.data.name)}" maxlength="40" placeholder="name" data-tip="Its name in ${DJ()} (saved when you press Approve ticked)">${isOn(it) ? "" : `<button class="mini" type="button" data-unhand="${it.data.ms}" data-tip="Remove this hand-set cue">✕</button>`}` : "";
    const note = it.disabled ? ` <span class="small" style="color:${it.disabled.startsWith("✓") ? "var(--good)" : "var(--text-3)"}">· ${esc(it.disabled)}</span>` : "";
    const from = it.kind === "move" ? it.data.from_ms : it.data.ms;  // a deletion: its place (data.ms)
    const left = isOn(it) && (c.approved_view?.skipped_ms || []).some(m => Math.abs(m - from) < 1);  // approved but won't fit
    const done = isOn(it) && !(ap && ap.grid_changed) && !left;
    const chip = done ? `<span class="chip good" style="margin-right:6px">✓ approved</span>` : left ? `<span class="chip warn" style="margin-right:6px" data-tip="Approved, but it won't be written: see the note above">won't fit</span>` : "";
    const body = it.kind === "remove" ? `${play}${chip}<span style="color:var(--bad)">Delete</span> ${it.label}`
      : it.kind === "move" ? `${chip}${it.label}${play}${ign}${note}`  // a new cue or loop: ▶ and its name, then the rest of its controls on a line of their own
      : "";
    const box_ = `<input type="checkbox" data-key="${esc(it.key)}" ${it.extra || it.also ? "data-more" : ""} ${isOn(it) ? "checked" : ""} ${it.disabled ? "disabled" : ""}>`;
    if (it.kind === "add") {  // a new cue or loop: one line in columns, its controls at the end (on a line of their own where there's no room)
      const why = [it.whyHtml || esc(it.why), it.disabled && esc(it.disabled)].filter(Boolean).join(" · "), tip = [esc(it.whyTip || it.why), it.disabled && esc(it.disabled)].filter(Boolean).join(" · ");
      return `<label class="add${it.lenOf ? " aloop" : ""}${done ? " approved" : ""}" style="${dim}" ${tipAttr}>${box_}${play}<span class="when" data-tip="${it.time} · bar ${it.bar}${it.beat > 1 ? ` beat ${it.beat}` : ""}">${it.time} <span class="dim">· ${it.bar}${it.beat > 1 ? `.${it.beat}` : ""}</span></span><b class="what ${it.data.type}">${esc(it.name)}</b>`
        + `${chip}<span class="why small muted" ${it.whyHtml ? `data-why="${esc(it.key)}"` : ""} ${why ? `data-tip="${tip}"` : ""}>${why}</span><span class="ctl">${nm}${as}${len}${slot}${useAs}${save}</span></label>`;
    }
    return `<label class="${it.kind === "move" ? "fix" : "del"}${done ? " approved" : ""}" style="${dim}" ${tipAttr}>
      ${box_} <span>${body}</span></label>`;
  };
  const summary = [fixes.length && `<b style="color:var(--warn)">${fixes.length} correction${fixes.length > 1 ? "s" : ""} to your cues</b>`,
    `${newCues} new cue${newCues === 1 ? "" : "s"}`, loops.length && `${loops.length} loop idea${loops.length > 1 ? "s" : ""}`].filter(Boolean).join(" · ");
  return `<div class="section" style="margin-top:12px"><h3>Approve for ${DJ()}</h3>
    ${ap ? `<div class="note" style="margin:0 0 6px"><b style="color:var(--good)">✓ ${ap.add.length + ap.move.length + (ap.remove || []).length + (ap.renumber ? 1 : 0)} approved</b> ${esc(ap.at)}${ap.grid_changed ? ` · <b>the beat grid changed since: approve again</b>` : ` · shown above as your cues (green = new, → = moved${(ap.remove || []).length ? ", red struck through = deleted" : ""})`}. Not in ${DJ()} yet: press <b>Write to ${DJ()}…</b> below (${DJ()} closed).${(c.approved_view?.skipped || []).length ? `<br>Won't be written: ${c.approved_view.skipped.map(esc).join("; ")}` : ""}</div>` : ""}
    <div class="small muted">${summary}</div>
    <div id="approve">
      ${approved.length ? `<div class="apgroup"><h4 style="color:var(--good)">✓ Approved · not in ${DJ()} yet <span class="small muted" style="font-weight:400">· untick and press Approve ticked to take one back</span></h4>${approved.sort((a, b) => (a.kind === "remove") - (b.kind === "remove") || (a.data.from_ms ?? a.data.ms) - (b.data.from_ms ?? b.data.ms)).map(row).join("")}</div>` : ""}
      ${fixes.length ? `<div class="apgroup"><h4>Corrections to your cues <button class="mini" id="ap-fixall" type="button">Tick all corrections</button></h4><div class="fixbox" id="fixes">${fixes.map(row).join("")}</div></div>` : ""}
      ${ignoredFixes.length ? `<details class="apgroup" id="ignbox"><summary class="small muted">${ignoredFixes.length} ignored correction${ignoredFixes.length > 1 ? "s" : ""} · show</summary><div class="fixbox">${ignoredFixes.map(row).join("")}</div></details>` : ""}
      ${others.length ? `<div class="apgroup" id="byhand" hidden><h4>Your cues moved by hand</h4><div class="fixbox">${others.map(it => `<div data-hand="${esc(it.key)}" hidden>${row(it)}</div>`).join("")}</div></div>` : ""}
      ${adds.length || more.length ? `<div class="apgroup"><h4>New cues and loops <span class="small muted" style="font-weight:400">· ${c.free_slots > 0 ? `${c.free_slots} free hot-cue slot${c.free_slots > 1 ? "s" : ""}` : `<b style="color:var(--warn)">all 8 hot-cue slots are used</b>: free one in ${DJ()} first, or use a correction to move a cue`}</span></h4>
        ${loops.length ? `<div class="small muted loopopts">${SNAP ? "" : `<span>Save loops as WAV samples to <select id="smp-folder" style="font-size:12px;padding:1px 4px"></select> <button class="mini" type="button" id="smp-open" data-tip="Open this folder">Open folder</button></span>`}
        <label class="inline" data-tip="Fade the loop's last 5 ms into the audio just before its start, so a sound ringing over the end isn't cut off with a click. Changes the loop pads and saved samples; off = the track's exact samples"><input type="checkbox" id="smooth-loops" ${smoothLoops() ? "checked" : ""}> smooth loop point</label></div>` : ""}
        ${listed.map(row).join("")}${have ? `<div class="small muted havecue"><span style="color:var(--good)">✓</span> ${have}</div>` : ""}${more.length ? `<details class="apgroup" id="morebox"${newCues ? "" : " open"}><summary class="small muted">${more.length} more place${more.length > 1 ? "s" : ""} for a new cue (lower scores than the picks above)</summary>${more.sort(byTime).map(row).join("")}</details>` : ""}</div>` : ""}
      ${dels.length ? `<details class="apgroup" id="delbox"><summary class="small muted">Delete your cues · ${dels.length} · or press ✕ next to a pad above</summary><div class="small dim" style="margin:2px 0 4px">Your cues after it in slots 1–7 slide back to close the gap; slot 8 keeps its cue.</div>${dels.map(row).join("")}</details>` : ""}
    </div>
    <div class="filters" style="margin-top:8px"><button class="primary" id="ap-save">Approve ticked</button><button id="ap-all">Tick all new cues</button>${SNAP ? "" : `<button id="ap-renum" class="${renumOn(c) ? "primary" : ""}" aria-pressed="${renumOn(c)}" data-tip="Number your cue points 1-7 in the order they play, filling the slots no loop holds. Shows on the pads at once; Approve ticked keeps it, Write to ${DJ()} writes it">Number cues in order</button>`}
      ${ap ? `<button id="ap-clear">Clear approval</button>` : ""}${SNAP ? "" : `<button id="ap-write" data-tip="Write every approved track's cues into ${DJ()} (shows what changes first)">Write to ${DJ()}…</button>`}<span class="small muted" id="ap-msg"></span></div>
    ${helpFold("approve", "How approving and writing works", `<div class="note" style="margin-top:0">Approving writes nothing yet. <b>Write to ${DJ()}…</b> writes all approved tracks at once, with ${DJ()} closed: it shows what would change first, makes a backup and can be undone. New cues only go into free hot-cue slots; your own cues are only moved when you ticked a correction. When your hot cues are numbered in time order, they stay so: a new cue between 3 and 4 becomes 4 and your later ones move up a slot (hover a pad above to see its old slot).</div>`)}</div>
    ${cueTable(c, c.cues)}`;
}
async function postJSON(url, body) {
  const r = await fetch(url, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) });
  const d = await readJSON(r);
  // When the server can't see whether Traktor is open (a container): ask, then send the write again with the answer.
  if (r.status === 409 && d.confirm === "traktor_closed" && !body.traktor_closed &&
      confirm(`${d.why || `The analyzer can't see whether ${DJ()} is open.`}\n\nIs ${DJ()} closed?`)) {
    return postJSON(url, { ...body, traktor_closed: true });
  }
  if (!r.ok) throw new Error(forPage(d.error || r.statusText));  // as api(): most places show e.message as it is
  return d;
}
// Write every approval into Traktor's collection.nml (= `cues apply`): a preview first, then the write, then Undo.
async function writeToTraktor(onDone) {
  const dlg = document.createElement("dialog"); dlg.className = "write"; document.body.appendChild(dlg);
  dlg.addEventListener("close", () => dlg.remove());
  const list = (items, max = 400) => items.length ? `<ul>${items.slice(0, max).map(x => `<li>${esc(x)}</li>`).join("")}${items.length > max ? `<li class="muted">… ${items.length - max} more</li>` : ""}</ul>` : "";
  const show = (html, buttons) => {
    dlg.innerHTML = `<h3>Write approved cues to ${DJ()}</h3>${html}<div class="filters" style="margin-top:12px">${buttons}<button data-close>Close</button><span class="small muted" id="wr-msg"></span></div>`;
    dlg.querySelector("[data-close]").onclick = () => dlg.close();
  };
  const fail = e => { const m = dlg.querySelector("#wr-msg"); if (m) m.textContent = e.message; else show(errBox(e), ""); };
  async function preview() {
    show(`<div class="muted">Checking what would change…</div>`, "");
    let d; try { d = await postJSON("/api/cues/write", { dry_run: true }); } catch (e) { return show(`<div class="err">${esc(e.message)}</div>`, ""); }
    const what = [d.cues_added && `<b>${d.cues_added}</b> new cue${d.cues_added > 1 ? "s" : ""}`, d.cues_moved && `<b>${d.cues_moved}</b> correction${d.cues_moved > 1 ? "s" : ""}`, d.cues_renumbered && `<b>${d.cues_renumbered}</b> cue${d.cues_renumbered > 1 ? "s" : ""} renumbered to stay in time order`,
      d.cues_deleted && `<b>${d.cues_deleted}</b> deleted`].filter(Boolean).join(" and ");
    const running = d.traktor_running ? `<div class="err" style="margin:8px 0">${DJ()} is open. Quit ${DJ()} first: it saves its collection when it closes and would undo these changes. Then press Check again.</div>` : "";
    show(`${d.changed ? `<div>${what} on <b>${d.tracks}</b> track${d.tracks > 1 ? "s" : ""}:</div>${changesTable(d) || list(d.changes || [])}` : `<div>${d.nothing_approved ? "Nothing approved yet: tick cues in a track's panel and press Approve ticked." : `Nothing to write: everything approved is already in ${DJ()} or can't be placed.`}</div>`}
      ${(d.skipped || []).length ? `<div class="small" style="margin-top:6px"><b>Won't be written</b> (approve these again after freeing a hot-cue slot in ${DJ()}):</div>${list(d.skipped)}` : ""}
      ${running}
      <div class="note">A backup of ${DJ() === "Rekordbox" ? "master.db" : "collection.nml"} is made first; Undo here puts it back. Your own cues are only moved where you approved a correction, and only deleted where you approved that.</div>`,
      d.changed ? (d.traktor_running ? `<button class="primary" data-check>Check again</button>` : `<button class="primary" data-write>Write to ${DJ()}</button>`) : "");
    dlg.querySelector("[data-check]")?.addEventListener("click", preview);
    dlg.querySelector("[data-write]")?.addEventListener("click", async e => {
      const btn = e.currentTarget;  // currentTarget is null once the handler awaits
      btn.disabled = true; btn.textContent = "Writing…";
      let r; try { r = await postJSON("/api/cues/write", { dry_run: false }); } catch (err) { btn.disabled = false; btn.textContent = `Write to ${DJ()}`; return fail(err); }
      S.tracks = {}; trayDraw();
      show(`<div style="color:var(--good)"><b>✓ Written:</b> ${r.cues_added} new cue${r.cues_added === 1 ? "" : "s"}, ${r.cues_moved} correction${r.cues_moved === 1 ? "" : "s"}${r.cues_renumbered ? `, ${r.cues_renumbered} renumbered` : ""}${r.cues_deleted ? `, ${r.cues_deleted} deleted` : ""} on ${r.tracks} track${r.tracks === 1 ? "" : "s"}.</div>
        <div class="note">Open ${DJ()}: the cues are there. Backup: <span class="mono">${esc(r.backup || "")}</span><br>${DJ() === "Rekordbox" ? "Undo works until Rekordbox changes master.db again." : "Undo works until Traktor saves the collection again (it does when it quits)."}</div>`,
        `<button data-undo>Undo</button>`);
      dlg.querySelector("[data-undo]").onclick = async ev => {
        const btn = ev.currentTarget; btn.disabled = true;
        try { const u = await postJSON("/api/cues/undo", { backup: r.backup || "" }); S.tracks = {}; trayDraw();
          show(`<div><b>Undone.</b> ${DJ() === "Rekordbox" ? "master.db is" : "collection.nml is"} back to how it was${u.approvals_restored ? `, and your ${u.approvals_restored} approval${u.approvals_restored > 1 ? "s are" : " is"} back` : ""}.</div>`, "");
          onDone?.(); }
        catch (err) { btn.disabled = false; fail(err); }
      };
      onDone?.();
    });
  }
  dlg.showModal();
  preview();
}
function smoothLoops() {
  if (S.smoothLoops === undefined) { try { S.smoothLoops = localStorage.getItem("ta-smooth-loop") === "1"; } catch (e) { S.smoothLoops = false; } }
  return S.smoothLoops;
}
const showBtn = (file, fm) => `<button class="mini" type="button" data-reveal="${esc(file)}" data-tip="${esc(file)}">Show in ${esc(fm || "file manager")}</button>`;
function bindApprove(c, box, t) {
  const items = approveItems(c);
  const send = postJSON;
  const refresh = async (d, msgText, keep = true) => {  // draw the panel again and update the track list's counts; keep: what's ticked and not approved stays
    for (const list of Object.values(S.tracks)) for (const x of list) if (x.path === t.path) {
      if ("corrections" in d) { if (d.corrections) x.corrections = d.corrections; else delete x.corrections; }
    }
    const fresh = await api("cues", { path: t.path });
    for (const list of Object.values(S.tracks)) for (const x of list) if (x.path === t.path) {  // the list's approved chip
      const ap = fresh.approved; if (ap) x.cues_approved = { add: ap.add.length, move: ap.move.length, remove: (ap.remove || []).length, renumber: ap.renumber ? 1 : 0 }; else delete x.cues_approved;
      delete x.cues_wait;  // just approved: on the grid it has now
    }
    navCounts();  // the tray, and the Tracks tab's dot
    if (!box.isConnected || $("#drawer").dataset.path !== t.path) { redrawList(); return; }  // approved, then moved on: the open track's panel stays
    if (keep) redrawCues(fresh, box, t); else drawCues(fresh, box, t);
    const msg = box.querySelector("#ap-msg"); if (msg && msgText) msg.textContent = msgText;
    redrawList();
  };
  const save = async plan => { const d = await send("/api/cues/approve", { path: t.path, plan }); RENUM.delete(t.path);  // the button follows what's saved now (not after an ignore or a rescan: those keep it as pressed)
    await refresh(d, d.approved ? `${d.approved} approved` : "Approval cleared", false); };
  box.querySelectorAll("[data-ignore]").forEach(b => b.addEventListener("click", async e => {
    e.preventDefault(); e.stopPropagation();
    const it = items.find(i => i.key === b.dataset.ignore);
    try { let d; for (const fix of it.fixes) d = await send("/api/cues/ignore", { path: t.path, fix, on: !it.ignored });
      const cb = box.querySelector(`#approve input[data-key="${CSS.escape(it.key)}"]`); if (cb && !it.ignored) cb.checked = cb.defaultChecked;  // its cue stays put: the move isn't ticked any more
      await refresh(d, it.ignored ? "Correction restored" : "Correction ignored"); }
    catch (err) { b.textContent = err.message; }
  }));
  box.querySelector("#dk-rescan")?.addEventListener("click", async e => {
    const b = e.currentTarget; b.disabled = true; b.textContent = b.dataset.busy || "Rescanning…";
    try { const d = await send("/api/cues/rescan", { path: t.path }); WAVE_DETAIL.delete(t.path); await refresh(d, "Track rescanned"); }
    catch (err) { b.disabled = false; b.textContent = err.message; }
  });
  const go = async plan => { try { await save(plan); } catch (e) { const m = box.querySelector("#ap-msg"); if (m) m.textContent = e.message; } };
  const asData = i => i.hand ? { ...i.data, name: (box.querySelector(`input[data-nm="${CSS.escape(i.key)}"]`)?.value || "").trim() || "Cue" }  // a hand-set cue: its name as typed
    : i.asCue && box.querySelector(`select[data-as="${CSS.escape(i.key)}"]`)?.value === "cue" ? i.asCue : i.data;  // loop idea: as loop or as cue point
  const ticked = () => { const on = new Set([...box.querySelectorAll("#approve input:checked")].map(i => i.dataset.key)); const sel = items.filter(it => on.has(it.key));
    const target = i => { const s = box.querySelector(`select[data-target="${CSS.escape(i.key)}"]`); return s ? { ...i.data, to_ms: +s.value } : i.data; };
    const slot = i => { const v = box.querySelector(`select[data-slot="${CSS.escape(i.key)}"]`)?.value, d = asData(i); return v ? { ...d, slot: +v } : d; };
    return { add: sel.filter(i => i.kind === "add").map(slot), move: sel.filter(i => i.kind === "move").map(target),
      remove: sel.filter(i => i.kind === "remove").map(i => i.data), ...(renumOn(c) ? { renumber: true } : {}) }; };
  const useAs = (s, k) => {  // a suggestion → one of your cues: show that cue's move, set to here
    const hand = box.querySelector(`[data-hand="${CSS.escape(k)}"]`);
    if (hand) { hand.hidden = false; box.querySelector("#byhand").hidden = false; }
    const tgt = box.querySelector(`select[data-target="${CSS.escape(k)}"]`); if (!tgt) return;
    tgt.closest("details")?.setAttribute("open", "");
    const o = [...tgt.options].find(o => Math.abs(+o.value - +s.dataset.useas) < 1); if (o) tgt.value = o.value;
    const add = box.querySelector(`#approve input[data-key="${CSS.escape(s.dataset.add)}"]`); if (add) add.checked = false;  // moved there, not added
    tgt.dispatchEvent(new Event("change", { bubbles: true }));  // the waveform, pads and slots too; it may draw the list again
    box.querySelector(`select[data-target="${CSS.escape(k)}"]`)?.closest("label")?.scrollIntoView({ block: "nearest", behavior: "smooth" });
  };
  box.querySelectorAll("select[data-target]").forEach(s => s.addEventListener("change", () => {  // picking a bar ticks the move
    const k = CSS.escape(s.dataset.target), cb = box.querySelector(`#approve input[data-key="${k}"]`), pl = box.querySelector(`[data-there="${k}"]`);
    if (cb) cb.checked = true;
    if (pl) pl.dataset.t = +s.value / 1000;
  }));
  box.querySelector("#ap-save")?.addEventListener("click", () => go(ticked()));
  const syncMoves = live => {  // every move in the panel, ticked (its picked bar) or not (null): the waveform draws them
    box._moves = new Map(items.filter(i => i.kind === "move").map(i => {
      const cb = box.querySelector(`#approve input[data-key="${CSS.escape(i.key)}"]`), s = box.querySelector(`select[data-target="${CSS.escape(i.key)}"]`);
      return [moveKey(i.data.hotcue, i.data.from_ms), cb?.checked ? (s ? +s.value : i.data.to_ms) : null];
    }));
    box._movesPath = c.path;
    if (!live) return box._wave?.redraw();  // binding a freshly drawn panel: its ticks aren't restored yet, so they say nothing about moves
    const was = JSON.stringify(c._movedAway || []);
    c._movedAway = items.filter(i => i.kind === "move" && box._moves.get(moveKey(i.data.hotcue, i.data.from_ms)) != null
      && Math.abs(box._moves.get(moveKey(i.data.hotcue, i.data.from_ms)) - i.data.from_ms) >= 1).map(i => i.data.from_ms);
    if (was !== JSON.stringify(c._movedAway)) return redraw();  // a suggestion your moved cue no longer matches opens up
    box._wave?.redraw();
  };
  box.querySelector("#approve")?.addEventListener("change", () => syncMoves(true));
  const showSlots = () => {  // "auto" names its slot: the server's resolve() on what's ticked, the same as apply writes it
    const sels = [...box.querySelectorAll("#approve select.slot")];
    const plan = ticked(), n = box._slotAsk = (box._slotAsk || 0) + 1, label = (s, text) => { s.options[0].textContent = text; };
    c._delTicked = plan.remove;  // a cue ticked for deletion can't be moved or corrected: untick its move
    let unticked = false;
    items.filter(i => i.kind === "move").forEach(i => { const cb = box.querySelector(`#approve input[data-key="${CSS.escape(i.key)}"]`); if (!cb) return;
      const gone = cueGone(c, { hotcue: i.data.hotcue, from_ms: i.data.from_ms }); if (gone && cb.checked) { cb.checked = false; unticked = true; } cb.disabled = gone; });
    if (unticked) syncMoves(true);
    // the waveform draws the ticked new cues as pending (dashed), numbered once the server says which slot
    const pend = plan.add.filter(a => !isApprovedAdd(c, a.ms));
    box._pending = PEND = { path: c.path, adds: pend.map(a => ({ ...a, hotcue: a.slot ?? null })), removes: plan.remove, slots: null };
    const pads = () => {
      const y = box.querySelector("#your-pads"); if (y) y.innerHTML = yourPads(c, box._pending); box._wave?.redraw();
      box.querySelectorAll("#approve [data-renum]").forEach(s => {  // Delete your cues names each cue by its slot in Traktor, and where the pads show it
        const h = +s.dataset.renum, cue = myCues(c).find(y => y.status !== "deleted" && origOf(y).hotcue === h), to = cue && (pendSlot(cue, box._pending) ?? cue.hotcue);
        s.textContent = cue && !isDel(cue, box._pending) && to !== h ? (to >= 0 ? ` → ${to + 1}` : " → no slot") : "";
      });
    };
    pads();
    if (!(plan.add.length || plan.remove.length || plan.renumber) || SNAP) return sels.forEach(s => label(s, "slot: auto"));  // a deletion slides the cues after it back
    send("/api/cues/slots", { path: t.path, plan }).then(r => {
      if (n !== box._slotAsk || !box.isConnected) return;  // asked again since, maybe by a newer drawing of the list
      if (box._pending) {
        box._pending.adds.forEach(a => { const got = r.new.find(g => Math.abs(g.ms - a.ms) < 1); a.hotcue = got ? got.slot : -1; a.nofit = !got; });
        box._pending.slots = { new: r.new, up: new Map(r.moved_up.map(m => [m.was, m.to])) };  // every cue's slot after this, approved ones too
        pads();
      }
      sels.forEach(s => {
        const it = items.find(i => i.key === s.dataset.slot), cb = box.querySelector(`#approve input[data-key="${CSS.escape(s.dataset.slot)}"]`);
        if (!it || !cb?.checked) return label(s, "slot: auto");
        const got = r.new.find(a => Math.abs(a.ms - it.data.ms) < 1);
        label(s, got ? `auto: slot ${got.slot + 1}` : "won't fit");
      });
    }).catch(() => {});
  };
  box.querySelector("#approve")?.addEventListener("change", showSlots);
  showSlots();
  box.querySelector("#your-pads")?.addEventListener("click", e => {  // a pad's ✕: tick (or untick) its deletion in the panel
    const u = e.target.closest("[data-unadd]");  // a ticked, not yet approved pad's ✕: untick it; a hand-set cue goes away altogether
    if (u) {
      e.preventDefault(); e.stopPropagation();
      const ms = +u.dataset.unadd, it = items.find(i => i.kind === "add" && Math.abs(i.data.ms - ms) < 1);
      if (it?.hand) { HAND.set(c.path, (HAND.get(c.path) || []).filter(h => Math.abs(h.ms - ms) >= 1)); return redraw(); }
      const cb = it && box.querySelector(`#approve input[data-key="${CSS.escape(it.key)}"]`);
      if (cb) { cb.checked = false; cb.dispatchEvent(new Event("change", { bubbles: true })); }
      return;
    }
    const b = e.target.closest("[data-del]"); if (!b) return;
    e.preventDefault(); e.stopPropagation();
    const cb = box.querySelector(`#approve input[data-key="${CSS.escape(b.dataset.del)}"]`); if (!cb) return;
    cb.checked = !cb.checked;
    if (cb.checked) { const d = cb.closest("details"); if (d) d.open = true; }
    cb.dispatchEvent(new Event("change", { bubbles: true }));
  });
  const redraw = after => redrawCues(c, box, t, after);
  const tickAdd = ms => {  // tick the new cue on this beat: one set by hand, else a suggestion, or a loop idea as a cue point. False: there's none to tick
    const near = approveItems(c).filter(i => i.kind === "add" && Math.abs(i.data.ms - ms) < 1).sort((a, b) => !!b.hand - !!a.hand);
    const cb = near.map(i => box.querySelector(`#approve input[data-key="${CSS.escape(i.key)}"]`)).find(cb => cb && !cb.disabled);
    if (!cb) return false;
    const as = box.querySelector(`select[data-as="${CSS.escape(cb.dataset.key)}"]`); if (as) as.value = "cue";
    cb.checked = true; cb.closest("details")?.setAttribute("open", ""); cb.closest("label")?.scrollIntoView({ block: "nearest" });
    return true;
  };
  box.querySelector("#dk-cue")?.addEventListener("click", () => {  // + Cue: a cue of yours at the playhead, on the nearest beat of Traktor's grid, ticked
    const beat = 60000 / c.bpm, ms = +(c.grid_ms + Math.round((deckTime() * 1000 - c.grid_ms) / beat) * beat).toFixed(3), msg = m => { const e = box.querySelector("#ap-msg"); if (e) e.textContent = m; };
    if (ms < 0) return;
    const y = shownCues(c, box).find(y => !y.del && Math.abs(y.ms - ms) < 1);  // as moved: a cue moved off this beat leaves it free
    if (y) return msg(`Your ${cueKind(y).toLowerCase()}${y.hotcue >= 0 ? " " + (y.hotcue + 1) : ""} is already on this beat`);
    const tick = () => { if (tickAdd(ms)) msg(`Cue set at ${clock(ms / 1000)}: ticked under New cues and loops, press Approve ticked to keep it`); };
    if (!items.some(i => i.kind === "add" && Math.abs(i.data.ms - ms) < 1)) { HAND.set(c.path, [...(HAND.get(c.path) || []), { ms, name: "Cue" }]); redraw(tick); }
    else { tick(); box.querySelector("#approve")?.dispatchEvent(new Event("change")); }  // a suggestion is already on this beat: tick that one
  });
  box._cueDrag = (y, ms) => {  // a cue dropped on the waveform at ms (a beat of Traktor's grid)
    const msg = m => { const e = box.querySelector("#ap-msg"); if (e) e.textContent = m; };
    if (Math.abs(ms - y.ms) < 1) return;
    const other = shownCues(c, box).find(o => !o.del && Math.abs(o.ms - ms) < 1);
    if (other) return msg(`Your ${cueKind(other).toLowerCase()}${other.hotcue >= 0 ? " " + (other.hotcue + 1) : ""} is already on that beat`);
    if (y.hand) {
      const on = items.filter(i => i.kind === "add" && !i.hand && Math.abs(i.data.ms - ms) < 1), mine = HAND.get(c.path) || [];  // a suggestion there: that one's ticked instead
      if (on.length && on.every(i => i.disabled)) return msg("Nothing can be added on that beat");
      HAND.set(c.path, on.length ? mine.filter(h => Math.abs(h.ms - y.ms) >= 1) : mine.map(h => Math.abs(h.ms - y.ms) < 1 ? { ...h, ms } : h));
      redraw(() => tickAdd(ms));
      return on.length ? msg(`A suggestion is on that beat: ticked instead of your cue`) : undefined;
    }
    const orig = y.status === "moved" ? y.from_ms : y.ms, key = `m${y.was_hotcue ?? y.hotcue}:${orig}`;
    if (!items.some(i => i.key === key)) return msg("That one can't be moved by dragging; use its slot's list under Your cues moved by hand");
    const back = Math.abs(ms - orig) < 1;
    const m = DRAGMV.get(c.path) || new Map(); DRAGMV.set(c.path, m); if (back) m.delete(key); else m.set(key, ms);
    redraw(() => {
      const cb = box.querySelector(`#approve input[data-key="${CSS.escape(key)}"]`), sel = box.querySelector(`select[data-target="${CSS.escape(key)}"]`);
      if (!cb || !sel) return;
      cb.checked = !back; if (!back) sel.value = String(ms);
      const hand = box.querySelector(`[data-hand="${CSS.escape(key)}"]`); if (hand) { hand.hidden = false; const bh = box.querySelector("#byhand"); if (bh) bh.hidden = false; }
      if (!back) { sel.closest("details")?.setAttribute("open", ""); box._wave?.redraw(); }
    });
    msg(back ? "Back where it was: move unticked" : `Cue moved to ${clock(ms / 1000)}: ticked under Your cues moved by hand, press Approve ticked to keep it`);
  };
  box.querySelectorAll("[data-unhand]").forEach(b => b.addEventListener("click", e => {
    e.preventDefault(); e.stopPropagation();
    HAND.set(c.path, (HAND.get(c.path) || []).filter(h => Math.abs(h.ms - +b.dataset.unhand) >= 1)); redraw();
  }));
  box.querySelectorAll("#approve select.as").forEach(s => s.addEventListener("change", () => {  // loop or cue point: ticks it; approved already, saved now
    const cb = box.querySelector(`#approve input[data-key="${CSS.escape(s.dataset.as)}"]`); if (cb) cb.checked = true;
    const it = items.find(i => i.key === s.dataset.as), ap = c.approved;
    if (!it || !ap || ap.grid_changed || !ap.add.some(a => Math.abs(a.ms - it.data.ms) < 1)) return;
    const add = ap.add.map(a => Math.abs(a.ms - it.data.ms) >= 1 ? a : { ...asData(it), ...(a.slot != null ? { slot: a.slot } : {}) });
    send("/api/cues/approve", { path: t.path, plan: { add, move: ap.move, remove: ap.remove || [], ...(ap.renumber ? { renumber: true } : {}) } }).then(d => refresh(d, `Saved: ${it.data.name} → ${s.value === "cue" ? "as a cue point" : "as a loop"}`))
      .catch(e => { const m = box.querySelector("#ap-msg"); if (m) m.textContent = e.message; });
  }));
  box.querySelectorAll("#approve select.len").forEach(s => s.addEventListener("change", () => {  // a loop's length: ticks it; approved already, saved now
    const k = s.dataset.len; loopLen(c.path).set(k, +s.value);
    const it = items.find(i => i.key === k), ap = c.approved;
    const approved = it && ap && !ap.grid_changed && ap.add.some(a => Math.abs(a.ms - it.data.ms) < 1 && a.type === "loop");
    redraw(() => { const cb = box.querySelector(`#approve input[data-key="${CSS.escape(k)}"]`); if (cb && !cb.disabled) cb.checked = true; });
    if (!approved) return;
    const add = ap.add.map(a => Math.abs(a.ms - it.data.ms) >= 1 ? a : { ...a, len_ms: +(it.data.len_ms / it.lenOf.bars * +s.value).toFixed(3), name: `Loop ${+s.value}` });
    send("/api/cues/approve", { path: t.path, plan: { add, move: ap.move, remove: ap.remove || [], ...(ap.renumber ? { renumber: true } : {}) } }).then(d => refresh(d, `Saved: loop → ${s.value} bars`))
      .catch(e => { const m = box.querySelector("#ap-msg"); if (m) m.textContent = e.message; });
  }));
  box.querySelectorAll("#approve select.slot").forEach(s => s.addEventListener("change", () => {  // picking a slot ticks the cue
    const cb = box.querySelector(`#approve input[data-key="${CSS.escape(s.dataset.slot)}"]`); if (cb && s.value) cb.checked = true;
    const it = items.find(i => i.key === s.dataset.slot), ap = c.approved;  // already approved: save the new slot now, so the pads and waveform show it
    if (!it || !ap || ap.grid_changed || !ap.add.some(a => Math.abs(a.ms - it.data.ms) < 1)) return;
    const add = ap.add.map(a => { if (Math.abs(a.ms - it.data.ms) >= 1) return a; const { slot: _, ...rest } = a; return s.value ? { ...rest, slot: +s.value } : rest; });
    send("/api/cues/approve", { path: t.path, plan: { add, move: ap.move, remove: ap.remove || [], ...(ap.renumber ? { renumber: true } : {}) } }).then(d => refresh(d, `Saved: ${it.data.name || "the cue"} → ${s.value ? `slot ${+s.value + 1}` : "slot auto"}`))
      .catch(e => { const m = box.querySelector("#ap-msg"); if (m) m.textContent = e.message; });
  }));
  syncMoves(false);
  box._hover = [];  // the panel was just drawn again: nothing under the mouse yet
  box.querySelectorAll(".pads").forEach(p => {  // so do the pads (your cues, suggestions, loop ideas): a bar, or the loop's length
    let on = null;
    p.addEventListener("mouseover", e => {
      const b = e.target.closest("button[data-t]");
      if (b === on) return;
      on = b; box._hover = b ? [[+b.dataset.t, +b.dataset.t + (+b.dataset.loop || c.bar_seconds)]] : [];
      box._hoverPath = c.path; box._wave?.redraw();
    });
    p.addEventListener("mouseleave", () => { on = null; box._hover = []; box._wave?.redraw(); });
  });
  const ap = box.querySelector("#approve");
  if (ap) {  // hovering a row lights up where it is on the waveform (a move: where the cue is and where it would go)
    let at = null;
    const show = key => {
      if (key === at) return;
      at = key;
      const it = key && items.find(i => i.key === key), bar = c.bar_seconds;
      if (!it) box._hover = [];
      else if (it.kind === "remove") box._hover = [[it.data.ms / 1000, it.data.ms / 1000 + (it.data.len_ms ? it.data.len_ms / 1000 : bar)]];  // a deletion: the cue itself (it has no from_ms)
      else if (it.kind === "add") box._hover = [[it.data.ms / 1000, it.data.ms / 1000 + (it.data.len_ms ? it.data.len_ms / 1000 : bar)]];
      else {
        const s = box.querySelector(`select[data-target="${CSS.escape(key)}"]`), to = (s ? +s.value : it.data.to_ms) / 1000;
        box._hover = [[it.data.from_ms / 1000, it.data.from_ms / 1000 + bar], [to, to + bar]];
      }
      box._hoverPath = c.path; box._wave?.redraw();
    };
    ap.addEventListener("mouseover", e => show(e.target.closest("label")?.querySelector("input[data-key]")?.dataset.key || null));
    ap.addEventListener("mouseleave", () => show(null));
    ap.addEventListener("change", () => { const k = at; at = null; show(k); });  // a new bar picked while hovering
    // "move my cue here…": a menu of its own, since an open <select> tells the page nothing about the option under the mouse
    const light = spans => { at = undefined; box._hover = spans; box._hoverPath = c.path; box._wave?.redraw(); };
    closeMenus();
    let menu = null;
    const close = () => { if (!menu) return; menu.remove(); menu = null; light([]); removeEventListener("keydown", esc_); document.removeEventListener("mousedown", out); removeEventListener("scroll", scr, true); };
    const scr = e => { if (menu && !menu.contains(e.target)) close(); };  // it stays put while the page moves
    const esc_ = e => { if (e.key === "Escape") close(); };
    const out = e => { if (menu && !menu.contains(e.target) && !e.target.closest("button.useas, select.target")) close(); };
    box.querySelectorAll("button.useas").forEach(b => b.addEventListener("click", e => {
      e.preventDefault(); e.stopPropagation();
      const was = menu?._for === b; close(); if (was) return;
      const here = +b.dataset.useas / 1000, bar = c.bar_seconds;
      menu = document.createElement("div"); menu.className = "usemenu inpanel"; menu._for = b;
      menu.innerHTML = b.dataset.mine.split(" ").map(k => items.find(i => i.key === k)).filter(Boolean).map(m =>
        `<div data-k="${esc(m.key)}">Cue ${m.cue.hotcue + 1}${cueName(m.cue) ? ` (${esc(m.cue.name)})` : ""} · bar ${m.cue.from_bar}</div>`).join("");
      document.body.append(menu);
      const r = b.getBoundingClientRect(), h = menu.offsetHeight;
      menu.style.left = `${Math.min(r.left, innerWidth - menu.offsetWidth - 8)}px`;
      menu.style.top = `${r.bottom + 2 + h > innerHeight ? Math.max(8, r.top - 2 - h) : r.bottom + 2}px`;
      menu.addEventListener("mouseover", e => {  // that cue where it is now, and here
        const k = e.target.closest("[data-k]")?.dataset.k, m = k && items.find(i => i.key === k); if (!m) return;
        light([[m.data.from_ms / 1000, m.data.from_ms / 1000 + bar], [here, here + bar]]);
      });
      menu.addEventListener("mouseleave", () => light([]));
      menu.addEventListener("click", e => { const k = e.target.closest("[data-k]")?.dataset.k; if (!k) return; close(); useAs(b, k); });
      addEventListener("keydown", esc_); document.addEventListener("mousedown", out); addEventListener("scroll", scr, true);
    }));
    // a cue's "move to bar…" list the same way: hovering a bar lights it (and the cue where it is now) on the waveform
    box.querySelectorAll("select.target").forEach(sel => sel.addEventListener("mousedown", e => {
      if (e.button) return;
      e.preventDefault(); sel.focus();  // no native list: it can't report the option under the mouse
      const was = menu?._for === sel; close(); if (was) return;
      const it = items.find(i => i.key === sel.dataset.target), bar = c.bar_seconds, from = it.data.from_ms / 1000;
      menu = document.createElement("div"); menu.className = "usemenu inpanel"; menu._for = sel;
      menu.innerHTML = [...sel.options].map((o, k) => `<div data-i="${k}"${o.selected ? ' class="on"' : ""}>${esc(o.textContent)}</div>`).join("");
      document.body.append(menu);
      const r = sel.getBoundingClientRect(), h = menu.offsetHeight;
      menu.style.left = `${Math.max(8, Math.min(r.left, innerWidth - menu.offsetWidth - 8))}px`;
      menu.style.top = `${r.bottom + 2 + h > innerHeight ? Math.max(8, r.top - 2 - h) : r.bottom + 2}px`;
      menu.querySelector(".on")?.scrollIntoView({ block: "nearest" });
      menu.addEventListener("mouseover", e => {
        const k = e.target.closest("[data-i]")?.dataset.i; if (k == null) return;
        const to = +sel.options[k].value / 1000;
        light([[from, from + bar], [to, to + bar]]);
      });
      menu.addEventListener("mouseleave", () => light([]));
      menu.addEventListener("click", e => {
        const k = e.target.closest("[data-i]")?.dataset.i; if (k == null) return;
        close(); sel.selectedIndex = +k; sel.dispatchEvent(new Event("change", { bubbles: true }));
      });
      addEventListener("keydown", esc_); document.addEventListener("mousedown", out); addEventListener("scroll", scr, true);
    }));
  }
  box.querySelector("#ap-write")?.addEventListener("click", () => writeToTraktor(async () => { S.tracks = {}; trayDraw(); await refresh({}, ""); reloadList(); }));
  box.querySelector("#ap-all")?.addEventListener("click", () => box.querySelectorAll('#approve input[data-key^="a"]:not(:disabled):not([data-more])').forEach(i => { i.checked = true; }) || showSlots());
  const sel = box.querySelector("#smp-folder");
  if (sel) {
    (S.sampleFolders && S.sampleFolders.app === S.libs?.app ? Promise.resolve(S.sampleFolders) : api("samples/folders").then(f => (S.sampleFolders = f))).then(f => {
      let last = null; try { last = localStorage.getItem("ta-sample-folder"); } catch (e) {}
      sel.innerHTML = f.folders.map(n => `<option ${n === (f.folders.includes(last) ? last : f.default) ? "selected" : ""}>${esc(n)}</option>`).join("");
      sel.title = f.root;
    }).catch(() => {});
    sel.addEventListener("change", () => { try { localStorage.setItem("ta-sample-folder", sel.value); } catch (e) {} });
    box.querySelector("#smp-open")?.addEventListener("click", e => { e.preventDefault(); e.stopPropagation();
      postJSON("/api/samples/reveal", { folder: sel.value }).catch(err => { e.target.textContent = err.message; }); });
  }
  box.querySelectorAll("[data-save]").forEach(b => b.addEventListener("click", async e => {
    e.preventDefault(); e.stopPropagation();
    const it = items.find(i => i.key === b.dataset.save), out = box.querySelector(`[data-saved="${CSS.escape(b.dataset.save)}"]`);
    b.disabled = true; out.textContent = " saving…";
    try {
      const d = await postJSON("/api/samples/save", { path: t.path, start: it.data.ms / 1000, len: it.data.len_ms / 1000, folder: sel.value || S.sampleFolders?.default || "Track Analyzer loops", bar: it.sample.bar, kind: it.sample.kind, smooth: smoothLoops() });
      out.innerHTML = ` ✓ ${d.already ? "already saved in" : "saved to"} ${esc(d.folder)} ${showBtn(d.saved, c.file_manager)}`;
      b.remove();
    } catch (err) { out.style.color = "var(--bad)"; out.textContent = ` ${err.message}`; }
    finally { b.disabled = false; }
  }));
  if (!box._revealBound) {  // Show in Finder / Explorer (once per panel: bindApprove runs again after each change)
    box._revealBound = true;
    box.addEventListener("click", e => {
      const b = e.target.closest("[data-reveal]"); if (!b) return;
      e.preventDefault(); e.stopPropagation();
      postJSON("/api/samples/reveal", { file: b.dataset.reveal }).catch(err => { b.textContent = err.message; });
    });
  }
  box.querySelector("#smooth-loops")?.addEventListener("change", async e => {
    S.smoothLoops = e.target.checked; try { localStorage.setItem("ta-smooth-loop", S.smoothLoops ? "1" : "0"); } catch (err) {}
    if (DECK.src && DECK.loop) deckLoop(DECK.loop[0], DECK.loop[1]);  // hear the change straight away
    await refresh({}, S.smoothLoops ? "Loop points smoothed" : "Exact loop points");
  });
  box.querySelector("#ap-fixall")?.addEventListener("click", e => { e.preventDefault(); box.querySelectorAll('#fixes input[data-key^="m"]:not(:disabled)').forEach(i => { i.checked = true; });  // not the moves of cues ticked for deletion
    box.querySelector("#approve")?.dispatchEvent(new Event("change")); });  // the moves, pads and slot labels follow the ticks
  box.querySelector("#ap-clear")?.addEventListener("click", () => { RENUM.delete(c.path); go(null); });
  box.querySelector("#ap-renum")?.addEventListener("click", e => {  // pressed: the pads show the new numbers; Approve ticked keeps it
    const on = !renumOn(c); RENUM.set(c.path, on);
    e.currentTarget.classList.toggle("primary", on); e.currentTarget.setAttribute("aria-pressed", on);
    box.querySelector("#approve")?.dispatchEvent(new Event("change"));
    const m = box.querySelector("#ap-msg"); if (m) m.textContent = on ? "Cues numbered in the order they play: press Approve ticked to keep it" : "Numbering left as it is";
  });
}
