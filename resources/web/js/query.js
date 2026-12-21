// ---------- filters you can type (docs/UX.md A3) ----------
// The Tracks tab's query: what `bpm:124-128 key:8A~ -genre:"tech house" acid` means. Pure (no DOM, nothing of the page's
// state), so web-tests/query.test.mjs runs it on its own with node.
//
// The filter's state (TF in tracks.js) is TF0's keys: the menus', `terms` (typed filters no menu can show, as typed) and
// `q` (what's in the search field). QUERY.toText(TF) is all of it as one line (the address, a saved view) and
// QUERY.fromText(line) reads it back.
const TF0 = { q: "", genre: "", colour: "", key: "", harmonic: false, bpmMin: "", bpmMax: "", type: "track", held: "", cues: "", errors: false, genreTop: false, terms: [] };
// ---------- key notation (View → Keys) ----------
// Keys are Camelot codes everywhere underneath (8A: the data, the filters' state, the wheel's data-wheel, the server);
// only what the page shows and reads changes. Camelot 8A, Open Key 1m, Musical Am: the same wheel, each its own names.
// Typed keys are read in any of the three, whichever is picked.
let KEYNOTE = "camelot";
try { KEYNOTE = localStorage.getItem("ta-keynote") || "camelot"; } catch (e) {}
const KEYNOTES = { camelot: "Camelot", open: "Open Key", musical: "Musical" };
const KEY_MUSICAL = { A: "Ab Eb Bb F C G D A E B F# C#".split(" "), B: "B F# Db Ab Eb Bb F C G D A E".split(" ") };  // 1A…12A, 1B…12B
const keyParts = code => { const m = String(code || "").trim().toUpperCase().match(/^0?(1[0-2]|[1-9])([AB])$/); return m ? [+m[1], m[2]] : null; };
const openKeyNumber = n => (n + 4) % 12 + 1;  // Camelot 8 (C major, A minor) is Open Key 1
// a Camelot code as the notation shows it (8A: 8A, 1m, Am); `long`: Musical spelled out (A minor). Not a code: as it was
function keyName(code, note = KEYNOTE, long = false) {
  const p = keyParts(code); if (!p) return code || "";
  const [n, l] = p;
  if (note === "open") return `${openKeyNumber(n)}${l === "A" ? "m" : "d"}`;
  if (note === "musical") return KEY_MUSICAL[l][n - 1] + (long ? (l === "A" ? " minor" : " major") : l === "A" ? "m" : "");
  return `${n}${l}`;
}
// the Camelot code of a key typed in any notation: 8A, 08a, 1m, 1d, Am, A minor, F#m, Gbmaj, C; null if it's none
function keyCode(text) {
  const s = String(text || "").trim().replace(/♯/g, "#").replace(/♭/g, "b");
  let m = s.match(/^0?(1[0-2]|[1-9])\s*([abmd])$/i);
  if (m) { const n = +m[1], l = m[2].toLowerCase(); return l === "a" || l === "b" ? `${n}${l.toUpperCase()}` : `${(n + 6) % 12 + 1}${l === "m" ? "A" : "B"}`; }
  m = s.match(/^([a-g])([#b]?)\s*(m|min|minor|maj|major)?$/i); if (!m) return null;
  const minor = !!m[3] && !/^maj/i.test(m[3]);
  const pc = ({ c: 0, d: 2, e: 4, f: 5, g: 7, a: 9, b: 11 }[m[1].toLowerCase()] + (m[2] === "#" ? 1 : m[2] ? -1 : 0) + (minor ? 3 : 0) + 12) % 12;  // a minor key: its relative major
  return `${(pc * 7 % 12 + 7) % 12 + 1}${minor ? "A" : "B"}`;  // C major is 8B, a fifth up one more
}
// a preview's key change ("8m Bbm" → "5d E": the key as Traktor's field and as its analysis have it) in the page's notation;
// as it is when only one of the two changes, or it's no key
function keyChange(from, to) {
  const read = s => { const w = String(s || "").trim(); return w ? keyCode(w) || keyCode(w.split(/\s+/).pop()) : ""; }, a = read(from), b = read(to);
  return a === null || b === null || a === b ? [from, to] : [a && keyName(a), b && keyName(b)];
}
// the keys in a server's sentence ("BPM within ±4%, Camelot 8A, 7A, 9A, 8B, genre …"; a sub-mix's "keys clash (9B into
// 7A)") as the notation shows them
const keysIn = text => KEYNOTE === "camelot" ? text : String(text || "").replace(/\bCamelot ((?:(?:1[0-2]|[1-9])[AB](?:, (?=\d))?)+)/g,
  (_, ks) => `${KEYNOTES[KEYNOTE]} ${ks.split(", ").map(k => keyName(k)).join(", ")}`)
  .replace(/\bkeys clash \((\w+) into (\w+)\)/g, (_, a, b) => `keys clash (${keyName(a)} into ${keyName(b)})`);
// where a key sorts: round the wheel from the notation's 1 (Musical from C, as Open Key), minor before major
const keyRank = code => { const p = keyParts(code); if (!p) return 1e9; const n = KEYNOTE === "camelot" ? p[0] : openKeyNumber(p[0]); return n * 2 + (p[1] === "B"); };
const keysInOrder = () => ["A", "B"].flatMap(l => Array.from({ length: 12 }, (_, i) => `${i + 1}${l}`)).sort((a, b) => keyRank(a) - keyRank(b));
function camelotNeighbours(code) {
  const m = code.trim().toUpperCase().match(/^(\d{1,2})([AB])$/); if (!m) return [code.trim().toUpperCase()];
  const n = +m[1], l = m[2], w = x => (x - 1 + 12) % 12 + 1;
  return [`${n}${l}`, `${w(n - 1)}${l}`, `${w(n + 1)}${l}`, `${n}${l === "A" ? "B" : "A"}`];
}
// the keys a step further, as a mix's "two steps" (camelot_step in mixes.rs): the wheel's dashed outline, never in a filter
// or a count. 7A: the diagonals 6B 8B, and two round 5A 9A
function camelotAlso(code) {
  const m = code.trim().toUpperCase().match(/^(1[0-2]|[1-9])([AB])$/); if (!m) return [];
  const n = +m[1], l = m[2], o = l === "A" ? "B" : "A", w = x => (x - 1 + 12) % 12 + 1;
  return [`${w(n - 1)}${o}`, `${w(n + 1)}${o}`, `${w(n - 2)}${l}`, `${w(n + 2)}${l}`];
}
const colourOf = t => t.traktor_color || t.color;
// a track with no colour in the DJ app yet: the one suggested for it, unless you picked one or hold it as it is
const suggestedColour = t => !t.traktor_color && t.dj && !t.colour_set && !t.held_colour && t.color || null;
// the Tracks tab's "All tracks" menu: value → which tracks it lists
const CHECKS = {
  some: t => t.own_cues > 0, none: t => !t.own_cues, fixes: t => t.corrections > 0, approved: t => t.cues_approved,
  grid: t => t.grid_off != null || t.grid_drift, grid_ok: t => t.grid_approved != null,
  key: t => t.traktor_camelot && t.camelot && !t.key_pick && !camelotNeighbours(t.traktor_camelot).includes(t.camelot), guess: t => t.colour_guess,
  suggested: t => !!suggestedColour(t),
  differs: t => t.colour_review?.meets && !t.colour_review.marked && !t.colour_set,  // over the recolour threshold, and not decided yet
  todo: (t, env) => Object.keys(TODO).some(k => TODO[k](t, env)),
};
// What a track has to decide, as its panel's Corrections box: the line over the Tracks list, the tab's dot and `todo:` count
// these. Keys that mix anyway are no decision. env.edit false (a tempo view, a snapshot): keys and colours aren't decided there
const TODO = {
  key: (t, env) => env?.edit !== false && t.type === "track" && !!CHECKS.key(t), cues: t => t.corrections > 0,
  colour: (t, env) => env?.edit !== false && !!CHECKS.differs(t) && !t.colour_guess, grid: t => t.grid_off != null,
};
const TODO_SAY = { key: "key", cues: "cues", colour: "colour", grid: "beat grid" };
// how many tracks have something to decide, and of each kind: { any, kinds: [[kind, n], …] }, kinds with none left out
const todoCounts = (list, env) => ({ any: list.filter(t => CHECKS.todo(t, env)).length, kinds: Object.keys(TODO).map(k => [k, list.filter(t => TODO[k](t, env)).length]).filter(([, n]) => n) });
const QUERY = (() => {
  const low = v => (v ?? "").toString().toLowerCase();
  // text to search, and what's searched for: lower case, accents off (either way a file's name spells them), as the palette
  const LETTERS = { ø: "o", æ: "ae", œ: "oe", ł: "l", đ: "d", ð: "d", ß: "ss", ı: "i", þ: "th" };
  const fold = v => { const s = low(v); return /^[\x00-\x7f]*$/.test(s) ? s : s.normalize("NFD").replace(/[\u0300-\u036f]/g, "").normalize("NFC").replace(/[øæœłđðßıþ]/g, c => LETTERS[c]); };
  const num = /^-?\d+(?:\.\d+)?$/;
  const plain = s => num.test(s) ? +s : null;
  // a track's length: 5:30, or minutes
  const minutes = s => { const m = s.match(/^(\d+):([0-5]\d)$/); return m ? +m[1] * 60 + +m[2] : num.test(s) ? +s * 60 : null; };
  // one number test: 128, 124-128, 124..128, >=124, <3, 124+. null = not one
  function numTest(s, read, exact) {
    const op = s.match(/^(>=|<=|>|<|=)(.+)$/);
    if (op) {
      const n = read(op[2]); if (n === null) return null;
      const f = { ">=": v => v >= n, "<=": v => v <= n, ">": v => v > n, "<": v => v < n, "=": exact(n, op[2]) }[op[1]];
      return Object.assign(f, op[1] === ">=" ? { lo: n } : op[1] === "<=" ? { hi: n } : {});
    }
    const plus = s.match(/^(.+)\+$/), p = plus && read(plus[1]);
    if (plus && p !== null) return Object.assign(v => v >= p, { lo: p });
    const r = s.match(/^(-?[\d.:]*\d)(?:\.\.|[-–])(-?\d[\d.:]*)$/), a = r && read(r[1]), b = r && read(r[2]);
    if (r && a !== null && b !== null) { const lo = Math.min(a, b), hi = Math.max(a, b); return Object.assign(v => v >= lo && v <= hi, { lo, hi }); }
    const n = read(s);
    return n === null ? null : exact(n, s);
  }
  const whole = (n, s) => /\.\d/.test(s) ? v => Math.abs(v - n) < 0.05 : v => Math.round(v) === n;  // as the page shows it
  const inMinute = (n, s) => s.includes(":") ? v => Math.round(v) === n : v => Math.floor(v / 60) * 60 === n;  // 6 = 6:00 to 6:59
  // a date test: 2026, 2026-11, 2026-11-05, >=2026-11, 2026-10..2026-11, or the last 30d / 4w / 6m / 1y (>30d: longer ago)
  function dateTest(s, now) {
    const rel = s.match(/^(>=|<=|>|<)?(\d{1,4})([dwmy])$/i);
    if (rel) {
      const d = new Date(now), n = +rel[2], u = rel[3].toLowerCase();
      if (u === "d" || u === "w") d.setDate(d.getDate() - n * (u === "w" ? 7 : 1));
      else if (u === "m") d.setMonth(d.getMonth() - n); else d.setFullYear(d.getFullYear() - n);
      const day = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
      return rel[1]?.startsWith(">") ? v => v < day : v => v >= day;
    }
    const date = "\\d{4}(?:-(?:0[1-9]|1[0-2])(?:-(?:0[1-9]|[12]\\d|3[01]))?)?";
    const r = s.match(new RegExp(`^(${date})\\.\\.(${date})$`));
    if (r) { const [a, b] = r[1] <= r[2] ? [r[1], r[2]] : [r[2], r[1]]; return v => v >= a && v.slice(0, b.length) <= b; }
    const m = s.match(new RegExp(`^(>=|<=|>|<)?(${date})$`)); if (!m) return null;
    const p = m[2];
    return { ">=": v => v >= p, "<=": v => v.slice(0, p.length) <= p, ">": v => v.slice(0, p.length) > p, "<": v => v.slice(0, p.length) < p }[m[1]]
      || (v => v.slice(0, p.length) === p);
  }
  // A field's read(value, env) gives { test(track), menu: the menu's keys that say the same } or null (not a value it
  // takes). eg: how to write it, shown while it's typed and when a value isn't one
  const number = (get, eg, { read = plain, exact = whole, menu = null } = {}) => ({ eg, read: s => {
    const f = numTest(s.replace(/\s/g, ""), read, exact);
    return f && { test: t => { const v = get(t); return v != null && f(v); }, menu: menu && menu(f) };
  } });
  const text = (get, eg) => ({ eg, read: s => { const v = fold(s); return { test: t => fold(get(t)).includes(v) }; } });
  const words = (map, eg) => ({ eg, read: s => Object.hasOwn(map, low(s)) ? map[low(s)] : null });
  const check = k => ({ test: t => !!CHECKS[k](t), menu: { cues: k } });
  const genres = t => [t.genre, t.genre_2, t.my_genre];
  // genre: a whole name = that genre (as the menu); part of one, or with a *, every genre with it in the name
  const genre = (of, top, eg) => ({ eg, read: (s, env) => {
    const v = low(s.replace(/\*/g, "").trim()), name = s.includes("*") ? null : env.genres.find(g => low(g) === v);
    if (!v) return null;
    return name ? { test: t => of(t).includes(name), menu: { genre: name, genreTop: top } } : { test: t => of(t).some(g => low(g).includes(v)) };
  } });
  const cueNumber = number(t => t.own_cues ?? 0, "");
  const FIELDS = {
    bpm: number(t => t.mix_bpm, "bpm:128, bpm:124-128 or bpm:>=130 (the BPM shown)", { menu: f => f.lo !== undefined || f.hi !== undefined ? { bpmMin: String(f.lo ?? ""), bpmMax: String(f.hi ?? "") } : null }),
    ownbpm: number(t => t.source_bpm || t.mix_bpm, "ownbpm:124-128 (the track's own tempo in a tempo view)"),
    key: { get eg() { const k = keyName("8A"), k2 = keyName("9A"); return `key:${k}, key:${k}~ (mixes with ${k}), key:${k},${k2} or key:unsure (${KEYNOTES[KEYNOTE]}; the other notations work too)`; }, read: s => {
      if (low(s) === "unsure") return check("key");
      const m = s.trim().match(/^(.*?)\s*(~?)$/), k = keyCode(m[1]); if (!k) return null;
      const keys = m[2] ? camelotNeighbours(k) : [k];
      return { test: t => keys.includes(t.mix_camelot), menu: { key: k, harmonic: !!m[2] } };
    } },
    colour: { eg: "colour:red, colour:red,orange, colour:none, colour:suggested (none in your DJ app yet), colour:guessed or colour:differs (sounds like another)", read: (s, env) => {
      if (low(s) === "guessed") return check("guess");
      if (low(s) === "suggested") return check("suggested");
      if (low(s) === "differs") return check("differs");
      if (low(s) === "none") return { test: t => !colourOf(t) };
      const c = env.colours.find(c => low(c) === low(s));
      return c ? { test: t => colourOf(t) === c, menu: { colour: c } } : null;
    } },
    genre: genre(genres, false, "genre:techno (that genre), genre:*techno* (any with it in the name), genre:\"tech house\""),
    topgenre: genre(t => [t.genre], true, "topgenre:techno (only tracks with it as their top genre)"),
    hype: number(t => t.hype, "hype:10, hype:>=7 or hype:4-6 (1 to 10)"),
    stars: number(t => t.dj?.rating ?? 0, "stars:5, stars:>=4 or stars:0 (none)"),
    cues: { eg: "cues:<3, cues:none, cues:some, cues:fixes or cues:approved", read: (s, env) => ["some", "none", "fixes", "approved"].includes(low(s)) ? check(low(s)) : cueNumber.read(s, env) },
    todo: { eg: "todo:any (something to decide under Corrections), todo:key, todo:cues, todo:colour or todo:grid", read: (s, env) => low(s) === "any"
      ? { test: t => CHECKS.todo(t, env), menu: { cues: "todo" } } : Object.hasOwn(TODO, low(s)) ? { test: t => TODO[low(s)](t, env) } : null },
    grid: words({ off: check("grid"), approved: check("grid_ok") }, "grid:off (off the kicks or drifting) or grid:approved"),
    lufs: number(t => t.lufs, "lufs:>-8 or lufs:-9..-7"),
    len: number(t => t.duration_sec, "len:>6 (minutes), len:<5:30 or len:3-5", { read: minutes, exact: inMinute }),
    added: { eg: "added:30d (the last 30 days; w, m, y too), added:2026-11 or added:>=2026", read: (s, env) => {
      const f = dateTest(s, env.now); return f && { test: t => !!t.dj?.added && f(t.dj.added) }; } },
    plays: number(t => t.dj?.plays ?? 0, "plays:0, plays:<3 or plays:>=10"),
    held: words({ any: { test: t => !!(t.held_genre || t.held_colour), menu: { held: "any" } }, genre: { test: t => !!t.held_genre, menu: { held: "genre" } },
      colour: { test: t => !!t.held_colour, menu: { held: "colour" } }, none: { test: t => !t.held_genre && !t.held_colour, menu: { held: "none" } } }, "held:any, held:genre, held:colour or held:none"),
    type: words({ track: { test: t => t.type === "track", menu: { type: "track" } }, mix: { test: t => t.type === "dj_mix", menu: { type: "dj_mix" } },
      any: { test: () => true, menu: { type: "" } } }, "type:track, type:mix or type:any"),
    is: words({ error: { test: t => !!t.error && !t.error.startsWith("tags:"), menu: { errors: true } } }, "is:error (files that couldn't be analysed)"),
    artist: text(t => t.artist, "artist:name"), title: text(t => t.title, "title:words"), album: text(t => t.album, "album:words"),
    label: text(t => t.dj?.label, "label:name"), comment: text(t => t.dj?.comment, "comment:hype"),
    folder: text(t => t.folder, "folder:name"), file: text(t => t.filename, "file:wav"),
  };
  const ALIAS = { color: "colour", length: "len", rating: "stars", loudness: "lufs", filename: "file", camelot: "key" };
  const fieldOf = name => { const n = low(name), f = Object.hasOwn(ALIAS, n) ? ALIAS[n] : n; return Object.hasOwn(FIELDS, f) ? f : null; };
  const unquote = s => s.replace(/"/g, "");
  // a value's comma-separated parts, commas inside quotes kept; `any of them` is what a list means
  const parts = v => (v.match(/(?:"[^"]*(?:"|$)|[^,"])+/g) || []).map(p => unquote(p).trim()).filter(Boolean);
  // the line cut at its spaces, quoted text kept whole: { raw, at, end, neg, name, value }; a name without a colon is null
  function tokens(line) {
    const out = [];
    for (const m of line.matchAll(/-?[a-z]+:(?:"[^"]*(?:"|$)|[^\s"])*|-?"[^"]*(?:"|$)|\S+/gi)) {
      const t = m[0].match(/^(-?)(?:([a-z]+):)?([\s\S]*)$/i);
      out.push({ raw: m[0], at: m.index, end: m.index + m[0].length, neg: !!t[1], name: t[2] ?? null, value: t[3] });
    }
    return out;
  }
  // one `field:value`: { field, test, menu, raw } or, for a value the field doesn't take, { field, bad: how to write it }.
  // null: not a filter (a word, or a name no filter has)
  function term(tok, env) {
    const field = tok.name && fieldOf(tok.name); if (!field) return null;
    const F = FIELDS[field], ps = parts(tok.value);
    const raw = `${tok.neg ? "-" : ""}${field}:${tok.value}`, rs = ps.map(p => F.read(p, env));
    if (!rs.length || rs.some(r => !r)) return { field, raw, bad: F.eg };
    const any = rs.length === 1 ? rs[0].test : t => rs.some(r => r.test(t));
    return { field, raw, test: tok.neg ? t => !any(t) : any, menu: !tok.neg && rs.length === 1 && rs[0].menu || null };
  }
  // a word (or "quoted words"): in the artist, title, file, album or folder. Nothing for a lone dash ("artist - title")
  const hay = new WeakMap();
  const hayOf = t => { let h = hay.get(t); if (h === undefined) hay.set(t, h = [t.artist, t.title, t.filename, t.album, t.folder].map(fold).join("\n")); return h; };
  function word(tok) {
    // only a quote at the start quotes: 12" is the word 12"
    const s = tok.name || /^-?"/.test(tok.raw) ? unquote(tok.raw) : tok.raw, neg = tok.neg && s.length > 1, w = fold(neg ? s.slice(1) : s).trim();
    if (!w || /^[-–—]+$/.test(w)) return null;
    return neg ? t => !hayOf(t).includes(w) : t => hayOf(t).includes(w);
  }
  const env_ = e => ({ genres: [], colours: [], now: Date.now(), ...e });
  // the tests of a whole query: every one has to pass. The search field's (TF.q) unfinished last term ("bpm:12") already
  // counts; one that isn't a value yet ("bpm:") doesn't
  function tests(F, env) {
    env = env_(env); const out = [];
    for (const raw of F.terms || []) { const r = term(tokens(raw)[0], env); if (r?.test) out.push(r.test); }
    for (const tok of tokens(F.q)) { const r = term(tok, env), f = r ? r.test : word(tok); if (f) out.push(f); }
    return out;
  }
  // names in the search field that look like a filter but are none: searched as text, and said so (while it's typed: once
  // a space follows)
  const unknown = (q, typing = false) => tokens(q).filter(t => t.name && t.value && !fieldOf(t.name) && !(typing && t.end === q.length)).map(t => t.raw);
  // F with one more filter: its menu set, or added to the terms (once). A menu that already says something else: one a
  // track can pass both of (cues:some grid:off, two genres) joins the terms; a track has one key, colour and type, so a
  // second of those replaces the menu's. Two BPMs make one range (>=124 <=130); ones that don't meet: the second
  const BOTH = ["cues", "held", "genre"];
  function add(F, r) {
    const m = r.menu;
    if (m && "bpmMin" in m) {
      const lo = m.bpmMin || F.bpmMin, hi = m.bpmMax || F.bpmMax;
      return { ...F, ...(lo === "" || hi === "" || +lo <= +hi ? { bpmMin: lo, bpmMax: hi } : m) };
    }
    if (m && !BOTH.some(k => k in m && F[k] && F[k] !== m[k])) return { ...F, ...m };
    return F.terms.includes(r.raw) ? F : { ...F, terms: [...F.terms, r.raw] };
  }
  // the search field's finished filters (followed by a space, or every one when `all`) moved out of it into F
  function commit(F, env, all = false) {
    env = env_(env); let out = F, q = "", at = 0;
    for (const tok of tokens(F.q)) {
      const r = term(tok, env); if (!r || !(all || /\s/.test(F.q[tok.end] || ""))) continue;
      out = add(out, r); q += F.q.slice(at, tok.at); at = tok.end;
    }
    if (out === F && !at) return F;
    return { ...out, q: (q + F.q.slice(at)).replace(/\s+/g, " ").replace(/^ /, "") };
  }
  // the tracks that pass every filter, and what each menu's choices would show: counts.genre["Techno"] is how many tracks
  // picking Techno leaves, the other filters as they are (0 is left out, so a menu lists only what's there)
  const HELD = { genre: t => t.held_genre, colour: t => t.held_colour, any: t => t.held_genre || t.held_colour, none: t => !t.held_genre && !t.held_colour };
  function filter(list, F, env) {
    const all = tests(F, env), k = keyCode(F.key) || F.key.trim().toUpperCase(), keys = k ? (F.harmonic ? camelotNeighbours(k) : [k]) : null;
    const rest = t => all.every(f => f(t)) && (F.bpmMin === "" || (t.mix_bpm ?? -1) >= +F.bpmMin) && (F.bpmMax === "" || (t.mix_bpm ?? 1e9) <= +F.bpmMax)
      && (!keys || keys.includes(t.mix_camelot)) && (!F.errors || t.error && !t.error.startsWith("tags:"));  // errors: as the error chip and the Overview's count
    // what a track is listed under in each menu. genreTop (from the Overview): only its top genre, as that tab counts
    const under = {
      type: t => [t.type], genre: t => F.genreTop ? [t.genre] : genres(t), colour: t => [colourOf(t)],
      held: t => Object.keys(HELD).filter(h => HELD[h](t)), cues: t => Object.keys(CHECKS).filter(c => CHECKS[c](t, env)),
    }, menus = Object.keys(under);
    const rows = [], counts = Object.fromEntries(menus.map(m => [m, {}]));
    for (const t of list) {
      if (!rest(t)) continue;
      const of = {}, miss = []; for (const m of menus) { of[m] = under[m](t); if (F[m] && !of[m].includes(F[m])) miss.push(m); }
      if (miss.length > 1) continue;  // no one menu could show it
      if (!miss.length) rows.push(t);
      for (const m of miss.length ? miss : menus) for (const v of new Set(of[m])) if (v) counts[m][v] = (counts[m][v] || 0) + 1;
    }
    return { rows, counts };
  }
  const quote = s => /[\s,"]/.test(s) ? `"${unquote(s)}"` : s;
  // the menus' filters in use, each as it would be typed, with the keys that take it off
  function menuTerms(F) {
    const out = [], put = (raw, ...keys) => out.push({ raw, off: Object.fromEntries(keys.map(k => [k, TF0[k]])) });
    if (F.type !== TF0.type) put(F.type ? "type:mix" : "type:any", "type");
    if (F.errors) put("is:error", "errors");
    if (F.genre) put(`${F.genreTop ? "topgenre" : "genre"}:${quote(F.genre)}`, "genre", "genreTop");
    if (F.colour) put(`colour:${quote(F.colour.toLowerCase())}`, "colour");
    if (F.bpmMin !== "" || F.bpmMax !== "") put(F.bpmMax === "" ? `bpm:>=${F.bpmMin}` : F.bpmMin === "" ? `bpm:<=${F.bpmMax}` : `bpm:${F.bpmMin}-${F.bpmMax}`, "bpmMin", "bpmMax");
    if (F.key.trim()) put(`key:${quote(keyCode(F.key) ? keyName(keyCode(F.key)) : F.key.trim().toUpperCase())}${F.harmonic ? "~" : ""}`, "key", "harmonic");
    if (F.held) put(`held:${F.held}`, "held");
    if (F.cues) put({ todo: "todo:any", grid: "grid:off", grid_ok: "grid:approved", key: "key:unsure", guess: "colour:guessed", suggested: "colour:suggested", differs: "colour:differs" }[F.cues] || `cues:${F.cues}`, "cues");
    return out;
  }
  // every filter in use as a chip: { raw, next: F without it, bad: the hint when its value isn't one }
  function chips(F, env) {
    env = env_(env);
    return [...menuTerms(F).map(m => ({ raw: m.raw, next: { ...F, ...m.off } })),
      ...F.terms.map(raw => ({ raw, next: { ...F, terms: F.terms.filter(x => x !== raw) }, bad: term(tokens(raw)[0], env)?.bad }))];
  }
  const toText = F => [...menuTerms(F).map(m => m.raw), ...F.terms, F.q.trim()].filter(Boolean).join(" ");
  const fromText = (line, env) => {
    const F = commit({ ...TF0, q: line }, env, true);
    return { ...F, q: F.q.trim() };
  };
  // what to show under the field for the filter being typed (the line's last token)
  function hint(q) {
    const tok = tokens(q).at(-1); if (!tok?.name || /\s$/.test(q) && tok.end < q.length) return null;
    const f = fieldOf(tok.name);
    return f ? FIELDS[f].eg : null;
  }
  return { tests, filter, chips, commit, toText, fromText, unknown, hint, tokens, fields: Object.keys(FIELDS), eg: f => FIELDS[f].eg };
})();
