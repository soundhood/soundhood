// Choosing the music folder, in Settings and in the first-launch setup: one button on every device (the
// PC's folder picker, Android's own on the phone), the folder in use picked again, a picker closed,
// refused or missing, a second press, and on the phone the path, typed, hidden until asked for. The
// pictures are those of settings.spec and onboarding.spec; what Android's answer becomes is tested in Rust
// (plugins/soundhood-ytdl/src/folder.rs).
import { expect, test } from "./harness.mjs";
import { closeSettings, goTo, openPlaylist, openSettings, settingRow } from "./ui.mjs";

const beforeLoad = (page, fn, arg) => page.addInitScript(fn, arg);
const setMock = (page, values) => page.evaluate((v) => Object.assign(window.__soundhoodMock, v), values);
const picks = (page) => page.evaluate(() => window.__soundhoodMock.picks);
const storeOf = (page) => page.evaluate(() => Object.fromEntries(window.__soundhoodMock.store));
const scans = (page) => page.evaluate(() => window.__soundhoodMock.scans);
const calls = (page, cmd) => page.evaluate((c) => window.__soundhoodIpc.calls.filter((x) => x === c).length, cmd);
const setup = (page) => page.locator(".Onboarding");
const folderRow = (page) => settingRow(page, "Music folder");
const folderLine = (page) => folderRow(page).locator(".SettingRow-help");
const toast = (page, text) => page.locator(".Toast").filter({ hasText: text });
const button = (scope, name) => scope.getByRole("button", { name, exact: true });
const pathField = (scope) => scope.getByRole("textbox", { name: "Music folder path" });

const PHONE_MUSIC = "/storage/emulated/0/Music";
const OTHER = "/storage/emulated/0/Some/Folder";
const BROKEN = "/storage/emulated/0/Broken";
const UNREAD = "Can't read that folder.";
const UNCHANGED = `${UNREAD} Your music folder was not changed.`;
const NOT_ON_PHONE = { why: "Soundhood can only use a folder that is stored on this phone.", typePath: false };
const NO_PICKER = { why: "This phone has no folder picker. Type the path of your music folder.", typePath: true };

/** A new install (nothing stored) with the setup on its folder step. */
async function newInstall(app, page, mock = {}) {
  await beforeLoad(
    page,
    (values) => {
      window.__soundhoodMock.store.clear();
      Object.assign(window.__soundhoodMock, values);
    },
    mock,
  );
  await app.open({ until: "platform" });
  await expect(setup(page)).toContainText("Step 1 of 3");
}

/** The library on screen holds so many songs (Folders, All songs). */
async function songsShown(page, count) {
  if (await page.locator(".SettingsSheet").count()) await closeSettings(page);
  await goTo(page, "Folders");
  await expect(page.locator(".ListRow", { hasText: "All songs" }).filter({ visible: true })).toContainText(`${count} songs`);
}

/** Tabs until the control has the keyboard (at most 40 stops). */
async function tabTo(page, locator) {
  for (let i = 0; i < 40; i++) {
    await page.keyboard.press("Tab");
    if (await locator.evaluate((el) => el === document.activeElement)) return;
  }
  throw new Error("Tab never reached it");
}

