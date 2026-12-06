//! Answers the app already has, so a second run asks only for what is new. A small SQLite file in
//! the app's own data folder, never in the library; losing it costs nothing but time.

use crate::error::{Error, Result};
use crate::model::path_key;
use rusqlite::{params, Connection, OptionalExtension};
use std::path::{Component, Path, PathBuf};

/// The file inside the folder the caller gives.
pub const CACHE_FILE: &str = "enrich-cache.sqlite";
/// "Not found" is believed this long, then asked again.
pub const NOT_FOUND_DAYS: i64 = 30;
/// An answer is kept this long.
pub const FOUND_DAYS: i64 = 180;
/// Oldest answers beyond this many are dropped.
const MAX_ROWS: i64 = 50_000;
/// Part of every key: raise it when the matching rules change, so old decisions are made again.
const RULES: u32 = 2;
/// The same for what was added with the genres, so that the answers from before are kept.
const VOTE_RULES: u32 = 1;
const SCHEMA: i32 = 1;
const DAY: i64 = 24 * 60 * 60;

/// The store of answers.
pub struct Cache {
  conn: Connection,
}

impl Cache {
  /// Opens or creates the file in `dir`. Refuses a folder inside the library. A damaged file is
  /// thrown away and begun again.
  pub fn open(dir: &Path, library_root: &Path) -> Result<Cache> {
    if is_inside(dir, library_root) {
      return Err(Error::Refused(
        "the lookup cache never goes into the music folder".into(),
      ));
    }
    std::fs::create_dir_all(dir)?;
    let file = dir.join(CACHE_FILE);
    match Cache::from(Connection::open(&file)?) {
      Ok(cache) => Ok(cache),
      Err(_) => {
        for end in ["", "-wal", "-shm", "-journal"] {
          let _ = std::fs::remove_file(dir.join(format!("{CACHE_FILE}{end}")));
        }
        Cache::from(Connection::open(&file)?)
      }
    }
  }

  /// A cache that lives only as long as the run.
  pub fn in_memory() -> Result<Cache> {
    Cache::from(Connection::open_in_memory()?)
  }

  fn from(conn: Connection) -> Result<Cache> {
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    let version: i32 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if version != SCHEMA {
      conn.execute_batch(&format!(
        "DROP TABLE IF EXISTS answer;
         CREATE TABLE answer (key TEXT PRIMARY KEY, found INTEGER NOT NULL, stored INTEGER NOT NULL, body TEXT NOT NULL);
         PRAGMA user_version = {SCHEMA};"
      ))?;
    }
    // Reads a row, so a damaged table shows here.
    let _: i64 = conn.query_row("SELECT count(*) FROM answer", [], |r| r.get(0))?;
    Ok(Cache { conn })
  }

  /// Drops what is too old or too many.
  pub(crate) fn tidy(&self, now: i64) {
    let _ = self.conn.execute(
      "DELETE FROM answer WHERE stored < ?1 - CASE found WHEN 0 THEN ?2 ELSE ?3 END",
      params![now, NOT_FOUND_DAYS * DAY, FOUND_DAYS * DAY],
    );
    let _ = self.conn.execute(
      "DELETE FROM answer WHERE key IN (SELECT key FROM answer ORDER BY stored DESC LIMIT -1 OFFSET ?1)",
      params![MAX_ROWS],
    );
  }

  pub(crate) fn get<T: serde::de::DeserializeOwned>(&self, key: &str, now: i64) -> Option<T> {
    let row: Option<(bool, i64, String)> = self
      .conn
      .query_row("SELECT found, stored, body FROM answer WHERE key = ?1", [key], |r| {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?))
      })
      .optional()
      .ok()?;
    let (found, stored, body) = row?;
    let days = if found { FOUND_DAYS } else { NOT_FOUND_DAYS };
    // A clock that was set back does not make an answer eternal.
    if now - stored > days * DAY || stored > now + DAY {
      return None;
    }
    serde_json::from_str(&body).ok()
  }

  /// A cache that cannot be written to is no reason to stop: the answer is asked for again.
  pub(crate) fn put<T: serde::Serialize>(&self, key: &str, found: bool, body: &T, now: i64) {
    if let Ok(body) = serde_json::to_string(body) {
      let _ = self.conn.execute(
        "INSERT OR REPLACE INTO answer (key, found, stored, body) VALUES (?1, ?2, ?3, ?4)",
        params![key, found, now, body],
      );
    }
  }

  /// Forgets the answer under `key`, found or not: the next question asks again.
  pub(crate) fn remove(&self, key: &str) {
    let _ = self.conn.execute("DELETE FROM answer WHERE key = ?1", [key]);
  }

  /// The answer under `from`, as old as it is, also under `to`, unless there is one.
  pub(crate) fn copy(&self, from: &str, to: &str) {
    let _ = self.conn.execute(
      "INSERT OR IGNORE INTO answer (key, found, stored, body)
       SELECT ?2, found, stored, body FROM answer WHERE key = ?1",
      params![from, to],
    );
  }
}

