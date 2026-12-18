# Screens

The screens as they are in 0.3.0 (Phase 1), so docs, tests and reviews describe the same thing. The
phone and the PC run one UI: the same screens and components, laid out by the width of the window
(the shell), never by the platform. Where the two differ there are only two reasons, and each is
named below:

- **The shell's width.** Under 720 px the **phone** layout, 720 to 1079 px the **tablet** layout,
  1080 px and wider the **desktop** layout ([DESIGN](DESIGN.md#layout)). The phone held upright is
  the phone layout; a PC window 1080 px or wider is the desktop layout, and a narrower PC window
  takes the tablet or phone layout like any other.
- **What the host can do.** The phone app talks to Proton Drive itself (on the PC the Proton Drive
  app mirrors the library; the phone's sync is being rebuilt and off for now), keeps its own bin inside the library (the PC uses the Recycle Bin),
  also takes the music folder as a typed path (for folders Android's picker does not give), updates its
  own download helper and can cancel a download.

Keyboard: [SHORTCUTS](SHORTCUTS.md). Design of every component: [DESIGN](DESIGN.md). Planned screens
are listed at the end.

There is no status line. What you should see now (a result, a refusal, an error) is a toast or a
report; the rest (the scan count, download output, Proton Drive lines) goes to the log, which Settings shows
under Tools.

## The shell

**Phone.** One screen at a time. At the bottom the mini player (while a song is loaded) and four
tabs: Playlists, Artists, Folders and Playing (greyed out until a song is loaded). Each list screen
has its title, a settings button (the gear) and, under the title, the search field, which Tab reaches
before the title's buttons. On the Playing screen the mini player goes and the tabs stay.

**Tablet.** A 72 px rail of icons on the left (Playlists, Artists, Folders, Playing, Download while
the downloader is on, Settings) and the player bar at the bottom. The search field stays under each
screen's title, before the title's buttons in Tab order. Playing is greyed out until a song is loaded,
as on the phone and the desktop.

**Desktop.** The sidebar on the left: the Soundhood wordmark, the search field, Playlists, Artists,
Folders and Playing with their counts (Playing greyed out until a song is loaded), **Download** while
the downloader is on, then "Playlists" with
a new-playlist button and every playlist (the one playing marked with the equaliser), and at the
bottom Settings and the button that folds the sidebar to the rail. Drag its right edge (or use Left
and Right on it) to set its width, 200 to 320 px; the width and the fold are remembered. The main
area in the middle, the queue on the right while it is open, the player bar along the bottom. From
1440 px the main content stops at 1200 px and is centred.

Songs dragged with a mouse from a list onto a playlist in the sidebar are added to it, with a toast
and Undo. Songs the playlist already holds are left out; a drop that adds nothing says so, without
Undo.

**Mini player** (phone). The cover, title and artist, play/pause, next and the queue button, with a
thin progress line on its top edge. A tap or a swipe up opens Playing.

**Player bar** (tablet and desktop). On the left the cover, title and artist, and Add to playlist
(desktop). A click on the cover or the title opens or closes Playing; one on an artist's name opens that artist's
songs in Artists (a song by two artists has two names to click), as Go to artist does. In the middle shuffle, previous, play/pause, next and repeat (off, all, one) over the time
line. On the right, while a song is loaded, the Lyrics button, which opens Playing with the lyrics in view and closes it
again (greyed for a song without any, where a press says why: [Playing](#playing)); the [equalizer](#equalizer) button, the queue button, mute and the volume slider (desktop), and
the button that opens or closes Playing while a song is loaded. On a tablet the times, the volume and Add to playlist are
left out. Play with nothing loaded starts the queue, or else the list on screen.

## Back on the phone

The swipe from the edge of the screen (Android's Back) takes one step: it closes an open list or menu, else the sheet on
top (as its close button does), else the lyrics in Playing, else Playing, else Select mode, else it clears a search on a
tab, else it goes to the page before, as the Back arrow of a list does. Each page comes once, and a list that is gone is
left out. The open tab pressed again closes what was opened in it. With nothing left the app leaves the screen and the music
plays on. In the first-launch setup it does that at once. The keyboard closes first (Android does that itself).

## Playlists

A card per playlist file: the cover you chose for it ([Playlist cover](#playlist-cover)), else the default
mix: a mosaic of its first four different covers (one cover when it has fewer,
the playlist icon when it has none); the name, and "N songs, length". The playlist the music was
started from is aqua, with the equaliser. A tap or click opens it; a double tap or a double click opens
it and plays it from its first song, with Shuffle as it is set (the same on a playlist in the sidebar
and in the search results). The second press does only that: it presses nothing on the opened list. Its "more" menu holds Play, Shuffle, Change cover and Delete playlist. The header has **New playlist** (a plus button on narrower shells, a labelled
button on the desktop) while a library is open; the desktop also shows the count.

With no library yet the screen says so, with **Open Settings**. With a library but no playlist files,
**Make playlists from folders** makes one playlist per folder; nothing moves on disk.

## Artists and Folders

**Artists** lists every artist named in a tag (a collaboration counts under each name) with a round
cover from one of their songs and their song count; songs without an artist tag are together under
"No artist", last. **Folders** lists where the files are stored: "All songs" first, then each
first-level folder ("Library folder" for files at the top of the library) with its song count. A tap
or click (or Enter) opens the songs. Both lists draw only the rows in view, so a long library stays
quick.

## An open list

A playlist, an artist, a folder or All songs, opened from its screen, the sidebar, a search result or
a song's "Go to artist".

**Header.** Back (narrower shells; the desktop moves on from the sidebar; it goes to the page you came from, see
[Back](#back-on-the-phone)), the title, "N songs,
length" (of the songs shown, so it follows the genres; "N found" while the search field filters it), and
"Test library" while the test library is shown. A playlist has a "more" menu with Change cover and
Delete playlist; the phone also has the gear. Under the header: **Play**, **Shuffle** and **Select**, then the **Genre** list
(below) and the sort order (Natural order, Title A to Z, Title Z to A, Artist A to
Z, Longest first, Shortest first, Newest added, Oldest added, Newest release, Oldest release;
remembered). On the phone the two lists have a row of their own. A release order goes by the year a song came out (from its tags); a song
without one goes by the year it was added. Songs with the same date follow by the day they were added,
then by title. A new order starts at its first songs.

**Genre.** The genres of this list's songs, each with how many songs have it, the most songs first (then
A to Z), and "No genre yet" last, for the songs without one. There are at most 25 broad genres (Rock, Hip-Hop, House &
Techno, ...): a song with a finer one in its tag, such as Thrash Metal, is under Metal. With more than 8 entries a
**search field** sits on top: type a part of a name ("hip hop" finds Hip-Hop), or how another common name begins ("rap"
finds Hip-Hop, "dnb" Drum & Bass and Dubstep), and only the entries that match show. It
does not take the focus by itself, so the phone's keyboard stays away until you tap it, and its **Done** puts it away without
ticking anything; with a keyboard, just type, and Enter ticks the first match or the one the arrows came to.
Tick one or several: the list shows the
songs with any of them, and everything that acts on the list takes those songs only: Play, Shuffle, a
song played from it, Next and the queue ("Next from All songs (Rock)"), Ctrl+A, Select all, and so
Ctrl+S and Add to playlist. It goes together with the search field (the counts are then those of the
songs found) and with the sort; a playlist keeps its own order. The button reads "All genres", the one
genre, or "2 chosen"; **Clear**, beside it while something is ticked, shows every song again. The choice
stays while Playing, Settings or a sheet is open and is gone once the list is left (Back, a tab, another
list); it is never saved. A saved playlist is a fixed list of the songs shown then. Genres come from the
songs' tags ([LIBRARY_FORMAT](LIBRARY_FORMAT.md#genres)), and no file is changed: spellings of one genre are one
entry; a video category such as "Music", an artist, an album or a keyword is no genre. A genre of your own, alone in its
tag, shows under its own name. A list in which no song has a genre says "No genres yet" in
its place. Genres read in the background appear by themselves, as years do.

**Rows.** The cover, title over artist, the folder (desktop), the length and a "more" button (shown
on hover with a mouse, always on touch). In a list sorted by date each row shows the date it is sorted
by, in the folder's place on the desktop and at the end of the artist's line on narrower shells: the
day it was added ("3 Nov 2026", the device's own day), or the year it came out ("Added 2024" for a
song sorted by the year it was added). Years the app reads in the background after a start (see
[LIBRARY_FORMAT](LIBRARY_FORMAT.md#rows-read-later)) appear by themselves (in a list sorted by release all at once,
when the last one is read, so that it does not jump); the selection and the place in the
list stay. The playing song has an aqua bar beside its cover (in the
row's left margin) and an aqua title with the equaliser. **A tap or a click chooses the song** (that one
alone, at once, in the aqua wash) and **a double tap or a double click plays it**, on every device. The
list it plays from becomes what Next and Previous step through, in the order shown (its sort, and
the search field's filter while the list is open). With a mouse, **Ctrl+click** and **Shift+click**
choose more songs (one more, or a range). Enter plays what is chosen, and the keys act on it
([SHORTCUTS](SHORTCUTS.md)). One song chosen shows no selection bar, so the list does not move between
the two presses; opening another screen drops the choice.

**Select mode** (Select, on any device): a tap or click ticks a row beside the others (Shift+click
ticks a range), and nothing plays. The selection bar shows the close button, the count, Select all (or Select none), and
the actions: **Add to playlist**, **Edit tags** (one song), **Remove from** the open playlist (on a
playlist's list, disabled until a chosen song is in it; its own icon, the list with a minus), and
under "More actions" **Move to folder** (while a folder or All songs is open, the storage views),
**Play next** (on an artist's list) and **Delete**. On the desktop the bar sits above the list with
all of these. On narrower shells it takes the header's place and keeps four buttons: close, the two
actions the open list is for, which stay in place whatever is chosen (a playlist: Add to playlist
and Remove from; a folder or All songs: Add to playlist and Move to folder; an artist: Add to
playlist and Play next), and More actions, which then also holds Select all, Edit tags and the other
actions (the shell's width). The close button or Esc leaves Select mode. Two or more songs chosen
with Ctrl+click or Shift+click show the same bar.

**The row menu.** Opened by the "more" button, a right click, a long press on touch, or the menu key
(or Shift+F10) on a row. It acts on the row's song, or on the whole selection when the row is part of
it: **Play**, **Play next**, **Add to queue**, **Add to playlist**, **Go to artist** and **Edit tags**
(one song), **Remove from** the open playlist (when it holds them), **Delete**. Play is there for a
screen reader too: its double tap reaches the app as a single one, which only chooses the song.

Empty lists say why: "This playlist is empty" (pick songs in any list with Select, then Add to
playlist), "Nothing matches" while filtering (by the chosen genres with **Clear genres**), "No songs
here" otherwise.

## Search

Typing in the search field (the sidebar on the desktop, under the title elsewhere; Ctrl+K or / with
a keyboard) shows the **Search** screen while no list is open: "N results for <text>", chips **All,
Songs, Artists, Playlists, Folders**, and the results in groups (Artists, Songs, Playlists, Folders).
A result matches when its name holds every word typed, ignoring case and accents; songs match on
title, artist and file name. Under All each group shows its first few (five songs, three of the
rest) and "Show all N", which picks that group's chip. A song plays in the order of the whole
library; any other result opens its list, the field empties, and Back returns to the search
(narrower shells). Esc clears the field; in an empty field it closes Playing (the focus then on the
heading of the screen under it), else it puts the focus on the screen's heading, and Select mode and
the songs chosen stay.

**Filtering an open list.** While a list is open the same field filters it ("Search in <list>"),
together with its Genre list, and a song played from it plays on through the songs that match.

## Playing

**Phone.** The full player fills the screen above the tabs, with Playing the current one: a close
button and "Playing from" with the list's kind and name, the artwork as large as the room allows, the
title (two lines at most) and the artist (a tap on a name opens that artist's songs, and Back returns to Playing), the time line with its times, shuffle, previous, the large
play/pause, next and repeat, then the queue button, Lyrics (greyed when the song has none), the [equalizer](#equalizer), Add to playlist and
a "more" menu for the playing song: Add to playlist, Go to artist (which leaves the player for the
artist's songs), Edit tags, Equalizer (which opens its sheet) and Delete song: the row menu's items less the ones about the queue and the
open playlist, and the equalizer. The background runs from a dark tint of the cover into the canvas. It opens from the mini
player or the Playing tab (a second tap on the mini player within 0.4 s presses nothing), and closes with the close button, a swipe down or Esc, sliding back down; a
tab leaves it for that tab's screen. On a very low screen (split screen) it scrolls.

**Tablet and desktop.** Playing fills the main area, its background from edge to edge: the artwork
beside "Playing from" with the list's kind and name, worded as on the phone, the title in large type,
the artist (a click or tap on a name opens that artist's songs, on the phone too), its facts (length, format, folder, and its place in the queue, "4 of 12"), and the queue,
Lyrics (where the lyrics have no column of their own; greyed for a song without any), Add to playlist and "more"
buttons, in the middle and growing with the area. In an area higher than
wide (a tablet held upright, or a small window with the queue open) the text is under the artwork. The
transport and the time line stay in the player bar. It opens from the player bar's open button, a click
on the cover or the title in the bar, Playing in the sidebar or the rail, or 4 on the keyboard, and
closes with the player bar's button, the cover or the title again, Esc, or any other screen.

**Lyrics.** The song's own: a `.lrc` file beside it, else a `.txt`, else the lyrics in its tags
([LIBRARY_FORMAT](LIBRARY_FORMAT.md#lyrics)). Nothing is looked up by itself here; [Enrich songs](#enrich-songs) adds
missing ones, and so does the Lyrics button of a song without any (below), and they show at once. Lyrics with times
follow the song: the current line is bright and stays about a third from the top, and a tap or click on a line plays from
there. Scroll them yourself and they wait; a few seconds later they follow again. Before the first line,
also when the song starts again, they are at their top. Lines with the same time (a line and its
translation) are bright together. A line of a right to left language starts from the right. Lyrics without
times are plain text to scroll. A "Generated" badge marks lyrics a speech recogniser wrote.

- **Breaks.** Where only music plays, a row of notes is the current line, bright and placed like one, as in other
  players; a screen reader reads it as "Music", and a tap or click plays from where the break starts. Before the
  first line when it starts 5 seconds in or later, between two lines that start 12 seconds apart or more (from 7
  seconds after the first, as a line is rarely sung longer), after the last line when the song goes on 12 seconds or
  more after it, and where the file has an empty line (from that line on), each only when it lasts 5 seconds or
  more. The rows of notes are always there, dim until their time, so the lines never move.
- On the PC and the tablet, where there is room, they are a column beside the artwork and the text (or
  below both, in an area higher than wide) that fills the height.
- In a small window and on the phone the **Lyrics** button swaps the artwork for them and back; it
  stays that way from song to song until Playing closes.
- The phone also shows the current line and the next under the artwork when it is high enough (not at
  360 x 640), without their translations; a tap on them opens the lyrics. The PC and the tablet show them too, on
  top of the text, wherever the lyrics have no column and are not open. In a break the first of them is the row of
  notes. A click or tap on them leaves the focus where it was; Enter on them gives it to the Lyrics button, which closes
  the lyrics again.
- **A song without lyrics** shows no box and the **Lyrics** button greyed, on every size (where songs with lyrics
  have their column too). A press says why in a message: there is no lyrics file beside the song and none in its tags,
  and, when a lookup found none before, that LRCLIB had none. Its one action is **Look up lyrics**, or **Settings**
  while Online lookups or LRCLIB are off, which opens Settings at Online lookups. Look up lyrics asks LRCLIB about this
  song alone (also when an earlier lookup found none), whether Clean up and enrich new downloads is on or not. Lyrics it finds are
  written beside the song at once, as one change, and a message says so with Undo ("Added to Paper Bloom: lyrics");
  they show at once. Otherwise a message says what happened: LRCLIB has no lyrics for the song, no internet
  connection, Enrich songs is looking up songs, or what else is being written (try again when it is over). Nothing is
  looked up for the made-up songs of the test library. Until LRCLIB answers, which can take a few seconds, the button
  of the song being looked up is out of the grey and its icon pulses (it stands still with reduced motion), and a
  screen reader hears "Looking up lyrics for this song"; one song is looked up at a time, and a press meanwhile says
  which (for another song: "Not looked up: the lyrics of Lunar Comets are being looked up. Try again when that is
  done.").
- Lyrics the app **could not read** (the song is gone, or not in the library) are not taken for none: the button is
  greyed, and a press says "The lyrics of ... could not be read.", with nothing to look up (the log has why).
- In the moment after the song changes, while its lyrics are being read, the button keeps its place as it was (the row
  does not move), and a press says they are still being read.

## The queue

What plays next: **Now playing** at the top, then **Next in queue** (songs added with Play next or Add
to queue, in that order) and **Next from <list>** (the rest of the list the song was started from).
With nothing added it says that songs added with Play next or Add to queue show there.

**Where it shows.** On a desktop shell at least 600 px tall it is the right pane, opened and closed
by the player bar's queue button or Q, with a "Hide the queue" button on its heading; open or closed
is remembered. Opened by a click on the queue button, the pane takes the focus itself; closed by a
click, the focus goes to the screen's heading, so Space plays and pauses and never toggles it. Everywhere else (the phone, the tablet, a short window) it is a sheet over the screen,
opened by the queue button of the mini player, the player bar or the full player.

**What it does.** A tap or a click picks a row (a highlight); a double tap, a double click or Enter
plays it. A screen reader's double tap, which reaches the app as a single one, plays it too. Rows reorder by dragging the handle with a
mouse, a long press on touch, or Alt+Up and Alt+Down. A swipe left, Delete or X takes a row out, with
a toast and Undo. **Save as playlist** makes a new playlist of the songs in the queue. **Clear** asks
first and keeps the playing song (Ctrl+L asks in a small sheet). The queue lives in memory and is not
journaled; playlists are files and are.

## Settings

One settings sheet on every device: a bottom sheet on the phone, a centred dialog on wider shells. It
opens from the gear (phone), Settings in the sidebar or the rail, Ctrl+comma, and the Settings button
of the "downloader is off" toast; the Settings button of a message about a song without lyrics opens it at
Online lookups, as that group's chip does. Groups appear only with rows that work in this version, in this
order:

- **Library.** Music folder: its path with **Choose** (or **Change**), which opens the folder picker
  ([below](#choosing-the-music-folder)). With a library open: **Rescan** (reads the folder
  again, changes nothing), **Make playlists from folders**, and **Undo last change** with the change
  named in plain words beside it ("Nothing to undo" otherwise). Undo waits while a download or a
  Proton Drive check runs.
- **Sound.** **Equalizer**: its help line says Off or the preset's name. The row opens [the equalizer](#equalizer), the switch
  on its right turns it on and off.
- **YouTube.** The **Downloader** switch. While it is off the rest of the group, the sidebar's and
  the rail's Download item, Ctrl+V and shared links are all off; a link that arrives anyway gets a
  toast saying where to turn it on. While it is on: the last failed download as an error row (Copy
  log, Retry), or the one that waits because [YouTube refused it](#when-youtube-refuses-a-download); **Download a link** (a field, **Add** and **Paste**, both opening "Where should this
  go?"); with links waiting, **Download queue (N)** and **Links waiting** (a sub-sheet: each link with
  the folder and playlists it goes into, Copy and Remove, and Download queue). On the phone also the
  **Download helper** (the yt-dlp version, **Update**) and **Network check**; the PC's helper comes with
  the installer. On the PC also **ffmpeg**, whose help line says where it comes from, asked of the host
  each time the row shows (nothing leaves the PC for that): "On this PC: ffmpeg and ffprobe are on PATH.
  Nothing to get." (no button); "Got by Soundhood: FFmpeg 8.1 (LGPL) from FFmpeg-Builds on GitHub" with
  **Get again** (the same pinned build once more); with none, "Downloads need it to make song files,
  and this PC has none. FFmpeg 8.1 (LGPL) from FFmpeg-Builds on GitHub, 82 MB." with **Get ffmpeg**;
  with ffmpeg on `PATH` and no ffprobe, "On this PC: ffmpeg is on PATH, but ffprobe, which downloads need
  too, is not. FFmpeg 8.1 (LGPL) from FFmpeg-Builds on GitHub, 82 MB." with **Get ffmpeg**.
  While it is fetched, "Getting it: 32 of 82 MB" (then "Unpacking") with **Stop**; a fetch that failed
  says "Could not get it:" and why, with **Try again**; a stopped one says "Stopped. Nothing was
  installed." in a toast; one that worked, "ffmpeg is ready". Get and Get again wait while a download
  runs. Where Soundhood has no build to get (macOS, Linux on ARM) the line says to install ffmpeg and
  ffprobe on `PATH`, with no button; with ffmpeg alone there, "On this PC: ffmpeg is on PATH, but ffprobe
  is not. Downloads try without it. Install ffprobe so that it is on PATH too." See
  [When ffmpeg is missing](#when-ffmpeg-is-missing).
- **Online lookups.** The **Online lookups** switch (off until the user turns it on), with what leaves the device in
  one sentence. While it is on: **MusicBrainz** and **LRCLIB** (on, each can be switched off) and **Clean up and
  enrich new downloads** (off): after a download it looks the song up, puts a wrong title and artist right, and adds the
  year, album, genre and lyrics, when the answer is certain. The download sheet has the same switch. Switching off ends a lookup that is under way. While the main switch is off the others are not
  shown and keep what they were.
- **Proton Drive** (phone only). The sync engine's state, then the login (email, a password used once
  and never stored, a 2FA code, **Connect**), or once connected the account with **Disconnect**, the line
  "Sync is being rebuilt. Nothing is copied for now." and **Check Proton Drive** ([below](#check-proton-drive)).
  A failed login or check shows an error row with Copy log and Retry.
- **Appearance.** **Text size**: 100 %, 115 % or 130 %, for every screen on this device; rows grow with
  the text. **Show the queue beside the list** (a switch) where the right pane fits, a desktop window
  at least 600 px tall (the shell's width and height): the same as the player bar's queue button or Q.
- **Tools.** **Copy log** (the log with the app and device details on top, and the change lines the
  screen does not show) and **View log**, whose help line is the newest line of the log. View log opens
  the log in a sub-sheet, newest line in view, with **Clear log** and **Copy log**. **Clean up song
  files** and **Enrich songs** open their sheets ([below](#clean-up-song-files)); while a lookup runs the row of
  Enrich songs says how far it is.
- **About.** "Soundhood" with the version, the typeface (Inter, SIL Open Font License 1.1), the
  licences, and where song details, genres and lyrics come from.
- **Developer**, hidden at the bottom. On the phone, tap the version row in About 7 times in a row
  (each tap within 1.5 s of the last); on the PC press Ctrl+Alt+Shift+D. The same gesture hides it
  again, a toast says which, and the app remembers. It holds **Test library** (a switch), **Run
  self-test** and **Rebuild index** ([TESTING](TESTING.md#device-runs-with-the-fixture-root)).

## Choosing the music folder

**Choose** or **Change** in Settings, **Choose folder** or **Choose another folder** in the first-launch setup.
On the PC it opens the system's folder picker, on the phone Android's own, open at the folder in use (the
standard Music folder when there is none). A folder that is taken is read first ("Reading" and its path, in the
folder's line), and takes the place of the one in use once it could be read; only then it is remembered. One that
cannot be read, picked or typed, changes nothing: "Can't read that folder. Your music folder was not changed.", in a
toast. Choosing again while a folder is read is possible: the last one counts. The folder already in
use is only read again, and the open list stays open. A picker closed without a choice changes nothing and says
nothing; a second press while it is open does nothing. A folder whose name ends with a space is refused, with its
reason.

On the phone:

- Without access to all files Android's screen for it opens first. Back from it with the access on, the
  picker opens by itself; without it a toast says so.
- Only a folder that is stored on the phone is taken: its storage, an SD card, the Documents folder. A cloud
  app's folder (Proton Drive's among them), a USB device or another profile is refused with "Soundhood can only
  use a folder that is stored on this phone.", in a toast. A folder that is gone and one that cannot be read are
  refused too, each with its reason.
- **Type the path instead** shows a path field with **Use**, hidden until asked for, because Android does not
  let its picker give the top of the storage or the Download folder (the line under the field says so). It
  opens by itself, with the keyboard in it and the reason as that line, when only the path can work: the phone
  has no folder picker, the picker cannot say where the folder is, or the top of the storage was picked. The field
  holds the folder in use, also after another one was picked. `/sdcard` and `/storage/emulated/0` count as one
  name.

Choosing a folder while something runs: a download goes on into the folder it started for and joins no playlist of
the new one, a Proton Drive check goes on with the folder it started for, a clean-up or a write of Enrich songs ends in the
folder it started in, and a lookup over the old folder stops (what it found is kept).

## Downloads

A link arrives in one of four ways: **Ctrl+V** anywhere outside a text field, the **Download** item of
the sidebar or the rail (an empty link field, with the focus in it), **Add** or **Paste** in Settings,
or a link shared to the phone app. Each opens **Where should this go?**: the link, the folder it lands
in (a list of the folders and "New folder", whose name is checked before anything is made), the
playlists every file it brings joins (a list that opens over the sheet and shows every playlist,
however many: it scrolls inside when they do not all fit), the switch **Clean up and enrich**, and **Cancel**, **Queue** and
**Download**. The folder and
playlists start from the remembered choice, which each Download on the PC updates. Opened from
Settings it comes over Settings, which dims under its backdrop (one dialog reads as open at a time)
and is back when it closes. A list or menu that is open when a link arrives closes first, so nothing
floats over the sheet. A link shared to the phone while the first-launch setup is up waits, and the
sheet opens when the setup closes (never under it).

- **Clean up and enrich** is the setting **Clean up and enrich new downloads** itself (Settings, Online lookups), where a
  download starts. It shows on when both that setting and Online lookups are on. Turned on, it turns on the setting,
  and Online lookups and MusicBrainz when they were off; the line under it says so before, with what is sent and to whom.
  On while MusicBrainz is off in Settings, the line says that titles and artists are not checked.
  Turned off, it turns only the setting off. It applies at once, also when the sheet is cancelled, to every download from
  then on.
- **Download** on the PC starts at once and remembers the folder and playlists for the next link; on
  the phone the link is queued first and leaves the queue once it has downloaded.
- **Queue** keeps the link for later, here or on the other device (the queue file travels with the
  music folder). Download queue runs the waiting links one after another.
- **While it runs** a toast stays: "Downloading 2 of 5: 45% (12 s)" with a purple progress line, and
  **Cancel** on the phone (the PC host cannot cancel yet). While a sheet with buttons at its foot, a list or a menu is
  open it waits, so that it lies over none of their controls. When it ends a toast says what arrived
  ("Downloaded 1 and added to 1 playlist"), and which playlist refused the song if one did ("Downloaded
  1 and added to 1 playlist. Not added to Late Night: file in use"; the others still get it). Cancel
  and Retry, like every toast action, ignore a press
  within 400 ms of their toast coming or changing, so a double tap never cancels the download its
  first tap retried, nor retries the one it cancelled. One download runs at a time, on the PC and
  the phone: its songs join its own playlists only, and Undo last change waits until they have.
- **Titles.** YouTube often says nothing about the song itself, so the file gets the video's title ("Band - Song") and
  the channel as its artist ("BandVEVO"). When a download has ended, and before its songs are listed, filed or looked up, the
  title and the artist that are certain are put right ([Titles](LIBRARY_FORMAT.md#titles)); the list never shows the raw
  ones. That holds for one link, each link of a queue, a playlist link and a link shared to the phone, and for the songs
  that came with a download that ended with an error (a playlist link with one video that is gone). While a download runs
  its songs are in no list, also when the folder is read again (an undo, another folder and back); they come with its end.
  When the titles of many songs take a while, a toast says "Putting the titles right". A file another program holds (a sync
  client) is tried again a few times in the next seconds. If the app is closed, or ended by the phone, while a download runs,
  the songs that had come are in the lists at the next start with their raw titles, and the clean-up offers the right ones.
  It is part of downloading: no setting, no network, no question. The log has one line per song ("Title: Glass - Salt
  Harbour is now Glass"); the log of a queue goes on from link to link. Undo last change has it, and what was undone is not
  changed by itself again. What is not certain is not changed, and [said](#an-artist-that-may-be-wrong) when the
  artist may be another one. Trouble with it never
  fails the download. File names keep the video's title; the lists, the player, what it plays and the messages of downloads show
  the song's title. Where a file itself is meant (Delete, Move, the rows of a report that was skipped or undone) its name is
  shown. The video's description is not written into the song; its link is. A link that is downloaded again writes the
  video's title, artist and date into the song that is there, and they are put right again.
- **Failures.** A download that fails gives a toast with Retry ("Download failed: ...") and the error row in Settings,
  YouTube. One that was cancelled says "Download cancelled" and leaves no error. A queue stops at the first failure ("Queue stopped: ...") and that link stays queued. Its
  Retry downloads that link alone; then a toast says how many links still wait ("2 links still
  waiting in the queue") until Download queue runs them. A Retry pressed while another download runs
  starts nothing: its error row stays, and a toast says "Not retried: a download is running", with
  Retry.
  Whole channels are refused (a toast, or in the sheet a "Not taken" row with the reason), and so is
  a download before a music folder is chosen. A queued run that meets such a link stops there, and a
  toast says how many links still wait.
- **YouTube refuses** a download: no failure, it waits ([below](#when-youtube-refuses-a-download)).
- **The PC has no ffmpeg**: nothing runs, no failure; the link waits for it ([below](#when-ffmpeg-is-missing)).
- **Clean up and enrich new downloads** (Settings, Online lookups, and the switch in the sheet above). Once a download's songs
  are filed they are looked up in the background. A title and an artist that came from the video are put right when
  MusicBrainz has that song by that artist, and the year, album, genre and lyrics the songs lack are added, all only when
  the answer is certain: one change per download, and one toast that says what, with Undo for all of it. The names come
  first ('Corrected to "Reed" by Salt Harbour, added year 1998, album Sea Glass'); without them it is "Added to Paper Bloom:
  year 1998, album Sea Glass, genre Rock, lyrics", with the song's title; for several songs "Enriched 3 songs: corrected 2 artists,
  added ...". The lists, the player and the queue show the new names at once, and the log says what they were. The download never waits for it and never fails because of it; nothing is said when it is off, offline, or
  nothing certain was found. What was found is written about 11 seconds after the download, in a moment when no download,
  Proton Drive check, undo or other write goes (in a queue, between two links). A download pressed meanwhile starts right after. A song
  that plays gets its lyrics then and the rest, in the same change, when another song plays. Undo pressed while a download
  or a Proton Drive check runs: the toast comes back and says so. What was undone is not added by itself again.

### An artist that may be wrong

A video's title may name another artist than the channel it is on. When that is not certain nothing is changed, and the app
says so once: 'The artist of "Salt Harbour - Reed" may be wrong: Some Uploads', with **Check**; for several songs "2 new songs
may have the wrong artist", with **Check**.

- **When.** With Clean up and enrich new downloads off, or Online lookups off: right after the download's own message. With it on: once the lookup
  has answered, and only for the songs it did not settle. A song it can put right is not mentioned, nor one whose channel
  turns out to be the artist. A lookup that fails, has no internet, or is switched off while it runs settles nothing, so
  those songs are said too.
- **Check, one song** opens [Edit tags](#dialogs) with the title and the artist the video's title suggests, and a
  line that says they are suggestions, with what the song has now. **Save** writes them, with the usual report and Undo.
  **Cancel** leaves the song as it is.
- **Check, several songs** opens [Clean up song files](#clean-up-song-files) over Settings and checks the files at once; the
  songs are under "Please check", unticked. Ticks set by hand in an earlier check that was closed stay.
- **One message.** A playlist link has one for all its songs, and so has a queue, a few seconds after its last link. It never
  takes the place of the message of the download, nor of the Undo of what was added. The log has one line per song ("To check: ...").
  A song that is gone or has another artist by then is not mentioned.

### When YouTube refuses a download

YouTube sometimes takes a connection for a robot and turns its downloads away, often the address of a VPN that many people
share. It comes and goes. Then nothing has failed: the link waits and is tried again. No other error is taken for it (no
network, a private or removed video), nor a title that holds such words.

- **The notice.** A bar above the player stays, on the PC and the phone, on every screen: **YouTube refused the download**.
  With a VPN on: "Your VPN is on, and YouTube often refuses VPN addresses. Turn it off and the download goes on by itself, or
  wait: next try in 15 minutes." (On the phone "A VPN or an app like one is on": Android counts some ad blockers and
  firewalls too.) With it off, or when the app cannot tell: "YouTube is refusing this connection for now. Next
  try in 15 minutes." When a VPN was on and the app can no longer tell, also "VPN off? Press Try now." The minutes count
  down. **Try now**, **Stop** and **Why?**. It covers no song and no button, and sheets lie over it; refused while one is open,
  a toast over the sheet says that the download waits, with **Why?**. Settings shows the same as an error row with Copy log,
  and so does Links waiting, where the link says it too. On the phone its text is one line in the full player and while the
  search field has the focus. yt-dlp's own lines are in the log.
- **When it goes on.** When a VPN that was on has been off for 9 to 13 seconds (off for some seconds, as when it connects
  again or goes to another country, is not enough; meanwhile the notice says "The VPN is off. The download goes on in a few
  seconds."), after 15, then 30, then 60 minutes, or with Try now. At most three tries by itself; Try now does not
  count and leaves the wait as long as it was. Then **YouTube still refuses**, "Try again later.", with **Retry** and **Close**.
  A try by itself that meets no internet, as right after the PC woke up, waits on: "No internet just now. Next try in 2
  minutes." It counts as one of the three. After Try now, no internet is an error as always.
- **The link** is in the download queue meanwhile, with its folder and playlists, also one that Download on the PC started
  without it. A try goes into the folder and the playlists the queue has for the link at that moment, so one queued again for
  another folder goes there; queued again while a try runs that then works, the newer entry stays. The rest of a queue that ran
  waits behind it and goes on after it. **Stop** leaves all of them in the queue.
  Closing the app too: at the next start nothing waits and nothing starts by itself.
- **A playlist link that was half done.** The songs that came are in their folder and join the chosen playlists at once, and
  the next tries leave them alone: what you change on them while it waits stays, and one you move does not come a second time. A
  playlist chosen later gets them too. Into another folder, or asked for anew with Download, all of it comes. A half done link of another
  site is not tried again by itself. After the app was closed, nothing is known of what had come.
- **What is pressed while a link waits.** Download for another link, Download queue and the Retry of another link all mean
  Try now: the link that waits is tried first, what was pressed comes after it. Queue only keeps the link. Removing the link
  that waits ends the wait (a toast says how many links behind it are left in the queue), and so do switching the downloader
  off and opening another music folder, which also ends "YouTube still refuses". A download that is refused and cannot wait is
  an error row with Retry and Why?, and its link is in the queue unless you took it out.
- **Nothing is locked.** Undo, edits, the clean-up, Enrich songs and the check of Proton Drive work as always. A try that meets
  work that has to be alone, or the phone's downloader being updated, starts when that is over ("next try when other work is
  done").
- **Why?** opens a small help: what happens, and what helps: turn the VPN off for the download; choose another country; let
  the VPN leave out only the downloader (on the PC with its full path and **Copy**, on the phone the Soundhood app), with
  what that means; or wait. With the VPN off, waiting comes first. An old downloader can be refused too: on the phone
  **Update** is there.

### When ffmpeg is missing

On the PC a download needs ffmpeg and ffprobe, which turn what yt-dlp gets into a song file. The app looks for them in its own
folder (what Get ffmpeg fetched), beside itself, then on `PATH`. When none has both, a download from a link (Download, the queue,
a Retry) is turned away before yt-dlp runs. Only where Soundhood has no build to get (macOS, Linux on ARM) does ffmpeg alone on
`PATH` go on, as before, with a line in the log that ffprobe is not there. Nothing has failed and nothing is fetched by itself:

- **The notice.** The bar above the player (the one a refused download uses; this one comes first): **This PC needs ffmpeg
  first**, "Downloads need ffmpeg to make song files, and this PC has none. Get FFmpeg 8.1 (LGPL) from FFmpeg-Builds on
  GitHub, 82 MB. The link waits in the download queue. It goes on once ffmpeg is here.", with **Get ffmpeg** and **Not now**.
  With ffmpeg alone on `PATH` the first sentence is "Downloads need ffprobe, which comes with ffmpeg, and this PC has ffmpeg
  alone."
  While it is fetched: **Getting ffmpeg**, "32 of 82 MB, from FFmpeg-Builds on GitHub. The link waits in the download
  queue.", with **Stop**. A fetch that failed: **Could not get ffmpeg**, why, with **Try again** and **Close**. Where Soundhood
  has no build to get, it says to install ffmpeg and ffprobe on `PATH`, with **Close**, and the log line names no button:
  "ffmpeg is needed first: install ffmpeg and ffprobe so that they are on PATH." The row in Settings, YouTube offers the
  same.
- **The link** is in the download queue meanwhile, with its folder and playlists, also one that Download on the PC started
  without it; **Not now** and **Close** leave it there. Once ffmpeg is here ("ffmpeg is ready. The download goes on.") that link
  downloads, and a queue that was running runs again.

## Dialogs

Every dialog is the same sheet: a bottom sheet on the phone, a centred panel on wider shells.

- **Edit tags.** The file name, the dates ("Released 2019, added 3 Nov 2026", to read only), Title and Artist; **From filename** fills both from "Title - Artist"
  in the file name without saving; Cancel, **Save**. Opened by the message about [an artist that may be
  wrong](#an-artist-that-may-be-wrong) it is filled in with suggestions and says so, with what the song has now. A write the core refuses keeps the dialog open
  with the reason in a "Not saved" row (Copy log, Retry).
- **Delete this song? / Delete N songs?** The songs (the first twelve, then "and N more"). The files
  go to the bin (the Recycle Bin on the PC, the bin on the phone) and playlists are updated; the
  dialog names **Undo this batch** for several songs and **Undo last change** for one. Cancel,
  **Delete**.
- **Delete this playlist?** Only the playlist file goes to the bin; the songs stay where they are.
  Cancel, **Delete playlist**.
- **New playlist.** A name; **Create**, which opens the new empty playlist, or **Create and add** when
  it was asked for with songs (Add to playlist, Save as playlist, Ctrl+S).
- **Add to playlist / Add N songs to a playlist.** "New playlist" first, then the playlists that do
  not already hold every one of the songs.
- **Move to folder / Move N songs to a folder.** The folders that do not already hold every one of the
  files.

## Playlist cover

**Change cover** in a playlist's menu (its card, its open list) opens the sheet **Playlist cover**, the same on the
phone and the PC. A large square shows what the cover would look like, with a line that says what it is; nothing is
changed until **Save**. The ways to a cover:

- **Choose a picture**: one from the device (the PC's file window, the phone's picker).
- **Take a picture** (phone): opens the camera app; the picture it takes is used like any other.
- **Pick a song's cover** opens the different covers of the playlist's songs, each picture once under the song it is
  from (30, from at most 200 songs, then **Show more**), and under them a search over all songs (the first 30 that
  match; they come into view as you type). Picking one copies the picture, so it stays when the song is moved or
  deleted. The preview stays in view, smaller, with at most two lines of a long name; in a low window (a phone on its
  side, or with its keyboard up) it scrolls away with the rest. A song without a cover says so.
- **Default mix**: the covers of its songs again.

A picture that is not square can be moved in the square, with the mouse, a finger or the arrow keys; it starts in the
middle. It is drawn anew at 1024 x 1024 or less, turned as its camera held it, which leaves out everything else the
file holds, such as where and when it was taken. The file itself is never changed. A picture with see-through parts
gets the app's dark background behind them. A picture the app cannot use says why and changes nothing ("Picture not
used"): one it cannot read (HEIC among them), an empty one, one over 80 million pixels (a phone camera's modes of 108
or 200 million among them), one under 64 x 64.

**Save** is off while nothing changed or a picture is being read. It writes the cover, closes the sheet, and a toast
says "Cover of Late Night changed" with Undo. While it says "Saving" nothing else can be chosen or moved. A refusal keeps the sheet open with the reason in a "Not saved" row
(Retry). **Cancel**, the close button, Esc and a tap beside the sheet change nothing. Undo brings the earlier cover
back as long as the cover was not changed again since, also when it was changed back by hand.

**Where it shows**: everywhere the playlist's mosaic does (its card, the sidebar, Add to playlist, the search results).
Artists keep their mosaics. A cover chosen on the other device shows after the next sync or rescan, without a restart;
one that cannot be read, or has arrived only in part, shows as the mix until it can. Deleting a playlist keeps its cover
for Undo, whatever was done with its name in between; a new playlist of the same name starts with the mix. When the mix
cannot be written the playlist is made all the same, and a toast says that its old cover is still there.

## Equalizer

Opened from Settings, Sound, from the full player on the phone and from the player bar on the tablet and the PC. The player's
button is aqua while the equalizer is on. One sheet, the same on every device:

- **Use the equalizer.** Off at first. While it is off the sound is not changed and the rest of the sheet is off too. Under it
  the sheet says by how much the sound is turned down, or that the equalizer cannot run right now.
- **Preset.** Custom (once a slider was moved), then the user's own presets, marked "yours", then Flat, Bass boost, Treble
  boost, Vocal, Rock, Pop, Electronic, Hip-Hop, Jazz, Classical, Acoustic, Small speakers and Night.
- **Ten sliders**, from 31 Hz to 16 kHz, each 12 decibels up or down in whole steps, with its value over it and its name
  under it, from a line at zero. Moving one makes the preset Custom. A double click puts one back to zero.
- **Reset** puts the sliders back to the preset they were moved from. **Save as** asks for a name: not empty, not a name of the
  app's own, at most 40 letters; a name that is in use is asked about first, and only **Replace** replaces it. **Delete** (an own
  preset only) goes to Flat and ends in a toast with Undo.

Every change is heard at once and stored on this device a moment later. When bands are raised the whole sound is turned down
just enough that no tone gets louder than before, so it does not crackle (a very loud song may still a little, with strong
settings). If the equalizer cannot run, the music plays
without it, and a toast says so; switching it off and on tries again. What is stored and cannot be read counts as Flat and off.

## Clean up song files

Settings, Song tools, **Clean up song files** (shown once a music folder is chosen) opens a sheet over
Settings, the same on the phone and the PC.

- **First page.** What it is for (extra data, and titles that came from a video), what is never taken out (one line), and
  that **Check files** only looks.
  While the test library is shown it says that only that library is checked and cleaned. **Last
  clean-up** (how many songs, when) with **Undo**, as long as any of its songs can still be put back,
  whatever changes came after it (a second clean-up that was undone too) and also after a restart. When
  this device has none, one made on another device or before a reinstall is offered and said to be so,
  while its songs are here as it left them.
- **The check** shows how far it is and has **Stop**; nothing is written. Songs of a download that still runs are not
  among the titles it finds: they get theirs with its end.
- **Closing the sheet.** Ticks set by hand outlive a tap beside the sheet, Esc and its X: opened again it is where it was, and
  asks for "I understand" again. **Cancel** lets go of them, and so does any change to the library in between.
- **What was found.** How many files hold extra data and how many songs have a title or an artist that came from a video,
  each said only when there are any. Then **Titles and artists** ([below](#titles-and-artists)), when there are any. Then one
  row per kind of extra data with a tick (ticked to begin with), the number of files, the size
  and one example; under **Genre that is a list of keywords** the whole text of every list that would go, all genre fields of a song
  together, because a real genre can be among them; the line about what is never taken out; the fields the app does not know, which stay; the files it
  could not check, by reason (online only files among them: they are not opened); then the warning. On the
  PC: the files are rewritten and Proton Drive uploads them again; the phone does not fetch them, so run
  it there too once Proton Drive is done. On the phone: nothing sends them, so run it on the PC too;
  keep the app open and the screen on. On both: make a backup; a later change to a song blocks Undo for it.
  **Clean N files** counts the files the ticks would change, a song with extra data and a new title once, and stays off until **I
  understand these files will be rewritten** is ticked. A library with nothing to take out and no title to put right says
  "Nothing to clean up".
- **It waits** for a running download, Proton Drive check or other write, and says for which. While it runs no
  download, check or Undo starts (a link is queued instead, a toast says why).
- **The run** shows how far it is. **Stop**, Esc and the close button all stop it after the song it is
  at; running it again goes on with the rest. The song that is playing is left for last: the player
  lets go of it for a moment, it is cleaned in the same batch, and it plays on where it was. The phone's
  screen stays on meanwhile.
- **The report** says how many titles were put right and lists every song of the run, the new titles first ("Glass", "Title
  was Glass - Salt Harbour. Took out: comment"; with a new artist "Glass by Salt Harbour"), one row per song, what was skipped or failed and why,
  how many songs had nothing to remove, and **Undo this batch**, which puts every file of the run back
  exactly, titles and extra data together. New titles are in every list, in the search (it looks at titles, artists and file names), in the queue and in Playing at once; the open page of an
  artist whose songs all got another artist goes along with them; and a genre
  that went is out of the Genre list. A file that only lost extra data keeps its size (the room is left empty); file names and playlists are not touched. Three
  songs in a row whose rewritten copy does not check out stop the run; a song whose own tags would read
  differently afterwards (a second tag behind the first) is skipped and never counts. A run that stopped
  because the record of changes could not be written says that instead.
- **The undo of a clean-up**, wherever it is pressed, counts on its button ("Undoing 120 of 2400") and
  keeps the phone's screen on. Until it is done no download and no Proton Drive check starts and no tag edit, move or
  delete is written; a toast says why, before the player lets go of a song. The report can be closed.

### Titles and artists

A part of what the check found, shown only when there is something: songs whose title or artist came from a video
([Titles](LIBRARY_FORMAT.md#titles)). A row that opens and closes it says how many there are, how many are ticked and how
many are to check. It starts closed, and open when there is nothing else to choose.

- Two groups: **Sure**, ticked, and **Please check**, unticked, each with how many of it are ticked and **Tick all** or
  **Untick all** for the whole group. A long group shows 50 rows; each press of **Show more** shows as many again and moves
  the focus to the first new one. A library of 2,400 such songs opens at once.
- One row per song: the title as it is, with what goes of it struck through, under it the new title, and the artist (the old
  one struck through, then the new) when it changes. Under **Please check** also the reason in a few words. A tap anywhere
  on the row changes the tick. A screen reader hears the title as it is as the name of the tick, then "New title: ...",
  "Artist now: ... New artist: ..." and the reason.
- What the check proposed is what is written, and only that. A song that changed since the check is left alone and named in the report. A title
  that was typed in the app is never proposed. A title that was put back by Undo is proposed again by the next check.

A run with only titles ticked rewrites no other file.

## Check Proton Drive

On the phone, Settings, Proton Drive, when logged in. It looks at the list of the files on Proton Drive and compares it
with the phone. It copies and changes nothing: not on Proton Drive, not in the music folder.

- **The row.** "Looks at the list of your files on Proton Drive and compares it with this phone. Nothing is copied or
  changed." with **Check**. It waits for a download, a login, an undo and a run of Clean up or Enrich; a login and all of
  those wait for it. Off while the test library is shown.
- **While it goes** the line says how far it is: "Reading the list on Proton Drive, 40 s", "Looking through this phone",
  "Looking for a few folders by name", "Comparing 120 of 1992". **Cancel** (then "Stopping") ends it; once the list is
  read, what was found until then is shown. A Cancel that has no effect can be pressed again after 15 seconds. Settings
  can be closed: a toast says when it is done. The screen stays on. A page that is loaded again ends the check it can no
  longer show; until that has ended, Check says so.
- **The result** is a sheet over Settings. First what it means, in one line: "Soundhood can see your files on Proton
  Drive." (or "can see only part of", or "cannot see the files your PC put on Proton Drive"), with what to know about it
  (the Music folder was not found, the list is not whole, lines of it that could not be read, names Soundhood cannot use,
  folders not found by name). Then the numbers: songs, lyrics and playlists on both, with another size, only on one side;
  the songs with the same size compared by their content; how long it took. With a list that is not whole, nothing is said
  about what is only on the phone, and no folder is looked for by its name. **A closer look** lists each group that holds
  anything with at most five names. **Copy result** copies all of it as text; it never holds the account, a token or a
  path. **Last check** shows it again until the app closes.
- **When it fails** an error row says why in plain words (log in again, a check Proton asks for, busy, offline, Proton
  Drive changed, no sync engine, nothing sent for 10 minutes), with Copy log and Retry. Offline is said within half a
  minute, because the connection is tested first. The log's last lines hold no account, address or token.

## Enrich songs

Settings, Song tools, **Enrich songs** (shown once a music folder is chosen) opens a sheet over Settings, the same on the
phone and the PC. It looks up what songs lack, and artists that may be wrong, and shows it; nothing is changed until the user says so.

- **First page.** Ticks for **Titles and artists**, **Release year**, **Album**, **Genre** and **Lyrics**, each with where it comes from and how many songs
  have none, and **Also show years that differ from mine** (off). Titles and artists is for songs from a video that have its title, and
  its channel as the artist; it says how many may have the wrong artist. Genre says what it adds: "One genre per song, such as Rock
  or Jazz, from MusicBrainz." About how long it takes, counted from the ticks: one question to MusicBrainz for each song
  that is not known from an earlier lookup, mostly two more for one whose artist may be wrong, and one for each album, about 2 seconds each, and 1 to 2 seconds a song for lyrics. That a year of 1900 or older, or one that has not come yet,
  counts as missing, and that the year of a download (a date of eight digits and a link as the comment) is looked up too.
  A genre that is only a video's category or a list of keywords counts as missing too, even when the list names a genre. A
  text that is no genre, such as "dj set", is looked up as well, and the user chooses; a real genre always stays. So every
  song under "No genre yet" in the lists is counted, and the songs whose text could not be put back exactly are named apart.
  A year, album or genre the app cannot read whole counts as there. **Last time** (how many songs, when) with **Undo**, as long as any of its songs can still be put
  back, also after a restart. The **Online lookups** switch is on this page too, on or off, always in the same place, and a
  line under it says which; a service that is off disables its tick. While the test library is shown it says that nothing is looked up for its made-up songs, and **Start** is off.
- **The lookup** shows how far it is, what it found so far, and **Stop**. Closing the sheet leaves it running: a toast
  says so, and another one when it is done, with **Show**. One lookup at a time; anything else may go on beside it. Its
  Stop leaves writes alone. Opening another library ends it; its results wait in the library they are of.
- **The results** in up to three groups: **Sure** (ticked), **Please check** (a detail does not quite agree, the tag
  holds a text that is no year, or the year of a download; unticked) and **Different from yours** (both years; unticked). One row per song with
  what would change and why. A title and an artist come first ('Title and artist: "Reed" by Salt Harbour'), always the two
  together; a song whose names are only to check can have its year and the rest under Sure all the same, and each is written
  as it is ticked. A year that cannot be is named ("Year 2004 in place of 1900, which cannot be right"), and so is
  what a genre replaces, whole ("Genre Rock in place of Music", "Genre Dub in place of a list of keywords: ...", 'Genre Blues in
  place of "dj set"'). A genre is sure
  when at least 4 votes on MusicBrainz, most of them for it, and the artist's own agree, and the song's own votes do not say
  something else; the row says how many. Any other
  genre, above all one that only the artist has, one in place of a text such as "dj set", or one in place of keywords that
  name another real genre (the row says which), is under Please check.
  Above them how many songs, and why the lookup ended early (offline, stopped, a service that is not available), then
  with **Go on looking up**, which asks for the same again. A long group shows 50 rows and more on request; **Tick all** takes the whole group. **Enrich N songs** counts the songs the
  ticks are about; **Discard results** forgets them and goes back to the first page. "Nothing new found" when there is
  nothing. Results stay until they are written or discarded, also after a restart (then read again from what the lookup
  kept).
- **Writing** waits for a running download, Proton Drive check or other write, and says for which (new songs being enriched: a toast). While it runs no download, check or
  undo starts. It shows how far it is; **Stop**, Esc and the close button end it after the song it is at, and the rest
  of the results stays. The song that is playing is written last, in the same change, and plays on where it was; the
  phone's screen stays on.
- **The report** lists every song with what it got ('Corrected to "Reed" by Salt Harbour, added year 1998', "Added: year 1998, genre Rock"), and what was left alone and why: a field or a song that changed
  since the lookup, a lyrics file that is there already, a file in use, read-only or online only. **Undo this batch**
  puts all of it back, the lyrics files to the bin; one changed since is left as it is. A lyrics file is never written
  over anything, and a song that has lyrics gets none. New genres are in the Genre list of every list of songs at once.
- **The undo** of an enrichment counts on its button and makes everything that writes wait, as for a clean-up.

## Reports after a write

- **Playlist changes** (add, remove, a drop on the sidebar, a cover, a playlist deleted, playlists made from
  folders) end in a toast with **Undo**, which undoes that change by its own id and nothing else,
  also when newer changes came after it or a report is open; a playlist changed since is left as it
  is, and the toast says so in plain words ("Not undone: Late Night changed again after this. Undo
  the newer change first."). A gesture that changed nothing says so without Undo ("Already in Late
  Night", "Late Night already exists", "Every folder already has its playlist"). Taking a song out of
  the queue ends in a toast with Undo too, though the queue is not journaled.
- **Tag edits, moves, deletes, clean-ups and enrichments** end in a report: what was done ("Moved 3 songs to Archive",
  "Saved the tags of ..."), the counts (done, skipped, failed, with the reasons), the songs with
  before and after, and **Undo this batch** and **Done**. It never closes by itself, and a tap beside it
  does nothing. Undo this batch undoes exactly the batch's own changes, by their ids, newest first,
  whatever came after them, and stops at the first one that is refused, naming it; the title counts
  the changes really undone ("Undid 1 of 2 changes"), the rows name files without their extension and
  the bin by this device's name. Its own report has no Undo. Saving tags a song already has writes
  nothing and says "Nothing to change" in a toast, with no report.
- **Undo last change** in Settings undoes the change it names, by its id, and ends in a toast when it
  cleanly undid a playlist change, else in a report. Every Undo takes the first press; a second press
  while it runs does nothing.

Toasts sit at the bottom centre, above the mini player or the player bar, at most two at a time,
the newest at the bottom; a third pushes the oldest out for good, and an Undo toast pushed out is
gone (its change can still be undone with Undo last change in Settings). Each stays 4 seconds from
when it shows, longer while the pointer or the focus is on it. A toast's action (Undo, Retry,
Cancel) ignores a press until 400 ms after its own toast came, moved or changed, so a double click
never presses the toast that slides under it. Toasts arriving one after another never keep it from
someone who keeps pressing it (after half a second of presses it ignored, the next one acts), and
clicks that go on from an ignored first one are presses too. The rest of a double click on a toast
that left, however slow, reaches no other toast and nothing behind it. Everything you do is confirmed every time: adding a song to the queue
twice shows two toasts. Only the notice that the settings could
not be read shows once, however often startup meets it.

## First-launch setup

A new install shows three steps, one screen each, every one with **Skip** and **Next** (**Done** on
the last):

1. **Where is your music?** **Choose folder** ([above](#choosing-the-music-folder)); on the phone
   **Type the path instead** under it, the standard Music folder filled in, and Android asks once for access
   to your files when the app starts. Once read it says how many songs it found. Next waits for a folder to be
   chosen, not for it to be read, and is off again when it cannot be read; Skip goes on without.
2. **Online lookups**, one switch, off, with what it finds and what it sends (the same switch as in Settings).
3. **YouTube helper**: **Enable downloader** (off) and **Keep download helper updated** (off). The
   downloader stays off, and the download controls hidden, until it is turned on here or in Settings.

Tab stays inside the setup, as in a sheet. It shows once: finished or skipped through, it never
returns. **An existing install** (one where an
earlier version stored any setting) is asked nothing and keeps downloading as before; when it has no
music folder set, it sees the folder step alone; Online lookups is off there until it is turned on in Settings. Keep
download helper updated has no row in Settings until the phase that uses it.

## Planned

- Phase 2: Tidy (proposed renames and clean-ups, possible duplicates, missing art, words to strip,
  the bin), and the app fetching and updating its own download helper.
- Phase 4: smart playlists, play history, more to look up (covers) and more search filters.
- Phase 5: lining plain lyrics up with the song.
- Settings groups arrive with the phase that gives them a working row: Playback, Lyrics, Car.

There is no Albums view. One is added only if a later decision in [DECISIONS](DECISIONS.md) finds
enough album data in the library to support it.
