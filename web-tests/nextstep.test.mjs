// The next-step strip (resources/web/js/nextstep.js): node --test web-tests/*.test.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import vm from "node:vm";

const file = new URL("../resources/web/js/nextstep.js", import.meta.url);
const box = vm.createContext({});
vm.runInContext('"use strict";\n' + fs.readFileSync(file, "utf8"), box, { filename: "nextstep.js" });
const NEXT = vm.runInContext("NEXT", box);
// what /api/setup says, as far as the strip reads it
const st = ({ models = true, app = "traktor", lib = "/x", tracks = 0, inApp = 490, left = inApp, ...next } = {}) => ({
  models: { ready: models }, scan: { tracks, app_tracks: inApp, app_not_scanned: left },
  dj_app: { app, ...(app === "rekordbox" ? { rekordbox: { database: lib } } : {}) }, traktor: { collection: app === "traktor" ? lib : null },
  next_step: { hidden: false, synced: false, linux: false, pace: null, ...next } });
const line = (o, any) => { const p = NEXT.plan(st(o), any); return p && p.steps.map(s => ({ done: "+", now: ">", todo: "-" })[s.state] + s.id).join(" "); };

test("one step after the other, until the first sync", () => {
  assert.equal(line({ models: false }), ">models +collection -scan -sync");
  assert.equal(line({}), "+models +collection >scan -sync");
  assert.equal(line({ tracks: 490, left: 0 }), "+models +collection +scan >sync");
  assert.equal(line({ tracks: 490, left: 0, synced: true }), null);
});

test("a scan stopped early isn't done; a few files left over don't hold it up", () => {
  assert.equal(NEXT.plan(st({ tracks: 100, left: 390 })).button, "Scan the rest");
  assert.match(NEXT.plan(st({ tracks: 100, left: 390 })).say, /^390 tracks left · about 25 min/);
  assert.equal(NEXT.plan(st({ tracks: 450, left: 40 })).id, "sync");
  assert.equal(line({ tracks: 490, left: 300, inApp: 790, synced: true }), null);  // new music after the first sync
});

test("new tracks in the DJ app get their own notice, after the first scan", () => {
  const fresh = (o, names = ["a.flac", "b.flac"]) => { const x = st(o); x.scan.app_not_scanned_names = names; return NEXT.fresh(x); };
  const done = { tracks: 490, inApp: 509, left: 19, synced: true };
  assert.deepEqual({ ...fresh(done) }, { count: 19, names: ["a.flac", "b.flac"], app: "Traktor", key: "19:a.flac|b.flac" });
  assert.equal(fresh({ ...done, app: "rekordbox" }).app, "Rekordbox");
  assert.equal(fresh({ ...done, synced: false }).count, 19);  // the strip is at the sync
  assert.notEqual(fresh(done, ["c.flac"]).key, fresh(done).key);  // others are new: a hidden notice comes back
  assert.equal(fresh({ ...done, left: 0 }), null);
  assert.equal(fresh({ ...done, models: false }), null);
  assert.equal(fresh({ tracks: 100, left: 390 }), null);  // the strip says it
  assert.equal(fresh({}), null);
});

test("tracks without a colour get the notice, once everything is scanned", () => {
  const colours = (o, n = 19, model = "2026-12-01", hidden = 0) => { const x = st(o); x.scan.uncoloured = n; x.colours = { model }; return NEXT.colours(x, hidden); };
  const done = { tracks: 509, inApp: 509, left: 0, synced: true };
  assert.deepEqual({ ...colours(done) }, { count: 19, app: "Traktor" });
  assert.equal(colours(done, 0), null);
  assert.equal(colours(done, 19, null), null);  // no colours of your own: nothing to suggest them for
  assert.equal(colours({ ...done, left: 3 }), null);  // scan those first
  assert.equal(colours({ ...done, synced: false }), null);  // the strip is there
  assert.equal(colours(done, 19, "x", 19), null);  // hidden, until there are more
  assert.equal(colours(done, 20, "x", 19).count, 20);
});

test("the colour notice's × hides up to a count that goes down with the tracks", () => {
  const at = (n, inApp = 509) => { const x = st({ tracks: 509, inApp, left: 0, synced: true }); x.scan.uncoloured = n; x.colours = { model: "x" }; return x; };
  let hidden = 19;  // × pressed at 19, then 17 of them coloured
  hidden = NEXT.hiddenColours(at(2), hidden); assert.equal(hidden, 2);
  assert.equal(NEXT.colours(at(2), hidden), null);  // the same two stay hidden
  assert.equal(NEXT.colours(at(3), NEXT.hiddenColours(at(3), hidden)).count, 3);  // one more: said again
  assert.equal(NEXT.hiddenColours(at(0, 0), 19), 19);  // the DJ app's library wasn't read: nothing was counted
  assert.equal(NEXT.hiddenColours(at(5), 0), 0);
});

test("without a DJ app it ends at the scan", () => {
  assert.equal(line({ lib: null, inApp: 0 }), "+models >collection -scan");
  assert.equal(line({ lib: null, inApp: 0, tracks: 20 }), null);
  assert.equal(line({ lib: null, inApp: 0, linux: true }), "+models >scan");
  assert.equal(NEXT.plan(st({ lib: null, inApp: 0, linux: true })).go, true);  // the folder is chosen on Setup
  assert.equal(line({ linux: true }), "+models +collection >scan");
  assert.equal(line({ linux: true, tracks: 490, left: 0 }), null);
  assert.equal(NEXT.plan(st({ inApp: 0 })).go, true);
});

test("tracks scanned but no models: download them again, also after a sync", () => {
  for (const synced of [false, true]) {
    const p = NEXT.plan(st({ models: false, tracks: 490, left: 0, synced }));
    assert.equal(p.id, "models"); assert.equal(p.button, "Download again"); assert.match(p.say, /^490 tracks scanned, but/);
  }
});

test("its × hides it", () => {
  assert.equal(line({ hidden: true }), null);
  assert.equal(line({ hidden: true }, true), "+models +collection >scan -sync");
  assert.equal(line({ hidden: true, tracks: 490, left: 0, synced: true }, true), null);
});

test("the words follow the DJ app", () => {
  const p = NEXT.plan(st({ app: "rekordbox", tracks: 490, left: 0 }));
  assert.ok(!/Traktor/.test(JSON.stringify(p)), JSON.stringify(p));
  assert.ok(!/Traktor/.test(JSON.stringify(NEXT.plan(st({ app: "rekordbox", lib: null, inApp: 0 })))));
});

test("how long, from the last scan's pace", () => {
  assert.match(NEXT.plan(st({})).say, /^490 tracks · about 35 min/);
  assert.match(NEXT.plan(st({ pace: 1 })).say, /^490 tracks · about 8 min/);
  assert.match(NEXT.plan(st({ inApp: 1 })).say, /^1 track · about a minute/);
  assert.deepEqual([3600, 5100, 5400, 6600, 7200, 9000, 36000].map(NEXT.time),
    ["about 60 min", "about 1½ hours", "about 1½ hours", "about 2 hours", "about 2 hours", "about 2½ hours", "about 10 hours"]);
});
