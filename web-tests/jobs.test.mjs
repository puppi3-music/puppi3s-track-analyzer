// A job while the server is started again, Recent changes' undo, errors in the page's words, and a tempo view deleted while
// it's on screen (jobs-update.js, core.js, gridcheck.js, library-overview.js): node --test web-tests/*.test.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import vm from "node:vm";

const read = n => fs.readFileSync(new URL(`../resources/web/js/${n}.js`, import.meta.url), "utf8");
const part = (n, from, to) => { const t = read(n), a = t.indexOf(from), b = t.indexOf(to, a); assert.ok(a >= 0 && b > a, `${n}: ${from}`); return t.slice(a, b); };
const plain = x => JSON.parse(JSON.stringify(x));  // a vm object, as one of this realm
const tick = () => new Promise(ok => setTimeout(ok, 5));

function jobs(more = {}) {
  const nothing = () => {}, asked = [];
  const box = vm.createContext({ console, document: { addEventListener: nothing, querySelector: () => null, querySelectorAll: () => [] }, $: () => null, setTimeout: () => 0, clearTimeout: nothing,
    esc: x => String(x ?? ""), S: { page: "hype", tracks: {} }, api: async (_, q) => { asked.push(q.since); return { job: box.answer }; }, answer: null, ended: [], ...more });
  vm.runInContext(part("jobs-update", "const JOB =", "// What a writer reported"), box);
  const run = code => vm.runInContext(code, box);
  run("jobBar = nextStep = rerenderSetup = () => {}; jobEnded = j => ended.push([j.id, j.error ?? null]);");
  return { box, run, asked, poll: async answer => { box.answer = answer; await run("jobPoll()"); } };
}
const job = (id, more = {}) => ({ id, running: true, action: "scan", label: "Scan", lines: ["a"], line_to: 1, ended: [], ...more });

test("a job the server forgot (it was started again) ends as interrupted", async () => {
  const p = jobs({ postJSON: async () => ({ job: job(5) }) });
  p.box.answer = job(5);
  let end; const done = p.run("startJob('scan')").then(j => end = j);
  await tick();
  assert.ok(p.run("jobRunning()"));
  await p.poll(null);
  await done;
  assert.match(end.error, /^Interrupted/);
  assert.equal(p.run("jobRunning()"), false);
  assert.equal(p.run("JOB.waiters.length"), 0);
  assert.equal(p.run("JOB.since"), 0);  // the next job's log from its start
  assert.equal(p.box.ended.length, 1);
  await p.poll(null);
  assert.equal(p.box.ended.length, 1, "said once");
});
test("another job on the new server: the old one ends, the new one's log is read from its start", async () => {
  const p = jobs();
  p.run("JOB.seenEnd = null");
  await p.poll(job(5, { line_to: 7 }));
  await p.poll(job(9, { lines: ["new"] }));
  assert.deepEqual(plain(p.box.ended).map(e => e[0]), [5]);
  assert.deepEqual(p.asked, [0, 7, 0]);
  assert.deepEqual(plain(p.run("[JOB.job.id, JOB.lines, JOB.failed.length]")), [9, ["new"], 1]);
  await p.poll(job(9, { running: false, lines: [], error: null }));
  assert.deepEqual(plain(p.box.ended).map(e => e[0]), [5, 9]);
});
test("a job that ended between two polls isn't called interrupted", async () => {
  const p = jobs();
  p.run("JOB.seenEnd = null");
  await p.poll(job(5));
  await p.poll(job(6, { ended: [{ id: 5, error: null }] }));
  assert.deepEqual(plain(p.box.ended), [[5, null]]);
});
test("an answer from before a job was started doesn't end it", async () => {
  const p = jobs({ postJSON: async () => ({ job: job(6) }) });
  p.box.answer = job(5, { running: false });
  let end = null; p.run("startJob('scan')").then(j => end = j);
  await tick();
  assert.equal(end, null);
  await p.poll(job(6, { running: false, error: null }));
  await tick();
  assert.equal(end.id, 6);
});

