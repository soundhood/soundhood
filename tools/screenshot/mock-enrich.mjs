// "Enrich songs" in the mocked host (bundled into the page by mock-entry.mjs): the enrich_* commands as
// core/CONTRACT.md "Host IPC" has them, over a few songs of the fixture library. Nothing is looked up anywhere:
// what a lookup finds is the list below. A test reads and steers it through window.__soundhoodMock.enrich:
// - `finds`: what a lookup over the library finds (the host's song shape: path, title, artist, names, year, album,
//   genre, lyrics); `newFinds`: the same for new downloads, by library path; `namesRight`: the library paths of new
//   downloads whose title and artist it finds right as they are;
// - `lacking`, `left`: what the look says the songs lack, and the files it could not look at; `textsHeld`: the songs
//   whose genre text must stay;
// - `starts`, `applies`, `news`, `stops`, `writeStops`, `dismissed`, `looks`: the calls so far;
// - `holdLookup` / `holdApply`: it goes on until the test calls `finish()`, or it is stopped;
// - `stopped`: why a lookup ends early ({ code, text }, offline for instance); `startError` / `applyError` /
//   `newError`: the reason the next call is refused with; `notes`;
// - `skipped`: { path: reason } a write leaves; `waiting`: results from before a restart wait.
// - the Lyrics button of a song without lyrics (enrich_lyrics_known, enrich_lyrics): `lyricsFinds` { path: what LRCLIB
//   has for that song }, lyrics as the `lyrics` command answers them ({ kind, generated, lines }), or { none: { code,
//   text } } or { stopped: { code, text } }; by default it knows none. `lyricsKnown` { path: { code, text } }: what an
//   earlier lookup found (none, and why); a lookup that finds none notes it there. `lyricsAsks`: the songs asked about.
//   Written lyrics are what the `lyrics` command answers from then on, until the change is undone. `holdLyrics`: the
//   answer waits until the test calls `answerLyrics()` (a slow LRCLIB).
// Songs whose enrichment was undone are left out of what is found for new downloads, as in the host.
// Like the host it reads the switches from the settings store: off, nothing starts and nothing is found.

const KEYS = { on: "online_lookups", musicbrainz: "lookups_musicbrainz", lrclib: "lookups_lrclib", new_downloads: "enrich_new_downloads" };

