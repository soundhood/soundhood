// The covers the user chose for playlists (`PlaylistFile.cover`), fetched from the host once and kept as blob URLs. A
// cover file never changes, so its name stands for its picture for good; another picture comes as another name. One
// that cannot be read (a sync has not brought it whole yet) is null, and its playlist shows the default mix; it is tried
// again when the playlists are read again. The picture of a cover no playlist has any more is let go of.
import { invoke } from "@tauri-apps/api/core";

/** cover -> blob URL; null: it cannot be read now. */
const urls = new Map<string, string | null>();
const inFlight = new Map<string, Promise<string | null>>();
/** The covers that could not be read and may be tried again; what they show stays until there is an answer. */
const again = new Set<string>();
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
  if (known !== undefined && !again.has(cover)) {
    if (known) lastOf.set(name, known);
    return Promise.resolve(known);
  }
  let pending = inFlight.get(cover);
  if (!pending) {
    const mine = library;
    again.delete(cover);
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
  const before = lastOf.get(name);
  urls.set(cover, url);
  lastOf.set(name, url);
  for (const [old, its] of urls) if (its && its === before) letGo(old, its);
}

/** The playlists were read again, and these are their covers: what could not be read may be there now. */
export function retryPlaylistCovers(covers: readonly (string | undefined)[]): void {
  const wanted = new Set(covers);
  for (const [cover, url] of urls) {
    if (url === null) again.add(cover);
    if (!wanted.has(cover)) letGo(cover, url);
  }
  round++;
}

/** Forgets `cover`, unless a playlist still shows its picture (until the one it has now is here). */
function letGo(cover: string, url: string | null): void {
  if (url && [...lastOf.values()].includes(url)) return;
  if (url) URL.revokeObjectURL(url);
  urls.delete(cover);
  again.delete(cover);
}

/** Another library. */
export function forgetPlaylistCovers(): void {
  for (const url of urls.values()) if (url) URL.revokeObjectURL(url);
  urls.clear();
  inFlight.clear();
  again.clear();
  lastOf.clear();
  library++;
  round++;
}
