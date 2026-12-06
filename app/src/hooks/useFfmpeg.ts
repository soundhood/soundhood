// ffmpeg on the PC: where the ffmpeg a download uses comes from (Settings, YouTube), and Get ffmpeg, which has the host
// fetch the pinned LGPL build and check it (app/src-tauri/src/ffmpeg.rs). Only when the user presses it, never by itself.
// A download started while this PC has no ffmpeg is refused by the host before yt-dlp runs (useDownloads): its link waits
// in the queue, the notice says why and offers Get ffmpeg, and once ffmpeg is here that link goes on (a queue that was
// running runs again). The phone carries its own ffmpeg: nothing here runs there.
import { useEffect, useLayoutEffect, useRef, useState, type MutableRefObject } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { FFMPEG_STOPPED } from "../features/ingest/ffmpegWords";
import type { Notices } from "./useNotices";

/** Where it comes from (sidecar.rs `FfmpegSource`; "alone": ffmpeg on PATH without ffprobe). */
export type FfmpegSource = "fetched" | "bundled" | "path" | "alone" | "missing";
/** `ffmpeg_state`. */
export type FfmpegState = { source: FfmpegSource; canFetch: boolean; bytes: number; version: string; fetching: boolean };
/** `ffmpeg:progress`: bytes done of `total` (0 while unknown). */
export type FfmpegProgress = { stage: "download" | "unpack"; done: number; total: number };
type Fetched = { state: FfmpegState; log: string[] };

/** The link a download needed ffmpeg for, and whether a queue was running then. */
export type FfmpegWaiting = { url: string; run: boolean };

/** How useDownloads says that a download needed ffmpeg (App wires the two together). */
export type FfmpegNeeded = { needed: (url: string, run: boolean) => void };
export const NO_FFMPEG: FfmpegNeeded = { needed: () => {} };

export type Ffmpeg = ReturnType<typeof useFfmpeg>;

type FfmpegArgs = {
  isMobile: boolean;
  notices: Notices;
  appendLog: (lines: string[]) => void;
  /** Filled in here, called by useDownloads. */
  neededRef: MutableRefObject<FfmpegNeeded>;
  /** Once ffmpeg is here: the link that waited for it goes on, or the queue runs again. */
  goOn: (w: FfmpegWaiting) => void;
};

export function useFfmpeg({ isMobile, notices, appendLog, neededRef, goOn }: FfmpegArgs) {
  const [state, setState] = useState<FfmpegState | null>(null);
  const [fetching, setFetching] = useState(false);
  const [progress, setProgress] = useState<FfmpegProgress | null>(null);
  // Why the last fetch did not work, "" when it did or none ran.
  const [error, setError] = useState("");
  // The notice shows while a link waits for ffmpeg.
  const [waiting, setWaiting] = useState<FfmpegWaiting | null>(null);
  const waitingRef = useRef<FfmpegWaiting | null>(null);
  const fetchingRef = useRef(false);
  // The newest render's: a fetch ends seconds after the press that started it.
  const goOnRef = useRef(goOn);

  /** Asks the host where ffmpeg comes from now (Settings opens; a download was refused). Nothing leaves the PC. */
  async function refresh() {
    if (isMobile) return;
    try {
      setState(await invoke<FfmpegState>("ffmpeg_state"));
    } catch {
      // The row keeps saying it is looking.
    }
  }

  function wait(w: FfmpegWaiting | null) {
    waitingRef.current = w;
    setWaiting(w);
  }

  useLayoutEffect(() => {
    goOnRef.current = goOn;
    neededRef.current = {
      needed: (url, run) => {
        appendLog(["[soundhood] the download waits for ffmpeg; it is in the download queue"]);
        wait({ url, run });
        if (!fetchingRef.current) setError("");
        void refresh();
      },
    };
  });

  // How far a fetch is, from the host. Heard only while one runs.
  useEffect(() => {
    if (isMobile) return;
    let un: (() => void) | undefined;
    let live = true;
    listen<FfmpegProgress>("ffmpeg:progress", (e) => {
      if (fetchingRef.current) setProgress(e.payload);
    })
      .then((u) => (live ? (un = u) : u()))
      .catch(() => {});
    return () => {
      live = false;
      un?.();
    };
  }, [isMobile]);

  /** Get ffmpeg, or Get again: one at a time; what the host said goes to the log. */
  async function get() {
    if (isMobile || fetchingRef.current) return;
    fetchingRef.current = true;
    setFetching(true);
    setProgress(null);
    setError("");
    appendLog(["[soundhood] getting ffmpeg"]);
    try {
      const res = await invoke<Fetched>("ffmpeg_fetch");
      appendLog(res.log);
      setState(res.state);
      const w = waitingRef.current;
      wait(null);
      notices.notify({ text: w ? "ffmpeg is ready. The download goes on." : "ffmpeg is ready" });
      if (w) goOnRef.current(w);
    } catch (err) {
      const reason = String(err);
      appendLog([`[error] ffmpeg: ${reason}`]);
      if (reason === FFMPEG_STOPPED) notices.notify({ text: FFMPEG_STOPPED });
      else setError(reason.split("\n")[0].slice(0, 160));
      void refresh();
    } finally {
      fetchingRef.current = false;
      setFetching(false);
      setProgress(null);
    }
  }

  function stop() {
    void invoke("ffmpeg_fetch_stop").catch(() => {});
  }

  /** "Not now", Close: the notice goes; the link stays in the queue. */
  function dismiss() {
    wait(null);
    setError("");
  }

  return { state, fetching, progress, error, waiting, refresh, get, stop, dismiss };
}
