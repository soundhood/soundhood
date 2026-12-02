//! When a song was added, and the year it came out.
//!
//! The added date is the earliest date anything tells for it: what the index already holds, the
//! file's creation time (where the platform keeps one) and its modification time. Rewriting a file
//! (a tag edit, an undo) renews both file times, so the date only ever moves back, and the date of a
//! file that leaves the index is remembered for when it comes back.

use crate::error::Result;
use crate::fs::FileStamp;
use crate::model::{path_key, RelPath};
use rusqlite::{params, Connection};

/// 2000-01-01 UTC. An older file time is no date a song was added: 1601 is an empty NTFS time, 1970
/// an unset clock, 1980 an archive without dates.
const OLDEST_ADDED: i64 = 946_684_800;

/// The years a release date may name; anything else in the tag is not a year.
const RELEASE_YEARS: std::ops::RangeInclusive<i64> = 1000..=2100;

/// The added date of the file `s`: the earliest of the date already `known` and the file's times,
/// leaving out times before 2000 and in the future; `now` when nothing is left. A known date later
/// than `now` is kept unless a file time is earlier: the clock may be the wrong one of the two.
pub(super) fn added_at(known: Option<i64>, s: &FileStamp, now: i64) -> i64 {
  let file = [s.created, Some(s.mtime)]
    .into_iter()
    .flatten()
    .filter(|t| (OLDEST_ADDED..=now).contains(t))
    .min();
  match known.filter(|k| *k >= OLDEST_ADDED) {
    Some(k) => file.map_or(k, |f| f.min(k)),
    None => file.unwrap_or(now),
  }
}

/// Remembers the added date of a row whose file is gone, when the file itself would tell a later one.
pub(super) fn remember(conn: &Connection, rel: &str, mtime: i64, size: i64, added_at: i64) -> Result<()> {
  if added_at >= mtime && mtime >= OLDEST_ADDED {
    return Ok(());
  }
  conn
    .prepare_cached(
      "INSERT INTO removed_dates(mtime, size, name_key, added_at) VALUES (?1, ?2, ?3, ?4)
       ON CONFLICT(mtime, size, name_key) DO UPDATE SET added_at = min(added_at, excluded.added_at)",
    )?
    .execute(params![mtime, size, name_key(rel), added_at])?;
  Ok(())
}

/// The added date remembered for a file that is new to the index: the one that left under its name
/// with its time and size, else the only one that left with its time and size (it was renamed). A
/// date given back is forgotten.
pub(super) fn recall(conn: &Connection, rel: &RelPath, mtime: i64, size: i64) -> Result<Option<i64>> {
  let left: Vec<(String, i64)> = conn
    .prepare_cached("SELECT name_key, added_at FROM removed_dates WHERE mtime = ?1 AND size = ?2")?
    .query_map([mtime, size], |r| Ok((r.get(0)?, r.get(1)?)))?
    .collect::<rusqlite::Result<_>>()?;
  let key = name_key(rel.as_str());
  let hit = match left.iter().find(|(k, _)| *k == key) {
    Some(hit) => Some(hit),
    None if left.len() == 1 => left.first(),
    None => None,
  };
  let Some((k, added_at)) = hit else {
    return Ok(None);
  };
  conn
    .prepare_cached("DELETE FROM removed_dates WHERE mtime = ?1 AND size = ?2 AND name_key = ?3")?
    .execute(params![mtime, size, k])?;
  Ok(Some(*added_at))
}

fn name_key(rel: &str) -> String {
  path_key(rel.rsplit('/').next().unwrap_or(rel))
}

/// The year and the full date of a release date tag: `"2015"` is a year only; a longer value
/// (`20190301`, as YouTube downloads carry it, `2019-03-01`, `1 Mar 2019`) keeps its year and the
/// text as written.
pub(super) fn split_date(raw: &str) -> (Option<i64>, Option<String>) {
  let raw = raw.trim();
  let date = (raw.len() > 4).then(|| raw.to_string());
  (raw.split(|c: char| !c.is_ascii_digit()).find_map(year_of), date)
}

/// The year a run of digits stands for: four digits, or a date that starts with its year (YYYYMM,
/// YYYYMMDD, with or without a time behind it).
fn year_of(digits: &str) -> Option<i64> {
  let month_ok = || {
    digits
      .get(4..6)
      .and_then(|m| m.parse::<u8>().ok())
      .is_some_and(|m| (1..=12).contains(&m))
  };
  match digits.len() {
    4 => {}
    6 | 8.. if month_ok() => {}
    _ => return None,
  }
  digits.get(..4)?.parse().ok().filter(|y| RELEASE_YEARS.contains(y))
}

#[cfg(test)]
mod tests {
  use super::*;

  const NOW: i64 = 1_790_000_000; // September 2026

  fn file(created: Option<i64>, mtime: i64) -> FileStamp {
    FileStamp {
      rel: RelPath::new("a/b.m4a").unwrap(),
      mtime,
      created,
      size: 1,
    }
  }

