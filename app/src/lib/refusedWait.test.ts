// The wait after YouTube refused a download, with a fake clock: when the next try comes and how many, the VPN that goes
// off, what is in the way, and that every try is one download.
// @ts-expect-error vitest is installed in tools/, not in app/: tools/ runs this file.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { IN_QUEUE, refusedLine, refusedSay, refusedText, refusedTitle, REFUSED_WAITS } from "../features/ingest/refusedWords";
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
      expect(wait.ended(A, "refused")).toBe("waits");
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
    expect(wait.ended(A, "refused")).toBe("stopped");
    expect(wait.view()).toMatchObject({ phase: "stopped", url: A.url });
    await pass(24 * 60 * MINUTE);
    expect(app.started).toHaveLength(3);
  });

  it("counts down whole minutes and tells the screens once a minute", async () => {
    const { wait, view, pass } = setUp();
    const seen: number[] = [];
    wait.subscribe(() => seen.push(view()?.minutes ?? -1));
    wait.ended(A, "refused");
    await pass(0);
    await pass(3 * MINUTE + 10);
    expect(seen).toEqual([15, 14, 13, 12]);
    await pass(11 * MINUTE + 30_000);
    expect(view()?.minutes).toBe(1);
  });

  it("any other end is no refusal: the wait is over, and the next refusal starts at 15 minutes again", async () => {
    const { app, wait, view, pass } = setUp();
    expect(wait.ended(A, "other")).toBeNull();
    wait.ended(A, "refused");
    await pass(15 * MINUTE + 1_000);
    expect(app.started).toHaveLength(1);
    expect(wait.ended(A, "other")).toBeNull();
    expect(wait.waiting()).toBeNull();
    wait.ended(A, "refused");
    await pass(0);
    expect(view()?.minutes).toBe(15);
  });

  it("the page slept: what is over by then goes on once when it wakes", async () => {
    const { app, wait, pass } = setUp();
    wait.ended(A, "refused");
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
    wait.ended(A, "refused");
    await pass(10 * MINUTE);
    vi.setSystemTime(Date.now() - 24 * 60 * MINUTE);
    await pass(1_000);
    expect(view()?.minutes).toBe(15);
    await pass(15 * MINUTE);
    expect(app.started).toEqual([A.url]);
  });

  it("Stop and an end by the app: nothing is tried any more", async () => {
    const { app, wait, pass } = setUp();
    wait.ended(A, "refused");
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
    wait.ended(A, "refused");
    for (let i = 1; i <= 5; i++) {
      await pass(MINUTE);
      wait.tryNow();
      wait.tryNow();
      await pass(0);
      expect(app.started).toHaveLength(i);
      expect(wait.ended(A, "refused")).toBe("waits");
      await pass(0);
      expect(view()?.minutes).toBe(15);
    }
  });

  it("before the VPN has answered it starts all the same, once", async () => {
    const { app, wait, pass } = setUp();
    wait.ended(A, "refused");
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
    wait.ended(A, "refused");
    await pass(30_000);
    expect(app.looks).toBeGreaterThanOrEqual(8);
    expect(app.looks).toBeLessThanOrEqual(11);
  });

  it("on, then off: it goes on by itself within seconds, as one try of the three", async () => {
    const { app, wait, view, pass } = setUp();
    app.vpn = "on";
    wait.ended(A, "refused");
    await pass(20_000);
    expect(view()).toMatchObject({ vpn: "on", minutes: 15 });
    expect(app.started).toEqual([]);
    app.vpn = "off";
    // The words say so first.
    await pass(7_500);
    expect(view()).toMatchObject({ vpn: "off", hadVpn: true });
    expect(app.started).toEqual([]);
    await pass(6_500);
    expect(app.started).toEqual([A.url]);
    // Refused again, the VPN off: the second wait.
    wait.ended(A, "refused");
    await pass(20_000);
    expect(view()).toMatchObject({ vpn: "off", minutes: 30 });
    expect(app.started).toHaveLength(1);
  });

  it("off for a moment, as when it connects again, starts nothing", async () => {
    const { app, wait, view, pass } = setUp();
    app.vpn = "on";
    wait.ended(A, "refused");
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

  it("off for eight seconds, as when another country is chosen, starts nothing, whenever that begins", async () => {
    for (let at = 0; at < 3_000; at += 250) {
      const { app, wait, pass } = setUp();
      app.vpn = "on";
      wait.ended(A, "refused");
      await pass(12_000 + at);
      app.vpn = "off";
      await pass(8_000);
      app.vpn = "on";
      await pass(30_000);
      expect(app.started, `from ${at}`).toEqual([]);
      wait.end();
    }
  });

  it("one that was never on, or is not known, starts nothing; unknown is not off", async () => {
    const { app, wait, view, pass } = setUp();
    wait.ended(A, "refused");
    await pass(MINUTE);
    app.vpn = "on";
    await pass(10_000);
    expect(view()?.vpn, "turned on meanwhile").toBe("on");
    app.vpn = "unknown";
    await pass(MINUTE);
    expect(view()).toMatchObject({ vpn: "unknown", hadVpn: true });
    expect(app.started).toEqual([]);
    app.vpn = "off";
    await pass(14_000);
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
    wait.ended(A, "refused");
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
    failing.ended(A, "refused");
    await vi.advanceTimersByTimeAsync(0);
    expect(failing.view()).toMatchObject({ vpn: "unknown" });
  });
});

