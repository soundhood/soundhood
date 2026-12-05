// The second press of a double click or a double tap whose first press changed what is under the
// pointer (a card that opened its playlist, the mini player that opened Playing). That press would
// land on whatever the new screen shows there: here it is taken on the window, before any handler, so
// it does only what it is for (`run`, once) and presses nothing. No React here.
//
// With a mouse or a pen the system counts the clicks (detail): a slow second click, or one somewhere
// else, is a press of its own and goes through untouched. On touch the second tap is one that begins
// within DOUBLE_TAP_MS of the first, near the same place. A key pressed, or a click of no pointer (a
// screen reader's), ends the sequence and goes through.
import { DOUBLE_TAP_MS, pressInfo } from "./doublePress";

/** The longest wait for the second press (the longest double-click time the system offers is 0.9 s). */
const SECOND_MAX_MS = 1000;
/** How far apart, in px, the two taps of a double tap may land: a finger's width. */
const DOUBLE_TAP_PX = 48;
const TAKEN = ["mousedown", "mouseup", "click", "dblclick"] as const;

let disarm: (() => void) | null = null;

/**
 * `first` is the click that did its work just now: the next press of the same sequence runs `run`
 * (without it, does nothing), and the rest of the sequence reaches nothing. The keyboard and a screen
 * reader arm nothing.
 */
export function onSecondPress(first: MouseEvent, run?: () => void): void {
  const { detail, pointerType } = pressInfo(first);
  const touch = pointerType === "touch";
  if (touch ? detail === 0 : detail !== 1) return;
  disarm?.();
  // The press going on is part of the sequence: it reaches nothing.
  let taken = false;
  let ran = false;
  let lastAt = first.timeStamp;
  let timer = 0;
  const wait = () => {
    clearTimeout(timer);
    timer = window.setTimeout(() => disarm?.(), SECOND_MAX_MS);
  };
  // A finger's press is known as the second tap from its start; its mouse events come at its end.
  const onTouch = (e: PointerEvent) => {
    if (!e.isPrimary) return;
    const near = Math.hypot(e.clientX - first.clientX, e.clientY - first.clientY) <= DOUBLE_TAP_PX;
    taken = e.pointerType === "touch" && near && e.timeStamp - lastAt <= DOUBLE_TAP_MS;
    if (!taken) disarm?.();
  };
  const take = (e: MouseEvent) => {
    // A press of no pointer: the sequence is over, and it goes through.
    if (e.type === "click" && e.detail === 0) {
      disarm?.();
      return;
    }
    if (e.type === "mousedown" && !touch) {
      // A press that starts a sequence of its own, or another button: this one is over.
      if (e.detail <= 1 || e.button !== 0) {
        disarm?.();
        return;
      }
      taken = true;
      clearTimeout(timer);
    }
    if (!taken) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    // Let go: a third press may follow for a while, with its click or (let go elsewhere) without.
    if (e.type === "mouseup") wait();
    if (e.type !== "click") return;
    lastAt = e.timeStamp;
    if (ran) return;
    ran = true;
    run?.();
  };
  const onKey = () => disarm?.();
  for (const type of TAKEN) window.addEventListener(type, take, true);
  window.addEventListener("keydown", onKey, true);
  if (touch) window.addEventListener("pointerdown", onTouch, true);
  disarm = () => {
    clearTimeout(timer);
    for (const type of TAKEN) window.removeEventListener(type, take, true);
    window.removeEventListener("keydown", onKey, true);
    window.removeEventListener("pointerdown", onTouch, true);
    disarm = null;
  };
  wait();
}