export function createEnrichMock({ mock, tracks, fixtureRoot, relOf, fileName, emit, journal }) {
  const store = mock.store;
  const song = (i, parts) => ({ path: tracks[i].rel, title: tracks[i].title, artist: tracks[i].artist, names: null, year: null, album: null, genre: null, lyrics: null, ...parts });
  const year = (y, was, had, sure, why) => ({ year: y, was, had, sure, why });
  const lacks = (songs, more) => ({
    names: false,
    year: false,
    album: false,
    genre: false,
    lyrics: false,
    kept_names: false,
    kept_year: false,
    kept_genre: false,
    kept_lyrics: false,
    kept_search: false,
    place: 0,
    songs,
    ...more,
  });
  const ALBUM = { album: "A Found Album", sure: true, why: 'The first album with the song, "A Found Album".' };
  const enrich = {
    finds: [
      song(3, { year: year(1998, "missing", "", true, "One recording, on an album from 1998."), album: ALBUM, lyrics: { timed: true, sure: true, why: "Title, artist, album and length agree." } }),
      song(4, { year: year(2004, "not_real", "1900", true, "One recording, on a single from 2004.") }),
      song(5, { lyrics: { timed: false, sure: true, why: "Title, artist and length agree." } }),
      song(6, { year: year(1987, "missing", "", false, "The length is 3 seconds off."), lyrics: { timed: true, sure: true, why: "Title, artist and length agree." } }),
      song(7, { year: year(1979, "differs", "2012", true, "The first album with the song is from 1979.") }),
    ],
    newFinds: {},
    namesRight: [],
    lyricsFinds: {},
    lyricsKnown: {},
    lyricsAsks: [],
    holdLyrics: false,
    answerLyrics: () => {},
    lacking: [
      lacks(20, { lyrics: true }),
      lacks(10, { year: true, lyrics: true }),
      lacks(18, { year: true, album: true, lyrics: true, place: 1 }),
      lacks(2, {}),
    ],
    left: [],
    starts: [],
    applies: [],
    news: [],
    looks: 0,
    stops: 0,
    writeStops: 0,
    dismissed: 0,
    holdLookup: false,
    holdApply: false,
    stopped: null,
    notes: [],
    startError: "",
    applyError: "",
    newError: "",
    skipped: {},
    waiting: false,
    finish: () => {},
    stop: () => {},
    stopWriting: () => {},
  };
  mock.enrich = enrich;

  let running = null; // { dir, progress }
  const founds = new Map(); // dir -> found
  const takenBack = new Set(); // paths
  const fresh = new Map(); // path -> song
  const one = new Map(); // path -> song, what the Lyrics button's lookup found
  const switches = () => ({
    on: store.get(KEYS.on) === true,
    musicbrainz: store.get(KEYS.musicbrainz) !== false,
    lrclib: store.get(KEYS.lrclib) !== false,
    new_downloads: store.get(KEYS.new_downloads) === true,
  });
  const PARTS = ["names", "year", "album", "genre", "lyrics"];
  const has = (s) => PARTS.some((p) => s[p]);

  /** What a lookup with this choice finds. */
  function look({ names, years, albums, genres, lyrics, recheck }) {
    const on = switches();
    return enrich.finds
      .map((s) => ({
        ...s,
        names: names && on.musicbrainz ? s.names : null,
        year: years && on.musicbrainz && s.year && (recheck || s.year.was !== "differs") ? s.year : null,
        album: albums && on.musicbrainz ? s.album : null,
        genre: genres && on.musicbrainz ? s.genre : null,
        lyrics: lyrics && on.lrclib ? s.lyrics : null,
      }))
      .filter(has);
  }
  const view = (songs, choice, more = {}) => ({
    songs: structuredClone(songs),
    stopped: null,
    notes: [...enrich.notes],
    total: tracks.length,
    complete: 2,
    not_reached: 0,
    left: structuredClone(enrich.left),
    restored: false,
    names: !!choice.names,
    years: !!choice.years,
    albums: !!choice.albums,
    genres: !!choice.genres,
    lyrics: !!choice.lyrics,
    recheck: !!choice.recheck,
    ...more,
  });
  const counts = (songs) => ({
    names: songs.filter((s) => s.names).length,
    years: songs.filter((s) => s.year).length,
    albums: songs.filter((s) => s.album).length,
    genres: songs.filter((s) => s.genre).length,
    lyrics: songs.filter((s) => s.lyrics).length,
  });

  function end(dir, args, songs, stopped, not_reached = 0) {
    running = null;
    founds.set(dir, view(songs, args, { stopped, not_reached }));
    void emit("enrich:ended", { dir, ...counts(songs), stopped, error: null });
  }

  function enrich_start({ args }) {
    enrich.starts.push(structuredClone(args));
    if (enrich.startError) {
      const reason = enrich.startError;
      enrich.startError = "";
      throw reason;
    }
    const dir = args.libraryDir;
    if (dir === fixtureRoot) throw "The songs of the test library are made up, so nothing is looked up for them.";
    if (!switches().on) throw "Online lookups are off in Settings.";
    if (running?.dir === dir) throw "a lookup is running already";
    enrich.stop(); // another library's
    founds.delete(dir);
    const songs = enrich.stopped ? look(args).slice(0, 1) : look(args);
    const progress = { asking: true, done: 12, total: 48, ...counts(songs.slice(0, 1)) };
    running = { dir, progress };
    void emit("enrich:progress", progress);
    enrich.finish = () => running && end(dir, args, songs, enrich.stopped, enrich.stopped ? 36 : 0);
    enrich.stop = () => running && end(dir, args, songs.slice(0, 1), { code: "cancelled", text: "Stopped. What was found so far is kept." }, 36);
    // Like the host's thread: after the command has answered.
    if (!enrich.holdLookup) setTimeout(enrich.finish, 20);
    return null;
  }

  /**
   * The Lyrics button's lookup of one song: the host's refusals, in its order and words, at once; then what LRCLIB has
   * for it, when the answer comes (`holdLyrics`).
   */
  function lookUpLyrics(args) {
    const rel = relOf(args.path);
    enrich.lyricsAsks.push(rel);
    if (args.libraryDir === fixtureRoot) throw "The songs of the test library are made up, so nothing is looked up for them.";
    if (running) throw "a lookup is running already";
    const on = switches();
    if (on.on && !on.lrclib) throw "LRCLIB is off in Settings.";
    if (!on.on) throw "Online lookups are off in Settings.";
    return () => {
      const answer = { song: null, none: null, stopped: null, has: false };
      one.delete(rel);
      if (mock.lyrics[fileName(rel)]) return { ...answer, has: true };
      const find = enrich.lyricsFinds[rel] ?? { none: { code: "not_known", text: "LRCLIB does not know this song." } };
      if (find.stopped) return { ...answer, stopped: structuredClone(find.stopped) };
      if (find.none) {
        enrich.lyricsKnown[rel] = structuredClone(find.none);
        return { ...answer, none: structuredClone(find.none) };
      }
      const t = tracks.find((x) => x.rel === rel);
      const lyrics = { timed: find.kind === "timed", sure: false, why: "Found by searching LRCLIB: the title, the artist and the length agree." };
      const s = song(tracks.indexOf(t), { lyrics });
      one.set(rel, { ...s, words: structuredClone(find) });
      return { ...answer, song: structuredClone(s) };
    };
  }

  /** Writes the picks of `songs` as one change, as the core does. */
  function write(songs, { picks, playing, batch }) {
    const entries = [];
    const skipped = [];
    for (const pick of picks) {
      const s = songs.find((x) => x.path === pick.path);
      const t = tracks.find((x) => x.rel === pick.path);
      if (!s || !t) continue;
      let parts = Object.fromEntries(PARTS.map((p) => [p, pick[p] ? s[p] : null]));
      const reason = enrich.skipped[pick.path];
      if (reason) {
        skipped.push({ path: pick.path, reason });
        if (/lyrics file/.test(reason)) parts = { ...parts, lyrics: null };
        else if (/year changed/.test(reason)) parts = { ...parts, year: null };
        else parts = { names: null, year: null, album: null, genre: null, lyrics: /few seconds/.test(reason) ? parts.lyrics : null };
      }
      if (playing && relOf(playing) === pick.path && (parts.names || parts.year || parts.album || parts.genre)) {
        skipped.push({ path: pick.path, reason: "playing now" });
        parts = { names: null, year: null, album: null, genre: null, lyrics: parts.lyrics };
      }
      if (has(parts)) entries.push({ s, t, parts, was: t.year ?? null, genresWere: t.genres, namesWere: { title: t.title, artist: t.artist } });
    }
    for (const { s, t, parts } of entries) {
      if (parts.names) Object.assign(t, { title: parts.names.title, artist: parts.names.artist });
      if (parts.year) t.year = parts.year.year;
      if (parts.genre) t.genres = [parts.genre.genre];
      // The words a song's own lookup found: its lyrics file, as the lyrics command reads it.
      if (parts.lyrics && s.words) mock.lyrics[fileName(t.rel)] = structuredClone(s.words);
      for (const part of PARTS) if (parts[part]) s[part] = null;
    }
    const row = ({ t }) => ({ label: `Enriched ${fileName(t.rel)}`, path_before: t.rel, path_after: t.rel });
    const lyricsFile = (rel) => `${rel.replace(/\.[^.]+$/, "")}.lrc`;
    const undo = () => {
      for (const { t } of entries) takenBack.add(t.rel);
      const going = mock.history.find((h) => h.enriched === entries) ?? { enriched: entries };
      return going.enriched.flatMap(({ s, t, parts, was, genresWere, namesWere }) => {
        if (parts.names) Object.assign(t, namesWere);
        if (parts.year) t.year = was;
        if (parts.genre) t.genres = genresWere;
        for (const part of PARTS) if (parts[part]) s[part] = parts[part];
        const rows = [{ label: `Restored tags of ${fileName(t.rel)}`, path_before: t.rel, path_after: t.rel }];
        // Its lyrics file goes to the bin, as the core's undo reports it.
        if (parts.lyrics && s.words) {
          delete mock.lyrics[fileName(t.rel)];
          rows.push({ label: `Moved ${fileName(lyricsFile(t.rel))} to the bin`, path_before: lyricsFile(t.rel), path_after: null });
        }
        return rows;
      });
    };
    let id = "fixture-enrich-none";
    const going = mock.history.find((h) => batch && h.summary.batch === batch);
    if (entries.length && going) {
      going.enriched.push(...entries);
      id = batch;
      void emit("core:batch", { batch, applied: entries.map(row), skipped: [], failed: [], aborted: false });
    } else if (entries.length) {
      const rows = entries.map(row);
      journal(rows[0].label, rows[0], undo, rows.slice(1));
      const change = mock.history.at(-1);
      change.enriched = entries;
      id = change.summary.batch;
    }
    return {
      batch: id,
      applied: entries.map(row),
      skipped,
      failed: [],
      aborted: false,
      enriched: entries.map(({ t, parts }) => ({
        path: t.rel,
        names: parts.names ? { title: parts.names.title, artist: parts.names.artist } : null,
        year: parts.year?.year ?? null,
        album: parts.album?.album ?? null,
        genre: parts.genre?.genre ?? null,
        lyrics: parts.lyrics ? `${fileName(t.rel).replace(/\.[^.]+$/, "")}${parts.lyrics.timed ? ".lrc" : ".txt"}` : null,
      })),
      total: picks.length,
      stopped: false,
    };
  }

  function apply(args) {
    if (args.one) return { ...write([...one.values()], args), found: null };
    if (args.fresh) return { ...write([...fresh.values()], { ...args, picks: args.picks.filter((p) => !takenBack.has(p.path)) }), found: null };
    const found = founds.get(args.libraryDir);
    const report = write(found?.songs ?? [], args);
    if (found) found.songs = found.songs.filter(has);
    return { ...report, found: found ? structuredClone(found) : null };
  }

  return {
    enrich_state({ libraryDir }) {
      const last = mock.history.filter((h) => h.enriched && h.summary.count > 0 && !h.hidden).at(-1);
      return {
        switches: switches(),
        testLibrary: libraryDir === fixtureRoot,
        running: running?.dir === libraryDir ? { ...running.progress } : null,
        found: structuredClone(founds.get(libraryDir) ?? null),
        last: last ? { ...last.summary } : null,
      };
    },
    enrich_look({ libraryDir }) {
      enrich.looks++;
      void emit("enrich:look", { done: 12, total: tracks.length });
      if (enrich.waiting && !founds.has(libraryDir)) {
        enrich.waiting = false;
        const all = { names: true, years: true, albums: true, genres: true, lyrics: true };
        founds.set(libraryDir, view(look({ ...all, recheck: true }), all, { restored: true }));
      }
      const here = founds.get(libraryDir)?.songs.length ? structuredClone(founds.get(libraryDir)) : null;
      return { total: tracks.length, lacking: structuredClone(enrich.lacking), genre_texts_held: enrich.textsHeld ?? 0, left: structuredClone(enrich.left), found: here, stopped: false };
    },
    enrich_look_stop: () => null,
    enrich_start,
    enrich_stop() {
      enrich.stops++;
      enrich.stop();
      return null;
    },
    enrich_stop_writing() {
      enrich.writeStops++;
      enrich.stopWriting();
      return null;
    },
    enrich_dismiss({ libraryDir }) {
      enrich.dismissed++;
      founds.delete(libraryDir);
      return null;
    },
    enrich_apply({ args }) {
      enrich.applies.push(structuredClone(args));
      if (enrich.applyError) {
        const reason = enrich.applyError;
        enrich.applyError = "";
        throw reason;
      }
      void emit("enrich:writing", { done: 1, total: args.picks.length });
      if (!enrich.holdApply || args.fresh || args.one) return apply(args);
      return new Promise((resolve) => {
        enrich.finish = () => resolve(apply(args));
        // Stopped after the first song.
        enrich.stopWriting = () => resolve({ ...apply({ ...args, picks: args.picks.slice(0, 1) }), stopped: true });
      });
    },
    enrich_lyrics_known({ args }) {
      const rel = relOf(args.path);
      return { has: !!mock.lyrics[fileName(rel)], none: structuredClone(enrich.lyricsKnown[rel] ?? null) };
    },
    enrich_lyrics({ args }) {
      const answer = lookUpLyrics(args);
      if (!enrich.holdLyrics) return answer();
      return new Promise((resolve) => {
        enrich.answerLyrics = () => {
          enrich.answerLyrics = () => {};
          resolve(answer());
        };
      });
    },
    enrich_new({ args }) {
      enrich.news.push(structuredClone(args));
      if (enrich.newError) {
        const reason = enrich.newError;
        enrich.newError = "";
        throw reason;
      }
      const on = switches();
      if (!on.on || !on.new_downloads || args.libraryDir === fixtureRoot) return { songs: [], names_right: [], stopped: null };
      // Named as the song is now: the download has put its title right before this.
      const titled = (s) => s && { ...s, title: tracks.find((t) => t.rel === s.path)?.title ?? s.title, names: s.names ?? null };
      const songs = args.paths.map((p) => titled(enrich.newFinds[relOf(p)])).filter((s) => s && !takenBack.has(s.path));
      for (const s of songs) fresh.set(s.path, structuredClone(s));
      const names_right = args.paths.filter((p) => enrich.namesRight.includes(relOf(p)));
      return { songs: structuredClone(songs), names_right, stopped: enrich.stopped };
    },
  };
}
