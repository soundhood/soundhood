// Songs by date on the mocked UI (no screenshots): the four date orders of the Sort list, what a row
// shows of the date, the order remembered, and the dates the host reads in the background
// (core:details, then list_tracks), which arrive without a jump and keep the selection.
import { expect, test } from "./harness.mjs";
import { loadFixture, scanResult } from "./fixture.mjs";
import { goTo, openPlaylist, row } from "./ui.mjs";

const fixture = loadFixture();
const songs = scanResult(fixture, fixture.root);

// The harness runs in UTC. The expected orders are worked out here on their own, from the fixture.
const yearAdded = (t) => new Date(t.added_at * 1000).getUTCFullYear();
const released = (t) => t.year ?? yearAdded(t);
const byTitle = new Intl.Collator("en-US", { sensitivity: "base", numeric: true });
const titleOf = (t) => t.title || t.name.replace(/\.[^.]+$/, "");
const ties = (a, b) => byTitle.compare(titleOf(a), titleOf(b));
const ORDERS = {
  "Newest added": (a, b) => b.added_at - a.added_at || ties(a, b),
  "Oldest added": (a, b) => a.added_at - b.added_at || ties(a, b),
  "Newest release": (a, b) => released(b) - released(a) || b.added_at - a.added_at || ties(a, b),
  "Oldest release": (a, b) => released(a) - released(b) || a.added_at - b.added_at || ties(a, b),
};
const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const day = (t) => {
  const d = new Date(t.added_at * 1000);
  return `${d.getUTCDate()} ${MONTHS[d.getUTCMonth()]} ${d.getUTCFullYear()}`;
};
const releaseNote = (t) => (t.year ? String(t.year) : `Added ${yearAdded(t)}`);
const noteOf = (order) => (order.endsWith("added") ? day : releaseNote);

const sort = (page) => page.getByRole("combobox", { name: "Sort" }).filter({ visible: true });
async function pick(page, order) {
  await sort(page).click();
  await page.getByRole("option", { name: order, exact: true }).click();
  await expect(sort(page)).toHaveText(order);
}
/** The rows drawn, top to bottom: the place in the list, the file name and the note on screen. */
const rows = (page) =>
  page.locator(".TrackRow").filter({ visible: true }).evaluateAll((els) =>
    els
      .map((el) => ({
        y: el.getBoundingClientRect().top,
        h: el.getBoundingClientRect().height,
        index: Number(el.dataset.index),
        name: el.dataset.path.split("/").pop(),
        note: [...el.querySelectorAll(".TrackRow-note, .TrackRow-folder")].filter((n) => n.offsetParent).map((n) => n.textContent).join("|"),
      }))
      .sort((a, b) => a.y - b.y),
  );
const openAll = async (app, page) => {
  await app.open();
  await goTo(page, "Folders");
  await page.locator(".ListRow", { hasText: "All songs" }).filter({ visible: true }).click();
  await expect(page.locator(".ScreenHeader h1")).toHaveText("All songs");
};
/** How far the list's scroller is scrolled. */
const scrolled = (page, to) =>
  page.locator(".VirtualList").filter({ visible: true }).first().evaluate((el, top) => {
    let s = el.parentElement;
    while (s && !(s.scrollHeight > s.clientHeight + 1 && /auto|scroll/.test(getComputedStyle(s).overflowY))) s = s.parentElement;
    if (top !== undefined) s.scrollTop = top;
    return s.scrollTop;
  }, to);
/** The host read dates in the background: the mock's songs get theirs, and it says so. */
const datesRead = (page, dates, left = 0) =>
  page.evaluate(async ([list, dir, left]) => {
    for (const t of window.__soundhoodMock.tracks) {
      const d = list.find((x) => x.name === t.name && t.path.endsWith(x.end));
      if (d) Object.assign(t, { year: d.year });
    }
    await window.__soundhoodEmit("core:details", { dir, read: list.length, left });
  }, [dates, page.dir, left]);

