//! Sidecar manager against fake releases (`core/fixtures/http`) served from 127.0.0.1.
#![cfg(all(feature = "sidecars", not(target_os = "android")))]

use soundhood_core::sidecars::{self, Asset, Progress, Tool};
use soundhood_core::Error;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

const YTDLP_OK: &str = "2099.12.31";

fn fixture_root() -> PathBuf {
  Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures").join("http")
}

/// A minimal HTTP/1.1 file server over `root`: GET only, 404 for anything missing, one request
/// per connection. Returns the base URL and a request counter.
fn serve(root: PathBuf) -> (String, Arc<AtomicUsize>) {
  let listener = TcpListener::bind("127.0.0.1:0").unwrap();
  let base = format!("http://{}", listener.local_addr().unwrap());
  let hits = Arc::new(AtomicUsize::new(0));
  let counter = hits.clone();
  std::thread::spawn(move || {
    for stream in listener.incoming() {
      let Ok(mut stream) = stream else { continue };
      counter.fetch_add(1, Ordering::SeqCst);
      let mut reader = BufReader::new(stream.try_clone().unwrap());
      let mut request_line = String::new();
      let _ = reader.read_line(&mut request_line);
      loop {
        let mut header = String::new();
        if reader.read_line(&mut header).unwrap_or(0) == 0 || header == "\r\n" {
          break;
        }
      }
      let path = request_line.split_whitespace().nth(1).unwrap_or("/");
      let file = (!path.contains("..")).then(|| root.join(path.trim_start_matches('/')));
      let body = file.filter(|f| f.is_file()).and_then(|f| std::fs::read(f).ok());
      let (status, body) = match body {
        Some(b) => ("200 OK", b),
        None => ("404 Not Found", b"not found".to_vec()),
      };
      let head = format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
      );
      let _ = stream.write_all(head.as_bytes());
      let _ = stream.write_all(&body);
    }
  });
  (base, hits)
}

fn copy_tree(from: &Path, to: &Path) {
  for entry in std::fs::read_dir(from).unwrap() {
    let entry = entry.unwrap();
    let dest = to.join(entry.file_name());
    if entry.file_type().unwrap().is_dir() {
      std::fs::create_dir_all(&dest).unwrap();
      copy_tree(&entry.path(), &dest);
    } else {
      std::fs::copy(entry.path(), &dest).unwrap();
    }
  }
}

fn ytdlp(version: &str) -> Asset {
  Asset {
    tool: Tool::YtDlp,
    version: version.into(),
    name: "yt-dlp.exe".into(),
    install_name: "yt-dlp-x86_64-pc-windows-msvc.exe".into(),
    pinned_sha256: None,
    unpack: Vec::new(),
  }
}

fn release_file(version: &str, name: &str) -> PathBuf {
  fixture_root()
    .join("yt-dlp/yt-dlp/releases/download")
    .join(version)
    .join(name)
}

fn dir_names(dir: &Path) -> Vec<String> {
  let mut names: Vec<String> = std::fs::read_dir(dir)
    .unwrap()
    .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
    .collect();
  names.sort();
  names
}

#[test]
fn good_ytdlp_file_verifies_and_installs() {
  let (base, _) = serve(fixture_root());
  let dest = tempfile::tempdir().unwrap();
  let report = sidecars::fetch(&ytdlp(YTDLP_OK), dest.path(), Some(&base)).unwrap();
  assert_eq!(report.expected_sha256, report.actual_sha256);
  assert_eq!(
    report.expected_sha256,
    "b95026a93c5988bb4f5fd059010e38880355264f73b42c153a3e9b870444b3cf"
  );
  assert_eq!(report.path, dest.path().join("yt-dlp-x86_64-pc-windows-msvc.exe"));
  assert_eq!(
    std::fs::read(&report.path).unwrap(),
    std::fs::read(release_file(YTDLP_OK, "yt-dlp.exe")).unwrap()
  );
  assert!(report.log.iter().any(|l| l.starts_with("expected sha256 b95026a9")));
  assert!(report.log.iter().any(|l| l.starts_with("actual   sha256 b95026a9")));
  // Only the installed file remains: the temp download was renamed, not copied.
  assert_eq!(dir_names(dest.path()), ["yt-dlp-x86_64-pc-windows-msvc.exe"]);
}

