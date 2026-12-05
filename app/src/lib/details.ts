// The details of songs the host reads in the background after a scan (hooks/useSongDetails.ts), and those an
// enrichment wrote. Pure.
import type { Track } from "./types";

/**
 * `list` with the dates and genres of `found` (the same library, listed later). Nothing else is taken
 * over: a song edited, moved or deleted in the meantime stays as it is. Genres come only to a song that
 * has none yet, so an edit made meanwhile is never overwritten; with `allGenres` (the genres were just written)
 * to every song. A song in which nothing changed keeps its object, and a list in which nothing changed is
 * returned as it is.
 */
export function withDetails(list: Track[], found: readonly Track[], allGenres = false): Track[] {
  const byPath = new Map(found.map((t) => [t.path, t]));
  let changed = false;
  const out = list.map((t) => {
    const f = byPath.get(t.path);
    if (!f) return t;
    const take = allGenres ? !sameGenres(t, f) : !t.genres?.length && !!f.genres?.length;
    const genres = take ? f.genres : t.genres;
    if (genres === t.genres && f.added_at === t.added_at && (f.year ?? null) === (t.year ?? null)) return t;
    changed = true;
    return { ...t, added_at: f.added_at, year: f.year, genres };
  });
  return changed ? out : list;
}

/** `list` with the titles and artists of `found`, songs that have just got them. */
export function withTitles(list: Track[], found: readonly Track[]): Track[] {
  const byPath = new Map(found.map((t) => [t.path, t]));
  let changed = false;
  const out = list.map((t) => {
    const f = byPath.get(t.path);
    if (!f || (f.title === t.title && f.artist === t.artist)) return t;
    changed = true;
    return { ...t, title: f.title, artist: f.artist };
  });
  return changed ? out : list;
}

const sameGenres = (a: Track, b: Track): boolean => (a.genres ?? []).join("\n") === (b.genres ?? []).join("\n");
