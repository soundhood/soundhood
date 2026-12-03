// What counts as YouTube turning a download away: the page's rule (app/src/refusal.ts) over refusals.json, which the
// core's tests hold its own rule to (core/src/ytdlp/refusal.rs).
import { readFileSync } from "node:fs";
import { describe, expect, test } from "vitest";
import { isYouTubeLink, noInternet, refusedByYouTube } from "../../app/src/refusal.ts";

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

describe("no internet", () => {
  test.each([
    ["the PC", "ERROR: [youtube] x: Unable to download API page: [Errno 11001] getaddrinfo failed (caused by TransportError('[Errno 11001] getaddrinfo failed'))"],
    ["the name is not found", "ERROR: [youtube] x: Unable to download webpage: <urllib3.connection.HTTPSConnection object>: Failed to resolve 'www.youtube.com' ([Errno 11001] getaddrinfo failed)"],
    ["no network", "ERROR: [youtube] x: Unable to download API page: [WinError 10051] A socket operation was attempted to an unreachable network"],
    ["Linux", "ERROR: [youtube] x: Unable to download API page: [Errno -3] Temporary failure in name resolution"],
    ["the phone, through the app's own way out", "\nERROR: [youtube] x: Unable to download API page: ('Unable to connect to proxy', OSError('Tunnel connection failed: 502 Bad Gateway'))"],
  ])("%s", (_name, output) => {
    expect(noInternet(output)).toBe(true);
    expect(refusedByYouTube("https://youtu.be/x", output)).toBe(false);
  });

  test("a refusal, another error, a warning and a title are not", () => {
    for (const output of ["", "ERROR: [youtube] x: Video unavailable", "ERROR: [youtube] x: HTTP Error 429: Too Many Requests", "ERROR: [youtube] x: HTTP Error 502: Bad Gateway", "WARNING: [youtube] getaddrinfo failed", "[download] Destination: No route to host.m4a"]) {
      expect(noInternet(output), output).toBe(false);
    }
  });
});
