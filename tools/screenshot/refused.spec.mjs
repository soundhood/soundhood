// A download YouTube turned away (docs/SCREENS.md, "When YouTube refuses a download") on the mocked UI: what the user sees
// with a VPN on, off and unknown; the VPN that goes off; Try now, Stop, three tries; the queue that waits behind it and a
// link added meanwhile; what is not locked and what the next try waits for; Settings and Links waiting; the app closed
// and opened again; a link added again for another folder; a playlist link that was half done; no internet; the keyboard,
// the screen reader and the help. On the phone: a share, a refusal that comes as a rejection or as an answer, the page
// asleep and awake, Cancel, Update. The waiting itself, with a fake clock: app/src/lib/refusedWait.test.ts.
import { expect, test } from "./harness.mjs";
import { closeSettings, goTo, openPlayer, openPlaylist, openSettings, playSong, row, settingRow } from "./ui.mjs";

const VIDEO = "https://www.youtube.com/watch?v=AbCdEfGhIjK";
const [A, B, C] = ["aaaaaaaaaaa", "bbbbbbbbbbb", "ccccccccccc"].map((id) => `https://www.youtube.com/watch?v=${id}`);
const LIST = "https://www.youtube.com/playlist?list=PLabcdefghijklmnopqrstuvwxyz012345";
const LINE = "ERROR: [youtube] AbCdEfGhIjK: Sign in to confirm you\u2019re not a bot. Use --cookies-from-browser or --cookies for the authentication";
const TITLE = "YouTube refused the download";
const VPN_ON = "Your VPN is on, and YouTube often refuses VPN addresses. Turn it off and the download goes on by itself, or wait: next try in 15 minutes.";
const PHONE_VPN_ON = VPN_ON.replace("Your VPN is on", "A VPN or an app like one is on");
const NO_INTERNET = "ERROR: [youtube] AbCdEfGhIjK: Unable to download API page: [Errno 11001] getaddrinfo failed (caused by TransportError('[Errno 11001] getaddrinfo failed'))";
const NO_VPN = "YouTube is refusing this connection for now. Next try in 15 minutes.";

const emit = (page, event, payload) => page.evaluate(([e, p]) => window.__soundhoodEmit(e, p), [event, payload]);
const setMock = (page, values) => page.evaluate((v) => Object.assign(window.__soundhoodMock, v), values);
const downloads = (page) => page.evaluate(() => structuredClone(window.__soundhoodMock.downloads));
const queueOf = (page) => page.evaluate(() => window.__soundhoodMock.store.get("share_queue") ?? []);
const journalLabels = (page) => page.evaluate(() => window.__soundhoodMock.history.map((h) => h.summary.label));
const toast = (page, text) => page.locator(".Toast").filter({ hasText: text }).last();
const where = (page) => page.getByRole("dialog", { name: "Where should this go?" });
const sheet = (page) => page.locator(".SettingsSheet");
const notice = (page) => page.locator(".NoticeBar");
const press = (page, name) => notice(page).getByRole("button", { name, exact: true });
const help = (page) => page.getByRole("dialog", { name: "Why YouTube refuses" });
const spoken = (page) => page.locator('.Shell-notice [role="status"]');

/** Only the clock goes on (the timers run as before): `ms` later by it. */
const later = (page, ms) => page.evaluate((n) => void (window.__shift += n), ms);
const MINUTE = 60_000;

/** The app's clock can be turned; the mock is changed before the app's first script runs. */
async function start(app, page, values = {}, queue = []) {
  await page.addInitScript(
    ([v, links]) => {
      const real = Date.now;
      window.__shift = 0;
      Date.now = () => real() + window.__shift;
      Object.assign(window.__soundhoodMock, v);
      if (links.length) window.__soundhoodMock.store.set("share_queue", links.map((url, i) => ({ url, added: links.length - i })));
    },
    [values, queue],
  );
  await app.open();
}

async function paste(page, text) {
  await page.evaluate((t) => {
    const data = new DataTransfer();
    data.setData("text/plain", t);
    document.body.dispatchEvent(new ClipboardEvent("paste", { clipboardData: data, bubbles: true, cancelable: true }));
  }, text);
  await expect(where(page)).toBeVisible();
}

/** Picks one playlist in "Where should this go?". */
async function intoPlaylist(page, name) {
  await where(page).getByRole("combobox", { name: "Playlists" }).click();
  await page.getByRole("option", { name }).click();
  await page.keyboard.press("Escape");
}

/** The PC's download in flight ends as YouTube's refusal. */
async function refuse(page, line = LINE) {
  await emit(page, "ytdlp:stderr", line);
  await emit(page, "ytdlp:done", 1);
}

/** Puts a link into the queue for a new folder. */
async function queueInto(page, folder, url = VIDEO) {
  await paste(page, url);
  await where(page).getByRole("combobox", { name: "Folder" }).click();
  await page.getByRole("option", { name: "New folder" }).click();
  await where(page).getByRole("textbox", { name: "New folder name" }).fill(folder);
  await where(page).getByRole("button", { name: "Queue", exact: true }).click();
  await expect(toast(page, "Link queued")).toBeVisible();
}

/** Pastes a link, downloads it into Focus and lets YouTube refuse it. */
async function refusedDownload(page) {
  await paste(page, VIDEO);
  await intoPlaylist(page, "Focus");
  await where(page).getByRole("button", { name: "Download", exact: true }).click();
  await expect.poll(async () => (await downloads(page)).length).toBe(1);
  await refuse(page);
  await expect(notice(page)).toBeVisible();
  // Past the press guard of the buttons that just came.
  await page.waitForTimeout(450);
}

const started = (page, n) => expect.poll(async () => (await downloads(page)).length, { timeout: 8000 }).toBe(n);
/** As `started`, after the VPN went off: it must be off for some seconds first. */
const goesOn = (page, n) => expect.poll(async () => (await downloads(page)).length, { timeout: 20_000 }).toBe(n);
/** Nothing starts for a while. */
async function stays(page, n, ms = 2500) {
  await page.waitForTimeout(ms);
  expect((await downloads(page)).length).toBe(n);
}

