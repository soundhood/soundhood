// "Pick a song's cover": the different covers of the playlist's songs, each picture once with the song it is from, and
// under them a search over every song of the library. Picking one only shows it in the preview.
import { useEffect, useId, useLayoutEffect, useMemo, useRef, useState } from "react";
import { Button, ListRow, TextField, Thumb } from "../../../design";
import { useApp } from "../../../app/context";
import { useCover } from "../../../hooks/useCovers";
import { coverPicture } from "../../../lib/covers";
import { filterSongs } from "../../../lib/songFilter";
import type { Track } from "../../../lib/types";
import { songCount, trackArtist, trackTitle } from "../../library/trackInfo";
import { usePickKeys } from "./usePickKeys";

/** How many covers show before "Show more", and how many more each time. */
const COVERS = 30;
/** How many songs are read for them at most each time: a big playlist can have few different covers. */
const SONGS = 200;
/** How many songs of a search show. */
const FOUND = 30;

type Found = { path: string; url: string; hash: string };
type Look = { found: readonly Found[]; looked: number; reading: boolean };

/**
 * The different covers of the songs at `paths`, in their order, as they are read; `more` reads on. The pictures are
 * this sheet's own, let go of with it: so many songs in the rows' store (lib/covers.ts) would push out what is on screen.
 */
function useDifferentCovers(paths: readonly string[]) {
  const [look, setLook] = useState<Look>({ found: [], looked: 0, reading: true });
  const more = useRef(() => {});
  // The same songs read again by a rescan are no new look.
  const key = paths.join("\n");
  useEffect(() => {
    const songs = key ? key.split("\n") : [];
    const found: Found[] = [];
    let live = true;
    let reading = false;
    let looked = 0;
    const show = () => setLook({ found: [...found], looked, reading });
    const read = async () => {
      if (reading) return;
      reading = true;
      const [want, end] = [found.length + COVERS, Math.min(songs.length, looked + SONGS)];
      show();
      while (looked < end && found.length < want) {
        const four = songs.slice(looked, Math.min(looked + 4, end));
        const covers = await Promise.all(four.map(coverPicture));
        if (!live) return;
        for (const [k, c] of covers.entries()) {
          if (found.length === want) break; // the rest of the four is for the next time
          looked++;
          if (c && !found.some((f) => f.hash === c.hash)) found.push({ path: four[k], url: URL.createObjectURL(c.blob), hash: c.hash });
        }
        show();
      }
      reading = false;
      show();
    };
    more.current = () => void read();
    void read();
    return () => {
      live = false;
      for (const f of found) URL.revokeObjectURL(f.url);
    };
  }, [key]);
  return { ...look, done: look.looked >= paths.length, more: () => more.current() };
}

const nameOf = (t: Track) => [trackTitle(t), trackArtist(t)].filter(Boolean).join(" - ");

function SongRow({ track, picked, option }: { track: Track; picked: boolean; option: { tabIndex: number; onFocus: () => void; onClick: () => void } }) {
  const cover = useCover(track.path);
  return <ListRow {...option} thumb={<Thumb src={cover?.url} />} name={trackTitle(track)} meta={trackArtist(track)} selected={picked} aria-label={nameOf(track)} />;
}

export interface SongCoversProps {
  id: string;
  /** The playlist's songs. */
  tracks: readonly Track[];
  /** The path of the song whose cover is in the preview. */
  picked: string | null;
  onPick: (t: Track) => void;
}

