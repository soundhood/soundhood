//! "Enrich songs", the writes: a title with its artist, a year, an album and a genre into the song's tags, lyrics into
//! a new file beside it.
//! What to write was looked up elsewhere (`enrich`, feature `online`); nothing here reaches the network.
//!
//! A whole run is one batch. The tags are one journaled tag edit per song, decided from what the file says
//! at that moment: a field that changed since the lookup is left alone, with a reason, and a song with another title or
//! artist than it had is left alone as a whole. Lyrics are one
//! journaled new file ([`Kind::Lyrics`]): pre-image with the hash of the words -> hidden temp beside the
//! song, fsynced -> last look that nothing sits in any companion's place -> rename that never replaces ->
//! commit line. Undo takes them to the bin while they are byte for byte what was written.

use super::clean::{continues, online_only, still_undoable, NamedCount, Progress, Stop, ONLINE_ONLY};
use super::tagwrite::{
  audio_guard, check_there, commit, give_up, preimage, settle_guard, skip_or_fail, track_guard, write_tags_back, Batch,
  OpResult, Outcome, WayBack, NOT_CHECKED_OUT, UNREADABLE_TAGS,
};
use super::titles::{Offers, SongTags};
use super::{companions, fault, journal, undo, Applied, BatchReport, ChangeSummary, Kind};
use crate::error::{Error, Result};
use crate::fs;
use crate::genres::{genre_tag, is_placeholder, GenreTag, SongNames, BROAD_GENRES};
use crate::index;
use crate::lyrics;
use crate::model::{Library, RelPath, TagSet};
use crate::tags::{self, Closer, TagRead};
use crate::titles::{Names, Offer};
use rayon::prelude::*;
use serde::Serialize;
use std::collections::{BTreeMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};

/// `source` on every entry of an enrichment.
pub const ENRICH_SOURCE: &str = "enrich";
/// The first line of a timed lyrics file: where the words come from.
pub const LYRICS_FROM: &str = "[re:lrclib.net]";

/// The last year that is no release year: old taggers and broken programs write 1900 for "unknown".
const NO_YEAR: i32 = 1900;
/// A clock further behind than this is wrong, and says nothing about which years are in the future.
const CLOCK_AT_LEAST: i32 = 2026;
/// Lengths this close are one: formats report them a little differently.
const SAME_LENGTH_MS: u64 = 1000;

const SONG_CHANGED: &str = "the song changed since the lookup, so it was left alone";
const YEAR_CHANGED: &str = "the year changed since the lookup, so it was left alone";
const YEAR_THERE: &str = "it has a year already, so it was left alone";
const YEAR_HELD: &str = "the file holds a year the app cannot read whole, so it was left alone";
const ALBUM_HELD: &str = "the file holds an album the app cannot read whole, so it was left alone";
const ALBUM_CHANGED: &str = "the album changed since the lookup, so it was left alone";
const GENRE_THERE: &str = "it has a genre already, so it was left alone";
const GENRE_CHANGED: &str = "the genre changed since the lookup, so it was left alone";
const GENRE_HELD: &str = "the file holds a genre the app cannot put back exactly, so it was left alone";
const LYRICS_FILE_THERE: &str = "there is a lyrics file already, so none was added";
const LYRICS_THERE: &str = "it has lyrics already, so none were added";
const NO_WORDS: &str = "the lyrics found cannot be read as lyrics, so none were added";

/// What a file's year tag says.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum YearTag {
  Missing,
  Real(i32),
  /// 1900 or older, or a year that has not come yet: counts as missing.
  NotReal(i32),
  /// Some text that names no year.
  Unclear,
}

/// Reads a year tag's text.
pub fn year_tag(text: &str) -> YearTag {
  year_tag_in(text, this_year())
}

fn this_year() -> i32 {
  time::OffsetDateTime::now_utc().year().max(CLOCK_AT_LEAST)
}

