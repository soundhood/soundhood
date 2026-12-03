// The titles of downloads on the mocked UI: a title that is a video's is put right before its song is listed, filed or
// looked up, on the PC and the phone, for one link, a queue, a playlist link (also one that ended with an error) and a
// shared link. The raw title is never on screen: not in a list read while the download runs, not in Playing, not in a
// message. Trouble with it fails nothing, the log has one line per song, Undo has it. The rules and the writes are the
// core's own tests (core/src/titles/tests.rs, core/tests/writepath_titles.rs).
import { expect, test } from "./harness.mjs";
import { closeSettings, goTo, openPlaylist, openSettings, playSong, row, searchField, settingRow, status } from "./ui.mjs";

const VIDEO = "https://www.youtube.com/watch?v=AbCdEfGhIjK";
const PLAYLIST = "https://www.youtube.com/playlist?list=PLabcdefghijk";
const emit = (page, event, payload) => page.evaluate(([e, p]) => window.__soundhoodEmit(e, p), [event, payload]);
const ipcCount = (page, field) => page.evaluate((f) => window.__soundhoodMock[f].length, field);
const toast = (page, text) => page.locator(".Toast").filter({ hasText: text }).last();
const where = (page) => page.getByRole("dialog", { name: "Where should this go?" });
const sheet = (page) => page.locator(".SettingsSheet");
const journalLabels = (page) => page.evaluate(() => window.__soundhoodMock.history.map((h) => h.summary.label));

/** Ctrl+V with a link on the clipboard, anywhere. */
async function paste(page, text) {
  await page.evaluate((t) => {
    const data = new DataTransfer();
    data.setData("text/plain", t);
    document.body.dispatchEvent(new ClipboardEvent("paste", { clipboardData: data, bubbles: true, cancelable: true }));
  }, text);
}

/** Picks one playlist in "Where should this go?". */
async function choosePlaylist(page, name) {
  await where(page).getByRole("combobox", { name: "Playlists" }).click();
  await page.getByRole("option", { name }).click();
  await page.keyboard.press("Escape");
}

const startDownload = (page) => where(page).getByRole("button", { name: "Download", exact: true }).click();

/**
 * Songs a download will bring: { title, raw, artist? } each, into Downloads. They are not in the library until
 * arrive() puts them there, with the raw title; download_titles makes it `title` (and `artist`).
 */
async function bring(page, songs) {
  await page.addInitScript((list) => {
    const m = window.__soundhoodMock;
    m.coming = list.map(({ title, raw, artist = "Salt Harbour", was = artist }) => {
      const rel = `Downloads/${raw}.m4a`;
      m.newTitles[rel] = { title, artist };
      return { path: "", name: `${raw}.m4a`, playlist: "Downloads", title: raw, artist: was, duration_secs: 3, added_at: 1767225700, year: null, genres: [], rel };
    });
    m.arrive = (n = m.coming.length) => m.tracks.push(...m.coming.splice(0, n));
  }, songs);
}

const pathsOf = (app, songs) => songs.map((s) => `${app.data.root}/Downloads/${s.raw}.m4a`);
const arrive = (page, n) => page.evaluate((k) => void window.__soundhoodMock.arrive(k), n);
const titleCalls = (page) => page.evaluate(() => window.__soundhoodMock.titleCalls);

/** Notes every text that is ever on screen, from now on, so that a title that only flashes up is seen too. */
async function watch(page, text) {
  await page.evaluate((t) => {
    window.__seen = "";
    const look = () => {
      if (window.__seen) return;
      const at = [...document.querySelectorAll(".Shell *")].find((el) => !el.closest(".LogView, .LogRow") && [...el.childNodes].some((n) => n.nodeType === 3 && n.data.includes(t)));
      if (at) window.__seen = `${at.className}: ${at.textContent}`;
    };
    new MutationObserver(look).observe(document.body, { subtree: true, childList: true, characterData: true });
  }, text);
}
const seen = (page) => page.evaluate(() => window.__seen);

