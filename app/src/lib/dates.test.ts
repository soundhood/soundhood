// The dates of songs (dates.ts) and the sorts that go by them (tracks.ts): the order, its ties, songs
// without a date, and days that are right in any time zone and around a clock change.
// @ts-expect-error vitest is installed in tools/, not in app/: tools/ runs this file.
import { afterEach, describe, expect, it } from "vitest";
import { addedDay, compareDates, datesLine, releaseYear, sortNote, withDates } from "./dates";
import { SORT_MODES, sortTracks, type SortMode } from "./tracks";
import type { Track } from "./types";
import { SORT_OPTIONS } from "../features/library/trackInfo";

// The test runs in Node; app/ has no Node types.
declare const process: { env: Record<string, string | undefined> };

const song = (title: string, added_at?: number, year?: number | null): Track => ({
  path: `C:/Music/${title}.m4a`,
  name: `${title}.m4a`,
  playlist: "(root)",
  title,
  artist: "Anouk Lirr",
  duration_secs: 3,
  ...(added_at === undefined ? {} : { added_at }),
  ...(year === undefined ? {} : { year }),
});
const at = (iso: string) => Date.parse(iso) / 1000;
const titles = (list: Track[], mode: SortMode) => sortTracks(list, mode).map((t) => t.title);

const zone = process.env.TZ;
afterEach(() => {
  if (zone === undefined) delete process.env.TZ;
  else process.env.TZ = zone;
});

describe("sorts by date", () => {
  const list = [
    song("B", at("2025-05-01T12:00:00Z"), 2019),
    song("A", at("2025-05-01T12:00:00Z"), 2021),
    song("C", at("2026-02-03T12:00:00Z"), 2019),
    song("D", at("2024-07-09T12:00:00Z"), null),
  ];

  it("by the date added, the same date by title", () => {
    expect(titles(list, "Newest added")).toEqual(["C", "A", "B", "D"]);
    expect(titles(list, "Oldest added")).toEqual(["D", "A", "B", "C"]);
  });

  it("by the year released, the same year by the date added; a song without a year by the year it was added", () => {
    expect(releaseYear(list[3])).toBe(2024);
    expect(titles(list, "Newest release")).toEqual(["D", "A", "C", "B"]);
    expect(titles(list, "Oldest release")).toEqual(["B", "C", "A", "D"]);
  });

  it("the same year and date by title", () => {
    const same = ["Z", "m", "A"].map((t) => song(t, 1_700_000_000, 2020));
    expect(titles(same, "Newest release")).toEqual(["A", "m", "Z"]);
    expect(titles(same, "Oldest release")).toEqual(["A", "m", "Z"]);
  });

  it("a song nothing is known of comes last either way", () => {
    const odd = [song("No date"), song("Zero", 0), ...list];
    for (const mode of ["Newest added", "Oldest added", "Newest release", "Oldest release"] as const) {
      expect(titles(odd, mode).slice(-2)).toEqual(["No date", "Zero"]);
    }
    expect(compareDates(0, 0, true)).toBe(0);
  });

  it("never changes the list it is given, and Natural order is the list itself", () => {
    const before = [...list];
    sortTracks(list, "Newest added");
    expect(list).toEqual(before);
    expect(sortTracks(list, "Natural order")).toBe(list);
  });

  it("the orders are offered in plain words after the older ones, whose stored values stay", () => {
    expect(SORT_OPTIONS.map((o) => o.label)).toEqual([
      "Natural order",
      "Title A to Z",
      "Title Z to A",
      "Artist A to Z",
      "Longest first",
      "Shortest first",
      "Newest added",
      "Oldest added",
      "Newest release",
      "Oldest release",
    ]);
    expect(SORT_MODES[0]).toBe("Natural order");
    expect(SORT_MODES[1]).toBe("Title A\u2192Z");
  });
});

