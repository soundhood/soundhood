// What the tries of a refused link have brought: what the next one leaves alone, and what the playlists get.
// @ts-expect-error vitest is installed in tools/, not in app/: tools/ runs this file.
import { describe, expect, it } from "vitest";
import { createBrought, type Place } from "./broughtSoFar";

const LIST: Place = { url: "https://www.youtube.com/playlist?list=PLx", lib: "C:/Music", target: "Late" };

describe("createBrought", () => {
  it("knows nothing of a link before a try of it was refused", () => {
    const b = createBrought();
    expect(b.of(LIST)).toBeNull();
    expect(b.filing(LIST, ["Focus"], ["1.m4a"])).toEqual([{ name: "Focus", paths: ["1.m4a"] }]);
  });

  it("keeps what each try brought until the link is done or asked for anew", () => {
    const b = createBrought();
    b.add(LIST, { done: ["youtube 1"], files: ["1.m4a"], playlists: ["Focus"] });
    b.add(LIST, { done: ["youtube 1", "youtube 2"], files: ["2.m4a"], playlists: ["Focus"] });
    expect(b.of(LIST)).toMatchObject({ done: ["youtube 1", "youtube 2"], files: ["1.m4a", "2.m4a"], playlists: ["Focus"] });
    // A try that says nothing of its record loses nothing.
    b.add(LIST, { done: [], files: [], playlists: [] });
    expect(b.of(LIST)).toMatchObject({ done: ["youtube 1", "youtube 2"], playlists: ["Focus"] });
    b.forget(LIST.url);
    expect(b.of(LIST)).toBeNull();
  });

  it("is of one link in one folder: another folder, or another music folder, starts from the beginning", () => {
    const b = createBrought();
    b.add(LIST, { done: ["youtube 1"], files: ["1.m4a"], playlists: [] });
    expect(b.of({ ...LIST, target: "late" })).not.toBeNull();
    for (const other of [{ target: "Live Sets" }, { lib: "D:/Music" }, { url: "https://youtu.be/x" }]) expect(b.of({ ...LIST, ...other })).toBeNull();
  });

  it("a song is added to a playlist once, and a playlist chosen later gets the earlier songs too", () => {
    const b = createBrought();
    b.add(LIST, { done: ["youtube 1"], files: ["1.m4a"], playlists: ["Focus"] });
    expect(b.filing(LIST, ["Focus", "Late Night"], ["2.m4a"])).toEqual([
      { name: "Focus", paths: ["2.m4a"] },
      { name: "Late Night", paths: ["1.m4a", "2.m4a"] },
    ]);
  });

  it("a playlist that could not be written, or was left out for a while, gets all of them later", () => {
    const b = createBrought();
    b.add(LIST, { done: ["youtube 1"], files: ["1.m4a"], playlists: [] });
    expect(b.filing(LIST, ["Focus"], ["2.m4a"])).toEqual([{ name: "Focus", paths: ["1.m4a", "2.m4a"] }]);
    b.add(LIST, { done: ["youtube 1", "youtube 2"], files: ["2.m4a"], playlists: ["Late Night"] });
    expect(b.filing(LIST, ["Focus"], [])).toEqual([{ name: "Focus", paths: ["1.m4a", "2.m4a"] }]);
  });
});
