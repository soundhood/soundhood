# soundhood-core: module contracts (Phase 0)

The lead owns this file, `src/api.rs`, `src/model.rs`, `src/error.rs`, `src/lib.rs`,
`src/index/schema.sql` and `Cargo.toml`. Implementers own the module internals listed below and
keep the signatures shown here. A needed signature change or a new dependency is an
**interface change request**: write it at the top of your report; do not change it silently.

Conventions for every module:

- Errors: `crate::Result<T>` / `crate::Error`. No `unwrap()` on I/O or user data outside tests.
- Paths: user-file positions are `RelPath` (forward slashes, characters exactly as on disk; never
  NFC-normalise an existing name: NTFS treats an NFD name and its NFC twin as two files). Compare with
  `RelPath::key()` / `model::path_key()` (NFC + lower-case). Absolute paths only at the edges
  (`Library::abs`).
- Every function that writes, renames, moves or deletes a **user file** (audio,
  `_Playlists/**/*.m3u8` or a playlist cover) is `pub(crate)` and is called only from `ingest::tagwrite`.
  Reads are `pub`.
- No threads or runtimes are created by the core except `rayon` for parallel reads.
- Unit tests sit next to the code (`#[cfg(test)]`); cross-module tests go in `core/tests/`.
  Use `tempfile` for scratch libraries, never a real library path.
- Comment density matches the existing host code: a doc line on every pub item, short "why" comments
  where behaviour is subtle; no banner comments.

## model (lead): `src/model.rs`

`RelPath`, `DeviceId`, `Platform`, `Library { root, device, platform }`, `Track` (the UI's wire
shape; `added_at` unix seconds, `year` number or null and `genres` array of strings, empty when there are
none; all three optional for a reader), `PlaylistFile { name, entries, cover }` (`cover`: the picture the user
chose, by its file name, left out when none; only the api facade fills it in), `TagSet` (Option fields; `None` =
untouched, `Some("")` = clear).

## genres: `src/genres.rs`

```rust
pub const VIDEO_CATEGORIES: [&str; 14];                   // YouTube upload categories, no music genre
pub fn is_video_category(genre: &str) -> bool;            // what the clean-up may take out, nothing more
pub fn is_placeholder(genre: &str) -> bool;               // a video category, "", Unknown, n/a, None, Misc, ... (NO_GENRE)
pub fn split_genres(raw: &str) -> Vec<String>;            // the texts of a tag, each once, without placeholders
pub const BROAD_GENRES: [&str; 25];                       // what songs are grouped under, as shown and written
pub struct KnownGenre { pub name, pub broad: Option<&'static str>, pub official: bool /*in MusicBrainz' list*/ }
pub fn known_genre(genre: &str) -> Option<KnownGenre>;    // the table's row, however it is spelled; None: no genre
pub fn official_genre(name: &str) -> Option<KnownGenre>;  // MusicBrainz' own name, letter for letter
pub struct SongNames<'a> { pub title, pub artist, pub album } // in a genre tag these are no genre
pub fn listed_genres(raw: &str, song: &SongNames) -> Vec<String>; // what a song is listed under (Track.genres)
pub fn is_keyword_list<S: AsRef<str>>(values: &[S], song: &SongNames) -> bool; // all genre values of one file: a video's keywords
pub enum GenreTag { Missing, Placeholder, Keywords, Unclear, Real }   // JSON: "missing", "placeholder", "keywords", "unclear", "real"
pub fn genre_tag<S: AsRef<str>>(values: &[S], song: &SongNames) -> GenreTag; // all genre values of one file; only Real has a genre
pub fn genre_name(genre: &str) -> String;                 // one genre as the app writes it
pub fn genre_key(genre: &str) -> String;                  // two spellings are one genre: equal keys
```

The one place for genre text: the list of songs (`Track.genres`), the clean-up and the lookups ask here. **The table** (`src/genres/table.rs`): `musicbrainz.txt` is the official list as fetched (2,228
names), `table.tsv` gives each a broad genre or `-`, `more.tsv` adds ID3, iTunes, other shops and other spellings (433). Checked by
hand, looked up by `genre_key`; nothing guesses at run time. **Listing**: the broad genres of the known texts; a text
that is no known genre lists the song under nothing. Exception: exactly one text in the tag, without a broad genre, at
most 40 characters and 4 words, with a letter, without `#`, `@`, `:`, `|`, without a word of videos (`VIDEO_WORDS`: mix,
set, dj, official, ...) and not the song's own title, artist or album, is listed under itself. A text that is no name as
a whole but whose parts around a tight `/` all are ("Rock/Blues") is both. **Keyword list**, over all texts of a file
(placeholders do not count): at least three are no known genre, and either two of those are clearly a video's (one of
`VIDEO_WORDS`, or the song's own title, artist or album), or the list is long (ten texts or more). A list that starts with a
known genre or names two ("Classical; Piano; Chopin; Nocturnes", "Jazz; Bebop; 1957; ...") is somebody's own: it is one only
when it is long and has the two. **`Unclear`**: neither, and the song is listed under nothing ("dj set", "Other", "Moon
Polka; Dungeon Swing"); so every song under "No genre yet" is `Missing`, `Placeholder`, `Unclear` or has `Keywords`, and
only `Keywords` may be listed too, by the real names among them. `;` and NUL separate the values of a tag; inside one, `,`, `|` and a `/` with spaces around
it separate genres, never inside brackets ("Techno (Raw / Deep / Hypnotic)") and never in a name of the table; a tight `/` and `&` never do, and a value with a piece that starts with `&` is one genre.
ID3 codes become names where they are the whole value (`17`, `RX`, `CR`) or stand in brackets at its start (`(17)`); a number beside other texts ("Adele, 21") is a text. Keys ignore case, accents, spaces, hyphens and underscores;
a small table joins other spellings of one genre (`Hip-Hop/Rap` = `Hip-Hop`, `R&B/Soul` = `Soul & R&B`), never a
genre with a broader one. Nothing here changes a file. The UI's `genreKey` (`app/src/lib/genres.ts`) is a port of
the key for names this module gives, held to the same vectors (`tools/screenshot/genre-keys.json`). The other names its
search knows a broad genre by (`app/src/lib/genre-words.json`) are held to the table.

## titles: `src/titles/`

```rust
pub struct Known;                                         // who the library's songs are by
impl Known { pub fn of<'a>(artists: impl IntoIterator<Item = &'a str>) -> Known } // every song's artist tag, the asked-about one's too
pub struct SongText<'a> { pub title, pub artist, pub album, pub file_name: &'a str, pub from_link: bool }
pub struct TitleFix { pub title: String, pub artist: String, pub certain: bool, pub reason: String /*plain words*/,
                      pub other_way: Option<Names> /*never serialized*/ }
pub fn suggest(song: &SongText, known: &Known) -> Option<TitleFix>; // None: right as it is, or nothing can be said
pub struct Names { pub title: String, pub artist: String }
pub struct Offer { pub names: Names, pub other_way: Option<Names> /*the two sides of the dash changed*/, pub reason: String }
pub fn offer(song: &SongText, known: &Known) -> Option<Offer>;      // another artist that is not certain
```

What a song's title and artist should be when its tags came from a video. Pure: no network, disk or index. Titles are read
with `src/text.rs` (inside the core, shared with `enrich`): one title reader, not two. The order, first that fits:

1. **Words about the video** go (brackets that hold nothing else; a part after a dash or bar, with "HD" and the like right
   behind it; "Official Video" or "Lyric Video" at the end), but never what is left is nothing, an artist's name or only
   words about a version. One word in brackets ("Audio") goes only where a link shows that a video is behind the song. Single
   words after a bar or at the end ("Audio", "HD"), and brackets that start like a sentence ("In the Video"), are only to
   check; so is a title that is another artist's name, unless the tag is an artist of other songs.
2. **One side is the song's own artist** (`Own`: channel endings, "The", case, accents and spaces do not count; several in
   any order): the other side is the title: certain. Its guests go to the title as written ("feat. AC/DX" is one name), unless
   they stand there after "feat." or "with"; when the title names only some of them it is to check. Not certain when that side is a version, a part number, a
   year or one word that can be either ("Radio"), not when the file is named after the song's details
   ("Title - Artist") and the title starts with the artist, and not for the second artist of several or for a side that
   names more artists. With the artist in front a wider list of version words, in several languages, makes it at most one to
   check, and nothing without a link: "Band - Reimagined" can be a version of the song named after the band.
3. **Neither side is** (link songs only): certain only as "Artist - Song", when the first is an artist of two other songs or
   more and the second of none, the tag is a name only a channel has ("Nightly Lyrics", "Some Records") that is nowhere in the
   title, the song has no details (album, file name), and the song's side says nothing about whose recording it is: no
   bracket but guests, "Live (at ...)" and a remaster, no "by", no instrument, no year, no version. A tag that reads like a
   singer's name can be right: it is the singer's first song here, or a cover. Else to check, or nothing.
4. **The artist alone** ("BandVEVO"): certain when another song has that artist with its spaces.

Nothing is said about classical works ("Composer - Work"), three parts and more (unless all but two are versions),
both sides the artist, and for a song that is not from a link anything that is not certain. A song that is right gives
`None` again, so running it twice changes nothing more.

**The offer** is for who can ask somebody (`enrich`): what `suggest` says when it is not certain and the artist is another
one than the tag's. Words about the video that are certain to go are gone in it. `other_way` is there when neither side of
the dash is the song's own artist: which one sings is then only the more likely one.

## fs: `src/fs/` (zone: core-foundation)