describe("what is in the way", () => {
  it("a try that is due waits for other work and then starts once", async () => {
    const { app, wait, view, pass } = setUp();
    wait.ended(A, "refused");
    await pass(14 * MINUTE);
    app.busy = true;
    await pass(5 * MINUTE);
    expect(app.started).toEqual([]);
    expect(view()).toMatchObject({ held: true });
    app.busy = false;
    await pass(2_000);
    expect(app.started).toEqual([A.url]);
  });

  it("held back, it still looks at the VPN, so that what it says stays true", async () => {
    const { app, wait, view, pass } = setUp();
    app.vpn = "on";
    wait.ended(A, "refused");
    await pass(MINUTE);
    app.busy = true;
    for (const ask of [() => pass(15 * MINUTE), async () => wait.tryNow()]) {
      app.vpn = "on";
      await pass(10_000);
      await ask();
      expect(view()).toMatchObject({ vpn: "on", held: true });
      app.vpn = "off";
      await pass(10_000);
      expect(view()).toMatchObject({ vpn: "off", held: true });
    }
    expect(app.started).toEqual([]);
    app.busy = false;
    await pass(2_000);
    expect(app.started).toEqual([A.url]);
  });

  it("Try now meets other work: it waits for it too", async () => {
    const { app, wait, view, pass } = setUp();
    wait.ended(A, "refused");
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
    wait.ended(A, "refused");
    app.busyAtStart = true;
    await pass(15 * MINUTE + 1_000);
    expect(view()).toMatchObject({ held: true });
    expect(app.started).toEqual([]);
    expect(app.notStarted).toEqual([]);
    app.busyAtStart = false;
    app.busy = false;
    await pass(2_000);
    expect(app.started).toEqual([A.url]);
    wait.ended(A, "refused");
    await pass(0);
    expect(view()?.minutes, "it was the first try").toBe(30);
  });

  it("a try that cannot start for good ends the wait", async () => {
    const { app, wait, pass } = setUp();
    wait.ended(A, "refused");
    app.starts = false;
    await pass(15 * MINUTE + 1_000);
    expect(app.notStarted).toEqual([A.url]);
    expect(wait.waiting()).toBeNull();
    await pass(60 * MINUTE);
    expect(app.notStarted).toHaveLength(1);
  });
});

describe("no internet", () => {
  it("a try the app made by itself is made once more soon, and counts as one of the three", async () => {
    const { app, wait, view, pass } = setUp();
    app.vpn = "on";
    wait.ended(A, "refused");
    await pass(MINUTE);
    app.vpn = "off";
    await pass(14_000);
    expect(app.started).toHaveLength(1);
    expect(wait.ended(A, "noInternet")).toBe("waits");
    await pass(0);
    expect(view()).toMatchObject({ noInternet: true, minutes: 2, hadVpn: false });
    expect(app.log[app.log.length - 1]).toContain("no internet; next try by itself in 2 minutes");
    await pass(2 * MINUTE + 1_000);
    expect(app.started).toHaveLength(2);
    expect(wait.ended(A, "refused")).toBe("waits");
    await pass(0);
    expect(view(), "two of the three are used").toMatchObject({ noInternet: false, minutes: 60 });
    await pass(61 * MINUTE);
    expect(wait.ended(A, "noInternet"), "the third was the last").toBeNull();
    expect(wait.waiting()).toBeNull();
  });

  it("never waits without an end", async () => {
    const { app, wait, pass } = setUp();
    wait.ended(A, "refused");
    for (let i = 0; i < 10; i++) {
      await pass(61 * MINUTE);
      wait.ended(A, "noInternet");
    }
    expect(app.started).toHaveLength(3);
  });

  it("a try the user pressed, and a download nobody refused, stay as they are", async () => {
    const { wait, pass } = setUp();
    expect(wait.ended(A, "noInternet")).toBeNull();
    wait.ended(A, "refused");
    await pass(MINUTE);
    wait.tryNow();
    expect(wait.ended(A, "noInternet")).toBeNull();
    expect(wait.waiting()).toBeNull();
  });
});

