// "Clean up song files" in words: how many files a choice of kinds changes, the example lines, and the
// report of a run, also one made of two parts (the song that was playing is cleaned last).
// @ts-expect-error vitest is installed in tools/, not in app/: tools/ runs this file.
import { describe, expect, it } from "vitest";
import { changeOf } from "../../coreIpc";
import type { TitleProposal } from "./titleWords";
import { cleanOutcome, filesToClean, filesWithExtras, foundLine, isCleanUp, joinReports, keptLine, keywordTexts, kindHelp, leftLines, sizeWords, warnings, type CleanReport, type CleanScan } from "./cleanWords";

const scan: CleanScan = {
  total: 100,
  kinds: [],
  combinations: [
    { kinds: ["comment", "description"], files: 10 },
    { kinds: ["comment"], files: 5 },
    { kinds: ["encoder"], files: 40 },
  ],
  left: [],
  kept: [],
  titles: [],
  stopped: false,
};

const proposal = (path: string, kinds: TitleProposal["kinds"] = []): TitleProposal => ({
  path,
  old_title: "Glass - Salt Harbour",
  old_artist: "Salt Harbour",
  title: "Glass",
  artist: "Salt Harbour",
  certain: true,
  reason: "The artist is in the title too.",
  kinds,
});

const report = (over: Partial<CleanReport>): CleanReport => ({
  batch: "b1",
  applied: [],
  skipped: [],
  failed: [],
  aborted: false,
  cleaned: [],
  titles: [],
  bytes: 0,
  nothing: 0,
  total: 0,
  stopped: false,
  ...over,
});
const cleaned = (path: string) => ({
  applied: [{ label: `Cleaned ${path.split("/").pop()}`, path_before: path, path_after: path }],
  cleaned: [{ path, kinds: ["comment" as const, "encoder" as const] }],
});

describe("a scan in words", () => {
  it("counts each file once, whatever kinds it holds", () => {
    expect(filesWithExtras(scan)).toBe(55);
    const none = new Set<string>();
    expect(filesToClean(scan, new Set(["comment"]), none)).toBe(15);
    expect(filesToClean(scan, new Set(["description", "encoder"]), none)).toBe(50);
    expect(filesToClean(scan, new Set(), none)).toBe(0);
  });

  it("counts a song whose title and extras change once", () => {
    const titles = [proposal("a", ["comment", "description"]), proposal("b", ["encoder"]), proposal("c")];
    const both = { ...scan, titles };
    const all = new Set(["a", "b", "c"]);
    expect(filesToClean(both, new Set(), all)).toBe(3);
    expect(filesToClean(both, new Set(), new Set(["b"]))).toBe(1);
    expect(filesToClean(both, new Set(["comment"]), all)).toBe(17);
    expect(filesToClean(both, new Set(["comment", "encoder"]), all)).toBe(56);
    expect(filesToClean(both, new Set(["comment", "encoder"]), new Set())).toBe(55);
  });

  it("says what was found, and only that", () => {
    const kinds = [{ kind: "comment" as const, files: 55, bytes: 1, examples: [] }];
    expect(foundLine({ ...scan, kinds })).toBe("Checked 100 songs. 55 files hold extra data. Untick what should stay.");
    expect(foundLine({ ...scan, kinds, titles: [proposal("a")] })).toBe(
      "Checked 100 songs. 55 files hold extra data. 1 song has a title or artist that came from a video. Untick what should stay.",
    );
    expect(foundLine({ ...scan, combinations: [], titles: [proposal("a"), proposal("b")] })).toBe(
      "Checked 100 songs. 2 songs have a title or artist that came from a video. Untick what should stay.",
    );
    expect(foundLine({ ...scan, kinds, combinations: [{ kinds: ["comment"], files: 1 }] })).toContain("1 file holds extra data.");
  });

  it("shows how many, how much and one example", () => {
    const k = (files: number, bytes: number, text: string) =>
      kindHelp({ kind: "comment", files, bytes, examples: [{ path: "A/Song - X.m4a", name: "c", text }] });
    expect(k(1, 10, "https://example.com")).toBe("1 file, less than 1 KB. For example: https://example.com");
    expect(k(3, 5000, "")).toBe("3 files, 5 KB. For example in Song - X");
    expect(sizeWords(3 * 1024 * 1024)).toBe("3.0 MB");
  });

  it("shows every text of the keyword lists, and says what goes with them", () => {
    const examples = [
      { path: "A/Song - X.m4a", name: "c", text: "some band, dj set, house" },
      { path: "B/Other - Y.m4a", name: "c", text: "a, b, c" },
    ];
    const k = { kind: "keyword_genre" as const, files: 2, bytes: 5000, examples };
    expect(kindHelp(k)).toBe("2 files, 5 KB. Search words of a video, not genres. A real genre among them goes too. What would go:");
    expect(keywordTexts(k)).toEqual([
      { song: "Song - X", text: "some band, dj set, house" },
      { song: "Other - Y", text: "a, b, c" },
    ]);
    expect(keywordTexts({ ...k, kind: "video_genre" })).toEqual([]);
  });

  it("names what it leaves alone", () => {
    expect(leftLines([{ name: "file in use", files: 2, path: "a" }])).toEqual(["2 files: file in use"]);
    const many = Array.from({ length: 6 }, (_, i) => ({ name: `r${i}`, files: 1, path: "a" }));
    expect(leftLines(many)).toHaveLength(5);
    expect(leftLines(many)[4]).toBe("and 2 more reasons");
    expect(keptLine([])).toBe("");
    expect(keptLine([{ name: "XYZW", files: 1, path: "a" }])).toBe("Kept, because the app does not know what they are: XYZW (1 file).");
  });
});

