// A song row's menu: Play, Play next, Add to queue, Add to playlist, Go to artist, Edit tags, Remove
// from the playlist being shown, Delete. Play comes first: a screen reader's double tap arrives as
// one click, which only chooses the row. It opens from the row's "more" button, the ContextMenu key or
// Shift+F10 on the row, and a right click (or a long press on touch). It acts on the row's song,
// or on the whole selection when the row is part of it. The existing actions and dialogs do the work.
// The full player's "more" (PlayerSurfaces) offers the same items for the playing song, less the
// ones that make no sense for it, and the equalizer (useSongMenuItems with `player`).
//
// It is the MenuButton's popover (the same .Popover, .Option and .Menu styles and keys: Up, Down,
// Home, End, Enter or Space, typed letters, Esc and Tab close; a held key runs one item), drawn in
// the shell's overlay layer against the button or the pointer like every popover (placePopover),
// because a row in a virtual list cannot hold a popover. Like every popover it is a layer
// (usePopoverLayer): nothing behind it hears the keys heard on the window, Esc closes it first, and
// a sheet that opens closes it. However it closes (a pick, Esc, Tab, the list scrolled, the window
// resized), save by a press elsewhere, the focus goes back by the one rule (usePopoverFocus): to its
// row when the keyboard opened it and the row is still there, else to where the layer under it
// starts (the screen's heading); its own scroll (a menu capped to a short window) never closes it.
import { useEffectEvent, useId, useLayoutEffect, useRef, useState, type KeyboardEvent } from "react";
import { createPortal } from "react-dom";
import { Icon, cx, type MenuItem } from "../../design";
import { clipBox } from "../../design/lib/dom";
import { useOverlayLayer } from "../../design/lib/overlayLayer";
import { placePopover } from "../../design/lib/placement";
import { isPrintable, useOutsidePress, usePopoverFocus, usePopoverLayer, useTypeahead } from "../../design/lib/usePopover";
import { useApp } from "../../app/context";
import { splitArtists } from "../../lib/tracks";
import type { Track } from "../../lib/types";
import { usePlaylistEdits } from "../playlists/usePlaylistEdits";
import { useQueueEdits } from "../queue/useQueueEdits";
import { songCount } from "./trackInfo";

/** Where the menu opens: under a button, or at the pointer. */
export type MenuAnchor = { rect: DOMRect } | { x: number; y: number };

export interface RowMenuState {
  track: Track;
  anchor: MenuAnchor;
  /** Where the focus goes back to when the menu closes. */
  from: HTMLElement | null;
}

/** Plays the songs the menu acts on, as its list does: one in the list's order, several by themselves. */
export type PlaySongs = (songs: readonly Track[]) => void;

/**
 * The actions for a song (or the selection it is part of). With `player` (the full player's menu)
 * they act on the playing song alone and leave out Play next and Add to queue, which make no sense
 * for the song already playing; Remove from a playlist never applies there (the Playing screen is
 * not a playlist's list). The equalizer is there alone: it changes what is heard, not a song. Play is
 * there when `onPlay` is.
 */
export function useSongMenuItems(track: Track, player = false, onPlay?: PlaySongs): MenuItem[] {
  const { lib, nav, sel, dialogs, edits, actions, equalizer } = useApp();
  const queue = useQueueEdits();
  const playlistEdits = usePlaylistEdits();
  const inList = !player && nav.screen === "detail";
  const chosen = inList && sel.selectedPaths.has(track.path) && sel.selectedTracks.length > 1 ? sel.selectedTracks : [track];
  const many = chosen.length > 1;
  const pl = nav.screen === "detail" && nav.detail?.kind === "playlist" ? lib.currentPlaylistFile : null;
  const inPl = pl ? chosen.filter((t) => lib.inPlaylist(pl, t)) : [];
  const artist = splitArtists(track.artist)[0];
  const atArtist = nav.screen === "detail" && nav.detail?.kind === "artist" && nav.detail.name === artist;

  const items: MenuItem[] = [];
  if (onPlay) items.push({ id: "play", label: many ? `Play ${songCount(chosen.length)}` : "Play", icon: "play", onSelect: () => onPlay(chosen) });
  if (!player) {
    items.push({ id: "next", label: many ? `Play ${songCount(chosen.length)} next` : "Play next", icon: "next", onSelect: () => queue.playNext(chosen) });
    items.push({ id: "queue", label: many ? `Add ${songCount(chosen.length)} to queue` : "Add to queue", icon: "queue", onSelect: () => queue.add(chosen) });
  }
  items.push({ id: "playlist", label: "Add to playlist", icon: "playlistAdd", onSelect: () => actions.addToPlaylist(chosen) });
  if (!many) {
    items.push({ id: "artist", label: "Go to artist", icon: "artists", disabled: atArtist, onSelect: () => nav.openDetail({ kind: "artist", name: artist }) });
    items.push({ id: "tags", label: "Edit tags", icon: "edit", onSelect: () => edits.openTagEditor(track) });
  }
  if (player) items.push({ id: "equalizer", label: "Equalizer", icon: "equalizer", onSelect: () => equalizer.setOpen(true) });
  if (pl && inPl.length > 0) {
    items.push({ id: "remove", label: `Remove from ${pl.name}`, icon: "playlistRemove", onSelect: () => void playlistEdits.remove(pl.name, inPl) });
  }
  items.push({
    id: "delete",
    label: many ? `Delete ${songCount(chosen.length)}` : "Delete song",
    icon: "trash",
    danger: true,
    onSelect: () => dialogs.setConfirmDelete(chosen),
  });
  return items;
}

