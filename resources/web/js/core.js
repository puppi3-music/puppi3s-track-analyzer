const COLOURS = ["Red", "Orange", "Yellow", "Green", "Blue", "Violet", "Magenta"];
const DJ = () => S.libs?.app_name || "Traktor";  // the DJ app chosen on the Setup tab
const S = { lib: "native", libs: null, tracks: {}, trackSort: { key: "track", dir: 1 }, page: "overview" };
try { S.lib = localStorage.getItem("ta-lib") || "native"; } catch (e) {}
try { const t = localStorage.getItem("ta-theme"); if (t) document.documentElement.dataset.theme = t; } catch (e) {}  // the mode: light, dark or (none) the system's
// View → Theme (style.css' blocks): none picked, or one this version doesn't know, is Midnight
// [id, name, light swatch, dark swatch]: the swatch is the look's --bg --surface --bar --h3 --h6 --h9 (copied from style.css)
const LOOKS = [
  ["midnight", "Midnight", "#eef1f8 #f8f9fd #5560e0 #babff2 #7e87e8 #454eb7", "#0a0f1e #111830 #8b96ff #2f3367 #4a51a2 #8691ff"],
  ["graphite", "Graphite", "#f6f6f4 #fcfcfb #2a78d6 #c3d7f0 #6699da #1f61b8", "#111110 #1a1a19 #3987e5 #20395c #2f63a4 #5b9ef0"],
  ["puppi3", "Puppi3", "#fff6ee #ffffff #ff1a75 #f4b5da #c973d1 #6f3fb3", "#140c1f #1d1330 #ff1a75 #622144 #894483 #b981ef"],
  ["studio", "Studio", "#f4f0e8 #fbf9f4 #0f8a80 #99cdc9 #3da098 #0b645d", "#161412 #1f1c19 #3cbfb3 #11413d #1b655e #42b7ac"],
  ["goth", "Goth Girl", "#f3eff1 #fbf9fa #a3123f #deb7c8 #b478a7 #7e3f94", "#0c0a0d #151116 #d6335f #631739 #912f7f #b981d0"],
  ["baddie", "Goth Baddie", "#ebecef #f9f9fb #d4009b #eeaec2 #df5a9c #ac0275", "#050506 #0e0e11 #ff2bc2 #690e2b #ac1a67 #ff44ce"],
  ["bubblegum", "Bubblegum", "#fdeef6 #ffffff #e0218a #fab1d8 #e561ac #aa156c", "#1c0717 #280b21 #ff5cb8 #681543 #a22d6f #fc63b9"],
  ["contrast", "High contrast", "#ffffff #ffffff #0040c0 #c1d1f0 #86a4e1 #0037a6", "#000000 #000000 #ffd60a #312a02 #544603 #d7b408"],
];
try { const p = localStorage.getItem("ta-look"); if (LOOKS.some(([id]) => id === p)) document.documentElement.dataset.look = p; } catch (e) {}

// ---------- helpers ----------
const $ = (s, el = document) => el.querySelector(s);
const esc = v => String(v ?? "").replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
const fmt = (v, d = 2) => v == null || v === "" ? "–" : typeof v === "number" ? (Number.isInteger(v) ? String(v) : v.toFixed(d)) : esc(v);
const pct = v => v == null ? "–" : Math.round(v * 100) + "%";
// a colour and its neighbours on the scale: "Blue–Magenta" for Violet, "Red–Orange" for Red
const nearRange = c => { const i = COLOURS.indexOf(c); return i < 0 ? c : `${COLOURS[Math.max(0, i - 1)]}–${COLOURS[Math.min(COLOURS.length - 1, i + 1)]}`; };
const mmss = s => { if (s == null) return "–"; const t = Math.round(s); return `${Math.floor(t / 60)}:${String(t % 60).padStart(2, "0")}`; };  // 59.6 s is 1:00, not 0:60
const sw = (c, predicted) => c ? `<span class="sw sw-${esc(c)}${predicted ? " pred" : ""}"></span>` : "";
const colour = (c, predicted, say) => c ? `<span class="colour" data-tip="${say || (predicted ? "Predicted by the colour model (not set by you)" : `Your colour in ${DJ()}`)}">${sw(c, predicted)}${esc(c)}${predicted ? "?" : ""}</span>` : `<span class="dim">–</span>`;
// title and artist, the file name on hover (docs/UX.md L4); a track without a title shows its file
// tip: the artist and file in a tooltip instead (Tracks' compact rows hide the artist line, docs/UX.md A9)
// art: its cover beside them (docs/UX.md L4)
const trackName = (t, tip, art = true) => { const file = t.filename || t.file || "", say = tip && [t.artist, t.title && file].filter(Boolean).join(" · ");
  return `<div class="trk${art ? " arted" : ""}"${say ? ` data-tip="${esc(say)}"` : t.title && file ? ` title="${esc(file)}"` : ""}>${art ? artTile(t) : ""}<div><div class="t">${esc(t.title || file)}</div>${t.artist ? `<div class="a">${esc(t.artist)}</div>` : ""}</div></div>`; };
