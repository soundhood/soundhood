// How far a check, a clean-up or the undo of a clean-up is, outside React state. The host says it ten
// times a second for minutes on end; kept in the app-wide state every event would redraw the whole app
// (a list of 2,400 songs included). Only what shows it subscribes: the bar in the sheet, and the label of
// an Undo button while a clean-up is put back. Same idea as the player's clock.
import { useSyncExternalStore } from "react";

export type CleanProgress = { done: number; total: number };

const NONE: CleanProgress = { done: 0, total: 0 };

export function createProgress() {
  let now = NONE;
  const listeners = new Set<() => void>();
  return {
    get: (): CleanProgress => now,
    set(next: CleanProgress) {
      if (next.done === now.done && next.total === now.total) return;
      now = { done: next.done, total: next.total };
      for (const l of listeners) l();
    },
    reset() {
      this.set(NONE);
    },
    subscribe(listener: () => void) {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
  };
}

/** The one the host's events go to (useClean). */
export const cleanProgress = createProgress();

/** How far it is, re-rendering the caller on every step. */
export function useCleanProgress(): CleanProgress {
  return useSyncExternalStore(cleanProgress.subscribe, cleanProgress.get);
}
