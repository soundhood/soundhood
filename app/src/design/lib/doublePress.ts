// Two presses of the same row close together: a double click, a double tap. The first press has done
// its own work by then (it chose the row); this only says which press is the second one. No React here.
//
// With a mouse the system counts the clicks (the click event's detail, with the user's own
// double-click time). On touch nothing is taken on trust: two taps on the same row within
// DOUBLE_TAP_MS of each other are a double tap, whatever detail says. The row counts too: a fast
// click or tap on one row and then on the next is two single presses.

/** The longest time between the two taps of a double tap. */
export const DOUBLE_TAP_MS = 400;

/** What a press says about itself (a click event carries all of it). */
export interface PressInfo {
  /** How many clicks the system counted (0: not a pointer, but the keyboard or a screen reader). */
  detail: number;
  /** When it happened, in ms. */
  timeStamp: number;
  /** "mouse", "touch", "pen", or nothing where the WebView does not say. */
  pointerType?: string;
}

/** A click no pointer made: a screen reader's (its double tap is one click), or a key's. */
export const noPointer = (e: PressInfo) => e.detail === 0 && !e.pointerType;

export interface DoublePress {
  /** Notes a press on `key`; true when it is the second press of a double one. */
  press: (key: string, e: PressInfo) => boolean;
  /** Forgets the press noted last (a press that did something else came in between). */
  reset: () => void;
}

export function createDoublePress(): DoublePress {
  let last: { key: string; kind: string; at: number } | null = null;
  return {
    press(key, e) {
      const kind = e.pointerType ?? "";
      const before = last;
      last = null;
      // A screen reader's double tap arrives as one click of no pointer: always a single press.
      if (noPointer(e)) return false;
      const same = before?.key === key && before.kind === kind;
      const second = kind === "mouse" ? e.detail >= 2 : !!before && e.timeStamp - before.at <= DOUBLE_TAP_MS;
      if (same && second) return true;
      last = { key, kind, at: e.timeStamp };
      return false;
    },
    reset() {
      last = null;
    },
  };
}

/** The press a click event stands for (React's or the window's own). */
export function pressInfo(e: { detail: number; timeStamp: number; nativeEvent?: Event }): PressInfo {
  const native = (e.nativeEvent ?? e) as Partial<PointerEvent>;
  return { detail: e.detail, timeStamp: e.timeStamp, pointerType: native.pointerType || undefined };
}
