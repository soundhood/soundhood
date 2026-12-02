// How a screen asks for the music folder (Settings and the first-launch setup): the picker, and on the
// phone its path, typed, for the folders Android's picker does not give.
import { useState } from "react";
import { useApp } from "../../app/context";

export type FolderChoice = ReturnType<typeof useFolderChoice>;

/** `startAt`: where the picker opens, "" = where it opens by itself. */
export function useFolderChoice(startAt: string = "") {
  const { lib } = useApp();
  // A folder was chosen and is being read.
  const [reading, setReading] = useState(false);
  // The path field shows (the phone).
  const [typing, setTyping] = useState(false);

  async function pick() {
    const end = await lib.pickFolder({ startAt, onPicked: () => setReading(true) });
    if (end === "taken") setReading(false);
    if (end === "type") setTyping(true);
  }

  async function use(path: string) {
    if (!path.trim() || reading) return;
    setReading(true);
    await lib.importFolderPath(path);
    setReading(false);
  }

  return { reading, typing, showField: () => setTyping(true), pick, use };
}
