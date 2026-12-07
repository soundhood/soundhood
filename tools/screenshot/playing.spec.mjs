// The Playing screen's layout, measured: nothing cut off or touching an edge, no dead band, the
// background over the whole main area, the phone's tabs under it. Phone sizes run from the 390x844
// project, the PC's from 1280x800, the tablet's at 834x1194.
import { expect, test } from "./harness.mjs";
import { goTo, openPlayer, openPlaylist, playSong } from "./ui.mjs";

const LONG = "Paper Bloom in the Long Afternoon of Supercalifragilisticexpialidocious Orchards (Live at the Old Harbour, Remastered)";

/** Opens Playing with `song` at `size`; `long` gives Paper Bloom a title that fills four lines. */
async function play(app, page, size, song, { long = false, text = 1 } = {}) {
  const [width, height] = size.split("x").map(Number);
  await page.setViewportSize({ width, height });
  await page.addInitScript(
    ([path, libraryDir, title, scale]) => {
      if (scale !== 1) window.__soundhoodMock.store.set("text_scale", scale);
      if (title) window.__TAURI_INTERNALS__.invoke("write_tags", { args: { path, libraryDir, title, artist: "Mira Velloux, Orrin Tal, Teodor Fenn and the Saltwater Radio Orchestra" } });
    },
    [`${app.data.root}/Archive/Paper Bloom - Mira Velloux.mp3`, app.data.root, long ? LONG : "", text],
  );
  await app.open();
  await openPlaylist(page, "Late Night");
  await playSong(app, page, long ? "Paper Bloom in" : song);
  await openPlayer(page);
  await app.settled("lyrics");
  await settled(page);
}

/** The slide up and any resize are over. */
const settled = (page) =>
  page.evaluate(async () => {
    await document.fonts.ready;
    await Promise.all(document.querySelector(".FullPlayer").getAnimations().map((a) => a.finished.catch(() => {})));
    await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
  });

/** The boxes of the parts on screen, the areas they must stay in, and what overflows. */
const measure = (page) =>
  page.evaluate(() => {
    const box = (el) => {
      const r = el.getBoundingClientRect();
      return { x: r.left, y: r.top, right: r.right, bottom: r.bottom, w: r.width, h: r.height };
    };
    const shown = (sel) => [...document.querySelectorAll(sel)].filter((el) => el.getClientRects().length > 0 && el.getBoundingClientRect().height > 0);
    const full = document.querySelector(".FullPlayer");
    const parts = {};
    for (const [name, sel] of Object.entries({
      close: ".FullPlayer-top .IconButton",
      source: ".FullPlayer-source",
      art: ".FullPlayer-art",
      lines: ".FullPlayer-lines",
      peek: ".FullPlayer-peek",
      title: ".FullPlayer-title, .FullPlayer-desk h1",
      artist: ".FullPlayer-artist",
      facts: ".FullPlayer-facts",
      slider: ".FullPlayer .SliderRow",
      transport: ".FullPlayer .Transport",
      actions: ".FullPlayer-actions",
    })) {
      const el = shown(sel)[0];
      if (el) parts[name] = box(el);
    }
    return {
      main: box(document.querySelector(".Shell-main")),
      full: box(full),
      parts,
      lyrics: shown(".FullPlayer-lyrics").map(box)[0] ?? null,
      under: shown(".Shell-bottom > *, .Shell-bar").map(box),
      tabs: shown(".BottomTabs").map(box)[0] ?? null,
      buttons: shown(".FullPlayer-actions button").map(box),
      scrolls: full.scrollHeight - full.clientHeight,
      // Tight letter spacing and the ellipsis count a pixel or two past the last letter.
      wide: shown(".FullPlayer h1, .FullPlayer h2, .FullPlayer-artist, .FullPlayer-facts, .FullPlayer-desk").filter((el) => el.scrollWidth > el.clientWidth + 3 && getComputedStyle(el).textOverflow !== "ellipsis").map((el) => `${el.className || el.tagName} ${el.scrollWidth} in ${el.clientWidth}`),
      page: { w: document.documentElement.scrollWidth, h: document.documentElement.scrollHeight },
      viewport: { w: innerWidth, h: innerHeight },
    };
  });

