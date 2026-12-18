// How far a lookup, the look at the songs before it and the writes are, outside React state (as
// features/clean/cleanProgress.ts does for a clean-up): the host says it several times a second, and only
// what shows it is drawn again.
import { useSyncExternalStore } from "react";
import { createProgress, type CleanProgress } from "../clean/cleanProgress";
import type { LookupProgress } from "./enrichWords";

export const NO_LOOKUP: LookupProgress = { asking: false, done: 0, total: 0, names: 0, years: 0, albums: 0, genres: 0, lyrics: 0 };

let now = NO_LOOKUP;
const listeners = new Set<() => void>();

/** The lookup over the library. */
export const lookupProgress = {
  get: (): LookupProgress => now,
  set(next: LookupProgress) {
    now = next;
    for (const l of listeners) l();
  },
  subscribe(listener: () => void) {
    listeners.add(listener);
    return () => {
      listeners.delete(listener);
    };
  },
};

/** Reading what the songs lack; writing what was chosen. */
export const lookProgress = createProgress();
export const writeProgress = createProgress();

export function useLookupProgress(): LookupProgress {
  return useSyncExternalStore(lookupProgress.subscribe, lookupProgress.get);
}

export function useStepProgress(store: typeof lookProgress): CleanProgress {
  return useSyncExternalStore(store.subscribe, store.get);
}
