# Owner guide

Plain-language instructions for the person who uses Soundhood every day. Each step is a block to copy
into PowerShell: the line above says what it does, the line below says what you should see. This
version covers what Phase 0 adds; later phases add their own sections.

The hand tests for each phase are in [OWNER_TESTS](OWNER_TESTS.md).

## Before you start: open PowerShell in the Soundhood folder

In File Explorer, open the folder that holds the Soundhood code, right-click an empty spot and choose
**Open in Terminal**. Every block below starts from there.

Check that you are in the right place:

```powershell
Test-Path .\app\src-tauri\tauri.conf.json
```

You should see `True`. If you see `False`, you are in another folder: close the window and try again.

## Install the app on the PC

Build the installer. It takes a few minutes; let it finish. The build script also fetches the two
download helpers the installer carries (yt-dlp and deno) and checks that they are exactly the
versions the project pins, so it needs the internet, and it stops with a message if a check fails.
Nothing else needs to be installed on the PC for downloads: the third helper, ffmpeg, the app gets
when you ask it to ([below](#downloads-on-the-pc-nothing-to-install)).

```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\build-windows.ps1
```

The last lines name the installer (a file ending in `_x64-setup.exe`), its size and how long the
build took.

Start the installer you just built:

```powershell
Start-Process (Get-ChildItem .\target\release\bundle\nsis\*.exe | Sort-Object LastWriteTime | Select-Object -Last 1).FullName
```

The Soundhood setup window opens. Click through it. Soundhood installs over the old version and opens
with your library, playlists and settings as before.

## Install the app on the phone

Plug the phone into the PC with USB, unlock it, then check that the PC sees it:

```powershell
adb devices
```

You should see one line ending in `device`. If it ends in `unauthorized`, look at the phone, allow USB
debugging, and run the block again.

Build the phone app. It takes a few minutes.

```powershell
cd app; npm run tauri android build -- --apk --target aarch64 --config src-tauri/tauri.standalone.conf.json; cd ..
```

The last lines name a file ending in `.apk`.

Check that the new app is signed with the same key as the app already on the phone:

```powershell
$apk = (Get-ChildItem .\app\src-tauri\gen\android\app\build\outputs\apk -Recurse -Filter *.apk | Sort-Object LastWriteTime | Select-Object -Last 1).FullName
$id = (Get-Content .\app\src-tauri\tauri.conf.json -Raw | ConvertFrom-Json).identifier
$apksigner = (Get-ChildItem "$env:ANDROID_HOME\build-tools\*\apksigner.bat" | Sort-Object FullName | Select-Object -Last 1).FullName
adb pull ((adb shell pm path $id | Select-Object -First 1) -replace '^package:', '').Trim() "$env:TEMP\soundhood-installed.apk" | Out-Null
$old = (& $apksigner verify --print-certs "$env:TEMP\soundhood-installed.apk" | Select-String 'SHA-256').Line
$new = (& $apksigner verify --print-certs $apk | Select-String 'SHA-256').Line
if ("$old" -ne "" -and "$old" -eq "$new") { "Same key: OK to install" } else { "DIFFERENT KEY: do not install" }
```

You should see `Same key: OK to install`. If you see `DIFFERENT KEY`, stop here and send the message
to the team: installing it would mean uninstalling the app first, which erases its settings, the index
and the Proton Drive login (your music stays).

Install it over the app that is already there:

```powershell
adb install -r $apk
```

You should see `Success`. If you see `INSTALL_FAILED_UPDATE_INCOMPATIBLE`, do not uninstall anything:
send the message to the team.

## Undo last change

Soundhood now remembers every change it makes to your music files and playlists, and can take the last
one back.

- **On both devices:** open Settings (the gear icon at the top on the phone, the gear at the bottom
  of the sidebar on the PC, or Ctrl+comma). Under Library, the row **Undo last change** shows in
  plain words the last change made on this device, for example "Edited tags of Song - Artist.m4a",
  with its **Undo** button. It waits while a download or a check of Proton Drive is running.
- **Right after a change:** adding or removing songs in a playlist shows a message at the bottom
  with **Undo** for a few seconds. A tag edit, a move or a delete opens a report that stays until
  you close it, with **Undo this batch**.

What it undoes: a tag edit, a move to another folder, a delete, or a playlist change (adding or
removing tracks, creating or deleting a playlist). Everything that one change did comes back
together: a deleted track comes back in the same folder and the same playlists.

- Deleting or moving several selected tracks at once: **Undo this batch** in the report brings them
  all back. **Undo last change** in Settings still counts one change per track, so there it brings
  them back one per press.
- A deleted file comes back from the Recycle Bin on the PC, and from the app's own bin on the phone
  (the folder `_Soundhood\.bin` inside your music folder; the phone has no Recycle Bin).
- After a tag edit, Undo brings back the old title and artist. An m4a or mp3 file can come back a
  little different in size (same tags, same sound), so Proton Drive uploads it again.
- If a file was changed again after that action (by you, by the other device, by another program),
  Soundhood leaves that file alone and says so. It never forces an undo.
- Press it again to undo the change before that one.
- It undoes changes made on the device you are holding. A change made on the PC is undone on the PC.
- The first change creates the folder `_Soundhood\journal` inside your music folder. Soundhood keeps
  its list of changes there; leave it. Each device has its own list.

## Choose the music folder

Needed once, and again only if you move your music.

1. Open Settings (the gear), Library, **Change** in the row **Music folder**. The folder picker opens: the same
   button on the PC and on the phone.
2. On the phone, if Android first asks to let Soundhood manage all files, switch it on and press Back. The
   picker opens by itself.
3. Go into your music folder. On the phone press **Use this folder**, then **Allow**.

You should see **Reading** and the folder's path under **Music folder**, then the path alone, and your songs. Nothing
is moved or changed. If the folder cannot be read the app says so, and keeps the folder and the songs you had.

Good to know, on the phone:

- Android does not let you pick the top of the storage or the Download folder. For those press **Type the path
  instead**, for example `/storage/emulated/0/Download`, then **Use**.
- Proton Drive may be offered on the left of the picker. Its folder is online, not on the phone, so Soundhood
  refuses it. Keep choosing the folder on the phone.
- **Check Proton Drive** always looks at the folder named Music on Proton Drive, whatever folder you chose on the
  phone.
- A folder on an SD card works too.

## Change a playlist's cover

A playlist shows a mix of its songs' covers. You can give it a picture of your own, on the phone and on the PC. Sync on
the phone is off for now, so set it on each device; later it will travel by itself.

1. Open the playlist's menu (the three dots on its card, or at the top of its list) and choose **Change cover**.
2. Choose one of these:
   - **Choose a picture**: a picture from this device.
   - **Take a picture** (phone only): opens the camera.
   - **Pick a song's cover**: one of the covers of its songs, or of any song you search for.
   - **Default mix**: the mix again.
3. A picture that is not square: drag it until the right part shows.
4. **Save**. A message says "Cover of ... changed", with **Undo** for a few seconds. **Cancel** changes nothing.

Good to know:

- Your picture is copied, smaller, into the folder `_Playlists\_covers` inside your music folder. The picture itself is
  never changed. The copy does not hold where and when a photo was taken.
- Each change is a new small file there (100 to 400 KB, 2 MB at most). Please leave that folder alone: Undo and the other
  device need the older files.
- A cover changed on both devices before they sync: the later one wins, going by each device's clock.
- iPhone pictures (HEIC) cannot be read by the app; it says so. Choose a JPEG, PNG or WebP picture. Photos over 80
  million pixels (a camera's 108 or 200 MP mode) are too large; use its normal mode.
- **Take a picture** leaves the full photo in the app's own storage on the phone
  (`Android\data\<the app>\files\Pictures`), with the place and time your camera writes into it. The app does not
  remove it; it goes when the app is uninstalled. The cover does not hold them.
- If the phone closes the app while the camera is open (it can, when memory is short), nothing is changed and the photo
  is not used: open **Change cover** again.
- If you delete a playlist and undo it, its cover is back. A new playlist of the same name starts with the mix.

## Enrich songs

Adds the release year, the album, the genre and the lyrics your songs lack, and puts right the title and artist of songs from
videos. It asks two free services on the internet,
MusicBrainz and LRCLIB. They get a song's title, artist, album and length, and see your internet address. MusicBrainz also
gets back its own public numbers of albums and artists it just named. Nothing else is sent, and nothing until you turn it
on.

1. Settings, Online lookups: switch **Online lookups** on.
2. Settings, Song tools, **Enrich songs**. Tick what to look up and press **Start**. The sheet says about how long it takes: two to three hours for a big library, much less the next time. You
   can close the sheet: it goes on, and a message says when it is done. You can stop and go on another day.
3. You get three lists. **Sure** is ticked. **Please check** is probably right: tick what is. **Different from
   yours** (only when you ticked that) shows your year and the found one: tick the ones to replace.
4. Press **Enrich N songs**. The report says what each song got, with **Undo this batch**. Later the same undo
   is on the first page of Enrich songs, under **Last time**.

**Genre** gives each song one of 25 broad genres, such as Rock, Hip-Hop or House & Techno, so that the Genre list of All songs
works. People vote for genres on MusicBrainz. When at least four votes for the song and its album agree with those for its
artist, the genre is under **Sure**. "From the artist, not this song" is a guess from the artist alone: look at it first. "Genre
Rock in place of Music" means the file only held a video's category; a list of a video's keywords is replaced too. When such
a list names another real genre, or the file holds a text like "dj set", the row waits under **Please check** and shows all
of it. A real genre you have is never changed. Less known songs, and many Italian ones, have too few votes: they stay under "No genre yet".

Lyrics come as a small text file beside the song. A lyrics file you already have is never touched. A year of 1900 or
older cannot be right, so it counts as missing. A song you downloaded has the year it was put online: the real one is
shown under **Please check**. Some old files keep their year or album in a form the app cannot fully read. Those are left
as they are.

**Titles and artists** is for songs you downloaded from a channel that is not the band. The song then has the video's title
("Band - Song") and the channel's name as its artist. When MusicBrainz has that song by that band, in that length, the row
under **Sure** shows the right title and artist. When something does not quite agree, or it is a live recording or a remix,
it waits under **Please check**. When the channel has recorded the song too, the app leaves the song alone: it may be a cover.

**Clean up and enrich new downloads** (Settings, Online lookups) does all this by itself about 11 seconds after each download,
only with answers that are certain; a message says what was changed and added, with **Undo**. The same switch is in the sheet
that asks where a download should go, as **Clean up and enrich**: turn it on or off there, it counts for every download from then on.
While a download or a check of Proton Drive runs, the Undo
waits: the message comes back. A song you undid is not enriched by itself again.

Sync is off for now ([below](#sync-on-the-phone-is-off-for-now)), so nothing that is added on one device reaches the
other. Run Enrich songs on both.

## Titles of downloads

A YouTube video often says nothing about the song in it. Its title then holds the band too ("Band - Song"), and its artist is
the name of the channel ("BandVEVO"). Right after a download the app puts both right when it is certain, on the PC and the
phone, also for a playlist link and for the links of a queue. The log says what it changed ("Title: Song - Band is now Song"),
and **Undo last change** puts it back. When it is not certain it changes nothing. A title you typed yourself is never
changed, and file names stay as they are.

Sometimes the channel is somebody who only put the song online. Then the artist may be wrong, and the app cannot be certain
by itself. With **Clean up and enrich new downloads** on it asks MusicBrainz, and puts title and artist right when the answer is
certain. When it is not, or while that switch is off, a message says which artist may be wrong. Press **Check**: the song's
title and artist open, filled in with what the video's title says. Press **Save** if they are right, **Cancel** if not. For
several songs Check opens **Clean up song files** with those songs under **Please check**. If the message is gone before you
press it, open Clean up song files yourself: the songs are there.

While a download runs, its songs are in no list. They come when it has ended, with their titles put right. For songs you
downloaded earlier, use **Clean up song files** (below). Use it too when the app was closed, or the phone ended it, while a
download was running: the songs that had come by then keep the titles of their videos.

If you download a link again, the video's title, artist and date are written into the song you have, also over a title you
typed. The app then puts them right again where it is certain.

## When YouTube refuses a download

YouTube sometimes thinks your connection is a robot and says no. This happens often with a VPN, because many people share its
address. It comes and goes. The app shows a bar above the player that stays, and tries again by itself.

- **VPN on:** turn it off and leave it off. After about 10 seconds the download goes on by itself. Turn the VPN on again when
  it is done.
- **VPN off:** wait. The app tries again after 15, 30 and 60 minutes. **Try now** tries at once, **Stop** ends the waiting.
- **Keep the VPN on:** choose another country in it, then press **Try now**. Or tell the VPN to leave out only the downloader.
  Many VPNs call this split tunneling. Press **Why?**: on the PC it shows the program to choose, with **Copy**. On the phone
  choose the Soundhood app. YouTube and your internet provider then see your home address for downloads.

The link stays in the download queue the whole time, also when you close the app. You can play, edit and undo as always.
If a playlist link was half done, its first songs are already there. Change or move them as you like: the next try brings only
the rest, as long as you do not close the app.

## Downloads on the PC: nothing to install

Downloads need a helper program called ffmpeg, which turns what YouTube sends into a song file. You do not have to install
it. If the PC has none, the app says so: in Settings, under YouTube, the row **ffmpeg** offers **Get ffmpeg** with its size
(82 MB on Windows), and a download you start says "This PC needs ffmpeg first" in a bar above the player, with **Get
ffmpeg** and **Not now**. Press **Get ffmpeg**: the app fetches it from FFmpeg-Builds on GitHub, checks that it is exactly
the build the project pins, and keeps it in its own folder. The bar shows how far it is; **Stop** ends it and nothing is
installed. Then the download goes on by itself. The link waits in the download queue meanwhile, also after **Not now**.

The app never fetches ffmpeg by itself. If ffmpeg and ffprobe are already installed on the PC (on `PATH`), the row says so and
there is nothing to get. **Get again** fetches the same build once more, if downloads ever complain about ffmpeg after it was
fetched.

## Equalizer

The equalizer changes how the music sounds: more bass, clearer voices, softer highs. On the phone open Playing and press the
button with three sliders. On the PC that button is in the bar at the bottom. It is also in the three dots menu of
Playing and in **Settings**, **Sound**. The PC and the phone each have their own.

1. Turn on **Use the equalizer**.
2. Choose a **Preset**, for example Rock, Small speakers or Night.
3. To make your own, move the sliders. Left is bass, right is treble, and the line in the middle means "as recorded". You hear
   each change at once. **Reset** goes back to the preset.
4. Press **Save as** and give it a name to keep it. **Delete** takes a preset of yours out again, with **Undo** for a moment.

When you raise bands the app turns the whole sound down a little, so that loud parts do not crackle. Make it up with the volume.
If a very loud song still crackles a little, move the sliders closer to the middle.
Turn the switch off and the music sounds exactly as it is recorded.

If the app says that the equalizer cannot run right now, the music plays on without it. Switch it off and on again to try once more.

## Clean up song files

Songs from YouTube and other places can carry extra data inside the file: the link they came from, a
long description, the name of a program. This takes it out. The song sounds the same, and its
album, year, cover, lyrics and chapters stay. It also finds songs that still have the title of their video ("Band - Song")
or the name of a channel as their artist, and offers the real ones.

1. Make a backup of your music folder first (copy the folder somewhere else).
2. Do it on one device only, and let Proton Drive finish syncing before you do it on the other.
3. Settings, Song tools, **Clean up song files**, **Check files**. This only looks.
4. Open **Titles and artists**, if it is there. Each song shows its title now, with what goes struck through, and the new
   one under it. The songs under **Sure** are ticked. The ones under **Please check** are not: tick those where the new title
   is right. Nothing is changed that you did not leave ticked. Esc or a tap beside the sheet keeps your ticks for when you
   open it again; **Cancel** does not.
5. Untick anything you want to keep. **Genre that is a list of keywords** shows every list that would go: the search
   words of a video, which an older download wrote as the genre. A list that looks like your own (it starts with a real
   genre, or names several) is not there. If a list holds a genre you want, untick it. Read the warning, tick **I understand these files will be
   rewritten**, and press **Clean N files**. Keep the app open, and the phone's screen on, until the
   report shows. **Stop** is safe at any time.
6. The report says what was done. **Undo this batch** puts every file back exactly as it was, titles too. Later you
   find the same undo on the first page of **Clean up song files**, under **Last clean-up**. It is still
   there after you install the app again. While a whole clean-up is put back, the button counts the songs;
   downloads, the check of Proton Drive and other changes wait until it is done.

Songs that are online only on your PC (you freed up their space) are left alone, so nothing is downloaded.
To clean them, make them available on the PC first.

Sync on the phone is off for now, so the phone does not fetch the files you cleaned on the PC, and it does
not send the ones you cleaned on the phone. Run the clean-up on the phone too, with the same ticks: both give exactly
the same files. An undo works the same way: it puts back the files of the device you press it on. A new title or
artist stays on the device you made it on as well: make the same change on the other one.

A song you change afterwards (new title, new artist) cannot be put back by that undo; all others still
can. The files do not get smaller: the room the extra data took is left empty, so the music itself
never has to move inside the file.

## Sync on the phone is off for now

Sync is being rebuilt. Until that is done the phone copies nothing from Proton Drive and nothing to it: **Sync
now**, **Get new** and **Send new** are gone. Your music stays as it is on both sides. The Proton Drive app on
the PC goes on as before. Stay logged in on the phone: the new sync and the check below use the same login.

## Check Proton Drive

This asks one question: can Soundhood on the phone see the files your PC put on Proton Drive? It looks, and
changes nothing: not on Proton Drive, not on the phone.

**Press Check only with working internet.** The helper that talks to Proton (rclone) can forget your login when the
connection breaks while it signs in. Soundhood tests the connection first, so this should be rare, but it cannot
rule it out. If it happens, Settings shows the login again: log in once more. No music is touched by that.

1. On the phone, be on good Wi-Fi with the VPN off. Open Settings, scroll to **Proton Drive**. If it shows a login
   instead of your account, log in first.
2. Press **Check**. Keep the app open; the screen stays on by itself. The list alone can take several minutes.
   The line shows how far it is. **Cancel** stops it at any time.
3. A page shows what was found. The first line is the answer: "Soundhood can see your files on Proton Drive.",
   "Soundhood can see only part of your files on Proton Drive." or "Soundhood cannot see the files your PC put
   on Proton Drive."
4. Press **Copy result** and paste it to the team. It holds numbers and a few file names, and nothing about
   your account.

**Show** under **Last check** brings the page back until you close the app. While a check goes, Undo, Clean up,
Enrich and the login wait.

If a red row says "The check did not work", it also says why. "Proton Drive needs you to log in again": log in
again in the same place (press **Disconnect** first if your account still shows). "Proton asks for a check that
this app cannot show": turn off the VPN and try again. "No Wi-Fi or no internet": Proton could not be reached; try
again when the internet works. "The check before is still ending": wait a few seconds and press Retry. For anything
else, press Copy log on that row and paste it to the team.

## Copy log

When something goes wrong, the log says why. Paste it to the team as it is.

- **On both devices:** Settings, Log, **Copy log**. The log is now on the clipboard, with the app
  and device details on top; paste it into a message. **View log** next to it shows the log on
  screen.

The log names versions and what the app was doing; it never contains your passwords or your cookie
file.

## The developer section

A hidden set of switches the team uses for tests: **Test library**, **Run self-test** and
**Rebuild index**. You only need it when the team asks.

- **On the phone:** open Settings, scroll to About and tap the **Soundhood** version row 7 times
  quickly. A Developer group appears at the bottom of Settings.
- **On the PC:** press Ctrl+Alt+Shift+D. The Developer group appears at the bottom of Settings.

Do the same again to hide it. The **Test library** switch swaps your library for a small test library
the app makes itself (its line reads "On: the generated test library is shown, and sync is off");
while it is on, Check Proton Drive is off on the phone. Switch it off to get your own library back.

## Take a library snapshot and compare two

A snapshot is a short list of every song and playlist in your music folder with a fingerprint of each
file. It copies no music. Comparing a snapshot from before with one from after tells you, in one line,
whether anything in your library changed. Snapshots are kept in `_Soundhood\snapshots` inside your
music folder.

Tell PowerShell where your music folder is (the team's message gives you this line filled in; paste it
once per PowerShell window):

```powershell
$lib = "<your library root>"
```

Nothing is printed.

Take a snapshot. Do this before the thing you want to check:

```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\snapshot-library.ps1 -Root $lib
```

One line says where the snapshot was saved.

Take a second snapshot after, with the same block. Then compare the last two:

```powershell
$snaps = Get-ChildItem "$lib\_Soundhood\snapshots\*.json" | Sort-Object LastWriteTime | Select-Object -Last 2
powershell -ExecutionPolicy Bypass -File .\tools\manifest.ps1 -Before $snaps[0].FullName -After $snaps[1].FullName
```

You should see `Identical` when nothing changed. Otherwise you see how many files changed, then one
line per file. Send that to the team if you did not expect it.
