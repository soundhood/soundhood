// "Clean up and enrich new downloads": after a download's files are filed they are looked up in the background, and
// what is sure (the right title and artist, and what they lack) is written as one change per download, with a toast that
// says what was corrected and added and an Undo. The host reads the switch itself; off, offline or with nothing found,
// nothing is written. Songs whose enrichment was undone before are left out, there too.
//
// A song whose artist may be wrong (download_titles: `unsure`) never ends in silence: what the lookup does not settle, or
// what could not be written, goes to `sayUnsure`, at once when the setting is off (useUnsureArtists.ts).
//
// The download never waits for a lookup. A write waits until nothing else works on song files: a download, a check
// of Proton Drive, an undo, another write. In a queue that is the moment between two links, and the next link starts
// when that short write is over (`whenIdle`): a download that waits holds its slot, so no second write goes first. A
// write also waits until the files are old enough that the core does not take them for still arriving, so that a
// download is one change and one toast. A song that plays gets its lyrics then and the rest, as part of the same
// change, once it no longer plays.
import { useEffect, useLayoutEffect, useRef } from "react";
import type { MutableRefObject } from "react";
import { invoke } from "@tauri-apps/api/core";
import { changeOf, libraryKey } from "../../coreIpc";
import type { Notices } from "../../hooks/useNotices";
import type { TrackEdits } from "../../hooks/useTrackEdits";
import { journaled } from "../../lib/journal";
import { takeWritten } from "../../lib/takeWritten";
import type { Setter, Track } from "../../lib/types";
import { correctedLines, ENRICHING_NEW, leftArriving, leftPlaying, newSongsText, notReached, renamed, type EnrichReport, type FoundSong, type Pick } from "./enrichWords";
import { leftUnsure, type NewFound, type UnsureSong } from "./unsureWords";
import { plain } from "./useEnrich";

type SayUnsure = (lib: string, songs: readonly UnsureSong[]) => void;
/**
 * What the downloads see of it: a download was filed, with its songs whose artist may be wrong; such songs that are not
 * looked up; the short write that goes now, if one does.
 */
export type NewSongs = { filed: (lib: string, paths: string[], unsure: readonly UnsureSong[]) => void; unsure: SayUnsure; whenIdle: () => Promise<void> };
export const NO_NEW_SONGS: NewSongs = { filed: () => {}, unsure: () => {}, whenIdle: () => Promise.resolve() };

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
  checkingNow: () => boolean;
  devBusy: boolean;
  currentPath: string;
  currentPathRef: MutableRefObject<string>;
  setAllTracks: Setter<Track[]>;
  refreshLastChange: (lib?: string) => Promise<void>;
  appendLog: (lines: string[]) => void;
  /** Songs whose artist may be wrong, for the user to look at (useUnsureArtists). */
  sayUnsure: SayUnsure;
};

/** A file that may still be arriving is left alone for 10 s (the core's rule). */
const SETTLED_MS = 11_000;
/** How often one that still was is tried again. */
const TRIES = 5;

/**
 * What was found for one download: written from `at` on, once no song of it plays if it waits for that (`playing`).
 * `songs`: as they are, by path; `unsure`: those whose artist may be wrong and will be put right; `batch`: the change it
 * goes on with.
 */
