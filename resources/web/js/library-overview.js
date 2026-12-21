// ---------- library ----------
const VIEWAPP = () => S.libs?.loaded_app || DJ();  // the DJ app holding the loaded tempo view (maybe not the chosen one)
async function loadLibs() {
  S.libs = await api("libraries");  // the View menu's "This page shows" picks one (core.js setLib)
  if (!S.libs.libraries.some(l => l.id === S.lib)) {  // a tempo view deleted since
    const bpm = S.lib.replace("at-", "");
    if (!SNAP && ["overview", "tracks", "hype"].includes(S.page)) {  // on screen: draw the page again
      setLib("native");
      toast(`The ${esc(bpm)} BPM tempo view isn't there any more: this page shows each track at its own BPM again.`);
    } else { S.lib = "native"; try { localStorage.setItem("ta-lib", "native"); } catch (e) {} }
  }
  libNote();
  stampNote();
  stemNote();
  LEX_DUE = true;  // lexNote, once refreshSetupNote has read what isn't scanned
  modeSwitch();
}
let LEX_DUE = false;
// Files a sync tool (Syncthing) touched since Traktor read them: a deck load re-reads their tags, and the file's own
// genre and comment come back over the analyzer's (a tempo view's genre: the track leaves its Smartlist). The fix
// saves the files' times again (traktor --restamp); never by itself.
async function stampNote() {
  const n = $("#stampnote");
  if (SNAP || DJ() !== "Traktor") { n.hidden = true; return; }
  let d; try { d = await api("restamp"); } catch (e) { return; }
  const key = d.moved + ":" + d.view_back;  // dismissed until the numbers change
  let gone = false; try { gone = localStorage.getItem("ta-stampnote-x") === key; } catch (e) {}
  n.hidden = !(d.moved + d.view_back) || gone;
  if (n.hidden) return;
  const tracks = k => `${k} track${k > 1 ? "s" : ""}`;
  // why each is counted (webread.rs restamp_status): the file's time is later (a sync tool touched it), Traktor's
  // date is later (Traktor changed the entry, the file untouched), or the entry has no date
  const why = d.why || {file: d.moved, traktor: 0, none: 0}, list = d.tracks || [];
  const names = w => {
    const got = list.filter(t => t.why === w).map(t => esc(t.name.replace(/\.[^.]+$/, "")));
    return got.length ? ` (${got.slice(0, 3).join("; ")}${why[w] > Math.min(got.length, 3) ? "; …" : ""})` : "";
  };
  const one = k => k === 1;
  n.innerHTML = (why.file ? `<b>Traktor will read the tags of ${tracks(why.file)} again when you load ${one(why.file) ? "it" : "them"} into a deck</b>${names("file")}: something such as Syncthing touched ${one(why.file) ? "its file" : "their files"} since. The file's own genre and comment then come back${d.view ? `, and the track leaves the ${esc(d.view)} BPM view's genre Smartlists` : " over the ones the analyzer wrote"}.` : "")
    + (why.traktor ? ` <b>${tracks(why.traktor)} ${one(why.traktor) ? "has" : "have"} a later date in Traktor than ${one(why.traktor) ? "its file" : "their files"}</b>${names("traktor")}: Traktor changed ${one(why.traktor) ? "the track" : "them"} itself, the ${one(why.traktor) ? "file wasn't" : "files weren't"} touched. Traktor may read ${one(why.traktor) ? "its" : "their"} tags again at a deck load; Fix gives ${one(why.traktor) ? "it the file's date" : "them their files' dates"}, so it won't.` : "")
    + (why.none ? ` <b>${tracks(why.none)} ${one(why.none) ? "has" : "have"} no date in Traktor</b>${names("none")}: Traktor may read ${one(why.none) ? "its" : "their"} tags at the next deck load; Fix gives ${one(why.none) ? "it the file's date" : "them their files' dates"}.` : "")
    + (d.view_back ? ` <b>${tracks(d.view_back)} already lost the ${esc(d.view)} BPM view's values that way</b> (${d.examples.map(esc).join("; ")}${d.view_back > d.examples.length ? "; …" : ""}).` : "")
    + ` <button id="stamp-fix">Fix…</button> <span class="small muted">Quit Traktor first.</span>`
    + `<button class="banner-x" title="Hide until these numbers change" aria-label="Hide">×</button>`;
  $("#stamp-fix").onclick = () => writeDialog("restamp", {}, null, () => stampNote());
  n.querySelector(".banner-x").onclick = () => { n.hidden = true; try { localStorage.setItem("ta-stampnote-x", key); } catch (e) {} };
}
// Stem files the stem check found off their track in Traktor (5-6, stemsmake.rs): asking also starts the check when
// it's due; while it runs, asked again every 15 s. Fix… offers what to do for each (setup.js stemFixDialog).
let STEMNOTE_T = 0;
async function stemNote() {
  const n = $("#stemnote");
  clearTimeout(STEMNOTE_T);
  if (SNAP || DJ() !== "Traktor") { n.hidden = true; return; }
  let d; try { d = await api("stems/flagged"); } catch (e) { return; }
  if (d.checking != null) STEMNOTE_T = setTimeout(stemNote, 15000);
  const F = d.flagged || [], key = F.map(r => `${r.stem}:${r.stem_mtime}`).join("|");  // dismissed until the list changes
  let gone = false; try { gone = localStorage.getItem("ta-stemnote-x") === key; } catch (e) {}
  n.hidden = !F.length || gone;
  if (n.hidden || n._key === key) return;  // drawn already: not again (a redraw takes the focus off Fix…)
  n._key = key;
  const one = F.length === 1, list = F.slice(0, 3).map(r => `${esc(stemTrack(r))} (${esc(stemShort(r))})`).join("; ");
  n.innerHTML = `<b>${one ? "A stem file doesn't" : `${F.length} stem files don't`} line up with ${one ? "its track" : "their tracks"} in Traktor</b>: ${list}${F.length > 3 ? "; …" : ""}. `
    + `<button id="stem-fix">Fix…</button> <span class="small muted"><a href="#upkeep/stemcheck">Upkeep</a> has the check.</span>`
    + `<button class="banner-x" title="Hide until the list changes" aria-label="Hide">×</button>`;
  $("#stem-fix").onclick = () => stemFixDialog(F);
  n.querySelector(".banner-x").onclick = () => { n.hidden = true; try { localStorage.setItem("ta-stemnote-x", key); } catch (e) {} };
}
// Tracks in Traktor that Lexicon hasn't imported (its "Sync to Traktor" only goes the other way). Once they're scanned
// here: until then newNote's is the one to see.
async function lexNote() {
  const n = $("#lexnote");
  if (SNAP || (SETUP && NEXT.fresh(SETUP)) || !S.libs.lexicon || DJ() !== "Traktor") { n.hidden = true; return; }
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
  // where to change it back: the View menu's row, or the link (data-native: tracks.js's handler)
  if (!SNAP && usesLib && shown) parts.push(`To change what this page shows: <b>View</b> → This page shows → <button class="linkish" data-native>Own BPM</button>.`);
  // the DJ app holding another tempo than this page shows: one button to match it (a preview first, never by itself)
  if (!SNAP && usesLib && (shown || null) !== (v ? +v : null)) parts.push(tempoMatchBtn(shown, "mini"));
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
  if (!document.hidden && S.libs && !SNAP) loadLibs().then(redrawOverview, () => {})  // its Tempo views card too
    .then(() => getSetup(true)).then(refreshSetupNote).catch(() => {});  // tracks added in the DJ app meanwhile
});
// `fresh`: read again even if it's there; the old list stays until the new one comes (the tray counts from it)
async function getTracks(lib = S.lib, fresh = false) {
  S.tracksLoading ||= {};  // one request per library at a time: a second caller waits for it, no second retry timer
  if (S.tracksLoading[lib]) {
    try { await S.tracksLoading[lib]; } catch (e) { if (!S.tracks[lib]) throw e; }
    return S.tracks[lib] || getTracks(lib);
  }
  if (fresh || !S.tracks[lib]) {
    const req = S.tracksLoading[lib] = api("tracks", { lib }), box = S.tracks;
    let d;
    try { d = await req; } finally { delete S.tracksLoading[lib]; }
    if (S.tracks !== box) return getTracks(lib);  // something changed the tracks (S.tracks = {}) while it was read: this is from before
    S.tracks[lib] = d.tracks;
    (S.viewMissing ||= {})[lib] = d.view_missing || 0;  // a tempo view: tracks of the normal library it hasn't scanned
    S.fixesPending = !!d.corrections_pending;
    navCounts();
    clearTimeout((S.fixTimer ||= {})[lib]);  // one at a time: a fresh read starts it over
    if (d.corrections_pending) S.fixTimer[lib] = setTimeout(async () => {  // corrections are still being counted: fetch again
      delete S.tracks[lib];
      try { await getTracks(lib); } catch (e) { return; }
      if (S.lib !== lib) return;
      if (S.page === "tracks") S.refreshTracks?.(); else if (S.page === "hype") S.redrawHype?.();  // the new counts into the list as it is now
    }, 4000);
  }
  return S.tracks[lib];
}

