// How a screen asks for the music folder (Settings and the first-launch setup): the picker, and on the
// phone its path, typed, for the folders Android's picker does not give.
import { useState } from "react";
import { useApp } from "../../app/context";
import { shownFolder } from "../../testLibrary";

export type FolderChoice = ReturnType<typeof useFolderChoice>;

/** `startAt`: where the picker opens, "" = where it opens by itself. */
export function useFolderChoice(startAt: string = "") {
  const { lib } = useApp();
  // How often the path field was asked for (the phone): 0 = it is hidden, each time gives it the focus.
  const [asked, setAsked] = useState(0);
  // Why it opened by itself.
  const [why, setWhy] = useState("");
  const showField = () => setAsked((n) => n + 1);

  async function pick() {
    const picked = await lib.pickFolder(startAt);
    if (picked.end === "taken") setWhy("");
    if (picked.end === "type") {
      setWhy(picked.why);
      showField();
    }
  }

  async function use(path: string) {
    if (path.trim() && !lib.opening) await lib.importFolderPath(path);
  }

  /** The folder chosen and being read, as the screens print it; "" = none. */
  const reading = lib.opening && shownFolder(lib.opening, lib.fixtureRoot);
  return { reading, asked, why, showField, pick, use };
}
