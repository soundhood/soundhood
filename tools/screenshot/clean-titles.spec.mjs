// "Titles and artists" of "Clean up song files" on the mocked UI: the part that opens, the sure ones and those to check,
// the difference as it is seen and as it is read out, one run with the extras, with titles only or with none; the report,
// the lists at once, Undo; the song that plays; a list of 2,400; 360 px with large text; the keyboard. The rules
// and the writes are the core's own tests (core/src/titles/tests.rs, core/tests/writepath_titles.rs).
import { expect, test } from "./harness.mjs";
import { goTo, openPlaylist, openSettings, playSong, report, row, searchField, settingRow } from "./ui.mjs";

const sheet = (page) => page.locator(".CleanSheet");
const button = (page, name) => sheet(page).getByRole("button", { name, exact: true });
const tick = (page, name) => sheet(page).getByRole("checkbox", { name, exact: true });
const group = (page, name) => sheet(page).getByRole("group", { name, exact: true });
const part = (page) => sheet(page).getByRole("button", { name: /^Titles and artists/ });
const mock = (page, fn, arg) => page.evaluate(fn, arg);
const runs = (page) => mock(page, () => structuredClone(window.__soundhoodMock.clean.runs));
/** The titles and artists as the library has them, by the file's name. */
const named = (page, start) => mock(page, (s) => {
  const t = window.__soundhoodMock.tracks.find((x) => x.name.startsWith(s));
  return [t.title, t.artist];
}, start);

const AGREE = "I understand these files will be rewritten";
const CHECK = "The title looks like artist and song. The artist may only be a channel.";

// Three sure ones and one to check. "Quiet Bloom" holds extras in the mock ("Silver Bloom" and "Paper Comets" too, by test).
const SONGS = [
  { song: "Quiet Bloom", old_title: "Anouk Lirr - Quiet Bloom (Official Video)" },
  { song: "Silver Bloom", old_title: "Silver Bloom | Mira Velloux", old_artist: "MiraVellouxVEVO" },
  { song: "Glass Comets", old_title: "Glass Comets", old_artist: "Orrin Tal Official" },
  { song: "Static Garden", old_title: "Sola Brakke - Static Garden", old_artist: "Nightly Tunes", certain: false, reason: CHECK },
];

const prepare = (page, list = SONGS) => page.addInitScript((songs) => window.__soundhoodMock.clean.video(songs), list);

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

/** Only these songs hold extras, all of the same kinds. */
const extras = (page, names, kinds = ["comment", "encoder"]) =>
  mock(page, ([list, held]) => {
    const { clean, tracks } = window.__soundhoodMock;
    clean.files = tracks.filter((t) => list.some((s) => t.name.startsWith(s))).map((t) => ({ rel: t.rel, kinds: [...held] }));
  }, [names, kinds]);

