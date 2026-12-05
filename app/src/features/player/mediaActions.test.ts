// A press on Android's media controls reaches the right player action (mediaActions.ts).
// @ts-expect-error vitest is installed in tools/, not in app/: tools/ runs this file.
import { describe, expect, it } from "vitest";
import { runMediaAction, type MediaAsk } from "./mediaActions";

function done(ask: MediaAsk): string[] {
  const did: string[] = [];
  runMediaAction(ask, {
    play: () => did.push("play"),
    pause: () => did.push("pause"),
    next: () => did.push("next"),
    previous: () => did.push("previous"),
    seek: (to) => did.push(`seek ${to}`),
  });
  return did;
}

describe("runMediaAction", () => {
  it("does what each button says, once", () => {
    for (const action of ["play", "pause", "next", "previous"]) expect(done({ action })).toEqual([action]);
  });

  it("seeks to the asked second, the start included", () => {
    expect(done({ action: "seek", position: 42.5 })).toEqual(["seek 42.5"]);
    expect(done({ action: "seek", position: 0 })).toEqual(["seek 0"]);
  });

  it("does nothing for a seek to nowhere or a press it does not know", () => {
    expect(done({ action: "seek" })).toEqual([]);
    expect(done({ action: "seek", position: NaN })).toEqual([]);
    expect(done({ action: "rewind" })).toEqual([]);
  });
});
