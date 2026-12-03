// The wait after YouTube refused a download, with a fake clock: when the next try comes and how many, the VPN that goes
// off, what is in the way, and that every try is one download.
// @ts-expect-error vitest is installed in tools/, not in app/: tools/ runs this file.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { IN_QUEUE, refusedLine, refusedText, refusedTitle } from "../features/ingest/refusedWords";
import { createRefusedWait, LOOK_LIMIT_MS, type RefusedView, type Vpn } from "./refusedWait";
import type { QueuedLink } from "./types";

const A: QueuedLink = { url: "https://youtu.be/AAAAAAAAAAA", added: 1, target: "Late", playlists: ["Focus"] };
const B: QueuedLink = { url: "https://youtu.be/BBBBBBBBBBB", added: 2 };
const MINUTE = 60_000;

/** A wait over a made-up app: what the VPN is, whether other work goes, what was started. */
function setUp() {
  const app = { vpn: "off" as Vpn, looks: 0, busy: false, busyAtStart: false, started: [] as string[], starts: true, notStarted: [] as string[], log: [] as string[] };
  const wait = createRefusedWait({
    now: () => Date.now(),
    look: async () => {
      app.looks++;
      return app.vpn;
    },
    start: async (item) => {
      if (app.busyAtStart) app.busy = true;
      else if (app.starts) app.started.push(item.url);
      return app.starts && !app.busyAtStart;
    },
    busy: () => app.busy,
    notStarted: (item) => app.notStarted.push(item.url),
    log: (line) => app.log.push(line),
  });
  const view = () => wait.view() as Extract<RefusedView, { phase: "waiting" }> | null;
  return { app, wait, view, pass: (ms: number) => vi.advanceTimersByTimeAsync(ms) };
}

beforeEach(() => void vi.useFakeTimers({ now: Date.parse("2026-01-01T12:00:00Z") }));
afterEach(() => void vi.useRealTimers());

describe("the next try", () => {
  it("comes after 15, 30 and 60 minutes, each time one download, and then it stops", async () => {
    const { app, wait, view, pass } = setUp();
    for (const [i, minutes] of [15, 30, 60].entries()) {
      expect(wait.ended(A, true)).toBe("waits");
      await pass(0);
      expect(view()).toMatchObject({ phase: "waiting", minutes, vpn: "off", held: false });
      await pass(minutes * MINUTE - 2_000);
      expect(app.started).toHaveLength(i);
      await pass(3_000);
      expect(app.started).toEqual(Array(i + 1).fill(A.url));
      expect(wait.view()).toBeNull();
      await pass(5 * MINUTE);
      expect(app.started, "a try in flight starts no other").toHaveLength(i + 1);
    }
    expect(wait.ended(A, true)).toBe("stopped");
    expect(wait.view()).toMatchObject({ phase: "stopped", url: A.url });
    await pass(24 * 60 * MINUTE);
    expect(app.started).toHaveLength(3);
  });

  it("counts down whole minutes and tells the screens once a minute", async () => {
    const { wait, view, pass } = setUp();
    const seen: number[] = [];
    wait.subscribe(() => seen.push(view()?.minutes ?? -1));
    wait.ended(A, true);
    await pass(0);
    await pass(3 * MINUTE + 10);
    expect(seen).toEqual([15, 14, 13, 12]);
    await pass(11 * MINUTE + 30_000);
    expect(view()?.minutes).toBe(1);
  });

  it("any other end is no refusal: the wait is over, and the next refusal starts at 15 minutes again", async () => {
    const { app, wait, view, pass } = setUp();
    expect(wait.ended(A, false)).toBeNull();
    wait.ended(A, true);
    await pass(15 * MINUTE + 1_000);
    expect(app.started).toHaveLength(1);
    expect(wait.ended(A, false)).toBeNull();
    expect(wait.waiting()).toBeNull();
    wait.ended(A, true);
    await pass(0);
    expect(view()?.minutes).toBe(15);
  });

  it("the page slept: what is over by then goes on once when it wakes", async () => {
    const { app, wait, pass } = setUp();
    wait.ended(A, true);
    await pass(0);
    // Timers stood still; only the clock went on.
    vi.setSystemTime(Date.now() + 3 * 60 * MINUTE);
    wait.tick();
    wait.tick();
    await pass(10_000);
    expect(app.started).toEqual([A.url]);
  });

  it("a clock set back never makes the wait longer", async () => {
    const { app, wait, view, pass } = setUp();
    wait.ended(A, true);
    await pass(10 * MINUTE);
    vi.setSystemTime(Date.now() - 24 * 60 * MINUTE);
    await pass(1_000);
    expect(view()?.minutes).toBe(15);
    await pass(15 * MINUTE);
    expect(app.started).toEqual([A.url]);
  });

  it("Stop and an end by the app: nothing is tried any more", async () => {
    const { app, wait, pass } = setUp();
    wait.ended(A, true);
    await pass(MINUTE);
    wait.end();
    expect(wait.view()).toBeNull();
    const looks = app.looks;
    await pass(120 * MINUTE);
    expect(app.started).toEqual([]);
    expect(app.looks, "the VPN is not asked about any more").toBe(looks);
  });
});

