// A download YouTube turned away, in the app: its link goes into the queue (so that it is not lost) and waits for its next
// try (lib/refusedWait.ts), and the rest of a queue that ran waits behind it. The VPN is asked about only meanwhile.
//
// One rule for what the user presses while a link waits: "Try now", "Download queue", Download for another link and the
// Retry of another link all mean "Try now". The link that waits is tried first, what was pressed comes after it, and never
// do two downloads run. "Queue" only keeps a link for later.
import { useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore } from "react";
import type { MutableRefObject } from "react";
import { invoke } from "@tauri-apps/api/core";
import { queueEndStatus } from "../downloads";
import { IN_QUEUE, REFUSED_TITLE, STILL_LATER, STILL_REFUSED } from "../features/ingest/refusedWords";
import { createRefusedWait, type Vpn } from "../lib/refusedWait";
import type { QueuedLink, Setter } from "../lib/types";
import type { Notices } from "./useNotices";

/** A download as it was started: its link, where it goes, and its place in the queue if it has one. */
export type DownloadStart = { url: string; target: string; playlists: string[]; queued: QueuedLink | null };

type RefusedArgs = {
  folder: string;
  folderRef: MutableRefObject<string>;
  /** Settings, YouTube: the switch as it is now. */
  downloaderRef: MutableRefObject<boolean>;
  notify: Notices["notify"];
  appendLog: (lines: string[]) => void;
  shareQueueRef: MutableRefObject<QueuedLink[]>;
  saveQueue: (next: QueuedLink[]) => Promise<void>;
  /** The queue's run: what is still to come, how many it has, and what the download's toast says of it. */
  queueRunRef: MutableRefObject<QueuedLink[]>;
  runTotalRef: MutableRefObject<number>;
  setRun: Setter<{ at: number; of: number } | null>;
  endRun: () => void;
  start: (item: QueuedLink) => Promise<boolean>;
  busy: () => boolean;
  /** Leaves the error row (and, with a text, a toast); hands back what its Retry does. */
  failed: (title: string, text: string, detail: string, retryWith: DownloadStart) => () => void;
};

export type Refused = ReturnType<typeof useRefused>;

export function useRefused(args: RefusedArgs) {
  const { folder, folderRef, downloaderRef, notify, appendLog, shareQueueRef, saveQueue, queueRunRef, runTotalRef, setRun, endRun, start, busy, failed } = args;
  const [wait] = useState(() => createRefusedWait());
  useLayoutEffect(() => {
    wait.connect({
      now: () => Date.now(),
      look: () => invoke<Vpn>("vpn_state"),
      start,
      busy,
      notStarted: () => {
        endRun();
        const text = queueEndStatus(false, shareQueueRef.current.length);
        if (text) notify({ text });
      },
      log: (line) => appendLog([line]),
    });
  });
  const view = useSyncExternalStore(wait.subscribe, wait.view);
  const [help, setHelp] = useState(false);
  const retryStopped = useRef<() => void>(() => {});
  // The music folder the download in flight started for.
  const startedIn = useRef("");

  // The phone's page sleeps in the background and its clock with it: a wait that ended meanwhile goes on once.
  useEffect(() => {
    const wake = () => {
      if (!document.hidden) wait.tick();
    };
    document.addEventListener("visibilitychange", wake);
    window.addEventListener("focus", wake);
    return () => {
      document.removeEventListener("visibilitychange", wake);
      window.removeEventListener("focus", wake);
    };
  }, [wait]);

  // The link is for the music folder it was added in.
  const seenFolder = useRef(folder);
  useEffect(() => {
    if (seenFolder.current === folder) return;
    seenFolder.current = folder;
    if (!wait.waiting()) return;
    wait.end();
    endRun();
    notify({ text: `Another music folder is open. ${IN_QUEUE}` });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [folder]);

  /** Other links behind the one that waits: they come after it in the same run. */
  function runBehind(items: QueuedLink[]) {
    const first = wait.waiting();
    const before = queueRunRef.current;
    const at = runTotalRef.current ? runTotalRef.current - before.length : 1;
    const more = items.filter((q) => q.url !== first?.url && !before.some((b) => b.url === q.url));
    queueRunRef.current = [...before, ...more];
    if (!queueRunRef.current.length) return;
    runTotalRef.current = at + queueRunRef.current.length;
    setRun({ at, of: runTotalRef.current });
  }

  function stop() {
    const item = wait.waiting();
    if (!item) return;
    wait.end();
    endRun();
    const text = `Stopped. ${IN_QUEUE}`;
    failed(REFUSED_TITLE, text, text, { url: item.url, target: item.target ?? "", playlists: item.playlists ?? [], queued: item });
  }

  return {
    /** What the screens show of it, null when there is nothing to show. */
    view,
    help,
    openHelp: () => setHelp(true),
    closeHelp: () => setHelp(false),
    /** A download starts, for this music folder. True when it is the next try of a link that waited. */
    started(lib: string): boolean {
      startedIn.current = lib;
      return wait.started();
    },
    /** A download ended, `refused` by YouTube or not. True when its link waits now, or had its tries: that is said here. */
    ended(active: DownloadStart, refused: boolean): boolean {
      const listed = !active.queued || shareQueueRef.current.some((q) => q.url === active.url);
      const item: QueuedLink = active.queued ?? { url: active.url, added: Date.now(), target: active.target, playlists: active.playlists };
      // Taken out of the queue meanwhile, another music folder open, the downloader off: not tried again.
      const what = wait.ended(item, refused && listed && startedIn.current === folderRef.current && downloaderRef.current);
      if (!what) return false;
      if (!active.queued) void saveQueue([item, ...shareQueueRef.current.filter((q) => q.url !== item.url)]);
      if (what === "stopped") {
        endRun();
        appendLog([`[soundhood] ${STILL_REFUSED}. ${STILL_LATER}`]);
        retryStopped.current = failed(STILL_REFUSED, "", STILL_LATER, { ...active, queued: item });
      }
      return true;
    },
    /** The link that waits for its next try, null when none does. */
    waiting: wait.waiting,
    tryNow: wait.tryNow,
    stop,
    /** "YouTube still refuses": Retry, or put away (Settings keeps the error row). */
    retry: () => retryStopped.current(),
    close: wait.end,
    /** The link is in the queue again, with another folder or other playlists: also where it waits. */
    replace(item: QueuedLink) {
      if (!wait.waiting()) return;
      wait.replace(item);
      queueRunRef.current = queueRunRef.current.map((q) => (q.url === item.url ? item : q));
    },
    /** Try now, and then these links. */
    tryThen(items: QueuedLink[]) {
      runBehind(items);
      wait.tryNow();
    },
    /** The link was taken out of the queue, or the downloader was switched off ("" = whatever the link). */
    forget(url: string) {
      if (!url || wait.waiting()?.url === url || view?.url === url) {
        wait.end();
        endRun();
      } else if (queueRunRef.current.some((q) => q.url === url)) {
        // It waited behind another one: the run is one shorter.
        queueRunRef.current = queueRunRef.current.filter((q) => q.url !== url);
        runTotalRef.current--;
        setRun((r) => r && { ...r, of: r.of - 1 });
      }
    },
  };
}
