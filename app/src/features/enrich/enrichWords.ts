// "Enrich songs" in words: what a lookup would ask, what it found in three groups, and the report of a run.
// The shapes are the host's (enrich_*: core/CONTRACT.md "Host IPC"). Pure, no React.
import type { BatchReport, Change, ChangeSummary } from "../../coreIpc";
import { changeOf } from "../../coreIpc";
import type { BatchRow } from "../../design";
import { displayName } from "../../lib/tracks";
import { reasonLines } from "../../lib/undoOutcome";
import { PLAYING_NOW } from "../clean/cleanWords";
import { titledLine } from "../clean/titleWords";
import { songCount } from "../library/trackInfo";

/** What leaves the device, and when: said wherever the switch is. */
export const WHAT_IS_SENT =
  "Sends a song's title, artist, album and length to musicbrainz.org and lrclib.net, which also see your internet address. Nothing is sent while this is off.";

/** The setting of new downloads, as Settings and the download sheet say what it does. */
export const CLEAN_NEW = "After a download, looks the song up, puts a wrong title and artist right, and adds the year, album, genre and lyrics, when the answer is certain. A message says what, with Undo.";
const CLEAN_NEW_SHORT = "Puts a wrong title and artist right and adds year, album, genre and lyrics, when the answer is certain.";

/** Under the switch of the download sheet: what it does, and what turning it on turns on and sends. On, what it cannot do. */
export function cleanNewHelp(on: Lookups): string {
  if (on.on && on.musicbrainz) return `${CLEAN_NEW_SHORT} For every download; also in Settings.`;
  if (on.on && on.new_downloads) return on.lrclib ? "MusicBrainz is off in Settings, so only lyrics are looked up. Titles and artists are not checked." : "MusicBrainz and LRCLIB are off in Settings, so nothing is looked up.";
  if (on.on) return `${CLEAN_NEW_SHORT} Turning it on turns MusicBrainz on.`;
  const to = on.lrclib ? "musicbrainz.org and lrclib.net, which also see" : "musicbrainz.org, which also sees";
  return `${CLEAN_NEW_SHORT} This turns Online lookups on: title, artist, album and length go to ${to} your internet address.`;
}

/** Why nothing else may start, as a toast ends ("Not started: ..."). */
export const ENRICHING = "songs are being enriched";
export const ENRICHING_NEW = "new songs are being enriched";
export const TAKING_BACK = "an enrichment is being undone";

/** The change is an enrichment: its label is the core's ("Enriched <file name>", "... and N more"). */
export const isEnrichment = (label: string): boolean => label.startsWith("Enriched ");

/** The core's reason for a file that may still be arriving: worth another try in a moment. */
const JUST_CHANGED = "changed a few seconds ago, not changed; try again in a moment";

/** The switches, as the host reads them. */
export type Lookups = { on: boolean; musicbrainz: boolean; lrclib: boolean; new_downloads: boolean };

/** `enrich:progress`; `asking` is false while the files are read first. */
export type LookupProgress = Counts & { asking: boolean; done: number; total: number };

/** How many songs with another title and artist (`names`), years, albums, genres and lyrics. */
export type Counts = { names: number; years: number; albums: number; genres: number; lyrics: number };

/** `upload`: the date of a download is the day it was put online. */
export type YearWas = "missing" | "not_real" | "unclear" | "upload" | "differs";
/** What the song has in place of a genre: nothing, a word that is none ("Music"), a list of keywords, a text nobody knows. */
export type GenreWas = "missing" | "placeholder" | "keywords" | "unclear";
export type FoundSong = {
  /** The library path; what `enrich_apply` is told. */
  path: string;
  /** As the song has them now. */
  title: string;
  artist: string;
  /** What they should be: both, also when only one is new. */
  names: { title: string; artist: string; sure: boolean; why: string } | null;
  year: { year: number; was: YearWas; had: string; sure: boolean; why: string } | null;
  album: { album: string; sure: boolean; why: string } | null;
  genre: { genre: string; was: GenreWas; had: string; sure: boolean; why: string } | null;
  lyrics: { timed: boolean; sure: boolean; why: string } | null;
};

