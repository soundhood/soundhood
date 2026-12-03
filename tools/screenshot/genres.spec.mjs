// The Genre list of an open list on the mocked UI (no screenshots): its entries and counts, what ticking
// shows, what acts on the songs shown (Play, Shuffle, Ctrl+A, Select all, Ctrl+S, the queue), how it
// combines with the search and the sort, when it clears, its own search field, its keys and what a screen
// reader hears, the genres the host reads in the background, and the tool row at 360 px and at 130 % text.
// The search field: other names, a low window, a phone keyboard that takes half of it, large text.
import { expect, test } from "./harness.mjs";
import { loadFixture, scanResult } from "./fixture.mjs";
import { closeSettings, goTo, openPlayer, openPlaylist, openSettings, row, searchField, settingRow } from "./ui.mjs";

const fixture = loadFixture();
const songs = scanResult(fixture, fixture.root);
const shown = (locator) => locator.filter({ visible: true });

// The expected entries are worked out here on their own, from the fixture.
const keyOf = (g) => g.toLowerCase().replace(/[\s_-]/g, "");
const has = (t, name) => (name === "No genre yet" ? t.genres.length === 0 : t.genres.some((g) => keyOf(g) === keyOf(name)));
const of = (list, ...names) => list.filter((t) => names.some((n) => has(t, n)));
const count = (n) => `${n} ${n === 1 ? "song" : "songs"}`;
const ENTRIES = ["Electronic", "Ambient", "Jazz", "Pop", "Hip-Hop", "Indie & Alternative", "Soul & R&B", "Dungeon Swing", "House & Techno", "Rock", "No genre yet"];
const entry = (list, name) => `${name}, ${count(of(list, name).length)}`;
/** "7 songs, 21 sec": every fixture song lasts 3 seconds. */
const meta = (n) => `${count(n)}, ${n * 3 < 60 ? `${n * 3} sec` : `${Math.round((n * 3) / 60)} min`}`;

const genre = (page) => shown(page.getByRole("combobox", { name: "Genre", exact: true }));
/** The field over the entries of the open list. */
const field = (page) => page.getByRole("combobox", { name: "Search genres" });
const list = (page) => page.getByRole("listbox", { name: "Genre" });
const option = (page, name) => list(page).getByRole("option", { name: new RegExp(`^${name.replace(/[&]/g, "\\$&")}, `) });
const clear = (page) => shown(page.getByRole("button", { name: "Clear genres" }));
const heading = (page) => shown(page.locator(".ScreenHeader h1"));
const header = (page) => shown(page.locator(".ScreenHeader-meta"));
/** The names of the songs shown, top to bottom (a list short enough to be drawn whole). */
const names = (page) =>
  page.locator(".Shell-main .TrackRow").filter({ visible: true }).evaluateAll((els) =>
    els.map((el) => [Number(el.dataset.index), el.dataset.path.split("/").pop()]).sort((a, b) => a[0] - b[0]).map((x) => x[1]),
  );
const namesOf = (tracks) => tracks.map((t) => t.name);
const openAll = async (app, page) => {
  await app.open();
  await goTo(page, "Folders");
  await page.locator(".ListRow", { hasText: "All songs" }).filter({ visible: true }).click();
  await expect(heading(page)).toHaveText("All songs");
};
/** Ticks genres (or unticks them) with the pointer, and closes the list. */
async function tick(page, ...list) {
  await genre(page).click();
  for (const name of list) await option(page, name).click();
  await page.keyboard.press("Escape");
  await expect(page.locator(".Popover")).toHaveCount(0);
}
const playlistSongs = (name) => {
  const entries = fixture.playlists.find((p) => p.name === name).entries;
  return entries.map((e) => songs.find((t) => t.path === `${fixture.root}/${e}`));
};
/** The songs the player steps through now, in order (the whole queue). */
const queued = async (page) => {
  await page.keyboard.press("q");
  const queue = shown(page.locator(".Queue"));
  await expect(queue).toBeVisible();
  return queue;
};

