//! Titles and artists that came from a video, put right: what `titles` says about the songs, and the writes. The ticked
//! proposals of a clean-up are part of its run (`clean`); a download's own songs are done as soon as they are there
//! ([`correct_new_titles`]). Each is one journaled tag edit of title and artist, with every guard of one, and the bytes
//! from before on record, so that Undo gives the same file back. Nothing else of the song changes: not its file name, so
//! playlists, lyrics beside it and "already downloaded" go on working.
//!
//! What the user wrote is theirs. A song whose title was typed in the app is never changed here, one whose artist was
//! keeps that artist, and a title that was put back by Undo is not changed by itself again.
//!
//! A proposal that is not certain and names another artist is an [`Offer`]: nothing is written for it here. A download
//! tells the user about it ([`unsure_titles`]), and "Enrich songs" asks MusicBrainz who is right (`enrich`).

use super::clean::{online_only, ONLINE_ONLY};
use super::companions::stem_key;
use super::enrich::{is_link, SongLook};
use super::tagwrite::{audio_guard, settle_guard, write_tags_back, Batch, OpResult, Outcome, WayBack};
use super::{journal, undo, upload_date, BatchReport, JournalEntry, Kind, ENRICH_SOURCE};
use crate::error::Result;
use crate::model::{Library, RelPath, TagSet};
use crate::tags::{self, CleanKind, TagRead};
use crate::titles::{self, suggest, Known, Offer, SongText, TitleFix};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// `source` of a title the user ticked in "Clean up song files".
pub const TITLES_SOURCE: &str = "titles";
/// `source` of a title a download's own song got.
pub const DOWNLOAD_SOURCE: &str = "download";

const TITLE_CHANGED: &str = "the title changed since the check, so it was left alone";

pub(crate) fn is_title_source(source: &str) -> bool {
  source == TITLES_SOURCE || source == DOWNLOAD_SOURCE
}

/// What a song's title and artist are and should be.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct TitleProposal {
  /// In the library.
  pub path: String,
  pub old_title: String,
  pub old_artist: String,
  /// One of the two can be as it was.
  pub title: String,
  pub artist: String,
  /// False: the user should look at it first.
  pub certain: bool,
  /// Why, in plain words.
  pub reason: String,
  /// The extras the song holds too, so that a song with both is counted once.
  pub kinds: Vec<CleanKind>,
}

/// A title and an artist to write, and those the song had when it was looked at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TitleChange {
  pub rel: RelPath,
  pub old_title: String,
  pub old_artist: String,
  pub title: String,
  pub artist: String,
}

impl TitleProposal {
  /// The change it proposes; `None` when its path is none of a library.
  pub fn change(&self) -> Option<TitleChange> {
    Some(TitleChange {
      rel: RelPath::new(&self.path).ok()?,
      old_title: self.old_title.clone(),
      old_artist: self.old_artist.clone(),
      title: self.title.clone(),
      artist: self.artist.clone(),
    })
  }
}

/// A song whose title or artist was changed.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct TitledSong {
  pub path: String,
  pub old_title: String,
  pub old_artist: String,
  pub title: String,
  pub artist: String,
}

impl TitledSong {
  pub(crate) fn of(c: &TitleChange) -> TitledSong {
    TitledSong {
      path: c.rel.to_string(),
      old_title: c.old_title.clone(),
      old_artist: c.old_artist.clone(),
      title: c.title.trim().to_string(),
      artist: c.artist.trim().to_string(),
    }
  }
}

/// One song's tags as far as titles need them.
#[derive(Clone, Debug)]
pub(crate) struct SongTags {
  rel: RelPath,
  title: String,
  artist: String,
  album: String,
  from_link: bool,
}

impl SongTags {
  /// `None` when the tags cannot be read: the clean-up says so already.
  pub(crate) fn read(rel: &RelPath, abs: &Path) -> Option<SongTags> {
    tags::read(abs).ok().map(|t| SongTags::of(rel, &t))
  }

  fn of(rel: &RelPath, t: &TagRead) -> SongTags {
    SongTags {
      rel: rel.clone(),
      title: t.title.clone(),
      artist: t.artist.clone(),
      album: t.album.clone(),
      from_link: is_link(&t.comment) || upload_date(&t.year).is_some(),
    }
  }

