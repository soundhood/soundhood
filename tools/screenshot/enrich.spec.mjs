// "Enrich songs" and "Clean up and enrich new downloads" on the mocked UI: the switches (off says so and offers them), the
// choice with counts and time, genres and the list they show in, the lookup (Stop, offline, closed and gone on, an error), the results in three
// groups, the writes (what is left alone, the song that plays last and in the same change, Stop), the report
// and its undo, results after a restart, nothing found; a download with and without the setting; what waits for
// what; the keyboard and the focus; 360 px and large text. The host's side (mock-enrich.mjs) is core/CONTRACT.md's;
// what is asked and what the files look like is the core's and the host's own tests.
import { expect, test } from "./harness.mjs";
import { closeSettings, goTo, openPlaylist, openSettings, playSong, report, settingRow } from "./ui.mjs";

const sheet = (page) => page.locator(".EnrichSheet");
const button = (page, name) => sheet(page).getByRole("button", { name, exact: true });
const tick = (page, name) => sheet(page).getByRole("checkbox", { name, exact: true });
const group = (page, name) => sheet(page).getByRole("group", { name, exact: true });
const toast = (page, text) => page.locator(".Toast").filter({ hasText: text }).last();
const sw = (page, name) => page.locator(".SettingsSheet").getByRole("switch", { name, exact: true });
/** Reads or changes window.__soundhoodMock.enrich. */
const mock = (page, fn, arg) => page.evaluate(fn, arg);
const state = (page, field) => page.evaluate((f) => structuredClone(window.__soundhoodMock.enrich[f]), field);
const storeOf = (page) => page.evaluate(() => Object.fromEntries(window.__soundhoodMock.store));
const emit = (page, event, payload) => page.evaluate(([e, p]) => window.__soundhoodEmit(e, p), [event, payload]);
const focusInside = (page) => page.evaluate(() => !!document.activeElement?.closest(".EnrichSheet"));

/** The app with Online lookups on (and more of the store). */
async function open(app, page, more = {}) {
  await page.addInitScript((values) => {
    for (const [k, v] of Object.entries(values)) window.__soundhoodMock.store.set(k, v);
  }, { online_lookups: true, ...more });
  await app.open();
}

async function openEnrich(app, page) {
  await openSettings(app, page);
  await settingRow(page, "Enrich songs").getByRole("button", { name: "Open" }).click();
  await expect(sheet(page)).toBeVisible();
  await app.settled();
}

async function lookUp(app, page) {
  await button(page, "Start").click();
  await expect(sheet(page).locator(".TickGroup").first()).toBeVisible();
  await app.settled();
}

/** The titles of the fixture songs the mock finds something for. */
const titles = (page) => page.evaluate(() => window.__soundhoodMock.enrich.finds.map((s) => `${s.title} - ${s.artist}`));
const paths = (page) => page.evaluate(() => window.__soundhoodMock.enrich.finds.map((s) => s.path));

