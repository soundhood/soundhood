// The equalizer: its sheet, the row in Settings and the player's button (on the mocked host, where
// nothing plays), and its sound, listened to in this Chromium while songs of three tones really play
// (the PC's from another origin with ranges, as Tauri's asset protocol serves them; the phone's from
// their bytes). The graph's rules are unit tests (app/src/features/equalizer).
import { expect, test } from "./harness.mjs";
import { closeSettings, goTo, openPlayer, openPlaylist, openSettings, playSong, row, settingRow, settle, toasts } from "./ui.mjs";
import { toneWav } from "./wav.mjs";

const BANDS = ["31 hertz", "62 hertz", "125 hertz", "250 hertz", "500 hertz", "1 kilohertz", "2 kilohertz", "4 kilohertz", "8 kilohertz", "16 kilohertz"];
const sheet = (page) => page.getByRole("dialog", { name: "Equalizer", exact: true });
const saveSheet = (page) => page.getByRole("dialog", { name: "Save preset" });
const theSwitch = (page) => sheet(page).getByRole("switch", { name: "Use the equalizer" });
const preset = (page) => sheet(page).getByRole("combobox", { name: "Preset" });
const band = (page, name) => sheet(page).getByRole("slider", { name, exact: true });
const values = (page) => sheet(page).getByRole("slider").evaluateAll((all) => all.map((s) => Number(s.getAttribute("aria-valuenow"))));
const stored = (page) => page.evaluate(() => window.__soundhoodMock.store.get("equalizer") ?? null);
const onPhone = (testInfo) => testInfo.project.use.soundhoodPlatform === "android";
const storedAs = (page, value) => page.addInitScript((v) => window.__soundhoodMock.store.set("equalizer", v), value);
const ROCK = { version: 1, on: true, preset: "rock", base: "flat", custom: null, own: [] };

/** Opens the sheet from Settings (Sound). */
async function openEqualizer(app, page) {
  await openSettings(app, page);
  await page.locator(".SettingsSheet .SettingRow-open", { hasText: "Equalizer" }).click();
  await expect(sheet(page)).toBeVisible();
}

/** Chooses a preset from the list. */
async function choosePreset(page, name) {
  await preset(page).click();
  await page.getByRole("option", { name }).click();
  await expect(preset(page)).toHaveText(name);
}

