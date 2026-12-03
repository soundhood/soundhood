// The links waiting to be downloaded: kept in the settings store and, so that they travel with the Music
// folder to the other device, in a file inside the library (the host's queue_read and queue_write).
import { useEffect, useRef, useState } from "react";
import type { MutableRefObject } from "react";
import { invoke } from "@tauri-apps/api/core";
import { DEFAULT_DOWNLOAD_TARGET, KEY_SHARE_QUEUE, storePromise } from "../lib/store";
import type { QueuedLink } from "../lib/types";
import type { Notices } from "./useNotices";

type LinkQueueArgs = { isMobile: boolean; folder: string; folderRef: MutableRefObject<string>; notify: Notices["notify"] };

/** Two choices of where a link's songs go. */
function samePlace(a: QueuedLink, b: QueuedLink): boolean {
  const of = (q: QueuedLink) => JSON.stringify([q.target || DEFAULT_DOWNLOAD_TARGET, [...(q.playlists ?? [])].sort()]);
  return of(a) === of(b);
}

export function useLinkQueue({ isMobile, folder, folderRef, notify }: LinkQueueArgs) {
  const [shareQueue, setShareQueue] = useState<QueuedLink[]>([]);
  async function saveQueue(next: QueuedLink[]) {
    // At once, not with the next render: a download that starts now reads its link's entry.
    shareQueueRef.current = next;
    setShareQueue(next);
    try {
      const store = await storePromise;
      await store.set(KEY_SHARE_QUEUE, next);
      await store.save();
    } catch { /* non-fatal */ }
    // Also as a file inside the library, so it travels with the Music folder (phone ⇄ PC).
    const lib = folderRef.current;
    if (lib) {
      try { await invoke("queue_write", { libraryDir: lib, json: JSON.stringify({ version: 1, links: next }, null, 2) }); } catch { /* non-fatal */ }
    }
  }
  async function loadQueueFromLibrary(lib: string) {
    try {
      const text = await invoke<string>("queue_read", { libraryDir: lib });
      if (!text) return;
      const parsed = JSON.parse(text);
      const links: QueuedLink[] = Array.isArray(parsed?.links) ? parsed.links.filter((q: any) => q && typeof q.url === "string") : [];
      // Union with what this device already knows (a stale copy must not drop links added elsewhere).
      const known = new Set(links.map((q) => q.url));
      const merged = [...links, ...shareQueueRef.current.filter((q) => !known.has(q.url))].sort((a, b) => (b.added || 0) - (a.added || 0));
      setShareQueue(merged);
    } catch { /* no queue file yet */ }
  }
  const shareQueueRef = useRef<QueuedLink[]>([]);
  shareQueueRef.current = shareQueue;

  // The links queue follows the library: re-read whenever the folder changes, and every minute on
  // the desktop (the phone may have added links to the synced file).
  useEffect(() => {
    if (folder) loadQueueFromLibrary(folder);
    if (!folder || isMobile) return;
    const t = setInterval(() => loadQueueFromLibrary(folder), 60_000);
    return () => clearInterval(t);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [folder]);

  /** "Copy" on a waiting link: says it copied only when the clipboard took it. */
  async function copyQueuedLink(url: string) {
    try {
      await navigator.clipboard.writeText(url);
      notify({ text: "Link copied" });
    } catch {
      notify({ text: isMobile ? "Copy failed: long-press the link to select it" : "Copy failed: select the link and copy it by hand" });
    }
  }
  /** Remove on a waiting link. */
  function removeQueuedLink(url: string) {
    saveQueue(shareQueueRef.current.filter((x) => x.url !== url));
  }
  /** What is to be kept of a link: what the queue has of it, if that was put in after `since`, else `item`. */
  function newerOf(item: QueuedLink, since: number): QueuedLink {
    const there = shareQueueRef.current.find((q) => q.url === item.url);
    return there && (there.added || 0) >= since ? there : item;
  }
  /** Puts a link into the queue, unless what it has of it is newer; hands back what the queue has then. */
  function keepLink(item: QueuedLink, since: number): QueuedLink {
    const keep = newerOf(item, since);
    if (!shareQueueRef.current.includes(keep)) void saveQueue([keep, ...shareQueueRef.current.filter((q) => q.url !== keep.url)]);
    return keep;
  }
  /** A queued link has come: it leaves the queue, unless it was put in again meanwhile for another place. */
  function linkDone(item: QueuedLink) {
    void saveQueue(shareQueueRef.current.filter((q) => q.url !== item.url || !samePlace(q, item)));
  }

  return { shareQueue, setShareQueue, shareQueueRef, saveQueue, newerOf, keepLink, linkDone, copyQueuedLink, removeQueuedLink };
}
