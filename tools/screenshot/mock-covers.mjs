// Playlist covers as the host keeps them (core/src/playlist/covers.rs, core/src/ingest/cover.rs): a new file for every
// change, none changed or removed, the newest of a name is its cover, an undo adds one more file. Used by mock-entry.mjs.
//
// What a test can read and steer through window.__soundhoodMock:
// - `coverFiles`: every file, oldest first: { key, time, id, mix, bytes };
// - `coverSets`: the playlist_cover_set and playlist_cover_mix calls: { name, jpeg } (null: the mix);
// - `coverError`: the reason the next one is refused with, `coverErrorAfter` ms after it is asked;
// - `coversUnreadable`: while true every playlist_cover call fails (a file that has not arrived whole);
// - `landCover(name, jpeg)`: a newer cover of the other device (base64, null: the mix), as a sync brings it.

const CHANGED_SINCE = "changed since, not undone";

/** `known(name)`: whether a playlist of this name is there; `journal`: mock-entry's. */
export function createCoversMock({ mock, known, journal }) {
  const files = [];
  Object.assign(mock, { coverFiles: files, coverSets: [], coverError: "", coverErrorAfter: 0, coversUnreadable: false });
  const keyOf = (name) => name.normalize("NFC").toLowerCase();
  const nameOf = (f) => `${f.key.replace(/[^a-z0-9]/g, "-")}.${String(f.time).padStart(15, "0")}-${f.id}.jpg`;
  const now = (name) =>
    files
      .filter((f) => f.key === keyOf(name))
      .sort((a, b) => a.time - b.time || (a.id < b.id ? -1 : 1))
      .at(-1) ?? null;
  const put = (name, bytes) => {
    const time = Math.max(1767225600000 + files.length, (now(name)?.time ?? 0) + 1);
    const f = { key: keyOf(name), time, id: String(files.length).padStart(8, "0"), mix: bytes === null, bytes };
    files.push(f);
    return f;
  };
  const same = (a, b) => (a === null || b === null ? a === b : a.length === b.length && a.every((x, i) => x === b[i]));
  const bytesOf = (f) => (f && !f.mix ? f.bytes : null);
  const bytes = (base64) => Uint8Array.from(atob(base64), (c) => c.charCodeAt(0));

  /** The undo of a cover change: the one before, as a newer file, while the cover is as the change left it. */
  const undoOf = (name, before, after) => () => {
    if (!same(bytesOf(now(name)), after)) return { skipped: [{ path: name, reason: CHANGED_SINCE }] };
    put(name, before);
    return { label: `Restored the cover of ${name}`, path_before: null, path_after: null };
  };

  function change(name, after, label) {
    if (!known(name)) throw `No playlist named ${name}`;
    const before = bytesOf(now(name));
    if (same(before, after)) return; // already so: Ok, nothing journaled
    put(name, after);
    journal(label, { path_before: null, path_after: null }, undoOf(name, before, after));
  }

  /** The refusal a test asked for, or null. */
  function refusal() {
    const why = mock.coverError;
    mock.coverError = "";
    return why ? new Promise((_, no) => setTimeout(() => no(why), mock.coverErrorAfter)) : null;
  }

  mock.landCover = (name, jpeg) => void put(name, jpeg === null ? null : bytes(jpeg));

  const api = {
    /** The playlist as the host answers it. */
    shown(pl) {
      const f = now(pl.name);
      return f && !f.mix ? { ...structuredClone(pl), cover: nameOf(f) } : structuredClone(pl);
    },
    /** A new playlist of this name starts with the mix; how to take that back (the undo of its creation). */
    reset(name) {
      const before = bytesOf(now(name));
      if (before === null) return () => {};
      put(name, null);
      return () => void (bytesOf(now(name)) === null && put(name, before));
    },
    playlist_cover({ cover }) {
      const f = files.find((x) => !x.mix && nameOf(x) === cover);
      if (!f || mock.coversUnreadable) throw "it is not there any more";
      // Cut off: the end mark is missing (zeros may stand behind it).
      const end = f.bytes.findLastIndex((b) => b !== 0);
      if (f.bytes[end - 1] !== 0xff || f.bytes[end] !== 0xd9) throw "the picture is not whole";
      return f.bytes.slice().buffer;
    },
    playlist_cover_set({ args: { name, jpeg } }) {
      mock.coverSets.push({ name, jpeg });
      const refused = refusal();
      if (refused) return refused;
      const after = bytes(jpeg);
      if (after[0] !== 0xff || after[1] !== 0xd8) throw "the picture is not a JPEG the app can read";
      change(name, after, `Changed the cover of ${name}`);
      return api.shown(known(name));
    },
    playlist_cover_mix({ args: { name } }) {
      mock.coverSets.push({ name, jpeg: null });
      const refused = refusal();
      if (refused) return refused;
      change(name, null, `Set the cover of ${name} to the default mix`);
      return api.shown(known(name));
    },
  };
  return api;
}