#[test]
fn deno_zip_with_powershell_checksum_is_verified_and_extracted() {
  let (base, _) = serve(fixture_root());
  let dest = tempfile::tempdir().unwrap();
  let asset = Asset {
    tool: Tool::Deno,
    version: "9.9.9".into(),
    name: "deno-x86_64-pc-windows-msvc.zip".into(),
    install_name: "deno-x86_64-pc-windows-msvc.exe".into(),
    pinned_sha256: None,
    unpack: Vec::new(),
  };
  let report = sidecars::fetch(&asset, dest.path(), Some(&base)).unwrap();
  assert_eq!(report.expected_sha256, report.actual_sha256);
  let body = std::fs::read_to_string(&report.path).unwrap();
  assert!(body.starts_with("Not a real deno.exe 9.9.9"), "{body}");
  assert_eq!(dir_names(dest.path()), ["deno-x86_64-pc-windows-msvc.exe"]);
}

#[test]
fn deno_zip_with_coreutils_checksum_is_verified_and_extracted() {
  let (base, _) = serve(fixture_root());
  let dest = tempfile::tempdir().unwrap();
  let asset = Asset {
    tool: Tool::Deno,
    version: "9.9.9".into(),
    name: "deno-x86_64-unknown-linux-gnu.zip".into(),
    install_name: "deno".into(),
    pinned_sha256: None,
    unpack: Vec::new(),
  };
  let report = sidecars::fetch(&asset, dest.path(), Some(&base)).unwrap();
  assert!(std::fs::read_to_string(&report.path)
    .unwrap()
    .starts_with("Not a real deno 9.9.9"));
}

#[test]
fn tampered_byte_refuses_and_keeps_the_installed_file() {
  let served = tempfile::tempdir().unwrap();
  copy_tree(&fixture_root(), served.path());
  let asset_file = served
    .path()
    .join("yt-dlp/yt-dlp/releases/download")
    .join(YTDLP_OK)
    .join("yt-dlp.exe");
  let mut bytes = std::fs::read(&asset_file).unwrap();
  bytes[0] ^= 0x01;
  std::fs::write(&asset_file, bytes).unwrap();
  let (base, _) = serve(served.path().to_path_buf());

  let dest = tempfile::tempdir().unwrap();
  let installed = dest.path().join("yt-dlp-x86_64-pc-windows-msvc.exe");
  std::fs::write(&installed, b"the working older copy").unwrap();
  let err = sidecars::fetch(&ytdlp(YTDLP_OK), dest.path(), Some(&base)).unwrap_err();
  assert!(
    matches!(&err, Error::Refused(m) if m.contains("checksum mismatch")),
    "{err}"
  );
  assert_eq!(std::fs::read(&installed).unwrap(), b"the working older copy");
  assert_eq!(dir_names(dest.path()), ["yt-dlp-x86_64-pc-windows-msvc.exe"]);
}

#[test]
fn missing_checksum_file_refuses_before_downloading() {
  let served = tempfile::tempdir().unwrap();
  copy_tree(&fixture_root(), served.path());
  std::fs::remove_file(
    served
      .path()
      .join("yt-dlp/yt-dlp/releases/download")
      .join(YTDLP_OK)
      .join("SHA2-256SUMS"),
  )
  .unwrap();
  let (base, hits) = serve(served.path().to_path_buf());

  let dest = tempfile::tempdir().unwrap();
  let err = sidecars::fetch(&ytdlp(YTDLP_OK), dest.path(), Some(&base)).unwrap_err();
  assert!(
    matches!(&err, Error::Refused(m) if m.contains("no published checksum")),
    "{err}"
  );
  assert_eq!(hits.load(Ordering::SeqCst), 1, "only the checksum was requested");
  assert!(dir_names(dest.path()).is_empty());
}

