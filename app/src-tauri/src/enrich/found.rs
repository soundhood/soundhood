//! What a lookup found, and how it becomes changes to songs. No lyrics text is kept here: it stays in the
//! engine's cache, which is also where results are read from again after a restart.

use serde::{Deserialize, Serialize};
use soundhood_core::api::Core;
use soundhood_core::enrich::{
  Ask, Cache, Confidence, Enricher, Kept, Lyrics, Names, Part, Proposal, Reason, ReasonCode, SongFacts, Stop, StopCode,
  YearFound,
};
use soundhood_core::genres::{listed_genres, GenreTag, SongNames};
use soundhood_core::ingest::{
  upload_date, year_tag, EnrichOptions, EnrichReport, GenreWrite, NamedCount, NewLyrics, Skipped, SongChange, SongLook,
  YearTag, YearWrite,
};
use soundhood_core::RelPath;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

/// Said of a song whose words are no longer in the cache.
pub const WORDS_GONE: &str = "the lyrics are no longer kept from the lookup; look them up again";
/// LRCLIB knows the song and says it has no words.
pub const NO_WORDS: &str = "LRCLIB says the song has no words.";
/// The core's own words for a song LRCLIB does not know.
pub const NOT_KNOWN: &str = "LRCLIB does not know this song.";

/// The facts a lookup asks with. A year that cannot be counts as missing, and so does the day a download was put
/// online.
pub fn facts(look: &SongLook) -> SongFacts {
  SongFacts {
    id: look.rel.to_string(),
    title: look.title.clone(),
    artist: look.artist.clone(),
    album: look.album.clone(),
    duration_ms: look.duration_ms,
    year: match year_tag(&look.year) {
      YearTag::Real(y) if !look.uploaded => Some(y),
      _ => None,
    },
    keep_year: look.year_held,
    keep_album: look.album_held,
    has_genre: !lacks_genre(look),
    has_lyrics: look.has_lyrics,
    file_name: look.rel.file_name().to_string(),
    from_link: look.from_link,
    offer: look.offer.clone(),
  }
}

/// Its title can be a video's and its artist an uploader: somebody else is offered.
fn lacks_names(look: &SongLook) -> bool {
  look.offer.is_some()
}

fn lacks_year(look: &SongLook) -> bool {
  !look.year_held && (look.uploaded || !matches!(year_tag(&look.year), YearTag::Real(_)))
}

fn lacks_album(look: &SongLook) -> bool {
  !look.album_held && look.album.is_empty()
}

/// Every song the list of songs has under "No genre yet", and one with a list of keywords.
fn lacks_genre(look: &SongLook) -> bool {
  !look.genre_held && look.genre_tag != GenreTag::Real
}

/// Songs that have no genre, but a text in its place the app could not put back exactly: they stay as they are.
pub fn genre_texts_held(songs: &[SongLook]) -> usize {
  let held = |s: &&SongLook| s.genre_held && s.genre_tag != GenreTag::Real;
  songs.iter().filter(held).count()
}

/// The broad genres a song's list of keywords names besides `genre`.
fn also_named(look: &SongLook, genre: &str) -> Vec<String> {
  if look.genre_tag != GenreTag::Keywords {
    return Vec::new();
  }
  let song = SongNames {
    title: &look.title,
    artist: &look.artist,
    album: &look.album,
  };
  let mut named = listed_genres(&look.genre, &song);
  named.retain(|g| g != genre);
  named
}

fn needs(look: &SongLook, ask: &Ask) -> bool {
  (ask.years && (lacks_year(look) || (ask.recheck_years && !look.year_held)))
    || (ask.albums && lacks_album(look))
    || (ask.genres && lacks_genre(look))
    || (ask.lyrics && !look.has_lyrics)
    || (ask.names && lacks_names(look))
}

/// What kind of year a found one would replace.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum YearWas {
  Missing,
  /// 1900 or older, or in the future.
  NotReal,
  /// A text that names no year.
  Unclear,
  /// The day a download was put online ([`SongLook::uploaded`]): not a year the user gave it.
  Upload,
  /// Another year: only ever written when the user ticks it.
  Differs,
}

/// The title and artist the song should have; the two go together.
#[derive(Clone, Debug, PartialEq)]
struct FoundNames {
  names: Names,
  sure: bool,
  why: String,
}

