//! The details of rows seeded from the legacy cache, read later and in the background.
//!
//! The seed gives a row its title, artist and length without opening the file, so the first list
//! appears at once; the rest (the year, the album, the codec) is read here, a few files at a time.
//! `codec IS NULL` marks a row that was not read yet, in the index itself, so a run that was cut off
//! goes on at the next start. The host decides when a step runs (`Core::fill_details`).

use super::refresh::{update_track, ArtistIds, Fields};
use super::{clamp_i64, Index};
use crate::error::{Error, Result};
use crate::fs;
use crate::model::{Library, RelPath};
use crate::tags::{self, TagRead};
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use std::path::Path;

/// Where one run through the rows still to read stands. A run visits each row once, so a file that
/// cannot be read now is not tried again before the next run.
#[derive(Clone, Copy, Debug, Default)]
pub struct FillCursor(i64);

/// What one step did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FillStep {
  /// Rows that now hold what their file tells.
  pub read: usize,
  /// Files that read whole and are no audio file this build knows: their row keeps what the seed gave it
  /// and is not tried again until the file changes.
  pub unreadable: usize,
  /// Files left for a later run: not on this device (online only), in use, not readable just now, gone
  /// or changed since.
  pub later: usize,
  /// Rows this run still has before it.
  pub left: usize,
}

/// A seeded row and the stamp it was seeded with.
pub(crate) struct Unread {
  id: i64,
  rel: RelPath,
  mtime: i64,
  size: i64,
}

/// What reading one seeded row's file gave.
pub(crate) enum Detail {
  Read(Box<TagRead>),
  Unreadable,
  Later,
}

impl Unread {
  /// Reads the file, unless it is online only or is no longer the file the row was seeded for.
  pub(crate) fn read(&self, lib: &Library) -> Detail {
    let abs = lib.abs(&self.rel);
    let same = || matches!(fs::stamp_if_local(&abs), Ok(Some((m, s))) if m == self.mtime && clamp_i64(s) == self.size);
    if !same() {
      return Detail::Later;
    }
    match tags::read(&abs) {
      Ok(t) if same() => Detail::Read(Box::new(t)),
      // A lock or a hiccup of the drive in the middle can look like a broken file. Only one whose bytes
      // all read, and that fails again after that, is one.
      Err(Error::Tag(_)) if self.reads_whole(&abs) && matches!(tags::read(&abs), Err(Error::Tag(_))) && same() => {
        Detail::Unreadable
      }
      _ => Detail::Later,
    }
  }

  fn reads_whole(&self, abs: &Path) -> bool {
    let read = std::fs::File::open(abs).and_then(|mut f| std::io::copy(&mut f, &mut std::io::sink()));
    read.is_ok_and(|n| clamp_i64(n) == self.size)
  }
}

impl Index {
  /// The next `max` rows to read, and the cursor moved past them.
  pub(crate) fn next_unread(&self, cursor: &mut FillCursor, max: usize) -> Result<Vec<Unread>> {
    let conn = self.conn();
    let mut stmt = conn.prepare_cached(
      "SELECT id, rel_path, mtime, size FROM tracks WHERE codec IS NULL AND id > ?1 ORDER BY id LIMIT ?2",
    )?;
    let rows = stmt
      .query_map(params![cursor.0, clamp_i64(max as u64)], |r| {
        Ok((r.get(0)?, r.get::<_, String>(1)?, r.get(2)?, r.get(3)?))
      })?
      .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut out = Vec::with_capacity(rows.len());
    for (id, rel, mtime, size) in rows {
      cursor.0 = id;
      out.push(Unread {
        id,
        rel: RelPath::new(&rel)?,
        mtime,
        size,
      });
    }
    Ok(out)
  }

  /// Writes what was read, in one short transaction. A row that changed in the meantime (a tag edit, a
  /// refresh, a rebuild) is left as it is: what was read is older.
  pub(crate) fn store_details(&self, cursor: FillCursor, rows: Vec<(Unread, Detail)>) -> Result<FillStep> {
    let mut step = FillStep::default();
    let mut conn = self.conn();
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let mut artists = ArtistIds::load(&tx)?;
    for (row, detail) in rows {
      let unchanged = tx
        .prepare_cached(
          "SELECT 1 FROM tracks WHERE id = ?1 AND rel_path = ?2 AND mtime = ?3 AND size = ?4 AND codec IS NULL",
        )?
        .query_row(params![row.id, row.rel.as_str(), row.mtime, row.size], |_| Ok(()))
        .optional()?
        .is_some();
      match detail {
        Detail::Read(tags) if unchanged => {
          let fields = Fields::from(*tags);
          update_track(&tx, row.id, row.mtime, row.size, &fields)?;
          artists.link(&tx, row.id, &fields.artist)?;
          step.read += 1;
        }
        Detail::Unreadable if unchanged => {
          tx.prepare_cached("UPDATE tracks SET codec = '' WHERE id = ?1")?
            .execute([row.id])?;
          step.unreadable += 1;
        }
        _ => step.later += 1,
      }
    }
    if step.read > 0 {
      ArtistIds::prune(&tx)?;
    }
    let left: i64 = tx
      .prepare_cached("SELECT count(*) FROM tracks WHERE codec IS NULL AND id > ?1")?
      .query_row([cursor.0], |r| r.get(0))?;
    tx.commit()?;
    step.left = usize::try_from(left).unwrap_or(0);
    Ok(step)
  }
}
