// ---------- library ----------
const VIEWAPP = () => S.libs?.loaded_app || DJ();  // the DJ app holding the loaded tempo view (maybe not the chosen one)
async function loadLibs() {
  S.libs = await api("libraries");  // the View menu's "This page shows" picks one (core.js setLib)
  if (!S.libs.libraries.some(l => l.id === S.lib)) S.lib = "native";
  libNote();
  lexNote();
  modeSwitch();
}
async function lexNote() {  // tracks in Traktor that Lexicon hasn't imported: its "Sync to Traktor" only goes the other way
  const n = $("#lexnote");
  if (SNAP || !S.libs.lexicon || DJ() !== "Traktor") { n.hidden = true; return; }
  let d; try { d = await api("lexicon/missing"); } catch (e) { return; }
  const key = d.count + ":" + d.missing.join("|");  // dismissed until the list changes
  let gone = false; try { gone = localStorage.getItem("ta-lexnote-x") === key; } catch (e) {}
  n.hidden = !d.count || gone;
  if (n.hidden) return;
  const names = d.missing.map(esc).join(", ") + (d.count > d.missing.length ? ", …" : "");
  n.innerHTML = `<b>${d.count} track${d.count > 1 ? "s" : ""} in Traktor ${d.count > 1 ? "aren't" : "isn't"} in Lexicon yet</b> (${names}). In Lexicon, choose <b>Import → Traktor</b>: its <i>Sync to Traktor</i> only sends tracks the other way.`
    + (d.lexicon_view ? ` Lexicon has the ${esc(d.lexicon_view)} BPM tempo view loaded: switch it back on the Tempo view tab first.` : "")
    + `<button class="banner-x" title="Hide until the list of missing tracks changes" aria-label="Hide">×</button>`;
  n.querySelector(".banner-x").onclick = () => { n.hidden = true; try { localStorage.setItem("ta-lexnote-x", key); } catch (e) {} };
}
function libNote() {
  const n = $("#libnote"), v = S.libs.loaded_view, usesLib = ["overview", "tracks", "hype"].includes(S.page);
  loadedChips();
  const parts = [], shown = S.lib !== "native" ? +S.lib.replace("at-", "") : null;
  if (v) parts.push(SNAP ? `${esc(VIEWAPP())} has the <b>${v} BPM view</b> loaded, so its Genre/Colour/Comment show ${v} BPM values.`
    : `${esc(VIEWAPP())}'s Genre, Colour and Comment show the tracks as heard at <b>${v} BPM</b>.`);  // the chip before it names the view
  if (usesLib && shown) parts.push(`This page shows <b>every track at ${esc(shown)} BPM</b>: as heard stretched to that tempo with key lock.`);
  if (!SNAP && usesLib && shown && shown !== v) parts.push(`${v ? esc(VIEWAPP()) : DJ()} itself has ${v ? `the ${v} BPM ${term("tempo")}` : `<b>no ${term("tempo")}</b> loaded (each track's own values)`}.`);
  $("#libtext").innerHTML = parts.join(" "); n.hidden = !parts.length && $("#loaded").hidden;  // the chip leads the line (docs/UX.md L2)
}
function loadedChips() {  // what Traktor (and Lexicon, if you use it) has loaded right now, on every tab
  const el = $("#loaded"), L = S.libs;
  el.hidden = !!SNAP || !(L.loaded_view || (L.lexicon && L.lexicon_view));  // only while one is loaded (docs/UX.md L2); a snapshot can't know
  if (el.hidden) return;
  const chip = (app, bpm) => `<span class="chip${bpm ? " warn" : ""}">${app}: ${bpm ? `${esc(bpm)} BPM view` : "no tempo view"}</span>`;
  el.innerHTML = L.lexicon && L.lexicon_view === L.loaded_view ? chip(`${esc(VIEWAPP())} + Lexicon`, L.loaded_view)  // saves a header row
    : chip(esc(VIEWAPP()), L.loaded_view) + (L.lexicon ? chip("Lexicon", L.lexicon_view) : "");
  el.dataset.tip = `${VIEWAPP()}: ${L.loaded_view ? `the ${L.loaded_view} BPM tempo view is loaded (genres, colours and Comment as heard with every track at ${L.loaded_view} BPM)` : "no tempo view loaded, so genres, colours and Comment are each track's own, at its own BPM"}`
    + (L.lexicon ? `. Lexicon: ${L.lexicon_view ? `the ${L.lexicon_view} BPM tempo view is loaded` : "no tempo view loaded"}` : "")
    + ". View → This page shows only changes this page. Switch on the Tempo view tab.";
}
document.addEventListener("visibilitychange", () => {  // `tempo load` / `native` may have run in a terminal meanwhile
  if (!document.hidden && S.libs && !SNAP) loadLibs().then(() => { if (S.page === "overview") route(); }, () => {});  // its Tempo views card too
});
async function getTracks(lib = S.lib) {
  if (!S.tracks[lib]) {
    S.tracksLoading ||= {};  // one request per library at a time: a second caller waits for it, no second retry timer
    if (S.tracksLoading[lib]) { await S.tracksLoading[lib]; return S.tracks[lib] || getTracks(lib); }
    const req = S.tracksLoading[lib] = api("tracks", { lib });
    let d;
    try { d = await req; } finally { delete S.tracksLoading[lib]; }
    S.tracks[lib] = d.tracks;
    (S.viewMissing ||= {})[lib] = d.view_missing || 0;  // a tempo view: tracks of the normal library it hasn't scanned
    S.fixesPending = !!d.corrections_pending;
    navCounts();
    if (d.corrections_pending) setTimeout(async () => {  // corrections are still being counted: fetch again
      delete S.tracks[lib];
      try { await getTracks(lib); } catch (e) { return; }
      if (S.page === "tracks" && S.lib === lib) S.refreshTracks?.();  // the new counts into the list as it is now
    }, 4000);
  }
  return S.tracks[lib];
}

// the Tracks tab's count, and a dot when the model proposes corrections to your cues
function navCounts() {
  trayDraw();  // the changes tray counts from the same list
  const list = S.tracks[S.lib], a = document.querySelector('#nav a[href="#tracks"]');
  if (!list || !a) return;
  const n = list.filter(t => t.type === "track").length, fixes = list.filter(t => t.corrections > 0).length;
  a.innerHTML = `Tracks<span class="count">${n}</span>${fixes ? `<span class="dot" data-tip="${plural(fixes, "track")} with proposed corrections to your cues (Tracks: All tracks → Corrections proposed for its cues)"></span>` : ""}`;
  tabbarSync();
}

// ---------- router ----------
const SKELS = { overview: "tiles", tracks: "table", hype: "table", colours: "table" };  // the shape each tab loads in (L6)
const PAGES = { overview: pageOverview, tracks: pageTracks, hype: pageHype, colours: pageColours, tempo: pageTempo, mixes: pageMixes, files: pageFiles, setup: pageSetup };
async function route() {
  const hash = location.hash.slice(1) || "overview", at = hash.startsWith("tracks") ? hash.indexOf("?") : -1;  // #tracks/<path>?q=… (A3)
  const [page, ...rest] = (at < 0 ? hash : hash.slice(0, at)).split("/");
  S.hashQuery = at < 0 ? null : new URLSearchParams(hash.slice(at + 1));
  const was = S.page;
  S.page = PAGES[page] && !(SNAP && (page === "files" || page === "setup")) ? page : "overview";  // a snapshot has neither
  document.querySelectorAll("#nav a").forEach(a => a.classList.toggle("on", a.getAttribute("href") === "#" + S.page));
  if (was && was !== S.page && docked() && panelOpen()) closeDrawer();  // another tab: as a click outside a floating panel (A6)
  document.querySelector("dialog.sheet[open]")?.close();  // the phone's More or Filters sheet (B6)
  tabbarSync(); headerField();
  if (S.libs) libNote();
  if (!SNAP) { jobBar(); refreshSetupNote(); trayDraw(); }
  if (S.page !== "tracks") getTracks().then(navCounts, () => {});  // in the background (cached): the tab's count
  const main = $("#main"), me = S.routeId = (S.routeId || 0) + 1;
  main.innerHTML = skeleton(SKELS[S.page] || "cards"); stack();  // the selection bar went with the page
  try { await PAGES[S.page](main, decodeURIComponent(rest.join("/"))); }
  catch (e) { if (me === S.routeId) main.innerHTML = errBox(e); }
}
addEventListener("hashchange", route);

// ---------- overview ----------
const FOLD_AT = 6, FOLD_FROM = 100;  // L7: a genre with under 6 tracks folds; under 100 tracks nothing folds
async function pageOverview(main) {
  const me = S.routeId, d = await api("stats", { lib: S.lib });
  if (me !== S.routeId) return;  // a newer page or library was picked meanwhile
  if (!d.tracks) {
    main.innerHTML = `<div class="page-head"><div><h2>Overview</h2></div></div>` + empty("Nothing scanned yet",
      "Once your music is scanned, this shows your genres, tempos, keys and colours at a glance.", toSetup("Scan your music"));
    return;
  }
  const genres = Object.entries(d.genres).map(([g, v]) => ({ label: g, value: v.tracks, valText: `${v.tracks} · ${v.avg_bpm ?? "–"} BPM`, go: { genre: g, genreTop: true },
    tip: `${g}: ${v.tracks} tracks with it as their top genre, average ${v.avg_bpm ?? "–"} BPM` }));
  const hist = Object.entries(d.bpm_histogram).map(([b, n]) => { const [lo, hi] = b.split("-"); return { label: `${b} BPM`, short: lo, value: n, go: n ? { bpmMin: lo, bpmMax: hi } : null }; });
  // long tails fold (L7): genres with under FOLD_AT tracks, on a collection of FOLD_FROM tracks or more
  const fold = (list, what, id) => d.tracks >= FOLD_FROM ? { from: list.findIndex(i => i.value < FOLD_AT) < 0 ? list.length : list.findIndex(i => i.value < FOLD_AT), what, id } : null;
  const cols = COLOURS.filter(c => d.colours[c]).map(c => ({ label: c, value: d.colours[c], go: { colour: c } }));
  const st = S.libs.status;
  main.innerHTML = `
    <div class="page-head"><div><h2>Overview</h2><div class="muted">${esc(S.libs.libraries.find(l => l.id === S.lib)?.label || "")}</div></div></div>
    <div class="tiles">${overviewTiles(d)}</div>
    ${findings(d)}
    <div class="grid two">
      <div>
        <div class="card" id="ov-genres"><h3>Genres <span class="dim small">(top genre per track)</span></h3>${bars(genres, { fold: fold(genres, "genre", "genres") })}</div>
        <div class="card"><h3>Colours <span class="dim small">(yours, else predicted)</span></h3>${bars(cols, { colourLabels: true })}</div>
      </div>
      <div>
        <div class="card"><h3>BPM <span class="dim small">(${DJ()}'s where it has one, in 5-BPM bins)</span></h3>${hist.length ? columns(hist) : `<div class="dim">Nothing yet.</div>`}</div>
        <div class="card"><h3>Keys <span class="dim small">(${term("camelot")})</span></h3>${keyWheel(d.camelot_keys || d.top_camelot_keys || {})}
          <div class="small muted wheel-note">B (major) outside, A (minor) inside. Click a key to see the tracks that mix with it.</div></div>
      </div>
    </div>
    ${details("overview", ["Tempo views"], `<div class="card"><h3>Tempo views</h3>
      <dl class="facts">${SNAP ? "" : `<dt>${esc(VIEWAPP())}</dt><dd>${esc(st.loaded_in_traktor)}</dd>`}${!SNAP && S.libs.lexicon ? `<dt>Lexicon</dt><dd>${esc(st.loaded_in_lexicon)}</dd>` : ""}
      ${Object.entries(st.views).map(([k, v]) => `<dt>${esc(k)}</dt><dd>${v.tracks} tracks <span class="dim mono">${esc(v.folder)}</span></dd>`).join("") || "<dt>Views</dt><dd class='dim'>none scanned yet: make one on the <a href='#tempo'>Tempo view</a> tab</dd>"}</dl>
    </div>`)}`;
  getTracks().then(list => { if (me === S.routeId) tileSparks(list); }, () => {});  // the tracks list comes in the background
}

// What the numbers say, in sentences (docs/UX.md B2; Simple only): the server's findings, each a link to its tracks
const findings = d => !SIMPLE() || !d.findings?.length ? "" : `<ul class="findings" aria-label="What stands out">${d.findings.map(f =>
  `<li><a href="#tracks?q=${encodeURIComponent(f.q)}"><span>${f.colour ? sw(f.colour) : ""}${esc(f.text)}</span><span class="to">Show ${plural(f.n, "track")} →</span></a></li>`).join("")}</ul>`;

// ---------- the Overview's number tiles (docs/UX.md L3) ----------
// Each says what's behind its number in a small picture and opens what it counts. Tracks added over time and scans
// need the tracks list, which loads in the background: those two draw when it comes (tileSparks).
const timeAgo = when => {
  const t = Date.parse(String(when).replace(" ", "T")), m = (Date.now() - t) / 60000;
  if (!(m >= 0)) return null;  // unreadable, or in the future (another computer's clock)
  const n = (v, w) => `${Math.floor(v)} ${w}${Math.floor(v) === 1 ? "" : "s"} ago`;
  return m < 1 ? "just now" : m < 60 ? n(m, "minute") : m < 1440 ? n(m / 60, "hour") : m < 2880 ? "yesterday" : m < 43200 ? n(m / 1440, "day")
    : m < 525600 ? n(m / 43200, "month") : n(m / 525600, "year");
};
const svgBox = inner => `<svg viewBox="0 0 120 28" preserveAspectRatio="none" aria-hidden="true">${inner}</svg>`;
// bars for a list of counts; `on` picks the ones drawn full (the rest lighter)
const tileBars = (vals, on = () => true) => { const mx = Math.max(...vals, 1), w = 120 / vals.length;
  return svgBox(vals.map((v, i) => `<rect x="${(i * w + w * 0.12).toFixed(2)}" y="${(28 - Math.max(v ? 1.5 : 0, v / mx * 28)).toFixed(2)}" width="${(w * 0.76).toFixed(2)}" height="${Math.max(v ? 1.5 : 0, v / mx * 28).toFixed(2)}" rx="1" class="${on(i) ? "on" : ""}"/>`).join("")); };
function overviewTiles(d) {
  const tile = (cls, attrs, v, l, svg = "") => `<div class="tile${cls}" ${attrs}><div class="v">${v}</div><div class="l">${l}</div><div class="tsv">${svg}</div></div>`;
  const link = (go, tip) => `data-go="${esc(JSON.stringify(go))}" tabindex="0" role="link" data-tip="${esc(tip)}"`;
  // genres: the top three (what the label counts) in the accent, the next two and the rest lighter
  const g = Object.entries(d.genres).map(([k, v]) => [k, v.tracks]), gt = g.reduce((a, x) => a + x[1], 0) || 1;
  const top3 = Math.round(g.slice(0, 3).reduce((a, x) => a + x[1], 0) / gt * 100);
  let x = 0;
  const parts = [...g.slice(0, 5), ...(g.length > 5 ? [["other genres", g.slice(5).reduce((a, y) => a + y[1], 0)]] : [])];
  const stack = svgBox(parts.map(([, n], i) => { const w = n / gt * 120, r = `<rect x="${x.toFixed(2)}" y="8" width="${Math.max(0, w - 1).toFixed(2)}" height="12" class="${i < 3 ? "on" : ""}"/>`; x += w; return r; }).join(""));
  const gtip = parts.map(([k, n]) => `${k}: ${Math.round(n / gt * 100)}%`).join("\n") + "\nClick to go to Genres";
  // BPM: the 10 BPM (two 5-BPM bins) holding the most tracks
  const h = Object.entries(d.bpm_histogram).map(([b, n]) => [b.split("-").map(Number), n]), ht = h.reduce((a, y) => a + y[1], 0);
  let best = 0, bestN = -1;  // the window's upper bin
  for (let i = 0; i < h.length; i++) { const n = h[i][1] + (i ? h[i - 1][1] : 0); if (n > bestN) { bestN = n; best = i; } }
  const lo = h.length ? h[Math.max(0, best - 1)][0][0] : null, hi = h.length ? h[best][0][1] : null;
  const inWin = h.filter(([[a]]) => a >= lo && a <= hi).reduce((a, y) => a + y[1], 0), share = ht ? Math.round(inWin / ht * 100) : 0;
  const last = timeAgo(d.last_scan), lastTile = SNAP
    ? tile("", `data-tip="${esc(`Last scan: ${d.last_scan || "–"}`)}"`, esc(last || d.last_scan || "–"), "last scan", `<i data-spark="scans"></i>`)
    : `<a class="tile" href="#setup" data-tip="${esc(`Last scan: ${d.last_scan || "–"}\nClick to scan new music on the Setup tab`)}"><div class="v">${esc(last || d.last_scan || "–")}</div><div class="l">last scan · <span class="tl">scan new music →</span></div><div class="tsv"><i data-spark="scans"></i></div></a>`;
  return [
    tile(" go", link({}, "Click to show every file"), d.tracks, `scanned files<span data-spark-l="added"></span>`, `<i data-spark="added"></i>`),
    tile(" go", `data-jump="ov-genres" tabindex="0" role="link" data-tip="${esc(gtip)}"`, g.length, `genres${g.length > 3 ? ` · top 3 hold ${top3}%` : ""}`, g.length ? stack : ""),
    h.length ? tile(" go", link({ bpmMin: lo, bpmMax: hi }, `${inWin} of ${ht} tracks between ${lo} and ${hi} BPM\nClick to show them`), `${lo}–${hi}`, `BPM for ${share}% of tracks`,
      tileBars(h.map(y => y[1]), i => h[i][0][0] >= lo && h[i][0][0] <= hi)) : "",
    d.errors ? tile(" bad go", link({ errors: true }, "Click to show the files that couldn't be analysed"), d.errors, `analysis error${d.errors === 1 ? "" : "s"}`) : "",
    lastTile,
  ].join("");
}
document.addEventListener("click", e => {  // a tile that jumps to a card on the same tab
  const j = e.target.closest("[data-jump]"); if (!j) return;
  const c = document.getElementById(j.dataset.jump); if (!c) return;
  c.scrollIntoView({ behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth", block: "start" });
  c.querySelector("[tabindex], a, button")?.focus({ preventScroll: true });
});
document.addEventListener("keydown", e => { if ((e.key === "Enter" || e.key === " ") && e.target.matches?.("[tabindex][data-jump]")) { e.preventDefault(); e.target.click(); } });
// tracks added (the DJ app's Date added, else when it was scanned) over the last 12 months, and scans per week
function tileSparks(list) {
  const day = 86400000, now = Date.now(), when = v => { const t = Date.parse(String(v || "").slice(0, 10).replace(/\//g, "-")); return isNaN(t) ? null : t; };
  const added = list.map(t => when(t.dj?.added) ?? when(t.scanned_at)), month = 30.44 * day;
  const pts = Array.from({ length: 13 }, (_, i) => added.filter(a => a == null || a <= now - (12 - i) * month).length);
  const recent = added.filter(a => a != null && a > now - 30 * day).length, mx = Math.max(...pts, 1), mn = Math.min(...pts);
  const y = v => (26 - (mx === mn ? 0.5 : (v - mn) / (mx - mn)) * 22).toFixed(2), line = pts.map((v, i) => `${(i * 10).toFixed(1)},${y(v)}`).join(" ");
  for (const el of document.querySelectorAll('#main [data-spark="added"]')) el.outerHTML = svgBox(`<polygon points="0,28 ${line} 120,28" class="area"/><polyline points="${line}" class="line" vector-effect="non-scaling-stroke"/>`);
  for (const el of document.querySelectorAll('#main [data-spark-l="added"]')) el.textContent = recent ? ` · +${recent} in 30 days` : "";
  const tile = document.querySelector('#main [data-go="{}"]');
  if (tile) tile.dataset.tip = `${pts[12]} files; ${pts[0]} of them a year ago${recent ? `, ${recent} added in the last 30 days` : ""} (by ${DJ()}'s Date added, else when scanned)\nClick to show every file`;
  const scanned = list.map(t => when(t.scanned_at)), weeks = Array.from({ length: 12 }, (_, i) => scanned.filter(a => a != null && a > now - (12 - i) * 7 * day && a <= now - (11 - i) * 7 * day).length);
  for (const el of document.querySelectorAll('#main [data-spark="scans"]')) el.outerHTML = tileBars(weeks);
}