// A track's cover, over a tile in its colour with its initials: what shows until the cover loads, for a track without
// one, and in a snapshot. View's Cover art hides them all (data-art on <html>; a lazy picture that's hidden isn't fetched).
// COVER: path -> true (it loaded: a redraw shows it at once, with no initials before it) or false (it has none).
const COVER = new Map();
function artTile(t, size = "") {
  const c = ART.tint(t, COLOURS), i = ART.initials(t), has = SNAP || !t.path ? false : COVER.get(t.path);
  return `<span class="art ${size}${c ? ` art-${c}` : ""}" aria-hidden="true" data-i="${esc(i)}">${has ? "" : esc(i)}${has === false ? ""
    : `<img src="/api/art?${esc(new URLSearchParams({ path: t.path }))}" data-cover="${esc(t.path)}" alt="" draggable="false" fetchpriority="low" ${has ? `decoding="sync"` : `loading="lazy" decoding="async"`}>`}</span>`;
}
document.addEventListener("load", e => { const p = e.target.dataset?.cover; if (p) COVER.set(p, true); }, true);
document.addEventListener("error", e => { const p = e.target.dataset?.cover; if (!p) return; COVER.set(p, false); const el = e.target.parentNode; if (el) el.textContent = el.dataset.i; }, true);
let COVERS = true;  // per browser, as the rows
try { COVERS = localStorage.getItem("ta-art") !== "off"; } catch (e) {}
if (!COVERS) document.documentElement.dataset.art = "off";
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
  .replace(/\. Run: +dj-track-analyzer colors train/, ": learn your colours on the Setup tab.")
  .replace(/\. Run: +dj-track-analyzer cues train/, ": learn your cue points on the Setup tab.")
  .replace(/\. Run: +dj-track-analyzer cues scan/, ": listen to your tracks on the Setup tab.")
  .replace(/\. Run: +dj-track-analyzer tempo scan --bpm \d+/, ": scan it on the Setup tab.")
  .replace(/\. Make one with: dj-track-analyzer tempo scan --bpm \S+\s*\(or plan without --tempo: [^)]*\)/, ": scan it on the Setup tab.")
  .replace(/Switch it back: dj-track-analyzer tempo native --lexicon/, "Switch it back on the Tempo view tab")
  .replace(/\. Run: +dj-track-analyzer setup/, ": download them on the Setup tab.")
  .replace(/\. Run `dj-track-analyzer (setup|tag|scan [^`]*)`(?: and `tag`)?(?: first)?\./, (_, c) => c === "setup" ? ": download them on the Setup tab." : c === "tag" ? ": write them on the Setup tab." : ": scan your music on the Setup tab.")
  .replace(/,? or pass --nml \S+/, "")
  .replace(/ live in first: dj-track-analyzer scan <folder>/, " live in first, on the Setup tab.")
  .replace(/(Train your own first|Retrain it): dj-track-analyzer colors train/, "$1 on the Setup tab.")
  .replace(/ \(or `dj-track-analyzer setup`\)/, "")
  .replace(/(also scanned|scanned tracks): dj-track-analyzer scan --traktor/, "$1 (Setup tab).")
  .replace(/ in the web page \(dj-track-analyzer web\)/, " in a track's panel (Tracks tab)")
  .replace(/ on the page, or: dj-track-analyzer tempo native\)/, " on the Tempo view tab)")
  .replace(/Switch back first: dj-track-analyzer tempo native(?: --lexicon)?/, "Switch back first: Switch … back to normal on the Tempo view tab");
const LOCK = `<svg width="11" height="12" viewBox="0 0 11 12" aria-hidden="true"><rect x="1" y="5" width="9" height="7" rx="1.5" fill="currentColor"/><path d="M3 5V3.5a2.5 2.5 0 0 1 5 0V5" stroke="currentColor" stroke-width="1.5" fill="none"/></svg>`;
const lock = what => `<span class="lock" data-tip="${what} held: kept as it is when writing to files, ${DJ()} or Lexicon">${LOCK}</span>`;
const GUESS_TIP = () => `The app guessed this colour into ${DJ()} and nobody has checked it yet, so the colour model doesn't learn from it. Change it in ${DJ()}, or mark it right here, and it counts as yours.`;
const guessMark = () => `<span class="guess" data-tip="${GUESS_TIP()}">?</span>`;
if (SNAP) {
  $("#mode").innerHTML = `· snapshot<span class="snapdate"> of ${esc(SNAP.made)}</span>`; $("#mode").dataset.tip = `A snapshot of ${SNAP.made}: it can't change anything`;
  document.querySelector('#nav a[href="#files"]').remove();
  document.querySelector('#nav a[href="#upkeep"]').remove();
  document.querySelector('#nav a[href="#setup"]').remove();
  document.querySelector("footer [data-guide]").href = "https://puppi3-music.github.io/puppi3s-track-analyzer/";  // no server behind it
} else { $("#mode").textContent = "· local"; $("#mode").className = "local"; }
function snapHype(h, p) {
  const src = p.gems == 1 ? h.gems : p.least == 1 ? h.least : h.most;
  if (src.error) return src;
  const keys = p.key ? camelotNeighbours(p.key) : null, bpm = p.bpm ? +p.bpm : null, tol = +(p.tolerance || 4);
  const tracks = src.tracks.filter(t => (!p.colour || (t.colour || "").toLowerCase() === p.colour.toLowerCase())
    && (!bpm || (t.bpm && Math.abs(t.bpm - bpm) <= bpm * tol / 100)) && (!keys || keys.includes(t.camelot)));
  if (p.gems == 1 && p.least == 1) tracks.sort((a, b) => a.hype - b.hype);  // the gems come most hype first; ties as they were
  const filters = [p.colour && `colour ${p.colour}`, bpm && `BPM ${bpm} ±${tol}%`, keys && `Camelot ${keys.join(", ")}`,  // as the server words it: the page rewords (keysIn)
    p.gems == 1 && "gems: hype 8+ but 4 stars or fewer, or played at most once"].filter(Boolean);
  return { scored: src.scored, matches: tracks.length, showing: tracks.length, order: p.least == 1 ? "least hype first" : "most hype first",
    filters: filters.length ? filters : ["none"], tracks };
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
      const by = new Map(D.tracks[lib].tracks.map(t => [t.path, t])), me = by.get(p.path);
      const show = ts => ts.map(t => ({ ...t, bpm: t.mix_bpm, camelot: t.mix_camelot }));
      // the panel's wheel: every key within the list's 4% and genre (a snapshot's are fixed), as mix_wheel in colledit.rs
      const bpmOf = t => t.traktor_bpm || t.bpm, low = g => (g || "").toLowerCase(), g = low(me?.my_genre || me?.genre), b = me && bpmOf(me);
      const pool = b ? D.tracks[lib].tracks.filter(t => t !== me && t.type === "track" && (!t.error || t.error.startsWith("tags:")) && bpmOf(t) && Math.abs(bpmOf(t) - b) <= b * .04
        && (!g || [t.genre, t.genre_2, t.my_genre].map(low).includes(g))) : [];
      const keys = {}; for (const t of pool) if (t.mix_camelot) keys[t.mix_camelot] = (keys[t.mix_camelot] || 0) + 1;
      if (p.key) { const ts = pool.filter(t => t.mix_camelot === p.key).sort((x, y) => bpmOf(x) - bpmOf(y)); return { rule: sg.rule.replace(/Camelot [^g]*?(?=, genre|$)/, `Camelot ${p.key}`), matches: ts.length, keys, tracks: show(ts.slice(0, 30)) }; }
      return { rule: sg.rule, matches: sg.matches, keys, tracks: show(sg.paths.map(x => by.get(x)).filter(Boolean)) };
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
  for (const list of Object.values(S.tracks)) for (const t of list) if (set.has(t.path) && t.colour_review) { if (action && !COLOURS.includes(action)) t.colour_review.marked = action; else delete t.colour_review.marked; }
  for (const t of S.tracks.native || []) if (set.has(t.path)) { if (COLOURS.includes(action) && t.traktor_color !== action) t.colour_set = action; else delete t.colour_set; }  // a colour picked by hand (A5)
  navCounts();  // the tray, and the Tracks tab's dot
  if (S.page === "colours") S.colourMarked?.(paths, action);
}
// A colour held or let go: the review leaves held tracks out (held_colour, colour_review), so the lists are read again
function colourHeld() { S.tracks = {}; trayDraw(); }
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
  if (!r.ok) {
    // the tempo view on screen may be gone (deleted since): loadLibs then goes back to Own BPM
    if (r.status === 409 && params.lib && params.lib !== "native" && params.lib === S.lib) await loadLibs().catch(() => {});
    throw new Error(forPage(d?.error || `The server answered ${r.status} ${r.statusText}`));  // worded here: most places show e.message as it is
  }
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
const errBox = e => `<div class="err">${esc(forPage(e.message || e))}${SNAP ? "" : ` <button style="margin-left:8px" onclick="route()">Retry</button>`}</div>`;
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
    <div class="lab${more(k)}${go(i)}" title="${esc(i.label)}"${role(i)}>${colourLabels ? sw(i.label) : ""}<span>${esc(i.label)}</span></div>
    <div class="track row-h${more(k)}${go(i)}" data-tip="${tipOf(i)}"><div class="fill${colourLabels ? ` tc sw-${esc(i.label)}` : ""}" style="width:${Math.max(0, (i.value || 0) / m * 100)}%"></div></div>
    <div class="val${more(k)}">${i.valText ?? fmtVal(i.value)}</div>`).join("")}</div>${from < items.length ? `
    <button class="bars-more" data-fold="${esc(fold.id)}" data-what="${esc(fold.what)}" data-closed="${esc(closed)}" aria-expanded="${open}">${open ? `Fewer ${esc(fold.what)}s` : esc(closed)}</button>` : ""}`;
}
document.addEventListener("click", e => {
  const b = e.target.closest(".bars-more[data-fold]"); if (!b) return;  // not the track panel's folds, which have a data-fold too
  const box = b.previousElementSibling, open = !box.classList.contains("open"), id = b.dataset.fold, n = box.querySelectorAll(".lab.more").length;
  box.classList.toggle("open", open); open ? FOLD_OPEN.add(id) : FOLD_OPEN.delete(id);
  b.setAttribute("aria-expanded", open);
  b.textContent = open ? `Fewer ${b.dataset.what}s` : b.dataset.closed;
  if (open) box.querySelector(".lab.more")?.focus({ preventScroll: true });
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
  // the whole column takes the click and the focus, so a low bar is as easy to hit as a high one; an empty one has no bar
  return `<div class="cols">${items.map(i => { const say = `${esc(i.label)}: ${plural(i.value, "track")}`;
    return `<div class="c${i.go ? ` go" tabindex="0" role="link" aria-label="${say}" data-go="${esc(JSON.stringify(i.go))}` : ""}" data-tip="${say}${i.go ? "\nClick to show these tracks" : ""}">${i.value ? `<i style="height:${i.value / m * 100}%"></i>` : ""}</div>`; }).join("")}</div>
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
// B3 (docs/UX.md): words before numbers on Simple. A score reads as a word compared with the top one: the top
// "mostly", or "mainly" when the next is within 60% of it; the others "nearly as much" (85%+), "a lot" (60%+), "some"
// (30%+), "a little". (Shares of the top alone read "mostly" on nearly every genre of a real mix: the top three sit
// close.) The number stays in the bar's tip and in the card's "How this was measured" fold.
const wordsOf = v => v.map((x, i) => i === 0 ? (v.length < 2 || v[1] / x < 0.6 ? "mostly" : "mainly")
  : x / v[0] >= 0.85 ? "nearly as much" : x / v[0] >= 0.6 ? "a lot" : x / v[0] >= 0.3 ? "some" : "a little");
function scoreWords(values) {  // in any order: worked out highest first, given back in the values' order
  const order = values.map((v, i) => i).sort((a, b) => values[b] - values[a]), sorted = order.map(i => values[i]);
  if (!(sorted[0] > 0)) return values.map(() => "");
  const w = wordsOf(sorted), out = [];
  order.forEach((i, k) => { out[i] = w[k]; });
  return out;
}
// bar items (sorted, highest first) with their word as the value on Simple; Full keeps the numbers
const worded = items => { if (!SIMPLE()) return items; const w = scoreWords(items.map(i => i.value || 0)); return items.map((i, k) => ({ ...i, valText: w[k] })); };
// "Mainly Trance, with nearly as much Tech Trance and some Hard Trance": the top three that aren't "a little"
function scoreSentence(items) {
  const w = scoreWords(items.map(i => i.value || 0)), of = x => x === "a lot" ? "a lot of" : x;
  const parts = items.slice(0, 3).map((i, k) => [w[k], i.label]).filter(([x], k) => k === 0 || x !== "a little");
  if (!parts.length) return "";
  const [first, ...rest] = parts.map(([x, l]) => `${of(x)} <b>${esc(l)}</b>`);
  const tail = rest.length > 1 ? `${rest.slice(0, -1).join(", ")} and ${rest.at(-1)}` : rest[0];
  return `<p class="sentence">${first[0].toUpperCase() + first.slice(1)}${tail ? `, with ${tail}` : ""}</p>`;
}
// "How this was measured" (B3): method notes and decimals in a fold on Simple; on Full they show as they are
const measured = html => !html.trim() ? "" : SIMPLE() ? `<details class="howfold"><summary class="small muted">How this was measured</summary>${html}</details>` : html;
// Jargon with a short definition: a dotted underline, the definition in #tip on hover, keyboard focus or a tap
const GLOSSARY = {
  get camelot() {  // as View → Keys names them (query.js)
    const k = ["8A", "7A", "9A", "8B"].map(x => keyName(x));
    return KEYNOTE === "musical" ? ["circle of fifths", `the 24 keys round a wheel, each a fifth from the next. Keys next to each other (${k[0]} with ${k.slice(1).join(", ")}) mix without clashing. View → Keys picks Camelot, Open Key or Musical.`]
      : [KEYNOTES[KEYNOTE] || "Camelot", `a key as a number and a letter (${k[0]}). Keys next to each other on the wheel (${k.slice(1).join(", ")}) mix without clashing. View → Keys picks Camelot, Open Key or Musical.`];
  },
  peak: ["Peak", "the highest level of the sound wave, between the recording's samples too (its true peak, so it can be over 0 dB). Streaming guides recommend -1 dB or lower."],
  lufs: ["LUFS", "loudness as the ear hears it, over the whole recording. 0 is the loudest; −8 is louder than −14."],
  lu: ["LU", "loudness units. The range says how far the loudness moves between the quiet and the loud parts: small is steady."],
  hype: ["hype", "1 to 10 within your collection: how much rave sound and energy a track has, from the last scan."],
  gap: ["gap", "how many colours apart your colour and what the track sounds like are, on your scale from Red to Magenta."],
  confidence: ["confidence", "how sure the colour model is of what it hears, from 0 to 100%."],
  tempo: ["tempo view", "every track as heard sped up or slowed to one tempo, the way you play them. Made on the Tempo view tab."],
};
const term = (key, text) => `<span class="term" tabindex="0" data-tip="${esc(`${GLOSSARY[key][0]}: ${GLOSSARY[key][1]}`)}">${esc(text ?? GLOSSARY[key][0])}</span>`;
document.addEventListener("toggle", e => { const k = e.target.dataset?.more; if (k) { if (e.target.open) FOLDS.add(k); else FOLDS.delete(k); } }, true);
function modeSwitch() {  // the mode beside View (Q1); Files has no tab on Simple
  $("#viewnow").textContent = S.libs?.mode ? ` · ${SIMPLE() ? "Simple" : "Full"}` : "";
  document.querySelector('#nav a[href="#files"]')?.toggleAttribute("hidden", SIMPLE());  // its files still open from Mixes
  viewFill(); fitHeader();
}
async function setMode(mode) {
  if (!S.libs?.mode || S.libs.mode === mode) return;
  const was = S.libs.mode;
  S.libs.mode = mode;
  modeSwitch();
  if (!SNAP) {  // a snapshot switches only itself
    try { await postJSON("/api/mode", { mode }); }
    catch (err) {
      S.libs.mode = was; modeSwitch();
      $("#main").insertAdjacentHTML("afterbegin", `<div class="err" style="margin-bottom:16px">Couldn't save Simple / Full: ${esc(err.message)}</div>`);
      return;
    }
  }
  const y = scrollY;
  await route();
  scrollTo(0, Math.min(y, document.documentElement.scrollHeight));
}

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