/** Every part whole inside the main area with room to its edges, none over another, nothing to scroll. */
function nothingCut(m, { edge = 8, scroll = false } = {}) {
  expect(m.page, "the page itself never scrolls").toEqual(m.viewport);
  if (!scroll) expect(m.scrolls, "nothing to scroll").toBeLessThanOrEqual(1);
  expect(m.wide, "text wider than its box").toEqual([]);
  for (const [name, b] of Object.entries(m.parts)) {
    expect(b.x - m.main.x, `${name}: left edge`).toBeGreaterThanOrEqual(edge);
    expect(m.main.right - b.right, `${name}: right edge`).toBeGreaterThanOrEqual(edge);
    expect(b.y - m.main.y, `${name}: top edge`).toBeGreaterThanOrEqual(name === "close" || name === "source" ? 0 : edge);
    if (!scroll) expect(m.main.bottom - b.bottom, `${name}: bottom edge`).toBeGreaterThanOrEqual(4);
  }
  for (const u of m.under) expect(u.y, "the bars under the player start where it ends").toBeGreaterThanOrEqual(m.main.bottom - 1);
  const list = Object.entries(m.parts).filter(([n]) => n !== "source");
  if (m.lyrics) list.push(["lyrics", m.lyrics]);
  for (const [i, [a, p]] of list.entries()) {
    for (const [b, q] of list.slice(i + 1)) {
      const over = Math.min(p.right, q.right) - Math.max(p.x, q.x) > 1 && Math.min(p.bottom, q.bottom) - Math.max(p.y, q.y) > 1;
      expect(over, `${a} over ${b}`).toBe(false);
    }
  }
}

/** The background is the main area, edge to edge. */
function fillsMain(m) {
  for (const k of ["x", "y", "right", "bottom"]) expect(Math.abs(m.full[k] - m.main[k]), `the background's ${k}`).toBeLessThanOrEqual(1);
}

