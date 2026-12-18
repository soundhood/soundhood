# Legal

What each statement below covers: a statement with no mark holds from version 0.2.0 (Phase 0) on; a
statement marked "from Phase N" describes a later phase of the rebuild ([PROJECT](PROJECT.md#phases))
and is not true of earlier versions. What is not verified yet is listed in [OPEN](docs/OPEN.md).

## What Soundhood is

A local music player. It plays files you already have, in a folder you choose. It never hosts, streams
or redistributes music, never gets around DRM or any other access control, and has no accounts and no
servers of its own.

## The download helper

Getting audio from YouTube is a separate, optional part of the app, and it acts only on a link you
give it. In Phase 0 the download box is there as before and nothing happens until you paste or share
a link; from Phase 2 the helper is off until you enable it.

- **DRM stays respected.** yt-dlp skips formats marked as DRM-protected, and Soundhood never passes
  `--allow-unplayable-formats`.
- **No cookie harvesting.** Soundhood never reads cookies from a browser (`--cookies-from-browser` is
  never used). A cookie file is optional, exported by the user, kept in the app's private data on the
  PC, never inside the library and never synced.
- **One download at a time.** Queued links are fetched one after another, never in parallel. From
  Phase 2: pauses between requests and a per-device download archive, so nothing is fetched twice.
- **No "download a whole channel".** Whole YouTube channels are refused, on the PC and on the
  phone alike: a link to a channel or to one of its tabs (videos, shorts, streams, releases), a
  YouTube Music artist page, and a channel's uploads list. Other pages that hold many items without
  being a playlist (search results, a hashtag, an artist's page on another site) are not capped yet;
  a ceiling on the number of items per link comes in Phase 2 ([OPEN](docs/OPEN.md)).

**The honest framing.** The helper is meant for personal, non-commercial use, started by the user for
each link, with no redistribution. Soundhood does **not** claim that such downloads are covered by a
private-copy exception: private-copy rules in several countries exclude works offered on demand under
contract terms, and YouTube's Terms of Service forbid downloading except where YouTube itself offers
it. Whether a particular download is allowed is a matter between the user, the rights holder and the
platform; the user is responsible for what they download.

## How the desktop download helper is verified

On the PC the helper is yt-dlp plus deno (the JavaScript runtime yt-dlp needs), and ffmpeg with ffprobe, which turn
what yt-dlp downloads into a song file.

- **Phase 0: the installer still carries yt-dlp and deno**, as the app did before the rebuild (the
  migration rule in [DECISIONS](docs/DECISIONS.md)). What it carries is the pinned release: the build
  script (`scripts/build-windows.ps1`) and the release workflow fetch the pinned versions and verify
  them, as described below, before they build.
- **From Phase 2 the installer no longer carries them.** The app fetches them from their upstream
  GitHub releases when the user enables the downloader, with the same verification.
- `core/src/ytdlp/pins.rs` pins the **deno** release hash, a **minimum yt-dlp version** and the hash of
  the **bootstrap yt-dlp build**. The pin table is a floor, not a ceiling: newer releases are allowed,
  older ones never.
- The fetch downloads each file over HTTPS **and the checksum file its release publishes**
  (`SHA2-256SUMS` for yt-dlp, `.sha256sum` for deno), checks the SHA-256 against both that file and the
  pin, refuses on any mismatch, refuses a yt-dlp below the pinned minimum before downloading anything,
  and logs both hashes.
- The fetch, verification and unpacking live in Soundhood's Rust core (the sidecar manager), the same
  code on Windows, Linux and macOS. Its command-line entry point is `soundhood-tools fetch-sidecars`;
  `scripts/fetch-sidecars.ps1` is a Windows developer convenience that calls it.
- From Phase 2: **Update download helper** fetches a newer yt-dlp release and **Repair helper**
  fetches the pinned ones again, both verified the same way, and only when the user presses them. With
  **Keep download helper updated** switched on (off by default), a version check runs inside a
  download the user started, never when the app starts.
- **ffmpeg** is not bundled, and never fetched by itself. On the PC yt-dlp uses ffmpeg and ffprobe from
  the system `PATH` when both are there. When they are not, Soundhood says so (Settings, YouTube, and
  before a download from a link) and fetches them only when the user presses **Get ffmpeg**: the LGPL
  build of FFmpeg-Builds (`https://github.com/FFmpeg-Builds/FFmpeg-Builds`, the project that used to be
  `BtbN/FFmpeg-Builds`), release `autobuild-2026-11-30-12-45`, FFmpeg 8.1. A month's last build is kept
  there for two years. The archive is checked against the release's `checksums.sha256` and against the
  pin in `core/src/ytdlp/pins.rs` (the shared build for 64-bit Windows, the static one for 64-bit Linux),
  refused on any mismatch, and only ffmpeg, ffprobe and, on Windows, the libraries both load are taken
  out of it, into the app's own data folder (`sidecars`), never into the library. **Get again** fetches
  the same pinned build once more. Elsewhere (macOS, Linux on ARM) ffmpeg comes from `PATH`, as before.
- **ffmpeg's licence and source.** The LGPL builds are configured without GPL parts and with
  `--enable-version3`, so they are under the GNU Lesser General Public License, version 3; the archive
  carries that text as `LICENSE.txt`. FFmpeg's source is at `https://ffmpeg.org/download.html` and
  `https://git.ffmpeg.org/ffmpeg.git` (the pinned build names its commit in its file names,
  `n8.1.3-1018-g945159fc5b`, of the 8.1 release line); the scripts that build it are in the
  FFmpeg-Builds repository (MIT).
  Soundhood does not change, link or pass on ffmpeg: the user's PC fetches it from FFmpeg-Builds, and
  yt-dlp runs it as a separate program.

## On the phone

The Android download library, youtubedl-android, carries yt-dlp inside the app (together with Python,
ffmpeg and QuickJS). Soundhood accepts that and says so here. Its yt-dlp changes only when the user
taps **Update** on the **Download helper** row in the settings sheet (Settings, YouTube). That update
is youtubedl-android's own: it downloads the newest yt-dlp release from GitHub over HTTPS and checks
no checksum, so it rests on TLS alone. From Phase 2 the downloaded version is also checked against
the pinned minimum.

## When Soundhood uses the network

Only for:

- downloads the user started. One that YouTube refuses is tried again by itself, when a VPN that was on is off and after
  15, 30 and 60 minutes (2 minutes after a try that met no internet): at most three times, while the screen says so and
  **Stop** ends it. Whether a VPN is on is asked of
  the system, not of the network;
- on the phone, **Update** on the **Download helper** row when tapped; on the PC from Phase 2,
  **Update download helper**, **Repair helper** and the version check described above;
- on the PC, **Get ffmpeg** (or **Get again**) when pressed, in Settings, YouTube, or in the message of a
  download that needs ffmpeg: the release's `checksums.sha256` and the pinned archive from GitHub, as
  described above. Finding out where ffmpeg comes from looks at this PC only;
- on the phone, **Network check** when tapped: a diagnostic that looks up and connects to YouTube, to
  Cloudflare's public test hosts (`1.1.1.1`, `one.one.one.one`) and to one fixed Google address, partly
  outside the app's own relay, to tell a network problem from a YouTube one;
- Proton Drive on the phone, when the user presses **Connect** or **Check**. **Check Proton Drive** asks for the
  list of the files in the Music folder there (names, sizes, SHA1) and copies, changes and deletes nothing. Before
  each list it opens a connection to `drive-api.proton.me`, sends nothing over it and closes it again, to see whether
  Proton can be reached; sync is being rebuilt and off. From Phase 6 rclone identifies itself to Proton as a third-party client (`--protondrive-app-version`); until then
  it sends rclone's built-in default identification;
- online lookups, behind the **Online lookups** switch (off until the user turns it on; each service has
  a switch of its own under it). Only when the user starts **Enrich songs**, or after a download while
  **Clean up and enrich new downloads** is on (off until the user turns it on):
  - **MusicBrainz** (`https://musicbrainz.org`): the title, artist and length of a song, for its release
    year, album and genre. When the title of a video names another artist than the song has, also that artist and title,
    to find out who it is by. And the public ids of albums and artists MusicBrainz itself answered with;
  - **LRCLIB** (`https://lrclib.net`): the title, artist, album and length of a song, for its lyrics.

  Both also see the device's internet address and the app's name and version, as every web server does.
  No account, no key, no file, no file name, no list of the library. One request at a time per service, no
  redirects, nothing else is asked there. Switching off ends a lookup that is under way;
- from Phases 4 and 5, behind the same switch: AcoustID, Cover Art Archive and iTunes Search.

**Where the answers come from.** Years and albums: MusicBrainz, the open music encyclopedia
(musicbrainz.org), whose core data is in the public domain (CC0). Genres: also MusicBrainz. The names are core data (CC0).
Which genre a song has is worked out from the votes of MusicBrainz' users. Those votes are supplementary data under
CC BY-NC-SA 3.0, as MusicBrainz' own documentation says ("tags (including genre associations)",
`https://musicbrainz.readthedocs.io/en/latest/musicbrainz_database/`). Soundhood asks for them only for the songs the user
looks up, keeps them for at most 180 days in the app's own data on that device, and writes only the resulting genre name
into the user's own file; no votes are in a file, in the library or in this repository, and none are passed on. Lyrics: LRCLIB (lrclib.net), a free
database its users fill; lyrics belong to their authors, and Soundhood keeps them in the user's own library
for the user's own use, with their origin in the file (`[re:lrclib.net]`). The app names both in Settings,
About.

**Genre names.** The app ships the list of genre names of MusicBrainz (`core/src/genres/musicbrainz.txt`), fetched once
on 2 December 2026 from `https://musicbrainz.org/ws/2/genre/all?fmt=txt`. Genre names are core data of MusicBrainz, in
the public domain (CC0). Which broad genre each belongs to (`table.tsv`, `more.tsv`) is Soundhood's own work. No votes
or other data of MusicBrainz are shipped, and the app does not fetch the list.

Nothing else: no analytics, no telemetry, no crash reports, no update pings. The interface loads
nothing from the internet: it uses the system's fonts, and from Phase 1 the bundled Inter typeface.

**Windows' WebView2 runtime.** On Windows the app's window is drawn by Microsoft's WebView2 runtime,
which is part of Windows. Left at its defaults, that runtime contacts Microsoft by itself (a
configuration service, component update checks, proxy auto-detection). Soundhood starts it with
browser flags that switch this traffic off; the flags, and any connection they cannot stop, are
recorded in [DECISIONS](docs/DECISIONS.md) and tracked in [OPEN](docs/OPEN.md). WebView2's crash
handler still runs with every window and, only after a crash, may send a crash report to Microsoft
under Windows' diagnostic data setting; Soundhood itself sends none.

Building Soundhood from source also uses the network: npm and Cargo download their packages, and the
build script and the release workflow download yt-dlp and deno as described above.

## Third-party components

| Component | Role | Where |
|---|---|---|
| yt-dlp | downloads audio from a link | PC: carried in the installer, pinned and verified when the installer is built (Phase 0); fetched and verified on first enable (from Phase 2). Phone: inside youtubedl-android |
| deno | JavaScript runtime yt-dlp needs | PC: as yt-dlp |
| QuickJS | JavaScript runtime yt-dlp needs | phone (inside youtubedl-android) |
| ffmpeg | audio extraction and tagging | PC: the system's own on `PATH`, or the LGPL build of FFmpeg-Builds, pinned and verified, fetched when the user presses Get ffmpeg (LGPL v3). Phone: inside youtubedl-android |
| youtubedl-android | runs yt-dlp on Android | phone |
| rclone | Proton Drive: the login and Check Proton Drive (sync is being rebuilt) | phone |
| WebView2 | draws the window | PC (Windows), part of Windows |
| Tauri, React, SQLite, lofty | the app itself | both |
| Inter | the typeface (from Phase 1) | both (bundled) |

Soundhood's own code is under the MIT licence ([LICENSE](LICENSE)). Each component keeps its own
licence; the About group in Settings names them, and Inter's licence ships with the font
(`app/src/design/fonts/OFL.txt`).