export type NamedCount = { name: string; files: number; path: string };

/** The results of a lookup. */
export type Found = {
  songs: FoundSong[];
  stopped: { code: string; text: string } | null;
  notes: string[];
  total: number;
  complete: number;
  not_reached: number;
  left: NamedCount[];
  /** Read again after a restart. */
  restored: boolean;
  names: boolean;
  years: boolean;
  albums: boolean;
  genres: boolean;
  lyrics: boolean;
  recheck: boolean;
};

/**
 * How many songs lack exactly these things; `names`: their artist may be wrong. `kept_*`: the answer of an earlier lookup is kept, so it is not asked
 * for again (`kept_search`: the search for the song). Songs with the same `place` share the question for their album.
 */
export type Lacking = {
  names: boolean;
  year: boolean;
  album: boolean;
  genre: boolean;
  lyrics: boolean;
  kept_names: boolean;
  kept_year: boolean;
  kept_genre: boolean;
  kept_lyrics: boolean;
  kept_search: boolean;
  place: number | null;
  songs: number;
};

/** `enrich_look`. `genre_texts_held`: songs without a genre that have a text Undo could not put back exactly, so it stays. */
export type EnrichLook = { total: number; lacking: Lacking[]; genre_texts_held: number; left: NamedCount[]; found: Found | null; stopped: boolean };

/** `enrich_state`. */
export type EnrichState = {
  switches: Lookups;
  testLibrary: boolean;
  running: LookupProgress | null;
  found: Found | null;
  last: ChangeSummary | null;
};

/** `enrich:ended`. */
export type EndedNote = Counts & { dir: string; stopped: { code: string; text: string } | null; error: string | null };

/** What to look up. */
export type Choice = { names: boolean; years: boolean; albums: boolean; genres: boolean; lyrics: boolean; recheck: boolean };

export type Enriched = { path: string; names: { title: string; artist: string } | null; year: number | null; album: string | null; genre: string | null; lyrics: string | null };

/** `enrich_apply`: the batch's report, what each song got, and what is left of the results. */
export type EnrichReport = BatchReport & { enriched: Enriched[]; total: number; stopped: boolean; found: Found | null };

/** What the user ticked for one song. */
export type Pick = { path: string; names: boolean; year: boolean; album: boolean; genre: boolean; lyrics: boolean };

const sum = (list: readonly Lacking[], which: (l: Lacking) => boolean) => list.filter(which).reduce((n, l) => n + l.songs, 0);

/** How many songs may have a wrong artist, and lack a year, an album, a genre, lyrics. */
export function lackCounts(list: readonly Lacking[]): Counts {
  return {
    names: sum(list, (l) => l.names),
    years: sum(list, (l) => l.year),
    albums: sum(list, (l) => l.album),
    genres: sum(list, (l) => l.genre),
    lyrics: sum(list, (l) => l.lyrics),
  };
}

/** What a lookup takes: the songs it is about, the questions to MusicBrainz, the songs LRCLIB is asked about. */
export type Asking = { songs: number; musicbrainz: number; lrclib: number };

/** A song whose artist may be wrong is searched for as it is, as its title says, and its artist's own: so often mostly, five times at most. */
const NAME_SEARCHES = 3;

/**
 * Counted from what is missing and not kept, with only the services that are on: a search for each song (mostly
 * NAME_SEARCHES for one whose artist may be wrong, which find the rest too), one question for each album.
 */
