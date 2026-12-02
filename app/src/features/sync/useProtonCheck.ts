// "Check Proton Drive" (phone, Settings): starts the host's check, follows it, stops it, and keeps its result. It
// only looks. While it goes, what would wait for a sync waits for it too (a login, an undo, a clean-up, an
// enrichment): the numbers are about the library as it is, and one rclone runs at a time. How far it is lives
// outside React state, like a clean-up's progress.
import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import type { MutableRefObject } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Notices } from "../../hooks/useNotices";
import { CHECK_OFF_LINE, isTestLibrary } from "../../testLibrary";
import type { ProtonBusy } from "../../lib/types";
import { stateText, type CheckOutcome, type CheckProgress } from "./checkWords";

export type CheckResult = { outcome: CheckOutcome; at: number };

/** A double tap on Check must not reach the Cancel that takes its place. */
const CANCEL_AFTER_MS = 400;

const START: CheckProgress & { since: number } = { stage: "list", done: 0, total: 0, since: 0 };
let now = START;
const listeners = new Set<() => void>();
function setProgress(next: typeof now) {
  now = next;
  for (const l of listeners) l();
}
const subscribe = (listener: () => void) => {
  listeners.add(listener);
  return () => void listeners.delete(listener);
};

/** How far the check is, and when it began; re-renders the caller on every step. */
export const useCheckProgress = () => useSyncExternalStore(subscribe, () => now);

type Args = {
  isMobile: boolean;
  settingsOpen: boolean;
  notices: Notices;
  folderRef: MutableRefObject<string>;
  fixtureRoot: string;
  busyRef: MutableRefObject<string>;
  appendLog: (lines: string[]) => void;
  /** Takes the one place a login and a check share; false when it is taken. */
  begin: (what: ProtonBusy) => boolean;
  end: () => void;
  /** The check brought no result, and why. */
  onError: (why: string, retry: () => void) => void;
};

export function useProtonCheck({ isMobile, settingsOpen, notices, folderRef, fixtureRoot, busyRef, appendLog, begin, end, onError }: Args) {
  const [running, setRunning] = useState(false);
  const [stopping, setStopping] = useState(false);
  const [result, setResult] = useState<CheckResult | null>(null);
  const [shown, setShown] = useState(false);
  const settingsRef = useRef(settingsOpen);
  useEffect(() => {
    settingsRef.current = settingsOpen;
  }, [settingsOpen]);

  useEffect(() => {
    if (!isMobile) return;
    let un: (() => void) | undefined;
    let live = true;
    listen<CheckProgress>("proton:check", (e) => setProgress({ ...e.payload, since: now.since }))
      .then((u) => (live ? (un = u) : u()))
      .catch(() => {});
    return () => {
      live = false;
      un?.();
    };
  }, [isMobile]);

  function finish(outcome: CheckOutcome) {
    appendLog(outcome.log.map((l) => `[proton] check: ${l}`));
    if (outcome.state === "cancelled" && !outcome.report) {
      notices.notify({ text: "Check stopped" });
      return;
    }
    // A folder that is not there is an answer, not a failure.
    if (!outcome.report && outcome.state !== "notfound") {
      onError(stateText(outcome.state), () => void start());
      return;
    }
    setResult({ outcome, at: Date.now() });
    if (settingsRef.current) setShown(true);
    else notices.notify({ text: "Proton Drive is checked. The result is in Settings." });
  }

  async function start() {
    const lib = folderRef.current;
    if (!lib) {
      notices.notify({ text: "Choose your Music folder first (Settings, Library)" });
      return;
    }
    if (isTestLibrary(lib, fixtureRoot)) {
      notices.notify({ text: CHECK_OFF_LINE });
      return;
    }
    if (busyRef.current) {
      notices.notify({ text: `Not started: ${busyRef.current}` });
      return;
    }
    if (!begin("check")) return;
    setRunning(true);
    setStopping(false);
    setProgress({ ...START, since: Date.now() });
    try {
      finish(await invoke<CheckOutcome>("plugin:soundhood-ytdl|proton_check", { args: { libraryDir: lib } }));
    } catch (e) {
      const why = String(e).split("\n")[0].slice(0, 120);
      onError(why, () => void start());
      appendLog([`[proton] check: ${why}`]);
    }
    setRunning(false);
    end();
  }

  function stop() {
    if (Date.now() - now.since < CANCEL_AFTER_MS) return;
    setStopping(true);
    invoke("plugin:soundhood-ytdl|proton_check_stop").catch(() => {});
  }

  return {
    running,
    stopping,
    result,
    shown,
    start: () => void start(),
    stop,
    show: () => setShown(true),
    hide: () => setShown(false),
  };
}