// ---------- header (docs/UX.md L2) ----------
// One row: the name, the tabs, the Tracks search and View. View holds what the page shows (a tempo view), Simple /
// Full, the Tracks rows (A9), cover art (L4), the theme and light/dark, Export snapshot and the key list: rows of real buttons, ↑ ↓ between rows,
// ← → along one, Escape closes. When the row would wrap, fitHeader() folds the name to the logo (.tight).
function setTheme(t) {  // "" follows the system
  const root = document.documentElement;
  if (t) root.dataset.theme = t; else delete root.dataset.theme;
  try { if (t) localStorage.setItem("ta-theme", t); else localStorage.removeItem("ta-theme"); } catch (e) {}
  viewFill();
}
function setLook(p) {  // kept even when it's the default, so a later default doesn't move it
  if (!LOOKS.some(([id]) => id === p)) return;
  document.documentElement.dataset.look = p;
  try { localStorage.setItem("ta-look", p); } catch (e) {}
  viewFill();
}
function setLib(id) {
  const bpm = S.page === "tempo" && S.libs?.libraries.find(l => l.id === id)?.bpm;  // the Tempo view tab shows it too
  if (S.lib === id && !bpm) return;
  if (bpm) history.replaceState(null, "", "#tempo/" + bpm);
  S.lib = id; try { localStorage.setItem("ta-lib", id); } catch (e) {}
  viewFill(); route();
}
let ROWS = "comfortable";  // the Tracks table's rows, per browser beside its columns (ta-cols)
try { if (localStorage.getItem("ta-rows") === "compact") ROWS = "compact"; } catch (e) {}
const COMPACT = () => ROWS === "compact";
function setRows(v) {
  ROWS = v; try { if (v === "compact") localStorage.setItem("ta-rows", v); else localStorage.removeItem("ta-rows"); } catch (e) {}
  viewFill(); if ($("#ttable")) S.redrawTracks?.();
}
function setCovers(on) {
  COVERS = on; if (on) delete document.documentElement.dataset.art; else document.documentElement.dataset.art = "off";
  try { if (on) localStorage.removeItem("ta-art"); else localStorage.setItem("ta-art", "off"); } catch (e) {}
  viewFill();
}
function setKeynote(v) {  // View → Keys: how the page names keys (query.js); everything drawn again in it
  if (!KEYNOTES[v] || v === KEYNOTE) return;
  KEYNOTE = v; try { if (v === "camelot") localStorage.removeItem("ta-keynote"); else localStorage.setItem("ta-keynote", v); } catch (e) {}
  viewFill(); route(); if (openWant) reopen(openWant);
}
let viewMenu = null;
// View → Theme: a tile per look, a small picture of it in the mode now showing (style.css .looks swaps --l* for --d*).
// Rows as even as they go, at most 4 a row, the longer rows first (8 → 4 4, 9 → 3 3 3, 10 → 4 3 3, 17 → 4 4 3 3 3)
function lookRows(n) {
  const rows = Math.ceil(n / 4), each = Math.floor(n / rows);
  return Array.from({ length: rows }, (_, i) => each + (i < n % rows ? 1 : 0));
}
// each row its own centred strip; a tile is one column of the longest row wide, so a shorter row centres under it
function lookHtml(on) {
  const sizes = lookRows(LOOKS.length), tile = ([id, name, l, d]) => {
    const v = [...l.split(" ").map((c, i) => `--l${i}: ${c}`), ...d.split(" ").map((c, i) => `--d${i}: ${c}`)].join("; ");
    return `<button role="menuitemradio" aria-checked="${id === on}" class="look${id === on ? " on" : ""}" data-look="${id}" style="${v}"><span class="pic" aria-hidden="true"><i></i><b></b><b></b><b></b></span>${esc(name)}</button>`;
  };
  let at = 0;
  return `<div class="vrow" role="group" aria-label="Theme"><span aria-hidden="true">Theme</span><div class="looks" style="--cols: ${sizes[0] || 1}">${sizes.map(k =>
    `<div class="lrow">${LOOKS.slice(at, at += k).map(tile).join("")}</div>`).join("")}</div></div>`;
}
function viewHtml() {
  const L = S.libs, seg = (key, label, opts, on, note = "") => `<div class="vrow" role="group" aria-label="${label}"><span aria-hidden="true">${label}</span>
    <div class="seg-toggle">${opts.map(([v, text]) => `<button role="menuitemradio" aria-checked="${v === on}" class="${v === on ? "on" : ""}" data-${key}="${esc(v)}">${text}</button>`).join("")}</div>${note ? `<div class="note">${note}</div>` : ""}</div>`;
  return (L?.libraries?.length > 1 ? seg("lib", "This page shows", L.libraries.map(l => [l.id, l.bpm ? `${esc(l.bpm)} BPM` : "Own BPM"]), S.lib,
      `On Overview, Tracks and Hype.${SNAP ? "" : ` ${esc(VIEWAPP())} has ${L.loaded_view ? `the ${esc(L.loaded_view)} BPM view` : "no tempo view"} loaded.`}`) : "")
    + (L?.mode ? seg("mode", "Mode", [["simple", "Simple"], ["full", "Full"]], L.mode, "Simple folds the rest of each tab under Details.") : "")
    + seg("rows", "Track rows", [["comfortable", "Comfortable"], ["compact", "Compact"]], ROWS, "Compact: one line a track; the rest shows on hover.")
    + seg("keynote", "Keys", Object.entries(KEYNOTES), KEYNOTE, `${["8A", "1m", "Am"].join(", ")}: the wheel and every key on the page. Typing a key takes any of them.`)
    + seg("art", "Cover art", [["on", "Show"], ["off", "Hide"]], COVERS ? "on" : "off")
    + lookHtml(document.documentElement.dataset.look || "midnight")
    + seg("theme", "Light or dark", [["", "System"], ["light", "Light"], ["dark", "Dark"]], document.documentElement.dataset.theme || "")
    + `<div class="sep" role="separator"></div>`
    + (SNAP ? "" : `<a class="vitem" role="menuitem" href="/export" download>Export snapshot<span class="small muted">every tab in one HTML file</span></a>`)
    + (SNAP ? "" : `<a class="vitem" role="menuitem" href="/guide/" target="_blank" rel="noopener">Guide<span class="small muted">how to do each thing</span></a>`)
    + `<button class="vitem" role="menuitem" data-keys>Keyboard keys <kbd>?</kbd></button>`
    + (SNAP ? "" : `<button class="vitem" role="menuitem" data-report>Report a problem…<span class="small muted">with the log, names hidden</span></button>`)
    + (SNAP ? "" : `<button class="vitem" role="menuitem" data-quit>Quit the analyzer<span class="small muted">stops it until you start it again</span></button>`);
}
function viewFill() {  // keeps the keyboard's place across the redraw
  if (!viewMenu?.isConnected) return;
  const f = document.activeElement, at = viewMenu.contains(f) ? [...viewMenu.querySelectorAll("button, a")].indexOf(f) : -1;
  viewMenu.innerHTML = viewHtml();
  if (at >= 0) viewMenu.querySelectorAll("button, a")[at]?.focus();
}
// any menu open now. `keep`: ones to leave. A menu with a close of its own (_close) also tells its button
function closeMenus(keep = "") { document.querySelectorAll(".usemenu").forEach(m => { if (!keep || !m.matches(keep)) m._close ? m._close() : m.remove(); }); }
function viewOpen() {
  closeMenus();
  hideTip();
  const b = $("#viewbtn"), m = viewMenu = document.createElement("div");
  m.className = "usemenu viewmenu"; m.setAttribute("role", "menu"); m.setAttribute("aria-label", "View");
  document.body.append(m); viewFill(); viewPlace();
  b.setAttribute("aria-expanded", "true");
  (m.querySelector("[aria-checked=true]") || m.querySelector("button, a")).focus();
}
function viewPlace() {  // under View, its right edge on View's (a phone: inside the screen)
  if (!viewMenu?.isConnected) return;
  const r = $("#viewbtn").getBoundingClientRect(), m = viewMenu;
  m.style.top = `${r.bottom + 6}px`; m.style.left = `${Math.max(8, Math.min(r.right - m.offsetWidth, innerWidth - m.offsetWidth - 8))}px`;
}
function viewClose(back) {
  if (!viewMenu) return;
  viewMenu.remove(); viewMenu = null;
  $("#viewbtn").setAttribute("aria-expanded", "false");
  if (back) $("#viewbtn").focus();
}
$("#viewbtn").onclick = () => viewMenu?.isConnected ? viewClose() : viewOpen();
$("#viewbtn").onkeydown = e => { if (e.key === "ArrowDown" && !viewMenu?.isConnected) { e.preventDefault(); viewOpen(); } };
document.addEventListener("mousedown", e => { if (viewMenu && !viewMenu.contains(e.target) && !e.target.closest("#viewbtn")) viewClose(); });
addEventListener("resize", () => viewPlace());
document.addEventListener("click", e => {
  const m = e.target.closest(".viewmenu"); if (!m) return;
  const b = e.target.closest("button, a"); if (!b) return;
  const d = b.dataset;
  if ("lib" in d) setLib(d.lib); else if ("mode" in d) setMode(d.mode); else if ("rows" in d) setRows(d.rows); else if ("art" in d) setCovers(d.art === "on"); else if ("keynote" in d) setKeynote(d.keynote); else if ("theme" in d) setTheme(d.theme); else if ("look" in d) setLook(d.look);
  else if ("report" in d) { viewClose(true); reportSheet(); }
  else if ("quit" in d) { viewClose(true); quitApp(); }
  else viewClose();  // Export downloads; Keyboard keys opens its list (the click goes on to its handler)
});
document.addEventListener("keydown", e => {  // before the page-wide keys: none of them acts in the menu
  if (!viewMenu?.isConnected || !viewMenu.contains(e.target)) return;
  const rows = [...viewMenu.querySelectorAll(".vrow, .vitem")], row = e.target.closest(".vrow, .vitem"), at = rows.indexOf(row);
  const into = r => (r.matches(".vitem") ? r : r.querySelector("[aria-checked=true]") || r.querySelector("button")).focus();
  const along = row.matches(".vrow") ? [...row.querySelectorAll("button")] : [row], i = along.indexOf(e.target);
  const go = { ArrowDown: () => into(rows[(at + 1) % rows.length]), ArrowUp: () => into(rows[(at - 1 + rows.length) % rows.length]),
    Home: () => into(rows[0]), End: () => into(rows.at(-1)), ArrowRight: () => along[Math.min(along.length - 1, i + 1)].focus(),
    ArrowLeft: () => along[Math.max(0, i - 1)].focus(), Escape: () => viewClose(true) }[e.key];
  if (e.key === "Tab") { viewClose(true); return; }  // on from View, as the menu weren't there
  if (go) { e.preventDefault(); e.stopPropagation(); go(); }
}, true);
// the name folds to the logo only when the row would wrap (Simple has 7 tabs, a snapshot 6, the chip comes and goes)
function fitHeader() {
  const bar = $(".bar-top"); bar.classList.remove("tight");
  if (innerWidth <= 760) return;
  const rs = [".brand", "#nav", ".hsearch", "#viewbtn"].map(q => $(q).getBoundingClientRect());
  if (Math.max(...rs.map(r => r.top)) >= Math.min(...rs.map(r => r.bottom))) bar.classList.add("tight");
}
new ResizeObserver(fitHeader).observe($("#nav"));
addEventListener("resize", fitHeader);