// the Tracks tab's count, and a dot while tracks have corrections to decide (TODO in query.js; #t-why says which)
function navCounts() {
  trayDraw();  // the changes tray counts from the same list
  const list = S.tracks[S.lib], a = document.querySelector('#nav a[href="#tracks"]');
  if (!list || !a) return;
  const n = list.filter(t => t.type === "track").length, todo = todoCounts(list, queryEnv(list)).any;
  a.innerHTML = `Tracks<span class="count">${n}</span>${todo ? `<span class="dot" data-tip="${plural(todo, "track")} with corrections to decide"></span>` : ""}`;
  tabbarSync();
}

// ---------- router ----------
const SKELS = { overview: "tiles", tracks: "table", hype: "table", colours: "table" };  // the shape each tab loads in (L6)
const PAGES = { overview: pageOverview, tracks: pageTracks, hype: pageHype, colours: pageColours, tempo: pageTempo, mixes: pageMixes, files: pageFiles, upkeep: pageUpkeep, setup: pageSetup };
async function route() {
  const hash = location.hash.slice(1) || "overview", at = hash.startsWith("tracks") ? hash.indexOf("?") : -1;  // #tracks/<path>?q=… (A3)
  const [page, ...rest] = (at < 0 ? hash : hash.slice(0, at)).split("/");
  S.hashQuery = at < 0 ? null : new URLSearchParams(hash.slice(at + 1));
  const was = S.page;
  S.page = PAGES[page] && !(SNAP && (page === "files" || page === "upkeep" || page === "setup")) ? page : "overview";  // a snapshot has none of them
  document.querySelectorAll("#nav a").forEach(a => a.classList.toggle("on", a.getAttribute("href") === "#" + S.page));
  if (was && was !== S.page && docked() && panelOpen()) closeDrawer();  // another tab: as a click outside a floating panel (A6)
  closeMenus(".viewmenu, .inpanel");  // what opened the others is drawn anew
  document.querySelector("dialog.sheet[open]")?.close();  // the phone's More or Filters sheet (B6)
  tabbarSync(); headerField();
  if (S.libs) libNote();
  if (!SNAP) { jobBar(); refreshSetupNote(); trayDraw(); }
  if (S.page !== "tracks") getTracks().then(navCounts, () => {});  // in the background (cached): the tab's count
  const main = $("#main"), me = S.routeId = (S.routeId || 0) + 1;
  if (was === "mixes" && S.page === "mixes" && MIX_LIST?.swap?.(decodeURIComponent(rest.join("/")))) return;  // another mix: only its side drawn anew, the list stays as it is
  main.innerHTML = skeleton(SKELS[S.page] || "cards"); stack();  // the selection bar went with the page
  try { await PAGES[S.page](main, decodeURIComponent(rest.join("/"))); }
  catch (e) { if (me === S.routeId) main.innerHTML = errBox(e); }
}
addEventListener("hashchange", route);

