// "Playlist cover" at its edges, over the mocked host (covers.spec.mjs has the ordinary ways): a download running behind
// the sheet, small and low windows, a big playlist, a slow host, a cover that cannot be read, the pictures let go of.
import { PNG } from "pngjs";
import { expect, test } from "./harness.mjs";
import { closeSettings, goTo, ipcMark, openPlaylist, openSettings, settingRow, untilCalled } from "./ui.mjs";

const PLAYLIST = "Late Night";
const VIDEO = "https://www.youtube.com/watch?v=AbCdEfGhIjK";

function png(width, height) {
  const p = new PNG({ width, height });
  p.data.fill(0x90);
  return PNG.sync.write(p);
}
const asFile = (buffer, name = "holiday.png", mimeType = "image/png") => ({ name, mimeType, buffer });
const WIDE = asFile(png(600, 300));
const SQUARE = asFile(png(400, 400), "square.png");
const LONG = "IMG_20261202_183455_a very long name that a phone gave to its picture and nobody shortened afterwards.png";

const sheet = (page) => page.getByRole("dialog", { name: "Playlist cover" });
const preview = (page) => sheet(page).locator(".CoverPreview");
const save = (page) => sheet(page).getByRole("button", { name: "Save", exact: true });
const button = (page, name) => sheet(page).getByRole("button", { name, exact: true });
const what = (page) => sheet(page).locator(".CoverSheet-what span").first();
const grid = (page) => sheet(page).getByRole("listbox", { name: "Songs of this playlist" });
const found = (page) => sheet(page).getByRole("listbox", { name: "Any song" }).getByRole("option");
const field = (page) => sheet(page).getByRole("textbox", { name: "Search all songs" });
const toast = (page, text) => page.locator(".Toast").filter({ hasText: text }).last();
const sets = (page) => page.evaluate(() => window.__soundhoodMock.coverSets);
const cancels = (page) => page.evaluate(() => window.__soundhoodMock.cancels.length);
const card = (page, name) => page.locator(".PlaylistCard", { hasText: name });
const cardImages = (page, name) => card(page, name).locator(".Mosaic img");
const choose = (page, file) => sheet(page).locator('input[type="file"]').first().setInputFiles(file);
const still = (page) => page.evaluate(() => Promise.all(document.getAnimations().map((a) => a.finished.catch(() => {}))));

async function openFromCard(page, name = PLAYLIST) {
  await page.getByRole("button", { name: `More for ${name}` }).click();
  await page.getByRole("menuitem", { name: "Change cover" }).click();
  await expect(sheet(page)).toBeVisible();
}

async function openSongs(page) {
  await openFromCard(page);
  await button(page, "Pick a song's cover").click();
  await expect(grid(page).getByRole("option").first()).toBeVisible();
}

async function rescan(app, page) {
  await openSettings(app, page);
  await settingRow(page, "Rescan").getByRole("button").click();
  await app.settled("list_playlists");
  await closeSettings(page);
}

/** A JPEG of the page's own making, in a colour, base64. */
const jpegOf = (page, colour, side = 200) =>
  page.evaluate(
    ([c, s]) => {
      const el = document.createElement("canvas");
      el.width = el.height = s;
      const g = el.getContext("2d");
      g.fillStyle = c;
      g.fillRect(0, 0, s, s);
      return el.toDataURL("image/jpeg").split(",")[1];
    },
    [colour, side],
  );
const land = (page, name, jpeg) => page.evaluate(([n, b]) => window.__soundhoodMock.landCover(n, b), [name, jpeg]);

/** What lies over `locator`'s middle, if it is not the control itself; "" when it can be pressed there. */
const over = (locator) =>
  locator.evaluate((el) => {
    const r = el.getBoundingClientRect();
    const at = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
    return at && el.contains(at) ? "" : (at?.closest(".Toast, .Sheet, .Backdrop")?.className ?? at?.className ?? "nothing");
  });

/** How much of `locator` the pinned preview hides, in px. */
const hidden = (page, locator) =>
  locator.evaluate((el) => {
    const top = el.closest(".Sheet").querySelector(".CoverSheet-top");
    const body = el.closest(".Sheet-body").getBoundingClientRect();
    const [a, b] = [el.getBoundingClientRect(), top.getBoundingClientRect()];
    const pinned = getComputedStyle(top).position === "sticky" ? b.bottom : body.top;
    return Math.round(Math.max(0, Math.max(pinned, body.top) - a.top, a.bottom - body.bottom));
  });

