// A break in the singing: where only music plays (before the first line, between two lines far apart, after the last
// one), a row of notes is the current line, in the pane and in the two lines of the peek, read as "Music". It is
// marked and placed like a line without moving the lines around it, and a press seeks to where the break starts.
// The rules and their numbers are lib/lyricBreaks.ts's (unit tests there). The fixture's songs last 3 s: here the
// song is made a minute long and its position is set by hand.
import { expect, test } from "./harness.mjs";
import { openPlayer, openPlaylist, playSong } from "./ui.mjs";

const TIMED = "Paper Bloom - Mira Velloux.mp3";
/** An intro to 8 s, two lines, a break from 17 s (10 + 7) to 30 s, a last line, an outro from 37 s. */
const LYRICS = {
  kind: "timed",
  generated: false,
  lines: [
    { time: 8, text: "First line" },
    { time: 10, text: "Second line" },
    { time: 30, text: "After the solo" },
  ],
};

/** A minute-long song whose position can be set (see lyrics.spec.mjs for why). */
function longSong() {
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
  Object.defineProperty(HTMLMediaElement.prototype, "duration", {
    configurable: true,
    get() {
      return this.src ? 60 : NaN;
    },
  });
}

const seek = (page, seconds) => page.evaluate((s) => { document.querySelector("audio").currentTime = s; }, seconds);
const audioTime = (page) => page.evaluate(() => document.querySelector("audio").currentTime);
const pane = (page) => page.locator(".LyricsPane-lines").filter({ visible: true });
const current = (page) => pane(page).locator(".LyricsLine.is-current");
const marks = (page) => pane(page).getByRole("button", { name: "Music", exact: true });
const peek = (page) => page.locator(".LyricsPeek").filter({ visible: true });

async function play(app, page) {
  await page.addInitScript(longSong);
  await page.addInitScript(([file, lyrics]) => Object.assign(window.__soundhoodMock.lyrics, { [file]: lyrics }), [TIMED, LYRICS]);
  await app.open();
  await openPlaylist(page, "Late Night");
  await playSong(app, page, "Paper Bloom");
  await openPlayer(page);
  await app.settled("lyrics");
  await expect(page.locator(".FullPlayer .SliderRow-end, .PlayerBar .SliderRow-end").filter({ visible: true }).first()).toHaveText("1:00");
}

/** The lyrics: their column, or the Lyrics button that shows them. */
async function showPane(page) {
  const button = page.locator(".FullPlayer").getByRole("button", { name: "Lyrics", exact: true });
  if (await button.isVisible()) await button.click();
  await expect(pane(page)).toBeVisible();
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

/** Where the current row is, from the pane's top, as a share of its height. */
const place = (page) =>
  pane(page).evaluate((p) => (p.querySelector(".is-current").getBoundingClientRect().top - p.getBoundingClientRect().top) / p.clientHeight);

test.describe("a break in the singing @desktop @phone", { tag: ["@desktop", "@phone"] }, () => {
  test.beforeEach(({}, testInfo) => {
    test.skip(!["desktop-1280x800", "phone-390x844"].includes(testInfo.project.name), "the PC's column and the phone");
  });

  test("the intro, the break between two lines and the outro are each a row of notes, current in turn", async ({ app, page }) => {
    await play(app, page);
    await seek(page, 2);
    // The phone's two lines: the notes, then the first line.
    if (await peek(page).count()) {
      await expect(peek(page).locator("span").first().locator("svg")).toHaveCount(1);
      await expect(peek(page).locator("span").nth(1)).toHaveText("First line");
      await expect(peek(page)).toHaveAttribute("aria-label", "Show the lyrics. Music. First line");
    }
    await showPane(page);
    await expect(marks(page)).toHaveCount(3);
    await expect(current(page)).toHaveCount(1);
    await expect(current(page)).toHaveAccessibleName("Music");
    await expect(current(page)).toHaveClass(/is-mark/);
    await expect(current(page)).toHaveAttribute("aria-current", "true");
    await expect(pane(page).locator('[tabindex="0"]')).toHaveAccessibleName("Music");
    await seek(page, 9);
    await expect(current(page)).toHaveText("First line");
    await seek(page, 16);
    await expect(current(page)).toHaveText("Second line");
    await seek(page, 20);
    await expect(current(page)).toHaveAccessibleName("Music");
    await seek(page, 31);
    await expect(current(page)).toHaveText("After the solo");
    await seek(page, 45);
    await expect(current(page)).toHaveAccessibleName("Music");
    await expect(marks(page).last()).toHaveAttribute("aria-current", "true");
  });

  test("it is marked and placed like a line without moving the lines, its notes the colour of a line, and a press seeks to it", async ({ app, page }) => {
    await play(app, page);
    await seek(page, 9);
    await showPane(page);
    const solo = pane(page).getByRole("button", { name: "After the solo", exact: true });
    const where = () => solo.evaluate((el) => el.offsetTop);
    const before = await where();
    const mark = marks(page).nth(1);
    const colour = () => mark.evaluate((el) => getComputedStyle(el).color);
    // A line's colours (player.css): --fg-0 for the one being sung, --fg-1 for the others.
    await expect.poll(colour, { message: "the others' colour while not current" }).toBe(await token(page, "--fg-1"));
    await seek(page, 20);
    await expect(mark).toHaveAttribute("aria-current", "true");
    expect(await where(), "the rows around it stay where they are").toBe(before);
    await expect.poll(colour, { message: "the sung line's colour while current" }).toBe(await token(page, "--fg-0"));
    // As high as a line of words.
    const [m, line] = await Promise.all([mark.boundingBox(), solo.boundingBox()]);
    expect(Math.abs(m.height - line.height)).toBeLessThanOrEqual(1);
    await expect
      .poll(async () => {
        const p = await place(page);
        return p > 0.2 && p < 0.42 ? "a third from the top" : p;
      })
      .toBe("a third from the top");
    // No blue and no colour emoji: an icon of the set, drawn in the text's colour.
    expect(await mark.locator("svg").getAttribute("stroke")).toBe("currentColor");
    await seek(page, 31);
    await mark.click();
    expect(await audioTime(page)).toBeCloseTo(17, 3);
    await expect(mark).toHaveAttribute("aria-current", "true");
  });
});
