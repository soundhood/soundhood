// What the PC says about ffmpeg (Settings, YouTube, and the notice of a download that needs it), in one place. ffmpeg turns
// what yt-dlp downloads into a song file; ffprobe, which comes with it, tells yt-dlp what it got. The host's side is
// app/src-tauri/src/ffmpeg.rs.
import type { FfmpegProgress, FfmpegState } from "../../hooks/useFfmpeg";

/** What the host refuses a download with when this PC has no ffmpeg (ffmpeg.rs `NEEDED`): never shown as an error. */
export const FFMPEG_NEEDED = "ffmpeg is needed first: Get ffmpeg in Settings, YouTube.";
/** What the host says of a fetch the user stopped. */
export const FFMPEG_STOPPED = "Stopped. Nothing was installed.";

/** The host refused a download because ffmpeg is missing. */
export function needsFfmpeg(err: string): boolean {
  return err.trim().startsWith(FFMPEG_NEEDED);
}

/** Bytes as whole megabytes, as a download size is said ("82 MB"). */
export function mb(bytes: number): string {
  return `${Math.max(1, Math.round(bytes / 1_000_000))} MB`;
}

const FROM = "FFmpeg-Builds on GitHub";

/** Where it would come from, with its size: "FFmpeg 8.1 (LGPL) from FFmpeg-Builds on GitHub, 82 MB". */
export function ffmpegOffer(s: FfmpegState): string {
  return `FFmpeg ${s.version} (LGPL) from ${FROM}, ${mb(s.bytes)}`;
}

/** How far a fetch is, in a few words. */
export function ffmpegProgress(p: FfmpegProgress | null): string {
  if (!p) return "Starting";
  if (p.stage === "unpack") return "Unpacking";
  if (!p.total) return `${mb(p.done)} so far`;
  return `${Math.floor(p.done / 1_000_000)} of ${mb(p.total)}`;
}

/** The help line of the Settings row ("ffmpeg"), for what the host said. */
export function ffmpegHelp(s: FfmpegState | null, fetching: boolean, progress: FfmpegProgress | null, error: string): string {
  if (fetching) return `Getting it: ${ffmpegProgress(progress)}`;
  if (!s) return "Looking for it";
  if (error) return `Could not get it: ${error}`;
  switch (s.source) {
    case "path":
      return "On this PC: ffmpeg and ffprobe are on PATH. Nothing to get.";
    case "bundled":
      return "Comes with Soundhood";
    case "fetched":
      return `Got by Soundhood: FFmpeg ${s.version} (LGPL) from ${FROM}`;
    case "missing":
      return s.canFetch
        ? `Downloads need it to make song files, and this PC has none. ${ffmpegOffer(s)}.`
        : "Downloads need it to make song files. Install ffmpeg and ffprobe so that they are on PATH.";
  }
}

/** The notice of a download that needs ffmpeg first: its title and text. */
export function ffmpegNotice(s: FfmpegState | null, fetching: boolean, progress: FfmpegProgress | null, error: string): { title: string; text: string } {
  const waits = "The link waits in the download queue.";
  if (fetching) return { title: "Getting ffmpeg", text: `${ffmpegProgress(progress)}, from ${FROM}. ${waits}` };
  if (error) return { title: "Could not get ffmpeg", text: `${error} ${waits}` };
  if (s && !s.canFetch) return { title: "This PC needs ffmpeg first", text: `Downloads need ffmpeg and ffprobe to make song files. Install them so that they are on PATH. ${waits}` };
  const offer = s ? ` Get ${ffmpegOffer(s)}.` : "";
  return { title: "This PC needs ffmpeg first", text: `Downloads need ffmpeg to make song files, and this PC has none.${offer} ${waits} It goes on once ffmpeg is here.` };
}
