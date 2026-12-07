// The Lyrics button of a song without lyrics (Playing, greyed). A press says why there are none: no lyrics file
// beside the song, none in its tags, and what an earlier lookup found (enrich_lyrics_known). Its one action is Look
// up lyrics, which asks LRCLIB about this song alone (enrich_lyrics), or Settings, at Online lookups, while they or
// LRCLIB are off. Lyrics found are written at once as one change through the journal (enrich_apply with `one`),
// with the toast that has Undo, whether "Enrich new downloads" is on or not; useLyrics reads them again on the
// change's core:batch. Like every write it never runs beside another: not while a clean-up, an enrichment or a large
// undo holds busyRef, a tag edit or an undo holds the turn (startWriting), a download, a Proton Drive check or the
// developer tools go; it says which instead. Nothing goes online for the test library (the host refuses it too).
// One lookup at a time: until its answer comes (LRCLIB may take seconds) `looking` names its song, whose greyed
// button says so and pulses, and a press for any song says which song is being looked up. A press in the moment the
// song's own lyrics are still being read, or for lyrics the host could not read, says that instead.
import { useLayoutEffect, useMemo, useRef, useState } from "react";
import type { MutableRefObject } from "react";
import { invoke } from "@tauri-apps/api/core";
import { changeOf } from "../../coreIpc";
import type { Notices } from "../../hooks/useNotices";
import type { TrackEdits } from "../../hooks/useTrackEdits";
import { journaled } from "../../lib/journal";
import { newSongsText, type EnrichReport } from "./enrichWords";
import {
  ADDING_LYRICS,
  LOOK_UP,
  lookedUpNotice,
  lookingText,
  lookupBlocked,
  noLyricsNotice,
  refusedNotice,
  stillReadingText,
  unreadableNotice,
  writeBlocked,
  type Busy,
  type LyricsFound,
  type LyricsKnown,
  type LyricsNotice,
} from "./lyricsLookupWords";
import { plain } from "./useEnrich";

export type LyricsLookup = ReturnType<typeof useLyricsLookup>;

/** What the page knows of the playing song's lyrics when its greyed button is pressed (useLyrics). */
export type LyricsRead = {
  /** They have been read for this song; not yet in the moment after the song changed. */
  read: boolean;
  /** Why the host could not read them, "" when it could. */
  failed: string;
};

type Args = {
  folderRef: MutableRefObject<string>;
  /** Why nothing else may write now, "" when it may (App's). */
  busyRef: MutableRefObject<string>;
  notices: Notices;
  edits: TrackEdits;
  downloadTaken: () => boolean;
  checkingNow: () => boolean;
  devBusy: boolean;
  /** A lookup over the library (Enrich songs) runs. */
  enriching: boolean;
  lookups: boolean;
  lrclib: boolean;
  /** The test library is shown: its songs are made up. */
  testLibrary: boolean;
  currentPathRef: MutableRefObject<string>;
  refreshLastChange: (lib?: string) => Promise<void>;
  appendLog: (lines: string[]) => void;
  /** Opens Settings at Online lookups. */
  openLookups: () => void;
};

