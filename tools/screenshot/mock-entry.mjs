// Runs in the page before any app script (bundled by harness.mjs, registered with
// page.addInitScript). Swaps the Tauri IPC bridge for @tauri-apps/api/mocks and answers every
// command the UI sends at startup and in the suite's flows, from the fixture data the
// harness puts in window.__SOUNDHOOD_FIXTURE__ (see fixture.mjs pageData). Unknown commands fail
// loudly so a new command in the app cannot slip past the suite unmocked.
import { emit } from "@tauri-apps/api/event";
import { mockConvertFileSrc, mockIPC } from "@tauri-apps/api/mocks";
import { createCheckMock } from "./mock-check.mjs";
import { createCleanMock } from "./mock-clean.mjs";
import { createCoversMock } from "./mock-covers.mjs";
import { createEnrichMock } from "./mock-enrich.mjs";
import { silentWav } from "./wav.mjs";

const fx = window.__SOUNDHOOD_FIXTURE__;
const store = new Map(Object.entries(fx.store));

/** IPC bookkeeping the harness waits on: calls in flight, every command seen, unmocked ones. */
const ipc = { pending: 0, calls: [], unknown: [], lastAt: 0 };
window.__soundhoodIpc = ipc;

/**
 * Where "Use fixture root" generates the test library, as the host reports it: under the app's own
 * data folder, never the library the suite shows by default.
 */
const FIXTURE_ROOT =
  fx.platform === "android"
    ? "/data/user/0/com.mgmat.soundhood/files/fixture-library"
    : "C:/Users/user/AppData/Roaming/com.mgmat.soundhood/fixture-library";

/**
 * What a test can read and steer through window.__soundhoodMock, set from an init script (before
 * the app loads) or from page.evaluate:
 * - `store`: the settings store (a Map), e.g. delete "library_dir" to start without a library;
 * - `proton`: what proton_status answers; `protonLoginError`: the reason the next proton_login is refused with;
 * - `downloads`: every ytdlp_download_audio call (desktop), `phoneDownload`: the next phone result;
 * - `downloadError`: a reason the next ytdlp_download_audio call is refused with, a plain string as
 *   the host's start errors arrive; `phoneDownloadError`: what the phone's downloads fail with while it is set;
 * - `newTitles`: { rel: { title, artist? } } a download of that file corrects (download_titles); `newTitlesError`: the
 *   reason it is refused with; `unsureTitles`: { rel: { title, artist, reason? } } what a download's song may be, not
 *   certain (its `unsure`), while the song is as it came; `titleCalls`: every call; `heldTitles`: how often it still finds its files in use;
 * - `vpn`: what vpn_state answers, `vpnLooks` how often it was asked; `downloaderPath`: the downloader's full path;
 * - `updates`: how often the phone's Update ran; with `holdUpdate` it runs until the test calls finishUpdate();
 * - `history`: the journal behind last_change / undo_last / undo_batch (core/CONTRACT.md "Host IPC"),
 *   newest last; it starts empty, so the baselines have nothing to undo; `undone`: the batch ids
 *   undone so far (undo_batch refuses them again, as the core does);
 * - `undoSkipped`: [{ path, reason }] makes every undo leave the change as it is while it is set;
 * - `delay`: { command: ms } answers that command only after ms (a slow host, for double presses);
 * - `deleteRefused`: file names delete_track refuses ("file in use"); `writeTagsError`: the reason
 *   write_tags refuses with;
 * - `playback`: what the phone's playback service was told, oldest first;
 *   __soundhoodMock.pluginEvent("media", { action: "next" }) is a press on Android's media controls,
 *   pluginEvent("back-button", {}) Android's Back; `left`: how often the app left the screen for it;
 * - `holdPhoneDownload`: the phone's download runs until `finishPhoneDownload()`; `cancels`: every
 *   cancel call; `pickFolder`: the folder the picker gives, null = closed (plugin:dialog|open on the PC,
 *   pick_folder on the phone); `pickRefused`: { why, typePath } the phone's pick_folder refuses with,
 *   `pickError` the reason it fails with; `picks`: where each picker was asked to open;
 * - `scans`: the folders read, oldest first; `unreadable`: those that cannot be, `songsIn`: { folder: n }
 *   those with only the first n songs;
 * - `coverFiles`, `coverSets` and the like: playlist covers (mock-covers.mjs);
 * - `clean`: "Clean up song files" (mock-clean.mjs); `enrich`: "Enrich songs" (mock-enrich.mjs); `check`:
 *   "Check Proton Drive" (mock-check.mjs);
 * - `tracks`: the library's songs as the mock serves them, e.g. with other dates before a core:details
 *   event (the app then asks list_tracks);
 * - `sideFailure`: a new playlist is made and its report has this as a failed row ("" = none);
 * - `addPlaylists(names)`: empty playlists of these names join the library (a library with many);
 * - `realSound()`: songs really play; `songBytes(path)`: the bytes the phone gets for a song instead of silence;
 * - `lyrics`: what the lyrics command answers by file name; the rest of the library has none;
 * - `ffmpeg`: what ffmpeg_state answers on the PC (`source`: "path" by default, as on a PC with ffmpeg and ffprobe on
 *   PATH); ytdlp_download_audio refuses as the host does, before anything runs: "missing" with the host's FFMPEG_NEEDED
 *   (FFMPEG_NEEDED_ON_PATH without `canFetch`), "alone" (ffmpeg on PATH without ffprobe) the same where it can fetch;
 *   `ffmpegFetches`: how often Get ffmpeg ran; with `holdFfmpeg` it runs until finishFfmpeg(), else it ends at
 *   once; `ffmpegError`: the reason the next one fails with; ffmpeg_fetch_stop ends a held one as the host does.
 * window.__soundhoodEmit(event, payload) sends a host event (ytdlp:stdout, ytdlp:done, ...).
 */
