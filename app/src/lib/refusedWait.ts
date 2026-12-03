// After YouTube turned a download away (refusal.ts) its link waits here and is tried again: when a VPN that was on is
// off, after 15, then 30, then 60 minutes, or when the user says so. At most three tries by itself; then it stops. One
// link waits at a time, and nothing is held meanwhile: the download slot is free, so undo, edits, the clean-up and the
// check of Proton Drive work. A try that meets one that has to be alone, or a download, starts when that is over.
// No React and no host in here (hooks/refused.ts), so that the tests can turn the clock.
import type { QueuedLink } from "./types";

/** Whether the way to YouTube goes through a VPN now, as far as the host can tell. */
export type Vpn = "on" | "off" | "unknown";

const MINUTE = 60_000;
/** How long a link waits before each try it makes by itself. After the last of them it stops. */
export const WAITS_MS = [15 * MINUTE, 30 * MINUTE, 60 * MINUTE];
/** How long it waits after a try it made by itself met no internet, as right after the PC woke up. */
export const NO_INTERNET_MS = 2 * MINUTE;
/** How often it looks whether a VPN is on. */
export const LOOK_MS = 3_000;
/** How many looks in a row must agree before the words change. */
export const SAME_LOOKS = 2;
/**
 * How many looks in a row must say off before it goes on, 9 to 13 seconds. A VPN that connects again, or goes to another
 * country, is off for some seconds: a download then would go out with the home address, which nobody asked for.
 */
export const OFF_LOOKS = 4;
/** A host that does not answer by then says nothing: unknown. */
export const LOOK_LIMIT_MS = 1_500;

/** What the screens show. `serial` changes with every refusal; `minutes` is rounded up. */
export type RefusedView =
  | {
      phase: "waiting";
      serial: number;
      url: string;
      vpn: Vpn;
      minutes: number;
      /** Due, but other work comes first. */
      held: boolean;
      /** A VPN was on since the refusal. */
      hadVpn: boolean;
      /** The last try met no internet. */
      noInternet: boolean;
    }
  | { phase: "stopped"; serial: number; url: string };

/** How a download ended, as far as the wait cares. */
export type End = "refused" | "noInternet" | "other";

export type RefusedDeps = {
  now: () => number;
  look: () => Promise<Vpn>;
  /** Starts one download of the link; false when nothing started. */
  start: (item: QueuedLink) => Promise<boolean>;
  /** Something a new download would have to wait for. */
  busy: () => boolean;
  /** A try could not start, for good (no music folder, no helper): the wait is over. */
  notStarted: (item: QueuedLink) => void;
  log: (line: string) => void;
};

/** Until the app is connected nothing can wait. */
const NOBODY: RefusedDeps = { now: () => 0, look: async () => "unknown", start: async () => false, busy: () => true, notStarted: () => {}, log: () => {} };

/** Why a try is due now. */
type Asked = "" | "clock" | "vpn" | "user";

type Wait = {
  item: QueuedLink;
  /** "looking": asks about the VPN once before anything shows. */
  phase: "looking" | "waiting" | "trying" | "stopped";
  serial: number;
  /** Tries made by itself so far. */
  tries: number;
  due: number;
  length: number;
  asked: Asked;
  /** Why the try in flight was made. */
  by: Asked;
  noInternet: boolean;
  vpn: Vpn;
  /** A VPN was on since the refusal. */
  sawVpn: boolean;
  lastLook: Vpn;
  same: number;
  lookedAt: number;
};