#[test]
fn checksum_file_without_the_asset_refuses() {
  let served = tempfile::tempdir().unwrap();
  copy_tree(&fixture_root(), served.path());
  let sums = served
    .path()
    .join("yt-dlp/yt-dlp/releases/download")
    .join(YTDLP_OK)
    .join("SHA2-256SUMS");
  let text = std::fs::read_to_string(&sums).unwrap();
  let kept: String = text
    .lines()
    .filter(|l| !l.ends_with(" yt-dlp.exe"))
    .map(|l| format!("{l}\n"))
    .collect();
  std::fs::write(&sums, kept).unwrap();
  let (base, _) = serve(served.path().to_path_buf());

  let dest = tempfile::tempdir().unwrap();
  let err = sidecars::fetch(&ytdlp(YTDLP_OK), dest.path(), Some(&base)).unwrap_err();
  assert!(
    matches!(&err, Error::Refused(m) if m.contains("lists no SHA-256")),
    "{err}"
  );
  assert!(dir_names(dest.path()).is_empty());
}

#[test]
fn downgrade_below_the_pinned_minimum_refuses_without_network() {
  let (base, hits) = serve(fixture_root());
  let dest = tempfile::tempdir().unwrap();
  let err = sidecars::fetch(&ytdlp("2020.01.01"), dest.path(), Some(&base)).unwrap_err();
  assert!(
    matches!(&err, Error::Refused(m) if m.contains("older than the minimum")),
    "{err}"
  );
  assert_eq!(hits.load(Ordering::SeqCst), 0);
  assert!(dir_names(dest.path()).is_empty());
}

#[test]
fn published_checksum_that_disagrees_with_the_pin_refuses() {
  let (base, _) = serve(fixture_root());
  let dest = tempfile::tempdir().unwrap();
  let asset = Asset {
    pinned_sha256: Some("0".repeat(64)),
    ..ytdlp(YTDLP_OK)
  };
  let err = sidecars::fetch(&asset, dest.path(), Some(&base)).unwrap_err();
  assert!(
    matches!(&err, Error::Refused(m) if m.contains("differs from the pinned")),
    "{err}"
  );
  assert!(dir_names(dest.path()).is_empty());
}

const FFMPEG_TAG: &str = "autobuild-2099-12-31-00-00";

/// The fake FFmpeg-Builds asset `name` (in `core/fixtures/http`), taking `files` out of its
/// `<stem>/bin/`, installed with `main` last.
fn ffmpeg(name: &str, files: &[&str], main: &str) -> Asset {
  let stem = name.trim_end_matches(".zip").trim_end_matches(".tar.xz");
  Asset {
    tool: Tool::Ffmpeg,
    version: FFMPEG_TAG.into(),
    name: name.into(),
    install_name: main.into(),
    pinned_sha256: None,
    unpack: files.iter().map(|f| format!("{stem}/bin/{f}")).collect(),
  }
}

const WIN_FILES: [&str; 4] = ["ffmpeg.exe", "ffprobe.exe", "avcodec-99.dll", "avutil-99.dll"];

fn win_ffmpeg() -> Asset {
  ffmpeg("ffmpeg-test-win64-lgpl-shared.zip", &WIN_FILES, "ffmpeg.exe")
}

fn linux_ffmpeg(name: &str) -> Asset {
  ffmpeg(name, &["ffmpeg", "ffprobe"], "ffmpeg")
}

fn ffmpeg_release(name: &str) -> PathBuf {
  fixture_root()
    .join("FFmpeg-Builds/FFmpeg-Builds/releases/download")
    .join(FFMPEG_TAG)
    .join(name)
}