fn year_tag_in(text: &str, now: i32) -> YearTag {
  let text = text.trim();
  if text.is_empty() {
    return YearTag::Missing;
  }
  let year = match index::split_date(text).0 {
    Some(y) => i32::try_from(y).unwrap_or(i32::MAX),
    // "0", "0000" and "9999" are numbers, only no year that can be.
    None => match text.parse::<u16>() {
      Ok(n) if text.len() <= 4 => i32::from(n),
      _ if text.starts_with("0000") => 0,
      _ => return YearTag::Unclear,
    },
  };
  if year > NO_YEAR && year <= now {
    YearTag::Real(year)
  } else {
    YearTag::NotReal(year)
  }
}

/// What a song's file says: what a lookup asks with, and what a write is compared against.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct SongLook {
  pub rel: RelPath,
  pub title: String,
  pub artist: String,
  pub album: String,
  /// The year tag as written ([`year_tag`]).
  pub year: String,
  pub duration_ms: u64,
  /// Lyrics in the tags, or any file in a companion's place.
  pub has_lyrics: bool,
  /// The file holds a year the app does not read, or more of it than it reads, so Undo could not bring it back:
  /// whatever `year` says, it has one, and it is left alone.
  pub year_held: bool,
  pub album_held: bool,
  /// The genre values as written, with "; " between them, and what they say together.
  pub genre: String,
  pub genre_tag: GenreTag,
  /// As `year_held`: a number, several values, a genre only another tag has.
  pub genre_held: bool,
  /// The date tag looks like the day a download was put online, not like a year the user gave the song
  /// ([`upload_date`]), and the comment is the link it came from.
  pub uploaded: bool,
  /// It came from a link, so its title can be a video's, its artist a channel and its length a little more than the
  /// song's.
  pub from_link: bool,
  /// Another artist, and the title to go with it, that the song may have: to be confirmed, never written as it is.
  /// Not against what the user typed, and for a download's own songs not what was put back by Undo.
  pub offer: Option<Offer>,
}

impl SongLook {
  fn of(rel: &RelPath, c: &Closer, has_file: bool) -> SongLook {
    let t = &c.tags;
    let held = held(c);
    SongLook {
      rel: rel.clone(),
      title: t.title.clone(),
      artist: t.artist.clone(),
      album: t.album.clone(),
      year: t.year.clone(),
      duration_ms: t.duration_ms,
      has_lyrics: has_file || c.lyrics,
      year_held: held.year,
      album_held: held.album,
      genre: genre_text(t),
      genre_tag: genre_of(t),
      genre_held: held.genre,
      uploaded: upload_date(&t.year).is_some() && is_link(&t.comment),
      from_link: upload_date(&t.year).is_some() || is_link(&t.comment),
      offer: None,
    }
  }

  /// The file is still the song that was looked up.
  fn same_song(&self, t: &TagRead) -> bool {
    self.title == t.title && self.artist == t.artist && self.duration_ms.abs_diff(t.duration_ms) <= SAME_LENGTH_MS
  }
}

fn genre_text(t: &TagRead) -> String {
  t.genres.join("; ")
}

fn genre_of(t: &TagRead) -> GenreTag {
  let song = SongNames {
    title: &t.title,
    artist: &t.artist,
    album: &t.album,
  };
  genre_tag(&t.genres, &song)
}

/// What the file holds that the app does not read (see [`SongLook::year_held`]).
struct Held {
  year: bool,
  album: bool,
  genre: bool,
}

/// Another tag's year counts only while the app reads none that can be one, its album and its genre only while it
/// reads none. "Other" in an ID3v1 tag is what programs write there for no genre.
fn held(c: &Closer) -> Held {
  let real = |text: &str| matches!(year_tag(text), YearTag::Real(_));
  let says_year = |text: &str| matches!(year_tag(text), YearTag::Real(_) | YearTag::Unclear);
  let says_genre = |g: &String| !is_placeholder(g) && !g.eq_ignore_ascii_case("Other");
  let no_genre = genre_of(&c.tags) != GenreTag::Real;
  Held {
    year: !c.year_exact || (!real(&c.tags.year) && c.others.iter().any(|o| says_year(&o.year))),
    album: !c.album_exact || (c.tags.album.is_empty() && c.others.iter().any(|o| !o.album.is_empty())),
    genre: !c.genre_exact || (no_genre && c.others.iter().flat_map(|o| &o.genres).any(says_genre)),
  }
}

