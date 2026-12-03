// The library: its folder, its tracks and playlist files, what the browse panel shows, the list of
// tracks that follows from it, scanning and importing, and the newest change that can be undone.
import { useCallback, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { ChangeSummary } from "../coreIpc";
import { isTestLibrary, sameFolder } from "../testLibrary";
import { arriving } from "../lib/arriving";
import { askForFolder, type Asked } from "../lib/folderPicker";
import { genreChoicesOf, genreName, genreNames, hasGenre } from "../lib/genres";
import { retryPlaylistCovers } from "../lib/playlistCovers";
import { filterSongs } from "../lib/songFilter";
import { KEY_LIBRARY_DIR, KEY_SORT, storePromise } from "../lib/store";
import { UNTAGGED, relKey, sortTracks, splitArtists } from "../lib/tracks";
import type { SortMode } from "../lib/tracks";
import type { PlaylistFile, Setter, Track } from "../lib/types";
import { songCount } from "../features/library/trackInfo";
import type { CoveredList } from "./useCovers";
import { useSongDetails } from "./useSongDetails";

export type Library = ReturnType<typeof useLibrary>;

type LibraryArgs = {
  isMobile: boolean;
  setStatus: Setter<string>;
  notify: (n: { text: string }) => void;
};

export function useLibrary({ isMobile, setStatus, notify }: LibraryArgs) {
  const [folder, setFolderState] = useState<string>("");
  const [allTracks, setAllTracks] = useState<Track[]>([]);

  // What the track list shows: a folder ("(all)" = every track), an artist, or a playlist file.
  const [playlist, setPlaylist] = useState<string>("(all)");
  const [artistView, setArtistView] = useState<string>("");
  // The playlist file being viewed ("" = none). Exactly one of artistView / plView / folder is active.
  const [plView, setPlView] = useState<string>("");
  const [playlistFiles, setPlaylistFiles] = useState<PlaylistFile[]>([]);
  // Filters the open list (the search field while a list is open).
  const [query, setQuery] = useState<string>("");
  // The genres the open list is filtered by (their keys, lib/genres.ts). Never saved.
  const [genres, setGenres] = useState<string[]>([]);
  const [sortMode, setSortMode] = useState<SortMode>("Natural order");

  // IMPORTANT: avoid duplicate ytdlp listeners in dev/hmr by using a ref for latest folder. It changes
  // with the call, not with the render: a read of the old folder that ends in between shows nothing.
  // The same folder change also reloads the links queue; that half lives in useDownloads.
  const folderRef = useRef<string>("");
  const setFolder = useCallback((dir: string) => {
    folderRef.current = dir;
    setFolderState(dir);
  }, []);
  useSongDetails({ folderRef, sortMode, setAllTracks });

  // The fixture root the host returned (remembered); the test library is shown when the current
  // library is that folder.
  const [fixtureRoot, setFixtureRoot] = useState<string>("");
  const fixtureOn = isTestLibrary(folder, fixtureRoot);

  // "Undo last change": the newest change on this device that can still be undone (from the
  // journal), re-read after every command that writes, after a rescan and after an undo.
  const [lastChange, setLastChange] = useState<ChangeSummary | null>(null);
  const lastChangeSeqRef = useRef<number>(0);
  async function refreshLastChange(lib: string = folderRef.current) {
    if (lib !== folderRef.current) return; // another folder was chosen: its own change is shown
    const seq = ++lastChangeSeqRef.current; // only the newest answer counts
    if (!lib) { setLastChange(null); return; }
    try {
      const c = await invoke<ChangeSummary | null>("last_change", { libraryDir: lib });
      if (seq === lastChangeSeqRef.current) setLastChange(c ?? null);
    } catch {
      if (seq === lastChangeSeqRef.current) setLastChange(null);
    }
  }

  const playlists = useMemo(() => {
    const set = new Set<string>();
    for (const t of allTracks) set.add(t.playlist || "(root)");
    const arr = Array.from(set);
    arr.sort((a, b) => a.localeCompare(b));
    return ["(all)", ...arr.filter((x) => x !== "(all)")];
  }, [allTracks]);

  // Artist index: every artist named in a tag (collaborations count under each name) → track count.
  const artists = useMemo(() => {
    const counts = new Map<string, number>();
    for (const t of allTracks) {
      for (const a of splitArtists(t.artist)) counts.set(a, (counts.get(a) ?? 0) + 1);
    }
    return Array.from(counts.entries())
      .map(([name, count]) => ({ name, count }))
      .sort((a, b) => {
        if (a.name === UNTAGGED) return 1; // always last
        if (b.name === UNTAGGED) return -1;
        return a.name.localeCompare(b.name, undefined, { sensitivity: "base" });
      });
  }, [allTracks]);

  // Tracks by their playlist-file key, for resolving m3u8 entries.
  const tracksByKey = useMemo(() => {
    const m = new Map<string, Track>();
    const root = folder;
    if (!root) return m;
    for (const t of allTracks) m.set(relKey(root, t.path).toLowerCase(), t);
    return m;
  }, [allTracks, folder]);

  // Each playlist file's songs in its own order (lines whose file is gone are left out, as in the list).
  const tracksOfPlaylist = useMemo(() => {
    const m = new Map<string, Track[]>();
    for (const pl of playlistFiles) {
      const out: Track[] = [];
      for (const e of pl.entries) {
        const t = tracksByKey.get(e.toLowerCase());
        if (t) out.push(t);
      }
      m.set(pl.name, out);
    }
    return m;
  }, [playlistFiles, tracksByKey]);

  const currentPlaylistFile = useMemo(
    () => (plView ? playlistFiles.find((p) => p.name === plView) ?? null : null),
    [playlistFiles, plView]
  );

  // Every song of the open list, before the search field and the genres.
  const listTracks = useMemo(() => {
    if (plView) {
      // playlist FILE: entries in their own order; entries whose file is gone are skipped
      const pl = currentPlaylistFile;
      if (!pl) return [];
      const out: Track[] = [];
      for (const e of pl.entries) {
        const t = tracksByKey.get(e.toLowerCase());
        if (t) out.push(t);
      }
      return out;
    }
    return allTracks.filter((t) => {
      // virtual playlist: every track by this artist, whatever folder it lives in
      if (artistView) return splitArtists(t.artist).includes(artistView);
      return playlist === "(all)" || (t.playlist || "(root)") === playlist;
    });
  }, [allTracks, playlist, artistView, plView, currentPlaylistFile, tracksByKey]);
  // Those the search field leaves: the genres are counted over them, so choosing one changes no count.
  const foundTracks = useMemo(() => filterSongs(listTracks, { text: query, genres: [] }), [listTracks, query]);
  const filteredTracks = useMemo(
    () => sortTracks(filterSongs(foundTracks, { text: "", genres }), sortMode),
    [foundTracks, genres, sortMode]
  );

  // The Genre list of the open list. A genre has one name in the whole library.
  const names = useMemo(() => genreNames(allTracks), [allTracks]);
  const genreChoices = useMemo(() => genreChoicesOf(foundTracks, genres, names), [foundTracks, genres, names]);
  const listHasGenres = useMemo(() => listTracks.some(hasGenre), [listTracks]);
  const chosenGenres = useMemo(() => genres.map((k) => genreName(k, names)), [genres, names]);

  /** The open list is left: nothing filters the next one. */
  function clearFilters() {
    setQuery("");
    setGenres((g) => (g.length ? [] : g));
  }

  async function chooseSort(mode: SortMode) {
    setSortMode(mode);
    try {
      const store = await storePromise;
      await store.set(KEY_SORT, mode);
      await store.save();
    } catch {
      /* non-fatal */
    }
  }

  /** A playlist as usePlaylistCovers takes it. */
  function coveredList(pl: PlaylistFile): CoveredList {
    return { name: pl.name, cover: pl.cover, paths: (tracksOfPlaylist.get(pl.name) ?? []).map((t) => t.path) };
  }

  // Is the selected track already in a given playlist file?
  function inPlaylist(pl: PlaylistFile, t: Track) {
    const k = relKey(folder, t.path).toLowerCase();
    return pl.entries.some((e) => e.toLowerCase() === k);
  }

  /** Nothing of a folder that is not the one in use (any more). */
  async function loadPlaylists(lib: string): Promise<PlaylistFile[] | null> {
    if (folderRef.current !== lib) return null;
    try {
      const pls = await invoke<PlaylistFile[]>("list_playlists", { libraryDir: lib });
      if (folderRef.current !== lib) return null;
      retryPlaylistCovers(pls.map((p) => p.cover));
      setPlaylistFiles(pls);
      return pls;
    } catch (err) {
      setStatus(`Playlists: ${String(err)}`);
      return null;
    }
  }

  function openPlaylistView(name: string) {
    setArtistView("");
    setPlaylist("(all)");
    setPlView(name);
  }

  // Re-read the current Music folder (after renames/moves done outside the app).
  async function rescanLibrary() {
    const lib = folderRef.current;
    if (!lib) return;
    try {
      setStatus("Scanning…");
      const found = await invoke<Track[]>("scan_music_folder", { dir: lib });
      if (folderRef.current !== lib) return; // another folder was chosen meanwhile
      setAllTracks((prev) => arriving.without(lib, found, prev));
      setStatus(`Found ${songCount(found.length)}`);
      await loadPlaylists(lib);
    } catch (err) {
      setStatus(`Scan error: ${String(err)}`);
    }
    await refreshLastChange(lib);
  }

  // The folder that was chosen and is being read ("" = none).
  const [opening, setOpening] = useState<string>("");
  // Counts the folders chosen: only the last one is opened.
  const chosenRef = useRef<number>(0);

  /**
   * Opens the library in `path` (picked, typed, or the test library) and remembers it, once it could be
   * read: until then, and when it cannot be, the folder in use, its songs and its playlists stay. The
   * folder in use is only read again. False: not opened (it could not be read, or another was chosen).
   */
  async function importFolderPath(path: string): Promise<boolean> {
    const dir = path.trim();
    if (!dir) return false;
    const chosen = ++chosenRef.current;
    const last = () => chosen === chosenRef.current;
    setOpening(dir);
    if (sameFolder(dir, folderRef.current)) {
      await rescanLibrary();
      if (last()) setOpening("");
      return true;
    }
    let found: Track[];
    try {
      setStatus("Scanning…");
      found = await invoke<Track[]>("scan_music_folder", { dir });
    } catch (err) {
      if (!last()) return false;
      setOpening("");
      const kept = folderRef.current ? " Your music folder was not changed." : "";
      setStatus(`Can't read that folder.${kept}\n${String(err)}`);
      return false;
    }
    if (!last()) return false;
    setOpening("");
    setFolder(dir);
    setAllTracks(arriving.without(dir, found, []));
    setPlaylist("(all)");
    setPlView("");
    setArtistView("");
    clearFilters();
    setStatus(`Found ${songCount(found.length)}`);
    try {
      const store = await storePromise;
      await store.set(KEY_LIBRARY_DIR, dir);
      await store.save();
    } catch (err) {
      setStatus(`Can't save your choice of folder. It holds until the app closes.\n${String(err)}`);
    }
    await loadPlaylists(dir);
    await refreshLastChange(dir);
    return true;
  }

  // The folder picker is open: a second press does nothing.
  const pickingRef = useRef<boolean>(false);

  /**
   * "Choose" and "Change", in Settings and in the first-launch setup, on the PC and on the phone. "type":
   * only the folder's path, typed, works, and `why` (the phone).
   */
  async function pickFolder(startAt: string = ""): Promise<{ end: "taken" | "closed" } | { end: "type"; why: string }> {
    if (pickingRef.current) return { end: "closed" };
    pickingRef.current = true;
    let asked: Asked;
    try {
      // Android's picker opens at the folder in use; the PC's where it was last.
      const here = isMobile && !fixtureOn ? folderRef.current : "";
      asked = await askForFolder(isMobile, here || startAt);
    } catch (err) {
      setStatus(`Scan error: ${String(err)}`);
      return { end: "closed" };
    } finally {
      pickingRef.current = false;
    }
    if (asked.end === "refused" && asked.typePath) return { end: "type", why: asked.why };
    if (asked.end === "refused") notify({ text: asked.why });
    if (asked.end !== "picked") return { end: "closed" };
    return { end: (await importFolderPath(asked.path)) ? "taken" : "closed" };
  }

  return {
    folder,
    setFolder,
    folderRef,
    allTracks,
    setAllTracks,
    playlist,
    setPlaylist,
    artistView,
    setArtistView,
    plView,
    setPlView,
    playlistFiles,
    setPlaylistFiles,
    query,
    setQuery,
    genres,
    setGenres,
    /** The genres of the open list with their counts (after the search field, before the genres). */
    genreChoices,
    /** Some song of the open list has a genre. */
    listHasGenres,
    /** The names of the genres chosen. */
    chosenGenres,
    clearFilters,
    sortMode,
    setSortMode,
    fixtureRoot,
    setFixtureRoot,
    fixtureOn,
    lastChange,
    setLastChange,
    refreshLastChange,
    artists,
    /** The storage folders, "(all)" first. */
    folders: playlists,
    tracksByKey,
    tracksOfPlaylist,
    currentPlaylistFile,
    /** The songs of the open list the search field leaves, before the genres. */
    foundTracks,
    filteredTracks,
    chooseSort,
    coveredList,
    inPlaylist,
    loadPlaylists,
    openPlaylistView,
    rescanLibrary,
    opening,
    importFolderPath,
    pickFolder,
  };
}
