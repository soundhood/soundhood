// Right after a download, before its songs are listed, filed into playlists or looked up: a title that is a video's
// ("Band - Song" by Band) gets the song's own, when that is certain. The rules and the write are the host's
// (download_titles: core/CONTRACT.md "Host IPC"). It is part of downloading, so it has no setting and asks nothing, and
// trouble with it never fails the download: the log says what was changed and what was not. Undo has it in the history.
import type { BatchReport } from "../coreIpc";
import { journaled } from "../lib/journal";

/** A song whose title or artist was changed. */
export type TitledSong = { path: string; old_title: string; old_artist: string; title: string; artist: string };
/** `download_titles`: the batch's report and the songs it changed. */
export type NewTitles = BatchReport & { titles: TitledSong[] };

/** One log line per changed song, then what was left alone and why. */
export function newTitleLines(r: NewTitles): string[] {
  const now = (what: string, was: string, is: string) => (was === is ? "" : ` ${what} "${was}" is now "${is}".`);
  return [
    ...r.titles.map((t) => `[titles] ${t.path}:${now("title", t.old_title, t.title)}${now("artist", t.old_artist, t.artist)}`),
    ...r.skipped.map((s) => `[titles] ${s.path}: ${s.reason}`),
    ...r.failed.map((f) => `[titles] ${f.path}: ${f.error}`),
  ];
}

/** Corrects the titles of the files a download brought. Never throws. */
export async function correctNewTitles(lib: string, paths: string[], appendLog: (lines: string[]) => void): Promise<void> {
  if (!paths.length) return;
  try {
    const { value } = await journaled<NewTitles>("download_titles", { args: { libraryDir: lib, paths } });
    const lines = newTitleLines(value);
    if (lines.length) appendLog(lines);
  } catch (err) {
    appendLog([`[titles] not checked: ${String(err).split("\n")[0].slice(0, 200)}`]);
  }
}
