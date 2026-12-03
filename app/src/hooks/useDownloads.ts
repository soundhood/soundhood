// Getting music in: links shared, pasted or typed into the app and the "Where should this go?"
// draft, the queue of links waiting (stored and written into the library), running a download on
// either engine (yt-dlp on the PC, the in-app plugin on the phone) and filing what it produced into
// the chosen playlists. What happens is said by toasts (the running download's own toast is
// DownloadToast, which reads dlRunning, dlProgress, dlSeconds and run) and the log; a download that
// ran and failed also leaves `failure`, which Settings and the sheet show as an error row with Retry.
//
// The downloader switch (Settings, YouTube) decides on every path: startDownload, which every
// download goes through (the sheet's Download, a queued link, the queue runner, Retry), refuses while
// it is off or before startup has read the stored switch (a settings store that cannot be read counts
// as off); switching it off ends a running queue after the download in flight and drops the Retry of
// a failed one; and a link shared before startup has read the stored switch, or while the first-launch
// setup is up, waits until both are over (useSharedLinks).
// One download at a time (downloadSlot.ts): startDownload takes the slot synchronously and starts nothing while a
// download holds it, so each one's results are filed into its own playlists; a Retry then keeps its error row.
import { useEffect, useRef, useState, type MutableRefObject } from "react";
import { invoke } from "@tauri-apps/api/core";
import { capLog } from "../coreIpc";
import { CHANNEL_REFUSAL, filedStatus, isCancel, isChannelLink, lastErrorLine, plainReason, progressIn, queueEndStatus, stopReason } from "../downloads";
import { ENRICHING_NEW } from "../features/enrich/enrichWords";
import type { NewSongs } from "../features/enrich/useNewSongs";
import { checkFolderName, folderNameRefusal } from "../folderName";
import { firstUrl, isPlaylistLink } from "../lib/links";
import { DEFAULT_DOWNLOAD_TARGET, KEY_SHARE_QUEUE, storePromise } from "../lib/store";
import type { PhoneDownloadResult, PlaylistFile, QueueDraft, QueuedLink, Setter, Track } from "../lib/types";
import type { Notices } from "./useNotices";
import { useSharedLinks } from "./useSharedLinks";
import { useDownloadSlot } from "./downloadSlot";
import { useDownloadTarget } from "./downloadTarget";
import { addToPlaylists } from "./addToPlaylists";
import { useNewTitles } from "./newTitles";
import { arriving } from "../lib/arriving";
import { songCount } from "../features/library/trackInfo";

// The yt-dlp listeners live in their own file; the shell imports them from here, as before.
export { useYtdlpEvents } from "./useYtdlpEvents";

export type Downloads = ReturnType<typeof useDownloads>;

/** A download that ran and failed: what the error row says, its link, and how to try again. */
export type DownloadFailure = { title: string; detail: string; url: string; retry: () => void };
type RetryWith = { url: string; target: string; playlists: string[]; queued: QueuedLink | null };

type DownloadsArgs = {
  isMobile: boolean;
  notices: Notices;
  /** Settings, YouTube: the download UI shows (and links are taken) only while this is on. */
  downloader: boolean;
  /** Startup has read the stored settings (until then `downloader` is only a default). */
  prefsLoaded: boolean;
  /** The first-launch setup is up: a shared link waits for it to close. */
  setupOpen: boolean;
  openSettings: () => void;
  folder: string;
  folderRef: MutableRefObject<string>;
  allTracks: Track[];
  setAllTracks: Setter<Track[]>;
  loadPlaylists: (lib: string) => Promise<PlaylistFile[] | null>;
  refreshLastChange: (lib?: string) => Promise<void>;
  setDlLogs: Setter<string>;
  appendLog: (lines: string[]) => void;
  /** Why no download may start now, "" when it may (song files are being cleaned up, or put back). */
  busyRef: MutableRefObject<string>;
  /** "Enrich new downloads": told of every filed download; its short write is waited for. */
  newSongsRef: MutableRefObject<NewSongs>;
};