  /// From what a look at the song has read already.
  pub(crate) fn seen(song: &SongLook) -> SongTags {
    SongTags {
      rel: song.rel.clone(),
      title: song.title.clone(),
      artist: song.artist.clone(),
      album: song.album.clone(),
      from_link: song.from_link,
    }
  }

  /// Its link may be gone since a clean-up.
  fn is_from_link(&self, by_hand: &ByHand) -> bool {
    self.from_link || by_hand.linked.contains(&self.rel.key())
  }

  fn text(&self, by_hand: &ByHand) -> SongText<'_> {
    SongText {
      title: &self.title,
      artist: &self.artist,
      album: &self.album,
      file_name: self.rel.file_name(),
      from_link: self.is_from_link(by_hand),
    }
  }

  fn suggest(&self, known: &Known, by_hand: &ByHand) -> Option<TitleFix> {
    let fix = suggest(&self.text(by_hand), known)?;
    match by_hand.wrote(self) {
      Wrote::Nothing => Some(fix),
      Wrote::Title => None,
      // Saved beside the title as it is, so the title is at least not sure to be wrong.
      Wrote::Artist => (fix.title != self.title).then(|| TitleFix {
        artist: self.artist.clone(),
        certain: false,
        ..fix
      }),
    }
  }
}

/// What is known beside the songs when their offers are read.
pub(crate) struct Offers {
  by_hand: ByHand,
  known: Known,
  /// The songs whose title was put back: nothing is offered for them by itself.
  back: HashSet<String>,
}

impl Offers {
  /// For the whole library, whose `songs` know each other: the user asked, so what was put back is offered again.
  pub(crate) fn of_library(lib: &Library, songs: &[SongTags]) -> Result<Offers> {
    Ok(Offers {
      // The whole record: what clean-ups took out, too.
      by_hand: ByHand::of(&journal::read_all(&lib.root)?),
      known: Known::of(songs.iter().map(|s| s.artist.as_str())),
      back: HashSet::new(),
    })
  }

  /// For the `songs` a download has just brought. `others`: the artist tag of every other song of the library.
  pub(crate) fn of_new(lib: &Library, songs: &[SongTags], others: &[String]) -> Result<Offers> {
    let all = journal::read_all_light(&lib.root)?;
    let own = songs.iter().map(|s| s.artist.as_str());
    Ok(Offers {
      by_hand: ByHand::of(&all),
      known: Known::of(others.iter().map(String::as_str).chain(own)),
      back: taken_back(lib, &all),
    })
  }

  pub(crate) fn is_from_link(&self, s: &SongTags) -> bool {
    s.is_from_link(&self.by_hand)
  }

  /// Another artist, and the title to go with it, that the song may have. Never against what the user typed.
  pub(crate) fn offer(&self, s: &SongTags) -> Option<Offer> {
    if self.back.contains(&stem_key(&s.rel)) || self.by_hand.wrote(s) != Wrote::Nothing {
      return None;
    }
    titles::offer(&s.text(&self.by_hand), &self.known)
  }
}

/// What the songs' titles and artists should be, by path. `songs`: the whole library's, so that they know each other.
pub(crate) fn proposals(lib: &Library, songs: &[SongTags]) -> Vec<TitleProposal> {
  // Without the record of what the user typed nothing is proposed. The whole record: what clean-ups took out, too.
  let Ok(all) = journal::read_all(&lib.root) else {
    return Vec::new();
  };
  let by_hand = ByHand::of(&all);
  let known = Known::of(songs.iter().map(|s| s.artist.as_str()));
  let mut out: Vec<TitleProposal> = songs
    .iter()
    .filter_map(|s| {
      let fix = s.suggest(&known, &by_hand)?;
      Some(TitleProposal {
        path: s.rel.to_string(),
        old_title: s.title.clone(),
        old_artist: s.artist.clone(),
        title: fix.title,
        artist: fix.artist,
        certain: fix.certain,
        reason: fix.reason,
        kinds: Vec::new(),
      })
    })
    .collect();
  out.sort_by(|a, b| a.path.cmp(&b.path));
  out
}

/// What the user wrote into a song in the app, as far as the song still says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wrote {
  Nothing,
  Artist,
  Title,
}