test.describe("on the PC", { tag: "@desktop" }, () => {
  test("with a VPN on: a message that stays says why and what helps; nothing else failed or is locked; the link is in the queue", async ({ app, page }) => {
    await start(app, page, { vpn: "on" });
    await refusedDownload(page);
    await expect(notice(page).locator(".NoticeBar-title")).toHaveText(TITLE);
    await expect(notice(page).locator(".NoticeBar-detail")).toHaveText(VPN_ON);
    await expect(notice(page).getByRole("button")).toHaveText(["Try now", "Stop", "Why?"]);
    await expect(page.locator(".Toast").filter({ hasText: /failed|stopped/i })).toHaveCount(0);
    // Not lost: in the queue, with its folder and playlists.
    expect(await queueOf(page)).toMatchObject([{ url: VIDEO, target: "Downloads", playlists: ["Focus"] }]);
    // It stays; the minutes count down.
    await page.waitForTimeout(4500);
    await expect(notice(page)).toBeVisible();
    await later(page, 5 * MINUTE);
    await expect(notice(page).locator(".NoticeBar-detail")).toContainText("next try in 10 minutes");
    await stays(page, 1, 500);

    // Nothing is locked while it only waits: an edit and its Undo, Undo last change, the next link.
    await openPlaylist(page, "Late Night");
    await row(page, "Lunar Comets").click();
    await page.keyboard.press("Delete");
    await expect(toast(page, "Removed")).toBeVisible();
    await page.waitForTimeout(450);
    await toast(page, "Removed").getByRole("button", { name: "Undo" }).click();
    await expect(row(page, "Lunar Comets")).toBeVisible();
    await openSettings(app, page);
    await expect(sheet(page).getByRole("button", { name: "Download queue (1)" })).toBeEnabled();
    // The same in Settings, with Copy log; yt-dlp's own words stay in the log.
    const error = sheet(page).locator(".ErrorRow");
    await expect(error).toHaveCount(1);
    await expect(error).toContainText(TITLE);
    await expect(error).toContainText("next try in 10 minutes");
    await expect(error.getByRole("button")).toHaveText(["", "Try now", "Stop", "Why?"]);
    await expect(error.getByRole("button", { name: "Copy log" })).toBeVisible();
    await sheet(page).getByRole("button", { name: /^View log/ }).click();
    await expect(page.locator(".LogText")).toContainText("Sign in to confirm you\u2019re not a bot");
    await expect(page.locator(".LogText")).toContainText("[soundhood] YouTube refused the download (VPN: on); next try by itself in 15 minutes");
  });

  for (const vpn of ["off", "unknown"]) {
    test(`with the VPN ${vpn}: the shorter words, and only the clock goes on`, async ({ app, page }) => {
      await start(app, page, { vpn });
      await refusedDownload(page);
      await expect(notice(page).locator(".NoticeBar-detail")).toHaveText(NO_VPN);
      await stays(page, 1, 7000);
      await later(page, 15 * MINUTE);
      await started(page, 2);
      await expect(notice(page)).toHaveCount(0);
      await expect(toast(page, "Downloading")).toBeVisible();
      await stays(page, 2);
    });
  }

  test("other errors are no refusals: they fail as before, and nobody asks about a VPN", async ({ app, page }) => {
    await start(app, page, { vpn: "on" });
    for (const line of ["ERROR: [youtube] x: Video unavailable", "ERROR: [youtube] x: Unable to download webpage: getaddrinfo failed", "WARNING: [youtube] HTTP Error 429: Too Many Requests"]) {
      const before = (await downloads(page)).length;
      await paste(page, VIDEO);
      await where(page).getByRole("button", { name: "Download", exact: true }).click();
      await started(page, before + 1);
      await refuse(page, line);
      await expect(toast(page, "Download failed").getByRole("button", { name: "Retry" })).toBeVisible();
    }
    await expect(notice(page)).toHaveCount(0);
    expect(await page.evaluate(() => window.__soundhoodMock.vpnLooks)).toBe(0);
  });

  test("the VPN goes off: the download goes on by itself, into its own folder and playlist, and leaves the queue", async ({ app, page }) => {
    await start(app, page, { vpn: "on" });
    await refusedDownload(page);
    await setMock(page, { vpn: "off" });
    // The words say so first.
    await expect(notice(page).locator(".NoticeBar-detail")).toHaveText("The VPN is off. The download goes on in a few seconds.", { timeout: 9000 });
    await goesOn(page, 2);
    const [first, second] = await downloads(page);
    expect(second).toEqual(first);
    await expect(notice(page)).toHaveCount(0);
    // Nobody asks about the VPN while nothing waits.
    const looks = await page.evaluate(() => window.__soundhoodMock.vpnLooks);
    await emit(page, "ytdlp:files", [app.data.tracks[2].path]);
    await emit(page, "ytdlp:done", 0);
    await expect.poll(() => journalLabels(page)).toEqual(["Added 1 track to Focus"]);
    await expect.poll(() => queueOf(page)).toEqual([]);
    await stays(page, 2);
    expect(await page.evaluate(() => window.__soundhoodMock.vpnLooks)).toBe(looks);
  });

  test("the VPN connects again, as when another country is chosen: nothing starts by itself", async ({ app, page }) => {
    await start(app, page, { vpn: "on" });
    await refusedDownload(page);
    await setMock(page, { vpn: "off" });
    await page.waitForTimeout(7000);
    await setMock(page, { vpn: "on" });
    await stays(page, 1, 8000);
    await expect(notice(page).locator(".NoticeBar-detail")).toContainText("Your VPN is on");
  });

  test("Try now: one download, also for a double click; refused again it waits as long as before", async ({ app, page }) => {
    await start(app, page, { vpn: "off" });
    await refusedDownload(page);
    await later(page, 5 * MINUTE);
    await press(page, "Try now").dblclick();
    await started(page, 2);
    await stays(page, 2, 800);
    await expect(page.locator(".Toast").filter({ hasText: /^Downloading/ })).toHaveCount(1);
    await refuse(page);
    await expect(notice(page).locator(".NoticeBar-detail")).toHaveText(NO_VPN);
    // Both tries are in the log.
    await openSettings(app, page);
    await sheet(page).getByRole("button", { name: /^View log/ }).click();
    expect((await page.locator(".LogText").textContent()).split("not a bot").length - 1).toBe(2);
  });

  test("a press as the buttons come presses nothing", async ({ app, page }) => {
    await start(app, page, { vpn: "off" });
    await paste(page, VIDEO);
    await where(page).getByRole("button", { name: "Download", exact: true }).click();
    await started(page, 1);
    await page.evaluate(() => {
      const watch = new MutationObserver(() => {
        const b = [...document.querySelectorAll(".NoticeBar button")].find((x) => x.textContent === "Stop");
        if (!b) return;
        watch.disconnect();
        b.click();
      });
      watch.observe(document.body, { childList: true, subtree: true });
    });
    await refuse(page);
    await expect(notice(page)).toBeVisible();
    await page.waitForTimeout(500);
    await expect(notice(page)).toBeVisible();
  });

  test("Stop: nothing is tried any more; the link is in the queue and its Retry works", async ({ app, page }) => {
    await start(app, page, { vpn: "on" });
    await refusedDownload(page);
    await press(page, "Stop").click();
    await expect(notice(page)).toHaveCount(0);
    await expect(toast(page, "Stopped. The link is in the download queue.").getByRole("button", { name: "Retry" })).toBeVisible();
    expect((await queueOf(page)).map((q) => q.url)).toEqual([VIDEO]);
    await setMock(page, { vpn: "off" });
    await later(page, 180 * MINUTE);
    await stays(page, 1, 7000);
    await openSettings(app, page);
    await sheet(page).locator(".ErrorRow").getByRole("button", { name: "Retry" }).click();
    await started(page, 2);
    expect((await downloads(page))[1].url).toBe(VIDEO);
  });

  test("three tries by itself, then it stops and says so until it is put away; Retry starts over", async ({ app, page }) => {
    await start(app, page, { vpn: "unknown" });
    await refusedDownload(page);
    for (const [i, minutes] of [15, 30, 60].entries()) {
      await expect(notice(page).locator(".NoticeBar-detail")).toContainText(`Next try in ${minutes} minutes`);
      await later(page, minutes * MINUTE);
      await started(page, i + 2);
      await refuse(page);
    }
    await expect(notice(page).locator(".NoticeBar-title")).toHaveText("YouTube still refuses");
    await expect(notice(page).locator(".NoticeBar-detail")).toHaveText("Try again later.");
    await expect(notice(page).getByRole("button")).toHaveText(["Retry", "Close", "Why?"]);
    await later(page, 600 * MINUTE);
    await stays(page, 4);
    await openSettings(app, page);
    await expect(sheet(page).locator(".ErrorRow")).toHaveCount(1);
    await expect(sheet(page).locator(".ErrorRow")).toContainText("YouTube still refuses");
    await closeSettings(page);
    await press(page, "Close").click();
    await expect(notice(page)).toHaveCount(0);
    // Settings keeps it, with Retry.
    await openSettings(app, page);
    await sheet(page).locator(".ErrorRow").getByRole("button", { name: "Retry" }).click();
    await started(page, 5);
    await refuse(page);
    await closeSettings(page);
    await expect(notice(page).locator(".NoticeBar-detail")).toContainText("Next try in 15 minutes");
  });

  test("a queue: the refused link keeps its place, the rest waits behind it and goes on after it", async ({ app, page }) => {
    await start(app, page, { vpn: "off" }, [A, B, C]);
    await openSettings(app, page);
    await sheet(page).getByRole("button", { name: "Download queue (3)" }).click();
    await closeSettings(page);
    await started(page, 1);
    await emit(page, "ytdlp:done", 0);
    await started(page, 2);
    await refuse(page);
    await expect(notice(page)).toBeVisible();
    await stays(page, 2);
    expect((await queueOf(page)).map((q) => q.url)).toEqual([B, C]);
    await later(page, 15 * MINUTE);
    await started(page, 3);
    await expect(toast(page, "Downloading 2 of 3")).toBeVisible();
    expect((await downloads(page))[2].url).toBe(B);
    await emit(page, "ytdlp:done", 0);
    await started(page, 4);
    await expect(toast(page, "Downloading 3 of 3")).toBeVisible();
    expect((await downloads(page))[3].url).toBe(C);
    await emit(page, "ytdlp:done", 0);
    await expect(toast(page, "Queue done")).toBeVisible();
    expect(await queueOf(page)).toEqual([]);
  });

  test("a link added meanwhile: Queue only keeps it; Download tries the waiting one first, then it", async ({ app, page }) => {
    await start(app, page, { vpn: "off" });
    await refusedDownload(page);
    await paste(page, A);
    await where(page).getByRole("button", { name: "Queue", exact: true }).click();
    await expect(toast(page, "Link queued")).toBeVisible();
    await stays(page, 1);
    await expect(notice(page)).toBeVisible();
    await paste(page, B);
    await where(page).getByRole("button", { name: "Download", exact: true }).click();
    await expect(toast(page, "Link queued. The one that waits is tried first.")).toBeVisible();
    await started(page, 2);
    expect((await downloads(page))[1].url).toBe(VIDEO);
    await emit(page, "ytdlp:done", 0);
    await started(page, 3);
    expect((await downloads(page))[2].url).toBe(B);
    await emit(page, "ytdlp:done", 0);
    // A was only queued: it does not start by itself.
    await stays(page, 3);
    expect((await queueOf(page)).map((q) => q.url)).toEqual([A]);
  });

  test("the waiting link added again with another folder keeps its place and takes the new folder", async ({ app, page }) => {
    await start(app, page, { vpn: "off" });
    await refusedDownload(page);
    await paste(page, VIDEO);
    await where(page).getByRole("combobox", { name: "Folder" }).click();
    await page.getByRole("option", { name: "New folder" }).click();
    await where(page).getByRole("textbox", { name: "New folder name" }).fill("Live Sets");
    await where(page).getByRole("button", { name: "Download", exact: true }).click();
    await started(page, 2);
    expect((await downloads(page))[1].targetFolder).toBe("Live Sets");
    expect(await queueOf(page)).toHaveLength(1);
    await stays(page, 2);
  });

  test("the link queued again for another folder while its first download runs: the next try goes there", async ({ app, page }) => {
    await start(app, page, { vpn: "off" });
    await paste(page, VIDEO);
    await where(page).getByRole("button", { name: "Download", exact: true }).click();
    await started(page, 1);
    await queueInto(page, "Live Sets");
    await refuse(page);
    await expect(notice(page)).toBeVisible();
    expect(await queueOf(page)).toMatchObject([{ url: VIDEO, target: "Live Sets" }]);
    await page.waitForTimeout(450);
    await press(page, "Try now").click();
    await started(page, 2);
    expect((await downloads(page)).map((d) => d.targetFolder)).toEqual(["Downloads", "Live Sets"]);
    await emit(page, "ytdlp:done", 0);
    await expect.poll(() => queueOf(page)).toEqual([]);
  });

  test("a link that waited in the queue for one folder, then downloaded into another: the later choice counts", async ({ app, page }) => {
    await start(app, page, { vpn: "off" });
    await queueInto(page, "Old Choice");
    await paste(page, VIDEO);
    await where(page).getByRole("button", { name: "Download", exact: true }).click();
    await started(page, 1);
    await refuse(page);
    await expect(notice(page)).toBeVisible();
    expect(await queueOf(page)).toMatchObject([{ url: VIDEO, target: "Downloads" }]);
    await page.waitForTimeout(450);
    await press(page, "Try now").click();
    await started(page, 2);
    expect((await downloads(page)).map((d) => d.targetFolder)).toEqual(["Downloads", "Downloads"]);
    await emit(page, "ytdlp:done", 0);
    await expect.poll(() => queueOf(page)).toEqual([]);
  });

  test("queued again for another folder while a try runs: refused, the next try goes there; come, the entry stays", async ({ app, page }) => {
    await start(app, page, { vpn: "off" });
    await refusedDownload(page);
    await press(page, "Try now").click();
    await started(page, 2);
    await queueInto(page, "Live Sets");
    await refuse(page);
    await expect(notice(page)).toBeVisible();
    await later(page, 15 * MINUTE);
    await started(page, 3);
    expect((await downloads(page))[2].targetFolder).toBe("Live Sets");
    // Queued once more, for a third folder, while this one runs: it comes, and the newer wish is not lost.
    await queueInto(page, "Chill");
    await emit(page, "ytdlp:done", 0);
    await stays(page, 3);
    expect(await queueOf(page)).toMatchObject([{ url: VIDEO, target: "Chill" }]);
  });

  test("queued again for another folder after Stop: Retry goes there", async ({ app, page }) => {
    await start(app, page, { vpn: "off" });
    await refusedDownload(page);
    await press(page, "Stop").click();
    await expect(notice(page)).toHaveCount(0);
    await queueInto(page, "Live Sets");
    await openSettings(app, page);
    await sheet(page).locator(".ErrorRow").getByRole("button", { name: "Retry" }).click();
    await started(page, 2);
    expect((await downloads(page))[1].targetFolder).toBe("Live Sets");
    await emit(page, "ytdlp:done", 0);
    await expect.poll(() => queueOf(page)).toEqual([]);
  });

  test("a playlist link that was half done: its songs are filed at once and left alone by the next tries", async ({ app, page }) => {
    await page.addInitScript(() => window.__soundhoodMock.addPlaylists(["First", "Second"]));
    await start(app, page, { vpn: "off" });
    const [one, two, three] = app.data.tracks.slice(0, 3).map((t) => t.path);
    await paste(page, LIST);
    await intoPlaylist(page, "First");
    await where(page).getByRole("button", { name: "Download", exact: true }).click();
    await started(page, 1);
    const end = async (files, record, code) => {
      await emit(page, "ytdlp:files", files);
      await emit(page, "ytdlp:record", record);
      if (code) await refuse(page);
      else await emit(page, "ytdlp:done", 0);
    };
    await end([one], ["youtube aaaaaaaaaaa"], 1);
    await expect(notice(page)).toBeVisible();
    await expect(toast(page, "Downloaded 1 and added to 1 playlist")).toBeVisible();
    await expect.poll(() => journalLabels(page)).toEqual(["Added 1 track to First"]);
    // It waits. The user wants its songs in another playlist as well.
    await paste(page, LIST);
    await intoPlaylist(page, "Second");
    await where(page).getByRole("button", { name: "Queue", exact: true }).click();
    await later(page, 15 * MINUTE);
    await started(page, 2);
    await end([two], ["youtube aaaaaaaaaaa", "youtube bbbbbbbbbbb"], 1);
    await expect(notice(page)).toBeVisible();
    await page.waitForTimeout(450);
    await press(page, "Try now").click();
    await started(page, 3);
    await end([three], ["youtube aaaaaaaaaaa", "youtube bbbbbbbbbbb", "youtube ccccccccccc"], 0);
    await expect.poll(() => queueOf(page)).toEqual([]);
    expect((await downloads(page)).map((d) => d.done)).toEqual([[], ["youtube aaaaaaaaaaa"], ["youtube aaaaaaaaaaa", "youtube bbbbbbbbbbb"]]);
    // Each song once in the first playlist; the second got the earlier song with the next one.
    expect(await journalLabels(page)).toEqual([
      "Added 1 track to First",
      "Added 1 track to First",
      "Added 2 tracks to Second",
      "Added 1 track to First",
      "Added 1 track to Second",
    ]);
    // Asked for anew, all of it comes.
    await paste(page, LIST);
    await where(page).getByRole("button", { name: "Download", exact: true }).click();
    await started(page, 4);
    expect((await downloads(page))[3].done).toEqual([]);
  });

  test("a half done playlist: Stop and Retry leave its songs alone too; another folder starts from the beginning", async ({ app, page }) => {
    await start(app, page, { vpn: "off" });
    await paste(page, LIST);
    await where(page).getByRole("button", { name: "Download", exact: true }).click();
    await started(page, 1);
    await emit(page, "ytdlp:files", [app.data.tracks[0].path]);
    await emit(page, "ytdlp:record", ["youtube aaaaaaaaaaa"]);
    await refuse(page);
    await expect(toast(page, "Downloaded 1 file")).toBeVisible();
    await page.waitForTimeout(450);
    await press(page, "Stop").click();
    await openSettings(app, page);
    await sheet(page).locator(".ErrorRow").getByRole("button", { name: "Retry" }).click();
    await started(page, 2);
    expect((await downloads(page))[1].done).toEqual(["youtube aaaaaaaaaaa"]);
    await refuse(page);
    await closeSettings(page);
    await queueInto(page, "Live Sets", LIST);
    await page.waitForTimeout(450);
    await press(page, "Try now").click();
    await started(page, 3);
    expect((await downloads(page))[2]).toMatchObject({ targetFolder: "Live Sets", done: [] });
  });

  test("a link of another site keeps no record, and half done it is not tried again by itself", async ({ app, page }) => {
    await start(app, page, { vpn: "off" });
    await paste(page, "https://example.com/songs");
    await where(page).getByRole("button", { name: "Download", exact: true }).click();
    await started(page, 1);
    expect((await downloads(page))[0].done).toBeNull();
    await emit(page, "ytdlp:files", [app.data.tracks[0].path]);
    await refuse(page);
    await expect(toast(page, "Download failed: YouTube refused the download. The link is in the download queue.")).toBeVisible();
    await page.waitForTimeout(1500);
    await expect(notice(page)).toHaveCount(0);
    expect(await queueOf(page)).toHaveLength(1);
  });

  test("no internet when it goes on by itself: the link waits a little longer and the queue behind it too", async ({ app, page }) => {
    await start(app, page, { vpn: "on" }, [A, B]);
    await openSettings(app, page);
    await sheet(page).getByRole("button", { name: "Download queue (2)" }).click();
    await closeSettings(page);
    await started(page, 1);
    await refuse(page);
    await expect(notice(page)).toBeVisible();
    await setMock(page, { vpn: "off" });
    await goesOn(page, 2);
    await refuse(page, NO_INTERNET);
    await expect(notice(page).locator(".NoticeBar-detail")).toHaveText("No internet just now. Next try in 2 minutes.");
    await expect(page.locator(".Toast").filter({ hasText: /failed|stopped|getaddrinfo/i })).toHaveCount(0);
    await later(page, 2 * MINUTE);
    await started(page, 3);
    await emit(page, "ytdlp:done", 0);
    await started(page, 4);
    expect((await downloads(page)).map((d) => d.url)).toEqual([A, A, A, B]);
    // Pressed by the user, no internet is an error as before.
    await refuse(page);
    await expect(notice(page)).toBeVisible();
    await page.waitForTimeout(450);
    await press(page, "Try now").click();
    await started(page, 5);
    await refuse(page, NO_INTERNET);
    await expect(toast(page, "Queue stopped: [youtube] AbCdEfGhIjK: Unable to download API page")).toBeVisible();
    await expect(notice(page)).toHaveCount(0);
  });

  test("a VPN that was on and then cannot be told: the words say what to press", async ({ app, page }) => {
    await start(app, page, { vpn: "on" });
    await refusedDownload(page);
    await setMock(page, { vpn: "unknown" });
    await expect(notice(page).locator(".NoticeBar-detail")).toHaveText("YouTube is refusing this connection for now. VPN off? Press Try now. Next try in 15 minutes.", { timeout: 9000 });
    await stays(page, 1);
  });

  test("a try that fails for another reason, with no queue behind it: no queue was stopped", async ({ app, page }) => {
    await start(app, page, { vpn: "off" });
    await refusedDownload(page);
    await press(page, "Try now").click();
    await started(page, 2);
    await refuse(page, "ERROR: [youtube] AbCdEfGhIjK: Video unavailable");
    await expect(toast(page, "Download failed: [youtube] AbCdEfGhIjK: Video unavailable").getByRole("button", { name: "Retry" })).toBeVisible();
    expect((await queueOf(page)).map((q) => q.url)).toEqual([VIDEO]);
  });

  test("refused while a sheet is open: a toast says it over the sheet, with Why?", async ({ app, page }) => {
    await start(app, page, { vpn: "on" });
    await paste(page, VIDEO);
    await where(page).getByRole("button", { name: "Download", exact: true }).click();
    await started(page, 1);
    await openSettings(app, page);
    await refuse(page);
    const said = toast(page, "YouTube refused the download. It waits and tries again.");
    await expect(said).toBeVisible();
    await page.waitForTimeout(450);
    await said.getByRole("button", { name: "Why?" }).click();
    await expect(help(page)).toBeVisible();
  });

  test("Download queue and the Retry of another link mean Try now: the waiting one first, then the rest", async ({ app, page }) => {
    await start(app, page, { vpn: "off" }, [A, B]);
    await refusedDownload(page);
    await openSettings(app, page);
    await sheet(page).getByRole("button", { name: "Download queue (3)" }).click();
    await started(page, 2);
    expect((await downloads(page))[1].url).toBe(VIDEO);
    await closeSettings(page);
    await expect(toast(page, "Downloading 1 of 3")).toBeVisible();
    await emit(page, "ytdlp:done", 0);
    await started(page, 3);
    expect((await downloads(page))[2].url).toBe(A);
    // A fails for another reason: its run is over, its Retry stays.
    await refuse(page, "ERROR: [youtube] aaaaaaaaaaa: Video unavailable");
    await expect(toast(page, "Queue stopped").getByRole("button", { name: "Retry" })).toBeVisible();
    // B is refused and waits; A's Retry tries B first.
    await paste(page, B);
    await where(page).getByRole("button", { name: "Download", exact: true }).click();
    await started(page, 4);
    await refuse(page);
    await expect(notice(page)).toBeVisible();
    await openSettings(app, page);
    await expect(sheet(page).locator(".ErrorRow")).toHaveCount(2);
    await sheet(page).locator(".ErrorRow").filter({ hasText: "Queue stopped" }).getByRole("button", { name: "Retry" }).click();
    await started(page, 5);
    expect((await downloads(page))[4].url).toBe(B);
    await emit(page, "ytdlp:done", 0);
    await started(page, 6);
    expect((await downloads(page))[5].url).toBe(A);
  });

  test("Links waiting says which link waits; removed there, it is not tried again, and one behind it is left out", async ({ app, page }) => {
    await start(app, page, { vpn: "off" }, [A, B, C]);
    await openSettings(app, page);
    await sheet(page).getByRole("button", { name: "Download queue (3)" }).click();
    await started(page, 1);
    await refuse(page);
    await expect(sheet(page).locator(".ErrorRow")).toContainText(TITLE);
    await sheet(page).getByRole("button", { name: /^Links waiting/ }).click();
    const links = page.getByRole("dialog", { name: "Links waiting" });
    await expect(links.locator(".ErrorRow")).toContainText(TITLE);
    const rows = links.getByRole("listitem");
    await expect(rows.nth(0)).toContainText("Refused by YouTube, next try in 15 minutes");
    await expect(rows.nth(1)).not.toContainText("Refused");
    // B, behind it, goes: Try now then brings A and C only.
    await rows.nth(1).getByRole("button", { name: "Remove from the list" }).click();
    await links.locator(".ErrorRow").getByRole("button", { name: "Try now" }).click();
    await started(page, 2);
    await emit(page, "ytdlp:done", 0);
    await started(page, 3);
    expect((await downloads(page)).map((d) => d.url)).toEqual([A, A, C]);
    // C is refused and removed: the wait is over, and no row about it is left.
    await refuse(page);
    await expect(links.locator(".ErrorRow")).toContainText(TITLE);
    await rows.nth(0).getByRole("button", { name: "Remove from the list" }).click();
    await expect(links.locator(".ErrorRow")).toHaveCount(0);
    await later(page, 60 * MINUTE);
    await stays(page, 3);
  });

  test("the refused link removed: how many links still wait is said", async ({ app, page }) => {
    await start(app, page, { vpn: "off" }, [A, B, C]);
    await openSettings(app, page);
    await sheet(page).getByRole("button", { name: "Download queue (3)" }).click();
    await started(page, 1);
    await refuse(page);
    await sheet(page).getByRole("button", { name: /^Links waiting/ }).click();
    const links = page.getByRole("dialog", { name: "Links waiting" });
    await expect(links.locator(".ErrorRow")).toContainText(TITLE);
    await links.getByRole("listitem").nth(0).getByRole("button", { name: "Remove from the list" }).click();
    await expect(toast(page, "2 links still waiting in the queue")).toBeVisible();
    await later(page, 60 * MINUTE);
    await stays(page, 1);
  });

  for (const after of ["Stop", "three tries"]) {
    test(`after ${after}, the link removed leaves no row about it in Settings`, async ({ app, page }) => {
      await start(app, page, { vpn: "off" });
      await refusedDownload(page);
      if (after === "Stop") await press(page, "Stop").click();
      else {
        for (const [i, minutes] of [15, 30, 60].entries()) {
          await expect(notice(page).locator(".NoticeBar-detail")).toContainText(`Next try in ${minutes} minutes`);
          await later(page, minutes * MINUTE);
          await started(page, i + 2);
          await refuse(page);
        }
        await expect(notice(page).locator(".NoticeBar-title")).toHaveText("YouTube still refuses");
      }
      await openSettings(app, page);
      await expect(sheet(page).locator(".ErrorRow")).toHaveCount(1);
      await expect(sheet(page).locator(".ErrorRow").getByRole("button", { name: "Why?" })).toBeVisible();
      await sheet(page).getByRole("button", { name: /^Links waiting/ }).click();
      const links = page.getByRole("dialog", { name: "Links waiting" });
      await links.getByRole("button", { name: "Remove from the list" }).click();
      await expect(links.getByText("No links waiting")).toBeVisible();
      await links.getByRole("button", { name: "Close", exact: true }).first().click();
      await expect(sheet(page).locator(".ErrorRow")).toHaveCount(0);
      await closeSettings(page);
      await expect(notice(page)).toHaveCount(0);
    });
  }

  test("other work comes first: a try that is due waits for a clean-up and then starts once", async ({ app, page }) => {
    await start(app, page, { vpn: "off" });
    await refusedDownload(page);
    await page.evaluate(() => (window.__soundhoodMock.clean.holdRun = true));
    await openSettings(app, page);
    await settingRow(page, "Clean up song files").getByRole("button", { name: "Open" }).click();
    const clean = page.locator(".CleanSheet");
    await clean.getByRole("button", { name: "Check files", exact: true }).click();
    await clean.getByRole("checkbox", { name: "I understand these files will be rewritten" }).click();
    await clean.getByRole("button", { name: /^Clean/ }).last().click();
    await expect.poll(() => page.evaluate(() => window.__soundhoodMock.clean.runs.length)).toBe(1);
    await later(page, 15 * MINUTE);
    await stays(page, 1, 3000);
    await expect(notice(page).locator(".NoticeBar-detail")).toHaveText("YouTube is refusing this connection for now. Next try when other work is done.");
    // It still looks at the VPN: what it says of it stays true.
    await setMock(page, { vpn: "on" });
    await expect(notice(page).locator(".NoticeBar-detail")).toContainText("Your VPN is on", { timeout: 9000 });
    await setMock(page, { vpn: "off" });
    await expect(notice(page).locator(".NoticeBar-detail")).toHaveText("YouTube is refusing this connection for now. Next try when other work is done.", { timeout: 9000 });
    await page.evaluate(() => {
      window.__soundhoodMock.clean.holdRun = false;
      window.__soundhoodMock.clean.finish();
    });
    await started(page, 2);
    await stays(page, 2);
  });

  test("the downloader switched off: the wait is over; on again nothing starts by itself", async ({ app, page }) => {
    await start(app, page, { vpn: "on" });
    await refusedDownload(page);
    await openSettings(app, page);
    await sheet(page).getByRole("switch", { name: "Downloader" }).click();
    await expect(notice(page)).toHaveCount(0);
    await expect(toast(page, "Downloader off: the queue stops")).toHaveCount(0);
    await sheet(page).getByRole("switch", { name: "Downloader" }).click();
    await setMock(page, { vpn: "off" });
    await later(page, 60 * MINUTE);
    await stays(page, 1, 6000);
    await expect(sheet(page).getByRole("button", { name: "Download queue (1)" })).toBeEnabled();
  });

  test("switched off while a try runs: refused again, it does not wait", async ({ app, page }) => {
    await start(app, page, { vpn: "off" });
    await refusedDownload(page);
    await press(page, "Try now").click();
    await started(page, 2);
    await openSettings(app, page);
    await sheet(page).getByRole("switch", { name: "Downloader" }).click();
    await refuse(page);
    await expect(toast(page, "Download failed: YouTube refused the download. The link is in the download queue.")).toBeVisible();
    await page.waitForTimeout(1500);
    await expect(notice(page)).toHaveCount(0);
  });

  test("taken out of the queue while its try runs: refused again, it does not wait and says so plainly", async ({ app, page }) => {
    await start(app, page, { vpn: "off" });
    await refusedDownload(page);
    await press(page, "Try now").click();
    await started(page, 2);
    await openSettings(app, page);
    await sheet(page).getByRole("button", { name: /^Links waiting/ }).click();
    await page.getByRole("dialog", { name: "Links waiting" }).getByRole("button", { name: "Remove from the list" }).click();
    await refuse(page);
    const said = toast(page, "Download failed: YouTube refused the download");
    await expect(said).toBeVisible();
    await expect(said).not.toContainText("in the download queue");
    await page.waitForTimeout(1500);
    await expect(notice(page)).toHaveCount(0);
    expect(await queueOf(page)).toEqual([]);
  });

  test("another music folder is opened: the link stays in the queue and is not downloaded there", async ({ app, page }) => {
    await start(app, page, { vpn: "off", pickFolder: "C:/Other Music" });
    await refusedDownload(page);
    await openSettings(app, page);
    await settingRow(page, "Music folder").getByRole("button").first().click();
    await expect(toast(page, "Another music folder is open. The link is in the download queue.")).toBeVisible();
    await closeSettings(page);
    await expect(notice(page)).toHaveCount(0);
    await later(page, 60 * MINUTE);
    await stays(page, 1);
    expect((await queueOf(page)).map((q) => q.url)).toEqual([VIDEO]);
  });

  test("another music folder is opened after three tries: the notice and its Retry go", async ({ app, page }) => {
    await start(app, page, { vpn: "off", pickFolder: "C:/Other Music" });
    await refusedDownload(page);
    for (const [i, minutes] of [15, 30, 60].entries()) {
      await expect(notice(page).locator(".NoticeBar-detail")).toContainText(`Next try in ${minutes} minutes`);
      await later(page, minutes * MINUTE);
      await started(page, i + 2);
      await refuse(page);
    }
    await expect(notice(page).locator(".NoticeBar-title")).toHaveText("YouTube still refuses");
    await openSettings(app, page);
    await settingRow(page, "Music folder").getByRole("button").first().click();
    await expect(toast(page, "Another music folder is open. The link is in the download queue.")).toBeVisible();
    await expect(sheet(page).locator(".ErrorRow")).toHaveCount(0);
    await closeSettings(page);
    await expect(notice(page)).toHaveCount(0);
    expect((await queueOf(page)).map((q) => q.url)).toEqual([VIDEO]);
  });

  test("another music folder is opened during the first download: refused, the link is in the queue and Why? is there", async ({ app, page }) => {
    await start(app, page, { vpn: "on", pickFolder: "C:/Other Music" });
    await paste(page, VIDEO);
    await where(page).getByRole("button", { name: "Download", exact: true }).click();
    await started(page, 1);
    await openSettings(app, page);
    await settingRow(page, "Music folder").getByRole("button").first().click();
    await app.settled();
    await refuse(page);
    await expect(toast(page, "Download failed: YouTube refused the download. The link is in the download queue.")).toBeVisible();
    expect((await queueOf(page)).map((q) => q.url)).toEqual([VIDEO]);
    await sheet(page).locator(".ErrorRow").getByRole("button", { name: "Why?" }).click();
    await expect(help(page)).toBeVisible();
    await stays(page, 1);
  });

  test("the app closed and opened again: the link is in the queue, nothing waits and nothing starts", async ({ app, page }) => {
    await start(app, page, { vpn: "on" });
    await refusedDownload(page);
    const kept = await queueOf(page);
    expect(kept).toHaveLength(1);
    await page.addInitScript((links) => window.__soundhoodMock.store.set("share_queue", links), kept);
    await app.open();
    await later(page, 60 * MINUTE);
    await stays(page, 0, 5000);
    await expect(notice(page)).toHaveCount(0);
    expect(await page.evaluate(() => window.__soundhoodMock.vpnLooks)).toBe(0);
    await openSettings(app, page);
    await expect(sheet(page).getByRole("button", { name: "Download queue (1)" })).toBeEnabled();
  });

  test("a screen reader hears it once, not at every minute; the keyboard reaches every button and the focus is never lost", async ({ app, page }) => {
    await start(app, page, { vpn: "on" });
    await refusedDownload(page);
    await expect(spoken(page)).toHaveText(`${TITLE}. ${VPN_ON}`);
    await page.evaluate(() => {
      window.__said = [];
      new MutationObserver(() => window.__said.push(document.querySelector('.Shell-notice [role="status"]').textContent)).observe(
        document.querySelector('.Shell-notice [role="status"]'),
        { childList: true, subtree: true, characterData: true },
      );
    });
    for (let i = 0; i < 3; i++) {
      await later(page, MINUTE);
      await expect(notice(page).locator(".NoticeBar-detail")).toContainText(`next try in ${14 - i} minutes`);
    }
    expect(await page.evaluate(() => window.__said)).toEqual([]);
    // The bar is a named region, and not itself read out.
    await expect(page.getByRole("region", { name: TITLE })).toBeVisible();
    expect(await notice(page).evaluate((el) => !!el.closest("[aria-live], [role=status]"))).toBe(false);
    for (const name of ["Try now", "Stop", "Why?"]) await expect(press(page, name)).toBeVisible();
    await press(page, "Try now").focus();
    await page.keyboard.press("Tab");
    await expect(press(page, "Stop")).toBeFocused();
    await page.keyboard.press("Tab");
    await expect(press(page, "Why?")).toBeFocused();
    // Why? opens the help; Esc gives the focus back.
    await page.keyboard.press("Enter");
    await expect(help(page)).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(help(page)).toHaveCount(0);
    await expect(press(page, "Why?")).toBeFocused();
    // Space presses the button and plays nothing; gone with the focus in it, the focus is on the screen's heading.
    await press(page, "Try now").focus();
    await page.keyboard.press(" ");
    await started(page, 2);
    await expect(notice(page)).toHaveCount(0);
    await expect.poll(() => page.evaluate(() => document.activeElement?.tagName)).toBe("H1");
  });

  test("toasts lie above it, sheets over it, and it covers nothing", async ({ app, page }) => {
    await start(app, page, { vpn: "on" });
    await refusedDownload(page);
    const main = await page.locator(".Shell-main").boundingBox();
    const bar = await notice(page).boundingBox();
    const player = await page.locator(".Shell-bar").boundingBox();
    expect(main.y + main.height).toBeLessThanOrEqual(bar.y + 1);
    expect(bar.y + bar.height).toBeLessThanOrEqual(player.y + 1);
    await openPlaylist(page, "Late Night");
    await row(page, "Paper Bloom").focus();
    await page.keyboard.press("a");
    await expect(page.locator(".Toast")).toHaveCount(1);
    await page.waitForTimeout(400);
    const t = await page.locator(".Toast").boundingBox();
    expect(t.y + t.height).toBeLessThanOrEqual(bar.y);
    // A sheet lies over it: its buttons take no press.
    await openSettings(app, page);
    expect(await press(page, "Stop").evaluate((el) => {
      const r = el.getBoundingClientRect();
      return el.contains(document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2));
    })).toBe(false);
  });

  test("the help says what happens and what helps, with the downloader's full path and Copy", async ({ app, page }) => {
    await start(app, page, { vpn: "on" });
    await refusedDownload(page);
    await page.evaluate(() => {
      window.__copied = [];
      navigator.clipboard.writeText = async (t) => void window.__copied.push(t);
    });
    await press(page, "Why?").click();
    await expect(help(page).getByRole("listitem")).toHaveCount(4);
    await expect(help(page)).toContainText("YouTube thinks this connection may be a robot. A VPN is an app that hides your home address behind one that many people share");
    await expect(help(page)).toContainText("leave out only the downloader, then press Try now.");
    await expect(help(page).getByRole("listitem").first()).toHaveText("Turn the VPN off for the download.");
    await expect(help(page)).toContainText("YouTube and your internet provider then see your home address for downloads.");
    await expect(help(page)).toContainText("An old downloader can be refused too.");
    const path = await page.evaluate(() => window.__soundhoodMock.downloaderPath);
    await expect(help(page).locator("code")).toHaveText(path);
    await help(page).getByRole("button", { name: "Copy", exact: true }).click();
    await expect(toast(page, "Path copied")).toBeVisible();
    expect(await page.evaluate(() => window.__copied)).toEqual([path]);
    // It goes on behind the help.
    await setMock(page, { vpn: "off" });
    await goesOn(page, 2);
    await expect(help(page)).toBeVisible();
    // The path is shown only: it is in no log.
    await help(page).getByRole("button", { name: "Close", exact: true }).click();
    await openSettings(app, page);
    await sheet(page).getByRole("button", { name: /^View log/ }).click();
    await expect(page.locator(".LogText")).not.toContainText("yt-dlp.exe");
  });
});

