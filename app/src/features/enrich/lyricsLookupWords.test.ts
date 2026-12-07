// The greyed Lyrics button: what a press says and offers on each state of the settings, what a lookup of one song
// came to, what stands in its way, and what a press says while a lookup goes or the song's lyrics are read.
// @ts-expect-error vitest is installed in tools/, not in app/: tools/ runs this file.
import { describe, expect, test } from "vitest";
import {
  lookedUpNotice,
  lookingText,
  lookupBlocked,
  noLyricsNotice,
  refusedNotice,
  stillReadingText,
  unreadableNotice,
  writeBlocked,
  type Busy,
  type LyricsFound,
} from "./lyricsLookupWords";

const ON = { lookups: true, lrclib: true };
const NONE = "No lyrics for Paper Bloom: there is no lyrics file beside it, and none in its tags.";
const found = (more: Partial<LyricsFound>): LyricsFound => ({ song: null, none: null, stopped: null, has: false, ...more });
const free: Busy = { enriching: false, busy: "", writing: false, downloading: false, checking: false, developer: false };

describe("a press on the greyed button", () => {
  test("says why there are none and offers to look them up", () => {
    expect(noLyricsNotice("Paper Bloom", null, ON, false)).toEqual({ text: NONE, action: "look" });
    expect(noLyricsNotice("Paper Bloom", { has: false, none: null }, ON, false)).toEqual({ text: NONE, action: "look" });
  });

  test("says when a lookup found none already, and still offers to ask again", () => {
    const known = { has: false, none: { code: "not_known", text: "LRCLIB does not know this song." } };
    expect(noLyricsNotice("Paper Bloom", known, ON, false)).toEqual({ text: `${NONE} LRCLIB had none when it was asked.`, action: "look" });
    const noWords = { has: false, none: { code: "wordless", text: "LRCLIB says the song has no words." } };
    expect(noLyricsNotice("Paper Bloom", noWords, ON, false).text).toBe(`${NONE} LRCLIB says the song has no words.`);
  });

  test("with Online lookups or LRCLIB off, its action opens Settings", () => {
    expect(noLyricsNotice("Paper Bloom", null, { lookups: false, lrclib: true }, false)).toEqual({
      text: `${NONE} To look them up, turn on Online lookups.`,
      action: "settings",
    });
    expect(noLyricsNotice("Paper Bloom", null, { lookups: true, lrclib: false }, false)).toEqual({ text: `${NONE} To look them up, turn on LRCLIB.`, action: "settings" });
  });

  test("the test library offers nothing: its songs are made up", () => {
    expect(noLyricsNotice("Paper Bloom", null, ON, true)).toEqual({ text: `${NONE} Nothing is looked up for the made-up songs of the test library.`, action: null });
  });

  test("lyrics that came meanwhile are said to come", () => {
    expect(noLyricsNotice("Paper Bloom", { has: true, none: null }, ON, false).action).toBe(null);
  });

  test("lyrics the host could not read are said so, with nothing to offer", () => {
    expect(unreadableNotice("Paper Bloom")).toEqual({ text: "The lyrics of Paper Bloom could not be read.", action: null });
  });

  test("in the moment after the song changed its lyrics are still being read", () => {
    expect(stillReadingText("Paper Bloom")).toBe("Still checking Paper Bloom for lyrics. Try again in a moment.");
  });

  test("its words have no long dashes", () => {
    const all = [
      noLyricsNotice("A", null, ON, false).text,
      noLyricsNotice("A", null, { lookups: false, lrclib: false }, true).text,
      unreadableNotice("A").text,
      stillReadingText("A"),
      lookingText("A", true),
      lookingText("A", false),
      refusedNotice("A", "the lyrics of a song are being looked up already").text,
    ];
    const long = [0x2013, 0x2014].map((c) => String.fromCharCode(c));
    for (const text of all) for (const dash of long) expect(text).not.toContain(dash);
  });
});