const mock = {
  store,
  fixtureRoot: FIXTURE_ROOT,
  proton: { bundled: true, connected: false, username: "" },
  downloads: [],
  phoneDownload: { exitCode: 0, files: [], log: "" },
  downloadError: "",
  newTitles: {},
  unsureTitles: {},
  newTitlesError: "",
  titleCalls: [],
  heldTitles: 0,
  phoneDownloadError: "",
  vpn: "unknown",
  vpnLooks: 0,
  updates: 0,
  downloaderPath: "C:\\Users\\user\\AppData\\Local\\Soundhood\\yt-dlp.exe",
  sideFailure: "",
  history: [],
  undone: [],
  delay: {},
  deleteRefused: [],
  holdPhoneDownload: false,
  cancels: [],
  pickFolder: null,
  pickRefused: null,
  pickError: "",
  picks: [],
  scans: [],
  unreadable: [],
  songsIn: {},
  playback: [],
  lyrics: {
    // Timed, as a .lrc beside the file reads (every fixture song is 3 seconds long), with a break.
    "Paper Bloom - Mira Velloux.mp3": {
      kind: "timed",
      generated: true,
      lines: ["Paper on the water", "Folded by the light", "", "Every page a harbour", "Every word a kite", "Let it open slowly", "Let it hold the night", "Paper on the water"].map((text, i) => ({ time: i * 0.4, text })),
    },
    "Static Garden - Sola Brakke.opus": {
      kind: "plain",
      generated: false,
      lines: ["Static in the garden", "Nobody at home", "", "Leave the radio running", "Leave the lights alone"].map((text) => ({ time: null, text })),
    },
  },
  listeners: [],
  left: 0,
  pluginEvent: (event, payload) => mock.listeners.filter((l) => l.event === event).forEach((l) => l.handler.onmessage(payload)),
  ffmpeg: { source: "path", canFetch: true, bytes: 81_589_449, version: "8.1", fetching: false },
  ffmpegFetches: 0,
  holdFfmpeg: false,
  ffmpegError: "",
};
window.__soundhoodMock = mock;
window.__soundhoodEmit = (event, payload) => emit(event, payload);

// The library the mock serves: the fixture tracks and playlists, edited by write_tags / playlist_add /
// playlist_remove / playlist_create / playlist_delete / move_track / delete_track
// and put back by undo_last. Paths are kept relative to the library root.
const rootOf = (p) => (p.startsWith(`${FIXTURE_ROOT}/`) ? FIXTURE_ROOT : fx.root);
const relOf = (abs) => abs.slice(rootOf(abs).length + 1);
const fileName = (rel) => rel.slice(rel.lastIndexOf("/") + 1);
const tracks = fx.tracks.map((t) => ({ ...t, rel: relOf(t.path) }));
const playlists = structuredClone(fx.playlists);
mock.tracks = tracks;

