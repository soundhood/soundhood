// What an enrichment or a clean-up wrote into songs shows in the lists at once, without a scan.
import type { MutableRefObject } from "react";
import { invoke } from "@tauri-apps/api/core";
import { libraryKey } from "../coreIpc";
import { withDetails, withTitles } from "./details";
import type { Setter, Track } from "./types";

/**
 * The list as the index has it now, its years and genres taken over; of the songs at `titled` (paths in the library)
 * the title and the artist too.
 */
export async function takeWritten(lib: string, folderRef: MutableRefObject<string>, setAllTracks: Setter<Track[]>, titled: readonly string[] = []) {
  try {
    const tracks = await invoke<Track[]>("list_tracks", { dir: lib });
    const keys = new Set(titled.map((p) => libraryKey(lib, p)));
    const named = keys.size ? tracks.filter((t) => keys.has(libraryKey(lib, t.path))) : [];
    if (folderRef.current === lib) setAllTracks((prev) => withTitles(withDetails(prev, tracks, true), named));
  } catch {
    /* the next scan brings them */
  }
}
