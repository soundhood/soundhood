// The lyrics on the Playing screen: they follow the song, a line seeks, the user's own scrolling is
// left alone, they swap with the artwork where they have no column, and a slow answer never shows
// under another song. The fixture: Paper Bloom has timed lyrics, Static Garden plain ones, the rest none
// (mock-entry.mjs `lyrics`).
import { expect, test } from "./harness.mjs";
import { openPlayer, openPlaylist, playSong } from "./ui.mjs";

const TIMED = "Paper Bloom - Mira Velloux.mp3";
const NEXT = "Static Comets - Anouk Lirr.opus";

/**
 * A position that can be set on every project: the desktop's mocked files answer no range requests, so
 * Chromium cannot seek in them. Each file keeps its own, as a newly loaded song starts at 0.
 */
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

/** Opens Playing with a song of Late Night. `lyrics` replaces what the mock answers, by file name. */
async function play(app, page, song, { lyrics = {}, size } = {}) {
  if (size) await page.setViewportSize(size);
  await page.addInitScript(seekable);
  await page.addInitScript((own) => Object.assign(window.__soundhoodMock.lyrics, own), lyrics);
  await app.open();
  await openPlaylist(page, "Late Night");
  await playSong(app, page, song);
  await openPlayer(page);
  await app.settled("lyrics");
}

/** Sixty lines, one every 50 ms of the 3-second song: more than any pane shows. */
const MANY = { kind: "timed", generated: false, lines: Array.from({ length: 60 }, (_, i) => ({ time: i / 20, text: `Line number ${i}` })) };

const seek = (page, seconds) => page.evaluate((s) => { document.querySelector("audio").currentTime = s; }, seconds);
const audioTime = (page) => page.evaluate(() => document.querySelector("audio").currentTime);
const pane = (page) => page.locator(".LyricsPane-lines").filter({ visible: true });
const current = (page) => pane(page).locator(".LyricsLine.is-current");
const lyricsButton = (page) => page.locator(".FullPlayer").getByRole("button", { name: "Lyrics", exact: true });
/** Shows the lyrics: on a shell with a column for them there is nothing to press. */
async function show(page) {
  if (await lyricsButton(page).isVisible()) await lyricsButton(page).click();
  await expect(pane(page)).toBeVisible();
}
/** Where the current line is in the pane, from its top, as a share of the pane's height. */
const place = (page) =>
  pane(page).evaluate((p) => {
    const line = p.querySelector(".is-current").getBoundingClientRect();
    const box = p.getBoundingClientRect();
    return (line.top - box.top) / box.height;
  });
/** Waits until the current line is about a third from the pane's top. */
const aThird = (page, what = "the current line a third from the top", timeout = 5000) =>
  expect
    .poll(
      async () => {
        const p = await place(page);
        return p > 0.2 && p < 0.42 ? "there" : p;
      },
      { message: what, timeout },
    )
    .toBe("there");
const scrollTop = (page) => pane(page).evaluate((p) => p.scrollTop);

