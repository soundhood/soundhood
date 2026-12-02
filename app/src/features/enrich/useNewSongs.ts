// "Enrich new downloads": after a download's files are filed they are looked up in the background, and what
// is sure is written as one change per download, with a toast that says what was added and an Undo. The host
// reads the switch itself; off, offline or with nothing found, nothing happens and nothing is said.
//
// The download never waits for a lookup. A write waits for the download: a file that changes while the helper
// runs would be taken for one of that download's own songs. So what was found is written when no download, no
// sync, no undo and no other write goes; in a queue that is the moment between two links, and the next link
// starts when that short write is over (`whenIdle`). A song that plays is written once it no longer does, and
// one whose file may still be arriving a few seconds later.
import { useEffect, useLayoutEffect, useRef } from "react";
import type { MutableRefObject } from "react";
import { invoke } from "@tauri-apps/api/core";
import { changeOf } from "../../coreIpc";
import type { Notices } from "../../hooks/useNotices";
import type { TrackEdits } from "../../hooks/useTrackEdits";
import { journaled } from "../../lib/journal";
import type { Setter, Track } from "../../lib/types";
import { ENRICHING_NEW, leftArriving, leftPlaying, newSongsText, type EnrichReport, type FoundSong, type Pick } from "./enrichWords";
import { plain, takeYears } from "./useEnrich";

/** What the downloads see of it: a download was filed; the short write that goes now, if one does. */
export type NewSongs = { filed: (lib: string, paths: string[]) => void; whenIdle: () => Promise<void> };
export const NO_NEW_SONGS: NewSongs = { filed: () => {}, whenIdle: () => Promise.resolve() };

type NewSongsArgs = {
  /** Filled in here, read by useDownloads (which is called before this hook). */
  newSongsRef: MutableRefObject<NewSongs>;
  /** Both switches, as the page knows them; the host decides. */
  wanted: boolean;
  folderRef: MutableRefObject<string>;
  busyRef: MutableRefObject<string>;
  notices: Notices;
  edits: TrackEdits;
  dlBusy: boolean;
  downloadTaken: () => boolean;
  syncBusy: boolean;
  syncingNow: () => boolean;
  devBusy: boolean;
  currentPath: string;
  currentPathRef: MutableRefObject<string>;
  setAllTracks: Setter<Track[]>;
  refreshLastChange: (lib?: string) => Promise<void>;
  appendLog: (lines: string[]) => void;
};

/** A file that may still be arriving is left alone for 10 s (the core's rule): then it is tried again. */
const AGAIN_MS = 11_000;
/** How often that is done. */
const TRIES = 5;

/** What was found for one download; `until`: what it waits for besides a free moment. */
type Group = { lib: string; picks: Pick[]; tries: number; until: "" | "playing" | "arriving" };