function undo(c, post) {
  const sent = [], dialogs = [], parts = {};
  const el = s => parts[s] ||= { dataset: {}, hidden: true };
  const box = vm.createContext({ c, document: { createElement: () => ({ addEventListener() {}, querySelector: el, showModal() {}, close() {}, remove() {} }), body: { appendChild() {} } },
    postJSON: async (url, b) => { sent.push([url, b]); return post?.(); }, writeDialog: (a, o) => dialogs.push([a, o]), esc: String, DJ: () => "Traktor", HISTORY: { when: String }, undoTable() {}, forPage: String,
    recentChanges: () => sent.push("read again"), toast() {}, S: {}, trayDraw() {}, rerenderSetup() {}, reloadList() {} });
  vm.runInContext(part("jobs-update", "let CHANGES =", "async function recentChanges").replace("let CHANGES = null", "var CHANGES, SETUP"), box);
  vm.runInContext(read("jobs-update").slice(read("jobs-update").indexOf("function undoChange")), box);
  vm.runInContext("undoChange(c)", box);
  return { sent, dialogs, go: () => parts["[data-go]"].onclick(), err: () => parts[".err"] };
}
test("Recent changes sends the backup of the change its row shows", async () => {
  for (const [kind, url] of [["cues", "/api/cues/undo"], ["grids", "/api/grid/undo"]]) {
    const u = undo({ undo: kind, backup: "/b/1", label: "x", at: "y" });
    await u.go();
    assert.deepEqual(plain(u.sent), [[url, { backup: "/b/1" }]]);
  }
  assert.deepEqual(plain(undo({ undo: "traktor_undo", backup: "/b/1" }).dialogs), [["traktor_undo", { backup: "/b/1" }]]);
  assert.deepEqual(plain(undo({ undo: "sync_undo" }).dialogs), [["sync_undo", {}]]);
});
test("a refused undo says why and reads the changes again", async () => {
  const u = undo({ undo: "cues", backup: "/b/1", label: "x", at: "y" }, () => { throw new Error("written again since"); });
  await u.go();
  assert.equal(u.err().textContent, "written again since");
  assert.equal(u.sent.at(-1), "read again");
});

