// "Enrich songs" (Settings, Tools): what the songs lack, a lookup over the library, its results in groups with
// a tick per song, and the writes, which end in the report every tier-1 write ends in.
// The lookup is the host's and goes on when the sheet closes (a toast says so, and another one when it is
// done); its results stay in the host until they are written or discarded, also after a restart. It only reads,
// so anything else may run beside it. The writes are like a clean-up's: they hold the turn of a tag edit
// (startWriting), `busyRef` keeps downloads, sync and Undo from starting meanwhile, they do not start while
// one of those runs (`blocked` says which), and the song that plays is written last, in the same change.
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import type { MutableRefObject } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { libraryKey, type ChangeSummary } from "../../coreIpc";
import type { Notices } from "../../hooks/useNotices";
import type { TrackEdits } from "../../hooks/useTrackEdits";
import { journaled } from "../../lib/journal";
import { withDetails } from "../../lib/details";
import { sameFolder } from "../../testLibrary";
import type { HeldPlayback, Setter, Track } from "../../lib/types";
import type { CleanProgress } from "../clean/cleanProgress";
import { lookProgress, lookupProgress, NO_LOOKUP, writeProgress } from "./enrichProgress";
import {
  countsLine,
  endedText,
  ENRICHING,
  enrichOutcome,
  groupsOf,
  joinEnrich,
  leftPlaying,
  picksOf,
  tickedAtFirst,
  type Choice,
  type EndedNote,
  type EnrichLook,
  type EnrichReport,
  type EnrichState,
  type Found,
  type LookupProgress,
  type Pick,
} from "./enrichWords";

export type Enrich = ReturnType<typeof useEnrich>;

/** Where the sheet is: what to look up, looking up, the results, writing. */
export type EnrichStep = "start" | "asking" | "found" | "writing";

type EnrichArgs = {
  folder: string;
  folderRef: MutableRefObject<string>;
  /** Why nothing else may start now, "" when it may (App's). */
  busyRef: MutableRefObject<string>;
  notices: Notices;
  edits: TrackEdits;
  dlBusy: boolean;
  syncBusy: boolean;
  devBusy: boolean;
  openSettings: () => void;
  setAllTracks: Setter<Track[]>;
  currentPathRef: MutableRefObject<string>;
  releasePlayingTrack: (path: string) => HeldPlayback | null;
  reloadHeldTrack: (held: HeldPlayback, path: string) => Promise<void>;
  refreshLastChange: (lib?: string) => Promise<void>;
  appendLog: (lines: string[]) => void;
  /** Online lookups are on. */
  lookups: boolean;
};

/** An error as one plain line. */
export const plain = (err: unknown) => String(err).split("\n")[0].slice(0, 200);

/** The list as the index has it now, its years and genres taken over: what was written shows without a scan. */
export async function takeWritten(lib: string, folderRef: MutableRefObject<string>, setAllTracks: Setter<Track[]>) {
  try {
    const tracks = await invoke<Track[]>("list_tracks", { dir: lib });
    if (folderRef.current === lib) setAllTracks((prev) => withDetails(prev, tracks, true));
  } catch {
    /* the next scan brings them */
  }
}