```rust
pub const APP_DIR: &str = "_Soundhood";
pub const PLAYLISTS_DIR: &str = "_Playlists";
pub const TMP_PREFIX: &str = ".soundhood-tmp-";

pub fn is_audio_file(name: &str) -> bool;                 // same extension list as the old host
pub struct FileStamp { pub rel: RelPath, pub mtime: i64 /*unix s*/, pub created: Option<i64> /*unix s*/, pub size: u64 }
pub fn scan(root: &Path) -> Result<Vec<FileStamp>>;       // walk; skips _Soundhood/, _Playlists/, dot-dirs,
                                                          // TMP_PREFIX files; only audio files; sorted by rel
pub fn stamp(abs: &Path) -> Result<(i64, u64)>;
pub fn stamp_if_local(abs: &Path) -> Result<Option<(i64, u64)>>; // None: online only (a cloud placeholder)
pub fn file_hash(abs: &Path) -> Result<String>;           // blake3 hex of the bytes
pub fn device_id(app_data_dir: &Path) -> Result<DeviceId>;// read or create <app data>/device-id (uuid v4),
                                                          // write-then-rename
pub(crate) fn tmp_path(dir: &Path, job: &str, ext: &str) -> PathBuf; // <dir>/.soundhood-tmp-<job>.<ext>
pub(crate) fn create_hidden(path: &Path) -> Result<File>; // FILE_ATTRIBUTE_HIDDEN on Windows
pub(crate) fn copy_to_tmp(src: &Path, job: &str) -> Result<PathBuf>; // same dir, hidden, fsync'd; keeps the
                                                          // mode (unix) or the creation time (Windows)
pub(crate) fn fsync(path: &Path) -> Result<()>;
/// Atomic replace of `dest` by `tmp` (same volume). On Windows sharing violations / EACCES:
/// 3 retries, 250 ms apart, then Error::InUse.
pub(crate) fn atomic_replace(tmp: &Path, dest: &Path) -> Result<()>;
/// Rename within the root; refuses (Error::Exists) when the destination exists, case-insensitively.
pub(crate) fn rename_no_clobber(from: &Path, to: &Path) -> Result<()>;
/// Cross-volume landing: copy to <dest dir>/.soundhood-tmp-<job>, fsync, rename to dest, then remove src.
pub(crate) fn stage_move(src: &Path, dest: &Path, job: &str) -> Result<()>;
/// The two halves of stage_move, so ingest can journal / crash-test between them.
pub(crate) fn stage_copy(src: &Path, dest: &Path, job: &str) -> Result<PathBuf>; // returns the staged temp
pub(crate) fn stage_finish(staged: &Path, dest: &Path, src: &Path) -> Result<()>;
/// The Android bin, compiled and tested on every platform (to_bin selects it on Android).
pub(crate) fn to_app_bin(lib: &Library, rel: &RelPath) -> Result<BinRecord>;
/// Delete to a bin. Desktop: OS recycle bin via `trash` (cfg not android). Android: move to
/// <root>/_Soundhood/.bin/<yyyy-mm>/<rel_path> (same volume). Returns where it went.
pub(crate) fn to_bin(lib: &Library, rel: &RelPath) -> Result<BinRecord>;
pub(crate) fn restore_from_bin(lib: &Library, rec: &BinRecord) -> Result<()>; // Windows/Linux/Android;
                                                          // macOS -> Error::Refused("restore from the Trash")
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct BinRecord { pub kind: BinKind /*os|app*/, pub original: RelPath, pub bin_rel: Option<RelPath>,
                       pub deleted_at: i64 /*unix seconds*/ }
// Read-only refusals: tags::write -> Error::Refused("read-only: …"), atomic_replace -> Error::Refused("read-only file: …").
// Ingest checks read-only up front (on Windows the temp copy is writable, so the refusal would otherwise come late).
// TagRead.bitrate is kbps. Restoring from the OS recycle bin lists the whole bin (trash crate): slow on a full bin.
pub fn list_tmp_files(root: &Path) -> Result<Vec<RelPath>>; // every TMP_PREFIX file under the root
pub(crate) fn remove_file(abs: &Path) -> Result<()>;      // only for the core's own temp files
```

## tags: `src/tags/` (zone: core-foundation)

lofty **0.25.x**. Round-trip tests per container (m4a, mp3, flac, opus, ogg) against the fixture
audio in `core/fixtures/audio/`.

```rust
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct TagRead { pub title: String, pub artist: String, pub album: String, pub album_artist: String,
  pub genre: String /*the first one*/, pub genres: Vec<String> /*every value, as written*/,
  pub year: String, pub comment: String, pub duration_ms: u64, pub codec: String,
  pub bitrate: Option<u32>, pub sample_rate: Option<u32>, pub has_art: bool,
  pub art_hash: Option<String> /*blake3 hex of the chosen picture bytes*/ }
pub fn read(abs: &Path) -> Result<TagRead>;               // primary tag, else first tag; trims; never panics
pub fn read_lenient(abs: &Path) -> TagRead;               // old read_tags semantics: errors -> empty fields
pub fn cover_art(abs: &Path) -> Result<Option<Vec<u8>>>;  // front cover preferred, else first picture
pub fn lyrics(abs: &Path) -> Result<Vec<String>>;         // every lyrics text, the primary tag's first
/// Applies `changes` to the file at `path` (always a temp copy): WriteOptions remove_others(false),
/// respect_read_only(true); keeps ID3v2.3 only if the file already had it; creates the primary tag if
/// missing. `Some("")` removes the field.
pub(crate) fn write(path: &Path, changes: &TagSet) -> Result<()>;
/// Re-read `tmp` and check: duration within 1 s and codec equal to `before`; every field in
/// `changes` now has its intended value; every other field equals `before`.
pub(crate) fn verify(tmp: &Path, before: &TagRead, changes: &TagSet) -> Result<TagRead>;
pub fn tagset_of(r: &TagRead) -> TagSet;                  // full pre-image for the journal

// Clean-ups (`tags/lossless/clean/`): the extras a download leaves in a file.
pub enum CleanKind { Comment, Description, Link, Encoder, Purchase, VideoGenre, KeywordGenre, ExtraPicture, Text, Other }
pub struct Extra { pub kind: CleanKind, pub name: String, pub text: String /*one line, cut*/, pub bytes: u64 }
pub struct Analysis { pub extras: Vec<Extra>, pub kept: Vec<String> /*items no rule knows: kept*/ }
pub fn extras(abs: &Path) -> Result<Analysis>;            // reads the tag only; Refused = cannot be cleaned
pub(crate) mod clean { plan(path, kinds) -> Option<Plan { recipe, back, extras, .. }>;
  check(tmp, &plan, &before) -> Option<String>; } // Some = the copy is right, but the file itself then reads differently
```

What is an extra is decided by the explicit lists in `clean/rules.rs`; an item no list names is kept and
reported, except a freeform one (an MP4 `----` atom, TXXX, a Vorbis comment), which is `Other`. A
genre goes only when every genre in the file is a YouTube upload category (`genres::is_video_category`;
Comedy is a real genre and stays), or when all of them together are a list of keywords (`genres::is_keyword_list`, a
kind of its own; the scan shows the whole text of every one, all genre values of a file together, and the journal line
keeps 600 characters of each item). A numeric genre, or a
value that is empty or cannot be read, keeps them all. Always kept: title, artist, album, album artist, date, track and disc numbers, front cover, real
genres, lyrics, ReplayGain / R128 / iTunNORM, iTunSMPB and the LAME/Xing frame, MusicBrainz / AcoustID /
Discogs ids, compilation and gapless flags, chapters, sort names, credits, DJ programs' data, and the
audio. The file is changed in place by a byte recipe, never re-encoded, and keeps its size (the room
becomes padding), so no chunk offset, page or frame moves. Formats: MP4/M4A, ID3v2.3/2.4 at the start
of MP3 and ADTS AAC, FLAC, Ogg Vorbis/Opus/Speex. ID3v1 and APE tags are kept as they are and reported.
Refused: other formats (WAV, AIFF, WMA), ID3v2.2, unsynchronised tags, extended headers, footers, data in the
ID3v2 padding, a tag of nothing but extras (ID3v2), more than one `moov`/`udta`/comment block, multiplexed Ogg,
Opus data after the comments that must be kept, and whatever the item snapshot refuses.

## lyrics: `src/lyrics/`

Reads only, never online. What counts as lyrics: docs/LIBRARY_FORMAT.md, "Lyrics".

```rust
pub const MAX_BYTES: u64;                                 // 1 MB; a longer source is passed over
pub enum LyricsKind { Timed, Plain }                      // "timed" | "plain" on the wire
pub struct LyricLine { pub time: Option<f64> /*seconds; None in plain lyrics*/, pub text: String /*"" = a break*/ }
pub struct Lyrics { pub kind: LyricsKind, pub generated: bool, pub lines: Vec<LyricLine> }
/// `<stem>.lrc`, else `<stem>.txt`, else the tags; the first with any words. An error for a path outside
/// `root` (a `..`, a linked folder) or that is not an audio file there; a broken source is no error.
pub fn find(root: &Path, abs: &Path) -> Result<Option<Lyrics>>;
```

The parser takes anything (bounded: 5,000 lines of 500 characters) and never panics.

## playlist: `src/playlist/` (zone: core-foundation)