const GLASS = { title: "Glass", raw: "Glass - Salt Harbour" };
const MOSS = { title: "Moss", raw: "Salt Harbour - Moss", was: "SaltHarbourVEVO" };
const FERN = { title: "Fern", raw: "Fern (Official Video)" };

/** The folder's list on screen. */
async function openDownloads(page) {
  await goTo(page, "Folders");
  await page.locator(".ListRow", { hasText: "Downloads" }).filter({ visible: true }).first().click();
}

test.describe("desktop layout (platform windows)", { tag: "@desktop" }, () => {
  test("the title is right before the song is listed and filed, the raw one never shows, the log has one line, and Undo has it", async ({ app, page }) => {
    await bring(page, [GLASS]);
    await app.open();
    await openDownloads(page);
    await watch(page, GLASS.raw);
    await paste(page, VIDEO);
    await choosePlaylist(page, "Focus");
    await startDownload(page);
    await expect.poll(() => ipcCount(page, "downloads")).toBe(1);
    const scans = await ipcCount(page, "scans");
    await arrive(page);
    await emit(page, "ytdlp:files", pathsOf(app, [GLASS]));
    await emit(page, "ytdlp:done", 0);
    await expect(toast(page, "Downloaded 1 and added to 1 playlist")).toBeVisible();
    // Asked once, with exactly its files, before the list was read and the playlist written.
    expect(await titleCalls(page)).toEqual([pathsOf(app, [GLASS])]);
    const calls = await page.evaluate(() => window.__soundhoodIpc.calls);
    const at = calls.lastIndexOf("download_titles");
    expect(calls.indexOf("scan_music_folder", at)).toBeGreaterThan(at);
    expect(calls.indexOf("playlist_add", at)).toBeGreaterThan(at);
    expect(await ipcCount(page, "scans")).toBe(scans + 1);
    expect((await journalLabels(page)).slice(-2)).toEqual(["Corrected the title of Glass", "Added 1 track to Focus"]);
    await expect(row(page, "Glass").locator(".TrackRow-title", { hasText: /^Glass$/ })).toBeVisible();
    await page.keyboard.press("1");
    await openPlaylist(page, "Focus");
    await expect(row(page, "Glass").locator(".TrackRow-title", { hasText: /^Glass$/ })).toBeVisible();
    await searchField(page).fill("salt harbour");
    await expect(page.locator(".TrackRow-title", { hasText: /^Glass$/ }).filter({ visible: true })).toBeVisible();
    expect(await seen(page), "the raw title was on screen").toBe("");
    await openSettings(app, page);
    await sheet(page).getByRole("button", { name: /^View log/ }).click();
    await expect(page.getByText("[titles] Title: Glass - Salt Harbour is now Glass", { exact: false })).toHaveCount(1);
  });

  test("a playlist link: no list read meanwhile shows its songs, then all have their titles", async ({ app, page }) => {
    const songs = [GLASS, MOSS, FERN];
    await bring(page, songs);
    await page.addInitScript(() => (window.__soundhoodMock.pickFolder = window.__SOUNDHOOD_FIXTURE__.root));
    await app.open();
    await openDownloads(page);
    const before = await page.locator(".TrackRow").filter({ visible: true }).count();
    for (const s of songs) expect(s.raw).not.toBe(s.title);
    await watch(page, GLASS.raw);
    await paste(page, PLAYLIST);
    await startDownload(page);
    await expect.poll(() => ipcCount(page, "downloads")).toBe(1);
    expect((await page.evaluate(() => window.__soundhoodMock.downloads[0])).playlist).toBe(true);
    // Two songs are there, the third is on its way. The folder is read again meanwhile.
    await arrive(page, 2);
    const scans = await ipcCount(page, "scans");
    await openSettings(app, page);
    await settingRow(page, "Music folder").getByRole("button", { name: "Change" }).click();
    await expect.poll(() => ipcCount(page, "scans")).toBe(scans + 1);
    await app.settled();
    await closeSettings(page);
    await expect(page.locator(".TrackRow").filter({ visible: true })).toHaveCount(before);
    await arrive(page, 1);
    await emit(page, "ytdlp:files", pathsOf(app, songs));
    await emit(page, "ytdlp:done", 0);
    await expect(toast(page, "Downloaded 3 files")).toBeVisible();
    expect(await titleCalls(page)).toEqual([pathsOf(app, songs)]);
    for (const s of songs) await expect(page.locator(".TrackRow-title", { hasText: new RegExp(`^${s.title}$`) }).filter({ visible: true })).toBeVisible();
    expect(await seen(page), "a raw title was on screen").toBe("");
    expect(await page.evaluate(() => window.__soundhoodMock.tracks.find((t) => t.title === "Moss").artist)).toBe("Salt Harbour");
  });

  test("an undo while it runs lists nothing of it either, and the songs that were there stay", async ({ app, page }) => {
    await bring(page, [GLASS]);
    await app.open();
    await openDownloads(page);
    const rows = page.locator(".TrackRow").filter({ visible: true });
    const before = await rows.count();
    await watch(page, GLASS.raw);
    await paste(page, VIDEO);
    await startDownload(page);
    await expect.poll(() => ipcCount(page, "downloads")).toBe(1);
    await arrive(page);
    // Any change that is undone meanwhile: a song that was there is deleted and put back.
    await rows.first().click({ button: "right" });
    await page.getByRole("menuitem", { name: "Delete" }).click();
    await page.getByRole("dialog").getByRole("button", { name: /^Delete/ }).click();
    await expect(rows).toHaveCount(before - 1);
    const scans = await ipcCount(page, "scans");
    await page.locator(".Sheet").filter({ has: page.locator(".BatchReport") }).getByRole("button", { name: "Undo this batch" }).click();
    await expect.poll(() => ipcCount(page, "scans")).toBe(scans + 1);
    await page.getByRole("button", { name: "Done" }).last().click();
    await expect(rows, "the deleted song is back, the arriving one is not listed").toHaveCount(before);
    await emit(page, "ytdlp:files", pathsOf(app, [GLASS]));
    await emit(page, "ytdlp:done", 0);
    await expect(toast(page, "Downloaded 1 file")).toBeVisible();
    await expect(rows).toHaveCount(before + 1);
    expect(await seen(page), "the raw title was on screen").toBe("");
  });

  test("a playlist link with one video that is gone: the others get their titles, and the failure is said as before", async ({ app, page }) => {
    const songs = [GLASS, MOSS];
    await bring(page, songs);
    await app.open();
    await openDownloads(page);
    await watch(page, GLASS.raw);
    await paste(page, PLAYLIST);
    await choosePlaylist(page, "Focus");
    await startDownload(page);
    await expect.poll(() => ipcCount(page, "downloads")).toBe(1);
    await arrive(page);
    await emit(page, "ytdlp:stderr", "ERROR: [youtube] CCCCCCCCCCC: Video unavailable");
    await emit(page, "ytdlp:files", pathsOf(app, songs));
    await emit(page, "ytdlp:done", 1);
    await expect(toast(page, "Download failed: [youtube] CCCCCCCCCCC: Video unavailable").getByRole("button", { name: "Retry" })).toBeVisible();
    expect(await titleCalls(page)).toEqual([pathsOf(app, songs)]);
    for (const s of songs) await expect(page.locator(".TrackRow-title", { hasText: new RegExp(`^${s.title}$`) }).filter({ visible: true })).toBeVisible();
    expect(await seen(page), "a raw title was on screen").toBe("");
    // Filed into no playlist, as any download that failed.
    expect((await journalLabels(page)).filter((l) => l.startsWith("Added"))).toEqual([]);
  });

  test("a queue of links: each download's own songs, each before it is listed", async ({ app, page }) => {
    const songs = [GLASS, MOSS];
    await bring(page, songs);
    await page.addInitScript(() => {
      window.__soundhoodMock.store.set("share_queue", [
        { url: "https://www.youtube.com/watch?v=aaaaaaaaaaa", added: 2 },
        { url: "https://www.youtube.com/watch?v=bbbbbbbbbbb", added: 1 },
      ]);
    });
    await app.open();
    await openSettings(app, page);
    await sheet(page).getByRole("button", { name: "Download queue (2)" }).click();
    for (const [i, song] of songs.entries()) {
      await expect.poll(() => ipcCount(page, "downloads")).toBe(i + 1);
      await arrive(page, 1);
      await emit(page, "ytdlp:files", pathsOf(app, [song]));
      await emit(page, "ytdlp:done", 0);
    }
    await expect(toast(page, "Queue done")).toBeVisible();
    expect(await titleCalls(page)).toEqual(songs.map((s) => pathsOf(app, [s])));
    await sheet(page).getByRole("button", { name: /^View log/ }).click();
    await expect(page.getByText("[titles] Title: Glass - Salt Harbour is now Glass", { exact: false })).toHaveCount(1);
    await expect(page.getByText("[titles] Title: Salt Harbour - Moss is now Moss. Artist: SaltHarbourVEVO is now Salt Harbour", { exact: false })).toHaveCount(1);
  });

  test("the new song plays under its title, also where Windows shows what plays", async ({ app, page }) => {
    await bring(page, [GLASS]);
    await app.open();
    await openDownloads(page);
    await watch(page, GLASS.raw);
    await paste(page, VIDEO);
    await startDownload(page);
    await expect.poll(() => ipcCount(page, "downloads")).toBe(1);
    await arrive(page);
    await emit(page, "ytdlp:files", pathsOf(app, [GLASS]));
    await emit(page, "ytdlp:done", 0);
    await expect(toast(page, "Downloaded 1 file")).toBeVisible();
    await playSong(app, page, "Salt Harbour");
    await expect(page.locator(".PlayerBar")).toContainText("Glass");
    expect(await page.evaluate(() => [navigator.mediaSession.metadata.title, navigator.mediaSession.metadata.artist])).toEqual(["Glass", "Salt Harbour"]);
    expect(await seen(page), "the raw title was on screen").toBe("");
  });

  test("trouble with the titles never fails the download: the log says it", async ({ app, page }) => {
    await bring(page, [GLASS]);
    await page.addInitScript(() => void (window.__soundhoodMock.newTitlesError = "the journal could not be read"));
    await app.open();
    await paste(page, VIDEO);
    await choosePlaylist(page, "Focus");
    await startDownload(page);
    await expect.poll(() => ipcCount(page, "downloads")).toBe(1);
    await arrive(page);
    await emit(page, "ytdlp:files", pathsOf(app, [GLASS]));
    await emit(page, "ytdlp:done", 0);
    await expect(toast(page, "Downloaded 1 and added to 1 playlist")).toBeVisible();
    expect(await ipcCount(page, "titleCalls")).toBe(1);
    await openSettings(app, page);
    await sheet(page).getByRole("button", { name: /^View log/ }).click();
    await expect(page.getByText("[titles] not checked: the journal could not be read")).toBeVisible();
  });

  test("a long playlist link says what goes on after the download, and then how it ended", async ({ app, page }) => {
    const songs = [GLASS, MOSS];
    await bring(page, songs);
    await page.addInitScript(() => (window.__soundhoodMock.delay.download_titles = 3000));
    await app.open();
    await openDownloads(page);
    await paste(page, PLAYLIST);
    await startDownload(page);
    await expect.poll(() => ipcCount(page, "downloads")).toBe(1);
    await arrive(page);
    await emit(page, "ytdlp:files", pathsOf(app, songs));
    await emit(page, "ytdlp:done", 0);
    await expect(toast(page, "Downloading")).toHaveCount(0);
    await expect(toast(page, "Putting the titles right")).toBeVisible();
    await expect(toast(page, "Downloaded 2 files")).toBeVisible();
    await expect(toast(page, "Putting the titles right")).toHaveCount(0);
  });

  test("one quick song: nothing is said about its title", async ({ app, page }) => {
    await bring(page, [GLASS]);
    await app.open();
    await watch(page, "Putting the titles right");
    await paste(page, VIDEO);
    await startDownload(page);
    await expect.poll(() => ipcCount(page, "downloads")).toBe(1);
    await arrive(page);
    await emit(page, "ytdlp:files", pathsOf(app, [GLASS]));
    await emit(page, "ytdlp:done", 0);
    await expect(toast(page, "Downloaded 1 file")).toBeVisible();
    expect(await seen(page)).toBe("");
  });

  test("a file another program holds gets its title a few seconds later, in the list too", async ({ app, page }) => {
    await bring(page, [GLASS]);
    await page.addInitScript(() => (window.__soundhoodMock.heldTitles = 2));
    await app.open();
    await openDownloads(page);
    await paste(page, VIDEO);
    await startDownload(page);
    await expect.poll(() => ipcCount(page, "downloads")).toBe(1);
    await arrive(page);
    await emit(page, "ytdlp:files", pathsOf(app, [GLASS]));
    await emit(page, "ytdlp:done", 0);
    await expect(toast(page, "Downloaded 1 file")).toBeVisible();
    await expect(page.locator(".TrackRow-title", { hasText: /^Glass$/ }).filter({ visible: true })).toBeVisible({ timeout: 12_000 });
    expect(await titleCalls(page)).toEqual([pathsOf(app, [GLASS]), pathsOf(app, [GLASS]), pathsOf(app, [GLASS])]);
    await page.waitForTimeout(5000);
    expect(await ipcCount(page, "titleCalls"), "done: not asked again").toBe(3);
    await openSettings(app, page);
    await expect(settingRow(page, "Undo last change")).toContainText("Corrected the title of Glass");
  });

  test("a check of the files while a download runs leaves the arriving song out", async ({ app, page }) => {
    await bring(page, [GLASS, MOSS]);
    await app.open();
    await paste(page, PLAYLIST);
    await startDownload(page);
    await expect.poll(() => ipcCount(page, "downloads")).toBe(1);
    await arrive(page, 1);
    await page.evaluate((raw) => {
      const { clean, tracks } = window.__soundhoodMock;
      const old = tracks.find((t) => t.playlist !== "Downloads");
      const song = (t, title) => ({ path: t.rel, old_title: t.title, old_artist: t.artist, title, artist: t.artist, certain: true, reason: "" });
      clean.files = [];
      clean.titles = [song(tracks.find((t) => t.title === raw), "Glass"), song(old, "Another Title")];
    }, GLASS.raw);
    await openSettings(app, page);
    await settingRow(page, "Clean up song files").getByRole("button", { name: "Open" }).click();
    await page.locator(".CleanSheet").getByRole("button", { name: "Check files" }).click();
    await expect(page.locator(".CleanSheet").getByRole("button", { name: /^Titles and artists/ })).toContainText("1 song, 1 ticked.");
    await expect(page.locator(".CleanSheet")).not.toContainText(GLASS.raw);
  });

  test("a download that brought nothing is not asked about", async ({ app, page }) => {
    await app.open();
    await paste(page, VIDEO);
    await startDownload(page);
    await expect.poll(() => ipcCount(page, "downloads")).toBe(1);
    await emit(page, "ytdlp:files", []);
    await emit(page, "ytdlp:done", 1);
    await expect(toast(page, "Download failed")).toBeVisible();
    expect(await titleCalls(page)).toEqual([]);
  });
});

