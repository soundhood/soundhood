// Right after a download, before its songs are listed, filed into playlists or looked up: a title that is a video's
// ("Band - Song" by Band) gets the song's own, when that is certain. The rules and the write are the host's
// (download_titles: core/CONTRACT.md "Host IPC"). It is part of downloading, so it has no setting and asks nothing, and
// trouble with it never fails the download: the log says what was changed and what was not. Undo has it in the history.
// A long playlist link takes a while: then the download's toast says what goes on. A file another program holds at that
// moment (a sync client, a virus scanner) is tried again a few times, while nothing else works on song files.
import { useEffect, useLayoutEffect, useRef, type MutableRefObject } from "react";
import type { BatchReport } from "../coreIpc";
import { titledLine, type TitledSong } from "../features/clean/titleWords";
import { journaled } from "../lib/journal";
import { takeWritten } from "../lib/takeWritten";
import type { Setter, Track } from "../lib/types";

/** `download_titles`: the batch's report and the songs it changed. */
export type NewTitles = BatchReport & { titles: TitledSong[] };

/** The core's reason for a file another program holds. */
const FILE_IN_USE = "file in use";
/** Between two tries at such a file, and how often it is tried. */
const HELD_MS = 4000;
const HELD_TRIES = 5;
/** What takes less is not said: most downloads are one song. */
const SAID_AFTER_MS = 600;

/** One log line per changed song, then what was left alone and why. */
export function newTitleLines(r: NewTitles): string[] {
  return [
    ...r.titles.map((t) => `[titles] ${titledLine(t)}`),
    ...r.skipped.map((s) => `[titles] ${s.path}: ${s.reason}`),
    ...r.failed.map((f) => `[titles] ${f.path}: ${f.error}`),
  ];
}

/** Those of `paths` whose files were in use. The report names them by their place in the library. */
export function heldPaths(r: NewTitles, paths: readonly string[]): string[] {
  const held = r.skipped.filter((s) => s.reason === FILE_IN_USE).map((s) => `/${s.path}`.toLowerCase());
  return paths.filter((p) => held.some((h) => p.replace(/\\/g, "/").toLowerCase().endsWith(h)));
}

type NewTitlesArgs = {
  folderRef: MutableRefObject<string>;
  setAllTracks: Setter<Track[]>;
  refreshLastChange: (lib?: string) => Promise<void>;
  appendLog: (lines: string[]) => void;
  /** Something else works on song files now. */
  busyNow: () => boolean;
  /** The titles take a while: the download's toast says so. */
  setTitling: (on: boolean) => void;
};

/** `correct` puts the titles of the files a download brought right. It never throws. */
export function useNewTitles(args: NewTitlesArgs) {
  const now = useRef(args);
  useLayoutEffect(() => {
    now.current = args;
  });
  const timers = useRef(new Set<ReturnType<typeof setTimeout>>());
  useEffect(() => {
    const all = timers.current;
    return () => all.forEach((t) => clearTimeout(t));
  }, []);

  /** The songs it changed, and the files to try again. */
  async function write(lib: string, paths: string[]): Promise<{ titled: string[]; held: string[] }> {
    try {
      const { value } = await journaled<NewTitles>("download_titles", { args: { libraryDir: lib, paths } });
      const lines = newTitleLines(value);
      if (lines.length) now.current.appendLog(lines);
      return { titled: value.titles.map((t) => t.path), held: heldPaths(value, paths) };
    } catch (err) {
      now.current.appendLog([`[titles] not checked: ${String(err).split("\n")[0].slice(0, 200)}`]);
      return { titled: [], held: [] };
    }
  }

  function later(lib: string, paths: string[], tries: number) {
    if (!paths.length || tries === 0) return;
    const timer = setTimeout(async () => {
      timers.current.delete(timer);
      const { folderRef, setAllTracks, refreshLastChange, busyNow } = now.current;
      if (folderRef.current !== lib) return; // another library: the clean-up finds them
      if (busyNow()) return later(lib, paths, tries);
      const { titled, held } = await write(lib, paths);
      if (titled.length) {
        await takeWritten(lib, folderRef, setAllTracks, titled);
        await refreshLastChange(lib);
      }
      later(lib, held, tries - 1);
    }, HELD_MS);
    timers.current.add(timer);
  }

  async function correct(lib: string, paths: string[]): Promise<void> {
    if (!paths.length) return;
    const said = setTimeout(() => now.current.setTitling(true), SAID_AFTER_MS);
    const { held } = await write(lib, paths);
    clearTimeout(said);
    now.current.setTitling(false);
    later(lib, held, HELD_TRIES);
  }

  return { correct };
}