export function asking(list: readonly Lacking[], choice: Choice, on: Lookups): Asking {
  const names = (l: Lacking) => on.musicbrainz && choice.names && l.names;
  const year = (l: Lacking) => on.musicbrainz && ((choice.years && (l.year || choice.recheck)) || (choice.albums && l.album));
  const genre = (l: Lacking) => on.musicbrainz && choice.genres && l.genre;
  const lyrics = (l: Lacking) => on.lrclib && choice.lyrics && l.lyrics;
  const askNames = (l: Lacking) => names(l) && !l.kept_names;
  const askYear = (l: Lacking) => year(l) && !l.kept_year;
  const askGenre = (l: Lacking) => genre(l) && !l.kept_genre;
  const albums = new Set(list.filter((l) => askYear(l) || askGenre(l)).map((l) => l.place));
  albums.delete(null);
  return {
    songs: sum(list, (l) => names(l) || year(l) || genre(l) || lyrics(l)),
    musicbrainz: NAME_SEARCHES * sum(list, askNames) + sum(list, (l) => (askYear(l) || askGenre(l)) && !askNames(l) && !l.kept_search) + albums.size,
    lrclib: sum(list, (l) => lyrics(l) && !l.kept_lyrics),
  };
}

/**
 * MusicBrainz takes one question a second and about half a second to answer, and is too busy for one in four, which
 * is asked again: 2.2 seconds for each answer (measured over 220 questions). LRCLIB takes 1 to 2 for a song.
 */
const SECONDS = { musicbrainz: 2.2, lrclib: 1.5 };

