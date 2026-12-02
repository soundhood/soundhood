//! What the phone asks of rclone, word for word. The plugin's Rust side works it out, so the page has no
//! say in it, above all not in the device id; Kotlin only runs it.
//!
//! `rclone copy --size-only` replaces any file whose size differs on the other side. A device's journal
//! (`_Soundhood/journal/<id>`) grows with every change, and it is the only record an undo has; the bytes
//! a clean-up took out (`_Soundhood/removed/<id>`) go with it. Only the device itself knows its newest
//! one, so this device's own travel up and nothing else does, and the others' travel down and nothing
//! else does: no sync can put an older journal over a newer one.

use crate::{models::ProtonSyncArgs, Error, Result};
use serde::Serialize;

/// The name of the Proton Drive remote in the app's rclone config (`Rclone.REMOTE` in Kotlin).
const REMOTE: &str = "proton";

/// What Kotlin is handed: rclone's arguments for each direction, in the order they are run. Empty = not
/// asked for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SyncJob {
  pub library_dir: String,
  pub down: Vec<String>,
  pub up: Vec<String>,
}

const OPTIONS: &[&str] = &[
  // size-only: the phone's copy of the library was not made by rclone, so file times differ everywhere;
  // comparing by size avoids re-copying thousands of identical files.
  "--size-only",
  "--transfers",
  "2",
  "--checkers",
  "2",
  // Proton throttles bursts (429): keep well under its rate and let rclone retry patiently.
  "--tpslimit",
  "4",
  "--tpslimit-burst",
  "8",
  "--retries",
  "5",
  "--low-level-retries",
  "20",
  "--stats",
  "2s",
  "--stats-one-line",
  "--stats-log-level",
  "NOTICE",
  "-v",
];

/// Never travels, in either direction. A pattern without a "/" matches its name in every folder, the
/// library root included. A leading "**/" would need a folder in front, so root-level files would slip
/// through.
const EXCLUDED: &[&str] = &[
  ".thumbnails/**",
  ".nomedia",
  "*.tmp",
  "*.part",
  ".stfolder/**",
  ".stignore",
  "desktop.ini",
  "Thumbs.db",
  // Soundhood's own per-device files that must never travel: the phone's bin (deleted tracks), conflict
  // copies and snapshots, and the hidden temp files of an in-progress write.
  "_Soundhood/.bin/**",
  "_Soundhood/conflicts/**",
  "_Soundhood/snapshots/**",
  ".soundhood-tmp-*",
];

/// The folders under `_Soundhood/` that hold one folder per device.
const PER_DEVICE: [&str; 2] = ["journal", "removed"];

/// The rclone runs `args` asks for on the device `device` (its id, a UUID).
pub(crate) fn job(args: &ProtonSyncArgs, device: &str) -> Result<SyncJob> {
  if device.is_empty() || !device.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-') {
    return Err(Error::Message("This phone has no usable device id".into()));
  }
  if !matches!(args.direction.as_str(), "down" | "up" | "both") {
    return Err(Error::Message(format!("No such sync direction: {}", args.direction)));
  }
  let remote = format!("{REMOTE}:{}", args.remote_dir.trim_matches('/'));
  let local = args.library_dir.trim_end_matches('/').to_string();
  let wanted = |one: &str| args.direction == one || args.direction == "both";
  // One kind of rule only, so that rclone takes them in this order: the first that matches decides.
  let copy = |from: &str, to: &str, own: &[String]| -> Vec<String> {
    let mut out = vec!["copy".to_string(), from.to_string(), to.to_string()];
    out.extend(OPTIONS.iter().map(|o| o.to_string()));
    let rules = EXCLUDED.iter().map(|p| format!("- {p}")).chain(own.iter().cloned());
    for rule in rules {
      out.extend(["--filter".to_string(), rule]);
    }
    out
  };
  let own = |sign: &str| PER_DEVICE.map(|f| format!("{sign} /_Soundhood/{f}/{device}/**")).to_vec();
  let all = |sign: &str| PER_DEVICE.map(|f| format!("{sign} /_Soundhood/{f}/**")).to_vec();
  let mut job = SyncJob {
    library_dir: args.library_dir.clone(),
    down: Vec::new(),
    up: Vec::new(),
  };
  if wanted("down") {
    job.down = copy(&remote, &local, &own("-"));
  }
  if wanted("up") {
    job.up = copy(&local, &remote, &[own("+"), all("-")].concat());
  }
  Ok(job)
}

