// "Check Proton Drive" on the mocked host: proton_check and proton_check_stop. Set and read through
// window.__soundhoodMock.check:
// - `outcome`: what the next check answers (CheckOutcome, app/src/features/sync/checkWords.ts);
// - `hold`: the check goes on until `finish()`, or until it is stopped (it then answers `stopped`);
// - `error`: a reason the host refuses with; `calls`: every proton_check; `stops`: how often it was stopped;
// - `going`: a check goes (true from the start: the one of a page that was loaded again); `stopError`: a reason the
//   host refuses a stop with; `stopLost`: a stop is taken, and does nothing.
// How far it is comes as the host event "proton:check" (window.__soundhoodEmit).

const none = () => ({ count: 0, names: [] });
const group = (count, ...names) => ({ count, names });

/** A check that found everything, with the numbers of a library that has drifted apart. */
export const report = () => ({
  listed: 2400,
  partial: false,
  badLines: 0,
  unusable: none(),
  phoneUnread: 0,
  songs: {
    both: 2319,
    otherSize: group(327, "One - A.m4a", "Two - B.m4a", "Three - C.m4a", "Four - D.m4a", "Five - E.m4a"),
    onlyProton: group(73, "New - F.m4a"),
    onlyPhone: group(12, "Mine - G.m4a"),
  },
  lyrics: { both: 10, otherSize: none(), onlyProton: group(761, "New - F.lrc"), onlyPhone: none() },
  playlists: { both: 7, otherSize: none(), onlyProton: group(1, "Gym.m3u8"), onlyPhone: none() },
  notComparable: 0,
  noSha1: none(),
  noSize: none(),
  emptyProton: none(),
  emptyPhone: group(1, "Empty - H.m4a"),
  twiceProton: none(),
  twicePhone: none(),
  clashes: none(),
  folders: { tested: 3, found: 3, missing: none() },
  hashed: { total: 1992, same: 1990, different: group(2, "Same size - I.m4a", "Same size - J.m4a"), unread: none(), changed: none(), stopped: false },
  listMs: 130_000,
  hashMs: 64_000,
});

export function createCheckMock({ mock }) {
  const check = {
    outcome: { state: "", report: report(), listMs: 130_000, log: ["list: Exited, exit 0, 130 s, 2400 files"] },
    stopped: { state: "cancelled", report: null, listMs: 0, log: ["list: Stopped, exit 143, 3 s, 0 files"] },
    hold: false,
    error: "",
    calls: [],
    stops: 0,
    going: false,
    stopError: "",
    stopLost: false,
    finish: () => void (check.going = false),
  };
  mock.check = check;
  return {
    proton_check(args) {
      check.calls.push(structuredClone(args));
      if (check.error) throw check.error;
      if (check.going) throw "The check before is still ending. Try again in a moment.";
      if (!check.hold) return structuredClone(check.outcome);
      check.going = true;
      return new Promise((resolve) => {
        check.finish = (outcome = check.outcome) => {
          check.going = false;
          resolve(structuredClone(outcome));
        };
      });
    },
    proton_check_stop() {
      if (!check.going) return null;
      check.stops++;
      if (check.stopError) throw check.stopError;
      if (!check.stopLost) check.finish(check.stopped);
      return null;
    },
  };
}
