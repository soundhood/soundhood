// The links waiting to be downloaded: kept in the settings store and, so that they travel with the Music
// folder to the other device, in a file inside the library (the host's queue_read and queue_write).
import { useEffect, useRef, useState } from "react";
import type { MutableRefObject } from "react";
import { invoke } from "@tauri-apps/api/core";
import { KEY_SHARE_QUEUE, storePromise } from "../lib/store";
import type { QueuedLink } from "../lib/types";
import type { Notices } from "./useNotices";

type LinkQueueArgs = { isMobile: boolean; folder: string; folderRef: MutableRefObject<string>; notify: Notices["notify"] };

export function useLinkQueue({ isMobile, folder, folderRef, notify }: LinkQueueArgs) {
  const [shareQueue, setShareQueue] = useState<QueuedLink[]>([]);
  async function saveQueue(next: QueuedLink[]) {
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
    saveQueue(shareQueue.filter((x) => x.url !== url));
  }

  return { shareQueue, setShareQueue, shareQueueRef, saveQueue, copyQueuedLink, removeQueuedLink };
}
