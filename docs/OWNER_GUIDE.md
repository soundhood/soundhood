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
  with its **Undo** button. It waits while a download or a Proton sync is running.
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
  its list of changes there; leave it. Each device has its own list. The phone's sync sends the phone's
  list to Proton Drive and brings the other lists to the phone, never the other way round, so a sync
  cannot put an old list over a newer one.

## Change a playlist's cover

A playlist shows a mix of its songs' covers. You can give it a picture of your own, on the phone and on the PC, and it
shows on both after the next sync.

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

Adds the release year, the album and the lyrics your songs lack. It asks two free services on the internet,
MusicBrainz and LRCLIB. They get a song's title, artist, album and length, and see your internet address, nothing
else. Nothing is sent until you turn it on.

1. Settings, Online lookups: switch **Online lookups** on.
2. Settings, Tools, **Enrich songs**. Tick what to look up and press **Start**. A big library takes an hour or two. You
   can close the sheet: it goes on, and a message says when it is done. You can stop and go on another day.
3. You get three lists. **Sure** is ticked. **Please check** is probably right: tick what is. **Different from
   yours** (only when you ticked that) shows your year and the found one: tick the ones to replace.
4. Press **Enrich N songs**. The report says what each song got, with **Undo this batch**. Later the same undo
   is on the first page of Enrich songs, under **Last time**.

Lyrics come as a small text file beside the song. A lyrics file you already have is never touched. A year of 1900 or
older cannot be right, so it counts as missing. A song you downloaded has the year it was put online: the real one is
shown under **Please check**. Some old files keep their year or album in a form the app cannot fully read. Those are left
as they are.

**Enrich new downloads** (Settings, Online lookups) does this by itself about 11 seconds after each download, only with
answers that are certain; a message says what was added, with **Undo**. While a download or a sync runs, the Undo waits:
the message comes back. A song you undid is not enriched by itself again.

Do it on the PC. The new lyrics files reach the phone with the next sync. A new year or album often does not, for the
reason given at the end of [Clean up song files](#clean-up-song-files): run Enrich songs on the phone too.

**What the phone's sync can take back.** Until sync is rebuilt, know these three things:

- It brings songs down before it sends any up. A song that is on Proton Drive already and gets a new year or album **only
  on the phone** can change its size. The next sync then puts the old file back, without a message. So do such songs on
  the PC first, wait until Proton Drive has synced, sync the phone, and only then run Enrich songs on the phone for what
  it still lacks. New downloads on the phone are safe: they are written before the first sync takes them up, or they get
  their lyrics only.
- **An undo on the phone can be put back by the next sync** for the same reason, if the song was synced in between.
- **Lyrics you undo on one device come back** from the other: sync never deletes a file. To be rid of them, delete the
  lyrics file on both.

## Clean up song files

Songs from YouTube and other places can carry extra data inside the file: the link they came from, a
long description, the name of a program. This takes it out. The song sounds the same, and its title,
artist, album, year, cover, lyrics and chapters stay.

1. Make a backup of your music folder first (copy the folder somewhere else).
2. Do it on one device only, and let Proton Drive finish syncing before you do it on the other.
3. Settings, Tools, **Clean up song files**, **Check files**. This only looks.
4. Untick anything you want to keep. Read the warning, tick **I understand these files will be
   rewritten**, and press **Clean N files**. Keep the app open, and the phone's screen on, until the
   report shows. **Stop** is safe at any time.
5. The report says what was done. **Undo this batch** puts every file back exactly as it was. Later you
   find the same undo on the first page of **Clean up song files**, under **Last clean-up**. It is still
   there after you install the app again. While a whole clean-up is put back, the button counts the songs;
   downloads, sync and other changes wait until it is done.

Songs that are online only on your PC (you freed up their space) are left alone, so nothing is downloaded.
To clean them, make them available on the PC first.

The phone's sync compares file sizes, and a cleaned file keeps its size. So the phone does not fetch the
files you cleaned on the PC, and it does not send the ones you cleaned on the phone. When the PC has
finished syncing, run the clean-up on the phone too: both give exactly the same files. An undo works the
same way: it puts back the files of the device you press it on.

**Title and artist changes can stay on one device.** For the same reason, a new title or artist often
does not reach the other device: in most m4a songs, cleaned or not, the change fits into room that is
already there, and the file keeps its size. After a clean-up this is true for nearly every m4a song. The
phone then keeps the old title, and an edit made on the phone is not sent, without any message. Until sync
is rebuilt, make the same change on the other device too.

A song you change afterwards (new title, new artist) cannot be put back by that undo; all others still
can. The files do not get smaller: the room the extra data took is left empty, so the music itself
never has to move inside the file.

## Copy log

When something goes wrong, the log says why. Paste it to the team as it is.

- **On both devices:** Settings, Tools, **Copy log**. The log is now on the clipboard, with the app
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
while it is on, Proton sync is off on the phone. Switch it off to get your own library back.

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
