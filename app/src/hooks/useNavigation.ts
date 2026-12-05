// Where the user is: one of the three library tabs (Playlists, Artists, Folders), optionally a list
// of songs opened from it (a playlist, an artist, a folder, or every song), the Playing screen on top
// of either, and the search field's text. The same state drives every shell size: the phone shows it
// with bottom tabs and Back, the desktop with the sidebar.
//
// The open list is the library's view (useLibrary: plView, artistView, playlist), so the songs shown
// are the songs the player steps through, as before the rebuild. Opening a list sets that view, and so does going
// back to one; going back to a tab or a search keeps it (the music keeps playing from it). When the library stops showing the open list
// (its playlist was deleted, another library was loaded) the list closes. When an artist's songs get another artist (a
// clean-up that takes a channel's name out, its undo), the list goes along with them.
//
// Playing from: the list a song was started from (a playlist, an artist, a folder or every song),
// kept until another song is started; it names the source on the Playing screen and marks the
// playing playlist.
//
// Back goes to the page the user came from (navHistory.ts): the Back arrow of a list and Android's swipe
// (useBack.ts) do the same. With no such page a list goes to its tab, and a tab's screen stays.
//
// Search: with no list open, text in the field shows the Search screen. With a list open, the same
// field filters that list (the library's query), and so do the genres chosen in its Genre list; leaving
// the list clears both. Opening a result remembers the search, and Back returns to it.
import { useEffect, useRef, useState } from "react";
import { splitArtists } from "../lib/tracks";
import { createNavHistory, samePlace, type Place } from "./navHistory";
import type { Library } from "./useLibrary";

export type TopTab = "playlists" | "artists" | "folders";
export type DetailKind = "playlist" | "artist" | "folder" | "all";
/** A list of songs; `genres`: the names of the genres it is filtered by, where playing starts from it. */
export type Detail = { kind: DetailKind; name: string; genres?: string[] };
/** What the main area shows. */
export type Screen = TopTab | "detail" | "search" | "playing";

export type Navigation = ReturnType<typeof useNavigation>;

const TAB_OF: Record<DetailKind, TopTab> = { playlist: "playlists", artist: "artists", folder: "folders", all: "folders" };

/** The list the library's view shows now (what Next and Previous step through), with its genres. */
export function libraryView(lib: Pick<Library, "plView" | "artistView" | "playlist" | "chosenGenres">): Detail {
  const view = (kind: DetailKind, name: string): Detail => (lib.chosenGenres.length ? { kind, name, genres: lib.chosenGenres } : { kind, name });
  if (lib.plView) return view("playlist", lib.plView);
  if (lib.artistView) return view("artist", lib.artistView);
  return lib.playlist === "(all)" ? view("all", "(all)") : view("folder", lib.playlist);
}

/** True when both are the same list, whatever filters it. */
export const sameList = (a: Detail, b: Detail) => a.kind === b.kind && a.name === b.name;

/** True while the library's view is `d`. */
function libraryShows(d: Detail, lib: Pick<Library, "plView" | "artistView" | "playlist">): boolean {
  switch (d.kind) {
    case "playlist":
      return lib.plView === d.name;
    case "artist":
      return !lib.plView && lib.artistView === d.name;
    case "folder":
      return !lib.plView && !lib.artistView && lib.playlist === d.name;
    case "all":
      return !lib.plView && !lib.artistView && lib.playlist === "(all)";
  }
}

type NavigationArgs = {
  lib: Library;
  /** Something is loaded in the player (the Playing tab works). */
  hasTrack: boolean;
  /** Called whenever the list on screen changes: the selection and Select mode end. */
  onListChange: () => void;
};

