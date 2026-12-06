// ffmpeg on the PC (hooks/useFfmpeg.ts): the row in Settings, YouTube that says where it comes from, with Get ffmpeg
// while there is none and Get again once Soundhood got it, and the notice of a download that waits for it. The phone
// carries its own ffmpeg and shows neither.
import { useEffect } from "react";
import { Button, SettingRow, type Notice, type NoticeAction } from "../../design";
import { useApp } from "../../app/context";
import { ffmpegHelp, ffmpegNotice } from "./ffmpegWords";

/** Settings, YouTube, on the PC: "ffmpeg". It asks the host where ffmpeg comes from each time it shows. */
export function FfmpegRow() {
  const { ffmpeg, dl } = useApp();
  const { state, fetching, progress, error } = ffmpeg;
  const refresh = ffmpeg.refresh;
  useEffect(() => {
    void refresh();
    // Once, when the row comes: the host is asked again after a fetch and when a download needed ffmpeg.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  const help = ffmpegHelp(state, fetching, progress, error);
  let button = null;
  if (fetching) {
    button = (
      <Button small variant="text" onClick={ffmpeg.stop}>
        Stop
      </Button>
    );
  } else if (state && state.canFetch && (state.source === "missing" || state.source === "fetched")) {
    // Not while a download runs: it may be using the ffmpeg that would be replaced.
    button = (
      <Button small onClick={() => void ffmpeg.get()} disabled={dl.dlBusy}>
        {state.source === "fetched" ? "Get again" : error ? "Try again" : "Get ffmpeg"}
      </Button>
    );
  }
  return (
    <SettingRow label="ffmpeg" help={help} className="FfmpegRow">
      {button}
    </SettingRow>
  );
}

/** The notice of a download that waits for ffmpeg (docked above the player), or null. */
export function useFfmpegNotice(): Notice | null {
  const { ffmpeg, isMobile } = useApp();
  const { state, fetching, progress, error, waiting } = ffmpeg;
  if (isMobile || !waiting) return null;
  const { title, text } = ffmpegNotice(state, fetching, progress, error);
  let actions: NoticeAction[];
  if (fetching) actions = [{ label: "Stop", onClick: ffmpeg.stop, variant: "text" }];
  else if (state && !state.canFetch) actions = [{ label: "Close", onClick: ffmpeg.dismiss, variant: "text" }];
  else
    actions = [
      { label: error ? "Try again" : "Get ffmpeg", onClick: () => void ffmpeg.get() },
      { label: error ? "Close" : "Not now", onClick: ffmpeg.dismiss, variant: "text" },
    ];
  // Spoken when it comes, when a fetch starts and when one fails; not at every step of the progress.
  const say = `${waiting.url} ${fetching ? "getting" : error ? `failed ${error}` : "needed"}`;
  return { title, text, actions, say };
}
