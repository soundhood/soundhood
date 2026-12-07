// The lyrics on the Playing screen, following the player's clock. Each piece subscribes to the row being sung, not
// to the position: a tick re-renders it only when the row changes. A break in the singing is a row of its own, a
// row of notes (lyricBreaks.ts); the song's length, which places a break after the last line, comes with them.
import { memo, useMemo, useSyncExternalStore } from "react";
import { Icon, LyricsPane, currentRow, lyricRows, sameRowTime, type LyricLine, type LyricRow } from "../../design";
import { useApp } from "../../app/context";
import type { PlaybackClock } from "./playbackClock";
import type { SongLyrics } from "./useLyrics";

/** The clock ticks about four times a second: a line is taken a little early rather than late. */
const LEAD = 0.15;

/** The song's length in seconds, 0 while not known; re-renders only when it changes. */
function useDuration(clock: PlaybackClock): number {
  return useSyncExternalStore(clock.subscribe, () => clock.get().duration);
}

/** The rows of timed lyrics (none for plain ones), and the one being sung. */
function useRows(clock: PlaybackClock, lines: readonly LyricLine[], timed: boolean, duration: number) {
  const rows = useMemo(() => (timed ? lyricRows(lines, duration) : []), [lines, timed, duration]);
  const current = useSyncExternalStore(clock.subscribe, () => currentRow(rows, clock.get().position + LEAD));
  return { rows, current };
}

/** The lyrics pane: the current line (or break) marked and kept in view, a tap on a line seeks there. */
export const PlayingLyrics = memo(function PlayingLyrics({ lyrics }: { lyrics: SongLyrics }) {
  const { player } = useApp();
  const duration = useDuration(player.clock);
  const { current } = useRows(player.clock, lyrics.lines, lyrics.timed, duration);
  return (
    <LyricsPane
      lines={lyrics.lines}
      duration={duration}
      current={current}
      generated={lyrics.generated}
      onSeek={(s) => player.seekTo(String(s))}
    />
  );
});

/**
 * The current line and the next one that has words (timed lyrics only); a tap shows them all. Of lines of one time
 * (a line and its translation) it shows the first. In a break the first is the row of notes, read as "Music".
 * They go as the lyrics open, so a click leaves the focus where it was (as the Lyrics button's does: Space stays play
 * and pause); a focus the keyboard put on them FullPlayer hands to the Lyrics button.
 */
export const LyricsPeek = memo(function LyricsPeek({ lyrics, onOpen }: { lyrics: SongLyrics; onOpen: () => void }) {
  const { player } = useApp();
  const duration = useDuration(player.clock);
  const { rows, current } = useRows(player.clock, lyrics.lines, true, duration);
  const words = (r: LyricRow) => (!r.mark && r.line !== undefined ? lyrics.lines[r.line].text : "");
  const together = (i: number) => i === current || sameRowTime(rows, i, current);
  const mark = !!rows[current]?.mark;
  const now = mark ? "" : words(rows.find((r, i) => words(r) && together(i)) ?? { mark: true });
  const next = words(rows.find((r, i) => i > current && words(r) && !together(i)) ?? { mark: true });
  return (
    <button
      type="button"
      className="LyricsPeek"
      aria-label={`Show the lyrics. ${mark ? "Music." : now} ${next}`.trim()}
      onMouseDown={(e) => e.preventDefault()}
      onClick={onOpen}
    >
      <span dir={mark ? undefined : "auto"}>{mark ? <Icon name="music" size={20} /> : now || " "}</span>
      <span dir="auto">{next || " "}</span>
    </button>
  );
});