export function useNavigation({ lib, hasTrack, onListChange }: NavigationArgs) {
  const [tab, setTab] = useState<TopTab>("playlists");
  const [detail, setDetail] = useState<Detail | null>(null);
  const [playing, setPlaying] = useState(false);
  const [query, setQueryText] = useState("");
  // The search the open list was reached from (its text and the tab under it), restored by Back.
  const [returnTo, setReturnTo] = useState<{ query: string; tab: TopTab } | null>(null);
  const [source, setSource] = useState<Detail | null>(null);
  const [history] = useState(createNavHistory);

  /** Where the user is; a list's own search is left with it. */
  const here = (): Place => ({ tab, detail, query: detail ? "" : query, returnTo, playing });
  /** The list is still there (`here` may be about one that was renamed or deleted since). */
  function exists({ detail: d }: Place): boolean {
    switch (d?.kind) {
      case "playlist":
        return lib.playlistFiles.some((p) => p.name === d.name);
      case "artist":
        return lib.artists.some((a) => a.name === d.name);
      case "folder":
        return lib.folders.includes(d.name);
      default:
        return true;
    }
  }

  /** Points the library's view at `d` (what the list shows and what the player steps through). */
  function showInLibrary(d: Detail) {
    if (d.kind === "playlist") {
      lib.openPlaylistView(d.name);
      return;
    }
    lib.setPlView("");
    lib.setArtistView(d.kind === "artist" ? d.name : "");
    lib.setPlaylist(d.kind === "folder" ? d.name : "(all)");
  }

  function openDetail(d: Detail) {
    const from = detail ? returnTo : query.trim() ? { query, tab } : null;
    const to: Place = { tab: TAB_OF[d.kind], detail: d, query: "", returnTo: from, playing: false };
    history.go(here(), to);
    show(to);
  }

  /** Puts the app at `p`. */
  function show(p: Place) {
    if (p.detail) showInLibrary(p.detail);
    lib.clearFilters();
    setReturnTo(p.returnTo);
    setQueryText(p.query);
    setDetail(p.detail);
    setTab(p.tab);
    setPlaying(p.playing && hasTrack);
    onListChange();
  }

  /** The page before; false when there is none (a tab's own screen with nothing to come back to). */
  function back(): boolean {
    if (playing) {
      setPlaying(false);
      return true;
    }
    if (!detail && query.trim()) {
      setQueryText("");
      return true;
    }
    // With the player emptied, Playing over this page would be this page.
    const asShown = (p: Place) => ({ ...p, playing: p.playing && hasTrack });
    const before = history.back(here(), (p) => exists(p) && !samePlace(asShown(p), here()));
    if (before) show(before);
    else if (detail) show({ tab: returnTo?.tab ?? tab, detail: null, query: returnTo?.query ?? "", returnTo: null, playing: false });
    else return false;
    return true;
  }

  /**
   * A tab or nav item. From the Playing screen, the current tab returns to where the user was;
   * otherwise a tab opens its top screen (tapping the current one again leaves an open list).
   */
  function goTo(id: TopTab | "playing") {
    if (id === "playing") {
      if (hasTrack) setPlaying(true);
      return;
    }
    if (playing && id === tab) {
      setPlaying(false);
      return;
    }
    const to: Place = { tab: id, detail: null, query: "", returnTo: null, playing: false };
    // The open tab again leaves its list or its search: those are closed, not gone from.
    if (id === tab && !playing) history.up(to);
    else history.go(here(), to);
    if (detail || query) lib.clearFilters();
    setTab(id);
    setDetail(null);
    setReturnTo(null);
    setQueryText("");
    setPlaying(false);
    onListChange();
  }

  function setQuery(q: string) {
    setQueryText(q);
    if (detail) lib.setQuery(q);
    setPlaying(false);
  }

  // The open list went away under us (playlist deleted, library switched): back to its tab.
  const shown = detail ? libraryShows(detail, lib) : true;
  useEffect(() => {
    if (shown) return;
    setDetail(null);
    setReturnTo(null);
    setQueryText("");
    lib.clearFilters();
    onListChange();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [shown]);

  // The songs last seen on the open artist's page.
  const ofArtist = useRef<{ name: string; paths: Set<string> } | null>(null);
  const artist = detail?.kind === "artist" ? detail.name : "";
  useEffect(() => {
    const here = artist ? lib.allTracks.filter((t) => splitArtists(t.artist).includes(artist)) : [];
    if (here.length) {
      ofArtist.current = { name: artist, paths: new Set(here.map((t) => t.path)) };
      return;
    }
    const was = ofArtist.current;
    ofArtist.current = null;
    if (!artist || was?.name !== artist) return;
    const song = lib.allTracks.find((t) => was.paths.has(t.path));
    if (!song) return; // its songs are gone, not renamed
    const now: Detail = { kind: "artist", name: splitArtists(song.artist)[0] };
    showInLibrary(now);
    setDetail(now);
    onListChange();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [artist, lib.allTracks]);

  // Nothing to show on the Playing screen once the player is emptied.
  useEffect(() => {
    if (!hasTrack) {
      setPlaying(false);
      setSource(null);
    }
  }, [hasTrack]);

  const screen: Screen = playing ? "playing" : detail ? "detail" : query.trim() ? "search" : tab;

  return {
    tab,
    detail: shown ? detail : null,
    playing,
    setPlaying,
    query,
    setQuery,
    source,
    setSource,
    screen,
    openDetail,
    showInLibrary,
    back,
    goTo,
  };
}