export function createRefusedWait(first?: RefusedDeps) {
  let deps = first ?? NOBODY;
  let cur: Wait | null = null;
  let shown: RefusedView | null = null;
  let serial = 0;
  let looking = false;
  let timer: ReturnType<typeof setInterval> | undefined;
  const listeners = new Set<() => void>();

  function viewOf(w: Wait | null): RefusedView | null {
    if (w?.phase === "stopped") return { phase: "stopped", serial: w.serial, url: w.item.url };
    if (w?.phase !== "waiting") return null;
    const minutes = Math.max(1, Math.ceil((w.due - deps.now()) / MINUTE));
    return { phase: "waiting", serial: w.serial, url: w.item.url, vpn: w.vpn, minutes, held: w.asked !== "", hadVpn: w.sawVpn, noInternet: w.noInternet };
  }

  /** Tells the screens, when what they show changed; runs the clock only while a link waits. */
  function update() {
    const next = viewOf(cur);
    if (cur?.phase === "waiting") timer ??= setInterval(tick, 1_000);
    else {
      clearInterval(timer);
      timer = undefined;
    }
    if (JSON.stringify(next) === JSON.stringify(shown)) return;
    shown = next;
    for (const l of listeners) l();
  }

  function set(w: Wait | null) {
    cur = w;
    update();
  }

  /** One look; a host that does not answer says nothing. */
  function look(): Promise<Vpn> {
    const limit = new Promise<Vpn>((resolve) => setTimeout(() => resolve("unknown"), LOOK_LIMIT_MS));
    return Promise.race([deps.look(), limit]).catch((): Vpn => "unknown");
  }

  async function lookFirst(w: Wait) {
    const vpn = await look();
    if (cur !== w || w.phase !== "looking") return;
    Object.assign(w, { phase: "waiting", vpn, lastLook: vpn, sawVpn: vpn === "on", lookedAt: deps.now() });
    const why = w.noInternet ? "no internet" : `YouTube refused the download (VPN: ${vpn})`;
    deps.log(`[soundhood] ${why}; next try by itself in ${Math.round(w.length / MINUTE)} minutes`);
    update();
  }

  async function lookAgain(w: Wait) {
    if (looking) return;
    looking = true;
    w.lookedAt = deps.now();
    const vpn = await look();
    looking = false;
    if (cur !== w || w.phase !== "waiting") return;
    w.same = vpn === w.lastLook ? w.same + 1 : 1;
    w.lastLook = vpn;
    if (w.same < SAME_LOOKS) return;
    w.vpn = vpn;
    if (vpn === "on") w.sawVpn = true;
    if (vpn === "off" && w.sawVpn && !w.asked && w.same >= OFF_LOOKS) w.asked = "vpn";
    if (w.asked) go(w);
    else update();
  }

  function tick() {
    const w = cur;
    if (w?.phase !== "waiting") return;
    const now = deps.now();
    // A clock that was set back never makes the wait longer.
    if (w.due - now > w.length) w.due = now + w.length;
    if (!w.asked && now >= w.due) w.asked = "clock";
    if (w.asked) go(w);
    // Held back by other work it still looks: what the screens say of the VPN stays true.
    if (w.phase !== "waiting") return;
    if (Math.abs(now - w.lookedAt) >= LOOK_MS) void lookAgain(w);
    update();
  }

  /** The try that is due, unless other work comes first (then the next tick asks again). */
  function go(w: Wait) {
    if (deps.busy()) return update();
    const by = w.asked;
    w.by = by;
    w.asked = "";
    w.phase = "trying";
    if (by !== "user") w.tries++;
    update();
    void deps
      .start(w.item)
      .catch(() => false)
      .then((started) => {
        if (started || cur !== w || w.phase !== "trying") return;
        if (deps.busy()) {
          // Other work came in between: the try is still to come.
          Object.assign(w, { phase: "waiting", asked: by, tries: by === "user" ? w.tries : w.tries - 1 });
          return update();
        }
        set(null);
        deps.notStarted(w.item);
      });
  }

  return {
    /** The app's side of it, as it is now. */
    connect(next: RefusedDeps) {
      deps = next;
    },

    /**
     * A download of `item` ended: refused by YouTube, with no internet, or in any other way. "waits": it is tried again
     * later. "stopped": it had its tries. null: nothing to wait for, or another link waits already.
     */
    ended(item: QueuedLink, how: End): "waits" | "stopped" | null {
      const mine = cur?.phase === "trying" && cur.item.url === item.url ? cur : null;
      const tries = mine?.tries ?? 0;
      // Nobody pressed anything for this try: the internet may be back in a moment. It counts as one of the three.
      const noInternet = how === "noInternet" && mine !== null && mine.by !== "user" && tries < WAITS_MS.length;
      if ((how !== "refused" && !noInternet) || (cur && !mine && cur.phase !== "stopped")) {
        if (mine) set(null);
        return null;
      }
      const length = noInternet ? NO_INTERNET_MS : (WAITS_MS[tries] ?? 0);
      const w: Wait = {
        item,
        phase: length ? "looking" : "stopped",
        serial: ++serial,
        tries,
        due: deps.now() + length,
        length,
        asked: "",
        by: "",
        noInternet,
        vpn: "unknown",
        sawVpn: false,
        lastLook: "unknown",
        same: 1,
        lookedAt: 0,
      };
      set(w);
      if (!length) return "stopped";
      void lookFirst(w);
      return "waits";
    },

    /** The link that waits for its next try, null when none does. */
    waiting: (): QueuedLink | null => (cur?.phase === "waiting" || cur?.phase === "looking" ? cur.item : null),

    /** "Try now": at once, or as soon as other work is over. */
    tryNow() {
      const w = cur;
      if (w?.phase !== "waiting" && w?.phase !== "looking") return;
      w.phase = "waiting";
      w.asked = "user";
      go(w);
    },

    /** A download starts; true when it is a try of the link that waited. Else "YouTube still refuses" is no news any more. */
    started(): boolean {
      if (cur?.phase === "stopped") set(null);
      return cur?.phase === "trying";
    },

    /** No more waiting, and nothing more to show. A try in flight goes on as any download. */
    end: () => set(null),

    /** The time may have jumped: the page slept, the app was opened again. */
    tick,
    view: () => shown,
    subscribe(listener: () => void) {
      listeners.add(listener);
      return () => void listeners.delete(listener);
    },
  };
}