#[test]
fn ffmpeg_url_is_the_release_of_ffmpeg_builds() {
  let a = Asset::ffmpeg_pinned("x86_64-pc-windows-msvc").unwrap();
  assert_eq!(
    a.asset_url(sidecars::RELEASES_BASE),
    "https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases/download/autobuild-2026-11-30-12-45/ffmpeg-n8.1.3-1018-g945159fc5b-win64-lgpl-shared-8.1.zip"
  );
  assert_eq!(
    a.checksum_url(sidecars::RELEASES_BASE),
    "https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases/download/autobuild-2026-11-30-12-45/checksums.sha256"
  );
  assert_eq!(a.install_name, "ffmpeg.exe");
  assert!(a.pinned_sha256.is_some());
  assert_eq!(
    a.unpack[0],
    "ffmpeg-n8.1.3-1018-g945159fc5b-win64-lgpl-shared-8.1/bin/ffmpeg.exe"
  );
  let l = Asset::ffmpeg_pinned("x86_64-unknown-linux-gnu").unwrap();
  assert_eq!(l.install_name, "ffmpeg");
  assert_eq!(l.unpack.len(), 2);
  for other in [
    "aarch64-unknown-linux-gnu",
    "aarch64-apple-darwin",
    "x86_64-apple-darwin",
  ] {
    assert!(
      matches!(Asset::ffmpeg_pinned(other), Err(Error::NotFound(_))),
      "{other}"
    );
  }
}

#[test]
fn ffmpeg_zip_installs_only_the_programs_and_their_libraries() {
  let (base, _) = serve(fixture_root());
  let dest = tempfile::tempdir().unwrap();
  let report = sidecars::fetch(&win_ffmpeg(), dest.path(), Some(&base)).unwrap();
  assert_eq!(report.tool, Tool::Ffmpeg);
  assert_eq!(report.expected_sha256, report.actual_sha256);
  assert_eq!(report.path, dest.path().join("ffmpeg.exe"));
  assert_eq!(
    report.bytes,
    std::fs::metadata(ffmpeg_release("ffmpeg-test-win64-lgpl-shared.zip"))
      .unwrap()
      .len()
  );
  // No ffplay, licence, import library, preset or temp file: what the pin names, side by side.
  assert_eq!(
    dir_names(dest.path()),
    ["avcodec-99.dll", "avutil-99.dll", "ffmpeg.exe", "ffprobe.exe"]
  );
  assert_eq!(
    std::fs::read_to_string(dest.path().join("ffprobe.exe")).unwrap(),
    "Not a real ffprobe.exe 9.9\n"
  );
  assert!(report
    .log
    .iter()
    .any(|l| l.starts_with("took ffmpeg.exe, ffprobe.exe, avcodec-99.dll")));
}

#[test]
fn ffmpeg_tar_xz_installs_the_two_programs() {
  let (base, _) = serve(fixture_root());
  let dest = tempfile::tempdir().unwrap();
  let asset = linux_ffmpeg("ffmpeg-test-linux64-lgpl.tar.xz");
  let report = sidecars::fetch(&asset, dest.path(), Some(&base)).unwrap();
  assert_eq!(report.path, dest.path().join("ffmpeg"));
  assert_eq!(dir_names(dest.path()), ["ffmpeg", "ffprobe"]);
  assert_eq!(
    std::fs::read_to_string(dest.path().join("ffmpeg")).unwrap(),
    "Not a real ffmpeg 9.9\n"
  );
  #[cfg(unix)]
  {
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(dest.path().join("ffprobe"))
      .unwrap()
      .permissions()
      .mode();
    assert_eq!(mode & 0o777, 0o755);
  }
}