test.describe("the Genre list", { tag: ["@desktop", "@phone"] }, () => {
  test("lists the genres of the list with their counts; ticking shows the songs with any of them", async ({ app, page }) => {
    await openAll(app, page);
    await expect(genre(page)).toHaveText("All genres");
    await expect(clear(page)).toHaveCount(0);
    await genre(page).click();
    const options = list(page).getByRole("option");
    await expect(options).toHaveCount(ENTRIES.length);
    for (const [i, name] of ENTRIES.entries()) await expect(options.nth(i)).toHaveAccessibleName(entry(songs, name));
    // A video category, a word for "unknown" and a video's keywords are no genre; other spellings and the finer
    // genres of a broad one are no entry of their own.
    for (const no of ["Music", "Unknown", "hip hop", "Hip-Hop/Rap", "R&B/Soul", "17", "Synthpop", "dj set", "Orrin Tal", "deep house mix"]) {
      await expect(list(page).getByText(no, { exact: true })).toHaveCount(0);
    }

    // The list stays open while ticking, and nothing in it moves.
    const places = () => options.evaluateAll((els) => els.map((el) => [el.textContent, el.getBoundingClientRect().left, el.getBoundingClientRect().top]));
    const before = await places();
    await option(page, "Hip-Hop").click();
    await expect(option(page, "Hip-Hop")).toHaveAttribute("aria-selected", "true");
    await expect(genre(page)).toHaveText("Hip-Hop");
    await option(page, "Jazz").click();
    expect(await places()).toEqual(before);
    await page.keyboard.press("Escape");
    await expect(genre(page)).toHaveText("2 chosen");
    const want = of(songs, "Hip-Hop", "Jazz");
    expect(await names(page)).toEqual(namesOf(want));
    await expect(header(page)).toHaveText(meta(want.length));
    // Said by a screen reader too.
    await expect(shown(page.locator(".Screen-shows [role=status]"))).toHaveText(`${count(want.length)} shown`);

    await clear(page).click();
    await expect(genre(page)).toHaveText("All genres");
    await expect(clear(page)).toHaveCount(0);
    await expect(header(page)).toHaveText(meta(songs.length));
  });

  test("unticking the last genre shows every song; the songs without one have an entry", async ({ app, page }) => {
    await openAll(app, page);
    await tick(page, "No genre yet");
    await expect(genre(page)).toHaveText("No genre yet");
    await expect(header(page)).toHaveText(meta(of(songs, "No genre yet").length));
    await tick(page, "No genre yet");
    await expect(genre(page)).toHaveText("All genres");
    await expect(header(page)).toHaveText(meta(songs.length));
  });

  test("a playlist keeps its own order, and a sort goes by what is shown", async ({ app, page }) => {
    await app.open();
    await openPlaylist(page, "Late Night");
    const all = playlistSongs("Late Night");
    const two = ENTRIES.filter((n) => of(all, n).length).slice(0, 2);
    const want = of(all, ...two);
    expect(want.length).toBeGreaterThan(2);
    expect(want.length).toBeLessThan(all.length);
    await tick(page, ...two);
    expect(await names(page)).toEqual(namesOf(want));
    await shown(page.getByRole("combobox", { name: "Sort" })).click();
    await page.getByRole("option", { name: "Title Z to A", exact: true }).click();
    const byTitle = [...want].sort((a, b) => b.title.localeCompare(a.title, "en", { sensitivity: "base", numeric: true }));
    expect(await names(page)).toEqual(namesOf(byTitle));
  });

  test("an artist's list and a folder's have their own genres", async ({ app, page }) => {
    await app.open();
    await goTo(page, "Artists");
    await page.locator(".ListRow", { hasText: "Anouk Lirr" }).filter({ visible: true }).click();
    await expect(heading(page)).toHaveText("Anouk Lirr");
    await genre(page).click();
    const artist = songs.filter((t) => t.artist === "Anouk Lirr");
    await expect(list(page).getByRole("option")).toHaveCount(ENTRIES.filter((n) => of(artist, n).length).length);
    await page.keyboard.press("Escape");
    await goTo(page, "Folders");
    await page.locator(".ListRow", { hasText: "Evenings" }).filter({ visible: true }).click();
    await expect(heading(page)).toHaveText("Evenings");
    await genre(page).click();
    const folder = songs.filter((t) => t.playlist === "Evenings");
    await expect(list(page).getByRole("option")).toHaveCount(ENTRIES.filter((n) => of(folder, n).length).length);
  });

  test("with the search field: both filter, the counts go by the search, and the empty list says why", async ({ app, page }) => {
    await openAll(app, page);
    await searchField(page).fill("glass");
    const found = songs.filter((t) => /glass/i.test(`${t.name} ${t.artist}`));
    await genre(page).click();
    const some = ENTRIES.filter((n) => of(found, n).length);
    expect(some.length).toBeGreaterThan(1);
    await expect(list(page).getByRole("option")).toHaveCount(some.length);
    for (const name of some) await expect(option(page, name)).toHaveAccessibleName(entry(found, name));
    const one = some[0];
    await option(page, one).click();
    await page.keyboard.press("Escape");
    await expect(header(page)).toHaveText(`${of(found, one).length} found`);
    expect(await names(page)).toEqual(namesOf(of(found, one)));

    // A genre the searched songs do not have stays ticked and listed, with nothing to show.
    const other = ENTRIES.find((n) => !of(found, n).length);
    await searchField(page).fill("");
    await tick(page, one, other);
    await searchField(page).fill("glass");
    const empty = page.locator(".EmptyState");
    await expect(empty).toContainText("Nothing matches");
    await expect(empty).toContainText('No song in All songs matches "glass" in the chosen genres.');
    await genre(page).click();
    await expect(option(page, other)).toHaveAccessibleName(`${other}, 0 songs`);
    await page.keyboard.press("Escape");
    await empty.getByRole("button", { name: "Clear genres" }).click();
    await expect(genre(page)).toHaveText("All genres");
    await expect(header(page)).toHaveText(`${found.length} found`);
    await expect(heading(page)).toBeFocused();

    // A search nothing matches is the search's own empty list.
    await searchField(page).fill("zzzz");
    await expect(page.locator(".EmptyState")).toContainText('No song in All songs matches "zzzz".');
    await expect(genre(page)).toBeDisabled();
    await expect(genre(page)).toHaveText("All genres");
  });

  test("cleared by leaving the list, kept through Playing and Settings", async ({ app, page }) => {
    await openAll(app, page);
    await tick(page, "Jazz");
    const jazz = of(songs, "Jazz");
    await row(page, jazz[0].title).first().dblclick();
    await openPlayer(page);
    await goTo(page, "Folders");
    await expect(genre(page), "kept under Playing").toHaveText("Jazz");
    await shown(page.getByRole("button", { name: "Settings", exact: true })).first().click();
    await page.locator(".SettingsSheet").getByRole("button", { name: "Close", exact: true }).click();
    await expect(genre(page), "kept under Settings").toHaveText("Jazz");

    await goTo(page, "Playlists");
    await openPlaylist(page, "Favourites");
    await expect(genre(page), "another list").toHaveText("All genres");
    await tick(page, "Electronic");
    await goTo(page, "Folders");
    await page.locator(".ListRow", { hasText: "All songs" }).filter({ visible: true }).click();
    await expect(genre(page), "the first list again").toHaveText("All genres");
    await expect(header(page)).toHaveText(meta(songs.length));
    expect(await page.evaluate(() => [...window.__soundhoodMock.store.keys()].some((k) => /genre/i.test(k)))).toBe(false);
  });

  test("a list without any genre says so, and one genre read later makes it work", async ({ app, page }) => {
    await page.addInitScript(() => {
      for (const t of window.__soundhoodMock.tracks) t.genres = [];
    });
    await openAll(app, page);
    await expect(genre(page)).toBeDisabled();
    await expect(genre(page)).toHaveText("No genres yet");
    // The host reads the files in the background.
    const dir = await page.evaluate(() => window.__soundhoodMock.store.get("library_dir"));
    await page.evaluate(async ([from, lib]) => {
      for (const t of window.__soundhoodMock.tracks) t.genres = from.find((x) => t.path.endsWith(x.end)).genres;
      await window.__soundhoodEmit("core:details", { dir: lib, read: from.length, left: 0 });
    }, [songs.map((t) => ({ end: t.path.slice(fixture.root.length), genres: t.genres })), dir]);
    await expect(genre(page)).toBeEnabled();
    await expect(genre(page)).toHaveText("All genres");
    await tick(page, "Hip-Hop");
    await expect(header(page)).toHaveText(meta(of(songs, "Hip-Hop").length));
  });

  test("genres read in the background: the entries come, the songs and the place in the list stay", async ({ app, page }) => {
    const late = of(songs, "Jazz").map((t) => t.path.slice(fixture.root.length));
    await page.addInitScript((ends) => {
      for (const t of window.__soundhoodMock.tracks) if (ends.some((e) => t.path.endsWith(e))) t.genres = [];
    }, late);
    await openAll(app, page);
    const before = await names(page);
    const scans = () => page.evaluate(() => window.__soundhoodIpc.calls.filter((c) => c === "scan_music_folder").length);
    const scanned = await scans();
    const dir = await page.evaluate(() => window.__soundhoodMock.store.get("library_dir"));
    await page.evaluate(async ([from, lib]) => {
      for (const t of window.__soundhoodMock.tracks) t.genres = from.find((x) => t.path.endsWith(x.end)).genres;
      await window.__soundhoodEmit("core:details", { dir: lib, read: from.length, left: 0 });
    }, [songs.map((t) => ({ end: t.path.slice(fixture.root.length), genres: t.genres })), dir]);
    await expect.poll(() => page.evaluate(() => window.__soundhoodIpc.calls.includes("list_tracks"))).toBe(true);
    await app.settled();
    expect(await names(page)).toEqual(before);
    expect(await scans()).toBe(scanned);
    await genre(page).click();
    await expect(option(page, "Jazz")).toHaveAccessibleName(entry(songs, "Jazz"));
  });

  test("the tool row stays inside the screen at 360 px and at 130 % text, and ticking never moves the songs", async ({ app, page }, info) => {
    const sizes = info.project.name.startsWith("desktop") ? [[1280, 800], [1080, 800], [760, 520]] : [[360, 740], [page.viewportSize().width, page.viewportSize().height]];
    for (const [width, height] of sizes) {
      await page.setViewportSize({ width, height });
      await openAll(app, page);
      for (const scale of [1, 1.3]) {
        await page.evaluate((s) => document.documentElement.style.setProperty("--text-scale", String(s)), scale);
        const at = `${width} px, ${scale * 100} % text`;
        const top = () => page.locator(".VirtualList").filter({ visible: true }).first().evaluate((el) => el.getBoundingClientRect().top);
        const inside = async (what) => {
          const bad = await page.evaluate(() => {
            const main = document.querySelector(".Shell-main");
            const box = main.getBoundingClientRect();
            const out = [...main.querySelectorAll(".Screen-tools button")].filter((el) => {
              const r = el.getBoundingClientRect();
              return r.width > 0 && (r.left < box.left || r.right > box.right + 0.5);
            });
            const controls = [...main.querySelectorAll(".Screen-tools button")].map((el) => el.getBoundingClientRect());
            const over = controls.some((a, i) => controls.some((b, j) => i < j && a.left < b.right - 0.5 && b.left < a.right - 0.5 && a.top < b.bottom - 0.5 && b.top < a.bottom - 0.5));
            return { out: out.map((el) => el.textContent), over, sideways: main.scrollWidth > main.clientWidth || document.documentElement.scrollWidth > innerWidth };
          });
          expect(bad, `${at}, ${what}`).toEqual({ out: [], over: false, sideways: false });
        };
        await inside("no genre ticked");
        const was = await top();
        await tick(page, "Soul & R&B");
        await inside("one genre");
        expect(await top(), `${at}: the list stays where it is`).toBe(was);
        await tick(page, "Hip-Hop");
        await inside("two genres");
        expect(await top(), `${at}: the list stays where it is`).toBe(was);
        await clear(page).click();
      }
    }
  });
});