test.describe("on every device", { tag: ["@desktop", "@phone"] }, () => {
  test("Settings: Change opens the picker and takes the folder", async ({ app, page }) => {
    await app.open();
    await openPlaylist(page, "Late Night");
    await openSettings(app, page);
    await setMock(page, { pickFolder: OTHER });
    await button(folderRow(page), "Change").click();
    await expect(folderLine(page)).toHaveText(OTHER);
    expect((await storeOf(page)).library_dir).toBe(OTHER);
    await expect.poll(() => calls(page, "list_playlists")).toBe(2);
    expect(await picks(page)).toHaveLength(1);
    // Another library: the list that was open is the old one's.
    await expect(page.locator(".ScreenHeader h1").first()).not.toHaveText("Late Night");
  });

  test("Settings: the folder in use, picked again, is only read again", async ({ app, page }) => {
    await app.open();
    await openPlaylist(page, "Late Night");
    await openSettings(app, page);
    const before = await storeOf(page);
    const scans = await calls(page, "scan_music_folder");
    const stores = await calls(page, "plugin:store|set");
    await setMock(page, { pickFolder: `${app.data.root}/` });
    await button(folderRow(page), "Change").click();
    await expect.poll(() => calls(page, "scan_music_folder")).toBe(scans + 1);
    await app.settled();
    await expect(folderLine(page)).toHaveText(app.data.root);
    expect(await storeOf(page)).toEqual(before);
    expect(await calls(page, "plugin:store|set")).toBe(stores);
    await expect(page.locator(".ScreenHeader h1").first(), "the open list stays open").toHaveText("Late Night");
  });

  test("Settings: a picker that is closed changes nothing and says nothing", async ({ app, page }) => {
    await app.open();
    await openSettings(app, page);
    const before = await storeOf(page);
    const scans = await calls(page, "scan_music_folder");
    await button(folderRow(page), "Change").click();
    await expect.poll(async () => (await picks(page)).length).toBe(1);
    await app.settled();
    await expect(folderLine(page)).toHaveText(app.data.root);
    expect(await storeOf(page)).toEqual(before);
    expect(await calls(page, "scan_music_folder")).toBe(scans);
    await expect(page.locator(".Toast")).toHaveCount(0);
    await expect(pathField(folderRow(page))).toHaveCount(0);
  });

  test("Settings: a second press while the picker is open does nothing", async ({ app, page }) => {
    await app.open();
    await openSettings(app, page);
    await setMock(page, { pickFolder: OTHER, delay: { "plugin:dialog|open": 600, "plugin:soundhood-ytdl|pick_folder": 600 } });
    const change = button(folderRow(page), "Change");
    await change.click();
    await change.click();
    await change.press("Enter");
    await expect(folderLine(page)).toHaveText(OTHER);
    expect(await picks(page)).toHaveLength(1);
    // It opens again once it has answered.
    await change.click();
    await expect.poll(async () => (await picks(page)).length).toBe(2);
  });

  test("Settings without a folder: the button says Choose", async ({ app, page }) => {
    await beforeLoad(page, () => {
      window.__soundhoodMock.store.delete("library_dir");
      window.__soundhoodMock.store.set("onboarding_done", true);
    });
    await app.open({ until: "platform" });
    await openSettings(app, page);
    await expect(folderLine(page)).toHaveText("None chosen yet");
    await setMock(page, { pickFolder: app.data.root });
    await button(folderRow(page), "Choose").click();
    await expect(folderLine(page)).toHaveText(app.data.root);
    await expect(button(folderRow(page), "Change")).toBeVisible();
  });

  test("setup: the folder button takes a folder, then offers another", async ({ app, page }) => {
    await newInstall(app, page, { pickFolder: OTHER });
    await button(setup(page), "Choose folder").click();
    await expect(setup(page).locator(".Onboarding-progress")).toHaveText(`50 songs in ${OTHER}`);
    expect((await storeOf(page)).library_dir).toBe(OTHER);
    await expect(button(setup(page), "Next")).toBeEnabled();
    const scans = await calls(page, "scan_music_folder");
    await button(setup(page), "Choose another folder").click();
    await expect.poll(() => calls(page, "scan_music_folder"), "the same folder is read again").toBe(scans + 1);
    await expect(setup(page).locator(".Onboarding-progress")).toHaveText(`50 songs in ${OTHER}`);
  });

  test("setup: a picker that is closed leaves the step as it was", async ({ app, page }) => {
    await newInstall(app, page);
    await button(setup(page), "Choose folder").click();
    await expect.poll(async () => (await picks(page)).length).toBe(1);
    await app.settled();
    await expect(button(setup(page), "Choose folder")).toBeEnabled();
    await expect(button(setup(page), "Next")).toBeDisabled();
    await expect(setup(page).locator(".Onboarding-progress")).toHaveCount(0);
    await expect(page.locator(".Toast")).toHaveCount(0);
    expect((await storeOf(page)).library_dir).toBeUndefined();
  });
});

