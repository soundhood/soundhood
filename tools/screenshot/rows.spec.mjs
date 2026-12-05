// Choosing and playing on the mocked UI: a click or a tap on a song chooses it and plays nothing; the
// second press of a double click or a double tap plays it. The list stays still between the two, so
// one song chosen shows no selection bar; two do. The same in the search results and in the queue. A
// double click on a playlist (the sidebar, its card, a search result), or a double tap, opens it and
// plays it, and its second press presses nothing on the opened list; nor does a second tap on the mini
// player. Away from the list (in the queue, the player bar) the keys leave its choice alone. The
// sidebar's rows are as wide as their list.
import { expect, test } from "./harness.mjs";
import { goTo, openPlaylist, openSettings, playSong, row, searchField } from "./ui.mjs";

const PLAYLIST = "Late Night";
const shown = (locator) => locator.filter({ visible: true });
const bar = (page) => page.getByRole("toolbar", { name: "Selection" });
/** The song the player shows (the mini player on a phone, the player bar elsewhere). */
const nowTitle = (page) => shown(page.locator(".MiniPlayer-title, .PlayerBar-title"));
const chosen = (page) => page.locator(".Shell-main .TrackRow.is-selected .TrackRow-title > span:not(.Equaliser)").allTextContents();
const heading = (page) => shown(page.locator(".ScreenHeader h1"));
const queue = (page) => shown(page.locator(".Queue"));
const queueRow = (page, label, title) => queue(page).getByRole("listbox", { name: label }).locator(".TrackRow", { hasText: title });
const queueTitles = (page, label) =>
  queue(page)
    .getByRole("listbox", { name: label })
    .locator(".TrackRow-title > span:not(.Equaliser)")
    .evaluateAll((els) => els.map((el) => ({ t: el.textContent, y: el.getBoundingClientRect().top })).sort((a, b) => a.y - b.y).map((x) => x.t));
/** The middle of an element, once it stands still (a sheet that rises, a screen just opened). */
async function centre(locator) {
  await locator.click({ trial: true });
  const b = await locator.boundingBox();
  return [b.x + b.width / 2, b.y + b.height / 2];
}
const focusedSong = (page) =>
  page.evaluate(() => document.activeElement?.closest(".TrackRow")?.querySelector(".TrackRow-title > span:not(.Equaliser)")?.textContent ?? null);
/** Nothing was started: the host was asked for no song's bytes and the player shows none. */
async function nothingPlays(page) {
  await page.waitForTimeout(250);
  await expect(page.locator(".TrackRow.is-playing")).toHaveCount(0);
  expect(await page.evaluate(() => document.querySelector("audio").getAttribute("src"))).toBeFalsy();
}
/** A second press long after the first: past every double-click and double-tap time. */
const LATER = 1200;

