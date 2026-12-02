// "Check Proton Drive" in words: the states, the progress line, what a result means, and its text for Copy
// result. The numbers come from the host (check.rs in the plugin); nothing here knows an account or a path.

/** How many, and the names of the first few (the host keeps at most five, without their folders). */
export interface Group {
  count: number;
  names: string[];
}

export interface KindCounts {
  both: number;
  otherSize: Group;
  onlyProton: Group;
  onlyPhone: Group;
}

export interface CheckReport {
  listed: number;
  partial: boolean;
  badLines: number;
  unusable: Group;
  phoneUnread: number;
  songs: KindCounts;
  lyrics: KindCounts;
  playlists: KindCounts;
  notComparable: number;
  noSha1: Group;
  noSize: Group;
  emptyProton: Group;
  emptyPhone: Group;
  twiceProton: Group;
  twicePhone: Group;
  clashes: Group;
  folders: { tested: number; found: number; missing: Group };
  hashed: { total: number; same: number; different: Group; unread: Group; changed: Group; stopped: boolean };
  listMs: number;
  hashMs: number;
}

export interface CheckOutcome {
  /** "" when nothing went wrong, else a key of STATES. */
  state: string;
  report: CheckReport | null;
  listMs: number;
  log: string[];
}

export type CheckStage = "list" | "phone" | "folders" | "songs";
export interface CheckProgress {
  stage: CheckStage;
  done: number;
  total: number;
}

export const SYNC_REBUILT = "Sync is being rebuilt. Nothing is copied for now.";
export const CHECK_HELP = "Looks at the list of your files on Proton Drive and compares it with this phone. Nothing is copied or changed.";
/** Why something that would wait for a sync does not start now. */
export const CHECKING = "Proton Drive is being checked";

const STATES: Record<string, string> = {
  login: "Proton Drive needs you to log in again.",
  check: "Proton asks for a check that this app cannot show. Turn off the VPN or hidden IP, then try again.",
  busy: "Proton Drive is busy. Try again later.",
  offline: "No Wi-Fi or no internet.",
  changed: "Proton Drive has changed and this version cannot read it. Your music is safe. Update Soundhood.",
  engine: "This build has no sync engine.",
  notfound: "The Music folder was not found on Proton Drive.",
  silent: "Proton Drive sent nothing for 10 minutes, so the check was stopped.",
  taken: "Proton Drive is in use already. Try again when that has ended.",
  phone: "The music folder on this phone could not be read.",
};

/** A state as a sentence. One this version does not know is taken for a change at Proton. */
export const stateText = (state: string): string => STATES[state] ?? STATES.changed;

/** A list that is not whole says why only where the reason is plain. */
const PLAIN_REASONS = ["login", "check", "busy", "offline", "silent"];

const CAN_SEE = "Soundhood can see your files on Proton Drive.";
const SEES_PART = "Soundhood can see only part of your files on Proton Drive.";
const CANNOT_SEE = "Soundhood cannot see the files your PC put on Proton Drive.";

/** What the result means, in one line. */
export function meaning({ report: r }: CheckOutcome): string {
  if (!r) return CANNOT_SEE;
  const there = r.songs.both + r.songs.onlyProton.count + r.twiceProton.count;
  if (there === 0 || (r.folders.tested > 0 && r.folders.found === 0)) return CANNOT_SEE;
  return r.partial || r.badLines > 0 || r.folders.found < r.folders.tested ? SEES_PART : CAN_SEE;
}

const songsCompared = (r: CheckReport): number => r.hashed.same + r.hashed.different.count + r.hashed.unread.count + r.hashed.changed.count;

/** "1 of 3 folders was", "2 of 3 folders were". */
const folderWords = (n: number, of: number): string => `${n} of ${of} folders ${n === 1 ? "was" : "were"}`;

const unreadLines = (n: number): string =>
  n === 1
    ? "1 line of the list could not be read, so up to 1 file is missing from the numbers."
    : `${n} lines of the list could not be read, so up to ${n} files are missing from the numbers.`;

const unusableNames = (n: number): string =>
  n === 1
    ? "1 file on Proton Drive has a name that Soundhood cannot use. It is not in the other numbers."
    : `${n} files on Proton Drive have names that Soundhood cannot use. They are not in the other numbers.`;

/** What to know about the result besides its meaning. */
export function notes(o: CheckOutcome): string[] {
  const r = o.report;
  if (!r) return [stateText(o.state)];
  const out: string[] = [];
  const reason = PLAIN_REASONS.includes(o.state) ? ` ${stateText(o.state)}` : "";
  if (r.partial) out.push(`The list is not whole. The numbers are too low, and what is only on this phone is not known.${reason}`);
  else if (r.listed === 0) out.push("The Music folder on Proton Drive is empty for Soundhood.");
  else if (o.state) out.push(`Not every folder was looked for by its name.${reason}`);
  const missing = r.folders.tested - r.folders.found;
  if (missing > 0) out.push(`${folderWords(missing, r.folders.tested)} not found by name, although the list shows ${missing === 1 ? "it" : "them"}.`);
  // A list that is not whole was cut off in a line.
  if (r.badLines > 0 && !r.partial) out.push(unreadLines(r.badLines));
  if (r.unusable.count > 0) out.push(unusableNames(r.unusable.count));
  if (r.hashed.stopped) out.push("You stopped it before every song was compared.");
  return out;
}

