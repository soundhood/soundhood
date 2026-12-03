// "Clean up song files" on the mocked UI: the row in Settings, Tools; the check (Stop, an error,
// nothing to clean); the choice of kinds with the number it would change; the warning and its tick; the
// run (Stop, Close, an error, the song that plays last and in the same batch, a download running);
// the report and Undo this batch, how far it is and what waits meanwhile; Last clean-up; the keyboard and
// the focus. The host's side
// (mock-clean.mjs) is core/CONTRACT.md's; what the files look like is the core's own tests.
import { expect, test } from "./harness.mjs";
import { closeSettings, goTo, openPlaylist, openSettings, playSong, report, row, settingRow } from "./ui.mjs";

const sheet = (page) => page.locator(".CleanSheet");
const button = (page, name) => sheet(page).getByRole("button", { name, exact: true });
const tick = (page, name) => sheet(page).getByRole("checkbox", { name, exact: true });
const toast = (page, text) => page.locator(".Toast").filter({ hasText: text }).last();
/** Reads or changes window.__soundhoodMock.clean. */
const mock = (page, fn, arg) => page.evaluate(fn, arg);
const runs = (page) => mock(page, () => structuredClone(window.__soundhoodMock.clean.runs));
const dirty = (page) => mock(page, () => window.__soundhoodMock.clean.files.filter((f) => f.kinds.length).length);
const emit = (page, event, payload) => page.evaluate(([e, p]) => window.__soundhoodEmit(e, p), [event, payload]);

/** The focus is in the sheet. */
const focusInside = (page) => page.evaluate(() => !!document.activeElement?.closest(".CleanSheet"));

const AGREE = "I understand these files will be rewritten";

async function openClean(app, page) {
  await openSettings(app, page);
  await settingRow(page, "Clean up song files").getByRole("button", { name: "Open" }).click();
  await expect(sheet(page)).toBeVisible();
  await app.settled();
}

async function check(app, page) {
  await button(page, "Check files").click();
  await app.settled();
}

/** Through the check and the tick: one press away from the run. */
async function readyToClean(app, page) {
  await openClean(app, page);
  await check(app, page);
  await tick(page, AGREE).click();
}