test.describe("both layouts", { tag: ["@desktop", "@phone"] }, () => {
  test("choose, look up, see what was found and why, write what is ticked, undo", async ({ app, page }) => {
    await open(app, page);
    await openEnrich(app, page);
    await expect(sheet(page).getByRole("heading", { name: "Enrich songs" })).toBeVisible();
    await expect(sheet(page)).toContainText("Nothing is changed until you say so.");
    await expect(sheet(page)).toContainText("A year of 1900 or older");
    for (const name of ["Titles and artists", "Release year", "Album", "Genre", "Lyrics"]) await expect(tick(page, name)).toBeChecked();
    await expect(tick(page, "Also show years that differ from mine")).not.toBeChecked();
    const help = sheet(page).locator(".EnrichChoice .SettingRow-help");
    await expect(help.nth(0)).toContainText("No song seems to need it.");
    await expect(help.nth(1)).toContainText("28 songs have none.");
    await expect(help.nth(3)).toContainText("18 songs have none.");
    await expect(help.nth(4)).toHaveText("One genre per song, such as Rock or Jazz, from MusicBrainz. Every song has a genre.");
    await expect(help.nth(5)).toContainText("48 songs have none.");
    // 28 songs on 2 albums at 2.2 seconds, 48 at 1.5.
    await expect(sheet(page)).toContainText("About 2 minutes, at the pace the services allow.");
    await tick(page, "Also show years that differ from mine").click();
    await expect(sheet(page)).toContainText("About 3 minutes");

    await lookUp(app, page);
    expect(await state(page, "starts")).toEqual([{ libraryDir: app.data.root, names: true, years: true, albums: true, genres: true, lyrics: true, recheck: true }]);
    await expect(sheet(page).getByRole("status").first()).toHaveText("Found something for 5 songs. Nothing is changed yet.");
    await expect(sheet(page).locator(".TickGroup h3")).toHaveText(["Sure", "Please check", "Different from yours"]);
    const [a, b, c, d, e] = await titles(page);
    await expect(group(page, "Sure").locator(".TickRow .SettingRow-label")).toHaveText([a, b, c, d]);
    await expect(group(page, "Sure").locator(".TickRow").first()).toContainText("Year 1998");
    await expect(group(page, "Sure").locator(".TickRow").first()).toContainText("Album: A Found Album");
    await expect(group(page, "Sure").locator(".TickRow").first()).toContainText("Lyrics that follow the song");
    await expect(group(page, "Sure").locator(".TickRow").first()).toContainText("One recording, on an album from 1998.");
    await expect(group(page, "Sure").locator(".TickRow").nth(1)).toContainText("Year 2004 in place of 1900, which cannot be right");
    await expect(group(page, "Sure").locator(".TickRow").nth(2)).toContainText("Lyrics without times");
    await expect(group(page, "Please check").locator(".TickRow")).toContainText(["The length is 3 seconds off."]);
    await expect(group(page, "Different from yours").locator(".TickRow")).toContainText(["Year: yours 2012, found 1979"]);
    for (const box of await group(page, "Sure").getByRole("checkbox").all()) await expect(box).toBeChecked();
    for (const name of ["Please check", "Different from yours"]) {
      for (const box of await group(page, name).getByRole("checkbox").all()) await expect(box).not.toBeChecked();
    }
    await expect(group(page, "Sure")).toContainText("4 of 4 ticked.");
    await expect(button(page, "Enrich 4 songs")).toBeEnabled();

    // A song in two groups counts once; a tap on the row ticks it.
    await group(page, "Please check").getByRole("checkbox", { name: d }).click();
    await expect(button(page, "Enrich 4 songs")).toBeEnabled();
    await group(page, "Different from yours").locator(".SettingRow-label", { hasText: e }).click();
    await expect(button(page, "Enrich 5 songs")).toBeEnabled();
    await group(page, "Sure").getByRole("button", { name: "Untick all in Sure" }).click();
    await expect(button(page, "Enrich 2 songs")).toBeEnabled();
    await group(page, "Sure").getByRole("button", { name: "Tick all in Sure" }).click();
    await group(page, "Sure").getByRole("checkbox", { name: c }).click();
    await button(page, "Enrich 4 songs").click();

    const r = report(page);
    await expect(r.getByRole("heading").first()).toHaveText("Enriched 4 songs");
    await expect(sheet(page)).toHaveCount(0);
    await expect(r.locator(".BatchRow.is-done")).toHaveCount(4);
    await expect(r.locator(".BatchRow.is-done").first()).toContainText("Added: year 1998, album A Found Album, lyrics");
    await expect(r.locator(".BatchReport-reasons")).toContainText("Added 4 years, 1 album and lyrics for 2 songs");
    await expect(r.locator(".BatchReport-reasons")).toContainText("What you did not tick is still there");
    const [call] = await state(page, "applies");
    const p = await paths(page);
    expect(call.libraryDir).toBe(app.data.root);
    expect(call.playing).toBe(null);
    expect(call.picks).toEqual([
      { path: p[0], names: false, year: true, album: true, genre: false, lyrics: true },
      { path: p[1], names: false, year: true, album: false, genre: false, lyrics: false },
      { path: p[3], names: false, year: true, album: false, genre: false, lyrics: true },
      { path: p[4], names: false, year: true, album: false, genre: false, lyrics: false },
    ]);
    const yearOf = (rel) => mock(page, (x) => window.__soundhoodMock.tracks.find((t) => t.rel === x).year, rel);
    expect(await yearOf(p[4])).toBe(1979);

    await r.getByRole("button", { name: "Undo this batch" }).click();
    await expect(report(page).getByRole("heading").first()).toHaveText(/^Undone: Enriched .* and 3 more$/);
    expect(await yearOf(p[1])).not.toBe(2004);
    expect(await mock(page, () => window.__soundhoodMock.history.length)).toBe(0);
  });

  test("off: the sheet says so and has the switch; nothing is asked", async ({ app, page }) => {
    await app.open();
    await openEnrich(app, page);
    await expect(sheet(page)).toContainText("Online lookups are off, so nothing can be looked up.");
    await expect(sheet(page)).toContainText("Sends a song's title, artist, album and length to musicbrainz.org and lrclib.net, which also see your internet address.");
    await expect(button(page, "Start")).toBeDisabled();
    await sheet(page).getByRole("switch", { name: "Online lookups" }).click();
    await expect(button(page, "Start")).toBeEnabled();
    expect((await storeOf(page)).online_lookups).toBe(true);
    expect(await state(page, "starts")).toEqual([]);
    await lookUp(app, page);
    expect(await state(page, "starts")).toHaveLength(1);
  });

  // Owner, 2026-12-02: once on, the switch was gone from the sheet, also after Cancel.
  test("the switch stays in its place and can be turned off again, also after Cancel and coming back", async ({ app, page }) => {
    await app.open();
    await openEnrich(app, page);
    const here = sheet(page).getByRole("switch", { name: "Online lookups" });
    // The sheet has come up: measured while it still moves, the place would differ.
    await page.waitForFunction(() => !document.getAnimations().some((x) => x.playState === "running" && x.effect?.getComputedTiming().endTime < Infinity));
    const place = await here.boundingBox();
    await here.click();
    await expect(here).toHaveAttribute("aria-checked", "true");
    await expect(sheet(page)).toContainText("Online lookups are on. You can turn them off here or in Settings.");
    expect(await here.boundingBox()).toEqual(place);
    await button(page, "Cancel").click();
    await settingRow(page, "Enrich songs").getByRole("button", { name: "Open" }).click();
    await expect(here).toHaveAttribute("aria-checked", "true");
    await here.click();
    await expect(here).toHaveAttribute("aria-checked", "false");
    await expect(button(page, "Start")).toBeDisabled();
    expect((await storeOf(page)).online_lookups).toBe(false);
    expect(await state(page, "starts")).toEqual([]);
  });

  test("the switches in Settings: all off on a new install, the services under the main one", async ({ app, page }) => {
    await app.open();
    await openSettings(app, page);
    await expect(sw(page, "Online lookups")).toHaveAttribute("aria-checked", "false");
    await expect(sw(page, "MusicBrainz")).toHaveCount(0);
    await expect(settingRow(page, "Online lookups")).toContainText("Nothing is sent while this is off.");
    await sw(page, "Online lookups").click();
    await expect(sw(page, "MusicBrainz")).toHaveAttribute("aria-checked", "true");
    await expect(sw(page, "LRCLIB")).toHaveAttribute("aria-checked", "true");
    await expect(sw(page, "Clean up and enrich new downloads")).toHaveAttribute("aria-checked", "false");
    await sw(page, "LRCLIB").click();
    await sw(page, "Clean up and enrich new downloads").click();
    expect(await storeOf(page)).toMatchObject({ online_lookups: true, lookups_lrclib: false, enrich_new_downloads: true });
    // A service that is off is off in the sheet too, and not counted in the time.
    await settingRow(page, "Enrich songs").getByRole("button", { name: "Open" }).click();
    await expect(tick(page, "Lyrics")).toBeDisabled();
    await expect(sheet(page)).toContainText("LRCLIB is off in Settings.");
    await expect(sheet(page)).toContainText("About 1 minute,");
    await button(page, "Cancel").click();
    await sw(page, "Online lookups").click();
    await expect(sw(page, "Clean up and enrich new downloads")).toHaveCount(0);
    expect(await storeOf(page)).toMatchObject({ online_lookups: false, lookups_lrclib: false, enrich_new_downloads: true });
  });

  test("nothing to look up with no tick; nothing found says so", async ({ app, page }) => {
    await open(app, page);
    await openEnrich(app, page);
    for (const name of ["Release year", "Album", "Genre", "Lyrics"]) await tick(page, name).click();
    await expect(tick(page, "Also show years that differ from mine")).toBeDisabled();
    await expect(sheet(page)).toContainText("Nothing to look up with these ticks.");
    await expect(button(page, "Start")).toBeDisabled();
    await tick(page, "Lyrics").click();
    await mock(page, () => {
      window.__soundhoodMock.enrich.finds = [];
      window.__soundhoodMock.enrich.left = [{ name: "online only, not on this device", files: 2, path: "a.mp3" }];
    });
    await button(page, "Start").click();
    await expect(sheet(page)).toContainText("Nothing new found");
    await expect(sheet(page)).toContainText("A wrong answer would be worse than none.");
    await expect(sheet(page)).toContainText("2 files not looked at: online only, not on this device");
    await expect(sheet(page).getByRole("checkbox")).toHaveCount(0);
    await button(page, "Done").click();
    await expect(sheet(page)).toHaveCount(0);
  });

  test("offline: said where it is, with what was found until then", async ({ app, page }) => {
    await open(app, page);
    await mock(page, () => (window.__soundhoodMock.enrich.stopped = { code: "offline", text: "No internet connection: MusicBrainz cannot be reached." }));
    await openEnrich(app, page);
    await lookUp(app, page);
    await expect(sheet(page)).toContainText("No internet connection: MusicBrainz cannot be reached.");
    await expect(sheet(page)).toContainText("36 songs not looked up yet. You can go on at any time: what is known is not asked again.");
    await expect(button(page, "Enrich 1 song")).toBeEnabled();
    // Nothing has to be written or discarded first; the same is asked for again.
    await mock(page, () => (window.__soundhoodMock.enrich.stopped = null));
    await button(page, "Go on looking up").click();
    await expect(button(page, "Enrich 4 songs")).toBeEnabled();
    const asked = await state(page, "starts");
    expect(asked).toHaveLength(2);
    expect(asked[1]).toEqual(asked[0]);
    expect(await state(page, "dismissed")).toBe(0);
    await expect(button(page, "Go on looking up")).toHaveCount(0);
  });

  test("a lookup can be stopped and gone on with; an error is said where it happened", async ({ app, page }) => {
    await open(app, page);
    await mock(page, () => {
      window.__soundhoodMock.enrich.holdLookup = true;
      window.__soundhoodMock.enrich.startError = "a lookup is running already";
    });
    await openEnrich(app, page);
    await button(page, "Start").click();
    await expect(sheet(page).locator(".ErrorRow")).toContainText("The lookup did not start");
    await expect(sheet(page).locator(".ErrorRow")).toContainText("a lookup is running already");
    await expect(button(page, "Start")).toBeEnabled();
    await button(page, "Start").click();
    await expect(sheet(page).getByRole("progressbar")).toHaveAttribute("aria-valuenow", "12");
    await expect(sheet(page)).toContainText("12 of 48 songs to look up. Found so far: 1 year, 1 album and lyrics for 1 song");
    await expect(sheet(page)).toContainText("Looking up. Nothing is changed.");
    await button(page, "Stop").click();
    await expect(sheet(page)).toContainText("Stopped. What was found so far is kept.");
    await expect(button(page, "Enrich 1 song")).toBeEnabled();
    expect(await state(page, "stops")).toBe(1);
    // Going on: the results are put aside, the same choice again.
    await mock(page, () => (window.__soundhoodMock.enrich.holdLookup = false));
    await button(page, "Discard results").click();
    await expect(button(page, "Start")).toBeEnabled();
    expect(await state(page, "dismissed")).toBe(1);
    await lookUp(app, page);
    await expect(button(page, "Enrich 4 songs")).toBeEnabled();
  });

  test("a lookup goes on when the sheet closes, and says when it is done", async ({ app, page }) => {
    await open(app, page);
    await mock(page, () => (window.__soundhoodMock.enrich.holdLookup = true));
    await openEnrich(app, page);
    await button(page, "Start").click();
    await expect(sheet(page).getByRole("progressbar")).toBeVisible();
    await sheet(page).locator(".Sheet-foot").getByRole("button", { name: "Close" }).click();
    await expect(sheet(page)).toHaveCount(0);
    await expect(toast(page, "The lookup goes on. A message says when it is done.")).toBeVisible();
    expect(await state(page, "stops")).toBe(0);
    await expect(settingRow(page, "Enrich songs")).toContainText("Looking up: 12 of 48 songs");
    // Opened again it shows how far it is.
    await settingRow(page, "Enrich songs").getByRole("button", { name: "Open" }).click();
    await expect(sheet(page).getByRole("progressbar")).toHaveAttribute("aria-valuenow", "12");
    await sheet(page).locator(".Sheet-foot").getByRole("button", { name: "Close" }).click();
    await closeSettings(page);
    await mock(page, () => window.__soundhoodMock.enrich.finish());
    const done = toast(page, "Lookup done: found 3 years, 1 album and lyrics for 3 songs");
    await expect(done).toBeVisible();
    await page.waitForTimeout(500); // a toast's action waits out a press that was meant for something else
    await done.getByRole("button", { name: "Show" }).click();
    await expect(sheet(page).locator(".TickGroup h3")).toHaveText(["Sure", "Please check"]);
    await expect(button(page, "Enrich 4 songs")).toBeEnabled();
  });

  test("results wait until they are written or discarded, also after a restart", async ({ app, page }) => {
    await open(app, page);
    await openEnrich(app, page);
    await lookUp(app, page);
    await sheet(page).getByRole("button", { name: "Close", exact: true }).first().click();
    await expect(sheet(page)).toHaveCount(0);
    await settingRow(page, "Enrich songs").getByRole("button", { name: "Open" }).click();
    await expect(button(page, "Enrich 4 songs")).toBeVisible();
    expect(await state(page, "starts")).toHaveLength(1);

    await page.addInitScript(() => (window.__soundhoodMock.enrich.waiting = true));
    await app.open();
    await openEnrich(app, page);
    await expect(sheet(page)).toContainText("From the lookup before the app was closed.");
    await expect(sheet(page).locator(".TickGroup h3")).toHaveText(["Sure", "Please check", "Different from yours"]);
    expect(await state(page, "starts")).toEqual([]);
    await button(page, "Discard results").click();
    await expect(button(page, "Start")).toBeEnabled();
    await button(page, "Cancel").click();
    await settingRow(page, "Enrich songs").getByRole("button", { name: "Open" }).click();
    await app.settled();
    await expect(button(page, "Start")).toBeEnabled();
  });

  test("what is left alone is named: a field changed meanwhile, a lyrics file that is there", async ({ app, page }) => {
    await open(app, page);
    await openEnrich(app, page);
    await lookUp(app, page);
    const p = await paths(page);
    await mock(page, (rels) => {
      window.__soundhoodMock.enrich.skipped = {
        [rels[0]]: "the year changed since the lookup, so it was left alone",
        [rels[2]]: "there is a lyrics file already, so none was added",
        [rels[1]]: "read-only file",
      };
    }, p);
    await button(page, "Enrich 4 songs").click();
    const r = report(page);
    await expect(r.getByRole("heading").first()).toHaveText("Enriched 2 songs");
    await expect(r.locator(".BatchRow.is-done").first()).toContainText("Added: album A Found Album, lyrics");
    await expect(r.locator(".BatchRow.is-skipped")).toHaveCount(3);
    for (const line of [
      "1 skipped: the year changed since the lookup, so it was left alone",
      "1 skipped: there is a lyrics file already, so none was added",
      "1 skipped: read-only file",
    ]) {
      await expect(r.locator(".BatchReport-reasons")).toContainText(line);
    }
  });

  test("Stop during the writes ends them after a song; the rest is still there", async ({ app, page }) => {
    await open(app, page);
    await openEnrich(app, page);
    await lookUp(app, page);
    await mock(page, () => (window.__soundhoodMock.enrich.holdApply = true));
    await button(page, "Enrich 4 songs").click();
    await expect(sheet(page).getByRole("progressbar")).toHaveAttribute("aria-valuenow", "1");
    await expect(sheet(page)).toContainText("Writing into the songs. Keep the app open.");
    await expect(sheet(page).locator(".Sheet-head").getByRole("button", { name: "Stop" })).toBeVisible();
    await sheet(page).locator(".Sheet-foot").getByRole("button", { name: "Stop" }).click();
    await expect(report(page).getByRole("heading").first()).toHaveText("Enriched 1 song, then stopped");
    await expect(report(page).locator(".BatchReport-reasons")).toContainText("Their results are still there");
    await report(page).getByRole("button", { name: "Done" }).last().click();
    await mock(page, () => (window.__soundhoodMock.enrich.holdApply = false));
    await settingRow(page, "Enrich songs").getByRole("button", { name: "Open" }).click();
    await expect(button(page, "Enrich 3 songs")).toBeEnabled();
  });

  test("writes the host refuses: the sheet stays, and the next try works", async ({ app, page }) => {
    await open(app, page);
    await openEnrich(app, page);
    await lookUp(app, page);
    await mock(page, () => (window.__soundhoodMock.enrich.applyError = "songs are being enriched already"));
    await button(page, "Enrich 4 songs").click();
    await expect(sheet(page).locator(".ErrorRow")).toContainText("Nothing was written");
    await expect(sheet(page).locator(".ErrorRow")).toContainText("songs are being enriched already");
    await expect(report(page)).toHaveCount(0);
    await button(page, "Enrich 4 songs").click();
    await expect(report(page).getByRole("heading").first()).toHaveText("Enriched 4 songs");
  });

  test("Last time offers the undo later; Undo last change takes it too and counts", async ({ app, page }) => {
    await open(app, page);
    await openEnrich(app, page);
    await lookUp(app, page);
    for (const g of ["Please check"]) await group(page, g).getByRole("button", { name: `Tick all in ${g}` }).click();
    await button(page, "Enrich 4 songs").click();
    await report(page).getByRole("button", { name: "Done" }).last().click();
    await settingRow(page, "Enrich songs").getByRole("button", { name: "Open" }).click();
    const last = sheet(page).locator(".LastEnrich");
    await expect(last).toContainText("4 songs, 1/1/2026");
    await page.evaluate(() => (window.__soundhoodMock.delay = { undo_batch: 3000 }));
    await last.getByRole("button", { name: "Undo" }).click();
    await emit(page, "clean:progress", { done: 2, total: 7 });
    await expect(last.getByRole("button", { name: "Undoing 2 of 7" })).toBeDisabled();
    await expect(report(page).getByRole("heading").first()).toHaveText(/^Undone: Enriched/, { timeout: 10_000 });
    await report(page).getByRole("button", { name: "Done" }).last().click();
    await expect(sheet(page).locator(".LastEnrich")).toHaveCount(0);
    // What the songs lack is read again.
    expect(await state(page, "looks")).toBeGreaterThan(2);
  });

  test("a long group opens at once and shows more on request; Tick all takes all of it", async ({ app, page }) => {
    await open(app, page);
    await mock(page, () => {
      const e = window.__soundhoodMock.enrich;
      e.finds = window.__soundhoodMock.tracks.flatMap((t, i) =>
        ["a", "b", "c"].map((x) => ({ path: `${t.rel}#${x}`, title: `Song ${i}${x}`, artist: "Someone", year: { year: 1990, was: "missing", had: "", sure: true, why: "One recording." }, album: null, lyrics: null })),
      );
    });
    await openEnrich(app, page);
    await lookUp(app, page);
    const n = await mock(page, () => window.__soundhoodMock.enrich.finds.length);
    expect(n).toBeGreaterThan(100);
    await expect(group(page, "Sure").locator(".TickRow")).toHaveCount(50);
    await group(page, "Sure").getByRole("button", { name: "Show more of Sure" }).click();
    await expect(group(page, "Sure").locator(".TickRow")).toHaveCount(100);
    await expect(button(page, `Enrich ${n} songs`)).toBeEnabled();
    await group(page, "Sure").getByRole("button", { name: "Untick all in Sure" }).click();
    await expect(button(page, "Enrich 0 songs")).toBeDisabled();
  });

  test("nothing is cut off at 360 px and with large text", async ({ app, page }) => {
    const { height } = page.viewportSize();
    await page.setViewportSize({ width: 360, height });
    await open(app, page, { text_scale: 1.3 });
    await openEnrich(app, page);
    const fits = () =>
      page.evaluate(() => {
        const box = document.querySelector(".EnrichSheet");
        const wide = [...box.querySelectorAll("*")].filter((el) => el.scrollWidth > el.clientWidth + 1 && getComputedStyle(el).overflowX !== "visible");
        const out = [...box.querySelectorAll("button, .SettingRow-label, .SettingRow-help, p, h3")].filter((el) => {
          const r = el.getBoundingClientRect();
          return r.width > 0 && (r.left < -0.5 || r.right > window.innerWidth + 0.5);
        });
        return { wide: wide.map((el) => el.className), out: out.map((el) => el.textContent) };
      });
    expect(await fits()).toEqual({ wide: [], out: [] });
    await tick(page, "Also show years that differ from mine").click();
    await mock(page, () => (window.__soundhoodMock.enrich.stopped = { code: "offline", text: "No internet connection: MusicBrainz cannot be reached." }));
    await lookUp(app, page);
    await expect(button(page, "Go on looking up")).toBeVisible();
    expect(await fits()).toEqual({ wide: [], out: [] });
    await mock(page, () => (window.__soundhoodMock.enrich.stopped = null));
    await button(page, "Go on looking up").click();
    await expect(group(page, "Different from yours")).toBeVisible();
    expect(await fits()).toEqual({ wide: [], out: [] });
  });

  test("genres: songs whose text must stay are named, never as songs that have a genre", async ({ app, page }) => {
    await open(app, page);
    const help = () => sheet(page).locator(".EnrichChoice .SettingRow-help").nth(4);
    const look = async (songs, textsHeld) => {
      await mock(page, ([n, held]) => {
        const { enrich } = window.__soundhoodMock;
        enrich.lacking = [{ ...enrich.lacking[3], genre: n > 0, songs: n || 1, place: 0 }];
        enrich.textsHeld = held;
      }, [songs, textsHeld]);
      await openEnrich(app, page);
    };
    const what = "One genre per song, such as Rock or Jazz, from MusicBrainz.";
    await look(12, 2);
    await expect(help()).toHaveText(`${what} 12 songs have none. In 2 songs a text that is no genre stays, because the app could not put it back exactly.`);
    await button(page, "Cancel").click();
    await closeSettings(page);
    await look(0, 1);
    await expect(help()).toHaveText(`${what} In 1 song a text that is no genre stays, because the app could not put it back exactly.`);
    await button(page, "Cancel").click();
    await closeSettings(page);
    await look(0, 0);
    await expect(help()).toHaveText(`${what} Every song has a genre.`);
  });

  // Owner, 2026-12-02: the list of genres held artists and albums, and one or two songs a genre.
  test("genres: counted, ticked when certain, also in place of what is none; in the list of genres at once", async ({ app, page }) => {
    await open(app, page);
    // Four songs without a genre; the file of each says something else.
    const rels = await mock(page, () => {
      const m = window.__soundhoodMock;
      const five = m.tracks.filter((t) => !t.genres.length).slice(0, 5);
      const found = (genre, was, had, sure, why) => ({ genre, was, had, sure, why });
      const all = [
        found("Rock", "missing", "", true, "12 of 14 votes on MusicBrainz (classic rock, hard rock), and its artist is Rock too."),
        found("Rock", "placeholder", "Music", true, "4 of 4 votes on MusicBrainz, and its artist is Rock too."),
        found("Dub", "keywords", "Some Band, Some Album, deep house mix, dj set", true, "6 of 6 votes on MusicBrainz, and its artist is Dub too."),
        found("Jazz", "missing", "", false, "From the artist, not this song: 9 of 10 votes on MusicBrainz."),
        found("Blues", "unclear", "dj set", false, "8 of 8 votes on MusicBrainz, and its artist is Blues too."),
      ];
      m.enrich.finds = five.map((t, i) => ({ path: t.rel, title: t.title, artist: t.artist, year: null, album: null, genre: all[i], lyrics: null }));
      m.enrich.lacking = [{ ...m.enrich.lacking[3], genre: true, songs: 300, place: 0 }];
      return five.map((t) => t.rel);
    });
    await openEnrich(app, page);
    await expect(sheet(page).locator(".EnrichChoice .SettingRow-help").nth(4)).toHaveText("One genre per song, such as Rock or Jazz, from MusicBrainz. 300 songs have none.");
    await expect(sheet(page)).toContainText("A genre that is only a video's category, such as Music, or a list of its keywords counts as missing too, even when the list names a genre.");
    await expect(sheet(page)).toContainText('A text that is no genre, such as "dj set", is looked up as well, and you choose. A real genre always stays as it is.');
    for (const name of ["Titles and artists", "Release year", "Album", "Lyrics"]) await tick(page, name).click();
    // 300 songs and 1 album at 2.2 seconds.
    await expect(sheet(page)).toContainText("About 11 minutes, at the pace the services allow.");
    await tick(page, "Genre").click();
    await expect(sheet(page)).toContainText("Nothing to look up with these ticks.");
    await tick(page, "Genre").click();
    await lookUp(app, page);
    expect(await state(page, "starts")).toEqual([{ libraryDir: app.data.root, names: false, years: false, albums: false, genres: true, lyrics: false, recheck: false }]);
    await expect(sheet(page).locator(".TickGroup h3")).toHaveText(["Sure", "Please check"]);
    await expect(group(page, "Sure").locator(".EnrichRow-change")).toHaveText([
      "Genre Rock",
      "Genre Rock in place of Music",
      "Genre Dub in place of a list of keywords: Some Band, Some Album, deep house mix, dj set",
    ]);
    await expect(group(page, "Sure").locator(".EnrichRow-why").first()).toHaveText("12 of 14 votes on MusicBrainz (classic rock, hard rock), and its artist is Rock too.");
    await expect(group(page, "Please check").locator(".EnrichRow-change")).toHaveText(["Genre Jazz", 'Genre Blues in place of "dj set"']);
    for (const box of await group(page, "Sure").getByRole("checkbox").all()) await expect(box).toBeChecked();
    for (const box of await group(page, "Please check").getByRole("checkbox").all()) await expect(box).not.toBeChecked();
    await button(page, "Enrich 3 songs").click();
    const r = report(page);
    await expect(r.getByRole("heading").first()).toHaveText("Enriched 3 songs");
    await expect(r.locator(".BatchRow.is-done")).toContainText(["Added: genre Rock", "Added: genre Rock", "Added: genre Dub"]);
    await expect(r.locator(".BatchReport-reasons")).toContainText("Added 3 genres");
    expect((await state(page, "applies"))[0].picks).toEqual(rels.slice(0, 3).map((path) => ({ path, names: false, year: false, album: false, genre: true, lyrics: false })));

    // The list of genres has them without a restart, and without them again after the undo.
    const songsWith = (name) => mock(page, (n) => window.__soundhoodMock.tracks.filter((t) => t.genres.includes(n)).length, name);
    const entries = async () => {
      await closeSettings(page);
      await goTo(page, "Folders");
      await page.locator(".ListRow", { hasText: "All songs" }).filter({ visible: true }).click();
      await page.getByRole("combobox", { name: "Genre", exact: true }).filter({ visible: true }).click();
      const texts = await page.getByRole("listbox", { name: "Genre" }).getByRole("option").allInnerTexts();
      await page.keyboard.press("Escape");
      return texts.map((t) => t.replace(/\s+/g, " "));
    };
    const line = (n) => `${n} ${n === 1 ? "song" : "songs"}`;
    await r.locator(".Sheet-foot").getByRole("button", { name: "Done" }).click();
    const rock = await songsWith("Rock");
    expect(await songsWith("Dub")).toBe(1);
    const after = await entries();
    expect(after.some((t) => t.startsWith("Dub") && t.includes(line(1)))).toBe(true);
    expect(after.some((t) => t.startsWith("Rock") && t.includes(line(rock)))).toBe(true);
    await openEnrich(app, page);
    await sheet(page).getByRole("button", { name: "Discard results" }).click();
    await sheet(page).locator(".LastEnrich").getByRole("button", { name: "Undo" }).click();
    await expect(report(page).getByRole("heading").first()).toHaveText(/^Undone: Enriched/);
    await report(page).locator(".Sheet-foot").getByRole("button", { name: "Done" }).click();
    await button(page, "Cancel").click();
    const back = await entries();
    expect(back.some((t) => t.startsWith("Dub"))).toBe(false);
    expect(back.some((t) => t.startsWith("Rock") && t.includes(line(rock - 2)))).toBe(true);
  });

  test("titles and artists: counted, shown first with why, ticked when sure, in the lists at once, and undone", async ({ app, page }) => {
    await page.addInitScript(() => {
      const { tracks, enrich } = window.__soundhoodMock;
      const why = "MusicBrainz has it by that artist, with this length.";
      const named = (t, title, artist, sure, more = {}) => {
        Object.assign(t, { title: `${artist} - ${title}`, artist: "Some Uploads" });
        return { path: t.rel, title: t.title, artist: t.artist, names: { title, artist, sure, why }, year: null, album: null, genre: null, lyrics: null, ...more };
      };
      const year = { year: 1998, was: "missing", had: "", sure: true, why: "One recording, on an album from 1998." };
      enrich.finds = [named(tracks[3], "Reed", "Salt Harbour", true, { year }), named(tracks[4], "Tide", "Nell Ode", false, { year })];
      enrich.lacking = [
        { ...enrich.lacking[0], lyrics: false, names: true, songs: 100, place: null },
        { ...enrich.lacking[0], lyrics: false, names: true, kept_names: true, songs: 20, place: null },
      ];
    });
    await open(app, page);
    await openEnrich(app, page);
    await expect(sheet(page).locator(".EnrichChoice .SettingRow-help").first()).toHaveText(
      "For songs from a video that have its title, and its channel as the artist. From MusicBrainz. 120 songs may have the wrong artist.",
    );
    // Up to three searches for each of the 100 that were not looked up, at 2.2 seconds.
    await expect(sheet(page)).toContainText("About 11 minutes, at the pace the services allow.");
    await tick(page, "Titles and artists").click();
    await expect(sheet(page)).toContainText("Nothing to look up with these ticks.");
    await tick(page, "Titles and artists").click();
    await lookUp(app, page);
    const [reed, tide] = await titles(page);
    const sure = group(page, "Sure").locator(".TickRow");
    await expect(sure).toHaveCount(2);
    await expect(sure.first().locator(".SettingRow-label")).toHaveText(reed);
    await expect(sure.first().locator(".EnrichRow-change")).toHaveText(['Title and artist: "Reed" by Salt Harbour', "Year 1998"]);
    await expect(sure.first()).toContainText("MusicBrainz has it by that artist, with this length. One recording, on an album from 1998.");
    const check = group(page, "Please check").getByRole("checkbox", { name: tide });
    await expect(group(page, "Please check").locator(".EnrichRow-change")).toHaveText(['Title and artist: "Tide" by Nell Ode']);
    await expect(check).not.toBeChecked();

    // The names of the second song stay unticked; its year is written all the same.
    await button(page, "Enrich 2 songs").click();
    const r = report(page);
    await expect(r.getByRole("heading").first()).toHaveText("Enriched 2 songs");
    await expect(r.locator(".BatchRow.is-done").first()).toContainText('Corrected to "Reed" by Salt Harbour, added year 1998');
    await expect(r.locator(".BatchRow.is-done").nth(1)).toContainText("Added: year 1998");
    await expect(r.locator(".BatchReport-reasons")).toContainText("Corrected 1 artist");
    await expect(r.locator(".BatchReport-reasons")).toContainText("Added 2 years");
    const [call] = await state(page, "applies");
    expect(call.picks.map((p) => [p.names, p.year])).toEqual([[true, true], [false, true]]);
    const names = () => mock(page, () => [3, 4].map((i) => `${window.__soundhoodMock.tracks[i].title} / ${window.__soundhoodMock.tracks[i].artist}`));
    expect(await names()).toEqual(["Reed / Salt Harbour", "Nell Ode - Tide / Some Uploads"]);
    await r.getByRole("button", { name: "Done" }).last().click();
    await closeSettings(page);
    await openPlaylist(page, "Late Night");
    const row = page.locator(".TrackRow").filter({ has: page.locator(".TrackRow-title", { hasText: /^Reed$/ }) }).filter({ visible: true });
    await expect(row).toContainText("Salt Harbour");
    await openSettings(app, page);
    await settingRow(page, "Undo last change").getByRole("button", { name: "Undo" }).click();
    await expect(report(page).getByRole("heading").first()).toHaveText(/^Undone: Enriched /);
    expect((await names())[0]).toBe("Salt Harbour - Reed / Some Uploads");
  });

  test("the year of a download is shown for a look, never ticked", async ({ app, page }) => {
    await open(app, page);
    await mock(page, () => {
      const e = window.__soundhoodMock.enrich;
      const t = window.__soundhoodMock.tracks[8];
      e.finds = [{ path: t.rel, title: t.title, artist: t.artist, year: { year: 1998, was: "upload", had: "20190301", sure: true, why: "One recording." }, album: null, lyrics: null }];
    });
    await openEnrich(app, page);
    await expect(sheet(page)).toContainText("The year of a download is often the year it was put online");
    await lookUp(app, page);
    await expect(sheet(page).locator(".TickGroup h3")).toHaveText(["Please check"]);
    await expect(group(page, "Please check").locator(".TickRow")).toContainText(["Year 1998 in place of 2019, the year it was put online"]);
    await expect(group(page, "Please check").getByRole("checkbox").first()).not.toBeChecked();
    await expect(button(page, "Enrich 0 songs")).toBeDisabled();
  });
});

