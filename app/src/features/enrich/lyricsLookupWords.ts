// The Lyrics button of a song without lyrics, in words: what a press says and offers, what the lookup of that one
// song came to, why it may not start or write now, and what a press says while a lookup goes or the song's own lyrics
// are being read or could not be read. The shapes are the host's (enrich_lyrics_known, enrich_lyrics:
// core/CONTRACT.md "Host IPC"). Pure, no React.
import type { FoundSong } from "./enrichWords";

/** A reason or a stop, in the core's words: `code` (snake case) and one plain sentence. */
export type Said = { code: string; text: string };

/** `enrich_lyrics_known`: the song has lyrics after all, or what an earlier lookup found (none, and why). */
export type LyricsKnown = { has: boolean; none: Said | null };

/** `enrich_lyrics`: one of the four is set. */
export type LyricsFound = { song: FoundSong | null; none: Said | null; stopped: Said | null; has: boolean };

/** The toast's one action: look the song up, or open Settings at Online lookups. */
export type LyricsAction = "look" | "settings" | null;
export type LyricsNotice = { text: string; action: LyricsAction };

/** The switches as the page knows them (the host reads its own before it asks anyone). */
export type LookupSwitches = { lookups: boolean; lrclib: boolean };

/** The action that looks the song up. */
export const LOOK_UP = "Look up lyrics";
/** Why nothing else may write while the found lyrics are written ("Not changed: ..."). */
export const ADDING_LYRICS = "lyrics are being added to a song";

/** The host's refusals, in its own words (enrich/mod.rs, enrich/one.rs, enrich/switches.rs). */
const RUNNING = "a lookup is running already";
const LOOKING = "the lyrics of a song are being looked up already";
const LOOKUPS_OFF = "Online lookups are off in Settings.";
const LRCLIB_OFF = "LRCLIB is off in Settings.";

/** LRCLIB has nothing for the song: it does not know it, or not by this artist in this length. */
const HAS_NONE = new Set(["not_known", "no_match"]);

/** What a press on the greyed Lyrics button says, and its action. */
export function noLyricsNotice(title: string, known: LyricsKnown | null, on: LookupSwitches, testLibrary: boolean): LyricsNotice {
  if (known?.has) return { text: `${title} has lyrics now.`, action: null };
  let text = `No lyrics for ${title}: there is no lyrics file beside it, and none in its tags.`;
  const earlier = known?.none;
  if (earlier) text += HAS_NONE.has(earlier.code) ? " LRCLIB had none when it was asked." : ` ${earlier.text}`;
  if (testLibrary) return { text: `${text} Nothing is looked up for the made-up songs of the test library.`, action: null };
  if (!on.lookups) return { text: `${text} To look them up, turn on Online lookups.`, action: "settings" };
  if (!on.lrclib) return { text: `${text} To look them up, turn on LRCLIB.`, action: "settings" };
  return { text, action: "look" };
}

/**
 * A press while a lookup goes: Look up lyrics, or the greyed button of the song being looked up. `going`: the title of
 * the song whose lyrics are being looked up; `same`: the press was for that song.
 */
export function lookingText(going: string, same: boolean): string {
  if (same) return `Still looking up the lyrics of ${going}.`;
  return `Not looked up: the lyrics of ${going} are being looked up. Try again when that is done.`;
}

/** A press in the moment after the song changed, while its own lyrics are still being read. */
export function stillReadingText(title: string): string {
  return `Still checking ${title} for lyrics. Try again in a moment.`;
}

/** A press for a song whose lyrics the host could not read (it says why in the log): nothing to offer. */
export function unreadableNotice(title: string): LyricsNotice {
  return { text: `The lyrics of ${title} could not be read.`, action: null };
}

/** What a lookup that found nothing to write came to. */
export function lookedUpNotice(title: string, r: LyricsFound): LyricsNotice {
  if (r.has) return { text: `${title} has lyrics now.`, action: null };
  if (r.stopped) return { text: `The lyrics of ${title} were not looked up. ${r.stopped.text}`, action: null };
  if (r.none && !HAS_NONE.has(r.none.code)) return { text: `No lyrics found for ${title}. ${r.none.text}`, action: null };
  return { text: `LRCLIB has no lyrics for ${title}.`, action: null };
}

/** A lookup the host refused: why, in plain words, with Settings when a switch is off. */
export function refusedNotice(title: string, reason: string): LyricsNotice {
  switch (reason) {
    case RUNNING:
      return { text: "Not looked up: Enrich songs is looking up songs. Try again when it is done.", action: null };
    case LOOKING:
      // Not this song's, as far as the page knows (it says so before it asks): another one's.
      return { text: "Not looked up: the lyrics of another song are being looked up. Try again when that is done.", action: null };
    case LOOKUPS_OFF:
      return { text: "Not looked up: Online lookups are off.", action: "settings" };
    case LRCLIB_OFF:
      return { text: "Not looked up: LRCLIB is off.", action: "settings" };
    default:
      return { text: reason.startsWith("The songs of the test library") ? reason : `The lyrics of ${title} were not looked up: ${reason}`, action: null };
  }
}

/** What may stand in the way. `busy`: App's busyRef (a clean-up, an enrichment, a large undo), "" when free. */
export type Busy = {
  /** A lookup over the library (Enrich songs) runs. */
  enriching: boolean;
  busy: string;
  /** A tag edit, a move, a delete or an undo goes. */
  writing: boolean;
  downloading: boolean;
  checking: boolean;
  /** The test library is being switched, the index rebuilt or the self-test run. */
  developer: boolean;
};

/** Why the lookup may not start now; "" when it may. */
export function lookupBlocked(b: Busy): string {
  if (b.enriching) return "Enrich songs is looking up songs";
  return b.busy;
}

/** Why the lyrics found may not be written now; "" when they may. */
export function writeBlocked(b: Busy): string {
  if (b.busy) return b.busy;
  if (b.writing) return "another change is being written";
  if (b.downloading) return "a download is running";
  if (b.checking) return "Proton Drive is being checked";
  if (b.developer) return "the developer tools are busy";
  return "";
}
