# Changelog

All notable changes to Soundhood are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

Versions follow merge order: each phase merged to `main` bumps the minor version, whatever the
phase's number, and only Phase 7 sets 1.0.0 ([DEV](docs/DEV.md#versions-and-releases)).

| Version | Phase | Tagged |
|---|---|---|
| 0.3.13 | the right artist for downloads from a channel that is not the band; artist names lead to the artist's songs; Lyrics in the PC's player bar | not tagged yet |
| 0.3.12 | the PC gets ffmpeg by itself; lyrics: a greyed button with Look up lyrics, two lines on the PC, notes in a break | not tagged yet |
| 0.3.11 | Back on the phone goes to the page before | not tagged yet |
| 0.3.10 | the equalizer in the playing song's menu, longer lock screen controls on the phone | not tagged yet |
| 0.3.9 | an equalizer | not tagged yet |
| 0.3.8 | downloads that YouTube refuses wait and go on by themselves, a clearer Settings | not tagged yet |
| 0.3.7 | real genres with lookups, titles and artists of songs from videos | not tagged yet |
| 0.3.6 | playlist covers, folder picker on the phone, Check Proton Drive | not tagged yet |
| 0.3.5 | fix in Enrich songs | not tagged yet |
| 0.3.4 | Enrich songs, after Phase 1 | not tagged yet |
| 0.3.3 | first round of owner requests, after Phase 1 | not tagged yet |
| 0.3.2 | media controls on the phone, after Phase 1 | not tagged yet |
| 0.3.1 | fix after Phase 1 | not tagged yet |
| 0.3.0 | Phase 1: design system and PC/phone parity | not tagged yet |
| 0.2.1 | fix after Phase 0 | v0.2.1, 2026-11-06 (local) |
| 0.2.0 | Phase 0: foundation | v0.2.0, 2026-10-28 (local) |
| 0.1.0 | the app before the rebuild | never tagged |

## [Unreleased]

## [0.3.13]

### Added

- Downloads: a song from a channel that is not the artist gets the right title and artist. With Clean up and enrich new downloads on, MusicBrainz is asked who the song is by. When it has that song by that artist, in that length, title and artist are put right together with the year, album, genre and lyrics: one change, one message ("Corrected to ..."), one Undo. A song the channel's own name has recorded too is left alone, since it may be a cover. When the channel only looks like a singer's who has recorded it ("Juna Vale Music"), the app asks you.
- Downloads: when the artist may be wrong and nothing could settle it, or lookups are off, a message says so, with Check. For one song Check opens its title and artist, filled in with what the video's title says: Save writes them, Cancel leaves the song. For several songs it opens Clean up song files, which lists them under Please check. A playlist link or a queue has one such message.
- The sheet that asks where a download should go has the switch **Clean up and enrich**. It is the same setting as in Settings, for every download from then on. Turning it on also turns on Online lookups and MusicBrainz, and the line under it says what is sent to whom.
- Enrich songs: **Titles and artists**, for the songs from videos that are in the library already. Certain answers are ticked, the rest waits under Please check, and the report says what was corrected, with Undo.
- The artist's name opens the artist's songs: in the player bar of the PC and the tablet, and on the Playing screen of the PC, the tablet and the phone. A song by two artists has two names to press. The cover and the title in the bar still open Playing.
- PC and tablet: the Lyrics button is in the player bar too. It opens Playing with the lyrics in view and closes it again; for a song without lyrics it is greyed and says why.

### Changed

- Settings, Online lookups: Enrich new downloads is now called **Clean up and enrich new downloads**. Whoever had it on has it on.

### Fixed

- Downloads: an artist the app was not certain of was left wrong without a word.
- Downloads: the release year was often not found, because a video has a few seconds of silence or a picture more than its song. Up to 5 seconds are allowed now, when every recording that fits has the same first year.

## [0.3.12]

### Added

