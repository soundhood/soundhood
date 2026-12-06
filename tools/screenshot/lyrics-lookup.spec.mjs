// The Lyrics button of a song without lyrics on the Playing screen: greyed on every size, yet focused and pressed, and a
// screen reader hears why; a press says why there are none in a toast with one action. With Online lookups and LRCLIB
// on, Look up lyrics asks about that song alone and writes what it finds as one change with Undo, and the lyrics show;
// LRCLIB having none, an earlier lookup that found none, no internet and a running Enrich songs are said plainly;
// with the lookups off the action opens Settings at them. The mocked host: mock-enrich.mjs (`lyricsFinds`,
// `lyricsKnown`, `lyricsAsks`); what goes online and what is written are the host's and the core's own tests.
import { expect, test } from "./harness.mjs";
import { closeSettings, openPlayer, openPlaylist, openSettings, playSong, settingRow } from "./ui.mjs";

/** A song of Late Night the mock has no lyrics for. */
const SONG = "Lunar Comets";
const WHY = `No lyrics for ${SONG}: there is no lyrics file beside it, and none in its tags.`;
const WORDS = {
  kind: "timed",
  generated: false,
  lines: [
    { time: 0.2, text: "Found on the first try" },
    { time: 1.5, text: "Written beside the song" },
  ],
};

/** The full player's Lyrics button on screen, greyed or not. */
const lyricsButton = (page) => page.locator(".FullPlayer").getByRole("button", { name: "Lyrics", exact: true }).filter({ visible: true });
const greyed = (page) => page.locator(".FullPlayer-lyricsButton.is-none").filter({ visible: true });
const toast = (page, text) => page.locator(".Toast").filter({ hasText: text }).last();
const pane = (page) => page.locator(".LyricsPane-lines").filter({ visible: true });
const enrichState = (page, field) => page.evaluate((f) => structuredClone(window.__soundhoodMock.enrich[f]), field);

/** Opens Playing with the song. `lookups`/`lrclib`: the switches; `finds`: what LRCLIB has for it. */
async function play(app, page, { lookups = true, lrclib = true, finds = null } = {}) {
  await page.addInitScript(
    ([on, lr, found, title]) => {
      const m = window.__soundhoodMock;
      if (on) m.store.set("online_lookups", true);
      if (!lr) m.store.set("lookups_lrclib", false);
      if (found) m.enrich.lyricsFinds[m.tracks.find((t) => t.title === title).rel] = found;
    },
    [lookups, lrclib, finds, SONG],
  );
  await app.open();
  await openPlaylist(page, "Late Night");
  await playSong(app, page, SONG);
  await openPlayer(page);
  await app.settled("lyrics");
}

/**
 * Presses the greyed button and waits for the toast that says why. Playwright takes aria-disabled for disabled and
 * would wait for it to change; a real pointer presses it all the same.
 */
async function pressGreyed(app, page) {
  await expect(greyed(page)).toBeVisible();
  await greyed(page).click({ force: true });
  await app.settled("enrich_lyrics_known");
  return toast(page, `No lyrics for ${SONG}`);
}

/** The colour a token paints. */
const token = (page, name) =>
  page.evaluate((n) => {
    const probe = document.createElement("i");
    probe.style.color = `var(${n})`;
    document.body.append(probe);
    const c = getComputedStyle(probe).color;
    probe.remove();
    return c;
  }, name);