test.describe("a folder that cannot be read", { tag: ["@desktop", "@phone"] }, () => {
  test("Settings, picked: the old folder, its songs and the open playlist stay, in the store too", async ({ app, page }) => {
    await app.open();
    await openPlaylist(page, "Late Night");
    const rows = await page.locator(".TrackRow").count();
    expect(rows).toBeGreaterThan(0);
    await openSettings(app, page);
    const before = await storeOf(page);
    await setMock(page, { pickFolder: BROKEN, unreadable: [BROKEN] });
    await button(folderRow(page), "Change").click();
    await expect(toast(page, UNCHANGED)).toBeVisible();
    await expect(folderLine(page)).toHaveText(app.data.root);
    await app.settled();
    expect(await storeOf(page)).toEqual(before);
    await closeSettings(page);
    await expect(page.locator(".ScreenHeader h1").first()).toHaveText("Late Night");
    expect(await page.locator(".TrackRow").count()).toBe(rows);
    await songsShown(page, 50);
  });

  test("setup, picked: Next stays off, nothing is stored, and another folder can be chosen", async ({ app, page }) => {
    await newInstall(app, page, { pickFolder: BROKEN, unreadable: [BROKEN] });
    const before = await storeOf(page);
    await button(setup(page), "Choose folder").click();
    await expect(toast(page, UNREAD)).toHaveText(UNREAD);
    await expect(button(setup(page), "Next")).toBeDisabled();
    await expect(button(setup(page), "Choose folder")).toBeEnabled();
    await expect(setup(page).locator(".Onboarding-progress")).toHaveCount(0);
    expect(await storeOf(page)).toEqual(before);
    await setMock(page, { pickFolder: OTHER });
    await button(setup(page), "Choose folder").click();
    await expect(setup(page).locator(".Onboarding-progress")).toHaveText(`50 songs in ${OTHER}`);
    await expect(button(setup(page), "Next")).toBeEnabled();
    // A broken one after it changes nothing either.
    await setMock(page, { pickFolder: BROKEN });
    await button(setup(page), "Choose another folder").click();
    await expect(toast(page, UNCHANGED)).toBeVisible();
    await expect(setup(page).locator(".Onboarding-progress")).toHaveText(`50 songs in ${OTHER}`);
    expect((await storeOf(page)).library_dir).toBe(OTHER);
  });

  test("the folder is remembered once it was read; both screens say what is being read, and Next does not wait", async ({ app, page }) => {
    await newInstall(app, page, { pickFolder: OTHER, delay: { scan_music_folder: 900 } });
    await button(setup(page), "Choose folder").click();
    await expect(setup(page).locator(".Onboarding-progress")).toHaveText(`Reading ${OTHER}`);
    expect((await storeOf(page)).library_dir).toBeUndefined();
    await button(setup(page), "Next").click();
    await expect(setup(page)).toContainText("Step 2 of 3");
    await expect.poll(async () => (await storeOf(page)).library_dir).toBe(OTHER);
    await button(setup(page), "Next").click();
    await button(setup(page), "Done").click();
    await openSettings(app, page);
    await setMock(page, { pickFolder: app.data.root });
    await button(folderRow(page), "Change").click();
    await expect(folderLine(page)).toHaveText(`Reading ${app.data.root}`);
    expect((await storeOf(page)).library_dir).toBe(OTHER);
    await expect(folderLine(page)).toHaveText(app.data.root);
    await expect.poll(async () => (await storeOf(page)).library_dir).toBe(app.data.root);
  });

  test("the last folder chosen counts, also when it is the one in use", async ({ app, page }) => {
    await app.open();
    await openSettings(app, page);
    await setMock(page, { pickFolder: OTHER, songsIn: { [OTHER]: 7 }, delay: { scan_music_folder: 900 } });
    await button(folderRow(page), "Change").click();
    await expect.poll(() => scans(page)).toContain(OTHER);
    await setMock(page, { pickFolder: app.data.root, delay: {} });
    await button(folderRow(page), "Change").click();
    await expect(folderLine(page)).toHaveText(app.data.root);
    await page.waitForTimeout(1200);
    await expect(folderLine(page)).toHaveText(app.data.root);
    expect((await storeOf(page)).library_dir).toBe(app.data.root);
    await songsShown(page, 50);
  });

  test("the test library switched off while the folder before it cannot be read: that folder stays remembered", async ({ app, page }) => {
    await beforeLoad(
      page,
      (broken) => {
        const m = window.__soundhoodMock;
        m.store.set("library_dir", m.fixtureRoot);
        m.store.set("fixture_root", m.fixtureRoot);
        m.store.set("real_library_dir", broken);
        m.store.set("dev_mode", true);
        m.unreadable = [broken];
      },
      BROKEN,
    );
    await app.open();
    await openSettings(app, page);
    const testLibrary = page.locator(".SettingsSheet").getByRole("switch", { name: "Test library" });
    await testLibrary.click();
    await expect(toast(page, UNCHANGED)).toBeVisible();
    await expect(folderLine(page)).toHaveText("test library");
    expect((await storeOf(page)).real_library_dir).toBe(BROKEN);
    await setMock(page, { unreadable: [] });
    await testLibrary.click();
    await expect(folderLine(page)).toHaveText(BROKEN);
    await expect.poll(async () => (await storeOf(page)).real_library_dir).toBe("");
  });
});