/** Track[] as scan_music_folder returns it for the folder `dir`. */
function scanOf(dir) {
  const root = String(dir).replace(/[\\/]+$/, "");
  return tracks.slice(0, mock.songsIn[root] ?? tracks.length).map(({ rel, ...t }) => ({ ...t, path: `${root}/${rel}` }));
}

/** The fixture file behind an absolute path in either library (covers and audio length). */
const fixturePath = (abs) => `${fx.root}/${relOf(abs)}`;

let batchSeq = 0;
/**
 * Records one applied change the way the core journals it: `label` in the core's own words, the
 * report the host emits as core:batch, and how an undo puts it back (its report labels are the
 * core's undo labels too). `more`: further entries of the same batch ("Made N playlists from
 * folders"); `failed`: side parts of it that did not work out. A command that changes nothing never gets here: like the host, it journals nothing and
 * sends no report.
 */
function journal(label, paths, undo, more = [], failed = []) {
  const batch = `fixture-batch-${++batchSeq}`;
  const applied = [{ label, ...paths }, ...more];
  const report = { batch, applied, skipped: [], failed, aborted: false };
  const count = applied.length;
  const shown = count > 1 && applied.every((a) => a.label.startsWith("Created playlist ")) ? `Made ${count} playlists from folders` : label;
  mock.history.push({ summary: { batch, ts: 1767225600000 + batchSeq, label: shown, count }, undo });
  // Like the host: the report goes out as core:batch before the command returns.
  void emit("core:batch", report);
}

/** The core's word for an entry it will not undo: the file or playlist is not as the change left it. */
const CHANGED_SINCE = "changed since, not undone";
const refused = (path) => ({ skipped: [{ path, reason: CHANGED_SINCE }] });
const sameList = (a, b) => a.length === b.length && a.every((x, i) => x === b[i]);
const playlistFile = (name) => `_Playlists/${name}.m3u8`;

function writeTags({ path, title: rawTitle, artist: rawArtist }) {
  const rel = relOf(path);
  const t = tracks.find((x) => x.rel === rel);
  if (!t) throw new Error(`not in the library: ${rel}`);
  const before = { title: t.title, artist: t.artist };
  // Like the core: the values are trimmed, and the ones the file already holds are no change (Ok,
  // the track as it is, nothing journaled, no report).
  const [title, artist] = [rawTitle.trim(), rawArtist.trim()];
  if (title !== before.title || artist !== before.artist) {
    Object.assign(t, { title, artist });
    journal(`Edited tags of ${fileName(rel)}`, { path_before: rel, path_after: rel }, () => {
      if (t.rel !== rel || t.title !== title || t.artist !== artist) return refused(rel);
      Object.assign(t, before);
      return { label: `Restored tags of ${fileName(rel)}`, path_before: rel, path_after: rel };
    });
  }
  const { rel: _rel, ...shown } = t;
  return { ...shown, path };
}

/** The songs of a download whose artist may be wrong, as they are now; said of a file in use too, since it can be read. */
const unsureOf = (paths) =>
  paths.map(relOf).flatMap((rel) => {
    const t = tracks.find((x) => x.rel === rel);
    const is = mock.unsureTitles[rel];
    if (!t || !is || is.artist === t.artist) return [];
    return [{ path: rel, old_title: t.title, old_artist: t.artist, reason: "The title names another artist than the one the song has.", ...is }];
  });

/** The titles of a download's own songs, as one change; most need none. */
function downloadTitles({ paths }) {
  mock.titleCalls.push(paths);
  if (mock.newTitlesError) throw mock.newTitlesError;
  const songs = paths.map(relOf).flatMap((rel) => {
    const t = tracks.find((x) => x.rel === rel);
    return t && mock.newTitles[rel] ? [{ rel, t, was: { title: t.title, artist: t.artist }, is: { artist: t.artist, ...mock.newTitles[rel] } }] : [];
  });
  if (songs.length && mock.heldTitles > 0) {
    mock.heldTitles--;
    return { batch: "fixture-titles-none", applied: [], skipped: songs.map(({ rel }) => ({ path: rel, reason: "file in use" })), failed: [], aborted: false, titles: [], unsure: unsureOf(paths) };
  }
  const rows = songs.map(({ rel, is }) => ({ label: `Corrected the title of ${is.title}`, path_before: rel, path_after: rel }));
  if (songs.length) {
    for (const { t, is } of songs) Object.assign(t, is);
    const undo = () => {
      for (const { t, was } of songs) Object.assign(t, was);
      return songs.map(({ rel }) => ({ label: `Restored tags of ${fileName(rel)}`, path_before: rel, path_after: rel }));
    };
    journal(rows[0].label, rows[0], undo, rows.slice(1));
  }
  return {
    batch: songs.length ? mock.history.at(-1).summary.batch : "fixture-titles-none",
    applied: rows,
    skipped: [],
    failed: [],
    aborted: false,
    titles: songs.map(({ rel, was, is }) => ({ path: rel, old_title: was.title, old_artist: was.artist, title: is.title, artist: is.artist })),
    unsure: unsureOf(paths),
  };
}

