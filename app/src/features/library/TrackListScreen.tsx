// A list of songs opened from a tab: a playlist, an artist, a folder, or every song. The header
// (Back on narrower shells, the title, the count and length), Play, Shuffle and Select, the Genre list
// (GenreFilter) and the sort order; then the songs. In Select mode, and while two or more songs are chosen, the selection bar replaces
// the header on narrower shells and sits above the list on the desktop. One song chosen shows no bar:
// it would move the list under the second press of a double click or tap. The search field (here on
// the phone, in the sidebar on the desktop) and the Genre list filter this list while it is open.
import { useEffect, useState, type RefObject } from "react";
import {
  Badge,
  Button,
  Dropdown,
  EmptyState,
  IconButton,
  MenuButton,
  ScreenHeader,
  SearchField,
  SelectModeBar,
  cx,
  type SelectAction,
} from "../../design";
import { useApp } from "../../app/context";
import { onSecondPress } from "../../design/lib/secondPress";
import { useBackStep } from "../../hooks/useBack";
import type { Detail } from "../../hooks/useNavigation";
import type { SortMode } from "../../lib/tracks";
import { artistLabel } from "../artists/ArtistsScreen";
import { usePlayActions } from "../player/usePlayActions";
import { usePlaylistEdits } from "../playlists/usePlaylistEdits";
import { useQueueEdits } from "../queue/useQueueEdits";
import { GenreFilter, useClearGenres } from "./GenreFilter";
import { TrackList } from "./TrackList";
import { SORT_OPTIONS, folderLabel, songCount, songsMeta } from "./trackInfo";

export function detailTitle(d: Detail): string {
  if (d.kind === "artist") return artistLabel(d.name);
  return d.kind === "folder" || d.kind === "all" ? folderLabel(d.kind === "all" ? "(all)" : d.name) : d.name;
}

function SelectionBar({ detail }: { detail: Detail }) {
  const { lib, sel, phone, dialogs, edits, actions } = useApp();
  const playlistEdits = usePlaylistEdits();
  const queue = useQueueEdits();
  const chosen = sel.selectedTracks;
  const pl = detail.kind === "playlist" ? lib.currentPlaylistFile : null;
  const exit = () => {
    sel.clear();
    phone.setMSelectMode(false);
  };
  useBackStep(true, exit);

  // Most used first: a button each on the desktop.
  const main: SelectAction[] = [
    { id: "add", label: "Add to playlist", icon: "playlistAdd", onClick: () => actions.addToPlaylist(chosen) },
    { id: "tags", label: "Edit tags", icon: "edit", disabled: chosen.length !== 1, onClick: () => chosen[0] && edits.openTagEditor(chosen[0]) },
  ];
  // A playlist's list always offers Remove from it (disabled until some chosen song is in it), so
  // the button is there before the first song is chosen and stays while more are.
  if (detail.kind === "playlist") {
    const name = pl?.name ?? detail.name;
    const inIt = pl ? chosen.filter((t) => lib.inPlaylist(pl, t)) : [];
    main.push({
      id: "remove",
      label: `Remove from ${name}`,
      icon: "playlistRemove",
      disabled: inIt.length === 0,
      onClick: () => void playlistEdits.remove(name, chosen),
    });
  }

  const more: SelectAction[] = [];
  // Moving files belongs to the storage view, as before: a folder or every song.
  const storage = detail.kind === "folder" || detail.kind === "all";
  if (storage) more.push({ id: "move", label: "Move to folder", icon: "folders", onClick: () => actions.moveToFolder(chosen) });
  if (detail.kind === "artist") more.push({ id: "next", label: "Play next", icon: "next", onClick: () => queue.playNext(chosen) });
  more.push({
    id: "delete",
    label: chosen.length === 0 ? "Delete" : chosen.length === 1 ? "Delete song" : `Delete ${songCount(chosen.length)}`,
    icon: "trash",
    danger: true,
    onClick: () => dialogs.setConfirmDelete(chosen),
  });

  // Below the desktop width two keep a button, picked by the kind of list, never by the selection:
  // Add to playlist, and what this list is for (Remove from the playlist, Move to folder for the
  // storage views, Play next for an artist). Edit tags (one song only) is in More there.
  const narrow = ["add", detail.kind === "playlist" ? "remove" : storage ? "move" : "next"];

  return (
    <SelectModeBar
      count={chosen.length}
      total={lib.filteredTracks.length}
      onSelectAll={() => sel.setSelectedPaths(new Set(lib.filteredTracks.map((t) => t.path)))}
      onSelectNone={() => sel.setSelectedPaths(new Set())}
      onExit={exit}
      actions={main}
      more={more}
      narrow={narrow}
    />
  );
}