#[cfg(test)]
mod tests {
  use super::*;

  const ME: &str = "0b1c2d3e-0000-4000-8000-00000000000a";
  const PC: &str = "ffffffff-0000-4000-8000-00000000000b";

  fn args(direction: &str) -> ProtonSyncArgs {
    ProtonSyncArgs {
      library_dir: "/storage/emulated/0/Music/".into(),
      remote_dir: "/Music/".into(),
      direction: direction.into(),
    }
  }

  fn words(line: &str) -> Vec<String> {
    line.split(' ').map(str::to_string).collect()
  }

  const COMMON: &str = "--size-only --transfers 2 --checkers 2 --tpslimit 4 --tpslimit-burst 8 --retries 5 \
                        --low-level-retries 20 --stats 2s --stats-one-line --stats-log-level NOTICE -v";

  fn filters(rules: &[&str]) -> Vec<String> {
    rules
      .iter()
      .flat_map(|r| ["--filter".to_string(), r.to_string()])
      .collect()
  }

  const NEVER: [&str; 12] = [
    "- .thumbnails/**",
    "- .nomedia",
    "- *.tmp",
    "- *.part",
    "- .stfolder/**",
    "- .stignore",
    "- desktop.ini",
    "- Thumbs.db",
    "- _Soundhood/.bin/**",
    "- _Soundhood/conflicts/**",
    "- _Soundhood/snapshots/**",
    "- .soundhood-tmp-*",
  ];

  #[test]
  fn down_is_everything_but_this_devices_own_journal() {
    let job = job(&args("down"), ME).unwrap();
    let want = [
      words("copy proton:Music /storage/emulated/0/Music"),
      words(COMMON),
      filters(&NEVER),
      filters(&[
        "- /_Soundhood/journal/0b1c2d3e-0000-4000-8000-00000000000a/**",
        "- /_Soundhood/removed/0b1c2d3e-0000-4000-8000-00000000000a/**",
      ]),
    ]
    .concat();
    assert_eq!(job.down, want);
    assert!(job.up.is_empty());
    assert_eq!(job.library_dir, "/storage/emulated/0/Music/");
  }

  #[test]
  fn up_is_everything_but_the_other_devices_journals() {
    let job = job(&args("up"), ME).unwrap();
    let want = [
      words("copy /storage/emulated/0/Music proton:Music"),
      words(COMMON),
      filters(&NEVER),
      filters(&[
        "+ /_Soundhood/journal/0b1c2d3e-0000-4000-8000-00000000000a/**",
        "+ /_Soundhood/removed/0b1c2d3e-0000-4000-8000-00000000000a/**",
        "- /_Soundhood/journal/**",
        "- /_Soundhood/removed/**",
      ]),
    ]
    .concat();
    assert_eq!(job.up, want);
    assert!(job.down.is_empty());
  }

  #[test]
  fn both_is_the_two_and_anything_else_is_refused() {
    let both = job(&args("both"), ME).unwrap();
    assert_eq!(both.down, job(&args("down"), ME).unwrap().down);
    assert_eq!(both.up, job(&args("up"), ME).unwrap().up);
    assert!(job(&args("sideways"), ME).is_err());
  }

  #[test]
  fn an_id_that_is_no_uuid_never_becomes_a_rule() {
    for bad in ["", "*", "..", "a/b", "0b1c2d3e/**", "{a,b}", "a b"] {
      assert!(job(&args("both"), bad).is_err(), "{bad:?}");
    }
  }