test.describe("a song in a list, with a mouse", { tag: "@desktop" }, () => {
  test("a click chooses it alone and plays nothing; a double click plays it, in the list's order", async ({ app, page }) => {
    await app.open();
    await openPlaylist(page, PLAYLIST);
    await row(page, "Paper Bloom").click();
    expect(await chosen(page)).toEqual(["Paper Bloom"]);
    expect(await focusedSong(page), "the focus is on the row").toBe("Paper Bloom");
    await nothingPlays(page);
    // Again, long after: it stays chosen and still nothing plays.
    await page.waitForTimeout(LATER);
    await row(page, "Paper Bloom").click();
    expect(await chosen(page)).toEqual(["Paper Bloom"]);
    await nothingPlays(page);
    // Another song: that one alone. Two single clicks, one after the other.
    await row(page, "Velvet Bloom").click();
    expect(await chosen(page)).toEqual(["Velvet Bloom"]);
    await nothingPlays(page);

    await row(page, "Static Comets").dblclick();
    await expect(row(page, "Static Comets")).toHaveClass(/is-playing/);
    expect(await chosen(page)).toEqual(["Static Comets"]);
    await page.keyboard.press("Control+ArrowRight");
    await expect(nowTitle(page), "the list goes on from there").toHaveText("Silver Garden");
  });

  test("two quick clicks the system counts as one double click, on two songs, play nothing", async ({ app, page }) => {
    await app.open();
    await openPlaylist(page, PLAYLIST);
    // On the edge between two rows, a pixel apart: the same place for the system, two rows here.
    const b = await row(page, "Paper Bloom").boundingBox();
    await page.mouse.click(b.x + 200, b.y + b.height - 1);
    await page.mouse.move(b.x + 200, b.y + b.height + 1);
    await page.mouse.down({ clickCount: 2 });
    await page.mouse.up({ clickCount: 2 });
    expect(await chosen(page)).toEqual(["Static Comets"]);
    await nothingPlays(page);
  });

  test("no bar for one song, and the list stays where it is; the bar for two", async ({ app, page }) => {
    await app.open();
    await openPlaylist(page, PLAYLIST);
    const target = row(page, "Silver Garden");
    const before = await target.boundingBox();
    await target.click();
    await page.waitForTimeout(200);
    await expect(bar(page)).toHaveCount(0);
    expect(await target.boundingBox(), "the row did not move").toEqual(before);
    await row(page, "Velvet Bloom").click({ modifiers: ["Control"] });
    await expect(bar(page)).toContainText("2 chosen");
    // Left out again: one song is chosen, and the bar goes.
    await row(page, "Velvet Bloom").click({ modifiers: ["Control"] });
    expect(await chosen(page)).toEqual(["Silver Garden"]);
    await expect(bar(page)).toHaveCount(0);
    // Ctrl+click twice on one song chooses and leaves out; it never plays.
    await row(page, "Paper Bloom").dblclick({ modifiers: ["Control"] });
    await nothingPlays(page);
  });

  test("a double click with several songs chosen: the bar stays until it is over, and that song plays", async ({ app, page }) => {
    await app.open();
    await openPlaylist(page, PLAYLIST);
    await row(page, "Amber Comets").click();
    await row(page, "Quiet Garden").click({ modifiers: ["Control"] });
    await expect(bar(page)).toContainText("2 chosen");
    const target = row(page, "Silver Garden");
    const before = await target.boundingBox();
    const [x, y] = await centre(target);
    await page.mouse.click(x, y);
    expect(await chosen(page)).toEqual(["Silver Garden"]);
    expect(await target.boundingBox(), "the row did not move under the second click").toEqual(before);
    await page.mouse.down({ clickCount: 2 });
    await page.mouse.up({ clickCount: 2 });
    await expect(target).toHaveClass(/is-playing/);
    await expect(bar(page), "one song chosen: the bar goes after it").toHaveCount(0);
  });

  test("Shift+click takes the range from the song clicked; the keys act on the one chosen", async ({ app, page }) => {
    await app.open();
    await openPlaylist(page, PLAYLIST);
    await row(page, "Paper Bloom").click();
    await row(page, "Silver Garden").click({ modifiers: ["Shift"] });
    expect(await chosen(page)).toEqual(["Paper Bloom", "Static Comets", "Silver Garden"]);
    await page.keyboard.press("Escape");
    expect(await chosen(page)).toEqual([]);

    await playSong(app, page, "Lunar Comets");
    await row(page, "Amber Comets").click();
    await page.keyboard.press("q");
    await page.keyboard.press("a");
    await row(page, "Quiet Garden").click();
    await page.keyboard.press("Shift+A");
    expect(await queueTitles(page, "Next in queue")).toEqual(["Quiet Garden", "Amber Comets"]);
    await page.keyboard.press("q");
    await expect(page.locator(".RightPane")).toHaveCount(0);
    await page.keyboard.press("Control+s");
    await expect(page.getByRole("button", { name: "Create and add" })).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.getByRole("dialog")).toHaveCount(0);
    await row(page, "Quiet Garden").click();
    await page.keyboard.press("Control+e");
    await expect(page.getByRole("dialog", { name: "Edit tags" }).getByRole("textbox", { name: "Title" })).toHaveValue("Quiet Garden");
    await page.keyboard.press("Escape");
    await expect(page.getByRole("dialog")).toHaveCount(0);
    await row(page, "Quiet Garden").click();
    await page.keyboard.press("Delete");
    await expect(row(page, "Quiet Garden")).toHaveCount(0);
    // Taken out, it is not chosen any more; put back, it is not chosen either.
    await page.locator(".Toast").last().getByRole("button", { name: "Undo" }).click();
    await expect(row(page, "Quiet Garden")).toHaveCount(1);
    expect(await chosen(page)).toEqual([]);
  });

  test("the arrows take the one chosen along, Enter plays it in the list's order, Space plays and pauses", async ({ app, page }) => {
    await app.open();
    await openPlaylist(page, PLAYLIST);
    await row(page, "Quiet Garden").click();
    await page.keyboard.press("ArrowDown");
    await page.keyboard.press("ArrowDown");
    expect(await chosen(page)).toEqual(["Static Comets"]);
    expect(await focusedSong(page)).toBe("Static Comets");
    await page.keyboard.press("Enter");
    await expect(nowTitle(page)).toHaveText("Static Comets");
    await page.keyboard.press("Control+ArrowRight");
    await expect(nowTitle(page), "not a queue of one").toHaveText("Silver Garden");
    const play = page.locator(".PlayerBar .PlayButton");
    await expect(play).toHaveAttribute("aria-label", "Pause");
    await page.keyboard.press("Space");
    await expect(play).toHaveAttribute("aria-label", "Play");
    // Several chosen: the arrows move the focus only.
    await row(page, "Amber Comets").click();
    await row(page, "Paper Bloom").click({ modifiers: ["Control"] });
    await page.keyboard.press("ArrowDown");
    expect(await chosen(page)).toEqual(["Amber Comets", "Paper Bloom"]);
  });

  test("a right click on another song takes the one chosen there; Play is the menu's first item", async ({ app, page }) => {
    await app.open();
    await openPlaylist(page, PLAYLIST);
    await row(page, "Quiet Garden").click();
    await row(page, "Paper Bloom").click({ button: "right" });
    expect(await chosen(page)).toEqual(["Paper Bloom"]);
    const menu = page.getByRole("menu");
    await expect(menu.getByRole("menuitem").first()).toHaveText("Play");
    await menu.getByRole("menuitem", { name: "Play", exact: true }).click();
    await expect(nowTitle(page)).toHaveText("Paper Bloom");
    await page.keyboard.press("Control+ArrowRight");
    await expect(nowTitle(page)).toHaveText("Static Comets");
    // Several: they play by themselves, from the first.
    await row(page, "Amber Comets").click();
    await row(page, "Silver Garden").click({ modifiers: ["Control"] });
    await row(page, "Silver Garden").click({ button: "right" });
    await menu.getByRole("menuitem", { name: "Play 2 songs", exact: true }).click();
    await expect(nowTitle(page)).toHaveText("Amber Comets");
    await page.keyboard.press("Control+ArrowRight");
    await expect(nowTitle(page)).toHaveText("Silver Garden");
  });

  test("what is chosen stays on its screen: not on the next list, and no key acts on it under Playing", async ({ app, page }) => {
    await app.open();
    await openPlaylist(page, PLAYLIST);
    await playSong(app, page, "Lunar Comets");
    await row(page, "Static Garden").click();
    await page.keyboard.press("4");
    await expect(page.locator(".FullPlayer")).toBeVisible();
    await page.keyboard.press("Control+e");
    await expect(page.getByRole("dialog", { name: "Edit tags" }).getByRole("textbox", { name: "Title" }), "the playing song").toHaveValue("Lunar Comets");
    await page.keyboard.press("Escape");
    await expect(page.getByRole("dialog")).toHaveCount(0);
    // Focus holds Static Garden and Lunar Comets too.
    await goTo(page, "Playlists");
    await goTo(page, "Playlists");
    await openPlaylist(page, "Focus");
    await expect(row(page, "Static Garden")).toBeVisible();
    expect(await chosen(page)).toEqual([]);
    // Nor does a range start from the song clicked on the other list.
    await row(page, "Lunar Comets").click({ modifiers: ["Shift"] });
    expect(await chosen(page)).toEqual(["Lunar Comets"]);
  });

  test("the search results: a click picks, a double click plays; the keys act on the one picked, on that screen alone", async ({ app, page }) => {
    await app.open();
    await searchField(page).fill("garden");
    await expect(heading(page)).toHaveText("Search");
    const first = row(page, "Amber Garden");
    await first.click();
    expect(await chosen(page)).toEqual(["Amber Garden"]);
    await nothingPlays(page);
    await first.click({ modifiers: ["Control"] });
    await expect(bar(page)).toHaveCount(0);
    await page.keyboard.press("ArrowDown");
    const second = await focusedSong(page);
    expect(await chosen(page), "the arrows take it along").toEqual([second]);
    await page.keyboard.press("a");
    await expect(page.locator(".Toast").last()).toContainText(`Added ${second} to the queue`);
    await row(page, "Amber Garden").dblclick();
    await expect(row(page, "Amber Garden")).toHaveClass(/is-playing/);
    // Another search, then none: nothing is picked behind them.
    await searchField(page).fill("comets");
    await searchField(page).fill("garden");
    await expect(row(page, "Amber Garden")).toBeVisible();
    expect(await chosen(page)).toEqual([]);
  });
});