test.describe("lyrics @desktop @phone", { tag: ["@desktop", "@phone"] }, () => {
  test("follow the song and stay a third from the top; a press on a line seeks there", async ({ app, page }) => {
    await play(app, page, "Paper Bloom", { lyrics: { [TIMED]: MANY } });
    await show(page);
    for (const [at, line] of [[1.01, 23], [2.01, 43], [0.51, 13]]) {
      await seek(page, at);
      // A line is taken up to 0.15 s early.
      await expect(current(page)).toHaveText(`Line number ${line}`);
      await expect(current(page)).toHaveAttribute("aria-current", "true");
      await aThird(page, `line ${line} a third from the top`);
    }
    await pane(page).getByRole("button", { name: "Line number 20", exact: true }).click();
    expect(await audioTime(page)).toBeCloseTo(1, 3);
    await expect(current(page)).toHaveText("Line number 23");
  });

  test("the pane does not fight the user's own scrolling, and follows again a little later", async ({ app, page }, testInfo) => {
    const touch = !!testInfo.project.use.hasTouch;
    await play(app, page, "Paper Bloom", { lyrics: { [TIMED]: MANY } });
    await show(page);
    await seek(page, 1);
    await aThird(page);
    await page.waitForTimeout(400);
    const before = await scrollTop(page);
    if (touch) {
      const box = await pane(page).boundingBox();
      const cdp = await page.context().newCDPSession(page);
      const point = (share) => [{ x: Math.round(box.x + box.width / 2), y: Math.round(box.y + box.height * share) }];
      await cdp.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: point(0.8) });
      for (let share = 0.75; share > 0.2; share -= 0.05) await cdp.send("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: point(share) });
      await cdp.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
    } else {
      await pane(page).hover();
      await page.mouse.wheel(0, 900);
    }
    await page.waitForTimeout(300);
    const mine = await scrollTop(page);
    expect(mine).toBeGreaterThan(before + 100);
    // The song goes on: the marked line moves, the pane stays where the user left it.
    await seek(page, 1.5);
    await expect(current(page)).toHaveText("Line number 33");
    await page.waitForTimeout(600);
    expect(await scrollTop(page)).toBe(mine);
    // Four seconds after the last scroll it takes the line back into view.
    await aThird(page, "followed again", 8000);
  });

  test("back at the start, before the first line, the lyrics are at their top again", async ({ app, page }) => {
    const late = { kind: "timed", generated: false, lines: Array.from({ length: 60 }, (_, i) => ({ time: 1 + i / 30, text: `Line number ${i}` })) };
    await play(app, page, "Paper Bloom", { lyrics: { [TIMED]: late } });
    await show(page);
    await seek(page, 2.9);
    await aThird(page);
    expect(await scrollTop(page)).toBeGreaterThan(100);
    await seek(page, 0.2);
    await expect(current(page)).toHaveCount(0);
    await expect.poll(() => scrollTop(page), { message: "the top" }).toBe(0);
  });

  test("lines of one time are one: both marked, the first one placed; the phone shows the first and the next", async ({ app, page }) => {
    const two = Array.from({ length: 40 }, (_, i) => [
      { time: 0.1 + i / 15, text: `Original ${i}` },
      { time: 0.1 + i / 15, text: `Translation ${i}` },
    ]).flat();
    await play(app, page, "Paper Bloom", { lyrics: { [TIMED]: { kind: "timed", generated: false, lines: two } } });
    await seek(page, 1.1);
    const peek = page.locator(".LyricsPeek").filter({ visible: true });
    if (await peek.count()) await expect(peek.locator("span")).toHaveText(["Original 17", "Original 18"]);
    await show(page);
    await expect(current(page)).toHaveText(["Original 17", "Translation 17"]);
    await expect(pane(page).locator('[aria-current="true"]')).toHaveCount(2);
    await expect(pane(page).locator('[tabindex="0"]')).toHaveText(["Original 17"]);
    await expect
      .poll(
        () =>
          pane(page).evaluate((p) => {
            const share = (p.querySelector(".is-current").getBoundingClientRect().top - p.getBoundingClientRect().top) / p.clientHeight;
            return share > 0.2 && share < 0.42 ? "there" : share;
          }),
        { message: "the first one a third from the top" },
      )
      .toBe("there");
  });

  test("a line of a right to left language reads and starts from the right", async ({ app, page }) => {
    const hebrew = "\u05e9\u05dc\u05d5\u05dd \u05dc\u05da, Anna!";
    await play(app, page, "Paper Bloom", { lyrics: { [TIMED]: { kind: "timed", generated: false, lines: [{ time: 0.1, text: hebrew }, { time: 2.5, text: "Left to right!" }] } } });
    await seek(page, 0.5);
    const peek = page.locator(".LyricsPeek").filter({ visible: true });
    if (await peek.count()) expect(await peek.locator("span").first().evaluate((el) => getComputedStyle(el).direction)).toBe("rtl");
    await show(page);
    const look = (text) =>
      pane(page)
        .getByRole("button", { name: text, exact: true })
        .evaluate((el) => {
          const range = document.createRange();
          range.selectNodeContents(el);
          const words = range.getBoundingClientRect();
          const box = el.getBoundingClientRect();
          return { direction: getComputedStyle(el).direction, fromLeft: words.left - box.left, fromRight: box.right - words.right };
        });
    const rtl = await look(hebrew);
    expect(rtl.direction).toBe("rtl");
    expect(rtl.fromRight).toBeLessThan(2);
    expect(rtl.fromLeft).toBeGreaterThan(20);
    const ltr = await look("Left to right!");
    expect(ltr.direction).toBe("ltr");
    expect(ltr.fromLeft).toBeLessThan(2);
  });

  test("a press on a line leaves the focus on the title, so Space still plays and pauses", async ({ app, page }) => {
    await play(app, page, "Paper Bloom", { lyrics: { [TIMED]: MANY } });
    await show(page);
    await page.locator('.FullPlayer :is(h1, h2)[tabindex="-1"]').filter({ visible: true }).first().focus();
    await pane(page).getByRole("button", { name: "Line number 4", exact: true }).click();
    expect(await page.evaluate(() => document.activeElement?.matches("h1, h2"))).toBe(true);
    const button = page.locator('button[aria-label="Pause"], button[aria-label="Play"]').filter({ visible: true }).first();
    const before = await button.getAttribute("aria-label");
    await page.keyboard.press(" ");
    await expect(button).not.toHaveAttribute("aria-label", before);
    expect(await audioTime(page)).toBeCloseTo(0.2, 3);
  });

  test("by keyboard: one Tab stop, Up and Down between the lines, Enter seeks", async ({ app, page }) => {
    await play(app, page, "Paper Bloom", { lyrics: { [TIMED]: MANY } });
    await show(page);
    await expect(pane(page).locator('[tabindex="0"]')).toHaveCount(1);
    await current(page).focus();
    for (const key of ["ArrowDown", "ArrowDown", "ArrowUp", "ArrowDown"]) await page.keyboard.press(key);
    const line = Number((await page.evaluate(() => document.activeElement.textContent)).split(" ").at(-1));
    await page.keyboard.press("Enter");
    expect(await audioTime(page)).toBeCloseTo(line / 20, 3);
    await page.keyboard.press("End");
    await expect(pane(page).getByRole("button", { name: "Line number 59", exact: true })).toBeFocused();
    await page.keyboard.press("Home");
    await expect(pane(page).getByRole("button", { name: "Line number 0", exact: true })).toBeFocused();
  });

  test("the badge says which were generated; plain lyrics are text, all of it, with nothing to press", async ({ app, page }) => {
    await play(app, page, "Paper Bloom");
    await show(page);
    await expect(page.locator(".LyricsPane-head")).toHaveText("Generated");
    await page.keyboard.press("Escape");
    await expect(page.locator(".FullPlayer")).toHaveCount(0);
    await playSong(app, page, "Static Garden");
    await openPlayer(page);
    await app.settled("lyrics");
    await show(page);
    await expect(page.locator(".LyricsPane-head")).toHaveCount(0);
    await expect(pane(page).locator("p")).toHaveText(["Static in the garden", "Nobody at home", " ", "Leave the radio running", "Leave the lights alone"]);
    await expect(pane(page).getByRole("button")).toHaveCount(0);
    await expect(page.locator(".LyricsPeek")).toHaveCount(0);
  });

  test("no stale lyrics: a slow answer never shows under another song", async ({ app, page }) => {
    const own = (text) => ({ kind: "timed", generated: false, lines: [{ time: 0, text }] });
    await play(app, page, "Paper Bloom", { lyrics: { [TIMED]: own("Words of the first"), [NEXT]: own("Words of the second") } });
    await show(page);
    await expect(pane(page)).toContainText("Words of the first");
    const next = page.getByRole("button", { name: "Next" }).filter({ visible: true }).first();
    const title = page.locator(".FullPlayer-title, .FullPlayer-desk h1").filter({ visible: true });
    // The second song's lyrics take a while: the first one's are gone meanwhile.
    await page.evaluate(() => { window.__soundhoodMock.delay.lyrics = 700; });
    await next.click();
    await expect(title).toHaveText("Static Comets");
    await expect(page.getByText("Words of the first")).toHaveCount(0);
    await expect(page.getByText("No lyrics for this song")).toHaveCount(0);
    await expect(pane(page)).toContainText("Words of the second");
    // Back and on again at once: the answer for the song that left comes late and is dropped.
    await page.getByRole("button", { name: "Previous" }).filter({ visible: true }).first().click();
    await expect(title).toHaveText("Paper Bloom");
    await page.evaluate(() => { window.__soundhoodMock.delay.lyrics = 0; });
    await next.click();
    await expect(title).toHaveText("Static Comets");
    await expect(pane(page)).toContainText("Words of the second");
    await page.waitForTimeout(900);
    await expect(page.getByText("Words of the first")).toHaveCount(0);
    // On to a song without any: the artwork, and no box for lyrics.
    await next.click();
    await expect(title).not.toHaveText("Static Comets");
    await app.settled();
    await expect(page.locator(".LyricsPane")).toHaveCount(0);
    await expect(page.locator(".FullPlayer-art")).toBeVisible();
  });

  test("a host that refuses: the button is greyed, and a press says they could not be read", async ({ app, page }) => {
    await page.addInitScript(() => {
      const call = window.__TAURI_INTERNALS__.invoke;
      window.__TAURI_INTERNALS__.invoke = (cmd, args, o) => (cmd === "lyrics" ? Promise.reject("not in the library") : call(cmd, args, o));
    });
    await app.open();
    await openPlaylist(page, "Late Night");
    await playSong(app, page, "Paper Bloom");
    await openPlayer(page);
    await app.settled();
    await expect(page.locator(".LyricsPane")).toHaveCount(0);
    // The Lyrics button of a song without lyrics: greyed (lyrics-lookup.spec.mjs).
    await expect(lyricsButton(page)).toHaveAttribute("aria-disabled", "true");
    await expect(page.locator(".FullPlayer-art")).toBeVisible();
    // Not "none": a press says they could not be read (the reason goes to the log), and offers no lookup.
    await lyricsButton(page).click({ force: true });
    const said = page.locator(".Toast").filter({ hasText: "The lyrics of Paper Bloom could not be read." });
    await expect(said).toBeVisible();
    await expect(said.getByRole("button")).toHaveCount(0);
    await expect(page.locator(".Toast").filter({ hasText: "has lyrics now" })).toHaveCount(0);
    expect(await page.evaluate(() => window.__soundhoodIpc.calls.includes("enrich_lyrics_known"))).toBe(false);
  });

  test("the command gets the song's path and the library folder", async ({ app, page }) => {
    await page.addInitScript(() => {
      const call = window.__TAURI_INTERNALS__.invoke;
      window.__asked = [];
      window.__TAURI_INTERNALS__.invoke = (cmd, args, o) => {
        if (cmd === "lyrics") window.__asked.push(args);
        return call(cmd, args, o);
      };
    });
    await app.open();
    await openPlaylist(page, "Late Night");
    await playSong(app, page, "Paper Bloom");
    await openPlayer(page);
    await app.settled("lyrics");
    const asked = await page.evaluate(() => window.__asked);
    expect(new Set(asked.map((a) => JSON.stringify(a)))).toEqual(new Set([JSON.stringify({ path: `${app.data.root}/Archive/${TIMED}`, libraryDir: app.data.root })]));
  });
});

