// The app: calls the hooks, hands each one what it needs from the others, and gives the screens all
// of it through AppContext; the shell (AppShell) draws them. The hooks are called in this order on
// purpose: React runs effects in call order, and effects that share state, listeners or settings keep
// the order they had when all of this was one component (see the notes at the calls).
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import "../design/index.css";
import "./screens.css";
import { ToastProvider } from "../design";
import { useClean } from "../features/clean/useClean";
import { useEnrich } from "../features/enrich/useEnrich";
import { useLyricsLookup } from "../features/enrich/useLyricsLookup";
import { NO_NEW_SONGS, useNewSongs } from "../features/enrich/useNewSongs";
import { CHECKING } from "../features/sync/checkWords";
import { useDevMode } from "../hooks/useDevMode";
import { useDialogs } from "../hooks/useDialogs";
import { useDownloads, useYtdlpEvents } from "../hooks/useDownloads";
import { useEqualizer } from "../hooks/useEqualizer";
import { NO_FFMPEG, useFfmpeg } from "../hooks/useFfmpeg";
import { useLibrary } from "../hooks/useLibrary";
import { useCoreBatchLog, useLog } from "../hooks/useLog";
import { useNavigation } from "../hooks/useNavigation";
import { useNotices } from "../hooks/useNotices";
import { usePhoneLayout } from "../hooks/usePhoneLayout";
import { usePlayer } from "../hooks/usePlayer";
import { usePlaylists } from "../hooks/usePlaylists";
import { usePrefs } from "../hooks/usePrefs";
import { useProton } from "../hooks/useProton";
import { useSelection } from "../hooks/useSelection";
import { useStartup } from "../hooks/useStartup";
import { useTrackEdits } from "../hooks/useTrackEdits";
import { useUnsureArtists } from "../hooks/useUnsureArtists";
import { forgetCovers } from "../lib/covers";
import { forgetPlaylistCovers } from "../lib/playlistCovers";
import type { Track } from "../lib/types";
import { AppShell } from "./AppShell";
import { AppContext, type AppActions, type AppContextValue, type Picker } from "./context";

export default function App() {
  return (
    <ToastProvider>
      <AppRoot />
    </ToastProvider>
  );
}

