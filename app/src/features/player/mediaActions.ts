// A press on Android's media controls (lock screen, notification, headphones, car), as the plugin's
// "media" event brings it (PlaybackService.kt has the same words), handed to the player.

export interface MediaAsk {
  action: string;
  /** Seconds into the song ("seek"). */
  position?: number;
}

export interface MediaControls {
  play: () => void;
  pause: () => void;
  next: () => void;
  previous: () => void;
  /** Seconds into the song. */
  seek: (to: number) => void;
}

/** Does what was pressed; an unknown press or a seek to nowhere does nothing. */
export function runMediaAction(ask: MediaAsk, controls: MediaControls) {
  switch (ask.action) {
    case "play":
      return controls.play();
    case "pause":
      return controls.pause();
    case "next":
      return controls.next();
    case "previous":
      return controls.previous();
    case "seek":
      if (typeof ask.position === "number" && Number.isFinite(ask.position)) controls.seek(ask.position);
  }
}
