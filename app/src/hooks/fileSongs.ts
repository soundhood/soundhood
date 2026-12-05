// Adds what a download brought to the playlists chosen for it.
import { filedStatus } from "../downloads";
import { journaled } from "../lib/journal";
import type { PlaylistFile, Setter } from "../lib/types";
import type { Notices } from "./useNotices";

type Filing = {
  lib: string;
  /** The songs each playlist gets. */
  adds: { name: string; paths: string[] }[];
  notify: Notices["notify"];
  loadPlaylists: (lib: string) => Promise<PlaylistFile[] | null>;
  setDlLogs: Setter<string>;
  appendLog: (lines: string[]) => void;
};

/** Hands back the playlists that took them. */
export async function fileSongs({ lib, adds, notify, loadPlaylists, setDlLogs, appendLog }: Filing): Promise<string[]> {
  // Through the journal, like every playlist write: never between a write and its report. A
  // playlist that refuses (a file in use) keeps the others: the toast says which was missed.
  const added: string[] = [];
  const missed: { name: string; reason: string }[] = [];
  for (const { name, paths } of adds) {
    if (!paths.length) continue;
    try {
      await journaled<PlaylistFile>("playlist_add", { args: { libraryDir: lib, name, paths } });
      added.push(name);
    } catch (err) {
      missed.push({ name, reason: String(err).split("\n")[0].slice(0, 120) });
    }
  }
  await loadPlaylists(lib);
  const n = Math.max(...adds.map((a) => a.paths.length));
  const files = `${n} file${n === 1 ? "" : "s"}`;
  if (added.length) setDlLogs((prev) => prev + `[soundhood] ${files} added to: ${added.join(", ")}\n`);
  if (missed.length) appendLog(missed.map((m) => `[error] ${files} not added to ${m.name}: ${m.reason}`));
  notify({ text: filedStatus(n, added.length, missed) });
  return added;
}
