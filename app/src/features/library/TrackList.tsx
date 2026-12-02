// A list of songs (TrackRows in a VirtualList), scrolling with the main area. A click or a tap chooses
// a song, at once; the second press of a double click or a double tap on the same row plays it
// (doublePress.ts). With a mouse, Ctrl+click and Shift+click choose several; in Select mode a tap or
// click ticks the row (Shift+click ticks a range). Enter plays the selection, else the row that has
// the focus. While one song is chosen, the choice follows the focus (the arrows, a press on another
// row's menu), so a key never acts on a row other than the one highlighted. The search results take
// no selection of several (`selectable`): one song is picked there. Each row has a menu (RowMenu: the
// more button, the ContextMenu key, a right click), and with a mouse its song (or the selection it is
// part of) can be dragged onto a playlist in the sidebar (AppSidebar adds it there).
import { useCallback, useEffect, useEffectEvent, useRef, useState, type KeyboardEvent, type MouseEvent, type RefObject } from "react";
import { TrackRow, VirtualList, type VirtualRowProps } from "../../design";
import { createDoublePress, pressInfo } from "../../design/lib/doublePress";
import { lastInput } from "../../design/lib/lastInput";
import { useApp } from "../../app/context";
import { useCover } from "../../hooks/useCovers";
import { libraryView } from "../../hooks/useNavigation";
import { sortNote } from "../../lib/dates";
import type { Track } from "../../lib/types";
import { usePlayActions } from "../player/usePlayActions";
import { RowMenu, type RowMenuState } from "./RowMenu";
import { SONGS_MIME, dragImageText } from "./songDrag";
import { folderLabel, trackArtist, trackLength, trackTitle } from "./trackInfo";
import "./rowMenu.css";

export interface TrackListProps {
  tracks: readonly Track[];
  /** The list's name for assistive tech ("Songs in Late Night"). */
  label: string;
  /** The main area, which scrolls the list with the header above it. */
  scroller: RefObject<HTMLElement | null>;
  /** Several rows can be chosen (Ctrl+click, Shift+click, Select mode). */
  selectable?: boolean;
  /** Plays a song (a double click, a double tap, Enter, Play in its menu). */
  onPlay: (t: Track) => void;
}

/** Dragging rows onto the sidebar is for a mouse or a pen; on touch a long press opens the menu. */
const canDrag = () => typeof matchMedia === "function" && matchMedia("(pointer: fine)").matches;

/** A press that means more than "this row": Ctrl (or Cmd) and Shift choose several. */
const modified = (e: { ctrlKey: boolean; metaKey: boolean; shiftKey: boolean }) => e.ctrlKey || e.metaKey || e.shiftKey;

interface ItemProps {
  t: Track;
  row: VirtualRowProps;
  check: boolean;
  selected: boolean;
  /** The songs a drag of this row takes along. */
  dragged: readonly Track[];
  onPress: (e: { ctrlKey: boolean; metaKey: boolean; shiftKey: boolean }) => void;
  onClick: (e: MouseEvent, t: Track) => void;
  onMenu: (t: Track, state: Omit<RowMenuState, "track">) => void;
}

function TrackItem({ t, row, check, selected, dragged, onPress, onClick, onMenu }: ItemProps) {
  const { lib, player } = useApp();
  const cover = useCover(t.path);
  const playing = t.path === player.currentPath;
  return (
    <TrackRow
      {...row}
      data-path={t.path}
      title={trackTitle(t)}
      artist={trackArtist(t)}
      duration={trackLength(t)}
      folder={folderLabel(t.playlist)}
      note={sortNote(t, lib.sortMode)}
      cover={cover?.url}
      playing={playing}
      paused={playing && !player.isPlaying}
      selected={selected}
      check={check}
      onPointerDown={onPress}
      onClick={(e) => onClick(e, t)}
      onMore={(e) => {
        const el = e.currentTarget as HTMLElement;
        const button = el.matches("button") ? el : el.querySelector<HTMLElement>(".IconButton");
        onMenu(t, { anchor: { rect: (button ?? el).getBoundingClientRect() }, from: el.closest<HTMLElement>("[data-index]") });
      }}
      onContextMenu={(e) => {
        e.preventDefault();
        onMenu(t, { anchor: { x: e.clientX, y: e.clientY }, from: e.currentTarget });
      }}
      draggable={!check && canDrag()}
      onDragStart={(e) => {
        e.dataTransfer.setData(SONGS_MIME, JSON.stringify(dragged.map((s) => s.path)));
        e.dataTransfer.setData("text/plain", dragImageText(dragged));
        e.dataTransfer.effectAllowed = "copy";
      }}
    />
  );
}

