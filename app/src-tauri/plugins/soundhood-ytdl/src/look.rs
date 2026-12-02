//! What "Check Proton Drive" asks of rclone, word for word: lists, and nothing else. `Words` can only be made
//! here, from a closed set of looks, so nothing the app does can become a copy, a change or a delete. The page
//! has no say in the words. Kotlin checks them again (LookWords.kt) before it starts rclone.

use soundhood_core::RelPath;

/// The music folder on Proton Drive, in the remote that `Rclone.REMOTE` names in Kotlin.
const FOLDER: &str = "proton:Music";

/// rclone's words for one look.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Words(Vec<String>);

impl Words {
  pub fn list(&self) -> &[String] {
    &self.0
  }
}

/// Everything rclone can be asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Look {
  /// The whole music folder, every file with its SHA1.
  Whole,
  /// One folder in it, found by its path, without its folders.
  Folder(RelPath),
}

/// Gentle: Proton throttles bursts (429), and rclone takes its time instead of asking again and again.
const GENTLE: &[&str] = &[
  "--transfers",
  "2",
  "--checkers",
  "2",
  "--tpslimit",
  "4",
  "--tpslimit-burst",
  "8",
  "--retries",
  "1",
  "--low-level-retries",
  "10",
  "--use-json-log",
  "--stats",
  "2s",
];

/// The first rule that matches decides, so of the app's own folder only the journals and parcels are listed.
const WHOLE: &[&str] = &[
  "-R",
  "--files-only",
  "--no-mimetype",
  "--hash-type",
  "sha1",
  "--filter",
  "+ /_Soundhood/journal/**",
  "--filter",
  "+ /_Soundhood/parcels/**",
  "--filter",
  "- /_Soundhood/**",
];

const ONE_LEVEL: &[&str] = &["--files-only", "--no-mimetype"];

