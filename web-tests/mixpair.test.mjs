// Two mixes side by side (resources/web/js/mixpair.js): node --test web-tests/*.test.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import vm from "node:vm";

const box = vm.createContext({});
vm.runInContext(fs.readFileSync(new URL("../resources/web/js/mixpair.js", import.meta.url), "utf8"), box, { filename: "mixpair.js" });
const MIXPAIR = vm.runInContext("MIXPAIR", box), plain = x => JSON.parse(JSON.stringify(x));

const mix = (starts, steps, more = {}) => ({ loudness: { integrated_lufs: -10 }, vocal_share: 0.1, mood: { party: 0.9, relaxed: 0.4 }, dj_genre: [{ genre: "Trance" }],
  tracklist: { tracks: starts.map((start, i) => ({ n: i + 1, start, played_bpm: 145, transition: steps[i] })) }, ...more });
const starts = ["0:00", "0:00", "2:00", "4:00", "6:00", "8:30", "1:00:00"];

test("a mix's numbers: a track on at the recording's start isn't a change, keys unheard aren't counted", () => {
  const s = MIXPAIR.sums(mix(starts, [null, null, "same key", "one step", "two steps", "clash", null]), 5);
  assert.deepEqual(plain(s.keys), { close: 2, two: 1, clash: 1, all: 4 });
  assert.deepEqual(plain(s.pace), { usual: 120, min: 120, max: 3090, n: 5 });
  assert.equal(s.bpm, 145);
});
test("a mix without a tracklist: its tempo from the timeline, no keys or pace", () => {
  const s = MIXPAIR.sums({ timeline: [{ bpm: 110 }, { bpm: 112 }, { bpm: null }] });
  assert.deepEqual(plain([s.bpm, s.keys, s.pace, s.vocals, s.lufs, s.genre]), [111, null, null, null, null, null]);
  assert.deepEqual(plain(MIXPAIR.differs(s, MIXPAIR.sums(mix(starts, [])))), [{ key: "bpm", side: 1, size: 34 / 3 }]);
});
test("nothing over its bar: nothing is said", () => {
  const a = MIXPAIR.sums(mix(starts, []), 5), b = MIXPAIR.sums(mix(starts, [], { vocal_share: 0.14, mood: { party: 0.99, relaxed: 0.4 } }), 5.9);
  assert.deepEqual(plain(MIXPAIR.differs(a, b)), []);
  assert.deepEqual(plain(MIXPAIR.words([], ["A", "B"])), []);
  assert.deepEqual(plain(MIXPAIR.moods(a, b)), ["party", "relaxed"]);
});
test("what differs is said of the mix that has more of it, furthest over its bar first", () => {
  const same = Array(7).fill("same key"), clash = Array(7).fill("clash");
  const a = MIXPAIR.sums(mix(starts, same, { vocal_share: 0.3, mood: { relaxed: 0.6, party: 0.9 } }), 4);
  const b = MIXPAIR.sums(mix(starts, clash, { loudness: { integrated_lufs: -7 }, mood: { relaxed: 0.4, party: 0.9 } }), 7);
  const d = MIXPAIR.differs(a, b);
  assert.deepEqual(plain(d.map(x => [x.key, x.side])), [["inKey", 0], ["vocals", 0], ["hype", 1], ["relaxed", 0], ["lufs", 1]]);
  assert.deepEqual(plain(MIXPAIR.words(d, ["A", "B"])), [{ name: "A", text: "is more relaxed, stays in key more and has more vocals." }, { name: "B", text: "is more hype and louder." }]);
  assert.deepEqual(plain(MIXPAIR.moods(a, b)), ["relaxed"]);
});
test("a list inside a list takes a comma; a genre is said of both; a shorter gap is more often", () => {
  const a = MIXPAIR.sums(mix(starts, [], { loudness: { integrated_lufs: -5 } }), 9);
  const slow = ["0:00", "4:00", "8:00", "12:00", "16:00", "20:00"];
  const b = MIXPAIR.sums(mix(slow, [], { dj_genre: [{ genre: "Techno" }] }), 5);
  assert.deepEqual(plain(MIXPAIR.words(MIXPAIR.differs(a, b), ["A", "B"]).map(x => x.text)),
    ["sounds most like Trance, is more hype and louder, and changes track more often.", "sounds most like Techno."]);
});
test("a few changes say nothing about keys or pace", () => {
  const a = MIXPAIR.sums(mix(["0:00", "2:00", "4:00"], [null, "clash", "clash"])), b = MIXPAIR.sums(mix(["0:00", "9:00", "18:00"], [null, "same key", "same key"]));
  assert.deepEqual(plain(MIXPAIR.differs(a, b)), []);
});
test("clipping is said when only one of two measured mixes does; its worst places, in order", () => {
  const p = (...c) => ({ peak: { db: 0, at: "1:00", clipping: c.map(([start, end, ms]) => ({ start, end, ms })) } });
  const a = MIXPAIR.sums(mix(starts, [], p(["1:00", "1:00", 1]))), b = MIXPAIR.sums(mix(starts, [], p())), old = MIXPAIR.sums(mix(starts, []));
  assert.deepEqual(plain(MIXPAIR.words(MIXPAIR.differs(b, a), ["A", "B"])), [{ name: "B", text: "clips (distorts) in places." }]);
  for (const x of [a, old]) assert.deepEqual(plain(MIXPAIR.differs(a, x)), []);
  assert.deepEqual(plain(MIXPAIR.places(p(["1:00", "1:00", 1], ["5:00", "6:10", 90], ["9:00", "9:00", 2]).peak, 2)), ["5:00–6:10", "9:00"]);
  assert.deepEqual(plain(MIXPAIR.places(undefined)), []);
  const l = x => MIXPAIR.sums(mix(starts, [], { peak: { db: 0, true_db: 1, clipping: [], at_limit: x } }));
  assert.deepEqual(plain(MIXPAIR.words(MIXPAIR.differs(l(0.1), l(0.6)), ["A", "B"])), [{ name: "B", text: "hits the limiter more." }]);
  assert.deepEqual(plain(MIXPAIR.differs(l(0.1), l(0.2))), []);
});
test("tracks in both: by file, else by artist and title, each one once", () => {
  const a = [{ path: "/a" }, { path: "/b", artist: "Ann", title: "Rain" }, { path: "/c", artist: "Bo", title: "Sun" }, { path: "/a" }];
  const b = [{ path: "/x", artist: "ann", title: "RAIN" }, { path: "/a" }, { path: "/y", artist: "Zo", title: "Sun" }, {}];
  assert.deepEqual(plain(MIXPAIR.shared(a, b)), [[0, 1], [1, 0]]);
  assert.deepEqual(plain(MIXPAIR.shared(undefined, b)), []);
});

