// The developer switch "Test library" points the app at the generated test library (screenshots,
// gate runs). Whether the test library is shown is derived from the current library folder and the
// fixture root the host returned, never stored as a flag, so the switch, the folder line, the note in
// the top bar and the Proton Drive check cannot disagree with what is on screen.
// Unit tests: tools/screenshot/ui-logic.test.mjs.

/** What the folder line says instead of the test library's path, which sits in the user's app data. */
export const TEST_LIBRARY_LABEL = "test library";

/** The help line of Check Proton Drive while it is off. */
export const CHECK_OFF_LINE = "The check is off while the test library is shown";

const WINDOWS_PATH = /^[A-Za-z]:\//;

function normalise(p: string): string {
  const s = String(p ?? "")
    .trim()
    .replace(/\\/g, "/")
    .replace(/\/+$/, "");
  return s || (String(p ?? "").trim() ? "/" : "");
}

// Android: other names of the storage of the one who uses the phone (/storage/emulated/<number>).
const OWN_STORAGE = /^\/(?:sdcard|storage\/self\/primary)(?=\/|$)/;
const NUMBERED_STORAGE = /^\/storage\/emulated\/\d+(?=\/|$)/;

/**
 * Same folder, whatever the slash style or a trailing separator; Windows paths ignore letter case, and
 * Android's other names of the phone's storage count as one.
 */
export function sameFolder(a: string, b: string): boolean {
  let x = normalise(a);
  let y = normalise(b);
  if (!x || !y) return false;
  if (OWN_STORAGE.test(x) || OWN_STORAGE.test(y)) {
    [x, y] = [x, y].map((p) => p.replace(NUMBERED_STORAGE, "/sdcard").replace(OWN_STORAGE, "/sdcard"));
  }
  return WINDOWS_PATH.test(x) || WINDOWS_PATH.test(y) ? x.toLowerCase() === y.toLowerCase() : x === y;
}

/** True when the library folder `folder` is the test library at `fixtureRoot`. */
export function isTestLibrary(folder: string, fixtureRoot: string): boolean {
  return sameFolder(folder, fixtureRoot);
}

/** The library folder as the UI prints it: the test library by name, any other folder as is. */
export function shownFolder(folder: string, fixtureRoot: string): string {
  return isTestLibrary(folder, fixtureRoot) ? TEST_LIBRARY_LABEL : folder;
}
