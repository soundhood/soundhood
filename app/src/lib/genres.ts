// The genres of songs as the lists filter by them. Pure helpers, no React.
//
// What counts as a genre is the core's (core/src/genres.rs): a song brings the names it is listed under,
// broad genres, or the one text of its tag that is the user's own. Here those names are only joined: two
// spellings that differ in case, accents, spaces or hyphens are one entry, by the core's own rule
// (genreKey), which both are tested against (tools/screenshot/genre-keys.json).
import otherNames from "./genre-words.json";
import type { Track } from "./types";

/** Chosen in the filter: the songs without a genre (a genre's key is never empty). */
export const NO_GENRE = "";
export const NO_GENRE_LABEL = "No genre yet";

const keys = new Map<string, string>();

/** The matching form of a genre name: names with one key are one genre. */
export function genreKey(name: string): string {
  let key = keys.get(name);
  if (key === undefined) {
    key = name
      .trim()
      .toLowerCase()
      .normalize("NFD")
      .replace(/\p{M}/gu, "")
      .normalize("NFC")
      .replace(/[\p{White_Space}\-_‐-―]/gu, "")
      .replace(/[‘’`]/g, "'");
    keys.set(name, key);
  }
  return key;
}

export const hasGenre = (t: Track): boolean => !!t.genres?.length;

/** The keys a song counts under: its genres, each once, else NO_GENRE alone. */
export function genreKeysOf(t: Track): string[] {
  return t.genres?.length ? [...new Set(t.genres.map(genreKey))] : [NO_GENRE];
}

/** True for a song with any of the genres `chosen` (keys); every song when none is chosen. */
export function matchesGenres(t: Track, chosen: readonly string[]): boolean {
  return chosen.length === 0 || genreKeysOf(t).some((k) => chosen.includes(k));
}

const collator = new Intl.Collator(undefined, { sensitivity: "base", numeric: true });

/** Each genre's name by its key: the spelling most songs have; of two as common, the first in A to Z. */
export function genreNames(tracks: readonly Track[]): Map<string, string> {
  const spellings = new Map<string, Map<string, number>>();
  for (const t of tracks) {
    for (const name of t.genres ?? []) {
      const key = genreKey(name);
      const counts = spellings.get(key) ?? new Map<string, number>();
      counts.set(name, (counts.get(name) ?? 0) + 1);
      spellings.set(key, counts);
    }
  }
  const out = new Map<string, string>();
  for (const [key, counts] of spellings) {
    const [best] = [...counts].sort(([a, n], [b, m]) => m - n || collator.compare(a, b) || (a < b ? -1 : 1));
    out.set(key, best[0]);
  }
  return out;
}

/** The names shown so far, for a ticked genre whose last song goes. */
const shown = new Map<string, string>();

/** The name shown for a genre's key. */
export function genreName(key: string, names: ReadonlyMap<string, string>): string {
  if (key === NO_GENRE) return NO_GENRE_LABEL;
  const name = names.get(key);
  if (name !== undefined) shown.set(key, name);
  return name ?? shown.get(key) ?? key;
}

/** Other names people know a broad genre by: the search finds it by them too. Each is the core's name of it. */
export function otherGenreNames(name: string): readonly string[] | undefined {
  return (otherNames as Record<string, readonly string[]>)[name];
}

/** One entry of the filter: a genre and how many of the songs have it. */
export type GenreChoice = { key: string; name: string; count: number };

/**
 * The genres of `tracks` with their counts, the most songs first, then A to Z, "No genre yet" last. A
 * song counts under each of its genres. A genre that is chosen stays listed when no song has it.
 */
export function genreChoicesOf(tracks: readonly Track[], chosen: readonly string[], names: ReadonlyMap<string, string>): GenreChoice[] {
  const counts = new Map<string, number>(chosen.map((k) => [k, 0]));
  for (const t of tracks) for (const k of genreKeysOf(t)) counts.set(k, (counts.get(k) ?? 0) + 1);
  return [...counts]
    .map(([key, count]) => ({ key, name: genreName(key, names), count }))
    .sort((a, b) => Number(a.key === NO_GENRE) - Number(b.key === NO_GENRE) || b.count - a.count || collator.compare(a.name, b.name));
}
