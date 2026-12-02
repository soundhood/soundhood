// The folder picker: the dialog plugin's on the PC, Android's own on the phone, where the plugin turns
// what it gave into a path on the phone or says why that cannot be used.
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";

/** The phone's standard Music folder: where its picker opens, and what the path field holds, until one is chosen. */
export const PHONE_MUSIC = "/storage/emulated/0/Music";

/** The app trims a folder's path: one that ends with a space would become another (folder.rs says the same). */
const BLANK_AT_END = "The folder's name ends with a space. Rename it, then choose it again.";

/** How the picker ended. `typePath`: the folder's path, typed, would work. */
export type Asked =
  | { end: "picked"; path: string }
  | { end: "closed" }
  | { end: "refused"; why: string; typePath: boolean };

/** Asks for a folder, the picker open at `startAt` ("" = where it opens by itself). */
export async function askForFolder(isMobile: boolean, startAt: string): Promise<Asked> {
  if (isMobile) {
    try {
      return await invoke<Asked>("plugin:soundhood-ytdl|pick_folder", { args: { start: startAt || PHONE_MUSIC } });
    } catch (err) {
      const reason = String(err).split("\n")[0].slice(0, 120);
      return { end: "refused", why: `The folder picker did not open: ${reason}`, typePath: true };
    }
  }
  const picked = await open({ directory: true, multiple: false, defaultPath: startAt || undefined });
  if (typeof picked !== "string" || !picked) return { end: "closed" };
  if (picked !== picked.trim()) return { end: "refused", why: BLANK_AT_END, typePath: false };
  return { end: "picked", path: picked };
}
