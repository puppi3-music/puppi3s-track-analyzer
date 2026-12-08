// Mixes in the palette's search (resources/web/js/mixfind.js): node --test web-tests/*.test.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import vm from "node:vm";

const box = vm.createContext({});
for (const f of ["fuzzy.js", "mixfind.js"])
  vm.runInContext(fs.readFileSync(new URL(`../resources/web/js/${f}`, import.meta.url), "utf8"), box, { filename: f });
const MIXFIND = vm.runInContext("MIXFIND", box);

const rain = { title: "Rain", artist: "Ann" }, snow = { title: "Snow (Original Mix)", artist: "Bo & Ann" }, sun = { title: "Sun", artist: "Zoë" };
const tl = (...ts) => ts.map((t, i) => ({ n: i + 1, start: `${i * 5}:00`, ...t }));
const mixes = [
  { id: 1, label: "Mon, Nov 23, 2026, 09:11 PM", also: "Recording_2026-11-23_21h11m02s.wav mix November Monday", rec: "a.wav", tracks: tl(rain, sun) },
  { id: 2, label: "Fri, Nov 6, 2026, 07:17 PM", also: "Recording_2026-11-06_19h17m34s.wav mix November Friday", rec: "b.wav", tracks: tl(snow) },
  { id: 3, label: "Thu, Oct 8, 2026, 01:57 PM", also: "Recording_2026-10-08_13h57m48s.wav mix October Thursday", rec: "c.wav", tracks: tl(sun, snow, rain) },
  { id: 4, label: "Summer garden.wav", also: "Summer garden.json mix", rec: "Summer garden.wav" }];
const ids = q => [...MIXFIND.find(q, mixes)].map(x => x.m.id);
const marked = (s, at) => [...at].map(i => s[i]).join("");

test("by name and date, newest first as given", () => {
  assert.deepEqual(ids("nov"), [1, 2]);
  assert.deepEqual(ids("23 nov"), [1]);
  assert.deepEqual(ids("october"), [3]);
  assert.deepEqual(ids("2026-11-06"), [2]);
  assert.deepEqual(ids("garden"), [4]);
  assert.equal(marked(mixes[0].label, MIXFIND.find("23 nov", mixes)[0].at), "Nov23");
  assert.deepEqual([...MIXFIND.find("october", mixes)[0].at], []);  // found by a word the row doesn't show
});

test("by a track played in it, by title or artist, accents or not", () => {
  assert.deepEqual(ids("rain"), [1, 3]);
  assert.deepEqual(ids("zoe"), [1, 3]);
  assert.deepEqual(ids("ann"), [1, 2, 3]);  // in the order given, wherever the word is in the track's name
  const x = MIXFIND.find("rain", mixes)[1];
  assert.deepEqual([x.t.n, x.t.start, x.sub, x.more, marked(x.sub, x.subAt)], [3, "10:00", "Rain · Ann", 0, "Rain"]);
  assert.equal(MIXFIND.find("ann", mixes).find(y => y.m.id === 3).more, 1);  // two tracks with Ann
});

test("a track and words of the mix's date", () => {
  assert.deepEqual(ids("rain nov"), [1]);
  assert.deepEqual(ids("oct sun"), [3]);
  const x = MIXFIND.find("rain nov", mixes)[0];
  assert.deepEqual([x.sub, marked(x.sub, x.subAt), marked(x.m.label, x.at)], ["Rain · Ann", "Rain", "Nov"]);
  assert.deepEqual(ids("rain dec"), []);
  assert.deepEqual(ids("rain sun"), []);  // one track has every word
});

test("a recording analysed twice is found once; nothing found, no tracklist, names missing", () => {
  const twice = [{ ...mixes[0], id: 9, tracks: [] }, mixes[0]];
  assert.deepEqual([...MIXFIND.find("nov", twice)].map(x => x.m.id), [9]);
  assert.deepEqual([...MIXFIND.find("rain", twice)].map(x => x.m.id), [1]);  // the one that has its tracks
  assert.deepEqual(ids("zzz"), []);
  assert.deepEqual([...MIXFIND.find("x", [{ label: "A", tracks: [{ n: 1, title: null, artist: null }] }])], []);
});

test("quick: 300 mixes of 40 tracks", () => {
  const many = Array.from({ length: 300 }, (_, i) => ({ ...mixes[0], id: i, rec: `${i}`, tracks: Array.from({ length: 40 }, (_, k) => ({ n: k, title: `Track ${(i * 7 + k) % 900} of the night`, artist: `Artist ${k}` })) }));
  for (const q of ["track 12", "nighttrack", "nov artist"]) {
    const t = performance.now(); MIXFIND.find(q, many);
    assert.ok(performance.now() - t < 1500, `${q}: ${performance.now() - t} ms`);
  }
});
