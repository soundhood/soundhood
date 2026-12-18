// "Enrich songs" in words: how many songs a choice asks about and how long that takes, the groups and their
// ticks, the report of a run, also one made of two parts (the song that was playing is written last).
// @ts-expect-error vitest is installed in tools/, not in app/: tools/ runs this file.
import { describe, expect, it } from "vitest";
import { changeOf } from "../../coreIpc";
import {
  asking,
  cleanNewHelp,
  correctedLines,
  countsLine,
  endedText,
  enrichOutcome,
  estimate,
  groupsOf,
  isEnrichment,
  joinEnrich,
  lackCounts,
  leftArriving,
  leftPlaying,
  newSongsText,
  notReached,
  picksOf,
  renamed,
  resultNotes,
  songName,
  tickedAtFirst,
  type EnrichReport,
  type Found,
  type FoundSong,
  type GenreWas,
  type Lacking,
  type YearWas,
} from "./enrichWords";

const lacks = (songs: number, more: Partial<Lacking>): Lacking => ({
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
/** 135 songs on 3 albums. */
const lacking = [
  lacks(60, { year: true, album: true, genre: true, lyrics: true }),
  lacks(40, { year: true, album: true, genre: true, lyrics: true, place: 1 }),
  lacks(30, { album: true, lyrics: true, place: 1 }),
  lacks(5, { genre: true, place: 2 }),
];
const on = { on: true, musicbrainz: true, lrclib: true, new_downloads: false };
const all = { names: true, years: true, albums: true, genres: true, lyrics: true, recheck: false };
const nothing = { names: false, years: false, albums: false, genres: false, lyrics: false, recheck: false };

const song = (path: string, parts: Partial<FoundSong>): FoundSong => ({ path, title: "Song", artist: "Band", names: null, year: null, album: null, genre: null, lyrics: null, ...parts });
const found = (songs: FoundSong[], more: Partial<Found> = {}): Found => ({
  songs,
  stopped: null,
  notes: [],
  total: 10,
  complete: 0,
  not_reached: 0,
  left: [],
  restored: false,
  names: true,
  years: true,
  albums: true,
  genres: true,
  lyrics: true,
  recheck: false,
  ...more,
});
const genre = (g: string, was: GenreWas, had: string, sure: boolean) => ({ genre: g, was, had, sure, why: "The votes." });
const year = (y: number, was: YearWas, had: string, sure: boolean) => ({ year: y, was, had, sure, why: `Why ${y}.` });

const report = (more: Partial<EnrichReport>): EnrichReport => ({
  batch: "b1",
  applied: [],
  skipped: [],
  failed: [],
  aborted: false,
  enriched: [],
  total: 0,
  stopped: false,
  found: null,
  ...more,
});
const applied = (path: string) => ({ label: `Enriched ${path.slice(path.lastIndexOf("/") + 1)}`, path_before: path, path_after: path });

describe("the year of a download", () => {
  it("is proposed for a look, whatever the answer rests on, and never ticked", () => {
    const groups = groupsOf(found([song("a/One.m4a", { year: year(1998, "upload", "20190301", true) })]));
    expect(groups.map((g) => [g.id, g.rows[0].changes])).toEqual([["check", ["Year 1998 in place of 2019, the year it was put online"]]]);
    expect(tickedAtFirst(groups).size).toBe(0);
    expect(picksOf(groups, new Set(["check:a/One.m4a"]))).toEqual([{ path: "a/One.m4a", names: false, year: true, album: false, genre: false, lyrics: false }]);
  });
});

describe("a genre", () => {
  it("is ticked when it is certain, also in place of a word or a list that is none, and says what goes", () => {
    const keywords = "Some Band, Some Album, deep house mix, deep house, dj set, summer mix 2015";
    const groups = groupsOf(
      found([
        song("a/One.m4a", { genre: genre("Rock", "missing", "", true) }),
        song("a/Two.m4a", { genre: genre("Rock", "placeholder", "Music", true) }),
        song("a/Three.m4a", { genre: genre("House & Techno", "keywords", keywords, true) }),
        song("a/Four.m4a", { genre: genre("Jazz", "placeholder", "People & Blogs", false) }),
        song("a/Six.m4a", { genre: genre("Jazz", "unclear", "dj set", false) }),
        song("a/Five.m4a", { genre: genre("Jazz", "keywords", "Some Band, Some Album, dj set", false), year: year(1998, "missing", "", true) }),
      ]),
    );
    expect(groups.map((g) => [g.id, g.rows.flatMap((r) => r.changes)])).toEqual([
      [
        "sure",
        ["Genre Rock", "Genre Rock in place of Music", "Genre House & Techno in place of a list of keywords: Some Band, Some Album, deep house mix, deep house, dj set, summer mix 2015", "Year 1998"],
      ],
      ["check", ["Genre Jazz in place of People & Blogs", 'Genre Jazz in place of "dj set"', "Genre Jazz in place of a list of keywords: Some Band, Some Album, dj set"]],
    ]);
    expect(groups[0].rows[0].why).toBe("The votes.");
    const picks = picksOf(groups, tickedAtFirst(groups));
    expect(picks.map((p) => [p.path, p.genre, p.year])).toEqual([
      ["a/One.m4a", true, false],
      ["a/Two.m4a", true, false],
      ["a/Three.m4a", true, false],
      ["a/Five.m4a", false, true],
    ]);
  });
});

describe("a list of keywords", () => {
  it("is shown whole, however its texts are kept apart, so a real genre in it is seen before it goes", () => {
    const line = (had: string) => groupsOf(found([song("a/One.m4a", { genre: genre("Rock", "keywords", had, true) })]))[0].rows[0].changes[0];
    for (const apart of [", ", "; "]) {
      const list = Array.from({ length: 30 }, (_, i) => `keyword ${i}`).concat("Jazz").join(apart);
      expect(line(list)).toBe(`Genre Rock in place of a list of keywords: ${list}`);
    }
    // No real list is that long; one that is ends between two texts.
    expect(line("some keyword; ".repeat(200))).toMatch(/some keyword, \.\.\.$/);
  });
});

describe("a run that was stopped", () => {
  it("names the songs it did not get to", () => {
    const picks = ["a.mp3", "b.mp3", "c.mp3", "d.mp3"].map((path) => ({ path, names: false, year: true, album: false, genre: false, lyrics: false }));
    const r = report({
      stopped: true,
      enriched: [{ path: "a.mp3", names: null, year: 1998, album: null, genre: null, lyrics: null }],
      skipped: [{ path: "b.mp3", reason: "read-only file" }],
      failed: [{ path: "c.mp3", error: "gone" }],
    });
    expect(notReached(r, picks)).toEqual(["d.mp3"]);
  });
});

describe("what a lookup asks", () => {
  it("counts the songs that lack something, and the questions: one for each song, one more for each album", () => {
    expect(lackCounts(lacking)).toEqual({ names: 0, years: 100, albums: 130, genres: 105, lyrics: 130 });
    expect(asking(lacking, all, on)).toEqual({ songs: 135, musicbrainz: 135 + 3, lrclib: 130 });
    expect(asking(lacking, { ...all, genres: false }, on)).toEqual({ songs: 130, musicbrainz: 130 + 2, lrclib: 130 });
    expect(asking(lacking, { ...nothing, genres: true }, on)).toEqual({ songs: 105, musicbrainz: 105 + 3, lrclib: 0 });
    expect(asking(lacking, { ...nothing, years: true }, on)).toEqual({ songs: 100, musicbrainz: 100 + 2, lrclib: 0 });
    expect(asking(lacking, { ...nothing, years: true, recheck: true }, on)).toEqual({ songs: 135, musicbrainz: 135 + 3, lrclib: 0 });
    expect(asking(lacking, { ...nothing, lyrics: true, recheck: true }, on)).toEqual({ songs: 130, musicbrainz: 0, lrclib: 130 });
    expect(asking(lacking, all, { ...on, musicbrainz: false })).toEqual({ songs: 130, musicbrainz: 0, lrclib: 130 });
    expect(asking(lacking, nothing, on)).toEqual({ songs: 0, musicbrainz: 0, lrclib: 0 });
  });

  it("does not count what is kept from an earlier lookup", () => {
    // Years were looked up before there were genres: only the genres' search and the album are asked for.
    const years = [lacks(10, { year: true, genre: true, lyrics: true, kept_year: true, kept_lyrics: true, place: 4 })];
    expect(asking(years, all, on)).toEqual({ songs: 10, musicbrainz: 11, lrclib: 0 });
    expect(asking(years, { ...all, genres: false }, on)).toEqual({ songs: 10, musicbrainz: 0, lrclib: 0 });
    // The search is kept too: the album alone. Everything is kept: nothing at all.
    expect(asking([{ ...years[0], kept_search: true }], all, on)).toEqual({ songs: 10, musicbrainz: 1, lrclib: 0 });
    const known = { ...years[0], kept_search: true, kept_genre: true, place: null };
    expect(asking([known], all, on)).toEqual({ songs: 10, musicbrainz: 0, lrclib: 0 });
  });

  it("a song whose artist may be wrong takes three searches mostly, which find its year too; kept, none", () => {
    const wrong = [lacks(4, { names: true, year: true, kept_year: true, place: null }), lacks(2, { names: true, year: true, lyrics: true, place: 1 }), lacks(3, { year: true, place: 1 })];
    expect(lackCounts(wrong)).toMatchObject({ names: 6, years: 9 });
    expect(asking(wrong, all, on)).toEqual({ songs: 9, musicbrainz: 3 * 6 + 3 + 1, lrclib: 2 });
    expect(asking(wrong, { ...nothing, names: true }, on)).toEqual({ songs: 6, musicbrainz: 18, lrclib: 0 });
    expect(asking(wrong, { ...all, names: false }, on)).toEqual({ songs: 9, musicbrainz: 5 + 1, lrclib: 2 });
    expect(asking(wrong, { ...nothing, names: true }, { ...on, musicbrainz: false }).songs).toBe(0);
    const kept = wrong.map((l) => ({ ...l, kept_names: true }));
    expect(asking(kept, { ...nothing, names: true }, on)).toEqual({ songs: 6, musicbrainz: 0, lrclib: 0 });
    expect(asking(kept, all, on).musicbrainz).toBe(5 + 1);
  });

  it("says about how long", () => {
    const at = (musicbrainz: number, lrclib: number) => estimate({ songs: 1, musicbrainz, lrclib });
    expect(at(5, 5)).toBe("Less than a minute");
    expect(at(0, 0)).toBe("Less than a minute");
    expect(at(30, 0)).toBe("About 1 minute");
    expect(at(300, 400)).toBe("About 21 minutes");
    // 2,392 songs on 1,200 albums.
    expect(at(3592, 0)).toBe("About 2 hours");
    expect(at(3592, 2392)).toBe("About 3 hours");
  });
});

describe("the results", () => {
  const songs = [
    song("a/One.mp3", { year: year(1998, "missing", "", true), album: { album: "X", sure: true, why: "Why 1998." }, lyrics: { timed: true, sure: false, why: "The length is off." } }),
    song("a/Two.mp3", { year: year(2004, "not_real", "1900", true), title: "", artist: "" }),
    song("a/Three.mp3", { year: year(1987, "unclear", "long ago", true) }),
    song("a/Four.mp3", { year: year(1979, "differs", "2012", true) }),
  ];
  const groups = groupsOf(found(songs));

  it("stand in three groups, a song in as many as its parts belong to", () => {
    expect(groups.map((g) => [g.id, g.rows.map((r) => r.path)])).toEqual([
      ["sure", ["a/One.mp3", "a/Two.mp3"]],
      ["check", ["a/One.mp3", "a/Three.mp3"]],
      ["differs", ["a/Four.mp3"]],
    ]);
    const [one, two] = groups[0].rows;
    expect(one.changes).toEqual(["Year 1998", "Album: X"]);
    expect(one.why).toBe("Why 1998."); // the same sentence once
    expect(two.changes).toEqual(["Year 2004 in place of 1900, which cannot be right"]);
    expect(two.song).toBe("Two");
    expect(groups[1].rows[1].changes).toEqual(['Year 1987 in place of "long ago"']);
    expect(groups[2].rows[0].changes).toEqual(["Year: yours 2012, found 1979"]);
    expect(groupsOf(found([]))).toEqual([]);
    expect(songName({ path: "x/Song - Band.m4a", title: "", artist: "" })).toBe("Song - Band");
    expect(songName({ path: "x/y.m4a", title: "Song", artist: "" })).toBe("Song");
  });

  it("only what is sure is ticked to begin with; the ticks become one pick per song", () => {
    const ticked = tickedAtFirst(groups);
    expect([...ticked]).toEqual(["sure:a/One.mp3", "sure:a/Two.mp3"]);
    expect(picksOf(groups, ticked)).toEqual([
      { path: "a/One.mp3", names: false, year: true, album: true, genre: false, lyrics: false },
      { path: "a/Two.mp3", names: false, year: true, album: false, genre: false, lyrics: false },
    ]);
    ticked.add("check:a/One.mp3");
    ticked.delete("sure:a/One.mp3");
    ticked.delete("sure:a/Two.mp3");
    expect(picksOf(groups, ticked)).toEqual([{ path: "a/One.mp3", names: false, year: false, album: false, genre: false, lyrics: true }]);
    expect(picksOf(groups, new Set())).toEqual([]);
  });

  it("a title and artist come first, with why; with the other parts of the same group they are one row", () => {
    const names = (sure: boolean) => ({ title: "Glass", artist: "Salt Harbour", sure, why: "MusicBrainz has it by that artist." });
    const both = groupsOf(
      found([
        song("a/One.mp3", { names: names(true), year: year(1998, "missing", "", true) }),
        song("a/Two.mp3", { names: names(false), year: year(2004, "missing", "", true) }),
      ]),
    );
    expect(both.map((g) => [g.id, g.rows.map((r) => [r.path, r.changes])])).toEqual([
      ["sure", [["a/One.mp3", ['Title and artist: "Glass" by Salt Harbour', "Year 1998"]], ["a/Two.mp3", ["Year 2004"]]]],
      ["check", [["a/Two.mp3", ['Title and artist: "Glass" by Salt Harbour']]]],
    ]);
    expect(both[0].rows[0].song).toBe("Song - Band"); // as it is now
    expect(both[0].rows[0].why).toBe("MusicBrainz has it by that artist. Why 1998.");
    // The names of the second one stay unticked, and its year can be written all the same.
    expect(picksOf(both, tickedAtFirst(both)).map((p) => [p.path, p.names, p.year])).toEqual([["a/One.mp3", true, true], ["a/Two.mp3", false, true]]);
    expect(picksOf(both, new Set(["check:a/Two.mp3"]))).toEqual([{ path: "a/Two.mp3", names: true, year: false, album: false, genre: false, lyrics: false }]);
    expect(picksOf(both, new Set())).toEqual([]);
  });

  it("say what else there is to know", () => {
    expect(resultNotes(found(songs))).toEqual([]);
    expect(
      resultNotes(found(songs, { restored: true, stopped: { code: "offline", text: "No internet connection." }, notes: ["LRCLIB is busy."], not_reached: 1, left: [{ name: "file in use", files: 2, path: "x" }] })),
    ).toEqual([
      "From the lookup before the app was closed.",
      "No internet connection.",
      "LRCLIB is busy.",
      "1 song not looked up yet. You can go on at any time: what is known is not asked again.",
      "2 files not looked at: file in use",
    ]);
  });

  it("the notice at the end says what was found and why it ended early", () => {
    const note = { dir: "", names: 0, years: 3, albums: 1, genres: 0, lyrics: 2, stopped: null, error: null };
    expect(endedText(note)).toBe("Lookup done: found 3 years, 1 album and lyrics for 2 songs");
    expect(endedText({ ...note, years: 0, albums: 0, lyrics: 0 })).toBe("Lookup done: found nothing new");
    expect(endedText({ ...note, stopped: { code: "cancelled", text: "Stopped." } })).toBe("Lookup stopped: found 3 years, 1 album and lyrics for 2 songs");
    expect(endedText({ ...note, stopped: { code: "offline", text: "No internet connection." } })).toBe(
      "Lookup ended early: found 3 years, 1 album and lyrics for 2 songs. No internet connection.",
    );
    expect(endedText({ ...note, error: "Music folder not found" })).toBe("The lookup could not be done: Music folder not found");
    expect(countsLine({ names: 1, years: 2, albums: 0, genres: 0, lyrics: 0 })).toBe("1 artist and 2 years");
    expect(countsLine({ names: 2, years: 0, albums: 0, genres: 0, lyrics: 0 })).toBe("2 artists");
    expect(countsLine({ names: 0, years: 1, albums: 0, genres: 0, lyrics: 0 })).toBe("1 year");
    expect(countsLine({ names: 0, years: 0, albums: 0, genres: 1, lyrics: 0 })).toBe("1 genre");
    expect(countsLine({ names: 0, years: 2, albums: 3, genres: 9, lyrics: 1 })).toBe("2 years, 3 albums, 9 genres and lyrics for 1 song");
  });
});

describe("the report", () => {
  const one = { path: "a/One.mp3", names: null, year: 1998, album: "X", genre: "Rock", lyrics: "One.lrc" };
  const two = { path: "a/Two.mp3", names: null, year: null, album: null, genre: null, lyrics: "Two.lrc" };

  it("lists what each song got, what was left alone and why, and offers one undo", () => {
    const r = report({
      applied: [applied(one.path), applied(two.path)],
      enriched: [one, two],
      skipped: [{ path: "a/Three.mp3", reason: "file in use" }],
      failed: [{ path: "a/Four.mp3", error: "it broke" }],
    });
    const out = enrichOutcome(r);
    expect(out.title).toBe("Enriched 2 songs");
    expect(out.rows.map((x) => [x.status, x.after, x.note ?? x.reason])).toEqual([
      ["done", "One", "Added: year 1998, album X, genre Rock, lyrics"],
      ["done", "Two", "Added: lyrics"],
      ["skipped", "Three", "file in use"],
      ["failed", "Four", "it broke"],
    ]);
    expect(out.reasons).toEqual(["Added 1 year, 1 album, 1 genre and lyrics for 2 songs", "1 skipped: file in use", "1 failed: it broke"]);
    expect(out.changes).toEqual([changeOf(r)]);
    expect(isEnrichment(out.changes[0].label)).toBe(true);
    expect(isEnrichment("Edited tags of Enriched.mp3")).toBe(false);
    expect(enrichOutcome(report({ skipped: r.skipped })).title).toBe("No song was enriched");
    expect(enrichOutcome({ ...r, stopped: true }).title).toBe("Enriched 2 songs, then stopped");
    expect(newSongsText([two], new Map())).toBe("Added to Two: lyrics");
    expect(newSongsText([two], new Map([[two.path, "Second"]]))).toBe("Added to Second: lyrics");
    expect(newSongsText([one, two], new Map())).toBe("Enriched 2 songs: 1 year, 1 album, 1 genre and lyrics for 2 songs");
    expect(newSongsText([{ ...two, genre: "Dub", lyrics: null }], new Map())).toBe("Added to Two: genre Dub");
  });

  it("says first what was corrected, and the log what it was", () => {
    const fixed = { ...one, names: { title: "Glass", artist: "Salt Harbour" } };
    const only = { ...fixed, path: "a/Three.mp3", year: null, album: null, genre: null, lyrics: null };
    expect(newSongsText([fixed], new Map([[one.path, "Salt Harbour - Glass"]]))).toBe('Corrected to "Glass" by Salt Harbour, added year 1998, album X, genre Rock, lyrics');
    expect(newSongsText([only], new Map())).toBe('Corrected to "Glass" by Salt Harbour');
    expect(newSongsText([fixed, only, two], new Map())).toBe("Enriched 3 songs: corrected 2 artists, added 1 year, 1 album, 1 genre and lyrics for 2 songs");
    expect(newSongsText([only, only], new Map())).toBe("Enriched 2 songs: corrected 2 artists");
    const out = enrichOutcome(report({ applied: [applied(one.path), applied(two.path)], enriched: [fixed, two] }));
    expect(out.rows.map((r) => r.note)).toEqual(['Corrected to "Glass" by Salt Harbour, added year 1998, album X, genre Rock, lyrics', "Added: lyrics"]);
    expect(out.reasons).toEqual(["Corrected 1 artist", "Added 1 year, 1 album, 1 genre and lyrics for 2 songs"]);
    const was = new Map([[one.path, song(one.path, { title: "Salt Harbour - Glass", artist: "Some Uploads" })]]);
    expect(correctedLines([fixed, two], was)).toEqual(["[titles] Title: Salt Harbour - Glass is now Glass. Artist: Some Uploads is now Salt Harbour"]);
    expect(renamed([fixed, two])).toEqual([one.path]);
    expect(joinEnrich(report({ enriched: [two] }), report({ enriched: [{ ...fixed, path: two.path, lyrics: null }] })).enriched).toEqual([{ ...fixed, path: two.path, lyrics: "Two.lrc" }]);
  });

  it("takes the song that was playing, written last, into the first part", () => {
    const playing = { path: "a/One.mp3", reason: "playing now" };
    const first = report({ applied: [applied(two.path), applied(one.path)], enriched: [two, { ...one, year: null, album: null, genre: null }], skipped: [playing] });
    const second = report({ applied: [applied(one.path)], enriched: [{ ...one, lyrics: null }] });
    const whole = joinEnrich(first, second);
    expect(whole.skipped).toEqual([]);
    expect(whole.enriched).toEqual([two, one]);
    expect(whole.applied).toHaveLength(2);
    expect(leftPlaying(first)).toEqual(["a/One.mp3"]);
    // Nothing else was there to write: the second part is the change.
    const only = joinEnrich(report({ skipped: [playing] }), report({ ...second, batch: "b2" }));
    expect([only.batch, only.enriched.length, only.skipped.length]).toEqual(["b2", 1, 0]);
  });

  it("knows the songs that may work in a moment", () => {
    const r = report({ skipped: [{ path: "a", reason: "changed a few seconds ago, not changed; try again in a moment" }, { path: "b", reason: "file in use" }] });
    expect(leftArriving(r)).toEqual(["a"]);
  });
});

describe("the switch in the download sheet", () => {
  it("says what it does, and while something it needs is off, what turning it on turns on and sends", () => {
    const does = "Puts a wrong title and artist right and adds year, album, genre and lyrics, when the answer is certain.";
    expect(cleanNewHelp(on)).toBe(`${does} For every download; also in Settings.`);
    expect(cleanNewHelp({ ...on, new_downloads: false, musicbrainz: false })).toBe(`${does} Turning it on turns MusicBrainz on.`);
    expect(cleanNewHelp({ ...on, on: false })).toBe(
      `${does} This turns Online lookups on: title, artist, album and length go to musicbrainz.org and lrclib.net, which also see your internet address.`,
    );
    expect(cleanNewHelp({ ...on, on: false, lrclib: false })).toContain("go to musicbrainz.org, which also sees your internet address.");
  });

  it("on without MusicBrainz, says what it does not do", () => {
    const now = { ...on, new_downloads: true, musicbrainz: false };
    expect(cleanNewHelp(now)).toBe("MusicBrainz is off in Settings, so only lyrics are looked up. Titles and artists are not checked.");
    expect(cleanNewHelp({ ...now, lrclib: false })).toBe("MusicBrainz and LRCLIB are off in Settings, so nothing is looked up.");
  });
});