/// The year of a date written as eight digits, the way a download carries the day its video was put online
/// ("20190301"). `None` for anything else, a plain year above all.
pub fn upload_date(text: &str) -> Option<i32> {
  if text.len() != 8 || !text.bytes().all(|b| b.is_ascii_digit()) {
    return None;
  }
  match year_tag(text) {
    YearTag::Real(y) => Some(y),
    _ => None,
  }
}

/// Nothing but a web link.
pub(crate) fn is_link(text: &str) -> bool {
  let rest = text.strip_prefix("https://").or_else(|| text.strip_prefix("http://"));
  rest.is_some_and(|r| r.len() > 3 && !r.contains(char::is_whitespace))
}

/// What [`look_at_songs`] found. Nothing was written.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct SongsLook {
  pub songs: Vec<SongLook>,
  /// Files that could not be looked at, by reason.
  pub left: Vec<NamedCount>,
  pub stopped: bool,
}

/// Reads what the songs say, of the whole library or of `only` these. Online-only files are not opened. `others`: the
/// artist tag of every song but `only` these, asked for when one of them can be somebody else's.
pub fn look_at_songs(
  lib: &Library,
  only: Option<&[RelPath]>,
  others: &dyn Fn() -> Result<Vec<String>>,
  progress: Progress,
  stop: Stop,
) -> Result<SongsLook> {
  let files: Vec<RelPath> = match only {
    Some(only) => only.to_vec(),
    None => fs::scan(&lib.root)?.into_iter().map(|f| f.rel).collect(),
  };
  let beside = lyrics_places(lib, &files);
  let done = AtomicUsize::new(0);
  progress(0, files.len());
  let read: Vec<Option<(RelPath, std::result::Result<SongLook, String>)>> = files
    .par_iter()
    .map(|rel| {
      if stop() {
        return None;
      }
      let look = look_at(lib, rel, &beside);
      progress(done.fetch_add(1, Ordering::Relaxed) + 1, files.len());
      Some((rel.clone(), look))
    })
    .collect();
  let mut out = SongsLook {
    stopped: read.iter().any(Option::is_none),
    ..SongsLook::default()
  };
  let mut left: BTreeMap<String, NamedCount> = BTreeMap::new();
  for (rel, look) in read.into_iter().flatten() {
    match look {
      Ok(song) => out.songs.push(song),
      Err(reason) => {
        let entry = left.entry(reason.clone()).or_insert_with(|| NamedCount {
          name: reason,
          files: 0,
          path: rel.to_string(),
        });
        entry.files += 1;
      }
    }
  }
  out.left = left.into_values().collect();
  if !out.stopped {
    // Without the record of what the user typed nothing is offered.
    let _ = add_offers(lib, &mut out.songs, only.map(|_| others));
  }
  Ok(out)
}

/// Who else the songs may be by. `others`: see [`look_at_songs`]; `None` for the whole library.
fn add_offers(lib: &Library, songs: &mut [SongLook], others: Option<&dyn Fn() -> Result<Vec<String>>>) -> Result<()> {
  // Only a song from a link is ever offered another artist; whose link is gone, the whole record says.
  if others.is_some() && !songs.iter().any(|s| s.from_link) {
    return Ok(());
  }
  let all: Vec<SongTags> = songs.iter().map(SongTags::seen).collect();
  let offers = match others {
    Some(others) => Offers::of_new(lib, &all, &others()?)?,
    None => Offers::of_library(lib, &all)?,
  };
  for (song, s) in songs.iter_mut().zip(&all) {
    song.from_link = offers.is_from_link(s);
    song.offer = offers.offer(s);
  }
  Ok(())
}

