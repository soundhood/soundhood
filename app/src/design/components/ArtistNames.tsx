// The playing song's artists, in the player bar and on the Playing screen: the line as the tag has it, each name in
// it a link to that artist's songs (player.css). The names are text, not buttons: a long one ends in the line's
// ellipsis or wraps, which a button, one piece to the browser, cannot; a swipe down that starts on one still closes the
// phone's Playing screen; and Space on one stays play and pause. Enter opens it, as it does any link.
import { Fragment, type MouseEvent } from "react";

export interface ArtistLink {
  /** What stands before the name in the line (" feat. "). */
  before: string;
  name: string;
  /** `press`: the click; none for Enter. */
  onOpen: (press?: MouseEvent<HTMLElement>) => void;
}

/** Without `links` the line is plain text. */
export function ArtistNames({ artist, links = [] }: { artist: string; links?: readonly ArtistLink[] }) {
  if (!links.length) return artist;
  return links.map((a, i) => (
    <Fragment key={i}>
      {a.before}
      <span
        role="link"
        tabIndex={0}
        className="ArtistLink"
        aria-label={`Go to artist: ${a.name}`}
        // A click leaves the focus where it was.
        onMouseDown={(e) => e.preventDefault()}
        onClick={a.onOpen}
        onKeyDown={(e) => {
          if (e.key !== "Enter" || e.repeat) return;
          e.preventDefault();
          a.onOpen();
        }}
      >
        {a.name}
      </span>
    </Fragment>
  ));
}