#[derive(Clone, Debug, PartialEq)]
struct FoundYear {
  year: i32,
  was: YearWas,
  sure: bool,
  why: String,
}

#[derive(Clone, Debug, PartialEq)]
struct FoundAlbum {
  album: String,
  sure: bool,
  why: String,
}

#[derive(Clone, Debug, PartialEq)]
struct FoundGenre {
  genre: String,
  sure: bool,
  why: String,
}

#[derive(Clone, Debug, PartialEq)]
struct FoundLyrics {
  timed: bool,
  sure: bool,
  why: String,
}

/// One song something was found for.
#[derive(Clone, Debug, PartialEq)]
pub struct FoundSong {
  look: SongLook,
  /// What the answers are about: the song, with the title and artist it should have when those are sure.
  asked: SongFacts,
  names: Option<FoundNames>,
  year: Option<FoundYear>,
  album: Option<FoundAlbum>,
  genre: Option<FoundGenre>,
  lyrics: Option<FoundLyrics>,
}

impl FoundSong {
  /// What `p` would change about the song; `None` when nothing.
  fn of(look: &SongLook, p: &Proposal) -> Option<FoundSong> {
    let sure = |c: &Confidence| *c == Confidence::High;
    let uploaded = upload_date(&look.year).filter(|_| look.uploaded);
    let names = match &p.names {
      Part::Found {
        value, confidence, why, ..
      } => Some(FoundNames {
        names: value.clone(),
        sure: sure(confidence),
        why: why.clone(),
      }),
      _ => None,
    };
    let mut asked = facts(look);
    if let Some(names) = p.names.sure() {
      asked = asked.named(names);
    }
    let year = match &p.year {
      Part::Found {
        value: YearFound { year, differs, .. },
        confidence,
        why,
        ..
        // A year that would count as missing again is no answer, nor is the one a download has.
      } if !look.year_held && uploaded != Some(*year) && matches!(year_tag(&year.to_string()), YearTag::Real(_)) => Some(FoundYear {
        year: *year,
        was: match (differs, year_tag(&look.year)) {
          _ if uploaded.is_some() => YearWas::Upload,
          (true, _) | (_, YearTag::Real(_)) => YearWas::Differs,
          (_, YearTag::Missing) => YearWas::Missing,
          (_, YearTag::NotReal(_)) => YearWas::NotReal,
          (_, YearTag::Unclear) => YearWas::Unclear,
        },
        sure: sure(confidence),
        why: why.clone(),
      }),
      _ => None,
    };
    let album = match &p.album {
      Part::Found {
        value, confidence, why, ..
      } if !look.album_held && !value.trim().is_empty() => Some(FoundAlbum {
        album: value.trim().to_string(),
        sure: sure(confidence),
        why: why.clone(),
      }),
      _ => None,
    };
    let genre = match &p.genre {
      Part::Found {
        value, confidence, why, ..
      } if lacks_genre(look) => {
        // A text that may mean something to the user goes only when the user says so.
        let also = also_named(look, value);
        let mut why = why.clone();
        if !also.is_empty() {
          why += &format!(" The list also names {}.", also.join(", "));
        }
        Some(FoundGenre {
          genre: value.clone(),
          sure: sure(confidence) && also.is_empty() && look.genre_tag != GenreTag::Unclear,
          why,
        })
      }
      _ => None,
    };
    let lyrics = match &p.lyrics {
      Part::Found {
        value, confidence, why, ..
      } if *value != Lyrics::Instrumental => Some(FoundLyrics {
        timed: matches!(value, Lyrics::Timed { .. }),
        sure: sure(confidence),
        why: why.clone(),
      }),
      _ => None,
    };
    let song = FoundSong {
      look: look.clone(),
      asked,
      names,
      year,
      album,
      genre,
      lyrics,
    };
    (!song.is_empty()).then_some(song)
  }

  fn is_empty(&self) -> bool {
    let tags = self.names.is_none() && self.year.is_none() && self.album.is_none() && self.genre.is_none();
    tags && self.lyrics.is_none()
  }

