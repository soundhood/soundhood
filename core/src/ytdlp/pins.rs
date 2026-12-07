//! Pinned sidecar releases for the desktop sidecar manager (build brief 1.5).
//!
//! The pin table is a floor, not a ceiling: `MIN_YTDLP_VERSION` is the oldest yt-dlp the manager
//! accepts, the bootstrap hashes cover the first fetch, and "Update helper" may fetch any newer
//! yt-dlp release as long as that release's own `SHA2-256SUMS` verifies. Deno is pinned to one
//! release (its hash rarely changes) and verified against both the pin and its `.sha256sum` file.
//!
//! ffmpeg is pinned to one archive per desktop system, from one release of FFmpeg-Builds, checked
//! against both the pin and the release's `checksums.sha256`. The app fetches it only when the user
//! asks (Settings, YouTube, or a download that needs it), never by itself.
//!
//! Sources (read 2026-10-27 where no other day is named):
//! - https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest (tag 2026.11.23, read 2026-12-03)
//! - https://github.com/yt-dlp/yt-dlp/releases/download/2026.11.23/SHA2-256SUMS (read 2026-12-03)
//! - https://api.github.com/repos/denoland/deno/releases/latest (tag v2.9.8)
//! - https://github.com/denoland/deno/releases/download/v2.9.8/deno-<triple>.zip.sha256sum
//! - https://api.github.com/repos/FFmpeg-Builds/FFmpeg-Builds/releases/tags/autobuild-2026-11-30-12-45
//!   (read 2026-12-06; the project moved there from BtbN/FFmpeg-Builds, whose URLs now redirect)
//! - https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases/download/autobuild-2026-11-30-12-45/checksums.sha256
//!   (read 2026-12-06; both pinned archives were downloaded that day and hashed to these values)

/// Oldest yt-dlp the sidecar manager installs. Older executables are MITM-vulnerable (the
/// 2026.10.21 advisory) and miss current YouTube fixes; the manager refuses them.
pub const MIN_YTDLP_VERSION: &str = "2026.10.26";

/// The yt-dlp release fetched on first enable.
pub const YTDLP_BOOTSTRAP_VERSION: &str = "2026.11.23";

/// The deno release used as yt-dlp's JavaScript runtime on desktop.
pub const DENO_VERSION: &str = "2.9.8";

/// One pinned release asset for one target triple.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PinnedAsset {
  pub triple: &'static str,
  /// Release asset file name.
  pub name: &'static str,
  /// Lower-case hex SHA-256 of the asset as published.
  pub sha256: &'static str,
  /// Lower-case hex SHA-256 of the executable an archive asset installs (the `deno` / `deno.exe`
  /// inside a deno zip), so a bundled copy can be checked byte for byte, not only by what its
  /// `--version` says. `None` where the asset is the executable itself (yt-dlp): `sha256` is the
  /// executable's hash then. See [`PinnedAsset::installed_sha256`].
  pub exe_sha256: Option<&'static str>,
}

impl PinnedAsset {
  /// The SHA-256 the installed executable must have: `exe_sha256` for an archive, else `sha256`.
  pub fn installed_sha256(&self) -> &'static str {
    self.exe_sha256.unwrap_or(self.sha256)
  }
}

/// Standalone yt-dlp executables of `YTDLP_BOOTSTRAP_VERSION` (no Python needed).
/// `yt-dlp_macos` is a universal binary, so both macOS triples use it.
pub const YTDLP_BOOTSTRAP: &[PinnedAsset] = &[
  PinnedAsset {
    triple: "x86_64-pc-windows-msvc",
    name: "yt-dlp.exe",
    sha256: "622ed48023cac1daa52a3bf3a6ac38f03514de214b5f0fa069389fd0f6d17e5c",
    exe_sha256: None,
  },
  PinnedAsset {
    triple: "aarch64-pc-windows-msvc",
    name: "yt-dlp_arm64.exe",
    sha256: "9bb324203d02970b70dab6c9f6a48bd5ff185db7859d562cdacd1dc655ccb72a",
    exe_sha256: None,
  },
  PinnedAsset {
    triple: "x86_64-unknown-linux-gnu",
    name: "yt-dlp_linux",
    sha256: "249ddb058234276bc449b9cd9492aad9f133bda5923c61a9e39983ae114ef17d",
    exe_sha256: None,
  },
  PinnedAsset {
    triple: "aarch64-unknown-linux-gnu",
    name: "yt-dlp_linux_aarch64",
    sha256: "fb847a2e4a9ddc8cf5fcfb4bb7f42ba8969ecf72068def0278074f9d300bd13c",
    exe_sha256: None,
  },
  PinnedAsset {
    triple: "x86_64-apple-darwin",
    name: "yt-dlp_macos",
    sha256: "57654854886d0398a798895aadf5173e2749fbb5e249b9f3728022ab376e11fb",
    exe_sha256: None,
  },
  PinnedAsset {
    triple: "aarch64-apple-darwin",
    name: "yt-dlp_macos",
    sha256: "57654854886d0398a798895aadf5173e2749fbb5e249b9f3728022ab376e11fb",
    exe_sha256: None,
  },
];

