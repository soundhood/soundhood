// Tells the phone's playback service (PlaybackService.kt) what the player does: Android lets an app
// start the next song with the phone locked only while that service runs, and its media controls
// (lock screen, notification) show what they are told here.
//
// One message at a time, and only the newest: "ended" and "playing" of two songs follow each other
// within milliseconds, and the host may answer two calls in either order.

export interface PlaybackNotice {
  /** "loading": the next song is on its way. "none": nothing to play. */
  state: "none" | "loading" | "playing" | "paused";
  title: string;
  artist: string;
  album: string;
  /** The song's file (its cover is read from it). */
  path: string;
  /** Seconds; 0 while unknown. */
  duration: number;
  position: number;
}

/** Android counts the seconds of a playing song itself; further off than this is a seek. */
export const POSITION_SLACK = 1.5;

/** Returns `tell`; `send` delivers one message (a failure is not the player's business). */
export function createPlaybackNotice(send: (notice: PlaybackNotice) => Promise<unknown>, now: () => number = Date.now) {
  let told: { notice: PlaybackNotice; at: number } | null = null; // the last message sent, and when
  let next: PlaybackNotice | null = null;
  let busy = false;

  /** Do the controls already show this, counting on from the last message? */
  function shown(n: PlaybackNotice): boolean {
    if (!told) return false;
    const t = told.notice;
    if (t.state !== n.state) return false;
    if (n.state === "none") return true;
    if (t.title !== n.title || t.artist !== n.artist || t.album !== n.album || t.path !== n.path) return false;
    if (Math.round(t.duration) !== Math.round(n.duration)) return false;
    const expected = t.position + (n.state === "playing" ? (now() - told.at) / 1000 : 0);
    return Math.abs(n.position - expected) <= POSITION_SLACK;
  }

  async function run() {
    busy = true;
    while (next) {
      const notice = next;
      next = null;
      // "None" is sent even first: after a page restart the service may still run for an old song.
      if (shown(notice)) continue;
      told = { notice, at: now() };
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
