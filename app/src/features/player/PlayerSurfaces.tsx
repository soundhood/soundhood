// The player on screen, over the player (usePlayer): the mini player (narrow shells; a tap opens
// Playing), the player bar (tablet and desktop) and the Playing screen (the full player: over
// everything on the phone, two columns in the main area on wider shells). Shuffle, Repeat (off, all,
// one) and the queue button (the right pane where it fits, else the queue sheet: QueueUi) are live.
// The full player's "more" is the song rows' menu for the playing song (RowMenu's items). An artist's name, in the bar
// and on Playing, opens that artist's songs, as Go to artist does. The song's lyrics (LyricsUi, SongLyrics) show on the Playing screen,
// and the bar's Lyrics button opens it there; a song without any has the button greyed, and a press says why and
// offers to look them up (useLyricsLookup); it pulses while they are looked up.
// The position and the length come from the player's clock (usePlaybackTime), so a tick re-renders
// these surfaces and nothing else; the hairline reads the audio element itself.
import { useEffect, useRef, useState, type MouseEvent } from "react";
import { FullPlayer, MenuButton, MiniPlayer, PlayerBar } from "../../design";
import { useApp } from "../../app/context";
import { useBackStep } from "../../hooks/useBack";
import { libraryView, type Detail } from "../../hooks/useNavigation";
import { UNTAGGED, artistParts } from "../../lib/tracks";
import type { Track } from "../../lib/types";
import { reducedMotion } from "../../design/lib/dom";
import { onSecondPress } from "../../design/lib/secondPress";
import { useQueueUi } from "../queue/QueueUi";
import { upcomingCount } from "../queue/queueModel";
import { useSongMenuItems } from "../library/RowMenu";
import { folderLabel, songCount, trackArtist, trackFormat, trackLength, trackTitle } from "../library/trackInfo";
import { usePlaybackTime } from "./playbackClock";
import { useLyricsUi } from "./LyricsUi";
import { LyricsPeek, PlayingLyrics } from "./SongLyrics";
import "./player.css";

/** What the player surfaces show for the song that is loaded. */
function useNowPlaying() {
  const { player } = useApp();
  const t = player.currentTrack;
  return {
    title: t ? trackTitle(t) : player.currentName || "Nothing playing",
    artist: t ? trackArtist(t) : "",
    cover: player.coverUrl || null,
  };
}

/** "Playing from playlist / Late Night"; of a list filtered by genre, "Late Night (Rock)". */
export function sourceLabel(source: Detail | null): { kind: string; name: string } {
  if (!source) return { kind: "your library", name: "All songs" };
  const genres = source.genres ?? [];
  const only = genres.length === 0 ? "" : genres.length === 1 ? ` (${genres[0]})` : ` (${genres.length} genres)`;
  if (source.kind === "all") return { kind: "your library", name: `All songs${only}` };
  return { kind: source.kind, name: (source.kind === "folder" ? folderLabel(source.name) : source.name) + only };
}

/** Play or pause; with nothing loaded and nothing queued, the list on screen from the top. */
function usePlayPause() {
  const { player, nav, lib } = useApp();
  if (player.currentPath || upcomingCount(player.queue) > 0) return player.togglePlay;
  return () => {
    nav.setSource(libraryView(lib));
    player.playFrom(lib.filteredTracks, player.shuffle);
  };
}

export function NowMini() {
  const { player, nav } = useApp();
  const queue = useQueueUi();
  const now = useNowPlaying();
  if (!player.currentPath) return null;
  return (
    <MiniPlayer
      title={now.title}
      artist={now.artist}
      cover={now.cover}
      playing={player.isPlaying}
      getProgress={player.getProgress}
      onPlayPause={player.togglePlay}
      onNext={player.playNext}
      onQueue={queue.toggle}
      onOpen={(e) => {
        nav.setPlaying(true);
        // Playing's buttons come up where the mini player was: a second tap presses none of them.
        if (e) onSecondPress(e.nativeEvent);
      }}
    />
  );
}

/**
 * The playing song's artists as links to their songs. The name an untagged song shows comes from its file's name: it
 * leads to that artist if there is one, else to the untagged songs, where the song is.
 */
function useArtistLinks(artist: string) {
  const { player, nav, lib } = useApp();
  const t = player.currentTrack;
  if (!t || !artist) return [];
  const known = !!t.artist || lib.artists.some((a) => a.name === artist);
  const parts = t.artist ? artistParts(t.artist) : [{ before: "", name: artist }];
  return parts.map((p) => ({
    ...p,
    onOpen: (press?: MouseEvent<HTMLElement>) => {
      nav.openDetail({ kind: "artist", name: known ? p.name : UNTAGGED });
      // The artist's songs come up where Playing was: a second tap presses none of them.
      if (press) onSecondPress(press.nativeEvent);
    },
  }));
}

