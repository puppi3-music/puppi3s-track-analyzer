// ---------- the next step (docs/UX.md B1) ----------
// Pure, no DOM (tests: web-tests/nextstep.test.mjs). NEXT.plan(st), from /api/setup → null when set-up is done, or
// { steps: [{ id, label, state: "done" | "now" | "todo" }], id, say, button, go }: the strip under the header. `id`: the
// step to take now; `go`: its button opens Setup, rather than starting the step's job.
const NEXT = (() => {
  const PACE = 4.2;  // seconds a track: about 470 tracks in 33 minutes on an M1 Pro
  const many = (n, w) => `${n} ${w}${n === 1 ? "" : "s"}`;
  function time(seconds) {
    const m = seconds / 60;
    return m < 1.5 ? "about a minute" : m < 18 ? `about ${Math.round(m)} min` : m < 85 ? `about ${Math.round(m / 5) * 5} min`
      : `about ${String(Math.round(m / 30) / 2).replace(/\.5$/, "½")} hours`;
  }
  function plan(st, anyway) {  // anyway: also when its × hid it
    const ns = st.next_step || {}, rb = st.dj_app?.app === "rekordbox", app = rb ? "Rekordbox" : "Traktor";
    if (ns.hidden && !anyway) return null;
    const models = !!st.models.ready, lib = rb ? st.dj_app.rekordbox?.database : st.traktor.collection, sc = st.scan, libName = rb ? "Rekordbox's library" : "Traktor's collection";
    const inApp = sc.app_tracks || 0, left = sc.app_not_scanned || 0;
    if (models && sc.tracks && ns.synced) return null;  // new music later is the Setup tab's business
    const scanned = sc.tracks > 0 && (!lib || left <= inApp / 10);  // a scan stopped early isn't done; a few odd files don't hold it up
    const steps = [{ id: "models", label: "Models", ok: models }];
    if (lib || !ns.linux) steps.push({ id: "collection", label: libName, ok: !!lib });
    steps.push({ id: "scan", label: sc.tracks && scanned ? "Scanned" : "Scan your music", ok: scanned });
    if (lib && !ns.linux) steps.push({ id: "sync", label: `Sync into ${app}`, ok: !!ns.synced });
    const now = steps.find(s => !s.ok && !(s.id === "collection" && sc.tracks));  // no DJ app: a folder's scan does without
    if (!now) return null;
    const at = {
      models: () => sc.tracks ? { say: `${many(sc.tracks, "track")} scanned, but this data folder has no analysis models: new or changed tracks can't be analysed.`, button: "Download again" }
        : { say: "The analysis models: a few hundred MB, once. A few minutes.", button: "Download" },
      collection: () => ({ say: `${libName} wasn't found. Choose where it is, or scan a folder without it.`, button: "Choose…", go: true }),
      scan: () => !lib ? { say: "Listens to every track in a folder, once.", button: "Choose a folder…", go: true }
        : !inApp ? { say: `${libName} has no tracks on this computer. You can scan a folder instead.`, button: "Choose a folder…", go: true }
        : { say: `${many(left || inApp, "track")}${sc.tracks ? " left" : ""} · ${time((left || inApp) * (ns.pace || PACE))} · you can keep using the page`, button: sc.tracks ? "Scan the rest" : "Scan now" },
      sync: () => ({ say: `Genres, colours and hype into ${app}: a preview first, one undo.`, button: "Preview…" }),
    }[now.id]();
    return { steps: steps.map(s => ({ id: s.id, label: s.label, state: s.ok ? "done" : s === now ? "now" : "todo" })), id: now.id, go: false, ...at };
  }
  // Tracks in the DJ app that were never scanned, once the first scan is done (until then the strip says it): the notice
  // under the header. null, or { count, names, app, key }; its × hides it until the key (the list) changes.
  function fresh(st) {
    const sc = st.scan, count = sc.app_not_scanned || 0, names = sc.app_not_scanned_names || [], step = plan(st)?.id;
    if (!count || !sc.tracks || !st.models.ready || step === "scan" || step === "models") return null;
    return { count, names, app: st.dj_app?.app === "rekordbox" ? "Rekordbox" : "Traktor", key: count + ":" + names.join("|") };
  }
  // Tracks with no colour in the DJ app and one suggested, for someone who colours their tracks (their own colour model):
  // the same notice, when nothing is left to scan. Its × hides it until there are more
  function colours(st, hidden) {
    const count = st.scan.uncoloured || 0;
    if (!count || !st.colours?.model || st.scan.app_not_scanned || plan(st) || count <= (hidden || 0)) return null;
    return { count, app: st.dj_app?.app === "rekordbox" ? "Rekordbox" : "Traktor" };
  }
  // What the colour notice's × has hidden (a count), now: lower once fewer tracks are without a colour, or the ones added
  // after you coloured some would stay hidden up to the old count. Not when the DJ app's library wasn't read (no count then).
  const hiddenColours = (st, hidden) => st.scan.app_tracks ? Math.min(hidden || 0, st.scan.uncoloured || 0) : hidden || 0;
  return { plan, time, fresh, colours, hiddenColours };
})();
