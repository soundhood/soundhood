// What the phone's playback service and media controls are told (playbackNotice.ts): in order, one
// at a time, nothing they already show.
// @ts-expect-error vitest is installed in tools/, not in app/: tools/ runs this file.
import { describe, expect, it } from "vitest";
import { createPlaybackNotice, type PlaybackNotice } from "./playbackNotice";

const song = (title: string, more: Partial<PlaybackNotice> = {}): PlaybackNotice => ({
  state: "playing",
  title,
  artist: "Someone",
  album: "",
  path: `/music/${title}.m4a`,
  duration: 200,
  position: 0,
  ...more,
});
const paused = (title: string, more: Partial<PlaybackNotice> = {}) => song(title, { state: "paused", ...more });
const none = (): PlaybackNotice => ({ state: "none", title: "", artist: "", album: "", path: "", duration: 0, position: 0 });

/** A `send` whose calls wait until the test answers them, and a clock the test moves. */
function setup() {
  const sent: string[] = [];
  const open: { ok: () => void; fail: () => void }[] = [];
  let ms = 0;
  const tell = createPlaybackNotice(
    (n) => {
      sent.push(n.state === "none" ? "none" : `${n.state} ${n.title} ${n.position}/${n.duration}`);
      return new Promise<void>((resolve, reject) => open.push({ ok: resolve, fail: () => reject(new Error("no host")) }));
    },
    () => ms,
  );
  const answer = async (how: "ok" | "fail" = "ok") => {
    open.shift()?.[how]();
    await new Promise((r) => setTimeout(r, 0));
  };
  return { sent, tell, answer, later: (seconds: number) => void (ms += seconds * 1000) };
}

describe("createPlaybackNotice", () => {
  it("says none at the start: a service left from before a page restart then ends", async () => {
    const { sent, tell, answer } = setup();
    tell(none());
    await answer();
    tell(none());
    tell(song("A"));
    expect(sent).toEqual(["none", "playing A 0/200"]);
  });

  it("tells each song and each pause once", async () => {
    const { sent, tell, answer } = setup();
    for (const n of [song("A"), song("A"), paused("A"), paused("A"), paused("B"), song("B")]) {
      tell(n);
      await answer();
    }
    expect(sent).toEqual(["playing A 0/200", "paused A 0/200", "paused B 0/200", "playing B 0/200"]);
  });

  it("tells the next song on its way, then that it plays", async () => {
    const { sent, tell, answer } = setup();
    for (const n of [song("A", { position: 199 }), song("B", { state: "loading" }), song("B")]) {
      tell(n);
      await answer();
    }
    expect(sent).toEqual(["playing A 199/200", "loading B 0/200", "playing B 0/200"]);
  });

  it("stays quiet while the song plays on, and tells a seek", async () => {
    const { sent, tell, answer, later } = setup();
    tell(song("A"));
    await answer();
    for (let s = 1; s <= 60; s++) {
      later(1);
      tell(song("A", { position: s + (s % 2 ? 0.4 : -0.4) }));
      await answer();
    }
    expect(sent).toEqual(["playing A 0/200"]);
    tell(song("A", { position: 120 }));
    await answer();
    later(10);
    tell(song("A", { position: 130 }));
    await answer();
    tell(song("A", { position: 0 }));
    await answer();
    expect(sent).toEqual(["playing A 0/200", "playing A 120/200", "playing A 0/200"]);
  });

  it("tells a song that stands still although it should play (a stall)", async () => {
    const { sent, tell, answer, later } = setup();
    tell(song("A", { position: 10 }));
    await answer();
    later(5);
    tell(song("A", { position: 10 }));
    await answer();
    expect(sent).toEqual(["playing A 10/200", "playing A 10/200"]);
  });

  it("tells a seek of a paused song, whose time does not move on", async () => {
    const { sent, tell, answer, later } = setup();
    tell(paused("A", { position: 30 }));
    await answer();
    later(100);
    tell(paused("A", { position: 30 }));
    await answer();
    tell(paused("A", { position: 60 }));
    await answer();
    expect(sent).toEqual(["paused A 30/200", "paused A 60/200"]);
  });

  it("tells the length once the player knows it, not its decimals", async () => {
    const { sent, tell, answer } = setup();
    for (const duration of [0, 200.2, 200.4]) {
      tell(song("A", { duration }));
      await answer();
    }
    expect(sent).toEqual(["playing A 0/0", "playing A 0/200.2"]);
  });

  it("never has two messages on their way, and ends on the newest", async () => {
    const { sent, tell, answer } = setup();
    tell(song("A"));
    tell(paused("A"));
    tell(song("B"));
    expect(sent).toEqual(["playing A 0/200"]);
    await answer();
    expect(sent).toEqual(["playing A 0/200", "playing B 0/200"]);
    tell(paused("B"));
    await answer();
    expect(sent).toEqual(["playing A 0/200", "playing B 0/200", "paused B 0/200"]);
  });

  it("tries again at the next change when a message was not delivered", async () => {
    const { sent, tell, answer } = setup();
    tell(song("A"));
    await answer("fail");
    tell(song("A"));
    expect(sent).toEqual(["playing A 0/200", "playing A 0/200"]);
  });

  it("tells a pause that follows a message that was not delivered", async () => {
    const { sent, tell, answer } = setup();
    tell(song("A"));
    await answer("fail");
    tell(paused("A"));
    expect(sent).toEqual(["playing A 0/200", "paused A 0/200"]);
  });
});