describe("which link", () => {
  it("waits as the queue has it at the refusal", async () => {
    const { wait } = setUp();
    wait.ended(A, "refused");
    expect(wait.waiting()).toEqual(A);
    wait.tryNow();
    wait.ended({ ...A, target: "Chill" }, "refused");
    expect(wait.waiting()).toEqual({ ...A, target: "Chill" });
  });

  it("one waits at a time: another link's refusal changes nothing", async () => {
    const { wait, pass } = setUp();
    wait.ended(A, "refused");
    await pass(0);
    expect(wait.ended(B, "refused")).toBeNull();
    expect(wait.waiting()).toEqual(A);
  });

  it("after it stopped, a download that starts takes the notice away", async () => {
    const { app, wait, pass } = setUp();
    for (let i = 0; i < 3; i++) {
      wait.ended(A, "refused");
      await pass(60 * MINUTE + 1_000);
    }
    expect(app.started).toHaveLength(3);
    expect(wait.ended(A, "refused")).toBe("stopped");
    expect(wait.started()).toBe(false);
    expect(wait.view()).toBeNull();
    // Its Retry, refused again: from the start.
    expect(wait.ended(A, "refused")).toBe("waits");
  });

  it("a start that is a try says so", async () => {
    const { wait, pass } = setUp();
    wait.ended(A, "refused");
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
    hadVpn: false,
    noInternet: false,
    ...more,
  });
  const stopped: RefusedView = { phase: "stopped", serial: 4, url: A.url };

  it("say what happens and when it goes on", () => {
    expect(refusedTitle(view())).toBe("YouTube refused the download");
    expect(refusedText(view(), false)).toBe("YouTube is refusing this connection for now. Next try in 15 minutes.");
    expect(refusedText(view({ vpn: "unknown", minutes: 1 }), false)).toBe("YouTube is refusing this connection for now. Next try in 1 minute.");
    expect(refusedText(view({ vpn: "on" }), false)).toBe(
      "Your VPN is on, and YouTube often refuses VPN addresses. Turn it off and the download goes on by itself, or wait: next try in 15 minutes.",
    );
    expect(refusedText(view({ vpn: "on", hadVpn: true }), true)).toBe(
      "A VPN or an app like one is on, and YouTube often refuses VPN addresses. Turn it off and the download goes on by itself, or wait: next try in 15 minutes.",
    );
    expect(refusedText(view({ hadVpn: true }), false)).toBe("The VPN is off. The download goes on in a few seconds.");
    expect(refusedText(view({ hadVpn: true, held: true }), false)).toBe("YouTube is refusing this connection for now. Next try when other work is done.");
    expect(refusedText(view({ vpn: "unknown", hadVpn: true }), false)).toBe("YouTube is refusing this connection for now. VPN off? Press Try now. Next try in 15 minutes.");
    expect(refusedText(view({ noInternet: true, minutes: 2 }), false)).toBe("No internet just now. Next try in 2 minutes.");
    expect(refusedLine(view({ noInternet: true, minutes: 2 }))).toBe("No internet, next try in 2 minutes");
    expect(refusedText(view({ held: true }), false)).toBe("YouTube is refusing this connection for now. Next try when other work is done.");
    expect(`${refusedTitle(stopped)}. ${refusedText(stopped, false)}`).toBe("YouTube still refuses. Try again later.");
    expect(refusedLine(view({ minutes: 4 }))).toBe("Refused by YouTube, next try in 4 minutes");
  });

  it("are read out again when they say something else, not when only the minutes change", () => {
    expect(refusedSay(view({ minutes: 3 }))).toBe(refusedSay(view()));
    const all = [view(), view({ vpn: "on" }), view({ held: true }), view({ hadVpn: true }), view({ noInternet: true }), view({ serial: 2 } as object), stopped];
    expect(new Set(all.map(refusedSay)).size).toBe(all.length);
  });

  it("have no en or em dash", () => {
    for (const v of [view(), view({ vpn: "on" }), view({ held: true }), stopped]) expect(`${refusedTitle(v)}${refusedText(v, false)}${refusedLine(v)}${IN_QUEUE}${REFUSED_WAITS}`).not.toMatch(/[\u2013\u2014]/);
  });
});
