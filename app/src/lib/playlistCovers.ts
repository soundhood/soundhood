// The covers the user chose for playlists (`PlaylistFile.cover`), fetched from the host once and kept as blob URLs. A
// cover file never changes, so its name stands for its picture for good; another picture comes as another name. One
// that cannot be read (a sync has not brought it whole yet) is null, and its playlist shows the default mix until the
// playlists are read again.
import { invoke } from "@tauri-apps/api/core";

/** cover -> blob URL; null: it cannot be read now. */
const urls = new Map<string, string | null>();
const inFlight = new Map<string, Promise<string | null>>();
/** playlist -> the picture it showed last, for the moment until its next one is here. */
const lastOf = new Map<string, string>();
// Counts what makes a read worth trying again; a read that began before another library opened is dropped by it.
let round = 0;
let library = 0;

/** Changes when covers that could not be read may be tried again. */
export const playlistCoversRound = () => round;

/** The picture of `cover` as a URL, null when it cannot be read, undefined when it was not read yet. */
export function knownPlaylistCover(cover: string): string | null | undefined {
  return urls.get(cover);
}

/** The picture the playlist `name` showed last, if any. */
export function lastPlaylistCover(name: string): string | undefined {
  return lastOf.get(name);
}

/** Reads the picture of `cover`, the one of the playlist `name` (once; later calls share the answer). */
export function loadPlaylistCover(libraryDir: string, name: string, cover: string): Promise<string | null> {
  const known = urls.get(cover);
  if (known !== undefined) {
    if (known) lastOf.set(name, known);
    return Promise.resolve(known);
  }
  let pending = inFlight.get(cover);
  if (!pending) {
    const mine = library;
    pending = read(libraryDir, cover).then((url) => {
      if (mine !== library) {
        if (url) URL.revokeObjectURL(url);
        return null;
      }
      inFlight.delete(cover);
      urls.set(cover, url);
      return url;
    });
    inFlight.set(cover, pending);
  }
  return pending.then((url) => {
    if (url) lastOf.set(name, url);
    return url;
  });
}

async function read(libraryDir: string, cover: string): Promise<string | null> {
  let url: string | null = null;
  try {
    const bytes = await invoke<ArrayBuffer>("playlist_cover", { libraryDir, cover });
    url = URL.createObjectURL(new Blob([bytes], { type: "image/jpeg" }));
    const img = new Image();
    img.src = url;
    await img.decode();
    return url;
  } catch {
    if (url) URL.revokeObjectURL(url);
    return null;
  }
}

/** The page has the picture already: it has just made it. */
export function keepPlaylistCover(name: string, cover: string, jpeg: Blob): void {
  if (urls.get(cover)) return;
  const url = URL.createObjectURL(jpeg);
  urls.set(cover, url);
  lastOf.set(name, url);
}

/** The playlists are read again: what could not be read may be there now. */
export function retryPlaylistCovers(): void {
  for (const [cover, url] of urls) if (url === null) urls.delete(cover);
  round++;
}

/** Another library. */
export function forgetPlaylistCovers(): void {
  for (const url of urls.values()) if (url) URL.revokeObjectURL(url);
  urls.clear();
  inFlight.clear();
  lastOf.clear();
  library++;
  round++;
}