test.describe("the search field of the list", { tag: ["@desktop", "@phone"] }, () => {
  test("filters as you type, keeps the ticks, and is empty the next time", async ({ app, page }) => {
    await openAll(app, page);
    await genre(page).click();
    const options = list(page).getByRole("option");
    await expect(field(page)).toBeVisible();
    await expect(options).toHaveCount(ENTRIES.length);
    await expect(field(page), "the phone's keyboard does not open by itself").not.toBeFocused();
    const wide = async () => Math.round((await page.locator(".Popover").boundingBox()).width);
    const width = await wide();

    await field(page).click();
    await expect(field(page)).toBeFocused();
    await page.keyboard.type("hip hop");
    await expect(options).toHaveCount(1);
    await expect(options.first()).toHaveAccessibleName(entry(songs, "Hip-Hop"));
    await expect(page.locator(".Popover [role=status]")).toHaveText(`1 of ${ENTRIES.length} match`);
    expect(await wide(), "the list keeps its width").toBe(width);
    await options.first().click();
    await expect(genre(page)).toHaveText("Hip-Hop");
    await expect(field(page), "a tick leaves the focus where it was").toBeFocused();

    await page.locator(".Popover").getByRole("button", { name: "Clear search" }).click();
    await expect(field(page)).toHaveValue("");
    await expect(options).toHaveCount(ENTRIES.length);
    await field(page).fill("zzz");
    await expect(options).toHaveCount(0);
    await expect(page.locator(".Popover")).toContainText("Nothing matches");
    await expect(page.locator(".Popover [role=status]")).toHaveText(`0 of ${ENTRIES.length} match`);
    await page.keyboard.press("Escape");
    await expect(page.locator(".Popover")).toHaveCount(0);
    await expect(genre(page)).toHaveText("Hip-Hop");

    await genre(page).click();
    await expect(field(page)).toHaveValue("");
    await expect(options).toHaveCount(ENTRIES.length);
    await expect(option(page, "Hip-Hop")).toHaveAttribute("aria-selected", "true");
  });

  test("it stays in place while the entries scroll, inside the screen at every size", async ({ app, page }, info) => {
    const sizes = info.project.name.startsWith("desktop") ? [[1280, 800], [760, 520]] : [[360, 740], [360, 420]];
    for (const [width, height] of sizes) {
      await page.setViewportSize({ width, height });
      await openAll(app, page);
      for (const scale of [1, 1.3]) {
        await page.evaluate((s) => document.documentElement.style.setProperty("--text-scale", String(s)), scale);
        await genre(page).click();
        await app.settled();
        const box = () => field(page).boundingBox();
        const before = await box();
        await list(page).evaluate((el) => (el.scrollTop = el.scrollHeight));
        expect(await box()).toEqual(before);
        await expect(option(page, "No genre yet")).toBeInViewport();
        const p = await page.locator(".Popover").boundingBox();
        expect(p.x >= 0 && p.y >= 0 && p.x + p.width <= width && p.y + p.height <= height, `${width} x ${height}, ${scale}`).toBe(true);
        expect(await page.locator(".Popover").evaluate((el) => el.scrollWidth <= el.clientWidth && el.scrollHeight <= el.clientHeight)).toBe(true);
        await page.keyboard.press("Escape");
      }
    }
  });

  test("finds a genre by another name people know it by", async ({ app, page }) => {
    await openAll(app, page);
    await genre(page).click();
    const options = list(page).getByRole("option");
    for (const [text, name] of [["rap", "Hip-Hop"], ["rnb", "Soul & R&B"], ["edm", "House & Techno"], ["hard rock", "Rock"], ["shoegaze", "Indie & Alternative"]]) {
      await field(page).fill(text);
      await expect(options, text).toHaveCount(1);
      await expect(options.first()).toHaveAccessibleName(entry(songs, name));
    }
  });

  test("a ticked genre whose last song loses it keeps its name", async ({ app, page }) => {
    await openAll(app, page);
    await tick(page, "House & Techno");
    await expect(genre(page)).toHaveText("House & Techno");
    await page.evaluate(() => {
      for (const t of window.__soundhoodMock.tracks) t.genres = t.genres.filter((g) => g !== "House & Techno");
    });
    await openSettings(app, page);
    await settingRow(page, "Rescan").getByRole("button", { name: "Rescan" }).click();
    await app.settled();
    await closeSettings(page);
    await expect(genre(page)).toHaveText("House & Techno");
    await genre(page).click();
    await expect(list(page).getByRole("option", { name: "House & Techno, 0 songs" })).toHaveCount(1);
  });

  test("on a low window the field stays where it is while the list gets shorter", async ({ app, page }, info) => {
    const sizes = info.project.name.startsWith("desktop") ? [[760, 400]] : [[640, 360], [360, 440]];
    for (const [width, height] of sizes) {
      await page.setViewportSize({ width, height });
      await openAll(app, page);
      for (const scale of [1, 1.3]) {
        await page.evaluate((s) => document.documentElement.style.setProperty("--text-scale", String(s)), scale);
        await genre(page).click();
        await field(page).click();
        await app.settled();
        const top = async () => Math.round((await field(page).boundingBox()).y);
        const at = `${width} x ${height}, ${scale}`;
        const before = await top();
        for (const text of ["j", "ja", "zzz", "j", ""]) {
          await field(page).fill(text);
          await app.settled();
          expect(await top(), `${at}, "${text}"`).toBe(before);
        }
        await page.keyboard.press("Escape");
      }
    }
  });

  test("large text: no name in the list loses its end", async ({ app, page }, info) => {
    test.skip(!info.project.name.startsWith("phone"), "the narrow screen");
    await page.addInitScript(() => {
      const [one] = window.__soundhoodMock.tracks;
      one.genres = ["Drum & Bass and Dubstep"];
    });
    await openAll(app, page);
    for (const width of [390, 360]) {
      await page.setViewportSize({ width, height: 844 });
      for (const scale of [1, 1.3]) {
        await page.evaluate((s) => document.documentElement.style.setProperty("--text-scale", String(s)), scale);
        await genre(page).click();
        await app.settled();
        const cut = await list(page).locator(".Option-label").evaluateAll((els) => els.filter((el) => el.scrollWidth > el.clientWidth || el.scrollHeight > el.clientHeight + 1).map((el) => el.textContent));
        expect(cut, `${width}, ${scale}`).toEqual([]);
        const p = await page.locator(".Popover").boundingBox();
        expect(p.x >= 8 && p.x + p.width <= width - 8, `${width}, ${scale}`).toBe(true);
        await page.keyboard.press("Escape");
      }
    }
  });

  test("a short list has none, and typing jumps as before", async ({ app, page }) => {
    await app.open();
    await goTo(page, "Artists");
    await page.locator(".ListRow", { hasText: "Anouk Lirr" }).filter({ visible: true }).click();
    await genre(page).click();
    const artist = songs.filter((t) => t.artist === "Anouk Lirr");
    const some = ENTRIES.filter((n) => of(artist, n).length);
    expect(some.length).toBeGreaterThan(1);
    expect(some.length).toBeLessThan(9);
    await expect(field(page)).toHaveCount(0);
    const last = some[some.length - 1];
    await page.keyboard.press(last[0].toLowerCase());
    await expect(list(page).locator(".Option.is-active")).toContainText(last);
    await expect(list(page).getByRole("option")).toHaveCount(some.length);
  });
});