/** How long the bar stays after a plain press left one song chosen of several: longer than a double click. */
const BAR_STAYS_MS = 1000;

/**
 * True while `on`, and for BAR_STAYS_MS after it ended with `one` song left: the press on that song
 * may be the first of a double one, and the list must not move under the second.
 */
function useStays(on: boolean, one: boolean): boolean {
  const [staying, setStaying] = useState(on);
  const keep = on || (one && staying);
  // Adjusted while rendering, so no frame shows the bar gone and back.
  if (staying !== keep) setStaying(keep);
  useEffect(() => {
    if (on || !keep) return;
    const t = setTimeout(() => setStaying(false), BAR_STAYS_MS);
    return () => clearTimeout(t);
  }, [on, keep]);
  return keep;
}

export function TrackListScreen({ detail, scroller }: { detail: Detail; scroller: RefObject<HTMLElement | null> }) {
  const { lib, nav, sel, phone, dialogs, actions } = useApp();
  const play = usePlayActions();
  const clearGenres = useClearGenres();
  const tracks = lib.filteredTracks;
  const title = detailTitle(detail);
  const filtering = !!nav.query.trim();
  const chosen = sel.selectedTracks.length;
  const selecting = useStays(phone.mSelectMode || chosen > 1, chosen === 1);

  const meta = filtering ? `${tracks.length} found` : songsMeta(tracks);
  const empty =
    tracks.length > 0 ? null : lib.foundTracks.length > 0 ? (
      <EmptyState
        icon="filter"
        title="Nothing matches"
        text={
          filtering
            ? `No song in ${title} matches "${nav.query.trim()}" in the chosen genres.`
            : lib.chosenGenres.length === 1
              ? `No song in ${title} has the genre ${lib.chosenGenres[0]}.`
              : `No song in ${title} is in the chosen genres.`
        }
        action={{ label: "Clear genres", onClick: clearGenres }}
      />
    ) : filtering ? (
      <EmptyState icon="search" title="Nothing matches" text={`No song in ${title} matches "${nav.query.trim()}".`} />
    ) : detail.kind === "playlist" ? (
      <EmptyState icon="playlists" title="This playlist is empty" text="Pick songs in any list with Select, then Add to playlist." />
    ) : (
      <EmptyState icon="music" title="No songs here" text="Rescan the library in Settings if songs are missing." />
    );

  return (
    <div className={cx("Screen", "TrackScreen", selecting && "is-selecting")}>
      <div className="Screen-head">
        <div className="Screen-back is-narrow-only">
          <IconButton
            icon="back"
            label="Back"
            strong
            onClick={(e) => {
              nav.back();
              // The page before may have its own Back, or Playing's Close, in the same place.
              onSecondPress(e.nativeEvent);
            }}
          />
        </div>
        <ScreenHeader
          title={title}
          meta={
            <>
              {meta}
              {lib.fixtureOn && <Badge outline className="TestBadge">Test library</Badge>}
            </>
          }
          actions={
            <>
              {detail.kind === "playlist" && (
                <MenuButton
                  label={`More for ${title}`}
                  items={[
                    { id: "cover", label: "Change cover", icon: "edit", onSelect: () => dialogs.setCoverOf(detail.name) },
                    { id: "delete", label: "Delete playlist", icon: "trash", danger: true, onSelect: () => dialogs.setConfirmDeletePlaylist(detail.name) },
                  ]}
                />
              )}
              <IconButton icon="settings" label="Settings" className="App-phoneOnly" onClick={actions.openSettings} />
            </>
          }
          search={<SearchField value={nav.query} onChange={nav.setQuery} placeholder={`Search in ${title}`} />}
        />
        <div className="Screen-tools">
          <div className="Screen-acts">
            <Button icon="play" disabled={!tracks.length} onClick={() => play.playList(tracks, detail, false)}>
              Play
            </Button>
            <Button icon="shuffle" disabled={!tracks.length} onClick={() => play.playList(tracks, detail, true)}>
              Shuffle
            </Button>
            <Button
              variant="text"
              icon="select"
              disabled={!tracks.length}
              onClick={() => {
                sel.clear();
                phone.setMSelectMode(true);
              }}
            >
              Select
            </Button>
          </div>
          <div className="Screen-shows">
            <GenreFilter />
            <Dropdown<SortMode> className="SortOrder" label="Sort" options={SORT_OPTIONS} value={lib.sortMode} onChange={(m) => void lib.chooseSort(m)} />
          </div>
        </div>
      </div>
      {selecting && <SelectionBar detail={detail} />}
      {empty ?? (
        <TrackList
          tracks={tracks}
          label={`Songs in ${title}`}
          scroller={scroller}
          selectable
          onPlay={(t) => play.playTrack(t, detail)}
        />
      )}
    </div>
  );
}