  #[test]
  fn the_added_date_is_the_earliest_plausible_one() {
    let (old, mid, new) = (1_500_000_000, 1_600_000_000, 1_700_000_000);
    assert_eq!(added_at(None, &file(Some(new), mid), NOW), mid);
    assert_eq!(added_at(None, &file(Some(mid), new), NOW), mid);
    assert_eq!(added_at(None, &file(None, new), NOW), new);
    assert_eq!(added_at(Some(old), &file(Some(new), new), NOW), old);
    assert_eq!(added_at(Some(new), &file(Some(old), mid), NOW), old);
    // a rewritten file never makes it newer
    assert_eq!(added_at(Some(old), &file(Some(NOW), NOW), NOW), old);
  }

  #[test]
  fn implausible_dates_are_left_out() {
    let good = 1_600_000_000;
    for bad in [
      i64::MIN,
      -11_644_473_600,
      0,
      315_532_800,
      OLDEST_ADDED - 1,
      NOW + 1,
      i64::MAX,
    ] {
      assert_eq!(added_at(None, &file(Some(bad), good), NOW), good, "{bad}");
      assert_eq!(added_at(None, &file(Some(good), bad), NOW), good, "{bad}");
      assert_eq!(added_at(None, &file(Some(bad), bad), NOW), NOW, "{bad}");
      assert_eq!(added_at(Some(good), &file(Some(bad), bad), NOW), good, "{bad}");
    }
    // the bounds themselves are dates
    assert_eq!(added_at(None, &file(None, OLDEST_ADDED), NOW), OLDEST_ADDED);
    assert_eq!(added_at(None, &file(None, NOW), NOW), NOW);
    // a date the index holds from before 2000 is replaced
    assert_eq!(added_at(Some(0), &file(None, good), NOW), good);
    assert_eq!(added_at(Some(0), &file(None, 0), NOW), NOW);
  }

  #[test]
  fn a_clock_that_went_back_does_not_rewrite_the_dates() {
    // The clock says 2019 for a moment; the row and the file are from 2026.
    let clock = 1_550_000_000;
    assert_eq!(added_at(Some(NOW), &file(Some(NOW), NOW), clock), NOW);
    assert_eq!(added_at(Some(NOW), &file(None, 1_500_000_000), clock), 1_500_000_000);
  }

  #[test]
  fn release_dates() {
    let year = |raw: &str| split_date(raw).0;
    assert_eq!(split_date("2015"), (Some(2015), None));
    assert_eq!(split_date(" 2019-03-01 "), (Some(2019), Some("2019-03-01".into())));
    assert_eq!(split_date("20190301"), (Some(2019), Some("20190301".into())));
    assert_eq!(split_date(""), (None, None));
    assert_eq!(split_date("199"), (None, None));
    assert_eq!(split_date("circa"), (None, Some("circa".into())));
    assert_eq!(year("201903"), Some(2019));
    assert_eq!(year("2019-03-01T10:20:30"), Some(2019));
    assert_eq!(year("20190301T102030Z"), Some(2019));
    assert_eq!(year("01/03/2019"), Some(2019));
    assert_eq!(year("1 Mar 2019"), Some(2019));
    assert_eq!(year("circa 1974"), Some(1974));
    for none in ["0000", "0001", "9999", "20199901", "12345", "1234567", "03", "99999999"] {
      assert_eq!(year(none), None, "{none}");
    }
  }

  #[test]
  fn a_remembered_date_is_given_back_once() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(include_str!("schema.sql")).unwrap();
    conn.execute_batch(include_str!("migrations/0002_dates.sql")).unwrap();
    let rel = |s: &str| RelPath::new(s).unwrap();
    let (added, edited) = (1_500_000_000, 1_600_000_000);
    remember(&conn, "A/One.m4a", edited, 10, added).unwrap();
    remember(&conn, "A/Two.m4a", edited, 10, added + 1).unwrap();
    // the file's own times tell this one
    remember(&conn, "A/Three.m4a", added, 30, added).unwrap();

    assert_eq!(recall(&conn, &rel("B/one.M4A"), edited, 11).unwrap(), None);
    assert_eq!(
      recall(&conn, &rel("B/Other.m4a"), edited, 10).unwrap(),
      None,
      "two could be it"
    );
    assert_eq!(
      recall(&conn, &rel("B/one.M4A"), edited, 10).unwrap(),
      Some(added),
      "moved"
    );
    assert_eq!(recall(&conn, &rel("B/one.M4A"), edited, 11).unwrap(), None);
    assert_eq!(
      recall(&conn, &rel("B/Renamed.m4a"), edited, 10).unwrap(),
      Some(added + 1)
    );
    assert_eq!(recall(&conn, &rel("A/Three.m4a"), added, 30).unwrap(), None);
    let left: i64 = conn
      .query_row("SELECT count(*) FROM removed_dates", [], |r| r.get(0))
      .unwrap();
    assert_eq!(left, 0);
  }
}
