// The Tracks tab's typed filters (resources/web/js/query.js): node --test web-tests/*.test.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import vm from "node:vm";

const file = new URL("../resources/web/js/query.js", import.meta.url);
const box = vm.createContext({});
vm.runInContext('"use strict";\n' + fs.readFileSync(file, "utf8"), box, { filename: "query.js" });
const { QUERY, TF0, camelotNeighbours, camelotAlso } = vm.runInContext("({ QUERY, TF0, camelotNeighbours, camelotAlso })", box);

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
test("filters that share a menu: both count", () => {
  const F = line => { const f = QUERY.fromText(line, env); return plain(Object.fromEntries(Object.entries(f).filter(([k, v]) => JSON.stringify(v) !== JSON.stringify(TF0[k])))); };
  // two BPMs are one range; ones that don't meet: the second
  assert.deepEqual(F("bpm:>=124 bpm:<=130"), { bpmMin: "124", bpmMax: "130" }); assert.deepEqual(F("bpm:<=130 bpm:>=124"), { bpmMin: "124", bpmMax: "130" });
  assert.deepEqual(F("bpm:124-128 bpm:>=126"), { bpmMin: "126", bpmMax: "128" }); assert.deepEqual(F("bpm:124-128 bpm:140-150"), { bpmMin: "140", bpmMax: "150" });
  is("bpm:>=124 bpm:<=130", "a");
  assert.deepEqual(F("cues:some grid:off"), { cues: "some", terms: ["grid:off"] });
  assert.deepEqual(F("key:unsure cues:none key:8A"), { cues: "key", key: "8A", terms: ["cues:none"] });
  assert.deepEqual(F("held:genre held:colour"), { held: "genre", terms: ["held:colour"] });
  assert.deepEqual(F("genre:techno genre:house"), { genre: "Techno", terms: ["genre:house"] }); assert.deepEqual(F("genre:techno genre:Techno"), { genre: "Techno" });
  is('genre:"tech house" genre:house', "b"); is("genre:techno genre:house", "");
  // a track has one of these: the second replaces the first
  assert.deepEqual(F("key:8A~ key:9A"), { key: "9A" }); assert.deepEqual(F("colour:red colour:blue"), { colour: "Blue" }); assert.deepEqual(F("type:mix type:track"), {});
  // the line reads back the same
  for (const line of ["cues:some grid:off", "key:unsure cues:none", "held:genre held:colour"]) assert.equal(QUERY.toText(QUERY.fromText(QUERY.toText(QUERY.fromText(line, env)), env)), line);
});
test("accents don't count, typed or in the names", () => {
  const list = [{ type: "track", artist: "Âme", title: "Déjà Vu", filename: "Cafe\u0301.wav", album: "Straße", dj: { label: "Bjørn" } }, { type: "track", artist: "한국", title: "x" }];
  const n = line => QUERY.filter(list, QUERY.fromText(line, env), env).rows.length;
  for (const line of ["ame", "âme", "DEJA", "cafe", "café", "strasse", "straße", "artist:ame", "title:déja", "label:bjorn", "file:café", "-한국"]) assert.equal(n(line), 1, line);
  assert.equal(n("한"), 1); assert.equal(n("하"), 0);  // a syllable is a letter, not an accent
  assert.equal(n("-ame"), 1);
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
    "colour:guessed", "colour:suggested", "type:any is:error", "type:mix", "hype:>=7", '-genre:"tech house"', 'acid "deep rain" -x', "type:any genre:Techno colour:red bpm:124-128 key:8A hype:>=7 -stars:3 foo:bar acid"]) {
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

test("todo: what's to decide under Corrections, all of it or a kind", () => {
  const list = [{ id: "k", type: "track", traktor_camelot: "7A", camelot: "10B" }, { id: "c", type: "track", corrections: 1 }, { id: "g", type: "track", grid_off: 9 }, { id: "n", type: "track" }];
  const ids = (line, env = {}) => { const F = QUERY.fromText(line, env); assert.equal(QUERY.toText(F), line); return QUERY.filter(list, F, env).rows.map(t => t.id).join(""); };
  assert.equal(ids("todo:any"), "kcg"); assert.equal(ids("todo:key"), "k"); assert.equal(ids("todo:cues"), "c"); assert.equal(ids("todo:grid"), "g"); assert.equal(ids("todo:colour"), "");
  assert.equal(ids("todo:any", { edit: false }), "cg"); assert.equal(ids("todo:key", { edit: false }), "");
  assert.equal(QUERY.fromText("todo:any", {}).cues, "todo"); assert.equal(QUERY.filter(list, TF0, {}).counts.cues.todo, 3);
});
test("colour:differs: over the recolour threshold, nothing decided yet", () => {
  const f = QUERY.fromText("colour:differs", { genres: [], colours: ["Red"], now: new Date() });
  assert.equal(f.cues, "differs");
  assert.equal(QUERY.toText({ ...TF0, ...f }), "colour:differs");
  const C = vm.runInContext("CHECKS.differs", box), r = more => ({ colour_review: { meets: true, ...more } });
  assert.ok(C(r()));
  for (const t of [{}, { colour_review: {} }, r({ marked: "keep" }), { ...r(), colour_set: "Red" }]) assert.ok(!C(t));
});

test("the menus' choices: what each would show with the other filters as they are", () => {
  const T = (genre, key, colour, more = {}) => ({ type: "track", genre, mix_camelot: key, traktor_color: colour, mix_bpm: 128, ...more });
  const list = [T("Techno", "11A", "Red", { genre_2: "Acid Techno" }), T("House", "11A", "Blue", { held_genre: true, own_cues: 3 }), T("Acid Trance", "4A", "Red"),
    T("House", "11A", "Red", { type: "dj_mix" }), T("Trance", "11A", null, { mix_bpm: 140 })];
  const at = f => QUERY.filter(list, { ...TF0, ...f }, env), names = o => Object.keys(o).sort().join(", ");
  // Acid Trance has no 11A, so it isn't listed; a second genre is
  let r = at({ type: "", key: "11a" });
  assert.equal(r.rows.length, 4);
  assert.equal(names(r.counts.genre), "Acid Techno, House, Techno, Trance");
  assert.equal(r.counts.genre.House, 2);
  assert.equal(names(r.counts.type), "dj_mix, track");
  // a menu doesn't narrow itself: with House picked, Techno is still there to change to
  r = at({ key: "11A", genre: "House" });
  assert.equal(r.rows.length, 1);
  assert.equal(names(r.counts.genre), "Acid Techno, House, Techno, Trance");
  assert.equal(names(r.counts.colour), "Blue");
  assert.equal(names(r.counts.held), "any, genre");
  assert.equal(r.counts.cues.some, 1);
  // a colour leaves what has it; two menus that don't match leave nothing but the way out of each
  assert.equal(names(at({ colour: "Blue" }).counts.genre), "House");
  r = at({ colour: "Blue", genre: "Acid Trance" });
  assert.equal(r.rows.length, 0);
  assert.equal(names(r.counts.genre) + " / " + names(r.counts.colour), "House / Red");
  // the rest count too: BPM, typed filters and words
  assert.equal(names(at({ bpmMin: "135" }).counts.genre), "Trance");
  assert.equal(names(at({ q: "colour:red key:11A" }).counts.genre), "Acid Techno, Techno");
  // from the Overview a genre is a track's top one
  assert.equal(names(at({ key: "11A", genre: "House", genreTop: true }).counts.genre), "House, Techno, Trance");
});
test("key notations: Camelot, Open Key and Musical name the same keys; typed keys read in any", () => {
  const { keyName, keyCode, keysIn } = vm.runInContext("({ keyName, keyCode, keysIn })", box);
  for (const l of ["A", "B"]) for (let n = 1; n <= 12; n++) for (const note of ["camelot", "open", "musical"])
    for (const long of [false, true]) assert.equal(keyCode(keyName(`${n}${l}`, note, long)), `${n}${l}`, `${n}${l} ${note}`);
  assert.deepEqual(["8A", "8B", "1A", "12B"].map(k => keyName(k, "open")), ["1m", "1d", "6m", "5d"]);
  assert.deepEqual(["8A", "8B", "1A", "11A"].map(k => keyName(k, "musical")), ["Am", "C", "Abm", "F#m"]);
  assert.equal(keyName("8A", "musical", true), "A minor");
  for (const [typed, code] of [["am", "8A"], ["A minor", "8A"], ["Gbmaj", "2B"], ["bbm", "3A"], ["C♯m", "12A"], ["01d", "8B"], ["8 a", "8A"]]) assert.equal(keyCode(typed), code, typed);
  for (const typed of ["h", "13A", "0m", "8C", ""]) assert.equal(keyCode(typed), null, typed);
  is("key:am", "a"); is("key:1m~", "abc"); is("key:A minor", ""); is('key:"A minor"', "a"); is("key:1d", "c");
  vm.runInContext('KEYNOTE = "open"', box);
  try {
    assert.equal(QUERY.toText(QUERY.fromText("key:8A~", env)), "key:1m~");
    assert.equal(keysIn("BPM within ±4%, Camelot 8A, 7A, 9A, 8B, genre techno"), "BPM within ±4%, Open Key 1m, 12m, 2m, 1d, genre techno");
    assert.equal(keysIn("2:10 of both at once; keys clash (9B into 7A); Song 8A into 7A"), "2:10 of both at once; keys clash (2d into 12m); Song 8A into 7A");
  } finally { vm.runInContext('KEYNOTE = "camelot"', box); }
});
test("the wheel's keys that also work: the diagonals and two round, round the clock too", () => {
  assert.equal(camelotAlso("7A").join(" "), "6B 8B 5A 9A");
  assert.equal(camelotAlso("1B").join(" "), "12A 2A 11B 3B");
  assert.equal(camelotAlso("12a").join(" "), "11B 1B 10A 2A");
  assert.equal(camelotAlso("13A").length + camelotAlso("").length, 0);
  assert.equal(camelotNeighbours("7A").join(" "), "7A 6A 8A 7B");  // what key:7A~ lists: no wider
});

test("a colour suggested for a track without one", () => {
  const t = { type: "track", color: "Red", dj: {} }, n = (o, q = "colour:suggested") => QUERY.filter([{ ...t, ...o }], QUERY.fromText(q, {}), {}).rows.length;
  assert.equal(n({}), 1);
  for (const o of [{ traktor_color: "Blue" }, { colour_set: "Blue" }, { held_colour: true }, { color: null }, { dj: undefined }]) assert.equal(n(o), 0, JSON.stringify(o));
  assert.equal(QUERY.fromText("colour:suggested", {}).cues, "suggested");
});
