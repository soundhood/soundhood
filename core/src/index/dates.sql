-- soundhood-core index: dates. Run at every open, beside the numbered schema: it only adds a table, which
-- an older Soundhood does not look at, so the schema version stays and that version still opens the index.

-- The added dates of files that left the index: a file that comes back (an undone delete, a move, a drive
-- that was away) with the time and size it left with gets its date back. `name_key` is the comparison key
-- of its file name.
CREATE TABLE IF NOT EXISTS removed_dates(
  mtime INTEGER NOT NULL,
  size INTEGER NOT NULL,
  name_key TEXT NOT NULL,
  added_at INTEGER NOT NULL,
  PRIMARY KEY(mtime, size, name_key)
) WITHOUT ROWID;