// The write dialog, its buttons pressed by name: "go", "undo", "force", "again". `answers`: each job's answer in turn.
async function dialog(action, options, st, answers) {
  const started = [], again = [], on = {};
  let html = "";
  const el = s => {
    const name = /^\[data-(\w+)\]$/.exec(s)?.[1];
    if (!name || !html.includes(`data-${name}`)) return null;
    return { addEventListener: (_, f) => on[name] = f, set onclick(f) { on[name] = f; }, innerHTML: "" };
  };
  const dlg = { addEventListener() {}, querySelector: el, querySelectorAll: () => [], showModal() {}, close() {}, remove() {}, set innerHTML(h) { html = h; for (const k in on) delete on[k]; } };
  const box = vm.createContext({ document: { createElement: () => dlg, body: { appendChild() {} } }, esc: x => String(x ?? ""), forPage: String, confirm: () => true, S: {}, SETUP: st, JOB: { listeners: new Set() },
    getSetup: async () => st, getTracks: async () => {}, DJ: () => "Traktor", nothingToDo: () => false, resultSummary: () => "", colourResult: (_, r) => r, stemsResult: (_, r) => r, undoTable() {}, restartApp() {},
    startJob: async (a, o, dry) => { started.push([a, plain(o), dry]); return answers.shift(); }, rerenderSetup: () => again.push("setup"), recentChanges: () => again.push("changes") });
  vm.runInContext(part("jobs-update", "const TOUCHES_TRAKTOR =", "// ---------- updating the app"), box);
  vm.runInContext("writeDialog", box)(action, options);
  await tick();
  return { started, again, box, html: () => html, has: k => k in on, press: async k => { assert.ok(on[k], `no ${k} in ${html}`); on[k](); await tick(); } };
}
const OLD = { undo_backup: "/nml/old", traktor_backup: "old", actions: {} };
const ended = (result, more = {}) => ({ result, undo: "traktor_undo", error: null, ...more });
test("the Undo after a write names and sends that write's own backup", async () => {
  for (const [action, result] of [["hype_traktor", { changed: true, backup: "/nml/new" }], ["colors_recolour", { changed: true, undo: "x", traktor: { changed: true, backup: "/nml/new" } }]]) {
    const d = await dialog(action, { colours: true }, OLD, [ended(result), ended(result), ended({ restored_from: "/nml/new" }, { undo: null })]);
    await d.press("go");
    assert.match(d.html(), /Backup: <span class="mono">\/nml\/new</, action);
    await d.press("undo");
    assert.match(d.html(), /backup <span class="mono">new</);  // not the one Setup had before the write
    await d.press("go");
    assert.deepEqual(d.started.at(-1), ["traktor_undo", { backup: "/nml/new" }, false], action);
  }
});
test("a write that made no backup offers no undo of an earlier one", async () => {
  const r = { changed: false, marked_up_to_date: 1 }, d = await dialog("hype_traktor", {}, OLD, [ended(r), ended(r)]);
  await d.press("go");
  assert.match(d.html(), /Done/);
  assert.equal(d.has("undo"), false);
});
test("the undo of a tempo view keeps the write's options", async () => {
  const r = { changed: true, backup: "/nml/new" }, o = { bpm: 145, lexicon: true }, d = await dialog("tempo_load", o, OLD, [ended(r, { undo: "tempo_native" }), ended(r, { undo: "tempo_native" }), ended({})]);
  await d.press("go"); await d.press("undo");
  assert.deepEqual(d.started.at(-1), ["tempo_native", o, true]);
});
test("Setup's undo sends the backup its dialog names, also with force", async () => {
  const st = { ...OLD, undo_backup: "C:\\nml\\collection.before-1", traktor_backup: "collection.before-1" };
  const d = await dialog("traktor_undo", {}, st, [{ error: "changed since the write. Run again with --force to restore anyway." }, ended({}, { undo: null })]);
  assert.match(d.html(), /backup <span class="mono">collection\.before-1</);
  await d.press("go");
  await d.press("force");
  assert.deepEqual(d.started, [["traktor_undo", { backup: st.undo_backup }, false], ["traktor_undo", { backup: st.undo_backup, force: true }, false]]);
});
test("Setup's undo refused for a later write reads Setup again", async () => {
  const d = await dialog("traktor_undo", {}, OLD, [{ error: "Not undone: collection.nml was written again since" }]);
  await d.press("go");
  assert.match(d.html(), /written again since/);
  assert.equal(d.box.SETUP, null);
  assert.deepEqual(d.again, ["setup", "changes"]);
  // a sync's undo has its own record: no backup named or sent
  const s = await dialog("sync_undo", {}, OLD, [ended({}, { undo: null })]);
  assert.doesNotMatch(s.html(), /class="mono"/);
  await s.press("go");
  assert.deepEqual(s.started, [["sync_undo", {}, false]]);
});