function AppRoot() {
  // "windows" | "linux" | "macos" | "android" | "ios" (from Rust). Phones: Android's folder picker, no Recycle Bin.
  // It decides what the host can do (Proton sync, the bin), never the layout: that is the shell's width.
  const [platform, setPlatform] = useState<string>("");
  const isMobile = platform === "android" || platform === "ios";
  // No status line: messages go to toasts, reports and the log (useNotices). The hooks that still
  // report in status lines get setStatus, which routes each line.
  const notices = useNotices();
  const setStatus = notices.setStatus;
  const prefs = usePrefs();
  // Why downloads, sync and edits may not start now: song files are being cleaned up or enriched, or put
  // back by the undo of either. "" when they may.
  const busyRef = useRef("");
  // The phone's downloader is being updated or checked (useProton says it).
  const helperBusyRef = useRef(false);
  // "Clean up and enrich new downloads", for the downloads (useNewSongs fills it in).
  const newSongsRef = useRef(NO_NEW_SONGS);
  // The download or the sync an undo of many files waits for, "" when none runs.
  const goingRef = useRef<() => string>(() => "");
  // A download the PC's host refused for want of ffmpeg, for useFfmpeg (which fills it in).
  const ffmpegRef = useRef(NO_FFMPEG);

  // Library first: every later hook reads its folderRef.
  const lib = useLibrary({ isMobile, setStatus, notify: notices.notify });
  const log = useLog({ folderRef: lib.folderRef, isMobile, platform, notices });
  // The player's effects (volume, autoplay, audio listeners, cover, Media Session) keep their own order.
  const player = usePlayer({
    isMobile,
    setStatus,
    allTracks: lib.allTracks,
    filteredTracks: lib.filteredTracks,
    openPlaylistView: lib.openPlaylistView,
    setPlView: lib.setPlView,
    setPlaylist: lib.setPlaylist,
    setArtistView: lib.setArtistView,
  });
  const equalizer = useEqualizer({ isMobile, player, notices });
  // Document keydown listeners stay in their old order: selection (Ctrl+A, Escape), then the boxes
  // (Escape), then the developer shortcut in useDevMode.
  const sel = useSelection({ filteredTracks: lib.filteredTracks });
  const dialogs = useDialogs();
  const phone = usePhoneLayout();
  // The phone's plugin listeners stay in their old order: download progress here, Proton sync below.
  const dl = useDownloads({
    isMobile,
    notices,
    downloader: prefs.downloader,
    prefsLoaded: prefs.loaded,
    setupOpen: !!prefs.onboarding?.length,
    openSettings: () => phone.setMSettings(true),
    folder: lib.folder,
    folderRef: lib.folderRef,
    allTracks: lib.allTracks,
    setAllTracks: lib.setAllTracks,
    loadPlaylists: lib.loadPlaylists,
    refreshLastChange: lib.refreshLastChange,
    setDlLogs: log.setDlLogs,
    appendLog: log.appendLog,
    busyRef,
    helperBusyRef,
    newSongsRef,
    ffmpegRef,
  });
  // ffmpeg on the PC; once it is here, the link that waited for it goes on (or the queue that was running).
  const ffmpeg = useFfmpeg({
    isMobile,
    notices,
    appendLog: log.appendLog,
    neededRef: ffmpegRef,
    goOn: (w) => (w.run ? dl.runQueue() : dl.downloadQueuedLink(w.url)),
  });
  const playlists = usePlaylists({
    isMobile,
    setStatus,
    notices,
    folderRef: lib.folderRef,
    setPlaylistFiles: lib.setPlaylistFiles,
    plView: lib.plView,
    setPlView: lib.setPlView,
    openPlaylistView: lib.openPlaylistView,
    refreshLastChange: lib.refreshLastChange,
    setConfirmDeletePlaylist: dialogs.setConfirmDeletePlaylist,
  });
  const edits = useTrackEdits({
    isMobile,
    notices,
    folderRef: lib.folderRef,
    setAllTracks: lib.setAllTracks,
    loadPlaylists: lib.loadPlaylists,
    refreshLastChange: lib.refreshLastChange,
    plView: lib.plView,
    setPlView: lib.setPlView,
    setSelectedPaths: sel.setSelectedPaths,
    appendLog: log.appendLog,
    currentPathRef: player.currentPathRef,
    setCurrentPath: player.setCurrentPath,
    setCurrentPlaylist: player.setCurrentPlaylist,
    releasePlayingTrack: player.releasePlayingTrack,
    reloadHeldTrack: player.reloadHeldTrack,
    stopPlayer: player.stopPlayer,
    editTags: dialogs.editTags,
    setEditTags: dialogs.setEditTags,
    setConfirmDelete: dialogs.setConfirmDelete,
    busyRef,
    goingRef,
  });
  const proton = useProton({
    isMobile,
    mSettings: phone.mSettings,
    notices,
    folderRef: lib.folderRef,
    fixtureRoot: lib.fixtureRoot,
    setDlLogs: log.setDlLogs,
    appendLog: log.appendLog,
    busyRef,
    helperBusyRef,
  });
  const { downloadTaken } = dl;
  const { checkingNow } = proton;
  useLayoutEffect(() => {
    goingRef.current = () => (downloadTaken() ? "a download is running" : checkingNow() ? CHECKING : "");
  });
  const dev = useDevMode({
    isMobile,
    notices,
    folderRef: lib.folderRef,
    fixtureRoot: lib.fixtureRoot,
    setFixtureRoot: lib.setFixtureRoot,
    importFolderPath: lib.importFolderPath,
    appendLog: log.appendLog,
    appendQuietLog: log.appendQuietLog,
    setFolder: lib.setFolder,
    setAllTracks: lib.setAllTracks,
    setPlaylistFiles: lib.setPlaylistFiles,
    setSelectedPaths: sel.setSelectedPaths,
    setPlaylist: lib.setPlaylist,
    setPlView: lib.setPlView,
    setArtistView: lib.setArtistView,
    clearFilters: lib.clearFilters,
    setLastChange: lib.setLastChange,
    currentPathRef: player.currentPathRef,
    stopPlayer: player.stopPlayer,
  });
  const clean = useClean({
    folderRef: lib.folderRef,
    busyRef,
    edits,
    dlBusy: dl.dlBusy,
    syncBusy: proton.protonBusy !== "",
    devBusy: dev.devBusy !== "",
    lastChange: lib.lastChange,
    setAllTracks: lib.setAllTracks,
    currentPathRef: player.currentPathRef,
    releasePlayingTrack: player.releasePlayingTrack,
    reloadHeldTrack: player.reloadHeldTrack,
    refreshLastChange: lib.refreshLastChange,
    appendLog: log.appendLog,
  });
  const enrich = useEnrich({
    folder: lib.folder,
    folderRef: lib.folderRef,
    busyRef,
    notices,
    edits,
    dlBusy: dl.dlBusy,
    syncBusy: proton.protonBusy !== "",
    devBusy: dev.devBusy !== "",
    openSettings: () => phone.setMSettings(true),
    setAllTracks: lib.setAllTracks,
    currentPathRef: player.currentPathRef,
    releasePlayingTrack: player.releasePlayingTrack,
    reloadHeldTrack: player.reloadHeldTrack,
    refreshLastChange: lib.refreshLastChange,
    appendLog: log.appendLog,
    lookups: prefs.lookups,
  });
  const { openAndCheck } = clean;
  const { setMSettings, setSettingsGroup } = phone;
  // A queue that waits because YouTube refused a link is not downloading.
  const inQueue = !!dl.run && !dl.refused.waiting();
  const sayUnsure = useUnsureArtists({
    folder: lib.folder,
    allTracks: lib.allTracks,
    downloading: dl.dlBusy || inQueue,
    inQueue,
    notices,
    edits,
    openCleanUp: () => {
      setMSettings(true);
      openAndCheck();
    },
    appendLog: log.appendLog,
  });
  useNewSongs({
    newSongsRef,
    wanted: prefs.lookups && prefs.newDownloads,
    folderRef: lib.folderRef,
    busyRef,
    notices,
    edits,
    dlBusy: dl.dlBusy,
    downloadTaken: dl.downloadTaken,
    syncBusy: proton.protonBusy !== "",
    checkingNow: proton.checkingNow,
    devBusy: dev.devBusy !== "",
    currentPath: player.currentPath,
    currentPathRef: player.currentPathRef,
    setAllTracks: lib.setAllTracks,
    refreshLastChange: lib.refreshLastChange,
    appendLog: log.appendLog,
    sayUnsure,
  });
  const openSettingsAt = useCallback(
    (group: string) => {
      setSettingsGroup(group);
      setMSettings(true);
    },
    [setMSettings, setSettingsGroup],
  );
  // The Lyrics button of a song without lyrics: why, and Look up lyrics for that song alone.
  const lyricsLookup = useLyricsLookup({
    folderRef: lib.folderRef,
    busyRef,
    notices,
    edits,
    downloadTaken: dl.downloadTaken,
    checkingNow: proton.checkingNow,
    devBusy: dev.devBusy !== "",
    enriching: enrich.running,
    lookups: prefs.lookups,
    lrclib: prefs.lrclib,
    testLibrary: lib.fixtureOn,
    currentPathRef: player.currentPathRef,
    refreshLastChange: lib.refreshLastChange,
    appendLog: log.appendLog,
    openLookups: () => openSettingsAt("Online lookups"),
  });
  // Startup reads the settings after the volume effect has run (it never writes before they are
  // read), and before the yt-dlp and core:batch listeners, as it always did.
  useStartup({
    setPlatform,
    setStatus,
    setDlTarget: dl.setDlTarget,
    setDlPlaylists: dl.setDlPlaylists,
    setSortMode: lib.setSortMode,
    setShareQueue: dl.setShareQueue,
    setVolume: player.setVolume,
    settingsLoadedRef: player.settingsLoadedRef,
    setDevMode: dev.setDevMode,
    setFixtureRoot: lib.setFixtureRoot,
    setFolder: lib.setFolder,
    folderRef: lib.folderRef,
    setAllTracks: lib.setAllTracks,
    setPlaylist: lib.setPlaylist,
    clearFilters: lib.clearFilters,
    loadPlaylists: lib.loadPlaylists,
    refreshLastChange: lib.refreshLastChange,
    prefs,
  });
  useYtdlpEvents({
    noteDlOutput: dl.noteDlOutput,
    setDlLogs: log.setDlLogs,
    lastDownloadRef: dl.lastDownloadRef,
    finishDownloadRef: dl.finishDownloadRef,
  });
  useCoreBatchLog(log.appendQuietLog);

  // Where the user is (tabs, the open list, Playing, search). A new list on screen ends the selection.
  const nav = useNavigation({
    lib,
    hasTrack: !!player.currentPath,
    onListChange: () => {
      sel.clear();
      phone.setMSelectMode(false);
    },
  });

  // Another library: the covers read from the old one go.
  useEffect(() => {
    forgetCovers();
    forgetPlaylistCovers();
  }, [lib.folder]);

  // The sheets the screens open (Overlays.tsx).
  const [picker, setPicker] = useState<Picker | null>(null);
  const openSettings = phone.setMSettings;
  const actions = useMemo<AppActions>(
    () => ({
      addToPlaylist: (tracks: Track[]) => tracks.length && setPicker({ kind: "add", tracks }),
      newPlaylist: (tracks: Track[] = []) => setPicker({ kind: "new", tracks }),
      moveToFolder: (tracks: Track[]) => tracks.length && setPicker({ kind: "move", tracks }),
      openSettings: () => openSettings(true),
      openSettingsAt,
    }),
    [openSettings, openSettingsAt],
  );

  const ctx: AppContextValue = { isMobile, lib, player, sel, dialogs, playlists, edits, dl, log, proton, dev, phone, nav, actions, notices, prefs, clean, enrich, equalizer, ffmpeg, lyricsLookup };

  return (
    <AppContext.Provider value={ctx}>
      <audio key={player.audioKey} ref={player.audioRef} preload="metadata" />
      <AppShell picker={picker} closePicker={() => setPicker(null)} />
    </AppContext.Provider>
  );
}