/**
 * A playlist "Big" of `songs` songs with `pictures` different covers: song i has cover(i), null for none. Made after
 * the app has opened; the host's `cover_art` answers for them, and `window.__coverReads` counts the reads.
 */
async function bigPlaylist(app, page, songs, pictures, perAlbum = 0) {
  await page.evaluate(
    async ([n, many, per]) => {
      const mock = window.__soundhoodMock;
      const like = mock.tracks[0];
      const root = like.path.slice(0, like.path.length - like.rel.length);
      for (let i = 0; i < n; i++) {
        const name = `Big ${String(i).padStart(4, "0")}`;
        const rel = `Big/${name} - Band.mp3`;
        mock.tracks.push({ ...like, rel, path: `${root}${rel}`, name, title: name, artist: "Band", album: "", playlist: "Big" });
      }
      const draw = (k) => {
        const c = document.createElement("canvas");
        c.width = c.height = 64;
        const g = c.getContext("2d");
        g.fillStyle = `hsl(${(k * 47) % 360} 70% ${30 + (k % 40)}%)`;
        g.fillRect(0, 0, 64, 64);
        g.fillStyle = "#fff";
        g.fillText(String(k), 8, 32);
        return Uint8Array.from(atob(c.toDataURL("image/png").split(",")[1]), (x) => x.charCodeAt(0));
      };
      const art = Array.from({ length: many }, (_, k) => draw(k));
      window.__coverReads = 0;
      const internals = window.__TAURI_INTERNALS__;
      const invoke = internals.invoke;
      internals.invoke = (cmd, args, options) => {
        const at = cmd === "cover_art" && /\/Big\/Big (\d+) - /.exec(args.path);
        if (!at) return invoke(cmd, args, options);
        window.__coverReads++;
        const i = Number(at[1]);
        if (i < (window.__bare ?? 0)) return Promise.resolve(new ArrayBuffer(0));
        return Promise.resolve(art[per ? Math.floor(i / per) % many : i % many].slice().buffer);
      };
      await invoke("playlists_from_folders", { libraryDir: root.replace(/\/$/, "") });
    },
    [songs, pictures, perAlbum],
  );
  await rescan(app, page);
  await goTo(page, "Playlists");
  await expect(card(page, "Big")).toBeVisible();
}

/** Every picture on the page that did not load, or whose link was let go of. */
const broken = (page) =>
  page.evaluate(async () => {
    const out = [];
    for (const img of document.querySelectorAll("img")) {
      const ok = await fetch(img.src).then((r) => r.ok, () => false);
      if (!ok || (img.complete && img.naturalWidth === 0)) out.push(img.closest(".CoverGrid") ? "grid" : "elsewhere");
    }
    return out;
  });