/** "12 s", "2 min 5 s". */
export function seconds(ms: number): string {
  const s = Math.round(ms / 1000);
  return s < 60 ? `${s} s` : `${Math.floor(s / 60)} min ${s % 60} s`;
}

export interface Section {
  title: string;
  rows: [label: string, value: string][];
}

/** A list that is not whole cannot say what is missing on Proton Drive. */
const kindRows = (k: KindCounts, partial: boolean): Section["rows"] => [
  ["On both", String(k.both)],
  ["Of these with another size", String(k.otherSize.count)],
  ["Only on Proton Drive", String(k.onlyProton.count)],
  ...(partial ? [] : ([["Only on this phone", String(k.onlyPhone.count)]] satisfies Section["rows"])),
];

/** The numbers, in the order they are shown and copied. */
export function sections(o: CheckOutcome): Section[] {
  const r = o.report;
  const list: Section["rows"][number] = ["Reading the list", seconds(o.listMs)];
  if (!r) return [{ title: "Time", rows: [list] }];
  const h = r.hashed;
  const some = (label: string, n: number): Section["rows"] => (n > 0 ? [[label, String(n)]] : []);
  return [
    { title: "Songs", rows: kindRows(r.songs, r.partial) },
    {
      title: "Songs with the same size",
      rows: [
        ["Compared", `${songsCompared(r)} of ${h.total}`],
        ["The same", String(h.same)],
        ["Different inside", String(h.different.count)],
        ...some("Not compared: no fingerprint on Proton Drive", r.notComparable),
      ],
    },
    { title: "Lyrics", rows: kindRows(r.lyrics, r.partial) },
    { title: "Playlists", rows: kindRows(r.playlists, r.partial) },
    {
      title: "The list",
      rows: [
        ["Files on it", String(r.listed)],
        ["Folders found by name", r.folders.tested > 0 ? `${r.folders.found} of ${r.folders.tested}` : "None looked for"],
        ...some("Lines that could not be read", r.badLines),
        ...some("Files and folders on this phone that could not be read", r.phoneUnread),
      ],
    },
    { title: "Time", rows: [list, ["Comparing the songs", seconds(r.hashMs)]] },
  ];
}

export interface Problem extends Group {
  title: string;
}

/** The groups that hold anything, each with its first names. */
export function problems({ report: r }: CheckOutcome): Problem[] {
  if (!r) return [];
  const of = (title: string, g: Group): Problem => ({ title, ...g });
  const kind = (name: string, k: KindCounts): Problem[] => [
    of(`${name} with another size`, k.otherSize),
    of(`${name} only on Proton Drive`, k.onlyProton),
    ...(r.partial ? [] : [of(`${name} only on this phone`, k.onlyPhone)]),
  ];
  return [
    of("Songs that are different inside", r.hashed.different),
    ...kind("Songs", r.songs),
    ...kind("Lyrics", r.lyrics),
    ...kind("Playlists", r.playlists),
    of("On Proton Drive without a fingerprint", r.noSha1),
    of("On Proton Drive without a size", r.noSize),
    of("Empty on Proton Drive (0 bytes)", r.emptyProton),
    of("Empty on this phone (0 bytes)", r.emptyPhone),
    of("Names that exist twice on Proton Drive", r.twiceProton),
    of("Names that exist twice on this phone", r.twicePhone),
    of("Two versions, marked as a name clash", r.clashes),
    of("Names on Proton Drive that Soundhood cannot use", r.unusable),
    of("Songs that could not be read on this phone", r.hashed.unread),
    of("Songs that changed while they were read", r.hashed.changed),
    of("Folders not found by name", r.folders.missing),
  ].filter((p) => p.count > 0);
}

/** "a.m4a, b.m4a and 3 more". */
export function nameLine(g: Group): string {
  const more = g.count - g.names.length;
  return g.names.join(", ") + (more > 0 ? `${g.names.length ? " and " : ""}${more} more` : "");
}

/** The result as text, for Copy result. */
export function resultText(o: CheckOutcome, when: string): string {
  return [
    `Check Proton Drive, ${when}`,
    meaning(o),
    ...notes(o),
    ...sections(o).flatMap((s) => ["", s.title, ...s.rows.map(([label, value]) => `${label}: ${value}`)]),
    ...problems(o).flatMap((p) => ["", `${p.title}: ${p.count}`, nameLine(p)]),
    "",
  ].join("\n");
}

/** Where a check is, without the numbers that change all the time (those are read out only once). */
export function stageText(p: CheckProgress): string {
  switch (p.stage) {
    case "list":
      return "Reading the list on Proton Drive";
    case "phone":
      return "Looking through this phone";
    case "folders":
      return "Looking for a few folders by name";
    case "songs":
      return "Comparing";
  }
}

/** The numbers behind it. The list says only how long it has been going: it comes all at once. */
export function stageNumbers(p: CheckProgress, goingMs: number): string {
  if (p.stage === "songs" && p.total > 0) return ` ${p.done} of ${p.total}`;
  return p.stage === "list" ? `, ${seconds(goingMs)}` : "";
}