/// The [`companions::stem_key`] of every file in a companion's place, for the folders of `files`: each is
/// listed once.
fn lyrics_places(lib: &Library, files: &[RelPath]) -> HashSet<String> {
  let folders: HashSet<Option<RelPath>> = files.iter().map(RelPath::parent).collect();
  let mut out = HashSet::new();
  for folder in folders {
    let dir = folder.as_ref().map_or_else(|| lib.root.clone(), |f| lib.abs(f));
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
      let name = entry.file_name().to_string_lossy().to_string();
      if !companions::is_companion_name(&name) {
        continue;
      }
      let rel = match &folder {
        Some(f) => f.join(&name),
        None => RelPath::new(&name),
      };
      out.extend(rel.ok().map(|r| companions::stem_key(&r)));
    }
  }
  out
}

fn look_at(lib: &Library, rel: &RelPath, beside: &HashSet<String>) -> std::result::Result<SongLook, String> {
  let abs = lib.abs(rel);
  if online_only(&abs) {
    return Err(ONLINE_ONLY.into());
  }
  let has_file = beside.contains(&companions::stem_key(rel));
  match tags::read_closer(&abs) {
    Ok(c) => Ok(SongLook::of(rel, &c, has_file)),
    Err(_) => Err(UNREADABLE_TAGS.into()),
  }
}

/// A year to write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct YearWrite {
  pub year: i32,
  /// The user chose it over the year the song has. Without it only a missing year is written.
  pub replace: bool,
}

/// A genre to write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GenreWrite {
  /// One of [`BROAD_GENRES`]; anything else is not written.
  pub genre: String,
  /// The user chose it over a text that is no genre ([`GenreTag::Unclear`]). Without it only what is missing, a
  /// stand-in or a list of keywords makes room. A real genre never does.
  pub replace: bool,
}

/// New lyrics, as they were received.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NewLyrics {
  Timed(String),
  Plain(String),
}

/// What to write for one song.
#[derive(Clone, Debug, PartialEq)]
pub struct SongChange {
  /// The song as it was looked up.
  pub seen: SongLook,
  /// Both are written, over what the song has.
  pub names: Option<Names>,
  pub year: Option<YearWrite>,
  pub album: Option<String>,
  pub genre: Option<GenreWrite>,
  pub lyrics: Option<NewLyrics>,
}

/// How [`enrich_songs`] is run.
#[derive(Clone, Debug, Default)]
pub struct EnrichOptions {
  /// The track playing now: its file is skipped with "playing now" (its lyrics are not).
  pub protected: Vec<RelPath>,
  /// Continue this enrichment's batch, so one Undo takes it all back. Ignored unless it is one of this
  /// device.
  pub batch: Option<String>,
}

/// One enriched song and what it got.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct EnrichedSong {
  pub path: String,
  /// The title and artist it has now, when they were written.
  pub names: Option<Names>,
  pub year: Option<i32>,
  pub album: Option<String>,
  pub genre: Option<String>,
  /// The new lyrics file's name.
  pub lyrics: Option<String>,
}

/// What a run did.
#[derive(Serialize, Clone, Debug, Default)]
pub struct EnrichReport {
  #[serde(flatten)]
  pub report: BatchReport,
  pub enriched: Vec<EnrichedSong>,
  /// Songs in all.
  pub total: usize,
  /// The user stopped it: the songs not reached are as they were.
  pub stopped: bool,
}

/// Writes what was chosen, one song at a time, as one batch. `stop` is asked before each song; a file is
/// never left half done.
pub fn enrich_songs(
  lib: &Library,
  songs: &[SongChange],
  opts: &EnrichOptions,
  progress: Progress,
  stop: Stop,
) -> Result<EnrichReport> {
  let mut b = Batch::new(lib, ENRICH_SOURCE, &opts.protected);
  let mine = |e: &super::JournalEntry| e.source == ENRICH_SOURCE;
  if let Some(id) = opts.batch.as_deref().filter(|id| continues(lib, id, mine)) {
    b.id = id.to_string();
    b.report.batch = id.to_string();
  }
  let mut out = EnrichReport {
    total: songs.len(),
    ..EnrichReport::default()
  };
  let mut seen = HashSet::new();
  for (i, song) in songs.iter().enumerate() {
    progress(i, songs.len());
    if stop() {
      out.stopped = true;
      break;
    }
    if !seen.insert(song.seen.rel.as_str()) {
      continue;
    }
    out.enriched.extend(enrich_one(&mut b, song));
    if b.stopped {
      break;
    }
  }
  if !out.stopped && !b.stopped {
    progress(songs.len(), songs.len());
  }
  out.report = b.report;
  Ok(out)
}

