// The web page in headless Chrome over the DevTools protocol (node 22+), for scripts/ux.py (docs/UX.md):
//   node scripts/ux.mjs shots <chrome> <base URL> <out folder> [--state S] [--tab T] [--width W] [--theme light|dark]
//   node scripts/ux.mjs budget <chrome> <base URL> [--runs 3]          (prints the numbers as JSON)
// shots: scripts/ux_shots.json's tabs × widths × themes for one state, at 2×, as <state>-<tab>-<width>-<theme>.png.
// budget: times read in the page (performance.now()), so the protocol's own delays don't count.
import { spawn } from "node:child_process";
import { mkdtempSync, readFileSync, writeFileSync, mkdirSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";

const [cmd, chrome, base, ...rest] = process.argv.slice(2);
const opt = (name) => rest.flatMap((x, i) => (x === `--${name}` ? [rest[i + 1]] : []));
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
const log = (...a) => console.error(...a);  // stdout is the budget's JSON

// ---------- the browser ----------
const port = 9300 + Math.floor(Math.random() * 500);
const profile = mkdtempSync(join(tmpdir(), "ux-"));
const proc = spawn(chrome, ["--headless=new", "--disable-gpu", "--hide-scrollbars", "--no-first-run",
  `--remote-debugging-port=${port}`, `--user-data-dir=${profile}`, "about:blank"], { stdio: "ignore" });
const quit = () => { try { proc.kill(); } catch {} try { rmSync(profile, { recursive: true, force: true }); } catch {} };
process.on("exit", quit);
let target;
for (let i = 0; i < 75 && !target; i++) {
  try { target = (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find((t) => t.type === "page"); } catch { await sleep(200); }
}
if (!target) { log("Chrome didn't start"); process.exit(1); }
const ws = new WebSocket(target.webSocketDebuggerUrl);
await new Promise((ok) => ws.addEventListener("open", ok));
let id = 0;
const pending = new Map();
ws.addEventListener("message", (e) => { const m = JSON.parse(e.data); pending.get(m.id)?.(m); pending.delete(m.id); });
const send = (method, params = {}) => new Promise((ok) => { pending.set(++id, ok); ws.send(JSON.stringify({ id, method, params })); });
const evaluate = async (expression) => {
  const r = await send("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true });
  if (r.result?.exceptionDetails) log("  js error:", r.result.exceptionDetails.exception?.description?.split("\n")[0]);
  return r.result?.result?.value;
};
await send("Page.enable");
await send("Runtime.enable");

// In every page, before its own scripts: the theme, nothing remembered from an earlier page, extra css, and a
// watch on #main. A tab is settled when #main has shown "Loading…" (or the address changed) and then holds none
// (route() always shows it first); window.__ux.settled is that moment, __ux.firstRow the first row of the Tracks
// table.
let scriptId = null;
async function prepare(theme, css = "") {
  if (scriptId) await send("Page.removeScriptToEvaluateOnNewDocument", { identifier: scriptId });
  scriptId = (await send("Page.addScriptToEvaluateOnNewDocument", { source: `
    try { localStorage.clear(); sessionStorage.clear(); localStorage.setItem("ta-theme", ${JSON.stringify(theme)}); } catch (e) {}
    window.__ux = { seen: false, settled: null, firstRow: null, reset() { this.seen = false; this.settled = null; this.firstRow = null; } };
    // added before the page's own (route), so it runs first: a tab drawn in the same task as route()'s "Loading…"
    // (an empty Tempo view) never shows it to the observer
    addEventListener("hashchange", () => { window.__ux.seen = true; });
    new MutationObserver(() => {
      const u = window.__ux, main = document.getElementById("main");
      if (!main) return;
      if (main.querySelector(".loading")) u.seen = true;
      else if (u.seen && u.settled === null) u.settled = performance.now();
      if (u.firstRow === null && document.querySelector("#ttable tbody tr")) u.firstRow = performance.now();
    }).observe(document, { childList: true, subtree: true, attributes: true, attributeFilter: ["class"] });
    document.addEventListener("DOMContentLoaded", () => { const st = document.createElement("style"); st.textContent = ${JSON.stringify(css)}; document.head.append(st); });
  ` })).result.identifier;
}
async function viewport(width, scale = 2) {
  await send("Emulation.setDeviceMetricsOverride", { width, height: 900, deviceScaleFactor: scale, mobile: width < 600 });
}
async function waitFor(expr, ms = 20000) {
  const t = Date.now();
  while (Date.now() - t < ms) {
    const v = await evaluate(expr);
    if (v !== null && v !== undefined && v !== false) return v;
    await sleep(50);
  }
  return null;
}
async function open(hash) {
  await send("Page.navigate", { url: "about:blank" });
  await sleep(100);
  await send("Page.navigate", { url: `${base}/#${hash}` });
  await waitFor(`document.readyState === "complete" && window.__ux && window.__ux.settled`);
}

// ---------- shots ----------
async function shots() {
  const list = JSON.parse(readFileSync(join(dirname(fileURLToPath(import.meta.url)), "ux_shots.json"), "utf8"));
  const [out] = rest, state = opt("state")[0];
  const tabs = opt("tab"), widths = opt("width").map(Number), themes = opt("theme");
  const todo = [];
  for (const t of list.tabs) {
    if (state && t.states && !t.states.includes(state)) continue;
    if (tabs.length && !tabs.includes(t.tab)) continue;
    for (const w of t.widths || list.widths) {
      if (widths.length && !widths.includes(w)) continue;
      for (const th of list.themes) if (!themes.length || themes.includes(th)) todo.push({ ...t, width: w, theme: th });
    }
  }
  mkdirSync(out, { recursive: true });
  const t0 = Date.now();
  for (const [i, s] of todo.entries()) {
    const t = Date.now(), name = `${state || "page"}-${s.tab}-${s.width}-${s.theme}`;
    await prepare(s.theme, `#main > * { animation: none !important; } ${s.css || ""}`);  // a shot could catch the fade-in half way
    await viewport(s.width);
    await open(s.hash);
    await sleep(s.wait ?? 1200);
    if (s.js) { await evaluate(`(async () => { ${s.js} })()`); await sleep(400); }
    let clip;
    if (s.clip) {
      const r = await evaluate(`(() => { const e = document.querySelector(${JSON.stringify(s.clip)}); if (!e) return null; const b = e.getBoundingClientRect(); return { x: b.left + scrollX, y: b.top + scrollY, w: b.width, h: b.height }; })()`);
      if (!r) { log(`  ${name}: no ${s.clip}`); continue; }
      clip = { x: Math.max(0, r.x - 12), y: Math.max(0, r.y - 12), width: Math.min(s.width, r.w + 24), height: Math.min(s.maxH || 99999, r.h + 24), scale: 1 };
    } else {
      const h = await evaluate(`document.documentElement.scrollHeight`);
      clip = { x: 0, y: 0, width: s.width, height: Math.min(h, s.maxH || 4000), scale: 1 };
    }
    const shot = await send("Page.captureScreenshot", { format: "png", clip, captureBeyondViewport: true });
    writeFileSync(join(out, name + ".png"), Buffer.from(shot.result.data, "base64"));
    log(`[${i + 1}/${todo.length}] ${name} ${Math.round(clip.width)}×${Math.round(clip.height)} ${((Date.now() - t) / 1000).toFixed(1)} s (total ${((Date.now() - t0) / 1000).toFixed(0)} s)`);
  }
}

// ---------- budget ----------
const TABS = ["overview", "tracks", "hype", "colours", "tempo", "mixes", "files", "setup"];
const KEYS = ["e", "l", "Backspace", "Backspace", "o"];
const med = (xs) => { const s = [...xs].sort((a, b) => a - b); return s.length ? s[Math.floor((s.length - 1) / 2)] : null; };
const pair = (xs) => { xs = xs.filter((x) => x !== null && x !== undefined); return xs.length ? [med(xs), Math.max(...xs)] : [null, null]; };
const r1 = (x) => (x === null ? null : Math.round(x));

// the slowest /api/ call since the last clear, as "path N ms"
const slowestApi = `(() => { const e = performance.getEntriesByType("resource").filter(r => r.name.includes("/api/"))
  .sort((a, b) => b.duration - a.duration)[0]; return e ? new URL(e.name).pathname + " " + Math.round(e.duration) + " ms" : ""; })()`;

async function key(k) {
  const special = { Backspace: { code: "Backspace", windowsVirtualKeyCode: 8 } };
  const p = special[k] ? { key: k, ...special[k] } : { key: k, text: k, code: "Key" + k.toUpperCase(), windowsVirtualKeyCode: k.toUpperCase().charCodeAt(0) };
  await send("Input.dispatchKeyEvent", { type: "keyDown", ...p });
  await send("Input.dispatchKeyEvent", { type: "keyUp", ...p });
}

async function budget() {
  const runs = Number(opt("runs")[0] || 3);
  const cold = Object.fromEntries(TABS.map((t) => [t, []])), sw = Object.fromEntries(TABS.map((t) => [t, []]));
  const api = Object.fromEntries(TABS.map((t) => [t, []])), firstRows = [], keys = [];
  await viewport(1280);
  await prepare("light");
  const TIMEOUT = 20000;
  for (let run = 1; run <= runs; run++) {
    // cold: a fresh load of each tab's address, from the navigation's start
    for (const t of TABS) {
      await open(t);
      const v = await evaluate(`window.__ux.settled`);
      cold[t].push(v ?? TIMEOUT);
      if (t === "tracks") firstRows.push(await evaluate(`window.__ux.firstRow`));  // null: the tab settled with no rows
      await sleep(300);
    }
    // switching: from Overview through every tab, as a click on the tab bar does (its hash)
    await open("overview");
    await sleep(1000);
    for (const t of TABS.slice(1).concat(["overview"])) {
      await evaluate(`performance.clearResourceTimings(); window.__ux.reset(); window.__ux.t0 = performance.now(); location.hash = ${JSON.stringify(t)}; true`);
      const done = await waitFor(`window.__ux.settled`, TIMEOUT);
      sw[t].push(done === null ? TIMEOUT : done - (await evaluate(`window.__ux.t0`)));
      api[t].push(await evaluate(slowestApi));
      await sleep(800);  // the background calls a tab starts finish before the next switch
    }
    // a keystroke in Tracks' search: from the key's event to the table redrawn and painted
    await open("tracks");
    await sleep(800);
    await evaluate(`document.getElementById("q").focus(); window.__ks = [];
      document.addEventListener("keydown", e => {
        const t0 = e.timeStamp, box = document.getElementById("ttable") || document.getElementById("main");
        const mo = new MutationObserver(() => { mo.disconnect(); requestAnimationFrame(() => { const ch = new MessageChannel();
          ch.port1.onmessage = () => window.__ks.push(performance.now() - t0); ch.port2.postMessage(0); }); });
        mo.observe(box, { childList: true, subtree: true, characterData: true });
        setTimeout(() => mo.disconnect(), 3000);
      }, true); true`);
    for (const [i, k] of KEYS.entries()) {
      await key(k);
      const got = await waitFor(`window.__ks.length >= ${i + 1}`, 3000);
      if (!got) await evaluate(`window.__ks.push(3000)`);
      await sleep(300);
    }
    keys.push(...(await evaluate(`window.__ks`)));
    log(`  run ${run}/${runs} done`);
  }
  const tabs = Object.fromEntries(TABS.map((t) => [t, { switch: pair(sw[t]).map(r1), cold: pair(cold[t]).map(r1),
    api: api[t].filter(Boolean).sort((a, b) => parseInt(b.split(" ").at(-2)) - parseInt(a.split(" ").at(-2)))[0] || "" }]));
  console.log(JSON.stringify({ tabs, first_rows: pair(firstRows).map(r1), keystroke: pair(keys).map(r1), keys: keys.map(r1) }));
}

try {
  if (cmd === "shots") await shots();
  else if (cmd === "budget") await budget();
  else { log("usage: ux.mjs shots|budget <chrome> <base URL> …"); process.exitCode = 2; }
} finally {
  ws.close();
  quit();
}
