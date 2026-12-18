//! The surface the hosts call. Lead-owned: signatures change only through an interface change
//! request. Every mutating method routes through `ingest::tagwrite` and returns its `BatchReport`.

use crate::error::{Error, Result};
use crate::index::{self, FillCursor, FillStep, Index, RefreshReport};
use crate::ingest::tagwrite::{self, ApplyOptions, OpResult, NOT_APPLIED};
use crate::ingest::{self, journal, undo, BatchReport, ChangeSummary, CleanOptions, CleanReport, CleanScan, Kind, Op};
use crate::ingest::{EnrichOptions, EnrichReport, NewCover, NewTitles, SongChange, SongsLook, TakenBack};
use crate::model::{Library, Platform, PlaylistFile, RelPath, TagSet, Track};
use crate::playlist::covers;
use crate::{fs, playlist};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// One open library on one device. Hosts keep one `Core` per library root.
pub struct Core {
  pub lib: Library,
  index: Index,
  /// Serialises every write: the core is the single writer of user files on this device.
  write_lock: Mutex<()>,
  app_data_dir: PathBuf,
  /// Where the pre-rebuild JSON tag cache lives, until the first successful refresh removes it.
  legacy_cache_dir: Mutex<Option<PathBuf>>,
  /// The files of the change startup recovery decided on in `open`: the first refresh reads them
  /// again whatever their time and size say, then this is empty.
  recovered: Mutex<Vec<RelPath>>,
}

/// What a host learns at startup.
#[derive(serde::Serialize, Clone, Debug)]
pub struct OpenReport {
  pub device: String,
  pub orphans_removed: Vec<String>,
  pub legacy_cache_removed: bool,
}

impl Core {
  /// Opens the library at `root`: device id from `app_data_dir`, index in `app_data_dir`, orphaned
  /// temp files from interrupted writes cleaned up (journaled). `legacy_cache_dir` is where the
  /// pre-rebuild JSON tag cache lived; it is deleted after the first successful index refresh.
  pub fn open(root: &Path, app_data_dir: &Path, legacy_cache_dir: Option<&Path>) -> Result<(Core, OpenReport)> {
    if !root.is_dir() {
      return Err(Error::NotFound(format!("library folder {}", root.display())));
    }
    let device = fs::device_id(app_data_dir)?;
    let lib = Library {
      root: root.to_path_buf(),
      device: device.clone(),
      platform: Platform::current(),
    };
    // The legacy cache seeds the first refresh, so upgrading does not re-read every file.
    let index = Index::open(app_data_dir, root)?.with_legacy_cache_dir(legacy_cache_dir);
    let recovered = in_flight_paths(&lib);
    let orphans = tagwrite::cleanup_orphans(&lib)?;
    covers::keep_out_of_gallery(&lib);
    let core = Core {
      lib,
      index,
      write_lock: Mutex::new(()),
      app_data_dir: app_data_dir.to_path_buf(),
      legacy_cache_dir: Mutex::new(legacy_cache_dir.map(Path::to_path_buf)),
      recovered: Mutex::new(recovered),
    };
    let report = OpenReport {
      device: device.0,
      orphans_removed: orphans.iter().map(RelPath::to_string).collect(),
      // The cache goes after the first successful refresh (`scan`), not at open.
      legacy_cache_removed: false,
    };
    Ok((core, report))
  }

  /// Where this device's index lives (for diagnostics and "Copy log").
  pub fn index_path(&self) -> PathBuf {
    Index::db_path(&self.app_data_dir, &self.lib.root)
  }

  /// Refresh the index from disk (incremental) and return the UI's track list. The first refresh
  /// after `open` also reads again the files of the change startup recovery decided on: finished
  /// on record after a crash right after its rename, that change can leave a file with the time
  /// and size the index noted for an earlier edit of the same second.
  pub fn scan(&self) -> Result<Vec<Track>> {
    let mut recovered = self.recovered.lock().unwrap_or_else(PoisonError::into_inner);
    self.index.refresh_touched(&self.lib, &recovered)?;
    recovered.clear();
    drop(recovered);
    self.drop_legacy_cache();
    // A sync may have brought the first covers.
    covers::keep_out_of_gallery(&self.lib);
    self.index.tracks(&self.lib)
  }

