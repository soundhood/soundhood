# Architecture

Soundhood is a local-first music player with a user-invoked YouTube capture helper. One library,
owned by the user as plain files, played the same way on a Windows PC and an Android phone
(Linux and macOS builds are produced too; iOS is deferred, see [DECISIONS](DECISIONS.md)).

The shape is **one Rust core + thin native hosts + one React UI**.

```
<repo>/
  Cargo.toml                 workspace: core, app/src-tauri, app/src-tauri/plugins/*
  core/                      soundhood-core: Rust library, no Tauri, no UI, no tokio runtime of its own
  app/src-tauri/src/         Tauri host: commands are thin wrappers over core; desktop player,
                             media keys, tray, hotkey, sidecar manager
  app/src-tauri/plugins/
    soundhood-ytdl/          Kotlin: yt-dlp on the phone, the 127.0.0.1 relay, rclone (Proton), netcheck
    soundhood-player/        Kotlin: Media3 playback service (from Phase 3)
  app/src/                   React UI, one component tree for phone and desktop
  scripts/                   owner-facing PowerShell wrappers and the Android patch script
  tools/                     CI scripts, screenshot harness, lints, fixture tooling
  docs/                      this documentation; evidence/<phase>/ holds fixture-library screenshots
```

## The library model

The user's folders are the truth; the app is a view and a careful editor of them.

| Layer | Where it lives | Who writes it |
|---|---|---|
| Identity (who a track is) | tags inside each audio file | only `core::ingest::tagwrite` |
| Membership (which playlists) | `_Playlists/*.m3u8`, root-relative, forward slashes | only the m3u8 sole-writer path |
| Playlist covers | `_Playlists/_covers/`, files that never change | only `core::ingest` (a new file each time) |
| Location | folders | the user; the app never restructures them |
| App bookkeeping | `_Soundhood/**`, one file per device | the app, append-only or union-merged |
| Index | per-device SQLite in app data | rebuildable cache, never a source of truth |

Deleting the index and running **Rebuild index** reproduces the same library from the files alone.
The on-disk formats are specified in [LIBRARY_FORMAT](LIBRARY_FORMAT.md).

## soundhood-core

`core/` compiles for Windows, Linux, macOS and `aarch64-linux-android`. It owns no async runtime:
plain functions, `std::fs`, `rayon`. HTTP (behind the `online` feature) uses `ureq` with rustls and
bundled webpki roots, because the Android system certificate store is not readable from Rust.