export function RowMenu({ state, onPlay, onClose }: { state: RowMenuState; onPlay: PlaySongs; onClose: () => void }) {
  const items = useSongMenuItems(state.track, false, onPlay);
  const host = useOverlayLayer();
  if (!host) return null;
  return createPortal(<RowMenuPopover state={state} items={items} onClose={onClose} />, host);
}

function RowMenuPopover({ state, items, onClose }: { state: RowMenuState; items: readonly MenuItem[]; onClose: () => void }) {
  const id = useId();
  const root = useRef<HTMLDivElement>(null);
  const menu = useRef<HTMLDivElement>(null);
  const [active, setActive] = useState(0);
  const typeahead = useTypeahead(items.map((i) => i.label));
  const last = items.length - 1;

  // `refocus`: the focus goes back by the one rule (usePopoverFocus): to the row when the keyboard
  // opened the menu and it is still there, else where the layer under it starts.
  const focusBack = usePopoverFocus(true, () => state.from);
  const close = (refocus: boolean) => {
    onClose();
    if (refocus) focusBack();
  };
  const run = (i: number) => {
    const item = items[i];
    if (!item || item.disabled) return;
    close(true);
    item.onSelect();
  };

  usePopoverLayer(true, menu, () => state.from, close);
  useOutsidePress(true, [root], () => close(false));

  // Placed against the button (right-aligned) or at the pointer, inside the shell (placePopover:
  // on the side where it fits whole, capped only when neither side holds it; at the pointer it
  // slides over the pointer until it fits); then the menu takes the focus.
  useLayoutEffect(() => {
    const el = root.current;
    const shell = el?.closest(".Shell");
    const pop = menu.current;
    if (!el || !shell || !pop) return;
    const box = shell.getBoundingClientRect();
    const a = state.anchor;
    const at = placePopover({
      anchor: "rect" in a ? a.rect : { left: a.x, right: a.x, top: a.y, bottom: a.y },
      width: pop.offsetWidth,
      height: pop.offsetHeight,
      area: clipBox(pop),
      align: "rect" in a ? "end" : "start",
    });
    if (at.maxHeight !== null) pop.style.maxHeight = `${at.maxHeight}px`;
    el.style.left = `${at.left - box.left}px`;
    el.style.top = `${at.top - box.top}px`;
    pop.focus({ preventScroll: true });
  }, [state.anchor]);

  // The list scrolls or the window changes size: the menu would point at nothing, so it closes and
  // gives the focus back to its row. Its own scroll is not one of those.
  const away = useEffectEvent((e: Event) => {
    if (e.target instanceof Node && menu.current?.contains(e.target)) return;
    close(true);
  });
  useLayoutEffect(() => {
    const h = (e: Event) => away(e);
    window.addEventListener("resize", h);
    document.addEventListener("scroll", h, true);
    return () => {
      window.removeEventListener("resize", h);
      document.removeEventListener("scroll", h, true);
    };
  }, []);

  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    // The menu's keys are its own: nothing behind it (a list, a shortcut) sees them.
    e.stopPropagation();
    const k = e.key;
    if (k === "ArrowDown") setActive((n) => (n >= last ? 0 : n + 1));
    else if (k === "ArrowUp") setActive((n) => (n <= 0 ? last : n - 1));
    else if (k === "Home") setActive(0);
    else if (k === "End") setActive(last);
    else if (k === "Enter" || k === " ") run(active);
    // Esc: the layer closes the menu before any handler hears the key (usePopoverLayer).
    else if (k === "Tab") close(true);
    else if (isPrintable(e)) {
      const i = typeahead(k, active, e.timeStamp);
      if (i >= 0) setActive(i);
    } else return;
    e.preventDefault();
  };

  return (
    <div className="Menu RowMenu" ref={root} onClick={(e) => e.stopPropagation()}>
      <div
        ref={menu}
        id={`${id}-menu`}
        className="Popover"
        role="menu"
        aria-label={`More for ${state.track.title || state.track.name}`}
        tabIndex={-1}
        aria-activedescendant={`${id}-item-${active}`}
        onKeyDown={onKeyDown}
      >
        {items.map((item, i) => (
          <div
            key={item.id}
            id={`${id}-item-${i}`}
            role="menuitem"
            aria-disabled={item.disabled || undefined}
            className={cx("Option", i === active && "is-active", item.danger && "is-danger")}
            onMouseMove={() => active !== i && setActive(i)}
            onClick={() => run(i)}
          >
            {item.icon && <Icon name={item.icon} size={18} />}
            <span className="Option-label">{item.label}</span>
          </div>
        ))}
      </div>
    </div>
  );
}
