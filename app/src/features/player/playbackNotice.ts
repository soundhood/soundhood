// Tells the phone's playback service (PlaybackService.kt) what the player does: Android lets an app
// start the next song with the phone locked only while that service runs.
//
// One message at a time, and only the newest: "ended" and "playing" of two songs follow each other
// within milliseconds, and the host may answer two calls in either order.

export interface PlaybackNotice {
  playing: boolean;
  title: string;
  artist: string;
}

/** Returns `tell`; `send` delivers one message (a failure is not the player's business). */
export function createPlaybackNotice(send: (notice: PlaybackNotice) => Promise<unknown>) {
  let told: PlaybackNotice | null = null; // the last message sent
  let next: PlaybackNotice | null = null;
  let busy = false;

  const same = (a: PlaybackNotice, b: PlaybackNotice) =>
    a.playing === b.playing && (!a.playing || (a.title === b.title && a.artist === b.artist));

  async function run() {
    busy = true;
    while (next) {
      const notice = next;
      next = null;
      // "Paused" is sent even first: after a page restart the service may still run for an old song.
      if (told && same(told, notice)) continue;
      told = notice;
      try {
        await send(notice);
      } catch {
        told = null; // not delivered: the next change is sent whatever it is
      }
    }
    busy = false;
  }

  return function tell(notice: PlaybackNotice) {
    next = notice;
    if (!busy) void run();
  };
}