Ported from the host **behaviour-identical** (format: `#EXTM3U\n` + one entry per line + `\n`, LF;
reader strips BOM, trims, skips blanks and `#` lines, turns `\` into `/`; membership compares
case-insensitively; names sanitised like `sanitize_folder_name`). Added: comparisons use NFC +
lower-case keys; entries are read and written byte-exact, so re-serialising an existing playlist is
byte-identical (including an NFD entry).

```rust
pub fn list(root: &Path) -> Result<Vec<PlaylistFile>>;    // sorted by lower-cased name; .m3u8 and .m3u
pub fn read(root: &Path, name: &str) -> Result<PlaylistFile>;
pub fn file_rel(name: &str) -> Result<RelPath>;           // "_Playlists/<clean>.m3u8"
pub fn sanitize_name(raw: &str) -> Result<String>;
/// Pure transforms (no I/O), used by tagwrite to compute the after-image:
pub fn with_added(entries: &[String], add: &[RelPath]) -> Vec<String>;   // no duplicates (case-insensitive)
pub fn with_removed(entries: &[String], remove: &[RelPath]) -> Vec<String>;
pub fn with_path_replaced(entries: &[String], from: &RelPath, to: Option<&RelPath>) -> Vec<String>;
pub fn render(entries: &[String]) -> String;
/// Which playlists mention `rel` (case-insensitive): for move/rename/delete consistency.
pub fn containing(root: &Path, rel: &RelPath) -> Result<Vec<PlaylistFile>>;
/// One playlist per first-level folder, filename order; never overwrites an existing playlist.
pub fn plan_from_folders(root: &Path, stamps: &[FileStamp]) -> Result<Vec<PlaylistFile>>;
/// The sole m3u8 writer: write-then-rename through a hidden temp in `_Playlists/`.
pub(crate) fn write(root: &Path, name: &str, entries: &[String], job: &str) -> Result<()>;
```

### Playlist covers: `src/playlist/covers.rs` (read), `src/ingest/cover.rs` (write)

The files and why they are never changed: docs/LIBRARY_FORMAT.md, "Playlist covers".

```rust
pub const COVERS_DIR: &str = "_covers";                   // inside _Playlists/
pub const MAX_BYTES: usize = 2 * 1024 * 1024; pub const MAX_SIDE: u32 = 2048; pub const MIN_SIDE: u32 = 64;
pub fn key(name: &str) -> String;                         // first 16 hex of blake3(model::path_key(name))
pub struct CoverFile { pub key, pub time: u64 /*unix ms*/, pub id /*8 hex*/, pub mix: bool }
impl CoverFile { pub fn parse(name: &str) -> Option<CoverFile>; pub fn name(&self) -> String; }
pub fn fill(root: &Path, playlists: &mut [PlaylistFile]); // sets `cover`; a folder that cannot be read = the mix
pub fn picture(root: &Path, cover: &str) -> Result<Vec<u8>>; // only by a cover's own name; checked as below
pub fn check(bytes: &[u8]) -> Result<()>;                 // JPEG start, a frame header a web view draws, the limits,
                                                          // and the end mark (FF D9, zeros may follow): not cut off
pub(crate) fn keep_out_of_gallery(lib: &Library);         // Android: an empty .nomedia, at open, scan and every write
pub fn before_sync(root: &Path);                          // the folder and its .nomedia, before a phone's sync starts
// ingest
pub enum NewCover { Picture(Vec<u8>), Mix }
pub(crate) mod cover { fn set; fn reset_for_new; fn reset_for_deleted; fn noted; fn take_back; fn undo; fn goes_with;
  fn same_list; fn net; }
```

- **Every change is a new file**: pre-image with the bytes' hash -> folder and `.nomedia` -> hidden temp, fsynced, hashed
  -> last look (the newest file is still the one seen) -> `place_new` -> commit. Nothing is changed or removed.
- **Time**: the clock, or one more than the newest time of that key when the clock is behind; refused when no later
  time can be written.
- **Undo** writes one more file with what was there before (the earlier picture's bytes, checked against the journaled
  hash, or the mix). It is refused ("changed since, not undone") unless the playlist still shows what the entry left:
  that file, or one that undos of every later change left in its place (`choice`: a file an undo wrote stands for the
  earlier choice; one of a change of its own stands for itself, also with the same picture). It is refused too when the
  playlist was deleted since and a new one of its name made and kept. The earlier picture gone: "not undone: the earlier
  picture is not there any more". One that could not be read when it was replaced showed the mix, so that comes back.
- **A delete notes the cover** (`JournalEntry.cover`: the file's name, or "mix" when there was none). When another
  playlist of the name was made in between, its undo writes the noted cover first, in the same batch, so the playlist is
  never seen with the other one's. Any other cover that came meanwhile (the other device's) stands. A failed write of the
  playlist takes it back. A cover file alone does not make a delete count as undone.
- **A new playlist** (`PlaylistCreate`, `PlaylistAdd` of a name that is not there, `PlaylistsFromFolders`) whose name has
  a picture: the mix is written first, in the same batch, so no new playlist is ever seen with an old picture. The
  entry has no report row and is not counted; its undo follows the playlist's (`goes_with`), and a newer cover stands.
  When the playlist cannot be made the picture is put back, and the two entries count for nothing (`net`).
- **Trouble with a cover never stops a playlist.** A folder that cannot be listed shows the mix, so nothing is written;
  a mix that cannot be written, or a cover that cannot be put back, is a failed row ("its old cover is still there: ...",
  "cover not put back: ..."), without the system's error number.
- The playlist must be there, in any case or Unicode form and whoever wrote it; its own file is not touched.

## ingest: `src/ingest/` (zone: core-writepath)

The one write path. Journal: `<root>/_Soundhood/journal/<device-id>/YYYY-MM.jsonl`, append-only,
one JSON object per line, fsync after each append. An operation writes a pre-image line
(`committed:false`) before touching the file and a commit line (same `id`, `committed:true`, hashes
after) once the file is in place. Readers fold lines by `id` (last line wins; `removed` is kept from the
line that has it, a clean-up's ready line).

```rust
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct JournalEntry { pub id: String, pub ts: i64 /*unix ms*/, pub device: DeviceId,
  pub kind: Kind, pub path_before: Option<RelPath>, pub path_after: Option<RelPath>,
  pub tags_before: Option<TagSet>, pub tags_after: Option<TagSet>,
  pub file_hash_before: Option<String>, pub file_hash_after: Option<String>,
  pub playlists_touched: Vec<PlaylistChange>, pub bin: Option<BinRecord>,
  pub source: String /*"user" | "undo:<batch>" | "cleanup" | "titles" | "download" | ...*/, pub batch: String,
  pub label: String /*plain words for the UI*/, pub committed: bool }
#[serde(rename_all = "snake_case")]
pub enum Kind { Tags, Rename, Move, Delete, Playlist, PlaylistCreate, PlaylistDelete, Ingest, Cleanup, Clean, Lyrics,
  PlaylistCover } // a reader that does not know a kind skips its lines
// JournalEntry.removed: Option<Removed { items, back: Vec<BackPiece>, stored }> (Kind::Clean and corrected titles; LIBRARY_FORMAT "Clean-ups")
// JournalEntry.cover: Option<String> (a playlist's delete only; LIBRARY_FORMAT "Covers")
pub struct PlaylistChange { pub name: String, pub before: Option<Vec<String>>, pub after: Option<Vec<String>>,
  pub before_hash: Option<String>, pub after_hash: Option<String> } // None = file absent

pub mod journal {
  pub fn append(lib: &Library, e: &JournalEntry) -> Result<()>;
  pub fn read_device(root: &Path, device: &DeviceId) -> Result<Vec<JournalEntry>>; // folded, oldest first
  pub fn read_all(root: &Path) -> Result<Vec<JournalEntry>>;                       // every device
}

pub enum Op {
  WriteTags { rel: RelPath, changes: TagSet },
  Move { rel: RelPath, to_folder: String },   // keeps file name; Error::Exists if taken
  Rename { rel: RelPath, to: RelPath },
  Delete { rel: RelPath },                    // to the bin; playlists updated in the same batch
  PlaylistAdd { name: String, rels: Vec<RelPath> },
  PlaylistRemove { name: String, rels: Vec<RelPath> },
  PlaylistCreate { name: String },
  PlaylistDelete { name: String },            // the .m3u8 goes to the bin; its cover files stay
  PlaylistCover { name: String, cover: NewCover }, // one new file in _Playlists/_covers/
  PlaylistsFromFolders,
}
#[derive(Serialize, Clone, Debug)]
pub struct BatchReport { pub batch: String, pub applied: Vec<Applied>, pub skipped: Vec<Skipped>,
  pub failed: Vec<Failed>, pub aborted: bool }
pub struct Applied { pub label: String, pub path_before: Option<String>, pub path_after: Option<String> }
pub struct Skipped { pub path: String, pub reason: String } // "file in use", "read-only", "playing now", ...
pub struct Failed  { pub path: String, pub error: String }

pub mod tagwrite {
  /// Applies ops in order as one batch. Tier-1 mechanics for audio files (journal pre-image ->
  /// hidden temp copy -> tag write -> verify -> fsync -> atomic replace with retries -> commit line);
  /// m3u8 consistency rewrites happen inside the same batch. 3 consecutive verify failures abort.
  /// Read-only and in-use files are skipped, not failed, and never abort the batch.
  pub fn apply(lib: &Library, ops: Vec<Op>, opts: &ApplyOptions) -> BatchReport;
  pub struct ApplyOptions { pub source: String, pub protected: Vec<RelPath> /*playing now: skipped*/ }
  /// Startup: first decides this device's last open journal entry once (finished on record with source
  /// "recovery" when the disk shows exactly the app's result, see LIBRARY_FORMAT "Fold rule"; else closed
  /// "not applied: interrupted …"), then removes orphaned core-minted .soundhood-tmp-* files, journaling
  /// each removal as Kind::Cleanup. Returns what was removed.
  pub fn cleanup_orphans(lib: &Library) -> Result<Vec<RelPath>>;
}

pub mod undo {
  /// The most recent batch on THIS device that is not an undo and was not undone yet.
  pub fn last_change(lib: &Library) -> Result<Option<ChangeSummary>>;
  /// Replays a batch in reverse. Refuses (reported per entry, not applied) any entry whose current
  /// file hash / playlist hash no longer matches the journaled after-state. Writes its own batch with
  /// source "undo:<batch>". Undone already: refused as a whole, but a batch of playlists and covers (and a clean-up or
  /// an enrichment, by this device's own undos) can be run again for what an earlier run did not put back.
  pub fn undo_batch(lib: &Library, batch: &str) -> Result<BatchReport>;
  /// The same; for a clean-up or an enrichment `progress` gets (files done, files in all).
  pub fn undo_batch_with(lib: &Library, batch: &str, progress) -> Result<BatchReport>;
}
#[derive(Serialize, Clone, Debug)]
pub struct ChangeSummary { pub batch: String, pub ts: i64, pub label: String, pub count: usize,
  pub other_device: bool /*last_clean only; left out when false*/ }
```

```rust
// "Clean up song files" (`ingest/clean.rs`)
pub fn scan_extras(lib, progress, stop) -> Result<CleanScan>;   // reads only, several files at once
pub struct CleanOptions { pub kinds: Vec<CleanKind>, pub titles: Vec<TitleChange>, pub protected: Vec<RelPath>, pub only: Option<Vec<RelPath>>,
                          pub batch: Option<String> /*goes on with a clean-up of this device*/ }
pub fn clean_library(lib, &CleanOptions, progress, stop) -> Result<CleanReport>; // one batch; stop asked before each file
pub fn last_clean(lib) -> Result<Option<ChangeSummary>>;        // newest clean-up with files that can still go back,
                                                                // this device's own first, else another id's
```

One file: analysis (nothing to remove = not opened for writing, not journaled) -> the guards of a tag edit
(playing now, modified in the last 10 s, read-only, in use) -> hash -> plan -> pre-image -> hidden copy built by the
recipe -> **the undo rehearsed on the copy** (it must hash to the original) -> item snapshot: only the chosen items
gone, container and audio unchanged -> tags read back -> decode check -> ready line with `removed` -> last look ->
rename -> commit. A refusal, an unreadable tag, an online-only file (never opened) or a file that would read differently
without the items is a skip; a copy that does not check out is a failure and counts toward the three-in-a-row stop (a
file with nothing to remove in between ends the row). Undo (`undo_batch`) restores the exact bytes or refuses; it may be
run again for the rest of a clean-up batch, by what this device put back.

```rust
// Titles that came from a video (`ingest/titles.rs`): the writes.
pub const TITLES_SOURCE: &str = "titles"; pub const DOWNLOAD_SOURCE: &str = "download"; // `source` of the entries
pub struct TitleProposal { pub path, pub old_title, pub old_artist, pub title, pub artist, pub certain: bool, pub reason,
                           pub kinds: Vec<CleanKind> /*the extras the song holds too*/ }
impl TitleProposal { pub fn change(&self) -> Option<TitleChange> }
pub struct TitleChange { pub rel: RelPath, pub old_title, pub old_artist, pub title, pub artist }
pub struct TitledSong { pub path, pub old_title, pub old_artist, pub title, pub artist }  // what was changed
pub struct NewTitles { /*flattened*/ pub report: BatchReport, pub titles: Vec<TitledSong>, pub unsure: Vec<UnsureTitle> }
pub struct UnsureTitle { pub path, pub old_title, pub old_artist, pub title, pub artist, pub reason } // nothing written
pub fn unsure_titles(lib, files: &[RelPath], others: &[String] /*artists of the other songs*/) -> Result<Vec<UnsureTitle>>;
pub fn new_titles(lib, files: &[RelPath], others: &[String]) -> Result<Vec<TitleChange>>; // a download's own songs; reads only
pub fn correct_new_titles(lib, &[TitleChange]) -> NewTitles;    // writes them, as one batch
```

- **In the clean-up.** `CleanScan.titles` are the proposals of the whole library (none when the scan was stopped); the ticked ones go
  into `CleanOptions.titles`. Per song: the title first, then its extras, as two entries of one batch, one row and one
  `CleanReport.titles` / `.cleaned` entry each. Titles alone (`kinds` empty) look at no other file. A title or an artist that
  is no longer what the scan saw is skipped ("the title changed since the check, so it was left alone").
- **Of a download** (`Core::correct_new_titles(&[RelPath])`). Certain ones only, only songs that hold a link or an upload
  date (yt-dlp writes both into every song it wrote, also over the tags of one that was there, whose file time it keeps), and the
  files need not settle first. The index takes note of the new files before they are rewritten, so their date added is the
  download's. Other songs' artists come from the index; the download's own files count among the known artists too, so an uploader of several is
  no unknown. Nothing certain, an unreadable or a missing file is no row and no error. `unsure` are the songs that may be
  another artist's (`titles::offer`), read after the writes, so with the title they have then; nothing is written for them.
  Not what the user typed, title or artist, and not a song whose title or artist was put back by an undo on this device.
- **The way back** is the file's bytes (`ingest/back.rs`, `Recipe::between`): worked out between the checked copy and the
  original, rehearsed, kept in `removed`; a file it cannot be kept for is skipped. Undo of such an entry is byte exact and
  falls back to the tags when the stored bytes are gone. Undo counts by path and kind, so a song with two entries goes back
  whole also when it was cut off in between. Recovery keeps `titles` and `download`.
- **Undo of a download's title** goes by the two tags when the bytes changed since (an enrichment wrote into the file, and
  its own undo gives tags back, not bytes), as long as the song still has the title and the artist the change gave it and
  the file has settled; nothing else of the song is touched. Titles of a clean-up are refused then, like any other entry.
- **From a link** is also a song a clean-up took the link out of (its `removed.items`, moves in the app followed), so what is
  to check stays on offer.
- **By hand.** A committed tag edit with source `user` or `recovery` that wrote the title the song still has: left alone; the
  artist: that artist stays and the title is only to check. Moves and renames in the app are followed. A corrected title that was undone on this
  device is not corrected again by a download.

```rust
// "Enrich songs" (`ingest/enrich.rs`): the writes. What to write comes from a lookup (`enrich`); nothing here is online.
pub const ENRICH_SOURCE: &str = "enrich";                       // `source` of every entry
pub const LYRICS_FROM: &str = "[re:lrclib.net]";                // first line of a timed lyrics file
pub fn year_tag(text: &str) -> YearTag;                         // Missing | Real(y) | NotReal(y) | Unclear
pub fn upload_date(text: &str) -> Option<i32>;                  // the year of a date of exactly eight digits
pub struct SongLook { pub rel, pub title, pub artist, pub album, pub year /*the tag's text*/, pub duration_ms, pub has_lyrics,
                      pub year_held, pub album_held /*there, but not whole in what the app reads: left alone*/,
                      pub genre /*all values, "; " between them*/, pub genre_tag: GenreTag, pub genre_held,
                      pub uploaded /*a date of eight digits, and a comment that is nothing but a link: a download's*/,
                      pub from_link /*one of the two, or a clean-up took the link out*/,
                      pub offer: Option<titles::Offer> /*another title and artist it may have: to be asked, never written as it is*/ }
pub fn look_at_songs(lib, only: Option<&[RelPath]>, others: &dyn Fn() -> Result<Vec<String>>, progress, stop) -> Result<SongsLook>;
                                                                // reads only; `others`: artists of the songs that are not in `only`
pub struct SongChange { pub seen: SongLook, pub names: Option<titles::Names>, pub year: Option<YearWrite { year, replace }>, pub album: Option<String>,
                        pub genre: Option<GenreWrite { genre /*one of BROAD_GENRES, else not written*/, replace }>,
                        pub lyrics: Option<NewLyrics /*Timed(lrc) | Plain(text)*/> }
pub struct EnrichOptions { pub protected: Vec<RelPath>, pub batch: Option<String> }
pub fn enrich_songs(lib, &[SongChange], &EnrichOptions, progress, stop) -> Result<EnrichReport>; // one batch
pub fn last_enrich(lib) -> Result<Option<ChangeSummary>>;       // newest of this device that can still go back
pub fn enrichments_taken_back(lib) -> Result<TakenBack>;        // .has(&rel): undone on this device, from the journal
```

- **The offer** of a look: what the user typed is theirs, title or artist. In a look at a download's own files (`only`) a
  song whose title or artist was put back by an undo on this device has none; in a look at the whole library it has, since
  the user asked. `others` is called only when one of the songs came from a link.
- **Names** are the title and the artist, both, in the same tag edit and the same entry as the year, the album and the
  genre. Written only while the song has the title and the artist `seen` says, like everything else. The lyrics of the same
  change follow the new ones. Such an edit counts as the app's, not as typed by the user, and keeps the file's bytes as its way back
  (`removed`, like a corrected title), so its Undo is byte exact; when they cannot be kept the song is skipped.
- **Year.** 1900 or older, or a year that has not come yet (`NotReal`; a clock more than a little behind does not
  count), is a missing year. A real year, or a text that names none (`Unclear`), is replaced only with `replace`: the
  user chose it. An album goes only into an empty field.
- **Genre.** Written where there is nothing, a stand-in ("Music", "n/a") or a list of keywords, and over an `Unclear` text
  only with `replace`: the user chose it. One
  text takes the place of the old one. A genre, or a text that may be the user's own (`Real`), is never written over, `replace` or not, and several
  real genres are left alone. A numeric genre, one of another data type, several values (also of keywords), spaces around
  it, a bracket at its start, or a genre only another tag has is `genre_held`: Undo could not bring it back to the letter,
  so the song keeps it, with its reason. ID3v1 "Other" counts as none.
- **Held.** What the app reads is not always all a file holds: TYER in an ID3v2.4 tag, TYER "2019-03-01", TDRC beside
  TYER, an `©day` of another data type, a year only in an ID3v1 or APE tag. Such a year or album counts as there
  (`year_held`, `album_held`, `genre_held`, from the raw items: `tags::read_closer`) and is left alone with its reason, `replace` or not.
- **The net** (`tags::write`, so every tag write): title, artist, album, album artist, genre and year are changed only when their
  items are the ones the writer makes of the value read from them (`Format::exact`), because that value is all the journal
  keeps. Else `Refused`: "stored in a way that Undo could not put back exactly". Items that say nothing do not count. A
  year, an album and a genre must be it to the letter; around the others spaces may go.
- **Since the lookup.** The decision is taken from the tags read for the write itself, whose bytes are checked again
  right before the rename. Another title, artist or length is another song: nothing is written for it. A year, album
  or genre that is no longer what `seen` says is left alone with its reason; the other fields are written.
- **Tags** are one tag edit per song (`Kind::Tags`), with all its guards. The year keeps the format's own field: `©day`,
  TDRC, TYER in ID3v2.3, DATE, or YEAR where a Vorbis file has that.
- **Lyrics** (`Kind::Lyrics`) are a new file: pre-image with the bytes' hash -> hidden temp beside the song, fsynced,
  hashed -> last look -> `place_new` (a rename that never replaces) -> commit. Refused when anything sits in any
  companion's place (`.lrc`, `.txt`, `.lyricsfile.yaml`, any case or Unicode form, a folder too), when the tags hold
  lyrics, and when the app could not show the words. A speech recogniser's mark at the start of an answer is left out.
  The song's own file is not opened for writing, so the song may be playing or read-only. A reason that stops both the
  tags and the lyrics of a song is one row.
- A run continues `batch` like a clean-up. **Undo** (`undo_batch`) puts each song's tags back and takes each lyrics file
  to the bin while it is byte for byte what was written, each on its own; it may be run again for the rest. Recovery keeps
  `source: "enrich"`, which that bookkeeping keys on.

Fault injection (feature `fault-injection`, tests only): `ingest::fault::point(name)` calls
`std::process::abort()` when env `SOUNDHOOD_CRASH_AT` equals `name`. Points: `after_preimage`, `after_tmp_write`, `after_verify`, `after_ready` (tag edit: ready line written,
not yet renamed), `after_stage_copy`, `after_link` (unix no-replace rename), `after_replace`. Hooks (`fault::once_at`):
`before_replace` (right before the last check; for a cover, on the folder), `after_tmp` (a clean-up: its copy is built, not yet checked) and `before_rename` (playlists and new lyrics: after that check).
The kill tests re-run the test binary as a child with that env set, then assert the original is intact and `cleanup_orphans` leaves
no temp behind.

## index: `src/index/` (zone: core-index)

rusqlite (bundled). `schema.sql` is migration 1 (lead-owned); later migrations are numbered files.

```rust
pub struct Index { /* rusqlite::Connection behind a Mutex */ }
impl Index {
  /// Opens/creates <app data>/library-<roothash>.sqlite; pragmas WAL / NORMAL / foreign_keys;
  /// runs migrations; asserts `ENABLE_FTS5` is in pragma_compile_options.
  pub fn open(app_data_dir: &Path, root: &Path) -> Result<Index>;
  pub fn db_path(app_data_dir: &Path, root: &Path) -> PathBuf;
  /// Incremental: scan, re-read tags only where mtime+size changed, delete vanished rows, reconcile
  /// playlist_items (track_id NULL = missing), fill art_hash. Never writes into the library.
  pub fn refresh(&self, lib: &Library) -> Result<RefreshReport>;
  /// refresh, and the files in `touched` are re-read whatever their mtime and size say. `Core` calls
  /// it after every batch that applied something (write or undo), with each path the report names: a
  /// tag rewrite of m4a / opus / ogg keeps the size, and an edit and its undo can share one second.
  pub fn refresh_touched(&self, lib: &Library, touched: &[RelPath]) -> Result<RefreshReport>;
  /// Drop every row and run refresh from scratch ("Rebuild index").
  pub fn rebuild(&self, lib: &Library) -> Result<RefreshReport>;
  /// The UI's Track list, with the old artist fallback (filename side that names a known artist).
  pub fn tracks(&self, lib: &Library) -> Result<Vec<Track>>;
  pub fn track(&self, lib: &Library, rel: &RelPath) -> Result<Option<Track>>;
  pub fn fts5_available(&self) -> Result<bool>;
}
/// The background read of seeded rows (codec NULL), driven by `Core::fill_details(&mut FillCursor, max)`:
/// one cursor per run, each row visited once per run, until `left` is 0. The core's write lock is held while
/// one file is read; the index lock only for the short transaction that ends a step.
pub struct FillCursor; // Default
pub struct FillStep { pub read: usize, pub unreadable: usize, pub later: usize, pub left: usize }
pub struct RefreshReport { pub total: usize, pub read: usize, pub removed: usize, pub millis: u128 }
/// Removes the legacy JSON tag cache <cache dir>/library-<fnv64 hex of root>.json, if present.
pub fn remove_legacy_json_cache(cache_dir: &Path, root: &Path) -> Result<bool>;
```

Dates (`index/dates.rs`; docs/LIBRARY_FORMAT.md, Dates): the first pass of an index (or over an older version's)
takes as `added_at` the earliest plausible of the row's own, the file's creation and its modification time; a file that
appears later its creation time, else now. It stays then; `removed_dates` (`dates.sql`, beside the schema: the schema
version stays 1, which 0.3.2 needs) keeps it for a file that left. `year` comes from the release date tag.

`tracks.genre` holds every genre value of the tag, joined with `; ` as written (NULL in a row not read yet);
`Track.genres` is `genres::listed_genres` of it, with the song's title, artist and album.

"Analyse library" (audio hash, fingerprint, loudness) is a separate job and is NOT part of refresh.

## manifest: `src/manifest.rs` (zone: tools)

```rust
#[derive(Serialize, Deserialize)] pub struct Manifest { pub root_name: String, pub files: Vec<ManifestEntry> }
#[derive(Serialize, Deserialize)] pub struct ManifestEntry { pub rel: RelPath, pub size: u64, pub blake3: String }
pub fn build(root: &Path) -> Result<Manifest>;   // audio files + _Playlists/** (covers too, not their .nomedia);
                                                 // excludes _Soundhood/
pub fn diff(a: &Manifest, b: &Manifest) -> Vec<String>; // "changed: x", "added: y", "removed: z"
```

## ytdlp: `src/ytdlp/` (zone: tools)

Pure functions. `args.rs` ports the current desktop argument list exactly (tests pin it);
`args::NO_JUNK_GENRE` empties a video's category and keywords, which yt-dlp would write as the genre, and
`args::NO_DESCRIPTION` the description it would write twice; `args::TITLE_JUNK` takes brackets about the video out of the
title and leaves those that name a version. `YtdlPlugin.kt` has the same (`tools/lint/download-genre.test.mjs`,
`download-tags.test.mjs`). `pins.rs` holds the minimum yt-dlp version, the bootstrap build hash and the deno release hashes;
`errors.rs` starts the classifier (bot wall, 429, missing JS runtime, archive skip) from stderr
fixtures. `refusal.rs`: `refused_by_youtube(link, output)`, whether YouTube turned a download away: an `ERROR:` line of
yt-dlp's own with a bot wall or a 429, about YouTube, and never a word of a path in it. The page decides in the app with the
same rule (`app/src/refusal.ts`); `tools/screenshot/refusals.json` holds both. The apostrophe of "you're" may be any sign or
missing. `args.rs` asks for `--encoding utf-8`, so that the PC's lines, names in other letters among them, come whole. `record.rs`: the songs a link has brought, in the
form of yt-dlp's download archive (`--download-archive`, only when the page asks for it, `DownloadArgs::record`): the next
try of a link YouTube refused half way leaves them alone. The file lives only while yt-dlp runs. The phone's
`DownloadRecord.kt` is the same (`tools/lint/download-record.test.mjs`). `files.rs` says which files a download brought: `Claim::begin(dir)` before the helper starts, `line` for each
line it prints, `files` at its end: the audio names that were not there, and those the helper says it wrote. File times
only order them. The phone's `DownloadFiles.kt` is the same rule; `tools/lint/download-lines.test.mjs` compares the lists.

## sidecars: `src/sidecars.rs` (zone: tools; feature `sidecars`, desktop only)

Fetch a yt-dlp / deno / ffmpeg release asset over TLS (`ureq`), fetch the release's `SHA2-256SUMS` /
`.sha256sum` / `checksums.sha256`, verify (`sha2`), refuse on mismatch or below the pinned minimum, extract
(zip for deno; zip or .tar.xz for ffmpeg, through `zip`, `tar` and `lzma-rust2`, only the files the pin
names), write next to the destination with write-then-rename. Logs both hashes.

```rust
pub enum Tool { YtDlp, Deno, Ffmpeg }
pub struct Asset { pub tool, pub version, pub name, pub install_name, pub pinned_sha256: Option<String>,
                   pub unpack: Vec<String> /* ffmpeg: paths inside the archive; empty for the others */ }
impl Asset { pub fn ffmpeg_pinned(triple: &str) -> Result<Asset>; /* NotFound where no build is pinned */ }
pub enum Progress { Download { done, total }, Unpack { done, total } } // JSON: {"stage": "download" | "unpack", ...}
pub const STOPPED: &str;                                              // what a stopped fetch is refused with
pub fn fetch_watched(&Asset, &Path, Option<&str>, progress: &dyn Fn(Progress), stop: &dyn Fn() -> bool) -> Result<FetchReport>;
```

An archive of several files is installed with the old `install_name` taken away first and the new one
put in last, so a half replaced set is never found. Limits: `MAX_FFMPEG_ARCHIVE_BYTES` (200 MiB),
`MAX_FFMPEG_FILE_BYTES` (400 MiB a file), `MAX_FFMPEG_UNPACKED_BYTES` (1 GiB in all), an xz dictionary
of at most 320 MiB. `pins::{FFMPEG_RELEASE, FFMPEG_VERSION, FFMPEG, ffmpeg(triple), PinnedArchive}`.

## fixtures: `src/fixtures.rs` (zone: tools)

Generates the fixture library from template audio embedded with `include_bytes!`
(`core/fixtures/audio/*`): N tracks with tags, aqua/purple/greyscale covers, 5 playlists, a few
messy names. Used by tests, by `soundhood-tools fixture-lib <dir>`, and by the app's
"Use fixture root" developer switch.

### As built in wave 1 (tools zone)

- `ytdlp::args::build(&DownloadArgs) -> Result<Vec<String>>`: the pre-rebuild desktop argv byte-for-byte;
  refuses a link starting with `-`. `ytdlp::pins`: `MIN_YTDLP_VERSION`, bootstrap yt-dlp per triple, deno 2.9.8
  per triple (SHA-256), `compare_versions`, `ytdlp_version_allowed`. `ytdlp::errors::{classify, classify_output,
  corpus}` → `Classified { kind, error }`.
- `sidecars::{fetch(&Asset, &Path, Option<&str>) -> Result<FetchReport>, host_triple(), exe_name()}`; `Asset::
  {ytdlp_bootstrap, ytdlp_release, deno_pinned, installed_as}`. Refuses plain HTTP except loopback, checksum before
  asset, pin must equal the published hash, downgrade refused before any request.
- `manifest::{build, diff, read, write}`. `fixtures::{FixtureSpec, FixtureReport, generate, export_json,
  self_test_lines, self_test_lines_in, MARKER, JSON_ROOT}`. `Core::self_test(scratch_dir)` wraps
  `self_test_lines_in`.
- lofty 0.25 writes ID3v2 frames from a generic `Tag` in HashMap order (bytes differ run to run): `file_hash_after`
  is not reproducible across identical writes; the fixture generator sorts frames to stay deterministic.

## enrich: `src/enrich/` (zone: enrich; feature `online`)

Looks up the first release year, the album, the genre and the lyrics of songs. **Proposes only**: no user file, no
index, no library access; a proposal is applied later through `ingest`. A wrong year or wrong lyrics are
worse than none, so a part without a certain answer carries a reason instead.

```rust
pub struct Switches { pub online_lookups: bool, pub musicbrainz: bool, pub lrclib: bool } // the user's settings
pub struct Allowed { /* private: made only by */ }
impl Allowed {
  pub fn from_switches(s: &Switches) -> Result<Allowed>;  // Error::Refused while off
  pub fn off_switch(&self) -> OffSwitch;                  // kept by the host while a run is under way
}
#[derive(Clone)] pub struct OffSwitch;
impl OffSwitch { pub fn apply(&self, s: &Switches); } // what is off in `s` gets no further request; never switches on
pub struct Cache; // SQLite file `enrich-cache.sqlite`
impl Cache {
  pub fn open(dir: &Path, library_root: &Path) -> Result<Cache>; // app data; Error::Refused inside the library
  pub fn in_memory() -> Result<Cache>;
  /// What an earlier lookup of exactly these facts kept: no request, no permission. Else `NotAsked`.
  pub fn known(&self, song: &SongFacts, ask: &Ask) -> Proposal;
  /// What is kept about `was` is kept about `now` too (the same song with its album, or its
  /// title and artist, written). Not after names that were not sure: the rest was judged without them, so it is asked anew.
  pub fn carry_over(&self, was: &SongFacts, now: &SongFacts);
  /// Forgets LRCLIB's answer about this song's lyrics, found or not: a lookup the user asks for by hand asks again.
  pub fn forget_lyrics(&self, song: &SongFacts);
  /// What a lookup of this song would not have to ask for again.
  pub fn kept(&self, song: &SongFacts) -> Kept;
}
pub struct Kept { pub search: bool, pub year: bool, pub genre: bool, pub lyrics: bool, pub names: bool /*or nothing to ask*/, pub names_right: bool /*right as they are*/,
  pub album: String /*songs with the same text share the one question for their album*/ }
