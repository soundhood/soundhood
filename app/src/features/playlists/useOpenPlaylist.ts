// Opening a playlist from the sidebar, its card or the search results. A click, a tap or Enter opens
// it. With a mouse a double click opens it and plays it from its first song: the first click has
// opened it already, so the second press, which would land on the opened list, is taken for that
// alone (secondPress.ts). On touch a double tap does no more than a tap.
import type { MouseEvent } from "react";
import { focusMainArea } from "../../design/lib/dom";
import { onSecondPress } from "../../design/lib/secondPress";
import { useApp } from "../../app/context";
import { usePlayActions } from "../player/usePlayActions";

export function useOpenPlaylist() {
  const { nav } = useApp();
  const play = usePlayActions();

  /** Opens the playlist `name`; `e` is the click that did it, none for a key. */
  return (name: string, e?: MouseEvent) => {
    nav.openDetail({ kind: "playlist", name });
    if (!e) return;
    onSecondPress(e.nativeEvent, () => {
      play.playPlaylist(name);
      // The playlist was open already (its sidebar item pressed): no change of screen took the focus
      // off the item, where Space would open it again instead of pausing.
      focusMainArea();
    });
  };
}