/** What the phone and the PC do with the files a download brought. */
const started = ["ytdlp_download_audio", "plugin:soundhood-ytdl|download"];
const downloadsStarted = (page) => page.evaluate((names) => window.__soundhoodIpc.calls.filter((c) => names.includes(c)).length, started);

async function pasteLink(page, link) {
  const field = page.locator(".SettingsSheet").getByRole("textbox", { name: /link/i });
  await field.fill(link);
  await field.press("Enter");
  await page.locator(".Sheet").filter({ hasText: "Where should this go?" }).getByRole("button", { name: "Download", exact: true }).click();
}

/** The download in flight ends with this file of the library. */
async function downloadEnds(page, rel, root) {
  const path = `${root}/${rel}`;
  await emit(page, "ytdlp:files", [path]);
  await emit(page, "ytdlp:done", 0);
  return path;
}

/** What the mock finds for a new download of this song. */
async function newFind(page, i) {
  return mock(
    page,
    (at) => {
      const t = window.__soundhoodMock.tracks[at];
      const why = "One recording.";
      window.__soundhoodMock.enrich.newFinds[t.rel] = {
        path: t.rel,
        title: t.title,
        artist: t.artist,
        year: { year: 1998, was: "missing", had: "", sure: true, why },
        album: { album: "A Found Album", sure: true, why },
        lyrics: { timed: true, sure: true, why },
      };
      return t.rel;
    },
    i,
  );
}

