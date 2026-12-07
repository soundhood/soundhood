// The current lyrics line and the next above the title of the PC and the tablet, as the phone has them under its
// artwork: wherever the lyrics have no column of their own and are not open, at every layout of the full player
// (fullplayer.css), and never where the column would say the same. A press opens the lyrics and they go, never with
// the focus: a click leaves it where it was, Enter hands it to the Lyrics button. The fixture: Paper Bloom has timed
// lyrics (mock-entry.mjs `lyrics`), a line every 0.4 s with a short break.
import { expect, test } from "./harness.mjs";
import { openPlayer, openPlaylist, playSong } from "./ui.mjs";

/** A position that can be set: the desktop's mocked files answer no range requests (as lyrics.spec.mjs). */
function seekable() {
  const at = new WeakMap();
  Object.defineProperty(HTMLMediaElement.prototype, "currentTime", {
    configurable: true,
    get() {
      const t = at.get(this);
      return t && t.src === this.src ? t.seconds : 0;
    },
    set(seconds) {
      at.set(this, { src: this.src, seconds });
      this.dispatchEvent(new Event("timeupdate"));
    },
  });
}

const seek = (page, seconds) => page.evaluate((s) => { document.querySelector("audio").currentTime = s; }, seconds);
const peek = (page) => page.locator(".FullPlayer-peek .LyricsPeek");
const title = (page) => page.locator(".FullPlayer-desk h1");
const lyricsButton = (page) => page.locator(".FullPlayer").getByRole("button", { name: "Lyrics", exact: true });

async function play(app, page, size) {
  const [width, height] = size.split("x").map(Number);
  await page.setViewportSize({ width, height });
  await page.addInitScript(seekable);
  await app.open();
  await openPlaylist(page, "Late Night");
  await playSong(app, page, "Paper Bloom");
  await openPlayer(page);
  await app.settled("lyrics");
  await seek(page, 0.5);
}

/** The peek is above the title, in the text's column, and nothing of it is cut off. */
async function aboveTheTitle(page) {
  const [p, t, main] = await Promise.all([peek(page).boundingBox(), title(page).boundingBox(), page.locator(".Shell-main").boundingBox()]);
  expect(p.y + p.height, "above the title").toBeLessThanOrEqual(t.y + 1);
  expect(t.y - (p.y + p.height), "close to it").toBeLessThanOrEqual(120);
  expect(p.x, "inside the main area").toBeGreaterThanOrEqual(main.x);
  expect(p.x + p.width).toBeLessThanOrEqual(main.x + main.width);
  expect(p.y).toBeGreaterThanOrEqual(main.y);
}

