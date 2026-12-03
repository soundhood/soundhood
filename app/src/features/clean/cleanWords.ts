// "Clean up song files" in words: the kinds of extras, the counts of a scan, and the report of a run.
// The shapes are the host's (clean_scan, clean_run: core/CONTRACT.md "Host IPC"). Pure, no React.
import type { BatchReport, Change } from "../../coreIpc";
import { changeOf } from "../../coreIpc";
import type { BatchRow } from "../../design";
import { displayName } from "../../lib/tracks";
import { reasonLines } from "../../lib/undoOutcome";
import { songCount } from "../library/trackInfo";
import { titledName, titledNote, type TitledSong, type TitleProposal } from "./titleWords";

/** What a clean-up can take out of a song file, in the core's order. */
export type CleanKind =
  | "comment"
  | "description"
  | "link"
  | "encoder"
  | "purchase"
  | "video_genre"
  | "keyword_genre"
  | "extra_picture"
  | "text"
  | "other";

export type CleanExample = { path: string; name: string; text: string };
export type KindCount = { kind: CleanKind; files: number; bytes: number; examples: CleanExample[] };
export type NamedCount = { name: string; files: number; path: string };

/** `clean_scan`. */
export type CleanScan = {
  total: number;
  kinds: KindCount[];
  /** How many files hold exactly these kinds. */
  combinations: { kinds: CleanKind[]; files: number }[];
  /** Files that could not be checked or cannot be cleaned, by reason. */
  left: NamedCount[];
  /** Items the app does not know, which stay, by name. */
  kept: NamedCount[];
  /** Songs whose title or artist came from a video, and what they should be (titleWords.ts). */
  titles: TitleProposal[];
  stopped: boolean;
};

/** `clean_run`: the batch's report, what it took out and the titles it put right. */
export type CleanReport = BatchReport & {
  cleaned: { path: string; kinds: CleanKind[] }[];
  titles: TitledSong[];
  bytes: number;
  /** Files that had nothing to remove. */
  nothing: number;
  total: number;
  stopped: boolean;
};

/** The reasons the core gives (core/src/ingest/tagwrite.rs): the song that plays, a copy that failed its check. */
export const PLAYING_NOW = "playing now";
const NOT_CHECKED_OUT = "not changed: the rewritten copy did not check out";

/** Why nothing else may start, as a toast ends ("Not started: ..."): a run, or the undo of one. */
export const CLEANING = "song files are being cleaned up";
export const PUTTING_BACK = "a clean-up is being undone";

/** The change is a clean-up: its label is the core's ("Cleaned <file name>", "... and N more"). */
export const isCleanUp = (label: string): boolean => label.startsWith("Cleaned ");

/** A kind as the list names it, and in the middle of a sentence. */
const WORDS: Record<CleanKind, { title: string; short: string }> = {
  comment: { title: "Comments", short: "comment" },
  description: { title: "Descriptions", short: "description" },
  link: { title: "Web links", short: "web link" },
  encoder: { title: "Name of the program that made the file", short: "program name" },
  purchase: { title: "Copyright and purchase info", short: "copyright" },
  video_genre: { title: "Genre that is only a video category", short: "video category" },
  keyword_genre: { title: "Genre that is a list of keywords", short: "keyword list" },
  extra_picture: { title: "Pictures besides the front cover", short: "extra picture" },
  text: { title: "Keywords, TV and podcast fields", short: "other text" },
  other: { title: "Fields no music app needs", short: "unknown field" },
};

export const kindTitle = (kind: CleanKind): string => WORDS[kind]?.title ?? kind;
const kindShort = (kind: CleanKind): string => WORDS[kind]?.short ?? kind;

/** What no clean-up takes out of a song, in one line. */
export const NEVER_TAKEN =
  "Never taken out: the sound itself, title, artist, album, album artist, date, track and disc number, front cover, real genres, lyrics, chapters, loudness and gapless info, music database ids.";

