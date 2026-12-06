// ---------- the time a job has left, and Recent changes (docs/UX.md B7) ----------
// Pure (no DOM, nothing of the page's state), so web-tests/history.test.mjs runs it on its own with node.
const HISTORY = (() => {
  const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
  return {
    // seconds left, in words that don't flicker: whole minutes, from an hour on in fives
    left(s) {
      if (s < 45) return "less than a minute left";
      const m = Math.max(1, Math.round(s / 60));
      if (m < 60) return `about ${m} min left`;
      const five = Math.round(m / 5) * 5, h = Math.floor(five / 60), rest = five % 60;
      return `about ${h} h${rest ? ` ${rest} min` : ""} left`;
    },
    // a backup's local stamp ("20261206-180512") as people say it
    when(stamp, now = new Date()) {
      const m = /^(\d{4})(\d\d)(\d\d)-(\d\d)(\d\d)\d\d$/.exec(stamp); if (!m) return "";
      const [y, mo, d] = [+m[1], +m[2] - 1, +m[3]], day = new Date(y, mo, d), at = `${m[4]}:${m[5]}`;
      const days = Math.round((new Date(now.getFullYear(), now.getMonth(), now.getDate()) - day) / 864e5);
      if (days === 0) return `Today ${at}`;
      if (days === 1) return `Yesterday ${at}`;
      return `${d} ${MONTHS[mo]}${y === now.getFullYear() ? "" : ` ${y}`} ${at}`;
    },
    // where to see what a job did: [the button's words, the address], null when there's nothing to look at
    see(action, writes) {
      if (writes) return /^update/.test(action) ? null : ["See what changed", "#setup/changes"];
      return { scan: ["See your tracks", "#tracks"], hype: ["See the hype scores", "#hype"], colors_train: ["See your colours", "#colours"],
        colors_switch: ["See your colours", "#colours"], genres_train: ["See your tracks", "#tracks"], regenre: ["See your tracks", "#tracks"],
        cues_train: ["See the cue corrections", "#tracks?q=cues:fixes"], cues_scan: ["See your tracks", "#tracks"],
        grids_check: ["See the grids that are off", "#tracks?q=grid:off"], tempo_scan: ["See the tempo view", "#tempo"],
        analyze_mix: ["See your mixes", "#mixes"], clips_describe: ["See your mixes", "#mixes"] }[action] || null;
    },
  };
})();