test.describe("songs by date", { tag: ["@desktop", "@phone"] }, () => {
  for (const order of Object.keys(ORDERS)) {
    test(`${order}: the order, and the date it goes by in the rows`, async ({ app, page }) => {
      await openAll(app, page);
      const folderShown = (await rows(page))[0].note;
      await pick(page, order);
      const want = [...songs].sort(ORDERS[order]);
      await expect.poll(async () => (await rows(page))[0].name).toBe(want[0].name);
      const got = await rows(page);
      expect(got.length).toBeGreaterThan(8);
      expect(got.map((r) => r.name)).toEqual(got.map((r) => want[r.index].name));
      expect(got.map((r) => r.note)).toEqual(got.map((r) => noteOf(order)(want[r.index])));
      await expect.poll(() => page.evaluate(() => window.__soundhoodMock.store.get("sort"))).toBe(order);
      // Back in Natural order the rows show what they did.
      await pick(page, "Natural order");
      await expect.poll(async () => (await rows(page))[0].note).toBe(folderShown);
    });
  }

  test("the saved order is there at the next start, and Natural order is the default", async ({ app, page }) => {
    await openAll(app, page);
    await expect(sort(page)).toHaveText("Natural order");
    await page.addInitScript(() => window.__soundhoodMock.store.set("sort", "Oldest added"));
    await openAll(app, page);
    await expect(sort(page)).toHaveText("Oldest added");
    expect((await rows(page))[0].name).toBe([...songs].sort(ORDERS["Oldest added"])[0].name);
  });

  test("a new order starts at its own first songs, also in a long list", async ({ app, page }) => {
    await openAll(app, page);
    const at = await scrolled(page);
    await pick(page, "Newest release");
    const want = [...songs].sort(ORDERS["Newest release"]);
    await expect.poll(async () => (await rows(page))[0].name).toBe(want[0].name);
    expect(await scrolled(page)).toBe(at);
  });

  test("a playlist sorts by date too", async ({ app, page }) => {
    await app.open();
    await openPlaylist(page, "Late Night");
    await pick(page, "Oldest added");
    const entries = fixture.playlists.find((p) => p.name === "Late Night").entries;
    const want = songs.filter((t) => entries.includes(t.path.slice(fixture.root.length + 1))).sort(ORDERS["Oldest added"]);
    const got = await rows(page);
    expect(got.map((r) => r.name)).toEqual(got.map((r) => want[r.index].name));
  });

  test("Edit tags shows the year and the day the song was added", async ({ app, page }) => {
    await openAll(app, page);
    const t = songs.find((s) => s.title === "Glass Tide");
    await row(page, t.title).getByRole("button", { name: `More for ${t.title}` }).click({ force: true });
    await page.getByRole("menuitem", { name: "Edit tags" }).click();
    await expect(page.locator(".Sheet")).toContainText(`Released ${t.year}, added ${day(t)}`);
  });
});