test.describe("a song in a list, by touch", { tag: "@phone" }, () => {
  test("a tap chooses it and plays nothing; two taps play it; a slow second tap does not", async ({ app, page }) => {
    await app.open();
    await openPlaylist(page, PLAYLIST);
    const target = row(page, "Paper Bloom");
    const before = await target.boundingBox();
    const [x, y] = await centre(target);
    await page.touchscreen.tap(x, y);
    await expect(target).toHaveClass(/is-selected/);
    await expect(bar(page)).toHaveCount(0);
    expect(await target.boundingBox(), "the row did not move").toEqual(before);
    await page.waitForTimeout(LATER);
    await page.touchscreen.tap(x, y);
    expect(await chosen(page)).toEqual(["Paper Bloom"]);
    await nothingPlays(page);
    await page.waitForTimeout(LATER);
    await page.touchscreen.tap(x, y);
    await page.touchscreen.tap(x, y);
    await expect(target).toHaveClass(/is-playing/);
    await expect(nowTitle(page)).toHaveText("Paper Bloom");
  });

  test("two fast taps on two songs choose the second and play nothing", async ({ app, page }) => {
    await app.open();
    await openPlaylist(page, PLAYLIST);
    const a = await centre(row(page, "Paper Bloom"));
    const b = await centre(row(page, "Static Comets"));
    await page.touchscreen.tap(...a);
    await page.touchscreen.tap(...b);
    await expect(row(page, "Static Comets")).toHaveClass(/is-selected/);
    expect(await chosen(page)).toEqual(["Static Comets"]);
    // And back on the first at once: three single taps.
    await page.touchscreen.tap(...a);
    expect(await chosen(page)).toEqual(["Paper Bloom"]);
    await nothingPlays(page);
  });

  test("in Select mode two fast taps tick and untick; they never play", async ({ app, page }) => {
    await app.open();
    await openPlaylist(page, PLAYLIST);
    await page.getByRole("button", { name: "Select", exact: true }).tap();
    await expect(bar(page)).toBeVisible();
    const at = await centre(row(page, "Static Comets"));
    await page.touchscreen.tap(...at);
    await page.touchscreen.tap(...at);
    await expect(bar(page)).toContainText("0 chosen");
    await nothingPlays(page);
  });

  test("a song's menu has Play first (a screen reader's double tap is one click)", async ({ app, page }) => {
    await app.open();
    await openPlaylist(page, PLAYLIST);
    // One click of no pointer, as a screen reader sends it: chosen, not played; twice in a row too.
    for (let i = 0; i < 2; i++) await row(page, "Paper Bloom").evaluate((el) => el.click());
    expect(await chosen(page)).toEqual(["Paper Bloom"]);
    await nothingPlays(page);
    await row(page, "Paper Bloom").getByRole("button", { name: "More for Paper Bloom" }).tap();
    await expect(page.getByRole("menuitem").first()).toHaveText("Play");
    await page.getByRole("menuitem").first().tap();
    await expect(nowTitle(page)).toHaveText("Paper Bloom");
  });

  test("the search results: a tap picks, two taps play", async ({ app, page }) => {
    await app.open();
    await searchField(page).fill("garden");
    const target = row(page, "Amber Garden");
    await target.tap();
    await expect(target).toHaveClass(/is-selected/);
    await nothingPlays(page);
    await page.waitForTimeout(LATER);
    const at = await centre(target);
    await page.touchscreen.tap(...at);
    await page.touchscreen.tap(...at);
    await expect(nowTitle(page)).toHaveText("Amber Garden");
  });

  test("a tap on a playlist's card opens it; a second one close by plays it, a slow one or one far away does not", async ({ app, page }) => {
    await app.open();
    const card = (name) => shown(page.locator(".PlaylistCard-open", { hasText: name }));
    const at = await centre(card(PLAYLIST));
    await page.touchscreen.tap(...at);
    await expect(heading(page)).toHaveText(PLAYLIST);
    await nothingPlays(page);
    // Long after, at the same place: a tap of its own on the opened list.
    await page.waitForTimeout(LATER);
    await page.touchscreen.tap(...at);
    await nothingPlays(page);
    await goTo(page, "Playlists");
    await expect(heading(page)).toHaveText("Playlists");
    await page.waitForTimeout(LATER);
    // Soon after, but somewhere else.
    await page.touchscreen.tap(...at);
    await page.touchscreen.tap(at[0], at[1] + 120);
    await expect(heading(page)).toHaveText(PLAYLIST);
    await expect.poll(() => chosen(page)).toHaveLength(1);
    await nothingPlays(page);
    await goTo(page, "Playlists");
    await expect(heading(page)).toHaveText("Playlists");
    await page.waitForTimeout(LATER);
    // Soon after, near the same place: it plays, and a third tap does nothing more.
    await page.touchscreen.tap(...at);
    await page.touchscreen.tap(at[0] + 12, at[1] - 10);
    await page.touchscreen.tap(...at);
    await expect(heading(page)).toHaveText(PLAYLIST);
    await expect(nowTitle(page)).toHaveText("Amber Comets");
    expect(await chosen(page)).toEqual([]);
    // An empty one: it opens and plays nothing.
    await goTo(page, "Playlists");
    await expect(heading(page)).toHaveText("Playlists");
    await page.waitForTimeout(LATER);
    const empty = await centre(card("Empty"));
    await page.touchscreen.tap(...empty);
    await page.touchscreen.tap(...empty);
    await expect(heading(page)).toHaveText("Empty");
    await expect(nowTitle(page)).toHaveText("Amber Comets");
  });

  test("the second tap on a card presses nothing that came under the finger, wherever it lands", async ({ app, page }) => {
    await app.open();
    for (const [name, first] of [["Favourites", null], ["Empty", null], [PLAYLIST, "Amber Comets"]]) {
      await goTo(page, "Playlists");
      await expect(heading(page)).toHaveText("Playlists");
      const box = await shown(page.locator(".PlaylistCard", { hasText: name })).boundingBox();
      for (const across of [0.1, 0.5, 0.9]) {
        for (const down of [0.04, 0.5]) {
          const where = `${name} at ${across}, ${down}`;
          await goTo(page, "Playlists");
          await expect(heading(page)).toHaveText("Playlists");
          await page.waitForTimeout(450);
          const at = [box.x + box.width * across, box.y + box.height * down];
          await page.touchscreen.tap(...at);
          await expect(heading(page), where).toHaveText(name);
          await page.touchscreen.tap(...at);
          await page.waitForTimeout(100);
          await expect(heading(page), where).toHaveText(name);
          expect(await chosen(page), where).toEqual([]);
          await expect(bar(page), where).toHaveCount(0);
          await expect(page.locator(".Popover"), where).toHaveCount(0);
          expect(await page.evaluate(() => document.activeElement?.tagName), where).not.toBe("INPUT");
          if (first) await expect(nowTitle(page), where).toHaveText(first);
        }
      }
    }
  });

  test("a second tap on the mini player, quick or slow, presses nothing on the Playing screen", async ({ app, page }) => {
    await app.open();
    await openPlaylist(page, PLAYLIST);
    await playSong(app, page, "Lunar Comets");
    const mini = shown(page.locator(".MiniPlayer"));
    test.skip((await mini.count()) === 0, "a tablet has the player bar");
    const box = await mini.boundingBox();
    for (const gap of [60, 250]) {
      for (const across of [0.1, 0.3, 0.5]) {
        const at = [box.x + box.width * across, box.y + box.height / 2];
        await page.touchscreen.tap(...at);
        await page.waitForTimeout(gap);
        await page.touchscreen.tap(...at);
        const where = `${gap} ms apart at ${across}`;
        await expect(page.locator(".FullPlayer"), where).toBeVisible();
        await page.waitForTimeout(500);
        await expect(page.locator(".Sheet"), where).toHaveCount(0);
        await expect(page.locator(".Popover"), where).toHaveCount(0);
        await expect(page.locator(".FullPlayer"), where).toBeVisible();
        await page.keyboard.press("Escape");
        await expect(page.locator(".FullPlayer")).toHaveCount(0);
      }
    }
    // A later tap on that place is a press like any other.
    await page.touchscreen.tap(box.x + box.width * 0.1, box.y + box.height / 2);
    await page.waitForTimeout(LATER);
    await page.locator(".FullPlayer").getByRole("button", { name: "Queue", exact: true }).tap();
    await expect(page.locator(".QueueSheet")).toBeVisible();
  });

  test("the queue: one click of no pointer, as a screen reader sends it, plays the row", async ({ app, page }) => {
    await app.open();
    await openPlaylist(page, PLAYLIST);
    await playSong(app, page, "Lunar Comets");
    await shown(page.getByRole("button", { name: "Queue", exact: true })).first().click();
    await expect(queue(page)).toBeVisible();
    await queueRow(page, `Next from ${PLAYLIST}`, "Glass Engine").evaluate((el) => el.click());
    await expect(nowTitle(page)).toHaveText("Glass Engine");
  });
});