// ---------- phone (docs/UX.md B6) ----------
// Under 760 px (the stylesheet's one phone width) the tabs move to a bar at the bottom: four tabs and More, whose
// sheet lists the rest from #nav (so Simple's, a snapshot's and the Setup dot carry over). From the bottom up: the
// tab bar, the tray, the selection bar while rows are ticked. stack() measures each into --tab-h, --tray-h and
// --sel-h; each sits on the ones under it, and the page is padded for all three, so none covers content.
const PHONE = matchMedia("(max-width: 760px)");
const TABBAR = ["overview", "tracks", "hype", "mixes"];
function stack() {
  const h = el => el ? el.getBoundingClientRect().height : 0, r = document.documentElement.style;
  const tray = h($("#tray")), sel = PHONE.matches ? h($("#selbar .selbar")) : 0;
  r.setProperty("--head-h", h($("header")) + "px");  // the docked panel starts under it
  r.setProperty("--foot-h", Math.ceil(h($("footer.legal"))) + "px");  // rounded up: what's sized against it stays clear of it
  r.setProperty("--tab-h", (PHONE.matches ? h($("#tabbar")) : 0) + "px");
  r.setProperty("--tray-h", (tray ? tray + 8 : 0) + "px"); r.setProperty("--sel-h", (sel ? sel + 8 : 0) + "px");
}
new ResizeObserver(stack).observe($("header")); new ResizeObserver(stack).observe($("footer.legal")); new ResizeObserver(stack).observe($("#tray")); new ResizeObserver(stack).observe($("#tabbar"));
PHONE.addEventListener("change", () => { document.querySelector("dialog.sheet[open]")?.close(); if (S.page === "tracks" && $("#ttable")) S.redrawTracks?.(); else if (S.page === "hype") S.redrawHype?.(); stack(); });
// A tab's dot is always explained on that tab, with this dot beside the words (a phone has no hover for its tip)
const WHYDOT = `<span class="whydot" aria-hidden="true"></span>`;
// the bar's tab for this page, and the dots of the tabs it carries (More's: any tab in its sheet)
function tabbarSync() {
  const nav = h => document.querySelector(`#nav a[href="${h}"]:not([hidden])`), dot = `<span class="dot" aria-hidden="true"></span>`;
  $("#tabbar").querySelectorAll("a").forEach(a => {
    const h = a.getAttribute("href"), on = h === "#" + S.page;
    a.classList.toggle("on", on); on ? a.setAttribute("aria-current", "page") : a.removeAttribute("aria-current");
    a.querySelector(".dot")?.remove(); if (nav(h)?.querySelector(".dot")) a.querySelector("svg").insertAdjacentHTML("afterend", dot);
  });
  const more = $("#tabmore"), rest = [...document.querySelectorAll("#nav a:not([hidden])")].filter(a => !TABBAR.includes(a.getAttribute("href").slice(1)));
  more.classList.toggle("on", !TABBAR.includes(S.page)); more.querySelector(".dot")?.remove();
  if (rest.some(a => a.querySelector(".dot"))) more.querySelector("svg").insertAdjacentHTML("afterend", dot);
}
// a sheet that rises from the bottom (a <dialog>): Escape, ✕, a tap outside it or a link in it closes it
function sheet(title, body, foot = "") {
  const d = document.createElement("dialog"); d.className = "sheet"; d.setAttribute("aria-label", title);
  d.innerHTML = `<div class="sheet-head"><h3>${esc(title)}</h3><button class="x" data-close aria-label="Close">✕</button></div><div class="sheet-body"></div>${foot ? `<div class="sheet-foot">${foot}</div>` : ""}`;
  typeof body === "string" ? d.querySelector(".sheet-body").innerHTML = body : d.querySelector(".sheet-body").append(body);
  d.addEventListener("click", e => { if (e.target === d || e.target.closest("[data-close], a[href^='#']")) d.close(); });
  d.addEventListener("close", () => d.remove());
  document.body.append(d); d.showModal();
  return d;
}
$("#tabmore").addEventListener("click", e => {
  const btn = e.currentTarget, links = [...document.querySelectorAll("#nav a:not([hidden])")].filter(a => !TABBAR.includes(a.getAttribute("href").slice(1)));
  const d = sheet("More", `<div class="sheet-links"><button data-palette data-close>Search or do…</button>${links.map(a => `<a href="${a.getAttribute("href")}" class="${a.classList.contains("on") ? "on" : ""}"${a.classList.contains("on") ? ` aria-current="page"` : ""}>${a.innerHTML}</a>`).join("")}</div>`);
  btn.setAttribute("aria-expanded", "true"); d.addEventListener("close", () => btn.setAttribute("aria-expanded", "false"));
});

