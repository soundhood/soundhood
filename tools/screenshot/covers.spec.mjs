// "Playlist cover" over the mocked host (mock-covers.mjs): opened from a playlist's card and from its list; a picture
// from the device (cropped, moved by a drag and the arrow keys, turned as its camera held it, without its EXIF data),
// the phone's camera, a song's cover from the playlist or from a search, the default mix; what is refused and why;
// Save, its Undo, Cancel; where a cover shows; and one that arrives with a sync.
import { PNG } from "pngjs";
import { expect, test } from "./harness.mjs";
import { closeSettings, goTo, openPlaylist, openSettings, searchField, settingRow, settle, tickSongs } from "./ui.mjs";

const AQUA = [0x00, 0xff, 0xbf];
const PURPLE = [0x8c, 0x19, 0xff];
const GREY = [0x90, 0x90, 0x90];
const CANVAS = [0x0f, 0x0f, 0x0f];
const PLAYLIST = "Late Night";

/** A PNG whose pixels `paint(x, y)` names: [r, g, b] or [r, g, b, a]. */
function png(width, height, paint) {
  const p = new PNG({ width, height });
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const [r, g, b, a = 255] = paint(x, y);
      p.data.set([r, g, b, a], (y * width + x) * 4);
    }
  }
  return PNG.sync.write(p);
}
const asFile = (buffer, name = "holiday.png", mimeType = "image/png") => ({ name, mimeType, buffer });
/** 600 x 300: the left third aqua, the middle purple, the right grey. */
const WIDE = asFile(png(600, 300, (x) => (x < 200 ? AQUA : x < 400 ? PURPLE : GREY)));
/** 300 x 600: the upper half aqua, the lower grey. */
const TALL = asFile(png(300, 600, (_x, y) => (y < 300 ? AQUA : GREY)));
const SQUARE = asFile(png(400, 400, () => PURPLE), "square.png");

const sheet = (page) => page.getByRole("dialog", { name: "Playlist cover" });
const preview = (page) => sheet(page).locator(".CoverPreview");
const save = (page) => sheet(page).getByRole("button", { name: "Save", exact: true });
const button = (page, name) => sheet(page).getByRole("button", { name, exact: true });
const what = (page) => sheet(page).locator(".CoverSheet-what span").first();
const grid = (page) => sheet(page).getByRole("listbox", { name: "Songs of this playlist" });
const toast = (page, text) => page.locator(".Toast").filter({ hasText: text }).last();
const sets = (page) => page.evaluate(() => window.__soundhoodMock.coverSets);
const history = (page) => page.evaluate(() => window.__soundhoodMock.history.map((h) => h.summary.label));
const card = (page, name) => page.locator(".PlaylistCard", { hasText: name });
const cardImages = (page, name) => card(page, name).locator(".Mosaic img");
/** The picture chosen from the device (the second input, on the phone, is the camera's). */
const choose = (page, file) => sheet(page).locator('input[type="file"]').first().setInputFiles(file);

/** From the playlist's card. */
async function openFromCard(page, name = PLAYLIST) {
  await page.getByRole("button", { name: `More for ${name}` }).click();
  await page.getByRole("menuitem", { name: "Change cover" }).click();
  await expect(sheet(page)).toBeVisible();
}

/** The colour of the preview's canvas at a place in it (0 to 1). */
const pixel = (page, x, y) =>
  preview(page)
    .locator("canvas")
    .evaluate((c, [fx, fy]) => [...c.getContext("2d").getImageData(Math.floor((c.width - 1) * fx), Math.floor((c.height - 1) * fy), 1, 1).data].slice(0, 3), [x, y]);

/** `got` is `want`, as near as a JPEG keeps a colour. */
function like(got, want, message = "") {
  expect(got.every((v, i) => Math.abs(v - want[i]) < 14), `${message} ${got} is like ${want}`).toBe(true);
}

/** What a picture the app made holds: its size, its colours at places, and whether it has EXIF data. */
const readJpeg = (page, base64, places = []) =>
  page.evaluate(
    async ([b64, at]) => {
      const bytes = Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
      const bmp = await createImageBitmap(new Blob([bytes]));
      const c = document.createElement("canvas");
      [c.width, c.height] = [bmp.width, bmp.height];
      const ctx = c.getContext("2d");
      ctx.drawImage(bmp, 0, 0);
      const px = at.map(([x, y]) => [...ctx.getImageData(Math.floor((c.width - 1) * x), Math.floor((c.height - 1) * y), 1, 1).data].slice(0, 3));
      const text = String.fromCharCode(...bytes.slice(0, 4000));
      return { width: bmp.width, height: bmp.height, px, start: [...bytes.slice(0, 3)], exif: text.includes("Exif"), bytes: bytes.length };
    },
    [base64, places],
  );