/// The titles and artists the user typed, by the place of the song now (its moves in the app are followed) and by its
/// file name (for a move made elsewhere); and the songs a clean-up took the link out of, by their place.
#[derive(Default)]
struct ByHand {
  places: HashMap<String, Vec<TagSet>>,
  names: HashMap<String, Vec<TagSet>>,
  linked: HashSet<String>,
}

fn name_key(rel: &RelPath) -> String {
  crate::model::path_key(rel.file_name())
}

impl ByHand {
  fn of(all: &[JournalEntry]) -> ByHand {
    let mut out = ByHand::default();
    for e in all.iter().filter(|e| e.committed) {
      let Some(rel) = &e.path_after else { continue };
      match (e.kind, &e.path_before) {
        (Kind::Move | Kind::Rename, Some(from)) => {
          if let Some(edits) = out.places.remove(&from.key()) {
            out.places.entry(rel.key()).or_default().extend(edits);
          }
          if let Some(edits) = out.names.get(&name_key(from)).cloned() {
            out.names.entry(name_key(rel)).or_default().extend(edits);
          }
          if out.linked.remove(&from.key()) {
            out.linked.insert(rel.key());
          }
        }
        (Kind::Clean, _) => {
          let items = e.removed.iter().flat_map(|r| &r.items);
          if items.into_iter().any(|x| is_link(&x.text)) {
            out.linked.insert(rel.key());
          }
        }
        // A recovered one is an edit a crash cut off.
        (Kind::Tags, _) if e.source == "user" || e.source == "recovery" => {
          let Some(edit) = e
            .tags_after
            .as_ref()
            .filter(|t| t.title.is_some() || t.artist.is_some())
          else {
            continue;
          };
          out.places.entry(rel.key()).or_default().push(edit.clone());
          out.names.entry(name_key(rel)).or_default().push(edit.clone());
        }
        _ => {}
      }
    }
    out
  }

  /// An edit counts while the song still says what it wrote: one that was undone, or written over by a new download,
  /// is nobody's any more.
  fn wrote(&self, s: &SongTags) -> Wrote {
    let edits = [self.places.get(&s.rel.key()), self.names.get(&name_key(&s.rel))];
    let mut out = Wrote::Nothing;
    for edit in edits.into_iter().flatten().flatten() {
      if edit.title.as_ref().is_some_and(|t| t.trim() == s.title) {
        return Wrote::Title;
      }
      if edit.artist.as_ref().is_some_and(|a| a.trim() == s.artist) {
        out = Wrote::Artist;
      }
    }
    out
  }
}

/// Tier 1: one song's title and artist. `arrived`: a download's own file, whose writer has ended, so that it need not
/// be left alone for a while first.
pub(crate) fn write_title(b: &mut Batch, c: &TitleChange, label: String, arrived: bool) -> Outcome {
  let path = c.rel.as_str();
  let abs = b.lib.abs(&c.rel);
  if online_only(&abs) {
    return Outcome::skipped(path, ONLINE_ONLY);
  }
  let settled = |b: &Batch| if arrived { None } else { settle_guard(b.lib, &c.rel) };
  if let Some(o) = audio_guard(b, &c.rel).or_else(|| settled(b)) {
    return o;
  }
  write_tags_back(b, &c.rel, label, None, WayBack::Bytes, |now| {
    if now.title != c.old_title || now.artist != c.old_artist || c.title.trim().is_empty() {
      return Err(TITLE_CHANGED.to_string());
    }
    Ok(TagSet {
      title: Some(c.title.clone()),
      artist: Some(c.artist.clone()),
      ..TagSet::default()
    })
  })
}

/// What was done to the songs of one download.
#[derive(Serialize, Clone, Debug, Default)]
pub struct NewTitles {
  #[serde(flatten)]
  pub report: BatchReport,
  pub titles: Vec<TitledSong>,
  /// Songs that may be by somebody else than their artist tag says. Nothing was written for them.
  pub unsure: Vec<UnsureTitle>,
}

/// A song of a download, as it is now, and the title and artist it may have instead.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct UnsureTitle {
  pub path: String,
  pub old_title: String,
  pub old_artist: String,
  pub title: String,
  pub artist: String,
  /// Why, in plain words.
  pub reason: String,
}

