// The lyrics on the Playing screen, following the player's clock. Each piece subscribes to the line
// being sung, not to the position: a tick re-renders it only when the line changes.
import { memo, useSyncExternalStore } from "react";
import { LyricsPane, currentLine, type LyricLine } from "../../design";
import { useApp } from "../../app/context";
import type { PlaybackClock } from "./playbackClock";
import type { SongLyrics } from "./useLyrics";

/** The clock ticks about four times a second: a line is taken a little early rather than late. */
const LEAD = 0.15;

function useCurrentLine(clock: PlaybackClock, lines: readonly LyricLine[]): number {
  return useSyncExternalStore(clock.subscribe, () => currentLine(lines, clock.get().position + LEAD));
}

/** The lyrics pane: the current line marked and kept in view, a tap on a line seeks there. */
export const PlayingLyrics = memo(function PlayingLyrics({ lyrics }: { lyrics: SongLyrics }) {
  const { player } = useApp();
  const current = useCurrentLine(player.clock, lyrics.lines);
  return <LyricsPane lines={lyrics.lines} current={current} generated={lyrics.generated} onSeek={(s) => player.seekTo(String(s))} />;
});

/** The current line and the next one that has words (timed lyrics only); a tap shows them all. */
export const LyricsPeek = memo(function LyricsPeek({ lyrics, onOpen }: { lyrics: SongLyrics; onOpen: () => void }) {
  const { player } = useApp();
  const current = useCurrentLine(player.clock, lyrics.lines);
  const now = lyrics.lines[current]?.text ?? "";
  const next = lyrics.lines.slice(current + 1).find((l) => l.text)?.text ?? "";
  return (
    <button type="button" className="LyricsPeek" aria-label={`Show the lyrics. ${now} ${next}`.trim()} onClick={onOpen}>
      <span>{now || " "}</span>
      <span>{next || " "}</span>
    </button>
  );
});