test.describe("dates read in the background", { tag: ["@desktop", "@phone"] }, () => {
  /** The library as an index seeded without opening the files lists it: no year on any song. */
  const open = async (app, page) => {
    await page.addInitScript(() => {
      for (const t of window.__soundhoodMock.tracks) t.year = null;
    });
    await openAll(app, page);
    page.dir = await page.evaluate(() => window.__soundhoodMock.store.get("library_dir"));
  };
  const dates = songs.map((t) => ({ name: t.name, end: t.path.slice(fixture.root.length), year: t.year }));

  test("they arrive with the selection and the place in the list kept, and no scan", async ({ app, page }) => {
    await open(app, page);
    await page.getByRole("button", { name: "Select", exact: true }).click();
    const first = (await rows(page))[2].name;
    const ticked = page.locator(`.TrackRow[data-path$="/${first}"]`);
    await ticked.click();
    await expect(ticked).toHaveAttribute("aria-selected", "true");
    await scrolled(page, 600);
    await expect.poll(() => scrolled(page)).toBe(600);
    await page.waitForTimeout(100); // the rows of the new place are drawn
    const before = await rows(page);
    const scans = () => page.evaluate(() => window.__soundhoodIpc.calls.filter((c) => c === "scan_music_folder").length);
    const scanned = await scans();

    await datesRead(page, dates);
    await expect.poll(() => page.evaluate(() => window.__soundhoodIpc.calls.includes("list_tracks"))).toBe(true);
    await app.settled();
    expect((await rows(page)).map((r) => [r.name, r.y])).toEqual(before.map((r) => [r.name, r.y]));
    expect(await scrolled(page)).toBe(600);
    expect(await scans()).toBe(scanned);
    await scrolled(page, 0);
    await expect(ticked).toHaveAttribute("aria-selected", "true");
    await expect(page.locator(".Toast")).toHaveCount(0);
  });

  test("a list sorted by release takes its new order; the song at the top of the view stays there", async ({ app, page }) => {
    await open(app, page);
    await pick(page, "Newest release");
    // Without a year on any song it goes by the year they were added.
    await expect.poll(async () => (await rows(page))[0].note).toMatch(/^Added 20\d\d$/);
    await scrolled(page, 700);
    await page.waitForTimeout(100);
    const edge = await page.locator(".VirtualList").filter({ visible: true }).first().evaluate((el) => {
      let s = el.parentElement;
      while (s && !(s.scrollHeight > s.clientHeight + 1 && /auto|scroll/.test(getComputedStyle(s).overflowY))) s = s.parentElement;
      return s.getBoundingClientRect().top;
    });
    const inView = (list) => list.find((r) => r.y + r.h > edge + 1);
    const top = inView(await rows(page));
    await datesRead(page, dates);
    const want = [...songs].sort(ORDERS["Newest release"]).map((t) => t.name);
    await expect.poll(async () => {
      const shown = await rows(page);
      return shown.every((r) => want[r.index] === r.name);
    }).toBe(true);
    const i = want.indexOf(top.name);
    // Not asked of a song that is now in the first or last screenful, where the list ends first.
    if (i > 15 && i < 35) expect(Math.abs((await rows(page)).find((r) => r.name === top.name).y - top.y)).toBeLessThan(2);
  });

  test("a list sorted by release does not move while years still arrive; it takes them at the end", async ({ app, page }) => {
    await open(app, page);
    await pick(page, "Newest release");
    await scrolled(page, 700);
    await page.waitForTimeout(100);
    const before = await rows(page);
    const asked = () => page.evaluate(() => window.__soundhoodIpc.calls.filter((c) => c === "list_tracks").length);
    await datesRead(page, dates.slice(0, 25), 25);
    await datesRead(page, dates.slice(25, 40), 10);
    await app.settled();
    expect((await rows(page)).map((r) => [r.name, r.y, r.note])).toEqual(before.map((r) => [r.name, r.y, r.note]));
    expect(await scrolled(page)).toBe(700);
    expect(await asked()).toBe(0);
    await datesRead(page, dates, 0);
    const want = [...songs].sort(ORDERS["Newest release"]).map((t) => t.name);
    await expect.poll(async () => (await rows(page)).every((r) => want[r.index] === r.name)).toBe(true);
    expect(await asked()).toBe(1);
  });

  test("another order brings the years that were waiting", async ({ app, page }) => {
    await open(app, page);
    await pick(page, "Newest release");
    await datesRead(page, dates, 12);
    await app.settled();
    await expect.poll(async () => (await rows(page))[0].note).toMatch(/^Added 20\d\d$/);
    await pick(page, "Oldest release");
    const want = [...songs].sort(ORDERS["Oldest release"]).map((t) => t.name);
    await expect.poll(async () => (await rows(page)).every((r) => want[r.index] === r.name)).toBe(true);
    // In an order that does not go by years they are taken over as they come.
    await pick(page, "Natural order");
    const asked = () => page.evaluate(() => window.__soundhoodIpc.calls.filter((c) => c === "list_tracks").length);
    const n = await asked();
    await datesRead(page, dates, 12);
    await expect.poll(asked).toBe(n + 1);
  });

  test("a list at its start stays at its start and shows the new first songs", async ({ app, page }) => {
    await open(app, page);
    await pick(page, "Newest release");
    const at = await scrolled(page);
    await datesRead(page, dates);
    await expect.poll(async () => (await rows(page))[0].name).toBe([...songs].sort(ORDERS["Newest release"])[0].name);
    expect(await scrolled(page)).toBe(at);
  });

  test("an event about another library asks for nothing", async ({ app, page }) => {
    await open(app, page);
    await page.evaluate(() => window.__soundhoodEmit("core:details", { dir: "E:/Other", read: 3, left: 0 }));
    await app.settled();
    expect(await page.evaluate(() => window.__soundhoodIpc.calls.includes("list_tracks"))).toBe(false);
  });
});