test.describe("the two lines above the title on wider shells @desktop", { tag: "@desktop" }, () => {
  test.beforeEach(({}, testInfo) => {
    test.skip(testInfo.project.name !== "desktop-1280x800", "every size runs from the 1280x800 project");
  });

  for (const size of ["760x520", "1080x600"]) {
    test(`where the lyrics have no column: above the title, and gone while they are open (${size})`, async ({ app, page }) => {
      await play(app, page, size);
      await expect(page.locator(".FullPlayer-lyrics")).toBeHidden();
      await expect(peek(page)).toBeVisible();
      await expect(peek(page).locator("span")).toHaveText(["Folded by the light", "Every page a harbour"]);
      await aboveTheTitle(page);
      // Only one copy on screen: the phone's row under the artwork is not.
      await expect(page.locator(".LyricsPeek").filter({ visible: true })).toHaveCount(1);
      // It follows the song.
      await seek(page, 1.3);
      await expect(peek(page).locator("span")).toHaveText(["Every page a harbour", "Every word a kite"]);
      // The Lyrics button shows them in the artwork's place: the two lines would say the same, and go.
      await lyricsButton(page).click();
      await expect(page.locator(".LyricsPane-lines").filter({ visible: true })).toBeVisible();
      await expect(peek(page)).toBeHidden();
      await lyricsButton(page).click();
      await expect(peek(page)).toBeVisible();
      // A press on them opens the lyrics too.
      await peek(page).click();
      await expect(page.locator(".LyricsPane-lines").filter({ visible: true })).toBeVisible();
      await expect(lyricsButton(page)).toHaveAttribute("aria-pressed", "true");
    });
  }

  test("a press on them never leaves the focus on the page: a click keeps it where it was, Enter gives it to the Lyrics button", async ({ app, page }) => {
    await play(app, page, "1080x600");
    const open = page.locator(".LyricsPane-lines").filter({ visible: true });
    const before = await page.evaluateHandle(() => document.activeElement);
    await peek(page).click();
    await expect(open).toBeVisible();
    expect(await page.evaluate((b) => document.activeElement === b, before), "a click keeps the focus where it was").toBe(true);
    await lyricsButton(page).click();
    await expect(peek(page)).toBeVisible();
    // The keyboard: Enter on them opens the lyrics, and the Lyrics button, still there, has the focus.
    await peek(page).focus();
    await page.keyboard.press("Enter");
    await expect(open).toBeVisible();
    await expect(peek(page)).toBeHidden();
    expect(await page.evaluate(() => document.activeElement === document.body), "not fallen to the page").toBe(false);
    await expect(lyricsButton(page)).toBeFocused();
    // Enter again closes them, and they are back.
    await page.keyboard.press("Enter");
    await expect(peek(page)).toBeVisible();
    await expect(lyricsButton(page)).toBeFocused();
  });

  for (const size of ["1280x800", "1920x1080"]) {
    test(`where the lyrics have their column there is no second copy (${size})`, async ({ app, page }) => {
      await play(app, page, size);
      await expect(page.locator(".LyricsPane-lines").filter({ visible: true })).toBeVisible();
      await expect(page.locator(".LyricsPeek").filter({ visible: true })).toHaveCount(0);
    });
  }

  test("a window made smaller loses the column and gets the two lines, and back", async ({ app, page }) => {
    await play(app, page, "1280x800");
    await expect(peek(page)).toBeHidden();
    await page.setViewportSize({ width: 1080, height: 600 });
    await expect(peek(page)).toBeVisible();
    await aboveTheTitle(page);
    await page.setViewportSize({ width: 1600, height: 900 });
    await expect(peek(page)).toBeHidden();
  });

  test("a song with plain lyrics or none has no two lines", async ({ app, page }) => {
    await page.setViewportSize({ width: 1080, height: 600 });
    await app.open();
    await openPlaylist(page, "Late Night");
    for (const song of ["Static Garden", "Lunar Comets"]) {
      await playSong(app, page, song);
      await openPlayer(page);
      await app.settled("lyrics");
      await expect(page.locator(".LyricsPeek")).toHaveCount(0);
      await page.keyboard.press("Escape");
      await expect(page.locator(".FullPlayer")).toHaveCount(0);
    }
  });
});

test.describe("the tablet and the phone @phone", { tag: "@phone" }, () => {
  test("the tablet has the lyrics below, so no two lines; the phone keeps its own under the artwork", async ({ app, page }, testInfo) => {
    const name = testInfo.project.name;
    await play(app, page, name === "tablet-834x1194" ? "834x1194" : "390x844");
    if (name === "tablet-834x1194") {
      await expect(page.locator(".LyricsPane-lines").filter({ visible: true })).toBeVisible();
      await expect(page.locator(".LyricsPeek").filter({ visible: true })).toHaveCount(0);
    } else {
      await expect(peek(page)).toBeHidden();
      const own = page.locator(".FullPlayer-lines .LyricsPeek");
      await expect(own.locator("span")).toHaveText(["Folded by the light", "Every page a harbour"]);
      const [p, art] = await Promise.all([own.boundingBox(), page.locator(".FullPlayer-art").boundingBox()]);
      expect(p.y).toBeGreaterThanOrEqual(art.y + art.height);
      // A keyboard press there too: the focus goes to the Lyrics button, not to the page.
      await own.focus();
      await page.keyboard.press("Enter");
      await expect(page.locator(".LyricsPane-lines").filter({ visible: true })).toBeVisible();
      await expect(own).toBeHidden();
      await expect(lyricsButton(page)).toBeFocused();
    }
  });
});
