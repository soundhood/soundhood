// "Clean up song files" in the mocked host (bundled into the page by mock-entry.mjs): clean_scan,
// clean_run, clean_stop and clean_last as core/CONTRACT.md "Host IPC" has them, over a few songs of
// the fixture library. A test reads and steers it through window.__soundhoodMock.clean:
// - `files`: the songs that hold extras, { rel, kinds } (rel as on disk); a run takes the chosen kinds
//   out of them, its undo puts them back; a genre that goes is gone from the song's `genres` too;
// - `left`, `kept`: what the scan says it leaves alone; `skipped`: { rel: reason } a run leaves;
// - `runs`: every clean_run call; `stops`: how often clean_stop was called;
// - `holdScan` / `holdRun`: the call answers only when the test calls `finish()`, or when it is
//   stopped (a held run then says it stopped, with nothing done);
// - `scanError` / `runError`: the reason the next call is refused with.

const EXAMPLES = {
  comment: { name: "©cmt", text: "https://www.youtube.com/watch?v=Xk3vQ9pLm2A" },
  description: { name: "desc", text: "Provided by a made-up label. From an album nobody made." },
  encoder: { name: "©too", text: "Lavf60.16.100" },
  video_genre: { name: "©gen", text: "Music" },
  keyword_genre: { name: "©gen", text: "Mira Velloux, deep house mix, dj set, house, summer mix 2015, Orrin Tal" },
  extra_picture: { name: "covr", text: "" },
};
/** The core's order of kinds. */
const ORDER = ["comment", "description", "link", "encoder", "purchase", "video_genre", "keyword_genre", "extra_picture", "text", "other"];
const BYTES = { comment: 80, description: 2100, encoder: 37, video_genre: 29, keyword_genre: 96, extra_picture: 180000 };

export function createCleanMock({ mock, tracks, relOf, fileName, emit, journal }) {
  const rels = tracks.map((t) => t.rel);
  const kinds = ["comment", "description", "encoder", "video_genre"];
  const clean = {
    files: rels.slice(3, 9).map((rel, i) => ({ rel, kinds: i === 5 ? ["encoder"] : [...kinds] })),
    left: [],
    kept: [],
    skipped: {},
    runs: [],
    stops: 0,
    holdScan: false,
    holdRun: false,
    scanError: "",
    runError: "",
    finish: () => {},
    stop: () => {},
  };
  mock.clean = clean;

  function scanned() {
    const found = [];
    for (const kind of ORDER) {
      const files = clean.files.filter((f) => f.kinds.includes(kind));
      if (!files.length) continue;
      const example = EXAMPLES[kind] ?? { name: kind, text: "" };
      found.push({ kind, files: files.length, bytes: files.length * (BYTES[kind] ?? 50), examples: files.slice(0, kind === "keyword_genre" ? files.length : 3).map((f) => ({ path: f.rel, ...example })) });
    }
    const combinations = new Map();
    for (const f of clean.files.filter((x) => x.kinds.length)) {
      const key = f.kinds.join();
      combinations.set(key, { kinds: [...f.kinds], files: (combinations.get(key)?.files ?? 0) + 1 });
    }
    return { total: rels.length, kinds: found, combinations: [...combinations.values()], left: clean.left, kept: clean.kept, stopped: false };
  }

  /** Answers `make()` at once, or when the test says so; `stopped()` when it is stopped first. */
  function held(hold, make, stopped) {
    if (!hold) return make();
    return new Promise((resolve) => {
      clean.finish = () => resolve(make());
      clean.stop = () => resolve(stopped());
    });
  }

  /** Puts the entries of one batch back, as the core's undo of a clean-up does. */
  const undoOf = (entries) => () =>
    entries.map(({ file, took, t, genresWere }) => {
      if (t) t.genres = genresWere;
      file.kinds = ORDER.filter((k) => file.kinds.includes(k) || took.includes(k));
      return { label: `Put back what was cleaned from ${fileName(file.rel)}`, path_before: file.rel, path_after: file.rel };
    });

  function run({ kinds: chosen, playing, only, batch }) {
    const wanted = only ? only.map(relOf) : null;
    const todo = clean.files.filter((f) => f.kinds.some((k) => chosen.includes(k)) && (!wanted || wanted.includes(f.rel)));
    const entries = [];
    const skipped = [];
    for (const file of todo) {
      const reason = playing && file.rel === relOf(playing) ? "playing now" : clean.skipped[file.rel];
      if (reason) {
        skipped.push({ path: file.rel, reason });
        continue;
      }
      const took = file.kinds.filter((k) => chosen.includes(k));
      file.kinds = file.kinds.filter((k) => !chosen.includes(k));
      const t = took.includes("keyword_genre") ? tracks.find((x) => x.rel === file.rel) : null;
      entries.push({ file, took, t, genresWere: t?.genres });
      if (t) t.genres = [];
    }
    const row = ({ file }) => ({ label: `Cleaned ${fileName(file.rel)}`, path_before: file.rel, path_after: file.rel });
    let id = "fixture-clean-none";
    const going = mock.history.find((h) => batch && h.summary.batch === batch);
    if (entries.length && going) {
      // The song cleaned last goes into the batch of the others.
      going.entries.push(...entries);
      going.summary.count += entries.length;
      id = batch;
      void emit("core:batch", { batch, applied: entries.map(row), skipped: [], failed: [], aborted: false });
    } else if (entries.length) {
      const rows = entries.map(row);
      journal(rows[0].label, rows[0], undoOf(entries), rows.slice(1));
      const change = mock.history.at(-1);
      change.entries = entries;
      id = change.summary.batch;
    }
    return {
      batch: id,
      applied: entries.map(row),
      skipped,
      failed: [],
      aborted: false,
      cleaned: entries.map(({ file, took }) => ({ path: file.rel, kinds: took })),
      bytes: entries.reduce((sum, { took }) => sum + took.reduce((n, k) => n + (BYTES[k] ?? 50), 0), 0),
      nothing: (wanted ?? rels).length - todo.length,
      total: (wanted ?? rels).length,
      stopped: false,
    };
  }

  return {
    clean_scan() {
      if (clean.scanError) {
        const reason = clean.scanError;
        clean.scanError = "";
        throw reason;
      }
      void emit("clean:progress", { done: 12, total: rels.length });
      return held(clean.holdScan, scanned, () => ({ ...scanned(), total: 12, kinds: [], combinations: [], stopped: true }));
    },
    clean_run({ args }) {
      clean.runs.push(structuredClone(args));
      if (clean.runError) {
        const reason = clean.runError;
        clean.runError = "";
        throw reason;
      }
      void emit("clean:progress", { done: 2, total: rels.length });
      return held(
        clean.holdRun,
        () => run(args),
        () => {
          // Stopped after the first song.
          const all = clean.files;
          clean.files = all.slice(0, 1);
          const report = run(args);
          clean.files = all;
          return { ...report, nothing: 0, stopped: true };
        },
      );
    },
    clean_stop() {
      clean.stops++;
      clean.stop();
      return null;
    },
    clean_last() {
      const last = mock.history.filter((h) => h.entries).at(-1);
      return last ? { ...last.summary } : null;
    },
  };
}