  /// The track list as the index holds it now: no disk walk, so it answers at once.
  pub fn tracks(&self) -> Result<Vec<Track>> {
    self.index.tracks(&self.lib)
  }

  /// One step of the background read: the details (the year among them) of up to `max` songs whose
  /// row was seeded without opening the file. The host calls it with one cursor per run until `left`
  /// is 0, pausing between steps. The write lock is held while one file is read and never longer, so
  /// an edit waits for one file at most; the index is locked only to write the step down.
  pub fn fill_details(&self, cursor: &mut FillCursor, max: usize) -> Result<FillStep> {
    let mut rows = Vec::new();
    for row in self.index.next_unread(cursor, max)? {
      let guard = self.lock();
      let detail = row.read(&self.lib);
      drop(guard);
      rows.push((row, detail));
    }
    if rows.is_empty() {
      return Ok(FillStep::default());
    }
    self.index.store_details(*cursor, rows)
  }

  /// "Rebuild index": drop and rebuild from the files alone.
  pub fn rebuild_index(&self) -> Result<RefreshReport> {
    let report = self.index.rebuild(&self.lib)?;
    // Every file was read: nothing recovered is left to read again.
    self.recovered.lock().unwrap_or_else(PoisonError::into_inner).clear();
    self.drop_legacy_cache();
    Ok(report)
  }

  /// Every playlist, with the picture the user chose for it.
  pub fn playlists(&self) -> Result<Vec<PlaylistFile>> {
    let mut all = playlist::list(&self.lib.root)?;
    covers::fill(&self.lib.root, &mut all);
    Ok(all)
  }

  /// Tier 1. Writes title + artist (empty = clear) and returns the re-read track.
  pub fn write_tags(&self, abs: &Path, title: &str, artist: &str) -> Result<(Track, BatchReport)> {
    let rel = self.rel(abs)?;
    let changes = TagSet {
      title: Some(title.trim().to_string()),
      artist: Some(artist.trim().to_string()),
      ..TagSet::default()
    };
    // Unchanged values are no change: the file is not rewritten and the call still succeeds.
    let (report, _) = self.run_one(Op::WriteTags {
      rel: rel.clone(),
      changes,
    })?;
    Ok((self.track_at(&rel)?, report))
  }

  /// Tier 1. Moves a file into `<root>/<target_folder>/`, same name; playlists follow in the same batch.
  pub fn move_track(&self, abs: &Path, target_folder: &str) -> Result<(Track, BatchReport)> {
    let rel = self.rel(abs)?;
    let (report, after) = self.run_one(Op::Move {
      rel,
      to_folder: target_folder.to_string(),
    })?;
    let to = after.ok_or_else(|| Error::other("the move did not say where the file went"))?;
    Ok((self.track_at(&to)?, report))
  }

  /// Tier 1. To the bin (desktop recycle bin, Android `_Soundhood/.bin`); playlists follow.
  pub fn delete_track(&self, abs: &Path) -> Result<BatchReport> {
    let rel = self.rel(abs)?;
    Ok(self.run_one(Op::Delete { rel })?.0)
  }

  /// Tier 2. Adds absolute paths (converted to RelPath) to a playlist, creating it if needed.
  pub fn playlist_add(&self, name: &str, abs_paths: &[PathBuf]) -> Result<(PlaylistFile, BatchReport)> {
    let rels = self.rels(abs_paths)?;
    let (report, _) = self.run_one(Op::PlaylistAdd {
      name: name.to_string(),
      rels,
    })?;
    Ok((self.playlist_named(name)?, report))
  }

  pub fn playlist_remove(&self, name: &str, abs_paths: &[PathBuf]) -> Result<(PlaylistFile, BatchReport)> {
    let rels = self.rels(abs_paths)?;
    let (report, _) = self.run_one(Op::PlaylistRemove {
      name: name.to_string(),
      rels,
    })?;
    Ok((self.playlist_named(name)?, report))
  }

  pub fn playlist_create(&self, name: &str) -> Result<(PlaylistFile, BatchReport)> {
    let (report, _) = self.run_one(Op::PlaylistCreate { name: name.to_string() })?;
    Ok((self.playlist_named(name)?, report))
  }