test.describe("the sheet", { tag: ["@desktop", "@phone"] }, () => {
  test("looks as designed", async ({ app, page }) => {
    await storedAs(page, ROCK);
    await app.open();
    await goTo(page, "Folders");
    await openEqualizer(app, page);
    expect(await values(page)).toEqual([5, 4, 2, -1, -2, -1, 1, 3, 4, 4]);
    await settle(app, page);
    await expect(page).toHaveScreenshot(app.shot("equalizer"));
  });

  test("off at first; the row in Settings says off or the preset, its switch and the sheet's are one", async ({ app, page }) => {
    await app.open();
    await openSettings(app, page);
    const line = page.locator(".SettingsSheet .SettingRow", { hasText: "Equalizer" }).locator(".SettingRow-help");
    const rowSwitch = page.locator(".SettingsSheet").getByRole("switch", { name: "Equalizer" });
    await expect(line).toHaveText("Off");
    await rowSwitch.click();
    await expect(line).toHaveText("Flat");
    await page.locator(".SettingsSheet .SettingRow-open").click();
    await expect(theSwitch(page)).toHaveAttribute("aria-checked", "true");
    await choosePreset(page, "Jazz");
    await theSwitch(page).click();
    await expect(sheet(page)).toContainText("Off: the sound is not changed");
    await expect(preset(page)).toBeDisabled();
    await expect(band(page, "62 hertz")).toHaveAttribute("aria-disabled", "true");
    await page.keyboard.press("Escape");
    await expect(sheet(page)).toHaveCount(0);
    await expect(line).toHaveText("Off");
    await rowSwitch.click();
    await expect(line).toHaveText("Jazz");
    await closeSettings(page);
    await expect.poll(() => stored(page)).toMatchObject({ version: 1, on: true, preset: "jazz" });
  });

  test("a moved slider makes it Custom, Reset goes back, and it is stored a moment later", async ({ app, page }) => {
    await storedAs(page, ROCK);
    await app.open();
    await openEqualizer(app, page);
    const reset = sheet(page).getByRole("button", { name: "Reset" });
    await expect(reset).toBeDisabled();
    await band(page, "62 hertz").press("ArrowUp");
    await expect(preset(page)).toHaveText("Custom");
    await expect(band(page, "62 hertz")).toHaveAttribute("aria-valuetext", "plus 5 decibels");
    await expect.poll(() => stored(page)).toMatchObject({ preset: "custom", base: "rock", custom: [5, 5, 2, -1, -2, -1, 1, 3, 4, 4] });
    await reset.click();
    await expect(preset(page)).toHaveText("Rock");
    expect((await values(page))[1]).toBe(4);
    await expect.poll(() => stored(page)).toMatchObject({ preset: "rock", on: true });
  });

  test("every key of a slider, and none of them does anything behind the sheet", async ({ app, page }) => {
    await storedAs(page, { ...ROCK, preset: "flat" });
    await app.open();
    await openEqualizer(app, page);
    await expect(sheet(page).getByRole("slider")).toHaveCount(10);
    for (const name of BANDS) await expect(band(page, name)).toHaveAttribute("aria-valuetext", "0 decibels");
    const s = band(page, "2 kilohertz");
    await expect(s).toHaveAttribute("aria-orientation", "vertical");
    await s.focus();
    for (const [key, to] of [["ArrowUp", 1], ["ArrowRight", 2], ["ArrowDown", 1], ["ArrowLeft", 0], ["PageUp", 3], ["PageUp", 6], ["PageDown", 3], ["End", 12], ["ArrowUp", 12], ["Home", -12], ["PageDown", -12], ["0", 0], ["Space", 0], ["Control+ArrowUp", 0]]) {
      await page.keyboard.press(key);
      await expect(s, key).toHaveAttribute("aria-valuenow", String(to));
    }
    await expect(s, "still has the focus").toBeFocused();
    // Tab goes through the ten in order.
    await band(page, "8 kilohertz").focus();
    await page.keyboard.press("Tab");
    await expect(band(page, "16 kilohertz")).toBeFocused();
  });

  test("an own preset: saved, its name checked, replaced only when asked, deleted with Undo", async ({ app, page }) => {
    await storedAs(page, ROCK);
    await app.open();
    await openEqualizer(app, page);
    await band(page, "31 hertz").press("End");
    const saveAs = sheet(page).getByRole("button", { name: "Save as" });
    await saveAs.click();
    const field = saveSheet(page).getByRole("textbox", { name: "Preset name" });
    const save = saveSheet(page).getByRole("button", { name: /^(Save|Replace)$/ });
    await expect(field).toBeFocused();
    await expect(save).toBeDisabled();
    await field.fill("   ");
    await expect(save).toBeDisabled();
    await field.fill("hip-hop");
    await expect(saveSheet(page)).toContainText("That name belongs to the app");
    await expect(save).toBeDisabled();
    await field.fill("x".repeat(41));
    await expect(saveSheet(page)).toContainText("at most 40 letters");
    await field.fill("Deep house");
    await field.press("Enter");
    await expect(saveSheet(page)).toHaveCount(0);
    await expect(preset(page)).toHaveText("Deep house");
    await expect.poll(async () => (await stored(page)).own).toEqual([{ name: "Deep house", gains: [12, 4, 2, -1, -2, -1, 1, 3, 4, 4] }]);

    // Moved from it: its name is offered, and replaced only by the button that says so.
    await band(page, "31 hertz").press("Home");
    await saveAs.click();
    await expect(field).toHaveValue("Deep house");
    await field.press("Enter");
    await expect(saveSheet(page)).toContainText("You already have a preset named Deep house. Replace it?");
    await field.press("Enter");
    await expect(save).toHaveText("Replace");
    expect((await stored(page)).own[0].gains[0]).toBe(12);
    await save.click();
    await expect(preset(page)).toHaveText("Deep house");
    await expect.poll(async () => (await stored(page)).own[0].gains[0]).toBe(-12);

    // The user's own come before the built-in ones, marked.
    await preset(page).click();
    await expect(page.getByRole("option").first()).toHaveText("Custom");
    await expect(page.getByRole("option").nth(1)).toContainText("Deep house");
    await expect(page.getByRole("option").nth(1)).toContainText("yours");
    await page.keyboard.press("Escape");
    await expect(sheet(page), "Esc closes the list first").toBeVisible();

    await sheet(page).getByRole("button", { name: "Delete" }).click();
    await expect(preset(page)).toHaveText("Flat");
    await expect(sheet(page).getByRole("button", { name: "Delete" })).toHaveCount(0);
    const toast = toasts(page).filter({ hasText: "Deleted Deep house" });
    await page.waitForTimeout(450); // the toasts' press guard
    await toast.getByRole("button", { name: "Undo" }).click();
    await expect(preset(page)).toHaveText("Deep house");
    expect((await values(page))[0]).toBe(-12);
  });

  test("Esc closes it, and the focus goes back to the row that opened it with the keyboard", async ({ app, page }) => {
    await app.open();
    await openSettings(app, page);
    const open = page.locator(".SettingsSheet .SettingRow-open");
    await open.focus();
    await page.keyboard.press("Enter");
    await expect(sheet(page)).toBeFocused();
    await page.keyboard.press("Tab");
    await page.keyboard.press("Tab");
    await expect(theSwitch(page)).toBeFocused();
    await page.keyboard.press("Space");
    await expect(theSwitch(page)).toHaveAttribute("aria-checked", "true");
    await page.keyboard.press("Escape");
    await expect(open).toBeFocused();
    await page.keyboard.press("Tab");
    await expect(page.locator(".SettingsSheet").getByRole("switch", { name: "Equalizer" })).toBeFocused();
  });

  for (const [what, value] of [
    ["broken", { version: 1, on: true, preset: 7, own: "x", custom: [1] }],
    ["a newer version's", { version: 9, on: true, curve: [1, 2, 3] }],
  ]) {
    test(`a stored value that is ${what} is Flat and off, and stays stored until something is changed`, async ({ app, page }) => {
      await storedAs(page, value);
      await app.open();
      await openEqualizer(app, page);
      await expect(theSwitch(page)).toHaveAttribute("aria-checked", "false");
      await expect(preset(page)).toHaveText("Flat");
      await page.waitForTimeout(700);
      expect(await stored(page)).toEqual(value);
      await theSwitch(page).click();
      await expect.poll(() => stored(page)).toMatchObject({ version: 1, on: true, preset: "flat" });
    });
  }
});