type Group = {
  lib: string;
  picks: Pick[];
  songs: ReadonlyMap<string, FoundSong>;
  unsure: readonly UnsureSong[];
  tries: number;
  at: number;
  playing: boolean;
  batch: string | null;
};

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
  checkingNow,
  devBusy,
  currentPath,
  currentPathRef,
  setAllTracks,
  refreshLastChange,
  appendLog,
  sayUnsure,
}: NewSongsArgs) {
  // Downloads to look up, one after another; what was found and waits to be written.
  const toAsk = useRef<{ lib: string; paths: string[]; unsure: readonly UnsureSong[]; at: number }[]>([]);
  const asking = useRef(false);
  const toWrite = useRef<Group[]>([]);
  const writing = useRef<Promise<void> | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);

  async function ask() {
    if (asking.current) return;
    asking.current = true;
    const left: { lib: string; songs: readonly UnsureSong[] }[] = [];
    for (let next = toAsk.current.shift(); next; next = toAsk.current.shift()) {
      let open = next.unsure;
      try {
        const r = await invoke<NewFound>("enrich_new", { args: { libraryDir: next.lib, paths: next.paths } });
        const go = wantedRef.current;
        open = leftUnsure(next.lib, next.unsure, r, go);
        const picks = r.songs.map((s) => ({ path: s.path, names: !!s.names?.sure, year: !!s.year, album: !!s.album, genre: !!s.genre, lyrics: !!s.lyrics }));
        if (go && picks.length) {
          const unsure = next.unsure.filter((s) => !open.includes(s));
          const songs = new Map(r.songs.map((s) => [s.path, s]));
          toWrite.current.push({ lib: next.lib, picks, songs, unsure, tries: 0, at: next.at + SETTLED_MS, playing: false, batch: null });
          writeRef.current();
        }
      } catch (err) {
        // Not the download's failure, and nothing the user asked for just now: the log keeps it.
        appendLog([`[enrich] new songs were not looked up: ${plain(err)}`]);
      }
      left.push({ lib: next.lib, songs: open });
    }
    asking.current = false;
    for (const l of left) sayUnsureRef.current(l.lib, l.songs);
  }

  /** Hands back the songs whose title and artist it wrote. */
  async function writeGroup(g: Group): Promise<string[]> {
    let report: EnrichReport;
    try {
      const { value } = await journaled<EnrichReport>("enrich_apply", {
        args: { libraryDir: g.lib, picks: g.picks, fresh: true, playing: currentPathRef.current || null, ...(g.batch ? { batch: g.batch } : {}) },
      });
      report = value;
    } catch (err) {
      appendLog([`[enrich] new songs were not enriched: ${plain(err)}`]);
      sayUnsureRef.current(g.lib, g.unsure);
      return [];
    }
    const batch = report.applied.length ? report.batch : g.batch;
    const names = renamed(report.enriched);
    let open = g.unsure.filter((s) => !names.some((p) => libraryKey(g.lib, p) === libraryKey(g.lib, s.path)));
    const again = (picks: Pick[], more: Partial<Group>) => {
      if (!picks.length) return;
      const unsure = open.filter((s) => picks.some((p) => libraryKey(g.lib, p.path) === libraryKey(g.lib, s.path)));
      open = open.filter((s) => !unsure.includes(s));
      toWrite.current.push({ ...g, batch, picks, unsure, ...more });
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
      ...correctedLines(report.enriched, g.songs),
      ...report.skipped.filter((s) => !waits.has(s.path)).map((s) => `[enrich] ${s.path}: ${s.reason}`),
      ...report.failed.map((f) => `[enrich] ${f.path}: ${f.error}`),
    ]);
    const change = changeOf(report);
    if (change) notices.undoable(newSongsText(report.enriched, new Map([...g.songs].map(([p, s]) => [p, s.title]))), [change]);
    // Found, but not written (a file that cannot be changed): said after all.
    sayUnsureRef.current(g.lib, open);
    return names;
  }

  /** Writes what is ready, if nothing else writes, downloads or checks at this moment. */
  function write() {
    const free = !busyRef.current && !edits.busyNow() && !downloadTaken() && !checkingNow() && !devBusy;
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
    const names: string[] = [];
    writing.current = (async () => {
      for (const g of now) names.push(...(await writeGroup(g)));
      busyRef.current = "";
      writing.current = null;
    })();
    void writing.current.then(async () => {
      writeRef.current(); // found meanwhile
      await takeWritten(lib, folderRef, setAllTracks, names);
      await refreshLastChange(lib);
    });
  }

  /** A download was filed. */
  function filed(lib: string, paths: string[], unsure: readonly UnsureSong[]) {
    if (!wantedRef.current || !paths.length) return sayUnsure(lib, unsure);
    toAsk.current.push({ lib, paths, unsure, at: Date.now() });
    void askRef.current();
  }

  const writeRef = useRef(write);
  const askRef = useRef(ask);
  const filedRef = useRef(filed);
  const wantedRef = useRef(wanted);
  const sayUnsureRef = useRef(sayUnsure);
  useLayoutEffect(() => {
    writeRef.current = write;
    askRef.current = ask;
    filedRef.current = filed;
    wantedRef.current = wanted;
    sayUnsureRef.current = sayUnsure;
  });
  useLayoutEffect(() => {
    newSongsRef.current = {
      filed: (lib, paths, unsure) => filedRef.current(lib, paths, unsure),
      unsure: (lib, songs) => sayUnsureRef.current(lib, songs),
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
    if (wanted) return;
    // Switched off: nothing that waits is written any more, and what may be wrong is said.
    for (const g of [...toAsk.current, ...toWrite.current]) sayUnsureRef.current(g.lib, g.unsure);
    toAsk.current = [];
    toWrite.current = [];
    clearTimeout(timer.current);
  }, [wanted]);
}