test.describe("a read of the old folder that ends after another was chosen", { tag: ["@desktop", "@phone"] }, () => {
  /** Takes OTHER (7 songs); its songs and playlists stay when the old folder's slow read ends. */
  async function otherStays(app, page, wait = 1300) {
    await setMock(page, { pickFolder: OTHER, songsIn: { [OTHER]: 7 }, delay: {} });
    const lists = await calls(page, "list_playlists");
    await button(folderRow(page), "Change").click();
    await expect(folderLine(page)).toHaveText(OTHER);
    await page.waitForTimeout(wait);
    expect(await toast(page, "Auto-load").count()).toBe(0);
    await app.settled();
    expect(await calls(page, "list_playlists"), "only the new folder's playlists are read").toBe(lists + 1);
    await expect(folderLine(page)).toHaveText(OTHER);
    expect((await storeOf(page)).library_dir).toBe(OTHER);
    await expect(settingRow(page, "Undo last change")).toContainText("Nothing to undo");
    await songsShown(page, 7);
  }

  test("the read made when the app starts", async ({ app, page }) => {
    await beforeLoad(page, () => (window.__soundhoodMock.delay = { scan_music_folder: 2500 }));
    await app.open({ until: "scan_music_folder" });
    await openSettings(app, page);
    await otherStays(app, page, 2700);
    expect(await scans(page)).toEqual([app.data.root, OTHER]);
  });

  test("the start's read of a folder that cannot be read says nothing then", async ({ app, page }) => {
    await beforeLoad(page, () => {
      const m = window.__soundhoodMock;
      m.unreadable = [m.store.get("library_dir")];
      m.delay = { scan_music_folder: 2500 };
    });
    await app.open({ until: "scan_music_folder" });
    await openSettings(app, page);
    await otherStays(app, page, 2700);
  });

  test("a rescan", async ({ app, page }) => {
    await app.open();
    await openSettings(app, page);
    await setMock(page, { delay: { scan_music_folder: 900 } });
    await button(settingRow(page, "Rescan"), "Rescan").click();
    await otherStays(app, page);
  });

  test("the read after an undo", async ({ app, page }) => {
    await app.open();
    await openSettings(app, page);
    await button(settingRow(page, "Make playlists from folders"), "Make").click();
    const undo = button(settingRow(page, "Undo last change"), "Undo");
    await expect(undo).toBeEnabled();
    await app.settled();
    await setMock(page, { delay: { scan_music_folder: 900 } });
    await undo.click();
    await expect.poll(() => scans(page)).toHaveLength(2);
    await otherStays(app, page);
  });
});

test.describe("a read of the old folder that ends after another was chosen (the phone)", { tag: "@phone" }, () => {
  test("the read after a download: its song joins the playlist of the folder it was for, the new folder stays on screen", async ({ app, page }) => {
    await beforeLoad(page, () => (window.__soundhoodMock.holdPhoneDownload = true));
    await app.open();
    expect(await page.evaluate(() => window.__soundhoodShare("https://www.youtube.com/watch?v=AAAAAAAAAAA"))).toBe(true);
    const where = page.getByRole("dialog", { name: "Where should this go?" });
    await where.getByRole("combobox", { name: "Playlists" }).tap();
    await page.getByRole("option", { name: "Focus" }).tap();
    await page.keyboard.press("Escape");
    await where.getByRole("button", { name: "Download", exact: true }).tap();
    await expect.poll(() => page.evaluate(() => window.__soundhoodMock.downloads.length)).toBe(1);
    await openSettings(app, page);
    await setMock(page, { delay: { scan_music_folder: 900 } });
    await page.evaluate((file) => {
      const m = window.__soundhoodMock;
      m.phoneDownload = { exitCode: 0, files: [file], log: "" };
      m.finishPhoneDownload();
    }, app.data.tracks[2].path);
    await expect.poll(() => scans(page)).toHaveLength(2);
    await setMock(page, { pickFolder: OTHER, songsIn: { [OTHER]: 7 }, delay: {} });
    await button(folderRow(page), "Change").tap();
    await expect(folderLine(page)).toHaveText(OTHER);
    await expect.poll(() => page.evaluate(() => window.__soundhoodMock.history.map((h) => h.summary.label))).toEqual(["Added 1 track to Focus"]);
    await app.settled();
    await expect(folderLine(page)).toHaveText(OTHER);
    await expect(settingRow(page, "Undo last change")).toContainText("Nothing to undo");
    await songsShown(page, 7);
  });
});