export function SongCovers({ id, tracks, picked, onPick }: SongCoversProps) {
  const { lib } = useApp();
  const heads = useId();
  const paths = useMemo(() => tracks.map((t) => t.path), [tracks]);
  const songAt = useMemo(() => new Map(tracks.map((t) => [t.path, t])), [tracks]);
  const { found, looked, reading, done, more } = useDifferentCovers(paths);
  // "Show more" was pressed; with so many covers there, while the focus still has to go on to the first new one.
  const [asked, setAsked] = useState(false);
  const from = useRef<number | null>(null);
  const [text, setText] = useState("");
  const search = useRef<HTMLDivElement>(null);
  const matches = useMemo(() => (text.trim() ? filterSongs(lib.allTracks, { text, genres: [] }) : []), [lib.allTracks, text]);
  const songs = matches.slice(0, FOUND);
  const pick = (path: string) => {
    const song = songAt.get(path);
    if (song) onPick(song);
  };
  const gridKeys = usePickKeys(found.length, (i) => pick(found[i].path));
  const listKeys = usePickKeys(songs.length, (i) => onPick(songs[i]), text);

  const gridBox = gridKeys.box.ref;
  useEffect(() => {
    const at = from.current;
    if (at === null || (found.length === at && reading)) return;
    from.current = null;
    const options = gridBox.current?.querySelectorAll<HTMLElement>('[role="option"]');
    if (found.length > at) options?.[at]?.focus();
    // Read to the end without another one: the button goes, and the last cover has the focus instead.
    else if (done) options?.[at - 1]?.focus();
  }, [found.length, reading, done, gridBox]);

  // What was found shows as it is typed for, right under the preview that stays in view.
  useLayoutEffect(() => {
    const box = search.current?.closest<HTMLElement>(".Sheet-body");
    if (!box || !search.current || !text.trim()) return;
    const pinned = parseFloat(getComputedStyle(box).scrollPaddingTop) || 0;
    box.scrollTop += search.current.getBoundingClientRect().top - box.getBoundingClientRect().top - pinned;
  }, [text]);

  return (
    <div id={id} className="SongCovers">
      <h3 id={`${heads}-own`}>Songs of this playlist</h3>
      {found.length > 0 ? (
        <div {...gridKeys.box} className="CoverGrid" role="listbox" aria-labelledby={`${heads}-own`}>
          {found.map((f, i) => {
            const song = songAt.get(f.path);
            return (
              <button key={f.hash} type="button" role="option" className="CoverGrid-item" aria-selected={f.path === picked} aria-label={song && nameOf(song)} {...gridKeys.option(i)}>
                <img src={f.url} alt="" draggable={false} />
                <span>{song && trackTitle(song)}</span>
              </button>
            );
          })}
        </div>
      ) : (
        <p className="SongCovers-note" role="status">
          {reading ? "Reading the covers" : done ? "None of its songs has a cover." : `None of its first ${songCount(looked)} has a cover.`}
        </p>
      )}
      {!done && (!reading || asked) && (
        <div className="SongCovers-more">
          <Button
            small
            aria-disabled={reading || undefined}
            onClick={() => {
              if (reading) return;
              from.current = found.length;
              setAsked(true);
              more();
            }}
          >
            Show more
          </Button>
        </div>
      )}
      <h3 id={`${heads}-any`}>Any song</h3>
      <div className="SheetField" ref={search}>
        <TextField
          aria-label="Search all songs"
          placeholder="Search all songs"
          value={text}
          onChange={(e) => setText(e.currentTarget.value)}
          onKeyDown={(e) => {
            // Esc empties the field first; the next one closes the sheet.
            if (e.key !== "Escape" || !text) return;
            e.preventDefault();
            e.stopPropagation();
            setText("");
          }}
        />
      </div>
      <p className="SongCovers-note" role="status">
        {!text.trim() ? "" : matches.length === 0 ? `No song matches "${text.trim()}".` : matches.length > FOUND ? `The first ${FOUND} of ${songCount(matches.length)}` : songCount(matches.length)}
      </p>
      {songs.length > 0 && (
        <div {...listKeys.box} role="listbox" aria-labelledby={`${heads}-any`}>
          {songs.map((t, i) => (
            <SongRow key={t.path} track={t} picked={t.path === picked} option={listKeys.option(i)} />
          ))}
        </div>
      )}
    </div>
  );
}
