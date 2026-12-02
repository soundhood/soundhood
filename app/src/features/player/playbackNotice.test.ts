// What the phone's playback service is told (playbackNotice.ts): in order, one at a time, nothing
// twice.
// @ts-expect-error vitest is installed in tools/, not in app/: tools/ runs this file.
import { describe, expect, it } from "vitest";
import { createPlaybackNotice, type PlaybackNotice } from "./playbackNotice";

const song = (title: string): PlaybackNotice => ({ playing: true, title, artist: "Someone" });
const paused = (title = ""): PlaybackNotice => ({ playing: false, title, artist: "" });

/** A `send` whose calls wait until the test answers them. */
function setup() {
  const sent: string[] = [];
  const open: { ok: () => void; fail: () => void }[] = [];
  const tell = createPlaybackNotice((n) => {
    sent.push(n.playing ? n.title : "paused");
    return new Promise<void>((resolve, reject) => open.push({ ok: resolve, fail: () => reject(new Error("no host")) }));
  });
  const answer = async (how: "ok" | "fail" = "ok") => {
    open.shift()?.[how]();
    await new Promise((r) => setTimeout(r, 0));
  };
  return { sent, tell, answer };
}

describe("createPlaybackNotice", () => {
  it("says paused at the start: a service left from before a page restart then ends", async () => {
    const { sent, tell, answer } = setup();
    tell(paused());
    await answer();
    tell(paused());
    tell(song("A"));
    expect(sent).toEqual(["paused", "A"]);
  });

  it("tells each song and each pause once", async () => {
    const { sent, tell, answer } = setup();
    tell(song("A"));
    await answer();
    tell(song("A"));
    tell(paused("A"));
    await answer();
    tell(paused("B"));
    tell(song("A"));
    await answer();
    expect(sent).toEqual(["A", "paused", "A"]);
  });

  it("never has two messages on their way, and ends on the newest", async () => {
    const { sent, tell, answer } = setup();
    tell(song("A"));
    tell(paused());
    tell(song("B"));
    expect(sent).toEqual(["A"]);
    await answer();
    expect(sent).toEqual(["A", "B"]);
    tell(paused());
    await answer();
    expect(sent).toEqual(["A", "B", "paused"]);
  });

  it("tries again at the next change when a message was not delivered", async () => {
    const { sent, tell, answer } = setup();
    tell(song("A"));
    await answer("fail");
    tell(song("A"));
    expect(sent).toEqual(["A", "A"]);
  });

  it("tells a pause that follows a message that was not delivered", async () => {
    const { sent, tell, answer } = setup();
    tell(song("A"));
    await answer("fail");
    tell(paused());
    expect(sent).toEqual(["A", "paused"]);
  });
});