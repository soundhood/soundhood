// "Enrich new downloads": after a download's files are filed they are looked up in the background, and what
// is sure is written as one change per download, with a toast that says what was added and an Undo. The host
// reads the switch itself; off, offline or with nothing found, nothing happens and nothing is said. Songs whose
// enrichment was undone before are left out, there too.
//
// The download never waits for a lookup. A write waits until nothing else works on song files: a download, a sync,
// an undo, another write. In a queue that is the moment between two links, and the next link starts when that short
// write is over (`whenIdle`): a download that waits holds its slot, so no second write goes first. A write also
// waits until the files are old enough that the core does not take them for still arriving, so that a download is
// one change and one toast. A song that plays gets its lyrics then and the rest, as part of the same change, once
// it no longer plays.
//
// The phone: a song that a sync took up before it was enriched gets its lyrics only. The sync would see another size
// next time and bring the plain file back.
import { useEffect, useLayoutEffect, useRef } from "react";
import type { MutableRefObject } from "react";
import { invoke } from "@tauri-apps/api/core";
import { changeOf } from "../../coreIpc";
import type { Notices } from "../../hooks/useNotices";
import type { TrackEdits } from "../../hooks/useTrackEdits";
import { journaled } from "../../lib/journal";
import { takeWritten } from "../../lib/takeWritten";
import type { Setter, Track } from "../../lib/types";
import { ENRICHING_NEW, leftArriving, leftPlaying, newSongsText, notReached, type EnrichReport, type FoundSong, type Pick } from "./enrichWords";
import { plain } from "./useEnrich";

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

/** A file that may still be arriving is left alone for 10 s (the core's rule). */
const SETTLED_MS = 11_000;
/** How often one that still was is tried again. */
const TRIES = 5;

/**
 * What was found for one download: written from `at` on, once no song of it plays if it waits for that (`playing`).
 * `batch`: the change it goes on with.
 */
type Group = { lib: string; picks: Pick[]; tries: number; at: number; playing: boolean; batch: string | null };

/** Nothing that would change a song's own file. */
const lyricsOnly = (picks: Pick[]): Pick[] => picks.filter((p) => p.lyrics).map((p) => ({ ...p, year: false, album: false, genre: false }));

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
  const toAsk = useRef<{ lib: string; paths: string[]; at: number; syncs: number }[]>([]);
  const asking = useRef(false);
  const toWrite = useRef<Group[]>([]);
  const writing = useRef<Promise<void> | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  // Syncs begun so far: what was filed under a smaller number has been taken up by one.
  const syncs = useRef(0);

  async function ask() {
    if (asking.current) return;
    asking.current = true;
    for (let next = toAsk.current.shift(); next; next = toAsk.current.shift()) {
      try {
        const r = await invoke<{ songs: FoundSong[] }>("enrich_new", { args: { libraryDir: next.lib, paths: next.paths } });
        if (!wantedRef.current) continue;
        const all = r.songs.map((s) => ({ path: s.path, year: !!s.year, album: !!s.album, genre: !!s.genre, lyrics: !!s.lyrics }));
        const picks = next.syncs === syncs.current ? all : lyricsOnly(all);
        if (picks.length) toWrite.current.push({ lib: next.lib, picks, tries: 0, at: next.at + SETTLED_MS, playing: false, batch: null });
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
        args: { libraryDir: g.lib, picks: g.picks, fresh: true, playing: currentPathRef.current || null, ...(g.batch ? { batch: g.batch } : {}) },
      });
      report = value;
    } catch (err) {
      appendLog([`[enrich] new songs were not enriched: ${plain(err)}`]);
      return;
    }
    const batch = report.applied.length ? report.batch : g.batch;
    const again = (picks: Pick[], more: Partial<Group>) => {
      if (picks.length) toWrite.current.push({ ...g, batch, picks, ...more });
    };
    const of = (paths: string[]) => g.picks.filter((p) => paths.includes(p.path));
    const playing = leftPlaying(report);
    const arriving = leftArriving(report);
    // Their lyrics, files of their own, are done; the songs' own files come later.
    const without = (picks: Pick[]) => picks.map((p) => ({ ...p, lyrics: false }));
    again(without(of(playing)), { playing: true });
    if (g.tries < TRIES) again(without(of(arriving)), { tries: g.tries + 1, at: Date.now() + SETTLED_MS });
    if (report.stopped) again(of(notReached(report, g.picks)), {});
    const waits = new Set([...playing, ...arriving]);
    appendLog([
      ...report.skipped.filter((s) => !waits.has(s.path)).map((s) => `[enrich] ${s.path}: ${s.reason}`),
      ...report.failed.map((f) => `[enrich] ${f.path}: ${f.error}`),
    ]);
    const change = changeOf(report);
    if (change) notices.undoable(newSongsText(report.enriched), [change]);
  }

  /** Writes what is ready, if nothing else writes, downloads or syncs at this moment. */
  function write() {
    const free = !busyRef.current && !edits.busyNow() && !downloadTaken() && !syncingNow() && !devBusy;
    if (writing.current || !free) return;
    // Another library is open: a lookup over its songs finds the same again.
    const here = toWrite.current.filter((g) => g.lib === folderRef.current);
    const ready = (g: Group) => !g.playing && g.at <= Date.now();
    const now = here.filter(ready);
    toWrite.current = here.filter((g) => !ready(g));
    const next = Math.min(...toWrite.current.filter((g) => !g.playing).map((g) => g.at));
    clearTimeout(timer.current);
    if (Number.isFinite(next)) timer.current = setTimeout(() => writeRef.current(), Math.max(0, next - Date.now()) + 10);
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
      await takeWritten(lib, folderRef, setAllTracks);
      await refreshLastChange(lib);
    });
  }

  /** A download was filed. A sync that goes may be taking it up this moment. */
  function filed(lib: string, paths: string[]) {
    if (!wantedRef.current || !paths.length) return;
    toAsk.current.push({ lib, paths, at: Date.now(), syncs: syncingNow() ? -1 : syncs.current });
    void askRef.current();
  }

  /** A sync takes the songs up as they are now. */
  function synced() {
    if (!syncingNow()) return;
    syncs.current++;
    toWrite.current = toWrite.current.map((g) => ({ ...g, picks: lyricsOnly(g.picks) })).filter((g) => g.picks.length);
  }

  const writeRef = useRef(write);
  const askRef = useRef(ask);
  const filedRef = useRef(filed);
  const syncedRef = useRef(synced);
  const wantedRef = useRef(wanted);
  useLayoutEffect(() => {
    writeRef.current = write;
    askRef.current = ask;
    filedRef.current = filed;
    syncedRef.current = synced;
    wantedRef.current = wanted;
  });
  useLayoutEffect(() => {
    newSongsRef.current = {
      filed: (lib, paths) => filedRef.current(lib, paths),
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
  useEffect(() => {
    toWrite.current = toWrite.current.map((g) => ({ ...g, playing: false }));
    writeRef.current();
  }, [currentPath]);
  useEffect(() => {
    if (syncBusy) syncedRef.current();
  }, [syncBusy]);
  useEffect(() => {
    if (wanted) return;
    // Switched off: nothing that waits is written any more.
    toAsk.current = [];
    toWrite.current = [];
    clearTimeout(timer.current);
  }, [wanted]);
}
