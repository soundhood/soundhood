// The Lyrics button, in the full player and in the player bar: a toggle for a song with lyrics. For a song
// without any it is greyed: aria-disabled, not disabled, so it can still be focused and pressed (a press says why),
// and its description says so. While its lyrics are looked up it says that instead and its icon pulses
// (player.css). Greyed or not it is one button, so a focus on it stays when the next song's lyrics come or go.
import { useId, type MouseEvent } from "react";
import { cx } from "../lib/cx";
import { IconButton } from "./IconButton";

export interface LyricsButtonProps {
  /** The song has lyrics. */
  has: boolean;
  /** They are on screen; for a song that has some. */
  shown?: boolean;
  /** They are being looked up; for a song without any. */
  looking?: boolean;
  size?: 20 | 24;
  onClick: (e: MouseEvent<HTMLButtonElement>) => void;
  className?: string;
}

export function LyricsButton({ has, shown, looking, size, onClick, className }: LyricsButtonProps) {
  const noneId = useId();
  const none = looking ? "Looking up lyrics for this song" : "No lyrics for this song";
  return (
    <>
      <IconButton
        icon="lyrics"
        label="Lyrics"
        size={size}
        className={cx("LyricsButton", !has && "is-none", className)}
        pressed={has ? !!shown : undefined}
        title={has ? undefined : none}
        aria-disabled={has ? undefined : "true"}
        aria-describedby={has ? undefined : noneId}
        aria-busy={!has && looking ? "true" : undefined}
        // A click leaves the focus where it was, as on a lyrics line: Space stays play and pause.
        onMouseDown={(e) => e.preventDefault()}
        onClick={onClick}
      />
      {!has && (
        <span id={noneId} className="visually-hidden">
          {none}
        </span>
      )}
    </>
  );
}