test.describe("what acts on the songs shown", { tag: ["@desktop", "@phone"] }, () => {
  test("Play and Shuffle play the songs shown; the queue names the genre and keeps its songs", async ({ app, page }) => {
    await openAll(app, page);
    await tick(page, "Hip-Hop");
    const want = of(songs, "Hip-Hop");
    await page.getByRole("button", { name: "Play", exact: true }).filter({ visible: true }).first().click();
    await expect(row(page, want[0].title).first()).toHaveClass(/is-playing/);
    const queue = await queued(page);
    await expect(queue).toContainText("Next from All songs (Hip-Hop)");
    const next = queue.getByRole("listbox", { name: /^Next from/ }).locator(".TrackRow");
    await expect(next).toHaveCount(want.length - 1);
    await page.keyboard.press("q");

    // The filter goes, the queue stays until a song is started again.
    await clear(page).click();
    await expect(header(page)).toHaveText(meta(songs.length));
    const again = await queued(page);
    await expect(again).toContainText("Next from All songs (Hip-Hop)");
    await expect(again.getByRole("listbox", { name: /^Next from/ }).locator(".TrackRow")).toHaveCount(want.length - 1);
    await page.keyboard.press("q");

    await tick(page, "Hip-Hop", "Rock");
    await page.getByRole("button", { name: "Shuffle", exact: true }).filter({ visible: true }).first().click();
    const both = of(songs, "Hip-Hop", "Rock");
    const shuffled = await queued(page);
    await expect(shuffled).toContainText("Next from All songs (2 genres)");
    await expect(shuffled.getByRole("listbox", { name: /^Next from/ }).locator(".TrackRow")).toHaveCount(both.length - 1);
    await page.keyboard.press("q");
    await openPlayer(page);
    await expect(shown(page.locator(".FullPlayer"))).toContainText("All songs (2 genres)");
  });

  test("a song of a filtered playlist plays on through the songs shown, and the playlist stays marked", async ({ app, page }) => {
    await app.open();
    await openPlaylist(page, "Late Night");
    const all = playlistSongs("Late Night");
    const two = ENTRIES.filter((n) => of(all, n).length).slice(0, 2);
    const want = of(all, ...two);
    await tick(page, ...two);
    await row(page, want[0].title).first().dblclick();
    await expect(row(page, want[0].title).first()).toHaveClass(/is-playing/);
    await page.keyboard.press("Control+ArrowRight");
    await expect(row(page, want[1].title).first()).toHaveClass(/is-playing/);
    await goTo(page, "Playlists");
    await expect(shown(page.locator(".PlaylistCard", { hasText: "Late Night" })).locator(".Equaliser")).toHaveCount(1);
  });

  test("Select all takes the songs shown, and only those", async ({ app, page }) => {
    await openAll(app, page);
    await tick(page, "Rock", "Soul & R&B");
    const want = of(songs, "Rock", "Soul & R&B");
    await shown(page.getByRole("button", { name: "Select", exact: true })).first().click();
    const bar = page.getByRole("toolbar", { name: "Selection" });
    const all = shown(bar.getByRole("button", { name: "Select all" }));
    if (await all.count()) await all.click();
    else {
      await bar.getByRole("button", { name: "More actions" }).click();
      await page.getByRole("menuitem", { name: "Select all" }).click();
    }
    await expect(bar).toContainText(`${want.length} chosen`);
    expect(await page.locator(".Shell-main .TrackRow[aria-selected=true]").count()).toBe(want.length);
  });
});

