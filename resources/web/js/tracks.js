// ---------- tracks ----------
// TF0 (no filter), the query's grammar and what each filter means: query.js
const TF = { ...TF0 };
try { const { _sort, ...tf } = JSON.parse(sessionStorage.getItem("ta-tf") || "{}"); Object.assign(TF, tf); if (!Array.isArray(TF.terms)) TF.terms = []; if (_sort) S.trackSort = _sort; } catch (e) {}  // a refresh keeps the Tracks filters
// the genre names a list has (a typed genre: with a whole name is that genre), kept per list
const GENRES = new WeakMap();
const queryEnv = list => { let g = GENRES.get(list); if (!g) GENRES.set(list, g = [...new Set(list.flatMap(t => [t.genre, t.genre_2, t.my_genre]).filter(Boolean))].sort()); return { genres: g, colours: COLOURS, edit: !SNAP && S.lib === "native" }; };
// A3: the finished filters in the search field (a space after them; every one when `all`) leave it and become chips or
// set their menu. Not before the list is in (its genres say what genre: means); true when one did
function takeTerms(all = false) {
  const list = S.tracks[S.lib]; if (!list) return false;
  const next = QUERY.commit(TF, queryEnv(list), all); if (next === TF) return false;
  const q = $("#q"), tail = q.value.length - (q.selectionEnd ?? q.value.length);
  Object.assign(TF, next);
  q.value = TF.q; if (document.activeElement === q) { const at = Math.max(0, TF.q.length - tail); q.setSelectionRange(at, at); }
  return true;
}
// how to write the filter being typed, under the field
function qHint() {
  const q = $("#q"), eg = document.activeElement === q ? QUERY.hint(q.value) : null; let box = $("#qhint");
  if (!eg) { if (box) box.hidden = true; return; }
  if (!box) { box = document.createElement("div"); box.id = "qhint"; box.setAttribute("role", "status"); document.body.append(box); }
  if (box.hidden || box.textContent !== eg) { box.hidden = false; box.textContent = eg; }
  const r = q.getBoundingClientRect();
  box.style.top = `${r.bottom + 4}px`; box.style.left = `${Math.max(8, Math.min(r.left, document.documentElement.clientWidth - box.offsetWidth - 8))}px`;
}
// the header's search field on Tracks (docs/UX.md L2): it filters the table. On the other tabs the palette's button is in
// its place (A1); its "Filter Tracks by" types into this field, which opens Tracks
$("#q").value = TF.q;
const qDraw = () => { if (S.page === "tracks" && $("#ttable")) S.searchTracks?.(); else goTab("tracks"); };
$("#q").addEventListener("input", e => { TF.q = e.target.value; if (!e.isComposing) takeTerms(); qHint(); qDraw(); });
$("#q").addEventListener("keydown", e => {
  if (e.key === "Escape") { e.preventDefault(); if (e.target.value) { e.target.value = ""; e.target.dispatchEvent(new Event("input")); } else e.target.blur(); }
  else if ((e.key === "Enter" || e.key === "ArrowDown") && !e.isComposing) {
    e.preventDefault();
    if (takeTerms(true)) { qHint(); qDraw(); if (e.key === "Enter") return; }  // Enter: the filter becomes a chip; again: the first row
    if (S.page !== "tracks") goTab("tracks"); else S.firstRow?.();
  }
});
// leaving the field finishes its last filter too (a moment later: a click on a chip has landed by then)
$("#q").addEventListener("blur", () => { qHint(); setTimeout(() => { if (S.page === "tracks" && document.activeElement !== $("#q") && takeTerms(true)) qDraw(); }, 300); });
addEventListener("resize", qHint);
// the open track, the filters and the sort live in the address (#tracks/<path>?q=…&sort=…), so a refresh or a bookmark
// opens them again; replaceState doesn't fire hashchange or add history. A `q` in an address this page didn't write
// itself wins over the filters kept (pageTracks). The sort: a column's id, "-" before it = downwards
const sortText = () => (S.trackSort.dir < 0 ? "-" : "") + S.trackSort.key;
function setSort(text) { const key = (text || "track").replace(/^-/, ""); if (Object.hasOwn(SORTS, key)) S.trackSort = { key, dir: text?.startsWith("-") ? -1 : 1 }; }
let ownHash = null, hashTimer = 0;
// The table scrolls inside itself and ends just above the footer, so the page doesn't scroll: its height is the window
// less where it starts (--list-top, measured, rounded up so a fraction can't push the page a pixel over), its card's border and main's bottom padding (21px), the footer and the bottom bars. Measured again
// when anything above it changes height: the header's banners, the query line, the learn bars, the selection bar.
let fitWatch = null;
const fitList = () => { const w = $("#ttable .tablewrap"); if (w && !PHONE.matches) $("#ttable").style.setProperty("--list-top", `${Math.ceil(w.getBoundingClientRect().top + scrollY)}px`); };
const hashTrack = path => {
  clearTimeout(hashTimer); hashTimer = 0;
  if (S.page !== "tracks" || !/^#tracks(?:[/?]|$)/.test(location.hash)) return;
  const q = QUERY.toText(TF), sort = sortText();
  try { history.replaceState(null, "", "#tracks" + (path ? "/" + encodeURIComponent(path) : "") + (q ? `?q=${encodeURIComponent(q)}${sort === "track" ? "" : `&sort=${sort}`}` : "")); ownHash = location.hash; } catch (e) {}
};
const hashNow = () => hashTrack(panelOpen() ? $("#drawer").dataset.path : null);
const hashSoon = () => { clearTimeout(hashTimer); hashTimer = setTimeout(hashNow, 300); };  // once typing pauses (browsers limit replaceState)
addEventListener("pagehide", () => { if (hashTimer) hashNow(); try { sessionStorage.setItem("ta-tf", JSON.stringify({ ...TF, _sort: S.trackSort })); sessionStorage.setItem("ta-scroll", JSON.stringify({ hash: location.hash, y: scrollY })); } catch (e) {} });
// the Tracks tab with only this filter set (Everything, so the counts match the Overview's)
function showTracks(filter) { Object.assign(TF, TF0, { type: "" }, filter); location.hash = "tracks"; }
document.addEventListener("click", e => { const g = e.target.closest("[data-go]"); if (g?.dataset.go) showTracks(JSON.parse(g.dataset.go)); });
// a small menu under a button: [label, what it does] rows. ↑ ↓ Home End move, Escape or Tab closes and gives the focus back
function smallMenu(opener, items) {
  if (opener.getAttribute("aria-expanded") === "true") return closeMenus();  // its button again
  closeMenus();
  const menu = document.createElement("div"); menu.className = "usemenu smallmenu"; menu._close = () => close(); menu.setAttribute("role", "menu");
  menu.innerHTML = items.map(([label, , colour], i) => `<button role="menuitem" data-i="${i}">${colour ? sw(colour) : ""}${esc(label)}</button>`).join("");
  const close = back => { menu.remove(); opener.setAttribute("aria-expanded", "false"); if (back) opener.focus(); removeEventListener("keydown", key, true); document.removeEventListener("mousedown", out); removeEventListener("scroll", scr, true); };
  const key = e => {
    if (!menu.isConnected) return;
    if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); close(true); return; }
    if (!menu.contains(e.target)) return;
    const its = [...menu.children], at = its.indexOf(e.target), to = { ArrowDown: at + 1, ArrowUp: at - 1, Home: 0, End: its.length - 1 }[e.key];
    if (to !== undefined) { e.preventDefault(); e.stopPropagation(); its[Math.max(0, Math.min(its.length - 1, to))].focus(); }
    else if (e.key === "Tab") { e.preventDefault(); close(true); }
  };
  const out = e => { if (!menu.contains(e.target) && !opener.contains(e.target)) close(); }, scr = e => { if (!menu.contains(e.target)) close(); };
  menu.addEventListener("click", e => { const b = e.target.closest("[data-i]"); if (b) { close(true); items[+b.dataset.i][1](); } });
  document.body.append(menu); hideTip();
  const r = opener.getBoundingClientRect();
  menu.style.left = `${Math.max(8, Math.min(r.left, innerWidth - menu.offsetWidth - 8))}px`;
  menu.style.top = `${r.bottom + 4 + menu.offsetHeight > innerHeight ? r.top - menu.offsetHeight - 4 : r.bottom + 4}px`;
  opener.setAttribute("aria-expanded", "true"); menu.firstChild.focus();
  addEventListener("keydown", key, true); document.addEventListener("mousedown", out); addEventListener("scroll", scr, true);
}
const SEL = new Set();
// ---------- the selection bar's actions (docs/UX.md A5) ----------
const recolouring = t => !!t.colour_set || t.colour_review?.marked === "approve";
// Give tracks a colour (null: take the recolour back). Nothing is written: they go in the changes tray
async function setColours(list, colour) {
  const there = colour ? list.filter(t => t.dj) : list, paths = there.map(t => t.path), out = list.length - there.length;
  if (!there.length) return toast(`Not in ${esc(DJ())}, so ${esc(DJ())} can't be given their colour.`);
  const before = new Map();  // what was marked before, for Undo
  for (const t of there) { const was = t.colour_set || t.colour_review?.marked || null; before.set(was, [...(before.get(was) || []), t.path]); }
  const mark = async (paths, action) => { const d = await postJSON("/api/colours/mark", { paths, action }); colourMarked(paths, action); return d; };
  const after = async () => { if (S.page === "tracks") S.redrawTracks?.(); const p = panelOpen() && $("#drawer").dataset.path; if (p && paths.includes(p)) await reopen(p); };
  try {
    const d = await mark(paths, colour); await after();
    const says = [colour ? d.set ? `${plural(d.set, "track")} to recolour ${colour}: write ${d.set === 1 ? "it" : "them"} from the bar below.` : "" : `${plural(paths.length, "track")} left as ${paths.length === 1 ? "it is" : "they are"}.`,
      d.already ? `${d.already} already ${colour}.` : "", out ? `${out} not in ${DJ()}.` : ""].filter(Boolean).join(" ");
    toast(esc(says), !colour || d.set ? [["Undo", async () => { try { for (const [was, ps] of before) await mark(ps, was); await after(); } catch (e) { toast(esc(e.message)); } }]] : []);
  } catch (e) { toast(esc(e.message)); }
}
async function copyTracks(list) {
  const text = PICKED.text(list);
  try {
    if (navigator.clipboard) await navigator.clipboard.writeText(text);
    else {  // the page opened from another computer: no clipboard there, only the old way
      const box = document.createElement("textarea"); box.value = text; box.style.cssText = "position:fixed;opacity:0"; document.body.append(box); box.select();
      const ok = document.execCommand("copy"); box.remove(); if (!ok) throw new Error("The browser didn't allow it");
    }
    toast(`Copied ${plural(list.length, "track")}.`);
  } catch (e) { toast(`Couldn't copy: ${esc(e.message)}`); }
}
function saveCsv(list) {
  const d = new Date(), a = document.createElement("a"), url = URL.createObjectURL(new Blob([PICKED.csv(list)], { type: "text/csv;charset=utf-8" }));
  a.href = url; a.download = `tracks-${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}.csv`;
  document.body.append(a); a.click(); a.remove(); setTimeout(() => URL.revokeObjectURL(url), 10000);
  toast(`${plural(list.length, "track")} saved as ${esc(a.download)}.`);
}
// Give each track the colour suggested for it (`recolour`: those that sound like another colour than yours). Nothing is
// written: they go in the changes tray. → { says, undo }, undo null when nothing changed
async function takeColours(list, recolour) {
  const groups = new Map();  // what's marked → the tracks
  for (const t of list) { const c = recolour ? CHECKS.differs(t) && "approve" : suggestedColour(t); if (c) groups.set(c, [...(groups.get(c) || []), t.path]); }
  const done = [], mark = async (paths, action) => { await postJSON("/api/colours/mark", { paths, action }); colourMarked(paths, action); };
  const after = async () => { SETUP = null; refreshSetupNote(); if (S.page === "tracks") S.redrawTracks?.(); const p = panelOpen() && $("#drawer").dataset.path; if (p && done.includes(p)) await reopen(p); };
  let failed = "";
  try { for (const [c, paths] of groups) { await mark(paths, c); done.push(...paths); } } catch (e) { failed = forPage(e.message); }
  await after();
  const its = done.length === 1 ? "its" : "their", them = done.length === 1 ? "it" : "them";
  return { says: [done.length ? `${plural(done.length, "track")} to get ${its} ${recolour ? "new" : "suggested"} colour${done.length === 1 ? "" : "s"}: write ${them} from the bar below.` : failed ? "" : "No colours to accept.", failed].filter(Boolean).join(" "),
    undo: done.length ? async () => { await mark(done, null); await after(); } : null };
}
const undoButton = undo => undo ? [["Undo", async () => { try { await undo(); } catch (e) { toast(esc(e.message)); } }]] : [];
// Give each track its genre as the table shows it, in the DJ app. Nothing is written: they go in the changes tray (sync
// step genre_picks, which leaves the files' tags as they are)
async function takeGenres(list) {
  const paths = list.filter(t => t.dj && (t.my_genre || t.genre) && !t.genre_set).map(t => t.path), out = list.filter(t => !t.dj).length;
  if (!paths.length) return toast(out ? `Not in ${esc(DJ())}, so ${esc(DJ())} can't be given their genre.` : "No genres to accept.");
  const mark = async (ps, on) => { const d = await postJSON("/api/genres/mark", { paths: ps, on }); await S.reloadTracks?.(); trayDraw(); return d; };
  try {
    const d = await mark(paths, true), them = d.marked === 1 ? "it" : "them";
    const says = [d.marked ? `${plural(d.marked, "track")} to get ${d.marked === 1 ? "its" : "their"} genre in ${DJ()}: write ${them} from the bar below. Your files' tags stay as they are.` : "No genres to accept.",
      out ? `${out} not in ${DJ()}.` : ""].filter(Boolean).join(" ");
    toast(esc(says), d.marked ? [["Undo", async () => { try { await mark(paths, false); } catch (e) { toast(esc(e.message)); } }]] : []);
  } catch (e) { toast(esc(e.message)); }
}
async function acceptSuggested(list, what) {
  if (CUERUN) return;
  if (what === "genres") return takeGenres(list);
  if (what === "cues") return approveSuggested(list);
  const c = await takeColours(list, what === "recolour");
  if (what === "both") await approveSuggested(list, c); else toast(esc(c.says), undoButton(c.undo));
}
// Approve the new cues suggested on each track (PICKED.cues), one after the other: they go in the changes tray. A track that
// hasn't been listened to for phrases is, first. `colours`:
// takeColours' answer, said and undone with them
let CUERUN = null;  // { at, of, stop } while it runs
async function approveSuggested(list, colours) {
  if (CUERUN) return;
  const todo = list.filter(t => t.own_cues != null && !t.cues_approved), had = list.filter(t => t.cues_approved).length, done = [];
  let cues = 0, none = 0, deaf = 0, noGrid = list.length - todo.length - had, failed = null, note = null;
  const run = CUERUN = { at: 0, of: todo.length, stop: false }, show = () => { if (S.page === "tracks") S.redrawSelbar?.(); };
  try {
    for (const t of todo) {
      if (run.stop) break;
      run.at++; show();
      let c = await api("cues", { path: t.path });
      if (c.need === "listen") {
        run.listen = true; show();
        try { await postJSON("/api/cues/rescan", { path: t.path }); c = await api("cues", { path: t.path }); }
        catch (e) { deaf++; note = e.message; continue; }
        finally { run.listen = false; }
      }
      const add = PICKED.cues(c);
      if (c.note) note = c.note;
      if (!add.length) { none++; continue; }
      const d = await postJSON("/api/cues/approve", { path: t.path, plan: { add, move: [], remove: [] } });
      done.push(t.path); cues += add.length;
      cuesNow(t.path, { add: add.length, move: 0, remove: 0 }, d);
    }
  } catch (e) { failed = e.message; }
  CUERUN = null;
  const after = async () => { trayDraw(); if (S.page === "tracks") S.redrawTracks?.(); const p = panelOpen() && $("#drawer").dataset.path; if (p && done.includes(p)) await reopen(p, true); };
  await after();
  const says = [colours?.says, done.length ? `Approved ${plural(cues, "new cue")} on ${plural(done.length, "track")}: write them from the bar below.` : colours ? "No new cues to approve." : "Nothing new to approve.",
    none && done.length ? `${none} had nothing to add.` : "", deaf ? `${deaf} couldn't be listened to.` : "", had ? `${had} already had cues approved.` : "", noGrid ? `${noGrid} without a beat grid in ${DJ()}.` : "",
    !done.length && note ? forPage(note) : "", run.stop ? "Stopped." : "", failed ? forPage(failed) : ""].filter(Boolean).join(" ");
  toast(esc(says), undoButton(done.length || colours?.undo ? async () => {
    try { await colours?.undo?.(); for (const p of done) cuesNow(p, null, await postJSON("/api/cues/approve", { path: p, plan: {} })); }
    finally { await after(); }
  } : null));
}
function cuesNow(path, approved, d) {  // a track's approved cues and corrections changed: the cached lists say so too
  for (const l of Object.values(S.tracks)) for (const x of l) if (x.path === path) {
    if (approved) x.cues_approved = approved; else delete x.cues_approved;
    delete x.cues_wait;
    if ("corrections" in d) { if (d.corrections) x.corrections = d.corrections; else delete x.corrections; }
  }
}
const UNBIASED_TIP = "Judged without knowing your colour (from training's cross-validation), so a colour you set by mistake doesn't pull it your way";
const colourPos = t => t.traktor_color ? COLOURS.indexOf(t.traktor_color) + 1 : t.color_position ?? 99;
const SORTS = {
  track: t => `${t.artist || ""} ${t.title || t.filename}`.toLowerCase(), bpm: t => t.mix_bpm ?? 1e9, key: t => keyRank(t.mix_camelot),  // round the wheel from the notation's 1 (query.js)
  genre: t => (t.my_genre || t.genre || "~").toLowerCase(), colour: colourPos, cues: t => -((t.corrections || 0) * 100 + (t.own_cues || 0)), hype: t => -(t.hype ?? -1), lufs: t => -(t.lufs ?? -99), length: t => t.duration_sec ?? 0,
};
// ---- the Tracks table's columns: right-click the header row to show / hide them, drag a header to move it ----
const dj = (t, k) => t.dj?.[k];
const txtSort = v => (v ?? "").toString().toLowerCase() || "\uffff";  // A to Z, empty last
const hiSort = v => -(v ?? -1e15);  // highest (or newest) first, empty last
const dateSort = v => hiSort(v ? Date.parse(v) : null);
const djText = k => ({ sort: t => txtSort(dj(t, k)), cell: t => dj(t, k) ? `<span class="clip" data-tip="${esc(dj(t, k))}">${esc(dj(t, k))}</span>` : "" });
const djNum = (k, f = v => fmt(v)) => ({ r: 1, hi: 1, sort: t => hiSort(dj(t, k)), cell: t => dj(t, k) != null ? f(dj(t, k)) : "" });
const djDate = k => ({ hi: 1, sort: t => dateSort(dj(t, k)), cell: t => `<span class="nowrap">${esc(dj(t, k) || "")}</span>` });
const isRb = () => DJ() === "Rekordbox";
// id: {h: header (text or function), sort: key for SORTS, hi: the sort puts the highest first, r: right-aligned, cell, apps: only for these DJ apps, group}
const TCOLS = {
  colour: { h: "Colour", sort: SORTS.colour, cell: t => `${colour(colourOf(t), !t.traktor_color)}${t.colour_guess ? guessMark() : ""}${t.colour_set ? ` <span class="chip warn nowrap" data-tip="The colour you picked: not in ${DJ()} until you write it, from the bar at the bottom">→&nbsp;${sw(t.colour_set)}${esc(t.colour_set)}</span>` : ""}${t.held_colour ? lock("Colour") : ""}` },
  track: { h: "Track", fixed: 1, sort: SORTS.track, cell: t => `${trackName(t, COMPACT())}${t.names_from_dj ? ` <span class="chip" data-tip="The file has no ${t.names_from_dj.join(" or ")} tag: this is ${DJ()}'s. ${SIMPLE() ? "The changes tray at the bottom of the page" : "The button at the top"} writes it into the file.">${DJ()}'s name</span>` : ""}${t.type === "track" && !t.own_cues ? ` <span class="chip" data-tip="${t.own_cues === 0 ? `No cue points or loops set in ${DJ()}` : `Not in ${DJ()}'s collection (or no beat grid)`}">no cues</span>` : ""}` },
  bpm: { h: "BPM", r: 1, sort: SORTS.bpm, td: t => t.source_bpm ? `data-tip="own tempo ${Math.round(t.source_bpm)} BPM"` : "", cell: t => fmt(t.mix_bpm) },
  key: { h: "Key", sort: SORTS.key, td: t => t.traktor_camelot && t.camelot && t.traktor_camelot !== t.camelot ? `data-tip="${DJ()} ${esc(keyName(t.traktor_camelot))}, ours ${esc(keyName(t.camelot))}"` : "",
    cell: t => `${esc(keyName(t.mix_camelot) || "–")}${t.traktor_camelot && t.camelot && t.traktor_camelot !== t.camelot ? ` <span class="dim small">(${esc(keyName(t.camelot))})</span>` : ""}${t.key_set ? ` <span class="chip" data-tip="Goes into ${DJ()} at the next write (the bar at the bottom): ${esc(keyName(t.key_pick))}">to write</span>` : ""}` },
  genre: { h: "Genre", sort: SORTS.genre, td: t => COMPACT() && t.genre_2 ? `data-tip="2nd genre: ${esc(t.genre_2)}"` : "", cell: t => `${esc(t.my_genre || t.genre || "–")}${t.held_genre ? lock("Genre") : ""}${t.genre_set ? ` <span class="chip" data-tip="Goes into ${DJ()} at the next write (the bar at the bottom): ${esc(t.genre_set)}">to write</span>` : ""}${t.genre_2 ? `<div class="dim small">${esc(t.genre_2)}</div>` : ""}${t.error && !t.error.startsWith("tags:") ? `<div class="chip bad" data-tip="${esc(t.error)}">error</div>` : ""}` },
  hype: { h: "Hype", r: 1, hi: 1, sort: SORTS.hype, cell: t => hypeBadge(t.hype) },
  cues: { h: "Cues", r: 1, hi: 1, sort: SORTS.cues, td: t => `data-tip="${t.own_cues ? `${t.own_cues} cue${t.own_cues > 1 ? "s" : ""} set in ${DJ()}` : `no cues set in ${DJ()}`}${t.corrections ? ` · ${t.corrections} proposed correction${t.corrections > 1 ? "s" : ""}` : ""}${t.cues_approved ? ` · approved, not written yet: ${approvedText(t.cues_approved, true)}` : ""}"`,
    cell: t => `${t.own_cues ?? "–"}${t.corrections ? ` <span class="chip warn">${t.corrections} fix${t.corrections > 1 ? "es" : ""}</span>` : ""}${t.cues_approved ? ` <span class="chip good">${approvedText(t.cues_approved)}</span>` : ""}${S.fixesPending && t.own_cues ? ` <span class="dim small">counting…</span>` : ""}${t.grid_off != null ? ` <span class="chip warn" data-tip="${DJ()}'s beat grid is ${Math.abs(t.grid_off).toFixed(0)} ms ${t.grid_off > 0 ? "before" : "after"} the kicks: see Beat grid in the track's panel">grid ${t.grid_off > 0 ? "+" : ""}${t.grid_off.toFixed(0)} ms</span>` : t.grid_approved != null ? ` <span class="chip good" data-tip="Grid fix approved, not written yet">grid fix approved</span>` : t.grid_drift ? ` <span class="chip warn" data-tip="The kick drifts against the grid along the track: the BPM looks off">BPM drifts</span>` : ""}` },
  lufs: { h: "LUFS", r: 1, hi: 1, sort: SORTS.lufs, cell: t => fmt(t.lufs, 1) },
  length: { h: "Length", r: 1, sort: SORTS.length, cell: t => mmss(t.duration_sec) },
  // this app's own extras
  lra: { h: "Loudness range", group: "app", r: 1, hi: 1, sort: t => hiSort(t.loudness_range), cell: t => fmt(t.loudness_range, 1) },
  file: { h: "File", group: "app", sort: t => txtSort(t.filename), cell: t => `<span class="clip" data-tip="${esc(t.path)}">${esc(t.filename || "")}</span>` },
  folder: { h: "Folder", group: "app", sort: t => txtSort(t.folder), cell: t => `<span class="clip" data-tip="${esc(t.folder || "")}">${esc(t.folder || "")}</span>` },
  format: { h: "File type", group: "app", sort: t => txtSort(ext(t)), cell: t => esc(ext(t)) },
  // the DJ app's own fields (only those the chosen app has)
  dj_album: { h: () => isRb() ? "Album" : "Release", ...djText("album") },
  dj_track_no: { h: "Track #", ...djNum("track_no") },
  dj_genre: { h: () => `Genre in ${DJ()}`, ...djText("genre") },
  dj_label: { h: "Label", ...djText("label") },
  dj_remixer: { h: "Remixer", ...djText("remixer") },
  dj_producer: { h: () => isRb() ? "Composer" : "Producer", ...djText("producer") },
  dj_org_artist: { h: "Original artist", apps: ["Rekordbox"], ...djText("org_artist") },
  dj_lyricist: { h: "Lyricist", apps: ["Rekordbox"], ...djText("lyricist") },
  dj_mix: { h: () => isRb() ? "Mix name" : "Mix", ...djText("mix") },
  dj_catalog: { h: "Catalog no.", apps: ["Traktor"], ...djText("catalog") },
  dj_comment: { h: () => isRb() ? "Comments" : "Comment", ...djText("comment") },
  dj_comment2: { h: "Comment 2", apps: ["Traktor"], ...djText("comment2") },
  dj_rating: { h: "Rating", ...djNum("rating", v => `<span class="stars" data-tip="${v} of 5">${"★".repeat(v)}</span>`), r: 0 },
  dj_plays: { h: "Plays", ...djNum("plays") },
  dj_last_played: { h: "Last played", apps: ["Traktor", "Rekordbox"], ...djDate("last_played") },
  dj_added: { h: "Date added", ...djDate("added") },
  dj_released: { h: "Released", ...djDate("released") },
  dj_bitrate: { h: "Bitrate", ...djNum("bitrate", v => `${fmt(v)} kbps`) },
  dj_sample_rate: { h: "Sample rate", apps: ["Rekordbox"], ...djNum("sample_rate", v => `${fmt(v / 1000, 1)} kHz`) },
  dj_size: { h: "Size", ...djNum("size_mb", v => `${fmt(v, 1)} MB`) },
};
const ext = t => (t.filename || t.path || "").match(/\.([^./\\]+)$/)?.[1]?.toUpperCase() || "";
const colHead = c => typeof c.h === "function" ? c.h() : c.h;
const TCOLS_DEFAULT = ["colour", "track", "bpm", "key", "genre", "hype", "cues", "lufs", "length"];
// a phone's cards (docs/UX.md B6) show these, whatever columns are picked: colour edge and name, title, artist, BPM · key · hype
const CARD_COLS = ["colour", "track", "bpm", "key", "hype"];
for (const [id, c] of Object.entries(TCOLS)) SORTS[id] ??= c.sort;
// a table whose columns you pick (right-click the headers), move (drag a header) and sort (click one).
// spec: cols (id → column as in TCOLS), def: the usual columns, store: localStorage key, sortKey: where in S the sort lives,
// groups: [group, menu heading] in menu order (a column's group: its own, else "dj" for dj_…, else "main")
const TSPEC = { cols: TCOLS, def: TCOLS_DEFAULT, store: "ta-cols", sortKey: "trackSort",
  groups: [["main", "Columns <span class=\"dim\">· drag a header to move it</span>"], ["dj", () => `From ${esc(DJ())}`], ["app", "From this app"]] };
const colOffered = (spec, id) => { const c = spec.cols[id]; return !!c && (!c.apps || c.apps.includes(DJ())); };
const colGroup = (c, id) => c.group || (id.startsWith("dj_") ? "dj" : "main");
function shownCols(spec = TSPEC) {  // the columns you picked, in your order (remembered in this browser); fixed ones always
  let ids = null;
  try { ids = JSON.parse(localStorage.getItem(spec.store)); } catch (e) {}
  ids = (Array.isArray(ids) ? ids : spec.def).filter(id => colOffered(spec, id));
  const fixed = Object.keys(spec.cols).filter(id => spec.cols[id].fixed && !ids.includes(id));
  return [...fixed, ...ids];
}
function saveCols(spec, ids) { try { localStorage.setItem(spec.store, JSON.stringify(ids)); } catch (e) {} }
// whether a sort runs upwards (▲): a column that puts its highest first does when it's turned round
const sortUp = (spec, s) => (s.dir > 0) !== !!spec.cols[s.key]?.hi;
// the header cells of the columns shown, marked with the sort
// a phone's card table: its heads are a row of sort buttons (no drag, no column menu); 
const cardHeads = (spec, cols) => { const s = S[spec.sortKey] || {}; return `<th class="lab" aria-hidden="true">Sort</th>${cols.map(id => `<th><button data-k="${id}" class="${s.key === id ? "on" : ""}" aria-pressed="${s.key === id}">${esc(colHead(spec.cols[id]))}${s.key === id ? (sortUp(spec, s) ? " ▲" : " ▼") : ""}</button></th>`).join("")}`; };
// a row's colour edge (docs/UX.md L4), where its Colour column says the name too
const rowEdge = c => COLOURS.includes(c) ? ` style="--edge:var(--c-${c.toLowerCase()})"` : "";
const colHeads = (spec, cols) => { const s = S[spec.sortKey] || {}; return cols.map(id => { const c = spec.cols[id];
  return `<th class="sort ${c.r ? "r" : ""} ${s.key === id ? (sortUp(spec, s) ? "asc" : "desc") : ""}" ${s.key === id ? `aria-sort="${sortUp(spec, s) ? "ascending" : "descending"}" ` : ""}data-k="${id}" draggable="true" data-tip="Click to sort · right-click to pick columns · drag to move"><span role="button" tabindex="0" data-k="${id}">${esc(colHead(c))}</span></th>`; }).join(""); };
// rows sorted by the spec's sort (none set: as they came)
function colSort(spec, rows) {
  const { key, dir } = S[spec.sortKey] || {}, f = spec.cols[key]?.sort; if (!f) return rows;
  return rows.sort((a, b) => { const x = f(a), y = f(b); return (x < y ? -1 : x > y ? 1 : 0) * dir; });
}
// a header row: click (or Enter, Space) sorts, right-click picks columns, drag moves one
function wireColHead(th, spec, redraw) {
  th.onclick = e => { const k = e.target.dataset?.k; if (!k) return; const s = S[spec.sortKey] || {}; S[spec.sortKey] = { key: k, dir: s.key === k ? -s.dir : 1 }; redraw();
    if (e.target.tagName === "BUTTON") document.querySelector(`thead button[data-k="${k}"]`)?.focus(); };  // a card table's sort button keeps the focus
  // by key the head keeps the focus through the redraw (by mouse not: Space is the panel's play again). The Colours tab has two tables
  th.onkeydown = e => {
    if ((e.key !== "Enter" && e.key !== " ") || !e.target.matches("th [role=button]")) return;
    e.preventDefault(); e.stopPropagation();
    const at = [...document.querySelectorAll("#main thead")].indexOf(th), k = e.target.dataset.k; e.target.click();
    document.querySelectorAll("#main thead")[at]?.querySelector(`th [role=button][data-k="${k}"]`)?.focus({ preventScroll: true });
  };
  th.oncontextmenu = e => { e.preventDefault(); colMenu(e.clientX, e.clientY, redraw, spec); };
  th.ondragstart = e => { const k = e.target.dataset?.k; if (!k) return; e.dataTransfer.setData("text/plain", k); e.dataTransfer.effectAllowed = "move"; };
  th.ondragover = e => { if (e.target.closest("th[data-k]")) { e.preventDefault(); th.querySelectorAll(".dropat").forEach(x => x.classList.remove("dropat")); e.target.closest("th").classList.add("dropat"); } };
  th.ondragleave = e => e.target.closest?.("th")?.classList.remove("dropat");
  th.ondrop = e => {  // the dragged column goes before the one it's dropped on (after it when dragged rightwards)
    e.preventDefault(); const from = e.dataTransfer.getData("text/plain"), to = e.target.closest("th[data-k]")?.dataset.k;
    if (!from || !to || from === to || !spec.cols[from]) { redraw(); return; }
    const cols = shownCols(spec), ids = cols.filter(x => x !== from); ids.splice(ids.indexOf(to) + (cols.indexOf(from) < cols.indexOf(to) ? 1 : 0), 0, from);
    saveCols(spec, ids); redraw();
  };
}
// the right-click menu: tick a column to show it; Reset brings back the usual ones
// opener: the button that opened it (the Columns button, docs/UX.md A9): it takes the focus in, ↑ ↓ move, Escape
// closes and gives the focus back
function colMenu(x, y, redraw, spec = TSPEC, opener = null) {
  if (opener?.getAttribute("aria-expanded") === "true") return closeMenus();  // its button again
  closeMenus();
  const menu = document.createElement("div"); menu.className = "usemenu colmenu"; menu._close = () => close(); menu.setAttribute("role", "dialog"); menu.setAttribute("aria-label", "Columns");
  const close = back => { menu.remove(); opener?.setAttribute("aria-expanded", "false"); if (back) opener?.focus(); removeEventListener("keydown", key, true); document.removeEventListener("mousedown", out); removeEventListener("scroll", scr, true); };
  const key = e => {
    if (!menu.isConnected) return;
    if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); close(true); return; }
    if (!menu.contains(e.target)) return;
    const its = [...menu.querySelectorAll("input:not(:disabled), button")], at = its.indexOf(e.target);
    const to = { ArrowDown: at + 1, ArrowUp: at - 1, Home: 0, End: its.length - 1 }[e.key];
    if (to !== undefined) { e.preventDefault(); e.stopPropagation(); its[Math.max(0, Math.min(its.length - 1, to))].focus(); }
    else if (e.key === "Tab") close(true);
  };
  const out = e => { if (!menu.contains(e.target) && !opener?.contains(e.target)) close(); };
  const scr = e => { if (!menu.contains(e.target)) close(); };
  const fill = () => {
    const on = shownCols(spec), C = spec.cols, item = id => `<label class="${C[id].fixed ? "dim" : ""}"><input type="checkbox" data-col="${id}" ${on.includes(id) ? "checked" : ""} ${C[id].fixed ? "disabled" : ""}> ${esc(colHead(C[id]))}</label>`;
    const ids = Object.keys(C).filter(id => colOffered(spec, id));
    menu.innerHTML = spec.groups.map(([g, title]) => { const its = ids.filter(id => colGroup(C[id], id) === g);
      return its.length ? `<div class="hd">${typeof title === "function" ? title() : title}</div>${its.map(item).join("")}` : ""; }).join("")
      + `<div class="sep"></div><button data-reset>Reset to the usual columns</button>`;
  };
  fill();
  menu.addEventListener("change", e => {
    const id = e.target.dataset.col; if (!id) return;
    const on = shownCols(spec).filter(x => x !== id);
    saveCols(spec, e.target.checked ? [...on, id] : on); redraw();
  });
  menu.addEventListener("click", e => { if (e.target.closest("[data-reset]")) { try { localStorage.removeItem(spec.store); } catch (e) {} redraw(); fill(); menu.querySelector("[data-reset]").focus(); } });
  document.body.append(menu);
  menu.style.left = `${Math.max(8, Math.min(x, innerWidth - menu.offsetWidth - 8))}px`;
  menu.style.top = `${Math.max(8, Math.min(y, innerHeight - menu.offsetHeight - 8))}px`;
  if (opener) { opener.setAttribute("aria-expanded", "true"); menu.querySelector("input:not(:disabled)")?.focus(); }
  addEventListener("keydown", key, true); document.addEventListener("mousedown", out); addEventListener("scroll", scr, true);
}
// the Tracks tab's columns for another table whose rows carry a path: each row's track from the Tracks list (row.tr)
// fills them, blank until that list has loaded. skip: the ids the table has columns of its own for
function trackCols(skip) {
  const out = {};
  for (const [id, c] of Object.entries(TCOLS)) if (!skip.includes(id))
    out[id] = { ...c, fixed: 0, group: c.group || (id.startsWith("dj_") ? "dj" : "tracks"),
      sort: r => c.sort(r.tr || {}), cell: r => r.tr ? c.cell(r.tr) : "", td: c.td && (r => r.tr ? c.td(r.tr) : "") };
  return out;
}
const TRACKS_GROUPS = [["tracks", "From the Tracks tab"], ["dj", () => `From ${esc(DJ())}`], ["app", "From this app"]];
// gives each row its track (row.tr): at once when the Tracks list is in, else when it comes, then() redraws. A failed list leaves those columns blank
function joinTracks(rows, then) {
  const put = list => { const by = new Map(list.map(t => [t.path, t])); for (const r of rows) r.tr = by.get(r.path); };
  if (S.tracks[S.lib]) { put(S.tracks[S.lib]); return; }
  getTracks().then(list => { put(list); then(); }, () => {});
}
// a table with picked columns: lead / tail are fixed columns as in table() (a tick box, buttons). cards: on a phone,
// cards of these columns instead (CARD_COLS' layout: colour, track, bpm, key, hype). edge(row) = its colour's name, for the row's colour edge
function colTable(spec, rows, { rowAttr, lead = [], tail = [], cards = null, edge = null } = {}) {
  const card = !!cards && PHONE.matches, cols = card ? cards : shownCols(spec), C = spec.cols, fx = c => `<th class="${c.r ? "r" : ""}">${c.raw ? c.h : esc(c.h)}</th>`;
  return `<div class="tablewrap${card ? " tcards" : ""}"><table><thead><tr>${lead.map(fx).join("")}${card ? cardHeads(spec, cols) : colHeads(spec, cols)}${tail.map(fx).join("")}</tr></thead>
    <tbody>${rows.map((r, i) => `<tr ${rowAttr ? rowAttr(r, i) : ""}${edge && cols.includes("colour") ? rowEdge(edge(r)) : ""}>${lead.map(c => `<td class="${c.r ? "r num" : ""}">${c.f(r)}</td>`).join("")}${cols.map(id => {
      const c = C[id]; return `<td class="${c.r ? "r num" : ""}" data-c="${id}" ${c.td ? c.td(r) : ""}>${c.cell(r)}</td>`; }).join("")}${tail.map(c => `<td class="${c.r ? "r num" : ""}">${c.f(r)}</td>`).join("")}</tr>`).join("")}</tbody></table></div>`;
}
// a tempo view shown that was scanned before tracks were added to the normal library: they're not in this list
function viewBehind() {
  const n = S.viewMissing?.[S.lib];
  if (!n || S.lib === "native") return "";
  const label = S.libs?.libraries.find(l => l.id === S.lib)?.label || "This tempo view";
  return `<div class="selbar"><span><b>${esc(label)} is missing ${plural(n, "track")} from your normal library</b>
    (added since the view was scanned), so this list, its counts and sorts leave them out.</span>
    <span style="display:flex;gap:8px;flex-wrap:wrap;margin-left:auto"><button data-native>Show the normal library</button>${toSetup("Scan them: Setup, Tempo view step", "tempo")}</span></div>`;
}
document.addEventListener("click", e => { if (e.target.closest("[data-native]")) setLib("native"); });
async function pageTracks(main, open) {
  const me = S.routeId;
  let all = await getTracks();
  if (me !== S.routeId) return;  // a newer page or library was picked meanwhile
  // an address with a query in it (a bookmark, Back, a reload) wins over the filters kept; the one this page wrote is TF's
  const hq = location.hash === ownHash ? null : S.hashQuery;
  if (hq?.has("q")) { Object.assign(TF, QUERY.fromText(hq.get("q"), queryEnv(all))); setSort(hq.get("sort")); }
  S.hashQuery = null; takeTerms();
  // a filter kept from before (a refresh, the Overview, another library) stays in its menu even when no track has it now
  const genres = [...new Set([TF.genre, ...queryEnv(all).genres].filter(Boolean))].sort();
  const nNames = all.filter(t => t.names_from_dj).length;  // names shown from the DJ app: the files' tags have none
  // Simple: mixes-with-it, type, held and cues fold behind "More filters", which counts the ones in use; Full: all in the row
  const simple = SIMPLE();
  main.innerHTML = `
    <div class="page-head"><div><h2>Tracks</h2><div class="muted" id="tcount"></div><div class="small" id="t-why" hidden></div></div><div class="spacer"></div>
      ${!SNAP && !simple && nNames ? `<button id="t-names" data-tip="${nNames} files have no artist or title tags, so this table shows ${DJ()}'s names for them. Writes those names into the files' empty tags (shows what changes first)">Write ${DJ()}'s names into ${nNames} files…</button>` : ""}${!SNAP && !simple ? `<button id="t-grids" data-tip="Move every approved beat grid (and its cues) in ${DJ()} (shows what changes first)">Write grid fixes to ${DJ()}…</button><button id="t-write" data-tip="Write every approved track's cues into ${DJ()} (shows what changes first)">Write approved cues to ${DJ()}…</button>` : ""}<button id="f-open" class="phone-only" aria-haspopup="dialog">Filters</button></div>
    <div class="filters" id="tfilters">
      <select id="f-genre" aria-label="Genre"><option value="">All genres</option>${genres.map(g => `<option ${g === TF.genre ? "selected" : ""}>${esc(g)}</option>`).join("")}</select>
      <select id="f-colour" aria-label="Colour"><option value="">All colours</option>${[...COLOURS, ...(TF.colour && !COLOURS.includes(TF.colour) ? [TF.colour] : [])].map(c => `<option ${c === TF.colour ? "selected" : ""}>${c}</option>`).join("")}</select>
      <label class="inline">BPM <input type="number" id="f-bmin" aria-label="Lowest BPM" placeholder="min" value="${esc(TF.bpmMin)}"> – <input type="number" id="f-bmax" aria-label="Highest BPM" placeholder="max" value="${esc(TF.bpmMax)}"></label>
      <label class="inline">Key <input type="text" id="f-key" placeholder="${keyName("8A")}" style="width:56px" value="${esc(keyName(TF.key))}" data-tip="A key in any notation: ${["8A", "1m", "Am"].join(", ")}"></label>
      <span id="f-more-box" style="display:${!simple || FOLDS.has("tracks-filters") ? "contents" : "none"}">
      <label class="inline"><input type="checkbox" id="f-harm" ${TF.harmonic ? "checked" : ""}> mixes with it</label>
      <select id="f-type" aria-label="What to show"><option value="track">Tracks</option><option value="dj_mix">Mixes</option><option value="">Everything</option></select>
      <select id="f-held" aria-label="Held or not"><option value="">Held or not</option><option value="genre">Genre held</option><option value="colour">Colour held</option><option value="any">Anything held</option><option value="none">Nothing held</option></select>
      <select id="f-cues" aria-label="Cues and grids"><option value="">All tracks</option><optgroup label="Corrections"><option value="todo">Anything to decide: key, cues, colour or beat grid</option></optgroup><optgroup label="Cues"><option value="some">Has cues in ${DJ()}</option><option value="none">No cues in ${DJ()}</option><option value="fixes">Corrections proposed for its cues</option><option value="approved">Cues approved, not written to ${DJ()} yet</option></optgroup><optgroup label="Beat grid"><option value="grid">Grid off the kicks or drifting</option><option value="grid_ok">Grid fix approved, not written to ${DJ()} yet</option></optgroup><optgroup label="Key"><option value="key">Key unsure: ours and ${DJ()}'s don't agree</option></optgroup><optgroup label="Colour"><option value="suggested">No colour in ${DJ()} yet, one suggested</option><option value="guess">Colour guessed by the app, not checked yet</option><option value="differs">Sounds like another colour than yours</option></optgroup></select>
      </span>${simple ? `<button id="f-more"></button>` : ""}
      <button id="f-cols" aria-haspopup="true" aria-expanded="false" style="margin-left:auto" data-tip="Pick the table's columns (or right-click its head). Comfortable or compact rows: View at the top">Columns</button>
    </div>
    <div class="tquery" id="tquery" hidden></div>
    ${viewBehind()}
    <div id="t-learn"></div>
    <div id="selbar"></div>
    <div class="card" style="padding:0"><div id="ttable"></div></div>`;
  fitWatch?.disconnect(); fitWatch = new ResizeObserver(fitList);
  [$("header"), ...main.children].forEach(el => { if (!el.contains($("#ttable"))) fitWatch.observe(el); });
  retrainBars($("#t-learn"), ["cues", "colours"], {}, LEARN_BOX_AT);  // fewer: the Setup tab's dot (docs/UX.md B5)
  $("#t-write")?.addEventListener("click", () => writeToTraktor(() => S.reloadTracks()));
  $("#t-grids")?.addEventListener("click", () => writeGrids(() => S.reloadTracks()));
  $("#t-names")?.addEventListener("click", () => writeDialog("names", {}, () => S.reloadTracks()));
  $("#f-type").value = TF.type; $("#f-held").value = TF.held; $("#f-cues").value = TF.cues;
  // typing redraws once per frame, with the latest value: keys typed faster than the table draws don't queue up
  let drawPending = false;
  const drawSoon = () => { if (!drawPending) { drawPending = true; requestAnimationFrame(() => { drawPending = false; if ($("#ttable")) draw(); }); } };
  const bind = (id, key, ev = "input", get = el => el.value) => { $(id).addEventListener(ev, e => { TF[key] = get(e.target); ev === "input" ? drawSoon() : draw(); }); };
  S.searchTracks = drawSoon;  // the header's field (core.js L2) types into TF.q
  $("#f-cols").addEventListener("click", e => { const r = e.currentTarget.getBoundingClientRect(); colMenu(r.left, r.bottom + 4, draw, TSPEC, e.currentTarget); });
  bind("#f-genre", "genre", "change", el => { TF.genreTop = false; return el.value; }); bind("#f-colour", "colour", "change"); bind("#f-bmin", "bpmMin");
  bind("#f-bmax", "bpmMax"); bind("#f-key", "key", "input", el => keyCode(el.value) || el.value);  // kept as the Camelot code once it's one
  bind("#f-harm", "harmonic", "change", el => el.checked); bind("#f-type", "type", "change"); bind("#f-held", "held", "change"); bind("#f-cues", "cues", "change");
  const moreOn = () => [TF.harmonic, TF.type !== TF0.type, TF.held, TF.cues].filter(Boolean).length;
  const moreLabel = () => { const b = $("#f-more"), open = FOLDS.has("tracks-filters"); if (!b) return;
    b.textContent = open ? "Fewer filters" : `More filters${moreOn() ? ` (${moreOn()} on)` : ""}`; b.setAttribute("aria-expanded", open); };
  $("#f-more")?.addEventListener("click", () => {
    const open = !FOLDS.has("tracks-filters");
    if (open) FOLDS.add("tracks-filters"); else FOLDS.delete("tracks-filters");
    $("#f-more-box").style.display = open ? "contents" : "none"; moreLabel();
  });
  $("#f-more-box").addEventListener("change", moreLabel);
  moreLabel();
  // the menus list only what the other filters leave tracks for (and the choice in use, so it can be seen), each with how
  // many tracks it would show. The page draws them (pickmenu.js) from these hidden selects
  const MENUS = ["genre", "colour", "type", "held", "cues"], menuAll = {};
  for (const k of MENUS) { const el = $("#f-" + k); menuAll[k] = el.cloneNode(true); menuAll[k].querySelectorAll("[selected]").forEach(o => o.removeAttribute("selected")); pickMenu(el); }
  const fillMenus = counts => {
    menuAll.genre.innerHTML = `<option value="">All genres</option>${queryEnv(all).genres.map(g => `<option value="${esc(g)}">${esc(g)}</option>`).join("")}`;
    for (const k of MENUS) {
      const el = $("#f-" + k), m = menuAll[k].cloneNode(true);
      for (const o of [...m.options]) {
        if (!o.value) continue;
        const n = counts[k][o.value] || 0;
        if (!n && o.value !== TF[k]) { o.remove(); continue; }
        o.dataset.n = n; if (k === "colour") o.dataset.sw = o.value;
      }
      m.querySelectorAll("optgroup:empty").forEach(g => g.remove());
      if (TF[k] && ![...m.options].some(o => o.value === TF[k])) m.add(new Option(TF[k]));
      if (el.innerHTML !== m.innerHTML) { el.innerHTML = m.innerHTML; el.value = TF[k]; }
    }
  };
  // the menus show the filter's state, whatever set it (typed, a saved view, the address, Clear filters)
  const syncMenus = () => {
    for (const [id, k] of [["#f-genre", "genre"], ["#f-colour", "colour"], ["#f-bmin", "bpmMin"], ["#f-bmax", "bpmMax"], ["#f-type", "type"], ["#f-held", "held"], ["#f-cues", "cues"]]) if ($(id).value !== TF[k]) $(id).value = TF[k];
    if ((keyCode($("#f-key").value) || $("#f-key").value) !== TF.key) $("#f-key").value = keyName(TF.key);  // as typed while it means the same
    $("#f-harm").checked = TF.harmonic; moreLabel(); pickSync();
  };
  // the phone's filters (B6): the same .filters element moves into a sheet while it's open (its controls keep their
  // handlers and values) and back when it closes. Filters (n) counts the ones in use, chips included
  const filterCount = () => {
    const n = QUERY.chips(TF).length, b = $("#f-open"); if (b) b.textContent = `Filters${n ? ` (${n})` : ""}`;
    const go = $("#fsheet-n"); if (go) go.textContent = `Show ${plural(shown.length, "track")}`;
  };
  $("#f-open").addEventListener("click", () => {
    const f = $("#tfilters"), home = document.createComment("filters"); f.before(home);
    const d = sheet("Filters", f, `<button data-clear-f>Clear filters</button><button class="primary" data-close id="fsheet-n"></button>`);
    d.id = "fsheet"; filterCount();
    d.addEventListener("close", () => home.replaceWith(f));
    d.querySelector("[data-clear-f]").onclick = () => {  // as Clear filters, in place: the sheet stays open (the search too)
      Object.assign(TF, TF0); draw();
    };
  });
  // The table draws BATCH rows, and BATCH more whenever its end comes near (or a key, the open track or a kept scroll
  // needs a row further down): 5,000 rows at once took 360 ms (docs/UX.md, 17-3). `shown` is every row that passes the
  // filters, in order; ticks, Select all and the counts use it, drawn or not.
  const BATCH = 120;
  let shown = [], drawn = 0, focusPath = null, moreWatch = null;
  const cardMode = () => PHONE.matches, cols_ = () => cardMode() ? CARD_COLS : shownCols();
  const edge = (t, cols) => cols.includes("colour") ? rowEdge(colourOf(t)) : "";
  const rowHtml = (t, cols) => `<tr class="click ${SEL.has(t.path) ? "sel" : ""}" data-path="${esc(t.path)}" tabindex="${t.path === focusPath ? 0 : -1}"${edge(t, cols)}>
        ${SNAP ? "" : `<td class="cb"><input type="checkbox" data-sel tabindex="-1" aria-label="Tick" ${SEL.has(t.path) ? "checked" : ""}></td>`}
        ${cols.map(id => { const c = TCOLS[id]; return `<td class="${c.r ? "r num" : ""}" data-c="${id}" ${c.td ? c.td(t) : ""}>${c.cell(t)}</td>`; }).join("")}</tr>`;
  function moreLine() {
    const box = $("#tmore"); if (!box) return;
    box.hidden = drawn >= shown.length;
    if (!box.hidden) box.querySelector("span").textContent = `Showing ${fmt(drawn)} of ${fmt(shown.length)}: more as you scroll.`;
  }
  // draws rows until `upTo` (an index in shown) is drawn, or one batch when not given
  function drawMore(upTo = drawn) {
    if (drawn >= shown.length || upTo < drawn) return;
    const end = Math.min(shown.length, Math.max(drawn + BATCH, upTo + 1)), cols = cols_();
    $("#ttable tbody").insertAdjacentHTML("beforeend", shown.slice(drawn, end).map(t => rowHtml(t, cols)).join(""));
    drawn = end; moreLine();
  }
  // the row of this path drawn (when it's in the list): for the keys, the open track and a kept scroll
  const rowFor = path => {
    const at = shown.findIndex(t => t.path === path); if (at < 0) return null;
    drawMore(at); return $("#ttable tbody").querySelector(`tr[data-path="${CSS.escape(path)}"]`);
  };
  S.trackRow = path => $("#ttable") ? rowFor(path) : null;
  S.rowAt = path => $("#ttable") ? [shown.findIndex(t => t.path === path), shown.length] : null;
  // a key moved the focus to this track's row: an open panel follows it (docs/UX.md A2: J and Space audition a list)
  const moveTo = path => { focusRow(rowFor(path)); if (panelOpen() && $("#drawer").dataset.path !== path) openTrack(path); };
  // J / K from anywhere on the tab (core.js' router): from the focused row, else the open track's, else the first
  S.stepRow = (dir, start) => {
    if (!$("#ttable") || !shown.length) return null;
    const from = start ?? document.activeElement?.closest?.("#ttable tr[data-path]")?.dataset.path ?? (panelOpen() ? $("#drawer").dataset.path : focusPath);
    const at = shown.findIndex(t => t.path === from);
    moveTo(shown[at < 0 ? 0 : Math.max(0, Math.min(shown.length - 1, at + dir))].path);
    return true;
  };
  // the one row Tab stops on (the last one moved to or clicked, else the first)
  function focusRow(tr, scroll = true) {
    if (!tr) return;
    $("#ttable tbody").querySelectorAll('tr[tabindex="0"]').forEach(r => r.tabIndex = -1);
    tr.tabIndex = 0; focusPath = tr.dataset.path;
    tr.focus({ preventScroll: true }); if (scroll) tr.scrollIntoView({ block: "nearest" });
  }
  let anchor = null, spread = [];  // the last row clicked, and what the Shift-clicks since then ticked
  // ticks one row in place (no redraw: the table may hold thousands of rows)
  function tick(tr) {
    const p = tr.dataset.path;
    SEL.has(p) ? SEL.delete(p) : SEL.add(p);
    anchor = p; spread = []; showTicks();
  }
  // a Shift-click: every row from the last one clicked to this one. Another moves this end, as in Finder
  function tickTo(tr) {
    const paths = shown.map(t => t.path);
    if (!paths.includes(anchor)) { anchor = tr.dataset.path; spread = []; }
    spread.forEach(p => SEL.delete(p));
    spread = PICKED.range(paths, anchor, tr.dataset.path).filter(p => !SEL.has(p));
    spread.forEach(p => SEL.add(p)); showTicks();
  }
  function showTicks() {
    $("#ttable tbody").querySelectorAll("tr[data-path]").forEach(tr => { const on = SEL.has(tr.dataset.path); tr.classList.toggle("sel", on); tr.querySelector("[data-sel]").checked = on; });
    const all_ = $("#selall"); if (all_) all_.checked = shown.every(t => SEL.has(t.path));
    selbar();
  }
  function selbar() {
    const n = SEL.size, box = $("#selbar");
    if (SNAP || !n) { box.innerHTML = ""; stack(); return; }
    if (CUERUN) {  // approving suggested cues: how far, and Stop
      box.innerHTML = `<div class="selbar"><b role="status">${CUERUN.listen ? "Listening for cues" : "Approving suggested cues"}: ${CUERUN.at} of ${CUERUN.of}…</b><button data-stop>Stop</button></div>`;
      stack(); box.querySelector("[data-stop]").onclick = () => { if (CUERUN) CUERUN.stop = true; };
      return;
    }
    const guessed = all.filter(t => t.colour_guess && SEL.has(t.path)).map(t => t.path), native = S.lib === "native";  // a tempo view has no tray
    box.innerHTML = `<div class="selbar"><b>${n} selected</b>
      ${native ? `<button data-colour aria-haspopup="menu" aria-expanded="false" data-tip="Give them a colour. ${DJ()} gets it when you write the changes">Set colour ▾</button>
      <button data-take aria-haspopup="menu" aria-expanded="false" data-tip="Take what's suggested for each: its colour, its genre, or new cues where hot-cue slots are free. ${DJ()} gets them when you write the changes">Accept suggestions ▾</button>` : ""}
      <button data-copy data-tip="Title – Artist · BPM · key, a line each">Copy as text</button>
      <button data-csv data-tip="Save them as a spreadsheet file">Export CSV</button>
      ${guessed.length && !native ? `<button data-accept data-tip="${plural(guessed.length, "selected colour")} guessed by the app: they're right, learn from them">Guessed colours are right (${guessed.length})</button>` : ""}
      ${native ? `<button data-again data-tip="Listen to them again: BPM, key, genre, mood, colour, hype and loudness. What you set by hand stays, and nothing is written to ${DJ()} or the files">Reanalyse</button>` : ""}
      ${native ? `<button data-stems data-tip="Split them into stems (drums, bass, vocals, the rest) and keep them: made once, used by loop parts and exports">Make stems…</button>
        <button data-export data-tip="Their stems as files: four stems, every stem, an Ableton folder or DJ tools (instrumental, acapella…), in WAV, AIFF, FLAC and more">Export stems…</button>` : ""}
      <button data-hold aria-haspopup="menu" aria-expanded="false" data-tip="Keep their genre or colour as it is when writing to files, ${DJ()} or Lexicon">Hold ▾</button>
      <button data-clear>Clear selection</button><span class="small muted" id="selmsg"></span></div>`;
    stack();  // a phone: it sits above the tray and the tab bar
    box.querySelector("[data-clear]").onclick = () => { SEL.clear(); draw(); };
    const right = async () => {
      try { await acceptColours(guessed); draw(); $("#selmsg").textContent = `${plural(guessed.length, "colour")} now count as yours`; }
      catch (e) { $("#selmsg").textContent = e.message; }
    };
    box.querySelector("[data-accept]")?.addEventListener("click", right);
    box.querySelector("[data-take]")?.addEventListener("click", e => {
      const list = ticked(), n = list.filter(suggestedColour).length, d = list.filter(CHECKS.differs).length, go = what => () => acceptSuggested(list, what);
      const g = list.filter(t => t.dj && (t.my_genre || t.genre) && !t.genre_set).length;  // in the DJ app, a genre, not accepted yet
      smallMenu(e.currentTarget, [...(n ? [[`Colours (${plural(n, "track")} without one)`, go("colours")]] : []), ["New cues", go("cues")],
        ...(g ? [[`Genres (${plural(g, "track")})`, go("genres")]] : []),
        ...(n ? [["Colours and new cues", go("both")]] : []), ...(d ? [[`Recolour ${plural(d, "track")} that ${d === 1 ? "sounds" : "sound"} like another colour`, go("recolour")]] : []),
        ...(guessed.length ? [[`Guessed colours are right (${guessed.length})`, right]] : [])]);
    });
    const held = async (kind, on) => {
      const paths = [...SEL], say = text => { const m = $("#selmsg"); if (m) m.textContent = text; };  // none: left the tab, or nothing ticked
      try {
        await hold(paths, kind, on); S.refreshTracks?.();
        if (kind === "colour") { colourHeld(); await S.reloadTracks?.(); }  // its colour_review too; it draws this bar again, so the message comes after
        const p = panelOpen() && $("#drawer").dataset.path; if (p && paths.includes(p) && S.editing !== p) await reopen(p);
        say(on ? `${kind} held` : `${kind} released`);
      } catch (e) { say(e.message); }
    };
    box.querySelector("[data-hold]").onclick = e => smallMenu(e.currentTarget, [["Hold genre", () => held("genre", true)], ["Hold colour", () => held("colour", true)],
      ["Release genre", () => held("genre", false)], ["Release colour", () => held("colour", false)]]);
    box.querySelector("[data-copy]").onclick = () => copyTracks(ticked());
    box.querySelector("[data-again]")?.addEventListener("click", () => reanalyse(ticked()));
    box.querySelector("[data-stems]")?.addEventListener("click", () => makeStemsDialog({ tracks: ticked() }));
    box.querySelector("[data-export]")?.addEventListener("click", () => exportStemsDialog(ticked()));
    box.querySelector("[data-csv]").onclick = () => saveCsv(ticked());
    box.querySelector("[data-colour]")?.addEventListener("click", e => { const list = ticked();
      smallMenu(e.currentTarget, [...COLOURS.map(c => [c, () => setColours(list, c), c]),
        ...(list.some(recolouring) ? [["Leave as it is", () => setColours(list.filter(recolouring), null)]] : [])]); });
  }
  // the ticked tracks in the table's order, then any the filters hide
  function ticked() {
    const at = new Map(shown.map((t, i) => [t.path, i]));
    return all.filter(t => SEL.has(t.path)).sort((a, b) => (at.get(a.path) ?? Infinity) - (at.get(b.path) ?? Infinity) || 0);
  }
  // The row above the table: the saved views (A4), then every filter in use as a chip (A3: click it to edit it, ✕ takes
  // it off), "Save view" and "Clear filters". Nothing in use and nothing saved: no row. The form that names a view
  // (viewForm) stays as it is while the table redraws
  let viewForm = null, rowText = null;
  const savedViews = () => S.libs?.views || [];
  const viewNow = () => { const q = QUERY.toText(TF), so = sortText(), e = queryEnv(all); return savedViews().findIndex(v => QUERY.toText(QUERY.fromText(v.q, e)) === q && (v.sort || "track") === so); };
  function queryRow() {
    const box = $("#tquery"); if (!box) return;
    const env = queryEnv(all), chips = QUERY.chips(TF, env), odd = QUERY.unknown(TF.q, document.activeElement === $("#q")), views = savedViews(), now = viewNow();
    const form = f => `<form class="vform"><input type="text" maxlength="60" aria-label="The view's name" placeholder="Name this view" autocomplete="off" value="${esc(f.name || "")}"><button class="primary">${f.name ? "Rename" : "Save"}</button><button type="button" data-cancel>Cancel</button><span class="small muted" role="status"></span></form>`;
    const viewHtml = (v, i) => `<span class="vchip${i === now ? " on" : ""}"><button data-view="${i}" aria-pressed="${i === now}" data-tip="${esc(v.q)}${i === now ? "\nClick to clear it" : ""}">${i === now ? "★ " : ""}${esc(v.name)}</button>${SNAP ? "" : `<button data-vmenu="${i}" aria-haspopup="menu" aria-expanded="false" aria-label="Change the view ${esc(v.name)}">⋯</button>`}</span>`;
    const terms = chips.map((c, i) => `<span class="fchip${c.bad ? " odd" : ""}"><button class="ftext" data-chip="${i}" data-tip="Click to edit">${esc(c.raw)}</button>${c.bad ? `<span class="why">try ${esc(c.bad)}</span>` : ""}<button data-unchip="${i}" aria-label="Remove ${esc(c.raw)}">✕</button></span>`).join("")
      + odd.map(raw => `<span class="fchip odd"><span class="ftext">${esc(raw)}</span><span class="why">no such filter: searched as text</span></span>`).join("")
      + (viewForm && !viewForm.name ? form(viewForm) : chips.length && now < 0 && !SNAP ? `<button data-save>☆ Save view</button>` : "")  // not for words alone: the row would come and go as you search
      + (chips.length ? `<button class="linkish" data-qclear>Clear filters</button>` : "");
    const html = (views.length ? `<div class="qgroup qviews" role="group" aria-label="Saved views"><span class="qlab">Views</span>${views.map((v, i) => viewForm?.name === v.name ? form(viewForm) : viewHtml(v, i)).join("")}</div>` : "")
      + (terms ? `<div class="qgroup" role="group" aria-label="Filters in use">${terms}</div>` : "");
    if (html === rowText) return;
    // the form being filled in goes over as it is: the name typed, its place and the focus
    const was = viewForm && box.querySelector("form"), field = was?.querySelector("input"), at = document.activeElement, sel = field && [field.selectionStart, field.selectionEnd];
    rowText = html; box.innerHTML = html; box.hidden = !html;
    if (was) {
      const now = box.querySelector("form"); if (now) now.replaceWith(was); else viewForm = null;
      if (now && was.contains(at)) { at.focus({ preventScroll: true }); field.setSelectionRange(...sel); }
    }
  }
  const useState = (F, sort) => { Object.assign(TF, F); if (sort !== undefined) setSort(sort); const w = $("#ttable .tablewrap"); if (w) w.scrollTop = 0; draw(); };
  const rowFocus = sel => (document.querySelector(`#tquery ${sel}`) || $("#q")).focus();
  function openForm(f) { viewForm = f; rowText = null; $("#tquery form")?.remove(); queryRow(); const i = $("#tquery form input"); i.focus(); i.select(); }
  function closeForm(sel) { viewForm = null; rowText = null; $("#tquery form")?.remove(); queryRow(); rowFocus(sel); }
  // one change to the saved views, on the server; after: the toast, when there's something to say
  async function changeViews(body, focus) {
    const r = await postJSON("/api/views", body);
    S.libs.views = r.views; viewForm = null; rowText = null; if (!$("#ttable")) return;
    $("#tquery form")?.remove(); queryRow(); rowFocus(focus);
  }
  const viewAt = name => savedViews().findIndex(v => v.name.toLowerCase() === name.trim().replace(/\s+/g, " ").toLowerCase());
  const viewFail = e => toast(`Couldn't change the saved views: ${esc(e.message)}`);
  $("#tquery").addEventListener("click", e => {
    const b = e.target.closest("button"); if (!b) return; const d = b.dataset;
    if (d.unchip !== undefined) { const i = +d.unchip; useState(QUERY.chips(TF, queryEnv(all))[i]?.next || {}); const xs = document.querySelectorAll("#tquery [data-unchip]"); (xs[Math.min(i, xs.length - 1)] || $("#q")).focus(); }
    else if (d.chip !== undefined) {  // back into the field, to edit
      const c = QUERY.chips(TF, queryEnv(all))[+d.chip], q = $("#q"); if (!c) return;
      useState({ ...c.next, q: `${TF.q.trim()} ${c.raw}`.trim() }); hideTip(); q.focus(); q.setSelectionRange(q.value.length, q.value.length); qHint();
    }
    else if (d.qclear !== undefined) { useState(TF0); $("#q").focus(); }
    else if (d.save !== undefined) openForm({});
    else if (d.cancel !== undefined) closeForm("[data-save]");
    else if (d.view !== undefined) { const v = savedViews()[+d.view]; if (+d.view === viewNow()) useState(TF0); else useState(QUERY.fromText(v.q, queryEnv(all)), v.sort); rowFocus(`[data-view="${d.view}"]`); }
    else if (d.vmenu !== undefined) {
      const i = +d.vmenu, v = savedViews()[i], shownNow = QUERY.toText(TF);
      smallMenu(b, [...(shownNow && viewNow() !== i ? [["Change it to the filters in use now", () => changeViews({ do: "save", name: v.name, q: shownNow, sort: sortText() }, `[data-view="${i}"]`).then(() =>
          toast(`“${esc(v.name)}” now has the filters in use`, [["Undo", () => changeViews({ do: "save", ...v }, `[data-view="${i}"]`).catch(viewFail)]]), viewFail)]] : []),
        ["Rename…", () => openForm({ name: v.name })],
        ["Remove", () => changeViews({ do: "remove", name: v.name }, "[data-view]").then(() =>
          toast(`“${esc(v.name)}” removed`, [["Undo", () => changeViews({ do: "save", ...v, at: i }, `[data-view="${i}"]`).catch(viewFail)]]), viewFail)]]);
    }
  });
  $("#tquery").addEventListener("input", e => {  // a new view's name that's taken replaces that view: said before it does
    const f = e.target.closest("form"); if (!f || viewForm?.name) return; const at = viewAt(e.target.value);
    f.querySelector(".primary").textContent = at >= 0 ? "Replace" : "Save"; f.querySelector("[role=status]").textContent = at >= 0 ? `Replaces “${savedViews()[at].name}”` : "";
  });
  $("#tquery").addEventListener("keydown", e => { if (e.key === "Escape" && e.target.closest("form")) { e.preventDefault(); e.stopPropagation(); closeForm("[data-save]"); } });
  $("#tquery").addEventListener("submit", async e => {
    e.preventDefault();
    const f = e.target, name = f.querySelector("input").value, was = viewForm?.name;
    try {
      if (was) await changeViews({ do: "rename", name: was, to: name }, `[data-view="${viewAt(was)}"]`);
      else { await changeViews({ do: "save", name, q: QUERY.toText(TF), sort: sortText() }, "[data-view]"); if ($("#ttable")) rowFocus(`[data-view="${viewAt(name)}"]`); }
    } catch (err) { f.querySelector("[role=status]").textContent = err.message; f.querySelector("input").focus(); }
  });
  function draw() {
    let { rows, counts } = QUERY.filter(all, TF, queryEnv(all));
    fillMenus(counts);
    // each row's sort key once (not once per comparison); a stable sort, so the same order as before
    const { key, dir } = S.trackSort, f = SORTS[key] || SORTS.track;  // a sort kept from an older page may be gone
    rows = rows.map(t => [f(t), t]).sort(([x], [y]) => (x < y ? -1 : x > y ? 1 : 0) * dir).map(r => r[1]);
    shown = rows;
    if ($("#q").value !== TF.q) $("#q").value = TF.q;  // Clear filters, or an Overview link, set it
    const card = cardMode();  // a phone: rows as cards, the page scrolls (not the table), the heads a row of sort buttons
    $("#ttable").classList.toggle("compact", COMPACT() && !card); $("#ttable").classList.toggle("tcards", card);
    const why = $("#t-why"), { any, kinds } = todoCounts(all, queryEnv(all));  // what the tab's dot is about (navCounts)
    const kind = (k, text) => (k === "any" ? TF.cues === "todo" : TF.terms.includes(`todo:${k}`)) ? `<b>${text}</b>` : `<a href="#tracks?q=todo:${k}">${text}</a>`;  // no link, and bold: it's what the list shows
    why.innerHTML = any ? `${WHYDOT}<b>${kind("any", `${plural(any, "track")} with corrections to decide`)}</b>: ${kinds.map(([k, n]) => kind(k, kinds.length > 1 ? `${n} ${TODO_SAY[k]}` : TODO_SAY[k])).join(" · ")}` : "";
    why.hidden = !any;
    $("#tcount").innerHTML = `${rows.length} of ${all.length} files${S.fixesPending ? ` · <span class="counting">counting cue corrections (about 30 s)…</span>` : ""}`;
    const cols = cols_(); filterCount(); syncMenus(); queryRow(); hashSoon();
    const wrap0 = $("#ttable .tablewrap"), scroll = wrap0?.scrollTop || 0, hadFocus = !!document.activeElement?.closest?.("#ttable tbody");
    // a head or Select all reached by key keeps the focus too
    const head = document.activeElement?.matches?.("#ttable thead :focus-visible") ? document.activeElement.id ? "#selall" : `[data-k="${document.activeElement.dataset.k}"]:not(th)` : null;
    // a phone: the page itself scrolls, so the rows down to the bottom of the screen are drawn again at once
    const r0 = card && drawn && $("#ttable tbody")?.getBoundingClientRect(), keep = r0?.height ? Math.min(drawn, Math.ceil(drawn * Math.max(0, innerHeight - r0.top) / r0.height) + BATCH) : 0;
    moreWatch?.disconnect(); moreWatch = null;
    if (!rows.length) {
      drawn = 0;
      $("#ttable").innerHTML = empty("No tracks match", all.length ? "Nothing matches all of these filters." : "Nothing is scanned yet.",
        all.length ? `<button data-clear-filters>Clear filters</button>` : toSetup("Scan your music"), false);
      $("#ttable [data-clear-filters]")?.addEventListener("click", () => { Object.assign(TF, TF0); pageTracks(main); });
      selbar(); return;
    }
    if (!rows.some(t => t.path === focusPath)) focusPath = rows[0].path;
    drawn = Math.min(rows.length, Math.max(BATCH, keep));
    const heads = card ? cardHeads(TSPEC, cols) : colHeads(TSPEC, cols);
    $("#ttable").innerHTML = `<div class="tablewrap" ${card ? "" : `style="max-height:max(240px, calc(100dvh - var(--list-top, 260px) - 21px - var(--foot-h, 0px) - var(--pad-b, 0px)));overflow:auto"`}><table>
      <thead><tr>${SNAP ? "" : `<th class="cb"><input type="checkbox" id="selall" aria-label="Select every track shown" data-tip="Select every track shown" ${rows.every(t => SEL.has(t.path)) ? "checked" : ""}></th>`}${heads}</tr></thead>
      <tbody>${rows.slice(0, drawn).map(t => rowHtml(t, cols)).join("")}</tbody></table>
      <div id="tmore" class="tmore small muted"><span></span> <button data-all>Show all</button></div></div>`;
    const wrap = $("#ttable .tablewrap");
    fitList(); moreLine(); panelSteps();
    // a kept scroll (a redraw after a tick, a hold, a sort) and the row Tab stops on: their rows drawn first
    while (drawn < rows.length && wrap.scrollHeight < scroll + wrap.clientHeight) drawMore();
    wrap.scrollTop = scroll;
    if (hadFocus) focusRow(rowFor(focusPath), false);  // a redraw keeps the keyboard's place
    else if (!wrap.querySelector('tbody tr[tabindex="0"]')) { focusPath = rows[0].path; wrap.querySelector("tbody tr").tabIndex = 0; }  // its row not drawn: Tab lands on the first
    // the next batch when the end of the drawn rows comes within a screen of the bottom (observed again after each, so
    // a tall window keeps drawing until the end is out of reach)
    moreWatch = new IntersectionObserver((es, ob) => { if (es.some(e => e.isIntersecting)) { drawMore(); ob.unobserve(es[0].target); if (drawn < shown.length) ob.observe(es[0].target); } },
      { root: card ? null : wrap, rootMargin: "0px 0px 100% 0px" });
    moreWatch.observe($("#tmore"));
    $("#tmore [data-all]").onclick = () => drawMore(shown.length - 1);
    wireColHead($("#ttable thead"), TSPEC, draw);
    const tb = $("#ttable tbody");
    tb.onclick = e => {
      const tr = e.target.closest("tr[data-path]"); if (!tr) return;
      focusPath = tr.dataset.path; tb.querySelectorAll('tr[tabindex="0"]').forEach(r => r.tabIndex = -1); tr.tabIndex = 0;
      const how = SNAP ? null : PICKED.click(e, MAC);
      if (how === "menu") return;
      if (how === "range") { tickTo(tr); return; }
      if (how || e.target.closest(".cb")) { tick(tr); return; }  // the checkbox cell selects instead of opening
      anchor = tr.dataset.path; spread = [];
      openTrack(tr.dataset.path);
    };
    tb.onmousedown = e => { if (e.shiftKey && !SNAP) e.preventDefault(); };  // no text selected from click to click
    // the rows' keys: ↑ ↓ (or K J) move, Page Up / Down a screen, Home / End the ends, Enter opens the track, X ticks it
    tb.onkeydown = e => {
      const tr = e.target.closest?.("tr[data-path]"); if (!tr || e.target !== tr || e.metaKey || e.ctrlKey || e.altKey) return;
      const at = shown.findIndex(t => t.path === tr.dataset.path), page = Math.max(1, Math.floor((card ? innerHeight : wrap.clientHeight) / tr.offsetHeight) - 1);
      const to = { ArrowDown: at + 1, KeyJ: at + 1, ArrowUp: at - 1, KeyK: at - 1, PageDown: at + page, PageUp: at - page, Home: 0, End: shown.length - 1 }[e.code];
      if (to !== undefined) { e.preventDefault(); moveTo(shown[Math.max(0, Math.min(shown.length - 1, to))].path); }
      else if (e.key === "Enter") { e.preventDefault(); openTrack(tr.dataset.path); }
      else if (e.code === "KeyX" && !SNAP) { e.preventDefault(); tick(tr); }
    };
    const all_ = $("#selall");
    if (all_) all_.onchange = () => { shown.forEach(t => all_.checked ? SEL.add(t.path) : SEL.delete(t.path)); draw(); };
    if (head) $(`#ttable thead ${head}`)?.focus({ preventScroll: true });
    selbar();
  }
  S.redrawTracks = draw; S.redrawSelbar = selbar;
  S.firstRow = () => { if (!shown.length || !$("#ttable tbody")) return false; moveTo(shown[0].path); return true; };
  // a write that ends after you left the tab, or picked another library, draws nothing
  S.reloadTracks = async () => { const lib = S.lib, table = $("#ttable"); delete S.tracks[lib]; const list = await getTracks(lib); if (table?.isConnected && S.lib === lib) { all = list; draw(); } };
  S.refreshTracks = () => { if (S.tracks[S.lib] && $("#ttable")) { all = S.tracks[S.lib]; draw(); } };
  draw();
  if (open) openTrack(open);
}