test.describe("the PC is as it was", { tag: "@desktop" }, () => {
  test("a folder whose name ends with a space is refused, as on the phone: the app would open another", async ({ app, page }) => {
    await app.open();
    await openSettings(app, page);
    await setMock(page, { pickFolder: "/home/me/Music " });
    await button(folderRow(page), "Change").click();
    await expect(toast(page, "The folder's name ends with a space. Rename it, then choose it again.")).toBeVisible();
    await expect(folderLine(page)).toHaveText(app.data.root);
    expect(await scans(page)).toEqual([app.data.root]);
  });

  test("no path field and no phone command, in Settings or the setup", async ({ app, page }) => {
    await app.open();
    await openSettings(app, page);
    await setMock(page, { pickFolder: "C:/Music/Other" });
    await expect(folderRow(page).getByRole("button")).toHaveCount(1);
    await expect(folderRow(page).getByRole("textbox")).toHaveCount(0);
    await button(folderRow(page), "Change").click();
    await expect(folderLine(page)).toHaveText("C:/Music/Other");
    expect(await calls(page, "plugin:dialog|open")).toBe(1);
    expect(await calls(page, "plugin:soundhood-ytdl|pick_folder")).toBe(0);
    expect(await picks(page), "the PC's picker opens where it was last").toEqual([""]);
    await expect(page.locator("body")).not.toContainText("Type the path instead");
  });

  test("the setup offers the folder an earlier version remembered", async ({ app, page }) => {
    await beforeLoad(page, () => {
      window.__soundhoodMock.store.delete("library_dir");
      window.__soundhoodMock.store.set("real_library_dir", "C:/Music/Earlier");
    });
    await app.open({ until: "platform" });
    await expect(setup(page)).toContainText("Step 1 of 1");
    await expect(setup(page)).not.toContainText("Type the path instead");
    await button(setup(page), "Choose folder").click();
    await expect.poll(() => picks(page)).toEqual(["C:/Music/Earlier"]);
  });
});

test.describe("the phone's picker", { tag: "@phone" }, () => {
  test("opens at the folder in use, at the standard Music folder without one, never at the test library", async ({ app, page }) => {
    await newInstall(app, page);
    await button(setup(page), "Choose folder").tap();
    await expect.poll(() => picks(page)).toEqual([PHONE_MUSIC]);
    await setMock(page, { pickFolder: OTHER });
    await button(setup(page), "Choose folder").tap();
    await expect(button(setup(page), "Choose another folder")).toBeEnabled();
    await button(setup(page), "Choose another folder").tap();
    await expect.poll(() => picks(page)).toEqual([PHONE_MUSIC, PHONE_MUSIC, OTHER]);
    expect(await calls(page, "plugin:dialog|open")).toBe(0);
  });

  test("with the test library shown it opens at the standard Music folder, and its path is in no field", async ({ app, page }) => {
    await beforeLoad(page, () => {
      const m = window.__soundhoodMock;
      m.store.set("library_dir", m.fixtureRoot);
      m.store.set("fixture_root", m.fixtureRoot);
    });
    await app.open();
    await openSettings(app, page);
    await expect(folderLine(page)).toHaveText("test library");
    await button(folderRow(page), "Change").tap();
    await expect.poll(() => picks(page)).toEqual([PHONE_MUSIC]);
    await button(folderRow(page), "Type the path instead").tap();
    await expect(pathField(folderRow(page))).toHaveValue(PHONE_MUSIC);
  });

  test("Settings: a folder that is not on the phone is refused in plain words and changes nothing", async ({ app, page }) => {
    await app.open();
    await openSettings(app, page);
    const before = await storeOf(page);
    const scans = await calls(page, "scan_music_folder");
    await setMock(page, { pickRefused: NOT_ON_PHONE });
    await button(folderRow(page), "Change").tap();
    await expect(toast(page, NOT_ON_PHONE.why)).toBeVisible();
    await expect(folderLine(page)).toHaveText(app.data.root);
    expect(await storeOf(page)).toEqual(before);
    expect(await calls(page, "scan_music_folder")).toBe(scans);
    await expect(pathField(folderRow(page)), "its path would not work either").toHaveCount(0);
  });

  test("setup: refused, then another folder is taken", async ({ app, page }) => {
    await newInstall(app, page, { pickRefused: NOT_ON_PHONE });
    await button(setup(page), "Choose folder").tap();
    await expect(toast(page, NOT_ON_PHONE.why)).toBeVisible();
    await expect(button(setup(page), "Next")).toBeDisabled();
    expect((await storeOf(page)).library_dir).toBeUndefined();
    await setMock(page, { pickRefused: null, pickFolder: OTHER });
    await button(setup(page), "Choose folder").tap();
    await expect(setup(page).locator(".Onboarding-progress")).toHaveText(`50 songs in ${OTHER}`);
  });

  test("a phone without a folder picker says so and opens the path field, in Settings and in the setup", async ({ app, page }) => {
    await newInstall(app, page, { pickRefused: NO_PICKER });
    await button(setup(page), "Choose folder").tap();
    await expect(pathField(setup(page))).toBeFocused();
    await expect(pathField(setup(page)), "the reason stays under the field").toHaveAccessibleDescription(NO_PICKER.why);
    await expect(page.locator(".Toast"), "nothing covers the field").toHaveCount(0);
    await pathField(setup(page)).fill(app.data.root);
    await button(setup(page), "Use").tap();
    await expect(setup(page).locator(".Onboarding-progress")).toHaveText(`50 songs in ${app.data.root}`);
    for (let i = 0; i < 2; i++) await button(setup(page), "Next").tap();
    await button(setup(page), "Done").tap();
    await expect(setup(page)).toHaveCount(0);

    await openSettings(app, page);
    await button(folderRow(page), "Change").tap();
    await expect(pathField(folderRow(page))).toBeFocused();
    await expect(pathField(folderRow(page))).toHaveValue(app.data.root);
  });

  test("a picker that fails to open says so and leaves the path", async ({ app, page }) => {
    await app.open();
    await openSettings(app, page);
    await setMock(page, { pickError: "no activity" });
    await button(folderRow(page), "Change").tap();
    await expect(pathField(folderRow(page))).toBeFocused();
    await expect(pathField(folderRow(page))).toHaveAccessibleDescription("The folder picker did not open: no activity");
    await expect(page.locator(".Toast")).toHaveCount(0);
    await expect(folderLine(page)).toHaveText(app.data.root);
  });
});

