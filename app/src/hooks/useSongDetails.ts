// The dates and genres the host reads in the background after a scan (songs whose index was seeded
// without opening their files). It says so with `core:details`; the list is then asked again, quietly,
// and only those are taken over (withDetails): no scan, no status line, and the selection, the open
// list and the place in it stay as they are. Same StrictMode-safe pattern as the other host events.
import { useEffect } from "react";
import type { MutableRefObject } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { withDetails } from "../lib/details";
import type { Setter, Track } from "../lib/types";

/** The `core:details` event: the library folder it is about, songs read since the last one, songs left. */
type DetailsNote = { dir: string; read: number; left: number };

type SongDetailsArgs = {
  folderRef: MutableRefObject<string>;
  setAllTracks: Setter<Track[]>;
};

export function useSongDetails({ folderRef, setAllTracks }: SongDetailsArgs) {
  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;
    // One list at a time: an event that arrives meanwhile asks for one more.
    let asking = false;
    let wanted = "";

    const ask = async (dir: string) => {
      wanted = dir;
      if (asking) return;
      asking = true;
      while (active && wanted) {
        const now = wanted;
        wanted = "";
        try {
          const found = await invoke<Track[]>("list_tracks", { dir: now });
          if (active && folderRef.current === now) setAllTracks((prev) => withDetails(prev, found));
        } catch {
          /* the next scan brings them */
        }
      }
      asking = false;
    };

    listen<DetailsNote>("core:details", (e) => {
      if (e.payload?.dir && e.payload.dir === folderRef.current) void ask(e.payload.dir);
    })
      .then((u) => {
        if (active) unlisten = u;
        else u();
      })
      .catch(() => { /* a host without the event: nothing to read later */ });
    return () => {
      active = false;
      unlisten?.();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
}
