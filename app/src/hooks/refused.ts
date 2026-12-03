// A download YouTube turned away, in the app: its link goes into the queue (so that it is not lost) and waits for its next
// try (lib/refusedWait.ts), and the rest of a queue that ran waits behind it. The VPN is asked about only meanwhile.
//
// One rule for what the user presses while a link waits: "Try now", "Download queue", Download for another link and the
// Retry of another link all mean "Try now". The link that waits is tried first, what was pressed comes after it, and never
// do two downloads run. "Queue" only keeps a link for later. Which folder and playlists a try goes into is what the
// queue says of its link at that moment.
import { useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore } from "react";
import type { MutableRefObject } from "react";
import { invoke } from "@tauri-apps/api/core";
import { topSheet } from "../design";
import { queueEndStatus } from "../downloads";
import { IN_QUEUE, REFUSED_TITLE, REFUSED_WAITS, STILL_LATER, STILL_REFUSED } from "../features/ingest/refusedWords";
import { createBrought } from "../lib/broughtSoFar";
import { createRefusedWait, type End, type Vpn } from "../lib/refusedWait";
import { DEFAULT_DOWNLOAD_TARGET } from "../lib/store";
import type { QueuedLink, Setter } from "../lib/types";
import { isYouTubeLink } from "../refusal";
import type { Notices } from "./useNotices";

/** A download as it was started: its link, where it goes, its place in the queue if it has one, and when. */
export type DownloadStart = { url: string; target: string; playlists: string[]; queued: QueuedLink | null; at: number };

type RefusedArgs = {
  folder: string;
  folderRef: MutableRefObject<string>;
  /** Settings, YouTube: the switch as it is now. */
  downloaderRef: MutableRefObject<boolean>;
  notify: Notices["notify"];
  appendLog: (lines: string[]) => void;
  shareQueueRef: MutableRefObject<QueuedLink[]>;
  /** The queue's own entry of a link or this one, whichever is to be kept (linkQueue.ts); keepLink puts it there. */
  newerOf: (item: QueuedLink, since: number) => QueuedLink;
  keepLink: (item: QueuedLink, since: number) => QueuedLink;
  /** The queue's run: what is still to come, how many it has, and what the download's toast says of it. */
  queueRunRef: MutableRefObject<QueuedLink[]>;
  runTotalRef: MutableRefObject<number>;
  setRun: Setter<{ at: number; of: number } | null>;
  endRun: () => void;
  start: (item: QueuedLink) => Promise<boolean>;
  busy: () => boolean;
  /** Leaves the error row (and, with a text, a toast); hands back what its Retry does. */
  failed: (title: string, text: string, detail: string, retryWith: DownloadStart) => () => void;
  /** Takes the error row away, if it is about this link ("" = about any refused one). */
  clearFailure: (url: string) => void;
};

export type Refused = ReturnType<typeof useRefused>;

/** A download as a link of the queue. */
export function asQueued(d: DownloadStart): QueuedLink {
  return d.queued ?? { url: d.url, added: Date.now(), target: d.target || DEFAULT_DOWNLOAD_TARGET, playlists: d.playlists };
}

/**
 * The user's last word on where a link goes: what the queue has of it, unless the download was started without the
 * queue and after that entry was made.
 */
export const since = (d: DownloadStart): number => (d.queued ? 0 : d.at);