describe("the report of a run", () => {
  it("one run is one change to undo", () => {
    const r = report({ ...cleaned("A/Song - X.m4a"), bytes: 2048, nothing: 7, skipped: [{ path: "B/Other - Y.mp3", reason: "read-only file" }] });
    const out = cleanOutcome(r, [r]);
    expect(out.title).toBe("Cleaned 1 song");
    expect(out.rows.map((x) => [x.status, x.after, x.note ?? x.reason])).toEqual([
      ["done", "Song - X", "Took out: comment, program name"],
      ["skipped", "Other - Y", "read-only file"],
    ]);
    expect(out.reasons).toEqual(["Took out 2 KB. The files keep their size: the room is left empty.", "7 songs had nothing to remove", "1 skipped: read-only file"]);
    expect(out.changes.map((c) => c.batch)).toEqual(["b1"]);
  });

  it("a song with a new title and extras is one row, and the titles are counted apart", () => {
    const both = { path: "A/Glass - Salt Harbour.m4a", old_title: "Glass - Salt Harbour", old_artist: "Salt Harbour", title: "Glass", artist: "Salt Harbour" };
    const only = { ...both, path: "B/Moss.m4a", old_title: "Moss", old_artist: "SaltHarbourVEVO", title: "Moss" };
    const r = report({
      applied: [both, only].map((t) => ({ label: `Cleaned the title of ${t.path}`, path_before: t.path, path_after: t.path })),
      cleaned: [
        { path: "A/Song - X.m4a", kinds: ["encoder"] },
        { path: both.path, kinds: ["comment"] },
      ],
      titles: [both, only],
      bytes: 10,
      // Its title was left alone for one reason, its extras for another.
      skipped: [
        { path: "C/Odd.m4a", reason: "the title changed since the check, so it was left alone" },
        { path: "C/Odd.m4a", reason: "file in use" },
      ],
    });
    const out = cleanOutcome(r, [r]);
    expect(out.title).toBe("Cleaned 3 songs");
    expect(out.rows.map((x) => [x.status, x.after, x.note ?? x.reason])).toEqual([
      ["done", "Glass", "Title was Glass - Salt Harbour. Took out: comment"],
      ["done", "Moss by Salt Harbour", "Artist was SaltHarbourVEVO"],
      ["done", "Song - X", "Took out: program name"],
      ["skipped", "Odd", "the title changed since the check, so it was left alone"],
      ["skipped", "Odd", "file in use"],
    ]);
    expect(new Set(out.rows.map((x) => x.key)).size).toBe(out.rows.length);
    expect(out.reasons.slice(0, 2)).toEqual(["Put right the title or artist of 2 songs", "Took out less than 1 KB. The files keep their size: the room is left empty."]);
    // Titles alone: nothing is said about room in the files.
    const alone = report({ ...r, cleaned: [], bytes: 0, skipped: [] });
    expect(cleanOutcome(alone, [alone])).toMatchObject({ title: "Cleaned 2 songs", reasons: ["Put right the title or artist of 2 songs"] });
    // And the one written last, because it played, is one of them.
    const first = report({ ...alone, titles: [both], skipped: [{ path: only.path, reason: "playing now" }] });
    const last = report({ ...alone, titles: [only] });
    expect(cleanOutcome(joinReports(first, last), [first, last])).toMatchObject({ title: "Cleaned 2 songs", reasons: ["Put right the title or artist of 2 songs"] });
  });

  it("the song cleaned last joins the batch of the others: still one change", () => {
    const first = report({ ...cleaned("A/Song - X.m4a"), skipped: [{ path: "A/Now - Z.m4a", reason: "playing now" }] });
    const second = report(cleaned("A/Now - Z.m4a"));
    const out = cleanOutcome(joinReports(first, second), [first, second]);
    expect(out.title).toBe("Cleaned 2 songs");
    expect(out.rows.every((r) => r.status === "done")).toBe(true);
    expect(out.changes).toHaveLength(1);
    expect(out.changes[0].label).toBe("Cleaned Song - X.m4a and 1 more");
    expect(out.changes[0].paths).toContain("A/Now - Z.m4a");
  });

  it("the song cleaned last may have nothing to continue, or be refused", () => {
    const first = report({ batch: "empty", skipped: [{ path: "A/Now - Z.m4a", reason: "playing now" }] });
    const alone = report({ batch: "b2", ...cleaned("A/Now - Z.m4a") });
    expect(cleanOutcome(joinReports(first, alone), [first, alone]).changes.map((c) => c.batch)).toEqual(["b2"]);
    const refused = report({ batch: "b3", skipped: [{ path: "A/Now - Z.m4a", reason: "file in use" }] });
    const out = cleanOutcome(joinReports(first, refused), [first, refused]);
    expect(out.title).toBe("No song was cleaned");
    expect(out.rows.map((r) => r.reason)).toEqual(["file in use"]);
    expect(out.changes).toEqual([]);
  });

  it("says when it stopped, and why", () => {
    const stopped = report({ ...cleaned("A/Song - X.m4a"), stopped: true });
    expect(cleanOutcome(stopped, [stopped]).title).toBe("Cleaned 1 song, then stopped");
    const aborted = report({ aborted: true, failed: [{ path: "A/Song - X.m4a", error: "not changed: the rewritten copy did not check out" }] });
    const out = cleanOutcome(aborted, [aborted]);
    expect(out.title).toBe("No song was cleaned");
    expect(out.reasons[0]).toContain("three songs in a row");
  });

  it("a record that could not be written is not three songs that did not check out", () => {
    const failed = [
      { path: "A/Song - X.m4a", error: "not changed: the rewritten copy did not check out" },
      { path: "A/Other - Y.m4a", error: "A/Other - Y.m4a was changed, but the journal could not record it: the disk is full" },
    ];
    const aborted = report({ ...cleaned("A/First - Z.m4a"), aborted: true, failed });
    const out = cleanOutcome(aborted, [aborted]);
    expect(out.title).toBe("Cleaned 1 song, then stopped");
    const said = out.reasons.join("\n");
    expect(said).toContain("the record of changes could not be written");
    expect(said).not.toContain("three songs in a row");
    expect(said).toContain("the journal could not record it: the disk is full");
  });
});

describe("what it is told apart by", () => {
  it("a clean-up by its label, one song or many", () => {
    const one = report(cleaned("A/Song - X.m4a"));
    const two = report({ ...one, applied: [...one.applied, ...cleaned("A/Other - Y.m4a").applied] });
    expect([one, two].map((r) => isCleanUp(changeOf(r)?.label ?? ""))).toEqual([true, true]);
    expect(["Edited tags of Cleaned.m4a", "Deleted a.m4a (in the bin)", "Put back what was cleaned from a.m4a"].some(isCleanUp)).toBe(false);
  });

  it("the phone's warnings do not promise what its sync does not do", () => {
    expect(warnings(true).join(" ")).not.toContain("Proton Drive will upload");
    expect(warnings(true)[0]).toContain("run the clean-up on the PC too");
    expect(warnings(false).join(" ")).toContain("run the clean-up on the phone too");
  });
});
