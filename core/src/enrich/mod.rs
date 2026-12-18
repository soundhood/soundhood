//! Looking up what a song's file is missing: the first release year, the album, the genre and the lyrics; and for a
//! song whose title came from a video, who it is by ([`Offer`]).
//! Zone: enrich. Contract: core/CONTRACT.md. Only in builds with the feature `online`.
//!
//! This module only proposes. It never reads or writes a user file, the index or the library: the
//! caller gives the facts of a song ([`SongFacts`]) and gets a [`Proposal`]; applying one goes through
//! `ingest` like any other change. A part without a certain answer says why ([`Reason`]): a wrong
//! year or wrong lyrics are worse than none.
//!
//! Years, albums and genres come from MusicBrainz, lyrics from LRCLIB; neither needs an account. Only a
//! title, an artist, an album and a duration leave the device (and public ids MusicBrainz itself answered
//! with), and only with an [`Allowed`], which exists only while the user's switches are on.

mod cache;
mod genre;
mod lrclib;
mod musicbrainz;
mod net;
mod run;
#[cfg(test)]
mod tests;

pub use cache::{Cache, CACHE_FILE, FOUND_DAYS, NOT_FOUND_DAYS};
pub use musicbrainz::{year_of, LENGTH_TOLERANCE_MS, VERSION_TOLERANCE_MS};
pub use net::{Clock, NetError, Reply, Request, Service, Transport};
pub use run::{Enricher, Kept, Progress, RunReport};

pub use crate::titles::{Names, Offer};

use crate::error::{Error, Result};
use crate::text;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// The user's settings for online lookups, as the host read them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Switches {
  /// The one switch above the services. Off on first run.
  pub online_lookups: bool,
  pub musicbrainz: bool,
  pub lrclib: bool,
}

/// Permission to use the network, made only from [`Switches`] that are on. Every entry that could
/// reach the network takes one, so a call without the user's setting does not compile:
///
/// ```compile_fail
/// let allowed = soundhood_core::enrich::Allowed { on: Default::default() };
/// ```
///
/// It is looked at again before every request: with the [`OffSwitch`] kept from
/// [`Allowed::off_switch`], switching off in Settings also ends a run that is under way.
#[derive(Debug)]
pub struct Allowed {
  on: Arc<OnFlags>,
}

/// Shared between a run and the host's settings. A flag only ever goes from on to off.
#[derive(Debug)]
struct OnFlags {
  musicbrainz: AtomicBool,
  lrclib: AtomicBool,
}

impl Allowed {
  /// `Error::Refused` while the main switch or both services are off.
  pub fn from_switches(s: &Switches) -> Result<Allowed> {
    if !s.online_lookups {
      return Err(Error::Refused("Online lookups are off in Settings.".into()));
    }
    if !s.musicbrainz && !s.lrclib {
      return Err(Error::Refused("Every online lookup service is off in Settings.".into()));
    }
    let on = OnFlags {
      musicbrainz: AtomicBool::new(s.musicbrainz),
      lrclib: AtomicBool::new(s.lrclib),
    };
    Ok(Allowed { on: Arc::new(on) })
  }

  /// The other end of this permission, for the host to keep while a run is under way.
  pub fn off_switch(&self) -> OffSwitch {
    OffSwitch { on: self.on.clone() }
  }

  pub(crate) fn service(&self, s: Service) -> bool {
    match s {
      Service::Musicbrainz => self.on.musicbrainz.load(Ordering::SeqCst),
      Service::Lrclib => self.on.lrclib.load(Ordering::SeqCst),
    }
  }

  pub(crate) fn any(&self) -> bool {
    self.service(Service::Musicbrainz) || self.service(Service::Lrclib)
  }
}

/// Takes a permission back while it is in use. It cannot give one: what the user switches on again
/// needs a new [`Allowed`].
#[derive(Clone, Debug)]
pub struct OffSwitch {
  on: Arc<OnFlags>,
}

impl OffSwitch {
  /// Takes over the user's new settings: what is off in them gets no further request.
  pub fn apply(&self, s: &Switches) {
    if !s.online_lookups || !s.musicbrainz {
      self.on.musicbrainz.store(false, Ordering::SeqCst);
    }
    if !s.online_lookups || !s.lrclib {
      self.on.lrclib.store(false, Ordering::SeqCst);
    }
  }
}

