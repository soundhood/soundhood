// New songs whose artist may be wrong: which of them a lookup settled, and the message and the log line of the rest.
// @ts-expect-error vitest is installed in tools/, not in app/: tools/ runs this file.
import { describe, expect, it } from "vitest";
import { libraryKey } from "../../coreIpc";
import type { FoundSong } from "./enrichWords";
import { leftUnsure, newlyUnsure, stillUnsure, unsureLine, unsureText, type UnsureSong } from "./unsureWords";

const LIB = "C:/Music";
const unsure = (title: string, more: Partial<UnsureSong> = {}): UnsureSong => ({
  path: `Downloads/Salt Harbour - ${title}.m4a`,
  old_title: `Salt Harbour - ${title}`,
  old_artist: "Some Uploads",
  title,
  artist: "Salt Harbour",
  reason: "The title names another artist.",
  ...more,
});
const found = (s: UnsureSong, sure: boolean): FoundSong => ({
  path: s.path,
  title: s.old_title,
  artist: s.old_artist,
  names: { title: s.title, artist: s.artist, sure, why: "" },
  year: null,
  album: null,
  genre: null,
  lyrics: null,
});

describe("what a lookup leaves to the user", () => {
  const [glass, moss, fern] = [unsure("Glass"), unsure("Moss"), unsure("Fern")];

  it("not the songs it has the right names of, nor those that are right as they are, named by path in either form", () => {
    const answer = { songs: [found(glass, true)], names_right: ["C:\\Music\\Downloads\\Salt Harbour - Moss.m4a"] };
    expect(leftUnsure(LIB, [glass, moss, fern], answer, true)).toEqual([fern]);
    expect(leftUnsure(LIB, [glass, moss, fern], { ...answer, names_right: [moss.path] }, true)).toEqual([fern]);
  });

  it("a song found without its names or not for sure, and every found one when nothing will be written", () => {
    const answer = { songs: [{ ...found(glass, true), names: null }, found(moss, false), found(fern, true)], names_right: [] };
    expect(leftUnsure(LIB, [glass, moss, fern], answer, true)).toEqual([glass, moss]);
    expect(leftUnsure(LIB, [glass, moss, fern], answer, false)).toEqual([glass, moss, fern]);
    expect(leftUnsure(LIB, [], answer, true)).toEqual([]);
  });
});

describe("songs that are open", () => {
  it("not when they got another artist meanwhile, the offered one or one the user typed, nor when they are gone", () => {
    const glass = unsure("Glass");
    expect(["Some Uploads", "Salt Harbour", "Nell Ode", "", undefined].map((now) => stillUnsure(glass, now))).toEqual([true, false, false, false, false]);
    expect(stillUnsure(unsure("Glass", { old_artist: "" }), "")).toBe(true);
  });

  it("a later try hands on only what the tries before it have not", () => {
    const [glass, moss] = [unsure("Glass"), unsure("Moss")];
    const known = new Set([libraryKey(LIB, glass.path)]);
    expect(newlyUnsure(LIB, [glass, moss], known)).toEqual([moss]);
    expect(newlyUnsure(LIB, [glass, moss], new Set())).toEqual([glass, moss]);
  });
});

describe("what is said", () => {
  it("one song as it is; several as a number", () => {
    expect(unsureText([unsure("Glass")])).toBe('The artist of "Salt Harbour - Glass" may be wrong: Some Uploads');
    expect(unsureText([unsure("Glass", { old_artist: "" })])).toBe('The artist of "Salt Harbour - Glass" is missing');
    expect(unsureText([unsure("Glass", { old_title: "", path: "Downloads/a file.m4a" })])).toContain('"a file"');
    expect(unsureText([unsure("Glass"), unsure("Moss")])).toBe("2 new songs may have the wrong artist");
  });

  it("the log has what it may be, and why that is not certain", () => {
    expect(unsureLine(unsure("Glass"))).toBe("To check: Salt Harbour - Glass by Some Uploads, perhaps Glass by Salt Harbour. The title names another artist.");
  });
});
