// The log lines of a download whose titles were corrected (newTitles.ts).
// @ts-expect-error vitest is installed in tools/, not in app/: tools/ runs this file.
import { describe, expect, it } from "vitest";
import { heldPaths, newTitleLines, type NewTitles } from "./newTitles";

const report = (more: Partial<NewTitles>): NewTitles => ({ batch: "b", applied: [], skipped: [], failed: [], aborted: false, titles: [], unsure: [], ...more });

describe("the log of a download's titles", () => {
  it("has one line per changed song, with what changed", () => {
    const title = { path: "Downloads/Glass - Salt Harbour.m4a", old_title: "Glass - Salt Harbour", old_artist: "Salt Harbour", title: "Glass", artist: "Salt Harbour" };
    const both = { ...title, path: "Downloads/b.m4a", old_artist: "SaltHarbourVEVO" };
    const artist = { ...both, old_title: "Glass" };
    const none = { ...title, old_title: "", old_artist: "" };
    expect(newTitleLines(report({ titles: [title, both, artist, none] }))).toEqual([
      "[titles] Title: Glass - Salt Harbour is now Glass",
      "[titles] Title: Glass - Salt Harbour is now Glass. Artist: SaltHarbourVEVO is now Salt Harbour",
      "[titles] Artist of Glass: SaltHarbourVEVO is now Salt Harbour",
      "[titles] Title: (none) is now Glass. Artist: (none) is now Salt Harbour",
    ]);
  });

  it("knows the files another program held, so that they are tried again", () => {
    const skipped = [
      { path: "Downloads/a.m4a", reason: "file in use" },
      { path: "Downloads/b.m4a", reason: "read-only file" },
    ];
    const paths = ["C:\\Music\\Downloads\\a.m4a", "C:\\Music\\Downloads\\b.m4a", "C:\\Music\\Downloads\\aa.m4a"];
    expect(heldPaths(report({ skipped }), paths)).toEqual([paths[0]]);
    expect(heldPaths(report({}), paths)).toEqual([]);
  });

  it("says what was left alone, and nothing when there was nothing to do", () => {
    expect(newTitleLines(report({}))).toEqual([]);
    expect(newTitleLines(report({ skipped: [{ path: "a.m4a", reason: "file in use" }], failed: [{ path: "b.m4a", error: "the disk is full" }] }))).toEqual([
      "[titles] a.m4a: file in use",
      "[titles] b.m4a: the disk is full",
    ]);
  });
});