// ---------- track drawer ----------
function drawerWide() {  // the panel's wide mode, remembered between visits
  if (S.drawerWide === undefined) { try { S.drawerWide = localStorage.getItem("ta-drawer-wide") === "1"; } catch (e) { S.drawerWide = false; } }
  return S.drawerWide;
}
// ---------- the docked panel (docs/UX.md A6) ----------
// From 1440 px the panel can sit beside the page instead of over it (its Dock button, remembered): body.docked while
// it's open there, --dock-w its width. Elsewhere, and on a narrower window, it floats as ever.
const DOCK = matchMedia("(min-width: 1440px)"), DOCK_W = { first: 600, min: 440, page: 700 };  // page: what the page keeps
const stored = k => { try { return localStorage.getItem(k); } catch (e) { return null; } };
let dockOn = stored("ta-dock") === "1", dockW = +stored("ta-dock-w") || DOCK_W.first;
const docked = () => dockOn && DOCK.matches;
function dockSync() {
  const d = $("#drawer"), on = docked() && panelOpen(), max = Math.max(DOCK_W.min, innerWidth - DOCK_W.page), w = Math.min(max, Math.max(DOCK_W.min, dockW));
  d.classList.toggle("docked", docked());
  document.documentElement.style.setProperty("--dock-w", w + "px");
  const was = document.body.classList.contains("docked"); document.body.classList.toggle("docked", on);
  const h = $("#dock-handle"); Object.entries({ now: w, min: DOCK_W.min, max }).forEach(([k, v]) => h.setAttribute("aria-value" + k, Math.round(v)));
  if (on !== was && d.dataset.path) document.querySelector(`#main tr[data-path="${CSS.escape(d.dataset.path)}"]`)?.scrollIntoView({ block: "nearest" });  // the rows wrap anew
  const b = $("#dr-dock"); if (!b) return;
  b.textContent = docked() ? "Float" : "Dock"; b.setAttribute("aria-pressed", docked());
  b.dataset.tip = docked() ? "Put the panel back over the page" : "Keep the panel beside the list, so you can go through your tracks with it open";
}
function dockWidth(w, save = true) { dockW = w; dockSync(); if (save) try { localStorage.setItem("ta-dock-w", String(Math.round(dockW))); } catch (e) {} }
function dockToggle() {
  dockOn = !dockOn; try { localStorage.setItem("ta-dock", dockOn ? "1" : "0"); } catch (e) {}
  dockSync(); tip.style.display = "none";
}
DOCK.addEventListener("change", dockSync); addEventListener("resize", () => { if (docked()) dockSync(); });
{
  const h = $("#dock-handle"), width = () => +h.getAttribute("aria-valuenow");
  h.addEventListener("pointerdown", e => {
    if (e.button) return;
    e.preventDefault(); h.setPointerCapture(e.pointerId); h.focus({ preventScroll: true }); document.body.classList.add("dock-drag"); tip.style.display = "none";
    const off = e.clientX - (innerWidth - width()), move = ev => dockWidth(innerWidth - ev.clientX + off, false);
    const end = () => { h.removeEventListener("pointermove", move); document.body.classList.remove("dock-drag"); dockWidth(width()); };
    h.addEventListener("pointermove", move); h.addEventListener("lostpointercapture", end, { once: true });
  });
  h.addEventListener("dblclick", () => dockWidth(DOCK_W.first));
  h.addEventListener("keydown", e => {  // the panel's own ← → (a bar back or forward) wait while the handle has the focus
    const to = { ArrowLeft: width() + 24, ArrowRight: width() - 24, Home: DOCK_W.min, End: 1e4 }[e.key];
    if (to == null || e.metaKey || e.ctrlKey || e.altKey) return;
    e.preventDefault(); dockWidth(to); dockWidth(width());
  });
}
// ‹ › in the panel's head: the list's previous and next track, as K and J. Pressed with the keyboard, the focus stays on it
function panelStep(dir, byKey) {
  if ($(dir > 0 ? "#dr-next" : "#dr-prev").getAttribute("aria-disabled") === "true") return;
  S.panelFocus = byKey ? (dir > 0 ? "#dr-next" : "#dr-prev") : null;
  stepRow(dir, $("#drawer").dataset.path);
}
// whether there is one, as the list is now
function panelSteps() {
  const [p, n] = ["#dr-prev", "#dr-next"].map(q => $(q)), path = $("#drawer").dataset.path; if (!p) return;
  const [at, of] = S.page === "tracks" && S.rowAt?.(path) || (rows => [rows.findIndex(r => r.dataset.path === path), rows.length])([...document.querySelectorAll("#main tr[data-path]")]);
  p.setAttribute("aria-disabled", !of || at === 0); n.setAttribute("aria-disabled", !of || at === of - 1);
}
// the waveform measures its width only when it draws: draw it again once the panel has its new width
$("#drawer").addEventListener("transitionend", e => { if (e.target === $("#drawer") && e.propertyName === "width") $("#cuebox")?._wave?.redraw(); });
// The open track's slow preparations (Rubber Band for the tempo view, Demucs for the loop ideas) run with this signal:
// opening another track or closing the panel aborts them, the server stops them, and coming back asks again
const PREP = { path: null, ctl: new AbortController() };
function prepFor(path) {
  if (PREP.path !== path) { PREP.ctl.abort(); PREP.ctl = new AbortController(); PREP.path = path; }
  return PREP.ctl.signal;
}
const aborted = e => e?.name === "AbortError";
function closeDrawer() {
  const d = $("#drawer"), path = d.dataset.path, inside = d.contains(document.activeElement);
  openSeq++; openWant = null;  // a track still opening doesn't open the panel again
  prepFor(null); deckStop(); d.classList.remove("open"); d.setAttribute("aria-hidden", "true"); dockSync(); markOpen(null); hashTrack(null);
  // closed from inside (✕, a phone's ←, Escape on a field): the focus goes back to the track's row, not a hidden button
  const tr = inside && path ? (S.page === "tracks" && S.trackRow?.(path)) || document.querySelector(`#main tr[data-path="${CSS.escape(path)}"]`) : null;
  if (tr) { if (!tr.hasAttribute("tabindex")) tr.tabIndex = -1; tr.focus({ preventScroll: true }); tr.scrollIntoView({ block: "nearest" }); }
}
// the track open in the panel, highlighted in every track list: one style rule, so it holds through any redraw
function markOpen(path) {
  let st = document.getElementById("open-row");
  if (!st) { st = document.createElement("style"); st.id = "open-row"; document.head.appendChild(st); }
  const sel = path ? `tr[data-path="${CSS.escape(path)}"]` : null;
  st.textContent = sel ? `${sel} { --text-3: var(--text-2); } ${sel} td { background: color-mix(in srgb, var(--accent) 24%, var(--surface, transparent)); } ${sel} td:first-child { box-shadow: inset 3px 0 0 var(--accent); }` : "";
  if (sel) (document.querySelector(sel) || S.trackRow?.(path))?.scrollIntoView({ block: "nearest" });  // the Tracks table draws rows as you scroll
}
// a dialog or menu open over the panel takes the keys (Escape closes just that)
const overlayOpen = () => !!document.querySelector("dialog[open], .usemenu");
addEventListener("keydown", e => {
  if (e.key !== "Escape" || overlayOpen() || !$("#drawer").classList.contains("open")) return;
  const f = e.target.closest?.("input, textarea, select, [contenteditable], #drawer .pickbtn");
  if (f && f.closest("#drawer")) { f.blur(); return; }  // typing in the panel: Escape leaves the field, the edit stays
  if (f) return;  // Escape in a field outside the panel (the search box) is that field's
  closeDrawer();
});
addEventListener("pointerdown", e => {  // a click outside the panel closes it; a track row opens that track instead
  if (!$("#drawer").classList.contains("open") || !e.target.isConnected) return;
  if (docked() || e.target.closest("#drawer, tr[data-path], dialog, .usemenu")) return;  // docked, it covers nothing: ✕ or Esc
  closeDrawer();
});
function scaleView(t) {
  const pos = t.color_position, yours = t.traktor_color ? COLOURS.indexOf(t.traktor_color) + 1 : null;
  const at = p => `left:${(p - 0.5) / 7 * 100}%`;
  return `<div class="scale-marks top">${yours ? `<div class="m" style="${at(yours)}">yours</div>` : ""}</div>
    <div class="scale">${COLOURS.map(c => `<div class="sw-${c}" data-tip="${c}"></div>`).join("")}</div>
    <div class="scale-marks">${pos != null ? `<div class="m" style="${at(pos)}" data-tip="where the model places this track (1 = Red … 7 = Magenta)${t.colour_unbiased ? `. ${UNBIASED_TIP}` : ""}">model ${pos.toFixed(2)}</div>` : ""}</div>`;
}