  /// The lyrics `p` found for the song, sure or not, and nothing else: what a lookup of one song's lyrics that the
  /// user asked for writes (its toast has Undo). Else why there are none, in one plain sentence.
  pub fn lyrics_of(look: &SongLook, p: &Proposal) -> Result<FoundSong, Reason> {
    let lyrics = Proposal {
      names: Part::NotAsked,
      year: Part::NotAsked,
      album: Part::NotAsked,
      genre: Part::NotAsked,
      ..p.clone()
    };
    match &p.lyrics {
      Part::Found {
        value: Lyrics::Instrumental,
        ..
      } => Err(Reason {
        code: ReasonCode::Wordless,
        text: NO_WORDS.into(),
      }),
      Part::Nothing { reason } => Err(reason.clone()),
      _ => FoundSong::of(look, &lyrics).ok_or_else(|| Reason {
        code: ReasonCode::NotKnown,
        text: NOT_KNOWN.into(),
      }),
    }
  }

  /// Only what may be written without the user looking at it.
  pub fn only_sure(mut self) -> Option<FoundSong> {
    self.names = self.names.filter(|n| n.sure);
    self.year = self
      .year
      .filter(|y| y.sure && matches!(y.was, YearWas::Missing | YearWas::NotReal | YearWas::Upload));
    self.album = self.album.filter(|a| a.sure);
    self.genre = self.genre.filter(|g| g.sure);
    self.lyrics = self.lyrics.filter(|l| l.sure);
    (!self.is_empty()).then_some(self)
  }

  /// What is still to be had now that the song reads as `now`.
  fn left(mut self, now: &SongLook) -> Option<FoundSong> {
    let named = |n: &FoundNames| n.names.title == now.title && n.names.artist == now.artist;
    if self.names.take_if(|n| named(n)).is_some() {
      // Written just now: it is the same song, and the rest of its answers are about it.
      (self.look.title, self.look.artist) = (now.title.clone(), now.artist.clone());
      self.look.offer = None;
    }
    let same = self.look.title == now.title && self.look.artist == now.artist;
    self.names = self.names.filter(|_| same);
    self.year = self
      .year
      .filter(|_| same && now.year == self.look.year && !now.year_held);
    self.album = self.album.filter(|_| same && lacks_album(now));
    self.genre = self
      .genre
      .filter(|_| same && now.genre == self.look.genre && lacks_genre(now));
    self.lyrics = self.lyrics.filter(|_| same && !now.has_lyrics);
    (!self.is_empty()).then_some(self)
  }

  pub fn path(&self) -> &str {
    self.look.rel.as_str()
  }
}

/// How a lookup ended.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Ended {
  /// Why it ended before the last song.
  pub stopped: Option<Stop>,
  /// One line per service that dropped out on the way.
  pub notes: Vec<String>,
  /// Songs looked at, those that had everything, and those it did not get to.
  pub total: usize,
  pub complete: usize,
  pub not_reached: usize,
  /// Files that could not be looked at, by reason.
  pub left: Vec<NamedCount>,
  /// Read again after a restart, from what an earlier lookup kept.
  pub restored: bool,
}

/// The results of one lookup over a library.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
  pub ask: Ask,
  pub songs: Vec<FoundSong>,
  /// Songs somebody else was offered for, whose title and artist are right as they are.
  pub names_right: Vec<String>,
  pub ended: Ended,
}

/// How far a lookup is. `asking` is false while the songs' files are read first.
#[derive(Serialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LookupProgress {
  pub asking: bool,
  pub done: usize,
  pub total: usize,
  pub years: usize,
  pub albums: usize,
  pub genres: usize,
  pub lyrics: usize,
  pub names: usize,
}