| Module | Responsibility |
|---|---|
| `model` | `Track`, `RelPath` (forward slashes, on-disk characters; NFC only in comparison keys), ids, shared value types |
| `fs` | root handling, rel_path <-> absolute, scan, same-volume staging move, orphan-temp cleanup, Android bin |
| `tags` | lofty wrapper: read, and the verified write used by `tagwrite` |
| `genres` | genre text: the table of real genres and their 25 broad ones, what a song is listed under, what is a list of keywords ([LIBRARY_FORMAT](LIBRARY_FORMAT.md#genres)) |
| `index` | rusqlite (bundled, FTS5), `schema.sql` + numbered migrations, change detection, queries, dates and the background read of seeded rows ([LIBRARY_FORMAT](LIBRARY_FORMAT.md#dates)) |
| `titles` | what a song's title and artist should be when its tags came from a video, offline and never a guess ([LIBRARY_FORMAT](LIBRARY_FORMAT.md#titles)); `text`, inside the core, reads titles and artist names for it and for `enrich` |
| `playlist` | m3u8 read/write (write-then-rename), membership updates on move/rename/delete, player state; `covers`: which picture a playlist shows ([LIBRARY_FORMAT](LIBRARY_FORMAT.md#playlist-covers)) |
| `ingest` | `tagwrite` (the one write path), per-device journal, undo, the clean-up, corrected titles and the enrichment ("Enrich songs": years, albums and genres into tags, lyrics into new files); later the ingest state machine and normaliser |
| `analyse` | decode, audio hash, fingerprint, loudness (Phase 2) |
| `enrich` | looks up what a song lacks and proposes it, never writes: first release year, album and genre (MusicBrainz), lyrics (LRCLIB); feature `online`; AcoustID and Cover Art Archive later |
| `lyrics` | a song's lyrics from the `.lrc` or `.txt` beside it or its tags, read only; alignment (Phase 5) |
| `ytdlp` | argument builder, progress/error parsing, sidecar pins (pure functions) |
| `sync` | which files sync is about, reading Proton Drive's list, comparing it with the phone (reads only); the planner is being rebuilt |
| `snapshot` | the JSON library snapshot the Android playback service reads (Phase 3) |
| `api.rs` | the surface hosts call; only the lead edits it |

Process spawning, threads, events and platform paths belong to the hosts. Kotlin never touches tags:
Rust does, on both platforms, through direct file paths (this is why the phone keeps All-files access).

## The one write path

Every write to a **user file** (audio files, `_Playlists/**/*.m3u8` and playlist covers) goes through
`core::ingest::tagwrite`. Writes fall into three tiers:

| Tier | What | Mechanics |
|---|---|---|
| 1 | tag write / rename / move / delete of an audio file; a new lyrics file beside one | tagwrite + journal + verify + a batch report with Undo |
| 2 | m3u8 edits from one interactive gesture | sole-writer m3u8 path (write-then-rename) + journal entry; Undo from a toast |
| 2 | a playlist's cover | one new file that never changes (hidden temp, fsync, a rename that never replaces) + journal entry; Undo from a toast, as one more new file |
| 3 | `_Soundhood/**`, per-device caches | write-then-rename; no journal; never auto-deleted |

A tier-1 write: journal pre-image (`committed:false`) -> copy to a hidden `.soundhood-tmp-<job>`
in the same folder -> write tags on the copy -> re-read and verify -> fsync -> atomic rename over the
original (sharing-violation retries) -> journal `committed:true` with before/after hashes. Right before
the rename the original is checked again (size, mtime, blake3 against the pre-image), and a playlist against
the hash it was read with: a newer version a sync client put there meanwhile is left alone ("changed since").
A file modified in the last 10 s is not touched unless the app wrote those bytes. A playlist another program
wrote in its own format is never rewritten. On every start, a change a crash cut off after its rename is
finished on record (source "recovery"), then the core's orphaned `.soundhood-tmp-*` files are removed.
Deletes go to a bin: the OS recycle bin on desktop (`trash` crate), `_Soundhood/.bin/<yyyy-mm>/<rel_path>`
on Android. Every delete is journaled.

## Online lookups

Off until the user turns them on (Settings, Online lookups; LEGAL.md lists what is sent). The engine
(`core/src/enrich`) asks MusicBrainz and LRCLIB and only proposes; it takes an `Allowed`, which exists only while the
user's switches are on, and looks at it again before every request. The host (`app/src-tauri/src/enrich`) reads the
switches from the settings store itself, gives out the permissions and takes them back when a switch changes, runs one
lookup over the library at a time on a thread of its own, and keeps the results until they are written or discarded.
What the user ticks is written through `ingest` (`Core::enrich`). After a restart the results are worked out again from
the engine's cache, which is the only place lyrics text is kept.

**New downloads** are looked up by the host after their files are filed; the page starts the write, through its one
journal (`app/src/lib/journal.ts`), in a moment when no download, Proton Drive check, undo or other write goes
(`app/src/features/enrich/useNewSongs.ts`). So a download never waits for a lookup. One that is pressed during such a
write keeps its place and starts right after it; no second write goes first.

**Titles of new downloads** are put right by the host (`download_titles`, `app/src-tauri/src/titles.rs`) when the page
calls it (`app/src/hooks/newTitles.ts`): on the PC and the phone alike, with exactly the download's files, before they are
listed, filed or looked up, also when the download ended with an error: both platforms tell the page which files came then
too. Until that is done a list the page reads leaves the songs of the running download out (`app/src/lib/arriving.ts`).
Those files need not settle for 10 s first, because the program that wrote them has ended. Of the files it names only
those with a link in their tags are looked at: yt-dlp writes one into every song it wrote, and over the tags of a song that
was there already it writes its own again (title, artist, date and link) while the file keeps its time. A file another
program holds is tried again by the page, a few times, while nothing else works on song files.
Nothing more is asked of yt-dlp for it: the title, the channel and the library's own artists are enough to be certain, or
to see that they are not. A song that may be another artist's than its channel's is named in the answer (`unsure`) and not
written. With "Clean up and enrich new downloads" on, the lookup that follows asks MusicBrainz who is right, and what it confirms is written
with the year, the album, the genre and the lyrics of that song as one change (`core/src/enrich/run.rs`). What it does not
confirm, and every such song while lookups are off, the page shows with a way to check it.

**A download YouTube refused** waits in the page (`app/src/lib/refusedWait.ts`: the clock, the VPN that goes off, at most three
tries by itself; `app/src/hooks/refused.ts`: the queue and what the user presses). The host only says whether a VPN is on
(`app/src-tauri/src/vpn.rs`, the plugin's `Vpn.kt`). The download slot is free while a link waits, so nothing else waits, and
a try is one ordinary download start, into the folder and playlists the queue has for the link then. What a half done
playlist link brought is kept in memory (`app/src/lib/broughtSoFar.ts`) and given to the downloader as its record, so that the
next try leaves those songs alone. Nothing of it is stored but the link, in the queue. Nothing tries to get round the
refusal: no other identity, no token, no proxy, no way past the VPN.

**Which files a download brought** is decided by names, not by times: the folder is listed before the helper starts, and
only new names and those the helper says it wrote over are its files (`core/src/ytdlp/files.rs`; `DownloadFiles.kt` on
the phone). A song the app rewrites just before or during a download is not taken for one of them. An undo that rewrites
song files waits for a download and a Proton Drive check. A song whose enrichment was undone is not enriched by itself again; the
journal says which.

## The sound path

One `<audio>` element plays everything (`app/src/hooks/usePlayer.ts`). On the PC a song is a file URL of Tauri's asset protocol, on
the phone a blob of its bytes. Without the equalizer the element plays straight to the speakers, and no Web Audio exists.

The equalizer (`app/src/features/equalizer/`: `presets.ts` the numbers, `settings.ts` what is set and stored, `sound.ts` the graph,
no React in any; `hooks/useEqualizer.ts` joins them to the player) makes one `AudioContext` (`latencyHint: "playback"`), and only
once it is on and a song plays:

    element -> source -+-> dry gain ----------------------------------------> speakers
                       +-> turn-down gain -> 10 peaking filters (Q 1.41) -> wet gain -> speakers

- **Off** is the dry way at a gain of exactly 1, with the filters cut off; **on** is the wet way alone. Every change glides (45 to
  180 ms), so nothing clicks. When it gets quieter the gain glides ahead of the filters, when it gets louder behind them: a jump from
  one setting to another is never louder on its way.
- **The turning down** is the highest point of the ten filters' response together, read with `getFrequencyResponse` at 1024
  frequencies and the bands' own, rounded up to a tenth of a decibel. So no frequency gets louder than in the file. The peaks of a
  song may still get a little higher: filters shift the parts of the sound against each other. With harsh test signals at full scale
  that was 1 to 5 dB. There is no limiter and no extra room for it, which would make everything quieter.
- **Never silent.** A context that does not run makes its element silent, and an element cannot be taken back out of a context. So
  the element goes in only once the context runs (until then, and if it never does, the song plays straight). The context is
  asked to run at every play, at visibilitychange and when it stops while a song plays. If it then does not run, or its clock
  stands still, for 3 seconds (twice `START_MS`), the app leaves it behind with its element: React makes a fresh `<audio>` (`audioKey`), the song
  goes on in it at its place (the same way as after a file was rewritten), without the equalizer, until the user switches it on
  again. While the system itself holds the sound (`interrupted`, a call) it waits, unless a song is started.
- **The PC's files** come from another origin, and a page hears such a file only if it asked for it with CORS. Tauri's asset protocol
  sends `Access-Control-Allow-Origin` with every answer (200, 206, 403, 404, 500) except 416, which the player never asks for. So the element
  gets `crossOrigin="anonymous"`, but only from the moment the equalizer is first on. If nothing is loaded then, the first song comes
  with it; a song that plays then is loaded once more at its place (about 0.3 s). A file that is refused plays from its bytes
  (`audioLoader.ts`: `load` and `reload`), through the equalizer; only if those cannot be read either is the song loaded again as before,
  and the equalizer stays out until the user switches it on again. A song that takes longer than 8 s to load again is not waited for: its
  start asks for the equalizer. Measured in the real WebView2 ([TESTING](TESTING.md#the-equalizer-in-the-real-webview2)).

## Hosts

- **Desktop (Tauri)**: commands wrap core; yt-dlp + deno run as sidecars verified against upstream
  checksums ([LEGAL](../LEGAL.md)); ffmpeg and ffprobe come from `PATH` or, when the user presses Get ffmpeg,
  from the pinned LGPL build the sidecar manager fetches into the app's data folder (`ffmpeg.rs`,
  `sidecar.rs`); playback moves to libmpv (runtime-loaded) in Phase 3 with the HTML5 engine kept as a fallback.
- **Android (Tauri + Kotlin plugins)**: `soundhood-ytdl` runs yt-dlp (youtubedl-android), the in-app
  relay proxy and rclone for Proton Drive; from Phase 3 `soundhood-player` hosts a Media3
  `MediaLibraryService` and the webview becomes a remote control. `soundhood-ytdl`'s `pick_folder` command opens
  Android's folder picker: Kotlin (`FolderPicker.kt`) hands over the provider and the folder's id there, and Rust
  (`src/folder.rs`) turns them into a path or refuses. Nothing keeps Android's own right to the folder: the app
  works on paths, with all-files access. On the PC the command answers with an error and the dialog plugin's
  picker is used; the page calls either through `askForFolder` (`app/src/lib/folderPicker.ts`). One function opens
  whatever was chosen (`importFolderPath`, `app/src/hooks/useLibrary.ts`): it reads the folder first and changes and
  stores the music folder only when that worked. Every other read asks `folderRef` before it shows what it found.

## Shared state between devices

Everything under `_Soundhood/` is one file per device (download queue, journal, plays, lyrics queue,
device state), append-only or union-merged on read. Two devices never write the same file.
Proton Drive is the only sync: the Proton app mirrors the library root on the PC; on the phone the app
runs rclone's `protondrive` backend. **The phone's sync is being rebuilt and off**: nothing is copied either way, and
no command of the plugin can start one.

**Check Proton Drive** (phone) only looks. The plugin's Rust side (`look.rs`) can make rclone's words for two things, both
`lsjson`: the whole music folder, and one folder in it by its path. The page has no say in them, and Kotlin
(`LookWords.kt`) refuses anything else before rclone starts. rclone's list and log go to files in the app's private cache,
which are removed as soon as they are read. One rclone runs at a time, the login included, because Proton's tokens work
once; it is ended by Cancel, or when no byte passed the relay for ten minutes: politely first, so that it can finish
writing its tokens, then by force. rclone 1.75.1 can empty the saved login after a start that failed, a lost connection
included (#8135), so before each start `Reach.kt` opens one connection to Proton through the relay and checks its
certificate; without it rclone is not started and the answer is "offline". This makes a lost login rare, not impossible,
until the rclone build carries a patch. `check.rs` then compares the list with the phone through `core::sync`, finds up to
three folders again by their path (rclone's fault #9622; only when the list came without an error) and compares the SHA1
of the songs whose size is the same. It writes nothing into the music folder, the journal or the index, and nothing but
rclone itself touches `rclone.conf`.

## Build and release

Semver; each phase merge bumps the minor in merge order; Phase 7 sets 1.0.0. CI gates are listed in
[DEV](DEV.md) and [TESTING](TESTING.md). One signing key for every APK installed on the phone.
