// What the tries of a link have brought before YouTube turned it away: a playlist link may be half done. The next try
// leaves those songs alone, so that what the user changed on them meanwhile stays and one moved elsewhere does not come
// a second time. Kept for as long as the app runs, and only for the folder they went to: the same link into another
// folder starts from the beginning. No React and no host in here.

/** Where a download goes. */
export type Place = { url: string; lib: string; target: string };

export type Brought = {
  /** The songs that are done, as yt-dlp's record names them. */
  done: string[];
  /** Their files, as they were named then. */
  files: string[];
  /** The playlists that have them. */
  playlists: string[];
};

const same = (a: Place, b: Place) => a.lib === b.lib && a.target.toLowerCase() === b.target.toLowerCase();

export function createBrought() {
  const kept = new Map<string, Place & Brought>();

  function of(place: Place): Brought | null {
    const k = kept.get(place.url);
    return k && same(k, place) ? k : null;
  }

  return {
    of,
    /** A try ended. `playlists`: those that got its songs, and any that were there before. */
    add(place: Place, { done, files, playlists }: Brought) {
      const before = of(place);
      kept.set(place.url, {
        ...place,
        done: done.length ? done : (before?.done ?? []),
        files: [...new Set([...(before?.files ?? []), ...files])],
        // One that has nothing of them yet, as a file was in use, gets all of them with the next try.
        playlists: files.length ? playlists : [...new Set([...(before?.playlists ?? []), ...playlists])],
      });
    },
    /** The songs each of `playlists` gets now that a try brought `files`: one chosen meanwhile gets the earlier ones too. */
    filing(place: Place, playlists: string[], files: string[]): { name: string; paths: string[] }[] {
      const before = of(place);
      return playlists.map((name) => ({
        name,
        paths: [...new Set([...(before && !before.playlists.includes(name) ? before.files : []), ...files])],
      }));
    },
    /** The link is done, taken out of the queue or asked for anew. */
    forget: (url: string) => void kept.delete(url),
  };
}
