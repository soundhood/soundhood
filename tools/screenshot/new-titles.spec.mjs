// The titles of downloads on the mocked UI: a title that is a video's is put right before its song is listed, filed or
// looked up, on the PC and the phone, for one link, a queue, a playlist link (also one that ended with an error) and a
// shared link. The raw title is never on screen: not in a list read while the download runs, not in Playing, not in a
// message. Trouble with it fails nothing, the log has one line per song, Undo has it. Where only the artist is not
// certain (a channel that is not the band) nothing is changed and the app says so, with Check: at once, or after the
// lookup that did not settle it; what the lookup settles is one message with Undo. The rules and the writes are the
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
 * arrive() puts them there, with the raw title; download_titles makes it `title` (and `artist`), or only says so for an
 * `unsure` one.
 */
async function bring(page, songs) {
  await page.addInitScript((list) => {
    const m = window.__soundhoodMock;
    m.coming = list.map(({ title, raw, artist = "Salt Harbour", was = artist, unsure = false }) => {
      const rel = `Downloads/${raw}.m4a`;
      (unsure ? m.unsureTitles : m.newTitles)[rel] = { title, artist };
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

/** Songs of a channel that is not the band: what the title says is not certain. */
const REED = { title: "Reed", raw: "Salt Harbour - Reed", was: "Some Uploads", unsure: true };
const TIDE = { title: "Tide", raw: "Nell Ode - Tide", artist: "Nell Ode", was: "Some Uploads", unsure: true };
const REED_SAID = 'The artist of "Salt Harbour - Reed" may be wrong: Some Uploads';
const ASKED = { online_lookups: true, enrich_new_downloads: true };
/** Longer than a new song's file is left alone for, and shorter than the message after it stays. */
const SETTLED = 12_000;

const storeHas = (page, values) =>
  page.addInitScript((more) => {
    for (const [k, v] of Object.entries(more)) window.__soundhoodMock.store.set(k, v);
  }, values);
const enrichMock = (page, fn, arg) => page.evaluate(fn, arg);
const editor = (page) => page.getByRole("dialog", { name: "Edit tags" });
const fields = (page) => Promise.all(["Title", "Artist"].map((name) => editor(page).getByRole("textbox", { name, exact: true }).inputValue()));
const namesOf = (page, raw) =>
  page.evaluate((r) => {
    const t = window.__soundhoodMock.tracks.find((x) => x.name === `${r}.m4a`);
    return [t.title, t.artist];
  }, raw);
const said = (page) => page.locator(".Toast").filter({ hasText: /may be wrong|wrong artist/ });

/** What the lookup of new downloads finds for the song: its names when `names`, and a year and an album. */
async function lookupFinds(page, song, { names = true } = {}) {
  await page.addInitScript(
    ([s, named]) => {
      const why = "One recording.";
      window.__soundhoodMock.enrich.newFinds[`Downloads/${s.raw}.m4a`] = {
        path: `Downloads/${s.raw}.m4a`,
        title: s.raw,
        artist: s.was,
        names: named ? { title: s.title, artist: s.artist ?? "Salt Harbour", sure: true, why: "MusicBrainz has it by that artist." } : null,
        year: { year: 1998, was: "missing", had: "", sure: true, why },
        album: { album: "Sea Glass", sure: true, why },
        genre: null,
        lyrics: null,
      };
    },
    [song, names],
  );
}

/** One link, downloaded with these songs. */
async function download(app, page, songs, link = VIDEO) {
  const before = await ipcCount(page, "downloads");
  await paste(page, link);
  await startDownload(page);
  await expect.poll(() => ipcCount(page, "downloads")).toBe(before + 1);
  await arrive(page, songs.length);
  await emit(page, "ytdlp:files", pathsOf(app, songs));
  await emit(page, "ytdlp:done", 0);
}

test.describe("a channel that is not the artist, desktop layout", { tag: "@desktop" }, () => {
  test("no lookups: said at once, beside what the download says; Check fills the tag editor, Cancel leaves the song, Save writes", async ({ app, page }) => {
    await bring(page, [REED]);
    await app.open();
    await openDownloads(page);
    await download(app, page, [REED]);
    await expect(toast(page, "Downloaded 1 file")).toBeVisible();
    await expect(toast(page, REED_SAID)).toBeVisible();
    expect(await namesOf(page, REED.raw)).toEqual([REED.raw, "Some Uploads"]);
    expect(await enrichMock(page, () => window.__soundhoodMock.enrich.news)).toEqual([]);
    await toast(page, REED_SAID).getByRole("button", { name: "Check" }).click();
    expect(await fields(page)).toEqual(["Reed", "Salt Harbour"]);
    await expect(editor(page)).toContainText(`These are suggestions, read from the video's title. The song has "Salt Harbour - Reed" by Some Uploads now.`);
    await editor(page).getByRole("button", { name: "Cancel" }).click();
    expect(await namesOf(page, REED.raw)).toEqual([REED.raw, "Some Uploads"]);
    // The tag editor of the song's own menu has what the song has, and says nothing of suggestions.
    await row(page, REED.raw).click({ button: "right" });
    await page.getByRole("menuitem", { name: "Edit tags" }).click();
    expect(await fields(page)).toEqual([REED.raw, "Some Uploads"]);
    await expect(editor(page)).not.toContainText("suggestions");
    await editor(page).getByRole("button", { name: "Cancel" }).click();

    // The same link again: the song has its raw names, so it is said again.
    await page.evaluate(() => (window.__soundhoodMock.arrive = () => {}));
    await download(app, page, [REED]);
    await toast(page, REED_SAID).getByRole("button", { name: "Check" }).click();
    await editor(page).getByRole("button", { name: "Save" }).click();
    await expect(page.getByRole("heading", { name: /^Saved the tags of/ })).toBeVisible();
    expect(await namesOf(page, REED.raw)).toEqual(["Reed", "Salt Harbour"]);
    await page.getByRole("button", { name: "Done" }).last().click();
    await expect(page.locator(".TrackRow-title", { hasText: /^Reed$/ }).filter({ visible: true })).toBeVisible();
    await openSettings(app, page);
    await sheet(page).getByRole("button", { name: /^View log/ }).click();
    await expect(page.getByText("[titles] To check: Salt Harbour - Reed by Some Uploads, perhaps Reed by Salt Harbour.", { exact: false })).toHaveCount(2);
  });

  test("put right by the lookup: one message says all of it, with Undo; the list and the log have it", async ({ app, page }) => {
    await page.clock.install();
    await bring(page, [REED]);
    await storeHas(page, ASKED);
    await lookupFinds(page, REED);
    await app.open();
    await openDownloads(page);
    await download(app, page, [REED]);
    await expect(toast(page, "Downloaded 1 file")).toBeVisible();
    await expect.poll(() => enrichMock(page, () => window.__soundhoodMock.enrich.news.length)).toBe(1);
    await page.clock.runFor(SETTLED);
    const t = toast(page, 'Corrected to "Reed" by Salt Harbour, added year 1998, album Sea Glass');
    await expect(t).toBeVisible();
    await expect(page.locator(".Toast")).toHaveCount(1);
    const applies = await enrichMock(page, () => window.__soundhoodMock.enrich.applies);
    expect(applies.map((a) => a.picks)).toEqual([[{ path: `Downloads/${REED.raw}.m4a`, names: true, year: true, album: true, genre: false, lyrics: false }]]);
    const reed = page.locator(".TrackRow").filter({ has: page.locator(".TrackRow-title", { hasText: /^Reed$/ }) }).filter({ visible: true });
    await expect(reed).toContainText("Salt Harbour");
    await page.clock.runFor(500);
    await t.getByRole("button", { name: "Undo" }).click();
    await expect(toast(page, /^Undone: Enriched/)).toBeVisible();
    expect(await namesOf(page, REED.raw)).toEqual([REED.raw, "Some Uploads"]);
    await expect(row(page, REED.raw)).toBeVisible();
    await openSettings(app, page);
    await sheet(page).getByRole("button", { name: /^View log/ }).click();
    await expect(page.getByText("[titles] Title: Salt Harbour - Reed is now Reed. Artist: Some Uploads is now Salt Harbour", { exact: false }).last()).toBeVisible();
  });

  test("not settled by the lookup: said after it, and the Undo of what was added stays usable", async ({ app, page }) => {
    await page.clock.install();
    await bring(page, [REED]);
    await storeHas(page, ASKED);
    await lookupFinds(page, REED, { names: false });
    await page.addInitScript(() => (window.__soundhoodMock.delay.enrich_new = 10_000));
    await app.open();
    await download(app, page, [REED]);
    await expect(toast(page, "Downloaded 1 file")).toBeVisible();
    await page.clock.runFor(5000);
    await expect(said(page), "not before the lookup has answered").toHaveCount(0);
    await page.clock.runFor(5100);
    await expect(toast(page, REED_SAID)).toBeVisible();
    await page.clock.runFor(1500);
    await expect(page.locator(".Toast")).toHaveCount(2);
    await page.clock.runFor(500);
    await toast(page, "Added to Salt Harbour - Reed: year 1998, album Sea Glass").getByRole("button", { name: "Undo" }).click();
    await page.clock.runFor(500);
    await toast(page, REED_SAID).getByRole("button", { name: "Check" }).click();
    expect(await fields(page)).toEqual(["Reed", "Salt Harbour"]);
  });

  test("a lookup that fails, and one that is switched off while it runs: said all the same", async ({ app, page }) => {
    await bring(page, [REED]);
    await storeHas(page, ASKED);
    await lookupFinds(page, REED);
    await app.open();
    await page.evaluate(() => (window.__soundhoodMock.enrich.newError = "internal error: it broke"));
    await download(app, page, [REED]);
    await expect(toast(page, REED_SAID)).toBeVisible();
    await expect(said(page)).toHaveCount(0);

    await page.evaluate(() => {
      window.__soundhoodMock.arrive = () => {};
      window.__soundhoodMock.delay.enrich_new = 2000;
    });
    await download(app, page, [REED]);
    await openSettings(app, page);
    await sheet(page).getByRole("switch", { name: "Clean up and enrich new downloads" }).click();
    await expect(toast(page, REED_SAID)).toBeVisible();
    await app.settled();
    expect(await enrichMock(page, () => window.__soundhoodMock.enrich.applies)).toEqual([]);
  });

  test("found, but the file cannot be changed: said", async ({ app, page }) => {
    await page.clock.install();
    await bring(page, [REED]);
    await storeHas(page, ASKED);
    await lookupFinds(page, REED);
    await page.addInitScript((raw) => (window.__soundhoodMock.enrich.skipped = { [`Downloads/${raw}.m4a`]: "read-only file" }), REED.raw);
    await app.open();
    await download(app, page, [REED]);
    await expect.poll(() => enrichMock(page, () => window.__soundhoodMock.enrich.news.length)).toBe(1);
    await expect(said(page)).toHaveCount(0);
    await page.clock.runFor(SETTLED);
    await expect(toast(page, REED_SAID)).toBeVisible();
  });

  test("the channel is the artist after all: nothing is said", async ({ app, page }) => {
    await page.clock.install();
    await bring(page, [REED]);
    await storeHas(page, ASKED);
    await page.addInitScript((raw) => window.__soundhoodMock.enrich.namesRight.push(`Downloads/${raw}.m4a`), REED.raw);
    await app.open();
    await watch(page, "may be wrong");
    await download(app, page, [REED]);
    await expect.poll(() => enrichMock(page, () => window.__soundhoodMock.enrich.news.length)).toBe(1);
    await app.settled();
    await page.clock.runFor(SETTLED);
    expect(await seen(page)).toBe("");
    expect(await namesOf(page, REED.raw)).toEqual([REED.raw, "Some Uploads"]);
  });

  test("the user gave the song another artist before the lookup was over: nothing is said", async ({ app, page }) => {
    await page.clock.install();
    await bring(page, [REED]);
    await storeHas(page, ASKED);
    await page.addInitScript(() => (window.__soundhoodMock.delay.enrich_new = 10_000));
    await app.open();
    await openDownloads(page);
    await watch(page, "may be wrong");
    await download(app, page, [REED]);
    await expect(toast(page, "Downloaded 1 file")).toBeVisible();
    await row(page, REED.raw).click({ button: "right" });
    await page.getByRole("menuitem", { name: /^Edit tags/ }).click();
    await editor(page).getByRole("textbox", { name: "Artist", exact: true }).fill("Juna Vale");
    await editor(page).getByRole("button", { name: "Save" }).click();
    await page.clock.runFor(500);
    await expect(editor(page)).toHaveCount(0);
    await expect.poll(() => namesOf(page, REED.raw)).toEqual([REED.raw, "Juna Vale"]);
    await page.clock.runFor(SETTLED);
    await page.clock.runFor(SETTLED);
    expect(await seen(page)).toBe("");
  });

  test("a file another program holds: its song is said once, not again with each later try", async ({ app, page }) => {
    // The video's words go for certain, once the file can be written; whose song it is stays open.
    const held = { ...REED, raw: "Salt Harbour - Reed (Official Video)" };
    await bring(page, [held]);
    await page.addInitScript((raw) => {
      const m = window.__soundhoodMock;
      m.heldTitles = 1;
      m.newTitles[`Downloads/${raw}.m4a`] = { title: "Salt Harbour - Reed" };
    }, held.raw);
    await app.open();
    await download(app, page, [held]);
    await expect(said(page)).toHaveCount(1);
    await expect.poll(() => ipcCount(page, "titleCalls"), { timeout: 12_000 }).toBe(2);
    await expect.poll(() => namesOf(page, held.raw)).toEqual(["Salt Harbour - Reed", "Some Uploads"]);
    await page.waitForTimeout(1500);
    await openSettings(app, page);
    await sheet(page).getByRole("button", { name: /^View log/ }).click();
    await expect(page.getByText("[titles] To check:", { exact: false })).toHaveCount(1);
  });

  test("several songs: one message, and Check opens the clean-up, which lists them under Please check", async ({ app, page }) => {
    const songs = [REED, TIDE, GLASS];
    await bring(page, songs);
    await app.open();
    await page.evaluate(
      (list) => {
        const { clean } = window.__soundhoodMock;
        clean.files = [];
        clean.titles = list.map((s) => ({
          path: `Downloads/${s.raw}.m4a`,
          old_title: s.raw,
          old_artist: s.was,
          title: s.title,
          artist: s.artist ?? "Salt Harbour",
          certain: false,
          reason: "The title names another artist.",
        }));
      },
      [REED, TIDE],
    );
    await download(app, page, songs, PLAYLIST);
    const t = toast(page, "2 new songs may have the wrong artist");
    await expect(t).toBeVisible();
    await t.getByRole("button", { name: "Check" }).click();
    const clean = page.locator(".CleanSheet");
    await expect(clean.getByRole("heading", { name: "Please check" })).toBeVisible();
    await expect(clean.locator(".TickGroup .TickRow")).toHaveCount(2);
    for (const box of await clean.locator(".TickGroup").getByRole("checkbox").all()) await expect(box).not.toBeChecked();
    // What is ticked by hand stays when a later download's Check looks at the files again.
    await clean.locator(".TickGroup").getByRole("checkbox").first().click();
    await page.keyboard.press("Escape");
    await expect(clean).toHaveCount(0);
    await expect(sheet(page)).toBeVisible();
    await page.keyboard.press("Escape");
    await page.evaluate(() => (window.__soundhoodMock.arrive = () => {}));
    await download(app, page, songs, PLAYLIST);
    await toast(page, "2 new songs may have the wrong artist").getByRole("button", { name: "Check" }).click();
    await expect(clean.getByRole("heading", { name: "Please check" })).toBeVisible();
    const boxes = clean.locator(".TickGroup").getByRole("checkbox");
    await expect(boxes.first()).toBeChecked();
    await expect(boxes.last()).not.toBeChecked();
  });

  test("a queue: nothing between its links, one message for all of them at its end", async ({ app, page }) => {
    await bring(page, [REED, TIDE]);
    await page.addInitScript(() => {
      window.__soundhoodMock.store.set("share_queue", [
        { url: "https://www.youtube.com/watch?v=aaaaaaaaaaa", added: 2 },
        { url: "https://www.youtube.com/watch?v=bbbbbbbbbbb", added: 1 },
      ]);
    });
    await app.open();
    await openSettings(app, page);
    await sheet(page).getByRole("button", { name: "Download queue (2)" }).click();
    for (const [i, song] of [REED, TIDE].entries()) {
      await expect.poll(() => ipcCount(page, "downloads")).toBe(i + 1);
      await expect(said(page)).toHaveCount(0);
      await arrive(page, 1);
      await emit(page, "ytdlp:files", pathsOf(app, [song]));
      await emit(page, "ytdlp:done", 0);
    }
    await expect(toast(page, "Queue done")).toBeVisible();
    await expect(toast(page, "Downloaded 1 file")).toBeVisible();
    await expect(said(page)).toHaveText([/^2 new songs may have the wrong artist/]);
  });
});

test.describe("a channel that is not the artist, phone layout", { tag: "@phone" }, () => {
  test("a shared link: said after it, and Check fills the tag editor", async ({ app, page }) => {
    await bring(page, [REED]);
    await page.addInitScript((files) => (window.__soundhoodMock.phoneDownload = { exitCode: 0, files, log: "" }), pathsOf(app, [REED]));
    await page.addInitScript(() => (window.__soundhoodMock.holdPhoneDownload = true));
    await app.open();
    expect(await page.evaluate(() => window.__soundhoodShare("https://youtu.be/AbCdEfGhIjK"))).toBe(true);
    await startDownload(page);
    await expect.poll(() => ipcCount(page, "downloads")).toBe(1);
    await arrive(page);
    await page.evaluate(() => window.__soundhoodMock.finishPhoneDownload());
    await toast(page, REED_SAID).getByRole("button", { name: "Check" }).tap();
    expect(await fields(page)).toEqual(["Reed", "Salt Harbour"]);
    // Nothing of the sheet is cut off, and its buttons are in reach.
    const box = await editor(page).locator(".Sheet-body").evaluate((el) => el.scrollWidth - el.clientWidth);
    expect(box).toBe(0);
    await editor(page).getByRole("button", { name: "Save" }).tap();
    await expect(page.getByRole("heading", { name: /^Saved the tags of/ })).toBeVisible();
    expect(await namesOf(page, REED.raw)).toEqual(["Reed", "Salt Harbour"]);
  });
});