export function useDownloads({
  isMobile,
  notices,
  downloader,
  prefsLoaded,
  setupOpen,
  openSettings,
  folder,
  folderRef,
  allTracks,
  setAllTracks,
  loadPlaylists,
  refreshLastChange,
  setDlLogs,
  appendLog,
  busyRef,
  newSongsRef,
}: DownloadsArgs) {
  const notify = notices.notify;
  const busyWith = () => (busyRef.current === ENRICHING_NEW ? "" : busyRef.current);
  // Where downloads land and which playlists they join (downloadTarget.ts).
  const { dlTarget, setDlTarget, dlPlaylists, setDlPlaylists, dlPlaylistsRef, targetOptions, chooseDlPlaylists, chooseTarget } = useDownloadTarget({
    allTracks,
    notify,
  });
  const [shareQueue, setShareQueue] = useState<QueuedLink[]>([]);
  const [sharedLink, setSharedLink] = useState<string>("");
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
  const [queueInput, setQueueInput] = useState<string>("");

  // A link arrives (share sheet, paste, the Download item): ask where it should land ("Where should
  // this go?"), then queue it or download it with that choice. `draftError` is the sheet's own
  // error row (a refused link or folder name); the sheet stays open so it can be fixed.
  const [queueDraft, setQueueDraft] = useState<QueueDraft | null>(null);
  const [draftError, setDraftError] = useState<string>("");

  // The switch as it is now, for code that runs later than the render that saw it (a queue run's next link, a Retry).
  const downloaderRef = useRef(downloader);
  downloaderRef.current = downloader;
  // Startup has read the stored switch: until then `downloader` is only a default.
  const prefsLoadedRef = useRef(prefsLoaded);
  prefsLoadedRef.current = prefsLoaded;
  /**
   * False while the downloader is off, with a toast saying where to turn it on, and false before
   * startup has read the stored switch (nothing opens or starts on a default nobody chose).
   */
  function downloaderReady(): boolean {
    if (!prefsLoadedRef.current) {
      notify({ text: "The settings are still loading. Try again in a moment." });
      return false;
    }
    if (downloaderRef.current) return true;
    notify({ text: "The downloader is off. Turn it on in Settings, under YouTube.", action: { label: "Settings", onClick: openSettings } });
    return false;
  }
  function queueLink(text: string): boolean {
    if (!downloaderReady()) return false;
    const url = firstUrl(String(text || ""));
    if (!url) { notify({ text: "No link found in that text" }); return false; }
    if (isChannelLink(url)) { refuseChannelLink(); return false; }
    setDraftError("");
    setQueueDraft({ url, target: dlTarget || DEFAULT_DOWNLOAD_TARGET, playlists: dlPlaylistsRef.current });
    return true;
  }
  /** The sheet with an empty link field (the PC's Download item). */
  function openDraft() {
    if (!downloaderReady()) return;
    setDraftError("");
    setQueueDraft({ url: "", target: dlTarget || DEFAULT_DOWNLOAD_TARGET, playlists: dlPlaylistsRef.current });
  }
  function closeDraft() {
    setQueueDraft(null);
    setDraftError("");
  }
  /**
   * "Queue" or "Download" in the sheet. The link may have been typed or changed there, so it is
   * checked again. On the PC, Download works as the old download box did: the folder and playlists
   * chosen are remembered for the next link, and the link is not queued. On the phone, as before,
   * the link is queued first and leaves the queue once it downloaded.
   */
  function confirmQueueDraft(downloadNow: boolean, target?: string) {
    const d = queueDraft;
    if (!d) return;
    if (!downloaderReady()) {
      closeDraft();
      return;
    }
    const url = firstUrl(d.url);
    if (!url) { setDraftError("No link found in that text"); return; }
    if (isChannelLink(url)) { refuseChannelLink(); setDraftError(CHANNEL_REFUSAL); return; }
    const raw = target ?? d.target;
    const check = checkFolderName(raw || DEFAULT_DOWNLOAD_TARGET);
    if (!check.ok) {
      setDraftError(folderNameRefusal(raw, check.reason));
      return;
    }
    // The slot as it is now: a render's copy of it may be older than a download that just started.
    const busy = slot.taken() ? "a download is running" : busyWith();
    if (downloadNow && !isMobile && !busy) {
      closeDraft();
      void chooseTarget(check.name);
      void chooseDlPlaylists(d.playlists);
      queueRunRef.current = [];
      setRun(null);
      void startDownload(url, check.name, d.playlists, null);
      return;
    }
    const item: QueuedLink = { url, added: Date.now(), target: check.name, playlists: d.playlists };
    const cur = shareQueueRef.current.filter((q) => q.url !== url);
    saveQueue([item, ...cur]);
    setSharedLink(url);
    closeDraft();
    if (downloadNow && !busy) {
      queueRunRef.current = [];
      setRun(null);
      startDownload(item.url, item.target || DEFAULT_DOWNLOAD_TARGET, item.playlists || [], item);
    } else {
      notify({ text: busy ? `Link queued: ${busy}` : "Link queued" });
    }
  }
  /** "Enter" in the sheet's New folder field: checks the name (the error row says why not); no download. */
  function checkDraftFolder(name: string): boolean {
    const check = checkFolderName(name || DEFAULT_DOWNLOAD_TARGET);
    setDraftError(check.ok ? "" : folderNameRefusal(name, check.reason));
    return check.ok;
  }
  // A link shared into the phone: at once, or once startup has read the stored switch and the
  // first-launch setup has closed; then it goes the way the stored switch says (off, or a store that
  // could not be read: the toast saying where to turn it on).
  useSharedLinks({ prefsLoaded, setupOpen, take: queueLink });
  async function pasteLink() {
    try {
      const t = await navigator.clipboard.readText();
      if (t) {
        queueLink(t);
        return;
      }
    } catch { /* clipboard not readable here */ }
    notify({ text: "Could not read the clipboard: paste the link into the field" });
  }
  /** "Add" (button or Enter) beside the link field in Settings: the sheet for the typed link. */
  function addQueueInput() {
    if (queueLink(queueInput)) setQueueInput("");
  }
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

  const slot = useDownloadSlot({
    isMobile,
    notify,
    onPhoneLine: (line) => {
      noteDlOutput(line + "\n");
      setDlLogs((prev) => (prev.length > 20000 ? prev.slice(-12000) : prev) + line + "\n");
    },
    appendLog,
  });
  const busyNow = () => slot.taken() || busyRef.current !== "";
  const titles = useNewTitles({ folderRef, setAllTracks, refreshLastChange, appendLog, busyNow, setTitling: slot.setTitling });
  const [failure, setFailure] = useState<DownloadFailure | null>(null);
  // While "Download queue" runs: which link of how many (the download toast says "2 of 5").
  const [run, setRun] = useState<{ at: number; of: number } | null>(null);
  const runTotalRef = useRef(0);
  // A queued link's Retry after its run stopped: when it has downloaded, the toast says how many
  // links still wait (the run is over; nothing else starts by itself).
  const retriedQueuedRef = useRef(false);

  const lastDownloadRef = useRef<string[]>([]);
  // The download in flight: its library, and its destination, the sheet's choices or a queued link's own.
  const activeDlRef = useRef<{ lib: string } & RetryWith>({ lib: "", url: "", target: DEFAULT_DOWNLOAD_TARGET, playlists: [], queued: null });
  const queueRunRef = useRef<QueuedLink[]>([]);

  // The links queue follows the library: re-read whenever the folder changes, and every minute on
  // the desktop (the phone may have added links to the synced file).
  useEffect(() => {
    if (folder) loadQueueFromLibrary(folder);
    if (!folder || isMobile) return;
    const t = setInterval(() => loadQueueFromLibrary(folder), 60_000);
    return () => clearInterval(t);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [folder]);

  // Output of the download in flight (its tail), for the reason a queued download stopped, and the
  // progress the PC's yt-dlp prints ("[download]  45.3%"; the phone's plugin sends its own figure).
  const dlOutputRef = useRef<string>("");
  function noteDlOutput(text: string) {
    if (!text) return;
    dlOutputRef.current = (dlOutputRef.current + text).slice(-4000);
    if (!isMobile) {
      const p = progressIn(text);
      if (p >= 0) slot.setProgress(p);
    }
  }

  /** A channel link is refused where it enters (paste, share, queue, download), in one plain line. */
  function refuseChannelLink() {
    appendLog([`[error] ${CHANNEL_REFUSAL}`]);
    notify({ text: CHANNEL_REFUSAL });
  }

  /**
   * The error row and a toast with Retry, for a download that ran and failed. A Retry pressed while
   * another download runs starts nothing and loses nothing: the error row keeps its Retry, and a
   * toast says why, with Retry again.
   */
  function failed(title: string, text: string, detail: string, retryWith: RetryWith) {
    const retry = () => {
      if (slot.taken()) {
        notify({ text: "Not retried: a download is running", action: { label: "Retry", onClick: retry } });
        return;
      }
      setFailure(null);
      queueRunRef.current = [];
      runTotalRef.current = 0;
      retriedQueuedRef.current = !!retryWith.queued;
      setRun(null);
      void startDownload(retryWith.url, retryWith.target, retryWith.playlists, retryWith.queued);
    };
    setFailure({ title, detail, url: retryWith.url, retry });
    notify({ text, action: { label: "Retry", onClick: retry } });
  }

  /**
   * A download that ran and did not end well. A queue run ends with it: a refusal (bot wall, rate limit) would meet
   * every remaining link too. The link stays queued, and its Retry downloads it alone. What the user cancelled is no error.
   */
  function endedBadly(reason: string, retryWith: RetryWith) {
    const inRun = !!retryWith.queued && runTotalRef.current > 0;
    queueRunRef.current = [];
    runTotalRef.current = 0;
    setRun(null);
    const title = inRun ? "Queue stopped" : "Download failed";
    if (isCancel(reason)) notify({ text: inRun ? "Queue stopped: download cancelled" : "Download cancelled" });
    else failed(title, `${title}: ${reason}`, reason, retryWith);
  }

  /**
   * Starts a download; false when it was refused before it started (nothing ran: the slot, the
   * switch, the folder, a channel link, the PC host), true once it started (its end or its failure
   * says the rest).
   */
  async function startDownload(url: string, target: string, playlists: string[], queued: QueuedLink | null): Promise<boolean> {
    // One at a time, on every path: what a download files and where is its own until it is over.
    if (slot.taken()) {
      notify({ text: "Not started: a download is running" });
      return false;
    }
    if (busyRef.current === ENRICHING_NEW) {
      // It waits with the slot held: no second write goes first, and what is pressed meanwhile is queued.
      slot.hold();
      await newSongsRef.current.whenIdle();
      slot.release(); // nothing runs between this and slot.take() below
    }
    if (busyRef.current) {
      notify({ text: `Not started: ${busyRef.current}` });
      return false;
    }
    // The one check every download passes: nothing reaches the helper while the switch is off.
    if (!downloaderReady()) return false;
    // Never download "somewhere": without a Music root there is no playlist to land in.
    const lib = folderRef.current || "";
    if (!lib) {
      setDlLogs("[error] Choose your Music folder first (Settings, Library). Downloads land in a playlist folder under it.\n");
      notify({ text: "Choose your Music folder first (Settings, Library)" });
      return false;
    }
    // The target may come from the synced queue file (written on another device): check it before
    // it becomes part of a path.
    const check = checkFolderName(target || DEFAULT_DOWNLOAD_TARGET);
    if (!check.ok) {
      const refusal = folderNameRefusal(target, check.reason);
      appendLog([`[error] ${refusal}`]);
      notify({ text: refusal });
      return false;
    }
    const folderName = check.name;
    // A queued link may come from the synced queue file, written by another device or an older build.
    if (isChannelLink(url)) {
      refuseChannelLink();
      return false;
    }
    // Before anything can wait from here on: no second start gets past the check above.
    slot.take();
    arriving.begins(lib, folderName, allTracks);
    activeDlRef.current = { lib, url, target: folderName, playlists, queued };
    dlOutputRef.current = "";
    // That link's own failure goes with it; another link's stays, with its Retry, until retried.
    setFailure((f) => (f && f.url !== url ? f : null));
    // A queue's log goes on from link to link: it holds what was said of each one's songs.
    const into = `${folderName}${playlists.length ? " + " + playlists.join(", ") : ""}`;
    setDlLogs((prev) => (queued ? `${capLog(prev)}[soundhood] queued link → ${into}\n` : ""));
    const playlist = isPlaylistLink(url);
    if (isMobile) {
      // Phone: yt-dlp lives inside the app (soundhood-ytdl plugin); the result comes back directly.
      const sep = lib.includes("\\") ? "\\" : "/";
      const outDir = `${lib.replace(/[\\/]+$/, "")}${sep}${folderName}`;
      const id = `dl-${Date.now()}`;
      slot.phoneId.current = id;
      try {
        const res = await invoke<PhoneDownloadResult>("plugin:soundhood-ytdl|download", {
          args: { url, outDir, playlist, id },
        });
        setDlLogs((prev) => prev + `\n[done] exit code: ${res.exitCode}\n`);
        noteDlOutput(res.log || "");
        await finishDownload(res.exitCode, res.files || []);
        return true;
      } catch (err) {
        slot.helperEnded();
        slot.release();
        setDlLogs((prev) => prev + `\n[error] ${String(err)}\n`);
        activeDlRef.current = { ...activeDlRef.current, queued: null };
        const said = plainReason(lastErrorLine(String(err)) || String(err).split("\n")[0]).slice(0, 120);
        endedBadly(said, { url, target: folderName, playlists, queued });
        // It started: its failure (with Retry) has said the rest.
        return true;
      }
    }
    try {
      await invoke("ytdlp_download_audio", {
        args: { url, libraryDir: lib, targetFolder: folderName, playlist },
      });
      return true;
    } catch (err) {
      // The host refused to start (a channel link, no Music folder, no yt-dlp): a toast says why too.
      slot.helperEnded();
      slot.release();
      setRun(null);
      setDlLogs((prev) => prev + `\n[error] ${String(err)}\n`);
      notify({ text: String(err).split("\n")[0].slice(0, 160) });
      return false;
    }
  }

  // After a download ended (either engine): rescan, file the new tracks into its own playlists,
  // drop a finished queued link. The slot stays taken until that is done (Undo last change waits
  // for it); then the next queued link starts.
  async function finishDownload(exitCode: number, filePaths: string[]) {
    // An end while no helper runs (none started, or its end came already, its files maybe still
    // being filed) is no download's: nothing is filed for it, into the last one's playlists or anywhere.
    if (!slot.helperRunning()) {
      appendLog([`[soundhood] an end with no download running (code ${exitCode}) was ignored`]);
      return;
    }
    slot.helperEnded();
    const lib = folderRef.current;
    let next = false;
    try {
      next = await fileDownload(exitCode, filePaths);
    } finally {
      slot.release();
    }
    if (exitCode === 0) newSongsRef.current.filed(lib, filePaths);
    if (next) setTimeout(() => nextQueuedRef.current(), 300);
  }
  /** Files what the download in flight produced; true when the queue's next link should start. */
  async function fileDownload(exitCode: number, filePaths: string[]): Promise<boolean> {
    const lib = folderRef.current;
    if (!lib) return false;
    const active = activeDlRef.current;
    let next = false;
    try {
      // Also of a download that failed: a playlist link with one video that is gone brought all the others.
      await titles.correct(active.lib, filePaths);
      arriving.over();
      const found = await invoke<Track[]>("scan_music_folder", { dir: lib });
      // Another folder chosen meanwhile keeps its songs on screen; the download is filed where it was for.
      if (folderRef.current === lib) setAllTracks(found);
      appendLog([`Found ${songCount(found.length)}`]);
      await loadPlaylists(lib);
      const targets = active.playlists;
      if (exitCode === 0 && filePaths.length && targets.length) {
        const paths = filePaths.filter((fp) => found.some((x) => x.path === fp));
        if (paths.length) {
          const { added, missed } = await addToPlaylists(lib, targets, paths);
          await loadPlaylists(lib);
          const files = `${paths.length} file${paths.length === 1 ? "" : "s"}`;
          if (added.length) setDlLogs((prev) => prev + `[soundhood] ${files} added to: ${added.join(", ")}\n`);
          if (missed.length) appendLog(missed.map((m) => `[error] ${files} not added to ${m.name}: ${m.reason}`));
          notify({ text: filedStatus(paths.length, added.length, missed) });
        }
      } else if (exitCode === 0) {
        notify({ text: `Downloaded ${filePaths.length} file${filePaths.length === 1 ? "" : "s"}` });
      }
      const retryWith = { url: active.url, target: active.target, playlists: active.playlists, queued: active.queued };
      if (active.queued) activeDlRef.current = { ...active, queued: null };
      if (exitCode !== 0) endedBadly(stopReason(dlOutputRef.current, exitCode), retryWith);
      else if (active.queued) {
        saveQueue(shareQueueRef.current.filter((q) => q.url !== active.queued!.url));
        next = true;
      }
    } catch (err) {
      notify({ text: `Refresh error: ${String(err)}` });
    }
    await refreshLastChange(lib);
    return next;
  }

  // Works through the queued links, each with its own destination.
  function runQueue() {
    if (slot.taken() || !shareQueue.length) return;
    if (!downloaderReady()) return;
    queueRunRef.current = [...shareQueue];
    runTotalRef.current = shareQueue.length;
    nextQueued();
  }
  function nextQueued() {
    // Switched off while the last one ran: the run ends here, quietly (the switch said so already).
    if (!downloaderRef.current) {
      queueRunRef.current = [];
      runTotalRef.current = 0;
      setRun(null);
      return;
    }
    const item = queueRunRef.current.shift();
    if (!item) {
      // The links left in the queue file are still waiting: after a Retry, the rest of a stopped run.
      const ran = !!run || runTotalRef.current > 0;
      const text = queueEndStatus(ran, ran || retriedQueuedRef.current ? shareQueueRef.current.length : 0);
      if (text) notify({ text });
      retriedQueuedRef.current = false;
      runTotalRef.current = 0;
      setRun(null);
      return;
    }
    setRun({ at: runTotalRef.current - queueRunRef.current.length, of: runTotalRef.current });
    startDownload(item.url, item.target || DEFAULT_DOWNLOAD_TARGET, item.playlists || [], item).then((started) => {
      if (started) return;
      // Refused before it started (a channel link, the host): the run ends, a toast says what still waits.
      queueRunRef.current = [];
      runTotalRef.current = 0;
      setRun(null);
      const text = queueEndStatus(false, shareQueueRef.current.length);
      if (text) notify({ text });
    });
  }
  const nextQueuedRef = useRef(nextQueued);
  nextQueuedRef.current = nextQueued;
  // Switched off: a queue run stops after the download in flight, and a failed one's Retry goes.
  useEffect(() => {
    if (downloader) return;
    const running = queueRunRef.current.length > 0 || runTotalRef.current > 0;
    queueRunRef.current = [];
    runTotalRef.current = 0;
    setRun(null);
    setFailure(null);
    if (running) notify({ text: "Downloader off: the queue stops after this download" });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [downloader]);
  const finishDownloadRef = useRef(finishDownload);
  finishDownloadRef.current = finishDownload;

  return {
    shareQueue,
    setShareQueue,
    sharedLink,
    queueInput,
    setQueueInput,
    queueDraft,
    setQueueDraft,
    draftError,
    openDraft,
    closeDraft,
    dlBusy: slot.busy,
    downloadTaken: slot.taken,
    dlRunning: slot.running,
    dlTitling: slot.titling,
    failure,
    dismissFailure: () => setFailure(null),
    run,
    dlTarget,
    setDlTarget,
    dlPlaylists,
    setDlPlaylists,
    targetOptions,
    dlProgress: slot.progress,
    dlSeconds: slot.seconds,
    canCancel: slot.canCancel,
    lastDownloadRef,
    finishDownloadRef,
    noteDlOutput,
    queueLink,
    confirmQueueDraft,
    checkDraftFolder,
    pasteLink,
    addQueueInput,
    copyQueuedLink,
    removeQueuedLink,
    chooseDlPlaylists,
    chooseTarget,
    runQueue,
    cancelPhoneDownload: slot.cancelPhoneDownload,
  };
}