/// What [`correct_new_titles`] would change: the titles and artists that are certain for the songs a download has just
/// brought. `others`: the artist tag of every other song of the library. Reads only.
pub fn new_titles(lib: &Library, files: &[RelPath], others: &[String]) -> Result<Vec<TitleChange>> {
  let songs = new_songs(lib, files);
  if songs.is_empty() {
    return Ok(Vec::new());
  }
  let Offers { by_hand, known, back } = Offers::of_new(lib, &songs, others)?;
  let mine = songs.iter().filter(|s| !back.contains(&stem_key(&s.rel)));
  let changes = mine.filter_map(|s| {
    let fix = s.suggest(&known, &by_hand).filter(|f| f.certain)?;
    Some(TitleChange {
      rel: s.rel.clone(),
      old_title: s.title.clone(),
      old_artist: s.artist.clone(),
      title: fix.title,
      artist: fix.artist,
    })
  });
  Ok(changes.collect())
}

/// The songs of a download that may be by somebody else, as they are after [`correct_new_titles`]. Reads only.
pub fn unsure_titles(lib: &Library, files: &[RelPath], others: &[String]) -> Result<Vec<UnsureTitle>> {
  let songs = new_songs(lib, files);
  if songs.is_empty() {
    return Ok(Vec::new());
  }
  let offers = Offers::of_new(lib, &songs, others)?;
  let unsure = songs.iter().filter_map(|s| {
    let offer = offers.offer(s)?;
    Some(UnsureTitle {
      path: s.rel.to_string(),
      old_title: s.title.clone(),
      old_artist: s.artist.clone(),
      title: offer.names.title,
      artist: offer.names.artist,
      reason: offer.reason,
    })
  });
  Ok(unsure.collect())
}

/// The tags of the files a download brought, those of them that it wrote.
fn new_songs(lib: &Library, files: &[RelPath]) -> Vec<SongTags> {
  let mut seen = HashSet::new();
  // A download writes its link into every song, also over the tags of one that was there already (and keeps that
  // file's time). Without a link the song is not one it wrote, whatever it was named for.
  files
    .iter()
    .filter(|rel| seen.insert(rel.key()) && !online_only(&lib.abs(rel)))
    .filter_map(|rel| SongTags::read(rel, &lib.abs(rel)))
    .filter(|s| s.from_link)
    .collect()
}

/// Writes what [`new_titles`] found, as one batch. The files need not be left alone for a while first: the program that
/// wrote them has ended. Songs with nothing certain are not touched and not reported.
pub fn correct_new_titles(lib: &Library, changes: &[TitleChange]) -> NewTitles {
  let mut out = NewTitles::default();
  let mut b = Batch::new(lib, DOWNLOAD_SOURCE, &[]);
  for change in changes {
    let label = format!("Corrected the title of {}", change.title.trim());
    let outcome = write_title(&mut b, change, label, true);
    if let OpResult::Done(_) = b.record(outcome) {
      out.titles.push(TitledSong::of(change));
    }
    if b.stopped {
      break;
    }
  }
  out.report = b.report;
  out
}

/// The songs whose corrected title was undone on this device, by folder and name. An enrichment counts for the songs
/// it gave a title or an artist.
fn taken_back(lib: &Library, all: &[JournalEntry]) -> HashSet<String> {
  let named = |e: &&JournalEntry| {
    let wrote = e.tags_after.as_ref();
    e.source == ENRICH_SOURCE && wrote.is_some_and(|t| t.title.is_some() || t.artist.is_some())
  };
  let runs: HashSet<&str> = all
    .iter()
    .filter(|e| is_title_source(&e.source))
    .map(|e| e.batch.as_str())
    .collect();
  let songs: HashSet<(&str, String)> = all
    .iter()
    .filter(named)
    .filter_map(|e| Some((e.batch.as_str(), stem_key(e.path_after.as_ref()?))))
    .collect();
  let undone = all.iter().filter(|e| e.committed && e.device == lib.device);
  undone
    .filter(|e| e.kind == Kind::Tags)
    .filter_map(|e| {
      let batch = e.source.strip_prefix("undo:")?;
      let song = stem_key(undo::undone_path(e)?);
      let back = runs.contains(batch) || songs.contains(&(batch, song.clone()));
      back.then_some(song)
    })
    .collect()
}
