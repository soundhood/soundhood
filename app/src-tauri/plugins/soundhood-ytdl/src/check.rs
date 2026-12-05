//! "Check Proton Drive" (phone): lists Proton Drive once, looks through the phone's library, finds a few folders
//! again by their path, and compares the songs that should be the same. It writes nothing but rclone's list and
//! log in the app's private cache, which are removed again. What rclone is asked is look.rs; how a list and a
//! library differ is the core's.

use crate::look::{Look, Words};
use serde::{Deserialize, Serialize};
use soundhood_core::sync::compare::{compare, Compared, Group};
use soundhood_core::sync::hash::{self, Hashed};
use soundhood_core::sync::trouble::{last_lines, trouble, Trouble};
use soundhood_core::sync::{listing, phone};
use soundhood_core::RelPath;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

/// How far a check is, for the page.
pub(crate) const PROGRESS_EVENT: &str = "proton:check";
/// Folders looked for by their path.
const FOLDERS: usize = 3;
/// How much of rclone's log is read (its end) and how many of its lines are kept.
const LOG_BYTES: u64 = 64 * 1024;
const LOG_LINES: usize = 5;
/// The page asks for a second check only after it was loaded again, and it has told the first one to stop.
const STILL_ENDING: &str = "The check before is still ending. Try again in a moment.";

/// Runs rclone for a check, or stands in for it in a test.
pub(crate) trait Engine {
  /// Runs it to its end. `Err`: it could not be asked at all.
  fn look(&self, words: &Words) -> crate::Result<Ran>;
}

/// How one run of rclone ended (Kotlin's answer to `protonLook`).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Ran {
  pub end: End,
  #[serde(default)]
  pub exit_code: i32,
  #[serde(default)]
  pub millis: u64,
  /// Where rclone's list and its log are.
  #[serde(default)]
  pub list: PathBuf,
  #[serde(default)]
  pub log: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum End {
  Exited,
  /// Cancel.
  Stopped,
  /// No byte came or went for 10 minutes.
  Silent,
  /// Another rclone runs: a login.
  Taken,
  /// This build has no rclone.
  Engine,
  /// No login is saved.
  Login,
  /// Proton could not be reached, so rclone was not started: a start that fails can empty the saved login.
  Offline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Stage {
  List,
  Phone,
  Folders,
  Songs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub(crate) struct Progress {
  pub stage: Stage,
  pub done: usize,
  pub total: usize,
}

/// Folders found again by their path (rclone's known fault #9622).
#[derive(Debug, Clone, Default, Serialize)]
pub struct Folders {
  pub tested: usize,
  pub found: usize,
  pub missing: Group,
}

/// What a check found: numbers, and a few file names per group.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
  /// Files in the list, whatever they are.
  pub listed: usize,
  /// rclone stopped with an error before the list was whole.
  pub partial: bool,
  /// Lines of the list that could not be read.
  pub bad_lines: usize,
  /// Files whose names this app cannot use. They are in no other number.
  pub unusable: Group,
  /// Files and folders of the phone that could not be looked at.
  pub phone_unread: usize,
  #[serde(flatten)]
  pub compared: Compared,
  pub folders: Folders,
  pub hashed: Hashed,
  pub list_ms: u64,
  pub hash_ms: u64,
}

/// What the page is told. `state` is "" when nothing went wrong, else the key of what did; a report can come
/// with one (a list that is not whole).
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckOutcome {
  pub state: String,
  pub report: Option<Report>,
  /// For a music folder that is not there: how long finding that out took.
  pub list_ms: u64,
  /// For the app's log, already scrubbed.
  pub log: Vec<String>,
}

fn key(t: Trouble) -> &'static str {
  match t {
    Trouble::Login => "login",
    Trouble::Check => "check",
    Trouble::Busy => "busy",
    Trouble::Offline => "offline",
    Trouble::NotFound => "notfound",
    Trouble::Changed => "changed",
  }
}

/// The state for a run that did not exit by itself.
fn ended(end: End) -> Option<&'static str> {
  match end {
    End::Exited => None,
    End::Stopped => Some("cancelled"),
    End::Silent => Some("silent"),
    End::Taken => Some("taken"),
    End::Engine => Some("engine"),
    End::Login => Some("login"),
    End::Offline => Some("offline"),
  }
}