export function useRefused(args: RefusedArgs) {
  const { folder, folderRef, downloaderRef, notify, appendLog, shareQueueRef, newerOf, keepLink, queueRunRef, runTotalRef, setRun, endRun, start, busy, failed, clearFailure } = args;
  const [wait] = useState(() => createRefusedWait());
  const [brought] = useState(() => createBrought());
  useLayoutEffect(() => {
    wait.connect({
      now: () => Date.now(),
      look: () => invoke<Vpn>("vpn_state"),
      start,
      busy,
      notStarted: () => {
        endRun();
        sayWaiting(shareQueueRef.current);
      },
      log: (line) => appendLog([line]),
    });
  });
  const view = useSyncExternalStore(wait.subscribe, wait.view);
  const [help, setHelp] = useState(false);
  const retryStopped = useRef<() => void>(() => {});
  // The music folder the download in flight started for.
  const startedIn = useRef("");
  const place = (d: { url: string; target: string }) => ({ url: d.url, lib: startedIn.current, target: d.target });
  /** How many links wait in the queue, said when a run ended without a word of its own. */
  function sayWaiting(links: QueuedLink[]) {
    const text = queueEndStatus(false, links.length);
    if (text) notify({ text });
  }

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
    // Its Retry would go into this folder.
    clearFailure("");
    if (!wait.waiting() && wait.view()?.phase !== "stopped") return;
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
    failed(REFUSED_TITLE, text, text, { url: item.url, target: item.target ?? "", playlists: item.playlists ?? [], queued: item, at: 0 });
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
    /**
     * The songs the next try leaves alone, as the downloader's record names them; null: it keeps no record. Only for
     * YouTube's links, whose names for its videos are each used once.
     */
    done(url: string, lib: string, target: string): string[] | null {
      return isYouTubeLink(url) ? (brought.of({ url, lib, target })?.done ?? []) : null;
    },
    /**
     * A download ended, and brought `files`. True when its link waits now, or had its tries: that is said here.
     */
    ended(active: DownloadStart, how: End, files: string[]): boolean {
      const listed = shareQueueRef.current.find((q) => q.url === active.url);
      // Taken out of the queue meanwhile, another music folder open, the downloader off, or half done with no record of
      // it (it would rewrite what came): not tried again.
      const may = (listed || !active.queued) && startedIn.current === folderRef.current && downloaderRef.current && (!files.length || isYouTubeLink(active.url));
      const item = newerOf(asQueued(active), since(active));
      const what = wait.ended(item, may ? how : "other");
      if (!what) return false;
      keepLink(item, since(active));
      if (what === "stopped") {
        endRun();
        appendLog([`[soundhood] ${STILL_REFUSED}. ${STILL_LATER}`]);
        retryStopped.current = failed(STILL_REFUSED, "", STILL_LATER, { ...active, queued: item });
      } else if (how === "refused" && topSheet()) {
        // The sheet lies over the notice.
        notify({ text: REFUSED_WAITS, action: { label: "Why?", onClick: () => setHelp(true) } });
      }
      return true;
    },
    /** A refused download that does not wait, with its link kept in the queue (unless it was taken out of it). */
    kept: (active: DownloadStart): DownloadStart => (active.queued ? active : { ...active, queued: keepLink(asQueued(active), since(active)) }),
    /** What is said of it then. */
    said: (url: string): string => (shareQueueRef.current.some((q) => q.url === url) ? `${REFUSED_TITLE}. ${IN_QUEUE}` : REFUSED_TITLE),
    /** Its tries brought songs before it was refused. */
    broughtBefore: (active: DownloadStart) => !!brought.of(place(active)),
    /** The songs each chosen playlist gets now that a download brought `files`. */
    filing: (active: DownloadStart, files: string[]) => brought.filing(place(active), active.playlists, files),
    /** A try that was refused, or one after it, has brought these, and these playlists got them. */
    brought: (active: DownloadStart, done: string[], files: string[], playlists: string[]) => brought.add(place(active), { done, files, playlists }),
    /** The link has come, or is asked for anew: nothing is left out of its next download. */
    anew: brought.forget,
    /** The link that waits for its next try, null when none does. */
    waiting: wait.waiting,
    tryNow: wait.tryNow,
    stop,
    /** "YouTube still refuses": Retry, or put away (Settings keeps the error row). */
    retry: () => retryStopped.current(),
    close: wait.end,
    /** Try now, and then these links. */
    tryThen(items: QueuedLink[]) {
      runBehind(items);
      wait.tryNow();
    },
    /** The link was taken out of the queue, or the downloader was switched off ("" = whatever the link). */
    forget(url: string) {
      if (url) {
        brought.forget(url);
        clearFailure(url);
      }
      if (!url || wait.waiting()?.url === url || view?.url === url) {
        const ran = runTotalRef.current > 0;
        wait.end();
        endRun();
        // The rest of its run does not go on without it.
        if (url && ran) sayWaiting(shareQueueRef.current.filter((q) => q.url !== url));
      } else if (queueRunRef.current.some((q) => q.url === url)) {
        // It waited behind another one: the run is one shorter.
        queueRunRef.current = queueRunRef.current.filter((q) => q.url !== url);
        runTotalRef.current--;
        setRun((r) => r && { ...r, of: r.of - 1 });
      }
    },
  };
}