describe("Try now", () => {
  it("starts at once, is no try by itself, and the wait after it is as long as before", async () => {
    const { app, wait, view, pass } = setUp();
    wait.ended(A, true);
    for (let i = 1; i <= 5; i++) {
      await pass(MINUTE);
      wait.tryNow();
      wait.tryNow();
      await pass(0);
      expect(app.started).toHaveLength(i);
      expect(wait.ended(A, true)).toBe("waits");
      await pass(0);
      expect(view()?.minutes).toBe(15);
    }
  });

  it("before the VPN has answered it starts all the same, once", async () => {
    const { app, wait, pass } = setUp();
    wait.ended(A, true);
    wait.tryNow();
    await pass(0);
    expect(app.started).toEqual([A.url]);
    expect(wait.view()).toBeNull();
  });

  it("is nothing while no link waits", async () => {
    const { app, wait, pass } = setUp();
    wait.tryNow();
    await pass(MINUTE);
    expect(app.started).toEqual([]);
  });
});

describe("the VPN", () => {
  it("is asked about only after a refusal and while a link waits, every 3 seconds", async () => {
    const { app, wait, pass } = setUp();
    await pass(MINUTE);
    expect(app.looks).toBe(0);
    wait.ended(A, true);
    await pass(30_000);
    expect(app.looks).toBeGreaterThanOrEqual(8);
    expect(app.looks).toBeLessThanOrEqual(11);
  });

  it("on, then off: it goes on by itself within seconds, as one try of the three", async () => {
    const { app, wait, view, pass } = setUp();
    app.vpn = "on";
    wait.ended(A, true);
    await pass(20_000);
    expect(view()).toMatchObject({ vpn: "on", minutes: 15 });
    expect(app.started).toEqual([]);
    app.vpn = "off";
    await pass(8_000);
    expect(app.started).toEqual([A.url]);
    // Refused again, the VPN off: the second wait.
    wait.ended(A, true);
    await pass(20_000);
    expect(view()).toMatchObject({ vpn: "off", minutes: 30 });
    expect(app.started).toHaveLength(1);
  });

  it("off for a moment, as when it connects again, starts nothing", async () => {
    const { app, wait, view, pass } = setUp();
    app.vpn = "on";
    wait.ended(A, true);
    await pass(10_000);
    for (const blip of ["off", "unknown"] as const) {
      app.vpn = blip;
      await pass(3_000);
      app.vpn = "on";
      await pass(9_000);
      expect(view()?.vpn).toBe("on");
    }
    expect(app.started).toEqual([]);
  });

  it("one that was never on, or is not known, starts nothing; unknown is not off", async () => {
    const { app, wait, view, pass } = setUp();
    wait.ended(A, true);
    await pass(MINUTE);
    app.vpn = "on";
    await pass(10_000);
    expect(view()?.vpn, "turned on meanwhile").toBe("on");
    app.vpn = "unknown";
    await pass(MINUTE);
    expect(view()?.vpn).toBe("unknown");
    expect(app.started).toEqual([]);
    app.vpn = "off";
    await pass(10_000);
    expect(app.started).toEqual([A.url]);
  });

  it("a host that does not answer, or fails, says unknown", async () => {
    const wait = createRefusedWait({
      now: () => Date.now(),
      look: () => new Promise<Vpn>(() => {}),
      start: async () => true,
      busy: () => false,
      notStarted: () => {},
      log: () => {},
    });
    wait.ended(A, true);
    await vi.advanceTimersByTimeAsync(LOOK_LIMIT_MS + 10);
    expect(wait.view()).toMatchObject({ vpn: "unknown" });
    const failing = createRefusedWait({
      now: () => Date.now(),
      look: () => Promise.reject(new Error("no such command")),
      start: async () => true,
      busy: () => false,
      notStarted: () => {},
      log: () => {},
    });
    failing.ended(A, true);
    await vi.advanceTimersByTimeAsync(0);
    expect(failing.view()).toMatchObject({ vpn: "unknown" });
  });
});