test.describe("phone", { tag: "@phone" }, () => {
  test.describe("while a download runs", () => {
    test.beforeEach(async ({ app, page }) => {
      void app;
      await page.addInitScript(() => {
        window.__soundhoodMock.store.set("downloader_enabled", true);
        window.__soundhoodMock.holdPhoneDownload = true;
      });
    });

    async function startDownload(page) {
      expect(await page.evaluate((u) => window.__soundhoodShare(u), VIDEO)).toBe(true);
      await page.getByRole("dialog", { name: "Where should this go?" }).getByRole("button", { name: "Download", exact: true }).tap();
      await expect(toast(page, "Downloading").getByRole("button", { name: "Cancel" })).toBeVisible();
    }

    test("its toast lies over no control of the sheet, and is back when the sheet goes", async ({ app, page }) => {
      await app.open();
      for (const size of [null, { width: 412, height: 915 }, { width: 360, height: 640 }]) {
        if (size) await page.setViewportSize(size);
        if (!size) await startDownload(page);
        await openFromCard(page);
        await still(page);
        for (const name of ["Choose a picture", "Take a picture", "Pick a song's cover", "Default mix", "Cancel", "Save"]) {
          await button(page, name).scrollIntoViewIfNeeded();
          expect(await over(button(page, name)), `${name} at ${JSON.stringify(size)}`).toBe("");
        }
        const [chooser] = await Promise.all([page.waitForEvent("filechooser"), button(page, "Take a picture").tap()]);
        await chooser.setFiles(SQUARE);
        await expect(what(page)).toHaveText("The picture you took");
        // The toast is back where it was, and the second tap of a double tap does not press its Cancel.
        await button(page, "Cancel").tap();
        await expect(sheet(page)).toHaveCount(0);
        const cancel = toast(page, "Downloading").getByRole("button", { name: "Cancel" });
        await expect(cancel).toHaveAttribute("aria-disabled", "true");
        await expect(cancel).not.toHaveAttribute("aria-disabled");
      }
      expect(await cancels(page)).toBe(0);
      await toast(page, "Downloading").getByRole("button", { name: "Cancel" }).tap();
      await expect.poll(() => cancels(page)).toBe(1);
      await page.evaluate(() => window.__soundhoodMock.finishPhoneDownload());
    });

    test("its toast lies over no item of a card's menu", async ({ app, page }) => {
      await app.open();
      await startDownload(page);
      for (const name of ["Empty", "Favourites", "Focus", "Late Night", "Mixed Formats"]) {
        await page.getByRole("button", { name: `More for ${name}` }).tap();
        const items = page.getByRole("menuitem");
        await still(page);
        for (const item of await items.all()) expect(await over(item), `${name}: ${await item.textContent()}`).toBe("");
        await page.keyboard.press("Escape");
        await expect(items).toHaveCount(0);
      }
      await expect(toast(page, "Downloading")).toBeVisible();
      await page.evaluate(() => window.__soundhoodMock.finishPhoneDownload());
    });
  });

  test("while the phone's keyboard is up, songs found are in view as they are typed for", async ({ app, page }, testInfo) => {
    test.skip(testInfo.project.name !== "phone-390x844", "the sizes are set here");
    for (const [width, height, scale] of [
      [390, 500, 1],
      [360, 360, 1],
      [412, 520, 1.3],
      [844, 390, 1],
      [844, 390, 1.3],
    ]) {
      const at = `${width}x${height} ${scale}`;
      await page.addInitScript((s) => window.__soundhoodMock.store.set("text_scale", s), scale);
      await page.setViewportSize({ width, height });
      await app.open();
      await openSongs(page);
      await choose(page, asFile(WIDE.buffer, LONG));
      await field(page).focus();
      await field(page).pressSequentially("a");
      await expect(found(page).nth(5)).toBeAttached();
      await still(page);
      expect(await hidden(page, field(page)), `${at}: the field`).toBe(0);
      let whole = 0;
      for (const row of (await found(page).all()).slice(0, 4)) if ((await hidden(page, row)) === 0) whole++;
      expect(whole, `${at}: whole songs in view`).toBeGreaterThan(0);
    }
  });
});