export function useEnrich({
  folder,
  folderRef,
  busyRef,
  notices,
  edits,
  dlBusy,
  syncBusy,
  devBusy,
  openSettings,
  setAllTracks,
  currentPathRef,
  releasePlayingTrack,
  reloadHeldTrack,
  refreshLastChange,
  appendLog,
  lookups,
}: EnrichArgs) {
  const [open, setOpen] = useState(false);
  const [step, setStep] = useState<EnrichStep>("start");
  const [look, setLook] = useState<EnrichLook | null>(null);
  const [choice, setChoice] = useState<Choice>({ years: true, albums: true, genres: true, lyrics: true, recheck: false });
  const [found, setFound] = useState<Found | null>(null);
  const [ticked, setTicked] = useState<ReadonlySet<string>>(new Set());
  const [last, setLast] = useState<ChangeSummary | null>(null);
  const [stopping, setStopping] = useState(false);
  const [error, setError] = useState<{ title: string; detail: string } | null>(null);
  // A lookup runs over the library on screen.
  const [running, setRunning] = useState(false);
  const turn = useRef(0);
  const stepRef = useRef<EnrichStep>("start");
  const openRef = useRef(false);
  const stopRef = useRef(false);
  const runningRef = useRef(false);
  function goTo(next: EnrichStep) {
    stepRef.current = next;
    setStep(next);
  }
  function show(on: boolean) {
    openRef.current = on;
    setOpen(on);
  }
  function runs(on: boolean) {
    runningRef.current = on;
    setRunning(on);
  }

  const groups = useMemo(() => (found ? groupsOf(found) : []), [found]);
  /** What the ticks ask for, one entry per song. */
  const picks = useMemo(() => picksOf(groups, ticked), [groups, ticked]);
  function takeFound(next: Found | null, keepTicks = false) {
    setFound(next);
    if (!keepTicks) setTicked(next ? tickedAtFirst(groupsOf(next)) : new Set());
  }

  const undoBusy = edits.undoBusy;
  /** Why nothing can be written now; "" when it can. */
  const blocked = dlBusy
    ? "A download is running. Writing can start when it has ended."
    : syncBusy
      ? "A sync is running. Writing can start when it has ended."
      : edits.writing || undoBusy || devBusy
        ? "Another change is being written. Writing can start when it has ended."
        : "";

  /** The newest state from the host, for the library on screen. */
  async function readState(lib: string): Promise<EnrichState | null> {
    try {
      return await invoke<EnrichState>("enrich_state", { libraryDir: lib });
    } catch (err) {
      if (openRef.current) setError({ title: "The songs could not be looked at", detail: plain(err) });
      return null;
    }
  }

  /** What the songs lack, and results that wait from before a restart. */
  async function lookAtSongs(lib: string, mine: number) {
    lookProgress.reset();
    try {
      const seen = await invoke<EnrichLook>("enrich_look", { libraryDir: lib });
      if (turn.current !== mine || seen.stopped) return;
      setLook(seen);
      if (seen.found && stepRef.current === "start") {
        takeFound(seen.found);
        goTo("found");
      }
    } catch (err) {
      if (turn.current === mine) setError({ title: "The songs could not be looked at", detail: plain(err) });
    }
  }

  /** Opens on what there is: a lookup that runs, results that wait, or the first page. */
  async function openSheet() {
    const lib = folderRef.current;
    if (!lib || openRef.current) return;
    const mine = ++turn.current;
    show(true);
    goTo("start");
    setError(null);
    setLook(null);
    setStopping(false);
    const state = await readState(lib);
    if (turn.current !== mine || !state) return;
    setLast(state.last);
    if (state.running) {
      lookupProgress.set(state.running);
      runs(true);
      goTo("asking");
      return;
    }
    if (state.found?.songs.length) {
      takeFound(state.found);
      goTo("found");
      return;
    }
    void lookAtSongs(lib, mine);
  }

  /** The first page, with what the songs lack read again. */
  function startPage() {
    const lib = folderRef.current;
    const mine = ++turn.current;
    goTo("start");
    setLook(null);
    void lookAtSongs(lib, mine);
    void readState(lib).then((s) => turn.current === mine && s && setLast(s.last));
  }

  // Undone from the sheet: what the songs lack changed with it.
  const wasUndoing = useRef(false);
  const refreshRef = useRef(startPage);
  useLayoutEffect(() => {
    refreshRef.current = startPage;
  });
  useEffect(() => {
    if (wasUndoing.current && !undoBusy && openRef.current && stepRef.current === "start") refreshRef.current();
    wasUndoing.current = undoBusy;
  }, [undoBusy]);

  async function ask(choice: Choice) {
    const lib = folderRef.current;
    if (!lib) return;
    turn.current++;
    invoke("enrich_look_stop").catch(() => {});
    setError(null);
    setStopping(false);
    lookupProgress.set(NO_LOOKUP);
    goTo("asking");
    runs(true);
    takeFound(null);
    try {
      await invoke("enrich_start", { args: { libraryDir: lib, ...choice } });
    } catch (err) {
      runs(false);
      setError({ title: "The lookup did not start", detail: plain(err) });
      startPage();
    }
  }
  async function start() {
    if (stepRef.current === "start") await ask(choice);
  }
  /** On the results of a lookup that ended early: the same again. What is known comes from what was kept. */
  async function goOn() {
    if (stepRef.current !== "found" || !found) return;
    const same = { years: found.years, albums: found.albums, genres: found.genres, lyrics: found.lyrics, recheck: found.recheck };
    setChoice(same);
    await ask(same);
  }

  /** What goes now: the writes, or the lookup. Never both. */
  function stop() {
    stopRef.current = true;
    setStopping(true);
    invoke(stepRef.current === "writing" ? "enrich_stop_writing" : "enrich_stop").catch(() => {});
  }

  /** Close, Esc: a lookup goes on; the writes stop after the song they are at and end in their report. */
  function close() {
    if (stepRef.current === "writing") {
      stop();
      return;
    }
    if (stepRef.current === "start") invoke("enrich_look_stop").catch(() => {});
    if (stepRef.current === "asking" && !stopping) notices.notify({ text: "The lookup goes on. A message says when it is done." });
    turn.current++;
    show(false);
  }

  // A lookup over the library ended: its results, or the toast that says so when nobody looks.
  async function onEnded(note: EndedNote) {
    const lib = folderRef.current;
    if (!lib || !sameFolder(note.dir, lib)) return;
    runs(false);
    setStopping(false);
    appendLog([`[enrich] ${endedText(note)}`]);
    if (!openRef.current || stepRef.current !== "asking") {
      const text = endedText(note);
      notices.notify(countsLine(note) ? { text, action: { label: "Show", onClick: () => void showResults() } } : { text });
      return;
    }
    if (note.error) {
      setError({ title: "The lookup could not be done", detail: note.error });
      startPage();
      return;
    }
    const mine = turn.current;
    const state = await readState(lib);
    if (turn.current !== mine) return;
    takeFound(state?.found ?? null);
    goTo("found");
  }
  /** "Show" in the toast: the sheet over Settings, where it always is. */
  async function showResults() {
    openSettings();
    await openSheet();
  }
  const endedRef = useRef(onEnded);
  useLayoutEffect(() => {
    endedRef.current = onEnded;
  });

  useEffect(() => {
    const off: (() => void)[] = [];
    let live = true;
    const on = <T,>(event: string, take: (payload: T) => void) =>
      listen<T>(event, (e) => take(e.payload))
        .then((u) => (live ? off.push(u) : u()))
        .catch(() => {});
    void on<CleanProgress>("enrich:look", (p) => lookProgress.set(p));
    void on<LookupProgress>("enrich:progress", (p) => lookupProgress.set(p));
    void on<CleanProgress>("enrich:writing", (p) => writeProgress.set(p));
    void on<EndedNote>("enrich:ended", (n) => void endedRef.current(n));
    return () => {
      live = false;
      for (const u of off) u();
    };
  }, []);

  // Another library: nothing of the old one stays on screen, and its lookup, which nobody could see or stop any
  // more, ends. What it found is kept.
  useEffect(() => {
    if (runningRef.current) invoke("enrich_stop").catch(() => {});
    turn.current++;
    stepRef.current = "start";
    openRef.current = false;
    runningRef.current = false;
    setOpen(false);
    setStep("start");
    setFound(null);
    setLook(null);
    setRunning(false);
  }, [folder]);

  function choose(part: keyof Choice, on: boolean) {
    setChoice((c) => ({ ...c, [part]: on, ...(part === "years" && !on ? { recheck: false } : {}) }));
  }
  function tick(keys: readonly string[], on: boolean) {
    setTicked((prev) => {
      const next = new Set(prev);
      for (const k of keys) {
        if (on) next.add(k);
        else next.delete(k);
      }
      return next;
    });
  }

  async function discard() {
    const lib = folderRef.current;
    takeFound(null);
    try {
      await invoke("enrich_dismiss", { libraryDir: lib });
    } catch {
      /* they are offered again */
    }
    startPage();
  }

  async function write(lib: string, picks: Pick[], more: Record<string, unknown>): Promise<EnrichReport> {
    const { value } = await journaled<EnrichReport>("enrich_apply", { args: { libraryDir: lib, picks, ...more } });
    return value;
  }

  async function apply() {
    const lib = folderRef.current;
    if (!lib || stepRef.current !== "found" || picks.length === 0 || blocked) return;
    if (!edits.startWriting()) return; // a toast has said what is in the way
    busyRef.current = ENRICHING;
    stopRef.current = false;
    goTo("writing");
    setError(null);
    setStopping(false);
    writeProgress.reset();
    let whole: EnrichReport | null = null;
    let failure = "";
    try {
      const playing = currentPathRef.current;
      whole = await write(lib, picks, { playing: playing || null });
      const key = playing ? libraryKey(lib, playing) : "";
      const left = leftPlaying(whole).find((p) => key && libraryKey(lib, p) === key);
      const pick = picks.find((p) => p.path === left);
      if (pick && !whole.aborted && !stopRef.current) {
        // Now the player lets go of it for a moment. Its lyrics were added already.
        const held = releasePlayingTrack(playing);
        try {
          whole = joinEnrich(whole, await write(lib, [{ ...pick, lyrics: false }], { batch: whole.batch }));
        } finally {
          if (held) await reloadHeldTrack(held, playing);
        }
      }
    } catch (err) {
      failure = plain(err);
    }
    busyRef.current = "";
    edits.endWriting();
    await takeWritten(lib, folderRef, setAllTracks);
    await refreshLastChange(lib);
    if (!whole) {
      setError({ title: "Nothing was written", detail: failure });
      goTo("found");
      return;
    }
    const out = enrichOutcome(whole);
    if (failure) out.reasons.push(`1 failed: ${failure}`);
    appendLog([`[enrich] ${out.title}`, ...out.reasons.map((r) => `[enrich] ${r}`)]);
    const rest = whole.found?.songs.length ? whole.found : null;
    takeFound(rest);
    if (rest) out.reasons.push("What you did not tick is still there: open Enrich songs again.");
    turn.current++;
    goTo("start");
    show(false);
    edits.showReport(out);
  }

  return {
    open,
    step,
    look,
    choice,
    found,
    groups,
    ticked,
    last,
    running,
    stopping,
    error,
    blocked,
    openSheet: () => void openSheet(),
    close,
    choose,
    tick,
    start,
    goOn,
    stop,
    discard,
    apply,
    mayGoOn: lookups,
    /** How many songs the ticks are about. */
    chosenSongs: picks.length,
  };
}