test.describe("with the keyboard", { tag: "@desktop" }, () => {
  test("Ctrl+A chooses the songs shown and Ctrl+S saves them as a playlist", async ({ app, page }) => {
    await openAll(app, page);
    await tick(page, "Hip-Hop");
    const want = of(songs, "Hip-Hop");
    await page.keyboard.press("Control+a");
    await expect(page.getByRole("toolbar", { name: "Selection" })).toContainText(`${want.length} chosen`);
    await page.keyboard.press("Control+s");
    const sheet = page.getByRole("dialog", { name: "New playlist" });
    await sheet.getByRole("textbox", { name: "Playlist name" }).fill("Only hip hop");
    await sheet.getByRole("button", { name: "Create and add" }).click();
    await expect(sheet).toHaveCount(0);
    await goTo(page, "Playlists");
    await expect(shown(page.locator(".PlaylistCard", { hasText: "Only hip hop" }))).toContainText(count(want.length));
  });

  test("songs chosen first and then filtered away are never acted on", async ({ app, page }) => {
    await openAll(app, page);
    await page.keyboard.press("Control+a");
    await tick(page, "Rock");
    await expect(page.locator(".Shell-main .TrackRow.is-selected")).toHaveCount(1);
    await page.keyboard.press("Control+s");
    await page.getByRole("dialog", { name: "New playlist" }).getByRole("textbox", { name: "Playlist name" }).fill("Just one");
    await page.getByRole("button", { name: "Create and add" }).click();
    await goTo(page, "Playlists");
    await expect(shown(page.locator(".PlaylistCard", { hasText: "Just one" }))).toContainText("1 song");
  });

  test("Tab reaches it after Select and before Sort; its keys; Clear with Enter gives the focus back", async ({ app, page }) => {
    await openAll(app, page);
    await shown(page.getByRole("button", { name: "Select", exact: true })).first().focus();
    await page.keyboard.press("Tab");
    await expect(genre(page)).toBeFocused();
    await page.keyboard.press("ArrowDown");
    await expect(list(page)).toBeVisible();
    await expect(genre(page), "opening the list leaves the focus on its button").toBeFocused();
    await page.keyboard.press("End");
    await page.keyboard.press("Space");
    // A letter goes into the field, and the first match is the one Enter picks.
    await page.keyboard.press("j");
    await expect(field(page)).toBeFocused();
    await expect(field(page)).toHaveValue("j");
    await page.keyboard.press("Enter");
    await expect(genre(page)).toHaveText("2 chosen");
    await page.keyboard.press("Backspace");
    await expect(list(page).getByRole("option")).toHaveCount(ENTRIES.length);
    await expect(option(page, "Jazz")).toHaveAttribute("aria-selected", "true");
    await expect(option(page, "No genre yet")).toHaveAttribute("aria-selected", "true");
    await page.keyboard.press("Escape");
    await expect(genre(page), "opened and closed with the keyboard").toBeFocused();
    // Esc closes the list and no more: the choice stays, as the sort does.
    await page.keyboard.press("Escape");
    await expect(genre(page)).toHaveText("2 chosen");
    await page.keyboard.press("Tab");
    await expect(clear(page)).toBeFocused();
    await page.keyboard.press("Tab");
    await expect(shown(page.getByRole("combobox", { name: "Sort" }))).toBeFocused();
    await page.keyboard.press("Shift+Tab");
    await page.keyboard.press("Enter");
    await expect(genre(page)).toHaveText("All genres");
    await expect(genre(page), "Clear pressed with Enter").toBeFocused();
    await page.keyboard.press("Tab");
    await expect(shown(page.getByRole("combobox", { name: "Sort" }))).toBeFocused();
  });

  test("the search field: its keys, what a screen reader hears, and where the focus goes", async ({ app, page }) => {
    await openAll(app, page);
    await genre(page).focus();
    // Typed on the closed list: it opens with the letter in the field.
    await page.keyboard.type("o");
    await expect(field(page)).toBeFocused();
    await expect(field(page)).toHaveValue("o");
    const hit = () => list(page).locator(".Option.is-active .Option-label").textContent();
    const said = () => field(page).evaluate((el) => document.getElementById(el.getAttribute("aria-activedescendant"))?.textContent ?? "");
    await page.keyboard.type("u");
    expect(await hit()).toBe("Soul & R&B");
    expect(await said()).toContain("Soul & R&B");
    // Space types, a space alone changes nothing; the arrows move and Enter ticks.
    await page.keyboard.press("Space");
    await expect(field(page)).toHaveValue("ou ");
    await field(page).fill("o");
    const matches = ENTRIES.filter((n) => n.toLowerCase().includes("o"));
    await expect(list(page).getByRole("option")).toHaveCount(matches.length);
    expect(await hit()).toBe(matches[0]);
    await page.keyboard.press("ArrowDown");
    expect(await hit()).toBe(matches[1]);
    expect(await said()).toContain(matches[1]);
    await page.keyboard.press("Enter");
    await page.keyboard.press("Enter");
    await page.keyboard.press("Enter");
    await expect(genre(page)).toHaveText(matches[1]);
    await expect(genre(page)).toHaveAttribute("aria-expanded", "true");
    for (const _ of matches) await page.keyboard.press("ArrowDown");
    expect(await hit()).toBe(matches[matches.length - 1]);
    for (const [name, value] of [["aria-expanded", "true"], ["aria-autocomplete", "list"], ["aria-controls", await list(page).getAttribute("id")]]) {
      await expect(field(page)).toHaveAttribute(name, value);
    }
    // No shortcut acts while typing in it, and Enter without a match ticks nothing.
    await field(page).fill("");
    await page.keyboard.type("1 q x /");
    await expect(field(page)).toHaveValue("1 q x /");
    await page.keyboard.press("Enter");
    await expect(genre(page)).toHaveText(matches[1]);
    await expect(heading(page)).toHaveText("All songs");
    // In the empty field Enter has nothing to take until an arrow came to it.
    await field(page).fill("");
    expect(await field(page).getAttribute("aria-activedescendant")).toBeNull();
    await page.keyboard.press("Enter");
    await expect(genre(page)).toHaveText(matches[1]);
    await page.keyboard.press("ArrowDown");
    expect(await hit()).toBe(ENTRIES[0]);

    await page.keyboard.press("Escape");
    await expect(page.locator(".Popover")).toHaveCount(0);
    await expect(genre(page), "opened and closed with the keyboard").toBeFocused();
    // Tab closes it and goes on from the button.
    await page.keyboard.type("j");
    await page.keyboard.press("Tab");
    await expect(page.locator(".Popover")).toHaveCount(0);
    await expect(clear(page)).toBeFocused();
    await page.keyboard.press("Shift+Tab");
    await expect(genre(page)).toBeFocused();
    await page.keyboard.type("j");
    await page.keyboard.press("Shift+Tab");
    await expect(page.locator(".Popover")).toHaveCount(0);
    await expect(shown(page.getByRole("button", { name: "Select", exact: true })).first()).toBeFocused();
  });

  test("typed on the closed list of a low window: the field stays where it first showed", async ({ app, page }) => {
    await page.setViewportSize({ width: 760, height: 400 });
    await openAll(app, page);
    await genre(page).focus();
    await page.keyboard.press("ArrowDown");
    await app.settled();
    const top = async () => Math.round((await field(page).boundingBox()).y);
    const before = await top();
    await page.keyboard.type("ja");
    await expect(list(page).getByRole("option")).toHaveCount(1);
    await app.settled();
    expect(await top()).toBe(before);
    await page.keyboard.press("Escape");
    await page.keyboard.type("j");
    await app.settled();
    const first = await top();
    await page.keyboard.type("a");
    await app.settled();
    expect(await top()).toBe(first);
  });

  test("Up on the closed list starts at its last entry, also after a search that found nothing", async ({ app, page }) => {
    await openAll(app, page);
    await genre(page).focus();
    await page.keyboard.type("zzz");
    await expect(list(page).getByRole("option")).toHaveCount(0);
    await page.keyboard.press("Escape");
    await page.keyboard.press("ArrowUp");
    await expect(list(page).getByRole("option")).toHaveCount(ENTRIES.length);
    await expect(list(page).locator(".Option.is-active")).toContainText("No genre yet");
  });

  test("a press outside closes the list, and the focus is never on the page", async ({ app, page }) => {
    await openAll(app, page);
    await genre(page).focus();
    await page.keyboard.type("ja");
    await expect(field(page)).toBeFocused();
    await heading(page).click();
    await expect(page.locator(".Popover")).toHaveCount(0);
    expect(await page.evaluate(() => document.activeElement !== document.body)).toBe(true);
    // A pointer opened it: Esc puts the focus where the screen starts, as for every list.
    await genre(page).click();
    await field(page).click();
    await page.keyboard.press("Escape");
    await expect(heading(page)).toBeFocused();
  });

  test("Clear with a click puts the focus on the heading, so Space stays play and pause", async ({ app, page }) => {
    await openAll(app, page);
    await tick(page, "Jazz");
    await clear(page).click();
    await expect(heading(page)).toBeFocused();
    await page.keyboard.press("Space");
    await expect(shown(page.locator(".TrackRow.is-playing"))).toHaveCount(1);
  });

  test("no key acts behind the open list", async ({ app, page }) => {
    await openAll(app, page);
    await genre(page).click();
    for (const key of ["Control+a", "1", "Control+k", "Control+s", "q"]) await page.keyboard.press(key);
    await expect(field(page), "letters go into its field").toHaveValue("1q");
    await expect(heading(page)).toHaveText("All songs");
    await expect(page.locator(".TrackRow.is-selected")).toHaveCount(0);
    await expect(page.getByRole("dialog")).toHaveCount(0);
  });
});