test.describe("sizes, mouse and touch", () => {
  for (const [width, height, scale] of [[360, 640, 1], [360, 640, 1.3], [390, 844, 1.3]]) {
    test(`everything fits at ${width}x${height} and ${scale * 100} percent`, { tag: "@phone" }, async ({ app, page }, testInfo) => {
      test.skip(testInfo.project.name !== "phone-390x844", "the phone sizes run from the 390x844 project");
      await page.setViewportSize({ width, height });
      await page.addInitScript((s) => window.__soundhoodMock.store.set("text_scale", s), scale);
      const widest = [12, -12, 12, -12, 12, -12, 12, -12, 12, -12];
      await storedAs(page, { ...ROCK, preset: "own:A preset with a very long name of forty", own: [{ name: "A preset with a very long name of forty", gains: widest }] });
      await app.open();
      await openEqualizer(app, page);
      const m = await sheet(page).evaluate((el) => {
        const boxes = (sel) => [...el.querySelectorAll(sel)].map((n) => n.getBoundingClientRect());
        const overlaps = (rects) => rects.some((r, i) => i > 0 && r.left < rects[i - 1].right - 0.5);
        const body = el.querySelector(".Sheet-body");
        const text = (sel) =>
          [...el.querySelectorAll(sel)].map((n) => {
            const range = document.createRange();
            range.selectNodeContents(n);
            return range.getBoundingClientRect();
          });
        return {
          sideways: body.scrollWidth - body.clientWidth,
          inside: boxes("*").every((r) => r.right <= innerWidth + 0.5 && r.left >= -0.5),
          tracks: boxes(".BandSlider-track").map((r) => [r.width, r.height]),
          trackOver: overlaps(boxes(".BandSlider-track")),
          nameOver: overlaps(text(".BandSlider-name")),
          valueOver: overlaps(text(".BandSlider-value")),
          switchHigh: el.querySelector(".SettingRow").getBoundingClientRect().height,
        };
      });
      expect(m.sideways).toBeLessThanOrEqual(0);
      expect(m.inside, "nothing past the screen's edges").toBe(true);
      expect(m.trackOver || m.nameOver || m.valueOver, "nothing over its neighbour").toBe(false);
      for (const [w, h] of m.tracks) {
        expect(h, "a high touch area").toBeGreaterThanOrEqual(44);
        expect(w).toBeGreaterThanOrEqual(32);
      }
      const last = sheet(page).getByRole("button", { name: "Delete" });
      await last.scrollIntoViewIfNeeded();
      await expect(last).toBeInViewport({ ratio: 1 });
    });
  }

  test("a finger moves one slider, from where it touched; the sheet neither scrolls nor closes", { tag: "@phone" }, async ({ app, page }) => {
    await page.setViewportSize({ width: 360, height: 480 }); // low: the sheet's body can scroll
    await storedAs(page, { ...ROCK, preset: "flat" });
    await app.open();
    await openEqualizer(app, page);
    await page.waitForTimeout(500); // it has risen
    const s = band(page, "250 hertz");
    await s.scrollIntoViewIfNeeded();
    const before = await sheet(page).locator(".Sheet-body").evaluate((el) => el.scrollTop);
    const box = await s.boundingBox();
    const cdp = await page.context().newCDPSession(page);
    const touch = (type, x, y) => cdp.send("Input.dispatchTouchEvent", { type, touchPoints: type === "touchEnd" ? [] : [{ x, y }] });
    const drag = async (fromY, toY, dx = 0) => {
      const x = box.x + box.width / 2;
      await touch("touchStart", x, fromY);
      for (let i = 1; i <= 10; i++) await touch("touchMove", x + (dx * i) / 10, fromY + ((toY - fromY) * i) / 10);
      await touch("touchEnd", x, toY);
    };
    const perDb = (box.height - 20) / 24;
    const low = box.y + box.height - 12;
    // Up by six decibels from its bottom end, drifting over two neighbours on the way.
    await drag(low, low - 6 * perDb, box.width * 2);
    await expect.poll(async () => (await values(page)).join()).toBe("0,0,0,6,0,0,0,0,0,0");
    // Down past the end of the slider and of the sheet.
    await drag(box.y + 12, Math.min(box.y + box.height + 60, 478));
    await expect.poll(async () => (await values(page))[3]).toBeLessThanOrEqual(-6);
    // A tap goes there.
    await touch("touchStart", box.x + box.width / 2, box.y + 10);
    await touch("touchEnd");
    await expect.poll(async () => (await values(page)).join()).toBe("0,0,0,12,0,0,0,0,0,0");
    await expect(sheet(page)).toBeVisible();
    expect(await sheet(page).locator(".Sheet-body").evaluate((el) => el.scrollTop)).toBe(before);
  });

  test("the mouse: press, drag, double click to zero; the wheel only on the slider with the focus", { tag: "@desktop" }, async ({ app, page }) => {
    await storedAs(page, { ...ROCK, preset: "flat" });
    await app.open();
    await openEqualizer(app, page);
    await page.waitForTimeout(400);
    const s = band(page, "500 hertz");
    const box = await s.boundingBox();
    const x = box.x + box.width / 2;
    const y = (db) => box.y + 10 + ((12 - db) / 24) * (box.height - 20);
    const now = async () => (await values(page)).join();
    await page.mouse.click(x, y(7));
    expect(await now()).toBe("0,0,0,0,7,0,0,0,0,0");
    await page.mouse.move(x, y(7) + 3); // on the knob: no jump
    await page.mouse.down();
    await page.mouse.move(x + box.width, y(0) + 3, { steps: 5 });
    await page.mouse.move(x + box.width, y(-4) + 3, { steps: 5 });
    await page.mouse.up();
    expect(await now()).toBe("0,0,0,0,-4,0,0,0,0,0");
    await page.mouse.move(x, y(5));
    await page.mouse.wheel(0, -100);
    await expect.poll(now).toBe("0,0,0,0,-3,0,0,0,0,0");
    const other = await band(page, "4 kilohertz").boundingBox();
    await page.mouse.move(other.x + other.width / 2, y(5));
    await page.mouse.wheel(0, -100);
    await page.waitForTimeout(200);
    expect(await now()).toBe("0,0,0,0,-3,0,0,0,0,0");
    await page.mouse.dblclick(x, y(9));
    expect(await now()).toBe("0,0,0,0,0,0,0,0,0,0");
    await expect(preset(page)).toHaveText("Custom");
    // A click and at once a drag (the browser counts two presses): the drag's value stays.
    await page.mouse.click(x, y(6));
    expect(await now()).toBe("0,0,0,0,6,0,0,0,0,0");
    await page.mouse.down({ clickCount: 2 });
    await page.mouse.move(x, y(2), { steps: 5 });
    expect(await now()).toBe("0,0,0,0,2,0,0,0,0,0");
    await page.mouse.up({ clickCount: 2 });
    expect(await now()).toBe("0,0,0,0,2,0,0,0,0,0");
  });
});

