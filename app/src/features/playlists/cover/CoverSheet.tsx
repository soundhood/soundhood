// "Playlist cover", opened from a playlist's menu (its card, its list): a large preview of what the cover would look
// like, and four ways to get one: a picture from the device, one taken with the phone's camera, a song's cover, or the
// default mix. Nothing is changed until Save, which writes one new file through the journal and ends in a toast with
// Undo; Cancel, Esc and Back change nothing.
import { useEffect, useId, useRef, useState, type ChangeEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Button, ErrorRow, Sheet } from "../../../design";
import { useApp } from "../../../app/context";
import { usePlaylistCovers, useMosaics } from "../../../hooks/useCovers";
import { knownPlaylistCover } from "../../../lib/playlistCovers";
import type { Track } from "../../../lib/types";
import { trackTitle } from "../../library/trackInfo";
import { axisOf, CENTRED } from "./crop";
import { CoverPreview } from "./CoverPreview";
import { jpegOf, PictureError, readPicture, type Picture } from "./picture";
import { SongCovers } from "./SongCovers";
import "../../settings/settings.css";
import "./cover.css";

/** What the preview shows: the cover as it is, the mix, or a picture that was chosen. */
type Choice = { kind: "now" } | { kind: "mix" } | { kind: "picture"; picture: Picture; pos: number; what: string; song: string | null };

const NO_TRACKS: readonly Track[] = [];
const MOVE_HINT = "Drag it to choose the part that shows.";

