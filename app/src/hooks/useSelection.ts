// Track selection: a set of paths in the open list. A click or a tap chooses that song alone (the
// second press of a double one plays it: TrackList); Ctrl+click toggles, Shift+click takes the range
// from the last one chosen, Ctrl+A every listed song; "Select" mode ticks rows instead. The search
// results take no selection of several: there one song at a time is picked (pickedPath).
import { useEffect, useMemo, useRef, useState } from "react";
import type { MouseEvent as ReactMouseEvent } from "react";
import { topLayer } from "../design";
import type { Track } from "../lib/types";

export type Selection = ReturnType<typeof useSelection>;

export function useSelection({ filteredTracks }: { filteredTracks: Track[] }) {
  const [selectedPaths, setSelectedPaths] = useState<Set<string>>(() => new Set());
  // Where Shift+click starts its range: the song chosen last, in this list.
  const anchorRef = useRef<string>("");
  // The song picked in a list that takes no selection (the search results).
  const [pickedPath, setPickedPath] = useState<string>("");

  /** Nothing chosen any more, and no song for Shift+click to start from (another list, Select mode). */
  function clear() {
    anchorRef.current = "";
    setSelectedPaths(new Set());
  }

  /** This song alone (a click or a tap); chosen alone already, it stays so. */
  function selectOne(t: Track) {
    anchorRef.current = t.path;
    setSelectedPaths((prev) => (prev.size === 1 && prev.has(t.path) ? prev : new Set([t.path])));
  }

  function toggleRow(t: Track) {
    anchorRef.current = t.path;
    setSelectedPaths((prev) => {
      const n = new Set(prev);
      if (n.has(t.path)) n.delete(t.path); else n.add(t.path);
      return n;
    });
  }

  // Selected tracks in list order (only those currently listed count).
  const selectedTracks = useMemo(
    () => (selectedPaths.size ? filteredTracks.filter((t) => selectedPaths.has(t.path)) : []),
    [filteredTracks, selectedPaths]
  );
  const selectedTrack = selectedTracks.length === 1 ? selectedTracks[0] : null;

  function onRowClick(e: ReactMouseEvent, t: Track) {
    const paths = filteredTracks.map((x) => x.path);
    setSelectedPaths((prev) => {
      const next = new Set(prev);
      if (e.shiftKey && anchorRef.current) {
        const a = paths.indexOf(anchorRef.current);
        const b = paths.indexOf(t.path);
        if (a >= 0 && b >= 0) {
          if (!e.ctrlKey && !e.metaKey) next.clear();
          for (let i = Math.min(a, b); i <= Math.max(a, b); i++) next.add(paths[i]);
          return next;
        }
      }
      if (e.ctrlKey || e.metaKey) {
        if (next.has(t.path)) next.delete(t.path);
        else next.add(t.path);
      } else {
        next.clear();
        next.add(t.path);
      }
      anchorRef.current = t.path;
      return next;
    });
  }

  // Ctrl+A selects everything listed (unless typing in a field); Escape clears the selection.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const tag = (e.target as HTMLElement | null)?.tagName;
      if (tag === "INPUT" || tag === "TEXTAREA") return;
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "a") {
        // Not behind an open sheet, setup or menu: the list is not what the key is pressed in.
        if (topLayer()) return;
        e.preventDefault();
        setSelectedPaths(new Set(filteredTracks.map((t) => t.path)));
      } else if (e.key === "Escape") {
        setSelectedPaths(new Set());
      }
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [filteredTracks]);

  return { selectedPaths, setSelectedPaths, selectedTracks, selectedTrack, pickedPath, setPickedPath, clear, selectOne, toggleRow, onRowClick };
}