/** A JPEG made in the page: `left` and `right` halves, with an EXIF orientation when given, as a file. */
async function jpegFile(page, { width, height, left = "#00ffbf", right = "#909090", orientation = 0, name = "camera.jpg" }) {
  const base64 = await page.evaluate(
    async ([w, h, l, r, way]) => {
      const c = document.createElement("canvas");
      [c.width, c.height] = [w, h];
      const ctx = c.getContext("2d");
      ctx.fillStyle = l;
      ctx.fillRect(0, 0, w, h);
      ctx.fillStyle = r;
      ctx.fillRect(w / 2, 0, w / 2, h);
      const blob = await new Promise((ok) => c.toBlob(ok, "image/jpeg", 0.9));
      let bytes = new Uint8Array(await blob.arrayBuffer());
      if (way) {
        const tiff = [0x49, 0x49, 42, 0, 8, 0, 0, 0, 1, 0, 0x12, 1, 3, 0, 1, 0, 0, 0, way, 0, 0, 0, 0, 0, 0, 0];
        const body = [..."Exif\0\0"].map((x) => x.charCodeAt(0)).concat(tiff);
        const note = [0xff, 0xe1, 0, body.length + 2, ...body];
        bytes = new Uint8Array([...bytes.slice(0, 2), ...note, ...bytes.slice(2)]);
      }
      let text = "";
      for (const b of bytes) text += String.fromCharCode(b);
      return btoa(text);
    },
    [width, height, left, right, orientation],
  );
  return asFile(Buffer.from(base64, "base64"), name, "image/jpeg");
}

/** A cover is there already: set through the host, as the other device would have. */
async function land(page, name, file) {
  await page.evaluate(([n, b]) => window.__soundhoodMock.landCover(n, b), [name, file]);
}
const smallJpeg = (page) => page.evaluate(() => document.createElement("canvas").toDataURL("image/jpeg").split(",")[1]);

/** Settings, Rescan: the playlists are read again, as after a sync. */
async function rescan(app, page) {
  await openSettings(app, page);
  await settingRow(page, "Rescan").getByRole("button").click();
  await app.settled("list_playlists");
  await closeSettings(page);
}

