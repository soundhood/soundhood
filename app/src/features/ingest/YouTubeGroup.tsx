// Settings, YouTube: the downloader switch, and while it is on: the last failed download, or the one that
// waits after YouTube refused it (an error row with Copy log and what can be pressed), a link field with Add and Paste (both open "Where should this go?"),
// the download queue and the links waiting, and on the phone the in-app helper's version with
// Update and the network check (the PC's helper ships with the installer), shown only once startup
// has read the stored switch. On the PC, ffmpeg: where it comes from, and Get ffmpeg when there is none (Ffmpeg.tsx).
import { Button, ErrorRow, SettingGroup, SettingRow, SwitchRow, TextField, ValueRow } from "../../design";
import { useApp } from "../../app/context";
import { FfmpegRow } from "./Ffmpeg";
import { HelperRow, RefusedRow } from "./Refused";

export function YouTubeGroup({ onShowLinks }: { onShowLinks: () => void }) {
  const { isMobile, dl, proton, log, prefs } = useApp();
  const waiting = dl.shareQueue.length;
  const helperBusy = proton.ytdlpBusy || dl.dlBusy;

  return (
    <SettingGroup title="YouTube" icon="download">
      <SwitchRow
        label="Downloader"
        help={
          prefs.downloader
            ? "Downloads the audio of a link you give it, nothing else"
            : prefs.unreadable
              ? "Off: the settings could not be read (see the log), so it stays off until you turn it on"
              : "Off: links are not taken and the download controls are hidden"
        }
        checked={prefs.downloader}
        onChange={prefs.setDownloader}
      />
      {prefs.downloader && (
        <>
          <RefusedRow />
          {dl.failure && dl.failure.url !== dl.refused.view?.url && (
            <ErrorRow title={dl.failure.title} detail={dl.failure.detail} onCopyLog={() => void log.copyLog()} onRetry={dl.failure.retry}>
              {dl.failure.refused && (
                <Button small variant="link" onClick={dl.refused.openHelp}>
                  Why?
                </Button>
              )}
            </ErrorRow>
          )}
          <SettingRow label="Download a link" help="Then choose its folder and playlists" stacked>
            <div className="SettingRow-inline">
              <TextField
                aria-label="Link"
                placeholder="Paste a YouTube link"
                inputMode="url"
                value={dl.queueInput}
                onChange={(e) => dl.setQueueInput(e.currentTarget.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") dl.addQueueInput();
                }}
              />
              <Button small onClick={dl.addQueueInput} disabled={!dl.queueInput.trim()}>
                Add
              </Button>
              <Button small icon="paste" onClick={() => void dl.pasteLink()}>
                Paste
              </Button>
            </div>
          </SettingRow>
          {waiting > 0 && (
            <>
              <SettingRow label="Download queue" help="The waiting links one after another, each into its own folder">
                <Button small onClick={dl.runQueue} disabled={dl.dlBusy}>
                  Download queue ({waiting})
                </Button>
              </SettingRow>
              <ValueRow label="Links waiting" help="Queued here or on your other device" value={waiting} onClick={onShowLinks} />
            </>
          )}
          {/* ffmpeg is fetched only when Get ffmpeg is pressed; the row itself asks nothing of the network. */}
          {!isMobile && prefs.loaded && <FfmpegRow />}
          {/* The helper's own network calls: only once startup has read the stored switch (until
              then `downloader` is its default, not a choice), so nothing here can be tapped before. */}
          {isMobile && prefs.loaded && (
            <>
              <HelperRow help={proton.ytdlpVersion ? `yt-dlp ${proton.ytdlpVersion}` : "Reading its version"} />
              <SettingRow label="Network check" help="Can the helper reach YouTube? The result goes to the log.">
                <Button small onClick={() => void proton.netcheck()} disabled={helperBusy}>
                  Check
                </Button>
              </SettingRow>
            </>
          )}
        </>
      )}
    </SettingGroup>
  );
}