test.describe("the phone's Playing @phone", { tag: "@phone" }, () => {
  test.beforeEach(({}, testInfo) => {
    test.skip(testInfo.project.name !== "phone-390x844", "the phone sizes run from the 390x844 project");
  });

  for (const size of ["360x640", "390x844", "412x917"]) {
    test(`fills the height above the tabs, nothing cut off (${size})`, async ({ app, page }) => {
      const height = Number(size.split("x")[1]);
      for (const [song, opts] of [["Lunar Comets", {}], ["Paper Bloom", {}], ["Paper Bloom", { long: true }]]) {
        await play(app, page, size, song, opts);
        const m = await measure(page);
        await test.info().attach("measured", { body: JSON.stringify(m) });
        fillsMain(m);
        nothingCut(m);
        // The tabs: on screen, whole, Playing current; no mini player.
        await expect(page.locator(".BottomTabs")).toBeInViewport({ ratio: 1 });
        await expect(page.locator('.BottomTabs-tab[aria-selected="true"]')).toHaveText("Playing");
        await expect(page.locator(".MiniPlayer")).toBeHidden();
        // No dead band: the actions sit on the tabs, the artwork fills its place.
        expect(m.tabs.y - m.parts.actions.bottom, "gap over the tabs").toBeLessThanOrEqual(24);
        const below = m.parts.lines ?? m.parts.title;
        expect(below.y - m.parts.art.bottom, "gap under the artwork").toBeLessThanOrEqual(76);
        expect(m.parts.art.y - m.parts.close.bottom, "gap over the artwork").toBeLessThanOrEqual(76);
        expect(Math.abs(m.parts.art.w - m.parts.art.h), "a square").toBeLessThanOrEqual(1);
        const room = m.full.w - 32;
        if (height >= 844) expect(m.parts.art.w, "the artwork takes the width").toBeGreaterThanOrEqual(room * 0.85);
        else expect(m.parts.art.w).toBeGreaterThanOrEqual(200);
        // The current line and the next only where they fit, and only for timed lyrics.
        expect(!!m.parts.lines, "lines under the artwork").toBe(song === "Paper Bloom" && height >= 844);
      }
    });

    test(`at 130 percent text nothing overlaps, and what does not fit scrolls (${size})`, async ({ app, page }) => {
      await play(app, page, size, "Paper Bloom", { long: true, text: 1.3 });
      const m = await measure(page);
      fillsMain(m);
      nothingCut(m, { scroll: true });
      if (size !== "360x640") expect(m.scrolls).toBeLessThanOrEqual(1);
      const more = page.locator(".FullPlayer").getByRole("button", { name: /^More for/ });
      await more.scrollIntoViewIfNeeded();
      await expect(more).toBeInViewport({ ratio: 1 });
      await more.tap();
      await expect(page.getByRole("menu", { name: /^More for/ })).toBeVisible();
    });
  }

  test("a very low screen scrolls to its last button", async ({ app, page }) => {
    await play(app, page, "390x400", "Paper Bloom");
    const m = await measure(page);
    nothingCut(m, { scroll: true });
    expect(m.scrolls).toBeGreaterThan(1);
    const queue = page.locator(".FullPlayer").getByRole("button", { name: "Queue", exact: true });
    await queue.scrollIntoViewIfNeeded();
    const box = await queue.boundingBox();
    expect(box.y + box.height).toBeLessThanOrEqual(m.tabs.y);
  });

  test("the tabs work from it, and it closes as before", async ({ app, page }) => {
    await play(app, page, "390x844", "Lunar Comets");
    await goTo(page, "Artists");
    await expect(page.locator(".FullPlayer")).toHaveCount(0);
    await expect(page.locator(".ScreenHeader h1")).toHaveText("Artists");
    await expect(page.locator(".MiniPlayer")).toBeVisible();
    await goTo(page, "Playing");
    await expect(page.locator(".FullPlayer")).toBeVisible();
    // The tab it was opened from goes back to what was there.
    await goTo(page, "Artists");
    await expect(page.locator(".ScreenHeader h1")).toHaveText("Artists");
    for (const close of ["Escape", "button", "swipe"]) {
      await goTo(page, "Playing");
      await expect(page.locator(".FullPlayer")).toBeVisible();
      await settled(page);
      if (close === "Escape") await page.keyboard.press("Escape");
      else if (close === "button") await page.getByRole("button", { name: "Close the player" }).tap();
      else await swipeDown(page, ".FullPlayer-art");
      await expect(page.locator(".FullPlayer"), close).toHaveCount(0);
      await expect(page.locator(".MiniPlayer")).toBeVisible();
    }
  });

  test("a finger on the lyrics scrolls them and never closes the player", async ({ app, page }) => {
    await play(app, page, "390x844", "Static Garden");
    await page.locator(".FullPlayer").getByRole("button", { name: "Lyrics", exact: true }).tap();
    await expect(page.locator(".LyricsPane")).toBeVisible();
    await swipeDown(page, ".LyricsPane p");
    await page.waitForTimeout(600);
    await expect(page.locator(".FullPlayer")).toBeVisible();
    await expect(page.locator(".FullPlayer")).not.toHaveClass(/is-leaving/);
  });
});

/** A finger drawn 200 px down from the middle of `selector` (real touch input: touch-action counts). */
async function swipeDown(page, selector) {
  const box = await page.locator(selector).first().boundingBox();
  const cdp = await page.context().newCDPSession(page);
  const touch = (type, dy) =>
    cdp.send("Input.dispatchTouchEvent", { type, touchPoints: type === "touchEnd" ? [] : [{ x: box.x + box.width / 2, y: box.y + box.height / 2 + dy }] });
  await touch("touchStart", 0);
  for (let dy = 20; dy <= 200; dy += 20) await touch("touchMove", dy);
  await touch("touchEnd", 200);
  await cdp.detach();
}