function playlistAdd({ name, paths }) {
  const pl = playlists.find((p) => p.name === name);
  if (!pl) throw new Error(`no playlist ${name}`);
  const before = [...pl.entries];
  const added = paths.map(relOf).filter((rel) => !pl.entries.some((e) => e.toLowerCase() === rel.toLowerCase()));
  pl.entries.push(...added);
  const n = added.length;
  if (n === 0) return listCovers.shown(pl); // already in it: the host answers Ok and journals nothing
  const after = [...pl.entries];
  journal(`Added ${n} track${n === 1 ? "" : "s"} to ${name}`, { path_before: null, path_after: null }, () => {
    if (!sameList(pl.entries, after)) return refused(playlistFile(name));
    pl.entries = before;
    return { label: `Restored playlist ${name}`, path_before: null, path_after: null };
  });
  return listCovers.shown(pl);
}

function playlistRemove({ name, paths }) {
  const pl = playlists.find((p) => p.name === name);
  if (!pl) throw new Error(`no playlist ${name}`);
  const before = [...pl.entries];
  const gone = new Set(paths.map((p) => relOf(p).toLowerCase()));
  pl.entries = pl.entries.filter((e) => !gone.has(e.toLowerCase()));
  const n = before.length - pl.entries.length;
  if (n === 0) return listCovers.shown(pl); // not in it: Ok, nothing journaled
  const after = [...pl.entries];
  journal(`Removed ${n} track${n === 1 ? "" : "s"} from ${name}`, { path_before: null, path_after: null }, () => {
    if (!sameList(pl.entries, after)) return refused(playlistFile(name));
    pl.entries = before;
    return { label: `Restored playlist ${name}`, path_before: null, path_after: null };
  });
  return listCovers.shown(pl);
}

const sortPlaylists = () => playlists.sort((a, b) => (a.name.toLowerCase() < b.name.toLowerCase() ? -1 : 1));
const playlistNamed = (name) => playlists.find((p) => p.name.toLowerCase() === name.toLowerCase());
mock.addPlaylists = (names) => {
  for (const name of names) if (!playlistNamed(name)) playlists.push({ name, entries: [] });
  sortPlaylists();
};

function playlistCreate({ name }) {
  // A name that exists: the host answers that playlist untouched, Ok, nothing journaled.
  const there = playlistNamed(name);
  if (there) return listCovers.shown(there);
  const pl = { name, entries: [] };
  playlists.push(pl);
  sortPlaylists();
  const resetBack = listCovers.reset(name);
  journal(`Created playlist ${name}`, { path_before: null, path_after: null }, () => {
    if (!playlists.includes(pl) || pl.entries.length) return refused(playlistFile(name));
    playlists.splice(playlists.indexOf(pl), 1);
    resetBack();
    return { label: `Deleted playlist ${name} (in the bin)`, path_before: null, path_after: null };
  }, [], mock.sideFailure ? [{ path: name, error: mock.sideFailure }] : []);
  return listCovers.shown(pl);
}

/** "Make playlists from folders": one per first-level folder that has none of its name, as one batch. */
function playlistsFromFolders() {
  const folders = [...new Set(tracks.map((t) => t.rel).filter((r) => r.includes("/")).map((r) => r.slice(0, r.indexOf("/"))))];
  const made = folders
    .filter((f) => !playlistNamed(f))
    .map((f) => ({ name: f, entries: tracks.map((t) => t.rel).filter((r) => r.startsWith(`${f}/`)).sort() }));
  if (made.length === 0) return playlists.map(listCovers.shown); // nothing to make: Ok, nothing journaled
  playlists.push(...made);
  sortPlaylists();
  const entry = (pl) => ({ label: `Created playlist ${pl.name}`, path_before: null, path_after: null });
  const shape = made.map((pl) => [...pl.entries]);
  const resetBacks = made.map((pl) => listCovers.reset(pl.name));
  const undo = () => {
    const changed = made.filter((pl, i) => !playlists.includes(pl) || !sameList(pl.entries, shape[i]));
    if (changed.length) return { skipped: changed.map((pl) => ({ path: playlistFile(pl.name), reason: CHANGED_SINCE })) };
    for (const pl of made) playlists.splice(playlists.indexOf(pl), 1);
    for (const back of resetBacks) back();
    return made.map((pl) => ({ label: `Deleted playlist ${pl.name} (in the bin)`, path_before: null, path_after: null }));
  };
  journal(entry(made[0]).label, { path_before: null, path_after: null }, undo, made.slice(1).map(entry));
  return playlists.map(listCovers.shown);
}

