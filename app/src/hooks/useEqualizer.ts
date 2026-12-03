// The equalizer: its settings (features/equalizer/settings.ts), stored on this device a moment after
// a change, and its sound (features/equalizer/sound.ts), which follows them at once. It is heard in
// the player's audio element: on the PC the songs come from another origin (Tauri's asset protocol,
// which sends the CORS header with every answer but 416), and the sound of such a file is kept from
// a page that did not ask for it with CORS. The element asks (crossOrigin) from the moment the
// equalizer is first on, never before; a song that plays then is loaded once more at its place. A
// song that cannot be loaded this way plays from its bytes, as any refused file does.
import { useEffect, useRef, useState } from "react";
import { createEqualizer, type SoundState } from "../features/equalizer/sound";
import * as S from "../features/equalizer/settings";
import { storePromise } from "../lib/store";
import type { Notices } from "./useNotices";
import type { Player } from "./usePlayer";

export type Equalizer = ReturnType<typeof useEqualizer>;

/** A change is stored once the sliders have been still for this long. */
const SAVE_MS = 400;
/** How long a song may take to load again with CORS. */
const RELOAD_MS = 8000;

/** Said once each time it happens; the sheet says it for as long as it lasts. */
export const CANNOT_RUN = "The equalizer cannot run right now. The music plays without it.";

async function save(s: S.EqSettings) {
  try {
    const store = await storePromise;
    await store.set(S.KEY_EQUALIZER, S.toStored(s));
    await store.save();
  } catch {
    /* non-fatal: it still applies until the app closes */
  }
}

/** The song in the element is there, or is refused. */
function loaded(audio: HTMLAudioElement): Promise<boolean> {
  return new Promise((resolve) => {
    const over = new AbortController();
    const end = (ok: boolean) => {
      over.abort();
      clearTimeout(limit);
      resolve(ok);
    };
    const limit = setTimeout(() => end(false), RELOAD_MS);
    audio.addEventListener("loadedmetadata", () => end(true), { signal: over.signal });
    audio.addEventListener("error", () => end(false), { signal: over.signal });
  });
}

/** The PC: the song that is loaded now again, at its place, in a way the equalizer may hear it. */
async function askWithCors(player: Player): Promise<"yes" | "later" | "no"> {
  const audio = player.audioRef.current;
  if (!audio) return "later";
  if (audio.crossOrigin) return "yes";
  if (player.reading()) return "later"; // its bytes are on their way
  const path = player.currentPathRef.current;
  const held = player.releasePlayingTrack(path);
  audio.crossOrigin = "anonymous";
  if (!held) return "yes";
  const there = loaded(audio);
  void player.reloadHeldTrack(held, path);
  if (await there) return "yes";
  audio.removeAttribute("crossorigin");
  // As it was before, unless another song was chosen meanwhile.
  const again = player.releasePlayingTrack(path);
  if (again) void player.reloadHeldTrack({ ...held, ticket: again.ticket }, path);
  return "no";
}

type EqualizerArgs = { isMobile: boolean; player: Player; notices: Notices };

export function useEqualizer({ isMobile, player, notices }: EqualizerArgs) {
  const [settings, setSettings] = useState<S.EqSettings>(S.DEFAULT_SETTINGS);
  // Nothing changes, and nothing is stored, before the stored value was read.
  const [loadedOnce, setLoadedOnce] = useState(false);
  const [sound, setSound] = useState<SoundState>({ trouble: false, down: 0 });
  const [open, setOpen] = useState(false);

  const newest = useRef({ isMobile, player, notices, settings });
  useEffect(() => {
    newest.current = { isMobile, player, notices, settings: newest.current.settings };
  });

  const [engine] = useState(() =>
    createEqualizer({
      makeContext: () => new AudioContext({ latencyHint: "playback" }),
      // The phone plays every song from its bytes, which are the page's own.
      prepare: async () => (newest.current.isMobile ? "yes" : askWithCors(newest.current.player)),
      replace: () => newest.current.player.replaceAudio(),
      onChange: (s) => {
        setSound(s);
        if (!s.trouble) return;
        newest.current.notices.notify({ text: CANNOT_RUN });
        newest.current.notices.setStatus("Equalizer: no sound through it, the music plays without it");
      },
    }),
  );

  useEffect(() => {
    const audio = player.audioRef.current;
    return audio ? engine.bind(audio) : undefined;
  }, [engine, player.audioRef, player.audioKey]);

  useEffect(() => {
    let live = true;
    void (async () => {
      let stored = S.DEFAULT_SETTINGS;
      try {
        stored = S.fromStored(await (await storePromise).get<unknown>(S.KEY_EQUALIZER));
      } catch {
        /* the settings cannot be read (startup says so): Flat and off */
      }
      if (!live) return;
      newest.current.settings = stored;
      setSettings(stored);
      setLoadedOnce(true);
      // On since the last time: the first song need not be loaded twice for it.
      const { isMobile: phone, player: p } = newest.current;
      const audio = p.audioRef.current;
      if (stored.on && !phone && audio && !audio.src) audio.crossOrigin = "anonymous";
    })();
    return () => {
      live = false;
    };
  }, []);

  const { on } = settings;
  const gains = S.gainsOf(settings);
  useEffect(() => engine.apply(on, gains), [engine, on, gains]);

  // The last change, until it is stored; at once when the app goes out of sight.
  const unsaved = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const store = () => {
    if (unsaved.current === undefined) return;
    clearTimeout(unsaved.current);
    unsaved.current = undefined;
    void save(newest.current.settings);
  };
  useEffect(() => {
    const hidden = () => document.visibilityState === "hidden" && store();
    document.addEventListener("visibilitychange", hidden);
    window.addEventListener("pagehide", store);
    return () => {
      document.removeEventListener("visibilitychange", hidden);
      window.removeEventListener("pagehide", store);
      store();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  function change(to: (s: S.EqSettings) => S.EqSettings) {
    const next = to(newest.current.settings);
    if (!loadedOnce || next === newest.current.settings) return;
    newest.current.settings = next;
    setSettings(next);
    clearTimeout(unsaved.current);
    unsaved.current = setTimeout(store, SAVE_MS);
  }

  return {
    settings,
    on,
    /** Where the sliders stand. */
    gains,
    /** The chosen preset's name. */
    name: S.presetName(settings),
    sound,
    /** The sheet. */
    open,
    setOpen,
    setOn: (v: boolean) => change((s) => ({ ...s, on: v })),
    choose: (id: string) => change((s) => S.choose(s, id)),
    moveBand: (band: number, db: number) => change((s) => S.moveBand(s, band, db)),
    reset: () => change(S.reset),
    saveAs: (name: string) => change((s) => S.saveAs(s, name)),
    /** Deletes an own preset, with Undo. */
    remove(preset: S.OwnPreset) {
      const s = newest.current.settings;
      const at = s.own.indexOf(preset);
      if (at < 0) return;
      const chosen = s.preset === S.ownId(preset.name);
      change((now) => S.removeOwn(now, preset.name));
      notices.notify({ text: `Deleted ${preset.name}`, action: { label: "Undo", onClick: () => change((now) => S.restoreOwn(now, preset, at, chosen)) } });
    },
  };
}