/// Deno `DENO_VERSION` release zips (each holds a single `deno` / `deno.exe`). `exe_sha256` is
/// that executable's hash, measured 2026-10-28 from each zip after the zip matched `sha256` (the
/// x86_64 Windows value also by two Phase 0 reviewers, from the bundled sidecar).
pub const DENO: &[PinnedAsset] = &[
  PinnedAsset {
    triple: "x86_64-pc-windows-msvc",
    name: "deno-x86_64-pc-windows-msvc.zip",
    sha256: "cba84b26e0df5ae7f74fc66b86a95b866872a86292ebd84fa1e959927edd93bf",
    exe_sha256: Some("924397800533d3eb0ed0c889b20ad70e18b970d93acd8135bc043f425e528266"),
  },
  PinnedAsset {
    triple: "aarch64-pc-windows-msvc",
    name: "deno-aarch64-pc-windows-msvc.zip",
    sha256: "b413b92b735b50c198e8fe3b85af1aa50e29d5f72e229aab701d132286e14cef",
    exe_sha256: Some("40d161bc35657cc7432a2e3832290922939cd63fddd29f66db2261d291e42478"),
  },
  PinnedAsset {
    triple: "x86_64-unknown-linux-gnu",
    name: "deno-x86_64-unknown-linux-gnu.zip",
    sha256: "e890975bc2549807bbcc0b584ffafda72cc7c93349dd99c80483dd784f6c4609",
    exe_sha256: Some("368bca08999e02c6911b8f248167b582276b1f547db5712b6e736d7eda1dbda7"),
  },
  PinnedAsset {
    triple: "aarch64-unknown-linux-gnu",
    name: "deno-aarch64-unknown-linux-gnu.zip",
    sha256: "d49596c20b9788cf8f5d8ddf644103d4bde56ed239753f0bdb92ba9361d51905",
    exe_sha256: Some("b484f780e5149ca05c673f1f79f7fb466f12a2295933bdad917af4a8a5c020e8"),
  },
  PinnedAsset {
    triple: "x86_64-apple-darwin",
    name: "deno-x86_64-apple-darwin.zip",
    sha256: "4b2f5edd2639b7470f034238b321d7002d8dfb4726d8558f52c17afac370eb2c",
    exe_sha256: Some("5d206ba69742549cc161db06e86f1d93c5622e1dbc8ba9d15a618e538fbc92f4"),
  },
  PinnedAsset {
    triple: "aarch64-apple-darwin",
    name: "deno-aarch64-apple-darwin.zip",
    sha256: "9f0bf660393da2eaff044cdc7444cb08c73f235849b61d224d825a194ce7c98e",
    exe_sha256: Some("d1e99265e5e6ee096c5780d88ff7d3e6cfdf33b1953a118b4889cab8ca6980ba"),
  },
];

/// The FFmpeg-Builds release ffmpeg is fetched from. A month's last build: the project keeps those
/// for two years, its daily builds only for 14 days.
pub const FFMPEG_RELEASE: &str = "autobuild-2026-11-30-12-45";

/// The FFmpeg release line of the pinned builds (their file names: `n8.1.3-1018-g945159fc5b`, `-8.1`).
/// A newer stable line (9.1) is in the same release; 8.1 is the one with point releases behind it.
pub const FFMPEG_VERSION: &str = "8.1";

/// One pinned ffmpeg archive: the LGPL build of `FFMPEG_RELEASE` for one desktop system.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PinnedArchive {
  pub triple: &'static str,
  /// Release asset file name.
  pub name: &'static str,
  /// Lower-case hex SHA-256 of the archive as published.
  pub sha256: &'static str,
  /// Size of the archive as published, in bytes: what the app says before it fetches.
  pub bytes: u64,
  /// The folder inside the archive that holds `files`.
  pub dir: &'static str,
  /// What is taken out of `dir` and installed side by side: ffmpeg, ffprobe (yt-dlp asks it for the
  /// codec of a download and for chapter fixes) and, for a shared build, the libraries both load.
  pub files: &'static [&'static str],
}