/// What is known about one song. Only `title`, `artist`, `album` and `duration_ms` are ever sent.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SongFacts {
  /// The caller's own name for the song; comes back in the proposal.
  pub id: String,
  pub title: String,
  pub artist: String,
  /// Empty: no album.
  pub album: String,
  /// 0: not known. Without a duration nothing is proposed.
  pub duration_ms: u64,
  pub year: Option<i32>,
  /// The song has a year (an album) in a form the caller leaves alone: never looked up, not even rechecked.
  #[serde(default)]
  pub keep_year: bool,
  #[serde(default)]
  pub keep_album: bool,
  /// The song has a genre, or one the caller leaves alone.
  #[serde(default)]
  pub has_genre: bool,
  pub has_lyrics: bool,
  /// Read here for hints like "(Live)" that the title lacks.
  pub file_name: String,
  /// The song came from a link, so its length is a video's: often a little more than the recording's.
  #[serde(default)]
  pub from_link: bool,
  /// Another artist, and the title to go with it, that the song may have. MusicBrainz is asked who is right.
  #[serde(default)]
  pub offer: Option<Offer>,
}

impl SongFacts {
  /// The same song with this title and artist in its tags.
  pub fn named(&self, names: &Names) -> SongFacts {
    SongFacts {
      title: names.title.clone(),
      artist: names.artist.clone(),
      offer: None,
      ..self.clone()
    }
  }
}

/// What to look up. What a song already has is never looked up, except its year with `recheck_years`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ask {
  pub years: bool,
  pub albums: bool,
  pub lyrics: bool,
  #[serde(default)]
  pub genres: bool,
  /// The title and artist of songs that may be by somebody else ([`SongFacts::offer`]).
  #[serde(default)]
  pub names: bool,
  /// Also look up the year of songs that have one; another year is proposed marked `differs`.
  pub recheck_years: bool,
}

impl Ask {
  /// Everything that is missing, and the names that may be wrong.
  pub fn missing() -> Ask {
    Ask {
      names: true,
      years: true,
      albums: true,
      lyrics: true,
      genres: true,
      recheck_years: false,
    }
  }

  pub(crate) fn needs(&self, s: &SongFacts) -> Needs {
    Needs {
      year: self.years && !s.keep_year && (s.year.is_none() || self.recheck_years),
      album: self.albums && !s.keep_album && s.album.trim().is_empty(),
      lyrics: self.lyrics && !s.has_lyrics,
      genre: self.genres && !s.has_genre,
      names: self.names && s.offer.is_some(),
    }
  }
}

#[derive(Clone, Copy)]
pub(crate) struct Needs {
  pub year: bool,
  pub album: bool,
  pub lyrics: bool,
  pub genre: bool,
  pub names: bool,
}

impl Needs {
  pub fn service(&self, s: Service) -> bool {
    match s {
      Service::Musicbrainz => self.year || self.album || self.genre || self.names,
      Service::Lrclib => self.lyrics,
    }
  }

  pub fn any(&self) -> bool {
    self.year || self.album || self.lyrics || self.genre || self.names
  }
}

/// What was found for one song. Nothing has been changed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Proposal {
  /// `SongFacts::id`.
  pub id: String,
  /// The title and artist the song should have. `AlreadyRight`: those it has are right, whatever the title looks like.
  /// When they are `High`, the other parts are about the song with this title and artist.
  pub names: Part<Names>,
  pub year: Part<YearFound>,
  pub album: Part<String>,
  pub lyrics: Part<Lyrics>,
  /// One of `genres::BROAD_GENRES`.
  pub genre: Part<String>,
  /// MusicBrainz' ids of the recording the year rests on, for later use.
  pub musicbrainz: Option<MbIds>,
}

impl Proposal {
  /// Whether there is anything to apply.
  pub fn has_changes(&self) -> bool {
    let lyrics = matches!(&self.lyrics, Part::Found { value, .. } if *value != Lyrics::Instrumental);
    matches!(self.names, Part::Found { .. })
      || matches!(self.year, Part::Found { .. })
      || matches!(self.album, Part::Found { .. })
      || matches!(self.genre, Part::Found { .. })
      || lyrics
  }
}