  pub fn playlist_delete(&self, name: &str) -> Result<BatchReport> {
    Ok(self.run_one(Op::PlaylistDelete { name: name.to_string() })?.0)
  }

  /// The one-time "Make playlists from folders" import; never overwrites an existing playlist.
  pub fn playlists_from_folders(&self) -> Result<(Vec<PlaylistFile>, BatchReport)> {
    let (report, _) = self.run_one(Op::PlaylistsFromFolders)?;
    Ok((self.playlists()?, report))
  }

  /// Gives a playlist that is there a cover: a picture, or the default mix again. Always a new file.
  pub fn playlist_cover_set(&self, name: &str, cover: NewCover) -> Result<(PlaylistFile, BatchReport)> {
    // Read before the write too: a cover that was saved never ends in an error because the list could not be read.
    let before = self.playlist_listed(name)?;
    let (report, _) = self.run_one(Op::PlaylistCover {
      name: name.to_string(),
      cover,
    })?;
    let mut now = self.playlist_listed(name).unwrap_or(before);
    covers::fill(&self.lib.root, std::slice::from_mut(&mut now));
    Ok((now, report))
  }

  /// The last change on this device that can still be undone, in plain words.
  pub fn last_change(&self) -> Result<Option<ChangeSummary>> {
    undo::last_change(&self.lib)
  }

  pub fn undo_last(&self) -> Result<BatchReport> {
    let _guard = self.lock();
    let Some(last) = undo::last_change(&self.lib)? else {
      return Err(Error::Refused("Nothing to undo".into()));
    };
    let report = undo::undo_batch(&self.lib, &last.batch)?;
    self.refresh_after(&report)?;
    Ok(report)
  }

  pub fn undo_batch(&self, batch: &str) -> Result<BatchReport> {
    self.undo_batch_with(batch, &|_, _| {})
  }

  /// [`Core::undo_batch`]; for a clean-up or an enrichment, which can be the whole library, `progress` gets
  /// the files done and the files in all.
  pub fn undo_batch_with(&self, batch: &str, progress: &(dyn Fn(usize, usize) + Sync)) -> Result<BatchReport> {
    let _guard = self.lock();
    let report = undo::undo_batch_with(&self.lib, batch, progress)?;
    self.refresh_after(&report)?;
    Ok(report)
  }

  /// "Clean up song files", the look: which extras the files hold, and which titles came from a video. Reads only.
  /// `progress` gets the files done and the files in all; `stop` is asked before each file.
  pub fn clean_scan(
    &self,
    progress: &(dyn Fn(usize, usize) + Sync),
    stop: &(dyn Fn() -> bool + Sync),
  ) -> Result<CleanScan> {
    ingest::scan_extras(&self.lib, progress, stop)
  }

  /// Tier 1, the whole library as one batch: takes the extras of the chosen kinds out of the files
  /// that have them and writes the ticked titles. Holds the write lock for the whole run.
  pub fn clean_run(
    &self,
    opts: &CleanOptions,
    progress: &(dyn Fn(usize, usize) + Sync),
    stop: &(dyn Fn() -> bool + Sync),
  ) -> Result<CleanReport> {
    let _guard = self.lock();
    let report = ingest::clean_library(&self.lib, opts, progress, stop)?;
    // The files are cleaned and on record whatever the index says: its trouble must not lose the
    // report (and with it Undo). The next scan reads the changed files again by their time.
    let _ = self.refresh_after(&report.report);
    Ok(report)
  }

  /// Tier 1, one batch: the songs a download has just brought get the titles and artists they are certain to have. To
  /// be called with exactly its files, once the program that wrote them has ended. Nothing certain, or no song, is no
  /// change and no error. `unsure` names the songs that may be by somebody else than their tag says.
  pub fn correct_new_titles(&self, files: &[RelPath]) -> Result<NewTitles> {
    let _guard = self.lock();
    let others = self.index.artists_besides(files)?;
    let changes = ingest::new_titles(&self.lib, files, &others)?;
    let mut out = NewTitles::default();
    if !changes.is_empty() {
      // The songs are new: their date added is that of the files as they came, not of the corrected ones.
      let _ = self.index.refresh(&self.lib);
      out = ingest::correct_new_titles(&self.lib, &changes);
      // As for a clean-up: the index's trouble must not lose the report.
      let _ = self.refresh_after(&out.report);
    }
    // Said of the songs as they are now; what cannot be read for it must not lose the report either.
    out.unsure = ingest::unsure_titles(&self.lib, files, &others).unwrap_or_default();
    Ok(out)
  }