test.describe("phone layout (platform android)", { tag: "@phone" }, () => {
  /** What the phone's yt-dlp will answer. */
  const answers = (page, exitCode, files, log = "") =>
    page.addInitScript(([code, list, text]) => (window.__soundhoodMock.phoneDownload = { exitCode: code, files: list, log: text }), [exitCode, files, log]);

  test("a shared link's song is listed under its title, and the raw one never shows", async ({ app, page }) => {
    await bring(page, [MOSS]);
    await answers(page, 0, pathsOf(app, [MOSS]));
    await page.addInitScript(() => (window.__soundhoodMock.holdPhoneDownload = true));
    await app.open();
    await openDownloads(page);
    await watch(page, MOSS.raw);
    expect(await page.evaluate(() => window.__soundhoodShare("https://youtu.be/AbCdEfGhIjK"))).toBe(true);
    await startDownload(page);
    await expect.poll(() => ipcCount(page, "downloads")).toBe(1);
    await arrive(page);
    await page.evaluate(() => window.__soundhoodMock.finishPhoneDownload());
    await expect(toast(page, "Downloaded 1 file")).toBeVisible();
    expect(await titleCalls(page)).toEqual([pathsOf(app, [MOSS])]);
    const calls = await page.evaluate(() => window.__soundhoodIpc.calls);
    const at = calls.lastIndexOf("download_titles");
    expect(calls.indexOf("scan_music_folder", at)).toBeGreaterThan(at);
    const moss = page.locator(".TrackRow").filter({ has: page.locator(".TrackRow-title", { hasText: /^Moss$/ }) }).filter({ visible: true });
    await expect(moss).toContainText("Salt Harbour");
    expect(await seen(page), "the raw title was on screen").toBe("");
    await openSettings(app, page);
    await sheet(page).getByRole("button", { name: /^View log/ }).click();
    await expect(page.getByText("[titles] Title: Salt Harbour - Moss is now Moss. Artist: SaltHarbourVEVO is now Salt Harbour", { exact: false })).toHaveCount(1);
  });

  test("a playlist link with one video that is gone: the others are listed under their titles", async ({ app, page }) => {
    const songs = [GLASS, MOSS];
    await bring(page, songs);
    await answers(page, 1, pathsOf(app, songs), "ERROR: [youtube] CCCCCCCCCCC: Video unavailable\n");
    await page.addInitScript(() => (window.__soundhoodMock.holdPhoneDownload = true));
    await app.open();
    await openDownloads(page);
    await watch(page, GLASS.raw);
    expect(await page.evaluate((u) => window.__soundhoodShare(u), PLAYLIST)).toBe(true);
    await startDownload(page);
    await expect.poll(() => ipcCount(page, "downloads")).toBe(1);
    await arrive(page);
    await page.evaluate(() => window.__soundhoodMock.finishPhoneDownload());
    // One link, no queue.
    await expect(toast(page, "Download failed: [youtube] CCCCCCCCCCC: Video unavailable")).toBeVisible();
    expect(await titleCalls(page)).toEqual([pathsOf(app, songs)]);
    for (const s of songs) await expect(page.locator(".TrackRow-title", { hasText: new RegExp(`^${s.title}$`) }).filter({ visible: true })).toBeVisible();
    expect(await seen(page), "a raw title was on screen").toBe("");
    await openSettings(app, page);
    await expect(sheet(page).locator(".ErrorRow")).toContainText("Download failed");
    await expect(status(page)).not.toContainText("Glass - Salt Harbour.m4a");
  });

  test("cancelled: the songs that came have their titles, and it is no error", async ({ app, page }) => {
    const songs = [GLASS];
    await bring(page, songs);
    await answers(page, 1, pathsOf(app, songs), "ERROR: cancelled");
    await page.addInitScript(() => (window.__soundhoodMock.holdPhoneDownload = true));
    await app.open();
    await openDownloads(page);
    expect(await page.evaluate((u) => window.__soundhoodShare(u), PLAYLIST)).toBe(true);
    await startDownload(page);
    await expect.poll(() => ipcCount(page, "downloads")).toBe(1);
    await arrive(page);
    await toast(page, "Downloading").getByRole("button", { name: "Cancel" }).tap();
    await page.evaluate(() => window.__soundhoodMock.finishPhoneDownload());
    await expect(toast(page, "Download cancelled")).toBeVisible();
    await expect(page.locator(".TrackRow-title", { hasText: /^Glass$/ }).filter({ visible: true })).toBeVisible();
    await openSettings(app, page);
    await expect(sheet(page).locator(".ErrorRow")).toHaveCount(0);
  });
});