test.describe("the path, typed (the phone)", { tag: "@phone" }, () => {
  test("Settings: a path that cannot be read changes nothing, and stays in the field to be put right", async ({ app, page }) => {
    await app.open();
    await openPlaylist(page, "Late Night");
    await openSettings(app, page);
    const before = await storeOf(page);
    await setMock(page, { unreadable: [BROKEN] });
    await button(folderRow(page), "Type the path instead").tap();
    await pathField(folderRow(page)).fill(BROKEN);
    await button(folderRow(page), "Use").tap();
    await expect(toast(page, UNCHANGED)).toBeVisible();
    await expect(folderLine(page)).toHaveText(app.data.root);
    await expect(pathField(folderRow(page))).toHaveValue(BROKEN);
    expect(await storeOf(page)).toEqual(before);
    await closeSettings(page);
    await expect(page.locator(".ScreenHeader h1").first()).toHaveText("Late Night");
    await songsShown(page, 50);
  });

  test("setup: a path that cannot be read leaves Next off and stores nothing", async ({ app, page }) => {
    await newInstall(app, page, { unreadable: [BROKEN] });
    const before = await storeOf(page);
    await button(setup(page), "Type the path instead").tap();
    await pathField(setup(page)).fill(BROKEN);
    await button(setup(page), "Use").tap();
    await expect(toast(page, UNREAD)).toHaveText(UNREAD);
    await expect(button(setup(page), "Next")).toBeDisabled();
    await expect(setup(page).locator(".Onboarding-progress")).toHaveCount(0);
    expect(await storeOf(page)).toEqual(before);
  });

  test("the folder in use, typed, is only read again, also under Android's other names for it", async ({ app, page }) => {
    await beforeLoad(page, () => window.__soundhoodMock.store.set("library_dir", "/sdcard/Music"));
    await app.open();
    await openPlaylist(page, "Late Night");
    await openSettings(app, page);
    const before = await storeOf(page);
    await button(folderRow(page), "Type the path instead").tap();
    for (const name of ["/sdcard/Music", "/storage/emulated/0/Music/"]) {
      const read = (await scans(page)).length;
      await pathField(folderRow(page)).fill(name);
      await button(folderRow(page), "Use").tap();
      await expect.poll(() => scans(page)).toHaveLength(read + 1);
      await app.settled();
    }
    await setMock(page, { pickFolder: "/storage/emulated/0/Music" });
    const read = (await scans(page)).length;
    await button(folderRow(page), "Change").tap();
    await expect.poll(() => scans(page)).toHaveLength(read + 1);
    await app.settled();
    expect(new Set(await scans(page)), "one name, so one library").toEqual(new Set(["/sdcard/Music"]));
    expect(await storeOf(page)).toEqual(before);
    await expect(page.locator(".ScreenHeader h1").first()).toHaveText("Late Night");
  });

  test("the field follows the folder: Use never goes back to the one before", async ({ app, page }) => {
    await app.open();
    await openSettings(app, page);
    await button(folderRow(page), "Type the path instead").tap();
    await pathField(folderRow(page)).fill("/storage/emulated/0/Half");
    await setMock(page, { pickFolder: OTHER });
    await button(folderRow(page), "Change").tap();
    await expect(folderLine(page)).toHaveText(OTHER);
    await expect(pathField(folderRow(page))).toHaveValue(OTHER);
  });

  test("an open field gets the keyboard again, with its reason, when only the path can work", async ({ app, page }) => {
    await app.open();
    await openSettings(app, page);
    await button(folderRow(page), "Type the path instead").tap();
    const field = pathField(folderRow(page));
    await expect(field).toHaveAccessibleDescription(/Android does not let you pick/);
    await setMock(page, { pickRefused: NO_PICKER });
    for (let i = 0; i < 2; i++) {
      await button(folderRow(page), "Change").focus();
      await page.keyboard.press("Enter");
      await expect(field).toBeFocused();
      await expect(field).toHaveAccessibleDescription(NO_PICKER.why);
    }
    // A folder the picker then gives: the reason is over.
    await setMock(page, { pickRefused: null, pickFolder: OTHER });
    await button(folderRow(page), "Change").tap();
    await expect(field).toHaveAccessibleDescription(/Android does not let you pick/);
  });

  test("by keyboard, the focus stays on Use and on the folder button while a folder is read", async ({ app, page }) => {
    await newInstall(app, page, { delay: { scan_music_folder: 500 } });
    await button(setup(page), "Type the path instead").tap();
    await pathField(setup(page)).fill(OTHER);
    const use = button(setup(page), "Use");
    await use.focus();
    await page.keyboard.press("Enter");
    await expect(setup(page).locator(".Onboarding-progress")).toHaveText(`Reading ${OTHER}`);
    await expect(use).toBeFocused();
    await expect(use).toBeDisabled();
    await page.keyboard.press("Enter");
    await expect(setup(page).locator(".Onboarding-progress")).toHaveText(`50 songs in ${OTHER}`);
    await expect(use).toBeFocused();
    await expect(use).toBeEnabled();
    expect(await scans(page), "a press while it is read does nothing").toEqual([OTHER]);

    const choose = button(setup(page), "Choose another folder");
    await setMock(page, { pickFolder: app.data.root });
    await choose.focus();
    await page.keyboard.press("Enter");
    await expect(setup(page).locator(".Onboarding-progress")).toHaveText(`Reading ${app.data.root}`);
    await expect(choose).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(setup(page).locator(".Onboarding-progress")).toHaveText(`50 songs in ${app.data.root}`);
    await expect(choose).toBeFocused();
    expect(await picks(page)).toHaveLength(1);
  });

  test("Settings: hidden until asked for; says when it is the only way; takes the path", async ({ app, page }) => {
    await app.open();
    await openSettings(app, page);
    await expect(pathField(folderRow(page))).toHaveCount(0);
    await button(folderRow(page), "Type the path instead").tap();
    const field = pathField(folderRow(page));
    await expect(field).toBeFocused();
    await expect(field).toHaveValue(app.data.root);
    await expect(field).toHaveAccessibleDescription(/Android does not let you pick the top of the storage or the Download folder/);
    await expect(button(folderRow(page), "Type the path instead")).toHaveCount(0);
    await field.fill("");
    await expect(button(folderRow(page), "Use")).toBeDisabled();
    await field.fill("/storage/emulated/0/Download");
    await button(folderRow(page), "Use").tap();
    await expect(folderLine(page)).toHaveText("/storage/emulated/0/Download");
    expect((await storeOf(page)).library_dir).toBe("/storage/emulated/0/Download");
    expect(await picks(page)).toEqual([]);

    // Closed and opened again: hidden as before.
    await page.locator(".SettingsSheet").getByRole("button", { name: "Close", exact: true }).tap();
    await openSettings(app, page);
    await expect(pathField(folderRow(page))).toHaveCount(0);
  });

  test("by keyboard alone, in the setup: the focus goes into the field and stays in the setup", async ({ app, page }) => {
    await newInstall(app, page);
    await tabTo(page, button(setup(page), "Choose folder"));
    await page.keyboard.press("Tab");
    const ask = button(setup(page), "Type the path instead");
    await expect(ask).toBeFocused();
    await page.keyboard.press("Enter");
    const field = pathField(setup(page));
    await expect(field).toBeFocused();
    await expect(field).toHaveValue(PHONE_MUSIC);
    await page.keyboard.press("Control+a");
    await page.keyboard.type(app.data.root);
    await page.keyboard.press("Enter");
    await expect(setup(page).locator(".Onboarding-progress")).toHaveText(`50 songs in ${app.data.root}`);
    await expect(field).toBeFocused();
    await page.keyboard.press("Tab");
    await expect(button(setup(page), "Use")).toBeFocused();
    await page.keyboard.press("Shift+Tab");
    await page.keyboard.press("Shift+Tab");
    await expect(button(setup(page), "Choose another folder")).toBeFocused();
  });

  test("by keyboard alone, in Settings, with the ring on every stop", async ({ app, page }) => {
    await app.open();
    await openSettings(app, page);
    const ring = (locator) => locator.evaluate((el) => getComputedStyle(el).outlineStyle !== "none" && getComputedStyle(el).outlineWidth === "2px");
    await tabTo(page, button(folderRow(page), "Change"));
    expect(await ring(button(folderRow(page), "Change"))).toBe(true);
    await page.keyboard.press("Tab");
    const ask = button(folderRow(page), "Type the path instead");
    await expect(ask).toBeFocused();
    expect(await ring(ask)).toBe(true);
    await page.keyboard.press("Space");
    await expect(pathField(folderRow(page))).toBeFocused();
    expect(await ring(pathField(folderRow(page)))).toBe(true);
    await page.keyboard.press("Tab");
    await expect(button(folderRow(page), "Use")).toBeFocused();
    expect(await ring(button(folderRow(page), "Use"))).toBe(true);
  });

  test("360 px wide at 130 % text, a long folder name: nothing runs out of the row or under its button", async ({ app, page }) => {
    const long = "/storage/emulated/0/Music/Compilations_and_Live_Recordings_2024";
    await beforeLoad(
      page,
      (dir) => {
        window.__soundhoodMock.store.set("text_scale", 1.3);
        window.__soundhoodMock.store.set("library_dir", dir);
      },
      long,
    );
    await page.setViewportSize({ width: 360, height: 780 });
    await app.open();
    await openSettings(app, page);
    await expect(folderLine(page)).toHaveText(long);
    const fits = () =>
      folderRow(page).evaluate((row) => {
        const box = row.getBoundingClientRect();
        const inside = [...row.querySelectorAll("button, input, p, .SettingRow-help")].every((el) => {
          const b = el.getBoundingClientRect();
          return b.left >= box.left - 1 && b.right <= box.right + 1 && b.width > 0;
        });
        // The words themselves: they may run out of their box.
        const text = document.createRange();
        text.selectNodeContents(row.querySelector(".SettingRow-help"));
        return inside && text.getBoundingClientRect().right <= row.querySelector("button").getBoundingClientRect().left;
      });
    expect(await fits()).toBe(true);
    await button(folderRow(page), "Type the path instead").tap();
    expect(await fits()).toBe(true);
  });

  test("360 px wide at 130 % text, the setup: a long folder name stays on the screen", async ({ app, page }) => {
    const long = "/storage/emulated/0/Music/Compilations_and_Live_Recordings_2024_and_More";
    await page.setViewportSize({ width: 360, height: 640 });
    await newInstall(app, page, { pickFolder: long });
    await page.evaluate(() => document.documentElement.style.setProperty("--text-scale", "1.3"));
    await button(setup(page), "Choose folder").tap();
    const line = setup(page).locator(".Onboarding-progress");
    await expect(line).toHaveText(`50 songs in ${long}`);
    const right = await line.evaluate((el) => {
      const text = document.createRange();
      text.selectNodeContents(el);
      return text.getBoundingClientRect().right;
    });
    expect(right).toBeLessThanOrEqual(360);
  });
});