/** The first-level folder a library path sits in, as scan_music_folder names it ("(root)" at the top). */
const folderOfRel = (rel) => (rel.includes("/") ? rel.slice(0, rel.indexOf("/")) : "(root)");

/**
 * Every playlist entry naming `from` now names `to` (null: the entry goes). Returns how to put the
 * playlists it changed back: null when one of them changed since (the core refuses then).
 */
function repointEntries(from, to) {
  const touched = [];
  for (const p of playlists) {
    if (!p.entries.some((e) => e.toLowerCase() === from.toLowerCase())) continue;
    const before = [...p.entries];
    p.entries = p.entries.flatMap((e) => (e.toLowerCase() === from.toLowerCase() ? (to ? [to] : []) : [e]));
    touched.push({ p, before, after: [...p.entries] });
  }
  return () => {
    const changed = touched.find((x) => !sameList(x.p.entries, x.after));
    if (changed) return playlistFile(changed.p.name);
    for (const x of touched) x.p.entries = x.before;
    return null;
  };
}

function moveTrack({ path, targetFolder }) {
  const rel = relOf(path);
  const t = tracks.find((x) => x.rel === rel);
  if (!t) throw new Error(`not in the library: ${rel}`);
  const to = `${targetFolder}/${fileName(rel)}`;
  if (tracks.some((x) => x.rel.toLowerCase() === to.toLowerCase())) throw `${fileName(rel)} already exists in ${targetFolder}`;
  const putBack = repointEntries(rel, to);
  Object.assign(t, { rel: to, playlist: targetFolder });
  journal(`Moved ${fileName(rel)} to ${targetFolder}`, { path_before: rel, path_after: to }, () => {
    if (t.rel !== to) return refused(to);
    const stale = putBack();
    if (stale) return refused(stale);
    Object.assign(t, { rel, playlist: folderOfRel(rel) });
    return { label: `Moved ${fileName(rel)} back to ${folderOfRel(rel)}`, path_before: to, path_after: rel };
  });
  const { rel: _rel, ...shown } = t;
  return { ...shown, path: `${rootOf(path)}/${to}` };
}

function deleteTrack({ path }) {
  const rel = relOf(path);
  const at = tracks.findIndex((x) => x.rel === rel);
  if (at < 0) throw new Error(`not in the library: ${rel}`);
  if (mock.deleteRefused.includes(fileName(rel))) throw "file in use";
  const [t] = tracks.splice(at, 1);
  const putBack = repointEntries(rel, null);
  journal(`Deleted ${fileName(rel)} (in the bin)`, { path_before: rel, path_after: null }, () => {
    const stale = putBack();
    if (stale) return refused(stale);
    tracks.splice(at, 0, t);
    return { label: `Restored ${fileName(rel)} from the bin`, path_before: null, path_after: rel };
  });
  return null;
}

function playlistDelete({ name }) {
  const at = playlists.findIndex((p) => p.name === name);
  if (at < 0) throw new Error(`no playlist ${name}`);
  const [pl] = playlists.splice(at, 1);
  journal(`Deleted playlist ${name}`, { path_before: null, path_after: null }, () => {
    playlists.splice(at, 0, pl);
    return { label: `Restored playlist ${name}`, path_before: null, path_after: null };
  });
  return null;
}