- PC: downloads no longer need ffmpeg installed. When the PC has none, Settings, YouTube offers Get ffmpeg (FFmpeg 8.1 under the LGPL, from FFmpeg-Builds on GitHub, 82 MB on Windows), with how far it is and Stop. A download started without it says so first in a bar above the player, with Get ffmpeg and Not now; its link waits in the download queue and goes on once ffmpeg is here. The download is checked against the build the project pins, and the app never fetches it by itself. Get again fetches it once more. With ffmpeg and ffprobe already on PATH nothing changes and nothing is fetched.
- `soundhood-tools fetch-ffmpeg <dir>`: the same fetch from a terminal.
- Playing, a song without lyrics: the Lyrics button is there, greyed, on the phone, the tablet and the PC. A press says why there are none, and **Look up lyrics** asks LRCLIB about this song alone and adds what it finds at once, with Undo, also when Enrich new downloads is off; the button pulses until LRCLIB answers. While Online lookups are off its button opens Settings at them. Lyrics that could not be read are said so, not taken for none.
- PC and tablet: the line being sung and the next show above the title, as on the phone, wherever the lyrics have no column of their own.
- Lyrics: while only music plays (an intro, a solo, an outro), a row of notes is the current line, in the lyrics and in the two lines above the title.

### Changed

- PC: on Windows and Linux on x64, where the app can get ffmpeg, an ffmpeg without ffprobe beside it (or on PATH without ffprobe) no longer counts: yt-dlp needs both, and Get ffmpeg brings both. On macOS and Linux on ARM, where there is nothing to get, ffmpeg alone on PATH still downloads, as before; a download with no ffmpeg at all says to install ffmpeg and ffprobe on PATH.

## [0.3.11]

### Changed