/// One song: its tags, then its lyrics. `None` when nothing was written; the report says why.
fn enrich_one(b: &mut Batch, c: &SongChange) -> Option<EnrichedSong> {
  let rel = &c.seen.rel;
  let mut got = EnrichedSong {
    path: rel.to_string(),
    names: None,
    year: None,
    album: None,
    genre: None,
    lyrics: None,
  };
  let row = Applied {
    label: format!("Enriched {}", rel.file_name()),
    path_before: Some(rel.to_string()),
    path_after: Some(rel.to_string()),
  };
  let before = (b.report.skipped.len(), b.report.failed.len());
  let mut tagged = false;
  if c.names.is_some() || c.year.is_some() || c.album.is_some() || c.genre.is_some() {
    let mut notes = Vec::new();
    let outcome = write_fields(b, c, &row, &mut got, &mut notes);
    for reason in notes {
      b.record(Outcome::skipped(rel.as_str(), reason));
    }
    tagged = matches!(outcome, Outcome::Done { .. });
    // "No change" is nothing to tell: the notes have said why, or the file has it all already.
    if !matches!(outcome, Outcome::NoChange { .. }) {
      b.record(outcome);
    }
    if !tagged {
      (got.names, got.year, got.album, got.genre) = (None, None, None, None);
    }
  }
  if b.stopped {
    return tagged.then_some(got);
  }
  if let Some(words) = &c.lyrics {
    // The song as it reads now that its tags are written.
    let mut now = c.seen.clone();
    if let Some(n) = &got.names {
      (now.title, now.artist) = (n.title.clone(), n.artist.clone());
    }
    match add_lyrics(b, &now, words, &row.label) {
      Ok(name) => {
        got.lyrics = Some(name);
        // One row per song. Never through `record`: a new file says nothing about failed checks.
        if !tagged {
          b.report.applied.push(row);
        }
      }
      Err(outcome) => {
        let _: OpResult = b.record(outcome);
        said_once(&mut b.report, before);
      }
    }
  }
  (tagged || got.lyrics.is_some()).then_some(got)
}

/// Drops the newest row when the rows since `from` (skipped, failed) have said the same already: one song that is
/// read-only, gone or online only is one song left alone.
pub(super) fn said_once(report: &mut BatchReport, from: (usize, usize)) {
  if let Some((last, rest)) = report.skipped[from.0..].split_last() {
    if rest.iter().any(|s| s.path == last.path && s.reason == last.reason) {
      report.skipped.pop();
    }
  }
  if let Some((last, rest)) = report.failed[from.1..].split_last() {
    if rest.iter().any(|f| f.path == last.path && f.error == last.error) {
      report.failed.pop();
    }
  }
}