export function useNewSongs({
  newSongsRef,
  wanted,
  folderRef,
  busyRef,
  notices,
  edits,
  dlBusy,
  downloadTaken,
  syncBusy,
  syncingNow,
  devBusy,
  currentPath,
  currentPathRef,
  setAllTracks,
  refreshLastChange,
  appendLog,
}: NewSongsArgs) {
  // Downloads to look up, one after another; what was found and waits to be written.
  const toAsk = useRef<{ lib: string; paths: string[] }[]>([]);
  const asking = useRef(false);
  const toWrite = useRef<Group[]>([]);
  const writing = useRef<Promise<void> | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);

  async function ask() {
    if (asking.current) return;
    asking.current = true;
    for (let next = toAsk.current.shift(); next; next = toAsk.current.shift()) {
      try {
        const r = await invoke<{ songs: FoundSong[] }>("enrich_new", { args: { libraryDir: next.lib, paths: next.paths } });
        if (!r.songs.length || !wantedRef.current) continue;
        const picks = r.songs.map((s) => ({ path: s.path, year: !!s.year, album: !!s.album, lyrics: !!s.lyrics }));
        toWrite.current.push({ lib: next.lib, picks, tries: 0, until: "" });
        writeRef.current();
      } catch (err) {
        // Not the download's failure, and nothing the user asked for just now: the log keeps it.
        appendLog([`[enrich] new songs were not looked up: ${plain(err)}`]);
      }
    }
    asking.current = false;
  }

  async function writeGroup(g: Group): Promise<void> {
    let report: EnrichReport;
    try {
      const { value } = await journaled<EnrichReport>("enrich_apply", {
        args: { libraryDir: g.lib, picks: g.picks, fresh: true, playing: currentPathRef.current || null },
      });
      report = value;
    } catch (err) {
      appendLog([`[enrich] new songs were not enriched: ${plain(err)}`]);
      return;
    }
    // Their lyrics, files of their own, are done; the songs' own files come later.
    const later = (paths: string[], tries: number, until: Group["until"]) => {
      const picks = g.picks.filter((p) => paths.includes(p.path)).map((p) => ({ ...p, lyrics: false }));
      if (picks.length) toWrite.current.push({ lib: g.lib, picks, tries, until });
    };
    const playing = leftPlaying(report);
    const arriving = leftArriving(report);
    later(playing, g.tries, "playing");
    if (arriving.length && g.tries < TRIES) {
      later(arriving, g.tries + 1, "arriving");
      clearTimeout(timer.current);
      timer.current = setTimeout(() => release("arriving"), AGAIN_MS);
    }
    const waits = new Set([...playing, ...arriving]);
    appendLog([
      ...report.skipped.filter((s) => !waits.has(s.path)).map((s) => `[enrich] ${s.path}: ${s.reason}`),
      ...report.failed.map((f) => `[enrich] ${f.path}: ${f.error}`),
    ]);
    const change = changeOf(report);
    if (change) notices.undoable(newSongsText(report.enriched), [change]);
  }

  /** What waited for this is ready now. */
  function release(what: Group["until"]) {
    toWrite.current = toWrite.current.map((g) => (g.until === what ? { ...g, until: "" } : g));
    writeRef.current();
  }

  /** Writes what is ready, if nothing else writes, downloads or syncs at this moment. */
  function write() {
    const free = !busyRef.current && !edits.busyNow() && !downloadTaken() && !syncingNow() && !devBusy;
    if (writing.current || !free) return;
    // Another library is open: a lookup over its songs finds the same again.
    const here = toWrite.current.filter((g) => g.lib === folderRef.current);
    const now = here.filter((g) => !g.until);
    toWrite.current = here.filter((g) => g.until);
    if (!now.length) return;
    busyRef.current = ENRICHING_NEW;
    const lib = now[0].lib;
    writing.current = (async () => {
      for (const g of now) await writeGroup(g);
      busyRef.current = "";
      writing.current = null;
    })();
    void writing.current.then(async () => {
      writeRef.current(); // found meanwhile
      await takeYears(lib, folderRef, setAllTracks);
      await refreshLastChange(lib);
    });
  }

  const writeRef = useRef(write);
  const askRef = useRef(ask);
  const releaseRef = useRef(release);
  const wantedRef = useRef(wanted);
  useLayoutEffect(() => {
    writeRef.current = write;
    askRef.current = ask;
    releaseRef.current = release;
    wantedRef.current = wanted;
  });
  useLayoutEffect(() => {
    newSongsRef.current = {
      filed: (lib, paths) => {
        if (!wantedRef.current || !paths.length) return;
        toAsk.current.push({ lib, paths });
        void askRef.current();
      },
      whenIdle: () => writing.current ?? Promise.resolve(),
    };
    const timers = timer;
    return () => clearTimeout(timers.current);
  }, [newSongsRef]);

  // What stood in the way may be over now.
  const othersBusy = dlBusy || syncBusy || edits.writing || edits.undoBusy || devBusy;
  useEffect(() => {
    if (!othersBusy) writeRef.current();
  }, [othersBusy]);
  useEffect(() => releaseRef.current("playing"), [currentPath]);
  useEffect(() => {
    if (wanted) return;
    // Switched off: nothing that waits is written any more.
    toAsk.current = [];
    toWrite.current = [];
    clearTimeout(timer.current);
  }, [wanted]);
}
