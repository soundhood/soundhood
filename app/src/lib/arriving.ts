// The songs of the download that runs. A file is in its folder before the download has ended, with the title of the
// video and half of its tags. A list that is read meanwhile (an undo, the folder read again) leaves it out: the
// download's own end lists its songs, with their titles put right (hooks/newTitles.ts).
import { libraryKey } from "../coreIpc";
import type { Track } from "./types";

export function createArriving() {
  let now: { lib: string; folder: string; known: ReadonlySet<string> } | null = null;
  return {
    /** A download into `folder` of the library starts; `songs` are there already. */
    begins(lib: string, folder: string, songs: readonly Track[]) {
      now = { lib, folder: libraryKey(lib, folder), known: new Set(songs.map((t) => t.path)) };
    },
    /** It has ended, and its titles are right. */
    over() {
      now = null;
    },
    /** The song at `path` (in the library) is one that is still arriving. */
    has(lib: string, path: string): boolean {
      const d = now;
      if (!d || d.lib !== lib) return false;
      const key = libraryKey(lib, path);
      const known = [...d.known].some((p) => libraryKey(lib, p) === key);
      return !known && key.slice(0, Math.max(0, key.lastIndexOf("/"))) === d.folder;
    },
    /** `found`, just read, without the songs that are still arriving; what the list `shown` has stays. */
    without(lib: string, found: Track[], shown: readonly Track[]): Track[] {
      const d = now;
      if (!d || d.lib !== lib) return found;
      const there = new Set([...d.known, ...shown.map((t) => t.path)]);
      return found.filter((t) => {
        if (there.has(t.path)) return true;
        const key = libraryKey(lib, t.path);
        return key.slice(0, Math.max(0, key.lastIndexOf("/"))) !== d.folder;
      });
    },
  };
}

/** The app's one download at a time. */
export const arriving = createArriving();