test.describe("lyrics where they have no column @desktop @phone", { tag: ["@desktop", "@phone"] }, () => {
  test("the button swaps the artwork for the lyrics and back, and stays so for the next song", async ({ app, page }, testInfo) => {
    const name = testInfo.project.name;
    test.skip(!["desktop-1280x800", "phone-390x844"].includes(name), "a small window and the phone");
    await play(app, page, "Paper Bloom", { ...(name.startsWith("desktop") ? { size: { width: 760, height: 520 } } : {}), lyrics: { [NEXT]: MANY } });
    const art = page.locator(".FullPlayer-art");
    await expect(lyricsButton(page)).toHaveAttribute("aria-pressed", "false");
    await expect(art).toBeVisible();
    await lyricsButton(page).click();
    await expect(art).toBeHidden();
    await expect(pane(page)).toBeVisible();
    await page.getByRole("button", { name: "Next" }).filter({ visible: true }).first().click();
    await expect(pane(page)).toContainText("Line number 0");
    await expect(art).toBeHidden();
    await lyricsButton(page).click();
    await expect(art).toBeVisible();
    await expect(pane(page)).toHaveCount(0);
    // Esc still closes the player, lyrics open or not.
    await lyricsButton(page).click();
    await page.keyboard.press("Escape");
    await expect(page.locator(".FullPlayer")).toHaveCount(0);
  });

  test("a click on the Lyrics button leaves the focus on the title, so Space still plays and pauses", async ({ app, page }, testInfo) => {
    test.skip(testInfo.project.name !== "desktop-1280x800", "a small window, with a mouse");
    await play(app, page, "Paper Bloom", { size: { width: 760, height: 520 } });
    await lyricsButton(page).click();
    await expect(pane(page)).toBeVisible();
    expect(await page.evaluate(() => document.activeElement?.matches("h1, h2"))).toBe(true);
    const button = page.locator(".PlayerBar .PlayButton");
    const before = await button.getAttribute("aria-label");
    await page.keyboard.press(" ");
    await expect(button).not.toHaveAttribute("aria-label", before);
    await expect(lyricsButton(page)).toHaveAttribute("aria-pressed", "true");
    // Reached with the keyboard it has the focus, and Space presses it.
    await lyricsButton(page).focus();
    await page.keyboard.press(" ");
    await expect(lyricsButton(page)).toHaveAttribute("aria-pressed", "false");
  });

  test("a window made larger gives the lyrics their column and the artwork its place", async ({ app, page }, testInfo) => {
    test.skip(testInfo.project.name !== "desktop-1280x800", "a desktop window");
    await play(app, page, "Paper Bloom", { size: { width: 760, height: 520 }, lyrics: { [TIMED]: MANY } });
    await lyricsButton(page).click();
    await seek(page, 2);
    await aThird(page);
    await page.setViewportSize({ width: 1600, height: 900 });
    await expect(page.locator(".FullPlayer-art")).toBeVisible();
    await expect(pane(page)).toBeVisible();
    await expect(lyricsButton(page)).toBeHidden();
    await aThird(page, "the line is still a third from the top");
  });

  test("the phone shows the current line and the next under the artwork; a tap shows them all", async ({ app, page }, testInfo) => {
    test.skip(testInfo.project.name !== "phone-390x844", "the phone");
    await play(app, page, "Paper Bloom", { lyrics: { [TIMED]: { kind: "timed", generated: false, lines: [{ time: 0.5, text: "First" }, { time: 1, text: "" }, { time: 2, text: "A line much longer than the width of any phone, so it ends in an ellipsis and never widens the screen" }] } } });
    const peek = page.locator(".LyricsPeek").filter({ visible: true });
    await expect(peek.locator("span")).toHaveText([" ", "First"]);
    await seek(page, 0.6);
    // The next line with words, past the break.
    await expect(peek.locator("span").nth(0)).toHaveText("First");
    await expect(peek.locator("span").nth(1)).toContainText("A line much longer");
    await seek(page, 1.2);
    await expect(peek.locator("span").nth(0)).toHaveText(" ");
    const box = await peek.boundingBox();
    expect(box.x).toBeGreaterThanOrEqual(8);
    expect(box.x + box.width).toBeLessThanOrEqual(382);
    await peek.tap();
    await expect(pane(page)).toBeVisible();
    await expect(peek).toBeHidden();
  });

  test("with reduced motion the lines jump instead of gliding", async ({ app, page }, testInfo) => {
    test.skip(testInfo.project.name !== "desktop-1280x800", "one size");
    await page.emulateMedia({ reducedMotion: "reduce" });
    await page.addInitScript(() => {
      window.__scrolls = [];
      const to = Element.prototype.scrollTo;
      Element.prototype.scrollTo = function (o) {
        if (this.classList.contains("LyricsPane-lines")) window.__scrolls.push(o.behavior);
        return to.call(this, o);
      };
    });
    await play(app, page, "Paper Bloom", { lyrics: { [TIMED]: MANY } });
    await seek(page, 1);
    await seek(page, 2);
    await aThird(page);
    expect(new Set(await page.evaluate(() => window.__scrolls))).toEqual(new Set(["auto"]));
  });
});

