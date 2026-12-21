// ---------- the palette (docs/UX.md A1) ----------
// ⌘K / Ctrl+K anywhere, or the header's field on any tab but Tracks (there the field is the table's filter): one box
// that finds actions, saved views, what there is to decide, tabs, tracks and mixes. An action calls the function its button calls, so a write still
// opens its preview first. One that can't run now stays listed with the reason. A snapshot has tracks, mixes and tabs only.
const MAC = /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent);
document.querySelectorAll("[data-kk]").forEach(k => { k.textContent = MAC ? "⌘K" : "Ctrl K"; });
// the header's field: Tracks' filter on Tracks, elsewhere the button that opens the palette (route() calls this)
function headerField() {
  const here = S.page === "tracks";
  $("#qwrap").hidden = $("#qk").hidden = !here; $("#qopen").hidden = here;
  if (!here && $("#qhint")) $("#qhint").hidden = true;
}
// { label, run, also (more words that find it), note (said beside it), off (why it can't run now) }
function paletteActions() {
  if (SNAP) return [];
  const st = SETUP, L = S.libs, out = [], busy = jobRunning() ? "wait for the job that's running" : "";
  const add = (label, run, x = {}) => out.push({ label, run, ...x });
  if (st) {
    const lib = djLib(st), models = st.models.ready ? "" : "download the models first (Setup)", scanned = st.scan.tracks > 0;
    const nothing = (m, sw) => learnNew(m, "").none && !swNeedsTraining(sw) ? "nothing new to learn from" : "";
    if (lib) add(`Scan ${djLibName(st)}`, DO.scan, { also: "new music analyse tracks", off: busy || models });
    if (lib && scanned) add(`Sync everything into ${DJ()}…`, DO.sync, { also: "write preview", note: "shows what changes first" });
    if (canCues(st)) add("Retrain cues", DO.cues, { also: "learn your cue points update training model", off: busy || (st.cues.model && nothing(st.cues.new, st.cues.switch)) });
    if (canColours(st)) add("Retrain colours", DO.colours, { also: "learn your colour scale update training model colors", off: busy || (st.colours.model && nothing(st.colours.new, st.colours.switch)) });
  }
  if (st?.stems?.flagged?.length) add("Fix stem files…", () => stemFixDialog(st.stems.flagged), { also: "stems late early off grid nuo traktor", note: plural(st.stems.flagged.length, "stem file") + " to fix", off: busy });
  add("Analyse a mix…", () => mixDialog(), { also: "recording set analyze new" });
  for (const l of L?.libraries || []) if (l.id !== S.lib) add(l.bpm ? `Show tracks as at ${l.bpm} BPM` : "Show tracks at their own BPM", () => setLib(l.id), { also: "tempo view this page shows normal", note: "on this page only" });
  if (L?.loaded_view || L?.lexicon_view) add(`Switch ${viewApps(L).join(" and ")} back to normal…`, tempoNative, { also: `tempo view unload ${L.loaded_view || L.lexicon_view} BPM`, note: "shows what changes first" });
  if (!L?.loaded_view) for (const l of L?.libraries || []) if (l.bpm) add(`Load the ${l.bpm} BPM view into ${DJ()}…`, () => tempoLoad(l.bpm), { also: "tempo view", note: "shows what changes first" });
  if (L?.loaded_view && ["Traktor", "Rekordbox"].includes(VIEWAPP())) for (const l of L.libraries || []) if (l.bpm && l.bpm !== +L.loaded_view) add(`Switch ${VIEWAPP()} to the ${l.bpm} BPM view…`, () => tempoSwitch(l.bpm), { also: "tempo view load", note: "shows what changes first" });
  add("Export snapshot", () => { const a = document.createElement("a"); a.href = "/export"; a.download = ""; document.body.append(a); a.click(); a.remove(); }, { also: "save download html share", note: "every tab in one HTML file" });
  if (L?.mode) add(SIMPLE() ? "Switch to Full" : "Switch to Simple", () => setMode(SIMPLE() ? "full" : "simple"), { also: "mode view" });
  const now = document.documentElement.dataset.theme || "";
  for (const [v, name] of [["dark", "dark"], ["light", "light"], ["", "as the system's"]]) if (v !== now) add(`Theme: ${name}`, () => setTheme(v), { also: "mode colours appearance" });
  add(COMPACT() ? "Comfortable track rows" : "Compact track rows", () => setRows(COMPACT() ? "comfortable" : "compact"), { also: "density view" });
  add(COVERS ? "Hide cover art" : "Show cover art", () => setCovers(!COVERS), { also: "artwork pictures images view" });
  add("Guide", () => window.open("/guide/", "_blank", "noopener"), { also: "help manual how to documentation docs instructions", note: "how to do each thing" });
  add("Keyboard keys", keySheet, { also: "shortcuts help" });
  return out;
}
function paletteList(q, sort) {  // the Tracks list with these filters
  const h = `#tracks?q=${encodeURIComponent(q)}&sort=${encodeURIComponent(sort || "track")}`;
  ownHash = null;  // Tracks may have written this very address before: it still wins over the filters kept
  if (location.hash === h) route(); else location.hash = h;
}
const paletteViews = () => SNAP ? [] : (S.libs?.views || []).map(v => ({ label: v.name, note: v.q, run: () => paletteList(v.q, v.sort) }));
// the corrections to decide, all and each kind (TODO in query.js), as the line over the Tracks list. `find`: what's searched,
// the typed filter first, so "todo" finds them in this order
const PTODO = [["any", "Everything to decide", "all corrections"], ["key", "Keys to decide", "unsure"], ["cues", "Cue corrections to decide", "points fixes"],
  ["colour", "Colours to decide", "colors todo:color differs"], ["grid", "Beat grids to decide", "beatgrids off the kicks"]];
