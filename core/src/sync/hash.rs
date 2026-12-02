//! Reads the phone's songs and compares their SHA1 with the one Proton Drive has. Reads only.

use super::compare::{Group, Pair};
use serde::Serialize;
use sha1::{Digest, Sha1};
use std::fs::File;
use std::io::Read;
use std::path::Path;

/// What [`compare`] found.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hashed {
  /// How many there were to compare; fewer were when it was stopped.
  pub total: usize,
  pub same: usize,
  pub different: Group,
  /// Could not be read.
  pub unread: Group,
  /// Written to since the phone was looked through, so neither the same nor different.
  pub changed: Group,
  pub stopped: bool,
}

impl Hashed {
  /// Songs looked at so far.
  pub fn done(&self) -> usize {
    self.same + self.different.count + self.unread.count + self.changed.count
  }
}

/// The SHA1 of everything `from` holds and how much that was; `None` when stopped.
pub fn sha1(mut from: impl Read, stop: &dyn Fn() -> bool) -> std::io::Result<Option<(String, u64)>> {
  let mut hasher = Sha1::new();
  let mut buf = vec![0u8; 256 * 1024];
  let mut size = 0u64;
  loop {
    if stop() {
      return Ok(None);
    }
    let n = match from.read(&mut buf) {
      Ok(0) => break,
      Ok(n) => n,
      Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
      Err(e) => return Err(e),
    };
    hasher.update(&buf[..n]);
    size += n as u64;
  }
  let hex = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
  Ok(Some((hex, size)))
}

/// Compares each of `pairs` under `root`. `progress` is told how many are done; a stop ends it within a
/// moment and keeps what was found.
pub fn compare(root: &Path, pairs: &[Pair], progress: &dyn Fn(usize, usize), stop: &dyn Fn() -> bool) -> Hashed {
  let mut out = Hashed {
    total: pairs.len(),
    ..Hashed::default()
  };
  for pair in pairs {
    progress(out.done(), out.total);
    let abs = pair.rel.to_abs(root);
    let time = || std::fs::metadata(&abs).and_then(|m| m.modified()).ok();
    let before = time();
    match File::open(&abs).and_then(|f| sha1(f, stop)) {
      Ok(None) => {
        out.stopped = true;
        return out;
      }
      Ok(Some((_, size))) if size != pair.size || time() != before => out.changed.add(&pair.rel),
      Ok(Some((hex, _))) if hex == pair.sha1 => out.same += 1,
      Ok(Some(_)) => out.different.add(&pair.rel),
      Err(_) => out.unread.add(&pair.rel),
    }
  }
  progress(out.done(), out.total);
  out
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::model::RelPath;
  use std::cell::{Cell, RefCell};

  fn pair(path: &str, size: u64, sha1: &str) -> Pair {
    Pair {
      rel: RelPath::new(path).unwrap(),
      size,
      sha1: sha1.into(),
    }
  }

  const ABC: &str = "a9993e364706816aba3e25717850c26c9cd0d89d";

  #[test]
  fn known_sha1_values() {
    let of = |bytes: &[u8]| sha1(bytes, &|| false).unwrap().unwrap();
    assert_eq!(of(b"abc"), (ABC.to_string(), 3));
    assert_eq!(of(b""), ("da39a3ee5e6b4b0d3255bfef95601890afd80709".to_string(), 0));
    // Longer than one read.
    let million = vec![b'a'; 1_000_000];
    assert_eq!(of(&million).0, "34aa973cd4c4daa4f61eeb2bdbad27316534016f");
  }

  #[test]
  fn the_same_bytes_other_bytes_and_files_that_cannot_be_compared() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::create_dir(tmp.path().join("Chill")).unwrap();
    for (name, bytes) in [("same", "abc"), ("other", "abd"), ("grown", "abcd")] {
      std::fs::write(tmp.path().join(format!("Chill/{name}.m4a")), bytes).unwrap();
    }
    let pairs = [
      pair("Chill/same.m4a", 3, ABC),
      // Changed on one side and kept its size: only the bytes tell.
      pair("Chill/other.m4a", 3, ABC),
      pair("Chill/grown.m4a", 3, ABC),
      pair("Chill/gone.m4a", 3, ABC),
    ];
    let said = RefCell::new(Vec::new());
    let found = compare(tmp.path(), &pairs, &|d, t| said.borrow_mut().push((d, t)), &|| false);
    assert_eq!((found.total, found.same, found.done()), (4, 1, 4));
    assert_eq!(found.different.names, ["other.m4a"]);
    assert_eq!(found.changed.names, ["grown.m4a"]);
    assert_eq!(found.unread.names, ["gone.m4a"]);
    assert!(!found.stopped);
    assert_eq!(*said.borrow(), [(0, 4), (1, 4), (2, 4), (3, 4), (4, 4)]);
    assert_eq!(std::fs::read(tmp.path().join("Chill/same.m4a")).unwrap(), b"abc");
  }

  #[test]
  fn a_song_written_while_it_is_read_is_neither() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("a.m4a");
    std::fs::write(&file, "abc").unwrap();
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    File::options()
      .write(true)
      .open(&file)
      .unwrap()
      .set_modified(old)
      .unwrap();
    // Another program touches it between two reads, same bytes.
    let asked = Cell::new(0);
    let touch = || {
      asked.set(asked.get() + 1);
      if asked.get() == 2 {
        std::fs::write(&file, "abc").unwrap();
      }
      false
    };
    let found = compare(tmp.path(), &[pair("a.m4a", 3, ABC)], &|_, _| {}, &touch);
    assert_eq!((found.same, found.changed.count), (0, 1));
  }

  #[test]
  fn a_stop_keeps_what_was_found() {
    let tmp = tempfile::tempdir().unwrap();
    for name in ["a", "b", "c"] {
      std::fs::write(tmp.path().join(format!("{name}.m4a")), "abc").unwrap();
    }
    let pairs: Vec<_> = ["a.m4a", "b.m4a", "c.m4a"].iter().map(|n| pair(n, 3, ABC)).collect();
    let done = Cell::new(0);
    let found = compare(tmp.path(), &pairs, &|d, _| done.set(d), &|| done.get() >= 1);
    assert!(found.stopped);
    assert_eq!((found.total, found.same, found.done()), (3, 1, 1));
    // Stopped before the first.
    let found = compare(tmp.path(), &pairs, &|_, _| {}, &|| true);
    assert!(found.stopped);
    assert_eq!(found.done(), 0);
  }
}
