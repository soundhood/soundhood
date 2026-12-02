// Settings, Proton Drive on the phone: the old sync is off and nothing on the page can start it; "Check Proton
// Drive" with its progress, Cancel, every way it can fail, its result and Copy result, with the keyboard and at
// 130 percent text.
import { expect, test } from "./harness.mjs";
import { closeSettings, openSettings, settingRow, status } from "./ui.mjs";

const HELP = "Looks at the list of your files on Proton Drive and compares it with this phone. Nothing is copied or changed.";
const SEES = "Soundhood can see your files on Proton Drive.";
const PART = "Soundhood can see only part of your files on Proton Drive.";
const BLIND = "Soundhood cannot see the files your PC put on Proton Drive.";

const settings = (page) => page.locator(".SettingsSheet");
const checkRow = (page) => settingRow(page, "Check Proton Drive");
const button = (page, name) => settings(page).getByRole("button", { name, exact: true });
/** "Check" on the button; YouTube's Network check has one too, so its name says what it checks. */
const start = (page) => button(page, "Check Proton Drive");
const result = (page) => page.getByRole("dialog", { name: "Check Proton Drive" });
const errorRow = (page) => settings(page).locator(".ErrorRow");
const toast = (page, text) => page.locator(".Toast").filter({ hasText: text }).last();
const mock = (page, fn, arg) => page.evaluate(fn, arg);
const check = (page, name) => page.evaluate((n) => window.__soundhoodMock.check[n], name);
const progress = (page, stage, done = 0, total = 0) =>
  page.evaluate((p) => window.__soundhoodEmit("proton:check", p), { stage, done, total });
/** A number of the result by its group and its label. */
const number = (page, group, label) =>
  result(page)
    .locator("section", { has: page.locator("h3", { hasText: new RegExp(`^${group}$`) }) })
    .locator(".SettingRow", { has: page.locator(".SettingRow-label", { hasText: new RegExp(`^${label}$`) }) })
    .locator("> span");

/** Settings with a saved login, on Proton Drive. */
async function open(app, page, before = () => {}) {
  await page.addInitScript(() => (window.__soundhoodMock.proton = { bundled: true, connected: true, username: "tester@example.com" }));
  await page.addInitScript(before);
  await app.open();
  await openSettings(app, page);
  await app.settled("plugin:soundhood-ytdl|ytdlp_version");
  await checkRow(page).scrollIntoViewIfNeeded();
}

