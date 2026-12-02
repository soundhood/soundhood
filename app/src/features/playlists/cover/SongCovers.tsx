// "Pick a song's cover": the different covers of the playlist's songs, each picture once with the song it is from, and
// under them a search over every song of the library. Picking one only shows it in the preview.
import { useEffect, useId, useMemo, useState } from "react";
import { Button, ListRow, TextField, Thumb } from "../../../design";
import { useApp } from "../../../app/context";
import { useCover } from "../../../hooks/useCovers";
import { loadCover } from "../../../lib/covers";
import { filterSongs } from "../../../lib/songFilter";
import type { Track } from "../../../lib/types";
import { songCount, trackArtist, trackTitle } from "../../library/trackInfo";
import { usePickKeys } from "./usePickKeys";

/** How many covers show before "Show more", and how many more each time. */
const COVERS = 30;
/** How many songs of a search show. */
const FOUND = 30;

type Found = { track: Track; url: string; hash: string };

/** The first `want` different covers of the songs, in their order, as they are read. */
function useDifferentCovers(tracks: readonly Track[], want: number) {
  const [state, setState] = useState<{ found: Found[]; done: boolean }>({ found: [], done: false });
  useEffect(() => {
    let live = true;
    void (async () => {
      const found: Found[] = [];
      const seen = new Set<string>();
      let i = 0;
      for (; i < tracks.length && found.length < want && live; i += 4) {
        const four = tracks.slice(i, i + 4);
        const covers = await Promise.all(four.map((t) => loadCover(t.path, () => live)));
        covers.forEach((c, k) => {
          if (!c || seen.has(c.hash) || found.length >= want) return;
          seen.add(c.hash);
          found.push({ track: four[k], url: c.url, hash: c.hash });
        });
        if (live) setState({ found: [...found], done: false });
      }
      if (live) setState({ found, done: i >= tracks.length });
    })();
    return () => {
      live = false;
    };
  }, [tracks, want]);
  return state;
}

const nameOf = (t: Track) => [trackTitle(t), trackArtist(t)].filter(Boolean).join(" - ");

function SongRow({ track, picked, option }: { track: Track; picked: boolean; option: { tabIndex: number; onClick: () => void } }) {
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
  const [want, setWant] = useState(COVERS);
  const { found, done } = useDifferentCovers(tracks, want);
  const [text, setText] = useState("");
  const matches = useMemo(() => (text.trim() ? filterSongs(lib.allTracks, { text, genres: [] }) : []), [lib.allTracks, text]);
  const songs = matches.slice(0, FOUND);
  const gridKeys = usePickKeys(found.length, (i) => onPick(found[i].track));
  const listKeys = usePickKeys(songs.length, (i) => onPick(songs[i]));

  return (
    <div id={id} className="SongCovers">
      <h3 id={`${heads}-own`}>Songs of this playlist</h3>
      {found.length > 0 ? (
        <div {...gridKeys.box} className="CoverGrid" role="listbox" aria-labelledby={`${heads}-own`}>
          {found.map((f, i) => (
            <button key={f.hash} type="button" role="option" className="CoverGrid-item" aria-selected={f.track.path === picked} aria-label={nameOf(f.track)} {...gridKeys.option(i)}>
              <img src={f.url} alt="" draggable={false} />
              <span>{trackTitle(f.track)}</span>
            </button>
          ))}
        </div>
      ) : (
        <p className="SongCovers-note" role="status">
          {done ? "None of its songs has a cover." : "Reading the covers"}
        </p>
      )}
      {found.length === want && !done && (
        <div className="SongCovers-more">
          <Button small onClick={() => setWant(want + COVERS)}>
            Show more
          </Button>
        </div>
      )}
      <h3 id={`${heads}-any`}>Any song</h3>
      <div className="SheetField">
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