/// ffmpeg for the PC. Windows gets the shared build: half the download of the static one (82 MB
/// against 171 MB), and Windows loads the libraries from the folder of the program that needs them.
/// Linux gets the static build: the programs of the shared one look for their libraries in `../lib`
/// (their RPATH), not beside them, and the static archive is only 8 MB larger. No other system has
/// a pin; there ffmpeg comes from `PATH`, as before.
pub const FFMPEG: &[PinnedArchive] = &[
  PinnedArchive {
    triple: "x86_64-pc-windows-msvc",
    name: "ffmpeg-n8.1.3-1018-g945159fc5b-win64-lgpl-shared-8.1.zip",
    sha256: "ee25bbe9f737686b2184ff119cada3f3db3371e73d9a5839c63feaee84537d4e",
    bytes: 81_589_449,
    dir: "ffmpeg-n8.1.3-1018-g945159fc5b-win64-lgpl-shared-8.1/bin",
    files: &[
      "ffmpeg.exe",
      "ffprobe.exe",
      "avcodec-62.dll",
      "avdevice-62.dll",
      "avfilter-11.dll",
      "avformat-62.dll",
      "avutil-60.dll",
      "swresample-6.dll",
      "swscale-9.dll",
    ],
  },
  PinnedArchive {
    triple: "x86_64-unknown-linux-gnu",
    name: "ffmpeg-n8.1.3-1018-g945159fc5b-linux64-lgpl-8.1.tar.xz",
    sha256: "254dbd9798cfd2248168239121a3385f06c6d41919051ebe11a5317c2ac2af5e",
    bytes: 56_481_012,
    dir: "ffmpeg-n8.1.3-1018-g945159fc5b-linux64-lgpl-8.1/bin",
    files: &["ffmpeg", "ffprobe"],
  },
];

/// The pinned ffmpeg archive for `triple`, if Soundhood fetches one there.
pub fn ffmpeg(triple: &str) -> Option<&'static PinnedArchive> {
  FFMPEG.iter().find(|p| p.triple == triple)
}

/// The bootstrap yt-dlp asset for `triple`, if one is published.
pub fn ytdlp_bootstrap(triple: &str) -> Option<&'static PinnedAsset> {
  YTDLP_BOOTSTRAP.iter().find(|p| p.triple == triple)
}

/// The yt-dlp release asset name for `triple` in any release (same naming every release).
pub fn ytdlp_asset_name(triple: &str) -> Option<&'static str> {
  ytdlp_bootstrap(triple).map(|p| p.name)
}

/// The pinned deno zip for `triple`, if one is published.
pub fn deno(triple: &str) -> Option<&'static PinnedAsset> {
  DENO.iter().find(|p| p.triple == triple)
}

/// The SHA-256 of the pinned `deno` / `deno.exe` executable for `triple` (what a bundled or
/// installed copy must hash to), if one is published.
pub fn deno_exe_sha256(triple: &str) -> Option<&'static str> {
  deno(triple).and_then(|p| p.exe_sha256)
}

/// Compares dotted numeric versions ("2026.10.26", "2026.10.26.232405", "2.9.8"); a missing
/// component counts as 0. `None` when either side has a non-numeric component.
pub fn compare_versions(a: &str, b: &str) -> Option<std::cmp::Ordering> {
  let parse = |v: &str| -> Option<Vec<u64>> {
    v.trim()
      .trim_start_matches('v')
      .split('.')
      .map(|p| p.parse::<u64>().ok())
      .collect()
  };
  let (a, b) = (parse(a)?, parse(b)?);
  for i in 0..a.len().max(b.len()) {
    let (x, y) = (a.get(i).copied().unwrap_or(0), b.get(i).copied().unwrap_or(0));
    if x != y {
      return Some(x.cmp(&y));
    }
  }
  Some(std::cmp::Ordering::Equal)
}

/// True when `version` is at or above `MIN_YTDLP_VERSION`. Unparseable versions are refused.
pub fn ytdlp_version_allowed(version: &str) -> bool {
  matches!(
    compare_versions(version, MIN_YTDLP_VERSION),
    Some(std::cmp::Ordering::Greater | std::cmp::Ordering::Equal)
  )
}

#[cfg(test)]
mod tests {
  use super::*;
  use std::cmp::Ordering;

  #[test]
  fn hashes_are_lowercase_sha256_hex() {
    let hex = |h: &str| h.len() == 64 && h.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    for p in YTDLP_BOOTSTRAP.iter().chain(DENO) {
      assert!(hex(p.sha256), "{}", p.name);
      assert!(p.exe_sha256.is_none_or(hex), "{}", p.name);
    }
  }