test.describe("both layouts", { tag: ["@desktop", "@phone"] }, () => {
  test("look, choose, agree, clean, undo", async ({ app, page }) => {
    await app.open();
    await openClean(app, page);
    await expect(sheet(page).getByRole("heading", { name: "Clean up song files" })).toBeVisible();
    await expect(sheet(page)).toContainText("Never taken out: the sound itself, title, artist");
    await expect(sheet(page)).toContainText("Check files only looks");

    await check(app, page);
    await expect(sheet(page).getByRole("status")).toHaveText("Checked 50 songs. 6 files hold extra data. Untick what should stay.");
    await expect(sheet(page).locator(".CleanKinds .SettingRow-label")).toHaveText([
      "Comments",
      "Descriptions",
      "Name of the program that made the file",
      "Genre that is only a video category",
    ]);
    const help = sheet(page).locator(".CleanKinds .SettingRow-help");
    await expect(help.first()).toHaveText("5 files, less than 1 KB. For example: https://www.youtube.com/watch?v=Xk3vQ9pLm2A");
    await expect(help.nth(2)).toContainText("6 files");
    for (const box of await sheet(page).locator(".CleanKinds").getByRole("checkbox").all()) await expect(box).toBeChecked();
    if (test.info().project.use.soundhoodPlatform === "android") {
      // Nothing the phone does sends them.
      await expect(sheet(page)).toContainText("Phone sync does not send them");
      await expect(sheet(page)).toContainText("run the clean-up on the PC too");
      await expect(sheet(page)).toContainText("Keep the app open and the screen on");
      await expect(sheet(page)).not.toContainText("Proton Drive will upload");
    } else {
      await expect(sheet(page)).toContainText("Proton Drive will upload each of them again.");
      await expect(sheet(page)).toContainText("run the clean-up on the phone too");
    }
    await expect(sheet(page)).toContainText("Make a backup of your music folder first.");
    await expect(sheet(page)).toContainText("blocks Undo for that song");

    // The button names what it would change, and waits for the tick.
    await expect(button(page, "Clean 6 files")).toBeDisabled();
    await tick(page, "Name of the program that made the file").click();
    await expect(button(page, "Clean 5 files")).toBeDisabled();
    // A tap anywhere on the row works too.
    await sheet(page).locator(".TickRow", { hasText: AGREE }).locator(".SettingRow-label").click();
    await expect(tick(page, AGREE)).toBeChecked();
    await button(page, "Clean 5 files").click();

    const r = report(page);
    await expect(r.getByRole("heading").first()).toHaveText("Cleaned 5 songs");
    await expect(sheet(page)).toHaveCount(0);
    await expect(r.locator(".BatchRow.is-done")).toHaveCount(5);
    await expect(r.locator(".BatchRow.is-done").first()).toContainText("Took out: comment, description, video category");
    await expect(r.locator(".BatchReport-reasons")).toContainText("The files keep their size");
    await expect(r.locator(".BatchReport-reasons")).toContainText("45 songs had nothing to remove");
    const [call] = await runs(page);
    expect(call).toEqual({ libraryDir: app.data.root, kinds: ["comment", "description", "video_genre"], titles: [], playing: null });
    expect(await dirty(page)).toBe(6); // the encoder names stayed

    await r.getByRole("button", { name: "Undo this batch" }).click();
    await expect(report(page).getByRole("heading").first()).toHaveText(/^Undone: Cleaned .* and 4 more$/);
    await expect(report(page).locator(".BatchRow.is-done")).toHaveCount(5);
    await expect(report(page).locator(".BatchRow.is-done").first()).toContainText("Put back what was cleaned from");
    expect(await mock(page, () => window.__soundhoodMock.clean.files[0].kinds.length)).toBe(4);
    expect(await mock(page, () => window.__soundhoodMock.history.length)).toBe(0);
  });

  test("a genre that is a list of keywords is shown whole before it goes", async ({ app, page }) => {
    await app.open();
    const text = "Mira Velloux, deep house mix, dj set, house, summer mix 2015, Orrin Tal";
    await mock(page, () => {
      const { files } = window.__soundhoodMock.clean;
      files[0].kinds = ["keyword_genre"];
      files[1].kinds = ["comment", "keyword_genre"];
    });
    await openClean(app, page);
    await check(app, page);
    const label = "Genre that is a list of keywords";
    await expect(tick(page, label)).toBeChecked();
    await expect(sheet(page).locator(".TickRow", { hasText: label }).locator(".SettingRow-help")).toHaveText(
      "2 files, less than 1 KB. Search words of a video, not genres. A real genre among them goes too. What would go:",
    );
    const texts = sheet(page).getByRole("list", { name: "Keyword lists that would go" }).getByRole("listitem");
    await expect(texts).toHaveCount(2);
    for (const i of [0, 1]) await expect(texts.nth(i)).toContainText(text);
    const inside = await texts.first().evaluate((el) => el.scrollWidth <= el.clientWidth && el.getBoundingClientRect().right <= innerWidth);
    expect(inside, "the text wraps inside the sheet").toBe(true);

    // Unticked it stays, whatever else goes.
    await tick(page, label).click();
    await tick(page, AGREE).click();
    await button(page, "Clean 5 files").click();
    await expect(report(page).getByRole("heading").first()).toHaveText("Cleaned 5 songs");
    expect((await runs(page))[0].kinds).not.toContain("keyword_genre");
    expect(await mock(page, () => window.__soundhoodMock.clean.files.filter((f) => f.kinds.includes("keyword_genre")).length)).toBe(2);
  });

  test("every keyword list is shown, however many there are", async ({ app, page }) => {
    await app.open();
    await mock(page, () => {
      const { clean, tracks } = window.__soundhoodMock;
      clean.files = tracks.slice(0, 43).map((t) => ({ rel: t.path.split("/").slice(-1)[0], kinds: ["keyword_genre"] }));
    });
    await openClean(app, page);
    await check(app, page);
    const texts = sheet(page).getByRole("list", { name: "Keyword lists that would go" }).getByRole("listitem");
    await expect(texts).toHaveCount(43);
    await texts.last().scrollIntoViewIfNeeded();
    await expect(texts.last()).toContainText("Orrin Tal");
    await expect(button(page, "Clean 43 files")).toBeDisabled();
  });

  test("a genre that went is out of the Genre list at once, also after a run that ended in an error", async ({ app, page }) => {
    await app.open();
    const rels = await mock(page, () => {
      const { clean, tracks } = window.__soundhoodMock;
      const three = tracks.filter((t) => t.genres.includes("Jazz")).slice(0, 3);
      clean.files = three.map((t) => ({ rel: t.rel, kinds: ["keyword_genre"] }));
      return three.map((t) => t.rel);
    });
    const jazz = async () => {
      if (await page.locator(".SettingsSheet").count()) await closeSettings(page);
      await goTo(page, "Folders");
      await page.locator(".ListRow", { hasText: "All songs" }).filter({ visible: true }).click();
      await page.getByRole("combobox", { name: "Genre", exact: true }).filter({ visible: true }).click();
      const texts = await page.getByRole("listbox", { name: "Genre" }).getByRole("option").allInnerTexts();
      await page.keyboard.press("Escape");
      const line = texts.map((t) => t.replace(/\s+/g, " ")).find((t) => t.startsWith("Jazz"));
      return Number(line?.match(/(\d+) song/)?.[1] ?? 0);
    };
    const before = await jazz();
    expect(before).toBeGreaterThan(3);
    const scans = () => page.evaluate(() => window.__soundhoodIpc.calls.filter((c) => c === "scan_music_folder").length);
    const scanned = await scans();
    await readyToClean(app, page);
    await button(page, "Clean 3 files").click();
    await expect(report(page).getByRole("heading").first()).toHaveText("Cleaned 3 songs");
    await report(page).locator(".Sheet-foot").getByRole("button", { name: "Done" }).click();
    expect(await jazz()).toBe(before - 3);
    expect(await scans()).toBe(scanned);
    // The host wrote a song before it gave up.
    await mock(page, (list) => {
      const { clean, tracks } = window.__soundhoodMock;
      clean.files = tracks.filter((t) => t.genres.includes("Jazz")).slice(0, 1).map((t) => ({ rel: t.rel, kinds: ["keyword_genre"] }));
      clean.runError = "The disk is full";
      for (const t of tracks.filter((x) => list.includes(x.rel))) t.genres = ["Jazz"];
    }, rels.slice(0, 1));
    await readyToClean(app, page);
    await button(page, "Clean 1 file").click();
    await expect(sheet(page)).toContainText("The disk is full");
    await button(page, "Cancel").click();
    expect(await jazz()).toBe(before - 2);
  });

  test("nothing chosen, nothing to agree to", async ({ app, page }) => {
    await app.open();
    await openClean(app, page);
    await check(app, page);
    await tick(page, AGREE).click();
    await expect(button(page, "Clean 6 files")).toBeEnabled();
    for (const box of await sheet(page).locator(".CleanKinds").getByRole("checkbox").all()) await box.click();
    await expect(button(page, "Clean 0 files")).toBeDisabled();
    await expect(tick(page, AGREE)).toBeDisabled();
    await button(page, "Cancel").click();
    await expect(sheet(page)).toHaveCount(0);
    expect(await runs(page)).toEqual([]);
    // Opened again it starts over: no tick is carried along.
    await settingRow(page, "Clean up song files").getByRole("button", { name: "Open" }).click();
    await check(app, page);
    await expect(tick(page, AGREE)).not.toBeChecked();
    await expect(button(page, "Clean 6 files")).toBeDisabled();
  });

  test("nothing to clean up, and what could not be checked", async ({ app, page }) => {
    await app.open();
    await mock(page, () => {
      window.__soundhoodMock.clean.files = [];
      window.__soundhoodMock.clean.left = [{ name: "the app cannot clean wav files yet", files: 2, path: "a.wav" }];
    });
    await openClean(app, page);
    await check(app, page);
    await expect(sheet(page)).toContainText("Nothing to clean up");
    await expect(sheet(page)).toContainText("Checked 50 songs. None of them holds extra data or the title of a video.");
    await expect(sheet(page)).toContainText("2 files: the app cannot clean wav files yet");
    await expect(sheet(page).getByRole("checkbox")).toHaveCount(0);
    await button(page, "Done").click();
    await expect(sheet(page)).toHaveCount(0);
  });

  test("a check can be stopped, and an error is said where it happened", async ({ app, page }) => {
    await app.open();
    await mock(page, () => (window.__soundhoodMock.clean.holdScan = true));
    await openClean(app, page);
    await button(page, "Check files").click();
    await expect(sheet(page).getByRole("progressbar")).toHaveAttribute("aria-valuenow", "12");
    await expect(sheet(page)).toContainText("12 of 50 songs");
    await expect(sheet(page)).toContainText("Nothing is changed.");
    await sheet(page).locator(".Sheet-foot").getByRole("button", { name: "Stop" }).click();
    await expect(button(page, "Check files")).toBeVisible();
    expect(await mock(page, () => window.__soundhoodMock.clean.stops)).toBe(1);

    await mock(page, () => {
      window.__soundhoodMock.clean.holdScan = false;
      window.__soundhoodMock.clean.scanError = "Music folder not found";
    });
    await check(app, page);
    await expect(sheet(page).locator(".ErrorRow")).toContainText("The files could not be checked");
    await expect(sheet(page).locator(".ErrorRow")).toContainText("Music folder not found");
    await check(app, page);
    await expect(button(page, "Clean 6 files")).toBeVisible();
    await expect(sheet(page).locator(".ErrorRow")).toHaveCount(0);
  });

  test("the rows left alone, and the fields nobody knows, are named", async ({ app, page }) => {
    await app.open();
    await mock(page, () => {
      const c = window.__soundhoodMock.clean;
      c.kept = [{ name: "ID3v1 tag", files: 3, path: "a.mp3" }];
      c.left = [{ name: "file in use", files: 1, path: "b.mp3" }];
      c.skipped = { [c.files[0].rel]: "read-only file", [c.files[1].rel]: "file in use" };
    });
    await readyToClean(app, page);
    await expect(sheet(page)).toContainText("Kept, because the app does not know what they are: ID3v1 tag (3 files).");
    await expect(sheet(page)).toContainText("Left as they are. 1 file: file in use.");
    await button(page, "Clean 6 files").click();
    const r = report(page);
    await expect(r.getByRole("heading").first()).toHaveText("Cleaned 4 songs");
    await expect(r.locator(".BatchRow.is-skipped")).toHaveCount(2);
    await expect(r.locator(".BatchReport-reasons")).toContainText("1 skipped: read-only file");
    await expect(r.locator(".BatchReport-reasons")).toContainText("1 skipped: file in use");
  });

  test("Stop ends the run after the song it is at; the report says so", async ({ app, page }) => {
    await app.open();
    await mock(page, () => (window.__soundhoodMock.clean.holdRun = true));
    await readyToClean(app, page);
    await button(page, "Clean 6 files").click();
    await expect(sheet(page).getByRole("progressbar")).toHaveAttribute("aria-valuenow", "2");
    await expect(sheet(page)).toContainText("Keep the app open");
    // Outside the sheet nothing closes it; its close button is Stop too.
    await expect(sheet(page).locator(".Sheet-head").getByRole("button", { name: "Stop" })).toBeVisible();
    await sheet(page).locator(".Sheet-foot").getByRole("button", { name: "Stop" }).click();
    const r = report(page);
    await expect(r.getByRole("heading").first()).toHaveText("Cleaned 1 song, then stopped");
    await expect(r.locator(".BatchReport-reasons")).toContainText("Run it again to go on");
    await r.getByRole("button", { name: "Done" }).last().click();
    await mock(page, () => (window.__soundhoodMock.clean.holdRun = false));
    await settingRow(page, "Clean up song files").getByRole("button", { name: "Open" }).click();
    await check(app, page);
    await expect(button(page, "Clean 5 files")).toBeVisible();
  });

  test("Last clean-up offers the undo later, whatever came after it", async ({ app, page }) => {
    await app.open();
    await readyToClean(app, page);
    await button(page, "Clean 6 files").click();
    await report(page).getByRole("button", { name: "Done" }).last().click();
    await settingRow(page, "Clean up song files").getByRole("button", { name: "Open" }).click();
    const last = sheet(page).locator(".LastClean");
    await expect(last).toContainText("6 songs, 1/1/2026");
    await expect(last).not.toContainText("another device");
    await last.getByRole("button", { name: "Undo" }).click();
    await expect(report(page).getByRole("heading").first()).toHaveText(/^Undone: Cleaned/);
    await report(page).getByRole("button", { name: "Done" }).last().click();
    await expect(sheet(page).locator(".LastClean")).toHaveCount(0);
    expect(await dirty(page)).toBe(6);
  });

  test("the undo says how far it is, and downloads, sync and edits wait for it", async ({ app, page }) => {
    await app.open();
    await readyToClean(app, page);
    await button(page, "Clean 6 files").click();
    const r = report(page);
    await expect(r.getByRole("heading").first()).toHaveText("Cleaned 6 songs");
    await page.evaluate(() => (window.__soundhoodMock.delay = { undo_batch: 6000 }));
    await r.getByRole("button", { name: "Undo this batch" }).click();
    await emit(page, "clean:progress", { done: 2, total: 6 });
    await expect(r.getByRole("button", { name: "Undoing 2 of 6" })).toBeDisabled();
    await emit(page, "clean:progress", { done: 3, total: 6 });
    await expect(r.getByRole("button", { name: "Undoing 3 of 6" })).toBeDisabled();
    // The report can be closed: everything that writes waits all the same.
    await r.getByRole("button", { name: "Done" }).last().click();
    await expect(settingRow(page, "Undo last change").getByRole("button", { name: "Undoing 3 of 6" })).toBeDisabled();
    const link = settingLink(page);
    await link.fill("https://www.youtube.com/watch?v=Xk3vQ9pLm2A");
    await link.press("Enter");
    const draft = page.locator(".Sheet").filter({ hasText: "Where should this go?" });
    await draft.getByRole("button", { name: "Download", exact: true }).click();
    // As during a run: the PC keeps it in the queue, the phone always does; neither starts it.
    await expect(draft).toHaveCount(0);
    const started = ["ytdlp_download_audio", "plugin:soundhood-ytdl|download"];
    expect(await page.evaluate((names) => window.__soundhoodIpc.calls.filter((c) => names.includes(c)), started)).toEqual([]);
    await settingRow(page, "Clean up song files").getByRole("button", { name: "Open" }).click();
    await expect(button(page, "Check files")).toBeDisabled();
    await expect(report(page).getByRole("heading").first()).toHaveText(/^Undone: Cleaned .* and 5 more$/, { timeout: 10_000 });
    expect(await dirty(page)).toBe(6);
  });
});

