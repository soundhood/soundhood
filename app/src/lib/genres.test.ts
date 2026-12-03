// The genres the lists filter by (genres.ts) and the filter itself (songFilter.ts): one entry per genre
// however it is spelled, the order of the entries, and what any choice lets through.
// @ts-expect-error vitest is installed in tools/, not in app/: tools/ runs this file.
import { describe, expect, it } from "vitest";
import { NO_GENRE, NO_GENRE_LABEL, genreChoicesOf, genreKey, genreKeysOf, genreName, genreNames, hasGenre, matchesGenres } from "./genres";
import { filterSongs } from "./songFilter";
import { sortTracks } from "./tracks";
import type { Track } from "./types";

const song = (title: string, genres?: string[], artist = "Anouk Lirr"): Track => ({
  path: `C:/Music/${title}.m4a`,
  name: `${title}.m4a`,
  playlist: "(root)",
  title,
  artist,
  duration_secs: 3,
  ...(genres ? { genres } : {}),
});

const list = [
  song("A", ["Rock"]),
  song("B", ["hip hop"]),
  song("C", ["Hip-Hop", "Jazz"]),
  song("D", []),
  song("E"),
  song("F", ["Hip-Hop"]),
  song("G", ["Ambient"]),
  song("H", ["jazz"]),
];
const names = genreNames(list);
const shown = (chosen: string[]) => list.filter((t) => matchesGenres(t, chosen)).map((t) => t.title).join("");

describe("one genre, however it is spelled", () => {
  it("case, accents, spaces and hyphens do not count", () => {
    for (const s of ["Hip-Hop", "hip hop", "HIP_HOP", " HipHop "]) expect(genreKey(s)).toBe("hiphop");
    expect(genreKey("M\u00fasica Popular")).toBe(genreKey("Musica popular"));
    expect(genreKey("R&B")).not.toBe(genreKey("Soul & R&B"));
  });

  it("is named as most songs spell it, else the first in A to Z", () => {
    expect(names.get("hiphop")).toBe("Hip-Hop");
    expect(genreNames([song("A", ["Post Rock"]), song("B", ["Post-Rock"])]).get("postrock")).toBe("Post Rock");
    expect(genreName(NO_GENRE, names)).toBe(NO_GENRE_LABEL);
    expect(genreName("gone", names)).toBe("gone");
    // Ticked, and then its last song went (an undo): it keeps the name it had.
    const key = genreKey("House & Techno");
    expect(genreName(key, genreNames([song("A", ["House & Techno"])]))).toBe("House & Techno");
    expect(genreName(key, new Map())).toBe("House & Techno");
  });

  it("a song counts under each of its genres once, and under none when it has none", () => {
    expect(genreKeysOf(song("A", ["Hip-Hop", "hip hop", "Jazz"]))).toEqual(["hiphop", "jazz"]);
    expect(genreKeysOf(song("A", []))).toEqual([NO_GENRE]);
    expect(genreKeysOf(song("A"))).toEqual([NO_GENRE]);
    expect([hasGenre(song("A", ["Rock"])), hasGenre(song("A", [])), hasGenre(song("A"))]).toEqual([true, false, false]);
  });
});

describe("the entries of the Genre list", () => {
  it("the most songs first, then A to Z, songs without a genre last", () => {
    expect(genreChoicesOf(list, [], names).map((g) => [g.name, g.count])).toEqual([
      ["Hip-Hop", 3],
      ["Jazz", 2],
      ["Ambient", 1],
      ["Rock", 1],
      [NO_GENRE_LABEL, 2],
    ]);
    expect(genreChoicesOf([list[0]], [], names).map((g) => g.name)).toEqual(["Rock"]);
    expect(genreChoicesOf([], [], names)).toEqual([]);
  });

  it("a chosen genre stays when no song has it any more", () => {
    const some = list.filter((t) => t.title !== "A");
    expect(genreChoicesOf(some, ["rock", NO_GENRE], names).map((g) => [g.name, g.count])).toEqual([
      ["Hip-Hop", 3],
      ["Jazz", 2],
      ["Ambient", 1],
      ["Rock", 0],
      [NO_GENRE_LABEL, 2],
    ]);
  });
});

describe("the filter", () => {
  it("any of the chosen genres", () => {
    expect(shown([])).toBe("ABCDEFGH");
    expect(shown(["hiphop"])).toBe("BCF");
    expect(shown(["hiphop", "jazz"])).toBe("BCFH");
    expect(shown([NO_GENRE])).toBe("DE");
    expect(shown(["rock", NO_GENRE])).toBe("ADE");
    expect(shown(["gone"])).toBe("");
  });

  it("with the search text and the sort; the list given stays as it is", () => {
    const before = [...list];
    const some = [song("Zeta", ["Rock"], "Orrin Tal"), song("Alfa", ["Rock"], "Orrin Tal"), song("Beta", ["Jazz"], "Orrin Tal"), ...list];
    const found = filterSongs(some, { text: " orrin ", genres: ["rock"] });
    expect(found.map((t) => t.title)).toEqual(["Zeta", "Alfa"]);
    expect(sortTracks(found, "Title A\u2192Z").map((t) => t.title)).toEqual(["Alfa", "Zeta"]);
    expect(filterSongs(some, { text: "", genres: [] })).toEqual(some);
    // The title counts as it is shown, and the file's name, which can be another.
    const titled = { ...song("Quiet Bloom (feat. Ada)"), name: "Anouk Lirr feat. Ada - Quiet Bloom.m4a" };
    for (const text of ["quiet bloom (feat. ada)", "feat. ada - quiet"]) expect(filterSongs([titled], { text, genres: [] }), text).toEqual([titled]);
    expect(filterSongs([titled], { text: "nothing", genres: [] })).toEqual([]);
    expect(list).toEqual(before);
  });
});