#[test]
fn ffmpeg_fetched_again_replaces_every_file() {
  let (base, _) = serve(fixture_root());
  let dest = tempfile::tempdir().unwrap();
  for name in WIN_FILES {
    std::fs::write(dest.path().join(name), b"an older copy").unwrap();
  }
  sidecars::fetch(&win_ffmpeg(), dest.path(), Some(&base)).unwrap();
  for name in WIN_FILES {
    assert_ne!(
      std::fs::read(dest.path().join(name)).unwrap(),
      b"an older copy",
      "{name}"
    );
  }
}

#[test]
fn ffmpeg_progress_goes_through_download_then_unpack() {
  let (base, _) = serve(fixture_root());
  let dest = tempfile::tempdir().unwrap();
  for asset in [win_ffmpeg(), linux_ffmpeg("ffmpeg-test-linux64-lgpl.tar.xz")] {
    let seen = std::sync::Mutex::new(Vec::new());
    let size = std::fs::metadata(ffmpeg_release(&asset.name)).unwrap().len();
    sidecars::fetch_watched(
      &asset,
      dest.path(),
      Some(&base),
      &|p| seen.lock().unwrap().push(p),
      &|| false,
    )
    .unwrap();
    let seen = seen.into_inner().unwrap();
    assert_eq!(
      seen.first(),
      Some(&Progress::Download { done: 0, total: size }),
      "{}",
      asset.name
    );
    assert!(
      seen.contains(&Progress::Download {
        done: size,
        total: size
      }),
      "{}",
      asset.name
    );
    let unpacking = seen.iter().position(|p| matches!(p, Progress::Unpack { .. })).unwrap();
    assert!(seen[unpacking..]
      .iter()
      .all(|p| matches!(p, Progress::Unpack { done, total } if done <= total)));
  }
}

#[test]
fn ffmpeg_stopped_installs_nothing_and_keeps_what_was_there() {
  let (base, _) = serve(fixture_root());
  let dest = tempfile::tempdir().unwrap();
  std::fs::write(dest.path().join("ffmpeg.exe"), b"the working older copy").unwrap();
  for (asset, at_unpack) in [
    (win_ffmpeg(), false),
    (linux_ffmpeg("ffmpeg-test-linux64-lgpl.tar.xz"), true),
  ] {
    // Stopped once the download has begun, or once the archive is being taken apart.
    let begun = std::sync::atomic::AtomicBool::new(false);
    let err = sidecars::fetch_watched(
      &asset,
      dest.path(),
      Some(&base),
      &|p| {
        if matches!(p, Progress::Unpack { .. }) || !at_unpack {
          begun.store(true, Ordering::SeqCst);
        }
      },
      &|| begun.load(Ordering::SeqCst),
    )
    .unwrap_err();
    assert!(
      matches!(&err, Error::Refused(m) if m == sidecars::STOPPED),
      "{}: {err}",
      asset.name
    );
    assert_eq!(dir_names(dest.path()), ["ffmpeg.exe"]);
    assert_eq!(
      std::fs::read(dest.path().join("ffmpeg.exe")).unwrap(),
      b"the working older copy"
    );
  }
}

#[test]
fn ffmpeg_tampered_archive_refuses_and_keeps_the_installed_set() {
  let served = tempfile::tempdir().unwrap();
  copy_tree(&fixture_root(), served.path());
  let zip = served
    .path()
    .join("FFmpeg-Builds/FFmpeg-Builds/releases/download")
    .join(FFMPEG_TAG)
    .join("ffmpeg-test-win64-lgpl-shared.zip");
  let mut bytes = std::fs::read(&zip).unwrap();
  let at = bytes.len() / 2;
  bytes[at] ^= 0x01;
  std::fs::write(&zip, bytes).unwrap();
  let (base, _) = serve(served.path().to_path_buf());

  let dest = tempfile::tempdir().unwrap();
  for name in WIN_FILES {
    std::fs::write(dest.path().join(name), b"the working older copy").unwrap();
  }
  let err = sidecars::fetch(&win_ffmpeg(), dest.path(), Some(&base)).unwrap_err();
  assert!(
    matches!(&err, Error::Refused(m) if m.contains("checksum mismatch")),
    "{err}"
  );
  let mut kept = WIN_FILES.to_vec();
  kept.sort();
  assert_eq!(dir_names(dest.path()), kept);
  for name in WIN_FILES {
    assert_eq!(
      std::fs::read(dest.path().join(name)).unwrap(),
      b"the working older copy"
    );
  }
}