// ---------- keys (docs/UX.md A2) ----------
// One router for the page-wide keys (⌘K is palette.js'): / searches, G then a letter switches tab, J / K walk a track list (the open
// panel follows), ? shows the list of keys. The rows' own keys are on the Tracks table (tracks.js), the panel's in
// deck.js. None acts while typing in a field, over a dialog, or with ⌘ / Ctrl / Alt held (the browser's own).
// The list's switch turns these off ("ta-keys" = "off"); the rows' and the panel's keys stay.
const GO_KEYS = { KeyO: "overview", KeyT: "tracks", KeyH: "hype", KeyC: "colours", KeyV: "tempo", KeyM: "mixes", KeyF: "files", KeyU: "upkeep", KeyS: "setup" };
let keysOn = true;
try { keysOn = localStorage.getItem("ta-keys") !== "off"; } catch (e) {}
let gAt = 0;  // when G was pressed: the next key within 1.5 s picks the tab
const typing = el => !!el?.closest?.("input, textarea, select, [contenteditable]");
const panelOpen = () => $("#drawer").classList.contains("open");
document.addEventListener("keydown", e => {
  if (e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey || typing(e.target) || document.querySelector("dialog[open]") || e.target.closest?.(".usemenu")) return;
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
  if (SNAP && (page === "files" || page === "upkeep" || page === "setup")) return;  // a snapshot has neither
  if (location.hash.slice(1).split(/[/?]/)[0] !== page) location.hash = "#" + page;
}
function focusSearch() { if (S.page !== "tracks") return openPalette(); $("#q").focus(); $("#q").select(); }  // the header's field: Tracks' filter there, the palette elsewhere
// the next (1) or previous (-1) track in the list on screen: focused, and opened when the panel is open
function stepRow(dir, start) {  // from this track (the panel's ‹ ›), else the focused row
  const r = S.stepRow?.(dir, start);  // the Tracks table: through every row the filters pass, drawn or not
  if (r != null) return r;
  const rows = [...document.querySelectorAll("#main tr[data-path]")];
  if (!rows.length) return false;
  const open = panelOpen() ? $("#drawer").dataset.path : null;
  let at = start ? rows.findIndex(r => r.dataset.path === start) : rows.indexOf(document.activeElement?.closest?.("tr[data-path]"));
  if (at < 0 && open) at = rows.findIndex(r => r.dataset.path === open);
  const tr = rows[at < 0 ? 0 : Math.max(0, Math.min(rows.length - 1, at + dir))];
  // a row in a closed fold (Hype's past the first 25 on Simple, Colours' "Show … more"): the fold opens
  if (tr.classList.contains("past")) { const f = tr.closest(".card")?.nextElementSibling; if (f?.matches("details.rest")) f.open = true; }
  for (let f; (f = tr.closest("details:not([open])"));) f.open = true;
  if (!tr.hasAttribute("tabindex")) tr.tabIndex = -1;
  tr.focus({ preventScroll: true }); tr.scrollIntoView({ block: "nearest" });
  if (open && open !== tr.dataset.path) openTrack(tr.dataset.path);
  return true;
}
const KEY_LIST = () => [
  ["Anywhere", [[[MAC ? "⌘" : "Ctrl", "K"], SNAP ? "Find a track or a tab" : "Find anything: tracks, tabs, saved views, things to do"], [["/"], "The search at the top: Tracks' filter there, the same as above elsewhere"], [["G", "then", "O", "T", "H", "C", "V", "M", ...(SNAP ? [] : SIMPLE() ? ["U", "S"] : ["F", "U", "S"])],
    `Go to a tab by its letter: Overview, Tracks, Hype, Colours, Tempo view (V), Mixes${SNAP ? "" : SIMPLE() ? ", Upkeep, Setup" : ", Files, Upkeep, Setup"}`], [["?"], "This list"]]],
  ["A list of tracks", [[["J", "K"], "Next / previous track (with the panel open, it follows; its ‹ › do the same)"], [["↓", "↑"], "The same, on the Tracks tab"],
    [["Page Up", "Page Down", "Home", "End"], "A screen up or down, the first or last (Tracks)"], [["Enter"], "Open the track's panel"], ...(SNAP ? [] : [[["X"], "Tick the track (Tracks)"],
    [[MAC ? "⌘ click" : "Ctrl click"], "Tick a track without opening it (Tracks, Colours)"], [["Shift click"], "Tick every track from the last one clicked"]])]],
  ["Track panel", [[["Space"], "Play / pause"], [["1", "…", "8"], "Jump to hot cue 1–8"], ...(SNAP ? [] : [[["C"], "Add a cue where it plays"]]),
    [["←", "→"], "Back / forward a bar (with Shift: 8 bars)"], [[MAC ? "⌘ scroll" : "Ctrl scroll"], "Zoom the waveform in / out (or pinch; double-click zooms in, with Shift out)"],
    [["Esc"], "Close the panel"]]],
  ["Filters you can type in the search field", [[["bpm:124-128"], "The BPM shown (<code>ownbpm:</code> the track's own). Also <code>hype:&gt;=7</code> <code>stars:5</code> <code>cues:&lt;3</code> <code>lufs:</code> <code>len:</code> <code>plays:</code>"],
    [[`key:${keyName("8A")}~`], `Mixes with ${keyName("8A")} (without the ~: only ${keyName("8A")}; any notation works)`], [["colour:red,orange"], "Any of these"], [['genre:"tech house"'], "Quotes around words with a space"],
    [["added:30d"], `Added to ${esc(DJ())} in the last 30 days, or <code>added:2026-11</code>`], [["-genre:techno"], "Leaves them out. Works on a word too"],
    [["Space", "or", "Enter"], "Turns what you typed into a chip; click a chip to change it"]]],
];
function keySheet() {
  let d = $("#keysheet");
  if (!d) { d = document.createElement("dialog"); d.id = "keysheet"; d.className = "write keysheet"; d.setAttribute("aria-labelledby", "keysheet-h"); document.body.append(d); }
  const k = ks => ks.map(x => x === "then" || x === "or" || x === "…" ? `<span class="dim">${x}</span>` : `<kbd>${esc(x)}</kbd>`).join(" ");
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
