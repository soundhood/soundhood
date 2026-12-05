// Android's Back (the swipe from the edge of the screen) on the mocked host: one step at a time, what
// is on top first, then the page before, and the app leaves the screen only when nothing is left
// (app/src/hooks/useBack.ts). The rules of the history are unit tests (navHistory.test.ts).
import { expect, test } from "./harness.mjs";
import { goTo, openPlayer, openPlaylist, openSettings, playSong, row, searchField, tickSongs } from "./ui.mjs";

const back = async (page) => {
  await page.evaluate(() => window.__soundhoodMock.pluginEvent("back-button", { canGoBack: false }));
  await page.evaluate(() => new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve))));
};
const left = (page) => page.evaluate(() => window.__soundhoodMock.left);
const heading = (page) => page.locator(".ScreenHeader h1").filter({ visible: true });
const player = (page) => page.locator(".FullPlayer");

/** The app is open and listens for Back. */
async function start(app, page) {
  await app.open();
  await expect.poll(() => page.evaluate(() => window.__soundhoodMock.listeners.some((l) => l.event === "back-button"))).toBe(true);
}

test.describe("Back on the phone and the tablet", { tag: "@phone" }, () => {
  test("from an opened list to its tab, then the app leaves the screen, and stays as it was", async ({ app, page }) => {
    await start(app, page);
    await openPlaylist(page, "Late Night");
    await back(page);
    await expect(heading(page)).toHaveText("Playlists");
    expect(await left(page)).toBe(0);
    await back(page);
    await expect.poll(() => left(page)).toBe(1);
    await expect(heading(page)).toHaveText("Playlists");
    await openPlaylist(page, "Late Night");
    await back(page);
    expect(await left(page)).toBe(1);
  });

  test("through the tabs the way they were opened, each once", async ({ app, page }) => {
    await start(app, page);
    for (const tab of ["Artists", "Folders", "Artists"]) {
      await goTo(page, tab);
      await expect(heading(page)).toHaveText(tab);
    }
    for (const tab of ["Folders", "Playlists"]) {
      await back(page);
      await expect(heading(page)).toHaveText(tab);
    }
    await back(page);
    await expect.poll(() => left(page)).toBe(1);
  });

  test("the open tab pressed again is no page to come back from", async ({ app, page }) => {
    await start(app, page);
    await openPlaylist(page, "Late Night");
    await goTo(page, "Playlists");
    await expect(heading(page)).toHaveText("Playlists");
    await back(page);
    await expect.poll(() => left(page)).toBe(1);
    await expect(heading(page)).toHaveText("Playlists");
  });

  test("from an artist reached by a song's menu back to the playlist, by the swipe and by the arrow", async ({ app, page }) => {
    await start(app, page);
    for (const how of ["swipe", "arrow"]) {
      await openPlaylist(page, "Late Night");
      await row(page, "Lunar Comets").getByRole("button", { name: "More for Lunar Comets" }).tap();
      await page.getByRole("menuitem", { name: "Go to artist" }).tap();
      await expect(heading(page)).toHaveText("Mira Velloux");
      if (how === "swipe") await back(page);
      else await page.getByRole("button", { name: "Back", exact: true }).filter({ visible: true }).tap();
      await expect(heading(page)).toHaveText("Late Night");
      await expect(row(page, "Lunar Comets")).toBeVisible();
      await back(page);
      await expect(heading(page)).toHaveText("Playlists");
    }
    expect(await left(page)).toBe(0);
  });

  test("a double tap on the arrow goes one page back, not two", async ({ app, page }) => {
    await start(app, page);
    await openPlaylist(page, "Late Night");
    await row(page, "Lunar Comets").getByRole("button", { name: "More for Lunar Comets" }).tap();
    await page.getByRole("menuitem", { name: "Go to artist" }).tap();
    await expect(heading(page)).toHaveText("Mira Velloux");
    const arrow = await page.getByRole("button", { name: "Back", exact: true }).filter({ visible: true }).boundingBox();
    const at = [arrow.x + arrow.width / 2, arrow.y + arrow.height / 2];
    await page.touchscreen.tap(...at);
    await page.touchscreen.tap(...at);
    await expect(heading(page)).toHaveText("Late Night");
    await page.waitForTimeout(600);
    await expect(heading(page)).toHaveText("Late Night");
  });

  test("the open tab pressed again leaves everything opened in it", async ({ app, page }) => {
    await start(app, page);
    await goTo(page, "Artists");
    await searchField(page).fill("velloux");
    await page.locator(".Shell-main").getByText("Mira Velloux").filter({ visible: true }).first().tap();
    await expect(heading(page)).toHaveText("Mira Velloux");
    await goTo(page, "Artists");
    await expect(heading(page)).toHaveText("Artists");
    await back(page);
    await expect(heading(page)).toHaveText("Playlists");
  });

  test("Playing closes onto what lay under it; Go to artist there comes back to it", async ({ app, page }) => {
    await start(app, page);
    await openPlaylist(page, "Late Night");
    await playSong(app, page, "Lunar Comets");
    await openPlayer(page);
    await player(page).getByRole("button", { name: "More for Lunar Comets" }).tap();
    await page.getByRole("menuitem", { name: "Go to artist" }).tap();
    await expect(player(page)).toHaveCount(0);
    await expect(heading(page)).toHaveText("Mira Velloux");
    await back(page);
    await expect(player(page)).toBeVisible();
    await back(page);
    await expect(player(page)).toHaveCount(0);
    await expect(heading(page)).toHaveText("Late Night");
    await back(page);
    await expect(heading(page)).toHaveText("Playlists");
    expect(await left(page)).toBe(0);
  });

  test("the lyrics close before Playing", async ({ app, page }, testInfo) => {
    test.skip(testInfo.project.name !== "phone-390x844", "they take the artwork's place on the phone");
    await start(app, page);
    await openPlaylist(page, "Late Night");
    await playSong(app, page, "Paper Bloom");
    await openPlayer(page);
    await player(page).getByRole("button", { name: "Lyrics", exact: true }).tap();
    await expect(player(page)).toHaveClass(/is-lyrics-open/);
    await back(page);
    await expect(player(page)).not.toHaveClass(/is-lyrics-open/);
    await expect(player(page)).toBeVisible();
    await back(page);
    await expect(player(page)).toHaveCount(0);
  });

  test("a menu, then the sheets one by one, before the page", async ({ app, page }) => {
    await start(app, page);
    await openPlaylist(page, "Late Night");
    await row(page, "Paper Bloom").getByRole("button", { name: "More for Paper Bloom" }).tap();
    await expect(page.getByRole("menu")).toBeVisible();
    await back(page);
    await expect(page.getByRole("menu")).toHaveCount(0);
    await expect(heading(page)).toHaveText("Late Night");

    await openSettings(app, page);
    await page.locator(".SettingsSheet .SettingRow-open", { hasText: "Equalizer" }).tap();
    const equalizer = page.getByRole("dialog", { name: "Equalizer", exact: true });
    await equalizer.getByRole("switch", { name: "Use the equalizer" }).tap();
    await equalizer.getByRole("combobox", { name: "Preset" }).tap();
    const list = page.getByRole("listbox", { name: "Preset" });
    await expect(list).toBeVisible();
    await back(page);
    await expect(list).toHaveCount(0);
    await expect(equalizer).toBeVisible();
    await back(page);
    await expect(equalizer).toHaveCount(0);
    await expect(page.locator(".SettingsSheet")).toBeVisible();
    await back(page);
    await expect(page.locator(".SettingsSheet")).toHaveCount(0);
    await expect(heading(page)).toHaveText("Late Night");
    expect(await left(page)).toBe(0);
  });

  test("a question closes as with Cancel, and nothing is done", async ({ app, page }) => {
    await start(app, page);
    await openPlaylist(page, "Late Night");
    await row(page, "Paper Bloom").getByRole("button", { name: "More for Paper Bloom" }).tap();
    await page.getByRole("menuitem", { name: "Delete song" }).tap();
    const ask = page.getByRole("dialog", { name: "Delete this song?" });
    await expect(ask).toBeVisible();
    await back(page);
    await expect(ask).toHaveCount(0);
    await expect(row(page, "Paper Bloom"), "nothing was deleted").toBeVisible();
  });

  test("Select mode ends before the list is left", async ({ app, page }) => {
    await start(app, page);
    await openPlaylist(page, "Late Night");
    await tickSongs(page, "Paper Bloom");
    await back(page);
    await expect(page.getByRole("toolbar", { name: "Selection" })).toHaveCount(0);
    await expect(heading(page)).toHaveText("Late Night");
    await back(page);
    await expect(heading(page)).toHaveText("Playlists");
  });

  test("a search is cleared; a list opened from it comes back to it", async ({ app, page }) => {
    await start(app, page);
    await goTo(page, "Artists");
    await searchField(page).fill("velloux");
    await page.locator(".Shell-main").getByText("Mira Velloux").filter({ visible: true }).first().tap();
    await expect(heading(page)).toHaveText("Mira Velloux");
    await back(page);
    await expect(searchField(page)).toHaveValue("velloux");
    await back(page);
    await expect(searchField(page)).toHaveValue("");
    await expect(heading(page)).toHaveText("Artists");
    await back(page);
    await expect(heading(page)).toHaveText("Playlists");
    expect(await left(page)).toBe(0);
  });

  test("a playlist deleted meanwhile is left out", async ({ app, page }) => {
    await start(app, page);
    await openPlaylist(page, "Late Night");
    await row(page, "Lunar Comets").getByRole("button", { name: "More for Lunar Comets" }).tap();
    await page.getByRole("menuitem", { name: "Go to artist" }).tap();
    await expect(heading(page)).toHaveText("Mira Velloux");
    await goTo(page, "Playlists");
    await page.getByRole("button", { name: "More for Late Night" }).filter({ visible: true }).tap();
    await page.getByRole("menuitem", { name: "Delete playlist" }).tap();
    await page.getByRole("dialog").getByRole("button", { name: /^Delete/ }).tap();
    await expect(page.locator(".PlaylistCard-open", { hasText: "Late Night" })).toHaveCount(0);
    await back(page);
    await expect(heading(page)).toHaveText("Mira Velloux");
    await back(page);
    await expect(heading(page), "the deleted list is not shown again").not.toHaveText("Late Night");
  });

  test("in the first-launch setup the app leaves the screen, and the setup stays", async ({ app, page }) => {
    await page.addInitScript(() => window.__soundhoodMock.store.clear());
    await app.open({ until: "platform" });
    const setup = page.locator('[aria-modal="true"]:not(.Sheet)');
    await expect(setup).toContainText("Step 1 of");
    await expect.poll(() => page.evaluate(() => window.__soundhoodMock.listeners.some((l) => l.event === "back-button"))).toBe(true);
    await back(page);
    await expect.poll(() => left(page)).toBe(1);
    await expect(setup).toBeVisible();
  });
});

test("the PC does not listen for it", { tag: "@desktop" }, async ({ app, page }) => {
  await app.open();
  await openPlaylist(page, "Late Night");
  expect(await page.evaluate(() => window.__soundhoodMock.listeners.filter((l) => l.event === "back-button").length)).toBe(0);
});