  /// Every deno zip names the executable inside it; a yt-dlp asset is its own executable.
  #[test]
  fn every_deno_pin_carries_its_executables_hash() {
    for p in DENO {
      let exe = p.exe_sha256.unwrap_or_else(|| panic!("{} has no exe_sha256", p.name));
      assert_ne!(exe, p.sha256, "{}", p.name);
      assert_eq!(p.installed_sha256(), exe);
      assert_eq!(deno_exe_sha256(p.triple), Some(exe));
    }
    for p in YTDLP_BOOTSTRAP {
      assert_eq!(p.exe_sha256, None, "{}", p.name);
      assert_eq!(p.installed_sha256(), p.sha256);
    }
    assert_eq!(
      deno_exe_sha256("x86_64-pc-windows-msvc"),
      Some("924397800533d3eb0ed0c889b20ad70e18b970d93acd8135bc043f425e528266")
    );
    assert_eq!(deno_exe_sha256("aarch64-linux-android"), None);
  }

  #[test]
  fn every_desktop_triple_has_both_sidecars() {
    for t in [
      "x86_64-pc-windows-msvc",
      "aarch64-pc-windows-msvc",
      "x86_64-unknown-linux-gnu",
      "aarch64-unknown-linux-gnu",
      "x86_64-apple-darwin",
      "aarch64-apple-darwin",
    ] {
      assert!(ytdlp_bootstrap(t).is_some(), "yt-dlp {t}");
      assert_eq!(deno(t).map(|d| d.name.to_string()), Some(format!("deno-{t}.zip")));
    }
    assert_eq!(ytdlp_asset_name("x86_64-pc-windows-msvc"), Some("yt-dlp.exe"));
    assert!(ytdlp_bootstrap("aarch64-linux-android").is_none());
  }

  /// One archive per PC system Soundhood fetches for, each holding ffmpeg and ffprobe for that
  /// system; none for the others (macOS, Linux ARM, Windows ARM: `PATH` as before).
  #[test]
  fn ffmpeg_pins() {
    let hex = |h: &str| h.len() == 64 && h.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    for p in FFMPEG {
      assert!(hex(p.sha256), "{}", p.name);
      assert!(p.bytes > 10 << 20 && p.bytes < 150 << 20, "{}", p.name);
      assert!(p.name.contains("-lgpl"), "only LGPL builds: {}", p.name);
      assert!(p.name.contains(&format!("-{FFMPEG_VERSION}.")), "{}", p.name);
      assert!(
        p.dir.ends_with("/bin") && p.name.starts_with(p.dir.trim_end_matches("/bin")),
        "{}",
        p.dir
      );
      let exe = if p.triple.contains("-windows") { ".exe" } else { "" };
      for stem in ["ffmpeg", "ffprobe"] {
        assert!(
          p.files.contains(&format!("{stem}{exe}").as_str()),
          "{} lacks {stem}",
          p.name
        );
      }
      let mut names = p.files.to_vec();
      names.sort();
      names.dedup();
      assert_eq!(names.len(), p.files.len(), "{} names a file twice", p.name);
      assert!(p.files.iter().all(|f| !f.contains(['/', '\\'])), "{}", p.name);
    }
    assert_eq!(ffmpeg("x86_64-pc-windows-msvc").map(|p| p.files.len()), Some(9));
    assert!(ffmpeg("x86_64-unknown-linux-gnu").is_some_and(|p| p.name.ends_with(".tar.xz")));
    for other in [
      "aarch64-unknown-linux-gnu",
      "x86_64-apple-darwin",
      "aarch64-apple-darwin",
      "aarch64-pc-windows-msvc",
    ] {
      assert!(ffmpeg(other).is_none(), "{other}");
    }
    assert!(FFMPEG_RELEASE.starts_with("autobuild-"));
  }

  #[test]
  fn bootstrap_is_not_below_the_floor() {
    assert!(ytdlp_version_allowed(YTDLP_BOOTSTRAP_VERSION));
  }

  #[test]
  fn version_ordering() {
    assert_eq!(compare_versions("2026.10.26", "2026.10.26"), Some(Ordering::Equal));
    assert_eq!(
      compare_versions("2026.10.26.232405", "2026.10.26"),
      Some(Ordering::Greater)
    );
    assert_eq!(compare_versions("2026.9.30", "2026.10.26"), Some(Ordering::Less));
    assert_eq!(compare_versions("v2.9.8", "2.10.0"), Some(Ordering::Less));
    assert_eq!(compare_versions("2026.10.x", "2026.10.26"), None);
    assert!(ytdlp_version_allowed("2027.01.01"));
    assert!(!ytdlp_version_allowed("2026.10.21"));
    assert!(!ytdlp_version_allowed("latest"));
  }
}
