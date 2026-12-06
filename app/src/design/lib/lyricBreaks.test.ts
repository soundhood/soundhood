// The breaks in the singing that get a mark, and which row is current.
// @ts-expect-error vitest is installed in tools/, not in app/: tools/ runs this file.
import { describe, expect, test } from "vitest";
import type { LyricLine } from "../components/LyricsPane";
import { LINE_SUNG_S, LONG_GAP_S, MARK_MIN_S, currentRow, lyricRows, type LyricRow } from "./lyricBreaks";

const at = (time: number, text = `line at ${time}`): LyricLine => ({ time, text });
/** The rows as words: a line's text, "|" for a blank one, "~" for a mark, each with when it becomes current. */
const shape = (lines: LyricLine[], rows: LyricRow[]) =>
  rows.map((r) => `${r.mark ? "~" : r.line !== undefined && lines[r.line].text ? lines[r.line].text : "|"}@${r.at ?? "-"}`);
const rowsOf = (lines: LyricLine[], duration = 0) => shape(lines, lyricRows(lines, duration));

describe("the numbers", () => {
  test("a line is sung for 7 s at most, a mark stays 5 s at least, so a break needs 12 s between two lines", () => {
    expect([LINE_SUNG_S, MARK_MIN_S, LONG_GAP_S]).toEqual([7, 5, 12]);
  });
});

describe("breaks", () => {
  test("lines close together have none", () => {
    const lines = [at(0, "a"), at(4, "b"), at(10, "c"), at(21.9, "d")];
    expect(rowsOf(lines, 25)).toEqual(["a@0", "b@4", "c@10", "d@21.9"]);
  });

  test("an intro of 5 s or more is marked from the start; a shorter one is not", () => {
    expect(rowsOf([at(5, "a"), at(8, "b")])).toEqual(["~@0", "a@5", "b@8"]);
    expect(rowsOf([at(4.9, "a"), at(8, "b")])).toEqual(["a@4.9", "b@8"]);
  });

  test("between two lines 12 s apart or more: marked from 7 s after the first", () => {
    expect(rowsOf([at(2, "a"), at(14, "b")])).toEqual(["a@2", "~@9", "b@14"]);
    expect(rowsOf([at(2, "a"), at(13.9, "b")])).toEqual(["a@2", "b@13.9"]);
    expect(rowsOf([at(2, "a"), at(32, "b"), at(34, "c")])).toEqual(["a@2", "~@9", "b@32", "c@34"]);
    // A first line 10 s in has its intro too.
    expect(rowsOf([at(10, "a"), at(22, "b")])).toEqual(["~@0", "a@10", "~@17", "b@22"]);
  });

  test("an outro is marked only once the length is known and the song goes on long after the last line", () => {
    const lines = [at(1, "a"), at(3, "b")];
    expect(rowsOf(lines, 0)).toEqual(["a@1", "b@3"]);
    expect(rowsOf(lines, 14.9)).toEqual(["a@1", "b@3"]);
    expect(rowsOf(lines, 15)).toEqual(["a@1", "b@3", "~@10"]);
  });

  test("an empty line says where the singing stops: the mark is in its place, from its own time", () => {
    // Sung until 8 (the empty line), music until 14: 6 s, marked.
    expect(rowsOf([at(2, "a"), at(8, ""), at(14, "b")])).toEqual(["a@2", "~@8", "b@14"]);
    // Only 4 s of music: the empty line stays a blank of its own, current from its time, as before.
    expect(rowsOf([at(2, "a"), at(8, ""), at(12, "b")])).toEqual(["a@2", "|@8", "b@12"]);
    // An empty line later than 7 s after the line: the break starts at 7 s, in the empty line's place.
    expect(rowsOf([at(2, "a"), at(17, ""), at(22, "b")])).toEqual(["a@2", "~@9", "b@22"]);
  });

  test("empty lines in a row are one break: the first is the mark, the rest are never current", () => {
    expect(rowsOf([at(2, "a"), at(3, ""), at(8, ""), at(20, "b")])).toEqual(["a@2", "~@3", "|@-", "b@20"]);
  });

  test("an empty first line is the intro's mark; an empty last line the outro's", () => {
    expect(rowsOf([at(0, ""), at(15, "a"), at(17, "b"), at(19, "")], 40)).toEqual(["~@0", "a@15", "b@17", "~@19"]);
    // Without the length the last one is a blank.
    expect(rowsOf([at(15, "a"), at(19, "")], 0)).toEqual(["~@0", "a@15", "|@19"]);
  });

  test("a line and its translation are one: the break comes after both", () => {
    const lines = [at(1, "Original"), at(1, "Translation"), at(20, "Next"), at(20, "Next translated")];
    expect(rowsOf(lines)).toEqual(["Original@1", "Translation@1", "~@8", "Next@20", "Next translated@20"]);
  });

  test("no words at all: no marks", () => {
    expect(rowsOf([at(0, ""), at(30, "")], 60)).toEqual(["|@0", "|@30"]);
  });
});

describe("the current row", () => {
  const lines = [at(10, "a"), at(10, "a translated"), at(30, "b")];
  const rows = lyricRows(lines, 60);

  test("the intro, a line, the break after it, the next line and the outro, each in turn", () => {
    expect(shape(lines, rows)).toEqual(["~@0", "a@10", "a translated@10", "~@17", "b@30", "~@37"]);
    const now = (p: number) => currentRow(rows, p);
    expect(now(0)).toBe(0);
    expect(now(9.9)).toBe(0);
    // Lines of one time: the first of them.
    expect(now(10)).toBe(1);
    expect(now(16.9)).toBe(1);
    expect(now(17)).toBe(3);
    expect(now(30)).toBe(4);
    expect(now(37)).toBe(5);
  });

  test("before anything has started there is none", () => {
    const late = lyricRows([at(3, "a"), at(4, "b")], 0);
    expect(currentRow(late, 1)).toBe(-1);
  });

  test("a blank inside a marked break never takes over from the mark", () => {
    const blank = [at(2, "a"), at(3, ""), at(8, ""), at(20, "b")];
    const r = lyricRows(blank);
    expect(currentRow(r, 9)).toBe(1);
    expect(r[1].mark).toBe(true);
  });
});
