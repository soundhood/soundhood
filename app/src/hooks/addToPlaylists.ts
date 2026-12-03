// The songs of a download join the playlists chosen for it, each through the journal, like every playlist write: never
// between a write and its report. A playlist that refuses (a file in use) keeps the others, and is told apart.
import { journaled } from "../lib/journal";
import type { PlaylistFile } from "../lib/types";

export async function addToPlaylists(lib: string, names: readonly string[], paths: readonly string[]) {
  const added: string[] = [];
  const missed: { name: string; reason: string }[] = [];
  for (const name of names) {
    try {
      await journaled<PlaylistFile>("playlist_add", { args: { libraryDir: lib, name, paths } });
      added.push(name);
    } catch (err) {
      missed.push({ name, reason: String(err).split("\n")[0].slice(0, 120) });
    }
  }
  return { added, missed };
}