/// One part of a proposal.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Part<T> {
  /// Not asked for, or the song has it.
  NotAsked,
  /// Looked up, and what the song has is right.
  AlreadyRight,
  Found {
    value: T,
    source: Service,
    confidence: Confidence,
    /// One plain sentence: what the answer rests on.
    why: String,
  },
  /// No answer the app is sure of.
  Nothing { reason: Reason },
}

impl<T> Part<T> {
  /// The answer when everything agrees.
  pub fn sure(&self) -> Option<&T> {
    match self {
      Part::Found {
        value,
        confidence: Confidence::High,
        ..
      } => Some(value),
      _ => None,
    }
  }
}

/// Both are safe to propose. `High`: everything agrees exactly. `Medium`: it agrees, with a detail
/// the user may want to see (a length 2 to 5 seconds off, an artist taken from a video title, a guest
/// only the answer names, a live recording known by its album alone).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Confidence {
  High,
  Medium,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct YearFound {
  pub year: i32,
  /// The song has another year already (`had`): never applied without the user seeing both.
  pub differs: bool,
  pub had: Option<i32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Lyrics {
  /// LRC text exactly as received.
  Timed {
    lrc: String,
  },
  Plain {
    text: String,
  },
  /// The song has no words. Nothing to write, and not "missing".
  Instrumental,
}

/// Public MusicBrainz ids; a missing one is empty.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MbIds {
  pub recording: String,
  pub artists: Vec<String>,
  pub release: String,
  pub release_group: String,
}

/// Why a part has no answer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reason {
  pub code: ReasonCode,
  /// One plain sentence for the user.
  pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReasonCode {
  NoTitle,
  NoArtist,
  NoDuration,
  /// The service does not know the song.
  NotKnown,
  /// It knows the title, but not by this artist in this length.
  NoMatch,
  /// Several answers fit equally well.
  Ambiguous,
  OnlyCompilations,
  NoDate,
  /// It knows the song, but nobody said what genre it is, or only its artist's many.
  NoGenre,
  /// The answers contradict each other.
  Unsure,
  SingleOnly,
  /// The title itself says the song has no words.
  Wordless,
  /// The user switched this service off.
  ServiceOff,
  ServiceBusy,
  BadAnswer,
}

impl ReasonCode {
  /// True when asking again soon may help; such an answer is never kept.
  pub fn is_temporary(self) -> bool {
    matches!(
      self,
      ReasonCode::ServiceOff | ReasonCode::ServiceBusy | ReasonCode::BadAnswer
    )
  }
}

impl Reason {
  pub(crate) fn new(code: ReasonCode, text: impl Into<String>) -> Reason {
    Reason {
      code,
      text: text.into(),
    }
  }

  pub(crate) fn about(code: ReasonCode, service: Service) -> Reason {
    let name = service.name();
    let text = match code {
      ReasonCode::ServiceOff => format!("{name} is off in Settings."),
      ReasonCode::BadAnswer => format!("{name} sent an answer that makes no sense."),
      _ => format!("{name} did not answer. Try again later."),
    };
    Reason::new(code, text)
  }
}

/// Why a run ended before the last song.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stop {
  pub code: StopCode,
  /// One plain sentence for the user.
  pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StopCode {
  Cancelled,
  /// The user switched online lookups off while the run was under way.
  SwitchedOff,
  Offline,
  /// A web page came instead of data: usually a Wi-Fi sign-in page.
  SignInPage,
  NotSecure,
  /// Every service that was still needed is out.
  ServicesOut,
}

impl Stop {
  pub(crate) fn new(code: StopCode) -> Stop {
    let text = match code {
      StopCode::Cancelled => "Stopped. What was found so far is kept.",
      StopCode::SwitchedOff => "Online lookups were switched off. What was found so far is kept.",
      StopCode::Offline => "No internet connection.",
      StopCode::SignInPage => {
        "The network answered with a web page instead of data, often a Wi-Fi sign-in page. Sign in and start again."
      }
      StopCode::NotSecure => "No secure connection. A Wi-Fi sign-in page, a filter or a wrong clock can be the cause.",
      StopCode::ServicesOut => "The lookup services are not available right now.",
    };
    Stop {
      code,
      text: text.into(),
    }
  }

  pub(crate) fn about(code: StopCode, service: Service) -> Stop {
    match code {
      StopCode::Offline => Stop {
        code,
        text: format!("No internet connection: {} cannot be reached.", service.name()),
      },
      code => Stop::new(code),
    }
  }
}