test.describe("the queue's rows", { tag: ["@desktop", "@phone"] }, () => {
  test("a click or a tap picks a row, a double one plays it; Enter plays; Delete takes out", async ({ app, page }, testInfo) => {
    const touch = !!testInfo.project.use.hasTouch;
    const press = (at) => (touch ? page.touchscreen.tap(...at) : page.mouse.click(...at));
    await app.open();
    await openPlaylist(page, PLAYLIST);
    await playSong(app, page, "Lunar Comets");
    await shown(page.getByRole("button", { name: "Queue", exact: true })).first().click();
    await expect(queue(page)).toBeVisible();
    const from = `Next from ${PLAYLIST}`;
    const target = queueRow(page, from, "Neon Bloom");
    const at = await centre(target);
    await press(at);
    await expect(target).toHaveClass(/is-selected/);
    await page.waitForTimeout(LATER);
    await press(at);
    await expect(target, "a slow second press picks it again").toHaveClass(/is-selected/);
    await expect(nowTitle(page)).toHaveText("Lunar Comets");
    // Two fast presses on two rows: the second is picked, nothing plays.
    const other = queueRow(page, from, "Glass Engine");
    const there = await centre(other);
    await page.waitForTimeout(LATER);
    await press(at);
    await press(there);
    await expect(other).toHaveClass(/is-selected/);
    await expect(target).not.toHaveClass(/is-selected/);
    await expect(nowTitle(page)).toHaveText("Lunar Comets");
    // The pick follows the focus; Delete and Enter act on the row it is on.
    await page.keyboard.press("ArrowUp");
    await expect(target).toHaveClass(/is-selected/);
    await page.keyboard.press("Delete");
    await expect(target).toHaveCount(0);
    expect((await queueTitles(page, from))[1]).toBe("Glass Engine");
    await page.waitForTimeout(LATER);
    const last = queueRow(page, from, "Amber Garden");
    const end = await centre(last);
    if (touch) {
      await press(end);
      await press(end);
    } else await last.dblclick();
    await expect(nowTitle(page)).toHaveText("Amber Garden");
    const next = queueRow(page, from, "Quiet Bloom");
    await next.focus();
    await page.keyboard.press("Enter");
    await expect(nowTitle(page)).toHaveText("Quiet Bloom");
  });
});