/// The end of rclone's log, which can be long.
fn read_log(path: &Path) -> String {
  let mut bytes = Vec::new();
  if let Ok(mut file) = std::fs::File::open(path) {
    let size = file.metadata().map(|m| m.len()).unwrap_or(0);
    let _ = file.seek(SeekFrom::Start(size.saturating_sub(LOG_BYTES)));
    let _ = file.read_to_end(&mut bytes);
  }
  String::from_utf8_lossy(&bytes).into_owned()
}

/// rclone's list and log, read and then removed: they hold the names of the user's files.
struct Looked {
  ran: Ran,
  listing: listing::Listing,
  log: String,
}

fn look(engine: &dyn Engine, what: &Look) -> crate::Result<Looked> {
  let ran = engine.look(&what.words())?;
  let list = std::fs::File::open(&ran.list).map(|f| listing::read(BufReader::new(f)));
  let log = read_log(&ran.log);
  for file in [&ran.list, &ran.log] {
    if !file.as_os_str().is_empty() {
      let _ = std::fs::remove_file(file);
    }
  }
  Ok(Looked {
    ran,
    listing: list.unwrap_or_default(),
    log,
  })
}

/// Looks for up to [`FOLDERS`] of `folders` by their path. A run that ends for another reason ends the test, and
/// its state is returned with what was found until then.
fn find_folders(
  engine: &dyn Engine,
  folders: &[RelPath],
  progress: &dyn Fn(Progress),
  stop: &dyn Fn() -> bool,
) -> (Folders, &'static str) {
  let mut out = Folders::default();
  let folders = &folders[..folders.len().min(FOLDERS)];
  for (done, rel) in folders.iter().enumerate() {
    if stop() {
      return (out, "cancelled");
    }
    progress(Progress {
      stage: Stage::Folders,
      done,
      total: folders.len(),
    });
    let Ok(looked) = look(engine, &Look::Folder(rel.clone())) else {
      return (out, "engine");
    };
    if let Some(state) = ended(looked.ran.end) {
      return (out, state);
    }
    let why = trouble(looked.ran.exit_code, &looked.log);
    if looked.ran.exit_code != 0 && why != Trouble::NotFound {
      return (out, key(why));
    }
    out.tested += 1;
    // Its songs are in the long list, so a folder that comes back empty was not found either.
    if looked.ran.exit_code == 0 && !looked.listing.files.is_empty() {
      out.found += 1;
    } else {
      out.missing.add(rel);
    }
  }
  (out, "")
}

