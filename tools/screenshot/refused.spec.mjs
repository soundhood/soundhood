// A download YouTube turned away (docs/SCREENS.md, "When YouTube refuses a download") on the mocked UI: what the user sees
// with a VPN on, off and unknown; the VPN that goes off; Try now, Stop, three tries; the queue that waits behind it and a
// link added meanwhile; what is not locked and what the next try waits for; Settings and Links waiting; the app closed
// and opened again; the keyboard, the screen reader and the help. On the phone: a share, a refusal that comes as a
// rejection, the page asleep and awake, Cancel. The waiting itself, with a fake clock: app/src/lib/refusedWait.test.ts.
import { expect, test } from "./harness.mjs";
import { closeSettings, openPlaylist, openSettings, row, settingRow } from "./ui.mjs";

const VIDEO = "https://www.youtube.com/watch?v=AbCdEfGhIjK";
const [A, B, C] = ["aaaaaaaaaaa", "bbbbbbbbbbb", "ccccccccccc"].map((id) => `https://www.youtube.com/watch?v=${id}`);
const LINE = "ERROR: [youtube] AbCdEfGhIjK: Sign in to confirm you\u2019re not a bot. Use --cookies-from-browser or --cookies for the authentication";
const TITLE = "YouTube refused the download";
const VPN_ON = "Your VPN is on, and YouTube often refuses VPN addresses. Turn it off and the download goes on by itself, or wait: next try in 15 minutes.";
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
    await started(page, 2);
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
    // Off for one look only.
    await page.evaluate(() => {
      const m = window.__soundhoodMock;
      m.vpn = "off";
      const seen = m.vpnLooks;
      const t = setInterval(() => {
        if (m.vpnLooks === seen) return;
        clearInterval(t);
        m.vpn = "on";
      }, 20);
    });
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
    // C is refused and removed: the wait is over.
    await refuse(page);
    await expect(links.locator(".ErrorRow")).toContainText(TITLE);
    await rows.nth(0).getByRole("button", { name: "Remove from the list" }).click();
    await expect(links.locator(".ErrorRow")).toHaveCount(0);
    await later(page, 60 * MINUTE);
    await stays(page, 3);
  });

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
    await expect(toast(page, "Queue stopped: YouTube refused the download")).toBeVisible();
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
    await expect(toast(page, "Queue stopped: YouTube refused the download")).toBeVisible();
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
    await expect(help(page)).toContainText("YouTube thinks this connection may be a robot. Many people share one VPN address");
    await expect(help(page)).toContainText("leave out only the downloader");
    await expect(help(page)).toContainText("YouTube and your internet provider then see your home address for downloads.");
    await expect(help(page)).toContainText("An old downloader can be refused too.");
    const path = await page.evaluate(() => window.__soundhoodMock.downloaderPath);
    await expect(help(page).locator("code")).toHaveText(path);
    await help(page).getByRole("button", { name: "Copy", exact: true }).click();
    await expect(toast(page, "Path copied")).toBeVisible();
    expect(await page.evaluate(() => window.__copied)).toEqual([path]);
    // It goes on behind the help.
    await setMock(page, { vpn: "off" });
    await started(page, 2);
    await expect(help(page)).toBeVisible();
    // The path is shown only: it is in no log.
    await help(page).getByRole("button", { name: "Close", exact: true }).click();
    await openSettings(app, page);
    await sheet(page).getByRole("button", { name: /^View log/ }).click();
    await expect(page.locator(".LogText")).not.toContainText("yt-dlp.exe");
  });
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
    await expect(notice(page).locator(".NoticeBar-detail")).toHaveText(VPN_ON);
    await expect(page.locator(".Toast").filter({ hasText: /failed|stopped/i })).toHaveCount(0);
    expect(await queueOf(page)).toMatchObject([{ url: VIDEO, target: "Downloads" }]);
    await setMock(page, { vpn: "off", phoneDownload: { exitCode: 0, files: [app.data.tracks[1].path], log: "" } });
    await started(page, 2);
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
    await press(page, "Try now").tap();
    await started(page, 2);
    await page.evaluate((line) => window.__soundhoodMock.pluginEvent("progress", { id: "x", progress: -1, line }), LINE);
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
