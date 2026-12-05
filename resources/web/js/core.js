const COLOURS = ["Red", "Orange", "Yellow", "Green", "Blue", "Violet", "Magenta"];
const DJ = () => S.libs?.app_name || "Traktor";  // the DJ app chosen on the Setup tab
const S = { lib: "native", libs: null, tracks: {}, trackSort: { key: "track", dir: 1 }, page: "overview" };
try { S.lib = localStorage.getItem("ta-lib") || "native"; } catch (e) {}
try { const t = localStorage.getItem("ta-theme"); if (t) document.documentElement.dataset.theme = t; } catch (e) {}

// ---------- helpers ----------
const $ = (s, el = document) => el.querySelector(s);
const esc = v => String(v ?? "").replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
const fmt = (v, d = 2) => v == null || v === "" ? "–" : typeof v === "number" ? (Number.isInteger(v) ? String(v) : v.toFixed(d)) : esc(v);
const pct = v => v == null ? "–" : Math.round(v * 100) + "%";
// a colour and its neighbours on the scale: "Blue–Magenta" for Violet, "Red–Orange" for Red
const nearRange = c => { const i = COLOURS.indexOf(c); return i < 0 ? c : `${COLOURS[Math.max(0, i - 1)]}–${COLOURS[Math.min(COLOURS.length - 1, i + 1)]}`; };
const mmss = s => { if (s == null) return "–"; const t = Math.round(s); return `${Math.floor(t / 60)}:${String(t % 60).padStart(2, "0")}`; };  // 59.6 s is 1:00, not 0:60
const sw = (c, predicted) => c ? `<span class="sw sw-${esc(c)}${predicted ? " pred" : ""}"></span>` : "";
const colour = (c, predicted) => c ? `<span class="colour" data-tip="${predicted ? "Predicted by the colour model (not set by you)" : `Your colour in ${DJ()}`}">${sw(c, predicted)}${esc(c)}${predicted ? "?" : ""}</span>` : `<span class="dim">–</span>`;
// title and artist, the file name on hover (docs/UX.md L4); a track without a title shows its file
const trackName = t => { const file = t.filename || t.file || ""; return `<div class="trk"${t.title && file ? ` title="${esc(file)}"` : ""}><div class="t">${esc(t.title || file)}</div>${t.artist ? `<div class="a">${esc(t.artist)}</div>` : ""}</div>`; };
// hype 1-10 on one hue (style.css' --h1…--h10), the digit always readable
function hypeBadge(h) {
  if (h == null) return `<span class="dim">–</span>`;
  return `<span class="hype h${Math.max(1, Math.min(10, Math.round(h)))}">${esc(h)}</span>`;
}
const parseScores = s => (s || "").split(";").map(x => x.trim()).filter(Boolean).map(x => {
  const m = x.match(/^(.*)\s+(-?[\d.]+)$/); return m ? { label: m[1], value: +m[2] } : { label: x, value: null };
});

const SNAP = window.SNAPSHOT || null;
const LAUNCHER = `Start Puppi3's Track Analyzer.${/Windows/.test(navigator.userAgent) ? "bat" : "command"}`;
// How this copy was installed (the server writes it in: git, zip, win-installer, mac-app, deb), and so how it starts
const INSTALL_KIND = /* install kind */ "zip";
const PACKAGED = ["win-installer", "mac-app", "deb"].includes(INSTALL_KIND);
const START_HOW = { "win-installer": "open Puppi3's Track Analyzer from the Start menu", "mac-app": "open Puppi3's Track Analyzer from Applications",
  deb: "open Puppi3's Track Analyzer from your apps menu" }[INSTALL_KIND] || `double-click ${LAUNCHER} in its folder`;