/// Looks the songs up, the whole library or `fresh`, the files a download just brought, in order, on this thread.
pub fn look_up(
  core: &Core,
  enricher: &Enricher,
  ask: Ask,
  fresh: Option<&[RelPath]>,
  cancel: &AtomicBool,
  on: &(dyn Fn(LookupProgress) + Sync),
) -> Result<Found, String> {
  let reading = |done, total| {
    on(LookupProgress {
      done,
      total,
      ..LookupProgress::default()
    })
  };
  let mut looked = core
    .look_at_songs(fresh, &reading, &|| cancel.load(Ordering::Relaxed))
    .map_err(crate::state::reason)?;
  if fresh.is_some() {
    for song in &mut looked.songs {
      song.uploaded = upload_date(&song.year).is_some();
    }
  }
  let mut ended = Ended {
    total: looked.songs.len(),
    left: looked.left,
    ..Ended::default()
  };
  let todo: Vec<&SongLook> = looked.songs.iter().filter(|s| needs(s, &ask)).collect();
  ended.complete = looked.songs.len() - todo.len();
  if looked.stopped {
    ended.stopped = Some(cancelled());
    ended.not_reached = todo.len();
    return Ok(Found {
      ask,
      songs: Vec::new(),
      names_right: Vec::new(),
      ended,
    });
  }
  let by_id: HashMap<&str, &SongLook> = todo.iter().map(|l| (l.rel.as_str(), *l)).collect();
  let songs_asked: Vec<SongFacts> = todo.iter().map(|l| facts(l)).collect();
  let (mut songs, mut names_right) = (Vec::new(), Vec::new());
  let mut progress = LookupProgress {
    asking: true,
    total: todo.len(),
    ..LookupProgress::default()
  };
  on(progress);
  let report = enricher.run(&songs_asked, &ask, cancel, &mut |p, at| {
    progress.done = at.done;
    if p.names == Part::AlreadyRight {
      names_right.push(p.id.clone());
    }
    if let Some(song) = by_id.get(p.id.as_str()).and_then(|look| FoundSong::of(look, p)) {
      progress.years += usize::from(song.year.is_some());
      progress.albums += usize::from(song.album.is_some());
      progress.genres += usize::from(song.genre.is_some());
      progress.lyrics += usize::from(song.lyrics.is_some());
      progress.names += usize::from(song.names.is_some());
      songs.push(song);
    }
    on(progress);
  });
  ended.stopped = report.stopped;
  ended.notes = report.notes;
  ended.not_reached = report.not_reached;
  Ok(Found {
    ask,
    songs,
    names_right,
    ended,
  })
}

fn cancelled() -> Stop {
  Stop {
    code: StopCode::Cancelled,
    text: "Stopped.".into(),
  }
}

/// The results of an earlier lookup, from what the cache holds about `songs` as they are now.
pub fn restore(cache: &Cache, ask: Ask, songs: &[SongLook]) -> Found {
  let found = songs
    .iter()
    .filter(|look| needs(look, &ask))
    .filter_map(|look| FoundSong::of(look, &cache.known(&facts(look), &ask)))
    .collect();
  Found {
    ask,
    songs: found,
    names_right: Vec::new(),
    ended: Ended {
      total: songs.len(),
      restored: true,
      ..Ended::default()
    },
  }
}

/// What the user ticked for one song. The values are the host's own.
#[derive(Deserialize, Clone, Debug)]
pub struct Pick {
  pub path: String,
  #[serde(default)]
  pub year: bool,
  #[serde(default)]
  pub album: bool,
  #[serde(default)]
  pub genre: bool,
  #[serde(default)]
  pub lyrics: bool,
  /// The title and the artist, both.
  #[serde(default)]
  pub names: bool,
}

/// The changes the picks stand for, and the songs whose words are gone from the cache.
fn changes(songs: &[FoundSong], picks: &[Pick], cache: Option<&Cache>) -> (Vec<SongChange>, Vec<Skipped>) {
  let by_path: HashMap<&str, &FoundSong> = songs.iter().map(|s| (s.path(), s)).collect();
  let mut out = Vec::new();
  let mut skipped = Vec::new();
  for pick in picks {
    let Some(song) = by_path.get(pick.path.as_str()) else {
      continue;
    };
    let names = song.names.as_ref().filter(|_| pick.names).map(|n| n.names.clone());
    let year = song.year.as_ref().filter(|_| pick.year).map(|y| YearWrite {
      year: y.year,
      replace: matches!(y.was, YearWas::Differs | YearWas::Unclear | YearWas::Upload),
    });
    let album = song.album.as_ref().filter(|_| pick.album).map(|a| a.album.clone());
    let genre = song.genre.as_ref().filter(|_| pick.genre).map(|g| GenreWrite {
      genre: g.genre.clone(),
      replace: song.look.genre_tag == GenreTag::Unclear,
    });
    let mut lyrics = None;
    if song.lyrics.is_some() && pick.lyrics {
      lyrics = cache.and_then(|c| words(c, &song.asked));
      if lyrics.is_none() {
        skipped.push(Skipped {
          path: pick.path.clone(),
          reason: WORDS_GONE.into(),
        });
      }
    }
    if names.is_some() || year.is_some() || album.is_some() || genre.is_some() || lyrics.is_some() {
      out.push(SongChange {
        seen: song.look.clone(),
        names,
        year,
        album,
        genre,
        lyrics,
      });
    }
  }
  (out, skipped)
}

