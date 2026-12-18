// New songs whose artist may be wrong: what a download's title says is not certain, so nothing was changed. Which of
// them a lookup settled, and what is said about the rest. The shapes are the host's (core/CONTRACT.md "Host IPC").
// Pure, no React.
import { libraryKey } from "../../coreIpc";
import { displayName } from "../../lib/tracks";
import type { TitledSong } from "../clean/titleWords";
import type { FoundSong } from "./enrichWords";

/** A new song as it is, and the title and artist it may be (download_titles). Nothing was written. */
export type UnsureSong = TitledSong & { reason: string };

/** `enrich_new`. `names_right`: the files whose title and artist the lookup found right as they are. */
export type NewFound = { songs: FoundSong[]; names_right: string[] };

/** The songs of `unsure` a lookup says nothing certain about. `written`: the names it found will be. */
export function leftUnsure(lib: string, unsure: readonly UnsureSong[], found: NewFound, written: boolean): UnsureSong[] {
  const named = written ? found.songs.filter((s) => s.names?.sure).map((s) => s.path) : [];
  const settled = new Set([...found.names_right, ...named].map((p) => libraryKey(lib, p)));
  return unsure.filter((s) => !settled.has(libraryKey(lib, s.path)));
}

/** Nobody gave the song another artist meanwhile: what the user typed is right, whatever the title says. */
export const stillUnsure = (s: UnsureSong, artistNow: string | undefined): boolean => artistNow === s.old_artist;

/** Those of a later try at a download's files that the tries before it have not handed on: their paths are `known`. */
export const newlyUnsure = (lib: string, unsure: readonly UnsureSong[], known: ReadonlySet<string>): UnsureSong[] => unsure.filter((s) => !known.has(libraryKey(lib, s.path)));

const titleNow = (s: UnsureSong): string => s.old_title || displayName(s.path.slice(s.path.lastIndexOf("/") + 1));

/** The message after a download; with one song it names it as it is. */
export function unsureText(songs: readonly UnsureSong[]): string {
  if (songs.length !== 1) return `${songs.length} new songs may have the wrong artist`;
  const [s] = songs;
  return s.old_artist ? `The artist of "${titleNow(s)}" may be wrong: ${s.old_artist}` : `The artist of "${titleNow(s)}" is missing`;
}

/** Its line in the log, with what it may be and why that is not certain. */
export const unsureLine = (s: UnsureSong): string =>
  `To check: ${titleNow(s)} by ${s.old_artist || "(none)"}, perhaps ${s.title} by ${s.artist}. ${s.reason}`.trim();
