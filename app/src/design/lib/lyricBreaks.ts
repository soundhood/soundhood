// Breaks in the singing. Between timed lyric lines, where only music plays, a mark (a row of notes) is the current
// line instead of nothing, as other players do. An LRC line has a start and no end, so where the singing stops is a
// guess: a line is taken to be sung for at most LINE_SUNG_S seconds, or until an empty line, which says so itself.
// A mark shows only where it would stay at least MARK_MIN_S seconds; a shorter break keeps its line (or its empty
// line, blank, as before). Breaks: before the first line (an intro), between two lines, and after the last one (an
// outro, once the song's length is known). The marks are rows of their own that are always there, so one that
// becomes current only changes colour and never moves the lines around it. Pure, no React.
import type { LyricLine } from "../components/LyricsPane";

/** The longest a line is taken to be sung, held notes included: few lines last longer. */
export const LINE_SUNG_S = 7;
/** A mark shows only where it would stay at least this long: a shorter one would only flicker. */
export const MARK_MIN_S = 5;
/** So the next line must start at least this long after a line for the break between them to be marked (12 s). */
export const LONG_GAP_S = LINE_SUNG_S + MARK_MIN_S;

/** One row of the timed lyrics: a line, or a mark for a break. */
export interface LyricRow {
  /** The line it stands for (an index into the lines): its words, or the empty line a mark takes the place of. */
  line?: number;
  /** A break in the singing, drawn as a row of notes. */
  mark: boolean;
  /** Seconds from the start when it becomes current; never by itself when left out (a second empty line in a break). */
  at?: number;
}

const hasWords = (l: LyricLine | undefined): boolean => !!l && l.text.trim() !== "";
const timeOf = (l: LyricLine): number => l.time ?? 0;

/**
 * The rows of timed `lines`, with a mark where a break is long enough. `duration`: the song's length in seconds, 0
 * while it is not known (no outro then).
 */
export function lyricRows(lines: readonly LyricLine[], duration = 0): LyricRow[] {
  const words = lines.flatMap((l, i) => (hasWords(l) ? [i] : []));
  // What each empty line is: a mark (from when), part of a marked break (never current), or a blank of its own.
  const marks = new Map<number, number>();
  const inBreak = new Set<number>();
  // Marks that take the place of no empty line: before the line at the key (-1: after the last line).
  const added = new Map<number, number>();

  /** The silence from `from` up to `to`, over the lines between `first` and `last` (both included). */
  const silence = (from: number, to: number, first: number, last: number, before: number) => {
    if (to - from < MARK_MIN_S) return;
    const empties = [];
    for (let i = first; i <= last; i++) if (!hasWords(lines[i])) empties.push(i);
    if (empties.length === 0) {
      added.set(before, from);
      return;
    }
    marks.set(empties[0], from);
    for (const i of empties.slice(1)) inBreak.add(i);
  };

  if (words.length > 0) {
    // The intro: from the start.
    silence(0, timeOf(lines[words[0]]), 0, words[0] - 1, words[0]);
    words.forEach((w, k) => {
      const next = words[k + 1];
      // A line and its translation start together: the break comes after the last of them.
      if (next !== undefined && timeOf(lines[next]) === timeOf(lines[w])) return;
      const last = next === undefined ? lines.length - 1 : next - 1;
      // Where the singing stops: an empty line says so, else the line is sung for LINE_SUNG_S at most.
      let end = timeOf(lines[w]) + LINE_SUNG_S;
      for (let i = w + 1; i <= last; i++) if (!hasWords(lines[i])) end = Math.min(end, Math.max(timeOf(lines[i]), timeOf(lines[w])));
      if (next !== undefined) silence(end, timeOf(lines[next]), w + 1, last, next);
      else if (duration > 0) silence(end, duration, w + 1, last, -1);
    });
  }

  const rows: LyricRow[] = [];
  lines.forEach((l, i) => {
    const from = added.get(i);
    if (from !== undefined) rows.push({ mark: true, at: from });
    const mark = marks.get(i);
    if (mark !== undefined) rows.push({ line: i, mark: true, at: mark });
    else if (inBreak.has(i)) rows.push({ line: i, mark: false });
    else rows.push({ line: i, mark: false, at: l.time });
  });
  const outro = added.get(-1);
  if (outro !== undefined) rows.push({ mark: true, at: outro });
  return rows;
}

/** True when the rows `a` and `b` are lines sung together (a line and its translation). */
export function sameRowTime(rows: readonly LyricRow[], a: number, b: number): boolean {
  const [x, y] = [rows[a], rows[b]];
  return !!x && !!y && !x.mark && !y.mark && x.at !== undefined && x.at === y.at;
}

/**
 * The row playing at `position`: the last one that has started, or -1. Lines of one time play together: the first
 * of them.
 */
export function currentRow(rows: readonly LyricRow[], position: number): number {
  let at = -1;
  rows.forEach((r, i) => {
    if (r.at !== undefined && r.at <= position) at = i;
  });
  while (at > 0 && sameRowTime(rows, at - 1, at)) at--;
  return at;
}