/** Undoes the journaled change at `at` in the history, as the core's undo batch reports it. */
function undoAt(at) {
  const batch = `fixture-undo-${++batchSeq}`;
  // A test can make the undo leave entries as they are (changed since, file in use): nothing is put back.
  const forced = mock.undoSkipped ?? [];
  const entry = forced.length || at < 0 ? null : mock.history[at];
  // The change's own check: an entry that is not as the change left it is refused, not forced.
  const result = entry ? entry.undo() : { skipped: structuredClone(forced) };
  const skipped = result.skipped ?? [];
  if (entry && !skipped.length) {
    mock.history.splice(at, 1);
    mock.undone.push(entry.summary.batch);
  }
  const applied = skipped.length ? [] : [result].flat();
  const report = { batch, applied, skipped, failed: [], aborted: false };
  void emit("core:batch", report);
  return report;
}

const undoLast = () => undoAt(mock.history.length - 1);

/** undo_batch: that change by its id, newer ones left as they are; refused like the core when undone or unknown. */
function undoBatch({ batch }) {
  if (mock.undone.includes(batch)) throw "this change was undone already";
  const at = mock.history.findIndex((h) => h.summary.batch === batch);
  if (at < 0) throw "no record of this change"; // the host's words: never the raw id
  return undoAt(at);
}

// Playlist covers: playlist_cover, playlist_cover_set, playlist_cover_mix (mock-covers.mjs).
const listCovers = createCoversMock({ mock, known: playlistNamed, journal });
// "Clean up song files": clean_scan, clean_run, clean_stop, clean_last (mock-clean.mjs).
const clean = createCleanMock({ mock, tracks, relOf, fileName, emit, journal });
// "Enrich songs": the enrich_* commands (mock-enrich.mjs).
const check = createCheckMock({ mock });
const enrich = createEnrichMock({ mock, tracks, fixtureRoot: FIXTURE_ROOT, relOf, fileName, emit, journal });

/** The host's words (app/src-tauri/src/ffmpeg.rs): a download refused for want of ffmpeg, where Soundhood can get it and
 * where it cannot, a fetch that was stopped. */
const FFMPEG_NEEDED = "ffmpeg is needed first: Get ffmpeg in Settings, YouTube.";
const FFMPEG_NEEDED_ON_PATH = "ffmpeg is needed first: install ffmpeg and ffprobe so that they are on PATH.";
const FFMPEG_STOPPED = "Stopped. Nothing was installed.";
const PHONE_FFMPEG = "The phone carries its own ffmpeg.";

/** Get ffmpeg on the PC: some progress, then the fetched state, as the host answers; held while `holdFfmpeg`. */
function ffmpegFetch() {
  if (fx.platform === "android") throw PHONE_FFMPEG;
  if (mock.ffmpeg.fetching) throw "ffmpeg is being fetched already";
  mock.ffmpegFetches++;
  mock.ffmpeg = { ...mock.ffmpeg, fetching: true };
  const total = mock.ffmpeg.bytes;
  void emit("ffmpeg:progress", { stage: "download", done: Math.round(total * 0.4), total });
  return new Promise((resolve, refuse) => {
    const end = (then) => {
      mock.ffmpeg = { ...mock.ffmpeg, fetching: false };
      mock.finishFfmpeg = mock.stopFfmpeg = undefined;
      then();
    };
    mock.stopFfmpeg = () => end(() => refuse(FFMPEG_STOPPED));
    mock.finishFfmpeg = () =>
      end(() => {
        if (mock.ffmpegError) {
          const reason = mock.ffmpegError;
          mock.ffmpegError = "";
          return refuse(reason);
        }
        mock.ffmpeg = { ...mock.ffmpeg, source: "fetched" };
        resolve({
          state: structuredClone(mock.ffmpeg),
          log: [
            "ffmpeg autobuild-2026-11-30-12-45: ffmpeg-n8.1.3-1018-g945159fc5b-win64-lgpl-shared-8.1.zip from https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases/download/autobuild-2026-11-30-12-45/ffmpeg-n8.1.3-1018-g945159fc5b-win64-lgpl-shared-8.1.zip",
            "verified; installed ~/AppData/Roaming/soundhood/sidecars/ffmpeg.exe",
          ],
        });
      });
    if (!mock.holdFfmpeg) setTimeout(() => mock.finishFfmpeg?.(), 50);
  });
}

const fromBase64 = (b64) => Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
const covers = Object.fromEntries(Object.entries(fx.covers).map(([k, b64]) => [k, fromBase64(b64)]));
// The host returns raw bytes; the app needs a real ArrayBuffer of exactly that length.
const arrayBuffer = (bytes) => bytes.slice().buffer;

