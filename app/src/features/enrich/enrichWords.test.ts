// "Enrich songs" in words: how many songs a choice asks about and how long that takes, the groups and their
// ticks, the report of a run, also one made of two parts (the song that was playing is written last).
// @ts-expect-error vitest is installed in tools/, not in app/: tools/ runs this file.
import { describe, expect, it } from "vitest";
import { changeOf } from "../../coreIpc";
import {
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
  resultNotes,
  songName,
  songsToAsk,
  tickedAtFirst,
  type EnrichReport,
  type Found,
  type FoundSong,
  type YearWas,
} from "./enrichWords";

const lacking = [
  { year: true, album: true, lyrics: true, songs: 100 },
  { year: false, album: true, lyrics: true, songs: 30 },
  { year: false, album: false, lyrics: false, songs: 5 },
];
const on = { on: true, musicbrainz: true, lrclib: true, new_downloads: false };
const all = { years: true, albums: true, lyrics: true, recheck: false };

const song = (path: string, parts: Partial<FoundSong>): FoundSong => ({ path, title: "Song", artist: "Band", year: null, album: null, lyrics: null, ...parts });
const found = (songs: FoundSong[], more: Partial<Found> = {}): Found => ({
  songs,
  stopped: null,
  notes: [],
  total: 10,
  complete: 0,
  not_reached: 0,
  left: [],
  restored: false,
  years: true,
  albums: true,
  lyrics: true,
  recheck: false,
  ...more,
});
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
    expect(picksOf(groups, new Set(["check:a/One.m4a"]))).toEqual([{ path: "a/One.m4a", year: true, album: false, lyrics: false }]);
  });
});

describe("a run that was stopped", () => {
  it("names the songs it did not get to", () => {
    const picks = ["a.mp3", "b.mp3", "c.mp3", "d.mp3"].map((path) => ({ path, year: true, album: false, lyrics: false }));
    const r = report({
      stopped: true,
      enriched: [{ path: "a.mp3", year: 1998, album: null, lyrics: null }],
      skipped: [{ path: "b.mp3", reason: "read-only file" }],
      failed: [{ path: "c.mp3", error: "gone" }],
    });
    expect(notReached(r, picks)).toEqual(["d.mp3"]);
  });
});

describe("what a lookup asks", () => {
  it("counts the songs that lack something, and those each service is asked about", () => {
    expect(lackCounts(lacking)).toEqual({ years: 100, albums: 130, lyrics: 130 });
    expect(songsToAsk(lacking, all, on)).toEqual({ musicbrainz: 130, lrclib: 130 });
    expect(songsToAsk(lacking, { ...all, albums: false }, on)).toEqual({ musicbrainz: 100, lrclib: 130 });
    expect(songsToAsk(lacking, { ...all, recheck: true }, on)).toEqual({ musicbrainz: 135, lrclib: 130 });
    expect(songsToAsk(lacking, { years: false, albums: false, lyrics: true, recheck: true }, on)).toEqual({ musicbrainz: 0, lrclib: 130 });
    expect(songsToAsk(lacking, all, { ...on, musicbrainz: false })).toEqual({ musicbrainz: 0, lrclib: 130 });
  });

  it("says about how long", () => {
    expect(estimate({ musicbrainz: 5, lrclib: 5 })).toBe("Less than a minute");
    expect(estimate({ musicbrainz: 30, lrclib: 0 })).toBe("About 1 minute");
    expect(estimate({ musicbrainz: 300, lrclib: 400 })).toBe("About 20 minutes");
    expect(estimate({ musicbrainz: 2400, lrclib: 2400 })).toBe("About 2 hours");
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
      { path: "a/One.mp3", year: true, album: true, lyrics: false },
      { path: "a/Two.mp3", year: true, album: false, lyrics: false },
    ]);
    ticked.add("check:a/One.mp3");
    ticked.delete("sure:a/One.mp3");
    ticked.delete("sure:a/Two.mp3");
    expect(picksOf(groups, ticked)).toEqual([{ path: "a/One.mp3", year: false, album: false, lyrics: true }]);
    expect(picksOf(groups, new Set())).toEqual([]);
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
    const note = { dir: "", years: 3, albums: 1, lyrics: 2, stopped: null, error: null };
    expect(endedText(note)).toBe("Lookup done: found 3 years, 1 album and lyrics for 2 songs");
    expect(endedText({ ...note, years: 0, albums: 0, lyrics: 0 })).toBe("Lookup done: found nothing new");
    expect(endedText({ ...note, stopped: { code: "cancelled", text: "Stopped." } })).toBe("Lookup stopped: found 3 years, 1 album and lyrics for 2 songs");
    expect(endedText({ ...note, stopped: { code: "offline", text: "No internet connection." } })).toBe(
      "Lookup ended early: found 3 years, 1 album and lyrics for 2 songs. No internet connection.",
    );
    expect(endedText({ ...note, error: "Music folder not found" })).toBe("The lookup could not be done: Music folder not found");
    expect(countsLine({ years: 1, albums: 0, lyrics: 0 })).toBe("1 year");
  });
});

describe("the report", () => {
  const one = { path: "a/One.mp3", year: 1998, album: "X", lyrics: "One.lrc" };
  const two = { path: "a/Two.mp3", year: null, album: null, lyrics: "Two.lrc" };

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
      ["done", "One", "Added: year 1998, album X, lyrics"],
      ["done", "Two", "Added: lyrics"],
      ["skipped", "Three", "file in use"],
      ["failed", "Four", "it broke"],
    ]);
    expect(out.reasons).toEqual(["Added 1 year, 1 album and lyrics for 2 songs", "1 skipped: file in use", "1 failed: it broke"]);
    expect(out.changes).toEqual([changeOf(r)]);
    expect(isEnrichment(out.changes[0].label)).toBe(true);
    expect(isEnrichment("Edited tags of Enriched.mp3")).toBe(false);
    expect(enrichOutcome(report({ skipped: r.skipped })).title).toBe("No song was enriched");
    expect(enrichOutcome({ ...r, stopped: true }).title).toBe("Enriched 2 songs, then stopped");
    expect(newSongsText([two])).toBe("Added to Two: lyrics");
    expect(newSongsText([one, two])).toBe("Enriched 2 songs: 1 year, 1 album and lyrics for 2 songs");
  });

  it("takes the song that was playing, written last, into the first part", () => {
    const playing = { path: "a/One.mp3", reason: "playing now" };
    const first = report({ applied: [applied(two.path), applied(one.path)], enriched: [two, { ...one, year: null, album: null }], skipped: [playing] });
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
