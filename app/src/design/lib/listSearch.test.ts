// What the search field of an open list finds (listSearch.ts).
// @ts-expect-error vitest is installed in tools/, not in app/: tools/ runs this file.
import { describe, expect, it } from "vitest";
import { foundIn } from "./listSearch";

const LABELS = ["Rock", "Hip-Hop", "Soul & R&B", "Drum & Bass and Dubstep", "Dub", "Film & Game Music", "M\u00fasica Popular", "No genre yet"];
const found = (text: string) => foundIn(LABELS, text).map((i) => LABELS[i]);

describe("the search field of an open list", () => {
  it("shows every entry while nothing is typed", () => {
    expect(found("")).toEqual(LABELS);
    expect(found("   ")).toEqual(LABELS);
  });

  it("finds a part of a name, whatever the case, the accents, the spaces and the hyphens", () => {
    expect(found("ro")).toEqual(["Rock"]);
    expect(found("DUB")).toEqual(["Drum & Bass and Dubstep", "Dub"]);
    for (const t of ["hip hop", "hiphop", "Hip-Hop", "hop hip"]) expect(found(t), t).toEqual(["Hip-Hop"]);
    expect(found("musica")).toEqual(["M\u00fasica Popular"]);
    expect(found("mu\u0301sica")).toEqual(["M\u00fasica Popular"]);
  });

  it("needs every word, in any order, and takes \"and\" for \"&\"", () => {
    expect(found("film music")).toEqual(["Film & Game Music"]);
    expect(found("music game")).toEqual(["Film & Game Music"]);
    expect(found("drum and bass")).toEqual(["Drum & Bass and Dubstep"]);
    expect(found("drum & bass")).toEqual(["Drum & Bass and Dubstep"]);
    expect(found("r&b")).toEqual(["Soul & R&B"]);
    expect(found("film rock")).toEqual([]);
  });

  it("finds an entry by the start of another name of it", () => {
    const OTHERS: Record<string, string[]> = { "Hip-Hop": ["Rap"], "Drum & Bass and Dubstep": ["DnB", "D&B"], Rock: ["Hard Rock", "New Wave"] };
    const by = (text: string) => foundIn(LABELS, text, (i) => OTHERS[LABELS[i]]).map((i) => LABELS[i]);
    expect(by("rap")).toEqual(["Hip-Hop"]);
    for (const t of ["dnb", "d&b", "D&B"]) expect(by(t), t).toEqual(["Drum & Bass and Dubstep"]);
    for (const t of ["new w", "newwave", "hard rock"]) expect(by(t), t).toEqual(["Rock"]);
    // Not a part in the middle, nor one word of several.
    for (const t of ["wave", "ard rock", "rap rock"]) expect(by(t), t).toEqual([]);
    expect(by("")).toEqual(LABELS);
  });

  it("finds nothing for what no name holds", () => {
    for (const t of ["zzz", "?", "..."]) expect(found(t), t).toEqual([]);
  });
});
