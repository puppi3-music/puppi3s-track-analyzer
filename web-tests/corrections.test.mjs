// The track panel's Corrections (resources/web/js/corrections.js): node --test web-tests/*.test.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import vm from "node:vm";

const box = vm.createContext({});
for (const f of ["query.js", "corrections.js"]) vm.runInContext(fs.readFileSync(new URL(`../resources/web/js/${f}`, import.meta.url), "utf8"), box, { filename: f });
const C = vm.runInContext("CORRECT", box), CHECKS = vm.runInContext("CHECKS", box);
const at = x => C.items({ t: {}, g: null, differs: false, unsure: true, colour: null, fixes: 0, ...x }), say = l => l.map(i => `${i.id}:${i.state}`).join(" ");

test("nothing to decide: no box, the grid's reading stays as a line", () => {
  for (const g of [null, { state: "on" }, { state: "unclear" }, { state: "drift" }, { state: "off", ignored: true }]) {
    const l = at({ g }); assert.equal(say(l), "grid:quiet"); assert.equal(C.boxed(l).length, 0); assert.equal(C.title(l), "");
  }
});
test("keys that differ are to decide, until a choice: then waiting, or done when there's nothing to write", () => {
  assert.equal(say(at({ differs: true })), "key:todo grid:quiet");
  assert.equal(say(at({ differs: true, t: { key_pick: "8A", key_set: true } })), "key:waits grid:quiet");
  assert.equal(say(at({ differs: true, t: { key_pick: "7A" } })), "key:done grid:quiet");
  assert.equal(say(at({ differs: false, t: { key_pick: "7A" } })), "key:done grid:quiet");  // ours was written: they agree, and it can be taken back
  assert.equal(say(at({ differs: true, unsure: false })), "key:quiet grid:quiet");  // keys that mix anyway, or a tempo view: listen, nothing to decide
});
test("the title counts what's to decide and what's ready to write", () => {
  const l = at({ differs: true, t: { key_pick: "8A", key_set: true }, g: { state: "off" }, colour: "todo", fixes: 2 });
  assert.equal(say(l), "key:waits grid:todo colour:todo cues:todo");
  assert.equal(C.title(l), "3 to decide · 1 ready to write");
  assert.equal(C.title(at({ g: { state: "on", approved: -12 } })), "1 ready to write");
});
test("a decided track leaves the Key unsure filter", () => {
  const t = { traktor_camelot: "7A", camelot: "10B" };
  assert.ok(CHECKS.key(t)); assert.ok(!CHECKS.key({ ...t, key_pick: "7A" })); assert.ok(!CHECKS.key({ ...t, key_pick: "10B", key_set: true }));
});
test("the list counts what the box has to decide, a track once", () => {
  const counts = vm.runInContext("todoCounts", box), key = { type: "track", traktor_camelot: "7A", camelot: "10B" }, colour = { colour_review: { meets: true } };
  const list = [key, { ...key, ...colour, corrections: 2, grid_off: -12 }, { ...key, camelot: "8A" }, { ...key, key_pick: "7A" }, { ...key, type: "dj_mix" },
    { grid_drift: true }, { grid_approved: 5 }, { ...colour, colour_guess: true }, { colour_review: { meets: true, marked: "keep" } }, {}];
  const got = env => JSON.stringify(counts(list, env));
  assert.equal(got({ edit: true }), '{"any":2,"kinds":[["key",2],["cues",1],["colour",1],["grid",1]]}');
  assert.equal(got({ edit: false }), '{"any":1,"kinds":[["cues",1],["grid",1]]}');  // a tempo view: keys and colours are decided in the normal library
  assert.equal(JSON.stringify(counts([{}], {})), '{"any":0,"kinds":[]}');
});
test("a preview's key change reads in the page's notation", () => {
  const say = vm.runInContext("(a, b) => keyChange(a, b).join(' > ')", box);
  assert.equal(say("8m Bbm", "5d E"), "3A > 12B");
  assert.equal(say("", "1m Am"), " > 8A");
  assert.equal(say("8A", "9A"), "8A > 9A");
  assert.equal(say("Bbm", "8m Bbm"), "Bbm > 8m Bbm");  // the same key, only its field filled in
  assert.equal(say("odd", "5d E"), "odd > 5d E");
});
