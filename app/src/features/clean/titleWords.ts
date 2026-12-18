// "Titles and artists" of a clean-up in words: the songs whose title or artist came from a video, what they should
// be, and what a run made of them. The shapes are the host's (core/CONTRACT.md "Host IPC"). Pure, no React.
import { songCount } from "../library/trackInfo";
import type { CleanKind } from "./cleanWords";

/** What a song's title and artist are and should be; one of the two can be as it was. */
export type TitleProposal = {
  path: string;
  old_title: string;
  old_artist: string;
  title: string;
  artist: string;
  /** False: the user should look at it first. */
  certain: boolean;
  /** Why, in plain words. */
  reason: string;
  /** The extras the song holds too. */
  kinds: CleanKind[];
};

/** A song whose title or artist was changed. */
export type TitledSong = Pick<TitleProposal, "path" | "old_title" | "old_artist" | "title" | "artist">;

/** A group of proposals in the list. */
export type TitleGroup = { id: "sure" | "check"; title: string; help: string; songs: TitleProposal[] };

/** The sure ones first, those to look at after them; a group with nothing in it is left out. */
export function titleGroups(titles: readonly TitleProposal[]): TitleGroup[] {
  const groups: TitleGroup[] = [
    { id: "sure", title: "Sure", help: "Untick what should stay as it is.", songs: titles.filter((t) => t.certain) },
    { id: "check", title: "Please check", help: "These can be right as they are. Tick what should change.", songs: titles.filter((t) => !t.certain) },
  ];
  return groups.filter((g) => g.songs.length > 0);
}

/** What is ticked to begin with. */
export const sureTitles = (titles: readonly TitleProposal[]): Set<string> => new Set(titles.filter((t) => t.certain).map((t) => t.path));

/** Ticks as the user left them in a list of proposals. */
export type TitleTicks = { titles: readonly TitleProposal[]; ticked: ReadonlySet<string> };

/** What is ticked after a new check: a proposal that was in the list `before` as the user left it, a new one as to begin with. */
export function ticksAfter(titles: readonly TitleProposal[], before: TitleTicks | null): Set<string> {
  const sure = sureTitles(titles);
  const old = new Map(before?.titles.map((t) => [t.path, t]));
  const same = (t: TitleProposal) => old.get(t.path)?.title === t.title && old.get(t.path)?.artist === t.artist;
  return new Set(titles.filter((t) => (same(t) ? before?.ticked.has(t.path) : sure.has(t.path))).map((t) => t.path));
}

/** The line under "Titles and artists": "12 songs, 10 ticked. 2 to check." */
export function titlesHelp(titles: readonly TitleProposal[], ticked: ReadonlySet<string>): string {
  const n = titles.filter((t) => ticked.has(t.path)).length;
  const check = titles.filter((t) => !t.certain).length;
  return `${songCount(titles.length)}, ${n} ticked.${check ? ` ${check} to check.` : ""}`;
}

/** A piece of the title as it is now, and whether it goes. */
export type TitlePart = { text: string; gone: boolean };

const isLetter = (ch: string | undefined): boolean => !!ch && /[\p{L}\p{N}]/u.test(ch);

/** A dash, a bar, a quote or a bracket, or the end of the title: where one side of it starts and ends. */
const SIDE_STARTS = /(^|[-\u2010-\u2015\u2212|\uff5c:/\u2022\u00b7"\u201c\u201e\u00ab\u300c\u300e'\u2018)\]])\s*$/;
const SIDE_ENDS = /^\s*($|[-\u2010-\u2015\u2212|\uff5c/\u2022\u00b7"\u201d\u00bb\u300d\u300f'\u2019([])/;

/** The title as it is now in pieces, so that what goes can be seen. Words stay or go whole. */
export function titleParts(old: string, now: string): TitlePart[] {
  if (!old) return [];
  if (old === now || !now) return [{ text: old, gone: false }];
  const places: number[] = [];
  for (let at = old.indexOf(now); at >= 0; at = old.indexOf(now, at + 1)) {
    const end = at + now.length;
    // "Glass" of "Glassmen - Glass" is the second one.
    if ((isLetter(old[at - 1]) && isLetter(now[0])) || (isLetter(old[end]) && isLetter(old[end - 1]))) continue;
    places.push(at);
  }
  // Of "The Glass Comets - Glass Comets" it is the whole side, not the end of the band's name.
  const at = places.find((i) => SIDE_STARTS.test(old.slice(0, i)) && SIDE_ENDS.test(old.slice(i + now.length))) ?? places[0];
  if (at === undefined) return keptWords(old.match(/\s*\S+\s*/g) ?? [old], now.split(/\s+/));
  const parts = [
    { text: old.slice(0, at), gone: true },
    { text: now, gone: false },
    { text: old.slice(at + now.length), gone: true },
  ];
  return parts.filter((p) => p.text);
}

/** The most words, in their order, that both have stay. */
function keptWords(old: readonly string[], now: readonly string[]): TitlePart[] {
  const same = (i: number, j: number) => old[i].trim() === now[j];
  const best = Array.from({ length: old.length + 1 }, () => new Array<number>(now.length + 1).fill(0));
  for (let i = old.length - 1; i >= 0; i--) {
    for (let j = now.length - 1; j >= 0; j--) best[i][j] = same(i, j) ? best[i + 1][j + 1] + 1 : Math.max(best[i + 1][j], best[i][j + 1]);
  }
  const parts: TitlePart[] = [];
  const add = (text: string, gone: boolean) => {
    const last = parts[parts.length - 1];
    if (last?.gone === gone) last.text += text;
    else parts.push({ text, gone });
  };
  for (let i = 0, j = 0; i < old.length; ) {
    if (j < now.length && same(i, j)) {
      add(old[i++], false);
      j++;
    } else if (j < now.length && best[i][j + 1] > best[i + 1][j]) j++;
    else add(old[i++], true);
  }
  return parts;
}

/** A changed song in the report: its title, with the artist when that is new too. */
export const titledName = (t: TitledSong): string => (t.old_artist === t.artist ? t.title : `${t.title} by ${t.artist}`);

/** And what it was, for the second line: "Title was Glass - Salt Harbour". */
export function titledNote(t: TitledSong): string {
  const title = t.old_title === t.title ? "" : `Title was ${t.old_title || "missing"}`;
  const artist = t.old_artist === t.artist ? "" : `${title ? "artist" : "Artist"} was ${t.old_artist || "missing"}`;
  return [title, artist].filter(Boolean).join(", ");
}

/** One log line per changed song: "Title: Glass - Salt Harbour is now Glass". */
export function titledLine(t: TitledSong): string {
  const title = t.old_title === t.title ? "" : `Title: ${t.old_title || "(none)"} is now ${t.title}`;
  const artist = t.old_artist === t.artist ? "" : `${title ? "Artist" : `Artist of ${t.title}`}: ${t.old_artist || "(none)"} is now ${t.artist}`;
  return [title, artist].filter(Boolean).join(". ");
}