test.describe("phone layout (platform android)", { tag: "@phone" }, () => {
  test("the old sync is off: one line says so, and nothing on the page can start it", async ({ app, page }) => {
    await open(app, page);
    await expect(settingRow(page, "Sync")).toContainText("Sync is being rebuilt. Nothing is copied for now.");
    await expect(settingRow(page, "Sync").getByRole("button")).toHaveCount(0);
    for (const name of ["Sync now", "Get new", "Send new", "Syncing"]) await expect(page.getByRole("button", { name })).toHaveCount(0);
    await expect(settings(page)).not.toContainText("Last sync");
    // Every button of the group, the result's and the error's included: none of them asks for a sync.
    await start(page).tap();
    await result(page).getByRole("button", { name: "Done" }).tap();
    await button(page, "Show").tap();
    await result(page).getByRole("button", { name: "Done" }).tap();
    await mock(page, () => (window.__soundhoodMock.check.error = "refused"));
    await start(page).tap();
    await errorRow(page).getByRole("button", { name: "Retry" }).tap();
    await button(page, "Disconnect").tap();
    await expect(settings(page).getByRole("textbox", { name: "Password" })).toBeVisible();
    await expect(settings(page)).toContainText("Sync is being rebuilt. Nothing is copied for now.");
    const calls = await page.evaluate(() => window.__soundhoodIpc.calls.filter((c) => c.includes("proton")));
    expect([...new Set(calls)].sort()).toEqual(["proton_check", "proton_check_stop", "proton_logout", "proton_status"].map((c) => `plugin:soundhood-ytdl|${c}`));
  });

  test("without a login there is no check, and the login says that nothing is copied", async ({ app, page }) => {
    await app.open();
    await openSettings(app, page);
    await expect(settings(page).getByRole("button", { name: "Connect" })).toBeVisible();
    await expect(settingRow(page, "Connect")).toContainText("Sync is being rebuilt. Nothing is copied for now.");
    await expect(checkRow(page)).toHaveCount(0);
  });

  test("a check says how far it is and ends in its result", async ({ app, page }) => {
    await open(app, page, () => (window.__soundhoodMock.check.hold = true));
    await expect(checkRow(page)).toContainText(HELP);
    await expect(start(page)).toHaveText("Check");
    await start(page).tap();
    expect(await check(page, "calls")).toEqual([{ libraryDir: app.data.root }]);
    const help = checkRow(page).locator(".SettingRow-help");
    await expect(help).toHaveText(/^Reading the list on Proton Drive, \d+ s$/);
    // What waits for a login or an undo waits for it.
    await expect(button(page, "Disconnect")).toBeDisabled();
    await progress(page, "phone");
    await expect(help).toHaveText("Looking through this phone");
    await progress(page, "folders", 1, 3);
    await expect(help).toHaveText("Looking for a few folders by name");
    await progress(page, "songs", 120, 1992);
    await expect(help).toHaveText("Comparing 120 of 1992");
    // Read out once per stage, not with every number.
    await expect(help.getByRole("status")).toHaveText("Comparing");

    await mock(page, () => window.__soundhoodMock.check.finish());
    await expect(result(page).locator(".CheckMeaning")).toHaveText(SEES);
    await expect(number(page, "Songs", "On both")).toHaveText("2319");
    await expect(number(page, "Songs", "Of these with another size")).toHaveText("327");
    await expect(number(page, "Songs", "Only on Proton Drive")).toHaveText("73");
    await expect(number(page, "Songs", "Only on this phone")).toHaveText("12");
    await expect(number(page, "Songs with the same size", "Compared")).toHaveText("1992 of 1992");
    await expect(number(page, "Lyrics", "Only on Proton Drive")).toHaveText("761");
    await expect(number(page, "Playlists", "On both")).toHaveText("7");
    await expect(number(page, "The list", "Folders found by name")).toHaveText("3 of 3");
    await expect(number(page, "Time", "Reading the list")).toHaveText("2 min 10 s");
    await expect(number(page, "Time", "Comparing the songs")).toHaveText("1 min 4 s");
    await expect(result(page)).toContainText("Songs with another size: 327");
    await expect(result(page)).toContainText("One - A.m4a, Two - B.m4a, Three - C.m4a, Four - D.m4a, Five - E.m4a and 322 more");
    await expect(result(page)).toContainText("Empty on this phone (0 bytes): 1");
    await expect(result(page)).not.toContainText("tester@example.com");
    await result(page).getByRole("button", { name: "Done" }).tap();
    await expect(result(page)).toHaveCount(0);

    // It stays there to be shown again, and the log has the plain account of it.
    await expect(settingRow(page, "Last check")).toBeVisible();
    await button(page, "Show").tap();
    await expect(result(page).locator(".CheckMeaning")).toHaveText(SEES);
    await result(page).getByRole("button", { name: "Done" }).tap();
    await expect(status(page)).toHaveText("[proton] check: list: Exited, exit 0, 130 s, 2400 files");
    await expect(start(page)).toBeEnabled();
  });

  test("Cancel stops it; a double tap on Check does not", async ({ app, page }) => {
    await open(app, page, () => (window.__soundhoodMock.check.hold = true));
    await start(page).dblclick();
    await expect(button(page, "Cancel")).toBeVisible();
    expect([(await check(page, "calls")).length, await check(page, "stops")]).toEqual([1, 0]);
    await page.waitForTimeout(450);
    await button(page, "Cancel").tap();
    await expect(toast(page, "Check stopped")).toBeVisible();
    await expect(checkRow(page)).toContainText(HELP);
    await expect(result(page)).toHaveCount(0);
    await expect(errorRow(page)).toHaveCount(0);
    expect(await check(page, "stops")).toBe(1);
  });

  test("Cancel says it is stopping until the host has stopped", async ({ app, page }) => {
    await open(app, page, () => {
      const c = window.__soundhoodMock.check;
      c.hold = true;
      // rclone takes a moment to end.
      c.stopped = { ...c.outcome, report: { ...c.outcome.report, hashed: { ...c.outcome.report.hashed, same: 118, stopped: true } } };
    });
    await start(page).tap();
    await progress(page, "songs", 120, 1992);
    await page.waitForTimeout(450);
    await mock(page, () => {
      const c = window.__soundhoodMock.check;
      const end = c.finish;
      c.finish = (o) => setTimeout(() => end(o), 600);
    });
    await button(page, "Cancel").tap();
    await expect(button(page, "Stopping")).toBeDisabled();
    // What was found until then is kept.
    await expect(result(page)).toContainText("You stopped it before every song was compared.");
    await expect(number(page, "Songs with the same size", "Compared")).toHaveText("120 of 1992");
    await expect(number(page, "Songs", "On both")).toHaveText("2319");
  });

  test("a Cancel that does nothing can be pressed again", async ({ app, page }) => {
    await page.clock.install();
    await open(app, page, () => Object.assign(window.__soundhoodMock.check, { hold: true, stopError: "no" }));
    await start(page).tap();
    await page.clock.runFor(450);
    // The host refuses it: at once.
    await button(page, "Cancel").tap();
    await expect(button(page, "Cancel")).toBeEnabled();
    // It is taken and lost: after 15 seconds, longer than rclone is given to end.
    await mock(page, () => Object.assign(window.__soundhoodMock.check, { stopError: "", stopLost: true }));
    await button(page, "Cancel").tap();
    await expect(button(page, "Stopping")).toBeDisabled();
    await page.clock.runFor(14_000);
    await expect(button(page, "Stopping")).toBeDisabled();
    await page.clock.runFor(1500);
    await expect(button(page, "Cancel")).toBeEnabled();
    await mock(page, () => (window.__soundhoodMock.check.stopLost = false));
    await button(page, "Cancel").tap();
    await expect(toast(page, "Check stopped")).toBeVisible();
    await expect(start(page)).toBeEnabled();
    expect(await check(page, "stops")).toBe(3);
    // The wait of one check is not the next one's.
    await start(page).tap();
    await page.clock.runFor(450);
    await mock(page, () => (window.__soundhoodMock.check.stopLost = true));
    await page.clock.runFor(10_000);
    await button(page, "Cancel").tap();
    await page.clock.runFor(10_000);
    await expect(button(page, "Stopping")).toBeDisabled();
  });

  test("a page that is loaded again ends the check it cannot see, and checks anew", async ({ app, page }) => {
    await open(app, page, () => (window.__soundhoodMock.check.going = true));
    expect(await check(page, "stops")).toBe(1);
    await start(page).tap();
    await expect(result(page).locator(".CheckMeaning")).toHaveText(SEES);
  });

  test("a page that is loaded again says so while the check before still ends", async ({ app, page }) => {
    await open(app, page, () => Object.assign(window.__soundhoodMock.check, { going: true, stopLost: true }));
    await start(page).tap();
    await expect(errorRow(page)).toContainText("The check before is still ending. Try again in a moment.");
    await mock(page, () => (window.__soundhoodMock.check.going = false));
    await errorRow(page).getByRole("button", { name: "Retry" }).tap();
    await expect(result(page).locator(".CheckMeaning")).toHaveText(SEES);
    await expect(errorRow(page)).toHaveCount(0);
  });

  const STATES = {
    login: "Proton Drive needs you to log in again.",
    check: "Proton asks for a check that this app cannot show. Turn off the VPN or hidden IP, then try again.",
    busy: "Proton Drive is busy. Try again later.",
    offline: "No Wi-Fi or no internet.",
    changed: "Proton Drive has changed and this version cannot read it. Your music is safe. Update Soundhood.",
    engine: "This build has no sync engine.",
    silent: "Proton Drive sent nothing for 10 minutes, so the check was stopped.",
    taken: "Proton Drive is in use already. Try again when that has ended.",
    phone: "The music folder on this phone could not be read.",
  };
  for (const [state, text] of Object.entries(STATES)) {
    test(`failed, ${state}: an error row in plain words with Copy log and Retry`, async ({ app, page }) => {
      await open(app, page);
      await page.evaluate((s) => {
        window.__soundhoodMock.check.outcome = { state: s, report: null, listMs: 3000, log: ["422 POST (address) reason"] };
      }, state);
      await start(page).tap();
      await expect(errorRow(page)).toContainText("The check did not work");
      await expect(errorRow(page)).toContainText(text);
      await expect(errorRow(page).getByRole("button", { name: "Copy log" })).toBeVisible();
      await expect(result(page)).toHaveCount(0);
      await expect(settingRow(page, "Last check")).toHaveCount(0);
      await expect(status(page)).toHaveText("[proton] check: 422 POST (address) reason");
      // Retry checks again, and a good one takes the row away.
      await page.evaluate(() => {
        const c = window.__soundhoodMock.check;
        c.outcome = { state: "", report: null, listMs: 0, log: [] };
        c.outcome.state = "notfound";
      });
      await errorRow(page).getByRole("button", { name: "Retry" }).tap();
      await expect(errorRow(page)).toHaveCount(0);
      await expect(result(page)).toBeVisible();
    });
  }

  test("a login Proton refused brings the login form back", async ({ app, page }) => {
    await open(app, page);
    await mock(page, () => {
      const m = window.__soundhoodMock;
      m.check.outcome = { state: "login", report: null, listMs: 0, log: [] };
      m.proton = { bundled: true, connected: false, username: "tester@example.com" };
    });
    await start(page).tap();
    await expect(errorRow(page)).toContainText(STATES.login);
    await expect(button(page, "Connect")).toBeEnabled();
    await expect(checkRow(page)).toHaveCount(0);
  });

  test("the music folder not found, folders not found by name and a list that is not whole", async ({ app, page }) => {
    await open(app, page);
    await mock(page, () => {
      const c = window.__soundhoodMock.check;
      window.__whole = c.outcome;
      c.outcome = { state: "notfound", report: null, listMs: 12_400, log: [] };
    });
    await start(page).tap();
    await expect(result(page).locator(".CheckMeaning")).toHaveText(BLIND);
    await expect(result(page)).toContainText("The Music folder was not found on Proton Drive.");
    await expect(number(page, "Time", "Reading the list")).toHaveText("12 s");
    await result(page).getByRole("button", { name: "Done" }).tap();

    await mock(page, () => {
      const r = window.__whole.report;
      const folders = { tested: 3, found: 1, missing: { count: 2, names: ["Chill", "Gym"] } };
      window.__soundhoodMock.check.outcome = { ...window.__whole, report: { ...r, folders } };
    });
    await start(page).tap();
    await expect(result(page).locator(".CheckMeaning")).toHaveText(PART);
    await expect(result(page)).toContainText("2 of 3 folders were not found by name, although the list shows them.");
    await expect(result(page)).toContainText("Folders not found by name: 2");
    await result(page).getByRole("button", { name: "Done" }).tap();

    await mock(page, () => {
      const folders = { tested: 0, found: 0, missing: { count: 0, names: [] } };
      window.__soundhoodMock.check.outcome = { ...window.__whole, state: "busy", report: { ...window.__whole.report, folders, partial: true } };
    });
    await start(page).tap();
    await expect(result(page).locator(".CheckMeaning")).toHaveText(PART);
    await expect(result(page)).toContainText("The list is not whole. The numbers are too low, and what is only on this phone is not known. Proton Drive is busy. Try again later.");
    await expect(number(page, "Songs", "Only on Proton Drive")).toHaveText("73");
    await expect(result(page)).not.toContainText("Only on this phone");
    await expect(result(page)).not.toContainText("Songs only on this phone");
    await expect(number(page, "The list", "Folders found by name")).toHaveText("None looked for");
  });

  test("lines that could not be read and names Soundhood cannot use", async ({ app, page }) => {
    await open(app, page);
    await mock(page, () => {
      const c = window.__soundhoodMock.check;
      const unusable = { count: 2, names: ["AC\\DC.m4a", "A:B.m4a"] };
      c.outcome = { ...c.outcome, report: { ...c.outcome.report, badLines: 3, unusable } };
    });
    await start(page).tap();
    await expect(result(page).locator(".CheckMeaning")).toHaveText(PART);
    await expect(result(page)).toContainText("3 lines of the list could not be read, so up to 3 files are missing from the numbers.");
    await expect(result(page)).toContainText("2 files on Proton Drive have names that Soundhood cannot use. They are not in the other numbers.");
    await expect(result(page)).toContainText("Names on Proton Drive that Soundhood cannot use: 2");
    await expect(result(page)).toContainText("AC\\DC.m4a, A:B.m4a");
  });

  test("Copy result copies the numbers and a few names, and no account", async ({ app, page }) => {
    await open(app, page);
    await page.evaluate(() => {
      window.__copied = [];
      navigator.clipboard.writeText = async (t) => void window.__copied.push(t);
    });
    await start(page).tap();
    await result(page).getByRole("button", { name: "Copy result" }).tap();
    await expect(toast(page, "Result copied")).toBeVisible();
    const text = await page.evaluate(() => window.__copied[0]);
    expect(text).toMatch(/^Check Proton Drive, .+\n/);
    expect(text).toContain(`\n${SEES}\n\nSongs\nOn both: 2319\n`);
    expect(text).toContain("Compared: 1992 of 1992\nThe same: 1990\nDifferent inside: 2\n");
    expect(text).toContain("Songs only on Proton Drive: 73\nNew - F.m4a and 72 more\n");
    for (const gone of ["tester", "example.com", app.data.root, "undefined"]) expect(text).not.toContain(gone);
    // A clipboard that refuses says what to do by hand.
    await page.evaluate(() => {
      navigator.clipboard.writeText = () => Promise.reject(new Error("denied"));
      document.execCommand = () => false;
    });
    await result(page).getByRole("button", { name: "Copy result" }).tap();
    await expect(toast(page, "Copy failed: long-press the result to select it")).toBeVisible();
  });

  test("Settings closed meanwhile: a toast says it is done, and the result waits in Settings", async ({ app, page }) => {
    await open(app, page, () => (window.__soundhoodMock.check.hold = true));
    await start(page).tap();
    await closeSettings(page);
    await mock(page, () => window.__soundhoodMock.check.finish());
    await expect(toast(page, "Proton Drive is checked. The result is in Settings.")).toBeVisible();
    await openSettings(app, page);
    await expect(result(page)).toHaveCount(0);
    await button(page, "Show").tap();
    await expect(result(page).locator(".CheckMeaning")).toHaveText(SEES);
  });

  test("with the keyboard: Enter starts, Enter cancels, and the result has the focus and gives it back", async ({ app, page }) => {
    await open(app, page, () => (window.__soundhoodMock.check.hold = true));
    await start(page).focus();
    await page.keyboard.press("Enter");
    await expect(button(page, "Cancel")).toBeFocused();
    await page.waitForTimeout(450);
    await page.keyboard.press("Enter");
    await expect(start(page)).toBeVisible();
    await expect(start(page)).toBeEnabled();
    await start(page).focus();
    await page.keyboard.press("Enter");
    await mock(page, () => window.__soundhoodMock.check.finish());
    await expect(result(page)).toBeVisible();
    const inside = () => result(page).evaluate((d) => d.contains(document.activeElement));
    await expect.poll(inside).toBe(true);
    for (let i = 0; i < 6; i++) {
      await page.keyboard.press("Tab");
      expect(await inside()).toBe(true);
    }
    await page.keyboard.press("Escape");
    await expect(result(page)).toHaveCount(0);
    await expect(settings(page)).toBeVisible();
    expect(await settings(page).evaluate((d) => d.contains(document.activeElement))).toBe(true);
  });

  test("at 130 percent text nothing is cut off or pushed out", async ({ app, page }) => {
    await open(app, page, () => {
      window.__soundhoodMock.store.set("text_scale", 1.3);
      window.__soundhoodMock.check.hold = true;
    });
    const fits = (locator) =>
      locator.evaluate((box) => {
        const edge = box.getBoundingClientRect();
        return [...box.querySelectorAll(".SettingRow, .SettingRow *, p")].every((el) => {
          const r = el.getBoundingClientRect();
          return r.width === 0 || (r.left >= edge.left - 1 && r.right <= edge.right + 1);
        });
      });
    await start(page).tap();
    await progress(page, "songs", 1992, 1992);
    expect(await fits(checkRow(page))).toBe(true);
    // The numbers are never drawn over the button.
    const [text, stop] = [await checkRow(page).locator(".SettingRow-help").boundingBox(), await button(page, "Cancel").boundingBox()];
    expect(text.x + text.width).toBeLessThanOrEqual(stop.x + 1);
    await mock(page, () => window.__soundhoodMock.check.finish());
    await expect(result(page)).toBeVisible();
    expect(await fits(result(page))).toBe(true);
    await expect(result(page).getByRole("button", { name: "Copy result" })).toBeInViewport({ ratio: 1 });
    await expect(result(page).getByRole("button", { name: "Done" })).toBeInViewport({ ratio: 1 });
  });
});

test.describe("desktop layout (platform windows)", { tag: "@desktop" }, () => {
  test("the PC has no Proton Drive settings and asks the plugin for nothing", async ({ app, page }) => {
    await app.open();
    await openSettings(app, page);
    await expect(settings(page)).not.toContainText("Check Proton Drive");
    expect(await page.evaluate(() => window.__soundhoodIpc.calls.filter((c) => c.includes("proton")))).toEqual([]);
  });
});