// A message the CLI also prints, with its terminal hints swapped for this page's controls
const forPage = m => String(m ?? "")
  .replace(/\b(Rubber Band|ffmpeg) isn't installed(?:: [^.()]*| \([^)]*\))/g, "$1 isn't installed: install it on the Setup tab")
  .replace(/ Run again with --force to restore anyway\./, "")
  .replace(/,? or pass --force\./, ".")
  .replace(/Switch back first: dj-track-analyzer tempo native(?: --lexicon)?/, "Switch back first: Switch … back to normal on the Tempo view tab");
const LOCK = `<svg width="11" height="12" viewBox="0 0 11 12" aria-hidden="true"><rect x="1" y="5" width="9" height="7" rx="1.5" fill="currentColor"/><path d="M3 5V3.5a2.5 2.5 0 0 1 5 0V5" stroke="currentColor" stroke-width="1.5" fill="none"/></svg>`;
const lock = what => `<span class="lock" data-tip="${what} held: kept as it is when writing to files, ${DJ()} or Lexicon">${LOCK}</span>`;
const GUESS_TIP = () => `The app guessed this colour into ${DJ()} and nobody has checked it yet, so the colour model doesn't learn from it. Change it in ${DJ()}, or mark it right here, and it counts as yours.`;
const guessMark = () => `<span class="guess" data-tip="${GUESS_TIP()}">?</span>`;
if (SNAP) {
  $("#mode").textContent = `· snapshot of ${SNAP.made}`;
  $("#export").remove();
  document.querySelector('#nav a[href="#files"]').remove();
  document.querySelector('#nav a[href="#setup"]').remove();
} else $("#mode").textContent = "· local";
function snapHype(h, p) {
  const src = p.gems == 1 ? h.gems : p.least == 1 ? h.least : h.most;
  if (src.error) return src;
  const keys = p.key ? camelotNeighbours(p.key) : null, bpm = p.bpm ? +p.bpm : null, tol = +(p.tolerance || 4);
  const tracks = src.tracks.filter(t => (!p.colour || (t.colour || "").toLowerCase() === p.colour.toLowerCase())
    && (!bpm || (t.bpm && Math.abs(t.bpm - bpm) <= bpm * tol / 100)) && (!keys || keys.includes(t.camelot)));
  const filters = [p.colour && `colour ${p.colour}`, bpm && `BPM ${bpm} ±${tol}%`, keys && `Camelot ${keys.join(", ")}`,
    p.gems == 1 && "gems: hype 8+ but 4 stars or fewer, or played at most once"].filter(Boolean);
  return { scored: src.scored, matches: tracks.length, showing: Math.min(+p.limit || 100, tracks.length), order: p.least == 1 ? "least hype first" : "most hype first",
    filters: filters.length ? filters : ["none"], tracks: tracks.slice(0, +p.limit || 100) };
}
function snapApi(path, p) {
  const D = SNAP, lib = p.lib || "native";
  const res = (() => { switch (path) {
    case "libraries": return D.libraries;
    case "stats": return D.stats[lib];
    case "tracks": return D.tracks[lib];
    case "suggest": {
      const sg = D.suggest[lib]?.[p.path];
      if (!sg || sg.error) return sg;
      const by = new Map(D.tracks[lib].tracks.map(t => [t.path, t]));
      return { rule: sg.rule, matches: sg.matches, tracks: sg.paths.map(x => by.get(x)).filter(Boolean).map(t => ({ ...t, bpm: t.mix_bpm, camelot: t.mix_camelot })) };
    }
    case "hype": return D.hype[lib] && snapHype(D.hype[lib], p);
    case "colours/review": return D.review;
    case "colours/explain": return D.explain;
    case "colours/kept": return D.kept;
    case "tempo/report": return D.tempo[String(+p.bpm)];
    case "cues": return D.cues?.[p.path] || { error: "No cue suggestions for this track in this snapshot." };
    case "saved": return { files: D.saved, folders: ["this snapshot"] };
    case "saved-file": return D.files[p.id];
    case "mixes-report": return D.mixes_report || { error: "This snapshot was made before the report across mixes existed." };
  } })();
  if (!res) throw new Error("Not in this snapshot.");
  if (res.error) throw new Error(res.error);
  return res;
}
// an answer's JSON; one that isn't JSON (a crash, a page from something else on the port) becomes its status
const readJSON = async r => { try { return await r.json(); } catch (e) { return { error: `The server answered ${r.status} ${r.statusText}` }; } };
async function acceptColours(paths) {  // guessed colours checked and right: yours from now on
  const d = await postJSON("/api/colours/accept", { paths });
  const set = new Set(paths);
  for (const list of Object.values(S.tracks)) for (const t of list) if (set.has(t.path)) delete t.colour_guess;
  SETUP = null;  // the Setup tab's count of new colours to learn from changed
  return d;
}
function colourMarked(paths, action) {  // a colour review mark changed: the cached track lists show it too
  const set = new Set(paths);
  for (const list of Object.values(S.tracks)) for (const t of list) if (set.has(t.path) && t.colour_review) { if (action) t.colour_review.marked = action; else delete t.colour_review.marked; }
}
async function hold(paths, kind, on) {
  const d = await postJSON("/api/hold", { paths, kind, on });
  const set = new Set(paths);
  for (const list of Object.values(S.tracks)) for (const t of list) if (set.has(t.path)) { if (on) t["held_" + kind] = true; else delete t["held_" + kind]; }
  return d;
}
async function api(path, params = {}, { signal } = {}) {
  if (SNAP) return snapApi(path, params);
  const q = new URLSearchParams(Object.entries(params).filter(([, v]) => v !== undefined && v !== null && v !== ""));
  let r;
  for (let attempt = 0; ; attempt++) {
    try { r = await fetch(`/api/${path}${q.toString() ? "?" + q : ""}`, { signal }); break; }
    catch (e) { // no answer at all: the server is restarting, or was stopped
      if (e.name === "AbortError") throw e;  // given up on by the page (another track opened)
      if (attempt >= 2) throw new Error(`Can't reach Puppi3's Track Analyzer: it was stopped or is restarting. Start it again: ${START_HOW}, then press Retry.`);
      await new Promise(ok => setTimeout(ok, 600 * (attempt + 1)));
    }
  }
  const d = await readJSON(r);
  if (!r.ok) throw new Error(d?.error || `The server answered ${r.status} ${r.statusText}`);
  return d;
}
// Under each "Loading…": what the server is working on (a first start reads the DJ app's collection, counts cue
// corrections…). Asked only while one shows; /api/doing answers outside the busy worker threads.
let doingAsked = false;
setInterval(async () => {
  if (SNAP || doingAsked || document.hidden || !document.querySelector(".loading")) return;
  doingAsked = true;
  let text = "";
  try { text = ((await (await fetch("/api/doing")).json()).doing || []).join(" · "); } catch (e) {} finally { doingAsked = false; }
  for (const box of document.querySelectorAll(".loading")) {
    let el = box.querySelector(":scope > .doing");
    if (!el && text) { el = document.createElement("div"); el.className = "doing"; box.append(el); }
    if (el) el.textContent = text;
  }
}, 700);
// Loading looks like the page (docs/UX.md L6): grey blocks shaped like what's coming, in a .loading box. They fade
// in after a moment (a quick answer shows nothing) and the live .doing step lands under them; `say` is a fixed line
// (what is being read). Kinds: tiles (Overview), cards, table, rows, card, panel.
const SK_PART = {
  head: `<div class="sk-head"><i class="h1"></i><i class="h2"></i></div>`,
  tiles: `<div class="sk-tiles">${"<i></i>".repeat(4)}</div>`,
  two: `<div class="sk-two"><i></i><i></i></div>`,
  bar: `<i class="sk-bar"></i>`,
  rows: `<div class="sk-rows">${"<i></i>".repeat(8)}</div>`,
  card: `<i class="sk-card"></i>`,
  wave: `<i class="sk-wave"></i><div class="sk-pads">${"<i></i>".repeat(8)}</div>`,
};
const SK_KIND = { tiles: ["head", "tiles", "two"], cards: ["head", "two"], table: ["head", "bar", "rows"], rows: ["rows"], card: ["card"], panel: ["wave"] };
const skeleton = (kind = "cards", say = "") => `<div class="loading skel" role="status" aria-label="${esc(say || "Loading")}"><div class="sk">${SK_KIND[kind].map(p => SK_PART[p]).join("")}</div>${say ? `<div class="say">${esc(say)}</div>` : ""}</div>`;
const errBox = e => `<div class="err">${esc(e.message || e)}${SNAP ? "" : ` <button style="margin-left:8px" onclick="route()">Retry</button>`}</div>`;
// a friendly "nothing here yet": what it is, what to do, and (live only) a link to do it
const empty = (title, body, action = "", card = true) => `<div class="${card ? "card " : ""}empty"><div class="et">${title}</div><div class="eb small">${body}</div>${action ? `<div class="ea">${action}</div>` : ""}</div>`;
// a snapshot has no Setup; `row` (setup.js SETUP_AT) opens the folds around that row on Simple and shows it
const toSetup = (text, row) => SNAP ? "" : `<a class="btn" href="#setup${row ? `/${row}` : ""}">${text} →</a>`;

// `fold`: {from, what, id}: items from index `from` on stay folded under a "+ N <what>s with a–b tracks" button
// (docs/UX.md L7); `id` keeps it open across redraws
const FOLD_OPEN = new Set();
function bars(items, { max, fmtVal = v => fmt(v), colourLabels = false, fold = null } = {}) {
  if (!items.length) return `<div class="dim">Nothing yet.</div>`;
  const from = fold && fold.from < items.length ? fold.from : items.length, rest = items.slice(from).map(i => i.value || 0);
  const more = k => k >= from ? " more" : "", open = from < items.length && FOLD_OPEN.has(fold.id);
  const m = max ?? Math.max(...items.map(i => i.value || 0), 1e-9);
  // an item with `go` (a Tracks filter) opens the Tracks tab filtered that way when clicked
  // one with `sel` (a mix's genre, style or mood) shows where it is in the mix (`on` = the one shown)
  const go = i => i.go ? ` go" data-go="${esc(JSON.stringify(i.go))}` : i.sel ? ` go${i.on ? " on" : ""}" data-mixsel="${esc(JSON.stringify(i.sel))}` : "";
  const tipOf = i => esc((i.tip || `${i.label}: ${fmtVal(i.value)}`) + (i.go ? "\nClick to show these tracks" : i.sel ? `\nClick to ${i.on ? "stop showing it" : "show where it is in the mix"}` : ""));
  // a label that acts is a keyboard stop too (Enter or Space clicks it: see the keydown below)
  const role = i => i.go ? ` tabindex="0" role="link"` : i.sel ? ` tabindex="0" role="button"` : "";
  const lo = Math.min(...rest), hi = Math.max(...rest), closed = rest.length ? `+ ${plural(rest.length, fold.what)} with ${lo === hi ? plural(lo, "track") : `${lo}–${hi} tracks`}` : "";
  return `<div class="bars${items.some(i => i.on) ? " has-on" : ""}${open ? " open" : ""}">${items.map((i, k) => `
    <div class="lab${more(k)}${go(i)}" title="${esc(i.label)}"${role(i)}>${colourLabels ? sw(i.label) : ""}${esc(i.label)}</div>
    <div class="track row-h${more(k)}${go(i)}" data-tip="${tipOf(i)}"><div class="fill${colourLabels ? ` tc sw-${esc(i.label)}` : ""}" style="width:${Math.max(0, (i.value || 0) / m * 100)}%"></div></div>
    <div class="val${more(k)}">${i.valText ?? fmtVal(i.value)}</div>`).join("")}</div>${from < items.length ? `
    <button class="bars-more" data-fold="${esc(fold.id)}" data-what="${esc(fold.what)}" data-closed="${esc(closed)}" aria-expanded="${open}">${open ? `Fewer ${esc(fold.what)}s` : esc(closed)}</button>` : ""}`;
}
document.addEventListener("click", e => {
  const b = e.target.closest("[data-fold]"); if (!b) return;
  const box = b.previousElementSibling, open = !box.classList.contains("open"), id = b.dataset.fold, n = box.querySelectorAll(".lab.more").length;
  box.classList.toggle("open", open); open ? FOLD_OPEN.add(id) : FOLD_OPEN.delete(id);
  b.setAttribute("aria-expanded", open);
  b.textContent = open ? `Fewer ${b.dataset.what}s` : b.dataset.closed;
  if (open) box.querySelector(".lab.more")?.focus({ preventDefault: true });
});
// Enter or Space on a focused bar label (or tile) that acts: the same as a click
document.addEventListener("keydown", e => {
  if ((e.key !== "Enter" && e.key !== " ") || e.target.matches("a, button, input, select, textarea, summary, tr")) return;
  if (!e.target.matches("[tabindex][data-go], [tabindex][data-mixsel]")) return;
  e.preventDefault(); e.target.click();
});
function columns(items) {
  const m = Math.max(...items.map(i => i.value), 1);
  const every = Math.ceil(items.length / 12);
  return `<div class="cols">${items.map(i => `<div class="c${i.go ? ` go" data-go="${esc(JSON.stringify(i.go))}` : ""}" style="height:${i.value / m * 100}%" data-tip="${esc(i.label)}: ${i.value}${i.go ? "\nClick to show these tracks" : ""}"></div>`).join("")}</div>
    <div class="cols-x">${items.map((i, k) => `<span>${k % every ? "" : esc(i.short ?? i.label)}</span>`).join("")}</div>`;
}
function table(cols, rows, { onRow, rowAttr } = {}) {
  return `<div class="tablewrap"><table><thead><tr>${cols.map(c => `<th class="${c.r ? "r" : ""}">${c.raw ? c.h : esc(c.h)}</th>`).join("")}</tr></thead>
    <tbody>${rows.map((r, i) => `<tr ${rowAttr ? rowAttr(r, i) : ""}>${cols.map(c => `<td class="${c.r ? "r num" : ""}">${c.f(r)}</td>`).join("")}</tr>`).join("")}</tbody></table></div>`;
}

// Simple / Full (stage 16, "mode" in settings.json): Simple folds the cards a tab doesn't need every day into one
// closed "Details" fold at its end and hides the Files tab; Full shows everything open. Nothing is turned off.
const SIMPLE = () => S.libs?.mode === "simple";
const FOLDS = new Set();  // Details folds opened on this visit, by tab: still open when the tab draws again
// on Simple: `html` (cards named `names`) inside the tab's Details fold (Setup's is "More"); on Full: `html` as it is
function details(key, names, html, label = "Details") {
  if (!SIMPLE()) return html;
  return `<details class="more" data-more="${esc(key)}" ${FOLDS.has(key) ? "open" : ""}><summary>${esc(label)} <span class="hint">${names.length} more: ${names.map(esc).join(" · ")}</span></summary>${html}</details>`;
}
document.addEventListener("toggle", e => { const k = e.target.dataset?.more; if (k) { if (e.target.open) FOLDS.add(k); else FOLDS.delete(k); } }, true);
function modeSwitch() {
  const w = $("#modesw"), simple = SIMPLE();
  w.hidden = !S.libs?.mode;
  w.querySelectorAll("button").forEach(b => b.classList.toggle("on", (b.dataset.mode === "simple") === simple));
  document.querySelector('#nav a[href="#files"]')?.toggleAttribute("hidden", simple);  // its files still open from Mixes
}
$("#modesw").onclick = async e => {
  const b = e.target.closest("button[data-mode]");
  if (!b || b.classList.contains("on") || !S.libs) return;
  const was = S.libs.mode;
  S.libs.mode = b.dataset.mode;
  modeSwitch();
  if (!SNAP) {  // a snapshot switches only itself
    try { await postJSON("/api/mode", { mode: b.dataset.mode }); }
    catch (err) {
      S.libs.mode = was; modeSwitch();
      $("#main").insertAdjacentHTML("afterbegin", `<div class="err" style="margin-bottom:16px">Couldn't save Simple / Full: ${esc(err.message)}</div>`);
      return;
    }
  }
  const y = scrollY;
  await route();
  scrollTo(0, Math.min(y, document.documentElement.scrollHeight));
};

// tooltip: follows the mouse; on keyboard focus it sits under the element; a tap shows it, and a second tap or a
// tap elsewhere hides it (docs/UX.md L5). Escape hides it.
const tip = $("#tip");
let tipFor = null, tipPlaced = false, touchAt = 0;
const hideTip = () => { tip.style.display = "none"; tipFor = null; tipPlaced = false; };
function showTip(el, under) {
  tipFor = el; tipPlaced = under; tip.textContent = el.dataset.tip; tip.style.display = "block";
  if (!under) return;
  const r = el.getBoundingClientRect(), x = Math.max(8, Math.min(r.left, innerWidth - tip.offsetWidth - 8));
  tip.style.left = x + "px"; tip.style.top = (r.bottom + 6 + tip.offsetHeight > innerHeight ? r.top - tip.offsetHeight - 6 : r.bottom + 6) + "px";
}
document.addEventListener("pointerdown", e => {
  if (e.pointerType === "mouse") return;
  touchAt = Date.now();
  const el = e.target.closest("[data-tip]");
  if (!el || el === tipFor) hideTip(); else showTip(el, true);
}, true);
document.addEventListener("focusin", e => {
  const el = e.target.closest?.("[data-tip]");
  if (el && e.target.matches(":focus-visible")) showTip(el, true); else if (tipPlaced && el !== tipFor) hideTip();  // a tap focuses what it showed
});
document.addEventListener("focusout", e => { if (tipPlaced && tipFor?.contains(e.target) && Date.now() - touchAt > 800) hideTip(); });
document.addEventListener("keydown", e => { if (e.key === "Escape" && tipFor) hideTip(); });
addEventListener("scroll", () => { if (tipPlaced) hideTip(); }, { capture: true, passive: true });
addEventListener("hashchange", hideTip);
document.addEventListener("mouseover", e => {
  if (Date.now() - touchAt < 800) return;  // the mouse events a tap also fires
  const el = e.target.closest("[data-tip]");
  if (!el) { if (!tipPlaced) hideTip(); return; }
  showTip(el, false);
});
document.addEventListener("mousemove", e => {
  if (tip.style.display !== "block" || tipPlaced || Date.now() - touchAt < 800) return;
  const x = Math.max(8, Math.min(e.clientX + 14, innerWidth - tip.offsetWidth - 8)), y = e.clientY + 16 + tip.offsetHeight > innerHeight ? e.clientY - tip.offsetHeight - 10 : e.clientY + 16;
  tip.style.left = x + "px"; tip.style.top = y + "px";
});

// theme: follow the system → light → dark → system
const THEMES = { "": ["◐", "Theme: follows your system (click for light)"], light: ["☀", "Theme: light (click for dark)"], dark: ["☾", "Theme: dark (click to follow your system)"] };
function themeButton() { const [icon, tipText] = THEMES[document.documentElement.dataset.theme] || THEMES[""]; $("#theme").textContent = icon; $("#theme").dataset.tip = tipText; $("#theme").setAttribute("aria-label", tipText); }
$("#theme").onclick = () => {
  const root = document.documentElement, next = { light: "dark", dark: "" }[root.dataset.theme] ?? "light";
  if (next) root.dataset.theme = next; else delete root.dataset.theme;
  try { if (next) localStorage.setItem("ta-theme", next); else localStorage.removeItem("ta-theme"); } catch (e) {}
  themeButton(); tip.textContent = $("#theme").dataset.tip;
};
themeButton();


// ---------- keys (docs/UX.md A2) ----------
// One router for the page-wide keys: / searches, G then a letter switches tab, J / K walk a track list (the open
// panel follows), ? shows the list of keys. The rows' own keys are on the Tracks table (tracks.js), the panel's in
// deck.js. None acts while typing in a field, over a dialog, or with ⌘ / Ctrl / Alt held (the browser's own).
// The list's switch turns these off ("ta-keys" = "off"); the rows' and the panel's keys stay.
const GO_KEYS = { KeyO: "overview", KeyT: "tracks", KeyH: "hype", KeyC: "colours", KeyV: "tempo", KeyM: "mixes", KeyF: "files", KeyS: "setup" };
let keysOn = true;
try { keysOn = localStorage.getItem("ta-keys") !== "off"; } catch (e) {}
let gAt = 0;  // when G was pressed: the next key within 1.5 s picks the tab
const typing = el => !!el?.closest?.("input, textarea, select, [contenteditable]");
const panelOpen = () => $("#drawer").classList.contains("open");
document.addEventListener("keydown", e => {
  if (e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey || typing(e.target) || document.querySelector("dialog[open]")) return;
  const g = gAt && Date.now() - gAt < 1500; gAt = 0;
  if (e.key === "Enter" && e.target.matches?.("#main tr[data-path]") && !e.target.closest("#ttable")) {  // a focused row in another list: open it
    e.preventDefault(); openTrack(e.target.dataset.path); return;
  }
  if (!keysOn) return;
  if (g && GO_KEYS[e.code] && !e.shiftKey) { e.preventDefault(); goTab(GO_KEYS[e.code]); }
  else if (e.key === "?") { e.preventDefault(); keySheet(); }
  else if (e.key === "/") { e.preventDefault(); focusSearch(); }
  else if (e.code === "KeyG" && !e.shiftKey) gAt = Date.now();
  else if ((e.code === "KeyJ" || e.code === "KeyK") && !e.shiftKey && stepRow(e.code === "KeyJ" ? 1 : -1)) e.preventDefault();
});
function goTab(page) {
  if (SNAP && (page === "files" || page === "setup")) return;  // a snapshot has neither
  if (location.hash.slice(1).split("/")[0] !== page) location.hash = "#" + page;
}
async function focusSearch() {  // the Tracks search (the header's field from L2 on)
  if (location.hash.slice(1).split("/")[0] !== "tracks") location.hash = "#tracks";
  for (let i = 0; i < 150 && !$("#f-q"); i++) await new Promise(ok => setTimeout(ok, 20));
  $("#f-q")?.focus(); $("#f-q")?.select();
}
// the next (1) or previous (-1) track in the list on screen: focused, and opened when the panel is open
function stepRow(dir) {
  const r = S.stepRow?.(dir);  // the Tracks table: through every row the filters pass, drawn or not
  if (r != null) return r;
  const rows = [...document.querySelectorAll("#main tr[data-path]")];
  if (!rows.length) return false;
  const open = panelOpen() ? $("#drawer").dataset.path : null;
  let at = rows.indexOf(document.activeElement?.closest?.("tr[data-path]"));
  if (at < 0 && open) at = rows.findIndex(r => r.dataset.path === open);
  const tr = rows[at < 0 ? 0 : Math.max(0, Math.min(rows.length - 1, at + dir))];
  if (!tr.hasAttribute("tabindex")) tr.tabIndex = -1;
  tr.focus({ preventScroll: true }); tr.scrollIntoView({ block: "nearest" });
  if (open && open !== tr.dataset.path) openTrack(tr.dataset.path);
  return true;
}
const KEY_LIST = () => [
  ["Anywhere", [[["/"], "Search tracks"], [["G", "then", "O", "T", "H", "C", "V", "M", ...(SNAP ? [] : SIMPLE() ? ["S"] : ["F", "S"])],
    `Go to a tab by its letter: Overview, Tracks, Hype, Colours, Tempo view (V), Mixes${SNAP ? "" : SIMPLE() ? ", Setup" : ", Files, Setup"}`], [["?"], "This list"]]],
  ["A list of tracks", [[["J", "K"], "Next / previous track (with the panel open, it follows)"], [["↓", "↑"], "The same, on the Tracks tab"],
    [["Page Up", "Page Down", "Home", "End"], "A screen up or down, the first or last (Tracks)"], [["Enter"], "Open the track's panel"], ...(SNAP ? [] : [[["X"], "Tick the track (Tracks)"]])]],
  ["Track panel", [[["Space"], "Play / pause"], [["1", "…", "8"], "Jump to hot cue 1–8"], ...(SNAP ? [] : [[["C"], "Add a cue where it plays"]]),
    [["←", "→"], "Back / forward a bar (with Shift: 8 bars)"], [["Esc"], "Close the panel"]]],
];
function keySheet() {
  let d = $("#keysheet");
  if (!d) { d = document.createElement("dialog"); d.id = "keysheet"; d.className = "write keysheet"; d.setAttribute("aria-labelledby", "keysheet-h"); document.body.append(d); }
  const k = ks => ks.map(x => x === "then" || x === "…" ? `<span class="dim">${x}</span>` : `<kbd>${esc(x)}</kbd>`).join(" ");
  d.innerHTML = `<h3 id="keysheet-h">Keyboard keys</h3><dl>${KEY_LIST().map(([h, rows]) => `<dt class="sec"><h4>${h}</h4></dt>${rows.map(([ks, what]) => `<dt>${k(ks)}</dt><dd>${what}</dd>`).join("")}`).join("")}</dl>
    <label class="keys-on"><input type="checkbox" id="keys-on" ${keysOn ? "checked" : ""}> Single-key shortcuts anywhere on the page: <span><kbd>/</kbd> <kbd>G</kbd> <kbd>J</kbd> <kbd>K</kbd> <kbd>?</kbd></span></label>
    <div class="small muted">Off: only the track list's and the panel's keys work, and this list opens from <b>Keyboard keys</b> at the foot of the page. None of them acts while you type in a field.</div>
    <div class="ea"><button class="primary" id="keys-close">Close</button></div>`;
  d.querySelector("#keys-on").onchange = e => { keysOn = e.target.checked; try { if (keysOn) localStorage.removeItem("ta-keys"); else localStorage.setItem("ta-keys", "off"); } catch (err) {} };
  d.querySelector("#keys-close").onclick = () => d.close();
  d.onclick = e => { if (e.target === d) d.close(); };  // a click on the backdrop
  hideTip(); d.showModal(); d.querySelector("#keys-close").focus({ preventScroll: true }); d.scrollTop = 0;  // the list's start in view on a phone
}
document.addEventListener("click", e => { if (e.target.closest("[data-keys]")) { e.preventDefault(); keySheet(); } });