/// The title and artist, the year, the album and the genre, as one tag edit. `notes`: why a single field was left alone.
fn write_fields(
  b: &mut Batch,
  c: &SongChange,
  row: &Applied,
  got: &mut EnrichedSong,
  notes: &mut Vec<&'static str>,
) -> Outcome {
  let rel = &c.seen.rel;
  if online_only(&b.lib.abs(rel)) {
    return Outcome::skipped(rel.as_str(), ONLINE_ONLY);
  }
  if let Some(o) = audio_guard(b, rel).or_else(|| settle_guard(b.lib, rel)) {
    return o;
  }
  let abs = b.lib.abs(rel);
  // A title goes back by the bytes of the file, as a clean-up's and a download's do.
  let way_back = if c.names.is_some() {
    WayBack::Bytes
  } else {
    WayBack::Tags
  };
  write_tags_back(b, rel, row.label.clone(), None, way_back, |now| {
    if !c.seen.same_song(now) {
      return Err(SONG_CHANGED.to_string());
    }
    // Read for this write: whatever changes after it, the write path sees.
    let held = match tags::read_closer(&abs) {
      Ok(closer) if closer.tags == *now => held(&closer),
      Ok(_) => return Err(SONG_CHANGED.to_string()),
      Err(_) => return Err(UNREADABLE_TAGS.to_string()),
    };
    let mut changes = TagSet::default();
    let full = |n: &&Names| !n.title.trim().is_empty() && !n.artist.trim().is_empty();
    if let Some(n) = c.names.as_ref().filter(full) {
      let names = Names {
        title: n.title.trim().to_string(),
        artist: n.artist.trim().to_string(),
      };
      (changes.title, changes.artist) = (Some(names.title.clone()), Some(names.artist.clone()));
      got.names = Some(names);
    }
    if let Some(y) = c.year {
      let missing = matches!(year_tag(&now.year), YearTag::Missing | YearTag::NotReal(_));
      if now.year != c.seen.year {
        notes.push(YEAR_CHANGED);
      } else if held.year {
        notes.push(YEAR_HELD);
      } else if !missing && !y.replace {
        notes.push(YEAR_THERE);
      } else {
        changes.year = Some(y.year.to_string());
        got.year = Some(y.year);
      }
    }
    if let Some(album) = c.album.as_ref().filter(|a| !a.trim().is_empty()) {
      // Only ever into an empty field.
      if held.album {
        notes.push(ALBUM_HELD);
      } else if now.album.is_empty() && c.seen.album.is_empty() {
        changes.album = Some(album.trim().to_string());
        got.album = Some(album.trim().to_string());
      } else {
        notes.push(ALBUM_CHANGED);
      }
    }
    if let Some(g) = c.genre.as_ref().filter(|g| BROAD_GENRES.contains(&g.genre.as_str())) {
      // Never over a genre; what stands for none, or is a video's keywords, goes.
      let stays = match genre_of(now) {
        GenreTag::Real => true,
        GenreTag::Unclear => !g.replace,
        _ => false,
      };
      if genre_text(now) != c.seen.genre {
        notes.push(GENRE_CHANGED);
      } else if held.genre {
        notes.push(GENRE_HELD);
      } else if stays {
        notes.push(GENRE_THERE);
      } else {
        changes.genre = Some(g.genre.clone());
        got.genre = Some(g.genre.clone());
      }
    }
    Ok(changes)
  })
}

/// The file the words become: its suffix and its bytes. `None` when the app could not show them.
fn lyrics_file(words: &NewLyrics) -> Option<(&'static str, Vec<u8>)> {
  let (suffix, mut text) = match words {
    NewLyrics::Timed(lrc) => (".lrc", format!("{LYRICS_FROM}\n{}", lyrics::not_generated(lrc))),
    NewLyrics::Plain(text) => (".txt", lyrics::not_generated(text).to_string()),
  };
  if !text.ends_with(['\n', '\r']) {
    text.push('\n');
  }
  let bytes = text.into_bytes();
  let timed = lyrics::kind_of(&bytes)? == lyrics::LyricsKind::Timed;
  (timed || suffix == ".txt").then_some((suffix, bytes))
}