  /// rclone's matching for the patterns used here: "*" stays within a name, "**" does not, a leading "/"
  /// is the root, without one the pattern may start in any folder; the first rule that matches decides,
  /// and a file no rule names travels.
  fn travels(arguments: &[String], path: &str) -> bool {
    fn matches(pattern: &[u8], path: &[u8]) -> bool {
      match pattern {
        [] => path.is_empty(),
        [b'*', b'*', rest @ ..] => (0..=path.len()).any(|i| matches(rest, &path[i..])),
        [b'*', rest @ ..] => (0..=path.len())
          .take_while(|&i| i == 0 || path[i - 1] != b'/')
          .any(|i| matches(rest, &path[i..])),
        [c, rest @ ..] => path.first() == Some(c) && matches(rest, &path[1..]),
      }
    }
    let rules = arguments.windows(2).filter(|w| w[0] == "--filter").map(|w| &w[1]);
    for rule in rules {
      let (sign, pattern) = rule.split_at(2);
      let hit = match pattern.strip_prefix('/') {
        Some(anchored) => matches(anchored.as_bytes(), path.as_bytes()),
        None => {
          let starts = std::iter::once(0).chain(path.match_indices('/').map(|(i, _)| i + 1));
          starts
            .into_iter()
            .any(|i| matches(pattern.as_bytes(), &path.as_bytes()[i..]))
        }
      };
      if hit {
        return sign == "+ ";
      }
    }
    true
  }

  /// The point of it all: a journal is only ever written where it is not this device's, or sent where it is.
  #[test]
  fn no_journal_replaces_another() {
    let job = job(&args("both"), ME).unwrap();
    let file = |folder: &str, id: &str, name: &str| format!("_Soundhood/{folder}/{id}/{name}");
    let entry = "0123456789abcdef0123456789abcdef";
    for (folder, name) in [("journal", "2026-12.jsonl".to_string()), ("removed", format!("{entry}.bin"))] {
      let (mine, theirs) = (file(folder, ME, &name), file(folder, PC, &name));
      assert!(!travels(&job.down, &mine), "{mine} must not be replaced by an older copy");
      assert!(travels(&job.up, &mine));
      assert!(travels(&job.down, &theirs));
      assert!(!travels(&job.up, &theirs), "{theirs} on Proton may be newer than the copy here");
    }
    // Music, playlists and the other shared files go both ways; what never travelled still does not.
    for shared in [
      "Chill/Song - Artist.m4a",
      "Root Song.mp3",
      "_Playlists/Gym.m3u8",
      // Playlist covers: never changed once written, so the size check can neither miss one nor put one back.
      "_Playlists/_covers/a6b105e38ec97167.001790000000000-0a1b2c3d.jpg",
      "_Playlists/_covers/a6b105e38ec97167.001790000000001-0a1b2c3d.mix",
      "_Soundhood/download-queue.json",
      "journal/My Song.mp3",
      "Music/_Soundhood/journal/x.mp3",
    ] {
      assert!(travels(&job.down, shared) && travels(&job.up, shared), "{shared}");
    }
    for never in [
      "_Soundhood/.bin/2026-12/a.m4a",
      "_Soundhood/conflicts/x/y",
      "_Soundhood/snapshots/2026-12-01.json",
      ".soundhood-tmp-0123.m4a",
      "Chill/.soundhood-tmp-0123.m4a",
      "Chill/a.part",
      "a.tmp",
      "desktop.ini",
      "Chill/Thumbs.db",
      ".stfolder/x",
      "Chill/.thumbnails/1.jpg",
      ".nomedia",
      // The phone's own marker, and a cover that is being written.
      "_Playlists/_covers/.nomedia",
      "_Playlists/_covers/.soundhood-tmp-0123456789abcdef0123456789abcdef.jpg",
      ".stignore",
    ] {
      assert!(!travels(&job.down, never) && !travels(&job.up, never), "{never}");
    }
    let part = file("removed", ME, &format!("{entry}.part"));
    assert!(!travels(&job.up, &part), "half written");
  }

  /// Kotlin reads these names, and its remote is called what the arguments call it.
  #[test]
  fn kotlin_is_handed_what_it_reads() {
    let json = serde_json::to_value(job(&args("both"), ME).unwrap()).unwrap();
    let kotlin = include_str!("../android/src/main/java/com/mgmat/soundhood/ytdl/YtdlPlugin.kt");
    for key in json.as_object().unwrap().keys() {
      assert!(kotlin.contains(&format!("var {key}:")), "{key}");
    }
    let rclone = include_str!("../android/src/main/java/com/mgmat/soundhood/ytdl/Rclone.kt");
    assert!(rclone.contains(&format!("const val REMOTE = \"{REMOTE}\"")));
    // Nothing on the phone puts rclone arguments for a copy together a second time.
    assert!(!kotlin.contains("--size-only") && !kotlin.contains("\"copy\""));
  }
}
