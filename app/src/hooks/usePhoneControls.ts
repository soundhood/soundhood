// The phone's side of playback: Android is told what plays (so the next song may start while the
// phone is locked, and its media controls show the song), and a press on those controls (lock screen,
// notification, headphones, car) comes back to the player. Nothing happens on the PC.
import { useEffect, useRef, useState, type RefObject } from "react";
import { addPluginListener, invoke } from "@tauri-apps/api/core";
import { runMediaAction, type MediaAsk, type MediaControls } from "../features/player/mediaActions";
import type { PlaybackClock } from "../features/player/playbackClock";
import { createPlaybackNotice, type PlaybackNotice } from "../features/player/playbackNotice";

type PhoneControlsArgs = {
  isMobile: boolean;
  audioRef: RefObject<HTMLAudioElement | null>;
  clock: PlaybackClock;
  /** The song as the controls show it. */
  song: Omit<PlaybackNotice, "position" | "duration">;
  /** The song's length from the library, for as long as the player does not know it (seconds). */
  listedDuration: number;
  controls: MediaControls;
};

export function usePhoneControls({ isMobile, audioRef, clock, song, listedDuration, controls }: PhoneControlsArgs) {
  const { state, title, artist, album, path } = song;

  // Told at every change and at every tick; only what the controls do not show already is sent.
  const [tellPhone] = useState(() => createPlaybackNotice((args) => invoke("plugin:soundhood-ytdl|playback", { args })));
  useEffect(() => {
    if (!isMobile) return;
    const tell = () => {
      // While the next song loads, the element and the clock still hold the one before.
      const loading = state === "loading";
      tellPhone({
        state,
        title,
        artist,
        album,
        path,
        position: loading ? 0 : audioRef.current?.currentTime || 0,
        duration: (!loading && clock.get().duration) || listedDuration,
      });
    };
    tell();
    return clock.subscribe(tell);
  }, [isMobile, audioRef, clock, tellPhone, state, title, artist, album, path, listedDuration]);

  const newest = useRef(controls);
  useEffect(() => {
    newest.current = controls;
  });
  useEffect(() => {
    if (!isMobile) return;
    let active = true;
    let un: (() => void) | null = null;
    addPluginListener<MediaAsk>("soundhood-ytdl", "media", (ask) => runMediaAction(ask, newest.current))
      .then((l) => {
        if (active) un = () => void l.unregister();
        else void l.unregister();
      })
      .catch(() => {}); // the player works, only Android's buttons do not
    return () => {
      active = false;
      un?.();
    };
  }, [isMobile]);
}
