// The second press of a double click whose first press changed what is under the pointer (a card
// that opened its playlist). That press would land on whatever the new screen shows there: here it
// is taken on the window, before any handler, so it does only what it is for (`run`, once) and
// presses nothing. Only a mouse or a pen: the system counts their clicks (detail), so a slow second
// click, or one somewhere else, is a press of its own and goes through untouched. No React here.
import { pressInfo } from "./doublePress";

/** The longest wait for the second press (the longest double-click time the system offers is 0.9 s). */
const SECOND_MAX_MS = 1000;
const TAKEN = ["mousedown", "mouseup", "click", "dblclick"] as const;

let disarm: (() => void) | null = null;

/**
 * `first` is the click that did its work just now: the next click of the same sequence runs `run`,
 * and the rest of the sequence reaches nothing. Touch, the keyboard and a screen reader arm nothing.
 */
export function onSecondPress(first: MouseEvent, run: () => void): void {
  const { detail, pointerType } = pressInfo(first);
  if (detail !== 1 || pointerType === "touch") return;
  disarm?.();
  let taken = false;
  let ran = false;
  const take = (e: MouseEvent) => {
    if (e.type === "mousedown") {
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
    if (e.type !== "click" || ran) return;
    ran = true;
    run();
  };
  const timer = setTimeout(() => disarm?.(), SECOND_MAX_MS);
  for (const type of TAKEN) window.addEventListener(type, take, true);
  disarm = () => {
    clearTimeout(timer);
    for (const type of TAKEN) window.removeEventListener(type, take, true);
    disarm = null;
  };
}