export function TrackList({ tracks, label, scroller, selectable, onPlay }: TrackListProps) {
  const { sel, phone, nav, lib } = useApp();
  const play = usePlayActions();
  const selectMode = !!selectable && phone.mSelectMode;
  const [menu, setMenu] = useState<RowMenuState | null>(null);
  const closeMenu = useCallback(() => setMenu(null), []);
  const [presses] = useState(createDoublePress);
  // The pointer's last press on a row held Ctrl or Shift: its click decides what is chosen.
  const pressModified = useRef(false);

  const isSelected = (t: Track) => (selectable ? sel.selectedPaths.has(t.path) : sel.pickedPath === t.path);
  const choose = (t: Track) => (selectable ? sel.selectOne(t) : sel.setPickedPath(t.path));

  const playSongs = (songs: readonly Track[]) => {
    if (songs.length === 1) onPlay(songs[0]);
    // Several play by themselves, from the first.
    else play.playSelection(songs, nav.detail ?? libraryView(lib));
  };

  const onClick = (e: MouseEvent, t: Track) => {
    if (selectMode || (selectable && modified(e))) {
      presses.reset();
      if (selectMode && !e.shiftKey) sel.toggleRow(t);
      else sel.onRowClick(e, t);
      return;
    }
    choose(t);
    if (presses.press(t.path, pressInfo(e))) onPlay(t);
  };

  const onEnter = (e: KeyboardEvent, t: Track) => {
    if (selectMode && !e.shiftKey) sel.toggleRow(t);
    else if (selectable && (selectMode || modified(e))) sel.onRowClick(e as unknown as MouseEvent, t);
    // The selection, from its first song; one song chosen plays in the list's order, as any row does.
    else playSongs(selectable && sel.selectedTracks.length > 0 ? sel.selectedTracks : [t]);
  };

  /** The focus came to another row: one song chosen, the choice goes with it. */
  const onActiveChange = (i: number) => {
    const t = tracks[i];
    if (!t || selectMode || isSelected(t)) return;
    if (lastInput() === "pointer" && pressModified.current) return;
    if (selectable ? sel.selectedPaths.size === 1 : sel.pickedPath) choose(t);
  };

  // One song chosen, and it left the list (taken out, deleted, filtered away): nothing is chosen, so
  // it does not come back chosen later. Ticks of Select mode and a choice of several stay.
  const gone = selectable ? !selectMode && sel.selectedPaths.size === 1 && sel.selectedTracks.length === 0 : !!sel.pickedPath && !tracks.some(isSelected);
  const drop = useEffectEvent(() => (selectable ? sel.clear() : sel.setPickedPath("")));
  useEffect(() => {
    if (gone) drop();
  }, [gone]);
  // Another screen: the song picked in the search results stays there.
  const { setPickedPath } = sel;
  useEffect(() => () => setPickedPath(""), [setPickedPath]);

  return (
    <>
      <VirtualList
        items={tracks}
        getKey={(t) => t.path}
        label={label}
        multiselectable={selectable}
        scroller={scroller}
        onActiveChange={onActiveChange}
        onKeyDown={(e, i) => {
          if (e.key !== "Enter" || !tracks[i]) return;
          e.preventDefault();
          onEnter(e, tracks[i]);
        }}
        renderRow={(t, _i, row) => (
          <TrackItem
            t={t}
            row={row}
            check={selectMode}
            selected={isSelected(t)}
            // The selection travels when the dragged row is part of it.
            dragged={selectable && isSelected(t) && sel.selectedTracks.length > 1 ? sel.selectedTracks : [t]}
            onPress={(e) => (pressModified.current = modified(e))}
            onClick={onClick}
            onMenu={(track, s) => setMenu({ track, ...s })}
          />
        )}
      />
      {menu && <RowMenu state={menu} onPlay={playSongs} onClose={closeMenu} />}
    </>
  );
}