test.describe("a folder chosen while something runs (the phone)", { tag: "@phone" }, () => {
  test("a read that ends late never shows its songs under another folder", async ({ app, page }) => {
    await app.open();
    await openSettings(app, page);
    // The first folder takes long to read; another is chosen before it has been.
    await setMock(page, { pickFolder: "/storage/emulated/0/Slow", delay: { scan_music_folder: 900 } });
    await button(folderRow(page), "Change").tap();
    await expect(folderLine(page)).toHaveText("Reading /storage/emulated/0/Slow");
    await setMock(page, { pickFolder: OTHER, delay: {} });
    await button(folderRow(page), "Change").tap();
    await expect(folderLine(page)).toHaveText(OTHER);
    const lists = () => calls(page, "list_playlists");
    const after = await lists();
    await page.waitForTimeout(1200);
    expect(await lists(), "the late read goes no further").toBe(after);
    await expect(folderLine(page)).toHaveText(OTHER);
    expect((await storeOf(page)).library_dir).toBe(OTHER);
  });

  test("a sync that ends after the folder changed leaves the new folder's songs on screen", async ({ app, page }) => {
    await beforeLoad(page, () => {
      window.__soundhoodMock.proton = { bundled: true, connected: true, username: "tester@example.com" };
    });
    await app.open();
    await openSettings(app, page);
    await setMock(page, { pickFolder: OTHER, delay: { "plugin:soundhood-ytdl|proton_sync": 900 } });
    await page.locator(".SettingsSheet").getByRole("button", { name: "Get new", exact: true }).tap();
    await button(folderRow(page), "Change").tap();
    await expect(folderLine(page)).toHaveText(OTHER);
    await app.settled("scan_music_folder");
    const lists = await calls(page, "list_playlists");
    await expect(toast(page, "Synced: 50 songs")).toBeVisible();
    await app.settled();
    expect(await calls(page, "list_playlists"), "the old folder's playlists are not loaded").toBe(lists);
    const sync = await page.evaluate(() => window.__soundhoodMock.protonSyncs);
    expect(sync.map((s) => s.libraryDir)).toEqual([app.data.root]);
  });
});