test("a mix's transcoded files: the finest first, and which can be uploaded", () => {
  const f = (file, true_db, more = {}) => ({ file, kind: file.split(".").pop().toUpperCase(), true_db, ...more }), d = (...files) => ({ copies: { files } });
  assert.deepEqual(plain(MIXPAIR.copies(d(f("/r/a.mp3", -1.7), f("/r/a.flac", -1.9))).map(x => x.label)), ["FLAC", "MP3"]);
  assert.deepEqual(plain(MIXPAIR.copies(d(f("/r/a.mp3", 0), f("C:\\x\\b.mp3", 0))).map(x => x.label)), ["a.mp3", "b.mp3"]);
  const u = MIXPAIR.upload(d(f("/r/a.flac", -1), f("/r/a.mp3", -0.8), f("/r/a.wav", null), f("/r/b.wav", null, { gone: true })), -1);
  assert.deepEqual(plain([u.ready, u.over, u.unknown].map(l => l.map(x => x.file))), [["/r/a.flac"], ["/r/a.mp3"], ["/r/a.wav"]]);
  assert.deepEqual(plain(MIXPAIR.copies({})), []);
});

test("an MP3 whose peak is too high: what to make it again with", () => {
  const d = file => ({ file, copies: { there: true } }), f = (file, true_db, more = {}) => ({ file, kind: "MP3", lufs: -14, true_db, ...more }), again = (r, x) => plain(MIXPAIR.again(r, x, -1));
  assert.deepEqual(again(d("/r/a.wav"), f("/up/a.mp3", -0.7)), { formats: "mp3", to: "/up", lufs: -14, ceiling: -1, mp3_lufs: -14, mp3_ceiling: -1.4, replace: true });
  assert.equal(again(d("C:\\r\\a.wav"), f("C:\\r\\a.mp3", 0.5)).to, "C:\\r");
  assert.deepEqual(again(d("/r/a.wav"), f("/r/a.mp3", -0.9, { again: { mp3_ceiling: -1.6 } })), { mp3_ceiling: -1.6 });
  for (const [r, x] of [["/r/a.wav", f("/r/a.mp3", -1)], ["/r/a.wav", f("/r/b.mp3", 0)], ["/r/a.mp3", f("/r/a.mp3", 0)], ["/r/a.wav", f("/r/a.mp3", 0, { gone: true })], ["/r/a.wav", f("/r/a.mp3", 0, { kind: "FLAC" })]]) assert.equal(MIXPAIR.again(d(r), x, -1), null);
  assert.ok(again(d("/r/a.mp3"), f("/r/a transcoded.mp3", 0)));
});