test.describe("every layout", { tag: ["@desktop", "@phone"] }, () => {
  test("opened from the card and from the list; the ways to a cover; nothing to save yet", async ({ app, page }) => {
    await app.open();
    await openFromCard(page);
    await expect(preview(page)).toHaveAttribute("aria-label", "Preview: The default mix");
    await expect(preview(page).locator("img")).toHaveCount(4);
    await expect(save(page)).toBeDisabled();
    const phone = app.data.platform === "android";
    await expect(sheet(page).locator(".CoverSheet-ways .Button")).toHaveText(["Choose a picture", ...(phone ? ["Take a picture"] : []), "Pick a song's cover", "Default mix"]);
    await expect(button(page, "Default mix")).toHaveAttribute("aria-pressed", "true");
    // Already the mix: nothing to save.
    await button(page, "Default mix").click();
    await expect(save(page)).toBeDisabled();
    await button(page, "Cancel").click();
    await expect(sheet(page)).toHaveCount(0);

    await openPlaylist(page, PLAYLIST);
    await page.getByRole("button", { name: `More for ${PLAYLIST}` }).click();
    await expect(page.getByRole("menuitem")).toHaveText(["Change cover", "Delete playlist"]);
    await page.getByRole("menuitem", { name: "Change cover" }).click();
    await expect(what(page)).toHaveText("The default mix");
    await settle(app, page);
    await expect(page).toHaveScreenshot(app.shot("cover-sheet"));
  });

  test("a picture from the device: cropped, moved, saved, shown, undone", async ({ app, page }) => {
    await app.open();
    await openPlaylist(page, PLAYLIST);
    await page.getByRole("button", { name: `More for ${PLAYLIST}` }).click();
    await page.getByRole("menuitem", { name: "Change cover" }).click();
    const [chooser] = await Promise.all([page.waitForEvent("filechooser"), button(page, "Choose a picture").click()]);
    expect(chooser.isMultiple()).toBe(false);
    await chooser.setFiles(WIDE);
    await expect(what(page)).toHaveText("holiday.png");
    await expect(sheet(page)).toContainText("Drag it to choose the part that shows.");
    // The middle of it: purple, with a quarter of aqua and of grey at the sides.
    like(await pixel(page, 0.5, 0.5), PURPLE);
    like(await pixel(page, 0.02, 0.5), AQUA);
    like(await pixel(page, 0.98, 0.5), GREY);
    await settle(app, page);
    await expect(page).toHaveScreenshot(app.shot("cover-picture"));

    // Dragged to the right, the picture follows: its left end shows, and not more.
    const box = await preview(page).boundingBox();
    await page.mouse.move(box.x + 20, box.y + box.height / 2);
    await page.mouse.down();
    await page.mouse.move(box.x + box.width * 0.4, box.y + box.height / 2, { steps: 5 });
    await page.mouse.up();
    const slider = sheet(page).getByRole("slider", { name: "Preview: holiday.png. Move the picture" });
    expect(Number(await slider.getAttribute("aria-valuenow"))).toBeGreaterThan(60);
    await page.mouse.move(box.x + 5, box.y + box.height / 2);
    await page.mouse.down();
    await page.mouse.move(box.x + box.width * 3, box.y + box.height / 2, { steps: 5 });
    await page.mouse.up();
    await expect(slider).toHaveAttribute("aria-valuenow", "100");
    like(await pixel(page, 0.02, 0.5), AQUA);
    like(await pixel(page, 0.6, 0.5), AQUA);
    like(await pixel(page, 0.98, 0.5), PURPLE);

    await save(page).click();
    await expect(sheet(page)).toHaveCount(0);
    await expect(toast(page, `Cover of ${PLAYLIST} changed`)).toBeVisible();
    const [sent] = await sets(page);
    expect(sent.name).toBe(PLAYLIST);
    const made = await readJpeg(page, sent.jpeg, [[0.02, 0.5], [0.6, 0.5], [0.98, 0.5]]);
    expect(made).toMatchObject({ width: 300, height: 300, start: [0xff, 0xd8, 0xff], exif: false });
    [AQUA, AQUA, PURPLE].forEach((c, i) => like(made.px[i], c));
    expect(await history(page)).toEqual([`Changed the cover of ${PLAYLIST}`]);

    await toast(page, `Cover of ${PLAYLIST} changed`).getByRole("button", { name: "Undo" }).click();
    await expect(toast(page, `Undone: Changed the cover of ${PLAYLIST}`)).toBeVisible();
    expect(await history(page)).toEqual([]);
  });

  test("a song's cover: each picture once, then a search over all songs", async ({ app, page }) => {
    await app.open();
    await openPlaylist(page, PLAYLIST);
    await page.getByRole("button", { name: `More for ${PLAYLIST}` }).click();
    await page.getByRole("menuitem", { name: "Change cover" }).click();
    const songs = button(page, "Pick a song's cover");
    await expect(songs).toHaveAttribute("aria-expanded", "false");
    await songs.click();
    await expect(songs).toHaveAttribute("aria-expanded", "true");
    // As many as the songs of the playlist have different covers, each with one of its songs.
    const keys = app.data.playlists.find((p) => p.name === PLAYLIST).entries.map((e) => app.data.coverOf[`${app.data.root}/${e}`]);
    const different = new Set(keys.filter(Boolean)).size;
    await expect(grid(page).getByRole("option")).toHaveCount(different);
    await settle(app, page);
    await expect(page).toHaveScreenshot(app.shot("cover-songs"));

    await grid(page).getByRole("option").nth(1).click();
    const name = await grid(page).getByRole("option").nth(1).locator("span").textContent();
    await expect(what(page)).toHaveText(`The cover of ${name}`);
    await expect(grid(page).getByRole("option").nth(1)).toHaveAttribute("aria-selected", "true");
    await expect(save(page)).toBeEnabled();

    // Any song of the library.
    const field = sheet(page).getByRole("textbox", { name: "Search all songs" });
    await field.fill("no such song");
    await expect(sheet(page)).toContainText('No song matches "no such song".');
    await field.fill("glass");
    const found = sheet(page).getByRole("listbox", { name: "Any song" }).getByRole("option");
    await expect(found.first()).toBeVisible();
    const covered = app.data.tracks.find((t) => /glass/i.test(t.name) && app.data.coverOf[t.path]);
    await found.filter({ hasText: covered.title }).first().click();
    await expect(what(page)).toHaveText(`The cover of ${covered.title}`);
    // It is a copy of the picture, so the song may go: what is saved is the picture itself.
    await save(page).click();
    await expect(toast(page, `Cover of ${PLAYLIST} changed`)).toBeVisible();
    const [sent] = await sets(page);
    expect(await readJpeg(page, sent.jpeg)).toMatchObject({ width: 192, height: 192, exif: false });
  });

  test("a song without a cover says so and changes nothing", async ({ app, page }) => {
    const bare = app.data.tracks.find((t) => t.title && !app.data.coverOf[t.path]);
    await app.open();
    await openFromCard(page);
    await button(page, "Pick a song's cover").click();
    await sheet(page).getByRole("textbox", { name: "Search all songs" }).fill(bare.title);
    await sheet(page).getByRole("listbox", { name: "Any song" }).getByRole("option", { name: bare.title }).first().click();
    await expect(sheet(page).getByRole("alert")).toContainText(`${bare.title} has no cover.`);
    await expect(what(page)).toHaveText("The default mix");
    await expect(save(page)).toBeDisabled();
  });

  test("the default mix again, and its Undo", async ({ app, page }) => {
    await app.open();
    await openFromCard(page);
    await choose(page, SQUARE);
    await save(page).click();
    await expect(cardImages(page, PLAYLIST)).toHaveCount(1);

    await openFromCard(page);
    await expect(what(page)).toHaveText("The cover now");
    await expect(preview(page).locator("img")).toHaveCount(1);
    await expect(button(page, "Default mix")).toHaveAttribute("aria-pressed", "false");
    await expect(save(page)).toBeDisabled();
    await button(page, "Default mix").click();
    await expect(what(page)).toHaveText("The default mix");
    await expect(preview(page).locator("img")).toHaveCount(4);
    await save(page).click();
    await expect(cardImages(page, PLAYLIST)).toHaveCount(4);
    expect((await sets(page)).at(-1)).toEqual({ name: PLAYLIST, jpeg: null });
    await toast(page, `Cover of ${PLAYLIST} changed`).getByRole("button", { name: "Undo" }).click();
    await expect(toast(page, `Undone: Set the cover of ${PLAYLIST} to the default mix`)).toBeVisible();
    await expect(cardImages(page, PLAYLIST)).toHaveCount(1);
  });

  test("Cancel, the close button, the backdrop and Esc change nothing", async ({ app, page }) => {
    await app.open();
    const ways = {
      Cancel: () => button(page, "Cancel").click(),
      Close: () => button(page, "Close").click(),
      backdrop: () => page.mouse.click(4, 4),
      Escape: () => page.keyboard.press("Escape"),
    };
    for (const [name, leave] of Object.entries(ways)) {
      await openFromCard(page);
      await choose(page, SQUARE);
      await expect(save(page), name).toBeEnabled();
      await leave();
      await expect(sheet(page), name).toHaveCount(0);
    }
    expect(await sets(page)).toEqual([]);
    await expect(cardImages(page, PLAYLIST)).toHaveCount(4);
    // A choice that was left is not there the next time.
    await openFromCard(page);
    await expect(what(page)).toHaveText("The default mix");
    await expect(save(page)).toBeDisabled();
  });

  test("a picture the app cannot use says why and leaves the choice as it was", async ({ app, page }) => {
    await app.open();
    await openFromCard(page);
    // Says it is 30000 x 30000 pixels: refused by its first bytes, never unpacked.
    const huge = Buffer.from(png(8, 8, () => GREY));
    huge.writeUInt32BE(30000, 16);
    huge.writeUInt32BE(30000, 20);
    const heic = Buffer.concat([Buffer.from([0, 0, 0, 24]), Buffer.from("ftypheic"), Buffer.alloc(200)]);
    const cut = Buffer.from(WIDE.buffer.subarray(0, 60));
    const unreadable = "The app cannot read this picture. Choose a JPEG, PNG or WebP picture.";
    for (const [file, why] of [
      [asFile(heic, "IMG_0001.heic", "image/heic"), unreadable],
      [asFile(Buffer.from("<svg xmlns='http://www.w3.org/2000/svg'/>"), "drawing.svg", "image/svg+xml"), unreadable],
      [asFile(Buffer.from("not a picture"), "notes.png"), unreadable],
      [asFile(cut, "cut.png"), unreadable],
      [asFile(Buffer.alloc(0), "empty.jpg", "image/jpeg"), "The picture is empty."],
      [asFile(huge, "huge.png"), "The picture is too large. Choose one with fewer than 80 million pixels."],
      [asFile(png(63, 400, () => GREY), "strip.png"), "The picture is too small. Choose one of at least 64 x 64 pixels."],
    ]) {
      await choose(page, file);
      const row = sheet(page).getByRole("alert").getByRole("group", { name: "Picture not used" });
      await expect(row, file.name).toContainText(why);
      await expect(what(page), file.name).toHaveText("The default mix");
      await expect(save(page), file.name).toBeDisabled();
      // The next picture clears it.
      await choose(page, SQUARE);
      await expect(row, file.name).toHaveCount(0);
      await button(page, "Default mix").click();
    }
    // With a picture chosen already, a bad one leaves that one.
    await choose(page, SQUARE);
    await expect(what(page)).toHaveText("square.png");
    await choose(page, asFile(Buffer.alloc(0), "empty.jpg", "image/jpeg"));
    await expect(sheet(page).getByRole("alert")).toContainText("The picture is empty.");
    await expect(what(page)).toHaveText("square.png");
    await expect(save(page)).toBeEnabled();
    expect(await sets(page)).toEqual([]);
  });

  test("a large picture is drawn at 1024, turned as its camera held it, without its EXIF data", async ({ app, page }) => {
    await app.open();
    for (const [orientation, width, height, want] of [
      // Held upright: the left half of the file is the upper one of the picture.
      [6, 2400, 1600, { top: AQUA, bottom: GREY, move: "ArrowUp" }],
      [8, 2400, 1600, { top: GREY, bottom: AQUA, move: "ArrowUp" }],
      [6, 1600, 2400, { top: AQUA, bottom: GREY, move: "ArrowLeft" }],
    ]) {
      await openFromCard(page);
      await choose(page, await jpegFile(page, { width, height, orientation }));
      await expect(what(page)).toHaveText("camera.jpg");
      const slider = sheet(page).getByRole("slider");
      await expect(slider).toHaveAttribute("aria-orientation", want.move === "ArrowUp" ? "vertical" : "horizontal");
      like(await pixel(page, 0.5, 0.1), want.top, `${orientation} ${width}x${height} top`);
      like(await pixel(page, 0.5, 0.9), want.bottom, `${orientation} ${width}x${height} bottom`);
      await save(page).click();
      await expect(sheet(page)).toHaveCount(0);
      const made = await readJpeg(page, (await sets(page)).at(-1).jpeg, [[0.5, 0.1], [0.5, 0.9]]);
      expect(made).toMatchObject({ width: 1024, height: 1024, exif: false });
      like(made.px[0], want.top);
      like(made.px[1], want.bottom);
      expect(made.bytes).toBeLessThan(2 * 1024 * 1024);
    }
  });

  test("a see-through picture gets the app's dark background behind it", async ({ app, page }) => {
    await app.open();
    await openFromCard(page);
    await choose(page, asFile(png(200, 200, (x) => (x < 100 ? [0, 0, 0, 0] : [...AQUA, 255])), "logo.png"));
    await expect(what(page)).toHaveText("logo.png");
    like(await pixel(page, 0.2, 0.5), CANVAS);
    // A square picture cannot be moved.
    await expect(sheet(page).getByRole("slider")).toHaveCount(0);
    await expect(preview(page)).toHaveAttribute("role", "img");
    await save(page).click();
    await expect(sheet(page)).toHaveCount(0);
    const made = await readJpeg(page, (await sets(page))[0].jpeg, [[0.2, 0.5], [0.9, 0.5]]);
    like(made.px[0], CANVAS);
    like(made.px[1], AQUA);
  });

  test("a refused save keeps the sheet and the choice, and can be tried again", async ({ app, page }) => {
    await app.open();
    await openFromCard(page);
    await choose(page, SQUARE);
    await page.evaluate(() => (window.__soundhoodMock.coverError = "file in use"));
    await save(page).click();
    const row = sheet(page).getByRole("group", { name: "Not saved" });
    await expect(row).toContainText("file in use");
    await expect(what(page)).toHaveText("square.png");
    expect(await history(page)).toEqual([]);
    await row.getByRole("button", { name: "Retry" }).click();
    await expect(sheet(page)).toHaveCount(0);
    expect(await history(page)).toEqual([`Changed the cover of ${PLAYLIST}`]);
  });

  test("a double press on Save saves once, however slow the host is", async ({ app, page }) => {
    await app.open();
    await openFromCard(page);
    await choose(page, SQUARE);
    await page.evaluate(() => (window.__soundhoodMock.delay = { playlist_cover_set: 300 }));
    await save(page).dblclick();
    await expect(button(page, "Saving")).toBeDisabled();
    await expect(sheet(page)).toHaveCount(0);
    expect(await sets(page)).toHaveLength(1);
    expect(await history(page)).toHaveLength(1);
  });

  test("closed while it saves: it is saved, no other sheet is closed for it, and a refusal is a toast", async ({ app, page }) => {
    await app.open();
    await page.evaluate(() => (window.__soundhoodMock.delay = { playlist_cover_set: 900 }));
    await openFromCard(page);
    await choose(page, SQUARE);
    await save(page).click();
    await button(page, "Cancel").click();
    await openFromCard(page, "Focus");
    await expect(toast(page, `Cover of ${PLAYLIST} changed`)).toBeVisible();
    await expect(sheet(page)).toContainText("Focus");
    await page.keyboard.press("Escape");
    await openFromCard(page);
    await choose(page, WIDE);
    await expect(save(page)).toBeEnabled();
    // Refused after the sheet is gone.
    await page.evaluate(() => Object.assign(window.__soundhoodMock, { coverError: "file in use", coverErrorAfter: 900 }));
    await save(page).click();
    await button(page, "Cancel").click();
    await expect(sheet(page)).toHaveCount(0);
    await expect(toast(page, `Cover of ${PLAYLIST} not changed: file in use`)).toBeVisible();
  });

  test("an Undo after the cover changed again is refused in plain words", async ({ app, page }) => {
    await app.open();
    await openFromCard(page);
    await choose(page, SQUARE);
    await save(page).click();
    const undo = toast(page, `Cover of ${PLAYLIST} changed`).getByRole("button", { name: "Undo" });
    await expect(undo).toBeVisible();
    // Another device's choice arrives.
    await land(page, PLAYLIST, await smallJpeg(page));
    await undo.click();
    await expect(toast(page, `Not undone: ${PLAYLIST} changed again after this. Undo the newer change first.`)).toBeVisible();
  });

  test("a cover that arrives with a sync shows after a rescan; one that cannot be read shows the mix", async ({ app, page }) => {
    await app.open();
    await expect(cardImages(page, PLAYLIST)).toHaveCount(4);
    await land(page, PLAYLIST, await smallJpeg(page));
    await rescan(app, page);
    await expect(cardImages(page, PLAYLIST)).toHaveCount(1);
    const first = await cardImages(page, PLAYLIST).getAttribute("src");

    // A newer one that has not arrived whole: the mix, until it can be read.
    await page.evaluate(() => (window.__soundhoodMock.coversUnreadable = true));
    await land(page, PLAYLIST, await smallJpeg(page));
    await rescan(app, page);
    await expect(cardImages(page, PLAYLIST)).toHaveCount(4);
    await page.evaluate(() => (window.__soundhoodMock.coversUnreadable = false));
    await rescan(app, page);
    await expect(cardImages(page, PLAYLIST)).toHaveCount(1);
    expect(await cardImages(page, PLAYLIST).getAttribute("src")).not.toBe(first);

    // Bytes that are no picture: the mix too.
    await land(page, PLAYLIST, Buffer.from([0xff, 0xd8, 0xff, 1, 2, 3]).toString("base64"));
    await rescan(app, page);
    await expect(cardImages(page, PLAYLIST)).toHaveCount(4);
    // And back to the mix by choice.
    await land(page, PLAYLIST, null);
    await rescan(app, page);
    await expect(cardImages(page, PLAYLIST)).toHaveCount(4);
  });

  test("it shows wherever the playlist's mosaic does, and artists keep theirs", async ({ app, page }) => {
    await app.open();
    await openFromCard(page);
    await choose(page, SQUARE);
    await save(page).click();
    await expect(cardImages(page, PLAYLIST)).toHaveCount(1);
    const src = await cardImages(page, PLAYLIST).getAttribute("src");
    expect(src).toMatch(/^blob:/);
    await expect(cardImages(page, "Favourites")).toHaveCount(4);

    // The sidebar of a desktop has the playlists too.
    if (app.data.platform === "windows") await expect(page.locator(".Sidebar").locator(`.Mosaic.is-single img[src="${src}"]`)).toHaveCount(1);

    await searchField(page).fill("late");
    const found = page.locator("section[aria-label=Playlists] .ListRow", { hasText: PLAYLIST });
    await expect(found.locator(".Mosaic img")).toHaveAttribute("src", src);
    await searchField(page).fill("fav");
    await expect(page.locator("section[aria-label=Playlists] .ListRow", { hasText: "Favourites" }).locator(".Mosaic img")).toHaveCount(4);
    await searchField(page).fill("");

    // Artists have the covers of their songs, never a playlist's.
    await goTo(page, "Artists");
    await expect(page.locator(".ListRow img").first()).toBeVisible();
    expect(await page.locator(".ListRow img").evaluateAll((all) => all.map((i) => i.src))).not.toContain(src);

    // Add to playlist, for a song Late Night does not hold.
    await goTo(page, "Playlists");
    await openPlaylist(page, "Favourites");
    await tickSongs(page, "Glass Tide");
    await page.getByRole("toolbar", { name: "Selection" }).getByRole("button", { name: "Add to playlist" }).click();
    await expect(page.getByRole("dialog", { name: "Add to playlist" }).locator(".ListRow", { hasText: PLAYLIST }).locator(".Mosaic img")).toHaveAttribute("src", src);
  });

  test("a deleted playlist's cover comes back with it; a new one of its name starts with the mix", async ({ app, page }) => {
    await app.open();
    await openFromCard(page, "Focus");
    await choose(page, SQUARE);
    await save(page).click();
    await expect(cardImages(page, "Focus")).toHaveCount(1);
    const remove = async () => {
      await page.getByRole("button", { name: "More for Focus" }).click();
      await page.getByRole("menuitem", { name: "Delete playlist" }).click();
      await page.getByRole("dialog", { name: "Delete this playlist?" }).getByRole("button", { name: "Delete playlist" }).click();
      await expect(card(page, "Focus")).toHaveCount(0);
    };
    await remove();
    await toast(page, 'Playlist "Focus" moved').getByRole("button", { name: "Undo" }).click();
    await expect(cardImages(page, "Focus")).toHaveCount(1);
    // The toast has gone: it lies over the menu on a phone.
    await page.mouse.move(0, 0);
    await expect(page.locator(".Toast")).toHaveCount(0, { timeout: 12_000 });

    await remove();
    await page.getByRole("button", { name: "New playlist" }).filter({ visible: true }).first().click();
    const dialog = page.getByRole("dialog", { name: "New playlist" });
    await dialog.getByRole("textbox", { name: "Playlist name" }).fill("Focus");
    await dialog.getByRole("button", { name: "Create" }).click();
    await expect(page.locator(".ScreenHeader h1")).toHaveText("Focus");
    await page.getByRole("button", { name: "More for Focus" }).click();
    await page.getByRole("menuitem", { name: "Change cover" }).click();
    await expect(what(page)).toHaveText("The default mix");
  });

  test("the sheet holds at 360 px with 130 % text: nothing pushed sideways, every control in reach", async ({ app, page }) => {
    await page.addInitScript(() => window.__soundhoodMock.store.set("text_scale", 1.3));
    await page.setViewportSize({ width: 360, height: 640 });
    await app.open();
    await openFromCard(page);
    await choose(page, WIDE);
    await button(page, "Pick a song's cover").click();
    await expect(grid(page).getByRole("option").first()).toBeVisible();
    const wide = await sheet(page).evaluate((el) => [...el.querySelectorAll("*")].filter((x) => x.getBoundingClientRect().right > innerWidth + 1).map((x) => x.className));
    expect(wide).toEqual([]);
    expect(await page.evaluate(() => document.scrollingElement.scrollWidth)).toBeLessThanOrEqual(360);
    // The preview stays in view while the songs are looked through.
    await sheet(page).getByRole("textbox", { name: "Search all songs" }).scrollIntoViewIfNeeded();
    await expect(preview(page)).toBeInViewport();
    await expect(save(page)).toBeInViewport();
  });
});