describe("what a row shows", () => {
  it("the date its list is sorted by, and nothing in the other orders", () => {
    process.env.TZ = "UTC";
    const t = song("A", at("2026-11-03T09:00:00Z"), 2019);
    expect(sortNote(t, "Newest added")).toBe("3 Nov 2026");
    expect(sortNote(t, "Oldest added")).toBe("3 Nov 2026");
    expect(sortNote(t, "Newest release")).toBe("2019");
    expect(sortNote({ ...t, year: null }, "Oldest release")).toBe("Added 2026");
    expect(sortNote(song("B"), "Newest release")).toBe("");
    expect(sortNote(song("B"), "Newest added")).toBe("");
    for (const mode of ["Natural order", "Title A\u2192Z", "Artist A\u2192Z", "Longest first"] as const) expect(sortNote(t, mode)).toBe("");
  });

  it("one line with both, or what is known", () => {
    process.env.TZ = "UTC";
    const t = song("A", at("2026-11-03T09:00:00Z"), 2019);
    expect(datesLine(t)).toBe("Released 2019, added 3 Nov 2026");
    expect(datesLine({ ...t, year: null })).toBe("Added 3 Nov 2026");
    expect(datesLine(song("B", undefined, 1974))).toBe("Released 1974");
    expect(datesLine(song("B"))).toBe("");
  });
});

describe("time zones and clock changes", () => {
  const newYear = song("New year", at("2025-12-31T23:30:00Z"), null);

  it("the day and the year are the local ones", () => {
    process.env.TZ = "Europe/Madrid";
    expect(addedDay(newYear)).toBe("1 Jan 2026");
    expect(sortNote(newYear, "Newest release")).toBe("Added 2026");
    process.env.TZ = "UTC";
    expect(addedDay(newYear)).toBe("31 Dec 2025");
    expect(sortNote(newYear, "Newest release")).toBe("Added 2025");
    process.env.TZ = "America/Los_Angeles";
    expect(addedDay(newYear)).toBe("31 Dec 2025");
    process.env.TZ = "Pacific/Auckland";
    expect(addedDay(newYear)).toBe("1 Jan 2026");
  });

  it("midnight on either side of a clock change stays on its day", () => {
    process.env.TZ = "Europe/Madrid";
    // Spring forward on 30 Mar 2025 (the day has 23 hours), back on 26 Oct 2025 (25 hours).
    expect(addedDay(song("a", at("2025-03-29T22:59:59Z")))).toBe("29 Mar 2025");
    expect(addedDay(song("a", at("2025-03-29T23:00:00Z")))).toBe("30 Mar 2025");
    expect(addedDay(song("a", at("2025-03-30T01:00:00Z")))).toBe("30 Mar 2025");
    expect(addedDay(song("a", at("2025-03-30T21:59:59Z")))).toBe("30 Mar 2025");
    expect(addedDay(song("a", at("2025-03-30T22:00:00Z")))).toBe("31 Mar 2025");
    expect(addedDay(song("a", at("2025-10-25T22:00:00Z")))).toBe("26 Oct 2025");
    expect(addedDay(song("a", at("2025-10-26T01:00:00Z")))).toBe("26 Oct 2025");
    expect(addedDay(song("a", at("2025-10-26T22:59:59Z")))).toBe("26 Oct 2025");
    expect(addedDay(song("a", at("2025-10-26T23:00:00Z")))).toBe("27 Oct 2025");
  });

  it("the order by date added is the same in every zone, through the hour that comes twice", () => {
    const twice = [song("second 2:30", at("2025-10-26T01:30:00Z")), song("first 2:30", at("2025-10-26T00:30:00Z"))];
    for (const tz of ["UTC", "Europe/Madrid", "America/Los_Angeles", "Pacific/Auckland"]) {
      process.env.TZ = tz;
      expect(titles(twice, "Oldest added")).toEqual(["first 2:30", "second 2:30"]);
    }
  });
});

describe("dates that arrive later", () => {
  const list = [song("A", 1_700_000_000, null), song("B", 1_700_000_001, 2020)];

  it("only the dates are taken over, and a song that has them already keeps its object", () => {
    const found = [{ ...list[0], title: "An older title", year: 2015 }, { ...list[1] }, song("Deleted meanwhile", 1, 1999)];
    const out = withDates(list, found);
    expect(out.map((t) => [t.title, t.year])).toEqual([["A", 2015], ["B", 2020]]);
    expect(out[1]).toBe(list[1]);
  });

  it("nothing new: the same list, so nothing is drawn again", () => {
    expect(withDates(list, [{ ...list[0] }, { ...list[1] }])).toBe(list);
    expect(withDates(list, [])).toBe(list);
    const plain = [song("C")];
    expect(withDates(plain, [{ ...plain[0], year: null }])).toBe(plain);
  });
});