test.describe("the player bar's Lyrics button @desktop", { tag: "@desktop" }, () => {
  const barButton = (page) => page.locator(".PlayerBar").getByRole("button", { name: "Lyrics", exact: true });
  const full = (page) => page.locator(".FullPlayer").filter({ visible: true });
  const SIZES = [[760, 520], [1080, 600], [1280, 800]];

  /** Plays a song of Late Night and stays in the list. */
  async function inList(app, page, song, size) {
    if (size) await page.setViewportSize({ width: size[0], height: size[1] });
    await app.open();
    await expect(barButton(page), "nothing plays").toHaveCount(0);
    await openPlaylist(page, "Late Night");
    await playSong(app, page, song);
    await app.settled("lyrics");
  }

  for (const size of SIZES) {
    test(`opens Playing with the lyrics in view, and closes it again (${size.join("x")})`, async ({ app, page }, testInfo) => {
      test.skip(testInfo.project.name !== "desktop-1280x800", "the sizes run from one project");
      await inList(app, page, "Paper Bloom", size);
      await expect(barButton(page)).toHaveAttribute("aria-pressed", "false");
      const m = await page.locator(".PlayerBar").evaluate((el) => {
        const tools = [...el.querySelectorAll(".PlayerBar-tools > *")].map((n) => n.getBoundingClientRect()).filter((r) => r.width > 1);
        return { centre: el.querySelector(".PlayerBar-centre").getBoundingClientRect().right, first: tools[0].left, last: tools.at(-1).right, bar: el.getBoundingClientRect().right };
      });
      expect(m.first, "clear of the transport").toBeGreaterThanOrEqual(m.centre);
      expect(m.last).toBeLessThanOrEqual(m.bar - 8);
      await barButton(page).dblclick(); // as one click
      await expect(pane(page)).toBeVisible();
      await expect(barButton(page)).toHaveAttribute("aria-pressed", "true");
      await page.waitForTimeout(600); // the next click is no double click
      await barButton(page).click();
      await expect(full(page)).toHaveCount(0);
      await expect(page.locator(".ScreenHeader h1")).toHaveText("Late Night");
      await expect(barButton(page)).toHaveAttribute("aria-pressed", "false");
    });
  }

  test("says what is on screen: on with a column, off over the artwork, and the next time the artwork is back", async ({ app, page }, testInfo) => {
    test.skip(testInfo.project.name !== "desktop-1280x800", "the sizes run from one project");
    await inList(app, page, "Paper Bloom", SIZES[2]);
    await page.locator(".PlayerBar-title").click();
    await expect(pane(page), "the column").toBeVisible();
    await expect(barButton(page)).toHaveAttribute("aria-pressed", "true");
    await page.setViewportSize({ width: 760, height: 520 });
    await expect(page.locator(".FullPlayer-art")).toBeVisible();
    await expect(barButton(page)).toHaveAttribute("aria-pressed", "false");
    await barButton(page).click(); // Playing is open: the lyrics come, it stays
    await expect(pane(page)).toBeVisible();
    await expect(barButton(page)).toHaveAttribute("aria-pressed", "true");
    await expect(lyricsButton(page)).toHaveAttribute("aria-pressed", "true");
    await page.waitForTimeout(600);
    await page.locator(".PlayerBar-title").click();
    await expect(full(page)).toHaveCount(0);
    await page.waitForTimeout(600);
    await page.locator(".PlayerBar-title").click();
    await expect(page.locator(".FullPlayer-art")).toBeVisible();
    await expect(pane(page)).toHaveCount(0);
  });

  test("a song without lyrics has it greyed; a press says why and stays where it is", async ({ app, page }) => {
    await inList(app, page, "Glass Engine");
    await expect(barButton(page)).toHaveAttribute("aria-disabled", "true");
    await expect(barButton(page)).toHaveAccessibleDescription("No lyrics for this song");
    const grey = await page.evaluate(() => {
      const probe = document.body.appendChild(document.createElement("i"));
      probe.style.color = "var(--fg-disabled)";
      const { color } = getComputedStyle(probe);
      probe.remove();
      return color;
    });
    await expect(barButton(page)).toHaveCSS("color", grey);
    await barButton(page).click({ force: true });
    await expect(page.locator(".Toast").filter({ hasText: "No lyrics for Glass Engine" })).toBeVisible();
    await expect(full(page)).toHaveCount(0);
    // The next song has some: the same button is out of the grey.
    await playSong(app, page, "Paper Bloom");
    await expect(barButton(page)).not.toHaveAttribute("aria-disabled");
  });
});

test.describe("lyrics behind the mini player @phone", { tag: "@phone" }, () => {
  test("are read when Playing opens, not before", async ({ app, page }, testInfo) => {
    test.skip(testInfo.project.name !== "phone-390x844", "the phone");
    const asked = () => page.evaluate(() => window.__soundhoodIpc.calls.filter((c) => c === "lyrics").length);
    await app.open();
    await openPlaylist(page, "Late Night");
    await playSong(app, page, "Paper Bloom");
    expect(await asked()).toBe(0);
    await openPlayer(page);
    await app.settled("lyrics");
    expect(await asked()).toBeGreaterThan(0);
  });
});
