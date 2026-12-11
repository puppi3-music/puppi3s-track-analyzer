// The key by ear (resources/web/js/keycheck.js): node --test web-tests/*.test.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import vm from "node:vm";

const box = vm.createContext({ localStorage: { getItem: () => null } });
for (const f of ["query.js", "keycheck.js"]) vm.runInContext(fs.readFileSync(new URL(`../resources/web/js/${f}`, import.meta.url), "utf8"), box, { filename: f });
const K = vm.runInContext("KEYCHECK", box), names = k => K.notes(k).map(n => n.name).join(" ");
const near = (a, b) => a.length === b.length && a.every((x, i) => Math.abs(x - b[i]) < 0.01);

test("a key's notes, spelled as a keyboard names them", () => {
  assert.equal(names("8A"), "A B C D E F G");
  assert.equal(names("8B"), "C D E F G A B");
  assert.equal(names("12B"), "E F# G# A B C# D#");
  assert.equal(names("3A"), "Bb C Db Eb F Gb Ab");
  assert.equal(names("1A"), "Ab Bb B Db Eb E Gb");  // B and E, not Cb and Fb
});
test("every key: a minor and its relative major hold the same notes, one step round the wheel changes one", () => {
  const set = k => new Set(K.notes(k).map(n => n.pc)), shared = (a, b) => [...set(a)].filter(x => set(b).has(x)).length;
  for (let n = 1; n <= 12; n++) {
    assert.equal(shared(`${n}A`, `${n}B`), 7); assert.equal(set(`${n}A`).size, 7);
    for (const m of "AB") assert.equal(shared(`${n}${m}`, `${n % 12 + 1}${m}`), 6);
  }
});
test("the chord: the root under its triad, every key in the same octaves", () => {
  assert.ok(near(K.chord("8A"), [220, 440, 261.63, 329.63]));  // A, then A C E
  assert.ok(near(K.chord("8B"), [130.81, 261.63, 329.63, 392]));
  assert.ok(near(K.chord("8A", true), [220, 440]));
  for (let n = 1; n <= 12; n++) for (const m of "AB") { const [r, ...up] = K.chord(`${n}${m}`); assert.ok(r > 130 && r < 247); assert.ok(up.every(h => h > 261 && h < 494)); }
});
test("what to listen for depends on how the two keys relate", () => {
  assert.match(K.hint("8A", "8B"), /same notes.*A or C.*mix either way/);
  assert.match(K.hint("8A", "9A"), /Only one note differs: F in 8A, F# in 9A.*mix either way/);
  assert.match(K.hint("8A", "11B"), /same root, A, so listen with the chord: C in it makes 8A, C# makes 11B/);
  assert.match(K.hint("8A", "3A"), /semitone apart/);
  assert.match(K.hint("8A", "7B"), /Only one note differs: B in 8A, Bb in 7B\.$/);  // a diagonal isn't one of the smooth mixes
  assert.match(K.hint("8A", "10A"), /share 5 of 7 notes.*rub/);
  assert.match(K.hint("8A", "2A"), /share 2 of 7 notes.*clash/);
  assert.equal(K.hint("8A", "8A"), "");
});
const cues = parts => ({ bar_seconds: 2, first_bar_s: 0.5, grid_bar: 0, bars: parts.reduce((n, p) => n + p[0], 0), kick: parts.flatMap(([n, k]) => Array(n).fill(k)), loudness: parts.flatMap(([n, , l]) => Array(n).fill(l)) });
const plain = x => JSON.parse(JSON.stringify(x));
test("where to listen: the fullest stretch without a kick first, then the full groove", () => {
  const s = plain(K.spots(cues([[32, 10, -6], [16, 0, -9], [32, 8, -1], [8, 1, -5], [32, 8, -2], [16, 0, -40]])));
  assert.deepEqual(s.map(x => [x.bar, x.kind]), [[80, "No kick"], [32, "No kick"], [48, "Full groove"]]);  // the silent end isn't offered
  assert.deepEqual([s[0].a, s[0].b], [160.5, 176.5]);
});
test("where to listen: no breakdown, no readings, a track shorter than the loop", () => {
  assert.deepEqual(plain(K.spots(cues([[64, 10, -1]]))).map(x => x.kind), ["Full groove"]);
  assert.deepEqual(plain(K.spots({ bars: 40, bar_seconds: 2, first_bar_s: 0 })), []);
  const s = K.here({ bars: 5, bar_seconds: 2, first_bar_s: 1 }, 7); assert.deepEqual([s.a, s.b], [1, 11]);
  const e = K.here({ bars: 40, bar_seconds: 2, first_bar_s: 0 }, 79); assert.equal(e.bar, 32);  // never past the end
});