function answer(cmd, args) {
  switch (cmd) {
    case "platform":
      return fx.platform;
    case "plugin:store|load":
      return 1; // the resource id of the one settings store
    case "plugin:store|get":
      return store.has(args.key) ? [store.get(args.key), true] : [null, false];
    case "plugin:store|set":
      store.set(args.key, args.value);
      return null;
    case "plugin:store|save":
      return null;
    case "scan_music_folder":
      mock.scans.push(args.dir);
      if (mock.unreadable.includes(args.dir)) throw "Selected path is not a directory"; // the host's words
      return scanOf(args.dir);
    case "list_tracks":
      return scanOf(args.dir);
    case "list_playlists":
      return playlists.map(listCovers.shown);
    case "queue_read":
      return "";
    case "queue_write":
      return null;
    case "cover_art": {
      const key = fx.coverOf[fixturePath(args.path)];
      return arrayBuffer(key ? covers[key] : new Uint8Array(0)); // empty = no cover
    }
    case "lyrics":
      return structuredClone(mock.lyrics[fileName(relOf(args.path))] ?? null);
    case "read_file_bytes":
      return arrayBuffer(mock.songBytes?.(args.path) ?? silentWav(fx.durationOf[fixturePath(args.path)] ?? 1));
    case "write_tags":
      if (mock.writeTagsError) throw mock.writeTagsError;
      return writeTags(args.args);
    case "download_titles":
      return downloadTitles(args.args);
    case "playlist_add":
      return playlistAdd(args.args);
    case "playlist_remove":
      return playlistRemove(args.args);
    case "playlist_create":
      return playlistCreate(args.args);
    case "playlist_delete":
      return playlistDelete(args.args);
    case "playlists_from_folders":
      return playlistsFromFolders();
    case "move_track":
      return moveTrack(args.args);
    case "delete_track":
      return deleteTrack(args.args);
    case "ytdlp_download_audio":
      // The download runs in the host; the test sends its output and end with __soundhoodEmit.
      mock.downloads.push(structuredClone(args.args));
      // As the host (ffmpeg.rs `gate`): no ffmpeg, no yt-dlp; ffmpeg alone only where there is no ffprobe to get.
      if (mock.ffmpeg.source === "missing") throw mock.ffmpeg.canFetch ? FFMPEG_NEEDED : FFMPEG_NEEDED_ON_PATH;
      if (mock.ffmpeg.source === "alone" && mock.ffmpeg.canFetch) throw FFMPEG_NEEDED;
      if (mock.downloadError) {
        const reason = mock.downloadError;
        mock.downloadError = "";
        throw reason;
      }
      return null;
    case "vpn_state":
      mock.vpnLooks++;
      return mock.vpn;
    case "downloader_path":
      return mock.downloaderPath;
    case "ffmpeg_state":
      if (fx.platform === "android") throw PHONE_FFMPEG;
      return structuredClone(mock.ffmpeg);
    case "ffmpeg_fetch":
      return ffmpegFetch();
    case "ffmpeg_fetch_stop":
      mock.stopFfmpeg?.();
      return null;
    case "plugin:soundhood-ytdl|download":
      mock.downloads.push(structuredClone(args.args));
      // Held: the download runs until the test calls __soundhoodMock.finishPhoneDownload().
      if (mock.holdPhoneDownload) {
        return new Promise((resolve, refuse) => {
          mock.finishPhoneDownload = () => (mock.phoneDownloadError ? refuse(mock.phoneDownloadError) : resolve(structuredClone(mock.phoneDownload)));
        });
      }
      if (mock.phoneDownloadError) throw mock.phoneDownloadError;
      return structuredClone(mock.phoneDownload);
    case "plugin:soundhood-ytdl|cancel":
      mock.cancels.push(structuredClone(args.args));
      return null;
    case "plugin:dialog|open":
      mock.picks.push(args.options.defaultPath ?? "");
      return mock.pickFolder;
    case "plugin:soundhood-ytdl|pick_folder":
      mock.picks.push(args.args.start);
      if (mock.pickError) throw mock.pickError;
      if (mock.pickRefused) return { end: "refused", ...mock.pickRefused };
      return mock.pickFolder ? { end: "picked", path: mock.pickFolder } : { end: "closed" };
    case "plugin:soundhood-ytdl|playback":
      mock.playback.push(structuredClone(args.args));
      return null;
    case "plugin:soundhood-ytdl|leave_app":
      mock.left++;
      return null;
    case "plugin:app|register_listener":
    case "plugin:soundhood-ytdl|register_listener":
      mock.listeners.push({ event: args.event, handler: args.handler });
      return null;
    case "plugin:app|remove_listener":
    case "plugin:soundhood-ytdl|remove_listener":
      mock.listeners = mock.listeners.filter((l) => l.handler.id !== args.channelId);
      return null;
    case "plugin:soundhood-ytdl|proton_status":
      return structuredClone(mock.proton);
    case "plugin:soundhood-ytdl|proton_login":
      if (mock.protonLoginError) throw mock.protonLoginError;
      mock.proton = { bundled: true, connected: true, username: args.args.username };
      return { connected: true, username: args.args.username, folders: "Music" };
    case "plugin:soundhood-ytdl|proton_logout":
      mock.proton = { bundled: true, connected: false, username: "" };
      return null;
    case "plugin:soundhood-ytdl|proton_check":
      return check.proton_check(args.args);
    case "plugin:soundhood-ytdl|proton_check_stop":
      return check.proton_check_stop();
    case "plugin:soundhood-ytdl|ytdlp_update": {
      mock.updates++;
      const answer = { status: "DONE", version: fx.ytdlpVersion };
      return mock.holdUpdate ? new Promise((resolve) => (mock.finishUpdate = () => resolve(answer))) : answer;
    }
    case "plugin:soundhood-ytdl|ytdlp_version":
      return { version: fx.ytdlpVersion };
    case "last_change":
      return mock.history.at(-1)?.summary ?? null;
    case "undo_last":
      return undoLast();
    case "undo_batch":
      return undoBatch(args);
    case "clean_scan":
    case "clean_run":
    case "clean_stop":
    case "clean_last":
      return clean[cmd](args);
    case "playlist_cover":
    case "playlist_cover_set":
    case "playlist_cover_mix":
      return listCovers[cmd](args);
    case "enrich_state":
    case "enrich_look":
    case "enrich_look_stop":
    case "enrich_start":
    case "enrich_stop":
    case "enrich_stop_writing":
    case "enrich_dismiss":
    case "enrich_apply":
    case "enrich_new":
    case "enrich_lyrics_known":
    case "enrich_lyrics":
      return enrich[cmd](args);
    case "rebuild_index":
      return { total: fx.tracks.length, read: fx.tracks.length, removed: 0, millis: 1500 };
    case "dev_fixture_root":
      return { root: args.enable ? FIXTURE_ROOT : "" };
    case "self_test":
      return { passed: 2, failed: 0, lines: ["PASS fixture library builds", "PASS tags round-trip"] };
    case "diagnostics":
      return {
        appVersion: "0.3.0",
        platform: fx.platform,
        os: fx.platform === "android" ? "Android 15" : "Windows 11",
        deviceId: "00000000-0000-4000-8000-000000000000",
        indexPath: "~/fixture/library-index.sqlite",
        orphansRemoved: [],
        sidecars: "yt-dlp 2026.10.01, deno 2.9.8",
      };
    default:
      ipc.unknown.push(cmd);
      throw new Error(`fixture: no mock for ${cmd}`);
  }
}

