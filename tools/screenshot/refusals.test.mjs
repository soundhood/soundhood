// What counts as YouTube turning a download away: the page's rule (app/src/refusal.ts) over refusals.json, which the
// core's tests hold its own rule to (core/src/ytdlp/refusal.rs).
import { readFileSync } from "node:fs";
import { describe, expect, test } from "vitest";
import { isYouTubeLink, refusedByYouTube } from "../../app/src/refusal.ts";

const { cases } = JSON.parse(readFileSync(new URL("./refusals.json", import.meta.url), "utf8"));

describe("what counts as a refusal", () => {
  test("the shared list holds both kinds", () => {
    expect(cases.filter((c) => c.refused).length).toBeGreaterThanOrEqual(18);
    expect(cases.filter((c) => !c.refused).length).toBeGreaterThanOrEqual(25);
  });

  test.each(cases)("$name", ({ link, output, refused }) => {
    expect(refusedByYouTube(link, output)).toBe(refused);
  });

  test("the same links are YouTube's as in the core", () => {
    for (const link of ["https://www.youtube.com/watch?v=x", "HTTPS://M.YouTube.com./watch", ["http://user", "music.youtube.com:443/x"].join("@"), "https://youtu.be/x", "https://www.youtube-nocookie.com/embed/x"]) {
      expect(isYouTubeLink(link), link).toBe(true);
    }
    for (const link of ["", "youtube.com/x", "https://youtube.com.example/x", "https://example/youtube.com", "https://xyoutu.be/x"]) expect(isYouTubeLink(link), link).toBe(false);
  });
});
