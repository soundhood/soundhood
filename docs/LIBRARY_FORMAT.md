# Library format

What Soundhood keeps on disk, byte by byte where it matters. The **library root** is the folder the
user picks; everything in it belongs to the user. The app reads all of it and changes user files only
through the one write path ([ARCHITECTURE](ARCHITECTURE.md#the-one-write-path)). Parts marked
*planned* are the agreed design for a later phase, not code yet.

Related: [FOLDER_RULES](FOLDER_RULES.md) (what the app does and never does with folders),
[TESTING](TESTING.md), [DECISIONS](DECISIONS.md). The Rust contracts that implement these formats are
in [core/CONTRACT.md](../core/CONTRACT.md).

## Root layout

```
<library root>/
  <any folders>/<audio files>      storage only; the app never restructures them
  <folder>/<basename>.lrc, .txt    lyrics next to their track (read; new ones only from "Enrich songs")
  _Playlists/<name>.m3u8           playlists = membership
  _Playlists/_covers/              the covers the user chose for playlists
  _Playlists/_smart/<name>.m3u8    saved smart playlists, materialised          (planned, Phase 4)
  _Soundhood/                      app bookkeeping: small text files, one file per device
```

| Layer | Lives in | Written by |
|---|---|---|
| Identity (who a track is) | tags inside each audio file | the one write path |
| Membership (which playlists) | `_Playlists/*.m3u8` | the one write path; the app is the sole writer of `_Playlists` |
| Location | folders | the user |
| Bookkeeping | `_Soundhood/**` | the app, one file per device |
| Index | app data, outside the root | the app; a rebuildable cache |

**User files** are the audio files, `_Playlists/**/*.m3u8` and the playlist covers. Nothing changes them except the one
write path, and every such change is journaled. The lyrics files beside the songs are moved, binned and added
through the same path, journaled too; none that is there is ever changed.

**Audio files** are recognised by extension, case-insensitively: `mp3 m4a aac wav flac ogg opus wma aiff alac`.
The scan skips `_Soundhood/`, `_Playlists/`, folders whose name starts with a dot, and the app's own
temp files.

**Paths** inside the library are written root-relative: forward slashes, no leading slash, no `.` or
`..` segments, Unicode NFC. They compare case-insensitively, because Windows treats names that differ
only in case as the same file (Proton Drive's web view does not): `Chill/Song - Artist.m4a` and
`chill/song - artist.M4A` name the same track.

## Playlists

One file per playlist: `_Playlists/<name>.m3u8`. The bytes the app writes:

- UTF-8 without BOM, LF line endings on every platform.
- First line `#EXTM3U`, then one entry per line, and a line feed after the last entry. No `#EXTINF` or
  other directives. An empty playlist is exactly `#EXTM3U` plus one line feed (8 bytes).
- Each entry is the track's path relative to the **library root** (not to the playlist file's folder).

```
#EXTM3U
Chill/Song - Artist.m4a
Downloads/Another Song - Someone, Someone Else.m4a
```

Reading is lenient so playlists touched by other tools still load: a BOM is stripped, CRLF is
accepted, every line is trimmed, blank lines and lines starting with `#` are skipped, `\` becomes `/`,
and NFC is applied. Legacy `.m3u` files are read too; the app only ever writes `.m3u8`.

The file name is the playlist name, cleaned: surrounding spaces and dots removed; a name that is empty
or contains `/ \ : * ? " < > |` is refused.

How the app writes them:

- Only through the sole-writer path: a hidden temp file in `_Playlists/`, renamed over the playlist
  (write-then-rename), journaled ([write tiers](ARCHITECTURE.md#the-one-write-path)).
- A line whose file is gone is kept and shown as missing; it is never dropped.
- Exactly two **automatic** rewrites exist: (1) when the app moves, renames or deletes a track, every
  playlist that names it is updated inside the same journaled batch; (2) sync's union-merge of a Proton
  Drive conflict twin `name (1).m3u8` into `name.m3u8` (planned, Phase 6). Every other playlist write
  comes from a user gesture.
- **Make playlists from folders** is a one-time import: one playlist per first-level folder, tracks in
  file-name order. It never overwrites an existing playlist.
- **A playlist another program wrote is never written.** The app writes only its own format, so a
  playlist that is not in it (`#EXTINF` or other directives, comments, a BOM, CRLF, backslashes) is
  read but left exactly as it is: a move, rename, delete or undo that would have to rewrite it is
  refused whole, with nothing half-done, and the report names the playlist.

## Playlist covers

A playlist shows a mix of its songs' covers, or the picture the user chose. The choice travels with the library, in
`_Playlists/_covers/`:

```
<key>.<time>-<id>.jpg      this picture is the cover
<key>.<time>-<id>.mix      the default mix is the cover; one line of text, the playlist's name
```

| Part | What |
|---|---|
| `<key>` | the first 16 hex digits of the BLAKE3 of the playlist's name in NFC and lower case, so names that differ only in case or Unicode form are one playlist |
| `<time>` | unix time in milliseconds, 15 digits; one more than the newest time of that key when the clock is behind |
| `<id>` | 8 random hex digits, so that two devices never make the same name |

- **The newest file of a key, by time and then id, is the cover.** No file means the mix.
- **A file there is never changed once written, and the app never removes one.** The phone's sync is
  `rclone copy --size-only`, down first and then up: it would put an older picture over a newer one if one file were
  rewritten, and bring a removed one back. Files that never change, the newest winning, cannot be taken back that way.
  On the PC the Proton Drive app carries them like any file.
- **A change is a new file**, written like a new lyrics file (hidden temp, fsynced, a rename that never replaces) and
  journaled. **Undo is one more new file** that says what was there before.
- **The picture** is a JPEG of 64 to 2048 pixels a side and at most 2 MB (2,097,152 bytes), which is what one file costs at
  most; the app draws it anew at 1024 x 1024 or less, usually 100 to 400 KB, without the notes a camera puts in. Files a
  newer one replaced stay.
- **Deleting a playlist leaves its covers**, so undoing the delete brings the cover back by itself. **A new playlist**
  whose name has a picture gets a `.mix` in the same change, so it starts with the mix.
- A name of another shape (a conflict copy "... (1).jpg", another program's file) is nobody's cover and is left alone.
  A picture that cannot be read shows as the mix. So does one that is not whole: a JPEG ends with its end mark (FF D9;
  zeros may stand behind it), and a file a sync has brought only in part does not.
- Trouble with this folder stops no playlist. A new one is made even when the mix cannot be written; the report says so.
- `.nomedia`: on the phone an empty file of that name in the folder keeps the covers out of the gallery. The app makes it
  whenever the folder is there without one, and folder and file before a sync starts; no sync carries it and a manifest
  does not list it.

## Lyrics

For a track the app takes the first of these that holds any words:

1. `<basename>.lrc` in the track's folder (the extension in any case: `.LRC` too);
2. `<basename>.txt`, likewise;
3. the lyrics in its tags (MP4 `©lyr`, ID3v2 `USLT`, Vorbis `LYRICS` or `UNSYNCEDLYRICS`), timed
   ones before plain ones.

A source longer than 1 MB, or that is not text (a zero byte), is passed over. The text is UTF-8 (with or
without a BOM), UTF-16 with a BOM, else Windows-1252; lines end in LF, CRLF or CR.

- A line is **timed** by the stamps it starts with, `[mm:ss]`, `[mm:ss.xx]` or `[mm:ss.xxx]`
  (`[mm:ss:xx]` too), several for a line that repeats. Lines are sorted by time. A stamped line without
  words is a break; a line without a stamp carries on the one above.
- `[offset:+500]` shows every line 500 ms earlier (a negative one later). The other tags (`[ar:]`,
  `[ti:]`, `[al:]`, `[by:]`, `[re:]`, `[ve:]`, `[length:]`, ...) are ignored.
- Word stamps inside a line (`<mm:ss.xx>`) are removed; the words stay.
- With no stamps, or more lines without than with, the lyrics are **plain**: the lines as they are,
  empty ones as breaks, "[Chorus]" kept.
- A first line `[re:yt-asr]` marks lyrics a speech recogniser wrote; the app shows them as "Generated".

These files travel with their track: a move or rename takes them along and a delete puts them in the
bin, in the same journaled batch.

**New lyrics files** come only from "Enrich songs" (looked up at lrclib.net): lyrics with times as
`<basename>.lrc`, whose first line is `[re:lrclib.net]` and the rest the text as received; plain lyrics as
`<basename>.txt`. UTF-8, no BOM, a line end at the end. They are never written over anything: any of
`<basename>.lrc`, `.txt` or `.lyricsfile.yaml` (any case or Unicode form, a folder too), or lyrics in the tags, and no
file is added. The app never changes a lyrics file that is there. Line `[re:yt-asr]` is never written by the app.

## App bookkeeping

Everything under `_Soundhood/`. Every file here belongs to exactly one device and is append-only or union-merged when read, so two
devices never write the same file and Proton Drive never produces a conflict copy of it. The
**device id** is a random UUID kept in the app's data folder (`device-id`), created on first start;
a reinstall creates a new one.

| Path | Content | Since |
|---|---|---|
| `journal/<device-id>/YYYY-MM.jsonl` | the change journal ([below](#the-journal)) | Phase 0 |
| `.bin/<yyyy-mm>/<rel path>` | the Android bin ([below](#bins)) | Phase 0 |
| `snapshots/<date>.json` | library manifests ([below](#manifests-snapshots)) | Phase 0 |
| `download-queue.json` | the 0.1.0 shared download queue; read once, merged, left untouched | 0.1.0 |
| `download-queue.<device-id>.json` | links waiting to be downloaded by whichever device is online | planned |
| `lyrics-queue.<device-id>.json` | "Align on PC" requests made on the phone | planned, Phase 5 |
| `plays/<device-id>.jsonl` | play history | planned, Phase 4 |
| `smart/<name>.json` | rules of a saved smart playlist | planned, Phase 4 |
| `rules/junk.txt` | "Words to strip": literal strings, one per line | planned, Phase 2 |
| `device-<device-id>.json` | last played track and position | planned, Phase 3 |
| `removed/<device-id>/<entry id>.bin` | what a clean-up or a corrected title took out of a song when it is more than about 1 KB, kept for its undo ([Clean-ups](#clean-ups)) | 0.3.3 on |
| `conflicts/<device-id>/<rel path>` | remote copies captured by sync, never auto-resolved | planned, Phase 6 |

`.bin/`, `conflicts/` and `snapshots/` never take part in sync. The phone's sync is off while it is rebuilt: nothing here
travels between the phone and Proton Drive. Up to 0.3.5 it sent its own `journal/<device-id>/` and `removed/<device-id>/`
up and brought the other devices' down, and never the other way round.

The download queue keeps its 0.1.0 shape (2-space indented JSON, UTF-8):

```json
{
  "version": 1,
  "links": [
    { "url": "https://youtu.be/<video id>", "added": 1761555600000, "target": "Downloads", "playlists": ["Gym", "Chill"] }
  ]
}
```

`added` is a Unix time in milliseconds, `target` the folder the download lands in, `playlists` the
playlists it joins. Lists are union-merged by exact URL when read, newest first.

## The journal

`_Soundhood/journal/<device-id>/YYYY-MM.jsonl`: JSON Lines, UTF-8, append-only, flushed to disk
(fsync) after every line. One object per line:

| Field | Type | Meaning |
|---|---|---|
| `id` | string | entry id; a pre-image line and its commit line share it |
| `ts` | integer | Unix time, milliseconds |
| `device` | string | device id |
| `kind` | string | `tags`, `rename`, `move`, `delete`, `playlist`, `playlist_create`, `playlist_delete`, `ingest`, `cleanup`, `clean`, `lyrics`, `playlist_cover` |
| `path_before`, `path_after` | string or null | root-relative paths |
| `tags_before`, `tags_after` | object or null | `title`, `artist`, `album`, `album_artist`, `genre`, `year`, `comment`; a missing key means untouched, `""` means cleared |
| `file_hash_before`, `file_hash_after` | string or null | BLAKE3 of the file bytes, hex |
| `playlists_touched` | array | `{name, before, after, before_hash, after_hash}`; `before`/`after` are entry lists, `null` = file absent; on a `playlist_cover` entry both are `null` and only the name counts (its lines are not touched) |
| `bin` | object or null | where a delete went: `{kind: "os" or "app", original, bin_rel, deleted_at}` |
| `source` | string | `user`, `undo:<batch>`, `cleanup`, `recovery`, `enrich`, `titles`, `download`, ... |
| `batch` | string | groups the entries of one user action |
| `label` | string | plain words for the UI, e.g. "Edited tags of Song - Artist.m4a" |
| `committed` | bool | `false` = pre-image (or a "not applied" closing line), `true` = done |
| `note` | string, optional | what the record needs beyond the fields above: why a change was given up (`not applied: ...`), that startup recovery finished it, that a decode check was skipped. Never an absolute path |
| `removed` | object, optional | only on a clean-up (`kind: clean`) and on a corrected title (`source` `titles` or `download`), on its ready line and no other: what was taken out and how to put it back, see [Clean-ups](#clean-ups) |
| `cover` | string, optional | only on a playlist's delete: the name of the cover file it had, or `mix` when it had none, see [Covers](#covers) |

**Write order.** Before a user file is touched the app appends a pre-image line (`committed:false`).
A tag edit, a clean-up and a clean-up's undo append one more open line right before its checked copy replaces the file: same `id`,
`committed:false`, `file_hash_after` = the checked copy's BLAKE3, `note: "ready: the checked copy goes
in place next"` (startup recovery finishes such a change only when the file holds exactly that hash);
once the file is in place it appends a commit line with the same `id`, `committed:true` and the after
hashes. A change the app gives up on after the pre-image but before it changes anything (for example
the file changed since it was read, or the rewritten copy did not check out) gets a **closing line**
instead: same `id`, still `committed:false`,
with a `note` that starts with `not applied: `.

**Fold rule.** Readers group lines by `id`; the last line for an id wins, and `removed` is kept from the
line that has it. An entry whose last line is
a commit line happened; any other entry did not (a closing line says so explicitly; a bare pre-image
is a write a crash interrupted). At the next start the app decides this device's last entry once it
can, if it is still open (a pre-image, or a tag edit's `ready` line). It is finished only when the disk shows
exactly what the app's change would have left: for a tag edit or a clean-up, the file's BLAKE3 equals the `ready`
line's `file_hash_after`; for a new lyrics file or cover, a file of exactly the pre-image's `file_hash_after` is under
its name; for a move or rename, the same bytes are under the new name only (or, on
unix, both names are one file after a crash inside the no-replace rename); for a delete of a track
or a playlist, the same bytes are in the bin (or, on unix with the Android app bin, the file's own
name and a bin name are one file after a crash inside that rename, and the file's own name is then
removed); for a file Undo brings back from the app bin, a file is under its own name and the bin name
is gone (or both names are one file after that crash, and the bin name is then removed); its bytes
are not compared, as a live Undo also brings back a bin copy that differs from the file deleted.
Then the app writes the journaled playlist lines where those playlists are
unchanged and appends a commit line with `source: "recovery"` (an undo keeps its `undo:<batch>`, an
enrichment its `enrich`, a corrected title its `titles` or `download`) and
the note `finished after an interrupted run`, so "Undo last change" can reach it. When the disk can be
read and shows neither, it appends a closing line (`not applied: interrupted before the change` or
`... and the change is not on disk`), and the entry is never looked at again. When something it needs
cannot be read at that start (a locked file, a bin that cannot be listed, a folder or name in the app
bin that cannot be looked at), it writes nothing and the next start decides; until then the entry is
a bare pre-image, which readers fold as not happened. It also removes any temp file the crash left behind
([temp files](#temp-files)).

Illustrative pair (hashes and ids shortened):

```
{"id":"e-7f3a","ts":1761573600000,"device":"9b2c-...","kind":"tags","path_before":"Chill/Song - Artist.m4a","path_after":"Chill/Song - Artist.m4a","tags_before":{"title":"Song","artist":"Artist"},"tags_after":{"artist":"Artist feat. Guest"},"file_hash_before":"5d41...","file_hash_after":null,"playlists_touched":[],"bin":null,"source":"user","batch":"b-12c4","label":"Edited tags of Song - Artist.m4a","committed":false}
{"id":"e-7f3a","ts":1761573600412,"device":"9b2c-...","kind":"tags","path_before":"Chill/Song - Artist.m4a","path_after":"Chill/Song - Artist.m4a","tags_before":{"title":"Song","artist":"Artist"},"tags_after":{"artist":"Artist feat. Guest"},"file_hash_before":"5d41...","file_hash_after":"a9e0...","playlists_touched":[],"bin":null,"source":"user","batch":"b-12c4","label":"Edited tags of Song - Artist.m4a","committed":true}
```

**Undo.** "Undo last change" takes the most recent batch on this device that is not itself an undo and
has not been undone, and replays it in reverse as a new batch with `source: "undo:<batch>"`. Any entry
whose file or playlist no longer matches the journaled after-state is refused, and the report says
which and why; nothing is forced. The journal travels with sync (off on the phone for now), and later it is also the sync
planner's record of renames and deletes ([sync plan](#sync-plan-planned-phase-6)).

### Clean-ups

"Clean up song files" takes extra data out of song files (a comment with the link, descriptions, the
encoder's name, a genre that is only a video category or a list of keywords, extra pictures, copyright
lines, unknown fields), and puts right the [titles](#titles) that were ticked. A whole run is one batch, one entry per file
(two when its title changed too). The file keeps its size: the rest of the tag
closes up and the room becomes the format's own padding (an MP4 `free` box after the `ilst`, ID3v2
padding, a FLAC PADDING block, zeros after the Ogg comments inside the same packet), so the audio and
everything else stay where they were, byte for byte. The same file cleaned of the same kinds gives the
same bytes on every device.

The entry's `removed` object:

```
{"items":[{"kind":"comment","name":"\u00a9cmt","text":"https://...","bytes":67}],
 "back":[{"keep":[0,812]},{"add":"<base64>"},{"keep":[812,104]}]}
```

- `items`: what went, in words. `kind` is `comment`, `description`, `link`, `encoder`, `purchase`,
  `video_genre`, `keyword_genre`, `extra_picture`, `text` or `other`. An app version before `keyword_genre` skips
  the lines that have it.
- `back`: the original file, built from the cleaned one: `keep` is `[offset, length]` in the cleaned
  file, `add` the removed bytes themselves in base64, `stored` is `[offset, length]` in the stored file.
- `stored` (optional): more than 1 KB of removed bytes (a long description, pictures) go to
  `_Soundhood/removed/<device-id>/<entry id>.bin` instead of the line, and this names that file. It is
  written before the entry can be committed and never changed or removed afterwards. The whole journal
  is read at every start and after every edit, so it must stay small.

Undo builds the original from `back` and puts it in place only when the file still has
`file_hash_after` and the result has `file_hash_before`. Because a run can be a whole library, its undo
may be run again: files an earlier undo of the same batch **on this device** put back (a committed entry
with source `undo:<batch>`, the same path and the same kind) are left out. An undo on another device says nothing about
the files here, because a phone's sync does not carry them (it is off; before, it passed over a file whose size stayed
the same). An app version
that does not know `kind: clean` skips these lines, as it skips any line it cannot read.

**Last clean-up** offers the newest batch of this device with files that are as it left them: not modified
after the entry (2 s allowed), or last written by an undo that left exactly `file_hash_after`. When this
device has none, a batch of another device id (the other device, or this one before it was installed
again) is offered, if three of its files, read here, hold its `file_hash_after`.

### Titles

A song from an ordinary music video has the video's title as its title ("Band - Song", "Song - Band") and the channel as
its artist. The app puts the two tags right, offline, from what the file says and from who the library's other songs are by.

- **Certain**, and only then changed by itself: the title names the song's own artist on one side of a dash or a bar (or in
  front of a quoted song); words about the video stand in brackets, after a bar or at the end ("Official Video", "Lyrics",
  "4K"), never words about a version and never in a title like "Audio"; the artist is a channel of the name in the title
  ("BandVEVO", "Band Official"); or the title is "Artist - Song", the artist is one of at least two other songs, the artist
  tag is a name only a channel has ("Nightly Lyrics"), and nothing in the title says that somebody else made this recording.
  A guest of the artist goes to the title as "(feat. Guest)", written as the video's title has it, when it is not there yet.
- **To check**: anything that can be read two ways, such as a known artist behind the dash, a tag that can be a singer's
  name, and "Band - Intro" or "Band - Reimagined" (the song may be named after the band; without a link nothing is said).
  Nothing at all is said about versions ("2015 Remaster"), classical works, mixes, concerts, several dashes, a song named
  after its band, and a song from elsewhere whose artist is not in its title. A song counts as downloaded by its link or
  its upload date, or by a clean-up on record that took the link out.
- **To check, and looked up**: when the proposal names another artist, MusicBrainz can be asked who is right. Only when it
  confirms the title and the artist are they written, as part of an [enrichment](#enrichments).
- **What the user typed is theirs.** A song whose title was edited in the app and still says so is left alone; one whose
  artist was keeps that artist and is only shown.

Each change is one `tags` entry with title and artist, `source` `titles` (ticked in "Clean up song files", label "Cleaned
the title of <new title>") or `download` (a download's own songs, right when they are there, label "Corrected the title
of <new title>"). File names are not changed, so playlists, lyrics beside the song and "already downloaded" go on working.
Unlike a tag edit it keeps the exact way back on its ready line, in `removed` (above, without `items`): Undo builds the file from before, byte
for byte, and goes by the tags only when that record is gone, or, for a `download`, when the file has changed since but still
says that title and that artist. An app version that does not know it undoes the tags.

In a clean-up a song's title comes first and its extras after it, two entries of one batch. Undo goes the other way
round: putting the extras back gives exactly the bytes the title's change left. A file that could not be put back exactly is
left alone, with a reason. Undo may be run again for the rest, by song and kind.

### Covers

One `playlist_cover` entry per new cover file: `path_after` the file, `path_before` the one that was the cover until then
(null when there was none), `file_hash_after` its BLAKE3 (on the pre-image already) and `file_hash_before` the other's. Undo
puts back what `path_before` was, as a newer file, and only while the playlist still shows what the entry left: that
file, or one that undos of every later change left in its place. The same picture chosen again is a change of its own.
It is refused as well when the playlist was deleted since and a new one of its name was made.

A new playlist's entry comes right after the `playlist_cover` entry that made way for it, in one
batch: undo takes both back, the playlist first. A playlist's delete notes the cover it had in `cover`; its undo puts
that cover back, before the playlist, when another playlist of its name was made in between. An undo of playlists and
covers that failed half way, or was cut off, can be run again for what it did not put back.

An app version that does not know `kind: playlist_cover` skips those lines, and one that does not know `cover` reads the
rest of the line.

### Enrichments

"Enrich songs" and "Clean up and enrich new downloads" write what a lookup found: a title with its artist, a release year, an
album and a genre into a song's tags, lyrics into a new file beside it. A whole run is one batch, every entry with `source: "enrich"`:

- one `tags` entry per song whose tags changed, exactly a tag edit (above), with the label "Enriched <file name>"; all its
  fields are in that one entry. When title and artist are among them its ready line has `removed` as well, as for a corrected
  [title](#titles), and Undo gives the file back byte for byte;
- one `lyrics` entry per new file: `path_after` its path, `path_before` null, `file_hash_after` the BLAKE3 of what
  is to be written, already on the pre-image. The words themselves are not in the journal.

A field is written only when it was empty, when its year cannot be (1900 or older, or one that has not come yet), or
when the user ticked another year; one that changed since the lookup is left alone. The year keeps the field the
format and the file have (`©day`, `TDRC`, `TYER`, `DATE`, `YEAR`). A date of exactly eight digits on a new download is
the day it was put online: a certain answer may take its place.

A title and an artist are written only together, and only for a song whose title reads like another artist's
([to check](#titles)), when MusicBrainz has that song by that artist in about that length and no recording of it by whoever the
artist tag names, or may be the channel of ("Juna Vale Music"). In a song already enriched by itself and undone nothing is written by itself again, and after such an undo its
title and artist are not mentioned at a download either.

A genre is one of the 25 [broad genres](#genres), one text, in the field the format has for it (`©gen`, `TCON`,
`GENRE`). It is written where there is none yet: an empty field, a video category or a word for "unknown", or a list
of keywords, which it takes the place of. A text that lists the song under nothing ("dj set") makes room only when the user
ticked it. A real genre, and a text that may be your own, always stays.

A year or album the file holds in a form the app does not read whole (TYER in an ID3v2.4 tag, a full date in TYER, two
year fields, an m4a field of another data type, one that only an ID3v1 or APE tag has) counts as there and is never
written. The same goes for a genre whose text Undo could not put back to the letter: a number, several values (also of keywords),
spaces around it, or one only another tag has; the clean-up can take a list of keywords with several values out, and its
Undo is byte exact. The same holds under every tag edit: a title, artist, album, album artist, genre or year whose stored form could not
be made again from the journaled value is not changed, with a plain reason.

Undo puts the tags back and takes the lyrics file to the bin, each only while it is as the enrichment left it, the
lyrics file byte for byte. As for a clean-up, the undo may be run again for the rest, and only this device's undos count.
"Last time" in the sheet offers the newest batch of this device with songs that are as it left them. An app version that
does not know `kind: lyrics` skips those lines.

Results that wait are not kept in the library: what an earlier lookup found is worked out again from the engine's cache
(`enrich-cache.sqlite` in the app data folder, with the answers, lyrics text and MusicBrainz' genre votes among them, for at most 180 days), and
`library-<root hash>-lookup.json` beside the index says only what was asked.

## Bins

Nothing is deleted outright; every delete is journaled with the `bin` field.

- **Windows, Linux, macOS:** the system recycle bin. Undo restores from it on Windows and Linux; on
  macOS the app asks you to put the file back from the Trash yourself.
- **Android** (shared storage has no recycle bin): `<root>/_Soundhood/.bin/<yyyy-mm>/<rel path>`, where
  `yyyy-mm` is the month of the delete and `<rel path>` the file's original root-relative path. A move
  on the same volume (atomic rename), so it is instant and safe. Emptied only by an explicit action
  (Settings, Tools, Bin, planned for Phase 2) or after 30 days with a report. Never synced.

## Temp files

- Name: `.soundhood-tmp-<job>` (plus the original extension where the format needs it), in the **same
  folder** as the file it will replace, so the final rename is atomic. Hidden on Windows. Never
  `<file>.tmp` next to the real name: the Proton Drive client picks such files up mid-write.
- Tag write: copy the original to the temp file, write the tags on the copy, re-read and verify it,
  fsync, then rename it over the original. When another program holds the file (the Proton Drive
  client, a player), the rename is retried 3 times, 250 ms apart, then the file is reported as
  "skipped: file in use" and left untouched.
- Landing from another volume (downloads come from the app's data folder): copy to
  `<destination folder>/.soundhood-tmp-<job>`, fsync, rename to the final name, then remove the source.
- Downloads in flight live in `incoming/<job-id>/` in the app's data folder, outside the root, so a
  partial file is never synced.
- **Orphan cleanup:** on every start the app removes the temp files it made itself, and only those:
  names of the exact shape the core mints, `.soundhood-tmp-<id>[-<p|r|c><n>][.<ext>]` with `<id>` the
  32 lower-case hex digits of a journal entry id, anywhere under the root (not inside dot-folders),
  whether or not that entry committed (a temp that outlived its rename is stale either way). Each
  removal is journaled (`kind: cleanup`). A file that merely starts with `.soundhood-tmp-`
  (`.soundhood-tmp-My Song.m4a`) is not one of the app's and is left alone. It removes nothing else.

## The index is a cache

`<app data>/library-<root hash>.sqlite`: SQLite with full-text search (FTS5), per device, outside the
root, never synced, never the source of truth. Delete it and choose **Rebuild index**: the same
library comes back from the files alone. Change detection uses each file's modification time and
size; a rebuild never writes into the library.

Two jobs, never mixed: **Rebuild index** (tags, file stamps, playlist reconciliation, artwork hash)
and **Analyse library** (audio hash, fingerprint, loudness; planned, Phase 2; resumable, per device).
The 0.1.0 JSON tag cache in the app's cache folder is deleted after the first successful index build.

### Dates

Each row keeps two dates, both taken from the file; nothing is looked up online.

- **Added** (`added_at`, unix seconds). The first refresh of an index, and the first one over an index of
  0.3.2 or older, gives every song that is there the earliest of the date its row already has, the file's
  creation time (where the platform tells one: Windows does, Android does not) and its modification
  time. Times before 2000 or in the future are left out; when nothing is left it is the moment the file
  was first seen. A song that appears after that was added when it appeared: its creation time where
  there is one, else that moment. Its modification time is not asked, so an old album copied in today
  is new today. When a new file was created later than now, the clock is behind, and the file's time is
  taken. From then on the date stays: a tag edit, a move, an undo, a delete brought back or a Rebuild
  never makes a song newer. A row whose file goes away leaves its date in `removed_dates`; a file that
  comes back with the same time and size (under its own name, or as the only one with them) gets it back.
  A tag edit on Windows keeps the file's creation time, so an index made afresh still finds the date. On
  the phone an edited file only has its new modification time: there the date is as old as the index (a
  deleted index forgets it). `meta.added_dates` records that the first refresh is done.
- **Year** (`year`, with `release_date` as written): from the release date tag: four digits, or a
  date that has them (`20190301` as YouTube downloads carry it, `2019-03-01`, `01/03/2019`,
  `1 Mar 2019`). Dates 0.3.2 kept without finding a year in them get theirs once, at the first open
  (`meta.release_years`); no file is read for it. A lookup ("Enrich songs") counts a year of 1900 or older, or one that
  has not come yet, as missing; the list shows it as it is until it is replaced.

Both came without a new schema version: `removed_dates` is made beside the schema when it is missing, and
0.3.2 does not look at it, so 0.3.2 still opens the index.

### Genres

The `genre` column holds every genre value of a file's tag, as written, joined with `; `. What the app
lists a song under is worked out from it each time (`core/src/genres.rs`) and never written back, so a
tag keeps its own text.

- `;` separates the values of a tag (NUL in ID3). Inside one value `,`, `|` and a `/` with spaces around it
  separate genres, but not inside brackets ("Techno (Raw / Deep / Hypnotic)"). A tight `/` ("Hip-Hop/Rap") and `&` are part
  of a name, and so is everything in a name of the table ("Folk, World, & Country").
- An ID3 code that is the whole value ("17"), or in brackets at its start ("(17)"), reads as its name ("Rock"). A number
  beside other texts ("Adele, 21") is no code.
- The 14 YouTube upload categories ("Music", "People & Blogs") and the words "Unknown", "<unknown>", "Unknown Genre",
  "No Genre", "Genre", "n/a", "None", "Default", "Undefined", "Unclassified", "Misc", "Miscellaneous" and "Various" are no
  genre: a song with nothing else has none.
- Spellings that differ in case, accents, spaces, hyphens or underscores are one genre, and so are a
  few known others ("Hip-Hop/Rap" and "Hip-Hop", "R&B/Soul" and "Soul & R&B", "DnB" and "Drum & Bass").
- A table of real genres (`core/src/genres/`) says what a genre is: every official genre name of MusicBrainz, the
  names of ID3, iTunes and other shops and some other spellings, each with one of 25 broad genres or none. A song is listed under
  the **broad** genres of the real ones its tag names ("Thrash Metal; Deep House": Metal, House & Techno).
- Any other text (an artist, an album, a keyword, "dj set") lists the song under nothing. A song listed under nothing
  has no genre yet.
- One exception, so that a genre you typed in yourself does not vanish: a tag with **exactly one** text that has no
  broad genre ("Dungeon Swing", "Christmas Music") lists the song under that text. It must be short (40 characters,
  four words), hold no word of videos (mix, set, dj, live, official, remix and the like) and not be the song's own
  title, artist or album. So a list of keywords never shows.
- **A list of keywords**, which the clean-up may take out, is one that is clearly a video's. Of all genre texts of a file at
  least three are no known genre, and two of those hold a word of videos or are the song's own title, artist or album; or
  the list has ten texts or more. A list that starts with a real genre, or names two, is taken for your own
  ("Classical; Piano; Chopin; Nocturnes", "Jazz; Bebop; Saxophone; 1957"): it counts as keywords only with ten texts or more
  and two that are clearly a video's.

The 25 broad genres, as they are shown and written: Rock, Metal, Punk, Indie & Alternative, Pop, Singer-Songwriter,
Italian Songwriters, Folk, Country, Blues, Jazz, Soul & R&B, Funk & Disco, Hip-Hop, Electronic, House & Techno,
Drum & Bass and Dubstep, Ambient, Reggae, Dub, Classical, Film & Game Music, Latin, World, Vocal & Easy Listening.

**A song with no genre yet**, for a lookup: every song that is listed under nothing, and one with a list of keywords, also
when the list names a real genre. A lookup finds one broad genre from votes of MusicBrainz' users; the votes themselves are
never written to a file.

New downloads carry a genre only when the site itself gives one, or the downloaded file has one: never a video's
category or keywords.

An index made by an earlier version holds only the first value of a tag that has several, until the
file changes or **Rebuild index** runs.

### Rows read later

Rows seeded from the 0.1.0 tag cache were never read (`codec` is NULL), so they have no year and no genre.
They are read in the background after a scan, a few files at a time, and the first list never waits for it. What
is read stays read, so a run that was cut off goes on at the next start. A file that reads whole and is
no audio file the app knows is marked (`codec` empty) and not tried again until it changes; one that is
online only (a cloud placeholder: reading it would download it), in use, gone, or not readable just now
(a lock, a drive that stumbled) waits for the next scan.

## Manifests (snapshots)

A manifest lists every user file with its size and BLAKE3 hash. It is how "nothing changed" is proven.

```json
{
  "root_name": "Music",
  "files": [
    { "rel": "Chill/Song - Artist.m4a", "size": 4123456, "blake3": "<64 hex digits>" }
  ]
}
```

- Scope: audio files and `_Playlists/**` (the covers too, not the phone's `.nomedia` beside them). `_Soundhood/` is excluded (the journal and queues change in
  every session).
- Produced by `soundhood-tools manifest <root> <out.json>`; PowerShell wrappers save snapshots to
  `_Soundhood/snapshots/<date>.json` and compare two of them, printing `Identical` or the changed
  paths ([OWNER_GUIDE](OWNER_GUIDE.md#take-a-library-snapshot-and-compare-two)).

## File names

Existing names are kept exactly as they are. New downloads are named `<Title> - <Artist>.<ext>`; the
artist-side form (how featured artists are written) is read off the library's own conforming files and
recorded in [DECISIONS](DECISIONS.md). Renaming an existing file needs the user's confirmation (Tidy,
planned, Phase 2). Characters Windows or Proton Drive reject are replaced, a name that is taken gets
` (2)`, ` (3)`, and no file is ever overwritten or renamed to make room.

## Sync plan (planned, Phase 6)

On the PC the Proton Drive app mirrors the library root and Soundhood never talks to Proton itself. On
the phone the app runs rclone's `protondrive` backend. **The phone's sync is off while it is rebuilt**: the app only
looks (Check Proton Drive in [SCREENS](SCREENS.md#check-proton-drive)). Up to 0.3.5 it ran `rclone copy` down and
then up with `--size-only`. That is not "never overwrite": `rclone copy` replaces any destination whose
size or checksum differs, and since it never deletes, a rename on one device becomes a duplicate on
the other. The plan below came before the rebuild. **Do not simplify it back to one `rclone copy`.**

Ground rules:

- rclone 1.75.2 or newer (1.75.0 wrote files the Proton apps could not decrypt), identifying itself
  honestly as `external-drive-soundhood@<version>`.
- Cached session tokens are reused; no login per run (Proton answers repeated logins with 429).
- `--tpslimit 4 --checkers 2 --transfers 2 --protondrive-replace-existing-draft=true`; nothing is
  ever deleted on either side; long intervals between runs.
- Explicit file lists (`--files-from --no-traverse`): listing a large Proton tree takes minutes and
  triggers throttling.
- Proton stores no modification times, so `--update` is unavailable; it does expose SHA1.

**Two sets, two comparison modes.** The *text set* is `_Playlists/**`, `_Soundhood/**` (without
`.bin/`, `conflicts/`, `snapshots/`), `**/*.lrc` and `**/*.json`, compared with `--checksum` (a
reordered playlist keeps its byte count). The *audio set* is the audio files, with `--size-only` as
rclone's transfer check.

**rclone never overwrites an existing file, in either direction.** Base passes run with
`--ignore-existing` and copy only what is missing on one side; changes are propagated explicitly by
the core:

1. **Round 1, text down.** `_Playlists/**`, `_Soundhood/**` and the `.lrc` list come down with
   `--ignore-existing`. The core then union-merges the per-device files (queues, smart rules). For a
   text file present on both sides whose remote SHA1 differs from the local hash: playlist twins and
   `name (1).m3u8` conflict copies are union-merged into the canonical playlist (merged file written
   and verified first, the twin to the bin, journaled, listed in the sync report); any other text
   file's remote copy goes to `_Soundhood/conflicts/<device-id>/<rel path>` and is listed, never
   resolved automatically.
2. **Tombstones.** Before anything goes up, the core reads every device's journal (just synced in
   round 1) and (a) leaves out every `path_before` of committed rename, move and delete entries, so a
   renamed file is never uploaded again under its old name, and (b) proposes in Tidy to move those
   stale copies to the bin on the device that still has them (journaled, undoable). On the PC this
   reads "N files the phone renamed or removed - move the old copies to the recycle bin?".
3. **Round 2, plan and audio.** The file set is recomputed from the freshly merged playlists (the
   selected playlists and their `.lrc` sidecars); audio comes down with `--ignore-existing`, then audio
   and text go up with `--ignore-existing`.
4. **Explicit up pass.** Files this device changed since its last successful sync (its journal entries
   plus playlist, `.lrc`, queue and smart-rule writes recorded in the index's sync state) go up from a
   file list **without** `--ignore-existing` (size check for audio, checksum for text). A remote file
   whose SHA1 differs from the local pre-change hash (the other device changed it too) is first
   captured to `conflicts/` and listed; it is never overwritten blind.

Missing remote files are reported, not treated as a failed run. Audio twins are reported, never
resolved automatically. Per-device files under `_Soundhood/` cannot conflict by construction.

**Selective sync by playlist** is the default: the chosen playlists, `_Playlists`, `_Soundhood` and
the `.lrc` sidecars of selected tracks. A full-library sync is a separate, explicit action with a
warning. Sync runs in an Android foreground service with a progress notification and Cancel, waits
for Wi-Fi and charging by default, warns when a VPN is on (Proton's challenge pages cannot be shown
through rclone, so the run would just look stuck), and resumes from its saved position after the
system's background-time limit. Sync stays optional: the app works fully with it off.