export function NowBar() {
  const { player, nav, actions, equalizer } = useApp();
  const queue = useQueueUi();
  const lyrics = useLyricsUi();
  const time = usePlaybackTime(player.clock);
  const now = useNowPlaying();
  const playPause = usePlayPause();
  const artistLinks = useArtistLinks(now.artist);
  const t = player.currentTrack;
  return (
    <PlayerBar
      title={now.title}
      artist={now.artist}
      artistLinks={artistLinks}
      cover={now.cover}
      playing={player.isPlaying}
      shuffle={player.shuffle}
      repeat={player.repeat}
      position={time.position}
      duration={time.duration}
      volume={player.volume * 100}
      muted={player.muted}
      onSeek={(s) => player.seekTo(String(s))}
      onVolume={(v) => {
        player.setVolume(v / 100);
        if (player.muted && v > 0) player.setMuted(false);
      }}
      onMute={() => player.setMuted((m) => !m)}
      onPlayPause={playPause}
      onPrev={player.playPrev}
      onNext={player.playNext}
      onShuffle={() => player.setShuffle((s) => !s)}
      onRepeat={player.cycleRepeat}
      onLyrics={player.currentPath ? lyrics.press : undefined}
      hasLyrics={!!lyrics.lyrics || lyrics.waiting}
      lyricsShown={lyrics.onScreen}
      lyricsLooking={lyrics.looking}
      onQueue={queue.toggle}
      queueOpen={queue.shown}
      onAddToPlaylist={t ? () => actions.addToPlaylist([t]) : undefined}
      onEqualizer={() => equalizer.setOpen(true)}
      equalizerOn={equalizer.on}
      onToggleFull={player.currentPath ? () => nav.setPlaying(!nav.playing) : undefined}
      fullOpen={nav.playing}
    />
  );
}

/** The full player's "more": Add to playlist, Go to artist, Edit tags, Equalizer and Delete for the playing song. */
function PlayerMore({ track }: { track: Track }) {
  const items = useSongMenuItems(track, true);
  return <MenuButton label={`More for ${trackTitle(track)}`} items={items} />;
}

/** Mirrors shell.css: the full player is a screen of its own (and slides away) under 720 px. */
const PHONE = "(max-width: 719px)";

export function PlayingScreen() {
  const { player, nav, actions, equalizer } = useApp();
  const queue = useQueueUi();
  const time = usePlaybackTime(player.clock);
  const now = useNowPlaying();
  const artistLinks = useArtistLinks(now.artist);
  const t = player.currentTrack;
  const q = player.queue;
  const total = q.past.length + (q.now ? 1 : 0) + upcomingCount(q);
  const facts = t ? [trackLength(t), trackFormat(t), folderLabel(t.playlist), q.now ? `${q.past.length + 1} of ${total}` : songCount(total)] : [];

  // The lyrics of this song and of no other. While the next song's are being read, the place the
  // last ones had stays (empty), so the screen does not jump between two songs that have them.
  const { lyrics, waiting, open: lyricsOpen, setOpen: setLyricsOpen, toggleOpen: toggleLyrics, setOnScreen, why, looking } = useLyricsUi();
  const pane = lyrics ? <PlayingLyrics key={player.currentPath} lyrics={lyrics} /> : waiting ? <></> : undefined;
  // None for this song: the greyed button says why, or that the host could not read them. While the lyrics of a
  // song that follows one without any are being read it stays greyed in its place, so the row does not jump on
  // every change between two such songs, and a press in that moment says they are still being read.

  // On the phone the full player slides back down before it goes (swipe down, Esc, Close).
  const [leaving, setLeaving] = useState(false);
  const done = useRef(0);
  useEffect(() => () => clearTimeout(done.current), []);
  const close = () => {
    if (leaving) return;
    if (reducedMotion() || typeof matchMedia !== "function" || !matchMedia(PHONE).matches) {
      nav.setPlaying(false);
      return;
    }
    setLeaving(true);
    done.current = window.setTimeout(() => nav.setPlaying(false), 400);
  };
  // Where the lyrics have a place of their own there is no Lyrics button, and nothing to close.
  const lyricsCover = () => !!lyrics && lyricsOpen && !!document.querySelector(".FullPlayer-lyricsButton")?.getClientRects().length;
  useBackStep(true, () => (lyricsCover() ? setLyricsOpen(false) : close()));

  return (
    <FullPlayer
      className={leaving ? "is-leaving" : undefined}
      title={now.title}
      artist={now.artist}
      artistLinks={artistLinks}
      cover={now.cover}
      source={sourceLabel(nav.source)}
      facts={facts.filter(Boolean)}
      playing={player.isPlaying}
      shuffle={player.shuffle}
      repeat={player.repeat}
      position={time.position}
      duration={time.duration}
      onSeek={(s) => player.seekTo(String(s))}
      onPlayPause={player.togglePlay}
      onPrev={player.playPrev}
      onNext={player.playNext}
      onShuffle={() => player.setShuffle((s) => !s)}
      onRepeat={player.cycleRepeat}
      onQueue={queue.toggle}
      lyrics={pane}
      lyricsOpen={lyricsOpen}
      onLyrics={toggleLyrics}
      onLyricsShown={setOnScreen}
      onNoLyrics={player.currentPath ? why : undefined}
      lyricsLooking={looking}
      lines={lyrics?.timed ? <LyricsPeek lyrics={lyrics} onOpen={toggleLyrics} /> : undefined}
      onClose={close}
      onAddToPlaylist={t ? () => actions.addToPlaylist([t]) : undefined}
      onEqualizer={() => equalizer.setOpen(true)}
      equalizerOn={equalizer.on}
      more={t ? <PlayerMore track={t} /> : undefined}
    />
  );
}
