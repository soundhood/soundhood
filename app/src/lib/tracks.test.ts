// The artists in a tag (tracks.ts): the names, and what stands between them.
// @ts-expect-error vitest is installed in tools/, not in app/: tools/ runs this file.
import { describe, expect, it } from "vitest";
import { UNTAGGED, artistParts, splitArtists } from "./tracks";

describe("the artists a tag names", () => {
  const tags = ["Sola Brakke", "Sola Brakke, Teodor Fenn", "Mira Velloux feat. Orrin Tal", "A ft B/C; D", "Earth & Sons", " A , ", "Defeat. Feature", ", A", ","];

  it("come with what stands between them, so the tag reads as written", () => {
    expect(artistParts("Mira Velloux feat. Orrin Tal, Anouk Lirr")).toEqual([
      { before: "", name: "Mira Velloux" },
      { before: " feat. ", name: "Orrin Tal" },
      { before: ", ", name: "Anouk Lirr" },
    ]);
    for (const tag of tags.slice(0, 5)) expect(artistParts(tag).map((p) => p.before + p.name).join("")).toBe(tag);
  });

  it("are the names the Artists screen has, none of them empty", () => {
    for (const tag of tags) expect(splitArtists(tag)).toEqual(artistParts(tag).map((p) => p.name));
    expect(splitArtists(" A , ")).toEqual(["A"]);
    expect(splitArtists(", A")).toEqual(["A"]);
    expect(splitArtists("Defeat. Feature")).toEqual(["Defeat. Feature"]);
    expect(splitArtists("")).toEqual([UNTAGGED]);
    expect(artistParts("")).toEqual([]);
  });
});