test.describe("phone layout (platform android)", { tag: "@phone" }, () => {
  test("no Proton Drive check starts while a clean-up is put back", async ({ app, page }) => {
    await page.addInitScript(() => (window.__soundhoodMock.proton = { bundled: true, connected: true, username: "someone" }));
    await app.open();
    await readyToClean(app, page);
    await button(page, "Clean 6 files").click();
    await page.evaluate(() => (window.__soundhoodMock.delay = { undo_batch: 4000 }));
    await report(page).getByRole("button", { name: "Undo this batch" }).click();
    await report(page).getByRole("button", { name: "Done" }).last().click();
    const check = page.locator(".SettingsSheet").getByRole("button", { name: "Check Proton Drive" });
    await expect(check).toBeDisabled();
    await expect(report(page).getByRole("heading").first()).toHaveText(/^Undone: Cleaned/, { timeout: 10_000 });
    expect(await page.evaluate(() => window.__soundhoodMock.check.calls.length)).toBe(0);
    await report(page).getByRole("button", { name: "Done" }).last().click();
    await expect(check).toBeEnabled();
  });
});

test.describe("desktop layout (platform windows)", { tag: "@desktop" }, () => {
  test("a tag edit while a clean-up is put back is refused at once, and the song plays on", async ({ app, page }) => {
    await app.open();
    await openPlaylist(page, "Late Night");
    await playSong(app, page, "Quiet Bloom");
    await readyToClean(app, page);
    await button(page, "Clean 6 files").click();
    await page.evaluate(() => (window.__soundhoodMock.delay = { undo_batch: 6000 }));
    await report(page).getByRole("button", { name: "Undo this batch" }).click();
    await report(page).getByRole("button", { name: "Done" }).last().click();
    await closeSettings(page);
    const src = () => page.evaluate(() => document.querySelector("audio").src);
    const playing = await src();
    await row(page, "Quiet Bloom").click();
    await page.keyboard.press("Control+e");
    const dialog = page.getByRole("dialog", { name: "Edit tags" });
    await dialog.getByRole("textbox", { name: "Title" }).fill("Another Title");
    await dialog.getByRole("button", { name: "Save" }).click();
    await expect(toast(page, "Not changed: a clean-up is being undone")).toBeVisible();
    await expect(dialog).toBeVisible();
    expect(await src()).toBe(playing);
    await expect(report(page).getByRole("heading").first()).toHaveText(/^Undone: Cleaned/, { timeout: 10_000 });
    await report(page).getByRole("button", { name: "Done" }).last().click();
    await dialog.getByRole("button", { name: "Save" }).click();
    await expect(report(page).getByRole("heading").first()).toContainText("Saved the tags of");
  });

  test("a clean-up another device made is said so", async ({ app, page }) => {
    await app.open();
    await readyToClean(app, page);
    await button(page, "Clean 6 files").click();
    await report(page).getByRole("button", { name: "Done" }).last().click();
    await page.evaluate(() => (window.__soundhoodMock.history.at(-1).summary.other_device = true));
    await settingRow(page, "Clean up song files").getByRole("button", { name: "Open" }).click();
    await expect(sheet(page).locator(".LastClean")).toContainText("6 songs, 1/1/2026, made on another device or before a reinstall");
  });

  test("after a run that ended in an error, Last clean-up is read again", async ({ app, page }) => {
    await app.open();
    await readyToClean(app, page);
    const asked = () => page.evaluate(() => window.__soundhoodIpc.calls.filter((c) => c === "clean_last").length);
    const before = await asked();
    await mock(page, () => (window.__soundhoodMock.clean.runError = "internal error: it broke"));
    await button(page, "Clean 6 files").click();
    await expect(sheet(page).locator(".ErrorRow")).toContainText("The clean-up stopped with an error");
    await expect.poll(asked).toBe(before + 1);
  });

  test("a run the host refuses: the sheet stays and says so, nothing is offered to undo", async ({ app, page }) => {
    await app.open();
    await mock(page, () => (window.__soundhoodMock.clean.runError = "a clean-up is running already"));
    await readyToClean(app, page);
    await button(page, "Clean 6 files").click();
    await expect(sheet(page).locator(".ErrorRow")).toContainText("The clean-up stopped with an error");
    await expect(sheet(page).locator(".ErrorRow")).toContainText("a clean-up is running already");
    await expect(report(page)).toHaveCount(0);
    // Writes are free again, and so is the next try.
    await check(app, page);
    await tick(page, AGREE).click();
    await button(page, "Clean 6 files").click();
    await expect(report(page).getByRole("heading").first()).toHaveText("Cleaned 6 songs");
  });

  test("the song that plays is cleaned last, in the same batch, and plays on", async ({ app, page }) => {
    await app.open();
    await openPlaylist(page, "Late Night");
    await playSong(app, page, "Quiet Bloom");
    const rel = await mock(page, () => {
      const c = window.__soundhoodMock.clean;
      const path = document.querySelector("audio").src;
      const at = window.__SOUNDHOOD_FIXTURE__.tracks.find((t) => decodeURIComponent(path).endsWith(t.path));
      const rel = at.path.slice(window.__SOUNDHOOD_FIXTURE__.root.length + 1);
      c.files.push({ rel, kinds: ["comment"] });
      return rel;
    });
    await readyToClean(app, page);
    await button(page, "Clean 7 files").click();
    const r = report(page);
    await expect(r.getByRole("heading").first()).toHaveText("Cleaned 7 songs");
    await expect(r.locator(".BatchRow.is-skipped")).toHaveCount(0);
    const [first, second] = await runs(page);
    expect(first.playing).toBe(`${app.data.root}/${rel}`);
    expect(second).toEqual({ libraryDir: app.data.root, kinds: first.kinds, titles: [], only: [first.playing], batch: "fixture-batch-1" });
    // The player has its song again.
    await expect.poll(() => page.evaluate(() => decodeURIComponent(document.querySelector("audio").src))).toContain("Quiet Bloom");
    // One press takes all seven back.
    await r.getByRole("button", { name: "Undo this batch" }).click();
    await expect(report(page).locator(".BatchRow.is-done")).toHaveCount(7);
  });

  test("it waits for a download, and no download, no undo starts during a run", async ({ app, page }) => {
    await app.open();
    const link = settingLink(page);
    await openSettings(app, page);
    await link.fill("https://www.youtube.com/watch?v=Xk3vQ9pLm2A");
    await link.press("Enter");
    await page.locator(".Sheet").filter({ hasText: "Where should this go?" }).getByRole("button", { name: "Download", exact: true }).click();
    await expect.poll(() => page.evaluate(() => window.__soundhoodMock.downloads.length)).toBe(1);
    await settingRow(page, "Clean up song files").getByRole("button", { name: "Open" }).click();
    await check(app, page);
    await tick(page, AGREE).click();
    await expect(sheet(page)).toContainText("A download is running. Cleaning can start when it has ended.");
    await expect(button(page, "Clean 6 files")).toBeDisabled();
    await emit(page, "ytdlp:done", { code: 1 });
    await expect(button(page, "Clean 6 files")).toBeEnabled();

    // The failed download's Retry is above the sheet: during a run it starts nothing.
    await mock(page, () => (window.__soundhoodMock.clean.holdRun = true));
    await button(page, "Clean 6 files").click();
    await expect(sheet(page).getByRole("progressbar")).toBeVisible();
    await toast(page, "Download failed").getByRole("button", { name: "Retry" }).click();
    await expect(toast(page, "Not started: song files are being cleaned up")).toBeVisible();
    expect(await page.evaluate(() => window.__soundhoodMock.downloads.length)).toBe(1);
    await mock(page, () => window.__soundhoodMock.clean.finish());
    await expect(report(page).getByRole("heading").first()).toHaveText("Cleaned 6 songs");
  });

  test("keyboard: opened, worked and closed without a pointer, the focus goes back", async ({ app, page }) => {
    await app.open();
    await openSettings(app, page);
    const opener = settingRow(page, "Clean up song files").getByRole("button", { name: "Open" });
    await opener.focus();
    await page.keyboard.press("Enter");
    await expect(sheet(page)).toBeVisible();
    // Tab stays in the sheet: its Close, Cancel, Check files, and round again.
    await page.keyboard.press("Tab");
    await expect(sheet(page).getByRole("button", { name: "Close", exact: true })).toBeFocused();
    await page.keyboard.press("Tab");
    await page.keyboard.press("Tab");
    await expect(button(page, "Check files")).toBeFocused();
    await page.keyboard.press("Enter");
    await app.settled();
    await expect(button(page, "Clean 6 files")).toBeVisible();
    // The pressed button went with its page: the focus is still in the sheet.
    await expect.poll(() => focusInside(page)).toBe(true);
    await tick(page, "Comments").focus();
    await page.keyboard.press("Space");
    await expect(tick(page, "Comments")).not.toBeChecked();
    await tick(page, AGREE).focus();
    await page.keyboard.press("Space");
    await expect(tick(page, AGREE)).toBeChecked();
    await page.keyboard.press("Escape");
    await expect(sheet(page)).toHaveCount(0);
    await expect(page.locator(".SettingsSheet")).toBeVisible();
    await expect(opener).toBeFocused();
    expect(await runs(page)).toEqual([]);
  });

  test("Esc during a run stops it, never leaves it running behind", async ({ app, page }) => {
    await app.open();
    await mock(page, () => (window.__soundhoodMock.clean.holdRun = true));
    await readyToClean(app, page);
    await button(page, "Clean 6 files").click();
    await expect(sheet(page).getByRole("progressbar")).toBeVisible();
    // The pressed button went with its page; the sheet takes the focus back.
    await expect.poll(() => focusInside(page)).toBe(true);
    await page.keyboard.press("Escape");
    await expect(report(page).getByRole("heading").first()).toHaveText("Cleaned 1 song, then stopped");
    expect(await mock(page, () => window.__soundhoodMock.clean.stops)).toBe(1);
  });

  test("the test library: only its files, and the sheet says so", async ({ app, page }) => {
    await page.addInitScript(() => {
      window.__soundhoodMock.store.set("fixture_root", window.__soundhoodMock.fixtureRoot);
      window.__soundhoodMock.store.set("library_dir", window.__soundhoodMock.fixtureRoot);
    });
    await app.open();
    await openClean(app, page);
    await expect(sheet(page)).toContainText("The test library is shown: only its files are checked and cleaned.");
    await check(app, page);
    await tick(page, AGREE).click();
    await button(page, "Clean 6 files").click();
    await expect(report(page).getByRole("heading").first()).toHaveText("Cleaned 6 songs");
    const root = await page.evaluate(() => window.__soundhoodMock.fixtureRoot);
    expect((await runs(page))[0].libraryDir).toBe(root);
  });
});

/** The link field in Settings, YouTube. */
function settingLink(page) {
  return page.locator(".SettingsSheet").getByRole("textbox", { name: /link/i });
}
