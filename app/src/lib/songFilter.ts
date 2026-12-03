// Which songs of a list show: the text of the search field and the genres chosen. Pure.
import { matchesGenres } from "./genres";
import type { Track } from "./types";

export type SongFilter = {
  /** The search field's text, as typed. */
  text: string;
  /** The keys of the genres chosen (lib/genres.ts); a song shows with any of them. */
  genres: readonly string[];
};

/** The songs of `tracks` that `filter` lets through, in their order. */
export function filterSongs(tracks: readonly Track[], { text, genres }: SongFilter): Track[] {
  const q = text.trim().toLowerCase();
  // The title as it is shown, and the file's name, which can still be the title of a video.
  const says = (t: Track) => !q || [t.title ?? "", t.name, t.artist].some((s) => s.toLowerCase().includes(q));
  return tracks.filter((t) => says(t) && matchesGenres(t, genres));
}