export function useLyricsLookup(args: Args) {
  // The newest of everything, for presses that come from a toast made renders ago.
  const latest = useRef(args);
  useLayoutEffect(() => {
    latest.current = args;
  });
  // The song whose lyrics are being looked up or written, null when none is; `looking` is its path, for its greyed
  // button to say so.
  const going = useRef<{ path: string; title: string } | null>(null);
  const [looking, setLooking] = useState("");

  const presses = useMemo(() => {
    const busy = (): Busy => {
      const a = latest.current;
      return {
        enriching: a.enriching,
        busy: a.busyRef.current,
        writing: a.edits.busyNow(),
        downloading: a.downloadTaken(),
        checking: a.checkingNow(),
        developer: a.devBusy,
      };
    };
    const say = (text: string) => latest.current.notices.notify({ text });

    function show(n: LyricsNotice, path: string, title: string, reread: () => void) {
      const a = latest.current;
      const action =
        n.action === "look"
          ? { label: LOOK_UP, onClick: () => void lookUp(path, title, reread) }
          : n.action === "settings"
            ? { label: "Settings", onClick: () => latest.current.openLookups() }
            : undefined;
      a.notices.notify({ text: n.text, action });
    }

    /** A press on the greyed button: why there are none. `reread`: lyrics that came meanwhile are read. */
    async function why(path: string, title: string, reread: () => void, now: LyricsRead) {
      const lib = latest.current.folderRef.current;
      if (!lib || !path) return;
      const g = going.current;
      if (g?.path === path) {
        say(lookingText(g.title, true));
        return;
      }
      if (!now.read) {
        say(stillReadingText(title));
        return;
      }
      if (now.failed) {
        // Not "none": the host would not read them (the song is gone, say). A press tries again.
        latest.current.appendLog([`[lyrics] the lyrics of ${title} could not be read: ${now.failed}`]);
        reread();
        show(unreadableNotice(title), path, title, reread);
        return;
      }
      let known: LyricsKnown | null = null;
      try {
        known = await invoke<LyricsKnown>("enrich_lyrics_known", { args: { libraryDir: lib, path } });
      } catch (err) {
        latest.current.appendLog([`[lyrics] what is known of ${title} could not be read: ${plain(err)}`]);
      }
      const a = latest.current;
      if (a.folderRef.current !== lib) return;
      if (known?.has) reread();
      show(noLyricsNotice(title, known, { lookups: a.lookups, lrclib: a.lrclib }, a.testLibrary), path, title, reread);
    }

    /** Look up lyrics: this song alone, and what fits is written at once. */
    async function lookUp(path: string, title: string, reread: () => void) {
      const lib = latest.current.folderRef.current;
      if (!lib) return;
      const g = going.current;
      if (g) {
        // Named: the press may be for another song than the one being looked up.
        say(lookingText(g.title, g.path === path));
        return;
      }
      const blocked = lookupBlocked(busy());
      if (blocked) {
        say(`Not looked up: ${blocked}.`);
        return;
      }
      going.current = { path, title };
      setLooking(path);
      try {
        let found: LyricsFound;
        try {
          found = await invoke<LyricsFound>("enrich_lyrics", { args: { libraryDir: lib, path } });
        } catch (err) {
          show(refusedNotice(title, plain(err)), path, title, reread);
          return;
        }
        if (latest.current.folderRef.current !== lib) return; // another library meanwhile
        const song = found.song;
        if (!song) {
          if (found.has) reread();
          show(lookedUpNotice(title, found), path, title, reread);
          return;
        }
        await write(lib, song.path, title, reread);
      } finally {
        going.current = null;
        setLooking("");
      }
    }

    async function write(lib: string, songPath: string, title: string, reread: () => void) {
      const a = latest.current;
      const blocked = writeBlocked(busy());
      if (blocked) {
        say(`Lyrics found for ${title}, but not written: ${blocked}. Try again when that is over.`);
        return;
      }
      if (!a.edits.startWriting()) return; // a toast has said what is in the way
      a.busyRef.current = ADDING_LYRICS;
      let report: EnrichReport | null = null;
      let failure = "";
      try {
        const pick = { path: songPath, year: false, album: false, genre: false, lyrics: true };
        const { value } = await journaled<EnrichReport>("enrich_apply", {
          args: { libraryDir: lib, picks: [pick], one: true, playing: a.currentPathRef.current || null },
        });
        report = value;
      } catch (err) {
        failure = plain(err);
      } finally {
        a.busyRef.current = "";
        a.edits.endWriting();
      }
      await latest.current.refreshLastChange(lib);
      reread();
      const change = changeOf(report);
      if (report && change) {
        latest.current.notices.undoable(newSongsText(report.enriched, new Map([[songPath, title]])), [change]);
        return;
      }
      const why = failure || report?.skipped[0]?.reason || report?.failed[0]?.error || "nothing changed";
      latest.current.appendLog([`[lyrics] ${title}: ${why}`]);
      say(`The lyrics of ${title} were not written: ${why}`);
    }

    return { why: (path: string, title: string, reread: () => void, now: LyricsRead) => void why(path, title, reread, now) };
  }, []);

  return useMemo(() => ({ ...presses, looking }), [presses, looking]);
}
