// What "Check Proton Drive" says: what a result means, its notes, its numbers and its text.
// @ts-expect-error vitest is installed in tools/, not in app/: tools/ runs this file.
import { describe, expect, it } from "vitest";
import {
  meaning,
  nameLine,
  notes,
  problems,
  resultText,
  seconds,
  sections,
  stageNumbers,
  stageText,
  stateText,
  type CheckOutcome,
  type CheckReport,
  type Group,
} from "./checkWords";

const none: Group = { count: 0, names: [] };
const group = (count: number, ...names: string[]): Group => ({ count, names });
const kind = (both = 0, onlyProton = none, onlyPhone = none, otherSize = none) => ({ both, otherSize, onlyProton, onlyPhone });

function report(over: Partial<CheckReport> = {}): CheckReport {
  return {
    listed: 2400,
    partial: false,
    badLines: 0,
    unusable: none,
    phoneUnread: 0,
    songs: kind(2319, group(73, "new.m4a"), group(12, "mine.m4a"), group(327, "size.m4a")),
    lyrics: kind(10),
    playlists: kind(7),
    notComparable: 0,
    noSha1: none,
    noSize: none,
    emptyProton: none,
    emptyPhone: none,
    twiceProton: none,
    twicePhone: none,
    clashes: none,
    folders: { tested: 3, found: 3, missing: none },
    hashed: { total: 1992, same: 1990, different: group(2, "a.m4a", "b.m4a"), unread: none, changed: none, stopped: false },
    listMs: 130_000,
    hashMs: 64_000,
    ...over,
  };
}
const outcome = (over: Partial<CheckReport> = {}, state = ""): CheckOutcome => ({ state, report: report(over), listMs: 130_000, log: [] });
const NOT_THERE: CheckOutcome = { state: "notfound", report: null, listMs: 12_400, log: [] };

const SEES = "Soundhood can see your files on Proton Drive.";
const PART = "Soundhood can see only part of your files on Proton Drive.";
const BLIND = "Soundhood cannot see the files your PC put on Proton Drive.";

describe("what a result means", () => {
  it("a whole list whose folders are found again", () => {
    expect(meaning(outcome())).toBe(SEES);
    expect(notes(outcome())).toEqual([]);
  });

  it("no folder, no songs, or no folder found by its name", () => {
    expect(meaning(NOT_THERE)).toBe(BLIND);
    expect(notes(NOT_THERE)).toEqual(["The Music folder was not found on Proton Drive."]);
    const empty = outcome({ listed: 0, songs: kind(0, none, group(12, "x.m4a")), folders: { tested: 0, found: 0, missing: none } });
    expect(meaning(empty)).toBe(BLIND);
    expect(notes(empty)).toEqual(["The Music folder on Proton Drive is empty for Soundhood."]);
    const lost = outcome({ folders: { tested: 3, found: 0, missing: group(3, "A", "B", "C") } });
    expect(meaning(lost)).toBe(BLIND);
    expect(notes(lost)).toEqual(["3 of 3 folders were not found by name, although the list shows them."]);
  });

  it("some folders missing, or a list that is not whole, is only part", () => {
    const one = outcome({ folders: { tested: 3, found: 2, missing: group(1, "A") } });
    expect(meaning(one)).toBe(PART);
    expect(notes(one)).toEqual(["1 of 3 folders was not found by name, although the list shows it."]);
    expect(meaning(outcome({ partial: true }, "busy"))).toBe(PART);
    const cut = "The list is not whole. The numbers are too low, and what is only on this phone is not known.";
    expect(notes(outcome({ partial: true }, "busy"))).toEqual([`${cut} Proton Drive is busy. Try again later.`]);
    // Why one folder cannot be read is not something the user can do anything about.
    expect(notes(outcome({ partial: true }, "changed"))).toEqual([cut]);
  });

  it("a list that is not whole says nothing about what is only on this phone", () => {
    const phone = group(2, "here.m4a", "there.m4a");
    const both = kind(1, group(4, "d.m4a"), phone);
    const o = outcome({ partial: true, badLines: 1, songs: both, lyrics: both, playlists: both }, "busy");
    const text = resultText(o, "now");
    expect(text).not.toMatch(/only on this phone: |here\.m4a/i);
    expect(text).toContain("Songs only on Proton Drive: 4\nd.m4a and 3 more\n");
    expect(sections(o)[0].rows.map(([label]) => label)).toEqual(["On both", "Of these with another size", "Only on Proton Drive"]);
    // The line it was cut off in is no news then.
    expect(notes(o)).toHaveLength(1);
  });

  it("lines that could not be read, and names Soundhood cannot use", () => {
    expect(meaning(outcome({ badLines: 1 }))).toBe(PART);
    expect(notes(outcome({ badLines: 1 }))).toEqual(["1 line of the list could not be read, so up to 1 file is missing from the numbers."]);
    expect(notes(outcome({ badLines: 100 }))).toEqual(["100 lines of the list could not be read, so up to 100 files are missing from the numbers."]);
    const odd = (n: number) => outcome({ unusable: group(n, "AC\\DC.m4a") });
    expect(meaning(odd(1))).toBe(SEES);
    expect(notes(odd(1))).toEqual(["1 file on Proton Drive has a name that Soundhood cannot use. It is not in the other numbers."]);
    expect(notes(odd(2))).toEqual(["2 files on Proton Drive have names that Soundhood cannot use. They are not in the other numbers."]);
    expect(problems(odd(2))).toContainEqual({ title: "Names on Proton Drive that Soundhood cannot use", count: 2, names: ["AC\\DC.m4a"] });
  });

  it("a test of folders that ended early, and a stop", () => {
    const early = outcome({ folders: { tested: 1, found: 1, missing: none } }, "offline");
    expect(meaning(early)).toBe(SEES);
    expect(notes(early)).toEqual(["Not every folder was looked for by its name. No Wi-Fi or no internet."]);
    const r = report();
    expect(notes(outcome({ hashed: { ...r.hashed, stopped: true } }))).toEqual(["You stopped it before every song was compared."]);
  });
});