#[test]
fn ffmpeg_pin_that_differs_from_the_published_checksum_refuses_before_downloading() {
  let (base, hits) = serve(fixture_root());
  let dest = tempfile::tempdir().unwrap();
  let asset = Asset {
    pinned_sha256: Some("0".repeat(64)),
    ..win_ffmpeg()
  };
  let err = sidecars::fetch(&asset, dest.path(), Some(&base)).unwrap_err();
  assert!(
    matches!(&err, Error::Refused(m) if m.contains("differs from the pinned")),
    "{err}"
  );
  assert_eq!(hits.load(Ordering::SeqCst), 1, "only checksums.sha256 was asked for");
  assert!(dir_names(dest.path()).is_empty());
}

#[test]
fn ffmpeg_member_that_is_not_there_installs_nothing() {
  let (base, _) = serve(fixture_root());
  let dest = tempfile::tempdir().unwrap();
  for (asset, missing) in [
    (
      ffmpeg(
        "ffmpeg-test-win64-lgpl-shared.zip",
        &["ffmpeg.exe", "ffprobe.exe", "swscale-99.dll"],
        "ffmpeg.exe",
      ),
      "swscale-99.dll",
    ),
    (
      ffmpeg(
        "ffmpeg-test-linux64-lgpl.tar.xz",
        &["ffmpeg", "ffprobe", "ffserver"],
        "ffmpeg",
      ),
      "ffserver",
    ),
  ] {
    let err = sidecars::fetch(&asset, dest.path(), Some(&base)).unwrap_err();
    assert!(matches!(&err, Error::NotFound(m) if m.contains(missing)), "{err}");
    assert!(dir_names(dest.path()).is_empty());
  }
}

#[test]
fn ffmpeg_tar_with_a_member_twice_or_as_a_link_refuses() {
  let (base, _) = serve(fixture_root());
  let dest = tempfile::tempdir().unwrap();
  for (name, why) in [
    ("ffmpeg-twice-linux64-lgpl.tar.xz", "bin/ffmpeg twice"),
    (
      "ffmpeg-link-linux64-lgpl.tar.xz",
      "bin/ffprobe as something other than a file",
    ),
  ] {
    let err = sidecars::fetch(&linux_ffmpeg(name), dest.path(), Some(&base)).unwrap_err();
    assert!(matches!(&err, Error::Refused(m) if m.contains(why)), "{err}");
    assert!(dir_names(dest.path()).is_empty());
  }
}

#[test]
fn ffmpeg_list_that_does_not_name_the_program_refuses_without_network() {
  let (base, hits) = serve(fixture_root());
  let dest = tempfile::tempdir().unwrap();
  for asset in [
    ffmpeg("ffmpeg-test-win64-lgpl-shared.zip", &["ffprobe.exe"], "ffmpeg.exe"),
    ffmpeg(
      "ffmpeg-test-win64-lgpl-shared.zip",
      &["ffmpeg.exe", "FFMPEG.EXE"],
      "ffmpeg.exe",
    ),
    Asset {
      unpack: vec!["../bin/ffmpeg.exe".into()],
      ..win_ffmpeg()
    },
  ] {
    let err = sidecars::fetch(&asset, dest.path(), Some(&base)).unwrap_err();
    assert!(matches!(err, Error::Refused(_)), "{err}");
  }
  assert_eq!(hits.load(Ordering::SeqCst), 0);
  assert!(dir_names(dest.path()).is_empty());
}