test.describe("every layout", { tag: ["@desktop", "@phone"] }, () => {
  test("the pinned preview hides neither the song the arrows are on nor the search", async ({ app, page }) => {
    await app.open();
    await openSongs(page);
    await field(page).fill("a");
    await expect(found(page).nth(29)).toBeAttached();
    await field(page).focus();
    await page.keyboard.press("Tab");
    await expect(found(page).first()).toBeFocused();
    await page.keyboard.press("End");
    for (let i = 29; i >= 0; i--) {
      await expect(found(page).nth(i)).toBeFocused();
      expect(await hidden(page, found(page).nth(i)), `song ${i}`).toBe(0);
      if (i) await page.keyboard.press("ArrowUp");
    }
    await page.keyboard.press("Shift+Tab");
    await expect(field(page)).toBeFocused();
    expect(await hidden(page, field(page)), "the search").toBe(0);
  });

  test("a long name of a picture takes two lines beside the preview, however narrow the phone", async ({ app, page }) => {
    await page.addInitScript(() => window.__soundhoodMock.store.set("text_scale", 1.3));
    await page.setViewportSize({ width: 320, height: 568 });
    await app.open();
    await openSongs(page);
    await choose(page, asFile(WIDE.buffer, LONG));
    await expect(what(page)).toHaveText(LONG);
    const top = await sheet(page).locator(".CoverSheet-top").boundingBox();
    expect(top.height).toBeLessThan(150);
    // All of it is in the preview's own name.
    await expect(sheet(page).getByRole("slider", { name: `Preview: ${LONG}. Move the picture` })).toBeVisible();
    await field(page).fill("a");
    await expect(found(page).nth(3)).toBeAttached();
    expect(await hidden(page, found(page).first()), "the first song found").toBe(0);
  });

  test("a big playlist: no picture breaks, few songs are read at a time, and the mosaics stay", async ({ app, page }) => {
    await app.open();
    await bigPlaylist(app, page, 900, 12, 75);
    await expect(cardImages(page, PLAYLIST)).toHaveCount(4);
    const before = await page.evaluate(() => window.__coverReads);
    await openFromCard(page, "Big");
    await button(page, "Pick a song's cover").click();
    await expect(grid(page).getByRole("option").first()).toBeVisible();
    const more = button(page, "Show more");
    await expect(more).toBeVisible();
    expect((await page.evaluate(() => window.__coverReads)) - before, "songs read at once").toBeLessThanOrEqual(240);
    for (let i = 0; i < 8 && (await more.count()); i++) {
      await more.click();
      await expect(sheet(page).locator(".SongCovers-more [aria-disabled]")).toHaveCount(0);
    }
    await expect(more).toHaveCount(0);
    await expect(grid(page).getByRole("option")).toHaveCount(12);
    expect(await broken(page)).toEqual([]);
    await grid(page).getByRole("option").nth(3).click();
    await expect(save(page)).toBeEnabled();
    await button(page, "Default mix").click();
    await expect(preview(page).locator("img").first()).toBeVisible();
    await button(page, "Cancel").click();
    await expect(cardImages(page, PLAYLIST)).toHaveCount(4);
    await expect(cardImages(page, "Focus").first()).toBeVisible();
    expect(await broken(page)).toEqual([]);
  });

  test("while it saves nothing else can be chosen, and what is shown is what is saved", async ({ app, page }) => {
    await app.open();
    await page.evaluate(() => (window.__soundhoodMock.delay = { playlist_cover_set: 700 }));
    await openFromCard(page);
    await choose(page, WIDE);
    const slider = sheet(page).getByRole("slider");
    await expect(slider).toHaveAttribute("aria-valuenow", "50");
    await save(page).click();
    await expect(button(page, "Saving")).toBeVisible();
    for (const name of ["Choose a picture", "Pick a song's cover", "Default mix"]) await expect(button(page, name)).toBeDisabled();
    await slider.press("Home");
    const box = await slider.boundingBox();
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    await page.mouse.down();
    await page.mouse.move(box.x + box.width, box.y + box.height / 2);
    await page.mouse.up();
    await expect(slider).toHaveAttribute("aria-valuenow", "50");
    await expect(slider).toHaveAttribute("aria-disabled", "true");
    await expect(sheet(page)).toHaveCount(0);
    expect((await sets(page)).map((s) => !!s.jpeg)).toEqual([true]);
    await expect(cardImages(page, PLAYLIST)).toHaveCount(1);

    // Refused: everything can be chosen again, and Retry saves what is shown.
    await page.evaluate(() => Object.assign(window.__soundhoodMock, { delay: {}, coverError: "file in use", coverErrorAfter: 300 }));
    await openFromCard(page);
    await choose(page, SQUARE);
    await save(page).click();
    const row = sheet(page).getByRole("group", { name: "Not saved" });
    await expect(row).toContainText("file in use");
    await expect(button(page, "Default mix")).toBeEnabled();
    await button(page, "Default mix").click();
    await expect(row).toHaveCount(0);
    await save(page).click();
    await expect(cardImages(page, PLAYLIST)).toHaveCount(4);
  });

  test("a cover that cannot be read: the mix stays while it is tried again, and is called what it is", async ({ app, page }) => {
    await app.open();
    await page.evaluate(() => (window.__soundhoodMock.coversUnreadable = true));
    await land(page, PLAYLIST, await jpegOf(page, "#00ffbf"));
    await rescan(app, page);
    await goTo(page, "Playlists");
    await expect(cardImages(page, PLAYLIST)).toHaveCount(4);
    // Every number of pictures its card has while the playlists are read again.
    await page.evaluate((name) => {
      const at = [...document.querySelectorAll(".PlaylistCard")].find((c) => c.textContent.includes(name));
      window.__counts = [];
      new MutationObserver(() => window.__counts.push(at.querySelectorAll(".Mosaic img").length)).observe(at, { childList: true, subtree: true });
    }, PLAYLIST);
    await page.evaluate(() => (window.__soundhoodMock.delay = { playlist_cover: 200 }));
    await rescan(app, page);
    await page.waitForTimeout(400);
    expect(await page.evaluate(() => window.__counts.filter((n) => n !== 4))).toEqual([]);

    await openFromCard(page);
    await expect(preview(page).locator("img")).toHaveCount(4);
    await expect(what(page)).toHaveText("The default mix");
    await expect(button(page, "Default mix")).toHaveAttribute("aria-pressed", "true");
    await expect(save(page)).toBeDisabled();
    // The mix can be chosen for good, so that the picture does not come back with the next sync.
    await button(page, "Default mix").click();
    await save(page).click();
    await expect(sheet(page)).toHaveCount(0);
    expect((await sets(page)).at(-1)).toEqual({ name: PLAYLIST, jpeg: null });
  });

  test("a picture that has arrived only in part shows as the mix until the rest of it is there", async ({ app, page }) => {
    await app.open();
    const whole = Buffer.from(await jpegOf(page, "#00ffbf", 400), "base64");
    await land(page, PLAYLIST, whole.subarray(0, Math.floor(whole.length * 0.4)).toString("base64"));
    await rescan(app, page);
    await goTo(page, "Playlists");
    await expect(cardImages(page, PLAYLIST)).toHaveCount(4);
    // The same file, whole now.
    await page.evaluate((b) => (window.__soundhoodMock.coverFiles.at(-1).bytes = Uint8Array.from(atob(b), (c) => c.charCodeAt(0))), whole.toString("base64"));
    await rescan(app, page);
    await goTo(page, "Playlists");
    await expect(cardImages(page, PLAYLIST)).toHaveCount(1);
  });

  test("the pictures of covers that were replaced are let go of", async ({ app, page }) => {
    await page.addInitScript(() => {
      window.__links = new Set();
      const [make, drop] = [URL.createObjectURL.bind(URL), URL.revokeObjectURL.bind(URL)];
      URL.createObjectURL = (b) => {
        const url = make(b);
        window.__links.add(url);
        return url;
      };
      URL.revokeObjectURL = (url) => {
        window.__links.delete(url);
        drop(url);
      };
    });
    const links = () => page.evaluate(() => window.__links.size);
    await app.open();
    await expect(cardImages(page, PLAYLIST)).toHaveCount(4);
    const set = async (colour) => {
      await openFromCard(page);
      await choose(page, asFile(Buffer.from(await jpegOf(page, colour), "base64"), "own.jpg", "image/jpeg"));
      await save(page).click();
      await expect(sheet(page)).toHaveCount(0);
      await expect(cardImages(page, PLAYLIST)).toHaveCount(1);
    };
    await set("#111111");
    const one = await links();
    for (const colour of ["#222222", "#333333", "#444444", "#555555"]) await set(colour);
    expect(await links(), "set again").toBe(one);
    // As they come from the other device.
    for (const colour of ["#666666", "#777777", "#888888"]) {
      const before = await cardImages(page, PLAYLIST).getAttribute("src");
      await land(page, PLAYLIST, await jpegOf(page, colour));
      await rescan(app, page);
      await expect(cardImages(page, PLAYLIST)).not.toHaveAttribute("src", before);
    }
    await rescan(app, page);
    expect(await links(), "after a sync").toBe(one);
    expect(await broken(page)).toEqual([]);
  });

  test("a picture's size is found behind a long head, so a huge one is refused and a large one made smaller", async ({ app, page }) => {
    await app.open();
    await openFromCard(page);
    const plain = Buffer.from(await jpegOf(page, "#00ffbf", 1600), "base64");
    const note = Buffer.concat([Buffer.from([0xff, 0xfe, 0xff, 0xff]), Buffer.alloc(0xffff - 2, 0x20)]);
    const notes = Buffer.concat(Array.from({ length: 10 }, () => note));
    const long = Buffer.concat([plain.subarray(0, 2), notes, plain.subarray(2)]);
    await page.evaluate(() => {
      window.__resized = [];
      const decode = window.createImageBitmap.bind(window);
      window.createImageBitmap = (src, opts) => {
        window.__resized.push(opts?.resizeWidth ?? null);
        return decode(src, opts);
      };
    });
    await choose(page, asFile(long, "long.jpg", "image/jpeg"));
    await expect(what(page)).toHaveText("long.jpg");
    expect(await page.evaluate(() => window.__resized)).toEqual([1024]);
    // Says it is 30000 x 30000.
    const huge = Buffer.from(long);
    const at = huge.indexOf(Buffer.from([0xff, 0xc0]), notes.length);
    huge.writeUInt16BE(30000, at + 5);
    huge.writeUInt16BE(30000, at + 7);
    await choose(page, asFile(huge, "huge.jpg", "image/jpeg"));
    await expect(sheet(page).getByRole("alert")).toContainText("The picture is too large.");
    expect(await page.evaluate(() => window.__resized.length), "never unpacked").toBe(1);
  });

  test("a new playlist whose old cover could not be replaced says so", async ({ app, page }) => {
    await app.open();
    await page.evaluate(() => (window.__soundhoodMock.sideFailure = "its old cover is still there: the disk is full"));
    await page.getByRole("button", { name: "New playlist" }).filter({ visible: true }).first().click();
    const dialog = page.getByRole("dialog", { name: "New playlist" });
    await dialog.getByRole("textbox", { name: "Playlist name" }).fill("Harbour");
    await dialog.getByRole("button", { name: "Create" }).click();
    await expect(toast(page, "Harbour: its old cover is still there: the disk is full")).toBeVisible();
  });
});