  /// The newest clean-up with files that can still be put back, if any: this device's own first.
  pub fn last_clean(&self) -> Result<Option<ChangeSummary>> {
    ingest::last_clean(&self.lib)
  }

  /// "Enrich songs", the look: what the songs (the whole library, or `only` these) say about themselves, and the title
  /// and artist they may have instead. Reads only.
  pub fn look_at_songs(
    &self,
    only: Option<&[RelPath]>,
    progress: &(dyn Fn(usize, usize) + Sync),
    stop: &(dyn Fn() -> bool + Sync),
  ) -> Result<SongsLook> {
    let others = || self.index.artists_besides(only.unwrap_or_default());
    ingest::look_at_songs(&self.lib, only, &others, progress, stop)
  }

  /// "Enrich songs", the writes: years and albums into the files, lyrics beside them, as one batch. Holds
  /// the write lock for the whole run.
  pub fn enrich(
    &self,
    songs: &[SongChange],
    opts: &EnrichOptions,
    progress: &(dyn Fn(usize, usize) + Sync),
    stop: &(dyn Fn() -> bool + Sync),
  ) -> Result<EnrichReport> {
    let _guard = self.lock();
    let report = ingest::enrich_songs(&self.lib, songs, opts, progress, stop)?;
    // As for a clean-up: the index's trouble must not lose the report.
    let _ = self.refresh_after(&report.report);
    Ok(report)
  }

  /// The newest enrichment of this device with songs that can still be put back, if any.
  pub fn last_enrich(&self) -> Result<Option<ChangeSummary>> {
    ingest::last_enrich(&self.lib)
  }

  /// The songs whose enrichment the user took back on this device: nothing enriches them by itself again.
  pub fn enrichments_taken_back(&self) -> Result<TakenBack> {
    ingest::enrichments_taken_back(&self.lib)
  }

  /// Runs the bundled fixture checks through this build ("Run self-test"). `scratch_dir` must be
  /// app-writable: the phone cannot write to the system temp dir, so the host passes its cache dir.
  pub fn self_test(scratch_dir: &Path) -> SelfTestReport {
    let lines = crate::fixtures::self_test_lines_in(scratch_dir);
    let failed = lines.iter().filter(|(ok, _)| !ok).count();
    SelfTestReport {
      passed: lines.len() - failed,
      failed,
      lines: lines
        .into_iter()
        .map(|(ok, l)| format!("{} {l}", if ok { "PASS" } else { "FAIL" }))
        .collect(),
    }
  }

  pub fn rel(&self, abs: &Path) -> Result<RelPath> {
    self.lib.rel(abs)
  }

  fn rels(&self, abs_paths: &[PathBuf]) -> Result<Vec<RelPath>> {
    abs_paths.iter().map(|p| self.rel(p)).collect()
  }