pub struct SongFacts { pub id: String, pub title: String, pub artist: String, pub album: String,
  pub duration_ms: u64, pub year: Option<i32>, pub keep_year: bool, pub keep_album: bool /*never asked about*/,
  pub has_genre: bool /*it has one, or one that is left alone*/, pub has_lyrics: bool, pub file_name: String,
  pub from_link: bool, pub offer: Option<Offer> /*titles::Offer*/ }
impl SongFacts { pub fn named(&self, names: &Names) -> SongFacts } // the same song with this title and artist, nothing offered
pub struct Ask { pub years: bool, pub albums: bool, pub lyrics: bool, pub genres: bool, pub names: bool,
  pub recheck_years: bool } // Ask::missing(): all but the last
pub struct Enricher;
impl Enricher {
  pub fn live(allowed: Allowed, app_version: &str, cache: Cache) -> Result<Enricher>;
  pub fn with_parts(allowed: Allowed, transport: Box<dyn Transport>, clock: Arc<dyn Clock>, cache: Cache) -> Enricher; // tests
  /// Blocking, in order, on the calling thread. `on` is called after each song that was looked up.
  pub fn run(&self, songs: &[SongFacts], ask: &Ask, cancel: &AtomicBool,
             on: &mut dyn FnMut(&Proposal, &Progress)) -> RunReport;
  /// One song, e.g. just downloaded. Ok(None): it has everything asked for, or its service is switched off.
  pub fn one(&self, song: &SongFacts, ask: &Ask, cancel: &AtomicBool) -> Result<Option<Proposal>, Stop>;
}
pub struct Proposal { pub id: String, pub names: Part<Names>, pub year: Part<YearFound>, pub album: Part<String>,
  pub lyrics: Part<Lyrics>, pub genre: Part<String> /*one of BROAD_GENRES*/, pub musicbrainz: Option<MbIds> }
