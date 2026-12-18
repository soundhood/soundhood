// New songs whose artist may be wrong, as no lookup settled (or none was asked): one message, with Check. One song: the
// tag editor, filled in with what its title says. Several: Clean up song files, checking at once, which lists them
// under "Please check". Nothing is changed before the user saves.
//
// One message for all that is open: what comes while a download or a queue runs waits for its end, so that the messages
// never stack and never push out what the downloads say, nor the Undo of what was added (two toasts fit at a time).
import { useCallback, useEffect, useEffectEvent, useRef, useState } from "react";
import { libraryKey } from "../coreIpc";
import { stillUnsure, unsureLine, unsureText, type UnsureSong } from "../features/enrich/unsureWords";
import type { Track } from "../lib/types";
import type { Notices } from "./useNotices";
import type { TrackEdits } from "./useTrackEdits";

type UnsureArgs = {
  folder: string;
  allTracks: Track[];
  /** A download runs, or the queue goes on to its next link. */
  downloading: boolean;
  /** Of a queue: its last messages are read first. */
  inQueue: boolean;
  notices: Notices;
  edits: TrackEdits;
  /** Clean up song files, over Settings, checking. */
  openCleanUp: () => void;
  appendLog: (lines: string[]) => void;
};

/** How long a toast stays. */
const TOAST_MS = 4000;

type Open = { lib: string; song: UnsureSong };

/** Takes the songs; it says them when it may. */
export function useUnsureArtists({ folder, allTracks, downloading, inQueue, notices, edits, openCleanUp, appendLog }: UnsureArgs) {
  const [open, setOpen] = useState<readonly Open[]>([]);
  const queueEnded = useRef(0);
  const trackOf = (song: UnsureSong) => allTracks.find((t) => libraryKey(folder, t.path) === libraryKey(folder, song.path));

  const check = useEffectEvent((songs: readonly UnsureSong[]) => {
    if (songs.length > 1) return openCleanUp();
    const track = trackOf(songs[0]);
    if (!track) notices.notify({ text: "That song is no longer in the library" });
    else if (!stillUnsure(songs[0], track.artist)) notices.notify({ text: "That song has another artist now" });
    else edits.openTagEditor(track, { title: songs[0].title, artist: songs[0].artist });
  });

  const say = useEffectEvent(() => {
    setOpen([]);
    // Not another library's, nor one that is gone or was put right meanwhile.
    const here = new Map(open.filter((o) => o.lib === folder).map((o) => [o.song.path, o.song]));
    const songs = [...here.values()].filter((s) => stillUnsure(s, trackOf(s)?.artist));
    if (!songs.length) return;
    appendLog(songs.map((s) => `[titles] ${unsureLine(s)}`));
    notices.notify({ text: unsureText(songs), action: { label: "Check", onClick: () => check(songs) } });
  });

  useEffect(() => {
    if (!inQueue) return;
    return () => {
      queueEnded.current = Date.now();
    };
  }, [inQueue]);
  useEffect(() => {
    if (!open.length || downloading) return;
    const t = setTimeout(() => say(), Math.max(0, queueEnded.current + TOAST_MS - Date.now()));
    return () => clearTimeout(t);
  }, [open, downloading]);

  return useCallback((lib: string, songs: readonly UnsureSong[]) => {
    if (songs.length) setOpen((prev) => [...prev, ...songs.map((song) => ({ lib, song }))]);
  }, []);
}