describe("a press while a lookup goes", () => {
  test("for the song being looked up: still looking", () => {
    expect(lookingText("Lunar Comets", true)).toBe("Still looking up the lyrics of Lunar Comets.");
  });

  test("for another song: not looked up, and which song is", () => {
    // Lunar Comets is being looked up; Hollow Garden's Look up lyrics was pressed. Hollow Garden is not named as looked up.
    const text = lookingText("Lunar Comets", false);
    expect(text).toBe("Not looked up: the lyrics of Lunar Comets are being looked up. Try again when that is done.");
    expect(text).not.toContain("Hollow Garden");
  });

  test("the host's own refusal names no song: the page asked about this one, so it is another's", () => {
    expect(refusedNotice("Hollow Garden", "the lyrics of a song are being looked up already")).toEqual({
      text: "Not looked up: the lyrics of another song are being looked up. Try again when that is done.",
      action: null,
    });
  });
});

describe("what a lookup came to", () => {
  test("LRCLIB has none, said plainly; another reason in the core's words", () => {
    expect(lookedUpNotice("Paper Bloom", found({ none: { code: "not_known", text: "LRCLIB does not know this song." } }))).toEqual({
      text: "LRCLIB has no lyrics for Paper Bloom.",
      action: null,
    });
    expect(lookedUpNotice("Paper Bloom", found({ none: { code: "no_match", text: "x" } })).text).toBe("LRCLIB has no lyrics for Paper Bloom.");
    expect(lookedUpNotice("Paper Bloom", found({ none: { code: "no_artist", text: "The song has no artist, so nothing can be looked up." } })).text).toBe(
      "No lyrics found for Paper Bloom. The song has no artist, so nothing can be looked up.",
    );
  });

  test("offline: not looked up, and why", () => {
    expect(lookedUpNotice("Paper Bloom", found({ stopped: { code: "offline", text: "No internet connection." } })).text).toBe(
      "The lyrics of Paper Bloom were not looked up. No internet connection.",
    );
  });

  test("a refusal of the host in plain words, with Settings for a switch that is off", () => {
    expect(refusedNotice("Paper Bloom", "a lookup is running already")).toEqual({
      text: "Not looked up: Enrich songs is looking up songs. Try again when it is done.",
      action: null,
    });
    expect(refusedNotice("Paper Bloom", "Online lookups are off in Settings.")).toEqual({ text: "Not looked up: Online lookups are off.", action: "settings" });
    expect(refusedNotice("Paper Bloom", "LRCLIB is off in Settings.")).toEqual({ text: "Not looked up: LRCLIB is off.", action: "settings" });
    const madeUp = "The songs of the test library are made up, so nothing is looked up for them.";
    expect(refusedNotice("Paper Bloom", madeUp)).toEqual({ text: madeUp, action: null });
    expect(refusedNotice("Paper Bloom", "disk full").text).toBe("The lyrics of Paper Bloom were not looked up: disk full");
  });
});

describe("what stands in the way", () => {
  test("a lookup waits for Enrich songs' own lookup and for a clean-up or an enrichment", () => {
    expect(lookupBlocked(free)).toBe("");
    expect(lookupBlocked({ ...free, enriching: true })).toBe("Enrich songs is looking up songs");
    expect(lookupBlocked({ ...free, busy: "song files are being cleaned up" })).toBe("song files are being cleaned up");
    // Downloads and other writes do not stop the lookup, only the write.
    expect(lookupBlocked({ ...free, downloading: true, writing: true })).toBe("");
  });

  test("the write never goes beside another write, a download, a check or the developer tools", () => {
    expect(writeBlocked(free)).toBe("");
    expect(writeBlocked({ ...free, busy: "songs are being enriched" })).toBe("songs are being enriched");
    expect(writeBlocked({ ...free, writing: true })).toBe("another change is being written");
    expect(writeBlocked({ ...free, downloading: true })).toBe("a download is running");
    expect(writeBlocked({ ...free, checking: true })).toBe("Proton Drive is being checked");
    expect(writeBlocked({ ...free, developer: true })).toBe("the developer tools are busy");
    // The library's own lookup only reads: the write may go.
    expect(writeBlocked({ ...free, enriching: true })).toBe("");
  });
});