/// A key out of everything the answer depends on; the parts themselves are not stored in it.
pub(crate) fn key(parts: &[&str]) -> String {
  let rules = match parts.first() {
    Some(&("search" | "album" | "artist")) => VOTE_RULES,
    _ => RULES,
  };
  let mut h = blake3::Hasher::new();
  h.update(&rules.to_le_bytes());
  for p in parts {
    h.update(&(p.len() as u64).to_le_bytes());
    h.update(p.as_bytes());
  }
  h.finalize().to_hex().to_string()
}

fn is_inside(dir: &Path, root: &Path) -> bool {
  let (dir, root) = (real_key(dir), real_key(root));
  let root = root.trim_end_matches('/');
  dir == root || dir.strip_prefix(root).is_some_and(|rest| rest.starts_with('/'))
}

/// A path with links resolved as far as it exists, in comparison form.
fn real_key(p: &Path) -> String {
  let full = resolve(&std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf()));
  path_key(&full.to_string_lossy()).trim_end_matches('/').to_string()
}

/// Walks an absolute path from its root: links are resolved where it exists, and ".." goes up from where the walk really
/// is, also out of a folder that does not exist yet (only Windows takes ".." out of an absolute path by itself).
fn resolve(abs: &Path) -> PathBuf {
  let mut real = PathBuf::new();
  for part in abs.components() {
    match part {
      Component::CurDir => {}
      Component::ParentDir => {
        real.pop();
      }
      part => {
        real.push(part);
        if let Ok(there) = real.canonicalize() {
          real = there;
        }
      }
    }
  }
  real
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn never_inside_the_library() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("Music");
    std::fs::create_dir(&root).unwrap();
    for inside in [
      root.clone(),
      root.join("_Soundhood"),
      root.join("a/b"),
      tmp.path().join("other/../Music/x"),
    ] {
      assert!(
        matches!(Cache::open(&inside, &root), Err(Error::Refused(_))),
        "{}",
        inside.display()
      );
    }
    assert!(!root.join("_Soundhood").exists(), "nothing was created");
    assert!(
      Cache::open(&tmp.path().join("Music data"), &root).is_ok(),
      "a longer name is not inside"
    );
  }

  /// The walk itself, which Windows' own handling of ".." hides in the test above.
  #[test]
  fn dots_are_followed_on_every_system() {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().canonicalize().unwrap();
    std::fs::create_dir_all(base.join("Music/Album")).unwrap();
    let at = |rest: &str| resolve(&tmp.path().join(rest));
    assert_eq!(at("other/../Music/x"), base.join("Music").join("x"));
    assert_eq!(at("a/b/../../Music/Album"), base.join("Music").join("Album"));
    assert_eq!(at("Music/Album/../../other"), base.join("other"));
    assert_eq!(at("Music/./Album"), base.join("Music").join("Album"));
    assert_eq!(at("Music/../Music data"), base.join("Music data"));
  }

  #[test]
  fn answers_expire() {
    let c = Cache::in_memory().unwrap();
    c.put("no", false, &1, 1_000_000);
    c.put("yes", true, &2, 1_000_000);
    let at = |days: i64| 1_000_000 + days * DAY;
    assert_eq!(c.get::<i32>("no", at(30)), Some(1));
    assert_eq!(c.get::<i32>("no", at(31)), None);
    assert_eq!(c.get::<i32>("yes", at(31)), Some(2));
    assert_eq!(c.get::<i32>("yes", at(181)), None);
    assert_eq!(c.get::<i32>("yes", at(-400)), None, "stored in the future");
    assert_eq!(c.get::<i32>("unknown", at(0)), None);
    c.tidy(at(31));
    assert_eq!(c.get::<i32>("no", at(0)), None);
    assert_eq!(c.get::<i32>("yes", at(0)), Some(2));
    // A body of another shape is a miss, not an error.
    assert_eq!(c.get::<Vec<String>>("yes", at(0)), None);
  }

  #[test]
  fn an_answer_is_kept_under_a_second_name_as_old_as_it_is() {
    let c = Cache::in_memory().unwrap();
    c.put("a", true, &1, 1_000_000);
    c.copy("a", "b");
    c.copy("nothing", "c");
    assert_eq!(c.get::<i32>("b", 1_000_000), Some(1));
    assert_eq!(c.get::<i32>("b", 1_000_000 + 181 * DAY), None);
    assert_eq!(c.get::<i32>("c", 1_000_000), None);
    c.put("d", true, &4, 1_000_000);
    c.copy("a", "d");
    assert_eq!(c.get::<i32>("d", 1_000_000), Some(4), "never over another");
  }

  #[test]
  fn a_damaged_file_is_begun_again() {
    let tmp = tempfile::tempdir().unwrap();
    let (dir, root) = (tmp.path().join("data"), tmp.path().join("music"));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(CACHE_FILE), b"this is not a database, not at all").unwrap();
    let c = Cache::open(&dir, &root).unwrap();
    c.put("k", true, &7, 100);
    drop(c);
    let c = Cache::open(&dir, &root).unwrap();
    assert_eq!(c.get::<i32>("k", 100), Some(7));
  }

  #[test]
  fn keys_keep_their_parts_apart() {
    assert_ne!(key(&["ab", "c"]), key(&["a", "bc"]));
    assert_eq!(key(&["ab", "c"]), key(&["ab", "c"]));
  }
}