function paletteTodo() {
  if (SNAP) return [];
  const list = S.tracks[S.lib], env = list && queryEnv(list), c = list && todoCounts(list, env), n = list && { any: c.any, ...Object.fromEntries(c.kinds) };
  return PTODO.map(([k, label, also]) => ({ label, find: `todo:${k} ${label} corrections ${also}`, note: `${n ? `${plural(n[k] || 0, "track")} · ` : ""}todo:${k}`, run: () => paletteList(`todo:${k}`),
    off: !n || n[k] ? "" : !env.edit && (k === "key" || k === "colour") ? "decided in the normal library, not in a tempo view" : "nothing to decide now" }));
}
const paletteTabs = () => [...document.querySelectorAll("#nav a:not([hidden])")].map(a => {
  const page = a.getAttribute("href").slice(1), key = Object.keys(GO_KEYS).find(k => GO_KEYS[k] === page);
  return { label: a.firstChild.textContent.trim(), run: () => goTab(page), keys: keysOn && key ? ["G", key.slice(3)] : null };
});
const PFOLD = new WeakMap();  // a track's title, artist and file, folded for the search
function paletteTracks(q) {
  const found = [];
  for (const t of S.tracks[S.lib] || []) {
    let f = PFOLD.get(t); const title = t.title || t.filename || "", artist = t.artist || "";
    if (!f) PFOLD.set(t, f = FUZZY.fold(`${title}\n${artist}\n${t.filename || ""}`));
    const m = FUZZY.match(q, f, f);
    if (m) found.push({ label: title, artist, score: m.score, at: m.at, t, run: () => openTrack(t.path) });
  }
  return found.sort((a, b) => b.score - a.score);
}
// mixes, by name and date or by a track played in one (mixfind.js): that one opens at the track's row
let PMIX = null;  // [the saved list, its mixes as mixfind.js takes them]
function paletteMixes(q) {
  if (!LOGS) return [];
  if (PMIX?.[0] !== LOGS) PMIX = [LOGS, sortMixes(LOGS.files.filter(f => f.kind === "mix"), "played").map(f => {
    const d = recDate(f.recording);
    return { f, label: mixTitle(f), rec: f.recording, tracks: f.tracks, also: `${f.recording || ""} ${f.name} mix set ${d ? d.toLocaleDateString(undefined, { weekday: "long", month: "long" }) : ""}` };
  })];
  return MIXFIND.find(q, PMIX[1]).map(x => ({ label: x.m.label, score: x.score, at: x.at, sub: x.sub || (x.m.tracks ? plural(x.m.tracks.length, "track") : ""), subAt: x.subAt,
    more: x.more, side: x.t ? `at ${x.t.start}` : x.m.f.duration, run: () => openMix(x.m.f.id, x.t?.n) }));
}
// the matched letters of `s` marked; `at` counts from `off`
function paletteMark(s, at, off = 0) {
  let out = "", on = false;
  const has = new Set(at);
  for (let i = 0, from = 0; i <= s.length; i++) {
    const m = i < s.length && has.has(off + i);
    if (m === on && i < s.length) continue;
    out += on ? `<mark>${esc(s.slice(from, i))}</mark>` : esc(s.slice(from, i)); from = i; on = m;
  }
  return out;
}
const PTRACKS = 8, PMIXES = 8;  // tracks and mixes listed; the last row lists the tracks all on Tracks
function paletteFind(q) {
  q = q.trim();
  const lists = [["Saved views", paletteViews()], ["Tabs", paletteTabs()], ["To decide", paletteTodo()], ["Actions", paletteActions()]];  // places first: ⌘K then Enter starts no job
  if (!q) return lists.map(([name, l]) => [name, name === "To decide" ? l.filter(i => !i.off) : l]).filter(([, l]) => l.length);
  const groups = lists.map(([name, l]) => [name, l.map(i => {
    const m = FUZZY.match(q, i.find || `${i.label} ${i.also || ""} ${name === "Saved views" ? i.note : ""}`);
    return m && { ...i, at: i.find ? FUZZY.match(q, i.label)?.at : m.at, score: m.score };
  }).filter(Boolean).sort((a, b) => !!a.off - !!b.off || b.score - a.score)]);
  const tracks = paletteTracks(q);
  groups.push([tracks.length > PTRACKS ? `Tracks (${PTRACKS} of ${tracks.length})` : "Tracks", tracks.slice(0, PTRACKS)]);
  const mixes = paletteMixes(q);
  groups.push([mixes.length > PMIXES ? `Mixes (${PMIXES} of ${mixes.length})` : "Mixes", mixes.slice(0, PMIXES)]);
  const best = l => Math.max(...l.map(i => i.score));
  const out = groups.filter(([, l]) => l.length).sort((a, b) => best(b[1]) - best(a[1]));  // the best match's group first
  out.push(["", [{ label: `Filter Tracks by “${q}”`, filter: true, run: () => paletteFilter(q) }]]);
  return out;
}
// as typing it into Tracks' field
function paletteFilter(q) {
  const go = () => { const f = $("#q"); f.focus(); f.setSelectionRange(f.value.length, f.value.length); };
  if (S.page !== "tracks") addEventListener("hashchange", go, { once: true });  // after route() has shown the field
  const f = $("#q"); f.value = q + (q.includes(":") ? " " : ""); f.dispatchEvent(new Event("input"));
  if (S.page === "tracks") go();
}
function openPalette() {
  const open = $("#palette");
  if (open) { open.close(); return; }
  if (document.querySelector("dialog[open]")) return;  // a preview or another dialog has the page
  viewClose(); closeMenus(); hideTip();
  const d = document.createElement("dialog"); d.id = "palette"; d.className = "palette"; d.setAttribute("aria-label", "Search or do");
  d.innerHTML = `<div class="pal-top"><input type="text" id="pal-q" role="combobox" aria-expanded="true" aria-controls="pal-list" aria-autocomplete="list" aria-label="Search tracks, mixes, tabs${SNAP ? "" : ", actions and saved views"}"
      placeholder="${SNAP ? "Find a track, a mix or a tab…" : "Find a track, a mix, a tab or something to do…"}" autocomplete="off" autocapitalize="off" spellcheck="false" maxlength="200"><button class="x" data-close aria-label="Close">✕</button></div>
    <div id="pal-list" role="listbox" aria-label="Found"></div><div class="vh" role="status" id="pal-say"></div>
    <div class="pal-foot" aria-hidden="true"><span><kbd>↑</kbd> <kbd>↓</kbd> move</span><span><kbd>Enter</kbd> pick</span><span><kbd>Esc</kbd> close</span></div>`;
  const q = d.querySelector("#pal-q"), list = d.querySelector("#pal-list");
  let items = [], at = 0;
  const row = (i, n) => `<div class="pal-row${i.off ? " off" : ""}" role="option" id="pal-${n}" data-n="${n}" aria-selected="false"${i.off ? ` aria-disabled="true"` : ""}>`
    + `<span class="pal-l"><span class="pal-t">${paletteMark(i.label, i.at || [])}</span>${i.artist ? `<span class="pal-a">${paletteMark(i.artist, i.at, i.label.length + 1)}</span>` : ""}${i.sub ? `<span class="pal-a">${paletteMark(i.sub, i.subAt || [])}${i.more ? ` and ${i.more} more` : ""}</span>` : ""}${i.off || i.note ? `<span class="pal-a">${esc(i.off || i.note)}</span>` : ""}</span>`
    + (i.t ? `<span class="pal-r">${[i.t.mix_bpm != null ? `${fmt(i.t.mix_bpm)} BPM` : "", esc(keyName(i.t.mix_camelot))].filter(Boolean).join(" · ")}${i.t.hype != null ? ` ${hypeBadge(i.t.hype)}` : ""}</span>`
      : i.side ? `<span class="pal-r">${esc(i.side)}</span>` : i.keys ? `<span class="pal-r">${i.keys.map(k => `<kbd>${k}</kbd>`).join(" ")}</span>` : "") + `</div>`;
  const pick = (n, scroll = true) => {
    list.querySelector("[aria-selected=true]")?.setAttribute("aria-selected", "false");
    at = n; const el = list.querySelector(`#pal-${n}`);
    if (!el) { q.removeAttribute("aria-activedescendant"); return; }
    el.setAttribute("aria-selected", "true"); q.setAttribute("aria-activedescendant", el.id);
    if (scroll) { if (!n) list.scrollTop = 0; else el.scrollIntoView({ block: "nearest" }); }
  };
  const fill = keep => {
    const was = keep && items[at], groups = paletteFind(q.value), loading = q.value.trim() && !S.tracks[S.lib]; items = groups.flatMap(g => g[1]);
    let n = 0;
    list.innerHTML = groups.map(([name, l]) => `<div role="group"${name ? ` aria-label="${esc(name)}"` : ""}>${name ? `<div class="pal-g" aria-hidden="true">${esc(name)}</div>` : ""}${l.map(i => row(i, n++)).join("")}</div>`).join("")
      + (loading ? `<div class="pal-g">Loading your tracks…</div>` : "");
    d.querySelector("#pal-say").textContent = q.value.trim() ? `${items.length - 1} found` : "";
    pick(was ? Math.max(0, items.findIndex(i => i.label === was.label && i.t === was.t)) : 0);  // more came in: still the same row
  };
  const run = n => { const i = items[n]; if (!i || i.off) return; d.close(); i.run(); };
  q.addEventListener("input", () => fill());
  d.addEventListener("keydown", e => {
    if (e.isComposing) return;
    const to = { ArrowDown: at + 1, ArrowUp: at - 1, PageDown: Math.min(at + 8, items.length - 1), PageUp: Math.max(at - 8, 0) }[e.key];
    if (to !== undefined && items.length) { e.preventDefault(); pick((to + items.length) % items.length); }
    else if (e.key === "Enter" && e.target === q) { e.preventDefault(); run(at); }
  });
  list.addEventListener("mousedown", e => e.preventDefault());  // the field keeps the focus
  list.addEventListener("mousemove", e => { const r = e.target.closest("[data-n]"); if (r && +r.dataset.n !== at) pick(+r.dataset.n, false); });
  list.addEventListener("click", e => { const r = e.target.closest("[data-n]"); if (r) run(+r.dataset.n); });
  d.addEventListener("click", e => { if (e.target === d || e.target.closest("[data-close]")) d.close(); });
  d.addEventListener("close", () => d.remove());
  document.body.append(d); d.showModal(); q.focus(); fill();
  // what wasn't in yet: the Setup tab's state (which actions there are), the tracks and the mixes
  const late = p => p.then(() => { if (d.isConnected) fill(true); }, () => {});
  if (!SNAP && !SETUP) late(getSetup());
  if (!S.tracks[S.lib]) late(getTracks());
  if (!LOGS) late(getLogs());
}
document.addEventListener("click", e => { if (e.target.closest("[data-palette]")) { e.preventDefault(); openPalette(); } });
// before anything else on the page: also while typing in a field
document.addEventListener("keydown", e => {
  if (e.key?.toLowerCase() !== "k" || e.shiftKey || e.altKey || !(MAC ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey)) return;
  e.preventDefault(); e.stopPropagation(); if (!e.repeat) openPalette();
}, true);
