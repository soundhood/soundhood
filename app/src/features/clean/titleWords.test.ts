// "Titles and artists" of a clean-up in words: the groups, what goes of a title, the lines of the report and the log.
// @ts-expect-error vitest is installed in tools/, not in app/: tools/ runs this file.
import { describe, expect, it } from "vitest";
import { sureTitles, ticksAfter, titledLine, titledName, titledNote, titleGroups, titleParts, titlesHelp, type TitleProposal } from "./titleWords";

const proposal = (path: string, more: Partial<TitleProposal> = {}): TitleProposal => ({
  path,
  old_title: "Glass - Salt Harbour",
  old_artist: "Salt Harbour",
  title: "Glass",
  artist: "Salt Harbour",
  certain: true,
  reason: "The artist is in the title too.",
  kinds: [],
  ...more,
});

/** What stays as it is, and what goes in brackets. */
const shown = (old: string, now: string) =>
  titleParts(old, now)
    .map((p) => (p.gone ? `[${p.text}]` : p.text))
    .join("");

describe("the list", () => {
  const titles = [proposal("a"), proposal("b", { certain: false }), proposal("c")];

  it("has the sure ones first and ticked, those to check after them and not", () => {
    expect(titleGroups(titles).map((g) => [g.title, g.songs.map((s) => s.path)])).toEqual([
      ["Sure", ["a", "c"]],
      ["Please check", ["b"]],
    ]);
    expect([...sureTitles(titles)]).toEqual(["a", "c"]);
    expect(titleGroups([titles[1]]).map((g) => g.id)).toEqual(["check"]);
    expect(titleGroups([])).toEqual([]);
  });

  it("says how many, how many are ticked and how many to check", () => {
    expect(titlesHelp(titles, sureTitles(titles))).toBe("3 songs, 2 ticked. 1 to check.");
  });

  it("keeps the ticks set by hand in a new check, for the same proposals only; new ones come as they would", () => {
    const before = { titles, ticked: new Set(["b", "c"]) };
    const now = [...titles, proposal("d"), proposal("e", { certain: false })];
    expect([...ticksAfter(now, before)]).toEqual(["b", "c", "d"]);
    expect([...ticksAfter(now, null)]).toEqual(["a", "c", "d"]);
    expect([...ticksAfter([proposal("b", { certain: false, title: "Moss" })], before)]).toEqual([]);
    expect(titlesHelp([titles[0]], new Set())).toBe("1 song, 0 ticked.");
  });
});

describe("what goes of a title", () => {
  it("is what stands around the new one", () => {
    expect(shown("Glass - Salt Harbour", "Glass")).toBe("Glass[ - Salt Harbour]");
    expect(shown("Salt Harbour - Glass (Official Video)", "Glass")).toBe("[Salt Harbour - ]Glass[ (Official Video)]");
    expect(shown('Salt Harbour "Glass"', "Glass")).toBe('[Salt Harbour "]Glass["]');
    expect(shown("Salt Harbour \uff5c Glass", "Glass")).toBe("[Salt Harbour \uff5c ]Glass");
  });

  it("is the whole side, when the artist's name holds the title", () => {
    expect(shown("The Glass Comets - Glass Comets", "Glass Comets")).toBe("[The Glass Comets - ]Glass Comets");
    expect(shown("Quiet Bloom Trio - Quiet Bloom", "Quiet Bloom")).toBe("[Quiet Bloom Trio - ]Quiet Bloom");
    expect(shown("Quiet Bloom - Quiet Bloom Trio", "Quiet Bloom")).toBe("Quiet Bloom[ - Quiet Bloom Trio]");
    expect(shown("The Glass \u2013 Glass (Official Video)", "Glass")).toBe("[The Glass \u2013 ]Glass[ (Official Video)]");
    // No whole side: the first place, as before.
    expect(shown("Glass Official Video", "Glass")).toBe("Glass[ Official Video]");
  });

  it("goes by whole words", () => {
    expect(shown("Glassmen - Glass", "Glass")).toBe("[Glassmen - ]Glass");
    expect(shown("Unglass - Glasses", "Glass")).toBe("[Unglass - Glasses]");
    expect(shown("\u00c9glass - Glass", "glass")).toBe("[\u00c9glass - Glass]");
  });

  it("is more than one piece when the new title has pieces from both ends", () => {
    expect(shown("Salt Harbour - Glass (Official Video) (Live)", "Glass (Live)")).toBe("[Salt Harbour - ]Glass [(Official Video) ](Live)");
    expect(shown("Salt Harbour ft. Orrin Tal - Glass", "Glass (feat. Orrin Tal)")).toBe("[Salt Harbour ft. Orrin Tal - ]Glass");
    expect(shown("One Two", "Three")).toBe("[One Two]");
  });

  it("nothing goes of a title that stays, and there is nothing without one", () => {
    expect(titleParts("Glass", "Glass")).toEqual([{ text: "Glass", gone: false }]);
    expect(titleParts("", "Glass")).toEqual([]);
    expect(titleParts("Glass", "")).toEqual([{ text: "Glass", gone: false }]);
  });

  it("no piece is ever lost, however odd the title", () => {
    for (const old of [" a  b ", "a", "  ", "a - a - a", "b a b a b", "x\u00a0y (z)", "(a"]) {
      for (const now of ["a", "b", "a b", "a a", "z", "(a"]) {
        expect(titleParts(old, now).map((p) => p.text).join(""), `${old} -> ${now}`).toBe(old);
      }
    }
  });
});

describe("what was changed", () => {
  it("is a row of the report: what it is now, and what it was", () => {
    const row = (p: TitleProposal) => [titledName(p), titledNote(p)];
    expect(row(proposal("a"))).toEqual(["Glass", "Title was Glass - Salt Harbour"]);
    expect(row(proposal("a", { old_artist: "SaltHarbourVEVO" }))).toEqual(["Glass by Salt Harbour", "Title was Glass - Salt Harbour, artist was SaltHarbourVEVO"]);
    expect(row(proposal("a", { old_title: "Glass", old_artist: "" }))).toEqual(["Glass by Salt Harbour", "Artist was missing"]);
  });

  it("is one line of the log", () => {
    expect(titledLine(proposal("a"))).toBe("Title: Glass - Salt Harbour is now Glass");
    expect(titledLine(proposal("a", { old_title: "Glass", old_artist: "SaltHarbourVEVO" }))).toBe("Artist of Glass: SaltHarbourVEVO is now Salt Harbour");
  });
});