/** What to know before a run. The phone's sync, which is being rebuilt, carries no cleaned files. */
export function warnings(isMobile: boolean): string[] {
  return [
    ...(isMobile
      ? [
          "The song files are rewritten. Phone sync does not send them: run the clean-up on the PC too.",
          "Keep the app open and the screen on until the report shows.",
        ]
      : [
          "The song files are rewritten. Proton Drive will upload each of them again.",
          "The phone does not fetch cleaned songs. When Proton Drive is done, run the clean-up on the phone too.",
        ]),
    "Make a backup of your music folder first.",
    "Undo puts the files back exactly. A later change to a song, such as new tags, blocks Undo for that song.",
  ];
}

/** "12 files", "1 file". */
export const fileCount = (n: number): string => `${n} ${n === 1 ? "file" : "files"}`;

/** How many files a run would change: those that hold a chosen kind, and the ticked titles of the others. */
export function filesToClean(scan: CleanScan, chosen: ReadonlySet<CleanKind>, ticked: ReadonlySet<string>): number {
  const holds = (kinds: readonly CleanKind[]) => kinds.some((k) => chosen.has(k));
  const files = scan.combinations.filter((c) => holds(c.kinds)).reduce((sum, c) => sum + c.files, 0);
  return files + scan.titles.filter((t) => ticked.has(t.path) && !holds(t.kinds)).length;
}

/** How many files hold any extra at all. */
export const filesWithExtras = (scan: CleanScan): number => scan.combinations.reduce((sum, c) => sum + c.files, 0);

/** What a check found, as the line over the choice. */
export function foundLine(scan: CleanScan): string {
  const files = filesWithExtras(scan);
  const titles = scan.titles.length;
  return [
    `Checked ${songCount(scan.total)}.`,
    scan.kinds.length ? `${fileCount(files)} ${files === 1 ? "holds" : "hold"} extra data.` : "",
    titles ? `${songCount(titles)} ${titles === 1 ? "has" : "have"} a title or artist that came from a video.` : "",
    "Untick what should stay.",
  ]
    .filter(Boolean)
    .join(" ");
}

/** "3 KB", "1.2 MB"; under 1 KB, "less than 1 KB". */
export function sizeWords(bytes: number): string {
  if (bytes < 1024) return "less than 1 KB";
  if (bytes < 1024 * 1024) return `${Math.round(bytes / 1024)} KB`;
  return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
}

/** A kind's help line: how many files, how much, and one example. */
export function kindHelp(k: KindCount): string {
  const example = k.examples.find((e) => e.text) ?? k.examples[0];
  const head = `${fileCount(k.files)}, ${sizeWords(k.bytes)}`;
  if (!example) return head;
  if (k.kind === "keyword_genre") return `${head}. Search words of a video, not genres. A real genre among them goes too. What would go:`;
  return example.text ? `${head}. For example: ${example.text}` : `${head}. For example in ${bareName(example.path)}`;
}

/** The texts of the keyword lists that would go, each with its song: one may hold a real genre too. */
export function keywordTexts(k: KindCount): { song: string; text: string }[] {
  if (k.kind !== "keyword_genre") return [];
  return k.examples.map((e) => ({ song: bareName(e.path), text: e.text }));
}

/** The last part of a library path, without its extension. */
function bareName(path: string): string {
  return displayName(path.slice(path.lastIndexOf("/") + 1));
}

/** "2 files: the tags could not be read" per reason, at most `max` of them. */
export function leftLines(left: readonly NamedCount[], max = 4): string[] {
  const lines = left.slice(0, max).map((l) => `${fileCount(l.files)}: ${l.name}`);
  return left.length > max ? [...lines, `and ${left.length - max} more reasons`] : lines;
}

/** The items the app does not know, as one line; "" when there are none. */
export function keptLine(kept: readonly NamedCount[], max = 5): string {
  if (!kept.length) return "";
  const names = kept.slice(0, max).map((k) => `${k.name} (${fileCount(k.files)})`);
  return `Kept, because the app does not know what they are: ${names.join(", ")}${kept.length > max ? " and others" : ""}.`;
}