// ---------- overview ----------
const OV = { read: 0 };  // the newest read (an older one that answers late draws nothing) and what's drawn, for which route
// the numbers and the tracks list are read together, so the Tracks tab counts the same
const overviewRead = () => { const list = getTracks(S.lib, true); list.catch(() => {}); return { me: S.routeId, n: ++OV.read, list, stats: api("stats", { lib: S.lib }) }; };
const overviewOld = r => r.me !== S.routeId || r.n !== OV.read;  // a newer page, library or read meanwhile
function overviewDraw(main, html, me) { main.innerHTML = OV.html = html; OV.me = me; wheelOverview(); }
async function pageOverview(main) {
  const r = overviewRead(), d = await r.stats;
  if (overviewOld(r)) return;
  overviewDraw(main, overviewHtml(d), r.me);
  r.list.then(list => { if (!overviewOld(r)) tileSparks(list); }, () => {});  // the tracks list comes in the background
}
// Read and drawn again in place, if it's the tab on screen: no skeleton, the scroll and the focus stay
async function redrawOverview() {
  if (S.page !== "overview" || SNAP) return;
  const main = $("#main"), r = overviewRead();
  let d, list;
  try { [d, list] = await Promise.all([r.stats, r.list.catch(() => null)]); }
  catch (e) { if (!overviewOld(r) && main.querySelector(":scope > .loading")) main.innerHTML = errBox(e); return; }  // what's drawn stays
  if (overviewOld(r)) return;
  const html = overviewHtml(d);
  if (OV.me !== r.me || OV.html !== html) inPlace(main, () => { overviewDraw(main, html, r.me); if (list) tileSparks(list); });
  else if (list) tileSparks(list);
}
// `draw` fills `main` anew: the focus goes back to the same tile, bar or key, or (it's gone) to what took its place
function inPlace(main, draw) {
  const y = scrollY, had = document.activeElement, stops = () => [...main.querySelectorAll("a[href], button, summary, [tabindex]")], at = main.contains(had) ? stops().indexOf(had) : -1;
  const name = el => { const d = el.dataset; return [el.tagName, !!el.closest(".tiles"), !!el.closest(".cols"), d.wheel || d.go || d.jump || d.fold || el.getAttribute("href") || el.id].join(" "); };
  const was = at < 0 ? null : name(had);
  draw();
  if (tipFor && !tipFor.isConnected) hideTip();
  if (was) {
    const now = stops(), to = now.find(el => name(el) === was) || now[Math.min(at, now.length - 1)];
    if (to?.dataset.wheel) to.closest("svg").querySelectorAll("a").forEach(a => a.setAttribute("tabindex", a === to ? 0 : -1));
    to?.focus({ preventScroll: true });
  }
  if (scrollY !== y) scrollTo({ top: y, behavior: "instant" });
}
function overviewHtml(d) {
  if (!d.tracks) return `<div class="page-head"><div><h2>Overview</h2></div></div>` + empty("Nothing scanned yet",
    "Once your music is scanned, this shows your genres, tempos, keys and colours at a glance.", toSetup("Scan your music"));
  const view = S.lib !== "native";  // a tempo view: every track is at its BPM, so there's nothing to say about BPM
  const genres = Object.entries(d.genres).map(([g, v]) => ({ label: g, value: v.tracks, valText: view ? `${v.tracks}` : `${v.tracks} · ${v.avg_bpm ?? "–"} BPM`, go: { genre: g, genreTop: true },
    tip: `${g}: ${plural(v.tracks, "track")} with it as ${v.tracks === 1 ? "its" : "their"} top genre${view ? "" : `, average ${v.avg_bpm ?? "–"} BPM`}` }));
  const hist = Object.entries(d.bpm_histogram).map(([b, n]) => { const [lo, hi] = b.split("-"); return { label: `${b} BPM`, short: lo, value: n, go: n ? { bpmMin: lo, bpmMax: hi } : null }; });
  const from = OVER.foldFrom(genres.map(g => g.value), d.tracks);
  const cols = COLOURS.filter(c => d.colours[c]).map(c => ({ label: c, value: d.colours[c], go: { colour: c } }));
  const st = S.libs.status;
  return `
    <div class="page-head"><div><h2>Overview</h2><div class="muted">${esc(S.libs.libraries.find(l => l.id === S.lib)?.label || "")}</div></div></div>
    <div class="tiles">${overviewTiles(d)}</div>
    ${findings(d)}
    <div class="grid two">
      <div>
        <div class="card" id="ov-genres"><h3>Genres <span class="dim small">(top genre per track)</span></h3>${bars(genres, { fold: from == null ? null : { from, what: "genre", id: "genres" } })}</div>
        <div class="card"><h3>Colours <span class="dim small">(yours, else predicted)</span></h3>${bars(cols, { colourLabels: true })}</div>
      </div>
      <div>
        ${view ? "" : `<div class="card"><h3>BPM <span class="dim small">(${DJ()}'s where it has one, in 5-BPM bins)</span></h3>${hist.length ? columns(hist) : `<div class="dim">Nothing yet.</div>`}</div>`}
        <div class="card"><h3>Keys <span class="dim small">(${term("camelot")})</span></h3>${keyWheel(d.camelot_keys || d.top_camelot_keys || {})}</div>
      </div>
    </div>
    ${details("overview", ["Tempo views"], `<div class="card"><h3>Tempo views</h3>
      <dl class="facts">${SNAP ? "" : `<dt>${esc(VIEWAPP())}</dt><dd>${esc(st.loaded_in_traktor)}</dd>`}${!SNAP && S.libs.lexicon ? `<dt>Lexicon</dt><dd>${esc(st.loaded_in_lexicon)}</dd>` : ""}
      ${Object.entries(st.views).map(([k, v]) => `<dt>${esc(k)}</dt><dd>${plural(v.tracks, "track")} <span class="dim mono">${esc(v.folder)}</span></dd>`).join("") || "<dt>Views</dt><dd class='dim'>none scanned yet: make one on the <a href='#tempo'>Tempo view</a> tab</dd>"}</dl>
    </div>`)}`;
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
    ? tile("", `data-tip="${esc(`Last track analysed: ${d.last_scan || "–"}`)}"`, esc(last || d.last_scan || "–"), "last track analysed", `<i data-spark="scans"></i>`)
    : `<a class="tile" href="#setup" data-tip="${esc(`Last track analysed: ${d.last_scan || "–"}\nClick to scan new music on the Setup tab`)}"><div class="v">${esc(last || d.last_scan || "–")}</div><div class="l">last track analysed · <span class="tl">scan new music →</span></div><div class="tsv"><i data-spark="scans"></i></div></a>`;
  return [
    tile(" go", link({}, "Click to show every file"), d.tracks, `scanned file${d.tracks === 1 ? "" : "s"}<span data-spark-l="added"></span>`, `<i data-spark="added"></i>`),
    tile(" go", `data-jump="ov-genres" tabindex="0" role="link" data-tip="${esc(gtip)}"`, g.length, `genre${g.length === 1 ? "" : "s"}${g.length > 3 ? ` · top 3 hold ${top3}%` : ""}`, g.length ? stack : ""),
    h.length && S.lib === "native" ? tile(" go", link({ bpmMin: lo, bpmMax: hi }, `${inWin} of ${plural(ht, "track")} between ${lo} and ${hi} BPM\nClick to show them`), `${lo}–${hi}`, `BPM for ${share}% of tracks`,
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
  const day = 86400000, now = Date.now(), when = OVER.day;
  const added = list.map(t => when(t.dj?.added) ?? when(t.scanned_at)), month = 30.44 * day;
  const pts = Array.from({ length: 13 }, (_, i) => added.filter(a => a == null || a <= now - (12 - i) * month).length);
  const recent = added.filter(a => a != null && a > now - 30 * day).length, mx = Math.max(...pts, 1), mn = Math.min(...pts);
  const y = v => (26 - (mx === mn ? 0.5 : (v - mn) / (mx - mn)) * 22).toFixed(2), line = pts.map((v, i) => `${(i * 10).toFixed(1)},${y(v)}`).join(" ");
  for (const el of document.querySelectorAll('#main [data-spark="added"]')) el.innerHTML = svgBox(`<polygon points="0,28 ${line} 120,28" class="area"/><polyline points="${line}" class="line" vector-effect="non-scaling-stroke"/>`);
  for (const el of document.querySelectorAll('#main [data-spark-l="added"]')) el.textContent = recent ? ` · +${recent} in 30 days` : "";
  const tile = document.querySelector('#main [data-go="{}"]');
  if (tile) tile.dataset.tip = `${plural(pts[12], "file")}; ${pts[0]} of them a year ago${recent ? `, ${recent} added in the last 30 days` : ""} (by ${DJ()}'s Date added, else when scanned)\nClick to show every file`;
  const scanned = list.map(t => when(t.scanned_at)), weeks = Array.from({ length: 12 }, (_, i) => scanned.filter(a => a != null && a > now - (12 - i) * 7 * day && a <= now - (11 - i) * 7 * day).length);
  for (const el of document.querySelectorAll('#main [data-spark="scans"]')) el.innerHTML = tileBars(weeks);
}