/// The words the lookup found for the song, from the cache.
fn words(cache: &Cache, song: &SongFacts) -> Option<NewLyrics> {
  let ask = Ask {
    lyrics: true,
    ..Ask::default()
  };
  match cache.known(song, &ask).lyrics {
    Part::Found { value, .. } => match value {
      Lyrics::Timed { lrc } => Some(NewLyrics::Timed(lrc)),
      Lyrics::Plain { text } => Some(NewLyrics::Plain(text)),
      Lyrics::Instrumental => None,
    },
    _ => None,
  }
}

/// How the writes of [`apply`] report back and are stopped.
pub struct Writing<'a> {
  pub progress: &'a (dyn Fn(usize, usize) + Sync),
  pub stop: &'a (dyn Fn() -> bool + Sync),
}

/// Writes what was picked, as one change, and takes out of `songs` what is done or no longer fits. What is left of a
/// song that got a title or an album is kept in the cache under the song as it is now, so a restart finds it again. Not
/// after names that were not sure: the rest was judged without them then, so a later lookup asks about it anew.
pub fn apply(
  core: &Core,
  songs: &mut Vec<FoundSong>,
  picks: &[Pick],
  cache: Option<&Cache>,
  opts: &EnrichOptions,
  writing: &Writing,
) -> Result<EnrichReport, String> {
  let (todo, skipped) = changes(songs, picks, cache);
  if todo.is_empty() && skipped.is_empty() {
    return Err("Nothing is chosen to write".into());
  }
  let mut report = core
    .enrich(&todo, opts, writing.progress, writing.stop)
    .map_err(crate::state::reason)?;
  report.report.skipped.extend(skipped);
  let touched: Vec<RelPath> = todo.iter().map(|c| c.seen.rel.clone()).collect();
  if let Ok(now) = core.look_at_songs(Some(&touched), &|_, _| {}, &|| false) {
    let now: HashMap<&str, &SongLook> = now.songs.iter().map(|l| (l.rel.as_str(), l)).collect();
    let keep = std::mem::take(songs)
      .into_iter()
      .filter_map(|s| match now.get(s.path()) {
        Some(look) => {
          let was = facts(&s.look);
          let left = s.left(look);
          if let (Some(cache), Some(_)) = (cache, &left) {
            cache.carry_over(&was, &facts(look));
          }
          left
        }
        None if touched.iter().any(|r| r.as_str() == s.path()) => None, // gone, or not readable any more
        None => Some(s),
      });
    *songs = keep.collect();
  }
  Ok(report)
}

/// The results as the page gets them.
#[derive(Serialize, Clone, Debug)]
pub struct FoundView {
  pub songs: Vec<SongView>,
  #[serde(flatten)]
  pub ended: Ended,
  /// What was asked for.
  pub years: bool,
  pub albums: bool,
  pub genres: bool,
  pub lyrics: bool,
  pub names: bool,
  pub recheck: bool,
}

#[derive(Serialize, Clone, Debug)]
pub struct SongView {
  pub path: String,
  /// What the song has now.
  pub title: String,
  pub artist: String,
  pub names: Option<NamesView>,
  pub year: Option<YearView>,
  pub album: Option<AlbumView>,
  pub genre: Option<GenreView>,
  pub lyrics: Option<LyricsView>,
}

/// What it should have instead; one of the two can be as it is.
#[derive(Serialize, Clone, Debug)]
pub struct NamesView {
  pub title: String,
  pub artist: String,
  pub sure: bool,
  pub why: String,
}

#[derive(Serialize, Clone, Debug)]
pub struct YearView {
  pub year: i32,
  pub was: YearWas,
  /// The year tag's own text.
  pub had: String,
  pub sure: bool,
  pub why: String,
}

#[derive(Serialize, Clone, Debug)]
pub struct AlbumView {
  pub album: String,
  pub sure: bool,
  pub why: String,
}

