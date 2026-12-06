// What the user sees after YouTube turned a download away (hooks/refused.ts): the notice docked above the player (which
// also says when a download waits for ffmpeg), the same in Settings and in Links waiting as an error row, and the help
// behind "Why?".
import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Button, ErrorRow, NoticeBar, SettingRow, Sheet, type NoticeAction } from "../../design";
import { useApp } from "../../app/context";
import { useFfmpegNotice } from "./Ffmpeg";
import { refusedSay, refusedText, refusedTitle } from "./refusedWords";
import "../settings/settings.css";

/** What can be pressed, the same wherever it shows. */
function useRefusedActions(): NoticeAction[] {
  const { refused } = useApp().dl;
  const why: NoticeAction = { label: "Why?", onClick: refused.openHelp, variant: "link" };
  if (refused.view?.phase === "stopped") return [{ label: "Retry", onClick: refused.retry }, { label: "Close", onClick: refused.close, variant: "text" }, why];
  return [{ label: "Try now", onClick: refused.tryNow }, { label: "Stop", onClick: refused.stop, variant: "text" }, why];
}

/**
 * In the shell, as long as it lasts. A download that waits for ffmpeg (Ffmpeg.tsx) is said first: it waits for the
 * user, a refused one only for time, and one bar is drawn at a time.
 */
export function DownloadNotice() {
  const { dl, isMobile } = useApp();
  const { view } = dl.refused;
  const actions = useRefusedActions();
  const ffmpeg = useFfmpegNotice();
  return <NoticeBar notice={ffmpeg ?? (view && { title: refusedTitle(view), text: refusedText(view, isMobile), actions, say: refusedSay(view) })} />;
}

/** In Settings and in Links waiting, where a failed download shows. */
export function RefusedRow() {
  const { dl, isMobile, log } = useApp();
  const { view } = dl.refused;
  // The sheet around it has a Close of its own.
  const actions = useRefusedActions().filter((a) => a.label !== "Close");
  if (!view) return null;
  return (
    <ErrorRow title={refusedTitle(view)} detail={refusedText(view, isMobile)} onCopyLog={() => void log.copyLog()}>
      {actions.map((a) => (
        <Button key={a.label} small variant={a.variant} onClick={a.onClick}>
          {a.label}
        </Button>
      ))}
    </ErrorRow>
  );
}

/** The phone's downloader and its Update, in Settings and in the help. */
export function HelperRow({ help }: { help: string }) {
  const { dl, proton } = useApp();
  return (
    <SettingRow label="Download helper" help={help}>
      <Button small onClick={() => void proton.updateYtdlp()} disabled={proton.ytdlpBusy || dl.dlBusy}>
        {proton.ytdlpBusy ? "Updating" : "Update"}
      </Button>
    </SettingRow>
  );
}

/** "Why?": what happens, and what helps. */
export function RefusedHelp() {
  const { dl, isMobile, log } = useApp();
  // As it was when the help was opened: the steps do not move while they are read.
  const [noVpn] = useState(() => dl.refused.view?.phase === "waiting" && dl.refused.view.vpn === "off");
  const [path, setPath] = useState("");
  useEffect(() => {
    if (isMobile) return;
    let live = true;
    invoke<string>("downloader_path")
      .then((p) => live && setPath(p))
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [isMobile]);
  return (
    <Sheet open onClose={dl.refused.closeHelp} title="Why YouTube refuses" className="RefusedHelp">
      <p className="SheetNote">
        YouTube thinks this connection may be a robot. A VPN is an app that hides your home address behind one that many people share, so a VPN is
        refused more often.
      </p>
      <h3 className="RefusedHelp-head">What helps</h3>
      <ol className="RefusedHelp-list">
        {noVpn && <li>Wait. It often passes by itself.</li>}
        <li>{noVpn ? "If you use a VPN after all, turn it off for the download." : "Turn the VPN off for the download."}</li>
        <li>Or choose another country in the VPN, then press Try now.</li>
        <li>
          Or let the VPN leave out only {isMobile ? "the Soundhood app" : "the downloader"}, then press Try now. Many VPNs call this split tunneling.
          YouTube and your internet provider then see your home address for downloads.
          {path && (
            <span className="RefusedHelp-path">
              <span>The program to leave out:</span>
              <code>{path}</code>
              <Button small icon="copy" onClick={() => void log.copyText(path, "Path copied", "the path")}>
                Copy
              </Button>
            </span>
          )}
        </li>
        {!noVpn && <li>Or wait. It often passes by itself.</li>}
      </ol>
      {isMobile ? (
        <HelperRow help="An old one can be refused too" />
      ) : (
        <p className="SheetNote">An old downloader can be refused too. A new version of Soundhood brings a new one.</p>
      )}
    </Sheet>
  );
}
