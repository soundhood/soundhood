// The playing song's lyrics and whether they are open, shared by the Playing screen and the player bar's Lyrics
// button. They are read while one of the two shows (not behind the mini player), and again when Playing opens or
// closes, for a lyrics file that came meanwhile. The bar's button opens Playing with the lyrics in view, and closes it again while
// they are; for a song without any it says why, as Playing's does (useLyricsLookup). The provider sits inside the
// app's shell (AppShell.tsx).
import { createContext, useCallback, useContext, useEffect, useMemo, useState, type ReactNode } from "react";
import { useApp } from "../../app/context";
import { trackTitle } from "../library/trackInfo";
import { useLyrics, type SongLyrics } from "./useLyrics";

/** Mirrors shell.css: the player bar shows from 720 px. */
const BAR = "(min-width: 720px)";

const matches = (query: string): boolean => typeof matchMedia === "function" && matchMedia(query).matches;

export interface LyricsUi {
  /** The playing song's, null when it has none or they are still being read. */
  lyrics: SongLyrics | null;
  /** They are being read and the song before had some: their place stays. */
  waiting: boolean;
  /** They take the artwork's place where they have no column of their own; until Playing closes. */
  open: boolean;
  setOpen: (open: boolean) => void;
  toggleOpen: () => void;
  /** They are on screen, in a column or in the artwork's place; the Playing screen says so. */
  onScreen: boolean;
  setOnScreen: (shown: boolean) => void;
  /** A press on the greyed button of a song without any: a message says why. */
  why: () => void;
  /** They are being looked up online. */
  looking: boolean;
  /** The bar's button. */
  press: () => void;
}

const LyricsUiContext = createContext<LyricsUi | null>(null);

export function LyricsUiProvider({ children }: { children: ReactNode }) {
  const { player, nav, lib, lyricsLookup } = useApp();
  const { playing, setPlaying } = nav;
  const path = player.currentPath;
  const title = player.currentTrack ? trackTitle(player.currentTrack) : player.currentName;
  const [bar, setBar] = useState(() => matches(BAR));
  useEffect(() => {
    if (typeof matchMedia !== "function") return;
    const mq = matchMedia(BAR);
    const onChange = () => setBar(mq.matches);
    onChange();
    mq.addEventListener("change", onChange);
    return () => mq.removeEventListener("change", onChange);
  }, []);

  const { lyrics, waiting, read, failed, reread } = useLyrics(bar || playing ? path : "", lib.folder, playing);
  const [open, setOpen] = useState(false);
  const [onScreen, setOnScreen] = useState(false);
  const toggleOpen = useCallback(() => setOpen((o) => !o), []);
  // The next time Playing opens it starts with the artwork again.
  if (open && !playing) setOpen(false);

  const { why: sayWhy } = lyricsLookup;
  const why = useCallback(() => void (lyrics || sayWhy(path, title, reread, { read, failed })), [lyrics, sayWhy, path, title, reread, read, failed]);
  const has = !!lyrics || waiting;
  const press = useCallback(() => {
    if (!has) {
      why();
      return;
    }
    const close = playing && onScreen;
    setOpen(!close);
    setPlaying(!close);
  }, [has, why, playing, onScreen, setPlaying]);
  const looking = !!path && lyricsLookup.looking === path;

  const ui = useMemo(
    () => ({ lyrics, waiting, open, setOpen, toggleOpen, onScreen, setOnScreen, why, looking, press }),
    [lyrics, waiting, open, toggleOpen, onScreen, why, looking, press],
  );
  return <LyricsUiContext.Provider value={ui}>{children}</LyricsUiContext.Provider>;
}

export function useLyricsUi(): LyricsUi {
  const ui = useContext(LyricsUiContext);
  if (!ui) throw new Error("useLyricsUi() needs the LyricsUiProvider from AppShell");
  return ui;
}
