// The Tracks tab's typed filters (resources/web/js/query.js): node --test web-tests/*.test.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import vm from "node:vm";

const file = new URL("../resources/web/js/query.js", import.meta.url);
const box = vm.createContext({});
vm.runInContext('"use strict";\n' + fs.readFileSync(file, "utf8"), box, { filename: "query.js" });
const { QUERY, TF0 } = vm.runInContext("({ QUERY, TF0 })", box);

const env = { genres: ["Techno", "Hard Techno", "Tech House", "House"], colours: ["Red", "Orange", "Blue"], now: new Date(2026, 11, 6, 12).getTime() };
const T = [
  { id: "a", type: "track", artist: "Nova", title: "Acid Rain", filename: "nova - acid rain.wav", folder: "/m/new", mix_bpm: 128, source_bpm: null, mix_camelot: "8A", genre: "Techno", traktor_color: "Red", hype: 9, own_cues: 4, lufs: -7.2, duration_sec: 390, held_genre: true, dj: { rating: 5, added: "2026-11-20", plays: 3, label: "Kite" } },
  { id: "b", type: "track", artist: "Mira", title: "Slow 12\" Mix", filename: "mira.mp3", folder: "/m/old", mix_bpm: 145, source_bpm: 124, mix_camelot: "9A", genre: "Tech House", genre_2: "House", color: "Orange", colour_guess: true, hype: 4, own_cues: 0, lufs: -9, duration_sec: 301, dj: { rating: 3, added: "2025-08-16" } },
  { id: "c", type: "track", artist: "Nova", title: "Dawn: Remix", filename: "dawn.flac", folder: "/m/old", mix_bpm: 135, mix_camelot: "8B", genre: "Hard Techno", hype: null, own_cues: null, error: "tags: x", duration_sec: 200 },
  { id: "d", type: "dj_mix", title: "Acid Set", filename: "set.wav", folder: "/mixes", mix_bpm: null, duration_sec: 3600, error: "decode: bad" },
];
// the ids a state lists, as tracks.js' draw() does it: the menus, then the tests
const find = line => {
  const F = QUERY.fromText(line, env), all = QUERY.chips({ ...F, terms: [] }, env).map(c => c.raw).filter(r => r !== "type:any");
  const menus = QUERY.tests({ ...TF0, terms: all }, env), own = QUERY.tests(F, env);
  return T.filter(t => (!F.type || t.type === F.type) && [...menus, ...own].every(f => f(t))).map(t => t.id).join("");
};
const is = (line, ids) => assert.equal(find(line), ids, line);
const plain = x => JSON.parse(JSON.stringify(x));