test.describe("the keys away from the list", { tag: "@desktop" }, () => {
  const tags = (page) => page.getByRole("dialog", { name: "Edit tags" });
  const inList = (page, title) => page.locator(".Shell-main .TrackRow", { hasText: title });
  const none = ["Delete", "x", "a", "Shift+A", "Control+s"];
  /** The keys that act on songs do nothing, and Edit tags is the song that plays. */
  async function nothingChosen(page, playing) {
    for (const key of none) await page.keyboard.press(key);
    await page.waitForTimeout(200);
    await expect(page.locator(".Toast")).toHaveCount(0);
    await expect(page.getByRole("dialog")).toHaveCount(0);
    await page.keyboard.press("Control+e");
    await expect(tags(page).getByRole("textbox", { name: "Title" })).toHaveValue(playing);
    await page.keyboard.press("Escape");
    await expect(page.getByRole("dialog")).toHaveCount(0);
  }

  test("in the queue the list's choice does not count: the row with the focus does, and Now playing is none", async ({ app, page }) => {
    await app.open();
    await openPlaylist(page, PLAYLIST);
    await playSong(app, page, "Lunar Comets");
    await page.keyboard.press("q");
    const pane = page.locator(".RightPane");
    await expect(page.locator(".RightPane, .QueueSheet")).toHaveCount(1);
    test.skip((await pane.count()) === 0, "a sheet here, over the list");
    await inList(page, "Silver Garden").click();
    await pane.getByRole("listbox", { name: "Now playing" }).locator(".TrackRow").click();
    await nothingChosen(page, "Lunar Comets");
    await expect(inList(page, "Silver Garden")).toHaveCount(1);

    const from = `Next from ${PLAYLIST}`;
    await inList(page, "Silver Garden").click();
    await queueRow(page, from, "Glass Engine").click();
    await page.keyboard.press("Control+e");
    await expect(tags(page).getByRole("textbox", { name: "Title" })).toHaveValue("Glass Engine");
    await page.keyboard.press("Escape");
    await expect(page.getByRole("dialog")).toHaveCount(0);
    await inList(page, "Silver Garden").click();
    await queueRow(page, from, "Glass Engine").click();
    await page.keyboard.press("a");
    await expect(page.locator(".Toast").last()).toContainText("Added Glass Engine to the queue");
    // Del in the queue takes out of the queue, and the list keeps its songs.
    await page.keyboard.press("Delete");
    await expect(page.locator(".Toast").last()).toContainText("Removed Glass Engine from the queue");
    await expect(inList(page, "Glass Engine")).toHaveCount(1);
    await expect(inList(page, "Silver Garden")).toHaveCount(1);
    // Back in the list the keys act on the song chosen there.
    await inList(page, "Silver Garden").click();
    await page.keyboard.press("Control+e");
    await expect(tags(page).getByRole("textbox", { name: "Title" })).toHaveValue("Silver Garden");
  });

  test("in the player bar the list's choice does not count; with the focus on nothing it does", async ({ app, page }) => {
    await app.open();
    await openPlaylist(page, PLAYLIST);
    await playSong(app, page, "Lunar Comets");
    await inList(page, "Paper Bloom").click();
    await page.locator(".PlayerBar").getByRole("button", { name: "Next", exact: true }).click();
    await expect(nowTitle(page)).toHaveText("Hollow Garden");
    await nothingChosen(page, "Hollow Garden");
    await expect(inList(page, "Paper Bloom")).toHaveCount(1);
    await page.evaluate(() => document.activeElement?.blur());
    expect(await chosen(page)).toEqual(["Paper Bloom"]);
    await page.keyboard.press("a");
    await expect(page.locator(".Toast").last()).toContainText("Added Paper Bloom to the queue");
  });
});