test.describe("the player's button", () => {
  const button = (page) => page.getByRole("button", { name: /^Equalizer/ }).filter({ visible: true });

  test("in the full player on the phone, aqua while it is on", { tag: "@phone" }, async ({ app, page }, testInfo) => {
    test.skip(testInfo.project.name !== "phone-390x844", "the phone's player");
    await page.setViewportSize({ width: 360, height: 640 });
    await app.open();
    await openPlaylist(page, "Late Night");
    await playSong(app, page, "Lunar Comets");
    await openPlayer(page);
    await expect(button(page)).toHaveAccessibleName("Equalizer");
    await expect(button(page)).not.toHaveClass(/is-on/);
    await button(page).tap();
    await theSwitch(page).tap();
    await page.keyboard.press("Escape");
    await expect(button(page)).toHaveAccessibleName("Equalizer, on");
    await expect(button(page)).toHaveClass(/is-on/);
    await expect(page.locator(".FullPlayer"), "Esc closed the sheet alone").toBeVisible();
    const inRow = await page.locator(".FullPlayer-actions").evaluate((el) => el.scrollWidth <= el.clientWidth);
    expect(inRow).toBe(true);
  });

  for (const [width, height] of [[760, 520], [1080, 600], [1280, 800]]) {
    test(`in the player bar, with room (${width}x${height})`, { tag: "@desktop" }, async ({ app, page }, testInfo) => {
      test.skip(testInfo.project.name !== "desktop-1280x800", "the sizes run from one project");
      await page.setViewportSize({ width, height });
      await storedAs(page, ROCK);
      await app.open();
      await openPlaylist(page, "Late Night");
      await playSong(app, page, "Lunar Comets");
      await expect(button(page)).toHaveCount(1);
      await expect(button(page)).toHaveAccessibleName("Equalizer, on");
      const m = await page.locator(".PlayerBar").evaluate((el) => {
        const box = (sel) => el.querySelector(sel).getBoundingClientRect();
        const tools = [...el.querySelectorAll(".PlayerBar-tools > *")].map((n) => n.getBoundingClientRect()).filter((r) => r.width > 0);
        return { centre: box(".PlayerBar-centre").right, first: tools[0].left, last: tools[tools.length - 1].right, bar: el.getBoundingClientRect().right, apart: tools.every((r, i) => i === 0 || r.left >= tools[i - 1].right) };
      });
      expect(m.first, "clear of the transport").toBeGreaterThanOrEqual(m.centre);
      expect(m.last).toBeLessThanOrEqual(m.bar - 8);
      expect(m.apart).toBe(true);
      await button(page).click();
      await expect(sheet(page)).toBeVisible();
      await expect(sheet(page).getByRole("button", { name: "Save as" }), "nothing to scroll for").toBeInViewport({ ratio: 1 });
      // Over the Playing screen too, which has no second button there.
      await page.keyboard.press("Escape");
      await openPlayer(page);
      await expect(button(page)).toHaveCount(1);
    });
  }
});

test("the playing song's more menu opens it, over the player; a list's row has no such item", { tag: ["@desktop", "@phone"] }, async ({ app, page }) => {
  await app.open();
  await openPlaylist(page, "Late Night");
  await playSong(app, page, "Lunar Comets");
  await openPlayer(page);
  const player = page.locator(".FullPlayer");
  const more = player.getByRole("button", { name: "More for Lunar Comets" });
  await more.click();
  await page.getByRole("menuitem", { name: "Equalizer", exact: true }).click();
  await expect(page.getByRole("menu")).toHaveCount(0);
  await expect(sheet(page)).toBeVisible();
  await theSwitch(page).click();
  await expect(theSwitch(page)).toHaveAttribute("aria-checked", "true");
  await page.keyboard.press("Escape");
  await expect(sheet(page)).toHaveCount(0);
  await expect(player, "Esc closed the sheet alone").toBeVisible();
  // With the keyboard the focus comes back to More.
  await more.focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("menu")).toBeFocused();
  await page.keyboard.press("e");
  await page.keyboard.press("q");
  await page.keyboard.press("Enter");
  await expect(sheet(page)).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(sheet(page)).toHaveCount(0);
  await expect(more).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(player).toHaveCount(0);
  await row(page, "Paper Bloom").click({ button: "right" });
  await expect(page.getByRole("menuitem", { name: "Edit tags" })).toBeVisible();
  await expect(page.getByRole("menuitem", { name: "Equalizer" })).toHaveCount(0);
});