test.describe("on the PC, more of the help and the notice", { tag: "@desktop" }, () => {
  test("with the VPN off, waiting comes first in the help", async ({ app, page }) => {
    await start(app, page, { vpn: "off" });
    await refusedDownload(page);
    await press(page, "Why?").click();
    await expect(help(page).getByRole("listitem")).toHaveCount(4);
    await expect(help(page).getByRole("listitem").nth(0)).toHaveText("Wait. It often passes by itself.");
    await expect(help(page).getByRole("listitem").nth(1)).toHaveText("If you use a VPN after all, turn it off for the download.");
  });

  for (const scale of [1, 1.3]) {
    test(`beside the queue pane, at ${scale * 100} % text, the notice keeps its words wide and low`, async ({ app, page }, testInfo) => {
      test.skip(testInfo.project.name !== "desktop-1280x800", "one desktop size");
      await page.setViewportSize({ width: 1080, height: 700 });
      await start(app, page, { vpn: "on" });
      await page.evaluate((s) => document.documentElement.style.setProperty("--text-scale", String(s)), scale);
      await refusedDownload(page);
      await page.keyboard.press("q");
      await expect(page.locator(".Shell-right")).toBeVisible();
      const words = await notice(page).locator(".NoticeBar-detail").boundingBox();
      expect(words.width).toBeGreaterThan(350);
      expect((await notice(page).boundingBox()).height).toBeLessThan(scale === 1 ? 150 : 190);
      const why = await press(page, "Why?").boundingBox();
      expect(why.y).toBeGreaterThanOrEqual(words.y + words.height);
    });
  }
});

