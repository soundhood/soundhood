// Getting music in: links shared, pasted or typed into the app and the "Where should this go?"
// draft, the queue of links waiting (linkQueue.ts), running a download on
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
// A download YouTube turned away is no failure: its link waits and is tried again (refused.ts). Nor is one the PC's host
// refuses because ffmpeg is missing: its link waits in the queue too, and the notice offers Get ffmpeg (useFfmpeg.ts).
import { useEffect, useRef, useState, type MutableRefObject } from "react";
import { invoke } from "@tauri-apps/api/core";
import { CHANNEL_REFUSAL, isCancel, isChannelLink, lastErrorLine, progressIn, queueEndStatus, stopReason } from "../downloads";
import { capLog } from "../coreIpc";
import { ENRICHING_NEW } from "../features/enrich/enrichWords";
import type { UnsureSong } from "../features/enrich/unsureWords";
import type { NewSongs } from "../features/enrich/useNewSongs";
import { needsFfmpeg } from "../features/ingest/ffmpegWords";
import type { FfmpegNeeded } from "./useFfmpeg";
import { checkFolderName, folderNameRefusal } from "../folderName";
import { firstUrl, isPlaylistLink } from "../lib/links";
import { DEFAULT_DOWNLOAD_TARGET } from "../lib/store";
import type { PhoneDownloadResult, PlaylistFile, QueuedLink, Setter, Track } from "../lib/types";
import type { End } from "../lib/refusedWait";
import { noInternet, refusedByYouTube } from "../refusal";
import { asQueued, since, useRefused, type DownloadStart } from "./refused";
import type { Notices } from "./useNotices";
import { useSharedLinks } from "./useSharedLinks";
import { useDownloadSlot } from "./downloadSlot";
import { useDownloadTarget } from "./downloadTarget";
import { useNewTitles } from "./newTitles";
import { arriving } from "../lib/arriving";
import { fileSongs } from "./fileSongs";
import { useLinkDraft } from "./linkDraft";
import { useLinkQueue } from "./linkQueue";
import { songCount } from "../features/library/trackInfo";

// The yt-dlp listeners live in their own file; the shell imports them from here, as before.
export { useYtdlpEvents } from "./useYtdlpEvents";

export type Downloads = ReturnType<typeof useDownloads>;

