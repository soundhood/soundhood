// The places the user came from, for Back (Android's swipe, the Back arrow). A place is a tab's own
// screen, a search on it, an open list, or Playing over any of them. Each place is in the history
// once: going to one takes its older entry out, so Back never goes round in circles. Reading one is
// up to the caller (a list may be gone by then). No React here.
import type { Detail, TopTab } from "./useNavigation";

export interface Place {
  tab: TopTab;
  /** The open list. */
  detail: Detail | null;
  /** The search on a tab's screen; "" with a list open (its own search is left with it). */
  query: string;
  /** The search the open list was reached from. */
  returnTo: { query: string; tab: TopTab } | null;
  /** Playing lies over it. */
  playing: boolean;
}

/** More than anyone goes back, and an end to the list. */
const MOST = 50;

/** True when both look the same to the user. */
export function samePlace(a: Place, b: Place): boolean {
  if (a.playing !== b.playing) return false;
  if (!a.detail || !b.detail) return !a.detail && !b.detail && a.tab === b.tab && a.query.trim() === b.query.trim();
  return a.detail.kind === b.detail.kind && a.detail.name === b.detail.name;
}

export function createNavHistory() {
  let places: Place[] = [];
  return {
    /** The user goes from one place to another. */
    go(from: Place, to: Place) {
      places = places.filter((p) => !samePlace(p, to));
      if (samePlace(from, to)) return;
      places = [...places.filter((p) => !samePlace(p, from)), from].slice(-MOST);
    },
    /** The open tab pressed again: what was opened in it is closed, so it is nothing to come back to. */
    up(to: Place) {
      places = places.filter((p) => !samePlace(p, to));
      while (places.length && places[places.length - 1].tab === to.tab) places.pop();
    },
    /** Takes out the newest place that is not `here` and is still there; null when there is none. */
    back(here: Place, exists: (p: Place) => boolean): Place | null {
      for (;;) {
        const p = places.pop();
        if (!p) return null;
        if (!samePlace(p, here) && exists(p)) return p;
      }
    },
  };
}