test.describe("both layouts", { tag: ["@desktop", "@phone"] }, () => {
  test("titles and extras: one choice, one run, one report, one Undo", async ({ app, page }) => {
    await prepare(page);
    await app.open();
    await extras(page, ["Quiet Bloom", "Paper Comets"]);
    await openClean(app, page);
    await expect(sheet(page)).toContainText("It also finds songs that still have the title of their video");
    await check(app, page);
    await expect(sheet(page).getByRole("status")).toHaveText(
      "Checked 50 songs. 2 files hold extra data. 4 songs have a title or artist that came from a video. Untick what should stay.",
    );
    // Closed to begin with, with how many there are.
    await expect(part(page)).toHaveAttribute("aria-expanded", "false");
    await expect(part(page)).toContainText("4 songs, 3 ticked. 1 to check.");
    await expect(group(page, "Sure")).toHaveCount(0);
    // Quiet Bloom has both and counts once: 2 files with extras, 2 more titles.
    await expect(button(page, "Clean 4 files")).toBeDisabled();

    await part(page).click();
    await expect(part(page)).toHaveAttribute("aria-expanded", "true");
    await expect(sheet(page).locator(".TickGroup h3")).toHaveText(["Sure", "Please check"]);
    await expect(group(page, "Sure")).toContainText("3 of 3 ticked.");
    const first = group(page, "Sure").locator(".TickRow", { hasText: "Quiet Bloom" });
    await expect(first.getByRole("checkbox")).toBeChecked();
    // What goes is struck through, the new title stands under it.
    await expect(first.locator(".SettingRow-label")).toHaveText("Anouk Lirr - Quiet Bloom (Official Video)");
    await expect(first.locator(".SettingRow-label .TitleRow-gone")).toHaveText(["Anouk Lirr -", "(Official Video)"]);
    await expect(first.locator(".SettingRow-label .TitleRow-gone").first()).toHaveCSS("text-decoration-line", "line-through");
    await expect(first.locator(".TitleRow-new > [aria-hidden]")).toHaveText("Quiet Bloom");
    await expect(first.locator(".TitleRow-artist")).toHaveCount(0);
    await expect(first.locator(".TitleRow-why")).toHaveCount(0);
    const both = group(page, "Sure").locator(".TickRow", { hasText: "Silver Bloom" });
    await expect(both.locator(".TitleRow-new > [aria-hidden]")).toHaveText("Silver Bloom");
    await expect(both.locator(".TitleRow-artist > [aria-hidden]")).toHaveText("Artist: MiraVellouxVEVO Mira Velloux");
    const artist = group(page, "Sure").locator(".TickRow", { hasText: "Glass Comets" });
    await expect(artist.locator(".TitleRow-new")).toHaveCount(0);
    await expect(artist.locator(".TitleRow-artist > [aria-hidden]")).toHaveText("Artist: Orrin Tal Official Orrin Tal");
    // To check: not ticked, with the reason.
    const doubt = group(page, "Please check").locator(".TickRow");
    await expect(doubt).toHaveCount(1);
    await expect(doubt.getByRole("checkbox")).not.toBeChecked();
    await expect(doubt.locator(".TitleRow-why")).toHaveText(CHECK);

    // One of the sure ones stays as it is; the one to check is taken. A tap anywhere on the row ticks it.
    await artist.getByRole("checkbox").click();
    await doubt.locator(".TitleRow-new").click();
    await expect(part(page)).toContainText("4 songs, 3 ticked. 1 to check.");
    await tick(page, AGREE).click();
    await button(page, "Clean 4 files").click();

    const r = report(page);
    await expect(r.getByRole("heading").first()).toHaveText("Cleaned 4 songs");
    await expect(r.locator(".BatchReport-reasons")).toContainText("Put right the title or artist of 3 songs");
    await expect(r.locator(".BatchReport-reasons")).toContainText("Took out");
    await expect(r.locator(".BatchRow.is-done")).toHaveCount(4);
    await expect(r.locator(".BatchRow", { hasText: "Quiet Bloom" })).toContainText("Title was Anouk Lirr - Quiet Bloom (Official Video). Took out: comment, program name");
    const silver = r.locator(".BatchRow", { hasText: "Silver Bloom" });
    await expect(silver.locator(".BatchRow-main")).toHaveText("Silver Bloom by Mira Velloux");
    await expect(silver.locator(".BatchRow-sub")).toHaveText("Title was Silver Bloom | Mira Velloux, artist was MiraVellouxVEVO");
    const [call] = await runs(page);
    expect(call.kinds).toEqual(["comment", "encoder"]);
    expect(call.titles.map((p) => p.split("/").pop().split(" - ")[0]).sort()).toEqual(["Quiet Bloom", "Silver Bloom", "Static Garden"]);
    expect(await named(page, "Static Garden")).toEqual(["Static Garden", "Sola Brakke"]);
    expect(await named(page, "Glass Comets")).toEqual(["Glass Comets", "Orrin Tal Official"]);

    await r.getByRole("button", { name: "Undo this batch" }).click();
    await expect(report(page).getByRole("heading").first()).toHaveText(/^Undone: Cleaned the title of (Quiet Bloom|Silver Bloom|Static Garden) and 3 more$/);
    await expect(report(page).locator(".BatchRow.is-done")).toHaveCount(4);
    expect(await named(page, "Quiet Bloom")).toEqual(["Anouk Lirr - Quiet Bloom (Official Video)", "Anouk Lirr"]);
    expect(await named(page, "Silver Bloom")).toEqual(["Silver Bloom | Mira Velloux", "MiraVellouxVEVO"]);
    expect(await mock(page, () => window.__soundhoodMock.clean.files.every((f) => f.kinds.length === 2))).toBe(true);
    expect(await mock(page, () => window.__soundhoodMock.history.length)).toBe(0);
  });

  test("titles only: the part is open, the run takes no extras, and the lists and the search have the new titles at once", async ({ app, page }) => {
    await prepare(page);
    await app.open();
    await extras(page, []);
    const scans = () => mock(page, () => window.__soundhoodIpc.calls.filter((c) => c === "scan_music_folder").length);
    const scanned = await scans();
    await openClean(app, page);
    await check(app, page);
    await expect(sheet(page).getByRole("status")).toHaveText("Checked 50 songs. 4 songs have a title or artist that came from a video. Untick what should stay.");
    await expect(part(page)).toHaveAttribute("aria-expanded", "true");
    await expect(sheet(page).locator(".CleanKinds")).toHaveCount(0);
    // The warning stands: these files are rewritten too.
    await expect(sheet(page)).toContainText("The song files are rewritten.");
    await expect(sheet(page)).toContainText("Make a backup of your music folder first.");
    await tick(page, AGREE).click();
    await button(page, "Clean 3 files").click();
    const r = report(page);
    await expect(r.getByRole("heading").first()).toHaveText("Cleaned 3 songs");
    await expect(r.locator(".BatchReport-reasons")).toHaveText("Put right the title or artist of 3 songs");
    expect((await runs(page))[0].kinds).toEqual([]);
    await r.getByRole("button", { name: "Done" }).last().click();
    // Last clean-up has it.
    await settingRow(page, "Clean up song files").getByRole("button", { name: "Open" }).click();
    await expect(sheet(page).locator(".LastClean")).toContainText("3 songs");
    await button(page, "Cancel").click();
    await page.locator(".SettingsSheet").getByRole("button", { name: "Close", exact: true }).click();

    // Without reading the folder again.
    expect(await scans()).toBe(scanned);
    await openPlaylist(page, "Late Night");
    await expect(row(page, "Quiet Bloom").locator(".TrackRow-title")).toHaveText("Quiet Bloom");
    await page.keyboard.press("1");
    await searchField(page).fill("official video");
    await expect(row(page, "Quiet Bloom")).toHaveCount(0);
    await searchField(page).fill("quiet bloom");
    await expect(row(page, "Quiet Bloom").first()).toBeVisible();
  });

  test("the artist's page that is open goes along with its songs, and comes back with Undo", async ({ app, page }) => {
    await prepare(page, SONGS.slice(1, 2));
    // Nobody else in the library has the new name.
    await page.addInitScript(() => (window.__soundhoodMock.clean.titles[0].artist = "Nell Ode"));
    await app.open();
    await extras(page, []);
    await goTo(page, "Artists");
    await page.locator(".ListRow", { hasText: "MiraVellouxVEVO" }).filter({ visible: true }).first().click();
    const heading = page.locator(".ScreenHeader h1").filter({ visible: true });
    await expect(heading).toHaveText("MiraVellouxVEVO");
    await openClean(app, page);
    await check(app, page);
    await tick(page, AGREE).click();
    await button(page, "Clean 1 file").click();
    await expect(report(page).getByRole("heading").first()).toHaveText("Cleaned 1 song");
    await expect(heading).toHaveText("Nell Ode");
    await expect(row(page, "Silver Bloom")).toHaveCount(1);
    await report(page).getByRole("button", { name: "Undo this batch" }).click();
    await expect(heading).toHaveText("MiraVellouxVEVO");
    await expect(page.getByText("No songs here")).toHaveCount(0);
  });

  test("ticks set by hand outlive Esc and a tap beside the sheet; Cancel lets go of them", async ({ app, page }) => {
    await prepare(page);
    await app.open();
    await extras(page, []);
    await openClean(app, page);
    await check(app, page);
    // Nothing ticked by hand: closed is closed.
    await page.keyboard.press("Escape");
    await expect(sheet(page)).toHaveCount(0);
    const reopen = () => settingRow(page, "Clean up song files").getByRole("button", { name: "Open" }).click();
    await reopen();
    await expect(button(page, "Check files")).toBeVisible();
    await check(app, page);
    await group(page, "Please check").getByRole("checkbox").click();
    await tick(page, AGREE).click();
    for (const leave of [() => page.keyboard.press("Escape"), () => page.locator(".Backdrop").last().click({ position: { x: 5, y: 5 } })]) {
      await leave();
      await expect(sheet(page)).toHaveCount(0);
      await reopen();
      await expect(part(page)).toContainText("4 songs, 4 ticked.");
      // Agreed to again each time.
      await expect(tick(page, AGREE)).not.toBeChecked();
    }
    await button(page, "Cancel").click();
    await reopen();
    await expect(button(page, "Check files")).toBeVisible();
    await check(app, page);
    await expect(part(page)).toContainText("4 songs, 3 ticked.");
  });

  test("nothing to put right: no such part; unticked all, nothing to agree to", async ({ app, page }) => {
    await app.open();
    await openClean(app, page);
    await check(app, page);
    await expect(part(page)).toHaveCount(0);
    await expect(sheet(page).getByRole("status")).not.toContainText("video");
    await button(page, "Cancel").click();

    await mock(page, () => {
      const { clean, tracks } = window.__soundhoodMock;
      const t = tracks.find((x) => x.title === "Quiet Bloom");
      clean.files = [];
      clean.titles = [{ path: t.rel, old_title: t.title, old_artist: t.artist, title: "Bloom", artist: t.artist, certain: true, reason: "" }];
    });
    await settingRow(page, "Clean up song files").getByRole("button", { name: "Open" }).click();
    await check(app, page);
    await group(page, "Sure").getByRole("checkbox").click();
    await expect(button(page, "Clean 0 files")).toBeDisabled();
    await expect(tick(page, AGREE)).toBeDisabled();
    await group(page, "Sure").getByRole("checkbox").click();
    await expect(button(page, "Clean 1 file")).toBeDisabled();
    await tick(page, AGREE).click();
    await expect(button(page, "Clean 1 file")).toBeEnabled();
  });

  test("Tick all and Untick all take one group", async ({ app, page }) => {
    await prepare(page);
    await app.open();
    await extras(page, []);
    await openClean(app, page);
    await check(app, page);
    await group(page, "Sure").getByRole("button", { name: "Untick all in Sure" }).click();
    await expect(group(page, "Sure")).toContainText("0 of 3 ticked.");
    await expect(button(page, "Clean 0 files")).toBeDisabled();
    await group(page, "Please check").getByRole("button", { name: "Tick all in Please check" }).click();
    await expect(part(page)).toContainText("4 songs, 1 ticked.");
    await group(page, "Sure").getByRole("button", { name: "Tick all in Sure" }).click();
    await expect(button(page, "Clean 4 files")).toBeVisible();
    await group(page, "Please check").getByRole("button", { name: "Untick all in Please check" }).click();
    await expect(button(page, "Clean 3 files")).toBeVisible();
  });

  test("2,400 songs: the list opens at once, shows more on request, and the whole group is taken", async ({ app, page }) => {
    await app.open();
    await mock(page, () => {
      const { clean } = window.__soundhoodMock;
      clean.files = [];
      clean.titles = Array.from({ length: 2400 }, (_, i) => ({
        path: `Downloads/Song ${i} - Someone.m4a`,
        old_title: `Someone - Song ${i} (Official Video)`,
        old_artist: "Someone",
        title: `Song ${i}`,
        artist: "Someone",
        certain: true,
        reason: "The artist is in the title too.",
      }));
    });
    await openClean(app, page);
    await check(app, page);
    const rows = group(page, "Sure").locator(".TickRow");
    await expect(rows).toHaveCount(50);
    const more = group(page, "Sure").getByRole("button", { name: "Show more of Sure" });
    await expect(more).toHaveText("Show 50 more of 2400 songs");
    await more.click();
    await expect(rows).toHaveCount(100);
    // The focus is on the first new row.
    await expect(rows.nth(50).getByRole("checkbox")).toBeFocused();
    for (const n of [200, 400, 800, 1600, 2400]) {
      await more.click();
      await expect(rows).toHaveCount(n);
    }
    await expect(more).toHaveCount(0);
    await expect(rows.nth(1600).getByRole("checkbox")).toBeFocused();
    // With all of them shown one tick is still quick: only its own row is drawn again.
    const drawn = await page.evaluate(async () => {
      const list = [...document.querySelectorAll(".CleanTitles .TickRow")];
      let touched = 0;
      const seen = new MutationObserver((ms) => (touched += new Set(ms.map((m) => m.target.closest?.(".TickRow"))).size));
      for (const el of list) seen.observe(el, { subtree: true, attributes: true, childList: true });
      list[2300].querySelector(".Checkbox").click();
      await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
      seen.disconnect();
      return touched;
    });
    expect(drawn).toBe(1);
    await expect(part(page)).toContainText("2400 songs, 2399 ticked.");
    await group(page, "Sure").getByRole("button", { name: "Tick all in Sure" }).click();
    await tick(page, AGREE).click();
    await button(page, "Clean 2400 files").click();
    const r = report(page);
    await expect(r.getByRole("heading").first()).toHaveText("Cleaned 2400 songs");
    await expect(r.locator(".BatchReport-reasons")).toContainText("Put right the title or artist of 2400 songs");
    expect((await runs(page))[0].titles).toHaveLength(2400);
  });

  test("nothing is cut off at 360 px and with large text", async ({ app, page }) => {
    const { height } = page.viewportSize();
    await page.setViewportSize({ width: 360, height });
    await page.addInitScript(() => window.__soundhoodMock.store.set("text_scale", 1.3));
    const long = "Averyveryverylongsongtitlewithoutanyspaceinitatallthatcannotbebrokenanywhere";
    await prepare(page, [...SONGS.slice(1), { song: "Quiet Bloom", old_title: `${long} - Quiet Bloom (Official Music Video) [4K Remastered Upload]`, old_artist: long, certain: false, reason: CHECK }]);
    await app.open();
    await openClean(app, page);
    await check(app, page);
    await part(page).click();
    const fits = await page.evaluate(() => {
      const box = document.querySelector(".CleanSheet");
      const wide = [...box.querySelectorAll("*")].filter((el) => el.scrollWidth > el.clientWidth + 1 && getComputedStyle(el).overflowX !== "visible" && !el.matches(".visually-hidden"));
      const out = [...box.querySelectorAll("button, .SettingRow-label, .SettingRow-help, .TitleRow-new, .TitleRow-artist, p, h3")].filter((el) => {
        const r = el.getBoundingClientRect();
        return r.width > 0 && (r.left < -0.5 || r.right > window.innerWidth + 0.5);
      });
      return { wide: wide.map((el) => el.className), out: out.map((el) => el.textContent) };
    });
    expect(fits).toEqual({ wide: [], out: [] });
    const box = group(page, "Please check").getByRole("checkbox").first();
    await box.scrollIntoViewIfNeeded();
    const hit = await group(page, "Please check").locator(".TickRow").first().boundingBox();
    expect(hit.height).toBeGreaterThanOrEqual(44);
  });

  test("Stop: the songs it did not reach are still offered", async ({ app, page }) => {
    await prepare(page);
    await app.open();
    await extras(page, []);
    await mock(page, () => (window.__soundhoodMock.clean.holdRun = true));
    await openClean(app, page);
    await check(app, page);
    await tick(page, AGREE).click();
    await button(page, "Clean 3 files").click();
    await sheet(page).locator(".Sheet-foot").getByRole("button", { name: "Stop" }).click();
    const r = report(page);
    await expect(r.getByRole("heading").first()).toHaveText("Cleaned 1 song, then stopped");
    await expect(r.locator(".BatchReport-reasons")).toContainText("Put right the title or artist of 1 song");
    await r.getByRole("button", { name: "Done" }).last().click();
    await mock(page, () => (window.__soundhoodMock.clean.holdRun = false));
    await settingRow(page, "Clean up song files").getByRole("button", { name: "Open" }).click();
    await check(app, page);
    await expect(part(page)).toContainText("3 songs, 2 ticked. 1 to check.");
  });

  test("a title that changed since is left alone and named; one the host does not know ends the run", async ({ app, page }) => {
    await prepare(page);
    await app.open();
    await extras(page, []);
    await openClean(app, page);
    await check(app, page);
    const why = "the title changed since the check, so it was left alone";
    await mock(page, (reason) => {
      const { clean } = window.__soundhoodMock;
      clean.skipped = { [clean.titles[0].path]: reason };
    }, why);
    await tick(page, AGREE).click();
    await button(page, "Clean 3 files").click();
    const r = report(page);
    await expect(r.getByRole("heading").first()).toHaveText("Cleaned 2 songs");
    await expect(r.locator(".BatchRow.is-skipped")).toHaveCount(1);
    await expect(r.locator(".BatchReport-reasons")).toContainText(`1 skipped: ${why}`);
    await r.getByRole("button", { name: "Done" }).last().click();

    // The app was started again since the check, as the host says it.
    await mock(page, () => {
      const { clean } = window.__soundhoodMock;
      clean.skipped = {};
      clean.runError = "The titles have to be checked again first";
    });
    await settingRow(page, "Clean up song files").getByRole("button", { name: "Open" }).click();
    await check(app, page);
    await tick(page, AGREE).click();
    await button(page, "Clean 1 file").click();
    await expect(sheet(page).locator(".ErrorRow")).toContainText("The titles have to be checked again first");
    await expect(sheet(page).locator(".ErrorRow")).toContainText("Check files again");
  });
});

