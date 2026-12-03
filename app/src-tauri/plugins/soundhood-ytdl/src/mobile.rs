use serde::de::DeserializeOwned;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{
  plugin::{PluginApi, PluginHandle},
  AppHandle, Emitter, Runtime,
};

use crate::check::{self, CheckOutcome, Engine, Progress, Ran, Turn};
use crate::look::Words;
use crate::models::*;
use crate::YtdlExt;

#[cfg(target_os = "android")]
const PLUGIN_IDENTIFIER: &str = "com.mgmat.soundhood.ytdl";

pub fn init<R: Runtime, C: DeserializeOwned>(
  _app: &AppHandle<R>,
  api: PluginApi<R, C>,
) -> crate::Result<Ytdl<R>> {
  #[cfg(target_os = "android")]
  let handle = api.register_android_plugin(PLUGIN_IDENTIFIER, "YtdlPlugin")?;
  #[cfg(target_os = "ios")]
  let handle: PluginHandle<R> = unimplemented!("Soundhood has no iOS downloader");
  Ok(Ytdl(handle))
}

/// rclone as Kotlin runs it for one check.
struct Phone<'a, R: Runtime> {
  handle: PluginHandle<R>,
  turn: &'a Turn,
}

impl<R: Runtime> Engine for Phone<'_, R> {
  fn look(&self, words: &Words) -> crate::Result<Ran> {
    let args = LookArgs {
      run: self.turn.run,
      words: words.list().to_vec(),
    };
    self.handle.run_mobile_plugin("protonLook", args).map_err(Into::into)
  }
}

/// The shortest time between two progress events of one stage.
const EVERY: Duration = Duration::from_millis(200);

/// Runs a check on this phone, with the screen on: with it off Android may put the app, and rclone with it, to
/// sleep in the middle. Blocks until it is done.
pub(crate) fn check<R: Runtime>(app: &AppHandle<R>, args: &ProtonCheckArgs, turn: Turn) -> CheckOutcome {
  let ytdl = app.ytdl();
  let engine = Phone {
    handle: ytdl.handle(),
    turn: &turn,
  };
  let last: Mutex<Option<(check::Stage, Instant)>> = Mutex::new(None);
  let progress = |p: Progress| {
    let mut last = last.lock().unwrap_or_else(|e| e.into_inner());
    if p.done < p.total && last.is_some_and(|(stage, at)| stage == p.stage && at.elapsed() < EVERY) {
      return;
    }
    *last = Some((p.stage, Instant::now()));
    let _ = app.emit(check::PROGRESS_EVENT, p);
  };
  ytdl.keep_screen_on(true);
  let out = check::run(
    &engine,
    Path::new(&args.library_dir),
    &account(ytdl),
    &progress,
    &|| turn.stopped(),
  );
  ytdl.keep_screen_on(false);
  out
}

/// The account's name, whole and without what follows its "@": neither goes into a log.
fn account<R: Runtime>(ytdl: &Ytdl<R>) -> Vec<String> {
  let status = ytdl.0.run_mobile_plugin::<ProtonStatus>("protonStatus", ());
  let name = status.map(|s| s.username).unwrap_or_default();
  let first = name.split('@').next().unwrap_or_default().to_string();
  vec![name, first]
}

/// Access to the on-device yt-dlp.
pub struct Ytdl<R: Runtime>(PluginHandle<R>);

impl<R: Runtime> Ytdl<R> {
  pub fn handle(&self) -> PluginHandle<R> {
    self.0.clone()
  }
  pub fn download(&self, args: DownloadArgs) -> crate::Result<DownloadResult> {
    self.0.run_mobile_plugin("download", args).map_err(Into::into)
  }
  /// Kotlin resolves `{cancelled}`; deserialising that into `()` failed and made every cancel
  /// look like an error in the UI although the process had been stopped.
  pub fn cancel(&self, args: CancelArgs) -> crate::Result<CancelResult> {
    self.0.run_mobile_plugin("cancel", args).map_err(Into::into)
  }
  pub fn version(&self) -> crate::Result<VersionResult> {
    self.0.run_mobile_plugin("ytdlpVersion", ()).map_err(Into::into)
  }
  pub fn update(&self) -> crate::Result<UpdateResult> {
    self.0.run_mobile_plugin("ytdlpUpdate", ()).map_err(Into::into)
  }
  /// "on", "off" or "unknown": whether the app's traffic goes through a VPN now, as Android says. Blocks shortly.
  pub fn vpn_state(&self) -> String {
    let said = self.0.run_mobile_plugin::<VpnState>("vpnState", ());
    said.map(|s| s.vpn).unwrap_or_else(|_| "unknown".into())
  }
  /// Keeps the screen on while the app is on it, or lets it turn off again. For long work that Android
  /// would put to sleep with the screen. Blocks until Android did it: never on its main thread. Work that
  /// goes on without it is only slower, so a refusal is no error.
  pub fn keep_screen_on(&self, on: bool) {
    let _ = self.0.run_mobile_plugin::<serde_json::Value>("keepScreenOn", KeepScreenOnArgs { on });
  }
}
