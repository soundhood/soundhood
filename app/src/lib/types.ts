// Shapes the UI shares between its hooks and views.
import type { Dispatch, SetStateAction } from "react";

/** A React state setter, as hooks receive each other's. */
export type Setter<T> = Dispatch<SetStateAction<T>>;

/** One audio file as the host's scan returns it. */
export type Track = {
  path: string;
  name: string;
  playlist: string;
  title: string;
  artist: string;
  duration_secs: number;
  /** When it was added, unix seconds (lib/dates.ts). */
  added_at?: number;
  /** The year it came out, when its tags say. */
  year?: number | null;
  /** The genres its tags name (core/src/genres.rs, lib/genres.ts); none from an older host. */
  genres?: string[];
};

/**
 * A playlist file (.m3u8 in _Playlists): its name, its entries, relative to the Music root, and the picture the user
 * chose for it (lib/playlistCovers.ts); without one it shows the default mix.
 */
export type PlaylistFile = { name: string; entries: string[]; cover?: string };

/** A link waiting to be downloaded, with the folder and playlists it was given. */
export type QueuedLink = { url: string; added: number; target?: string; playlists?: string[] };

/**
 * What the phone's in-app yt-dlp answers when a download ends. `done`: its record of the songs the link has brought.
 * `error`: it ended with one; what it brought before stays.
 */
export type PhoneDownloadResult = { exitCode: number; files: string[]; log: string; done?: string[]; error?: string };

/** The "Where should this go?" choices for a link that just arrived. */
export type QueueDraft = { url: string; target: string; playlists: string[] };

/** The tag editor's fields for one track. `suggested`: the app filled in what they may be, in place of what the song has. */
export type TagDraft = { track: Track; title: string; artist: string; suggested?: boolean };

/** The phone's Proton Drive session as the plugin reports it. */
export type ProtonStatus = { bundled: boolean; connected: boolean; username: string };

/** The phone's Proton Drive login fields. */
export type ProtonForm = { username: string; password: string; twofa: string };

/** What the player held when it let go of a file that is about to be rewritten or moved. */
export type HeldPlayback = { pos: number; wasPlaying: boolean; viaBytes: boolean; ticket: number };

/** Which developer tool is running ("" = none). */
export type DevBusy = "" | "fixture" | "selftest" | "rebuild";

/** Which Proton Drive action is running ("" = none). */
export type ProtonBusy = "" | "login" | "check";
