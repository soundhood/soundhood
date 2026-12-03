use serde::{Deserialize, Serialize};

/// What the UI asks for: one link, the folder the file(s) land in, whether a playlist link
/// should download all of its entries, and an id the UI can use to cancel.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadArgs {
  pub url: String,
  pub out_dir: String,
  #[serde(default)]
  pub playlist: bool,
  #[serde(default = "default_id")]
  pub id: String,
  /// The songs this link brought already (core `ytdlp::record`): they are left alone. None: no record is kept.
  #[serde(default)]
  pub done: Option<Vec<String>>,
}

fn default_id() -> String {
  "dl".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadResult {
  pub exit_code: i32,
  /// Audio files written into `out_dir` by this download, oldest first.
  pub files: Vec<String>,
  /// Tail of yt-dlp's output.
  pub log: String,
  /// The record after it: the songs the link has brought so far.
  #[serde(default)]
  pub done: Vec<String>,
  /// It ended with an error (its words); what it brought before stays.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CancelArgs {
  pub id: String,
}

/// What the Kotlin `cancel` resolves: whether a running download with that id was stopped.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CancelResult {
  pub cancelled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionResult {
  pub version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateResult {
  pub status: String,
  pub version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetcheckResult {
  pub output: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProtonLoginArgs {
  pub username: String,
  pub password: String,
  #[serde(default)]
  pub twofa: String,
  #[serde(default)]
  pub mailbox_password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProtonCheckArgs {
  pub library_dir: String,
}

/// Kotlin's `protonLook` and `protonLookStop`: which run, and rclone's words (look.rs).
#[cfg(mobile)]
#[derive(Debug, Clone, Serialize)]
pub(crate) struct LookArgs {
  pub run: u64,
  pub words: Vec<String>,
}

/// What Kotlin's `vpnState` resolves.
#[cfg(mobile)]
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct VpnState {
  pub vpn: String,
}

/// Kotlin's `keepScreenOn`.
#[cfg(mobile)]
#[derive(Debug, Clone, Serialize)]
pub(crate) struct KeepScreenOnArgs {
  pub on: bool,
}

/// Where the folder picker opens: the music folder now in use, or "".
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PickFolderArgs {
  #[serde(default)]
  pub start: String,
}

/// What Kotlin's `pickFolder` resolves: how the picker ended ("picked", "closed", "noPicker", "noAccess")
/// and, for a picked folder, whose it is, its id there and the phone's own storage.
#[cfg(any(mobile, test))]
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct PickerAnswer {
  pub end: String,
  pub authority: String,
  pub tree_id: String,
  pub storage: String,
}

/// How a press on Choose ended. `type_path`: the folder's path, typed, would work.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "end", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum PickFolderResult {
  Picked { path: String },
  Closed,
  Refused { why: String, type_path: bool },
}

/// What the player is doing, for the Android playback service and its media controls.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackArgs {
  pub state: PlaybackState,
  #[serde(default)]
  pub title: String,
  #[serde(default)]
  pub artist: String,
  #[serde(default)]
  pub album: String,
  /// The song's file; Kotlin reads the cover from it.
  #[serde(default)]
  pub path: String,
  /// Seconds; 0 = unknown.
  #[serde(default)]
  pub duration: f64,
  #[serde(default)]
  pub position: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlaybackState {
  None,
  Loading,
  Playing,
  Paused,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProtonStatus {
  pub bundled: bool,
  pub connected: bool,
  pub username: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProtonLoginResult {
  pub connected: bool,
  pub username: String,
  #[serde(default)]
  pub folders: String,
  #[serde(default)]
  pub log: String,
}
