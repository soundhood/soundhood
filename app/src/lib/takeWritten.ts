// What an enrichment or a clean-up wrote into songs shows in the lists at once, without a scan.
import type { MutableRefObject } from "react";
import { invoke } from "@tauri-apps/api/core";
import { withDetails } from "./details";
import type { Setter, Track } from "./types";

/** The list as the index has it now, its years and genres taken over. */
export async function takeWritten(lib: string, folderRef: MutableRefObject<string>, setAllTracks: Setter<Track[]>) {
  try {
    const tracks = await invoke<Track[]>("list_tracks", { dir: lib });
    if (folderRef.current === lib) setAllTracks((prev) => withDetails(prev, tracks, true));
  } catch {
    /* the next scan brings them */
  }
}