// ---- the sound ----

const TONES = [62, 1000, 8000];
/** Listens to everything that goes to the speakers of every context the page makes. */
function listen() {
  window.__soundhoodMock.realSound();
  const taps = (window.__taps = []);
  const connect = AudioNode.prototype.connect;
  AudioNode.prototype.connect = function (to, ...rest) {
    if (to instanceof AudioDestinationNode && this.context instanceof AudioContext) {
      let tap = taps.find((t) => t.ctx === this.context);
      if (!tap) {
        const analyser = new AnalyserNode(this.context, { fftSize: 32768 });
        taps.push((tap = { ctx: this.context, analyser }));
      }
      connect.call(this, tap.analyser);
    }
    return connect.call(this, to, ...rest);
  };
}

/** How loud each tone is at the speakers, in decibels (Goertzel over the last half second). */
const levels = (page) =>
  page.evaluate((tones) => {
    const tap = window.__taps[window.__taps.length - 1];
    const data = new Float32Array(tap.analyser.fftSize);
    tap.analyser.getFloatTimeDomainData(data);
    const n = data.length;
    return tones.map((hz) => {
      let re = 0;
      let im = 0;
      for (let i = 0; i < n; i++) {
        const window = 0.5 - 0.5 * Math.cos((2 * Math.PI * i) / n);
        const at = (2 * Math.PI * hz * i) / tap.ctx.sampleRate;
        re += data[i] * window * Math.cos(at);
        im += data[i] * window * Math.sin(at);
      }
      return 20 * Math.log10((4 * Math.hypot(re, im)) / n + 1e-9);
    });
  }, TONES);

const audioNow = (page) =>
  page.evaluate(() => {
    const a = document.querySelector("audio");
    return { at: a.currentTime, paused: a.paused, src: a.src, cors: a.crossOrigin, volume: a.volume };
  });
const contexts = (page) => page.evaluate(() => window.__taps.map((t) => t.ctx.state));

/** The tones reach the speakers at these levels (each within 0.6 dB), and stay there. */
async function heard(page, expected) {
  await expect
    .poll(async () => (await levels(page)).map((l, i) => Math.abs(l - expected[i]) < 0.6).join(), { timeout: 8000, message: `the tones at ${expected.map((e) => e.toFixed(1))}` })
    .toBe("true,true,true");
}

/** The song goes on: its position moves. */
async function goesOn(page) {
  const { at } = await audioNow(page);
  await expect.poll(async () => (await audioNow(page)).at).toBeGreaterThan(at + 0.3);
  expect((await audioNow(page)).paused).toBe(false);
}

