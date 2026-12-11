// The README's and the guide's screenshots, light and dark, at 2x: the Overview, one track's panel (analysis, waveform and
// cues), new tracks on the Tracks tab, a sync's preview, the two genre steps of Setup, and the Hype, Tempo view and Mixes tabs.
// Track names, artists, albums and file paths are swapped for made-up ones in the browser before each capture,
// so the pictures show no one's collection; recordings get made-up dates. What a library may not have just now (tracks
// without a colour, something to sync) is made up in the browser too, and no job is ever started. Drives headless Chrome over the DevTools protocol (node 22+).
//   node readme_shots.mjs <chrome> <base url> <out dir> <track path> [<shot>,<shot>…] [<path of a track whose keys differ>]
// readme_shots.py runs it against its own server.
import { spawn } from "node:child_process";
import { mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const [chrome, base, out, track, only, unsure] = process.argv.slice(2);
const want = name => !only || only.split(",").includes(name);
const port = 9300 + Math.floor(Math.random() * 500);
const proc = spawn(chrome, ["--headless=new", "--disable-gpu", `--remote-debugging-port=${port}`,
  `--user-data-dir=${mkdtempSync(join(tmpdir(), "readme-shots-"))}`, "about:blank"], { stdio: "ignore" });
const sleep = ms => new Promise(ok => setTimeout(ok, ms));
let target;
for (let i = 0; i < 50 && !target; i++) {
  try { target = (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find(t => t.type === "page"); } catch { await sleep(200); }
}
const ws = new WebSocket(target.webSocketDebuggerUrl);
await new Promise(ok => ws.addEventListener("open", ok));
let id = 0;
const pending = new Map();
ws.addEventListener("message", e => { const m = JSON.parse(e.data); pending.get(m.id)?.(m); pending.delete(m.id); });
const send = (method, params = {}) => new Promise(ok => { pending.set(++id, ok); ws.send(JSON.stringify({ id, method, params })); });
const evaluate = async expression => (await send("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true })).result.result.value;

// Runs in the page before its own script: wide panel, and every API answer's names replaced as it arrives.
const ANON = `(() => {
  try { localStorage.setItem("ta-drawer-wide", "1"); localStorage.removeItem("ta-theme"); } catch (e) {}
  const A = ["Nova", "Kaelo", "Mirren", "Sola", "Vantage", "Lumen", "Oskar Vale", "Ilse", "Tidewalk", "Arden", "Juno Park", "Halcyon",
    "Rhea Moss", "Calder", "Fenwick", "Seren", "Atlas Grey", "Maren", "Velo", "Quill", "Ember Lane", "Orrin", "Talis", "Wren"];
  const W1 = ["Velvet", "Neon", "Silver", "Midnight", "Golden", "Distant", "Electric", "Hidden", "Endless", "Crystal", "Northern", "Paper",
    "Solar", "Glass", "Wild", "Quiet", "Burning", "Open", "Falling", "Lunar"];
  const W2 = ["Horizon", "Tide", "Signal", "Garden", "Engine", "Mirage", "Pulse", "Harbour", "Echo", "Skyline", "Current", "Orbit",
    "Bloom", "Static", "Meridian", "Rain", "Circuit", "Ritual", "Shore", "Lights"];
  const h = s => { let x = 2166136261; for (const c of s) x = Math.imul(x ^ c.codePointAt(0), 16777619) >>> 0; return x; };
  const MAP = new Map(), SAFE = new Set();  // SAFE: genre, style and instrument words (an artist may be called "Techno")
  const fake = (real, make) => { if (!real || typeof real !== "string") return real; if (!MAP.has(real)) MAP.set(real, make(real)); return MAP.get(real); };
  // brackets stay only when they name nobody: a remixer's name is a real one
  const title = s => { const m = s.match(/\\s*(\\((?:original|extended|club|radio|dub|instrumental)(?: (?:mix|edit|version))?\\))\\s*$/i), x = h(s); return W1[x % W1.length] + " " + W2[(x >>> 8) % W2.length] + (m ? " " + m[1] : ""); };
  const artist = s => s.split(/\\s*(?:,|&| x | feat\\.? | ft\\. )\\s*/i).slice(0, 3).map(p => A[h(p) % A.length]).join(", ");
  const walk = o => {
    if (Array.isArray(o)) return o.forEach(walk);
    if (!o || typeof o !== "object") return;
    for (const k of ["genre", "genre_2", "genre_3", "my_genre", "tag_genre", "styles", "instruments", "label"])
      if (typeof o[k] === "string") o[k].split(/[;,&]|\\s[\\d.]+/).forEach(w => w.trim() && SAFE.add(w.trim()));
    const row = typeof o.path === "string" || "title" in o || "artist" in o;  // a track, not e.g. a tempo view's folder
    if (typeof o.title === "string") o.title = fake(o.title, title);
    if (typeof o.artist === "string") o.artist = fake(o.artist, artist);
    if (typeof o.album === "string") o.album = fake(o.album, () => "Compilation " + (h(o.album) % 90 + 10));
    if (row) for (const k of ["filename", "file", "folder"]) if (typeof o[k] === "string") o[k] = fake(o[k], () => "track-" + (h(o[k]) % 900 + 100));
    if (typeof o.path === "string" && (o.title || o.artist)) MAP.set("__path__" + o.path, (o.artist || "Artist") + " - " + (o.title || "Track") + ".mp3");
    Object.values(o).forEach(walk);
  };
  // a recording's name says when a set was played: each gets a made-up evening, the first one seen the newest
  const REC = new Map(), two = n => String(n).padStart(2, "0"), stem = p => p.split(/[\\\\/]/).pop().replace(/\\.[^.]+$/, "");
  const evening = name => { if (!REC.has(name)) REC.set(name, new Date(2026, 10, 27 - 7 * REC.size, 19 + h(name) % 4, h(name) % 60, 12)); return REC.get(name); };
  const recName = t => "Recording_" + t.getFullYear() + "-" + two(t.getMonth() + 1) + "-" + two(t.getDate()) + "_" + two(t.getHours()) + "h" + two(t.getMinutes()) + "m" + two(t.getSeconds()) + "s";
  const dates = o => {
    if (Array.isArray(o)) return o.forEach(dates);
    if (!o || typeof o !== "object") return;
    const k = typeof o.recording === "string" ? "recording" : Array.isArray(o.timeline) && typeof o.file === "string" ? "file" : "";
    if (k && o[k]) {
      const t = evening(stem(o[k])), name = recName(t);
      o[k] = name + ".wav";
      if (k === "recording" && typeof o.name === "string") o.name = name + ".json";
      if (o.recording_start) o.recording_start = name.slice(10, 20) + " " + name.slice(21, 29).replace(/[hm]/g, ":");
      if (o.modified) o.modified = t / 1000 + 9000;
      if (o.analysed_at) o.analysed_at = new Date(+t + 9e6).toISOString();
    }
    Object.values(o).forEach(dates);
  };
  // the "new tracks" picture: nine tracks of different colours, as if they had none in the DJ app yet
  const NEW = 9;
  const uncolour = d => {
    if (d.scan) Object.assign(d.scan, { uncoloured: NEW, app_not_scanned: 0 });
    const all = (d.tracks || []).filter(t => t.type === "track" && t.dj && t.title && t.artist && t.color), by = new Map();
    for (const t of all.sort((a, b) => h(a.path) - h(b.path))) by.set(t.color, [...(by.get(t.color) || []), t]);
    for (let i = 0, n = 0; n < NEW && i < all.length; i++) for (const l of by.values()) if (l[i] && n < NEW) n++, Object.assign(l[i], { traktor_color: null, colour_set: null, held_colour: null, colour_guess: false });
  };
  const orig = window.fetch;
  window.fetch = async (...a) => {
    const r = await orig(...a);
    if (!String(a[0]?.url || a[0]).includes("/api/") || !(r.headers.get("content-type") || "").includes("json")) return r;
    const d = await r.json();
    walk(d);
    if (location.hash.startsWith("#mixes")) dates(d);
    if (location.hash.includes("suggested")) uncolour(d);
    return new Response(JSON.stringify(d), { status: r.status, statusText: r.statusText, headers: r.headers });
  };
  // Anything a name still reaches (text built from a file name, a tooltip) and every path, just before a capture.
  // \`names\` false: only paths, for a part of the page that shows no track (an album may be called like a word of it).
  window.__scrub = (names = true) => {
    const pairs = !names ? [] : [...MAP].filter(([k]) => !k.startsWith("__path__") && k.length > 2 && ![...SAFE].some(w => w.includes(k))).sort((a, b) => b[0].length - a[0].length);
    const clean = s => { for (const [k, v] of pairs) s = s.split(k).join(v); return s.replace(/(\\/Users|\\/Volumes|\\/home)\\/\\S*/g, p => p.includes("/data/") ? "data/" + p.split("/data/").pop() : "~/Music/Tracks"); };
    const dd = document.querySelector("#drawer.open .facts dd.mono"), p = document.querySelector("#drawer")?.dataset.path;
    if (dd && p) dd.textContent = "~/Music/Tracks/" + (MAP.get("__path__" + p) || "track.mp3");
    const tw = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    for (let n; (n = tw.nextNode());) { const c = clean(n.nodeValue); if (c !== n.nodeValue) n.nodeValue = c; }
    for (const el of document.querySelectorAll("[title],[data-tip],input[value]"))
      for (const at of ["title", "data-tip", "value"]) if (el.hasAttribute(at)) el.setAttribute(at, clean(el.getAttribute(at)));
    // what waits to be written floats over the page, and the next step is this library's: left out of the picture
    for (const id of ["tray", "setupnote", "lexnote"]) document.getElementById(id)?.style.setProperty("display", "none");
  };
})()`;
await send("Page.enable");
await send("Network.enable");
await send("Network.setBlockedURLs", { urls: ["*/api/art*"] });  // real covers: the tiles show the made-up names' initials instead
await send("Page.addScriptToEvaluateOnNewDocument", { source: ANON });

// in page coordinates, as the screenshot clip takes them (the page may be scrolled under the fixed panel)
const R = `const R = e => { const b = e.getBoundingClientRect(), y = b.y + scrollY; return { x: b.x + scrollX, y, w: b.width, h: b.height, b: y + b.height }; };
  const sec = h3 => [...document.querySelectorAll("#drawer .section")].find(s => s.querySelector("h3")?.textContent.startsWith(h3));`;
// clip: an expression giving {x, y, w, h}, measured after the scrub (it hides a section, so the layout moves)
async function shot(name, expr, names = true) {
  await evaluate(`window.__scrub(${names})`);
  await sleep(500);
  const clip = await evaluate(expr);
  const r = await send("Page.captureScreenshot", { format: "png", clip: { x: clip.x, y: clip.y, width: clip.w, height: clip.h, scale: 1 } });
  writeFileSync(join(out, name), Buffer.from(r.result.data, "base64"));
  console.log(`  ${join(out, name)}  ${Math.round(clip.w)}x${Math.round(clip.h)}`);
}
const open = async (hash, width, height, ready) => {
  await send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 2, mobile: false });
  await send("Emulation.setScrollbarsHidden", { hidden: hash !== "overview" });  // the Overview's numbers in the docs were placed with one
  await send("Page.navigate", { url: "about:blank" });
  await send("Page.navigate", { url: `${base}/#${hash}` });
  await until(`${ready} && !document.querySelector(".loading")`, 30000);
  await sleep(1500);
};
// What a sync's preview answers (crates/library/src/changes.rs), about tracks of the list: the page asks this instead of
// starting a job.
const SYNC = `startJob = async () => {
  const pool = S.tracks.native.filter(t => t.type === "track" && t.title && t.artist && t.genre), step = pool.length / 9 | 0, t = i => pool[i * step + 3];
  const row = (i, ...changes) => ({ path: t(i).path, file: t(i).file, changes }), f = (field, from, to) => ({ field, from, to });
  const cue = (n, name, to) => ({ field: "cues", do: "add", cue: "Cue " + n, name, from: "", to });
  const idle = { changed: false };
  return { result: { app: "Traktor", changed: true, steps: {
    tracks: idle,
    genres: { changed: true, track_changes: [row(0, f("colour", "", "Orange"), f("genre", "", t(0).genre)), row(1, f("colour", "", "Magenta"), f("genre", "Dance", t(1).genre))] },
    hype: idle,
    cues: { changed: true, track_changes: [row(3, cue(4, "Breakdown", "2:32.6"), cue(5, "Drop", "3:02.4"))] },
    grids: idle, crates: idle, samples: idle } } };
}; writeDialog("sync"); 0`;
const until = async (test, ms) => { for (let t = 0; t < ms && !(await evaluate(test)); t += 500) await sleep(500); };

for (const scheme of ["light", "dark"]) {
  await send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: scheme }] });

  if (want("overview")) await open("overview", 1400, 1400, `!!document.querySelector("main .card, main section")`);
  if (want("overview")) await shot(`overview-${scheme}.png`, `(() => { ${R} const b = Math.max(...[...document.querySelectorAll("main > *, main section, main .card")].map(e => R(e).b));
    return { x: 0, y: 0, w: 1400, h: Math.min(b + 20, 1400) }; })()`);

  if (want("new-tracks")) {  // five of them ticked, and the menu that takes their colours open
    await open("tracks?q=colour:suggested", 1100, 900, `document.querySelectorAll("#ttable tbody input[type=checkbox]").length > 1`);
    for (let i = 0; i < 5; i++) await evaluate(`document.querySelectorAll("#ttable tbody input[type=checkbox]")[${i}].click()`);
    await evaluate(`window.__scrub(); document.querySelector("#selbar [data-take]").click()`);  // scrubbed first: hiding the notes moves the button
    await shot(`new-tracks-${scheme}.png`, `({ x: 0, y: 0, w: 1100, h: 800 })`);
  }
  if (want("sync")) {
    await open("setup", 680, 1300, `!!document.querySelector("main .card")`);
    await evaluate(SYNC);
    await until(`!!document.querySelector("dialog.write [data-go]")`, 10000);
    await shot(`sync-${scheme}.png`, `(() => { ${R} const d = R(document.querySelector("dialog.write")); return { x: d.x - 16, y: d.y - 16, w: d.w + 32, h: d.h + 32 }; })()`);
  }
  if (want("genres")) {  // Setup's two genre steps; the ones between left out
    await open("setup", 640, 4200, `!!document.querySelector("#wr-tag")`);
    await evaluate(`{ const at = id => document.querySelector(id).closest(".step"), a = at("#wr-tag"), b = at("#wr-traktor"); for (let s = a.nextElementSibling; s !== b; s = s.nextElementSibling) s.style.display = "none"; }`);
    await shot(`genres-${scheme}.png`, `(() => { ${R} const b = R(document.querySelector("#wr-traktor").closest(".step")), c = R(document.querySelector("#wr-tag").closest(".card, section"));
      return { x: c.x, y: c.y, w: c.w, h: b.b - c.y - 2 }; })()`, false);
  }
  if (want("hype")) {
    await open("hype", 1200, 1000, `document.querySelectorAll("main tbody tr").length > 5`);
    await shot(`hype-${scheme}.png`, `({ x: 0, y: 0, w: 1200, h: 660 })`);
  }
  if (want("tempo")) {
    await open("tempo", 1000, 1200, `document.querySelectorAll("main .card").length > 3`);
    await shot(`tempo-${scheme}.png`, `({ x: 0, y: 0, w: 1000, h: 660 })`);
  }
  if (want("mixes")) {
    await open("mixes", 1400, 1500, `!!document.querySelector("#mix .card")`);
    await shot(`mixes-${scheme}.png`, `(() => { ${R} const t = [...document.querySelectorAll("#mix .card")].find(c => /^Timeline/.test(c.textContent.trim())); return { x: 0, y: 0, w: 1400, h: R(t).b + 16 }; })()`);
  }

  if (want("key") && unsure) {  // the Key line under a waveform, opened: the two keys to play and the buttons that decide
    await open("tracks/" + encodeURIComponent(unsure), 1000, 3000, `!!document.querySelector("#kr-open") && !/Listening for|Checking where/.test(document.querySelector("#drawer").innerText)`);
    await evaluate(`document.querySelector("#kr-body") || document.querySelector("#kr-open").click()`);
    await sleep(1500);
    await shot(`key-${scheme}.png`, `(() => { ${R} const d = R(document.querySelector("#drawer")), w = R(document.querySelector("#cuebox .wavewrap")), k = R(document.querySelector("#kr-body")); return { x: d.x, y: w.y - 1, w: d.w, h: k.b + 14 - w.y + 1 }; })()`);
  }

  if (!want("track") && !want("cues")) continue;
  // Tall window: the panel is fixed to it, so all of it is on screen at once.
  await send("Emulation.setDeviceMetricsOverride", { width: 1400, height: 4200, deviceScaleFactor: 2, mobile: false });
  await send("Page.navigate", { url: "about:blank" });
  await send("Page.navigate", { url: `${base}/#tracks/${encodeURIComponent(track)}` });
  // waveform drawn, loop parts heard (Demucs, the first time a few seconds a loop), the grid checked
  await until(`!!document.querySelector("#cuebox canvas") && !/Listening for|Checking where/.test(document.querySelector("#drawer").innerText)`, 90000);
  await sleep(3000);
  // the analysis: the panel's top, then its Genre, Mood and Colour scale folds (the sections between left out)
  await evaluate(`document.querySelectorAll("#drawer details.fold[data-fold]").forEach(d => { const on = ["genre", "mood", "scale"].includes(d.dataset.fold); d.open = on; d.style.display = on ? "" : "none"; });
    { const s = [...document.querySelectorAll("#drawer .section")].find(s => s.querySelector("h3")?.textContent.startsWith("Cues and phrases")); if (s) s.style.display = "none"; }`);
  await shot(`track-${scheme}.png`, `(() => { ${R} const d = R(document.querySelector("#drawer")), g = R(document.querySelector('#drawer details.fold[data-fold="scale"]')); return { x: d.x, y: d.y, w: d.w, h: g.b + 16 - d.y }; })()`);
  await evaluate(`document.querySelectorAll("#drawer .section, #drawer details.fold[data-fold]").forEach(s => { s.style.display = ""; })`);
  // the deck and waveform: from "Cues and phrases" down to the Keys / Legend line under the waveform
  await shot(`cues-${scheme}.png`, `(() => { ${R} const d = R(document.querySelector("#drawer")), c = R(sec("Cues and phrases"));
    const l = [...document.querySelectorAll("#cuebox summary")].find(e => /Legend/.test(e.textContent));
    return { x: d.x, y: c.y - 12, w: d.w, h: (l ? R(l).b + 12 : c.b) - c.y + 12 }; })()`);
}
ws.close();
proc.kill();