test.describe("a double click on a playlist", { tag: "@desktop" }, () => {
  test("afterwards the keyboard presses buttons and switches as before", async ({ app, page }) => {
    await app.open();
    const item = (name) => page.locator(".Sidebar-list .NavItem", { hasText: name });
    const select = shown(page.getByRole("button", { name: "Select", exact: true })).first();
    await item(PLAYLIST).dblclick();
    await expect(nowTitle(page)).toHaveText("Amber Comets");
    await select.focus();
    await page.keyboard.press("Enter");
    await expect(bar(page)).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(bar(page)).toHaveCount(0);

    await item("Focus").dblclick();
    await expect(nowTitle(page)).toHaveText("Paper Comets");
    await page.keyboard.press("Control+,");
    const onOff = page.locator(".SettingsSheet").getByRole("switch").first();
    await onOff.focus();
    const before = await onOff.isChecked();
    await page.keyboard.press("Space");
    await expect.poll(() => onOff.isChecked()).toBe(!before);
    await page.keyboard.press("Escape");
    await expect(page.locator(".SettingsSheet")).toHaveCount(0);

    // The second press let go somewhere else: no click comes of it, and the keyboard still presses.
    const b = await item(PLAYLIST).boundingBox();
    await page.mouse.click(b.x + 20, b.y + b.height / 2);
    await page.mouse.down({ clickCount: 2 });
    await page.mouse.move(b.x + 600, b.y + 40);
    await page.mouse.up({ clickCount: 2 });
    await expect(heading(page)).toHaveText(PLAYLIST);
    await select.focus();
    await page.keyboard.press("Enter");
    await expect(bar(page)).toBeVisible();
  });

  test("in the sidebar: a click opens it, a double click plays it too, from its first song; the focus is on the heading", async ({ app, page }) => {
    await app.open();
    const item = page.locator(".Sidebar-list .NavItem", { hasText: PLAYLIST });
    await item.click();
    await expect(heading(page)).toHaveText(PLAYLIST);
    await nothingPlays(page);
    // Again, long after: still nothing plays.
    await page.waitForTimeout(LATER);
    await item.click();
    await nothingPlays(page);
    const focus = page.locator(".Sidebar-list .NavItem", { hasText: "Focus" });
    await focus.dblclick();
    await expect(heading(page)).toHaveText("Focus");
    await expect(nowTitle(page)).toHaveText("Paper Comets");
    await expect(heading(page), "Space plays and pauses, it does not press the item").toBeFocused();
    await page.keyboard.press("Space");
    await expect(page.locator(".PlayerBar .PlayButton")).toHaveAttribute("aria-label", "Play");
    // The one that is open already, too.
    await page.locator(".Sidebar-list .NavItem", { hasText: "Focus" }).dblclick();
    await expect(page.locator(".PlayerBar .PlayButton")).toHaveAttribute("aria-label", "Pause");
    await expect(heading(page)).toBeFocused();
    // Shuffle stays as it is set: off here, so the next song is the second one.
    await page.keyboard.press("Control+ArrowRight");
    await expect(nowTitle(page)).toHaveText("Static Garden");
    await page.locator(".Sidebar-list .NavItem", { hasText: "Empty" }).dblclick();
    await expect(heading(page)).toHaveText("Empty");
    await expect(nowTitle(page), "an empty playlist plays nothing").toHaveText("Static Garden");
  });

  test("with Shuffle on it starts with the first song and keeps Shuffle on", async ({ app, page }) => {
    await app.open();
    const shuffle = page.locator(".PlayerBar").getByRole("button", { name: "Shuffle", exact: true });
    await shuffle.click();
    await expect(shuffle).toHaveAttribute("aria-pressed", "true");
    await page.locator(".Sidebar-list .NavItem", { hasText: "Focus" }).dblclick();
    await expect(nowTitle(page)).toHaveText("Paper Comets");
    await expect(shuffle).toHaveAttribute("aria-pressed", "true");
  });

  test("on each card: it plays, and the second press presses nothing on the opened list", async ({ app, page }) => {
    await app.open();
    for (const name of ["Favourites", "Focus", PLAYLIST]) {
      await goTo(page, "Playlists");
      await expect(heading(page)).toHaveText("Playlists");
      // At four places of the card: over the opened list's rows, its buttons or its header.
      const box = await shown(page.locator(".PlaylistCard", { hasText: name })).boundingBox();
      for (const part of [0.15, 0.4, 0.65, 0.9]) {
        await goTo(page, "Playlists");
        await expect(heading(page)).toHaveText("Playlists");
        await page.evaluate(() => {
          window.__pressed = [];
          for (const type of ["mousedown", "click", "dblclick"]) {
            document.querySelector(".App-main").addEventListener(type, (e) => e.detail > 1 && window.__pressed.push(type));
          }
        });
        await page.mouse.dblclick(box.x + box.width / 2, box.y + box.height * part);
        await expect(heading(page), `${name} at ${part}`).toHaveText(name);
        const first = (await page.locator(".Shell-main .TrackRow .TrackRow-title > span:not(.Equaliser)").first().textContent()) ?? "";
        await expect(nowTitle(page), `${name} at ${part}`).toHaveText(first);
        expect(await page.evaluate(() => window.__pressed), "the second press reached nothing").toEqual([]);
        expect(await chosen(page), "no row was chosen").toEqual([]);
        await expect(page.locator(".Popover")).toHaveCount(0);
        await expect(heading(page)).toBeFocused();
      }
    }
  });

  test("a slow second click on a card is a press of its own on the opened list", async ({ app, page }) => {
    await app.open();
    const [x] = await centre(shown(page.locator(".PlaylistCard", { hasText: PLAYLIST })));
    const card = await shown(page.locator(".PlaylistCard", { hasText: PLAYLIST })).boundingBox();
    await page.mouse.click(x, card.y + card.height - 20);
    await expect(heading(page)).toHaveText(PLAYLIST);
    // Not counted as a double click by the system, however soon it comes.
    const [, y] = await centre(row(page, "Silver Garden"));
    await page.mouse.click(x, y);
    expect(await chosen(page)).toEqual(["Silver Garden"]);
    await nothingPlays(page);
  });

  test("on a search result; the card's menu and Enter stay as they were", async ({ app, page }) => {
    await app.open();
    await searchField(page).fill("late");
    await page.getByRole("listbox", { name: "Playlists found" }).locator(".ListRow", { hasText: PLAYLIST }).dblclick();
    await expect(heading(page)).toHaveText(PLAYLIST);
    await expect(nowTitle(page)).toHaveText("Amber Comets");
    expect(await chosen(page)).toEqual([]);
    await goTo(page, "Playlists");
    await page.locator(".PlaylistCard-open", { hasText: "Focus" }).focus();
    await page.keyboard.press("Enter");
    await expect(heading(page)).toHaveText("Focus");
    await expect(nowTitle(page)).toHaveText("Amber Comets");
  });
});

