// FullPlayer. On the phone it fills the main area above the tabs (the mini player goes): a top row
// with Close and where the music plays from; the artwork, as large as the width and the height left
// allow (--r-xl); the title (h2, two lines at most) and the artist; the position slider with times;
// the transport; a bottom row of queue, lyrics, equalizer, add to playlist and more. The background runs from
// the artwork tint into --bg-0. Swipe down (touch) or Esc closes it.
// In a tablet or desktop shell (720 px and wider) the same component is the main area's screen, the
// transport in the player bar: the artwork beside where it plays from, the title, the artist, facts
// (length, format...) and the action row, in the middle of the area and growing with it. An area
// higher than wide stacks them.
// Lyrics (`lyrics`, a LyricsPane): where there is room they are a column that fills the height;
// elsewhere, and on the phone, the Lyrics button swaps the artwork for them (`lyricsOpen`).
// `lines` (timed lyrics): the current line and the next, above the title: under the phone's artwork where
// it is high enough, on wider shells at the top of the text wherever the lyrics have no column and are
// not open (a column or the open lyrics would say the same twice). A press on them opens the lyrics and they go:
// a click leaves the focus where it was, and a focus the keyboard put on them goes to the Lyrics button, which is
// still there and closes them again.
// A song without lyrics (`onNoLyrics`) shows the Lyrics button greyed on every size, the column's too:
// aria-disabled, not disabled, so it can still be focused and pressed, and its description says why. While its lyrics
// are being looked up (`lyricsLooking`) it says so and pulses. Greyed or not it is one button, so a focus on it stays
// when the next song's lyrics come or go.
// The layout switch is CSS only (fullplayer.css: container queries on the shell and the player).
// When it closes with the focus in it (or on the button a pointer pressed), the focus goes by the one
// rule (useFocusReturn): back to what opened it when the keyboard opened and closed it; opened or
// closed with a pointer, it is a navigation like any other and gives the focus to the screen's
// heading, so the button pressed never takes Space and opens it again. Opened, the focus goes to the
// title shown (h2 or h1, tabindex -1: focusMainArea), never to a control, so Space stays play and
// pause.
import { useCallback, useEffect, useEffectEvent, useLayoutEffect, useRef, type ReactNode } from "react";
import { cssVars, cx } from "../lib/cx";
import { focusIfAble, focusMainArea } from "../lib/dom";
import { formatTime } from "../lib/time";
import { useFocusReturn } from "../lib/useFocusReturn";
import { useSwipe } from "../lib/useSwipe";
import { ArtistNames, type ArtistLink } from "./ArtistNames";
import { EqualizerButton } from "./EqualizerButton";
import { Icon } from "./Icon";
import { IconButton } from "./IconButton";
import { LyricsButton } from "./LyricsButton";
import { Slider, SliderRow } from "./Slider";
import { Transport, type RepeatMode } from "./Transport";

export interface FullPlayerProps {
  title: string;
  artist: string;
  /** The names in `artist` as links; without them it is plain text. */
  artistLinks?: readonly ArtistLink[];
  cover?: string | null;
  /** Where the music plays from: kind ("playlist", "artist", "folder") and its name. */
  source: { kind: string; name: string };
  /** Facts for the wide layout ("2:52", "AAC 256 kbps", "4 of 12"). */
  facts?: readonly string[];
  playing: boolean;
  shuffle: boolean;
  repeat: RepeatMode;
  /** Seconds. */
  position: number;
  duration: number;
  onSeek?: (seconds: number) => void;
  onSeekCommit?: (seconds: number) => void;
  onPlayPause?: () => void;
  onPrev?: () => void;
  onNext?: () => void;
  onShuffle?: () => void;
  onRepeat?: () => void;
  onClose?: () => void;
  onQueue?: () => void;
  /** The song's lyrics (a LyricsPane); leave out when it has none. */
  lyrics?: ReactNode;
  /** The lyrics show in the artwork's place (where they have no column of their own). */
  lyricsOpen?: boolean;
  /** The current lyrics line and the next, above the title (timed lyrics). */
  lines?: ReactNode;
  /** The lyrics came on screen or went, in a column or in the artwork's place. */
  onLyricsShown?: (shown: boolean) => void;
  /** Shows or hides the lyrics; the button is there only with this and `lyrics`. */
  onLyrics?: () => void;
  /** A song without lyrics: the Lyrics button is there, greyed, and a press says why (this). */
  onNoLyrics?: () => void;
  /** The song's lyrics are being looked up: the greyed button says so (aria-busy) and pulses. */
  lyricsLooking?: boolean;
  onAddToPlaylist?: () => void;
  /** Opens the equalizer; the button is there on the phone only (wider shells have the player bar's). */
  onEqualizer?: () => void;
  equalizerOn?: boolean;
  /** The "more" control, usually a MenuButton. */
  more?: ReactNode;
  className?: string;
}