/** "About 40 minutes". */
export function estimate(ask: Asking): string {
  const seconds = ask.musicbrainz * SECONDS.musicbrainz + ask.lrclib * SECONDS.lrclib;
  const minutes = Math.round(seconds / 60);
  if (minutes < 1) return "Less than a minute";
  const unit = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : "s"}`;
  if (minutes < 90) return `About ${unit(minutes, "minute")}`;
  return `About ${unit(Math.round(minutes / 60), "hour")}`;
}

/** "2 artists, 12 years, 3 albums, 9 genres and lyrics for 20 songs"; "" when there is none of them. */
export function countsLine(n: Counts): string {
  const parts = [
    n.names ? `${n.names} ${n.names === 1 ? "artist" : "artists"}` : "",
    n.years ? `${n.years} ${n.years === 1 ? "year" : "years"}` : "",
    n.albums ? `${n.albums} ${n.albums === 1 ? "album" : "albums"}` : "",
    n.genres ? `${n.genres} ${n.genres === 1 ? "genre" : "genres"}` : "",
    n.lyrics ? `lyrics for ${songCount(n.lyrics)}` : "",
  ].filter(Boolean);
  return parts.length < 2 ? (parts[0] ?? "") : `${parts.slice(0, -1).join(", ")} and ${parts[parts.length - 1]}`;
}

/** The notice when a lookup over the library ended. */
export function endedText(note: EndedNote): string {
  if (note.error) return `The lookup could not be done: ${note.error}`;
  const found = countsLine(note);
  const what = found ? `found ${found}` : "found nothing new";
  if (note.stopped?.code === "cancelled") return `Lookup stopped: ${what}`;
  if (note.stopped) return `Lookup ended early: ${what}. ${note.stopped.text}`;
  return `Lookup done: ${what}`;
}

export type GroupId = "sure" | "check" | "differs";
/** What of a song a row or a pick is about. */
type Parts = { names: boolean; year: boolean; album: boolean; genre: boolean; lyrics: boolean };
export const NO_PARTS: Parts = { names: false, year: false, album: false, genre: false, lyrics: false };
/** One row of the results: one song in one group, and what would change. */
export type FoundRow = { key: string; group: GroupId; path: string; song: string; changes: string[]; why: string } & Parts;
export type FoundGroup = { id: GroupId; title: string; help: string; rows: FoundRow[] };

const GROUPS: Record<GroupId, { title: string; help: string }> = {
  sure: { title: "Sure", help: "Everything agrees. Ticked already." },
  check: { title: "Please check", help: "Probably right, with a detail to look at. Tick what is." },
  differs: { title: "Different from yours", help: "Your song has another year. Tick the ones to replace." },
};

/** A song as a row names it: its tags, else its file's name. */
export function songName(s: { path: string; title: string; artist: string }): string {
  if (s.title) return s.artist ? `${s.title} - ${s.artist}` : s.title;
  return displayName(s.path.slice(s.path.lastIndexOf("/") + 1));
}

/** `"Glass" by Salt Harbour`. */
const byline = (n: { title: string; artist: string }): string => `"${n.title}" by ${n.artist}`;

function yearLine(y: NonNullable<FoundSong["year"]>): string {
  if (y.was === "differs") return `Year: yours ${y.had}, found ${y.year}`;
  if (y.was === "not_real") return `Year ${y.year} in place of ${y.had}, which cannot be right`;
  if (y.was === "unclear") return `Year ${y.year} in place of "${y.had}"`;
  if (y.was === "upload") return `Year ${y.year} in place of ${y.had.slice(0, 4)}, the year it was put online`;
  return `Year ${y.year}`;
}

/** Shown of a list of keywords: all of any real one (a video has 500 letters of them), cut only for what is none. */
const KEYWORDS_SHOWN = 1000;

function genreLine(g: NonNullable<FoundSong["genre"]>): string {
  if (g.was === "placeholder") return `Genre ${g.genre} in place of ${g.had}`;
  if (g.was === "unclear") return `Genre ${g.genre} in place of "${g.had}"`;
  if (g.was === "keywords") {
    const letters = [...g.had];
    const shown = letters.length > KEYWORDS_SHOWN ? `${letters.slice(0, KEYWORDS_SHOWN).join("").replace(/[,;][^,;]*$/, ",")} ...` : g.had;
    return `Genre ${g.genre} in place of a list of keywords: ${shown}`;
  }
  return `Genre ${g.genre}`;
}

/** The results in the three groups, empty ones left out. */
export function groupsOf(found: Found): FoundGroup[] {
  const rows: Record<GroupId, FoundRow[]> = { sure: [], check: [], differs: [] };
  for (const s of found.songs) {
    const of = (group: GroupId): FoundRow => {
      const list = rows[group];
      const last = list[list.length - 1];
      if (last?.path === s.path) return last;
      const row: FoundRow = { key: `${group}:${s.path}`, group, path: s.path, song: songName(s), changes: [], why: "", ...NO_PARTS };
      list.push(row);
      return row;
    };
    const add = (group: GroupId, part: keyof Parts, change: string, why: string) => {
      const row = of(group);
      row[part] = true;
      row.changes.push(change);
      if (why && !row.why.includes(why)) row.why = row.why ? `${row.why} ${why}` : why;
    };
    const group = (sure: boolean): GroupId => (sure ? "sure" : "check");
    if (s.names) add(group(s.names.sure), "names", `Title and artist: ${byline(s.names)}`, s.names.why);
    if (s.year) {
      const at = s.year.was === "differs" ? "differs" : s.year.was === "unclear" || s.year.was === "upload" ? "check" : group(s.year.sure);
      add(at, "year", yearLine(s.year), s.year.why);
    }
    if (s.album) add(group(s.album.sure), "album", `Album: ${s.album.album}`, s.album.why);
    if (s.genre) add(group(s.genre.sure), "genre", genreLine(s.genre), s.genre.why);
    if (s.lyrics) add(group(s.lyrics.sure), "lyrics", s.lyrics.timed ? "Lyrics that follow the song" : "Lyrics without times", s.lyrics.why);
  }
  return (["sure", "check", "differs"] as const).filter((id) => rows[id].length).map((id) => ({ id, ...GROUPS[id], rows: rows[id] }));
}

/** The rows ticked to begin with. */
export const tickedAtFirst = (groups: readonly FoundGroup[]): Set<string> => new Set(groups.filter((g) => g.id === "sure").flatMap((g) => g.rows.map((r) => r.key)));

/** What the ticks ask for, one entry per song. */
export function picksOf(groups: readonly FoundGroup[], ticked: ReadonlySet<string>): Pick[] {
  const picks = new Map<string, Pick>();
  for (const row of groups.flatMap((g) => g.rows)) {
    if (!ticked.has(row.key)) continue;
    const p = picks.get(row.path) ?? { path: row.path, ...NO_PARTS };
    picks.set(row.path, {
      path: row.path,
      names: p.names || row.names,
      year: p.year || row.year,
      album: p.album || row.album,
      genre: p.genre || row.genre,
      lyrics: p.lyrics || row.lyrics,
    });
  }
  return [...picks.values()];
}

/** What to know about a lookup beside what it found. */
export function resultNotes(found: Found): string[] {
  const out: string[] = [];
  if (found.restored) out.push("From the lookup before the app was closed.");
  if (found.stopped) out.push(found.stopped.text);
  out.push(...found.notes);
  if (found.not_reached) out.push(`${songCount(found.not_reached)} not looked up yet. You can go on at any time: what is known is not asked again.`);
  for (const l of found.left) out.push(`${l.files} ${l.files === 1 ? "file" : "files"} not looked at: ${l.name}`);
  return out;
}

/** The playing song's row in a first report, left for last. */
export const leftPlaying = (r: EnrichReport): string[] => r.skipped.filter((s) => s.reason === PLAYING_NOW).map((s) => s.path);
/** The songs that may work in a moment. */
export const leftArriving = (r: EnrichReport): string[] => r.skipped.filter((s) => s.reason === JUST_CHANGED).map((s) => s.path);

/** The songs a stopped run did not get to. */
export function notReached(r: EnrichReport, picks: readonly Pick[]): string[] {
  const dealt = new Set([...r.enriched, ...r.skipped, ...r.failed].map((x) => x.path));
  return picks.map((p) => p.path).filter((p) => !dealt.has(p));
}

/** A second part of a run (the song that was playing, written last) added to the first. */
export function joinEnrich(first: EnrichReport, second: EnrichReport): EnrichReport {
  const redone = new Set([...second.applied.map((a) => a.path_after), ...second.skipped.map((s) => s.path), ...second.failed.map((f) => f.path)]);
  const enriched = first.enriched.map((e) => {
    const more = second.enriched.find((x) => x.path === e.path);
    if (!more) return e;
    return {
      path: e.path,
      names: more.names ?? e.names,
      year: more.year ?? e.year,
      album: more.album ?? e.album,
      genre: more.genre ?? e.genre,
      lyrics: more.lyrics ?? e.lyrics,
    };
  });
  const known = new Set(enriched.map((e) => e.path));
  return {
    ...first,
    // A first part that wrote nothing has no change to go on with.
    batch: first.applied.length ? first.batch : second.batch,
    applied: [...first.applied, ...second.applied.filter((a) => !first.applied.some((b) => b.path_after === a.path_after))],
    skipped: [...first.skipped.filter((s) => !(s.reason === PLAYING_NOW && redone.has(s.path))), ...second.skipped],
    failed: [...first.failed, ...second.failed],
    aborted: first.aborted || second.aborted,
    enriched: [...enriched, ...second.enriched.filter((e) => !known.has(e.path))],
    stopped: first.stopped || second.stopped,
    found: second.found,
  };
}

const bareName = (path: string): string => displayName(path.slice(path.lastIndexOf("/") + 1));

/** "year 1998, album An Album, genre Rock, lyrics": what was added, without the title and artist. */
export function gotWords(e: Enriched): string {
  return [e.year !== null ? `year ${e.year}` : "", e.album !== null ? `album ${e.album}` : "", e.genre !== null ? `genre ${e.genre}` : "", e.lyrics !== null ? "lyrics" : ""].filter(Boolean).join(", ");
}

/** `Corrected to "Glass" by Salt Harbour, added year 1998`; "" when its title and artist stayed. */
function correctedWords(e: Enriched): string {
  const got = gotWords(e);
  return e.names ? `Corrected to ${byline(e.names)}${got ? `, added ${got}` : ""}` : "";
}

/** The log's lines about titles and artists that were corrected; `songs`: as they were, by path. */
export function correctedLines(list: readonly Enriched[], songs: ReadonlyMap<string, FoundSong>): string[] {
  return list.flatMap((e) => {
    const was = songs.get(e.path);
    return e.names ? [`[titles] ${titledLine({ path: e.path, old_title: was?.title ?? "", old_artist: was?.artist ?? "", ...e.names })}`] : [];
  });
}

/** The songs whose title and artist were written: the lists take them over. */
export const renamed = (list: readonly Enriched[]): string[] => list.filter((e) => e.names).map((e) => e.path);

const gotCounts = (list: readonly Enriched[]): Counts => ({
  names: list.filter((e) => e.names).length,
  years: list.filter((e) => e.year !== null).length,
  albums: list.filter((e) => e.album !== null).length,
  genres: list.filter((e) => e.genre !== null).length,
  lyrics: list.filter((e) => e.lyrics !== null).length,
});

/** "Corrected 2 artists" and "Added 12 years and 3 albums", each when there is something. */
function gotLines(list: readonly Enriched[]): string[] {
  const { names, ...added } = gotCounts(list);
  const corrected = countsLine({ names, years: 0, albums: 0, genres: 0, lyrics: 0 });
  const rest = countsLine({ names: 0, ...added });
  return [corrected && `Corrected ${corrected}`, rest && `Added ${rest}`].filter(Boolean);
}

/** The same in one line for a message: "corrected 2 artists, added 12 years". */
const gotLine = (list: readonly Enriched[]): string =>
  list.some((e) => e.names) ? gotLines(list).map((l) => l[0].toLowerCase() + l.slice(1)).join(", ") : countsLine(gotCounts(list));

/** A run as the report shows it; `changes` is what "Undo this batch" takes back. */
export type EnrichOutcome = { title: string; rows: BatchRow[]; reasons: string[]; changes: Change[] };

export function enrichOutcome(report: EnrichReport): EnrichOutcome {
  const rows: BatchRow[] = [
    ...report.enriched.map((e) => ({ key: `done-${e.path}`, before: "", after: bareName(e.path), status: "done" as const, note: correctedWords(e) || `Added: ${gotWords(e)}` })),
    ...report.skipped.map((s, i) => ({ key: `skipped-${i}-${s.path}`, before: bareName(s.path), after: bareName(s.path), status: "skipped" as const, reason: s.reason })),
    ...report.failed.map((f, i) => ({ key: `failed-${i}-${f.path}`, before: bareName(f.path), after: bareName(f.path), status: "failed" as const, reason: f.error })),
  ];
  const n = report.enriched.length;
  const reasons: string[] = [];
  if (n) reasons.push(...gotLines(report.enriched));
  if (report.stopped) reasons.push("Stopped: the songs it did not reach are as they were. Their results are still there.");
  if (report.aborted) reasons.push("It stopped by itself. The songs it did not reach are as they were.");
  reasons.push(...reasonLines(rows));
  const change = changeOf(report);
  const title = n === 0 ? "No song was enriched" : report.stopped || report.aborted ? `Enriched ${songCount(n)}, then stopped` : `Enriched ${songCount(n)}`;
  return { title, rows, reasons, changes: change ? [change] : [] };
}

/**
 * The toast after new downloads got something; `titles`: the songs' titles, by path (a file keeps its video's name).
 * One that was corrected is named as it is now.
 */
export function newSongsText(list: readonly Enriched[], titles: ReadonlyMap<string, string>): string {
  if (list.length === 1 && list[0].names) return correctedWords(list[0]);
  if (list.length === 1) return `Added to ${titles.get(list[0].path) || bareName(list[0].path)}: ${gotWords(list[0])}`;
  return `Enriched ${songCount(list.length)}: ${gotLine(list)}`;
}