test("words: every one, anywhere; quotes are a phrase; - leaves out", () => {
  is("", "abc"); is("acid", "a"); is("nova acid", "a"); is("acid nova", "a"); is("nova - acid", "a");
  is('"acid rain"', "a"); is('"rain acid"', ""); is("nova -acid", "c"); is('nova -"acid rain"', "c"); is("ACID type:any", "ad");
  is('12"', "b"); is('slow 12" mix', "b");
});
test("a name no filter has is searched as text", () => {
  is("dawn:", "c"); is("re:birth", "");
  assert.deepEqual(plain(QUERY.unknown("re:birth acid bpm:128")), ["re:birth"]);
  assert.deepEqual(plain(QUERY.unknown("re:b", true)), []); assert.deepEqual(plain(QUERY.unknown("re:b ", true)), ["re:b"]);
});
test("numbers", () => {
  is("bpm:128", "a"); is("bpm:124-135", "ac"); is("bpm:135-124", "ac"); is("bpm:>=135", "bc"); is("bpm:<135", "a"); is("bpm:135+", "bc");
  is("bpm:128,145", "ab"); is("-bpm:128", "bc"); is("ownbpm:124-128", "ab"); is("ownbpm:124-128 bpm:145", "b");
  is("hype:>=7", "a"); is("hype:1-5", "b"); is("stars:5", "a"); is("stars:0", "c"); is("cues:<3", "bc"); is("cues:>0", "a");
  is("lufs:>-8", "a"); is("lufs:-9.5--8", "b"); is("lufs:-9..-7", "ab"); is("plays:0", "bc");
  is("len:>6", "a"); is("len:6", "a"); is("len:<5:00", "c"); is("len:3:20-5:01", "bc"); is("len:5:01", "b"); is('bpm:"124 - 128"', "a");
});
test("keys and colours", () => {
  is("key:8A", "a"); is("key:8a~", "abc"); is("key:08A", "a"); is("key:8A,9A", "ab"); is("-key:8A", "bc"); is("-key:8A~", "");
  is("colour:red", "a"); is("color:RED,orange", "ab"); is("colour:none", "c"); is("colour:guessed", "b"); is("-colour:red", "bc");
});
test("genres: a whole name is that genre, part of one or a * every genre with it", () => {
  is("genre:techno", "a"); is("genre:*techno", "ac"); is("genre:tech", "abc"); is('genre:"tech house"', "b"); is("genre:house", "b");
  is("topgenre:house", ""); is('-genre:"tech house"', "ac"); is('genre:"tech house",techno', "ab"); is("genre:", "abc");
});
test("dates", () => {
  is("added:30d", "a"); is("added:<30d", "a"); is("added:>30d", "b"); is("added:2w", ""); is("added:2025", "b"); is("added:2026-11", "a"); is("added:2026-11-20", "a");
  is("added:>=2026", "a"); is("added:<2026", "b"); is("added:>2025", "a"); is("added:<=2025-08", "b"); is("added:2025-08..2026-11", "ab"); is("added:2y", "ab");
});
test("words for a state", () => {
  is("held:any", "a"); is("held:genre", "a"); is("held:none", "bc"); is("-held:any", "bc"); is("type:mix", "d"); is("type:any is:error", "d");
  is("cues:none", "bc"); is("cues:some", "a"); is("label:kite", "a"); is("folder:old", "bc"); is("file:.wav", "a"); is("artist:nova title:dawn", "c");
});
test("a value the field doesn't take filters nothing and says how to write it", () => {
  for (const line of ["bpm:abc", "bpm:", "key:13A", "colour:pink", "added:soon", "hype:>=", "held:yes", "key:8A,x", "added:2026-13"]) {
    is(line, "abc");
    const c = QUERY.chips(QUERY.fromText(line, env), env);
    assert.equal(c.length, 1, line); assert.ok(c[0].bad, line);
  }
  assert.equal(QUERY.chips(QUERY.fromText("constructor:1 toString:2 __proto__:3", env), env).length, 0);
});
test("what a menu can show goes into the menu, the rest into terms", () => {
  const F = line => { const f = QUERY.fromText(line, env); return plain(Object.fromEntries(Object.entries(f).filter(([k, v]) => JSON.stringify(v) !== JSON.stringify(TF0[k])))); };
  assert.deepEqual(F("bpm:124-128 key:8a~ colour:red genre:techno acid"), { bpmMin: "124", bpmMax: "128", key: "8A", harmonic: true, colour: "Red", genre: "Techno", q: "acid" });
  assert.deepEqual(F("bpm:>=130"), { bpmMin: "130" }); assert.deepEqual(F("bpm:124-128 bpm:<=99"), { bpmMax: "99" });
  assert.deepEqual(F("bpm:128 -colour:red hype:>=7 hype:>=7"), { terms: ["bpm:128", "-colour:red", "hype:>=7"] });
  assert.deepEqual(F("grid:off"), { cues: "grid" }); assert.deepEqual(F("type:any is:error"), { type: "", errors: true });
});
test("a chip is made at a space, or with Enter; the words stay", () => {
  const step = (q, all) => { const f = QUERY.commit({ ...TF0, q }, env, all); return [f.q, [...f.terms], f.bpmMin]; };
  assert.deepEqual(step("acid hype:>=7"), ["acid hype:>=7", [], ""]);
  assert.deepEqual(step("acid hype:>=7 "), ["acid ", ["hype:>=7"], ""]);
  assert.deepEqual(step("hype:>=7 acid"), ["acid", ["hype:>=7"], ""]);
  assert.deepEqual(step("acid hype:>=7", true), ["acid ", ["hype:>=7"], ""]);
  assert.deepEqual(step("bpm:124-128 acid"), ["acid", [], "124"]);
  assert.deepEqual(step('genre:"tech '), ['genre:"tech ', [], ""]);  // the quote is still open
  assert.deepEqual(step("foo:bar "), ["foo:bar ", [], ""]);
  const same = { ...TF0, q: "just words " }; assert.equal(QUERY.commit(same, env), same);
});
test("the whole query as a line, and back", () => {
  for (const line of ["bpm:124-128", "bpm:>=124", "bpm:<=128", "key:8A~", 'genre:"Tech House"', "topgenre:Techno", "colour:red", "held:none", "cues:fixes", "grid:approved", "key:unsure",
    "colour:guessed", "type:any is:error", "type:mix", "hype:>=7", '-genre:"tech house"', 'acid "deep rain" -x', "type:any genre:Techno colour:red bpm:124-128 key:8A hype:>=7 -stars:3 foo:bar acid"]) {
    const F = QUERY.fromText(line, env);
    assert.equal(QUERY.toText(F), line);
    assert.deepEqual(plain(QUERY.fromText(QUERY.toText(F), env)), plain(F));
  }
});
test("taking a chip off leaves the others", () => {
  const F = QUERY.fromText("genre:techno key:8A~ hype:>=7 -stars:3 acid", env), cs = QUERY.chips(F, env);
  assert.deepEqual(plain(cs.map(c => c.raw)), ["genre:Techno", "key:8A~", "hype:>=7", "-stars:3"]);
  assert.equal(QUERY.toText(cs[1].next), "genre:Techno hype:>=7 -stars:3 acid");
  assert.equal(QUERY.toText(cs[3].next), "genre:Techno key:8A~ hype:>=7 acid");
});
test("the hint under the field", () => {
  assert.match(QUERY.hint("acid bpm:"), /bpm:124-128/); assert.match(QUERY.hint("color:r"), /colour:red/);
  assert.equal(QUERY.hint("acid"), null); assert.equal(QUERY.hint("bpm:128 "), null); assert.equal(QUERY.hint("foo:b"), null);
});
test("every field's examples are ones it takes", () => {
  for (const f of QUERY.fields) {
    const egs = QUERY.eg(f).match(new RegExp(`(?<![a-z])${f}:(?:"[^"]*"|[^\\s)"])+`, "g")).map(x => x.replace(/,$/, ""));
    assert.ok(egs.length, f);
    for (const eg of egs) for (const c of QUERY.chips(QUERY.fromText(eg, env), env)) assert.equal(c.bad, undefined, eg);
  }
});

test("colour:differs: over the recolour threshold, nothing decided yet", () => {
  const f = QUERY.fromText("colour:differs", { genres: [], colours: ["Red"], now: new Date() });
  assert.equal(f.cues, "differs");
  assert.equal(QUERY.toText({ ...TF0, ...f }), "colour:differs");
  const C = vm.runInContext("CHECKS.differs", box), r = more => ({ colour_review: { meets: true, ...more } });
  assert.ok(C(r()));
  for (const t of [{}, { colour_review: {} }, r({ marked: "keep" }), { ...r(), colour_set: "Red" }]) assert.ok(!C(t));
});