export function FullPlayer(p: FullPlayerProps) {
  const swipe = useSwipe({ axis: "down", onSwipe: () => p.onClose?.(), enabled: !!p.onClose });
  const root = useRef<HTMLDivElement>(null);
  useFocusReturn(root);

  const onKey = useEffectEvent((e: KeyboardEvent) => {
    if (e.key === "Escape" && !e.defaultPrevented && p.onClose) p.onClose();
  });
  useEffect(() => {
    const h = (e: KeyboardEvent) => onKey(e);
    window.addEventListener("keydown", h);
    return () => window.removeEventListener("keydown", h);
  }, []);

  const hasLyrics = p.lyrics != null;
  const valueText = (s: number) => `${formatTime(s)} of ${formatTime(p.duration)}`;
  const onLyricsButton = hasLyrics ? p.onLyrics : p.onNoLyrics;

  // Where the lyrics show is up to the styles (a column, the artwork's place, or not at all), so their box is watched.
  const { onLyricsShown } = p;
  const lyricsBox = useCallback(
    (el: HTMLDivElement | null) => {
      if (!el || !onLyricsShown || typeof ResizeObserver !== "function") return;
      const watch = new ResizeObserver(() => onLyricsShown(el.getClientRects().length > 0));
      watch.observe(el);
      return () => {
        watch.disconnect();
        onLyricsShown(false);
      };
    },
    [onLyricsShown],
  );

  // The two lines open the lyrics, and go as they open (display: none). A focus the keyboard put on them would fall
  // to the page, and Tab would start again from its top: it goes to the Lyrics button, which closes them again.
  const opened = hasLyrics && !!p.lyricsOpen;
  useLayoutEffect(() => {
    const el = root.current;
    const at = document.activeElement;
    if (!opened || !el || !(at instanceof HTMLElement) || !el.contains(at) || !at.closest(".FullPlayer-lines, .FullPlayer-peek")) return;
    if (!focusIfAble(el.querySelector<HTMLElement>(".FullPlayer-lyricsButton"))) focusMainArea();
  }, [opened]);

  return (
    <div
      ref={root}
      className={cx("FullPlayer", hasLyrics && "has-lyrics", hasLyrics && p.lyricsOpen && "is-lyrics-open", p.className)}
      role="region"
      aria-label="Now playing"
      data-dragging={swipe.dragging || undefined}
      style={cssVars({ "--drag-y": `${swipe.offset}px` })}
      {...swipe.handlers}
    >
      <div className="FullPlayer-inner">
        <div className="FullPlayer-top">
          <IconButton icon="chevronDown" label="Close the player" strong onClick={p.onClose} />
          <div className="FullPlayer-source">
            <span className="t-overline">Playing from {p.source.kind}</span>
            <strong>{p.source.name}</strong>
          </div>
          <span />
        </div>
        <div className="FullPlayer-stage">
          {p.cover ? (
            <img className="FullPlayer-art" src={p.cover} alt={`Artwork of ${p.title}`} draggable={false} />
          ) : (
            <span className="FullPlayer-art is-empty" aria-hidden="true">
              <Icon name="music" size={48} />
            </span>
          )}
        </div>
        {p.lines && <div className="FullPlayer-lines">{p.lines}</div>}
        <div className="FullPlayer-meta">
          <h2 className="FullPlayer-title" aria-live="polite" tabIndex={-1}>
            {p.title}
          </h2>
          <div className="FullPlayer-artist">
            <ArtistNames artist={p.artist} links={p.artistLinks} />
          </div>
        </div>
        <div className="FullPlayer-desk">
          {p.lines && <div className="FullPlayer-peek">{p.lines}</div>}
          <div>
            {/* The same words as the phone's top row: the kind of list as the overline, its name as named. */}
            <div className="FullPlayer-source">
              <span className="t-overline">Playing from {p.source.kind}</span>
              <strong>{p.source.name}</strong>
            </div>
            <h1 aria-live="polite" tabIndex={-1}>
              {p.title}
            </h1>
            <div className="FullPlayer-artist">
              <ArtistNames artist={p.artist} links={p.artistLinks} />
            </div>
          </div>
          {p.facts && p.facts.length > 0 && (
            <div className="FullPlayer-facts">
              {p.facts.map((f) => (
                <span key={f}>{f}</span>
              ))}
            </div>
          )}
        </div>
        <SliderRow stacked start={formatTime(p.position)} end={formatTime(p.duration)}>
          <Slider
            label="Position"
            value={p.position}
            max={Math.max(p.duration, 0.001)}
            keyStep={5}
            valueText={valueText}
            onChange={p.onSeek}
            onCommit={p.onSeekCommit}
          />
        </SliderRow>
        <Transport
          large
          playing={p.playing}
          shuffle={p.shuffle}
          repeat={p.repeat}
          onPlayPause={p.onPlayPause}
          onPrev={p.onPrev}
          onNext={p.onNext}
          onShuffle={p.onShuffle}
          onRepeat={p.onRepeat}
        />
        <div className="FullPlayer-actions">
          {p.onQueue && <IconButton icon="queue" label="Queue" onClick={p.onQueue} />}
          {onLyricsButton && (
            // One button, greyed or not, in one place: a focus on it stays when the song's lyrics come or go.
            <LyricsButton has={hasLyrics} shown={p.lyricsOpen} looking={p.lyricsLooking} className="FullPlayer-lyricsButton" onClick={onLyricsButton} />
          )}
          {p.onEqualizer && <EqualizerButton on={!!p.equalizerOn} size={24} className="FullPlayer-equalizer" onClick={p.onEqualizer} />}
          {p.onAddToPlaylist && <IconButton icon="playlistAdd" label="Add to playlist" onClick={p.onAddToPlaylist} />}
          {p.more}
        </div>
        {hasLyrics && (
          // A finger on the lyrics scrolls them; it never starts the swipe that closes the player.
          <div ref={lyricsBox} className="FullPlayer-lyrics" onPointerDown={(e) => e.stopPropagation()}>
            {p.lyrics}
          </div>
        )}
      </div>
    </div>
  );
}