/**
 * The second part of a run (the song that was playing, cleaned last) added to the first. Its row in
 * the first part ("playing now") goes; the second says what became of it.
 */
export function joinReports(first: CleanReport, second: CleanReport): CleanReport {
  const redone = new Set([...second.applied.map((a) => a.path_after), ...second.skipped.map((s) => s.path), ...second.failed.map((f) => f.path)]);
  return {
    ...first,
    applied: [...first.applied, ...second.applied],
    skipped: [...first.skipped.filter((s) => !(s.reason === PLAYING_NOW && redone.has(s.path))), ...second.skipped],
    failed: [...first.failed, ...second.failed],
    aborted: first.aborted || second.aborted,
    cleaned: [...first.cleaned, ...second.cleaned],
    titles: [...first.titles, ...second.titles],
    bytes: first.bytes + second.bytes,
    stopped: first.stopped || second.stopped,
  };
}

/** A run as the report shows it; `changes` is what "Undo this batch" takes back. */
export type CleanOutcome = { title: string; rows: BatchRow[]; reasons: string[]; changes: Change[] };

/** The report of a run; `parts` are the host's reports it was made of (one change each, or one for both). */
export function cleanOutcome(report: CleanReport, parts: readonly CleanReport[]): CleanOutcome {
  const tookOut = new Map(report.cleaned.map((c) => [c.path, `Took out: ${c.kinds.map(kindShort).join(", ")}`]));
  const titled = new Set(report.titles.map((t) => t.path));
  // One row per song, the new titles first.
  const rows: BatchRow[] = [
    ...report.titles.map((t) => ({
      key: `done-${t.path}`,
      before: "",
      after: titledName(t),
      status: "done" as const,
      note: [titledNote(t), tookOut.get(t.path)].filter(Boolean).join(". "),
    })),
    ...report.cleaned
      .filter((c) => !titled.has(c.path))
      .map((c) => ({ key: `done-${c.path}`, before: "", after: bareName(c.path), status: "done" as const, note: tookOut.get(c.path) })),
    // A song can be skipped twice: its title for one reason, its extras for another.
    ...report.skipped.map((s, i) => ({ key: `skipped-${i}-${s.path}`, before: bareName(s.path), after: bareName(s.path), status: "skipped" as const, reason: s.reason })),
    ...report.failed.map((f, i) => ({ key: `failed-${i}-${f.path}`, before: bareName(f.path), after: bareName(f.path), status: "failed" as const, reason: f.error })),
  ];
  const n = new Set([...titled, ...tookOut.keys()]).size;
  const reasons: string[] = [];
  if (titled.size) reasons.push(`Put right the title or artist of ${songCount(titled.size)}`);
  if (tookOut.size) reasons.push(`Took out ${sizeWords(report.bytes)}. The files keep their size: the room is left empty.`);
  if (report.nothing) reasons.push(`${songCount(report.nothing)} had nothing to remove`);
  if (report.stopped) reasons.push("Stopped: the songs it did not reach are as they were. Run it again to go on.");
  if (report.aborted) {
    // The core stops for two reasons; the last failed row is what it stopped at.
    const three = report.failed[report.failed.length - 1]?.error === NOT_CHECKED_OUT;
    reasons.push(
      three
        ? "It stopped by itself: three songs in a row did not check out. They are as they were."
        : "It stopped by itself: the record of changes could not be written. The songs it did not reach are as they were.",
    );
  }
  reasons.push(...reasonLines(rows));
  // One change per batch: the song cleaned last went into the batch of the others.
  const byBatch = new Map<string, BatchReport>();
  for (const p of parts) {
    const had = byBatch.get(p.batch);
    byBatch.set(p.batch, { ...p, applied: [...(had?.applied ?? []), ...p.applied] });
  }
  const changes = [...byBatch.values()].map(changeOf).filter((c): c is Change => c !== null);
  const title = n === 0 ? "No song was cleaned" : report.stopped || report.aborted ? `Cleaned ${songCount(n)}, then stopped` : `Cleaned ${songCount(n)}`;
  return { title, rows, reasons, changes };
}