- Phone: the swipe from the edge of the screen (Android's Back) goes back one step instead of leaving the app. It closes a menu, a sheet, the lyrics, Playing or Select mode, clears a search, and then goes to the page before. On the first page, with nothing left to go back to, the app leaves the screen and the music plays on.
- The Back arrow of a list goes to the page you came from: from an artist reached by Go to artist, back to the playlist.

## [0.3.10]

### Added

- The equalizer is also in the three dots menu of the Playing screen, on the phone, the tablet and the PC.

### Changed

- Phone: the controls on the lock screen and in the notifications stay for 2 hours after a pause (they stayed 10 minutes).

## [0.3.9]

### Added

- Equalizer: ten bands, thirteen presets, and your own presets. On the phone it is in Playing, on the PC in the bar at the bottom, and on both in Settings, Sound. When bands are raised the sound is turned down so that it does not crackle (a very loud song may still a little, with strong settings). Off means the music sounds as it is recorded.

## [0.3.8]

### Added

- When YouTube refuses a download (it takes the connection for a robot, often a VPN), a bar above the player says so and stays. The link waits and the download goes on by itself: about 10 seconds after a VPN is turned off, or after 15, 30 and 60 minutes. Try now and Stop are there, and Why? says what helps. A queue waits behind it. Nothing is lost when the app is closed, and nothing else is locked meanwhile.
- A playlist link that was refused half way keeps the songs that came. They join their playlists at once, and the next tries leave them alone: your edits stay, and a song you moved does not come twice.
- Settings: a row of chips on top goes to each group and stays in view.

### Changed

- Settings: each group is a card under a big heading with an icon, with more room between the groups. Clean up song files and Enrich songs have a group of their own, Song tools, near the top; Copy log and View log are in Log.
- YouTube's raw line no longer stands in the message of a refused download. It stays in the log.
- A refused download started directly on the PC is kept in the download queue.

### Fixed

- PC: song names with other letters now come whole in the download lines.
- A link removed from Links waiting while the queue runs is no longer downloaded.
- Queued links go into the folder and playlists chosen last, also when the link was queued again while the queue ran.

## [0.3.7]

### Added

- Clean up song files has a new part, Titles and artists. It finds songs that still have the title of their video, or a channel as their artist, and shows the old title next to the new one. Those it is sure about are ticked; the others wait for you. Titles and extra data are one run with one report and one Undo, and Undo gives back exactly the same files.
- Downloads: a song from a YouTube video gets its own title and artist right away, when that is certain. "Band - Song (Official Video)" by "BandVEVO" becomes "Song" by "Band", and a guest moves into the title. It works for one link, a queue, a playlist link and a shared link. The video's title never shows in the lists, the log says what changed, and Undo last change puts it back.
- Enrich songs looks up genres: one genre per song, from the votes of MusicBrainz's users. Certain answers are ticked, the rest waits under Please check. Enrich new downloads adds the genre too, when it is certain.
- A search field at the top of the Genre list when it is long: type a part of a name, or another common name such as rap, dnb or soundtrack.
- Clean up song files finds genres that are only a list of a video's keywords, and shows the whole text of every one before anything is changed.

### Changed

- The Genre list shows real genres only: at most 25 broad ones, such as Rock, Hip-Hop, or House & Techno. A song tagged Thrash Metal is under Metal. A genre of your own, alone in a song's tag, shows under its own name. Files are not changed by this.
- A real genre you have is never replaced, nor is a list you made yourself. A video's category or list of keywords is replaced, and the row shows all of what goes.
- Downloads no longer write the video's category, keywords or description into the song. The link stays.
- A bracket that names a version, such as "(Official Live Video)" or "(Cover Video)", or that belongs to the title, such as "(Half Full)", stays in the title of a download.
- PC: yt-dlp 2026.11.23.
- The search finds songs by the title shown in the list, not only by file name and artist.
- When MusicBrainz is busy, an album is asked about once in a lookup, and after three that fail the lookup pauses.

### Fixed

- A download that YouTube refuses says so in plain words, with what helps, instead of yt-dlp's own line.
- A tag edit that could not put an old genre back exactly (a number, several values) is refused with a plain reason.
- The open page of an artist goes along when its songs get another artist.
- Phone: one link that fails says "Download failed", and one you cancel says "Download cancelled" and leaves no error.
- The message about enriched downloads, Windows' media overlay and the "Can't play" message show the song's title, not its file name.

## [0.3.6]

### Added

- Playlist covers: give a playlist a picture of your own. Choose one from the device, take one with the phone's camera, pick the cover of any song, or go back to the default mix. "Change cover" is in a playlist's menu, on the PC and the phone. A picture that is not square can be moved until the right part shows. The copy that is kept is small and does not hold where and when a photo was taken; the original is never changed. Each change can be undone.
- Phone: the music folder is chosen with Android's folder picker, in Settings and in the first-launch setup. "Type the path instead" is there for the folders Android does not let you pick (the top of the storage, the Download folder).
- Phone: Settings, Proton Drive has **Check Proton Drive**. It looks at the list of your files on Proton Drive, compares it with the phone and says what is on both, on one side only, or different. It copies and changes nothing.
- PC: a click on the cover, the title or the artist in the player bar opens Playing, and closes it again.

### Changed

- Phone: the old sync is switched off. Sync now, Get new and Send new are gone, and nothing is copied to or from Proton Drive until sync is rebuilt. Your music stays as it is on both sides.
- A new music folder is read before it takes the place of the old one. The folder line says "Reading" meanwhile. Choosing the folder already in use only reads it again and leaves the open list open.
- The PC refuses a music folder whose name ends with a space, as the phone does, and says why.
- The running download's message waits while a list, a menu, or a sheet with buttons at its foot is open, so that it covers none of their buttons. It is back afterwards.
- An undo of playlists that failed or was cut off half way can be run again for the rest. Deleting a playlist and undoing it brings its cover back; a new playlist of an old name starts with the mix.
- Enrich songs: the progress line says it counts the songs to look up.
- Enrich new downloads: a new song always gets its year and album on the phone too.
- Phone: when Proton no longer takes the saved login, Settings shows the login again instead of "connected".

### Fixed

- A music folder that cannot be read (a typing mistake, a card that is out) is no longer saved, and the songs stay. The app says so.
- A slow read (at the start, after a download, after an undo) that ends after another folder was chosen no longer shows the old folder's songs.
- A long folder name wraps instead of running off the screen.

## [0.3.5]

### Fixed

- Enrich songs: the Online lookups switch no longer disappears when it is turned on. It stays in its place, so it can be turned off there again.

## [0.3.4]

### Added

- Enrich songs (Settings, Tools): looks up the release year, album and lyrics your songs lack. It shows what it found and why, and changes nothing until you say so. You can stop, close the sheet, or go on another day. One Undo takes a whole run back.
- Online lookups (Settings): off until you turn it on. It sends a song's title, artist, album and length to musicbrainz.org and lrclib.net, which also see your internet address. Each service has its own switch.
- Enrich new downloads (Settings, Online lookups, off at first): about 11 seconds after a download it adds the year, album and lyrics that are certain. One message per download says what was added, with Undo.
- Lyrics are saved as a small file beside the song (`.lrc` with times, `.txt` without). A lyrics file you already have is never replaced, and lyrics can be added beside a read-only song.
- A year of 1900 or older, or one that has not come yet, counts as missing. The year of a download (the day it was put online) is looked up too and shown under Please check; Enrich new downloads replaces it only when the answer is certain.
- Lyrics on the Playing screen update as soon as they are added or undone.

### Changed

- Editing tags: a title, artist, album, album artist or year that Undo could not put back exactly is not changed, with a plain reason. A year or album the app cannot read whole is left exactly as it is.
- First-launch setup: the Online lookups step says what it finds and what it sends.
- Undo in a message waits for a running download or sync: the message comes back and says why.

### Fixed

- Downloads: a song the app changed shortly before or during a download, or one moved into its folder or put back meanwhile, does not end up in that download's playlists.

## [0.3.3]

### Added

- PC: a double click on a playlist (in the sidebar, on its card or in the search results) opens it and plays it from its first song, with Shuffle as it is set. A single click still only opens it.
- A song's menu starts with Play (Play N songs for a selection).
- Lyrics on the Playing screen, on the PC and the phone: the app reads a `.lrc` file beside the song, else a `.txt`, else the lyrics in its tags. Nothing is looked up online and no file is changed. Lyrics with times follow the song, a tap or click on a line plays from there, and scrolling them yourself pauses the following for a few seconds. Lyrics made by a speech recogniser carry a "Generated" badge.
- A Lyrics button where the lyrics have no column of their own (the phone, small windows): it swaps the artwork for the lyrics and back. The phone also shows the current line and the next under the artwork when there is room.
- Songs can be sorted by date: Newest added, Oldest added, Newest release and Oldest release in the Sort list. Each row then shows the date it is sorted by. The added date is the earliest one the file or the app knows (normally the day it was downloaded). The year comes from the file's tags; a song without one is sorted by the year it was added. Nothing is looked up online.
- Edit tags shows the song's year and the day it was added.
- Genre list in every open list of songs (All songs, a folder, an artist, a playlist): tick one or several genres to see only those songs. Play, Shuffle, Next, Ctrl+A, Select all and Save as playlist then act on what is shown. "Clear" shows every song again, and leaving the list clears it.
- Songs without a genre are together under "No genre yet". Video categories such as "Music" do not count as a genre, and different spellings of one genre (Hip-Hop, hip hop, Hip-Hop/Rap) are one entry.
- Settings, Tools, **Clean up song files**: takes out the extra data downloads leave inside song files (comments with the link, descriptions, web links, the encoder's name, copyright and purchase info, a genre that is only a video category such as "Music", extra pictures, unknown fields). **Check files** only looks; you then choose what goes, read a warning and confirm. Title, artist, album, date, track numbers, front cover, real genres, lyrics, chapters, loudness and gapless info and the sound itself stay exactly as they are. Works on m4a, mp3, FLAC, Ogg and Opus files; the files keep their size. It can be stopped at any time and run again for the rest.
- A clean-up is one change: **Undo this batch** in its report puts every file back byte for byte, and **Last clean-up** offers the same later, also after a restart. A song changed since is left alone and named.

### Changed

- A click or a tap on a song now only chooses it; a double click or a double tap plays it. The same in the search results and in the queue. Enter plays the chosen song, and A, Shift+A, Delete, Ctrl+E and Ctrl+S act on it.
- The selection bar shows in Select mode or when two or more songs are chosen, not for a single one.
- Enter on one chosen song plays it in the order of its list, instead of by itself.
- Playing uses the whole window. On the PC the artwork and the text grow with it, the background reaches both edges, and lyrics fill a column. On the phone the artwork takes the room there is and the buttons sit at the bottom.
- The phone keeps its bottom tabs on Playing; the mini player is hidden there.
- After the update the app reads the years of songs it has never opened, in the background and only once; the list appears as fast as before. On the PC, songs that are only online in the cloud are skipped until they are on the PC.
- A tag edit on the PC keeps the file's creation date.
- The Sort list shows all its choices at once, and a newly sorted list starts at its first songs.
- In an open list, Select is now beside Shuffle. On the phone, Genre and Sort have a row of their own.
- The undo of a clean-up that was cut short (a crash, a file in use) can be run again and does the rest.
- A double tap on a playlist on the phone opens it and plays it.

### Fixed

- Phone: a press on Android's media controls or the headphones while Soundhood was open on screen froze its
  display 10 seconds later (the music went on), until the app was left and opened again. Since 0.3.2.
- PC: the background behind a playlist in the sidebar takes the whole width of the list; long names end in an ellipsis and the list no longer scrolls sideways.
- Songs chosen in a list are no longer acted on by keys pressed on the Playing screen, and Shift+click no longer starts a range from a song clicked in another list.
- Playing is no longer cropped in a small window (760 x 520 and up): the artwork follows the height, long titles wrap, and the buttons stay in reach.
- A window 600 to 719 px wide had no playback buttons on Playing, and a narrow main area on a wide window (with the queue open) showed them twice.
- A release date written as eight digits (20190301, as YouTube downloads have it) gave no year.
- A song that was moved, or deleted and brought back, counted as added that day.
- The phone's sync no longer puts an older list of changes over a newer one: each device sends only its own.
- A date such as 01/03/2019 or 1 Mar 2019 in a song's tags gives a year.

## [0.3.2]

### Added

- Phone: Android's own media controls. While a song is loaded, the lock screen and the notification
  shade show its title, artist, cover and position, with Previous, Play or Pause, Next and a seek bar;
  the buttons of headphones and of a car's Bluetooth work too. They do what the player's own buttons
  do (Previous starts the song again when it is past 3 seconds). No notification permission is needed.
  The controls go away 10 minutes after a pause, when nothing is loaded any more, and when the app is
  swiped away.

### Fixed

- Pause pressed while the next song was still being read was ignored, and the song started anyway. It
  now waits, paused. Previous and seeking no longer act on the song before during that moment.
- A song whose file could not be read left the song before in the player under the new name. The player
  is now empty, and Play tries the file again.
- Next pressed while the playing song's tags were being saved, or its file moved, could bring the old
  song back under the new song's name.

## [0.3.1]

### Fixed

- Phone: with the phone locked, the next song did not start when one ended. It was loaded and waited
  until the phone was unlocked and Play was pressed. Since Android 15 an app may start sound in the
  background only while a media service of its own runs, and Soundhood had none. It now runs one
  while music plays and for 10 minutes after a pause, and keeps the phone awake for the moment
  between two songs. Android may list Soundhood as running in the background while music plays.
  Present since before the rebuild.

## [0.3.0] - Phase 1: design system and PC/phone parity

The whole interface is rebuilt on one design system, the same on the PC and the phone: one set of
parts, colours, type and icons, laid out by the size of the window only. How the app writes to your
files does not change.

### Added

- A design system: colours, type sizes, spacing and motion as tokens (`app/src/design/tokens.css`,
  the only file with raw colours), the Inter typeface bundled with its licence, one icon set drawn for
  Soundhood, and every part the screens are made of, each photographed on its own test page at four
  sizes and with reduced motion, more contrast and 130 % text. [DESIGN](docs/DESIGN.md) specifies them.
- A new app icon on every platform: an aqua hood over three equaliser bars, with a white version for
  the tray and notifications and Android's themed icons.
- The PC gets the phone's structure in three panes: a sidebar (resizable, folds to a rail), the list,
  the queue on the right, and a player bar. Narrower windows switch to a rail, then to the phone
  layout, by width alone.
- A real play queue: Play next, Add to queue, drag to reorder, swipe or press Delete to remove, Save
  as playlist, Clear; Repeat (all, one, off). In the right pane on a wide window, a sheet elsewhere.
- Search in one field: the whole library in groups (songs, artists, playlists, folders) with chips;
  with a list open, it filters that list.
- A menu on every song (Play next, Add to queue, Add to playlist, Go to artist, Edit tags, Delete), the
  same menu for the playing song under the full player's "more" button, and songs dragged onto a
  playlist in the sidebar are added to it.
- The keyboard list in [SHORTCUTS](docs/SHORTCUTS.md), all working on the PC.
- One Settings panel on both devices (Ctrl+comma on the PC): Library, YouTube with a Downloader
  switch, Proton Drive on the phone, Appearance with Text size, Tools with Copy log and View log,
  About, and the hidden Developer group at its bottom.
- On the PC, Download in the sidebar and Ctrl+V anywhere open "Where should this go?"; a running
  download shows its progress at the bottom; a failed one shows why, with Copy log and Retry.
- After a tag edit, a move or a delete, a report that stays until closed, with **Undo this batch**
  (a whole selection comes back together); playlist changes show a message with **Undo**.
- First-launch setup in three short steps for a new install (library, online lookups, YouTube helper);
  an existing install skips it and keeps downloading as before.
- Checks: a contrast check of every colour pair, a phone-beside-PC screenshot grid, the screenshot
  suite on the same test library the app's Test library switch installs, and a by-hand network check
  of the PC app before each release.
- The repository hygiene lint refuses en and em dashes in tracked text files, as characters or as
  HTML entities (vendored `third_party/` code excepted), and names the file and line. The ones
  already there are gone from the code, the docs and the app's own text: a status line now reads
  "Proton sync failed (see the log)", like the app's other "see the log" lines, and the shuffle
  button's tooltip "Shuffle is on; click to play in order".

### Changed

- A click or a tap plays a song on every device; the PC's double-click to play is gone. Ctrl+click and
  Shift+click choose songs with a mouse; Select mode chooses them on touch.
- Song lists show the title and artist from the tags.
- The status line is gone: results, errors and progress appear where they belong (a message with
  Undo, the report, an error row, the download's progress, the log).
- The app's `App.tsx` (3,413 lines) is now a shell, hooks and feature folders; no file is over 600
  lines.

### Fixed

- On the PC, choosing another song before the previous one had started could leave the previous
  song playing while the screen showed the new one.
- The cover of the last song stayed in memory after playback stopped.
- Lists no longer redraw four times a second while a song plays.
- The waiting-link Copy said "Link copied" even when the clipboard refused it.
- Deleting songs checked the song that was playing when the delete started, not the one playing when
  it ran.

- Playlist names in another case or Unicode form. On a disk that keeps "Road Trip" and "road trip"
  apart (Linux, some Android storage), adding to or removing from a playlist typed in another case
  found no playlist and was refused; creating or deleting one did the same. Windows keeps the two
  Unicode forms of a name like "Beyonce" with an accent apart too (a Mac writes one, a keyboard the
  other), so there the same happened for a playlist named on a Mac. Every playlist command now
  finds the playlist in any case or form of its name, and a playlist typed in another case on
  Windows keeps its file's own spelling instead of being renamed to the typed one. A name that
  matches two playlists equally loosely (two that differ only in case, on those disks) is refused
  with both names, never decided by the order the disk lists them, and a playlist's exact name
  always means that playlist. On those disks a legacy `.M3U` is refused as legacy and a `.M3U8` as
  another program's file, where a command used to make a second playlist beside the first or
  answer "changed since". A listed playlist whose file name the app would clean (one ending in a
  dot) is refused plainly instead of being taken for another playlist. "Make playlists from
  folders" makes one playlist of two folders whose names differ only in case or form (one line for
  a file name both hold), instead of failing on the second. Found by the first Linux check run.
- Moves into a folder named in another case or Unicode form. A move into `downloads` beside an
  existing `Downloads` made a second folder on those disks, and on Windows a move into `Beyonce`
  with the accent typed beside a folder named on a Mac did the same; that included a move into the
  track's own folder spelled another way, which on Windows was otherwise refused, after a "not
  applied" journal entry, only for a difference in case. Both pairs clash once synced. A move now
  goes into the folder that is there, on every disk, and a move into the track's own folder in any
  spelling is refused before anything is written down. Two folders that already exist side by side
  stay two folders, so a track can still be moved from one into the other; a name that matches two
  of them equally loosely is refused with both names. A move or rename onto a file name that a
  second file in the folder already has in another case or form (a rename that changes only the
  case included) is refused before anything is written down. Where the disk itself did not see the
  clash (case on those disks, Unicode form on Windows) that refusal used to come only after a "not
  applied" journal entry; no file was touched either way. Renaming a file to another case of its
  own name still works. Downloads do not go through this code yet (open item).
- Crash recovery for a delete into the app's own bin, and for its Undo. On a disk with hard links
  (the developer Test library in the phone app's own storage, not the music on shared storage) a
  track or a playlist goes into that bin, and a track back out, by giving it the new name and then
  removing the old one. A crash between the two left the file under both names: the next start
  closed the delete as not applied and left a hidden second name in the bin, or closed the Undo as
  not applied without putting the track back into its playlists. The next start now finishes
  either one, as it already did for a move: the old name goes and the playlists follow. No file
  was lost either way. Also, a delete made in the last moments of a month and recovered a month or
  more later is now found in the bin, and when a name in the bin cannot be looked at during that
  start (as opposed to not being there), the decision waits for the next start instead of being
  closed. Found by review.
- The Linux check run's Android build: the setup step asked for a package the current Android
  command-line tools no longer have, and stopped. Once past it, the NDK that GitHub restored from
  its cache had no C compiler (a known fault of the NDK setup action), so the build stopped again.
  The NDK now comes from Google's own installer, and its compiler is checked before the build. Only
  GitHub's build was affected, never the app.
- GitHub's draft releases: the Linux AppImage and .deb were built but not attached, because the
  attach step's pattern matched their folders. Each package is now named, and a missing one fails
  the run. This has not run on GitHub yet.

## [0.2.1] - 2026-11-06

### Fixed

- Phone: the seek bar in the player sat at 0:00 with a length of 0:00 and could not be dragged. The
  phone plays a song from the file's bytes, and that route never passed the song's length to the
  player. The length now comes from the player itself, whichever route loaded the song, so the bar
  shows the length, moves with the song and seeks where you tap or drag. Present since before the
  rebuild; a phone test now checks it.

## [0.2.0] - 2026-10-28

Phase 0: foundation. The app looks the same; what changes is how it writes to your files. Everything
below ships in 0.2.0 unless an entry names a later phase. What is not verified yet is in
[OPEN](docs/OPEN.md).

### Added

- "Undo last change": a row in the phone's settings sheet and a button on the PC that name the last
  change made on that device in plain words and take it back as a whole. Deleting or moving several
  selected tracks still counts as one change per track, so Undo brings them back one per press.
- A per-device change journal in `_Soundhood/journal/`: every tag edit, move, delete and playlist
  change made in the app is recorded before the file is touched
  ([LIBRARY_FORMAT](docs/LIBRARY_FORMAT.md#the-journal)). Downloads and phone sync do not go through it
  yet (Phases 2 and 6).
- An app-managed bin on the phone (`_Soundhood/.bin/`), so deletes on the phone can be undone.
- On every start, temp files left by an interrupted write are cleaned up.
- A SQLite index with full-text search replaces the JSON tag cache; "Rebuild index" rebuilds it from
  the files alone.
- Library snapshots: `soundhood-tools manifest` and PowerShell wrappers that take a snapshot and
  compare two in one line ([OWNER_GUIDE](docs/OWNER_GUIDE.md#take-a-library-snapshot-and-compare-two)).
- The fixture library and a hidden developer section ("Test library", "Run self-test", "Rebuild
  index"), opened with 7 taps on the status line on the phone or Ctrl+Alt+Shift+D on the PC. While
  the fixture library is shown, Proton sync is off.
- **Copy log** on the PC, next to Download: it copies the log with the app and device details on top,
  like Copy log on the phone.
- The sidecar manager and `soundhood-tools fetch-sidecars`: fetches the pinned yt-dlp and deno
  releases and verifies them against their published checksums and the pins in the code. In 0.2.0
  the installer still carries yt-dlp and deno, now the pinned, verified versions (the build script
  and the release workflow fetch them before building); from Phase 2 the app fetches them on first
  enable instead and the installer no longer carries them ([LEGAL](LEGAL.md)).
- CI on every pull request, and a tag-triggered release workflow (skeleton until Phase 7).
- Documentation: [DEV](docs/DEV.md), [LIBRARY_FORMAT](docs/LIBRARY_FORMAT.md),
  [TESTING](docs/TESTING.md), [OWNER_GUIDE](docs/OWNER_GUIDE.md), [OWNER_TESTS](docs/OWNER_TESTS.md),
  [OPEN](docs/OPEN.md) and this changelog.

### Changed

- Every write the app makes to a music file or a playlist goes through one write path: journal entry
  first, then a hidden temp copy, verification, an atomic replace, and the commit entry.
- Tag edits change only the fields edited: every other tag, picture and the audio stay byte-for-byte,
  checked twice; a file whose other tags could not be kept exactly (some MP3s, fields with several
  values, playlists another program wrote) is left as it is with a plain reason.
- A file another device changed while the app was writing it, or a file changed in the last few
  seconds, is left alone ("changed since"); a change cut off by a crash is finished on the next start.
- A queued download that fails stops the queue instead of trying the next link.
- Deleting a track on the phone moves it to the app's bin instead of erasing it.
- Whole YouTube channels are refused on the PC and on the phone, by the same rule: a link to a
  channel or one of its tabs, a YouTube Music artist page or a channel's uploads list. Other pages
  with many items (search results, a hashtag) are not capped yet.
- On Windows the WebView2 runtime that draws the window is started with flags that switch off its
  own calls to Microsoft (configuration service, component updates, proxy auto-detection); see
  [DECISIONS](docs/DECISIONS.md).
- The Rust code is a Cargo workspace with a separate `soundhood-core` crate; build output moves to
  `<repo>/target/`.
- Tauri 2.12; the tag library moves to lofty 0.25.
- Every APK installed on the phone is signed with one key, kept outside the repository.
- [LEGAL](LEGAL.md) states the legal framing honestly, documents how the download helper is
  verified, and marks what arrives in later phases.
- Folder rules, screens and keyboard shortcuts rewritten to match the app.

### Removed

- The PC's "Tags ← names" batch button; it returns in Phase 2 as Tidy, with previews and undo.
- Obsolete planning documents (roadmap, UX mapping, UX notes) and the UI template's README.

## [0.1.0] - 2026-10-27

The app as it stood when the rebuild started.

### Added

- A Windows app and an Android app from one Tauri 2, React and Rust codebase.
- Library scan with tags (title, artist, duration); Playlists, Artists and Folders views; sorting;
  multi-select.
- Playlists as `.m3u8` files in `_Playlists/` (a song can be in many); "Make playlists from folders".
- Tag editor; move and delete keep playlists consistent; deletes go to the Recycle Bin on the PC.
- YouTube downloads on the PC (yt-dlp with deno) and on the phone (youtubedl-android behind an in-app
  relay), into a chosen folder and playlists; an optional cookie file on the PC.
- Android share target, a download queue shared between devices, mini and full player, lock-screen
  media controls.
- Proton Drive sync on the phone through rclone.
