// LyricsPane: plain or timed lyrics. Timed lines are buttons: the current one in --fg-0, the rest
// --fg-1, all at h3 (larger in the full player's column); the pane scrolls to keep the current line
// a third from the top, and tapping a line seeks there. It does not fight the user: after they scroll
// (wheel, finger, scrollbar, keys) it follows again a few seconds later, or at once when they tap a
// line. One line is in the tab order (the current one, else the first); Up, Down, Home and End move
// between the lines. A click leaves the focus where it was, so Space stays play and pause. A lilac
// outline badge "Generated" when no person wrote the lyrics. An empty state when there are none.
// Lines of one time (a line and its translation) are current together, the first one placed. Each line
// runs in its own language's direction. A break in the singing (lib/lyricBreaks.ts) is a row of notes, read as
// "Music": current, it is marked and placed like a line, and a press seeks to where the break starts.
import { useEffect, useEffectEvent, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { cx } from "../lib/cx";
import { reducedMotion } from "../lib/dom";
import { currentRow, lyricRows, sameRowTime } from "../lib/lyricBreaks";
import { Badge } from "./Badge";
import { Icon } from "./Icon";
import { EmptyState } from "./States";

export interface LyricLine {
  /** Seconds from the start; leave out for plain lyrics. */
  time?: number;
  text: string;
}

export interface LyricsPaneProps {
  lines: readonly LyricLine[] | null;
  /** The playing position in seconds (timed lyrics). */
  position?: number;
  /** The song's length in seconds (timed lyrics), for a break after the last line; 0 while not known. */
  duration?: number;
  /**
   * The row playing now (-1: none yet), from a caller that follows the position itself: an index into
   * `lyricRows(lines, duration)`, which has a row of its own for each break.
   */
  current?: number;
  onSeek?: (seconds: number) => void;
  generated?: boolean;
  className?: string;
}

/** How long the pane leaves the lines alone after the user scrolled them. */
export const LYRICS_HOLD_MS = 4000;

/** True when every line has a time (and there is one). */
export function isTimed(lines: readonly LyricLine[] | null): boolean {
  return !!lines && lines.length > 0 && lines.every((l) => l.time !== undefined);
}

/** Keys that scroll a box the browser scrolls itself. */
const SCROLL_KEYS = ["ArrowUp", "ArrowDown", "PageUp", "PageDown", "Home", "End", "Tab"];

export function LyricsPane({ lines, position = 0, duration = 0, current: given, onSeek, generated, className }: LyricsPaneProps) {
  const pane = useRef<HTMLDivElement>(null);
  const placed = useRef(false);
  // The timer that ends the user's own scrolling; 0 while the pane follows.
  const held = useRef(0);
  // Counts the times the pane took to following again.
  const [resumed, setResumed] = useState(0);
  const timed = isTimed(lines);
  const rows = useMemo(() => (timed && lines ? lyricRows(lines, duration) : []), [timed, lines, duration]);
  const current = !timed ? -1 : (given ?? currentRow(rows, position));

  const place = useEffectEvent((glide: boolean) => {
    const p = pane.current;
    if (!p || held.current) return;
    const behavior = glide && !reducedMotion() ? "smooth" : "auto";
    // Before the first line (the song started again): the top.
    if (timed && current < 0) p.scrollTo({ top: 0, behavior });
    const line = p.querySelector<HTMLElement>(`[data-line="${current}"]`);
    if (!line) return;
    const top = line.offsetTop - p.clientHeight / 3;
    p.scrollTo({ top: Math.max(0, top), behavior });
  });

  // The first placement jumps; later lines glide (unless motion is reduced).
  useLayoutEffect(() => {
    place(placed.current);
    placed.current = current >= 0;
  }, [current, rows, resumed]);

  // Shown again, or another size (a resized window): the line jumps back to its place.
  useEffect(() => {
    const p = pane.current;
    if (!p || typeof ResizeObserver !== "function") return;
    const watch = new ResizeObserver(() => place(false));
    watch.observe(p);
    return () => watch.disconnect();
  }, [lines]);

  const follow = () => {
    clearTimeout(held.current);
    held.current = 0;
    setResumed((n) => n + 1);
  };
  const hold = () => {
    clearTimeout(held.current);
    held.current = window.setTimeout(follow, LYRICS_HOLD_MS);
  };
  useEffect(() => () => clearTimeout(held.current), []);

  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    if (SCROLL_KEYS.includes(e.key)) hold();
    if (!timed) return;
    const all = [...e.currentTarget.querySelectorAll<HTMLElement>("[data-line]")];
    const at = all.indexOf(e.target as HTMLElement);
    if (at < 0) return;
    const to = { ArrowUp: at - 1, ArrowDown: at + 1, Home: 0, End: all.length - 1 }[e.key];
    if (to === undefined) return;
    e.preventDefault();
    all[Math.min(all.length - 1, Math.max(0, to))]?.focus();
  };

  if (!lines || lines.length === 0) {
    return (
      <div className={cx("LyricsPane", "is-empty", className)}>
        <EmptyState icon="lyrics" title="No lyrics for this song" text="Lyrics show here when the song has them." />
      </div>
    );
  }

  const stop = Math.max(0, current);
  const isCurrent = (i: number) => i === current || sameRowTime(rows, i, current);
  return (
    <div className={cx("LyricsPane", timed && "is-timed", className)}>
      {generated && (
        <div className="LyricsPane-head">
          <Badge outline>Generated</Badge>
        </div>
      )}
      <div
        className="LyricsPane-lines"
        ref={pane}
        role="group"
        aria-label="Lyrics"
        tabIndex={timed ? undefined : 0}
        onWheel={hold}
        onTouchMove={hold}
        // The scrollbar: a press on the box itself, not on a line.
        onPointerDown={(e) => {
          if (e.pointerType === "mouse" && e.target === e.currentTarget) hold();
        }}
        onKeyDown={onKeyDown}
      >
        {timed
          ? rows.map((row, i) => {
              const line = row.line === undefined ? undefined : lines[row.line];
              const text = line?.text ?? "";
              return (
                <button
                  key={i}
                  type="button"
                  data-line={i}
                  dir={row.mark ? undefined : "auto"}
                  className={cx("LyricsLine", isCurrent(i) && "is-current", row.mark ? "is-mark" : !text && "is-break")}
                  aria-label={row.mark ? "Music" : undefined}
                  aria-current={isCurrent(i) || undefined}
                  tabIndex={i === stop ? 0 : -1}
                  onMouseDown={(e) => e.preventDefault()}
                  onClick={() => {
                    follow();
                    onSeek?.(row.at ?? line?.time ?? 0);
                  }}
                >
                  {row.mark ? <Icon name="music" size={24} /> : text || "\u00a0"}
                </button>
              );
            })
          : lines.map((l, i) => (
              <p key={i} dir="auto" className={cx("LyricsLine", !l.text && "is-break")}>
                {l.text || "\u00a0"}
              </p>
            ))}
      </div>
    </div>
  );
}
