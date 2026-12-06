// ffmpeg on the PC (docs/SCREENS.md, Settings, YouTube, and "When ffmpeg is missing") on the mocked UI: the row that says
// where ffmpeg comes from (on PATH: nothing to get; missing: Get ffmpeg with the size; got by Soundhood: Get again), the
// fetch with its progress, Stop and a failure; a download from a link while ffmpeg is missing, which runs nothing, keeps
// its link in the queue and says why with Get ffmpeg, and goes on once ffmpeg is here; a queue run that meets it; ffmpeg
// on PATH without ffprobe; a PC Soundhood has no build for (no Get ffmpeg; ffmpeg alone downloads as before). Nothing is
// fetched unless Get ffmpeg is pressed. The phone carries its own ffmpeg and has no such row.
import { expect, test } from "./harness.mjs";
import { goTo, openSettings, settingRow, settle } from "./ui.mjs";

const VIDEO = "https://www.youtube.com/watch?v=AbCdEfGhIjK";
const OTHER = "https://www.youtube.com/watch?v=bbbbbbbbbbb";
const NEEDS = "This PC needs ffmpeg first";
const OFFER = "FFmpeg 8.1 (LGPL) from FFmpeg-Builds on GitHub, 82 MB";

const setMock = (page, values) => page.evaluate((v) => Object.assign(window.__soundhoodMock, v), values);
const mockOf = (page, key) => page.evaluate((k) => structuredClone(window.__soundhoodMock[k]), key);
const downloads = (page) => mockOf(page, "downloads");
const fetches = (page) => mockOf(page, "ffmpegFetches");
const queueOf = (page) => page.evaluate(() => window.__soundhoodMock.store.get("share_queue") ?? []);
const calls = (page) => page.evaluate(() => window.__soundhoodIpc.calls.filter((c) => c.startsWith("ffmpeg_")));
const toast = (page, text) => page.locator(".Toast").filter({ hasText: text }).last();
const where = (page) => page.getByRole("dialog", { name: "Where should this go?" });
const sheet = (page) => page.locator(".SettingsSheet");
const notice = (page) => page.locator(".NoticeBar");
const press = (page, name) => notice(page).getByRole("button", { name, exact: true });
const row = (page) => settingRow(page, "ffmpeg");
const help = (page) => row(page).locator(".SettingRow-help");

/** The mock is changed before the app's first script runs; `queue` holds links already waiting. */
async function start(app, page, values = {}, queue = []) {
  await page.addInitScript(
    ([v, links]) => {
      const ffmpeg = window.__soundhoodMock.ffmpeg;
      Object.assign(window.__soundhoodMock, v);
      if (v.ffmpeg) window.__soundhoodMock.ffmpeg = { ...ffmpeg, ...v.ffmpeg };
      if (links.length) window.__soundhoodMock.store.set("share_queue", links.map((url, i) => ({ url, added: links.length - i })));
    },
    [values, queue],
  );
  await app.open();
}
const MISSING = { ffmpeg: { source: "missing" } };

async function paste(page, text) {
  await page.evaluate((t) => {
    const data = new DataTransfer();
    data.setData("text/plain", t);
    document.body.dispatchEvent(new ClipboardEvent("paste", { clipboardData: data, bubbles: true, cancelable: true }));
  }, text);
  await expect(where(page)).toBeVisible();
}

/** Pastes a link and presses Download, into Focus. */
async function download(page, url = VIDEO) {
  await paste(page, url);
  await where(page).getByRole("combobox", { name: "Playlists" }).click();
  await page.getByRole("option", { name: "Focus" }).click();
  await page.keyboard.press("Escape");
  await where(page).getByRole("button", { name: "Download", exact: true }).click();
}

/** Opens Settings and brings the ffmpeg row into view. */
async function ffmpegRow(app, page) {
  await openSettings(app, page);
  await row(page).scrollIntoViewIfNeeded();
  await expect(row(page)).toBeVisible();
}

