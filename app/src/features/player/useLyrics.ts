// The playing song's lyrics, from the host (`lyrics`: a .lrc or .txt beside the file, else its tags).
// Read when the song changes while the Playing screen is open, and kept with the path they belong to,
// so a slow answer never shows under another song; and read again after a change to the library, which may
// have brought them or taken them away. Nothing is looked up online here. Lyrics the host would not read (the song
// is gone, or not in the library) are told apart from none: the greyed Lyrics button says which.
import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { BatchReport } from "../../coreIpc";
import type { LyricLine } from "../../design";
import { isEnrichment } from "../enrich/enrichWords";

/** What the host answers; null when the song has no lyrics. */
type HostLyrics = { kind: "timed" | "plain"; generated: boolean; lines: { time: number | null; text: string }[] };

export interface SongLyrics {
  timed: boolean;
  /** No person wrote them (a speech recogniser did). */
  generated: boolean;
  lines: LyricLine[];
}

const fromHost = (l: HostLyrics): SongLyrics => ({
  timed: l.kind === "timed",
  generated: l.generated,
  lines: l.lines.map((x) => ({ time: x.time ?? undefined, text: x.text })),
});

/**
 * The lyrics of the song at `path`, null when it has none or they are still being read. `waiting`:
 * they are being read, and the song before had lyrics (their place can stay, empty, meanwhile).
 * `read`: they have been read for this song (so null means it has none, or `failed` says why the host would not
 * read them; "" when it did). `reread`: read them again (lyrics that came without a change of the app's own, as the
 * Lyrics button of a song without any may find). They are also read again whenever `again` changes.
 */
export function useLyrics(
  path: string,
  libraryDir: string,
  again = false,
): { lyrics: SongLyrics | null; waiting: boolean; read: boolean; failed: string; reread: () => void } {
  const [read, setRead] = useState<{ path: string; lyrics: SongLyrics | null; failed: string } | null>(null);
  const [changes, setChanges] = useState(0);
  useEffect(() => {
    let off: (() => void) | undefined;
    let live = true;
    // Lyrics files come with an enrichment and go with its undo.
    const touches = (r: BatchReport) => r.applied?.some((a) => isEnrichment(a.label) || /\.(lrc|txt)$/i.test(a.path_before ?? ""));
    listen<BatchReport>("core:batch", (e) => touches(e.payload) && setChanges((n) => n + 1))
      .then((u) => (live ? (off = u) : u()))
      .catch(() => {});
    return () => {
      live = false;
      off?.();
    };
  }, []);
  useEffect(() => {
    if (!path || !libraryDir) return;
    let cancelled = false;
    const done = (lyrics: SongLyrics | null, failed = "") => {
      if (!cancelled) setRead({ path, lyrics, failed });
    };
    invoke<HostLyrics | null>("lyrics", { path, libraryDir })
      .then((l) => done(l && fromHost(l)))
      .catch((err) => done(null, String(err).split("\n")[0] || "no reason given"));
    return () => {
      cancelled = true;
    };
  }, [path, libraryDir, changes, again]);
  const reread = useCallback(() => setChanges((n) => n + 1), []);
  if (!path || !read) return { lyrics: null, waiting: false, read: false, failed: "", reread };
  if (read.path === path) return { lyrics: read.lyrics, waiting: false, read: true, failed: read.failed, reread };
  return { lyrics: null, waiting: !!read.lyrics, read: false, failed: "", reread };
}
