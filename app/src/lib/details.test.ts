// The dates and genres the host reads in the background (details.ts): what is taken over, and what is not.
// @ts-expect-error vitest is installed in tools/, not in app/: tools/ runs this file.
import { describe, expect, it } from "vitest";
import { withDetails, withTitles } from "./details";
import type { Track } from "./types";

const song = (title: string, more: Partial<Track> = {}): Track => ({
  path: `C:/Music/${title}.m4a`,
  name: `${title}.m4a`,
  playlist: "(root)",
  title,
  artist: "Anouk Lirr",
  duration_secs: 3,
  ...more,
});

describe("details that arrive later", () => {
  const list = [song("A", { added_at: 1_700_000_000, year: null, genres: [] }), song("B", { added_at: 1_700_000_001, year: 2020, genres: ["Rock"] })];

  it("only the dates and the genres are taken over, and a song that has them already keeps its object", () => {
    const found = [{ ...list[0], title: "An older title", year: 2015, genres: ["Jazz"] }, { ...list[1] }, song("Deleted meanwhile", { added_at: 1, year: 1999 })];
    const out = withDetails(list, found);
    expect(out.map((t) => [t.title, t.year, t.genres])).toEqual([["A", 2015, ["Jazz"]], ["B", 2020, ["Rock"]]]);
    expect(out[1]).toBe(list[1]);
  });

  it("genres alone arrive too, to a song listed by an older host as well", () => {
    expect(withDetails(list, [{ ...list[0], genres: ["Jazz"] }])[0].genres).toEqual(["Jazz"]);
    const old = [song("C")];
    expect(withDetails(old, [{ ...old[0], genres: ["Dub"] }])[0].genres).toEqual(["Dub"]);
  });

  it("a song that has genres keeps its own", () => {
    for (const genres of [["Pop"], [], undefined]) expect(withDetails(list, [{ ...list[1], genres }])).toBe(list);
    expect(withDetails(list, [{ ...list[1], genres: ["Pop"], year: 2021 }])[1]).toMatchObject({ year: 2021, genres: ["Rock"] });
  });

  it("genres that were just written are taken over whatever the song had", () => {
    const take = (genres?: string[]) => withDetails(list, [{ ...list[1], genres }], true);
    expect(take(["Pop"])[1].genres).toEqual(["Pop"]);
    expect(take([])[1].genres).toEqual([]);
    expect(take(["Rock"])).toBe(list);
    expect(withDetails(list, [{ ...list[0], genres: undefined }], true)).toBe(list);
  });

  it("nothing new: the same list, so nothing is drawn again", () => {
    expect(withDetails(list, [{ ...list[0] }, { ...list[1] }])).toBe(list);
    expect(withDetails(list, [])).toBe(list);
    const plain = [song("C")];
    expect(withDetails(plain, [{ ...plain[0], year: null, genres: [] }])).toBe(plain);
  });
});

describe("titles that were just written", () => {
  const list = [song("Glass - Salt Harbour"), song("Moss")];
  it("only those songs get the title and the artist, the others keep their object", () => {
    const now = { ...list[0], title: "Glass", artist: "Salt Harbour", year: 2015 };
    const out = withTitles(list, [now]);
    expect([out[0].title, out[0].artist, out[0].year, out[0].name]).toEqual(["Glass", "Salt Harbour", undefined, list[0].name]);
    expect(out[1]).toBe(list[1]);
  });
  it("nothing new: the same list", () => {
    expect(withTitles(list, [])).toBe(list);
    expect(withTitles(list, [{ ...list[0] }, song("Deleted meanwhile")])).toBe(list);
  });
});
