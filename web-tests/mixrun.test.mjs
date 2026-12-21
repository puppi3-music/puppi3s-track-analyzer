// Analysing mixes (resources/web/js/mixrun.js): node --test web-tests/*.test.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import vm from "node:vm";

const box = vm.createContext({});
vm.runInContext(fs.readFileSync(new URL("../resources/web/js/mixrun.js", import.meta.url), "utf8"), box, { filename: "mixrun.js" });
const MIXRUN = vm.runInContext("MIXRUN", box), plain = x => JSON.parse(JSON.stringify(x));

const row = (id, modified = 1, kind = "mix") => ({ id, modified, kind });

test("an analysis that ended: the list is drawn again, what's on screen only when it was that mix", () => {
  const a = row("0/a.json"), b = row("0/b.json");
  assert.equal(MIXRUN.redraw([a], [b, a], ["0/a.json"]), "list");
  assert.equal(MIXRUN.redraw([a, b], [row("0/a.json", 2), b], ["0/a.json"]), "page", "analysed again");
  assert.equal(MIXRUN.redraw([a, b], [row("0/a.json", 2), b], ["0/b.json"]), "list");
  assert.equal(MIXRUN.redraw([a, b], [row("0/a.json", 2), b], ["0/b.json", "0/a.json"]), "page", "one of the two side by side");
  assert.equal(MIXRUN.redraw([a], [b, a], ["~all"]), "page", "all mixes add up to something else");
  assert.equal(MIXRUN.redraw([], [a], [undefined]), "page", "the first one");
  assert.equal(MIXRUN.redraw([a, b], [b], ["0/a.json"]), "page", "gone");
});
test("nothing new, or a file opened from disk: what's on screen stays", () => {
  const a = row("0/a.json");
  assert.equal(MIXRUN.redraw([a], [a, row("0/t.json", 5, "track")], ["0/a.json"]), "");
  assert.equal(MIXRUN.redraw([a], [row("0/a.json", 2)], null), "list");
  assert.equal(MIXRUN.redraw([], [a], null), "list");
});
test("Reanalyse comes with what the analysis was made with", () => {
  assert.deepEqual(plain(MIXRUN.was({ standalone: { near_db: 6, measured_with: { 1: "stems", 2: "separated" } }, tracklist: { recording_start: "2026-10-27 14:57:24" } })),
    { separated: true, clean: true, start: "2026-10-27T14:57:24" });
  assert.deepEqual(plain(MIXRUN.was({ standalone: { near_db: 12 }, recording_start: "2026-10-27 14:57:24" })), { separated: false, clean: false, start: "2026-10-27T14:57:24" }, "no history found for that time");
  for (const d of [undefined, {}, { tracklist: { recording_start: "14:57" } }]) assert.deepEqual(plain(MIXRUN.was(d)), { separated: false, clean: false, start: "" });
});
test("the sub-mixes of a mix: also one with only short edits or solo reworks", () => {
  const c = at => ({ at }), sa = { changes: [c("1:00"), c("2:00")], solos: [c("3:00"), c("4:00")] };
  const pieces = more => plain(MIXRUN.pieces({ standalone: { ...sa, ...more } })).map(x => x.at);
  assert.deepEqual(pieces({ picks: ["1:00"], shorts: ["2:00"], solo_picks: ["3:00"], solo_shorts: ["4:00"] }), ["1:00", "2:00", "3:00", "4:00"]);
  assert.deepEqual([pieces({ shorts: ["2:00"] }), pieces({ solo_shorts: ["4:00"] }), pieces({ picks: ["9:00"] }), pieces({})], [["2:00"], ["4:00"], [], []]);
  assert.deepEqual(plain(MIXRUN.pieces({})), []);
});