test.describe("the Lyrics button of a song without lyrics @desktop @phone", { tag: ["@desktop", "@phone"] }, () => {
  test("is greyed on every size, yet focused and pressed, and says why", async ({ app, page }) => {
    await play(app, page, { lookups: false });
    const b = lyricsButton(page);
    await expect(b).toHaveCount(1);
    await expect(b).toHaveAttribute("aria-disabled", "true");
    expect(await b.evaluate((el) => el.disabled)).toBe(false);
    await expect(b).toHaveAccessibleDescription("No lyrics for this song");
    expect(await b.evaluate((el) => getComputedStyle(el).color)).toBe(await token(page, "--fg-disabled"));
    // The keyboard reaches it and presses it.
    await b.focus();
    await expect(b).toBeFocused();
    await page.keyboard.press("Enter");
    const t = toast(page, `No lyrics for ${SONG}`);
    await expect(t).toContainText(`${WHY} To look them up, turn on Online lookups.`);
    await expect(t.getByRole("button")).toHaveText(["Settings"]);
    expect(await enrichState(page, "lyricsAsks")).toEqual([]);
  });

  test("with the lookups off its action opens Settings at Online lookups", async ({ app, page }) => {
    await play(app, page, { lookups: false });
    const t = await pressGreyed(app, page);
    await t.getByRole("button", { name: "Settings", exact: true }).click();
    const settings = page.locator(".SettingsSheet");
    await expect(settings).toBeVisible();
    await expect(settings.locator(".SettingsNav").getByRole("button", { name: "Online lookups", exact: true })).toHaveAttribute("aria-pressed", "true");
    const heading = settings.locator(".SettingGroup > h3", { hasText: "Online lookups" });
    await expect(heading).toBeFocused();
    await expect(settings.getByRole("switch", { name: "Online lookups", exact: true })).toBeInViewport();
    // Turned on there, the next press offers the lookup.
    await settings.getByRole("switch", { name: "Online lookups", exact: true }).click();
    await closeSettings(page);
    const again = await pressGreyed(app, page);
    await expect(again.getByRole("button")).toHaveText(["Look up lyrics"]);
  });

  test("Look up lyrics finds them for this song alone, writes them as one change with Undo, and they show", async ({ app, page }) => {
    await play(app, page, { finds: WORDS });
    const t = await pressGreyed(app, page);
    await expect(t).toContainText(WHY);
    await t.getByRole("button", { name: "Look up lyrics", exact: true }).click();
    const added = toast(page, `Added to ${SONG}: lyrics`);
    await expect(added).toBeVisible();
    const rel = await page.evaluate((title) => window.__soundhoodMock.tracks.find((x) => x.title === title).rel, SONG);
    expect(await enrichState(page, "lyricsAsks")).toEqual([rel]);
    const apply = (await enrichState(page, "applies")).at(-1);
    expect(apply).toMatchObject({ libraryDir: app.data.root, one: true, picks: [{ path: rel, year: false, album: false, genre: false, lyrics: true }] });
    // They show: in their column, or behind the Lyrics button, which is no longer greyed.
    await expect(page.locator(".FullPlayer-lyricsButton.is-none")).toHaveCount(0);
    if (await lyricsButton(page).isVisible()) await lyricsButton(page).click();
    await expect(pane(page)).toContainText("Found on the first try");
    // Undo takes them back, and the button is greyed again.
    await added.getByRole("button", { name: "Undo", exact: true }).click();
    await expect(toast(page, /^Undone/)).toBeVisible();
    await expect(page.locator(".LyricsPane")).toHaveCount(0);
    await expect(greyed(page)).toHaveAttribute("aria-disabled", "true");
  });

  test("LRCLIB having none is said, and the next press says a lookup found none", async ({ app, page }, testInfo) => {
    test.skip(!["desktop-1280x800", "phone-390x844"].includes(testInfo.project.name), "one size of each");
    await play(app, page);
    await (await pressGreyed(app, page)).getByRole("button", { name: "Look up lyrics", exact: true }).click();
    await expect(toast(page, `LRCLIB has no lyrics for ${SONG}.`)).toBeVisible();
    const t = await pressGreyed(app, page);
    await expect(t).toContainText(`${WHY} LRCLIB had none when it was asked.`);
    // Asking again is still offered: the user may know better than a month-old answer.
    await expect(t.getByRole("button")).toHaveText(["Look up lyrics"]);
    expect(await enrichState(page, "lyricsAsks")).toHaveLength(1);
    await expect(greyed(page)).toHaveAttribute("aria-disabled", "true");
  });
});

test.describe("what stands in the way of Look up lyrics @desktop", { tag: "@desktop" }, () => {
  test.beforeEach(({}, testInfo) => {
    test.skip(testInfo.project.name !== "desktop-1280x800", "one size");
  });

  test("no internet: said, nothing written", async ({ app, page }) => {
    await play(app, page, { finds: { stopped: { code: "offline", text: "No internet connection." } } });
    await (await pressGreyed(app, page)).getByRole("button", { name: "Look up lyrics", exact: true }).click();
    await expect(toast(page, `The lyrics of ${SONG} were not looked up. No internet connection.`)).toBeVisible();
    expect(await enrichState(page, "applies")).toEqual([]);
    await expect(greyed(page)).toHaveCount(1);
  });

  test("while Enrich songs looks up the library: said, and nothing is asked", async ({ app, page }) => {
    await play(app, page, { finds: WORDS });
    await page.evaluate(() => (window.__soundhoodMock.enrich.holdLookup = true));
    await openSettings(app, page);
    await settingRow(page, "Enrich songs").getByRole("button", { name: "Open" }).click();
    const sheet = page.locator(".EnrichSheet");
    await sheet.getByRole("button", { name: "Start", exact: true }).click();
    await expect(sheet.getByRole("progressbar")).toBeVisible();
    await sheet.locator(".Sheet-foot").getByRole("button", { name: "Close" }).click();
    await closeSettings(page);
    await (await pressGreyed(app, page)).getByRole("button", { name: "Look up lyrics", exact: true }).click();
    await expect(toast(page, "Not looked up: Enrich songs is looking up songs.")).toBeVisible();
    expect(await enrichState(page, "lyricsAsks")).toEqual([]);
    expect(await enrichState(page, "applies")).toEqual([]);
  });
});