export function CoverSheet({ name }: { name: string }) {
  const { lib, dialogs, playlists, notices, isMobile } = useApp();
  const songsId = useId();
  const file = lib.playlistFiles.find((p) => p.name === name) ?? { name, entries: [] };
  const tracks = lib.tracksOfPlaylist.get(name) ?? NO_TRACKS;
  const [now] = usePlaylistCovers(lib.folder, [lib.coveredList(file)]);
  const [mix] = useMosaics([tracks.map((t) => t.path)]);
  const [choice, setChoice] = useState<Choice>({ kind: "now" });
  const [songs, setSongs] = useState(false);
  const [reading, setReading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<{ title: string; detail: string } | null>(null);
  const pick = useRef<HTMLInputElement>(null);
  const camera = useRef<HTMLInputElement>(null);
  // Only the newest picture asked for counts, and none once the sheet is closed.
  const asked = useRef(0);
  const savingRef = useRef(false);
  const bitmap = choice.kind === "picture" ? choice.picture.bitmap : null;
  useEffect(() => () => bitmap?.close(), [bitmap]);
  useEffect(() => {
    asked.current = 0;
    return () => {
      asked.current = -1;
    };
  }, []);

  const close = () => dialogs.setCoverOf("");

  async function take(read: () => Promise<Blob>, what: string, song: string | null) {
    if (asked.current < 0 || savingRef.current) return;
    const turn = ++asked.current;
    setReading(true);
    setError(null);
    let picture: Picture | null = null;
    let why = "";
    try {
      picture = await readPicture(await read());
    } catch (e) {
      why = e instanceof PictureError ? e.message : "The picture could not be read.";
    }
    if (asked.current !== turn || savingRef.current) {
      picture?.bitmap.close();
      return;
    }
    setReading(false);
    if (picture) setChoice({ kind: "picture", picture, pos: CENTRED, what, song });
    else setError({ title: "Picture not used", detail: why });
  }

  /** `called`: what to call it, else by its file's name. */
  const fromFile = (e: ChangeEvent<HTMLInputElement>, called?: string) => {
    const input = e.currentTarget;
    const chosen = input.files?.[0];
    // Emptied afterwards, so that the same file can be chosen again.
    if (chosen) void take(() => Promise.resolve(chosen), called ?? chosen.name, null).finally(() => (input.value = ""));
  };

  const fromSong = (t: Track) =>
    void take(
      async () => {
        const bytes = await invoke<ArrayBuffer>("cover_art", { path: t.path });
        if (!bytes?.byteLength) throw new PictureError(`${trackTitle(t)} has no cover.`);
        return new Blob([bytes]);
      },
      `The cover of ${trackTitle(t)}`,
      t.path,
    );

  const toMix = () => {
    asked.current++;
    setReading(false);
    setError(null);
    setChoice({ kind: "mix" });
  };

  // One that cannot be read shows the mix, which can be chosen for good, too.
  const showsMix = choice.kind === "mix" || (choice.kind === "now" && (!file.cover || knownPlaylistCover(file.cover) === null));
  const changed = choice.kind === "picture" || (choice.kind === "mix" && !!file.cover);
  const what = choice.kind === "picture" ? choice.what : showsMix ? "The default mix" : "The cover now";
  const movable = choice.kind === "picture" && axisOf(choice.picture) !== null;

  const save = async () => {
    if (!changed || reading || savingRef.current) return;
    savingRef.current = true;
    setSaving(true);
    setError(null);
    let refused: string;
    try {
      refused = await playlists.setCover(file.name, choice.kind === "picture" ? await jpegOf(choice.picture, choice.pos) : null);
    } catch (e) {
      refused = e instanceof PictureError ? e.message : "The picture could not be made into a cover.";
    }
    savingRef.current = false;
    // Closed meanwhile: another sheet may be open by now, and a refusal has no row left to show in.
    if (asked.current < 0) {
      if (refused) notices.notify({ text: `Cover of ${name} not changed: ${refused}` });
      return;
    }
    if (!refused) {
      close();
      return;
    }
    setSaving(false);
    setError({ title: "Not saved", detail: refused });
  };

  return (
    <Sheet
      open
      onClose={close}
      title="Playlist cover"
      className={songs ? "CoverSheet has-songs" : "CoverSheet"}
      footer={
        <>
          <Button variant="text" onClick={close}>
            Cancel
          </Button>
          <Button variant="primary" disabled={!changed || reading || saving} onClick={() => void save()}>
            {saving ? "Saving" : "Save"}
          </Button>
        </>
      }
    >
      <div className="SheetForm">
        <div className="CoverSheet-top">
          <CoverPreview
            label={`Preview: ${what}`}
            covers={choice.kind === "mix" ? mix : now}
            picture={choice.kind === "picture" ? choice.picture : null}
            pos={choice.kind === "picture" ? choice.pos : CENTRED}
            held={saving}
            onMove={(pos) => setChoice((c) => (c.kind === "picture" ? { ...c, pos } : c))}
          />
          <p className="CoverSheet-what" role="status">
            <span>{reading ? "Reading the picture" : what}</span>
            <span>{movable && !reading ? MOVE_HINT : name}</span>
          </p>
        </div>
        <div role="alert">{error && <ErrorRow title={error.title} detail={error.detail} onRetry={error.title === "Not saved" ? () => void save() : undefined} />}</div>
        <div className="CoverSheet-ways" role="group" aria-label="New cover">
          <Button disabled={saving} onClick={() => pick.current?.click()}>
            Choose a picture
          </Button>
          {isMobile && (
            <Button disabled={saving} onClick={() => camera.current?.click()}>
              Take a picture
            </Button>
          )}
          <Button disabled={saving} aria-expanded={songs} aria-controls={songs ? songsId : undefined} onClick={() => setSongs(!songs)}>
            Pick a song's cover
          </Button>
          <Button disabled={saving} aria-pressed={showsMix} onClick={toMix}>
            Default mix
          </Button>
        </div>
        <input ref={pick} type="file" accept="image/*" hidden aria-hidden="true" tabIndex={-1} onChange={(e) => fromFile(e)} />
        {isMobile && <input ref={camera} type="file" accept="image/*" capture="environment" hidden aria-hidden="true" tabIndex={-1} onChange={(e) => fromFile(e, "The picture you took")} />}
        {songs && <SongCovers id={songsId} tracks={tracks} picked={choice.kind === "picture" ? choice.song : null} onPick={fromSong} />}
      </div>
    </Sheet>
  );
}