// shouldMockEvents: plugin:event|listen/unlisten/emit are answered by the mock itself.
mockIPC(
  (cmd, args) => {
    ipc.pending++;
    ipc.calls.push(cmd);
    ipc.lastAt = performance.now();
    // A slow host: the command runs when it is called, its answer (or its refusal) arrives `delay` ms later.
    const ms = mock.delay[cmd];
    try {
      const value = answer(cmd, args ?? {});
      return ms ? new Promise((resolve) => setTimeout(() => resolve(value), ms)) : value;
    } catch (err) {
      if (!ms) throw err;
      return new Promise((_, refuse) => setTimeout(() => refuse(err), ms));
    } finally {
      ipc.pending--;
      ipc.lastAt = performance.now();
    }
  },
  { shouldMockEvents: true },
);
// Tauri serves files as http://asset.localhost/<path> on Windows and Android alike.
mockConvertFileSrc("windows");

// The screenshots need the app's playing state, not sound: play() resolves without playing.
// realSound() lets songs really play (equalizer.spec.mjs, which listens to them).
const { play: realPlay, pause: realPause } = HTMLMediaElement.prototype;
mock.realSound = () => Object.assign(HTMLMediaElement.prototype, { play: realPlay, pause: realPause });
HTMLMediaElement.prototype.play = function play() {
  return Promise.resolve();
};
HTMLMediaElement.prototype.pause = function pause() {};