test.describe("the PC's Playing @desktop", { tag: "@desktop" }, () => {
  test.beforeEach(({}, testInfo) => {
    test.skip(testInfo.project.name !== "desktop-1280x800", "every size runs from the 1280x800 project");
  });

  /** The box around the artwork and the text. */
  const around = (m) => {
    const bs = ["art", "title", "facts", "actions", "source"].map((n) => m.parts[n]);
    return {
      x: Math.min(...bs.map((b) => b.x)),
      y: Math.min(...bs.map((b) => b.y)),
      right: Math.max(...bs.map((b) => b.right)),
      bottom: Math.max(...bs.map((b) => b.bottom)),
    };
  };

  for (const [size, queue] of [
    ["760x520", false],
    ["863x624", false],
    ["1080x720", true],
    ["1280x800", false],
    ["1280x800", true],
    ["1920x1080", false],
    ["1920x1080", true],
    ["2560x1300", false],
    ["2560x1300", true],
  ]) {
    const name = `${size}${queue ? " with the queue" : ""}`;

    test(`without lyrics: centred, as large as the area allows, nothing cut off (${name})`, async ({ app, page }) => {
      for (const song of ["Lunar Comets", "Glass Engine"]) {
        await play(app, page, size, song);
        if (queue) {
          await page.keyboard.press("q");
          await expect(page.locator(".RightPane")).toBeVisible();
          await settled(page);
        }
        const m = await measure(page);
        fillsMain(m);
        nothingCut(m, { edge: 12 });
        // No lyrics box and no two lines; the Lyrics button greyed, in the action row.
        expect(m.lyrics).toBe(null);
        expect(m.parts.peek).toBeUndefined();
        await expect(page.locator(".LyricsPane")).toHaveCount(0);
        await expect(page.locator(".FullPlayer").getByRole("button", { name: "Lyrics", exact: true })).toHaveAttribute("aria-disabled", "true");
        expect(m.parts.art.w, "the artwork").toBeGreaterThanOrEqual(Math.min(0.38 * m.main.w, 0.6 * m.main.h));
        const b = around(m);
        expect(Math.abs((b.x + b.right) / 2 - (m.main.x + m.main.right) / 2), "centred across").toBeLessThanOrEqual(24);
        expect(Math.abs((b.y + b.bottom) / 2 - (m.main.y + m.main.bottom) / 2), "centred in height").toBeLessThanOrEqual(24);
      }
    });

    test(`with lyrics and a long title nothing is cut off (${name})`, async ({ app, page }) => {
      for (const text of [1, 1.3]) {
        await play(app, page, size, "Paper Bloom", { long: true, text });
        if (queue) {
          await page.keyboard.press("q");
          await expect(page.locator(".RightPane")).toBeVisible();
          await settled(page);
        }
        const m = await measure(page);
        fillsMain(m);
        // At the smallest sizes a title of four lines at 130 percent may need a scroll.
        nothingCut(m, { edge: 12, scroll: text > 1 });
        if (Number(size.split("x")[1]) >= 800) expect(m.scrolls, "nothing to scroll").toBeLessThanOrEqual(1);
        const button = page.locator(".FullPlayer").getByRole("button", { name: "Lyrics", exact: true });
        if (Number(size.split("x")[1]) >= 800) {
          // A column that fills the height left, and no button.
          expect(m.lyrics.bottom, "the lyrics end with the main area").toBeGreaterThanOrEqual(m.main.bottom - 2);
          const beside = m.lyrics.x >= m.parts.art.right;
          if (beside) expect(m.lyrics.y).toBeLessThanOrEqual(m.main.y + 2);
          else expect(m.lyrics.y - Math.max(m.parts.art.bottom, m.parts.actions.bottom)).toBeLessThanOrEqual(48);
          expect(m.lyrics.w).toBeGreaterThanOrEqual(300);
          await expect(button).toBeHidden();
          expect(m.parts.peek, "no two lines over the title beside the column").toBeUndefined();
        } else {
          // No room for a column: the two lines over the title, and the button swaps the artwork for the lyrics, and back.
          expect(m.lyrics).toBe(null);
          expect(m.parts.peek.bottom, "the two lines over the title").toBeLessThanOrEqual(m.parts.title.y + 1);
          await button.click();
          await expect(page.locator(".FullPlayer-art")).toBeHidden();
          const open = await measure(page);
          nothingCut(open, { edge: 12, scroll: text > 1 });
          expect(open.lyrics.w).toBeGreaterThanOrEqual(240);
          expect(open.lyrics.h).toBeGreaterThanOrEqual(120);
          expect(open.main.bottom - open.lyrics.bottom, "lyrics inside the area").toBeGreaterThanOrEqual(text > 1 ? -1000 : 0);
          await expect(button).toHaveAttribute("aria-pressed", "true");
          await button.click();
          await expect(page.locator(".FullPlayer-art")).toBeVisible();
          await expect(page.locator(".LyricsPane")).toBeHidden();
        }
      }
    });
  }

  test("the tint runs over the whole main area, whatever the width", async ({ app, page }) => {
    await play(app, page, "2560x1300", "Lunar Comets");
    const tint = await page.evaluate(() => {
      const main = document.querySelector(".Shell-main").getBoundingClientRect();
      const y = main.top + 4;
      // Left edge, middle, right edge of the main area: the player, with its gradient, is what is there.
      return [main.left + 2, main.left + main.width / 2, main.right - 2].map((x) => {
        const el = document.elementsFromPoint(x, y).find((e) => e.classList.contains("FullPlayer"));
        return el ? getComputedStyle(el).backgroundImage.startsWith("linear-gradient") : false;
      });
    });
    expect(tint).toEqual([true, true, true]);
  });

  test("the list under Playing keeps its scroll position", async ({ app, page }) => {
    await page.setViewportSize({ width: 1280, height: 520 });
    await app.open();
    await openPlaylist(page, "Late Night");
    await playSong(app, page, "Paper Bloom");
    const main = page.locator(".Shell-main");
    await main.evaluate((el) => { el.scrollTop = 180; });
    await page.waitForTimeout(100);
    const before = await main.evaluate((el) => el.scrollTop);
    expect(before).toBeGreaterThan(100);
    await page.keyboard.press("4");
    await expect(page.locator(".FullPlayer")).toBeVisible();
    await page.waitForTimeout(200);
    await page.keyboard.press("Escape");
    await expect(page.locator(".FullPlayer")).toHaveCount(0);
    await expect.poll(() => main.evaluate((el) => el.scrollTop)).toBe(before);
  });
});

test.describe("the tablet's Playing @phone", { tag: "@phone" }, () => {
  test("stacks the artwork over the text, and puts the lyrics below both", async ({ app, page }, testInfo) => {
    test.skip(testInfo.project.name !== "tablet-834x1194", "the tablet's own size");
    await play(app, page, "834x1194", "Lunar Comets");
    const none = await measure(page);
    fillsMain(none);
    nothingCut(none, { edge: 12 });
    expect(none.parts.title.y).toBeGreaterThan(none.parts.art.bottom);
    expect(none.parts.art.w).toBeGreaterThanOrEqual(0.6 * none.main.w);
    await play(app, page, "834x1194", "Paper Bloom", { long: true });
    const m = await measure(page);
    nothingCut(m, { edge: 12 });
    expect(m.parts.title.x).toBeGreaterThan(m.parts.art.right);
    expect(m.lyrics.y).toBeGreaterThan(m.parts.art.bottom);
    expect(m.lyrics.bottom).toBeGreaterThanOrEqual(m.main.bottom - 2);
    // On the phone's width only: no bottom tabs here.
    expect(m.tabs).toBe(null);
  });
});