test.describe("the sound", { tag: ["@desktop", "@phone"] }, () => {
  test.beforeEach(async ({ app, page }, testInfo) => {
    test.skip(!/1280x800|390x844/.test(testInfo.project.name), "one PC and one phone size");
    await page.addInitScript(listen);
    await page.addInitScript({ content: `${toneWav}; window.__soundhoodMock.songBytes = () => toneWav(40, ${JSON.stringify(TONES)});` });
    const song = Buffer.from(toneWav(40, TONES));
    const origin = new URL(testInfo.project.use.baseURL).origin;
    app.cors = true;
    app.refused = false;
    app.delay = 0;
    await page.route("http://asset.localhost/**", async (route) => {
      if (app.delay) await new Promise((r) => setTimeout(r, app.delay));
      const asked = /bytes=(\d+)-(\d*)/.exec(route.request().headers().range ?? "");
      const headers = { "content-type": "audio/wav", "accept-ranges": "bytes", "access-control-allow-origin": app.cors ? origin : "http://elsewhere.localhost" };
      // The page may have let go of the request while it waited (catch).
      if (app.refused) return route.fulfill({ status: 403, headers }).catch(() => {});
      if (!asked) return route.fulfill({ status: 200, headers, body: song }).catch(() => {});
      const from = Number(asked[1]);
      const to = Math.min(asked[2] ? Number(asked[2]) : song.length - 1, from + 1024000 - 1, song.length - 1);
      return route.fulfill({ status: 206, headers: { ...headers, "content-range": `bytes ${from}-${to}/${song.length}` }, body: song.subarray(from, to + 1) }).catch(() => {});
    });
  });

  /** Plays a song of Late Night. */
  const start = async (app, page, title = "Lunar Comets") => {
    await openPlaylist(page, "Late Night");
    await playSong(app, page, title);
    await goesOn(page);
  };
  const openSound = async (app, page, testInfo) => {
    if (onPhone(testInfo)) return openEqualizer(app, page);
    await page.locator(".PlayerBar").getByRole("button", { name: /^Equalizer/ }).click();
    await expect(sheet(page)).toBeVisible();
  };

  test("off there is no context at all; switched on in the middle the song goes on through it, and a band does what it says", async ({ app, page }, testInfo) => {
    await app.open();
    await start(app, page);
    expect([await contexts(page), (await audioNow(page)).cors]).toEqual([[], null]);
    await page.evaluate(() => (document.querySelector("audio").currentTime = 12));
    await openSound(app, page, testInfo);
    await theSwitch(page).click();
    await expect.poll(() => contexts(page)).toEqual(["running"]);
    // Flat: each tone as it is in the file (a tenth of full scale).
    await heard(page, [-20, -20, -20]);
    await goesOn(page);
    expect((await audioNow(page)).at, "in its place").toBeGreaterThan(12);
    expect((await audioNow(page)).cors).toBe(onPhone(testInfo) ? null : "anonymous");

    // 62 Hz up 12: everything is turned down by that much, the tone itself ends where it was.
    await band(page, "62 hertz").press("End");
    const quieter = async () => Number(/([\d.]+) dB quieter/.exec(await sheet(page).innerText())?.[1] ?? 0);
    await expect.poll(quieter).toBeGreaterThan(0);
    const down = await quieter();
    expect(down).toBeGreaterThanOrEqual(12);
    expect(down).toBeLessThan(12.3);
    await heard(page, [-20 - down + 12, -20 - down, -20 - down]);
    // 1 kHz up 12 as well: that tone rises by the 12.
    await band(page, "1 kilohertz").press("End");
    await expect.poll(quieter).not.toBe(down);
    const both = await quieter();
    await heard(page, [-20 - both + 12, -20 - both + 12, -20 - both]);
    // Down 12: only that tone.
    await band(page, "62 hertz").press("0");
    await band(page, "1 kilohertz").press("Home");
    await heard(page, [-20, -32, -20]);

    // Switched off, the sound is the file's own; on again, the band.
    await theSwitch(page).click();
    await heard(page, [-20, -20, -20]);
    await theSwitch(page).click();
    await heard(page, [-20, -32, -20]);
    await page.keyboard.press("Escape");
    if (onPhone(testInfo)) await closeSettings(page);

    // Seeking, the volume and the mute are as before.
    await page.evaluate(() => (document.querySelector("audio").currentTime = 30));
    await goesOn(page);
    await heard(page, [-20, -32, -20]);
    if (!onPhone(testInfo)) {
      for (let i = 0; i < 10; i++) await page.keyboard.press("Control+ArrowDown");
      await heard(page, [-26, -38, -26]);
      for (let i = 0; i < 10; i++) await page.keyboard.press("Control+ArrowUp");
    }
    await page.evaluate(() => (document.querySelector("audio").muted = true));
    await expect.poll(async () => (await levels(page))[0]).toBeLessThan(-100);
    await page.evaluate(() => (document.querySelector("audio").muted = false));

    // The song ends and the next one plays by itself, through the same context.
    const { src } = await audioNow(page);
    await page.evaluate(() => (document.querySelector("audio").currentTime = 39.5));
    await expect.poll(async () => (await audioNow(page)).src, { timeout: 10_000 }).not.toBe(src);
    await goesOn(page);
    await heard(page, [-20, -32, -20]);
    expect(await contexts(page)).toEqual(["running"]);
  });

  test("on since the last time: nothing before the first play, then at once", async ({ app, page }) => {
    await storedAs(page, { ...ROCK, preset: "custom", custom: [0, 0, 0, 0, 0, -12, 0, 0, 0, 0] });
    await app.open();
    await page.waitForTimeout(500);
    expect(await contexts(page)).toEqual([]);
    await start(app, page);
    await heard(page, [-20, -32, -20]);
    expect(await contexts(page)).toEqual(["running"]);
  });

  test("a file let go of and picked up again (an edit while it plays) keeps its sound", async ({ app, page }, testInfo) => {
    test.skip(onPhone(testInfo), "the PC's keyboard shortcut; the code is one");
    await storedAs(page, { ...ROCK, preset: "custom", custom: [0, 0, 0, 0, 0, -12, 0, 0, 0, 0] });
    await app.open();
    await start(app, page);
    await heard(page, [-20, -32, -20]);
    await row(page, "Lunar Comets").click();
    await page.keyboard.press("Control+e");
    const edit = page.getByRole("dialog", { name: "Edit tags" });
    await edit.getByRole("textbox", { name: "Title" }).fill("Lunar Comets II");
    await edit.getByRole("button", { name: "Save" }).click();
    await expect(edit).toHaveCount(0);
    await goesOn(page);
    await heard(page, [-20, -32, -20]);
  });

  test("a browser that keeps the context waiting: the song plays straight, the sheet says so", async ({ app, page }, testInfo) => {
    await page.addInitScript(() => Object.defineProperty(AudioContext.prototype, "state", { configurable: true, get: () => (window.__letRun ? "running" : "suspended") }));
    await app.open();
    await start(app, page);
    await openSound(app, page, testInfo);
    await theSwitch(page).click();
    await expect(sheet(page)).toContainText("The equalizer cannot run right now. The music plays without it.", { timeout: 10_000 });
    expect(await contexts(page), "nothing goes through a context").toEqual([]);
    await goesOn(page);
    // The next press tries again.
    await page.evaluate(() => (window.__letRun = true));
    await theSwitch(page).click();
    await theSwitch(page).click();
    await expect.poll(async () => (await contexts(page)).length).toBe(1);
    await heard(page, [-20, -20, -20]);
    await expect(sheet(page)).not.toContainText("cannot run");
  });

  test("a context that stops and cannot go on: the song goes on in a fresh element, without it", async ({ app, page }, testInfo) => {
    await storedAs(page, ROCK);
    await app.open();
    await start(app, page);
    await expect.poll(() => contexts(page)).toEqual(["running"]);
    await page.evaluate(() => (document.querySelector("audio").currentTime = 20));
    await page.evaluate(() => {
      window.__old = document.querySelector("audio");
      const { ctx } = window.__taps[0];
      ctx.resume = () => new Promise(() => {});
      return ctx.suspend();
    });
    await expect.poll(() => page.evaluate(() => document.querySelector("audio") !== window.__old), { timeout: 10_000 }).toBe(true);
    await goesOn(page);
    const now = await audioNow(page);
    expect(now.at).toBeGreaterThan(19);
    expect([await contexts(page), await page.evaluate(() => window.__old.paused)]).toEqual([["closed"], true]);
    await expect(toasts(page)).toContainText("The music plays without it");
    // The buttons still belong to what plays.
    await openSound(app, page, testInfo);
    await expect(sheet(page)).toContainText("cannot run right now");
    await theSwitch(page).click();
    await theSwitch(page).click();
    await expect.poll(async () => (await contexts(page)).at(-1), { timeout: 10_000 }).toBe("running");
    await goesOn(page);
    await page.keyboard.press("Escape");
    if (onPhone(testInfo)) await closeSettings(page);
    await page.keyboard.press("Space");
    await expect.poll(async () => (await audioNow(page)).paused).toBe(true);
  });

  test("a song that may not be heard from the page goes on from its bytes, through it", async ({ app, page }, testInfo) => {
    test.skip(onPhone(testInfo), "the phone's songs are the page's own bytes");
    app.cors = false;
    await app.open();
    await start(app, page);
    await page.evaluate(() => (document.querySelector("audio").currentTime = 12));
    await openSound(app, page, testInfo);
    await theSwitch(page).click();
    await expect.poll(() => contexts(page)).toEqual(["running"]);
    await band(page, "1 kilohertz").press("Home");
    await heard(page, [-20, -32, -20]);
    await goesOn(page);
    expect((await audioNow(page)).at, "in its place").toBeGreaterThan(12);
    await expect(sheet(page)).not.toContainText("cannot run");
  });

  test("a song whose bytes cannot be read either plays on as before, without it", async ({ app, page }, testInfo) => {
    test.skip(onPhone(testInfo), "the phone has the bytes only");
    app.cors = false;
    await app.open();
    await start(app, page);
    await page.evaluate(() => {
      window.__soundhoodMock.songBytes = () => {
        throw new Error("no bytes");
      };
    });
    await openSound(app, page, testInfo);
    await theSwitch(page).click();
    await expect(sheet(page)).toContainText("cannot run right now", { timeout: 12_000 });
    await goesOn(page);
    expect([await contexts(page), (await audioNow(page)).cors]).toEqual([[], null]);
  });

  test("a refused file address: switched on before anything plays, the first song plays from its bytes", async ({ app, page }, testInfo) => {
    test.skip(onPhone(testInfo), "the phone has the bytes only");
    app.refused = true;
    await app.open();
    await openEqualizer(app, page);
    await theSwitch(page).click();
    await band(page, "1 kilohertz").press("Home");
    await page.keyboard.press("Escape");
    await closeSettings(page);
    await start(app, page);
    await heard(page, [-20, -32, -20]);
    expect(await contexts(page)).toEqual(["running"]);
  });

  test("a refused file address: switched on while the first song is still loading, it plays from its bytes", async ({ app, page }, testInfo) => {
    test.skip(onPhone(testInfo), "the phone has the bytes only");
    app.refused = true;
    app.delay = 3000;
    await app.open();
    await openPlaylist(page, "Late Night");
    await playSong(app, page, "Lunar Comets");
    await openSound(app, page, testInfo);
    await theSwitch(page).click();
    await expect.poll(() => contexts(page), { timeout: 10_000 }).toEqual(["running"]);
    await goesOn(page);
    await heard(page, [-20, -20, -20]);
  });

  test("a file that takes long to come (a sleeping disk) comes with it, and nothing says that it cannot run", async ({ app, page }, testInfo) => {
    test.skip(onPhone(testInfo), "the phone has the bytes only");
    test.slow();
    await app.open();
    await start(app, page);
    await openSound(app, page, testInfo);
    app.delay = 9500;
    await theSwitch(page).click();
    await page.waitForTimeout(8700);
    expect(await toasts(page).count() ? await toasts(page).allInnerTexts() : []).toEqual([]);
    app.delay = 0;
    await expect.poll(() => contexts(page), { timeout: 10_000 }).toEqual(["running"]);
    await goesOn(page);
    await heard(page, [-20, -20, -20]);
    await expect(sheet(page)).not.toContainText("cannot run");
  });

  test("a deleted preset comes back by Undo after it was switched off: the sound stays as it is", async ({ app, page }, testInfo) => {
    test.skip(onPhone(testInfo), "the code is one");
    const errors = [];
    page.on("pageerror", (e) => errors.push(e.message));
    await storedAs(page, { ...ROCK, preset: "own:Mine", own: [{ name: "Mine", gains: [0, 0, 0, 0, 0, -12, 0, 0, 0, 0] }] });
    await app.open();
    await start(app, page);
    await heard(page, [-20, -32, -20]);
    await openSound(app, page, testInfo);
    await sheet(page).getByRole("button", { name: "Delete" }).click();
    await theSwitch(page).click();
    await page.waitForTimeout(900);
    await toasts(page).getByRole("button", { name: "Undo" }).click();
    await page.waitForTimeout(900);
    await heard(page, [-20, -20, -20]);
    await theSwitch(page).click();
    await heard(page, [-20, -32, -20]);
    expect(errors).toEqual([]);
  });

  test("a jump from one setting to another is never louder on its way", async ({ app, page }, testInfo) => {
    test.skip(onPhone(testInfo), "the same numbers on every size");
    await app.open();
    const peaks = await page.evaluate(async () => {
      const { createChain } = await import("/src/features/equalizer/sound.ts");
      const { BANDS, FLAT, PRESETS } = await import("/src/features/equalizer/presets.ts");
      const up = BANDS.map(() => 12);
      const one = BANDS.map((_, i) => (i === 5 ? 12 : 0));
      const of = (id) => PRESETS.find((p) => p.id === id).gains;
      // Each at its time; the last ones come while the one before is still on its way.
      const steps = [[0.2, up], [0.8, FLAT], [1.4, one], [2, up], [2.6, of("bass")], [3.2, of("night")], [3.8, up], [4.4, FLAT], [4.44, up], [4.48, one], [4.52, up], [4.54, FLAT]];
      const out = [];
      for (const rate of [48000, 192000]) {
        for (const hz of [50, 1000, 8000]) {
          const ctx = new OfflineAudioContext(1, rate * 5.2, rate);
          const chain = createChain(ctx);
          const osc = new OscillatorNode(ctx, { frequency: hz });
          osc.connect(chain.input);
          osc.start();
          chain.output.connect(ctx.destination);
          for (const [at, gains] of steps)
            void ctx.suspend(at).then(() => {
              chain.set(gains);
              return ctx.resume();
            });
          const data = (await ctx.startRendering()).getChannelData(0);
          let peak = 0;
          for (const v of data) peak = Math.max(peak, Math.abs(v));
          out.push([`${hz} Hz at ${rate}`, 20 * Math.log10(peak)]);
        }
      }
      return out;
    });
    for (const [what, db] of peaks) expect(db, what).toBeLessThan(0.2);
  });

  test("the sums: every preset and everything boosted stay at or below 0 dB in this browser's own filters", async ({ app, page }, testInfo) => {
    test.skip(onPhone(testInfo), "the same numbers on every size");
    await app.open();
    const worst = await page.evaluate(async () => {
      const { createChain, createLoudest } = await import("/src/features/equalizer/sound.ts");
      const { BANDS, PRESETS } = await import("/src/features/equalizer/presets.ts");
      const out = [];
      for (const rate of [44100, 48000, 192000]) {
        const loudest = createLoudest(rate);
        const grid = Float32Array.from({ length: 6000 }, (_, i) => 11 * ((Math.min(23900, rate * 0.49) / 11) ** (i / 5999)));
        for (const [name, gains] of [...PRESETS.map((p) => [p.name, p.gains]), ["all up", BANDS.map(() => 12)], ["every other", BANDS.map((_, i) => (i % 2 ? 12 : -12))]]) {
          const ctx = new OfflineAudioContext(1, rate / 2, rate);
          const filters = BANDS.map((hz, i) => new BiquadFilterNode(ctx, { type: "peaking", frequency: hz, Q: 1.41, gain: gains[i] }));
          const all = new Float32Array(grid.length).fill(1);
          const mag = new Float32Array(grid.length);
          for (const f of filters) {
            f.getFrequencyResponse(grid, mag, new Float32Array(grid.length));
            mag.forEach((m, k) => (all[k] *= m));
          }
          const peak = 20 * Math.log10(Math.max(...all));
          out.push([name, rate, peak, loudest(gains)]);
        }
      }
      // And rendered: a 1 kHz tone at full scale through everything boosted never gets past it.
      const ctx = new OfflineAudioContext(1, 48000, 48000);
      const chain = createChain(ctx);
      const osc = new OscillatorNode(ctx, { frequency: 1000 });
      osc.connect(chain.input);
      chain.output.connect(ctx.destination);
      chain.set(BANDS.map(() => 12));
      osc.start();
      const data = (await ctx.startRendering()).getChannelData(0).slice(24000);
      return { out, rendered: Math.max(...data.map(Math.abs)) };
    });
    for (const [name, rate, peak, down] of worst.out) {
      expect(peak - down, `${name} at ${rate}`).toBeLessThanOrEqual(0.001);
      expect(peak > 0.02 ? down - peak : 0, `${name} at ${rate}: no quieter than it must be`).toBeLessThan(0.12);
    }
    expect(worst.rendered).toBeLessThanOrEqual(1.001);
    expect(worst.rendered).toBeGreaterThan(0.5);
  });
});

test("the row in Settings opens the sheet on its text and switches on its end", { tag: "@phone" }, async ({ app, page }) => {
  await app.open();
  await openSettings(app, page);
  const line = settingRow(page, "Equalizer");
  const end = line.locator(".SettingRow-switch");
  const box = await end.boundingBox();
  expect(box.height, "a touch target").toBeGreaterThanOrEqual(44);
  expect(box.width).toBeGreaterThanOrEqual(44);
  // Beside the switch itself, still on the row's end.
  await end.tap({ position: { x: 4, y: box.height / 2 } });
  await expect(line.locator(".SettingRow-help")).toHaveText("Flat");
  await expect(sheet(page)).toHaveCount(0);
  await line.locator(".SettingRow-label").tap();
  await expect(sheet(page)).toBeVisible();
});