test.describe("desktop", { tag: "@desktop" }, () => {
  test("a big playlist whose first songs have no cover says so and reads on when asked", async ({ app, page }) => {
    await app.open();
    await page.evaluate(() => (window.__bare = 230));
    await bigPlaylist(app, page, 260, 5);
    await openFromCard(page, "Big");
    await button(page, "Pick a song's cover").click();
    await expect(sheet(page)).toContainText("None of its first 200 songs has a cover.");
    await button(page, "Show more").focus();
    await page.keyboard.press("Enter");
    await expect(grid(page).getByRole("option")).toHaveCount(5);
    await expect(grid(page).getByRole("option").first()).toBeFocused();
    await expect(button(page, "Show more")).toHaveCount(0);
  });

  test("a song whose details come in while its cover is looked at: the grid stays as it is", async ({ app, page }) => {
    await app.open();
    await openSongs(page);
    const first = await grid(page).getByRole("option").first().locator("img").getAttribute("src");
    const mark = await ipcMark(page);
    await page.evaluate((dir) => {
      window.__soundhoodMock.tracks[0].year = 1998;
      return window.__soundhoodEmit("core:details", { dir, read: 1, left: 0 });
    }, app.data.root);
    await untilCalled(app, page, mark, "list_tracks");
    await expect(grid(page).getByRole("option").first().locator("img")).toHaveAttribute("src", first);
    expect(await broken(page)).toEqual([]);
  });

  test("Show more with the keyboard goes to the first new cover, and at the end too", async ({ app, page }) => {
    await app.open();
    await bigPlaylist(app, page, 70, 70);
    await openFromCard(page, "Big");
    await button(page, "Pick a song's cover").click();
    const options = grid(page).getByRole("option");
    await expect(options).toHaveCount(30);
    const more = button(page, "Show more");
    for (const [from, to] of [
      [30, 60],
      [60, 70],
    ]) {
      await more.focus();
      await page.keyboard.press("Enter");
      await expect(options).toHaveCount(to);
      await expect(options.nth(from)).toBeFocused();
      // It is the grid's one stop now.
      await page.keyboard.press("ArrowRight");
      await expect(options.nth(from + 1)).toBeFocused();
    }
    await expect(more).toHaveCount(0);
    expect(await broken(page)).toEqual([]);
  });

  test("a new search starts at its first song", async ({ app, page }) => {
    await app.open();
    await openPlaylist(page, PLAYLIST);
    await page.getByRole("button", { name: `More for ${PLAYLIST}` }).click();
    await page.getByRole("menuitem", { name: "Change cover" }).click();
    await button(page, "Pick a song's cover").click();
    await field(page).fill("a");
    await field(page).press("Tab");
    for (let i = 0; i < 6; i++) await page.keyboard.press("ArrowDown");
    await expect(found(page).nth(6)).toBeFocused();
    await field(page).fill("e");
    await field(page).press("Tab");
    await expect(found(page).first()).toBeFocused();
  });
});