const LINK = "https://www.youtube.com/watch?v=Xk3vQ9pLm2A";
const ON = { enrich_new_downloads: true };
/** Longer than a new song's file is left alone for. */
const SETTLED = 12_000;

test.describe("desktop layout (platform windows)", { tag: "@desktop" }, () => {
  test("a new download is enriched after it was filed, as one change with a toast and Undo", async ({ app, page }) => {
    await page.clock.install();
    await open(app, page, ON);
    const rel = await newFind(page, 9);
    // The download puts its title right first; the message has that one, not the file's name.
    await mock(page, (r) => (window.__soundhoodMock.newTitles[r] = { title: "A Corrected Title" }), rel);
    await openSettings(app, page);
    await pasteLink(page, LINK);
    await expect.poll(() => downloadsStarted(page)).toBe(1);
    expect(await state(page, "news")).toEqual([]);
    const path = await downloadEnds(page, rel, app.data.root);
    const t = toast(page, "Added to A Corrected Title: year 1998, album A Found Album, lyrics");
    // Not before its file counts as arrived: the core would leave it alone, and the one change would be two.
    await expect.poll(async () => (await state(page, "news")).length).toBe(1);
    await page.clock.runFor(5000);
    expect(await state(page, "applies")).toEqual([]);
    // Not further: the toast, which comes at 11 s, would be gone again at 15 s.
    await page.clock.runFor(SETTLED - 5000);
    await expect(t).toBeVisible();
    expect(await state(page, "applies")).toHaveLength(1);
    expect(await state(page, "news")).toEqual([{ libraryDir: app.data.root, paths: [path] }]);
    const [call] = await state(page, "applies");
    expect(call).toEqual({ libraryDir: app.data.root, picks: [{ path: rel, names: false, year: true, album: true, genre: false, lyrics: true }], fresh: true, playing: null });
    await page.clock.runFor(500);
    await t.getByRole("button", { name: "Undo" }).click();
    await expect(toast(page, /^Undone: Enriched/)).toBeVisible();
    expect(await mock(page, () => window.__soundhoodMock.history.filter((h) => h.enriched).length)).toBe(0);
  });

  test("without the setting, offline, or with nothing sure, nothing happens and nothing is said", async ({ app, page }) => {
    await open(app, page);
    const rel = await newFind(page, 9);
    await openSettings(app, page);
    await pasteLink(page, LINK);
    await expect.poll(() => downloadsStarted(page)).toBe(1);
    await downloadEnds(page, rel, app.data.root);
    await expect(toast(page, "Downloaded 1")).toBeVisible();
    await app.settled();
    expect(await state(page, "news")).toEqual([]);

    await sw(page, "Clean up and enrich new downloads").click();
    await mock(page, () => {
      window.__soundhoodMock.enrich.newFinds = {};
      window.__soundhoodMock.enrich.stopped = { code: "offline", text: "No internet connection." };
    });
    await pasteLink(page, `${LINK}2`);
    await expect.poll(() => downloadsStarted(page)).toBe(2);
    await downloadEnds(page, rel, app.data.root);
    await expect.poll(async () => (await state(page, "news")).length).toBe(1);
    await app.settled();
    expect(await state(page, "applies")).toEqual([]);
    await expect(page.locator(".Toast").filter({ hasText: /internet|Enriched|Added to/ })).toHaveCount(0);

    // A lookup that breaks is no failed download.
    await mock(page, () => (window.__soundhoodMock.enrich.newError = "internal error: it broke"));
    await pasteLink(page, `${LINK}3`);
    await expect.poll(() => downloadsStarted(page)).toBe(3);
    await downloadEnds(page, rel, app.data.root);
    await expect.poll(async () => (await state(page, "news")).length).toBe(2);
    await app.settled();
    await expect(page.locator(".Toast").filter({ hasText: /failed|broke/ })).toHaveCount(0);
    await expect(page.locator(".SettingsSheet .ErrorRow")).toHaveCount(0);
  });

  test("a queue of downloads enriches after each, never while one runs, and goes on", async ({ app, page }) => {
    await page.clock.install();
    await page.addInitScript(() => {
      window.__soundhoodMock.store.set("share_queue", [
        { url: "https://www.youtube.com/watch?v=AAAAAAAAAAA", added: 2, target: "Downloads", playlists: [] },
        { url: "https://www.youtube.com/watch?v=BBBBBBBBBBB", added: 1, target: "Downloads", playlists: [] },
      ]);
    });
    await open(app, page, ON);
    const [one, two] = [await newFind(page, 9), await newFind(page, 10)];
    // A slow lookup: the second download starts before the first one's answer is in.
    await page.evaluate(() => (window.__soundhoodMock.delay = { enrich_new: 1500 }));
    await openSettings(app, page);
    await page.locator(".SettingsSheet").getByRole("button", { name: /^Download queue/ }).first().click();
    await expect.poll(() => downloadsStarted(page)).toBe(1);
    await downloadEnds(page, one, app.data.root);
    await page.clock.runFor(1000);
    await expect.poll(() => downloadsStarted(page)).toBe(2);
    expect(await state(page, "applies")).toEqual([]);
    await page.clock.runFor(2000);
    await page.clock.runFor(SETTLED);
    // The answer is in, the second download runs: nothing is written into the folder it writes to.
    expect(await state(page, "applies")).toEqual([]);
    await downloadEnds(page, two, app.data.root);
    await expect(toast(page, "year 1998")).toBeVisible();
    await page.clock.runFor(2000);
    await page.clock.runFor(SETTLED);
    await expect.poll(async () => (await state(page, "applies")).length).toBe(2);
    expect((await state(page, "applies")).map((a) => a.picks.map((p) => p.path))).toEqual([[one], [two]]);
    expect(await state(page, "news")).toHaveLength(2);
    expect(await mock(page, () => window.__soundhoodMock.history.filter((h) => h.enriched).length)).toBe(2);
  });

  /** Three links in the queue, all into Downloads. */
  async function threeQueued(page) {
    await page.addInitScript(() => {
      window.__soundhoodMock.store.set(
        "share_queue",
        ["AAAAAAAAAAA", "BBBBBBBBBBB", "CCCCCCCCCCC"].map((id, i) => ({ url: `https://www.youtube.com/watch?v=${id}`, added: 3 - i, target: "Downloads", playlists: [] })),
      );
    });
  }

  test("a queue goes on when more new songs are ready while the first are written", async ({ app, page }) => {
    await page.clock.install();
    await threeQueued(page);
    await open(app, page, ON);
    const [one, two] = [await newFind(page, 9), await newFind(page, 10)];
    await page.evaluate(() => (window.__soundhoodMock.delay = { enrich_new: 1500, enrich_apply: 15_000 }));
    await openSettings(app, page);
    await page.locator(".SettingsSheet").getByRole("button", { name: /^Download queue/ }).first().click();
    await expect.poll(() => downloadsStarted(page)).toBe(1);
    await downloadEnds(page, one, app.data.root);
    await page.clock.runFor(1000);
    await expect.poll(() => downloadsStarted(page)).toBe(2);
    await page.clock.runFor(13_000);
    expect(await state(page, "applies")).toEqual([]);
    await downloadEnds(page, two, app.data.root);
    await expect.poll(async () => (await state(page, "applies")).length).toBe(1);
    // The second answer is in and old enough while the first song is still being written.
    await page.clock.runFor(13_500);
    expect(await state(page, "applies")).toHaveLength(1);
    expect(await downloadsStarted(page)).toBe(2);
    await page.clock.runFor(3000);
    await expect.poll(() => downloadsStarted(page)).toBe(3);
    await expect(page.locator(".Toast").filter({ hasText: /Not started|still waiting/ })).toHaveCount(0);
    expect(await state(page, "applies")).toHaveLength(1);
    await emit(page, "ytdlp:files", []);
    await emit(page, "ytdlp:done", 0);
    await expect.poll(async () => (await state(page, "applies")).length).toBe(2);
  });

  test("Download pressed while new songs are written is never lost, nor is a second press", async ({ app, page }) => {
    await page.clock.install();
    await open(app, page, ON);
    const [one, two] = [await newFind(page, 9), await newFind(page, 10)];
    await page.evaluate(() => (window.__soundhoodMock.delay = { enrich_new: 1500 }));
    await openSettings(app, page);
    await pasteLink(page, LINK);
    await expect.poll(() => downloadsStarted(page)).toBe(1);
    await downloadEnds(page, one, app.data.root);
    await page.clock.runFor(1000);
    await pasteLink(page, `${LINK}2`);
    await expect.poll(() => downloadsStarted(page)).toBe(2);
    await page.clock.runFor(13_000);
    await page.evaluate(() => (window.__soundhoodMock.delay = { enrich_new: 1500, enrich_apply: 20_000 }));
    await downloadEnds(page, two, app.data.root);
    await expect.poll(async () => (await state(page, "applies")).length).toBe(1);
    await pasteLink(page, `${LINK}3`);
    // It waits, and holds the place of a running download: another link can only be queued.
    const field = page.locator(".SettingsSheet").getByRole("textbox", { name: /link/i });
    await field.fill(`${LINK}4`);
    await field.press("Enter");
    const where = page.locator(".Sheet").filter({ hasText: "Where should this go?" });
    await expect(where.getByRole("button", { name: "Download", exact: true })).toBeDisabled();
    await where.getByRole("button", { name: "Queue", exact: true }).click();
    await expect(toast(page, "Link queued: a download is running")).toBeVisible();
    expect(await downloadsStarted(page)).toBe(2);
    await page.clock.runFor(25_000);
    await expect.poll(() => downloadsStarted(page)).toBe(3);
    await expect(page.locator(".Toast").filter({ hasText: /Not started/ })).toHaveCount(0);
    expect((await storeOf(page)).share_queue.map((q) => q.url)).toEqual([`${LINK}4`]);
  });

  test("the toast's Undo waits for a download, comes back, and what it takes back stays back", async ({ app, page }) => {
    await page.clock.install();
    await open(app, page, ON);
    const rel = await newFind(page, 9);
    await openSettings(app, page);
    await pasteLink(page, LINK);
    await expect.poll(() => downloadsStarted(page)).toBe(1);
    await downloadEnds(page, rel, app.data.root);
    await page.clock.runFor(12_000);
    const t = toast(page, "year 1998, album A Found Album, lyrics");
    await expect(t).toBeVisible();
    await pasteLink(page, `${LINK}2`);
    await expect.poll(() => downloadsStarted(page)).toBe(2);
    await page.clock.runFor(600);
    await t.getByRole("button", { name: "Undo" }).click();
    // The toast comes back and says why.
    const back = toast(page, "Not undone: a download is running");
    await expect(back).toBeVisible();
    const enriched = () => mock(page, () => window.__soundhoodMock.history.filter((h) => h.enriched).length);
    expect(await enriched()).toBe(1);
    await emit(page, "ytdlp:files", []);
    await emit(page, "ytdlp:done", 0);
    await expect(page.locator(".Toast").filter({ hasText: "Downloading (" })).toHaveCount(0);
    await page.clock.runFor(600);
    await back.getByRole("button", { name: "Undo" }).click();
    await expect(toast(page, /^Undone: Enriched/)).toBeVisible();
    expect(await enriched()).toBe(0);
    // A download over the same name brings it again: what the user took back stays back.
    await pasteLink(page, `${LINK}3`);
    await expect.poll(() => downloadsStarted(page)).toBe(3);
    await downloadEnds(page, rel, app.data.root);
    await expect.poll(async () => (await state(page, "news")).length).toBeGreaterThan(1);
    await page.clock.runFor(15_000);
    expect(await state(page, "applies")).toHaveLength(1);
  });

  test("a new song that plays is left alone until it no longer does", async ({ app, page }) => {
    await page.clock.install();
    await open(app, page, ON);
    await openPlaylist(page, "Late Night");
    await playSong(app, page, "Quiet Bloom");
    const rel = await mock(page, () => {
      const src = decodeURIComponent(document.querySelector("audio").src);
      return window.__soundhoodMock.tracks.find((x) => src.endsWith(x.rel)).rel;
    });
    await newFind(page, await mock(page, (r) => window.__soundhoodMock.tracks.findIndex((t) => t.rel === r), rel));
    await openSettings(app, page);
    await pasteLink(page, LINK);
    await expect.poll(() => downloadsStarted(page)).toBe(1);
    const before = await page.evaluate(() => document.querySelector("audio").src);
    await downloadEnds(page, rel, app.data.root);
    await expect.poll(async () => (await state(page, "news")).length).toBe(1);
    await page.clock.runFor(SETTLED);
    await expect(toast(page, /^Added to Quiet Bloom.*: lyrics/)).toBeVisible();
    expect(await page.evaluate(() => document.querySelector("audio").src)).toBe(before);
    expect((await state(page, "applies")).map((a) => a.playing)).toEqual([`${app.data.root}/${rel}`]);
    // Another song plays: now its file is written.
    await closeSettings(page);
    await page.keyboard.press("Control+ArrowRight");
    const t = toast(page, "year 1998, album A Found Album");
    await expect(t).toBeVisible();
    expect((await state(page, "applies")).map((a) => a.picks[0].lyrics)).toEqual([true, false]);
    // One change with the lyrics: its Undo takes both back.
    expect((await state(page, "applies")).map((a) => a.batch)).toEqual([undefined, "fixture-batch-1"]);
    await page.clock.runFor(500);
    await t.getByRole("button", { name: "Undo" }).click();
    await expect(toast(page, /^Undone: Enriched/)).toBeVisible();
    expect(await mock(page, () => window.__soundhoodMock.history.filter((h) => h.enriched).length)).toBe(0);
  });

  test("a new song whose file may still be arriving is enriched a little later", async ({ app, page }) => {
    await page.clock.install();
    await open(app, page, ON);
    const rel = await newFind(page, 9);
    await openSettings(app, page);
    await mock(page, (r) => (window.__soundhoodMock.enrich.skipped = { [r]: "changed a few seconds ago, not changed; try again in a moment" }), rel);
    await pasteLink(page, LINK);
    await page.clock.runFor(1000);
    await expect.poll(() => downloadsStarted(page)).toBe(1);
    await downloadEnds(page, rel, app.data.root);
    await expect.poll(async () => (await state(page, "news")).length).toBe(1);
    await page.clock.runFor(SETTLED);
    // Its lyrics are a file of their own.
    await expect(toast(page, "lyrics")).toBeVisible();
    await mock(page, () => (window.__soundhoodMock.enrich.skipped = {}));
    await page.clock.runFor(SETTLED);
    await expect(toast(page, "year 1998, album A Found Album")).toBeVisible();
    const calls = await state(page, "applies");
    expect(calls.map((c) => c.picks)).toEqual([
      [{ path: rel, names: false, year: true, album: true, genre: false, lyrics: true }],
      [{ path: rel, names: false, year: true, album: true, genre: false, lyrics: false }],
    ]);
    expect(calls.map((c) => c.batch)).toEqual([undefined, "fixture-batch-1"]);
  });

  test("the song that plays is written last, in the same change, and plays on", async ({ app, page }) => {
    await open(app, page);
    await openPlaylist(page, "Late Night");
    await playSong(app, page, "Quiet Bloom");
    const rel = await mock(page, () => {
      const e = window.__soundhoodMock.enrich;
      const src = decodeURIComponent(document.querySelector("audio").src);
      const t = window.__soundhoodMock.tracks.find((x) => src.endsWith(x.rel));
      e.finds.push({ path: t.rel, title: t.title, artist: t.artist, year: { year: 1998, was: "missing", had: "", sure: true, why: "One recording." }, album: null, lyrics: { timed: true, sure: true, why: "" } });
      return t.rel;
    });
    await openEnrich(app, page);
    await lookUp(app, page);
    await button(page, "Enrich 5 songs").click();
    const r = report(page);
    await expect(r.getByRole("heading").first()).toHaveText("Enriched 5 songs");
    await expect(r.locator(".BatchRow.is-skipped")).toHaveCount(0);
    const [first, second] = await state(page, "applies");
    expect(first.playing).toBe(`${app.data.root}/${rel}`);
    expect(second).toEqual({ libraryDir: app.data.root, picks: [{ path: rel, names: false, year: true, album: false, genre: false, lyrics: false }], batch: "fixture-batch-1" });
    await expect.poll(() => page.evaluate(() => decodeURIComponent(document.querySelector("audio").src))).toContain("Quiet Bloom");
    await r.getByRole("button", { name: "Undo this batch" }).click();
    await expect(report(page).getByRole("heading").first()).toHaveText(/^Undone: Enriched/);
    expect(await mock(page, () => window.__soundhoodMock.history.length)).toBe(0);
  });

  test("the writes wait for a download; no download, sync or undo starts during them", async ({ app, page }) => {
    await open(app, page);
    await openEnrich(app, page);
    await lookUp(app, page);
    await sheet(page).getByRole("button", { name: "Close", exact: true }).first().click();
    await pasteLink(page, LINK);
    await expect.poll(() => downloadsStarted(page)).toBe(1);
    await settingRow(page, "Enrich songs").getByRole("button", { name: "Open" }).click();
    await expect(sheet(page)).toContainText("A download is running. Writing can start when it has ended.");
    await expect(button(page, "Enrich 4 songs")).toBeDisabled();
    await emit(page, "ytdlp:done", { code: 1 });
    await expect(button(page, "Enrich 4 songs")).toBeEnabled();
    await mock(page, () => (window.__soundhoodMock.enrich.holdApply = true));
    await button(page, "Enrich 4 songs").click();
    await expect(sheet(page).getByRole("progressbar")).toBeVisible();
    await toast(page, "Download failed").getByRole("button", { name: "Retry" }).click();
    await expect(toast(page, "Not started: songs are being enriched")).toBeVisible();
    expect(await downloadsStarted(page)).toBe(1);
    await mock(page, () => window.__soundhoodMock.enrich.finish());
    await expect(report(page).getByRole("heading").first()).toHaveText("Enriched 4 songs");
  });

  test("new songs wait for a clean-up and for an undo", async ({ app, page }) => {
    await page.clock.install();
    await open(app, page, ON);
    const [one, two] = [await newFind(page, 9), await newFind(page, 10)];
    await openSettings(app, page);
    // The lookup answers while the clean-up runs.
    await page.evaluate(() => (window.__soundhoodMock.delay = { enrich_new: 3000 }));
    await pasteLink(page, LINK);
    await expect.poll(() => downloadsStarted(page)).toBe(1);
    await downloadEnds(page, one, app.data.root);
    await expect.poll(async () => (await state(page, "news")).length).toBe(1);
    await settingRow(page, "Clean up song files").getByRole("button", { name: "Open" }).click();
    const clean = page.locator(".CleanSheet");
    await clean.getByRole("button", { name: "Check files" }).click();
    await clean.getByRole("checkbox", { name: "I understand these files will be rewritten" }).click();
    await mock(page, () => (window.__soundhoodMock.clean.holdRun = true));
    await clean.getByRole("button", { name: "Clean 6 files" }).click();
    await expect(clean.getByRole("progressbar")).toBeVisible();
    await page.clock.runFor(3500);
    await page.clock.runFor(SETTLED);
    expect(await state(page, "applies")).toEqual([]);
    await mock(page, () => window.__soundhoodMock.clean.finish());
    await expect.poll(async () => (await state(page, "applies")).length).toBe(1);
    await report(page).getByRole("button", { name: "Done" }).last().click();

    // The same while an undo runs.
    await page.evaluate(() => (window.__soundhoodMock.delay = { enrich_new: 800, undo_batch: 25_000 }));
    await pasteLink(page, `${LINK}2`);
    await expect.poll(() => downloadsStarted(page)).toBe(2);
    await downloadEnds(page, two, app.data.root);
    await settingRow(page, "Undo last change").getByRole("button", { name: "Undo" }).click();
    await page.clock.runFor(1500);
    await page.clock.runFor(SETTLED);
    expect(await state(page, "applies")).toHaveLength(1);
    await page.clock.runFor(15_000);
    await expect.poll(async () => (await state(page, "applies")).length).toBe(2);
  });

  test("a download pressed during the short write of new songs starts right after it", async ({ app, page }) => {
    await page.clock.install();
    await open(app, page, ON);
    const rel = await newFind(page, 9);
    await openSettings(app, page);
    await page.evaluate(() => (window.__soundhoodMock.delay = { enrich_apply: 20_000 }));
    await pasteLink(page, LINK);
    await expect.poll(() => downloadsStarted(page)).toBe(1);
    await downloadEnds(page, rel, app.data.root);
    await expect.poll(async () => (await state(page, "news")).length).toBe(1);
    await page.clock.runFor(SETTLED);
    await expect.poll(async () => (await state(page, "applies")).length).toBe(1);
    await pasteLink(page, `${LINK}2`);
    expect(await downloadsStarted(page)).toBe(1);
    await page.clock.runFor(21_000);
    await expect.poll(() => downloadsStarted(page)).toBe(2);
    await expect(page.locator(".Toast").filter({ hasText: /Not started|queued/ })).toHaveCount(0);
  });

  test("the Playing screen shows new lyrics at once, and none after the undo", async ({ app, page }) => {
    await open(app, page, ON);
    await openPlaylist(page, "Late Night");
    await playSong(app, page, "Quiet Bloom");
    await page.keyboard.press("4");
    const rel = await mock(page, () => {
      const src = decodeURIComponent(document.querySelector("audio").src);
      return window.__soundhoodMock.tracks.find((x) => src.endsWith(x.rel)).rel;
    });
    await expect(page.locator(".LyricsPane")).toHaveCount(0);
    const name = rel.slice(rel.lastIndexOf("/") + 1);
    await mock(page, (n) => (window.__soundhoodMock.lyrics[n] = { kind: "plain", generated: false, lines: [{ time: null, text: "Brand new words" }] }), name);
    const row = { label: `Enriched ${name}`, path_before: rel, path_after: rel };
    await emit(page, "core:batch", { batch: "b", applied: [row], skipped: [], failed: [], aborted: false });
    await expect(page.getByText("Brand new words").first()).toBeVisible();
    await mock(page, (n) => delete window.__soundhoodMock.lyrics[n], name);
    const gone = { label: "Deleted it", path_before: rel.replace(/\.[^.]+$/, ".lrc"), path_after: null };
    await emit(page, "core:batch", { batch: "c", applied: [gone], skipped: [], failed: [], aborted: false });
    await expect(page.getByText("Brand new words")).toHaveCount(0);
  });

  test("keyboard: opened, worked and closed without a pointer, the focus goes back", async ({ app, page }) => {
    await open(app, page);
    await openSettings(app, page);
    const opener = settingRow(page, "Enrich songs").getByRole("button", { name: "Open" });
    await opener.focus();
    await page.keyboard.press("Enter");
    await expect(sheet(page)).toBeVisible();
    await app.settled();
    await page.keyboard.press("Tab");
    await expect(sheet(page).getByRole("button", { name: "Close", exact: true })).toBeFocused();
    await page.keyboard.press("Tab");
    await expect(sheet(page).getByRole("switch", { name: "Online lookups" })).toBeFocused();
    await page.keyboard.press("Tab");
    await expect(tick(page, "Titles and artists")).toBeFocused();
    await page.keyboard.press("Space");
    await expect(tick(page, "Titles and artists")).not.toBeChecked();
    await page.keyboard.press("Space");
    await button(page, "Start").focus();
    await page.keyboard.press("Enter");
    await expect(sheet(page).locator(".TickGroup").first()).toBeVisible();
    // The pressed button went with its page: the focus is still in the sheet.
    await expect.poll(() => focusInside(page)).toBe(true);
    const first = group(page, "Sure").getByRole("checkbox").first();
    await first.focus();
    await page.keyboard.press("Space");
    await expect(first).not.toBeChecked();
    // What it is and why is read out with the tick.
    const described = await first.getAttribute("aria-describedby");
    await expect(page.locator(`[id="${described}"]`)).toContainText("One recording, on an album from 1998.");
    await page.keyboard.press("Escape");
    await expect(sheet(page)).toHaveCount(0);
    await expect(opener).toBeFocused();
    expect(await state(page, "applies")).toEqual([]);
  });

  test("the test library: only its songs, and nothing is looked up for them", async ({ app, page }) => {
    await page.addInitScript(() => {
      window.__soundhoodMock.store.set("fixture_root", window.__soundhoodMock.fixtureRoot);
      window.__soundhoodMock.store.set("library_dir", window.__soundhoodMock.fixtureRoot);
    });
    await open(app, page, ON);
    await openEnrich(app, page);
    await expect(sheet(page)).toContainText("The test library is shown. Its songs are made up, so nothing is looked up for them.");
    await expect(button(page, "Start")).toBeDisabled();
    expect(await state(page, "starts")).toEqual([]);
  });

  test("switched off in Settings while new songs wait: they are not written", async ({ app, page }) => {
    await page.clock.install();
    await open(app, page, ON);
    const rel = await newFind(page, 9);
    await page.evaluate(() => (window.__soundhoodMock.delay = { enrich_new: 1500 }));
    await openSettings(app, page);
    await pasteLink(page, LINK);
    await expect.poll(() => downloadsStarted(page)).toBe(1);
    await downloadEnds(page, rel, app.data.root);
    await expect.poll(async () => (await state(page, "news")).length).toBe(1);
    await sw(page, "Online lookups").click();
    await page.clock.runFor(2000);
    await page.clock.runFor(SETTLED);
    expect(await state(page, "applies")).toEqual([]);
  });

  test("Enrich N songs says what is in the way while new songs are written", async ({ app, page }) => {
    await page.clock.install();
    await open(app, page, ON);
    const rel = await newFind(page, 9);
    await openEnrich(app, page);
    await lookUp(app, page);
    await sheet(page).getByRole("button", { name: "Close", exact: true }).first().click();
    await pasteLink(page, LINK);
    await expect.poll(() => downloadsStarted(page)).toBe(1);
    await page.evaluate(() => (window.__soundhoodMock.delay = { enrich_apply: 20_000 }));
    await downloadEnds(page, rel, app.data.root);
    await expect.poll(async () => (await state(page, "news")).length).toBe(1);
    await settingRow(page, "Enrich songs").getByRole("button", { name: "Open" }).click();
    await page.clock.runFor(SETTLED);
    await expect.poll(async () => (await state(page, "applies")).length).toBe(1);
    await button(page, "Enrich 4 songs").click();
    await expect(toast(page, "Not changed: new songs are being enriched")).toBeVisible();
    expect(await state(page, "applies")).toHaveLength(1);
  });

  test("Stop ends what it belongs to: the lookup leaves the writes of new songs alone, and the other way round", async ({ app, page }) => {
    await open(app, page);
    await mock(page, () => (window.__soundhoodMock.enrich.holdLookup = true));
    await openEnrich(app, page);
    await button(page, "Start").click();
    await button(page, "Stop").click();
    await expect(button(page, "Enrich 1 song")).toBeEnabled();
    expect([await state(page, "stops"), await state(page, "writeStops")]).toEqual([1, 0]);
    await mock(page, () => (window.__soundhoodMock.enrich.holdApply = true));
    await button(page, "Enrich 1 song").click();
    await sheet(page).locator(".Sheet-foot").getByRole("button", { name: "Stop" }).click();
    await expect(report(page)).toBeVisible();
    expect([await state(page, "stops"), await state(page, "writeStops")]).toEqual([1, 1]);
  });

  test("another library: the lookup of the old one ends, and its results wait there", async ({ app, page }) => {
    await open(app, page);
    await mock(page, () => (window.__soundhoodMock.enrich.holdLookup = true));
    await openEnrich(app, page);
    await button(page, "Start").click();
    await expect(sheet(page).getByRole("progressbar")).toBeVisible();
    await sheet(page).locator(".Sheet-foot").getByRole("button", { name: "Close" }).click();
    await page.evaluate(() => (window.__soundhoodMock.pickFolder = "C:/Other Music"));
    await settingRow(page, "Music folder").getByRole("button", { name: "Change" }).click();
    await expect.poll(() => state(page, "stops")).toBe(1);
    await expect(page.locator(".Toast").filter({ hasText: /^Lookup/ })).toHaveCount(0);
  });
});

