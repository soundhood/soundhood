-- soundhood-core index schema, migration 0002: dates.

-- The added dates of files that left the index, for as long as the file's own times tell a later
-- one (a tag edit renewed them): a file that comes back (an undone delete, a move, a drive that was
-- away) with the time and size it left with gets its date back. `name_key` is the comparison key of
-- its file name.
CREATE TABLE removed_dates(
  mtime INTEGER NOT NULL,
  size INTEGER NOT NULL,
  name_key TEXT NOT NULL,
  added_at INTEGER NOT NULL,
  PRIMARY KEY(mtime, size, name_key)
) WITHOUT ROWID;

-- A date of eight digits (YYYYMMDD, what a YouTube download carries) was kept as written, without
-- its year.
UPDATE tracks SET year = CAST(substr(release_date, 1, 4) AS INTEGER)
  WHERE year IS NULL AND release_date GLOB '[12][0-9][0-9][0-9][01][0-9][0-3][0-9]*';