describe("the numbers", () => {
  it("in the order they are shown", () => {
    const s = sections(outcome({ notComparable: 4, badLines: 1 }));
    expect(s.map((x) => x.title)).toEqual(["Songs", "Songs with the same size", "Lyrics", "Playlists", "The list", "Time"]);
    expect(s[0].rows).toEqual([
      ["On both", "2319"],
      ["Of these with another size", "327"],
      ["Only on Proton Drive", "73"],
      ["Only on this phone", "12"],
    ]);
    expect(s[1].rows).toEqual([
      ["Compared", "1992 of 1992"],
      ["The same", "1990"],
      ["Different inside", "2"],
      ["Not compared: no fingerprint on Proton Drive", "4"],
    ]);
    expect(s[4].rows).toEqual([
      ["Files on it", "2400"],
      ["Folders found by name", "3 of 3"],
      ["Lines that could not be read", "1"],
    ]);
    expect(s[5].rows).toEqual([
      ["Reading the list", "2 min 10 s"],
      ["Comparing the songs", "1 min 4 s"],
    ]);
    expect(sections(NOT_THERE)).toEqual([{ title: "Time", rows: [["Reading the list", "12 s"]] }]);
    const untested = outcome({ folders: { tested: 0, found: 0, missing: none } });
    expect(sections(untested)[4].rows[1]).toEqual(["Folders found by name", "None looked for"]);
  });

  it("only groups that hold anything get a closer look", () => {
    expect(problems(outcome()).map((p) => p.title)).toEqual([
      "Songs that are different inside",
      "Songs with another size",
      "Songs only on Proton Drive",
      "Songs only on this phone",
    ]);
    expect(problems(NOT_THERE)).toEqual([]);
    expect(nameLine(group(7, "a.m4a", "b.m4a"))).toBe("a.m4a, b.m4a and 5 more");
    expect(nameLine(group(2, "a.m4a", "b.m4a"))).toBe("a.m4a, b.m4a");
  });

  it("times in plain words", () => {
    expect([400, 12_400, 59_400, 60_000, 605_000].map(seconds)).toEqual(["0 s", "12 s", "59 s", "1 min 0 s", "10 min 5 s"]);
  });
});

describe("words", () => {
  it("the copied result holds the same numbers and names", () => {
    const text = resultText(outcome(), "12/2/2026, 2:05:00 PM");
    expect(text.startsWith(`Check Proton Drive, 12/2/2026, 2:05:00 PM\n${SEES}\n\nSongs\nOn both: 2319\n`)).toBe(true);
    expect(text).toContain("Songs only on Proton Drive: 73\nnew.m4a and 72 more\n");
    expect(text).not.toMatch(/undefined|null|NaN/);
    expect(resultText(NOT_THERE, "now")).toBe(`Check Proton Drive, now\n${BLIND}\nThe Music folder was not found on Proton Drive.\n\nTime\nReading the list: 12 s\n`);
  });

  it("every state is a sentence, and one that is not known is a change at Proton", () => {
    for (const s of ["login", "check", "busy", "offline", "changed", "engine", "notfound", "silent", "taken", "phone"]) {
      expect(stateText(s)).toMatch(/^[A-Z].*\.$/);
    }
    expect(stateText("something new")).toBe(stateText("changed"));
  });

  it("how far it is", () => {
    const at = (stage: "list" | "phone" | "folders" | "songs", done = 0, total = 0) => ({ stage, done, total });
    const line = (p: ReturnType<typeof at>, ms = 0) => stageText(p) + stageNumbers(p, ms);
    expect(line(at("list"), 65_000)).toBe("Reading the list on Proton Drive, 1 min 5 s");
    expect(line(at("phone"))).toBe("Looking through this phone");
    expect(line(at("folders", 1, 3))).toBe("Looking for a few folders by name");
    expect(line(at("songs", 120, 1992))).toBe("Comparing 120 of 1992");
  });
});