test.describe("phone layout (platform android)", { tag: "@phone" }, () => {
  test("a download on the phone is enriched the same way; the sheet says to keep the app open", async ({ app, page }) => {
    await page.clock.install();
    await open(app, page, ON);
    const rel = await newFind(page, 9);
    await openSettings(app, page);
    await mock(page, (path) => (window.__soundhoodMock.phoneDownload = { exitCode: 0, files: [path], log: "" }), `${app.data.root}/${rel}`);
    await pasteLink(page, LINK);
    await expect.poll(async () => (await state(page, "news")).length).toBe(1);
    await page.clock.runFor(SETTLED);
    await expect(toast(page, "year 1998, album A Found Album, lyrics")).toBeVisible();
    await mock(page, () => (window.__soundhoodMock.enrich.holdLookup = true));
    await settingRow(page, "Enrich songs").getByRole("button", { name: "Open" }).click();
    await app.settled();
    await button(page, "Start").click();
    await expect(sheet(page)).toContainText("Keep the app open. If Android pauses it, start again later: what was found is kept.");
  });

  test("a new song waits for a running Proton Drive check, then gets everything, and an Undo in a toast waits too", async ({ app, page }) => {
    await page.clock.install();
    await page.addInitScript(() => (window.__soundhoodMock.proton = { bundled: true, connected: true, username: "someone" }));
    await open(app, page, ON);
    const one = await newFind(page, 9);
    const phone = (rel) => mock(page, (path) => (window.__soundhoodMock.phoneDownload = { exitCode: 0, files: [path], log: "" }), `${app.data.root}/${rel}`);
    await openSettings(app, page);
    await phone(one);
    await pasteLink(page, LINK);
    await expect.poll(async () => (await state(page, "news")).length).toBe(1);
    await page.evaluate(() => (window.__soundhoodMock.check.hold = true));
    const check = page.locator(".SettingsSheet").getByRole("button", { name: "Check Proton Drive" });
    await check.click();
    await page.clock.runFor(SETTLED);
    expect((await state(page, "applies")).length).toBe(0);
    await page.evaluate(() => window.__soundhoodMock.check.finish());
    await expect.poll(async () => (await state(page, "applies")).length).toBe(1);
    expect((await state(page, "applies"))[0].picks).toEqual([{ path: one, names: false, year: true, album: true, genre: false, lyrics: true }]);
    const t = toast(page, "year 1998, album A Found Album, lyrics");
    await expect(t).toBeVisible();
    await page.getByRole("dialog", { name: "Check Proton Drive" }).getByRole("button", { name: "Done" }).click();

    await check.click();
    await page.clock.runFor(500);
    await t.getByRole("button", { name: "Undo" }).click();
    await expect(toast(page, "Not undone: Proton Drive is being checked").getByRole("button", { name: "Undo" })).toBeVisible();
    expect(await mock(page, () => window.__soundhoodMock.history.filter((h) => h.enriched).length)).toBe(1);
  });

  test("no Proton Drive check starts while songs are enriched, and the writes wait for a check", async ({ app, page }) => {
    await page.addInitScript(() => (window.__soundhoodMock.proton = { bundled: true, connected: true, username: "someone" }));
    await open(app, page);
    await openEnrich(app, page);
    await lookUp(app, page);
    await sheet(page).getByRole("button", { name: "Close", exact: true }).first().click();
    await page.evaluate(() => (window.__soundhoodMock.check.hold = true));
    const check = page.locator(".SettingsSheet").getByRole("button", { name: "Check Proton Drive" });
    await check.click();
    await settingRow(page, "Enrich songs").getByRole("button", { name: "Open" }).click();
    await expect(sheet(page)).toContainText("Proton Drive is in use. Writing can start when that has ended.");
    await expect(button(page, "Enrich 4 songs")).toBeDisabled();
    await page.evaluate(() => window.__soundhoodMock.check.finish());
    const result = page.getByRole("dialog", { name: "Check Proton Drive" });
    await result.getByRole("button", { name: "Done" }).click();
    await expect(button(page, "Enrich 4 songs")).toBeEnabled();
    await button(page, "Enrich 4 songs").click();
    await page.evaluate(() => (window.__soundhoodMock.delay = { undo_batch: 4000 }));
    await report(page).getByRole("button", { name: "Undo this batch" }).click();
    await report(page).getByRole("button", { name: "Done" }).last().click();
    await expect(check).toBeDisabled();
    await expect(report(page).getByRole("heading").first()).toHaveText(/^Undone: Enriched/, { timeout: 10_000 });
    expect(await page.evaluate(() => window.__soundhoodMock.check.calls.length)).toBe(1);
  });
});