impl Look {
  pub fn words(&self) -> Words {
    let (place, how) = match self {
      Look::Whole => (FOLDER.to_string(), WHOLE),
      Look::Folder(rel) => (format!("{FOLDER}/{rel}"), ONE_LEVEL),
    };
    let rest = how.iter().chain(GENTLE).map(|w| w.to_string());
    Words(["lsjson".to_string(), place].into_iter().chain(rest).collect())
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  const KOTLIN: &str = include_str!("../android/src/main/java/com/mgmat/soundhood/ytdl/LookWords.kt");
  const PLUGIN: &str = include_str!("../android/src/main/java/com/mgmat/soundhood/ytdl/YtdlPlugin.kt");
  const RCLONE: &str = include_str!("../android/src/main/java/com/mgmat/soundhood/ytdl/Rclone.kt");
  const REACH: &str = include_str!("../android/src/main/java/com/mgmat/soundhood/ytdl/Reach.kt");

  fn folder(path: &str) -> Look {
    Look::Folder(RelPath::new(path).unwrap())
  }

  #[test]
  fn the_whole_list_word_for_word() {
    assert_eq!(
      Look::Whole.words().list().join("|"),
      "lsjson|proton:Music|-R|--files-only|--no-mimetype|--hash-type|sha1|\
       --filter|+ /_Soundhood/journal/**|--filter|+ /_Soundhood/parcels/**|--filter|- /_Soundhood/**|\
       --transfers|2|--checkers|2|--tpslimit|4|--tpslimit-burst|8|--retries|1|--low-level-retries|10|\
       --use-json-log|--stats|2s"
    );
  }

  #[test]
  fn one_folder_word_for_word() {
    assert_eq!(
      folder("Chill/Live [2024] #1").words().list().join("|"),
      "lsjson|proton:Music/Chill/Live [2024] #1|--files-only|--no-mimetype|\
       --transfers|2|--checkers|2|--tpslimit|4|--tpslimit-burst|8|--retries|1|--low-level-retries|10|\
       --use-json-log|--stats|2s"
    );
  }

  /// The set is closed: every look is a list of something in the music folder, and no name becomes an option,
  /// another place or another remote.
  #[test]
  fn every_look_only_lists_the_music_folder() {
    let odd = [
      "--delete",
      "-v",
      "local:x",
      "a,b",
      "{x}",
      "*",
      "x --config y",
      "\u{e9}",
      "a'b\"c",
    ];
    let looks = odd.map(folder).into_iter().chain([Look::Whole]);
    for look in looks {
      let words = look.words();
      assert_eq!(words.list()[0], "lsjson");
      assert!(words.list()[1].starts_with("proton:Music"), "{words:?}");
      // Whatever the folder is called, it is one word and the rest is fixed.
      let rest = &words.list()[2..];
      assert!(rest == &Look::Whole.words().list()[2..] || rest == &folder("x").words().list()[2..]);
      for forbidden in [
        "copy",
        "sync",
        "move",
        "delete",
        "purge",
        "cleanup",
        "mkdir",
        "touch",
        "--size-only",
      ] {
        assert!(!words.list().iter().any(|w| w == forbidden), "{words:?}");
      }
    }
    for up in ["..", "../x", "a/../../b", "", "/", "C:/x"] {
      assert!(RelPath::new(up).is_err(), "{up:?} is no folder in the library");
    }
  }

  /// The words in a Kotlin list, in order.
  fn kotlin_list(name: &str) -> Vec<String> {
    let start = KOTLIN.find(&format!("val {name} = listOf(")).expect(name);
    let body = &KOTLIN[start..];
    let body = &body[body.find('(').unwrap() + 1..body.find(')').unwrap()];
    body.split('"').skip(1).step_by(2).map(str::to_string).collect()
  }

  #[test]
  fn kotlin_allows_exactly_these_words() {
    let rest = |look: Look| look.words().list()[2..].to_vec();
    let gentle = kotlin_list("GENTLE");
    assert_eq!([kotlin_list("WHOLE"), gentle.clone()].concat(), rest(Look::Whole));
    assert_eq!([kotlin_list("ONE_LEVEL"), gentle].concat(), rest(folder("x")));
    assert!(KOTLIN.contains("words[0] != \"lsjson\""));
    assert!(KOTLIN.contains(&format!("const val FOLDER = \"{FOLDER}\"")));
    let remote = FOLDER.split(':').next().unwrap();
    assert!(RCLONE.contains(&format!("const val REMOTE = \"{remote}\"")));
    // The look is refused before anything starts, in the one place that starts it.
    assert!(RCLONE.contains("require(LookWords.allowed(words))"));
    assert_eq!(RCLONE.matches("ProcessBuilder(").count(), 1);
  }

  /// rclone can empty the saved login when a start fails, so every look first sees whether Proton can be reached, and
  /// has the one place there is while it does.
  #[test]
  fn proton_must_be_reached_before_rclone_starts() {
    let look = &RCLONE[RCLONE.find("fun look(").unwrap()..RCLONE.find("fun run(").unwrap()];
    let at = |what: &str| {
      assert_eq!(look.matches(what).count(), 1, "{what}");
      look.find(what).unwrap()
    };
    let order = [
      "if (!take())",
      "if (!isConnected(ctx))",
      "Reach.proton(LocalProxy.start())",
      "if (!reached) return Look(\"offline\")",
      "process(ctx, words)",
    ];
    assert!(order.map(at).is_sorted(), "{order:?}");
    // Where rclone 1.75.1 talks to Proton. Whose certificate it is counts too: a Wi-Fi login page has one.
    assert!(REACH.contains("const val HOST = \"drive-api.proton.me\""));
    assert!(REACH.contains("endpointIdentificationAlgorithm = \"HTTPS\""));
  }

  /// The old sync is gone: no command of the plugin, and no word of a copy, anywhere in it.
  #[test]
  fn nothing_starts_the_old_sync() {
    let rust = [
      include_str!("commands.rs"),
      include_str!("lib.rs"),
      include_str!("models.rs"),
      include_str!("../build.rs"),
      include_str!("../permissions/default.toml"),
      include_str!("../permissions/autogenerated/reference.md"),
    ];
    for text in rust.iter().chain(&[PLUGIN, RCLONE, REACH, KOTLIN]) {
      for gone in [
        "proton_sync",
        "protonSync",
        "proton-sync",
        "\"copy\"",
        "--size-only",
        "bisync",
      ] {
        assert!(!text.contains(gone), "{gone}");
      }
    }
    // What rclone is started for: the password's encoding, the login's own look, and the check.
    let runs: Vec<&str> = PLUGIN
      .matches("Rclone.run(")
      .chain(PLUGIN.matches("Rclone.look("))
      .collect();
    assert_eq!(runs, ["Rclone.run(", "Rclone.look("]);
    assert!(PLUGIN.contains("Rclone.run(ctx, listOf(\"lsd\", "));
  }
}
