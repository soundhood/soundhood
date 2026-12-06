//! The Lyrics button of a song without lyrics (Playing): what an earlier lookup said about them, and a lookup of that
//! one song's lyrics that the user asked for. It needs Online lookups and LRCLIB on, and works whether "Enrich new
//! downloads" is on or not. It asks LRCLIB again even when an earlier lookup found none (that answer is believed for
//! 30 days), and keeps what fits, sure or not, for `enrich_apply` with `one` to write as one change with Undo: the
//! user asked for this song, and sees the result at once. Nothing is written here, nothing is asked for the test
//! library, and nothing while a lookup over the library runs.

use super::found::{facts, FoundSong, SongView, NO_WORDS};
use super::{is_test_library, key_of, lock, open_cache, switches, Enriching, Flag, MADE_UP, RUNNING};
use crate::state::{reason, with_core};
use serde::{Deserialize, Serialize};
use soundhood_core::api::Core;
use soundhood_core::enrich::{Ask, Cache, Enricher, Lyrics, Part, Reason, ReasonCode, Stop};
use soundhood_core::ingest::SongLook;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use tauri::{AppHandle, Manager};

/// LRCLIB is switched off, Online lookups on.
pub const LRCLIB_OFF: &str = "LRCLIB is off in Settings.";
/// A second press while the first lookup runs.
pub const LOOKING: &str = "the lyrics of a song are being looked up already";
/// The file is not a song the app can read.
const UNREADABLE: &str = "The song could not be read.";

#[derive(Debug, Clone, Deserialize)]
pub struct SongArgs {
  #[serde(alias = "libraryDir")]
  library_dir: String,
  /// The song, as the page plays it.
  path: String,
}

/// What is known about a song's lyrics without asking anyone.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct LyricsKnown {
  /// The song has lyrics after all (a file came meanwhile).
  pub has: bool,
  /// An earlier lookup found none, and why.
  pub none: Option<Reason>,
}

/// What a song's lyrics are, as far as the files and the cache know: no request, no permission.
#[tauri::command]
pub async fn enrich_lyrics_known(app: AppHandle, args: SongArgs) -> Result<LyricsKnown, String> {
  with_core(&app, args.library_dir.clone(), move |app, core| {
    let look = song(core, &args.path)?;
    let cache = open_cache(app, core).ok();
    Ok(known(&look, cache.as_ref()))
  })
  .await
}

/// The song at `path` (in the library), as the lookups see it.
fn song(core: &Core, path: &str) -> Result<SongLook, String> {
  let rel = core.rel(Path::new(path)).map_err(reason)?;
  let looked = core
    .look_at_songs(Some(std::slice::from_ref(&rel)), &|_, _| {}, &|| false)
    .map_err(reason)?;
  looked.songs.into_iter().next().ok_or_else(|| UNREADABLE.to_string())
}

/// What the files and the cache say about the lyrics of `look`.
pub fn known(look: &SongLook, cache: Option<&Cache>) -> LyricsKnown {
  if look.has_lyrics {
    return LyricsKnown { has: true, none: None };
  }
  let ask = Ask {
    lyrics: true,
    ..Ask::default()
  };
  let none = cache.and_then(|c| match c.known(&facts(look), &ask).lyrics {
    Part::Nothing { reason } => Some(reason),
    Part::Found {
      value: Lyrics::Instrumental,
      ..
    } => Some(no_words()),
    _ => None,
  });
  LyricsKnown { has: false, none }
}

fn no_words() -> Reason {
  Reason {
    code: ReasonCode::Wordless,
    text: NO_WORDS.into(),
  }
}

/// What the lookup of one song's lyrics came to, as the page gets it. One of the four.
#[derive(Serialize, Clone, Debug, Default)]
pub struct LyricsFound {
  /// Found: `enrich_apply` with `one` writes them.
  pub song: Option<SongView>,
  /// None, and why.
  pub none: Option<Reason>,
  /// It ended before an answer: offline, for instance.
  pub stopped: Option<Stop>,
  /// The song has lyrics after all: nothing was asked.
  pub has: bool,
}

/// The same for the host's own use.
#[derive(Debug)]
pub enum Outcome {
  Found(Box<FoundSong>),
  None(Reason),
  Stopped(Stop),
  Has,
}

impl Outcome {
  fn view(&self) -> LyricsFound {
    let mut v = LyricsFound::default();
    match self {
      Outcome::Found(s) => v.song = Some(s.view()),
      Outcome::None(r) => v.none = Some(r.clone()),
      Outcome::Stopped(s) => v.stopped = Some(s.clone()),
      Outcome::Has => v.has = true,
    }
    v
  }
}

/// Looks up the lyrics of the song at `path` and keeps what fits for `enrich_apply` with `one`. Refused for the test
/// library, while a lookup over the library runs, while another of these runs, and while Online lookups or LRCLIB
/// are off.
#[tauri::command]
pub async fn enrich_lyrics(app: AppHandle, args: SongArgs) -> Result<LyricsFound, String> {
  with_core(&app, args.library_dir.clone(), move |app, core| {
    look_up_one(app, core, &args)
  })
  .await
}

fn look_up_one(app: &AppHandle, core: &Core, args: &SongArgs) -> Result<LyricsFound, String> {
  if is_test_library(core) {
    return Err(MADE_UP.into());
  }
  let state = app.state::<Enriching>();
  if lock(&state.lookup).running.is_some() {
    return Err(RUNNING.into());
  }
  let _turn = Flag::take(&state.one_busy, LOOKING)?;
  let now = switches::now(app);
  if now.on && !now.lrclib {
    return Err(LRCLIB_OFF.into());
  }
  // "Online lookups are off in Settings." while the main switch is.
  let (allowed, _held) = state.permits.begin(|| switches::now(app))?;
  let look = song(core, &args.path)?;
  let cache = open_cache(app, core)?;
  if !look.has_lyrics {
    cache.forget_lyrics(&facts(&look));
  }
  let enricher = Enricher::live(allowed, &switches::app_version(app), cache).map_err(reason)?;
  let outcome = look_up_lyrics(&look, &enricher, &AtomicBool::new(false));
  let key = key_of(&args.library_dir);
  let mut kept = lock(&state.one);
  match &outcome {
    Outcome::Found(s) => {
      kept.insert(key, vec![(**s).clone()]);
    }
    _ => {
      kept.remove(&key);
    }
  }
  Ok(outcome.view())
}

/// Asks for the lyrics of `look` alone. Switching Online lookups or LRCLIB off ends it (the permission's off switch),
/// and so does `cancel`.
pub fn look_up_lyrics(look: &SongLook, enricher: &Enricher, cancel: &AtomicBool) -> Outcome {
  if look.has_lyrics {
    return Outcome::Has;
  }
  let ask = Ask {
    lyrics: true,
    ..Ask::default()
  };
  match enricher.one(&facts(look), &ask, cancel) {
    Err(stop) => Outcome::Stopped(stop),
    // Its service is off.
    Ok(None) => Outcome::None(Reason {
      code: ReasonCode::ServiceOff,
      text: LRCLIB_OFF.into(),
    }),
    Ok(Some(p)) => match FoundSong::lyrics_of(look, &p) {
      Ok(song) => Outcome::Found(Box::new(song)),
      Err(reason) => Outcome::None(reason),
    },
  }
}
