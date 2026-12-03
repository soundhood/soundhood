// The log lines of a download whose titles were corrected (newTitles.ts).
// @ts-expect-error vitest is installed in tools/, not in app/: tools/ runs this file.
import { describe, expect, it } from "vitest";
import { newTitleLines, type NewTitles } from "./newTitles";

const report = (more: Partial<NewTitles>): NewTitles => ({ batch: "b", applied: [], skipped: [], failed: [], aborted: false, titles: [], ...more });

describe("the log of a download's titles", () => {
  it("has one line per changed song, with what changed", () => {
    const title = { path: "Downloads/Glass - Salt Harbour.m4a", old_title: "Glass - Salt Harbour", old_artist: "Salt Harbour", title: "Glass", artist: "Salt Harbour" };
    const both = { ...title, path: "Downloads/b.m4a", old_artist: "SaltHarbourVEVO" };
    expect(newTitleLines(report({ titles: [title, both] }))).toEqual([
      '[titles] Downloads/Glass - Salt Harbour.m4a: title "Glass - Salt Harbour" is now "Glass".',
      '[titles] Downloads/b.m4a: title "Glass - Salt Harbour" is now "Glass". artist "SaltHarbourVEVO" is now "Salt Harbour".',
    ]);
  });

  it("says what was left alone, and nothing when there was nothing to do", () => {
    expect(newTitleLines(report({}))).toEqual([]);
    expect(newTitleLines(report({ skipped: [{ path: "a.m4a", reason: "file in use" }], failed: [{ path: "b.m4a", error: "the disk is full" }] }))).toEqual([
      "[titles] a.m4a: file in use",
      "[titles] b.m4a: the disk is full",
    ]);
  });
});
