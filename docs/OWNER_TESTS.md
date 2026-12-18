# Owner tests

The checks only the owner can do: they need his hands, his ears, his accounts or his library. Each
phase adds a numbered list. Every test says what to do and what you should see. A test is done only
when the owner says it passed; until then it is listed in [OPEN](OPEN.md) with the date it was handed
over. How-to blocks (installing, Copy log, snapshots) are in [OWNER_GUIDE](OWNER_GUIDE.md).

## Standing setup for gate runs

Whenever the team runs the phase checks on the devices:

- The phone is attached to the PC over USB, its screen unlocked for the whole run.
- On the phone, USB debugging and All-files access are on.
- Proton VPN is off, unless a test says to turn it on.
- The fixture library (a small test library the app generates) is installed on both devices with
  **Test library** in the hidden developer section ([how to open it](OWNER_GUIDE.md#the-developer-section)).
  Every screenshot the team commits is taken with it, never with your own library. While it is on,
  Proton sync is switched off on the phone, so the test library never reaches your Proton Drive.

Your own tests below run on your real library unless a test says otherwise.

## Phase 0 (planned 0.2.0): foundation

Phase 0 changes how the app writes to your files, not how it looks. Apart from Undo and, on the PC,
a Copy log button, you should notice nothing.

1. **The PC app looks and behaves as before.** Install the new version
   ([guide](OWNER_GUIDE.md#install-the-app-on-the-pc)). Open it, browse Playlists, Artists and
   Folders, play a few songs, search, change the volume.
   *Expected:* everything looks and works as it did before the update. Your library, playlists and
   settings are there. The new things are the **Undo** button at the top and a **Copy log** button
   next to **Download** (it shows while there is a log). The **Tags ← names** button is gone (it
   returns in Phase 2, done safely, as Tidy).

2. **The phone app looks and behaves as before.** Install the new version
   ([guide](OWNER_GUIDE.md#install-the-app-on-the-phone)). Open it, browse the tabs, play a song, open
   the full player, lock the screen and unlock it.
   *Expected:* everything looks and works as before; the Proton Drive login is still there. The only
   new thing is the **Undo last change** row in the settings sheet.

3. **Pasting a link still downloads on the PC.** Copy a YouTube link, paste it into the download box,
   choose a folder and a playlist, press Download.
   *Expected:* the song downloads as it did before, lands in the folder you chose and appears in the
   playlist you chose. No new files or playlists appear that you did not ask for, apart from
   Soundhood's own `_Soundhood` folder: the first change Soundhood makes (here, adding the song to
   the playlist) creates `_Soundhood\journal` inside your music folder. Soundhood keeps its list of
   changes there; leave it.

4. **Undo takes back a tag edit.** On the PC, edit the title or artist of one song and save. Look at
   the Undo button (hover over it), then press it.
   *Expected:* before you press it, it names the song you just edited ("Edited tags of ..."). After
   you press it, the song shows its old title and artist again.

5. **Undo brings back a deleted track on the phone.** On the phone, pick a song that is in a playlist,
   delete it, then open the settings sheet and press **Undo last change**.
   *Expected:* the row names the delete before you press it. Afterwards the song is back in the same
   folder and in the same playlist, and plays.

6. **A normal session leaves the library untouched.** Take a snapshot
   ([guide](OWNER_GUIDE.md#take-a-library-snapshot-and-compare-two)). Use the app normally for a while
   on the PC without editing anything: browse, search, play, rescan. Do not edit or sync on the phone
   meanwhile. Take a second snapshot and compare.
   *Expected:* the comparison prints `Identical`. (An edit followed by Undo does not count as "no
   edit": Undo brings back the old tags, but an m4a or mp3 file can come back with different bytes,
   so the comparison would list it.)

## 0.2.1: fix

7. **The phone's seek bar works.** Install 0.2.1 on the phone
   ([guide](OWNER_GUIDE.md#install-the-app-on-the-phone)). Play a song and open the full player.
   *Expected:* the time on the right shows the song's length, not 0:00, and the dot moves along as
   the song plays. Drag the dot, or tap somewhere on the bar: the song jumps there. The thin bar
   under the mini player moves too.

## Phase 1 (0.3.0): the new look, the same on the PC and the phone

Phase 1 changes how the app looks and how you move around in it; it does not change how it writes to
your files. Tests 1 and 2 above ("looks as before") are replaced by tests 8 and 9.

8. **The PC app opens with the new look and your library.** Install 0.3.0
   ([guide](OWNER_GUIDE.md#install-the-app-on-the-pc)) and open it.
   *Expected:* no setup steps (Soundhood recognises your install). On the left a sidebar: Playlists,
   Artists, Folders, Playing, Download, then your playlists. Your playlists show as cards with four
   covers each. The aqua hood-and-bars icon is in the taskbar and the Start menu. Your songs,
   playlists and volume are as you left them.

9. **The phone app has the same look.** Install 0.3.0 on the phone
   ([guide](OWNER_GUIDE.md#install-the-app-on-the-phone)) and open it.
   *Expected:* no setup steps. Tabs at the bottom (Playlists, Artists, Folders, Playing), the same
   playlist cards as on the PC, the gear icon at the top right for Settings. The new icon is on the
   home screen.

10. **One click or tap chooses, a double one plays; the queue works.** Open a playlist and click (PC) or tap (phone) a song once. Then double click or double tap it. Then open another song's menu (the three dots on its row) and choose **Play next**. Open the queue: the queue button in the player bar on the PC, or in the full player on the phone.
    *Expected:* the first press only highlights the song, at once, and nothing plays or moves. The double press plays it. A second press a few seconds later does not play. The queue shows the song under "Now playing", the song you chose under "Next in queue", then the rest of the playlist. In the queue too, one press highlights a row and a double press plays it. Drag a song in the queue to move it; it plays in the new order.

11. **Pasting a link still downloads on the PC.** Copy a YouTube link, click anywhere in Soundhood
    and press Ctrl+V (or click **Download** in the sidebar and paste it). Pick a folder and a
    playlist, press **Download**.
    *Expected:* a small box at the bottom shows the progress with a purple line. The song lands in
    the folder you chose and appears in the playlist you chose.

12. **Sharing a link from Brave still downloads on the phone.** In Brave, share a YouTube video to
    Soundhood.
    *Expected:* the "Where should this go?" panel slides up from the bottom; pick the folder and the
    playlists and press **Download**. The song arrives as before.

13. **A playlist change can be taken back from the message.** On either device, add a song to a
    playlist from its menu (**Add to playlist**).
    *Expected:* a message at the bottom says what was added, with **Undo**. Press **Undo** within a
    few seconds: the song is out of that playlist again.

14. **A tag edit ends in a report you can undo.** On the PC, open a song's menu, **Edit tags**,
    change the title, **Save**.
    *Expected:* a report opens and stays until you close it: what changed (old and new title) and the
    buttons **Undo this batch** and **Done**. Press **Undo this batch**: the old title is back.

15. **Bigger text fits.** Settings, Appearance, **Text size** 130 %.
    *Expected:* every screen's text grows; nothing is cut off or overlaps, rows grow with it. Set it
    back to 100 %.

16. **The keyboard on the PC.** With music playing: Space, Ctrl+Right, Q, Ctrl+comma, Esc.
    *Expected:* Space pauses and plays, Ctrl+Right goes to the next song, Q shows or hides the queue
    on the right, Ctrl+comma opens Settings, Esc closes it. The full list is in
    [SHORTCUTS](SHORTCUTS.md).

17. **Side by side, it is one app.** Put the phone next to the PC and open the same screen on both:
    Playlists, then a playlist, then Playing, then Search (type the same word), then Settings.
    *Expected:* the same colours, icons, type and parts on both. The PC has more room, so it adds the
    sidebar, the queue on the right and the player bar; nothing else should differ. Tell the team
    anything that looks different for another reason.

## 0.3.1: fix

18. **Songs change with the phone locked.** Install 0.3.1 on the phone, unplug it, play a playlist,
    lock the phone and listen to four or more songs without touching it.
    *Expected:* every next song starts by itself.

## 0.3.2: media controls

19. **The buttons outside the app.** Install 0.3.2 on the phone, play a playlist, lock the phone and
    wake its screen. On the lock screen press Next, Previous, Pause and Play, and drag the seek bar.
    Unlock, pull down the notifications and do the same there. Then the buttons of your headphones or
    the car.
    *Expected:* title, artist and cover are the playing song's; every press acts at once; the song's
    position goes on from where it was. Previous starts the song again when it is past 3 seconds and
    goes to the song before otherwise.

## 0.3.3: first round of owner requests

20. **Playlists and the sidebar (PC).** Double click a playlist in the sidebar, then a card on
    Playlists. Point at a playlist with a short name.
    *Expected:* the playlist opens and starts with its first song; a single click only opens it. The
    grey background goes across the whole list, long names end in dots, nothing scrolls sideways.

21. **Choosing on the phone.** Tap one song, then quickly another, then double tap one. Double tap a
    playlist card.
    *Expected:* a tap only highlights, two fast taps on two songs play nothing, a double tap plays. The
    playlist opens and plays.

22. **Playing.** PC: make the window as small as it goes, then full screen, with a song that has lyrics
    and one that has none. Phone: open Playing.
    *Expected:* nothing is cut off or touches an edge; the background reaches both edges; on the phone the
    four tabs stay and there is no empty band at the bottom.

23. **Lyrics.** Play a song with a `.lrc` file on both devices. Click or tap a line. Scroll the lyrics.
    Go to a song without lyrics.
    *Expected:* the bright line follows the singing; a press on a line plays from there; after scrolling
    they follow again in about 4 seconds; the old lyrics do not stay.

24. **Songs by date.** Folders, All songs, sort by Newest added, then (a minute after the first start) by
    Newest release and Oldest release.
    *Expected:* rows show the date or the year, the list does not jump, and the order is remembered. A tag
    edit or a move does not bring an old song to the top.

25. **Genres.** In All songs tick two genres, press Play, then Clear. PC: one genre, Ctrl+A, Ctrl+S.
    *Expected:* only those songs show and play; the new playlist holds only them; "Music" is not in the
    list of genres.

26. **Clean up song files.** Make a backup of the music folder and take a snapshot. Settings, Song tools, Clean
    up song files, Check files, Cancel; take a snapshot and compare. Then Check files, tick the sentence,
    Clean; play three of the songs; Undo this batch; compare again.
    *Expected:* both comparisons say Identical; after cleaning the songs sound the same and keep title,
    artist and cover. Then clean for good, and after the PC has synced run it on the phone too.

## 0.3.4: Enrich songs

For the first try, copy a few songs to a folder of their own and open that folder in Soundhood.

27. **Off at first.** Settings, Online lookups. Then Tools, Enrich songs.
    *Expected:* every switch is off, the sheet says lookups are off, and Start cannot be pressed. After you
    turn the switch on, the number of songs and the time appear, and the same switch is still there to turn
    it off.

28. **A lookup.** Tick Years, Albums and Lyrics, press Start, close the sheet. When the message says it is
    done, press Show and read the lists. Press Enrich, look at the songs, then Undo this batch.
    *Expected:* only rows that are right are under Sure. Years you have are never ticked for you. A song you
    downloaded shows its upload year under Please check. After Undo everything is as before, and a lyrics
    file of your own was never changed.

29. **Clean up and enrich new downloads** (before 0.3.13: Enrich new downloads). Turn it on. Queue three links with different playlists.
    *Expected:* all three finish, each song is only in its own playlists, and a message says what was added.
    Undo during a download says why it waits; after the queue it works (else Settings, Undo last change),
    and that song is not enriched by itself again.

30. **A song that is there already.** Download the same link again with a playlist ticked.
    *Expected:* the song joins that playlist and is in the folder once.

31. **Stopping.** Start a long lookup, switch Online lookups off. Then flight mode and Start. On the phone do
    27 and 28 too.
    *Expected:* the lookup ends at once; without internet a plain message says so and nothing is changed.

## 0.3.6: covers, the folder picker, Check Proton Drive

32. **Playlist covers.** PC: a playlist's menu, Change cover, Choose a picture, drag it, Save; then Undo. Phone:
    choose an upright photo; then Take a picture; then Pick a song's cover with a search. Delete a playlist that
    has a cover, Undo. Open the phone's gallery.
    *Expected:* the cover shows on the card and in the sidebar, Undo brings the mix or the cover before. The
    camera opens, not the file list, and no permission is asked. The gallery shows no playlist cover.

33. **The music folder on the phone.** Settings, Library, Change; press Back. Change again, choose your music
    folder, Use this folder. Then Type the path instead, with a folder that does not exist.
    *Expected:* Android's picker opens at your folder; Back changes nothing. After choosing, "Reading" and then
    your songs. A wrong path says so, and your folder and songs stay. A folder of Proton Drive is refused.

34. **Check Proton Drive.** Good Wi-Fi, VPN off. Settings, Proton Drive, Check; keep the app open. Read the first
    line, press Copy result and send it. Check again and press Cancel. Last: Wi-Fi and mobile data off, Check.
    *Expected:* Sync now, Get new and Send new are gone. The check counts your files and changes nothing; Cancel
    stops it within about 10 seconds. Without internet it says so within half a minute and stays logged in.

35. **The player bar (PC).** Click the cover, then the title, in the bottom left corner.
    *Expected:* Playing opens, and closes with the next click. A double click only opens it.

## 0.3.7: genres, titles of songs from videos

36. **Titles and artists.** Back up your music. Settings, Song tools, Clean up song files, Check files, Titles and artists.
    Are the ticked ones right? Tick those under Please check that are right. Press Esc and open it again. Run it,
    look at the songs in a list, in Search and in Playing, then Undo this batch. Run it again to keep it.
    *Expected:* old and new title stand together, ticks stay after Esc, new titles show at once, Undo brings all back.

37. **A music video.** PC and phone: download one whose title is "Band - Song (Official Video)". Then Undo last change.
    *Expected:* the list shows only the song, never the long title; the log has a "[titles]" line; Undo names the new
    title. A song from YouTube Music and one put online by somebody else stay as they are.

38. **The Genre list.** All songs, All genres. Type "rap" in the field. Phone: the keyboard opens only when you tap it.
    *Expected:* real genres only, then "No genre yet"; "rap" finds Hip-Hop; Done on the keyboard ticks nothing.

39. **Genres.** Settings, Song tools, Enrich songs: only Genre ticked, Start, Stop after some minutes, Go on. Look at 30 rows
    under Sure. Enrich a few, look at the Genre list, then Last time, Undo.
    *Expected:* nothing is asked twice; new genres show at once; Undo brings the old text back. Note each wrong genre.

## 0.3.8: refused downloads, Settings

40. **When YouTube refuses a download.** Do this when it happens by itself. PC: VPN on, read the bar above the player,
    press Why?, then Copy, close the help, turn the VPN off. At another refusal press Stop. Phone: the same with a
    shared link; open the full player while the bar is there.
    *Expected:* the bar says why and when the next try comes; Copy gives the place of yt-dlp.exe; about 10 seconds
    after the VPN is off the download starts, once, and lands where you chose. After Stop the link is in Links waiting.

41. **Names in other letters (PC).** Download a song whose name has Japanese, Cyrillic or accented letters, twice.
    *Expected:* the log shows the whole name, and both times the song joins the playlist you chose.

42. **Settings.** Press each chip on top, then scroll by hand. Phone: the same, with large text.
    *Expected:* each chip goes to its group, and the chip of the group in view is the bright one.

## 0.3.9: the equalizer

43. **The equalizer on the PC.** Play a song, press the button with three sliders in the bar at the bottom, turn on
    Use the equalizer, choose Bass boost, then Night. Click a slider and at once drag it; double click it. Press your
    keyboard's play, pause and next keys. Close the app and open it again. Then turn it off, close the app, open it,
    turn it on before anything plays and play a song.
    *Expected:* the song goes on (a very short gap is normal); you hear each preset almost at once, without clicks; the
    slider stays where you let go, a double click puts it to zero; the keys work; everything is as you left it.

44. **Loud.** PC and phone: your loudest song at high volume, the 31 slider all the way up, then Night, then Small
    speakers.
    *Expected:* no crackle. Say so if you hear one, and with which song and preset.

45. **The equalizer on the phone.** Open Playing, press the same button, turn it on, choose Rock, drag a slider. Lock the
    phone for 15 minutes. Pause for 8 minutes, then Play from the lock screen. Take a call while music plays. Connect
    Bluetooth headphones in the middle of a song. Edit the tags of the song that plays.
    *Expected:* only that slider moves and the sheet stays; the songs go on one after another, always with sound.

46. **Own presets.** Save as "Mine", move a slider, Save as "Mine" again, then delete it and press Undo.
    *Expected:* it asks before it replaces; Undo brings it back.

## 0.3.10: the equalizer in the menu, longer pauses

47. **The equalizer in the menu.** Phone and PC: open Playing, press the three dots, press Equalizer, change the preset,
    close it.
    *Expected:* the equalizer opens over the song's page and closing it leaves you there.

48. **A long pause on the phone.** Play a song, lock the phone, pause from the lock screen, wait 20 minutes, press Play on the
    lock screen. Another time wait an hour, and press your headphones' button.
    *Expected:* the controls are still there, and the song goes on with sound.

## 0.3.11: the swipe back

49. **The swipe back on the phone.** Playlists, a playlist, a song's three dots, Go to artist: swipe from the edge of the
    screen until you are back on Playlists. The same from Artists and Folders. Open Playing, its lyrics, Settings, a menu, Select,
    a search with the keyboard open, and swipe back each time. Swipe once more on Playlists while music plays.
    *Expected:* each swipe goes back one step and never leaves the app before Playlists; there the home screen comes, the
    music plays on, and the app is as you left it when you open it again.

## 0.3.12: ffmpeg on the PC, lyrics in the player

50. **A song without lyrics.** Phone and PC: play a song that has no lyrics and open its page. Look at the Lyrics
    button (a speech bubble) and press it. With Online lookups off in Settings, press **Settings** in the message.
    *Expected:* the button is there but grey; the message says the song has no lyrics file and none in its tags;
    Settings opens at Online lookups.

51. **Look up lyrics.** Turn Online lookups on, play a song without lyrics that is well known, press the grey Lyrics
    button, then **Look up lyrics** in the message. Press **Undo** in the next message. Then try a song nobody knows.
    *Expected:* while LRCLIB is asked the Lyrics button is no longer grey and pulses; then "Added to ...: lyrics" with
    Undo, and the lyrics show at once; Undo takes them away and the button is grey again. For the unknown song:
    "LRCLIB has no lyrics for ...", and the next press of the button says LRCLIB had none. Say how long the pulse
    lasted if it was more than a few seconds.

52. **Two lines over the title on the PC.** Play a song with timed lyrics, open its page, and make the window small
    (about half the screen), then large again. Press the two lines.
    *Expected:* while the lyrics have no column of their own, the line being sung and the next show above the title,
    and follow the song; a press opens the lyrics; with the window large they are in their column and the two lines
    are gone.

53. **Music without singing.** Phone and PC: play a song with timed lyrics that has a long intro or a guitar solo.
    *Expected:* while only music plays, a row of notes is the bright line, in the lyrics and in the two lines; when the
    singing starts again the line comes back. Say so if the notes show while someone still sings, or not during a
    long solo, with the song's name and the time.

54. **ffmpeg on the PC.** Settings, YouTube: read the ffmpeg row. If it offers **Get ffmpeg**, press it and wait. Then
    download a song from a YouTube link.
    *Expected:* the row says where ffmpeg comes from (on PATH, or got by Soundhood); Get ffmpeg shows how far it is and
    ends with ffmpeg ready; the song downloads, plays, and has its cover. If your PC already has ffmpeg, nothing is got.

## 0.3.13: the right artist for a download, artist names that lead somewhere

55. **The switch where a download starts.** Phone and PC: paste or share a YouTube link. Look at **Clean up and enrich** in
    the sheet that asks where it should go, switch it on, and press **Cancel**. Open Settings, Online lookups. Then switch it
    off in the sheet of another link and look at Settings again.
    *Expected:* while Online lookups are off, the line under the switch says that it turns them on, and what is sent to whom.
    After switching it on, Online lookups and **Clean up and enrich new downloads** are on in Settings, though you pressed
    Cancel. After switching it off in the sheet, only Clean up and enrich new downloads is off. On the phone nothing in the
    sheet is cut off, and Cancel, Queue and Download can be reached.

56. **A song from a channel that is not the artist.** With Clean up and enrich on, download a well known song from a video that
    somebody else than the band put online (the title says "Band - Song", the channel has another name). Wait about 15
    seconds. Press **Undo** in the message. Do it once on the PC and once on the phone, with two different songs.
    *Expected:* one message such as 'Corrected to "Song" by Band, added year ..., album ...', and the lists and the player
    show the new title and artist at once. Undo puts the title, the artist and the rest back together. If the message says
    that the artist may be wrong instead, go on with test 57 and send the link.

57. **The message with Check.** Switch Clean up and enrich off and download such a song again, another one. Press **Check**
    in the message, then **Cancel**. Download the same link again, press Check, then **Save**. Then download a short
    playlist of such songs.
    *Expected:* right after the download a message says which artist may be wrong. Check opens the song's title and artist,
    filled in with the right ones, and says that they are suggestions. Cancel changes nothing; Save writes them. For the
    playlist there is one message for all songs, and Check opens Clean up song files, where they are under Please check.
    Say so if the message goes away before you could press it.

58. **Enrich songs, titles and artists.** Settings, Song tools, Enrich songs: leave only **Titles and artists** ticked and press
    **Start**. Look through **Sure** and **Please check** before you press **Enrich**. Listen to a few songs you are not certain of.
    *Expected:* the page says how many songs may have the wrong artist and about how long it takes. Every row under Sure
    shows the right title and artist. Tell us each one under Sure that is wrong, above all a cover that would have got the
    name of the first band. **Undo this batch** in the report puts all of them back.

59. **The artist's name.** PC: play a song and click the artist's name in the player bar, then the title. Click the
    artist's name on the Playing screen. Phone: open Playing and tap the artist's name, then go back. Do it also with a
    song by two artists.
    *Expected:* the name opens that artist's songs, each of two names its own; the title still opens Playing. On the phone
    Back returns to Playing.

60. **Lyrics in the player bar (PC).** With a song that has lyrics, press the Lyrics button at the right of the bar, then
    press it again. Do it in a small window too, and with a song without lyrics.
    *Expected:* Playing opens with the lyrics in view, and closes at the second press. Without lyrics the button is
    grey, and a press says why and offers Look up lyrics.

When a test fails, open Settings, Log, **Copy log** on that device and send the log with the test number.
