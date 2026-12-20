// The time left and Recent changes (resources/web/js/history.js): node --test web-tests/*.test.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import vm from "node:vm";

const file = new URL("../resources/web/js/history.js", import.meta.url);
const box = vm.createContext({});
const q = fs.readFileSync(new URL("../resources/web/js/query.js", import.meta.url), "utf8");
vm.runInContext(q.slice(q.indexOf("// ---------- key notation"), q.indexOf("function camelotNeighbours")), box);  // keyName: keys as View → Keys names them
vm.runInContext('"use strict";\n' + fs.readFileSync(file, "utf8"), box, { filename: "history.js" });
const H = vm.runInContext("HISTORY", box);

test("the time left", () => {
  assert.deepEqual([0, 44, 45, 89, 91, 3569, 3600, 4790, 7150].map(s => H.left(s)), ["less than a minute left", "less than a minute left",
    "about 1 min left", "about 1 min left", "about 2 min left", "about 59 min left", "about 1 h left", "about 1 h 20 min left", "about 2 h left"]);
});

test("when a change was made", () => {
  const now = new Date(2026, 11, 6, 0, 30);
  assert.equal(H.when("20261206-000512", now), "Today 00:05");
  assert.equal(H.when("20261205-235912", now), "Yesterday 23:59");
  assert.equal(H.when("20261203-054200", now), "3 Dec 05:42");
  assert.equal(H.when("20251231-101010", now), "31 Dec 2025 10:10");
  assert.equal(H.when("<b>", now), "");
});

test("a track's last analysis, and what a new one changed", () => {
  const now = new Date(2026, 11, 6, 22, 0);
  assert.equal(H.scanned("2026-12-06 15:02", now), "Today 15:02");
  assert.equal(H.scanned("2026-11-25 15:02", now), "25 Nov 15:02");
  assert.equal(H.scanned(null, now), "");
  const t = { bpm: 125.04, camelot: "8A", genre: "House", color: "Red", hype: 7 };
  assert.equal(H.changed(t, { ...t, bpm: 125.3 }).join(), "");  // the same whole BPM
  assert.equal(H.changed(t, { ...t, bpm: 126, genre: undefined }).join(", "), "BPM 125 → 126, genre House → none");
  assert.equal(H.changed({ ...t, hype: null }, t).join(), "hype none → 7");
});

test("where to see what a job did", () => {
  assert.equal(H.see("sync", true)[1], "#upkeep/changes");
  assert.equal(H.see("grids_check", false)[1], "#tracks?q=grid:off");
  assert.equal(H.see("setup", false), null);
  assert.equal(H.see("update", true), null);
});