describe("what is in the way", () => {
  it("a try that is due waits for other work and then starts once", async () => {
    const { app, wait, view, pass } = setUp();
    wait.ended(A, true);
    await pass(14 * MINUTE);
    app.busy = true;
    await pass(5 * MINUTE);
    expect(app.started).toEqual([]);
    expect(view()).toMatchObject({ held: true });
    app.busy = false;
    await pass(2_000);
    expect(app.started).toEqual([A.url]);
  });

  it("Try now meets other work: it waits for it too", async () => {
    const { app, wait, view, pass } = setUp();
    wait.ended(A, true);
    await pass(MINUTE);
    app.busy = true;
    wait.tryNow();
    expect(view()).toMatchObject({ held: true });
    app.busy = false;
    await pass(2_000);
    expect(app.started).toEqual([A.url]);
  });

  it("other work that comes in between keeps the try, and it does not count", async () => {
    const { app, wait, view, pass } = setUp();
    wait.ended(A, true);
    app.busyAtStart = true;
    await pass(15 * MINUTE + 1_000);
    expect(view()).toMatchObject({ held: true });
    expect(app.started).toEqual([]);
    expect(app.notStarted).toEqual([]);
    app.busyAtStart = false;
    app.busy = false;
    await pass(2_000);
    expect(app.started).toEqual([A.url]);
    wait.ended(A, true);
    await pass(0);
    expect(view()?.minutes, "it was the first try").toBe(30);
  });

  it("a try that cannot start for good ends the wait", async () => {
    const { app, wait, pass } = setUp();
    wait.ended(A, true);
    app.starts = false;
    await pass(15 * MINUTE + 1_000);
    expect(app.notStarted).toEqual([A.url]);
    expect(wait.waiting()).toBeNull();
    await pass(60 * MINUTE);
    expect(app.notStarted).toHaveLength(1);
  });
});

describe("which link", () => {
  it("waits with its folder and playlists, and takes new ones", async () => {
    const { wait } = setUp();
    wait.ended(A, true);
    expect(wait.waiting()).toEqual(A);
    wait.replace({ ...A, target: "Chill" });
    wait.replace(B);
    expect(wait.waiting()).toEqual({ ...A, target: "Chill" });
  });

  it("one waits at a time: another link's refusal changes nothing", async () => {
    const { wait, pass } = setUp();
    wait.ended(A, true);
    await pass(0);
    expect(wait.ended(B, true)).toBeNull();
    expect(wait.waiting()).toEqual(A);
  });

  it("after it stopped, a download that starts takes the notice away", async () => {
    const { app, wait, pass } = setUp();
    for (let i = 0; i < 3; i++) {
      wait.ended(A, true);
      await pass(60 * MINUTE + 1_000);
    }
    expect(app.started).toHaveLength(3);
    expect(wait.ended(A, true)).toBe("stopped");
    expect(wait.started()).toBe(false);
    expect(wait.view()).toBeNull();
    // Its Retry, refused again: from the start.
    expect(wait.ended(A, true)).toBe("waits");
  });

  it("a start that is a try says so", async () => {
    const { wait, pass } = setUp();
    wait.ended(A, true);
    expect(wait.started()).toBe(false);
    wait.tryNow();
    expect(wait.started()).toBe(true);
    await pass(0);
  });
});

describe("the words", () => {
  const view = (more: Partial<Extract<RefusedView, { phase: "waiting" }>> = {}): RefusedView => ({
    phase: "waiting",
    serial: 1,
    url: A.url,
    vpn: "off",
    minutes: 15,
    held: false,
    ...more,
  });
  const stopped: RefusedView = { phase: "stopped", serial: 4, url: A.url };

  it("say what happens and when it goes on", () => {
    expect(refusedTitle(view())).toBe("YouTube refused the download");
    expect(refusedText(view())).toBe("YouTube is refusing this connection for now. Next try in 15 minutes.");
    expect(refusedText(view({ vpn: "unknown", minutes: 1 }))).toBe("YouTube is refusing this connection for now. Next try in 1 minute.");
    expect(refusedText(view({ vpn: "on" }))).toBe(
      "Your VPN is on, and YouTube often refuses VPN addresses. Turn it off and the download goes on by itself, or wait: next try in 15 minutes.",
    );
    expect(refusedText(view({ held: true }))).toBe("YouTube is refusing this connection for now. Next try when other work is done.");
    expect(`${refusedTitle(stopped)}. ${refusedText(stopped)}`).toBe("YouTube still refuses. Try again later.");
    expect(refusedLine(view({ minutes: 4 }))).toBe("Refused by YouTube, next try in 4 minutes");
  });

  it("have no en or em dash", () => {
    for (const v of [view(), view({ vpn: "on" }), view({ held: true }), stopped]) expect(`${refusedTitle(v)}${refusedText(v)}${refusedLine(v)}${IN_QUEUE}`).not.toMatch(/[\u2013\u2014]/);
  });
});