test.describe("phone", { tag: "@phone" }, () => {
  test("Take a picture asks for the camera, and its picture is used like any other", async ({ app, page }) => {
    await app.open();
    await openFromCard(page);
    const camera = sheet(page).locator('input[type="file"][capture="environment"]');
    await expect(camera).toHaveAttribute("accept", "image/*");
    const [chooser] = await Promise.all([page.waitForEvent("filechooser"), button(page, "Take a picture").click()]);
    await chooser.setFiles(await jpegFile(page, { width: 900, height: 1200 }));
    await expect(what(page)).toHaveText("The picture you took");
    await save(page).click();
    await expect(toast(page, `Cover of ${PLAYLIST} changed`)).toBeVisible();
    expect(await readJpeg(page, (await sets(page))[0].jpeg)).toMatchObject({ width: 900, height: 900 });
  });

  test("a finger moves the picture and does not scroll or close the sheet", async ({ app, page }) => {
    await app.open();
    await openFromCard(page);
    await choose(page, TALL);
    const slider = sheet(page).getByRole("slider");
    await expect(slider).toHaveAttribute("aria-valuenow", "50");
    expect(await slider.evaluate((el) => getComputedStyle(el).touchAction)).toBe("pan-x");
    // The sheet has come in: it stays where it is now measured.
    await page.evaluate(() => Promise.all(document.getAnimations().map((a) => a.finished.catch(() => {}))));
    const box = await slider.boundingBox();
    const cdp = await page.context().newCDPSession(page);
    const touch = (type, y) => cdp.send("Input.dispatchTouchEvent", { type, touchPoints: type === "touchEnd" ? [] : [{ x: box.x + box.width / 2, y }] });
    await touch("touchStart", box.y + 40);
    for (let i = 1; i <= 8; i++) await touch("touchMove", box.y + 40 + (box.height / 8) * i * 0.9);
    await touch("touchEnd", 0);
    await expect(slider).toHaveAttribute("aria-valuenow", "100");
    like(await pixel(page, 0.5, 0.9), AQUA);
    await expect(sheet(page)).toBeVisible();
  });
});