/// The check of the library at `root`. `hide`: words that must not reach the log (the account). A stop ends it
/// within a moment; once the list is read, what was found until then is kept.
pub(crate) fn run(
  engine: &dyn Engine,
  root: &Path,
  hide: &[String],
  progress: &dyn Fn(Progress),
  stop: &dyn Fn() -> bool,
) -> CheckOutcome {
  let at = |stage| {
    progress(Progress {
      stage,
      done: 0,
      total: 0,
    })
  };
  let only = |state: &str| CheckOutcome {
    state: state.into(),
    ..CheckOutcome::default()
  };
  at(Stage::List);
  if stop() {
    return only("cancelled");
  }
  let looked = match look(engine, &Look::Whole) {
    Ok(looked) => looked,
    Err(e) => {
      return CheckOutcome {
        log: last_lines(&e.to_string(), LOG_LINES, hide),
        ..only("engine")
      }
    }
  };
  let Looked { ran, listing, log } = looked;
  let mut said = vec![format!(
    "list: {:?}, exit {}, {} s, {} files, {} lines not readable",
    ran.end,
    ran.exit_code,
    ran.millis / 1000,
    listing.files.len(),
    listing.bad
  )];
  let mut state = ended(ran.end).unwrap_or_default();
  let partial = !listing.whole || ran.exit_code != 0;
  if state.is_empty() && partial {
    // "Not found" after a list of files is about one folder in it, not about the music folder.
    state = match trouble(ran.exit_code, &log) {
      Trouble::NotFound if !listing.files.is_empty() => key(Trouble::Changed),
      why => key(why),
    };
    said.extend(last_lines(&log, LOG_LINES, hide));
  }
  if ran.end == End::Offline {
    said.push("Proton could not be reached, so rclone was not started".into());
  }
  // Stopped, or nothing came: there is nothing to compare. A whole list that is empty is an answer.
  if ran.end != End::Exited || (partial && listing.files.is_empty()) {
    return CheckOutcome {
      state: state.into(),
      report: None,
      list_ms: ran.millis,
      log: said,
    };
  }

  at(Stage::Phone);
  let here = match phone::look(root) {
    Ok(here) => here,
    Err(e) => {
      said.push(format!(
        "phone: {}",
        soundhood_core::sync::trouble::scrub(&e.reason(), hide)
      ));
      return CheckOutcome {
        list_ms: ran.millis,
        log: said,
        ..only("phone")
      };
    }
  };
  let compared = compare(&listing.files, &here.files);

  // Before the songs are read: then a stop during that long part takes nothing away from the rest. Not after a
  // list that failed: each look signs in again, which is no use after a refusal, rude after "too many requests",
  // and can empty the saved login.
  let mut folders = Folders::default();
  if state.is_empty() {
    let (found, why) = find_folders(engine, &compared.folders, progress, stop);
    folders = found;
    if why != "cancelled" {
      state = why;
    }
  }
  said.push(format!(
    "folders by path: {} of {} found",
    folders.found, folders.tested
  ));

  let begun = Instant::now();
  let tell = |done, total| {
    progress(Progress {
      stage: Stage::Songs,
      done,
      total,
    })
  };
  let hashed = hash::compare(root, &compared.pairs, &tell, stop);
  said.push(format!(
    "songs: {} of {} compared, {} the same",
    hashed.done(),
    hashed.total,
    hashed.same
  ));
  CheckOutcome {
    state: state.into(),
    report: Some(Report {
      listed: listing.files.len() + listing.unusable.count,
      partial,
      bad_lines: listing.bad,
      unusable: listing.unusable,
      phone_unread: here.unread,
      compared,
      folders,
      hashed,
      list_ms: ran.millis,
      hash_ms: begun.elapsed().as_millis() as u64,
    }),
    list_ms: ran.millis,
    log: said,
  }
}

/// Tauri-managed: which run goes, and which one was asked to stop (so that a stop reaches Kotlin even before
/// rclone has started). A stop names its run and is never cleared: it cannot be lost, nor reach another run.
#[derive(Default)]
pub(crate) struct Checking {
  /// 0: none.
  going: Arc<AtomicU64>,
  stop: Arc<AtomicU64>,
  last: AtomicU64,
}

/// Held while a check goes; the next one may start when it is dropped.
pub(crate) struct Turn {
  going: Arc<AtomicU64>,
  stop: Arc<AtomicU64>,
  pub run: u64,
}

impl Checking {
  pub fn begin(&self) -> crate::Result<Turn> {
    let run = self.last.fetch_add(1, Ordering::SeqCst) + 1;
    let place = self.going.compare_exchange(0, run, Ordering::SeqCst, Ordering::SeqCst);
    if place.is_err() {
      return Err(crate::Error::Message(STILL_ENDING.into()));
    }
    Ok(Turn {
      going: self.going.clone(),
      stop: self.stop.clone(),
      run,
    })
  }

  /// Asks the check that goes to stop; which run that is, `None` when none goes.
  pub fn ask_to_stop(&self) -> Option<u64> {
    let run = self.going.load(Ordering::SeqCst);
    if run == 0 {
      return None;
    }
    self.stop.store(run, Ordering::SeqCst);
    Some(run)
  }
}

impl Turn {
  pub fn stopped(&self) -> bool {
    self.stop.load(Ordering::SeqCst) == self.run
  }
}

impl Drop for Turn {
  fn drop(&mut self) {
    self.going.store(0, Ordering::SeqCst);
  }
}

#[cfg(test)]
#[path = "check_tests.rs"]
mod tests;