test.describe("on the phone and the tablet", { tag: "@phone" }, () => {
  test("the keyboard's Done puts it away and ticks nothing", async ({ app, page }, info) => {
    test.skip(!info.project.name.startsWith("phone"), "a touch screen");
    await openAll(app, page);
    await genre(page).tap();
    for (const text of ["", "jazz"]) {
      await field(page).tap();
      await field(page).fill(text);
      await page.keyboard.press("Enter");
      await expect(field(page)).not.toBeFocused();
      await expect(genre(page)).toHaveText("All genres");
      await expect(page.locator(".Popover")).toBeVisible();
    }
    await list(page).getByRole("option").first().tap();
    await expect(genre(page)).toHaveText("Jazz");
    await page.keyboard.press("Escape");
    await expect(page.locator(".Popover")).toHaveCount(0);
  });

  test("a keyboard that hides the button of the list leaves the list open in what is left", async ({ app, page }) => {
    for (const [width, height, left] of [[844, 390, 190], [640, 360, 170], [390, 844, 420]]) {
      for (const scale of [1, 1.3]) {
        await page.setViewportSize({ width, height });
        await openAll(app, page);
        await page.evaluate((s) => document.documentElement.style.setProperty("--text-scale", String(s)), scale);
        await genre(page).tap();
        await field(page).tap();
        await app.settled();
        const at = `${width} x ${height} to ${left}, ${scale}`;
        await page.setViewportSize({ width, height: left });
        await page.waitForTimeout(300);
        await expect(field(page), at).toBeFocused();
        await expect(field(page), at).toBeInViewport({ ratio: 1 });
        await field(page).fill("rap");
        await expect(list(page).getByRole("option").first(), at).toBeInViewport({ ratio: 0.9 });
        // Done: the keyboard goes and the window is whole again.
        await page.keyboard.press("Enter");
        await page.waitForTimeout(100);
        await page.setViewportSize({ width, height });
        await page.waitForTimeout(300);
        await expect(page.locator(".Popover"), at).toBeVisible();
        await list(page).getByRole("option").first().tap();
        await expect(genre(page), at).toHaveText("Hip-Hop");
        await page.keyboard.press("Escape");
      }
    }
  });

  test("Back clears it", async ({ app, page }) => {
    await openAll(app, page);
    await tick(page, "Jazz");
    await page.getByRole("button", { name: "Back", exact: true }).click();
    await page.locator(".ListRow", { hasText: "All songs" }).filter({ visible: true }).click();
    await expect(genre(page)).toHaveText("All genres");
    await expect(header(page)).toHaveText(meta(songs.length));
  });
});
