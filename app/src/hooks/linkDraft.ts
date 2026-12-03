// A link arrives (share sheet, paste, the Download item, the field in Settings): "Where should this go?" asks where it
// should land. What Queue and Download do with it is useDownloads' (confirmQueueDraft).
import { useState } from "react";
import type { MutableRefObject } from "react";
import { isChannelLink } from "../downloads";
import { checkFolderName, folderNameRefusal } from "../folderName";
import { firstUrl } from "../lib/links";
import { DEFAULT_DOWNLOAD_TARGET } from "../lib/store";
import type { QueueDraft } from "../lib/types";
import type { Notices } from "./useNotices";

type LinkDraftArgs = {
  notify: Notices["notify"];
  /** False, with a toast, while no link is taken. */
  downloaderReady: () => boolean;
  refuseChannelLink: () => void;
  /** The folder and the playlists chosen last. */
  dlTarget: string;
  dlPlaylistsRef: MutableRefObject<string[]>;
};

export function useLinkDraft({ notify, downloaderReady, refuseChannelLink, dlTarget, dlPlaylistsRef }: LinkDraftArgs) {
  const [queueInput, setQueueInput] = useState<string>("");
  // `draftError` is the sheet's own error row (a refused link or folder name); the sheet stays open so it can be fixed.
  const [queueDraft, setQueueDraft] = useState<QueueDraft | null>(null);
  const [draftError, setDraftError] = useState<string>("");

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
  /** "Enter" in the sheet's New folder field: checks the name (the error row says why not); no download. */
  function checkDraftFolder(name: string): boolean {
    const check = checkFolderName(name || DEFAULT_DOWNLOAD_TARGET);
    setDraftError(check.ok ? "" : folderNameRefusal(name, check.reason));
    return check.ok;
  }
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

  return { queueInput, setQueueInput, queueDraft, setQueueDraft, draftError, setDraftError, queueLink, openDraft, closeDraft, checkDraftFolder, pasteLink, addQueueInput };
}