test.describe("desktop", { tag: "@desktop" }, () => {
  test("the PC has no camera button", async ({ app, page }) => {
    await app.open();
    await openFromCard(page);
    await expect(sheet(page).locator("input[capture]")).toHaveCount(0);
  });

  test("the keyboard alone: from the menu to a moved, saved picture, and back to where it began", async ({ app, page }) => {
    await app.open();
    const more = page.getByRole("button", { name: `More for ${PLAYLIST}` });
    await more.focus();
    await page.keyboard.press("Enter");
    await page.keyboard.press("ArrowDown");
    await page.keyboard.press("ArrowDown");
    await page.keyboard.press("Enter");
    await expect(sheet(page)).toBeVisible();
    await expect(sheet(page)).toBeFocused();
    await choose(page, WIDE);
    const slider = sheet(page).getByRole("slider");
    await expect(slider).toBeVisible();
    // Tab: the close button, the picture, the ways, Cancel, Save, and round again inside the sheet.
    const stops = [];
    for (let i = 0; i < 8; i++) {
      await page.keyboard.press("Tab");
      stops.push(await page.evaluate(() => document.activeElement.getAttribute("aria-label") ?? document.activeElement.textContent));
    }
    expect(stops).toEqual(["Close", "Preview: holiday.png. Move the picture", "Choose a picture", "Pick a song's cover", "Default mix", "Cancel", "Save", "Close"]);
    await slider.focus();
    await page.keyboard.press("ArrowRight");
    await expect(slider).toHaveAttribute("aria-valuenow", "55");
    await expect(slider).toHaveAttribute("aria-valuetext", "55 % to the right");
    await page.keyboard.press("ArrowUp");
    await expect(slider).toHaveAttribute("aria-valuenow", "55");
    await page.keyboard.press("ArrowLeft");
    await page.keyboard.press("ArrowLeft");
    await expect(slider).toHaveAttribute("aria-valuenow", "45");
    await page.keyboard.press("Home");
    await expect(slider).toHaveAttribute("aria-valuenow", "100");
    like(await pixel(page, 0.02, 0.5), AQUA);
    await page.keyboard.press("End");
    await expect(slider).toHaveAttribute("aria-valuenow", "0");
    like(await pixel(page, 0.98, 0.5), GREY);
    await save(page).focus();
    await page.keyboard.press("Enter");
    await expect(sheet(page)).toHaveCount(0);
    await expect(more).toBeFocused();
    expect(await sets(page)).toHaveLength(1);
  });

  test("the keyboard in the songs: the arrows over the grid, Enter picks, Esc empties the search before it closes", async ({ app, page }) => {
    await app.open();
    await openFromCard(page);
    await button(page, "Pick a song's cover").focus();
    await page.keyboard.press("Enter");
    const options = grid(page).getByRole("option");
    await expect(options.first()).toBeVisible();
    await page.keyboard.press("Tab");
    await page.keyboard.press("Tab");
    await expect(options.first()).toBeFocused();
    await page.keyboard.press("ArrowRight");
    await expect(options.nth(1)).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(options.nth(1)).toHaveAttribute("aria-selected", "true");
    await page.keyboard.press("Home");
    await page.keyboard.press(" ");
    await expect(options.first()).toHaveAttribute("aria-selected", "true");
    await expect(options.nth(1)).toHaveAttribute("aria-selected", "false");
    await page.keyboard.press("End");
    await expect(options.last()).toBeFocused();
    // One stop for the whole grid: Tab goes on to the search.
    await page.keyboard.press("Tab");
    const field = sheet(page).getByRole("textbox", { name: "Search all songs" });
    await expect(field).toBeFocused();
    await page.keyboard.type("glass");
    await page.keyboard.press("Tab");
    const found = sheet(page).getByRole("listbox", { name: "Any song" }).getByRole("option");
    await expect(found.first()).toBeFocused();
    await page.keyboard.press("ArrowDown");
    await expect(found.nth(1)).toBeFocused();
    await field.focus();
    await page.keyboard.press("Escape");
    await expect(field).toHaveValue("");
    await expect(sheet(page)).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(sheet(page)).toHaveCount(0);
    expect(await sets(page)).toEqual([]);
  });

  test("the newest of two pictures counts, however late the first one is read", async ({ app, page }) => {
    await app.open();
    await openFromCard(page);
    await button(page, "Pick a song's cover").click();
    const options = grid(page).getByRole("option");
    await expect(options.nth(1)).toBeVisible();
    const name = await options.nth(1).locator("span").textContent();
    await page.evaluate(() => (window.__soundhoodMock.delay = { cover_art: 500 }));
    await options.first().click();
    await page.evaluate(() => (window.__soundhoodMock.delay = {}));
    await options.nth(1).click();
    await expect(what(page)).toHaveText(`The cover of ${name}`);
    await page.waitForTimeout(700);
    await expect(what(page)).toHaveText(`The cover of ${name}`);
    // And one still being read when the sheet closes comes to nothing.
    await page.evaluate(() => (window.__soundhoodMock.delay = { cover_art: 300 }));
    await options.first().click();
    await button(page, "Cancel").click();
    await page.waitForTimeout(500);
    await expect(sheet(page)).toHaveCount(0);
    expect(await sets(page)).toEqual([]);
  });

  test("Settings, Undo last change takes a cover back", async ({ app, page }) => {
    await app.open();
    await openFromCard(page);
    await choose(page, SQUARE);
    await save(page).click();
    await expect(cardImages(page, PLAYLIST)).toHaveCount(1);
    await openSettings(app, page);
    const undo = settingRow(page, "Undo last change");
    await expect(undo).toContainText(`Changed the cover of ${PLAYLIST}`);
    await undo.getByRole("button").click();
    await expect(toast(page, `Undone: Changed the cover of ${PLAYLIST}`)).toBeVisible();
    await closeSettings(page);
    await expect(cardImages(page, PLAYLIST)).toHaveCount(4);
  });
});