test.describe("on the PC", { tag: "@desktop" }, () => {
  test("with ffmpeg and ffprobe on PATH the row says so, offers nothing and nothing is fetched", async ({ app, page }) => {
    await start(app, page);
    await ffmpegRow(app, page);
    await expect(help(page)).toHaveText("On this PC: ffmpeg and ffprobe are on PATH. Nothing to get.");
    await expect(row(page).getByRole("button")).toHaveCount(0);
    // A download runs as always.
    await download(page);
    await expect.poll(async () => (await downloads(page)).length).toBe(1);
    await expect(notice(page)).toHaveCount(0);
    // Only asked where ffmpeg is (as the row came); never fetched.
    expect([...new Set(await calls(page))]).toEqual(["ffmpeg_state"]);
    expect(await fetches(page)).toBe(0);
  });

  test("missing: the row offers Get ffmpeg with the size; the fetch shows how far it is, stops, and once got offers Get again", async ({ app, page }) => {
    await start(app, page, { ...MISSING, holdFfmpeg: true });
    // Over Folders, as the settings shots are: blurred covers would read as blue to the blue scan.
    await goTo(page, "Folders");
    await ffmpegRow(app, page);
    await expect(help(page)).toHaveText(`Downloads need it to make song files, and this PC has none. ${OFFER}.`);
    await expect(row(page).getByRole("button")).toHaveText(["Get ffmpeg"]);
    // Nothing went to the network before the press.
    expect(await fetches(page)).toBe(0);
    await settle(app, page);
    await expect(page).toHaveScreenshot(app.shot("ffmpeg-settings"));

    await row(page).getByRole("button", { name: "Get ffmpeg" }).click();
    await expect(help(page)).toHaveText("Getting it: 32 of 82 MB");
    await expect(row(page).getByRole("button")).toHaveText(["Stop"]);
    // A second press cannot start a second fetch: there is no Get ffmpeg while one runs.
    expect(await fetches(page)).toBe(1);
    await row(page).getByRole("button", { name: "Stop" }).click();
    await expect(toast(page, "Stopped. Nothing was installed.")).toBeVisible();
    await expect(help(page)).toContainText(OFFER);
    await expect(row(page).getByRole("button")).toHaveText(["Get ffmpeg"]);

    await row(page).getByRole("button", { name: "Get ffmpeg" }).click();
    await expect(help(page)).toHaveText("Getting it: 32 of 82 MB");
    await page.evaluate(() => window.__soundhoodMock.finishFfmpeg());
    await expect(toast(page, "ffmpeg is ready")).toBeVisible();
    await expect(help(page)).toHaveText("Got by Soundhood: FFmpeg 8.1 (LGPL) from FFmpeg-Builds on GitHub");
    await expect(row(page).getByRole("button")).toHaveText(["Get again"]);
    expect(await fetches(page)).toBe(2);
    // What the host said is in the log, the home folder as ~.
    await sheet(page).getByRole("button", { name: /^View log/ }).click();
    await expect(page.locator(".LogText")).toContainText("verified; installed ~/");
    await page.getByRole("dialog", { name: "Log" }).getByRole("button", { name: "Close", exact: true }).click();

    // Get again fetches the pinned build once more (the repair).
    await setMock(page, { holdFfmpeg: false });
    await row(page).getByRole("button", { name: "Get again" }).click();
    await expect(toast(page, "ffmpeg is ready")).toBeVisible();
    expect(await fetches(page)).toBe(3);
  });

  test("a fetch that fails says why and offers Try again", async ({ app, page }) => {
    await start(app, page, { ...MISSING, ffmpegError: "checksum mismatch for the archive; nothing installed" });
    await ffmpegRow(app, page);
    await row(page).getByRole("button", { name: "Get ffmpeg" }).click();
    await expect(help(page)).toHaveText("Could not get it: checksum mismatch for the archive; nothing installed");
    await expect(row(page).getByRole("button")).toHaveText(["Try again"]);
    await row(page).getByRole("button", { name: "Try again" }).click();
    await expect(help(page)).toHaveText("Got by Soundhood: FFmpeg 8.1 (LGPL) from FFmpeg-Builds on GitHub");
  });

  test("a download while ffmpeg is missing runs nothing, waits in the queue, says why, and goes on once ffmpeg is here", async ({ app, page }) => {
    await start(app, page, { ...MISSING, holdFfmpeg: true });
    await download(page);
    // The host refused it before yt-dlp ran: no failure, no error row, the link in the queue with its folder and playlists.
    await expect(notice(page)).toBeVisible();
    await expect(notice(page).locator(".NoticeBar-title")).toHaveText(NEEDS);
    await expect(notice(page).locator(".NoticeBar-detail")).toHaveText(
      `Downloads need ffmpeg to make song files, and this PC has none. Get ${OFFER}. The link waits in the download queue. It goes on once ffmpeg is here.`,
    );
    await expect(notice(page).getByRole("button")).toHaveText(["Get ffmpeg", "Not now"]);
    await expect(page.locator(".Shell-notice [role='status']")).toContainText(NEEDS);
    await expect(page.locator(".Toast").filter({ hasText: /failed|error/i })).toHaveCount(0);
    expect(await queueOf(page)).toMatchObject([{ url: VIDEO, target: "Downloads", playlists: ["Focus"] }]);
    expect(await downloads(page)).toHaveLength(1);
    expect(await fetches(page)).toBe(0);
    await page.waitForTimeout(450); // past the press guard of the buttons that just came
    await settle(app, page);
    await expect(page).toHaveScreenshot(app.shot("ffmpeg-notice"));

    await press(page, "Get ffmpeg").click();
    await expect(notice(page).locator(".NoticeBar-title")).toHaveText("Getting ffmpeg");
    await expect(notice(page).locator(".NoticeBar-detail")).toHaveText(
      "32 of 82 MB, from FFmpeg-Builds on GitHub. The link waits in the download queue.",
    );
    await expect(notice(page).getByRole("button")).toHaveText(["Stop"]);
    await page.evaluate(() => window.__soundhoodMock.finishFfmpeg());
    await expect(toast(page, "ffmpeg is ready. The download goes on.")).toBeVisible();
    await expect(notice(page)).toHaveCount(0);
    // The same link, into the same folder and playlists, as a queued link.
    await expect.poll(async () => (await downloads(page)).length).toBe(2);
    expect((await downloads(page))[1]).toMatchObject({ url: VIDEO, targetFolder: "Downloads" });
  });

  test("Not now leaves the link in the queue; a fetch that fails says why in the notice", async ({ app, page }) => {
    await start(app, page, { ...MISSING, ffmpegError: "GET https://github.com/: no internet" });
    await download(page);
    await expect(notice(page).locator(".NoticeBar-title")).toHaveText(NEEDS);
    await page.waitForTimeout(450);
    await press(page, "Get ffmpeg").click();
    await expect(notice(page).locator(".NoticeBar-title")).toHaveText("Could not get ffmpeg");
    await expect(notice(page).locator(".NoticeBar-detail")).toHaveText("GET https://github.com/: no internet The link waits in the download queue.");
    await expect(notice(page).getByRole("button")).toHaveText(["Try again", "Close"]);
    await page.waitForTimeout(450);
    await press(page, "Close").click();
    await expect(notice(page)).toHaveCount(0);
    expect(await queueOf(page)).toMatchObject([{ url: VIDEO }]);
    expect(await downloads(page)).toHaveLength(1);
    // Downloading it again meets the notice again; Not now only closes it.
    await download(page, OTHER);
    await expect(notice(page).locator(".NoticeBar-title")).toHaveText(NEEDS);
    await page.waitForTimeout(450);
    await press(page, "Not now").click();
    await expect(notice(page)).toHaveCount(0);
    expect((await queueOf(page)).map((q) => q.url)).toEqual([OTHER, VIDEO]);
  });

  test("a queue run that meets missing ffmpeg stops with every link waiting, and runs again once ffmpeg is here", async ({ app, page }) => {
    await start(app, page, { ...MISSING, holdFfmpeg: true }, [VIDEO, OTHER]);
    await openSettings(app, page);
    await sheet(page).getByRole("button", { name: "Download queue (2)" }).click();
    await expect(notice(page).locator(".NoticeBar-title")).toHaveText(NEEDS);
    expect((await queueOf(page)).map((q) => q.url)).toEqual([VIDEO, OTHER]);
    expect(await downloads(page)).toHaveLength(1);
    // The row in Settings offers the same.
    await row(page).scrollIntoViewIfNeeded();
    await row(page).getByRole("button", { name: "Get ffmpeg" }).click();
    await page.evaluate(() => window.__soundhoodMock.finishFfmpeg());
    await expect(toast(page, "ffmpeg is ready. The download goes on.")).toBeVisible();
    await expect.poll(async () => (await downloads(page)).length).toBe(2);
    expect((await downloads(page))[1]).toMatchObject({ url: VIDEO });
  });

  test("ffmpeg on PATH without ffprobe: the row offers Get ffmpeg, and a download waits for it", async ({ app, page }) => {
    await start(app, page, { ffmpeg: { source: "alone" } });
    await ffmpegRow(app, page);
    await expect(help(page)).toHaveText(`On this PC: ffmpeg is on PATH, but ffprobe, which downloads need too, is not. ${OFFER}.`);
    await expect(row(page).getByRole("button")).toHaveText(["Get ffmpeg"]);
    await download(page);
    await expect(notice(page).locator(".NoticeBar-detail")).toHaveText(
      `Downloads need ffprobe, which comes with ffmpeg, and this PC has ffmpeg alone. Get ${OFFER}. The link waits in the download queue. It goes on once ffmpeg is here.`,
    );
    await expect(notice(page).getByRole("button")).toHaveText(["Get ffmpeg", "Not now"]);
    expect(await fetches(page)).toBe(0);
  });

  test("where Soundhood has no build to get: no Get ffmpeg anywhere, and ffmpeg alone on PATH downloads as before", async ({ app, page }) => {
    await start(app, page, { ffmpeg: { source: "missing", canFetch: false, bytes: 0 } });
    await download(page);
    await expect(notice(page).locator(".NoticeBar-title")).toHaveText(NEEDS);
    await expect(notice(page).locator(".NoticeBar-detail")).toHaveText(
      "Downloads need ffmpeg and ffprobe to make song files. Install them so that they are on PATH. The link waits in the download queue.",
    );
    await expect(notice(page).getByRole("button")).toHaveText(["Close"]);
    expect(await queueOf(page)).toMatchObject([{ url: VIDEO }]);
    await page.waitForTimeout(450);
    await press(page, "Close").click();
    await expect(notice(page)).toHaveCount(0);
    // The log keeps the host's line, which points at no button that is not there.
    await ffmpegRow(app, page);
    await expect(help(page)).toHaveText("Downloads need it to make song files. Install ffmpeg and ffprobe so that they are on PATH.");
    await expect(row(page).getByRole("button")).toHaveCount(0);
    await sheet(page).getByRole("button", { name: /^View log/ }).click();
    await expect(page.locator(".LogText")).toContainText("ffmpeg is needed first: install ffmpeg and ffprobe so that they are on PATH.");
    await expect(page.locator(".LogText")).not.toContainText("Get ffmpeg");
    await page.getByRole("dialog", { name: "Log" }).getByRole("button", { name: "Close", exact: true }).click();

    // ffmpeg alone on PATH: the download goes, as it did before Soundhood looked for ffprobe.
    await page.evaluate(() => Object.assign(window.__soundhoodMock.ffmpeg, { source: "alone" }));
    await download(page, OTHER);
    await expect.poll(async () => (await downloads(page)).length).toBe(2);
    await page.waitForTimeout(300);
    await expect(notice(page)).toHaveCount(0);
    expect((await queueOf(page)).map((q) => q.url)).toEqual([VIDEO]);
    expect(await fetches(page)).toBe(0);
  });
});

test.describe("on the phone", { tag: "@phone" }, () => {
  test("the phone carries its own ffmpeg: no row, never asked", async ({ app, page }) => {
    await start(app, page);
    await openSettings(app, page);
    await app.settled("plugin:soundhood-ytdl|ytdlp_version");
    await expect(settingRow(page, "Download helper")).toBeVisible();
    await expect(row(page)).toHaveCount(0);
    expect(await fetches(page)).toBe(0);
  });
});