test.describe("desktop layout (platform windows)", { tag: "@desktop" }, () => {
  test("the song that plays gets its title last, in the same batch, and shows it while it plays on", async ({ app, page }) => {
    await prepare(page);
    await app.open();
    await extras(page, []);
    await openPlaylist(page, "Late Night");
    await playSong(app, page, "Quiet Bloom");
    const overlay = () => page.evaluate(() => navigator.mediaSession.metadata.title);
    expect(await overlay()).toBe("Anouk Lirr - Quiet Bloom (Official Video)");
    await openClean(app, page);
    await check(app, page);
    await tick(page, AGREE).click();
    await button(page, "Clean 3 files").click();
    const r = report(page);
    await expect(r.getByRole("heading").first()).toHaveText("Cleaned 3 songs");
    await expect(r.locator(".BatchRow.is-skipped")).toHaveCount(0);
    const [first, second] = await runs(page);
    expect(second).toEqual({ ...first, playing: undefined, only: [first.playing], batch: "fixture-batch-1" });
    expect(second.titles).toHaveLength(3);
    await expect.poll(() => page.evaluate(() => decodeURIComponent(document.querySelector("audio").src))).toContain("Quiet Bloom");
    await expect(page.locator(".PlayerBar")).toContainText("Quiet Bloom");
    await expect(page.locator(".PlayerBar")).not.toContainText("Official Video");
    await expect.poll(overlay).toBe("Quiet Bloom");
    // One press takes all three back, and the player follows.
    await r.getByRole("button", { name: "Undo this batch" }).click();
    await expect(report(page).locator(".BatchRow.is-done")).toHaveCount(3);
    await expect.poll(overlay).toBe("Anouk Lirr - Quiet Bloom (Official Video)");
  });

  test("ticks that were kept go when the library changed meanwhile", async ({ app, page }) => {
    await prepare(page);
    await app.open();
    await extras(page, []);
    await openClean(app, page);
    await check(app, page);
    await group(page, "Please check").getByRole("checkbox").click();
    await page.keyboard.press("Escape");
    await expect(sheet(page)).toHaveCount(0);
    await page.locator(".SettingsSheet").getByRole("button", { name: "Close", exact: true }).click();
    await goTo(page, "Folders");
    await page.locator(".ListRow", { hasText: "Downloads" }).filter({ visible: true }).first().click();
    await page.locator(".TrackRow").filter({ visible: true }).first().click({ button: "right" });
    await page.getByRole("menuitem", { name: "Delete" }).click();
    await page.getByRole("dialog").getByRole("button", { name: /^Delete/ }).click();
    await page.getByRole("button", { name: "Done" }).last().click();
    await openClean(app, page);
    await expect(button(page, "Check files")).toBeVisible();
  });

  test("keyboard and screen reader: the part, the groups and the rows are read out and worked without a pointer", async ({ app, page }) => {
    await prepare(page);
    await app.open();
    await openClean(app, page);
    await check(app, page);
    await part(page).focus();
    await page.keyboard.press("Enter");
    await expect(part(page)).toHaveAttribute("aria-expanded", "true");
    const opened = await part(page).getAttribute("aria-controls");
    await expect(page.locator(`[id="${opened}"]`)).toBeVisible();
    // Tab goes on to the group's button and to its rows.
    await page.keyboard.press("Tab");
    await expect(group(page, "Sure").getByRole("button", { name: "Untick all in Sure" })).toBeFocused();
    await page.keyboard.press("Tab");
    const box = tick(page, "Anouk Lirr - Quiet Bloom (Official Video)");
    await expect(group(page, "Sure").getByRole("checkbox").first()).toBeFocused();
    await expect(box).toHaveAccessibleDescription("New title: Quiet Bloom.");
    await expect(tick(page, "Silver Bloom | Mira Velloux")).toHaveAccessibleDescription("New title: Silver Bloom. Artist now: MiraVellouxVEVO. New artist: Mira Velloux.");
    await expect(tick(page, "Sola Brakke - Static Garden")).toHaveAccessibleDescription(`New title: Static Garden. Artist now: Nightly Tunes. New artist: Sola Brakke. ${CHECK}`);
    await box.focus();
    await page.keyboard.press("Space");
    await expect(box).not.toBeChecked();
    await expect(box).toBeFocused();
    await part(page).focus();
    await page.keyboard.press("Space");
    await expect(group(page, "Sure")).toHaveCount(0);
    await expect(part(page)).toContainText("4 songs, 2 ticked. 1 to check.");
  });
});