function page(answers, S) {
  const calls = [], kept = {};
  const box = vm.createContext({ console, URLSearchParams, setTimeout, SNAP: null, START_HOW: "", S, DJ: () => "Traktor", esc: String, confirm: () => false,
    localStorage: { setItem: (k, v) => kept[k] = v }, history: {}, viewFill() {}, route: () => calls.push(`route ${S.lib}`), toast: m => calls.push(m), libNote() {}, stampNote() {}, stemNote() {}, modeSwitch() {},
    fetch: async url => { const [status, d] = answers[url.split("?")[0]]; return { ok: status < 400, status, statusText: "", json: async () => d }; } });
  const run = code => vm.runInContext(code, box);
  run(part("core", "const forPage =", "const LOCK ="));
  run(part("core", "const readJSON =", "async function acceptColours"));
  run(part("core", "async function api(", "// Under each"));
  run(part("core", "function setLib(", "let ROWS ="));
  run(part("gridcheck", "async function postJSON", "// Write every approval"));
  run("let LEX_DUE;" + part("library-overview", "async function loadLibs", "let LEX_DUE"));
  return { run, calls, kept };
}
const native = { libraries: [{ id: "native" }] };
test("every error comes in the page's words, whoever shows it", async () => {
  const error = "collection.nml changed since the write. Run again with --force to restore anyway.";
  const p = page({ "/api/x": [409, { error }] }, { lib: "native", page: "tracks" });
  for (const code of ["api('x')", "postJSON('/api/x', {})"])
    await assert.rejects(p.run(code), e => e.message === "collection.nml changed since the write.", code);
});
test("no tempo view message names the terminal", () => {
  const forPage = page({}, {}).run("forPage");
  for (const m of ["No 145 BPM tempo view yet. Make one with: dj-track-analyzer tempo scan --bpm 145\n  (or plan without --tempo: colours and hype at each track's own tempo)",
    "Lexicon still has the view. Switch it back: dj-track-analyzer tempo native --lexicon"]) assert.doesNotMatch(forPage(m), /dj-track-analyzer|--/);
});
test("a tempo view deleted while it's on screen: back to Own BPM", async () => {
  const gone = { "/api/stats": [409, { error: "No 145 BPM tempo view yet" }], "/api/libraries": [200, native] };
  const S = { lib: "at-145", page: "tracks" }, p = page(gone, S);
  await Promise.all([1, 2].map(() => assert.rejects(p.run("api('stats', { lib: 'at-145' })"))));
  assert.equal(S.lib, "native");
  assert.equal(p.kept["ta-lib"], "native");
  assert.equal(p.calls.length, 2, "drawn once");
  assert.equal(p.calls[0], "route native");
  assert.match(p.calls[1], /145 BPM tempo view isn't there/);
  // a tab that shows no library isn't drawn again (a form half filled in), and a view that's there stays
  const T = { lib: "at-145", page: "setup" }, q = page(gone, T);
  await q.run("loadLibs()");
  assert.deepEqual([T.lib, q.calls], ["native", []]);
  const U = { lib: "at-145", page: "tracks" }, r = page({ ...gone, "/api/libraries": [200, { libraries: [{ id: "native" }, { id: "at-145", bpm: 145 }] }] }, U);
  await assert.rejects(r.run("api('stats', { lib: 'at-145' })"));
  assert.deepEqual([U.lib, r.calls], ["at-145", []]);
});

test("the job bar follows the counter where it's ahead of the log lines (a download's MB), the line's number otherwise", () => {
  const box = vm.createContext({ esc: x => String(x ?? ""), HISTORY: { left: s => `${s} s left` }, mmss: s => `${s}s`, performance: { now: () => 0 } });
  vm.runInContext(part("jobs-update", "const jobCounter =", "// Queued mixes that failed"), box);
  const text = j => vm.runInContext(`progressText(${JSON.stringify(j)})`, box), bar = j => vm.runInContext(`progressBar(${JSON.stringify(j)})`, box);
  // a download: its line every 10 %, its counter every MB
  const dl = { progress: { done: 490, total: 699, eta: "4m", unit: "MB", what: "downloading x.ckpt" }, done: 504, total: 699, eta_s: 200, elapsed: 9 };
  assert.equal(text(dl), "504 of 699 MB · 200 s left · downloading x.ckpt");
  assert.match(bar(dl), /width:72%/);
  // before its first line: the counter alone
  assert.equal(text({ progress: null, done: 3, total: 699, eta_s: 9, elapsed: 1 }), "3 of 699 · 9 s left");
  // a scan: the line names track 3 while the counter has 2 done
  const scan = { progress: { done: 3, total: 17, eta: "2m", what: "a.mp3" }, done: 2, total: 17, eta_s: 100, elapsed: 9 };
  assert.equal(text(scan), "3 of 17 · a.mp3");
  assert.match(bar(scan), /width:18%/);
  // steps: unchanged
  assert.equal(text({ progress: { done: 1, total: 6, steps: true }, stage: "measuring", done: null, total: null, elapsed: 5 }), "Step 2 of 6: Measuring · 5s so far");
});

test("the stems dialogs' time: minutes of audio × the seconds a minute takes (an export's was 60 times that)", () => {
  const box = vm.createContext({});
  vm.runInContext(part("jobs-update", "const stemsSecs =", "// How many of the tracks") + "; out = { stemsSecs, aboutTime };", box);
  const { stemsSecs, aboutTime } = box.out;
  assert.equal(stemsSecs(6, { secs_per_minute: 2.5 }), 15);
  assert.equal(aboutTime(stemsSecs(6, { secs_per_minute: 2.5 })), "15 s");
  assert.equal(aboutTime(stemsSecs(480, { secs_per_minute: 2.5 })), "20 min");
  // both dialogs go through it: neither works the time out on its own
  const src = read("jobs-update");
  assert.equal(src.match(/stemsSecs\(/g).length, 2);
  assert.ok(!/\* \w+(\(\))?\.secs_per_minute/.test(src.replace(/const stemsSecs = .*/, "")));
});