test.describe("on the phone", { tag: "@phone" }, () => {
  const refusal = { exitCode: 1, files: [], log: `[youtube] AbCdEfGhIjK: Downloading webpage\n${LINE}\n` };

  async function share(page, url = VIDEO) {
    expect(await page.evaluate((u) => window.__soundhoodShare(u), url)).toBe(true);
    await expect(where(page)).toBeVisible();
  }
  async function shareRefused(page) {
    await share(page);
    await where(page).getByRole("button", { name: "Download", exact: true }).tap();
    await expect(notice(page)).toBeVisible();
    await page.waitForTimeout(450);
  }

  test("a shared link that is refused waits, and goes on when the VPN is off", async ({ app, page }) => {
    await start(app, page, { vpn: "on", phoneDownload: refusal });
    await shareRefused(page);
    await expect(notice(page).locator(".NoticeBar-detail")).toHaveText(PHONE_VPN_ON);
    await expect(page.locator(".Toast").filter({ hasText: /failed|stopped/i })).toHaveCount(0);
    expect(await queueOf(page)).toMatchObject([{ url: VIDEO, target: "Downloads" }]);
    await setMock(page, { vpn: "off", phoneDownload: { exitCode: 0, files: [app.data.tracks[1].path], log: "" } });
    await goesOn(page, 2);
    await expect(notice(page)).toHaveCount(0);
    await expect.poll(() => queueOf(page)).toEqual([]);
    await stays(page, 2);
  });

  test("a refusal that comes as a rejection, as the phone's downloader ends it, is the same; other rejections are not", async ({ app, page }) => {
    await start(app, page, { vpn: "unknown", phoneDownloadError: `\n[youtube] AbCdEfGhIjK: Downloading webpage\n${LINE}` });
    await shareRefused(page);
    await expect(notice(page).locator(".NoticeBar-detail")).toHaveText(NO_VPN);
    await setMock(page, { phoneDownloadError: "\nERROR: [youtube] AbCdEfGhIjK: Video unavailable" });
    await press(page, "Try now").tap();
    await started(page, 2);
    await expect(toast(page, "Download failed: [youtube] AbCdEfGhIjK: Video unavailable").getByRole("button", { name: "Retry" })).toBeVisible();
    await expect(notice(page)).toHaveCount(0);
    await later(page, 90 * MINUTE);
    await stays(page, 2);
  });

  test("a half done playlist link, as the phone answers it: filed, waits, and the next try leaves its songs alone", async ({ app, page }) => {
    const error = `\n[youtube] AbCdEfGhIjK: Downloading webpage\n${LINE}`;
    const [one, two] = app.data.tracks.slice(0, 2).map((t) => t.path);
    await page.addInitScript(() => window.__soundhoodMock.addPlaylists(["First"]));
    await start(app, page, { vpn: "off", phoneDownload: { exitCode: 1, files: [one], log: "", done: ["youtube aaaaaaaaaaa"], error } });
    await share(page, LIST);
    await intoPlaylist(page, "First");
    await where(page).getByRole("button", { name: "Download", exact: true }).tap();
    await expect(notice(page)).toBeVisible();
    await expect(toast(page, "Downloaded 1 and added to 1 playlist")).toBeVisible();
    await setMock(page, { phoneDownload: { exitCode: 0, files: [two], log: "", done: ["youtube aaaaaaaaaaa", "youtube bbbbbbbbbbb"] } });
    await later(page, 15 * MINUTE);
    await started(page, 2);
    expect((await downloads(page)).map((d) => d.done)).toEqual([[], ["youtube aaaaaaaaaaa"]]);
    await expect.poll(() => journalLabels(page)).toEqual(["Added 1 track to First", "Added 1 track to First"]);
    await expect.poll(() => queueOf(page)).toEqual([]);
  });

  test("another error, as the phone answers it, fails as before", async ({ app, page }) => {
    await start(app, page, { vpn: "off", phoneDownload: { exitCode: 1, files: [], log: "", done: [], error: "\nERROR: [youtube] AbCdEfGhIjK: Video unavailable" } });
    await share(page);
    await where(page).getByRole("button", { name: "Download", exact: true }).tap();
    await expect(toast(page, "Download failed: [youtube] AbCdEfGhIjK: Video unavailable").getByRole("button", { name: "Retry" })).toBeVisible();
    await expect(notice(page)).toHaveCount(0);
    expect((await queueOf(page)).map((q) => q.url)).toEqual([VIDEO]);
  });

  test("a try waits for the downloader's Update, which the help offers", async ({ app, page }) => {
    await start(app, page, { vpn: "on", phoneDownload: refusal, holdUpdate: true });
    await shareRefused(page);
    await press(page, "Why?").tap();
    await help(page).getByRole("button", { name: "Update" }).tap();
    await expect(help(page).getByRole("button", { name: "Updating" })).toBeDisabled();
    await setMock(page, { vpn: "off", phoneDownload: { exitCode: 0, files: [], log: "" } });
    await stays(page, 1, 16_000);
    await help(page).getByRole("button", { name: "Close", exact: true }).tap();
    await expect(notice(page).locator(".NoticeBar-detail")).toContainText("Next try when other work is done.");
    await page.evaluate(() => window.__soundhoodMock.finishUpdate());
    await started(page, 2);
    await stays(page, 2);
  });

  test("a queue waits behind the refused link", async ({ app, page }) => {
    await start(app, page, { vpn: "off", phoneDownload: refusal }, [A, B]);
    await openSettings(app, page);
    await sheet(page).getByRole("button", { name: "Download queue (2)" }).tap();
    await closeSettings(page);
    await expect(notice(page)).toBeVisible();
    await stays(page, 1);
    await setMock(page, { phoneDownload: { exitCode: 0, files: [], log: "" } });
    await later(page, 15 * MINUTE);
    await started(page, 3);
    expect((await downloads(page)).map((d) => d.url)).toEqual([A, A, B]);
    await expect(toast(page, "Queue done")).toBeVisible();
  });

  test("the page slept past the end of the wait: awake, it goes on once", async ({ app, page }) => {
    await start(app, page, { vpn: "off", phoneDownload: refusal });
    await shareRefused(page);
    await setMock(page, { holdPhoneDownload: true });
    // Asleep: no timer runs, only the clock goes on. Then the page is shown again.
    await page.evaluate(() => {
      window.__shift += 3 * 60 * 60_000;
      for (let i = 0; i < 3; i++) {
        document.dispatchEvent(new Event("visibilitychange"));
        window.dispatchEvent(new Event("focus"));
      }
    });
    await started(page, 2);
    await stays(page, 2);
  });

  test("Cancel on a try ends the wait, whatever its lines said", async ({ app, page }) => {
    await start(app, page, { vpn: "off", phoneDownload: refusal });
    await shareRefused(page);
    await setMock(page, { holdPhoneDownload: true });
    await later(page, 15 * MINUTE);
    await started(page, 2);
    for (const line of [LINE, NO_INTERNET]) {
      await page.evaluate((l) => window.__soundhoodMock.pluginEvent("progress", { id: "x", progress: -1, line: l }), line);
    }
    await page.waitForTimeout(450);
    await toast(page, "Downloading").getByRole("button", { name: "Cancel" }).tap();
    await expect.poll(() => page.evaluate(() => window.__soundhoodMock.cancels.length)).toBe(1);
    // As the plugin ends it.
    await page.evaluate(() => {
      window.__soundhoodMock.phoneDownloadError = "cancelled";
      window.__soundhoodMock.finishPhoneDownload();
    });
    await expect(page.locator(".Toast").filter({ hasText: /^Downloading/ })).toHaveCount(0);
    await later(page, 60 * MINUTE);
    await stays(page, 2);
    await expect(notice(page)).toHaveCount(0);
    expect((await queueOf(page)).map((q) => q.url)).toEqual([VIDEO]);
  });

  test("Stop: the link stays in the queue", async ({ app, page }) => {
    await start(app, page, { vpn: "on", phoneDownload: refusal });
    await shareRefused(page);
    await press(page, "Stop").tap();
    await expect(toast(page, "Stopped. The link is in the download queue.")).toBeVisible();
    await setMock(page, { vpn: "off" });
    await later(page, 60 * MINUTE);
    await stays(page, 1, 7000);
    expect((await queueOf(page)).map((q) => q.url)).toEqual([VIDEO]);
  });

  test("a link shared while one waits: Queue keeps it, Download tries the waiting one first", async ({ app, page }) => {
    await start(app, page, { vpn: "off", phoneDownload: refusal });
    await shareRefused(page);
    await share(page, A);
    await where(page).getByRole("button", { name: "Queue", exact: true }).tap();
    await stays(page, 1, 1500);
    await setMock(page, { phoneDownload: { exitCode: 0, files: [], log: "" } });
    await share(page, B);
    await where(page).getByRole("button", { name: "Download", exact: true }).tap();
    await started(page, 3);
    expect((await downloads(page)).map((d) => d.url)).toEqual([VIDEO, VIDEO, B]);
    await stays(page, 3);
    expect((await queueOf(page)).map((q) => q.url)).toEqual([A]);
  });

  test("the help says to leave out Soundhood and offers the Update", async ({ app, page }) => {
    await start(app, page, { vpn: "on", phoneDownload: refusal });
    await shareRefused(page);
    await press(page, "Why?").tap();
    await expect(help(page)).toContainText("leave out only the Soundhood app");
    await expect(help(page).locator("code")).toHaveCount(0);
    await expect(help(page)).toContainText("An old one can be refused too");
    await expect(help(page).getByRole("button", { name: "Update" })).toBeEnabled();
    expect(await page.evaluate(() => window.__soundhoodIpc.calls.includes("downloader_path"))).toBe(false);
  });

  for (const scale of [1, 1.3]) {
    test(`at 360 px and ${scale * 100} % text it leaves the full player its buttons and a search its results`, async ({ app, page }, testInfo) => {
      test.skip(testInfo.project.name !== "phone-390x844", "a phone's width");
      await page.setViewportSize({ width: 360, height: 640 });
      await start(app, page, { vpn: "on", phoneDownload: refusal });
      await page.evaluate((s) => document.documentElement.style.setProperty("--text-scale", String(s)), scale);
      await openPlaylist(page, "Late Night");
      await playSong(app, page, "Lunar Comets");
      await shareRefused(page);
      await openPlayer(page);
      await page.waitForTimeout(700);
      const bar = await notice(page).boundingBox();
      for (const b of await page.locator(".FullPlayer-actions button").all()) {
        const box = await b.boundingBox();
        expect(box.y + box.height, await b.getAttribute("aria-label")).toBeLessThanOrEqual(bar.y + 1);
      }
      for (const name of ["Try now", "Stop", "Why?"]) await expect(press(page, name)).toBeVisible();
      // The keyboard is up: a low screen.
      await page.setViewportSize({ width: 360, height: 500 });
      await goTo(page, "Playlists");
      const wide = (await notice(page).boundingBox()).height;
      await page.getByRole("textbox", { name: "Search" }).filter({ visible: true }).tap();
      await page.keyboard.type("lunar");
      await expect(page.locator(".TrackRow").filter({ visible: true }).first()).toBeInViewport();
      expect((await notice(page).boundingBox()).height).toBeLessThan(wide);
    });
  }

  for (const height of [640, 560]) {
    test(`at 360 x ${height} and 130 % text the message and the help fit, with every button in reach`, async ({ app, page }, testInfo) => {
      test.skip(testInfo.project.name !== "phone-390x844", "a phone's width");
      await page.setViewportSize({ width: 360, height });
      await start(app, page, { vpn: "on", phoneDownload: refusal });
      await page.evaluate(() => document.documentElement.style.setProperty("--text-scale", "1.3"));
      await shareRefused(page);
      const sideways = (sel) => page.evaluate((s) => [...document.querySelectorAll(s)].some((el) => el.scrollWidth > el.clientWidth + 1), sel);
      expect(await sideways("html, .NoticeBar, .NoticeBar *")).toBe(false);
      for (const name of ["Try now", "Stop", "Why?"]) {
        await press(page, name).scrollIntoViewIfNeeded();
        const box = await press(page, name).boundingBox();
        expect(box.x).toBeGreaterThanOrEqual(0);
        expect(box.x + box.width).toBeLessThanOrEqual(360);
        expect(box.height).toBeGreaterThanOrEqual(40);
        expect(
          await press(page, name).evaluate((el) => {
            const r = el.getBoundingClientRect();
            return el.contains(document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2));
          }),
          `${name} is on top`,
        ).toBe(true);
      }
      // The list above it keeps some room, and the tabs are where they were.
      expect((await page.locator(".Shell-main").boundingBox()).height).toBeGreaterThan(150);
      const tabs = await page.locator(".BottomTabs").boundingBox();
      expect(tabs.y + tabs.height).toBeLessThanOrEqual(height + 1);
      await press(page, "Why?").tap();
      await expect(help(page)).toBeVisible();
      await page.waitForTimeout(600);
      expect(await sideways(".RefusedHelp .Sheet-body, .RefusedHelp .Sheet-body *")).toBe(false);
      const update = help(page).getByRole("button", { name: "Update" });
      await update.scrollIntoViewIfNeeded();
      const box = await update.boundingBox();
      expect(box.y + box.height).toBeLessThanOrEqual(height);
    });
  }
});