/// The new lyrics file beside `seen`'s song: its name, or why there is none.
fn add_lyrics(b: &mut Batch, seen: &SongLook, words: &NewLyrics, label: &str) -> std::result::Result<String, Outcome> {
  let (lib, rel) = (b.lib, &seen.rel);
  let path = rel.as_str();
  let abs = lib.abs(rel);
  let skip = |reason: &str| Outcome::skipped(path, reason);
  if online_only(&abs) {
    return Err(skip(ONLINE_ONLY));
  }
  // A song that cannot be written may still get a file beside it.
  if let Some(o) = track_guard(rel).or_else(|| check_there(&abs, path, false).err()) {
    return Err(o);
  }
  let free = || match companions::taken(&lib.root, rel) {
    Ok(None) => Ok(()),
    Ok(Some(_)) => Err(skip(LYRICS_FILE_THERE)),
    Err(e) => Err(skip_or_fail(path, e)),
  };
  free()?;
  match tags::read(&abs) {
    Ok(now) if !seen.same_song(&now) => return Err(skip(SONG_CHANGED)),
    Ok(_) => {}
    Err(Error::Tag(_)) => return Err(skip(UNREADABLE_TAGS)),
    Err(e) => return Err(skip_or_fail(path, e)),
  }
  if tags::lyrics(&abs).is_ok_and(|l| !l.is_empty()) {
    return Err(skip(LYRICS_THERE));
  }
  let (suffix, bytes) = lyrics_file(words).ok_or_else(|| skip(NO_WORDS))?;
  let to = companions::beside(rel, suffix).map_err(|e| Outcome::failed(path, e))?;
  let dest = lib.abs(&to);
  let hash = blake3::hash(&bytes).to_hex().to_string();

  let mut e = b.entry(Kind::Lyrics, label.to_string());
  e.path_after = Some(to.clone());
  e.file_hash_after = Some(hash.clone());
  preimage(lib, &e, path)?;
  let dir = dest.parent().unwrap_or(&lib.root);
  let tmp = match fs::new_tmp(dir, &e.id, &suffix[1..], &bytes) {
    Ok(tmp) => tmp,
    Err(err) => return Err(give_up(lib, &mut e, skip_or_fail(path, err), None)),
  };
  // From here every way out but success removes the temp.
  fault::point("after_tmp_write");
  let placed = (|| {
    if fs::file_hash(&tmp).ok().as_deref() != Some(hash.as_str()) {
      return Err(Outcome::failed(path, Error::Verify(NOT_CHECKED_OUT.into())));
    }
    fault::point("after_verify");
    fault::hook("before_replace", &dest);
    // A file that appeared meanwhile, in any companion's place.
    free()?;
    fault::hook("before_rename", &dest);
    fs::place_new(&tmp, &dest).map_err(|err| match err {
      Error::Exists(_) => skip(LYRICS_FILE_THERE),
      err => skip_or_fail(path, err),
    })
  })();
  if let Err(outcome) = placed {
    let _ = fs::remove_file(&tmp);
    return Err(give_up(lib, &mut e, outcome, None));
  }
  fault::point("after_replace");
  commit(lib, &mut e, path)?;
  Ok(to.file_name().to_string())
}

/// The newest enrichment of this device with songs that can still be put back, whatever came after it.
pub fn last_enrich(lib: &Library) -> Result<Option<ChangeSummary>> {
  let all = journal::read_all_light(&lib.root)?;
  let own = still_undoable(lib, &all, |e| e.source == ENRICH_SOURCE && e.device == lib.device);
  Ok(own.into_iter().map(|(s, _)| s).max_by_key(|s| s.ts))
}

/// The songs whose enrichment was taken back on this device ([`enrichments_taken_back`]).
#[derive(Clone, Debug, Default)]
pub struct TakenBack(HashSet<String>);

impl TakenBack {
  pub fn has(&self, rel: &RelPath) -> bool {
    self.0.contains(&companions::stem_key(rel))
  }
}