pub enum Part<T> { NotAsked, AlreadyRight, Found { value: T, source: Service, confidence: Confidence, why: String },
  Nothing { reason: Reason } }           // JSON: tagged by "state"
pub struct YearFound { pub year: i32, pub differs: bool, pub had: Option<i32> } // differs: never applied silently
pub enum Lyrics { Timed { lrc: String }, Plain { text: String }, Instrumental } // JSON: tagged by "kind"
pub struct RunReport { pub progress: Progress, pub complete: usize, pub service_off: usize,
  pub not_reached: usize, pub from_cache: usize, pub stopped: Option<Stop>, pub notes: Vec<String> }
pub fn year_of(text: &str) -> Option<i32>; // "1975-11-21" -> 1975, for a caller's year tag
```

The host keeps the off switch of every running lookup and passes it every change of the settings. The flag is
looked at before every request and during every wait, so the run ends with `StopCode::SwitchedOff`; with one
service off, the other goes on. Switching on again needs a new `Allowed`.

```rust
// start: the lock comes first, so a change of the settings cannot slip in between
let mut running = state.lookups.lock().unwrap();          // the host's own Vec<OffSwitch>
let allowed = Allowed::from_switches(&state.switches())?; // the settings as they are now
running.push(allowed.off_switch());
drop(running);
let enricher = Enricher::live(allowed, APP_VERSION, cache)?;
std::thread::spawn(move || enricher.run(&songs, &ask, &cancel, &mut on)); // empty the Vec when all are done
// in the command that saves the settings, after saving:
for off in state.lookups.lock().unwrap().iter() { off.apply(&state.switches()); }
```

- **Same song** means: the title without its extras, the artist, the guests, the version and the length agree.
  Remaster, edition, edit and video words in brackets or after a dash are ignored; live, remix, acoustic, demo,
  karaoke, sped up, re-recorded, language and similar words make a recording of its own. The file name and the
  album can add such a word or a guest, never remove one. Length: 5 s (`LENGTH_TOLERANCE_MS`), versions and lyrics 2 s.
- **Guests** are part of the version. Whoever our title, artist, file name or album names must be in the answer. An
  answer that names more people counts only when no fitting one names exactly ours, and only when all such
  answers name the same people (lyrics: have the same text); it is never `High`.
- **Live**: the length proves nothing. A song with an album takes only recordings (or lyrics) from that album. Without
  one, a place or year in the title or file name must agree. With neither, `Ambiguous`. A bare "Live" is never `High`.
- **Artists that are nobody**: "Traditional", "[unknown]", "Various Artists" and the like are `NoArtist`; an artist
  MusicBrainz lists as a composer is `Ambiguous`.
- **Names** (title and artist; only for a song with an `offer`, only from MusicBrainz). The song is asked for as it is; when
  it is known like that, it is `AlreadyRight`. Else the offer is, and when nobody knows that, `other_way`. A recording
  confirms it by the same rules as any other match (title, version, guests, length within `LENGTH_TOLERANCE_MS`), all
  by one and the same artist, who is no composer. Then the **cover guard**: does the artist the tag names have a recording of that title, of
  about that length or live? Then the song can be theirs, and it is `AlreadyRight`. When they are only on somebody's recording
  of it, as a guest or a second name the offer does not have, it is `Medium`. Then the same is asked for the singer behind a channel's
  name (`titles::singer_behind`: "Juna Vale" of "Juna Vale Music", "JunaValeVEVO", "Juna Vale Covers"): when they have a recording of
  that title it is `Medium` too, since the channel may be theirs. The guard is left out only when the offer's
  artist is the tag's own, spelled out ("BandVEVO"), and when there is no artist tag. `High` is a plain title with the guard
  passed; a live recording, a remix, and a guest or a comment only the answer has are `Medium`. A title or
  a file name that says cover, karaoke, instrumental, slowed and the like is not asked about at all. Title and artist are
  given as the offer writes them, never as MusicBrainz does.
- **After the names**: when they are `High`, the year, album, genre and lyrics are looked up and judged for the song with
  that title and artist (`SongFacts::named`). In every other case they are what they are without `names`.
- **Year**: the earliest dated official album, single, EP or soundtrack among the matching recordings, or among those
  on the song's own album when that is among the answers. Compilations, live, remix and DJ mix releases never give
  it. No year when only compilations are known; when a compilation, or a recording of the song up to 30 s longer
  or shorter, is older, by one year too; when the song's album is known and an older single or an album up to two
  years older has the song, or the album's recording is a remaster; when no album is known and recordings on
  unrelated albums are more than 7 years apart; when two artists share the name; when a title many songs have
  ("Intro") comes without its album; when several live recordings or remixes fit with different years; when an
  album behind the year first came out earlier (up to three albums are asked about). A song `from_link` may be up to
  `LENGTH_TOLERANCE_MS` off and still `High`, when its title is plain and all recordings that fit share an album, single or soundtrack: a
  video often has a little silence more. Any other song more than 2 s off is `Medium` at most.
- **Album**: the earliest album or EP with the song, at most two years after the song, when it is the only one.
- **Genre** (`src/enrich/genre.rs`): one of the 25 broad genres, from votes MusicBrainz' users gave. *Song votes*: the
  tags of every recording that is the song, as for the year (the year's own doubts, such as two dates, do not matter),
  plus the votes of one album by the artist: the song's own when it is among the answers, else the first (a single when
  there is no album). *Artist votes*: the first artist's. Only official genre names with more than 0 votes count, spelled as
  MusicBrainz spells them ("hip-hop" beside "hip hop" is no second vote), each under its
  broad genre. The words "rock", "electronic" and "reggae" go to the strongest child of their family (Metal, Punk, Indie &
  Alternative; Ambient, House & Techno, Drum & Bass and Dubstep; Dub) when it has as many votes as the family's other
  names and half the word's, for Dub more than the word's; the reason says how many ("6 of 7 votes on MusicBrainz, 4 of them
  for rock (heavy metal)"). The first that fits:
  - an album that is a soundtrack by the song's own artist, and song votes for Classical, Ambient or Electronic:
    Film & Game Music, `Medium`. No votes alone give it;
  - 4 song votes, 60 percent for the winner, the artist's winner is the same, and where the song without its album has 4
    votes, 60 percent of those too: `High`;
  - 4 song votes, 50 percent, 2 more than the second, and 20 percent of the artist's votes: `Medium`;
  - 3 song votes, 40 percent, the artist's winner is the same: `Medium`;
  - no song votes, 4 artist votes, 70 percent, the song itself and no live or other version: `Medium` ("From the artist,
    not this song").
  A remix, DJ mix, cover, orchestral, slowed or sped up version rests on its own recordings' votes alone (4, 60 percent)
  and is never `High`; nor is a song whose artist was taken from a video title, with a guest nobody named, with a comment
  the app does not know, or by an artist MusicBrainz lists as a composer. A tie has no winner. Italian Songwriters comes
  only from votes for it (canzone d'autore). Else `NoGenre` or `Unsure`, with a plain reason.
- **Lyrics**: `/api/get`, then `/api/search`, with the guests the tags name first, then without; a guest only the file
  name knows is not sent. Words from `/api/get` are taken at once when everything agrees; "no words" also needs the
  search and is believed only when no fitting answer has words. Timed text is taken as received after a check. When
  answers disagree on when the singing starts, only the plain words are proposed.
- **Network**: only https to `musicbrainz.org` and `lrclib.net`; title, artist, album, length and a MusicBrainz id
  it gave itself; no redirects; one request at a time per service for the whole process, 1 s (MusicBrainz) and 0.7 s
  (LRCLIB) after the last answer. `Request::url` is the only place that builds an address.
- **Caps**: a page of recordings 2 MB, 100 recordings, 2,000 releases each, and reduced before the next page is asked
  for; titles, artists and comments over 500 characters are refused before they are read.
- **Trouble**: 503 and 429 wait for `Retry-After` (at least 1.5 s, doubling) and are tried 5 and 3 times; a
  wish above 60 s, or three failed requests in a row (10 min), or a refusal like 403 (1 h) takes the service out.
  Questions for a song and those for an album or artist are counted apart, so searches that go well in between do not
  hide the others' failures. An album or artist that failed is not asked about again in the same run.
  A wait the service asked for is stored before the next request can start, also when the song fails or the run is
  cancelled; of two waits the later one counts. Offline, a web page instead of data, a redirect or a broken secure
  connection end the run with one `Stop`.
- **Requests for a song**: one search (one page as a rule) for year, album and genre together, kept as it is
  (`search`: the year before its albums are asked about, and the votes), one `release-group/<id>?inc=genres+artist-credits`
  per album, which brings the votes of its artists too, and one `artist/<id>?inc=genres` per artist only when no album by
  that artist was asked about. Nothing more for a remix. For the names up to four searches more: the offer, the other way
  round, and with that title the tag's own artist and the singer behind the channel's name. A question two parts share is asked once, also when nothing is kept.
- **Cache**: answers 180 days, "not found", "no words" and an empty list of votes 30 days, trouble never. A second run
  asks only for what is new. Votes are kept, never the genre, so a change of the table or of the genre rules needs no
  request. The answer about the names is kept like any other, also "right as it is"; a temporary failure at any of its
  questions keeps nothing. A song `from_link` has its own entries for all but the lyrics, so a year judged by the stricter
  rule is asked for once more. Raise `RULES` in `cache.rs` when the matching rules change, and `VOTE_RULES` for what came with the genres
  (`search`, `album`, `artist`): years and lyrics of an earlier version stay, and their songs are searched again only
  when a genre is wanted.

## sync: `src/sync/`

Phone sync is being rebuilt. What is here reads and compares; it starts no program, uses no network and writes nothing.

```rust
// scope: one rule for the phone's files and for Proton Drive's list.
pub enum Scope { Song, Lyrics, Text, Playlist, Cover, Clash, Out }
pub fn scope(rel: &RelPath) -> Scope;                       // by the path alone; a .txt is lyrics only beside a song
pub fn is_lyrics_text(rel: &RelPath, songs: &HashSet<String>) -> bool;
// listing: what `rclone lsjson` wrote. A missing or odd field is "not known"; a bad line costs that line. A name this
// app cannot use (a backslash, a colon as the second character) is only listed and never becomes a path.
pub fn read(from: impl BufRead) -> Listing;                 // files, bad, unusable, whole
// phone: names and sizes; an unreadable root is an error, never an empty library.
pub fn look(root: &Path) -> Result<PhoneFiles>;
// compare: by RelPath::key(). A name that is there twice on one side is listed and in no other count.
pub fn compare(proton: &[RemoteFile], phone: &[PhoneFile]) -> Compared; // counts, at most 5 file names per group, pairs
// hash: SHA1 of the phone's songs against Proton Drive's. A stop keeps what was found.
pub fn compare(root: &Path, pairs: &[Pair], progress: &dyn Fn(usize, usize), stop: &dyn Fn() -> bool) -> Hashed;
// trouble: why rclone failed, as a plain state, and its last lines without accounts, addresses and tokens.
pub fn trouble(exit: i32, log: &str) -> Trouble;
pub fn last_lines(log: &str, count: usize, hide: &[String]) -> Vec<String>;
```

The host side is the plugin's: `proton_check { args: { libraryDir } }` answers a `CheckOutcome { state, report, listMs, log }`
(`app/src/features/sync/checkWords.ts` is the page's copy of its shape), `proton_check_stop` ends the one that goes (the
page also calls it when it is loaded), and the event `proton:check { stage, done, total }` says how far it is. There is no
command that syncs.

## api: `src/api.rs` (lead)

The facade the hosts call. See the file.

## Host IPC (Phase 0): lead-owned, binding for the host and the UI

Unchanged names and shapes (the UI keeps calling them exactly as today):
`scan_music_folder {dir}` → `Track[]` · `list_playlists {libraryDir}` → `PlaylistFile[]` ·
`playlists_from_folders {libraryDir}` → `PlaylistFile[]` ·
`playlist_add | playlist_remove | playlist_create {args:{libraryDir, name, paths?}}` → `PlaylistFile` ·
`playlist_delete {args:{libraryDir, name}}` → void · `move_track {args:{path, libraryDir, targetFolder}}` → `Track` ·
`delete_track {args:{path, libraryDir}}` → void · `write_tags {args:{path, libraryDir, title, artist}}` → `Track` ·
`read_file_bytes {path}` → raw bytes · `cover_art {path}` → raw bytes · `queue_read {libraryDir}` → string ·
`queue_write {libraryDir, json}` → void · `platform` → string ·
`ytdlp_download_audio {args:{url, libraryDir, targetFolder, playlist, done}}` + events `ytdlp:stdout|stderr|files|record|done` ·
`vpn_state` → `"on" | "off" | "unknown"` · `downloader_path` → string (the PC's yt-dlp in use, shown and never logged) ·
`ffmpeg_state` → `{source: "fetched" | "bundled" | "path" | "alone" | "missing", canFetch, bytes, version, fetching}` (PC
only; "alone": ffmpeg on PATH without ffprobe) ·
`ffmpeg_fetch` → `{state, log: string[]}` + event `ffmpeg:progress {stage: "download" | "unpack", done, total}`; refused while
one runs, while ffmpeg and ffprobe are on PATH or bundled, and where no build is pinned; a stopped one fails with
"Stopped. Nothing was installed." · `ffmpeg_fetch_stop` → void. `ytdlp_download_audio` on the PC fails with
"ffmpeg is needed first: ..." before anything runs or is made: `NEEDED` (Get ffmpeg) when ffmpeg is missing, or alone on
PATH, and a build is pinned; `NEEDED_ON_PATH` (install ffmpeg and ffprobe) when ffmpeg is missing and none is (`ffmpeg.rs`).
Where none is pinned, ffmpeg alone on PATH downloads, as before.

Behaviour behind the same shapes:
- every mutating command goes through `soundhood_core::api::Core` (journal + verify + bin); a single-op command
  whose op was skipped or failed returns `Err("<reason>")` (e.g. "file in use", "read-only file",
  "already exists in <folder>"); the text is `core::Error::reason()`, never the Display text with its prefix.
- `delete_track` on Android goes to `<root>/_Soundhood/.bin/<yyyy-mm>/<rel>` (undoable), no longer a hard delete.
- after a mutating command that changed something (an op applied, part of it failed, or the batch stopped) the
  host emits `core:batch` with the `BatchReport`; `undo_last` always emits its report. A single op that was
  already in effect (same tag values, already a member, not a member, playlist exists) returns Ok
  (`playlist_create`: the existing playlist) and emits nothing: nothing was journaled.
- `core:batch` is emitted **before** the command that made the batch returns, and **only** for a batch made
  by a command the UI invoked. The UI runs its writes one at a time (`app/src/lib/journal.ts`) and takes a
  `core:batch` that arrives while one runs for that write's own report, the id its Undo uses. A batch the
  host starts on its own (a future ingest, a sync) must not emit `core:batch`: it uses another event, or
  `core:batch` gains a field naming its origin and the UI learns to read it, in the same change.
- the UI keeps the root returned by `dev_fixture_root` under the settings key `fixture_root` and treats the
  library as the test library while `library_dir` equals it; `real_library_dir` never holds it.
- channel links are refused by `ytdlp::args::is_channel_link` (core), called by the desktop host before it creates
  the target folder and by the plugin's `check_download`, with `args::CHANNEL_REFUSED` as the one sentence; the UI's
  `isChannelLink` is a port held to the same vectors (`tools/screenshot/channel-links.json`). Kotlin has no copy.
- `done` of a download: the songs its link brought already, as lines of yt-dlp's record ("youtube <id>"), or null (no record
  is kept: every link that is not YouTube's, where one id may name two songs). `ytdlp:files` comes at every end, also a failed
  one, and `ytdlp:record` (the lines after it) when `done` was a list; both before `ytdlp:done`. The phone's `download` takes
  the same `done` and answers with `done`; an end with an error of yt-dlp's own is an answer with `error`, its words, and what
  came before it.
- `vpn_state` sends nothing. On Windows it asks for the adapter the best route to a public address goes through: of kind 53
  (WireGuard, Wintun) or 131 (tunnel), or with the driver of a known VPN, it is `on`; of kind 23 (PPP) only when another
  card of the PC's is online under it; a real card, and the software cards of Hyper-V, WSL, Docker, VirtualBox and VMware, are `off`; the rest
  is `unknown`. On Android: whether the app's active network has `TRANSPORT_VPN`. Elsewhere `unknown`. No name is kept. The
  page asks only after a refusal, and every 3 seconds while a link waits.

Removed: `fix_tags_from_filenames`.

New:
- `list_tracks {dir}` → `Track[]`: the index as it is, no disk walk. After `scan_music_folder` the host reads the
  details of seeded rows on a thread of its own (one run per library) and emits `core:details {dir, read, left}`
  when some were read, at most every 15 s and at the run's end; `dir` is the folder as the UI passed it. The UI
  then asks `list_tracks` and takes over, matched by path, the dates (`added_at`, `year`), and `genres` for a song
  that has none yet, and nothing else.
- `last_change {libraryDir}` → `{batch, ts, label, count} | null`
- `undo_last {libraryDir}` → `BatchReport {batch, applied:[{label, path_before, path_after}], skipped:[{path, reason}], failed:[{path, error}], aborted}`
- `undo_batch {libraryDir, batch}` → `BatchReport` (Phase 1): undoes the change with that batch id (the `batch` of the
  `core:batch` report its own command sent), whether or not newer changes came after it; always emits its report.
  A change already undone, or unknown, is the call's error, in plain words without the id ("this change was
  undone already", "no record of this change").
- **Playlist covers** (`app/src-tauri/src/covers.rs`). Every `PlaylistFile` a command answers may have `cover`, the name of the
  picture the user chose; without it the page shows the default mix.
  - `playlist_cover {libraryDir, cover}` → raw bytes (JPEG); an error when it cannot be read (the page shows the mix).
  - `playlist_cover_set {args:{libraryDir, name, jpeg}}` → `PlaylistFile`. `jpeg` is base64: Android's web view cannot send a
    command raw bytes (Tauri's `ipc-protocol.js`). `playlist_cover_mix {args:{libraryDir, name}}` → `PlaylistFile`. Both
    emit `core:batch` like every mutating command; what is so already is Ok and emits nothing. Only this playlist's own
    file is read, before the write and after it: one that cannot be read is an error with nothing written, and a cover
    that was written is never an error.
- `lyrics {path, libraryDir}` → `{kind: "timed"|"plain", generated, lines: [{time: number|null, text}]} | null`: the
  track's lyrics (`lyrics::find`), null when it has none; an error for a path that is no song of that library.
- `download_titles {args:{libraryDir, paths}}` → a `BatchReport` plus `titles: [{path, old_title, old_artist, title, artist}]`
  and `unsure: [{path, old_title, old_artist, title, artist, reason}]` (paths in the library, with "/"): the songs a download has just brought (`paths` absolute, others are ignored) get the titles and artists that are certain
  (`Core::correct_new_titles`). On both platforms, called by the page when a download ended, also with an error, before it
  lists, files or looks up its songs; `[]` when nothing was to do. Emits `core:batch` like every mutating command. Label "Corrected the
  title of <new title>"; its Undo is the history's (`undo_last`, `undo_batch`). The page asks again a few times for files
  that were skipped with "file in use". `unsure`: songs that may be another artist's, which nobody has confirmed. Nothing
  is written for them; the page says so, or leaves it to `enrich_new`. `[]` when there are none, also when they could not be read.
- `clean_scan {libraryDir}` → `CleanScan {total, kinds:[{kind, files, bytes, examples:[{path, name, text}]}],
  combinations:[{kinds, files}], left:[{name, files, path}], kept:[{name, files, path}],
  titles:[{path /*in the library*/, old_title, old_artist, title, artist, certain, reason, kinds}], stopped}`; writes nothing.
  `titles` is sorted by path; one of title and artist can be as it was; `reason` is one or more plain sentences; `kinds`
  are the extras the song holds too, so that a song with both is counted once. The host keeps the list of the newest whole
  scan per library for the run.
- `clean_run {args:{libraryDir, kinds, titles?, playing?, only?, batch?}}` → `CleanReport`: a `BatchReport` plus
  `cleaned:[{path, kinds}], titles:[{path, old_title, old_artist, title, artist}], bytes, nothing, total, stopped`.
  `titles` in the arguments: the `path`s of the ticked proposals, certain ones and those to check alike; what is written
  is what the scan proposed. One the newest scan did not propose, also after a restart, is refused ("The titles have to be
  checked again first"); no kind and no title too ("Nothing is chosen to clean up"). Emits `core:batch` like every mutating
  command; a song with a title and extras is one row. The label of a titles-only batch is "Cleaned the title of <new title>".
  `playing` is left alone ("playing now", one row); the UI then lets go of it and calls again with the same `kinds` and
  `titles`, `only: [it]` and `batch` = the first call's batch, so one `undo_batch` takes both back. One scan or run at a time
  ("a clean-up is running already"). `nothing` counts songs with neither extras nor a ticked title.
- `clean_stop {}`: a scan ends at once, a run after the file it is at. `clean_last {libraryDir}` → `{batch, ts, label, other_device?,
  count} | null`.
- event `clean:progress {done, total}` during both and during the `undo_batch` of a clean-up or an enrichment, at most
  one per 100 ms.
- **Enrich songs** (`app/src-tauri/src/enrich/`). Whether anything may go online is read by the host from the settings
  store (`online_lookups`, `lookups_musicbrainz`, `lookups_lrclib`, `enrich_new_downloads`; the first and last off unless
  stored `true`, the services on unless stored `false`) before each lookup and at every change of the store
  (`store://change`), which reaches a running one through its `OffSwitch`. Nothing in the page's arguments can allow it.
  The test library (`fixtures::MARKER`) is refused. The cache and `library-<hash>-lookup.json` (what was asked, nothing
  else) are in the app data folder; no lyrics text is anywhere but in the cache, and none reaches the page.
  - `enrich_state {libraryDir}` → `{switches: {on, musicbrainz, lrclib, new_downloads}, testLibrary, running:
    LookupProgress | null, found: Found | null, last: ChangeSummary | null}`.
  - `enrich_look {libraryDir}` → `{total, lacking: [{year, album, genre, lyrics, names, kept_year, kept_genre, kept_lyrics,
    kept_search, kept_names, place: number | null, songs}] (`Cache::kept`; `place`: songs that share an album's question;
    `names`: the title looks like another artist's song and no kept answer says the present one is right, `kept_names`: that, and the answer is kept),
    genre_texts_held /*songs without a genre whose text could not be put back exactly: not asked about*/, left: [{name, files, path}], found,
    stopped}`: reads the songs; results that wait from before a restart are read from the cache (`found`, `restored`).
    Events `enrich:look {done, total}`. `enrich_look_stop {}` ends it. For an estimate: a song with `names` and not
    `kept_names` takes up to four searches at MusicBrainz more than the one without `kept_search`, so five at most, mostly
    three. When its names are kept and sure, its other `kept_*` are about the song they name.
  - `enrich_start {args: {libraryDir, years, albums, genres, lyrics, names, recheck}}` → void: a lookup on a thread of its own, one at a
    time ("a lookup is running already"). Events `enrich:progress {asking, done, total, years, albums, genres, lyrics, names}` (at most one
    per 100 ms) and, once it is over and its results are there, `enrich:ended {dir, years, albums, genres, lyrics, names, stopped: {code,
    text} | null, error}`. `enrich_stop {}` ends it, and only it. One of another library is ended and waited for first.
  - `Found`: `{songs: [{path /*in the library*/, title, artist /*what it has now*/, names: {title, artist, sure, why} | null
    /*what it should have; one of the two can be the same*/, year: {year, was: "missing"|"not_real"|"unclear"|"upload"|"differs",
    had, sure, why} | null, album: {album, sure, why} | null, genre: {genre, was: "missing"|"placeholder"|"keywords"|"unclear", had, sure, why} | null,
    lyrics: {timed, sure, why} | null}], stopped, notes, total,
    complete, not_reached, left, restored, years, albums, genres, lyrics, names, recheck}`. One per library; it stays until applied or
    `enrich_dismiss {libraryDir}`. A genre in place of an `unclear` text, or of keywords that name a real genre of another
    broad one (`why` names it), is never `sure`. With `names.sure` the other parts are about the song of that title and
    artist, and stay when the names alone are written.
  - `enrich_apply {args: {libraryDir, picks: [{path, year, album, genre, lyrics, names}], fresh?, one?, playing?, batch?}}` → a `BatchReport`
    plus `enriched: [{path, names: {title, artist} | null, year, album, genre, lyrics}], total, stopped, found` (what is left).
    A part a pick does not name is not written, `names` included; the rest can be written without them. The page names songs and parts;
    the values are the host's. Emits `core:batch` like every mutating command, and `enrich:writing {done, total}`.
    `playing` and `batch` as for `clean_run`; the song's lyrics do not wait. `fresh`: from `enrich_new`; songs whose
    enrichment was undone meanwhile are left out. `one`: from `enrich_lyrics`, written also for a song whose
    enrichment was undone before. `enrich_stop_writing {}` ends it after the song it is at.
  - `enrich_lyrics_known {args: {libraryDir, path}}` → `{has, none: {code, text} | null}`: the song has lyrics after all,
    or what an earlier lookup of its lyrics found (none, and why), from the files and the cache; no request, no
    permission.
  - `enrich_lyrics {args: {libraryDir, path}}` → `{song: SongView | null, none: {code, text} | null, stopped: {code,
    text} | null, has}`, one of them set: the lyrics of this one song (the Lyrics button of a song without any), whether
    `enrich_new_downloads` is on or not. Refused for the test library, while a lookup over the library runs ("a lookup
    is running already"), while another of these runs, with Online lookups off ("Online lookups are off in Settings.")
    or LRCLIB off ("LRCLIB is off in Settings."). It forgets LRCLIB's cached answer for the song first
    (`Cache::forget_lyrics`), and keeps what fits, `High` or not (never "no words"), for `enrich_apply` with `one`;
    nothing is written.
  - `enrich_new {args: {libraryDir, paths}}` → `{songs, names_right, stopped}`: the files a download brought, looked up when both
    switches are on, without those whose enrichment was undone on this device. Only `High` answers for missing parts are
    kept and returned, for a date of eight digits (`upload`) and for a title and artist that were not certain (`names`);
    nothing is written. `names_right`: paths, as in `unsure`, of the files whose present title and artist are right after
    all, so there is nothing left to check. A file of `unsure` that is neither in there nor has `names` was not
    confirmed. Off, offline or the test library: `{songs: [], names_right: [], ...}` and nothing else. The page then calls `enrich_apply` with `fresh` while no download runs.
- `rebuild_index {libraryDir}` → `{total, read, removed, millis}`
- `dev_fixture_root {enable}` → `{root}` (enable: generate under `<app data>/fixture-library-<fixtures::VERSION>` if absent, remove
  an older version's, and return its path; disable: `""`)
- `self_test` → `{passed, failed, lines: string[]}`
- `diagnostics {libraryDir?}` → `{appVersion, platform, os, deviceId, indexPath, orphansRemoved: string[], sidecars: string}`
  (the user's home directory replaced by `~` in every path)
