// The songs of a running download, which no list shows before the download has ended (arriving.ts).
// @ts-expect-error vitest is installed in tools/, not in app/: tools/ runs this file.
import { describe, expect, it } from "vitest";
import { createArriving } from "./arriving";
import type { Track } from "./types";

const LIB = "C:/Music";
const song = (rel: string): Track => ({ path: `${LIB}/${rel}`, name: rel, playlist: "", title: rel, artist: "", duration_secs: 1 });
const rels = (list: Track[]) => list.map((t) => t.path.slice(LIB.length + 1));

describe("the songs of a running download", () => {
  const old = song("Downloads/Old.m4a");
  const found = [old, song("downloads/New.m4a"), song("Downloads/Deeper/Other.m4a"), song("Other/New.m4a"), song("New.m4a")];

  it("are left out of a list read meanwhile, and nothing else is", () => {
    const a = createArriving();
    a.begins(LIB, "Downloads", [old]);
    expect(rels(a.without(LIB, found, [old]))).toEqual(["Downloads/Old.m4a", "Downloads/Deeper/Other.m4a", "Other/New.m4a", "New.m4a"]);
    // Another library's list is another list.
    expect(a.without("C:/Elsewhere", found, [])).toBe(found);
    a.over();
    expect(a.without(LIB, found, [old])).toBe(found);
  });

  it("are known by their place, so that a check leaves them out", () => {
    const a = createArriving();
    expect(a.has(LIB, "Downloads/New.m4a")).toBe(false);
    a.begins(LIB, "Downloads", [old]);
    expect(["Downloads/New.m4a", "downloads/New.m4a"].map((p) => a.has(LIB, p))).toEqual([true, true]);
    expect(["Downloads/Old.m4a", "Downloads/Deeper/New.m4a", "Other/New.m4a", "New.m4a"].filter((p) => a.has(LIB, p))).toEqual([]);
    expect(a.has("C:/Elsewhere", "Downloads/New.m4a")).toBe(false);
    a.over();
    expect(a.has(LIB, "Downloads/New.m4a")).toBe(false);
  });

  it("a song that was there, or that the list shows by now, stays", () => {
    const a = createArriving();
    // Deleted during the download and put back, and moved into the folder by the user.
    const moved = song("Downloads/Moved here.m4a");
    a.begins(LIB, "Downloads", [old]);
    expect(rels(a.without(LIB, [old, moved], [moved]))).toEqual(["Downloads/Old.m4a", "Downloads/Moved here.m4a"]);
  });
});
