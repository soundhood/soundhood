// "Clean up song files" (Settings, Song tools): the scan, the choice of kinds and titles, the run and its report.
// While a run goes nothing else writes: it holds the same turn as a tag edit or a delete
// (startWriting), and `busyRef` keeps downloads, sync and Undo from starting (App.tsx hands it to
// them). It does not start while one of those runs (`blocked` says which). How far it is lives outside
// React state (cleanProgress). The song that plays is
// left for last: the player lets go of it, it is cleaned alone in the same batch, and it plays on
// where it was. The report is the one every tier-1 write ends in, with Undo this batch.
import { useCallback, useEffect, useRef, useState } from "react";
import type { MutableRefObject } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { libraryKey, type ChangeSummary } from "../../coreIpc";
import type { TrackEdits } from "../../hooks/useTrackEdits";
import { arriving } from "../../lib/arriving";
import { journaled } from "../../lib/journal";
import { takeWritten } from "../../lib/takeWritten";
import type { HeldPlayback, Setter, Track } from "../../lib/types";
import { cleanProgress, type CleanProgress } from "./cleanProgress";
import { CLEANING, cleanOutcome, filesToClean, joinReports, PLAYING_NOW, type CleanKind, type CleanReport, type CleanScan } from "./cleanWords";
import { ticksAfter } from "./titleWords";

export type Clean = ReturnType<typeof useClean>;

/** Where the sheet is: its first page, checking, the choice, cleaning. */
export type CleanStep = "start" | "scanning" | "choose" | "cleaning";

type CleanArgs = {
  folderRef: MutableRefObject<string>;
  /** Why nothing else may start now, "" when it may (App's; downloads, the Proton Drive check and Undo look at it). */
  busyRef: MutableRefObject<string>;
  edits: TrackEdits;
  dlBusy: boolean;
  syncBusy: boolean;
  devBusy: boolean;
  /** The newest change on record: a choice kept while the sheet is closed holds only until the next one. */
  lastChange: ChangeSummary | null;
  setAllTracks: Setter<Track[]>;
  currentPathRef: MutableRefObject<string>;
  releasePlayingTrack: (path: string) => HeldPlayback | null;
  reloadHeldTrack: (held: HeldPlayback, path: string) => Promise<void>;
  refreshLastChange: (lib?: string) => Promise<void>;
  appendLog: (lines: string[]) => void;
};

/** An error as one plain line. */
const plain = (err: unknown) => String(err).split("\n")[0].slice(0, 200);