/** A download that ran and failed: what the error row says, its link, and how to try again. */
export type DownloadFailure = { title: string; detail: string; url: string; retry: () => void; /** YouTube refused it: "Why?". */ refused: boolean };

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
  /** The phone's downloader is being updated or checked. */
  helperBusyRef: MutableRefObject<boolean>;
  /** "Clean up and enrich new downloads": told of every filed download; its short write is waited for. */
  newSongsRef: MutableRefObject<NewSongs>;
  /** Told when the PC's host refused a download because ffmpeg is missing (useFfmpeg). */
  ffmpegRef: MutableRefObject<FfmpegNeeded>;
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
  helperBusyRef,
  newSongsRef,
  ffmpegRef,
}: DownloadsArgs) {
  const notify = notices.notify;
  const busyWith = () => (busyRef.current === ENRICHING_NEW ? "" : busyRef.current);
  // Where downloads land and which playlists they join (downloadTarget.ts).
  const { dlTarget, setDlTarget, dlPlaylists, setDlPlaylists, dlPlaylistsRef, targetOptions, chooseDlPlaylists, chooseTarget } = useDownloadTarget({
    allTracks,
    notify,
  });
  // The links waiting, stored and written into the library (linkQueue.ts).
  const { shareQueue, setShareQueue, shareQueueRef, saveQueue, newerOf, keepLink, linkDone, copyQueuedLink, removeQueuedLink } = useLinkQueue({ isMobile, folder, folderRef, notify });
  const [sharedLink, setSharedLink] = useState<string>("");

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
  // "Where should this go?" for a link that arrives (linkDraft.ts).
  const { queueInput, setQueueInput, queueDraft, setQueueDraft, draftError, setDraftError, queueLink, openDraft, closeDraft, checkDraftFolder, pasteLink, addQueueInput } =
    useLinkDraft({ notify, downloaderReady, refuseChannelLink, dlTarget, dlPlaylistsRef });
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
    // Asked for anew: all of it comes, also what an earlier, refused download of it brought.
    if (downloadNow && refused.waiting()?.url !== url && !slot.taken()) refused.anew(url);
    // The slot as it is now: a render's copy of it may be older than a download that just started.
    const busy = slot.taken() ? "a download is running" : busyWith();
    // While a link waits (YouTube refused it), Download means: try that one now, then this one.
    const first = downloadNow && !busy ? refused.waiting() : null;
    if (downloadNow && !isMobile && !busy) {
      void chooseTarget(check.name);
      void chooseDlPlaylists(d.playlists);
    }
    if (downloadNow && !isMobile && !busy && !first) {
      closeDraft();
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
    if (first) {
      if (first.url !== url) notify({ text: "Link queued. The one that waits is tried first." });
      refused.tryThen([item]);
    } else if (downloadNow && !busy) {
      queueRunRef.current = [];
      setRun(null);
      startDownload(item.url, item.target || DEFAULT_DOWNLOAD_TARGET, item.playlists || [], item);
    } else {
      notify({ text: busy ? `Link queued: ${busy}` : "Link queued" });
    }
  }
  // A link shared into the phone: at once, or once startup has read the stored switch and the
  // first-launch setup has closed; then it goes the way the stored switch says (off, or a store that
  // could not be read: the toast saying where to turn it on).
  useSharedLinks({ prefsLoaded, setupOpen, take: queueLink });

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
  const titles = useNewTitles({ folderRef, setAllTracks, refreshLastChange, appendLog, busyNow, setTitling: slot.setTitling, sayUnsure: (lib, songs) => newSongsRef.current.unsure(lib, songs) });
  const [failure, setFailure] = useState<DownloadFailure | null>(null);
  // While "Download queue" runs: which link of how many (the download toast says "2 of 5").
  const [run, setRun] = useState<{ at: number; of: number } | null>(null);
  const runTotalRef = useRef(0);
  // A queued link's Retry after its run stopped: when it has downloaded, the toast says how many
  // links still wait (the run is over; nothing else starts by itself).
  const retriedQueuedRef = useRef(false);

  const lastDownloadRef = useRef<string[]>([]);
  // The download in flight: its library, and its destination, the sheet's choices or a queued link's own.
  const activeDlRef = useRef<{ lib: string } & DownloadStart>({ lib: "", url: "", target: DEFAULT_DOWNLOAD_TARGET, playlists: [], queued: null, at: 0 });
  const queueRunRef = useRef<QueuedLink[]>([]);
  /** The queue's run is over; the links left wait for the user. */
  function endRun() {
    queueRunRef.current = [];
    runTotalRef.current = 0;
    setRun(null);
  }
  const refused = useRefused({
    folder, folderRef, downloaderRef, notify, appendLog, shareQueueRef, newerOf, keepLink,
    queueRunRef, runTotalRef, setRun, endRun, failed, clearFailure,
    start: startQueued,
    busy: () => slot.taken() || !!busyWith() || helperBusyRef.current,
  });

  // Output of the download in flight (its tail), for the reason a queued download stopped, and the
  // progress the PC's yt-dlp prints ("[download]  45.3%"; the phone's plugin sends its own figure).
  const dlOutputRef = useRef<string>("");
  // YouTube turned the download in flight away, as one of its lines said.
  const refusedRef = useRef(false);
  const noInternetRef = useRef(false);
  const endOf = (exitCode: number): End => (exitCode === 0 ? "other" : refusedRef.current ? "refused" : noInternetRef.current ? "noInternet" : "other");
  function noteDlOutput(text: string) {
    if (!text) return;
    if (noInternet(text)) noInternetRef.current = true;
    if (refusedByYouTube(activeDlRef.current.url, text)) refusedRef.current = true;
    dlOutputRef.current = (dlOutputRef.current + text).slice(-4000);
    if (!isMobile) {
      const p = progressIn(text);
      if (p >= 0) slot.setProgress(p);
    }
  }

  function clearFailure(url: string) {
    setFailure((f) => (f && (url ? f.url === url : f.refused) ? null : f));
  }

  /** A channel link is refused where it enters (paste, share, queue, download), in one plain line. */
  function refuseChannelLink() {
    appendLog([`[error] ${CHANNEL_REFUSAL}`]);
    notify({ text: CHANNEL_REFUSAL });
  }

  /**
   * The error row and a toast with Retry ("" = no toast), for a download that ran and failed. A Retry
   * pressed while another download runs starts nothing and loses nothing: the error row keeps its
   * Retry, and a toast says why, with Retry again.
   */
  function failed(title: string, text: string, detail: string, retryWith: DownloadStart): () => void {
    const retry = () => {
      if (slot.taken()) {
        notify({ text: "Not retried: a download is running", action: { label: "Retry", onClick: retry } });
        return;
      }
      setFailure(null);
      if (refused.waiting()) return refused.tryThen([keepLink(asQueued(retryWith), since(retryWith))]);
      endRun();
      retriedQueuedRef.current = !!retryWith.queued;
      if (retryWith.queued) void startQueued(retryWith.queued);
      else void startDownload(retryWith.url, retryWith.target, retryWith.playlists, null);
    };
    setFailure({ title, detail, url: retryWith.url, retry, refused: refusedRef.current });
    if (text) notify({ text, action: { label: "Retry", onClick: retry } });
    return retry;
  }

  /**
   * A download that ran and did not end well. A queue run ends with it. The link stays queued, and its Retry downloads
   * it alone. What the user cancelled is no error.
   */
  function endedBadly(reason: string, retryWith: DownloadStart) {
    const inRun = !!retryWith.queued && runTotalRef.current > 0;
    endRun();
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
    activeDlRef.current = { lib, url, target: folderName, playlists, queued, at: Date.now() };
    dlOutputRef.current = "";
    refusedRef.current = noInternetRef.current = false;
    const again = refused.started(lib);
    const done = refused.done(url, lib, folderName);
    // That link's own failure goes with it; another link's stays, with its Retry, until retried.
    setFailure((f) => (f && f.url !== url ? f : null));
    // A queue's log goes on from link to link: it holds what was said of each one's songs. The lines of a refused try
    // stay above those of the next one.
    const into = `${folderName}${playlists.length ? " + " + playlists.join(", ") : ""}`;
    setDlLogs((prev) => (again || queued ? capLog(prev) : "") + (queued ? `[soundhood] queued link → ${into}\n` : ""));
    const playlist = isPlaylistLink(url);
    if (isMobile) {
      // Phone: yt-dlp lives inside the app (soundhood-ytdl plugin); the result comes back directly.
      const sep = lib.includes("\\") ? "\\" : "/";
      const outDir = `${lib.replace(/[\\/]+$/, "")}${sep}${folderName}`;
      const id = `dl-${Date.now()}`;
      slot.phoneId.current = id;
      try {
        const res = await invoke<PhoneDownloadResult>("plugin:soundhood-ytdl|download", {
          args: { url, outDir, playlist, id, done },
        });
        noteDlOutput(res.error || res.log || "");
        // Cancelled: what its lines said before is no reason to try again.
        if (isCancel(stopReason(res.log || "", 1))) refusedRef.current = noInternetRef.current = false;
        // An end with an error and nothing to file from it is the same as one that was only said.
        if (typeof res.error === "string" && !res.files?.length && !refusedRef.current && !refused.broughtBefore(activeDlRef.current)) throw res.error;
        setDlLogs((prev) => prev + `\n[done] exit code: ${res.exitCode}\n`);
        await finishDownload(res.exitCode, res.files || [], res.done || []);
        return true;
      } catch (err) {
        slot.helperEnded();
        slot.release();
        setDlLogs((prev) => prev + `\n[error] ${String(err)}\n`);
        noteDlOutput(String(err));
        // Cancelled by the user: what its lines said before is no reason to try again.
        if (isCancel(String(err))) refusedRef.current = noInternetRef.current = false;
        if (refused.ended(activeDlRef.current, endOf(1), [])) return true;
        const own = { ...activeDlRef.current, queued };
        const retryWith = refusedRef.current ? refused.kept(own) : own;
        const reason = refusedRef.current ? refused.said(url) : (lastErrorLine(String(err)) || String(err).split("\n")[0]).slice(0, 120);
        activeDlRef.current = { ...activeDlRef.current, queued: null };
        endedBadly(reason, retryWith);
        // It started: its failure (with Retry) has said the rest.
        return true;
      }
    }
    try {
      await invoke("ytdlp_download_audio", {
        args: { url, libraryDir: lib, targetFolder: folderName, playlist, done },
      });
      return true;
    } catch (err) {
      // The host refused to start (a channel link, no Music folder, no yt-dlp): a toast says why too.
      slot.helperEnded();
      slot.release();
      // Nothing is arriving: no download ran.
      arriving.over();
      const inRun = runTotalRef.current > 0;
      setRun(null);
      setDlLogs((prev) => prev + `\n[error] ${String(err)}\n`);
      if (needsFfmpeg(String(err))) {
        // No ffmpeg on this PC: no failure. The link waits in the queue, and the notice offers to get ffmpeg.
        keepLink(asQueued(activeDlRef.current), since(activeDlRef.current));
        ffmpegRef.current.needed(url, inRun);
        return false;
      }
      notify({ text: String(err).split("\n")[0].slice(0, 160) });
      return false;
    }
  }

  // After a download ended (either engine): rescan, file the new tracks into its own playlists,
  // drop a finished queued link. The slot stays taken until that is done (Undo last change waits
  // for it); then the next queued link starts.
  // `done`: the downloader's record of the songs this link has brought so far.
  async function finishDownload(exitCode: number, filePaths: string[], done: string[] = []) {
    // An end while no helper runs (none started, or its end came already, its files maybe still
    // being filed) is no download's: nothing is filed for it, into the last one's playlists or anywhere.
    if (!slot.helperRunning()) {
      appendLog([`[soundhood] an end with no download running (code ${exitCode}) was ignored`]);
      return;
    }
    slot.helperEnded();
    const waits = refused.ended(activeDlRef.current, endOf(exitCode), filePaths);
    // What a refused try brought stays, so it is filed like any other song.
    const tried = waits || refused.broughtBefore(activeDlRef.current);
    const lib = folderRef.current;
    let next = false;
    let unsure: UnsureSong[] = [];
    try {
      ({ next, unsure } = await fileDownload(exitCode, filePaths, done, waits, tried));
    } finally {
      slot.release();
    }
    if (exitCode === 0 || tried) newSongsRef.current.filed(lib, filePaths, unsure);
    else newSongsRef.current.unsure(lib, unsure);
    if (next) setTimeout(() => nextQueuedRef.current(), 300);
  }
  /**
   * Files what the download in flight produced (`waits`: its link is tried again; `tried`: it was refused, now or
   * before). `next`: the queue's next link should start; `unsure`: its songs whose artist may be wrong.
   */
  async function fileDownload(exitCode: number, filePaths: string[], done: string[], waits: boolean, tried: boolean): Promise<{ next: boolean; unsure: UnsureSong[] }> {
    const lib = folderRef.current;
    if (!lib) return { next: false, unsure: [] };
    const active = activeDlRef.current;
    let next = false;
    let added: string[] = [];
    let unsure: UnsureSong[] = [];
    try {
      // Also of a download that failed: a playlist link with one video that is gone brought all the others.
      unsure = await titles.correct(active.lib, filePaths);
      arriving.over();
      const found = await invoke<Track[]>("scan_music_folder", { dir: lib });
      // Another folder chosen meanwhile keeps its songs on screen; the download is filed where it was for.
      if (folderRef.current === lib) setAllTracks(found);
      appendLog([`Found ${songCount(found.length)}`]);
      await loadPlaylists(lib);
      const there = new Set(found.map((t) => t.path));
      const adds = refused.filing(active, filePaths).map((a) => ({ ...a, paths: a.paths.filter((p) => there.has(p)) }));
      if ((exitCode === 0 || tried) && adds.some((a) => a.paths.length)) {
        added = await fileSongs({ lib, adds, notify, loadPlaylists, setDlLogs, appendLog });
      } else if ((exitCode === 0 || (tried && filePaths.length)) && !(filePaths.length && adds.length)) {
        notify({ text: `Downloaded ${filePaths.length} file${filePaths.length === 1 ? "" : "s"}` });
      }
      // Refused, and not tried again (its link was taken out of the queue): plain words all the same.
      const retryWith = refusedRef.current && exitCode !== 0 && !waits ? refused.kept(active) : { ...active };
      const output = refusedRef.current ? `ERROR: ${refused.said(active.url)}` : dlOutputRef.current;
      if (!waits) {
        // (While its link waits nothing failed, the notice says so, and the rest of the run waits behind it.)
        if (active.queued) activeDlRef.current = { ...active, queued: null };
        if (exitCode !== 0) endedBadly(stopReason(output, exitCode), retryWith);
        else if (active.queued) {
          linkDone(active.queued);
          next = true;
        }
      }
    } catch (err) {
      notify({ text: `Refresh error: ${String(err)}` });
    }
    if (exitCode === 0) refused.anew(active.url);
    else if (tried && done.length + filePaths.length + added.length) refused.brought(active, done, filePaths, added);
    await refreshLastChange(lib);
    return { next, unsure };
  }

  /** A link of the queue, into the folder and the playlists the queue has for it now. */
  function startQueued(item: QueuedLink): Promise<boolean> {
    const now = shareQueueRef.current.find((q) => q.url === item.url) ?? item;
    return startDownload(now.url, now.target || DEFAULT_DOWNLOAD_TARGET, now.playlists || [], now);
  }
  /**
   * One link of the queue, now, as a queued link goes (its folder and playlists as the queue has them): the one that
   * waited for ffmpeg. While a link YouTube refused waits, that one is tried first, as for any Download.
   */
  function downloadQueuedLink(url: string) {
    const item = shareQueueRef.current.find((q) => q.url === url);
    if (!item) return;
    if (refused.waiting()) return refused.tryThen([item]);
    void startQueued(item);
  }
  // Works through the queued links, each with its own destination.
  function runQueue() {
    if (slot.taken() || !shareQueue.length) return;
    if (!downloaderReady()) return;
    if (refused.waiting()) return refused.tryThen(shareQueue);
    queueRunRef.current = [...shareQueue];
    runTotalRef.current = shareQueue.length;
    nextQueued();
  }
  function nextQueued() {
    // Switched off while the last one ran: the run ends here, quietly (the switch said so already).
    if (!downloaderRef.current) return endRun();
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
    startQueued(item).then((started) => {
      if (started) return;
      // Refused before it started (a channel link, the host): the run ends, a toast says what still waits.
      endRun();
      const text = queueEndStatus(false, shareQueueRef.current.length);
      if (text) notify({ text });
    });
  }
  const nextQueuedRef = useRef(nextQueued);
  nextQueuedRef.current = nextQueued;
  // Switched off: a queue run stops after the download in flight, and a failed one's Retry goes.
  useEffect(() => {
    if (downloader) return;
    const running = !refused.waiting() && (queueRunRef.current.length > 0 || runTotalRef.current > 0);
    endRun();
    refused.forget("");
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
    refused,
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
    removeQueuedLink: (url: string) => {
      refused.forget(url);
      removeQueuedLink(url);
    },
    chooseDlPlaylists,
    chooseTarget,
    runQueue,
    downloadQueuedLink,
    cancelPhoneDownload: slot.cancelPhoneDownload,
  };
}