/// The songs whose enrichment, a part of it at least, was undone on this device: nobody wants it again unless the
/// user asks. Read from the journal, so it holds after a restart; a song is known by its folder and name.
pub fn enrichments_taken_back(lib: &Library) -> Result<TakenBack> {
  let all = journal::read_all_light(&lib.root)?;
  let runs: HashSet<&str> = all
    .iter()
    .filter(|e| e.source == ENRICH_SOURCE)
    .map(|e| e.batch.as_str())
    .collect();
  let back = all
    .iter()
    .filter(|e| e.committed && e.device == lib.device)
    .filter(|e| e.source.strip_prefix("undo:").is_some_and(|b| runs.contains(b)))
    .filter_map(undo::undone_path);
  Ok(TakenBack(back.map(companions::stem_key).collect()))
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn years_that_cannot_be_count_as_missing() {
    use YearTag::*;
    for (text, want) in [
      ("", Missing),
      ("  ", Missing),
      ("2004", Real(2004)),
      ("20040301", Real(2004)),
      ("2004-03-01", Real(2004)),
      ("01/03/2004", Real(2004)),
      ("1901", Real(1901)),
      ("2026", Real(2026)),
      ("1900", NotReal(1900)),
      ("1900-01-01", NotReal(1900)),
      ("1899", NotReal(1899)),
      ("2027", NotReal(2027)),
      ("20990101", NotReal(2099)),
      ("0", NotReal(0)),
      ("0000", NotReal(0)),
      ("0000-00-00", NotReal(0)),
      ("9999", NotReal(9999)),
      ("n.d.", Unclear),
      ("the nineties", Unclear),
      ("20041301", Unclear),
    ] {
      assert_eq!(year_tag_in(text, 2026), want, "{text:?}");
    }
    // A clock that is years behind does not make this year's songs songs of the future.
    assert!(this_year() >= CLOCK_AT_LEAST);
  }

  #[test]
  fn an_upload_date_is_eight_digits_of_a_day_that_can_be() {
    for (text, want) in [
      ("20190301", Some(2019)),
      ("20041301", None),
      ("19000101", None),
      ("99990101", None),
      ("2019", None),
      ("2019-03-01", None),
      ("201903011", None),
      ("2019 301", None),
      ("", None),
    ] {
      assert_eq!(upload_date(text), want, "{text:?}");
    }
    assert!(is_link("https://www.youtube.com/watch?v=AbCdEfGhIjK") && is_link("http://a.example"));
    for no in [
      "",
      "https://",
      "see https://a.example",
      "https://a.example by someone",
      "a.example",
    ] {
      assert!(!is_link(no), "{no:?}");
    }
  }

  #[test]
  fn lyrics_files_say_where_they_come_from_and_are_never_generated() {
    let timed = "[ti:Song]\n[00:01.00]One\n[00:02.00]Two";
    let (suffix, bytes) = lyrics_file(&NewLyrics::Timed(timed.into())).unwrap();
    assert_eq!(suffix, ".lrc");
    assert_eq!(String::from_utf8(bytes).unwrap(), format!("[re:lrclib.net]\n{timed}\n"));
    let (suffix, bytes) = lyrics_file(&NewLyrics::Plain("One\r\n\r\nTwo\r\n".into())).unwrap();
    assert_eq!((suffix, bytes.as_slice()), (".txt", b"One\r\n\r\nTwo\r\n".as_slice()));
    // The mark of a speech recogniser in the answer does not come along.
    for mark in ["[re:yt-asr]\n", "\u{feff}[RE:YT-ASR]\r\n\r\n[re:yt-asr]\n"] {
      let (_, bytes) = lyrics_file(&NewLyrics::Timed(format!("{mark}{timed}"))).unwrap();
      assert_eq!(String::from_utf8(bytes).unwrap(), format!("[re:lrclib.net]\n{timed}\n"));
      let (_, bytes) = lyrics_file(&NewLyrics::Plain(format!("{mark}One\nTwo"))).unwrap();
      assert_eq!(bytes, b"One\nTwo\n");
    }
    // What the app could not show is not written.
    for none in [
      NewLyrics::Timed(String::new()),
      NewLyrics::Timed("no times here".into()),
      NewLyrics::Timed("[00:01.00]\n[00:02.00]\n".into()),
      NewLyrics::Plain(" \n\n".into()),
      NewLyrics::Plain("One\u{0}Two".into()),
      NewLyrics::Plain("x".repeat(2 << 20)),
    ] {
      assert_eq!(lyrics_file(&none), None);
    }
  }
}