  fn lock(&self) -> MutexGuard<'_, ()> {
    // A panic in another write cannot leave a half-applied state the lock protects (every write
    // is journaled), so a poisoned lock is still usable.
    self.write_lock.lock().unwrap_or_else(PoisonError::into_inner)
  }

  /// One op as its own batch, under the write lock, with the index refreshed after a change. The
  /// op's skip or failure becomes the call's `Err` with its reason ("file in use", "read-only
  /// file", "<name> already exists in <folder>", ...); "nothing to change" is success.
  fn run_one(&self, op: Op) -> Result<(BatchReport, Option<RelPath>)> {
    let _guard = self.lock();
    let (report, mut results) = tagwrite::apply_detailed(&self.lib, vec![op], &ApplyOptions::default());
    self.refresh_after(&report)?;
    match results.pop() {
      Some(OpResult::Done(path_after)) => Ok((report, path_after)),
      Some(OpResult::NoChange) | None => Ok((report, None)),
      Some(OpResult::Skipped(err)) | Some(OpResult::Failed(err)) => Err(err),
    }
  }

  /// Any applied change refreshes the index (incremental), and every file the batch's report names
  /// (before and after) is read again even when its mtime and size match the index: a tag rewrite can
  /// keep the size, and an edit and its undo can land in the same second.
  fn refresh_after(&self, report: &BatchReport) -> Result<()> {
    if report.applied.is_empty() {
      return Ok(());
    }
    let touched: Vec<RelPath> = report
      .applied
      .iter()
      .flat_map(|a| [a.path_before.as_deref(), a.path_after.as_deref()])
      .flatten()
      .filter_map(|p| RelPath::new(p).ok())
      .collect();
    // Only a playlist's cover: no song changed, and the whole library need not be walked for it.
    if touched.is_empty() {
      return Ok(());
    }
    self.index.refresh_touched(&self.lib, &touched)?;
    Ok(())
  }

  /// The UI's track for `rel`, from the freshly refreshed index.
  fn track_at(&self, rel: &RelPath) -> Result<Track> {
    self
      .index
      .track(&self.lib, rel)?
      .ok_or_else(|| Error::NotFound(rel.to_string()))
  }

  /// The playlist the UI asked for by name, in any case or Unicode form, as the write path found it
  /// ([`playlist::on_disk_name`]); a legacy `.m3u` of that name is found too.
  fn playlist_named(&self, name: &str) -> Result<PlaylistFile> {
    let clean = playlist::sanitize_name(name)?;
    let on_disk = playlist::on_disk_name(&self.lib.root, &clean)?;
    let mut found = match playlist::read(&self.lib.root, &on_disk) {
      Err(Error::NotFound(missing)) => playlist::list(&self.lib.root)?
        .into_iter()
        .find(|p| playlist::same_name(&p.name, &clean))
        .ok_or(Error::NotFound(missing)),
      other => other,
    }?;
    covers::fill(&self.lib.root, std::slice::from_mut(&mut found));
    Ok(found)
  }

  /// The playlist of this name as [`Core::playlists`] lists it, whoever wrote it; its cover is not filled in.
  fn playlist_listed(&self, name: &str) -> Result<PlaylistFile> {
    let mut like = playlist::list_named(&self.lib.root, name)?;
    let at = like.iter().position(|p| p.name == name).unwrap_or(0);
    if like.is_empty() {
      return Err(Error::NotFound(format!("No playlist named {name}")));
    }
    Ok(like.swap_remove(at))
  }

  /// Removes the pre-rebuild JSON tag cache once, after a successful refresh. A failure to remove
  /// it is retried after the next refresh; it never fails the scan.
  fn drop_legacy_cache(&self) {
    let mut pending = self.legacy_cache_dir.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(dir) = pending.as_ref() {
      if index::remove_legacy_json_cache(dir, &self.lib.root).is_ok() {
        *pending = None;
      }
    }
  }
}

/// The files of the change startup recovery is about to decide on: this device's last entry, when
/// a crash left it open (not committed, not closed as not applied), the same entry recovery looks
/// at. Whether recovery finishes it or closes it, its files are read again by the first refresh,
/// which only costs a re-read. Read before recovery runs and never written; a journal that cannot
/// be read gives none (recovery then leaves the entry for the next start too).
fn in_flight_paths(lib: &Library) -> Vec<RelPath> {
  let Ok(entries) = journal::read_device(&lib.root, &lib.device) else {
    return Vec::new();
  };
  match entries.into_iter().rev().find(|e| e.kind != Kind::Cleanup) {
    Some(e) if !e.committed && !e.note.as_deref().is_some_and(|n| n.starts_with(NOT_APPLIED)) => {
      [e.path_before, e.path_after].into_iter().flatten().collect()
    }
    _ => Vec::new(),
  }
}

#[derive(serde::Serialize, Clone, Debug, Default)]
pub struct SelfTestReport {
  pub passed: usize,
  pub failed: usize,
  pub lines: Vec<String>,
}