#[derive(Serialize, Clone, Debug)]
pub struct GenreView {
  pub genre: String,
  /// What the song has now: nothing, a stand-in, a list of keywords or a text that is no genre.
  pub was: GenreTag,
  /// The genre tag's own text.
  pub had: String,
  pub sure: bool,
  pub why: String,
}

#[derive(Serialize, Clone, Debug)]
pub struct LyricsView {
  pub timed: bool,
  pub sure: bool,
  pub why: String,
}

impl Found {
  pub fn view(&self) -> FoundView {
    FoundView {
      songs: self.songs.iter().map(FoundSong::view).collect(),
      ended: self.ended.clone(),
      years: self.ask.years,
      albums: self.ask.albums,
      genres: self.ask.genres,
      lyrics: self.ask.lyrics,
      names: self.ask.names,
      recheck: self.ask.recheck_years,
    }
  }
}

impl FoundSong {
  pub fn view(&self) -> SongView {
    SongView {
      path: self.look.rel.to_string(),
      title: self.look.title.clone(),
      artist: self.look.artist.clone(),
      names: self.names.as_ref().map(|n| NamesView {
        title: n.names.title.clone(),
        artist: n.names.artist.clone(),
        sure: n.sure,
        why: n.why.clone(),
      }),
      year: self.year.as_ref().map(|y| YearView {
        year: y.year,
        was: y.was,
        had: self.look.year.clone(),
        sure: y.sure,
        why: y.why.clone(),
      }),
      album: self.album.as_ref().map(|a| AlbumView {
        album: a.album.clone(),
        sure: a.sure,
        why: a.why.clone(),
      }),
      genre: self.genre.as_ref().map(|g| GenreView {
        genre: g.genre.clone(),
        was: self.look.genre_tag,
        had: self.look.genre.clone(),
        sure: g.sure,
        why: g.why.clone(),
      }),
      lyrics: self.lyrics.as_ref().map(|l| LyricsView {
        timed: l.timed,
        sure: l.sure,
        why: l.why.clone(),
      }),
    }
  }
}

/// How many songs lack exactly these things, and what a lookup of them would not have to ask for again. How many
/// requests a choice takes is counted from it ([`Kept`]).
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Lacking {
  pub year: bool,
  pub album: bool,
  pub genre: bool,
  pub lyrics: bool,
  /// The title looks like another artist's song: a lookup can say who is right.
  pub names: bool,
  pub kept_year: bool,
  pub kept_genre: bool,
  pub kept_lyrics: bool,
  pub kept_search: bool,
  /// `names`, and that answer is kept: the other `kept` are then about the song with its right title and artist.
  pub kept_names: bool,
  /// Songs with the same number share the question for their album; `None`: no such question is left.
  pub place: Option<usize>,
  pub songs: usize,
}

/// The songs by what they lack. Without a `cache` nothing is kept.
pub fn lacking(songs: &[SongLook], cache: Option<&Cache>) -> Vec<Lacking> {
  let mut counts: HashMap<Lacking, usize> = HashMap::new();
  let mut places: HashMap<String, usize> = HashMap::new();
  let nothing = Cache::in_memory().ok();
  for s in songs {
    let kept = cache.or(nothing.as_ref()).map(|c| c.kept(&facts(s)));
    let is = |what: fn(&Kept) -> bool| kept.as_ref().is_some_and(what);
    let (kept_year, kept_genre) = (is(|k| k.year), is(|k| k.genre));
    let album = kept.as_ref().map(|k| k.album.clone()).unwrap_or_default();
    let next = places.len();
    // A lookup found its title and artist right: it is not counted among those that may be wrong again.
    let names = lacks_names(s) && !is(|k| k.names_right);
    let key = Lacking {
      year: lacks_year(s),
      album: lacks_album(s),
      genre: lacks_genre(s),
      lyrics: !s.has_lyrics,
      names,
      kept_year,
      kept_genre,
      kept_lyrics: is(|k| k.lyrics),
      kept_search: is(|k| k.search),
      kept_names: names && is(|k| k.names),
      place: (!kept_year || !kept_genre).then(|| *places.entry(album).or_insert(next)),
      songs: 0,
    };
    *counts.entry(key).or_default() += 1;
  }
  let mut out: Vec<Lacking> = counts
    .into_iter()
    .map(|(key, songs)| Lacking { songs, ..key })
    .collect();
  out.sort();
  out
}
