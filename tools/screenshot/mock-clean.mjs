// "Clean up song files" in the mocked host (bundled into the page by mock-entry.mjs): clean_scan,
// clean_run, clean_stop and clean_last as core/CONTRACT.md "Host IPC" has them, over a few songs of
// the fixture library. A test reads and steers it through window.__soundhoodMock.clean:
// - `files`: the songs that hold extras, { rel, kinds } (rel as on disk); a run takes the chosen kinds
//   out of them, its undo puts them back; a genre that goes is gone from the song's `genres` too;
// - `titles`: the songs whose title or artist came from a video, as { path, old_title, old_artist, title, artist,
//   certain, reason } (none to begin with); `video(list)` makes songs of the library such songs, before the app loads:
//   [{ song, old_title, old_artist?, certain?, reason? }], `song` being its right title. A run writes the ticked ones,
//   one row and one entry per song, its undo puts title and extras back; a title no scan proposed is refused;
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
    titles: [],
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
  clean.video = (list) => {
    clean.titles = list.map(({ song: right, old_title, old_artist, certain = true, reason = "The artist is in the title too." }) => {
      const t = tracks.find((x) => x.title === right);
      const song = { path: t.rel, old_title: old_title ?? t.title, old_artist: old_artist ?? t.artist, title: t.title, artist: t.artist, certain, reason };
      Object.assign(t, { title: song.old_title, artist: song.old_artist });
      return song;
    });
  };
  /** What the newest scan proposed; only that can be written. */
  let proposed = [];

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
    const songOf = (path) => tracks.find((t) => t.rel === path);
    const open = clean.titles.filter((t) => !songOf(t.path) || songOf(t.path).title === t.old_title && songOf(t.path).artist === t.old_artist);
    proposed = open.map((t) => ({ ...t, kinds: [...(clean.files.find((f) => f.rel === t.path)?.kinds ?? [])] }));
    return { total: rels.length, kinds: found, combinations: [...combinations.values()], titles: proposed, left: clean.left, kept: clean.kept, stopped: false };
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
    entries.map(({ rel, file, took, t, genresWere, title }) => {
      if (t && took.includes("keyword_genre")) t.genres = genresWere;
      if (file) file.kinds = ORDER.filter((k) => file.kinds.includes(k) || took.includes(k));
      if (t && title) Object.assign(t, { title: title.old_title, artist: title.old_artist });
      // One row per song, the extras' when it has both.
      return { label: `${took.length ? "Put back what was cleaned from" : "Restored tags of"} ${fileName(rel)}`, path_before: rel, path_after: rel };
    });

  function run({ kinds: chosen, titles = [], playing, only, batch }) {
    if (!chosen.length && !titles.length) throw "Nothing is chosen to clean up";
    const ticked = new Map(titles.map((p) => [p, proposed.find((t) => t.path === p)]));
    if ([...ticked.values()].includes(undefined)) throw "The titles have to be checked again first";
    const wanted = only ? only.map(relOf) : null;
    const holds = (f) => f.kinds.some((k) => chosen.includes(k));
    const songs = [...ticked.keys(), ...clean.files.filter(holds).map((f) => f.rel)];
    const todo = [...new Set(songs)].filter((rel) => !wanted || wanted.includes(rel));
    const entries = [];
    const skipped = [];
    for (const rel of todo) {
      const reason = playing && rel === relOf(playing) ? "playing now" : clean.skipped[rel];
      if (reason) {
        skipped.push({ path: rel, reason });
        continue;
      }
      const file = clean.files.find((f) => f.rel === rel);
      const t = tracks.find((x) => x.rel === rel);
      const title = ticked.get(rel);
      const took = file?.kinds.filter((k) => chosen.includes(k)) ?? [];
      if (file) file.kinds = file.kinds.filter((k) => !chosen.includes(k));
      entries.push({ rel, file, took, t, genresWere: t?.genres, title });
      if (t && took.includes("keyword_genre")) t.genres = [];
      if (t && title) Object.assign(t, { title: title.title, artist: title.artist });
    }
    const row = ({ rel, title }) => ({ label: `Cleaned ${title ? `the title of ${title.title}` : fileName(rel)}`, path_before: rel, path_after: rel });
    const looked = wanted ?? (chosen.length ? rels : titles);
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
      cleaned: entries.filter((e) => e.took.length).map(({ rel, took }) => ({ path: rel, kinds: took })),
      titles: entries.filter((e) => e.title).map(({ title: { path, old_title, old_artist, title, artist } }) => ({ path, old_title, old_artist, title, artist })),
      bytes: entries.reduce((sum, { took }) => sum + took.reduce((n, k) => n + (BYTES[k] ?? 50), 0), 0),
      nothing: looked.length - todo.length,
      total: looked.length,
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
      return held(clean.holdScan, scanned, () => ({ ...scanned(), total: 12, kinds: [], combinations: [], titles: [], stopped: true }));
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
          const report = run(args.titles?.length ? { ...args, kinds: [], titles: args.titles.slice(0, 1) } : args);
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
