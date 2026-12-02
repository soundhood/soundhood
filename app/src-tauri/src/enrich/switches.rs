//! The user's switches for online lookups, read from the settings store whenever something is about to go
//! online, and the permissions in use: a switch that goes off reaches a lookup that is under way.

use serde::Serialize;
use serde_json::Value;
use soundhood_core::enrich::{Allowed, OffSwitch, Switches};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tauri::{AppHandle, Listener};
use tauri_plugin_store::StoreExt;

/// The app's one settings store (app/src/lib/store.ts).
const STORE: &str = "music-hood.json";
pub const KEY_LOOKUPS: &str = "online_lookups";
pub const KEY_MUSICBRAINZ: &str = "lookups_musicbrainz";
pub const KEY_LRCLIB: &str = "lookups_lrclib";
pub const KEY_NEW_DOWNLOADS: &str = "enrich_new_downloads";

/// The switches as they are set now.
#[derive(Serialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lookups {
  /// The one switch above the others: off until the user turns it on.
  pub on: bool,
  /// On unless the user turned it off; counts only while `on`.
  pub musicbrainz: bool,
  pub lrclib: bool,
  /// Off until the user turns it on.
  pub new_downloads: bool,
}

impl Lookups {
  /// What the store says under the app's keys. Anything but a stored `true` leaves the main switch off.
  pub fn from_store(get: impl Fn(&str) -> Option<Value>) -> Lookups {
    let is = |key: &str| get(key) == Some(Value::Bool(true));
    let not_off = |key: &str| get(key) != Some(Value::Bool(false));
    Lookups {
      on: is(KEY_LOOKUPS),
      musicbrainz: not_off(KEY_MUSICBRAINZ),
      lrclib: not_off(KEY_LRCLIB),
      new_downloads: is(KEY_NEW_DOWNLOADS),
    }
  }

  pub fn switches(&self) -> Switches {
    Switches {
      online_lookups: self.on,
      musicbrainz: self.musicbrainz,
      lrclib: self.lrclib,
    }
  }
}

/// The switches now. Everything is off while the settings have not been loaded.
pub fn now(app: &AppHandle) -> Lookups {
  match app.get_store(STORE) {
    Some(store) => Lookups::from_store(|key| store.get(key)),
    None => Lookups::default(),
  }
}

/// The permissions in use, each with the number it was given out under.
#[derive(Default)]
struct Given {
  next: u64,
  off: Vec<(u64, OffSwitch)>,
}

/// Gives out permissions to go online and takes them back.
#[derive(Clone, Default)]
pub struct Permits {
  given: Arc<Mutex<Given>>,
}

/// Held while a permission is in use.
pub struct Held {
  permits: Permits,
  id: u64,
}

impl Drop for Held {
  fn drop(&mut self) {
    self.permits.lock().off.retain(|(id, _)| *id != self.id);
  }
}

impl Permits {
  fn lock(&self) -> MutexGuard<'_, Given> {
    self.given.lock().unwrap_or_else(PoisonError::into_inner)
  }

  /// A permission under the switches as `read` finds them, or why there is none. They are read under the
  /// lock, so a switch cannot go off unnoticed in between.
  pub fn begin(&self, read: impl FnOnce() -> Lookups) -> Result<(Allowed, Held), String> {
    let mut given = self.lock();
    let allowed = Allowed::from_switches(&read().switches()).map_err(|e| e.reason())?;
    let id = given.next;
    given.next += 1;
    given.off.push((id, allowed.off_switch()));
    let permits = self.clone();
    Ok((allowed, Held { permits, id }))
  }

  /// The switches changed: what is off now gets no further request.
  pub fn changed(&self, read: impl FnOnce() -> Lookups) -> Lookups {
    let given = self.lock();
    let now = read();
    for (_, off) in &given.off {
      off.apply(&now.switches());
    }
    now
  }
}

/// Watches the settings store. The store holds its own lock while it tells of a change, so the new values are
/// read on another thread.
pub fn watch(app: &AppHandle, changed: impl Fn(&AppHandle) + Send + Sync + Clone + 'static) {
  let handle = app.clone();
  app.listen_any("store://change", move |event| {
    let ours = |p: &Value| {
      let key = p.get("key").and_then(Value::as_str).unwrap_or_default();
      [KEY_LOOKUPS, KEY_MUSICBRAINZ, KEY_LRCLIB, KEY_NEW_DOWNLOADS].contains(&key)
    };
    if serde_json::from_str(event.payload()).is_ok_and(|p| ours(&p)) {
      let (app, changed) = (handle.clone(), changed.clone());
      std::thread::spawn(move || changed(&app));
    }
  });
}

/// The app's version as it names itself to the services.
pub fn app_version(app: &AppHandle) -> String {
  app.package_info().version.to_string()
}

#[cfg(test)]
mod tests {
  use super::*;
  use serde_json::json;

  fn stored(values: Value) -> Lookups {
    Lookups::from_store(|key| values.get(key).cloned())
  }

  #[test]
  fn nothing_is_on_until_the_user_turned_it_on() {
    let off = stored(json!({}));
    assert!(!off.on && !off.new_downloads && off.musicbrainz && off.lrclib);
    for odd in [json!(null), json!("true"), json!(1), json!({"value": true})] {
      let l = stored(json!({ KEY_LOOKUPS: odd, KEY_NEW_DOWNLOADS: odd }));
      assert!(!l.on && !l.new_downloads, "{odd}");
    }
    assert!(!Lookups::default().on && !Lookups::default().musicbrainz);
    let on = stored(json!({ KEY_LOOKUPS: true, KEY_LRCLIB: false, KEY_NEW_DOWNLOADS: true }));
    let want = Lookups {
      on: true,
      musicbrainz: true,
      lrclib: false,
      new_downloads: true,
    };
    assert_eq!(on, want);
    assert!(on.switches().online_lookups && !on.switches().lrclib);
  }

  #[test]
  fn a_permission_is_given_under_the_switches_of_that_moment_and_given_back() {
    let on = stored(json!({ KEY_LOOKUPS: true }));
    let p = Permits::default();
    assert_eq!(
      p.begin(Lookups::default).err().unwrap(),
      "Online lookups are off in Settings."
    );
    let none = Lookups {
      musicbrainz: false,
      lrclib: false,
      ..on
    };
    assert_eq!(
      p.begin(|| none).err().unwrap(),
      "Every online lookup service is off in Settings."
    );
    assert!(p.lock().off.is_empty());
    let (_a, first) = p.begin(|| on).unwrap();
    let (_b, second) = p.begin(|| on).unwrap();
    assert_eq!(p.lock().off.len(), 2);
    drop(first);
    assert_eq!(p.lock().off.len(), 1, "only its own");
    assert_eq!(p.changed(|| none), none);
    drop(second);
    assert!(p.lock().off.is_empty());
  }
}