test.describe("the sidebar's playlists", { tag: "@desktop" }, () => {
  test("every row is as wide as the list, a long name ends in an ellipsis, and nothing scrolls sideways", async ({ app, page }) => {
    await app.open();
    await page.locator(".Shell-sidebar").getByRole("button", { name: "New playlist" }).click();
    const long = "Songs for a long drive through the mountains on a rainy evening";
    await page.getByRole("textbox", { name: "Playlist name" }).fill(long);
    await page.getByRole("dialog", { name: "New playlist" }).getByRole("button", { name: "Create" }).click();
    await expect(heading(page)).toHaveText(long);
    const edge = page.getByRole("separator", { name: "Sidebar width" });
    for (const key of ["Home", "End"]) {
      await edge.focus();
      await page.keyboard.press(key);
      const facts = await page.locator(".Sidebar-list").evaluate((list) => {
        const s = getComputedStyle(list);
        const inner = list.clientWidth - parseFloat(s.paddingLeft) - parseFloat(s.paddingRight);
        return {
          inner,
          sideways: list.scrollWidth - list.clientWidth,
          rows: [...list.querySelectorAll(".NavItem")].map((r) => r.getBoundingClientRect().width),
          cut: [...list.querySelectorAll(".NavItem .ellipsis")].filter((n) => n.scrollWidth > n.clientWidth).map((n) => getComputedStyle(n).textOverflow),
        };
      });
      expect(facts.rows.length).toBeGreaterThan(5);
      for (const w of facts.rows) expect(Math.abs(w - facts.inner), `${key}: ${w} of ${facts.inner}`).toBeLessThan(0.5);
      expect(facts.sideways, `${key}: no sideways scroll`).toBe(0);
      expect(facts.cut, `${key}: the long name`).toContain("ellipsis");
    }
    // The current one's background is the row's.
    await expect(page.locator('.Sidebar-list .NavItem[aria-current="page"]')).toContainText(long);
    // Folded to the rail the list is gone, and the rail does not scroll sideways either.
    await page.getByRole("button", { name: "Collapse the sidebar" }).click();
    await expect(page.locator(".Sidebar-list")).toBeHidden();
    expect(await page.locator(".Sidebar").evaluate((el) => el.scrollWidth - el.clientWidth)).toBe(0);
    await openSettings(app, page);
  });
});
