// What the PC says about ffmpeg: the row's help line in each state, the notice of a download that waits for it, the
// sizes and the progress, all in plain words. That the host uses the same refusal is held by tools/lint/ffmpeg-words.test.mjs.
// @ts-expect-error vitest is installed in tools/, not in app/: tools/ runs this file.
import { describe, expect, it } from "vitest";
import type { FfmpegState } from "../../hooks/useFfmpeg";
import { FFMPEG_NEEDED_FIRST, ffmpegHelp, ffmpegNotice, ffmpegProgress, mb, needsFfmpeg } from "./ffmpegWords";

const WINDOWS: FfmpegState = { source: "missing", canFetch: true, bytes: 81_589_449, version: "8.1", fetching: false };
// Where Soundhood has no build to get (macOS, Linux on ARM).
const ELSEWHERE: FfmpegState = { ...WINDOWS, canFetch: false, bytes: 0 };
// The host's two refusals (ffmpeg.rs), held to these words by tools/lint/ffmpeg-words.test.mjs.
const NEEDED = "ffmpeg is needed first: Get ffmpeg in Settings, YouTube.";
const NEEDED_ON_PATH = "ffmpeg is needed first: install ffmpeg and ffprobe so that they are on PATH.";
// En and em dash, by their code points (the characters themselves may not stand in a file).
const DASHES = new RegExp(`[${String.fromCharCode(0x2013, 0x2014)}]`);

describe("ffmpeg words", () => {
  it("knows the host's refusals, and nothing else, as the ones that need ffmpeg", () => {
    expect(needsFfmpeg(NEEDED)).toBe(true);
    expect(needsFfmpeg(` ${NEEDED}\n`)).toBe(true);
    expect(needsFfmpeg(NEEDED_ON_PATH)).toBe(true);
    expect(NEEDED_ON_PATH.startsWith(FFMPEG_NEEDED_FIRST)).toBe(true);
    expect(needsFfmpeg("Could not find yt-dlp in: ~/bin")).toBe(false);
    expect(needsFfmpeg("ERROR: Postprocessing: ffprobe and ffmpeg not found")).toBe(false);
  });

  it("says sizes in whole megabytes and how far a fetch is", () => {
    expect(mb(81_589_449)).toBe("82 MB");
    expect(mb(56_481_012)).toBe("56 MB");
    expect(ffmpegProgress(null)).toBe("Starting");
    expect(ffmpegProgress({ stage: "download", done: 32_635_780, total: 81_589_449 })).toBe("32 of 82 MB");
    expect(ffmpegProgress({ stage: "download", done: 0, total: 81_589_449 })).toBe("0 of 82 MB");
    expect(ffmpegProgress({ stage: "download", done: 5_000_000, total: 0 })).toBe("5 MB so far");
    expect(ffmpegProgress({ stage: "unpack", done: 10, total: 20 })).toBe("Unpacking");
  });

  it("says where ffmpeg comes from", () => {
    expect(ffmpegHelp(null, false, null, "")).toBe("Looking for it");
    expect(ffmpegHelp({ ...WINDOWS, source: "path" }, false, null, "")).toBe("On this PC: ffmpeg and ffprobe are on PATH. Nothing to get.");
    expect(ffmpegHelp({ ...WINDOWS, source: "bundled" }, false, null, "")).toBe("Comes with Soundhood");
    expect(ffmpegHelp({ ...WINDOWS, source: "fetched" }, false, null, "")).toBe("Got by Soundhood: FFmpeg 8.1 (LGPL) from FFmpeg-Builds on GitHub");
    expect(ffmpegHelp(WINDOWS, false, null, "")).toBe(
      "Downloads need it to make song files, and this PC has none. FFmpeg 8.1 (LGPL) from FFmpeg-Builds on GitHub, 82 MB.",
    );
    // Where Soundhood has no build to get (macOS, Linux on ARM): PATH, as before.
    expect(ffmpegHelp(ELSEWHERE, false, null, "")).toBe(
      "Downloads need it to make song files. Install ffmpeg and ffprobe so that they are on PATH.",
    );
    // ffmpeg on PATH without ffprobe: Get ffmpeg brings both; where there is none to get, downloads go without it.
    expect(ffmpegHelp({ ...WINDOWS, source: "alone" }, false, null, "")).toBe(
      "On this PC: ffmpeg is on PATH, but ffprobe, which downloads need too, is not. FFmpeg 8.1 (LGPL) from FFmpeg-Builds on GitHub, 82 MB.",
    );
    expect(ffmpegHelp({ ...ELSEWHERE, source: "alone" }, false, null, "")).toBe(
      "On this PC: ffmpeg is on PATH, but ffprobe is not. Downloads try without it. Install ffprobe so that it is on PATH too.",
    );
    expect(ffmpegHelp(WINDOWS, true, { stage: "download", done: 40_000_000, total: 81_589_449 }, "")).toBe("Getting it: 40 of 82 MB");
    expect(ffmpegHelp(WINDOWS, false, null, "no internet")).toBe("Could not get it: no internet");
  });

  it("says why a download waits, what Get ffmpeg brings, and that the link waits", () => {
    expect(ffmpegNotice(WINDOWS, false, null, "")).toEqual({
      title: "This PC needs ffmpeg first",
      text: "Downloads need ffmpeg to make song files, and this PC has none. Get FFmpeg 8.1 (LGPL) from FFmpeg-Builds on GitHub, 82 MB. The link waits in the download queue. It goes on once ffmpeg is here.",
    });
    expect(ffmpegNotice(WINDOWS, true, null, "").title).toBe("Getting ffmpeg");
    expect(ffmpegNotice(WINDOWS, false, null, "no internet")).toEqual({
      title: "Could not get ffmpeg",
      text: "no internet The link waits in the download queue.",
    });
    expect(ffmpegNotice(ELSEWHERE, false, null, "").text).toContain("Install them so that they are on PATH.");
    expect(ffmpegNotice({ ...WINDOWS, source: "alone" }, false, null, "").text).toBe(
      "Downloads need ffprobe, which comes with ffmpeg, and this PC has ffmpeg alone. Get FFmpeg 8.1 (LGPL) from FFmpeg-Builds on GitHub, 82 MB. The link waits in the download queue. It goes on once ffmpeg is here.",
    );
  });

  it("uses no long dashes", () => {
    const sources = ["path", "bundled", "fetched", "alone", "missing"] as const;
    const said = [
      ...[WINDOWS, ELSEWHERE].flatMap((s) => sources.map((source) => ffmpegHelp({ ...s, source }, false, null, ""))),
      ...[WINDOWS, ELSEWHERE].flatMap((s) => sources.flatMap((source) => Object.values(ffmpegNotice({ ...s, source }, false, null, "")))),
      ...Object.values(ffmpegNotice(WINDOWS, true, { stage: "unpack", done: 1, total: 2 }, "")),
      NEEDED,
      NEEDED_ON_PATH,
    ];
    for (const s of said) expect(s).not.toMatch(DASHES);
  });
});