export function useClean({
  folderRef,
  busyRef,
  edits,
  dlBusy,
  syncBusy,
  devBusy,
  lastChange,
  setAllTracks,
  currentPathRef,
  releasePlayingTrack,
  reloadHeldTrack,
  refreshLastChange,
  appendLog,
}: CleanArgs) {
  const [open, setOpen] = useState(false);
  const [step, setStep] = useState<CleanStep>("start");
  const [scan, setScan] = useState<CleanScan | null>(null);
  const [chosen, setChosen] = useState<ReadonlySet<CleanKind>>(new Set());
  // The titles that are ticked, by the path of their song.
  const [ticked, setTicked] = useState<ReadonlySet<string>>(new Set());
  const [agreed, setAgreed] = useState(false);
  const [stopping, setStopping] = useState(false);
  const [error, setError] = useState<{ title: string; detail: string } | null>(null);
  // The newest clean-up that can still be undone, whatever came after it.
  const [last, setLast] = useState<ChangeSummary | null>(null);
  // Which opening a scan belongs to: one that ends after the sheet closed is nobody's.
  const turn = useRef(0);
  const stepRef = useRef<CleanStep>("start");
  const stopRef = useRef(false);
  // Ticks set by hand are work: closed by a tap beside the sheet, Esc or its X, the choice is there when it opens again.
  const touched = useRef(false);
  const kept = useRef<{ lib: string; change: string } | null>(null);
  const change = lastChange?.batch ?? "";
  function goTo(next: CleanStep) {
    stepRef.current = next;
    setStep(next);
  }

  useEffect(() => {
    let un: (() => void) | undefined;
    let live = true;
    listen<CleanProgress>("clean:progress", (e) => cleanProgress.set(e.payload))
      .then((u) => (live ? (un = u) : u()))
      .catch(() => {});
    return () => {
      live = false;
      un?.();
    };
  }, []);

  // What "Last clean-up" offers: read when the sheet opens, and again when its first page comes back (a
  // run that ended in an error may have cleaned some songs) and after an undo.
  const undoBusy = edits.undoBusy;
  const atStart = step === "start";
  useEffect(() => {
    const lib = folderRef.current;
    if (!open || !atStart || undoBusy || !lib) return;
    let live = true;
    invoke<ChangeSummary | null>("clean_last", { libraryDir: lib })
      .then((c) => live && setLast(c))
      .catch(() => live && setLast(null));
    return () => {
      live = false;
    };
  }, [open, atStart, undoBusy, folderRef]);

  /** Why a run cannot start now; "" when it can. */
  const blocked = dlBusy
    ? "A download is running. Cleaning can start when it has ended."
    : syncBusy
      ? "Proton Drive is in use. Cleaning can start when that has ended."
      : edits.writing || undoBusy || devBusy
        ? "Another change is being written. Cleaning can start when it has ended."
        : "";

  function openSheet() {
    const lib = folderRef.current;
    if (!lib || stepRef.current === "cleaning") return;
    const same = kept.current?.lib === lib && kept.current.change === change;
    kept.current = null;
    if (same && stepRef.current === "choose") {
      setOpen(true);
      return;
    }
    turn.current++;
    goTo("start");
    setScan(null);
    setError(null);
    setAgreed(false);
    setLast(null);
    setOpen(true);
  }

  /** `before`: ticks set by hand in an earlier check, which stay. */
  async function check(before: { scan: CleanScan; chosen: ReadonlySet<CleanKind>; ticked: ReadonlySet<string> } | null = null) {
    const lib = folderRef.current;
    if (!lib || stepRef.current !== "start") return;
    const mine = ++turn.current;
    goTo("scanning");
    setError(null);
    setAgreed(false);
    setStopping(false);
    cleanProgress.reset();
    try {
      const found = await invoke<CleanScan>("clean_scan", { libraryDir: lib });
      if (turn.current !== mine) return;
      if (found.stopped) {
        goTo("start");
        return;
      }
      // A song that is still arriving gets its title when its download has ended.
      const titles = found.titles.filter((t) => !arriving.has(lib, t.path));
      setScan({ ...found, titles });
      const unticked = new Set(before?.scan.kinds.map((k) => k.kind).filter((k) => !before.chosen.has(k)));
      setChosen(new Set(found.kinds.map((k) => k.kind).filter((k) => !unticked.has(k))));
      setTicked(ticksAfter(titles, before && { titles: before.scan.titles, ticked: before.ticked }));
      touched.current = before !== null;
      goTo("choose");
    } catch (err) {
      if (turn.current !== mine) return;
      setError({ title: "The files could not be checked", detail: plain(err) });
      goTo("start");
    }
  }

  /**
   * Opens it on a new check, since an earlier one lacks the songs that came since; ticks set by hand there stay. While
   * it checks or cleans it is open already, and stays as it is.
   */
  function openAndCheck() {
    const lib = folderRef.current;
    if (!lib || stepRef.current === "cleaning" || stepRef.current === "scanning") return;
    const waiting = stepRef.current === "choose" && touched.current && (kept.current?.lib ?? lib) === lib;
    const before = waiting && scan ? { scan, chosen, ticked } : null;
    kept.current = null;
    turn.current++;
    goTo("start");
    openSheet();
    void check(before);
  }

  function toggle(kind: CleanKind, on: boolean) {
    touched.current = true;
    setChosen((prev) => {
      const next = new Set(prev);
      if (on) next.add(kind);
      else next.delete(kind);
      return next;
    });
  }

  // The same function every time, so that a row of a long list is drawn again only when its own tick changes.
  const tickTitles = useCallback((paths: readonly string[], on: boolean) => {
    touched.current = true;
    setTicked((prev) => {
      const next = new Set(prev);
      for (const p of paths) {
        if (on) next.add(p);
        else next.delete(p);
      }
      return next;
    });
  }, []);

  function stop() {
    stopRef.current = true;
    setStopping(true);
    invoke("clean_stop").catch(() => {});
  }

  /** Cancel: a check stops with the sheet; a run stops first and ends in its report. */
  function cancel() {
    if (stepRef.current === "cleaning") {
      stop();
      return;
    }
    if (stepRef.current === "scanning") invoke("clean_stop").catch(() => {});
    turn.current++;
    goTo("start");
    setOpen(false);
  }

  /** The X, Esc, a tap beside the sheet: like Cancel, but ticks set by hand stay. */
  function close() {
    if (stepRef.current !== "choose" || !touched.current) {
      cancel();
      return;
    }
    kept.current = { lib: folderRef.current, change };
    setAgreed(false);
    setOpen(false);
  }

  async function runOn(lib: string, what: { kinds: CleanKind[]; titles: string[] }, more: Record<string, unknown>): Promise<CleanReport> {
    const { value } = await journaled<CleanReport>("clean_run", { args: { libraryDir: lib, ...what, ...more } });
    return value;
  }

  async function run() {
    const lib = folderRef.current;
    if (!lib || !scan || stepRef.current !== "choose" || !agreed || filesToClean(scan, chosen, ticked) === 0 || blocked) return;
    if (!edits.startWriting()) return;
    busyRef.current = CLEANING;
    stopRef.current = false;
    goTo("cleaning");
    setError(null);
    setStopping(false);
    cleanProgress.reset();
    const what = {
      kinds: scan.kinds.map((k) => k.kind).filter((k) => chosen.has(k)),
      titles: scan.titles.map((t) => t.path).filter((p) => ticked.has(p)),
    };
    const parts: CleanReport[] = [];
    let failure = "";
    try {
      const playing = currentPathRef.current;
      const first = await runOn(lib, what, { playing: playing || null });
      parts.push(first);
      // The song that played when the run came to it: now the player lets go of it for a moment.
      const key = playing ? libraryKey(lib, playing) : "";
      const left = key && first.skipped.some((s) => s.reason === PLAYING_NOW && libraryKey(lib, s.path) === key);
      if (left && !first.aborted && !stopRef.current) {
        const held = releasePlayingTrack(playing);
        try {
          parts.push(await runOn(lib, what, { only: [playing], batch: first.batch }));
        } finally {
          if (held) await reloadHeldTrack(held, playing);
        }
      }
    } catch (err) {
      failure = plain(err);
    }
    busyRef.current = "";
    edits.endWriting();
    // The new titles, and the genres without those that went, show at once, also after a run that ended half way.
    await takeWritten(lib, folderRef, setAllTracks, what.titles);
    await refreshLastChange(lib);
    if (parts.length === 0) {
      setError({ title: "The clean-up stopped with an error", detail: `${failure}. Check files again to see what is left to do.` });
      goTo("start");
      return;
    }
    const whole = parts.reduce(joinReports);
    const out = cleanOutcome(whole, parts);
    if (failure) out.reasons.push(`1 failed: ${failure}`);
    appendLog([`[clean] ${out.title}`, ...out.reasons.map((r) => `[clean] ${r}`)]);
    turn.current++;
    goTo("start");
    setOpen(false);
    edits.showReport(out);
  }

  return {
    open,
    step,
    scan,
    chosen,
    ticked,
    agreed,
    stopping,
    error,
    last,
    blocked,
    openSheet,
    openAndCheck,
    close,
    cancel,
    check,
    toggle,
    tickTitles,
    setAgreed,
    stop,
    run,
  };
}
