// When a song was added and the year it came out: how they are shown and compared. Pure helpers.
//
// A date is always read through the local clock at that moment (Date's own getters), so a day never
// slips around a clock change or midnight, and the year a song is sorted under is the one shown.
import type { SortMode } from "./tracks";
import type { Track } from "./types";

const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/** When the song was added, unix seconds; 0 when it is not known (an older host). */
export function addedAt(t: Track): number {
  return t.added_at && t.added_at > 0 ? t.added_at : 0;
}

/** The local year the song was added in; 0 when that is not known. */
function addedYear(t: Track): number {
  const at = addedAt(t);
  return at ? new Date(at * 1000).getFullYear() : 0;
}

/** The year a sort by release goes by: the song's own, else the one it was added in; 0 for neither. */
export function releaseYear(t: Track): number {
  return t.year || addedYear(t);
}

/** "3 Nov 2026", the local day the song was added; "" when it is not known. */
export function addedDay(t: Track): string {
  const at = addedAt(t);
  if (!at) return "";
  const d = new Date(at * 1000);
  return `${d.getDate()} ${MONTHS[d.getMonth()]} ${d.getFullYear()}`;
}

/** The order goes by release years. */
export function sortsByRelease(mode: SortMode): boolean {
  return mode === "Newest release" || mode === "Oldest release";
}

/** Compares two dates or years for a sort: newest or oldest first, an unknown one (0) always last. */
export function compareDates(a: number, b: number, newestFirst: boolean): number {
  if (a === b) return 0;
  if (!a) return 1;
  if (!b) return -1;
  return newestFirst ? b - a : a - b;
}

/**
 * What a row shows of the date its list is sorted by, so the order can be followed: the day it was
 * added, or the year it came out ("Added 2024" for a song without one, which is sorted by that). ""
 * in every other order.
 */
export function sortNote(t: Track, mode: SortMode): string {
  switch (mode) {
    case "Newest added":
    case "Oldest added":
      return addedDay(t);
    case "Newest release":
    case "Oldest release": {
      if (t.year) return String(t.year);
      const year = addedYear(t);
      return year ? `Added ${year}` : "";
    }
    default:
      return "";
  }
}

/** "Released 2019, added 3 Nov 2026", with what is known of it. */
export function datesLine(t: Track): string {
  const day = addedDay(t);
  const parts = [t.year ? `released ${t.year}` : "", day ? `added ${day}` : ""].filter(Boolean);
  const line = parts.join(", ");
  return line.charAt(0).toUpperCase() + line.slice(1);
}

/**
 * `list` with the dates of `found` (the same library, listed later). Nothing else is taken over: a
 * song edited, moved or deleted in the meantime stays as it is. A song whose dates are the same keeps
 * its object, and a list in which nothing changed is returned as it is.
 */
export function withDates(list: Track[], found: readonly Track[]): Track[] {
  const byPath = new Map(found.map((t) => [t.path, t]));
  let changed = false;
  const out = list.map((t) => {
    const f = byPath.get(t.path);
    if (!f || (f.added_at === t.added_at && (f.year ?? null) === (t.year ?? null))) return t;
    changed = true;
    return { ...t, added_at: f.added_at, year: f.year };
  });
  return changed ? out : list;
}
