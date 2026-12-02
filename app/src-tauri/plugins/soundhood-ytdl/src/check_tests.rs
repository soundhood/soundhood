use super::*;
use std::cell::{Cell, RefCell};

/// "abc" and its SHA1.
const ABC: &str = "a9993e364706816aba3e25717850c26c9cd0d89d";

/// Stands in for rclone: the first look is answered with `list`, one by path from `folders`.
struct Fake {
  tmp: tempfile::TempDir,
  end: End,
  exit: i32,
  list: String,
  log: String,
  /// Folder -> (exit, files in it).
  folders: Vec<(&'static str, i32, usize)>,
  asked: RefCell<Vec<Vec<String>>>,
}

impl Fake {
  fn new(entries: &[(&str, u64, Option<&str>)]) -> Fake {
    let rows: Vec<String> = entries
      .iter()
      .map(|(path, size, sha1)| {
        let hashes = sha1.map(|s| serde_json::json!({ "sha1": s }));
        serde_json::json!({ "Path": path, "Size": size, "IsDir": false, "Hashes": hashes }).to_string()
      })
      .collect();
    Fake {
      tmp: tempfile::tempdir().unwrap(),
      end: End::Exited,
      exit: 0,
      list: format!("[\n{}\n]\n", rows.join(",\n")),
      log: String::new(),
      folders: vec![],
      asked: RefCell::default(),
    }
  }

  fn failed(exit: i32, log: &str) -> Fake {
    Fake {
      exit,
      list: String::new(),
      log: format!("{}\n", serde_json::json!({ "level": "error", "msg": log })),
      ..Fake::new(&[])
    }
  }

  fn left(&self) -> usize {
    std::fs::read_dir(self.tmp.path()).unwrap().count()
  }
}

impl Engine for Fake {
  fn look(&self, words: &Words) -> crate::Result<Ran> {
    self.asked.borrow_mut().push(words.list().to_vec());
    let (list, log) = (self.tmp.path().join("list.json"), self.tmp.path().join("log.jsonl"));
    let place = words.list()[1]
      .strip_prefix("proton:Music")
      .unwrap()
      .trim_start_matches('/');
    let (exit, text) = match self.folders.iter().find(|f| f.0 == place) {
      _ if place.is_empty() => (self.exit, self.list.clone()),
      Some((_, exit, files)) => {
        let rows: Vec<String> = (0..*files).map(|i| format!("{{\"Path\":\"{i}.m4a\"}}")).collect();
        (*exit, format!("[\n{}\n]\n", rows.join(",\n")))
      }
      None => (3, String::new()),
    };
    std::fs::write(&list, text).unwrap();
    std::fs::write(&log, &self.log).unwrap();
    Ok(Ran {
      end: self.end,
      exit_code: exit,
      millis: 1500,
      list,
      log,
    })
  }
}

/// A music folder with these files.
fn library(files: &[(&str, &str)]) -> tempfile::TempDir {
  let tmp = tempfile::tempdir().unwrap();
  for (path, bytes) in files {
    let abs = tmp.path().join(path);
    std::fs::create_dir_all(abs.parent().unwrap()).unwrap();
    std::fs::write(abs, bytes).unwrap();
  }
  tmp
}

fn check(engine: &Fake, root: &Path) -> CheckOutcome {
  run(engine, root, &[], &|_| {}, &|| false)
}

/// Everything under `root`, with its bytes.
fn contents(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
  let mut out = Vec::new();
  for e in std::fs::read_dir(root).unwrap() {
    let path = e.unwrap().path();
    if path.is_dir() {
      out.extend(contents(&path));
    } else {
      out.push((path.clone(), std::fs::read(&path).unwrap()));
    }
  }
  out.sort();
  out
}

#[test]
fn a_whole_check() {
  let lib = library(&[
    ("Chill/same.m4a", "abc"),
    ("Chill/other.m4a", "abd"),
    ("Chill/size.m4a", "abcd"),
    ("Phone/mine.mp3", "x"),
    ("Chill/same.lrc", "x"),
  ]);
  let before = contents(lib.path());
  let fake = Fake {
    folders: vec![("Chill", 0, 4), ("New", 0, 1)],
    ..Fake::new(&[
      ("Chill/same.m4a", 3, Some(ABC)),
      ("Chill/other.m4a", 3, Some(ABC)),
      ("Chill/size.m4a", 3, Some(ABC)),
      ("New/pc.m4a", 9, None),
      ("Chill/same.lrc", 1, Some(ABC)),
      ("_Soundhood/journal/x/2026-12.jsonl", 9, None),
    ])
  };
  let said = RefCell::new(Vec::new());
  let out = run(&fake, lib.path(), &[], &|p| said.borrow_mut().push(p), &|| false);
  assert_eq!(out.state, "");
  let r = out.report.unwrap();
  assert!(!r.partial);
  assert_eq!((r.listed, r.bad_lines, r.phone_unread, r.list_ms), (6, 0, 0, 1500));
  let songs = &r.compared.songs;
  assert_eq!(
    [
      songs.both,
      songs.other_size.count,
      songs.only_proton.count,
      songs.only_phone.count
    ],
    [3, 1, 1, 1]
  );
  assert_eq!((r.compared.lyrics.both, r.compared.no_sha1.count), (1, 1));
  assert_eq!((r.hashed.same, r.hashed.different.count, r.hashed.total), (1, 1, 2));
  assert_eq!((r.folders.tested, r.folders.found), (2, 2));
  // One list, then one per folder; nothing else was asked, and nothing was written or left behind.
  let places: Vec<String> = fake.asked.borrow().iter().map(|w| w[..2].join(" ")).collect();
  assert_eq!(
    places,
    [
      "lsjson proton:Music",
      "lsjson proton:Music/New",
      "lsjson proton:Music/Chill"
    ]
  );
  assert_eq!(contents(lib.path()), before);
  assert_eq!(fake.left(), 0);
  let stages: Vec<Stage> = said.borrow().iter().map(|p| p.stage).collect();
  assert_eq!(
    stages,
    [
      Stage::List,
      Stage::Phone,
      Stage::Folders,
      Stage::Folders,
      Stage::Songs,
      Stage::Songs,
      Stage::Songs
    ]
  );
}

#[test]
fn at_most_three_folders_and_the_ones_not_found_are_counted() {
  let lib = library(&[]);
  let fake = Fake {
    // Found; found but empty although its songs are in the list; not found by its path.
    folders: vec![("A", 0, 1), ("B", 0, 0), ("C", 3, 0)],
    ..Fake::new(&[
      ("A/a.m4a", 1, None),
      ("B/a.m4a", 1, None),
      ("C/a.m4a", 1, None),
      ("D/a.m4a", 1, None),
    ])
  };
  let r = check(&fake, lib.path()).report.unwrap();
  assert_eq!((r.folders.tested, r.folders.found), (3, 1));
  assert_eq!(r.folders.missing.names, ["B", "C"]);
  assert_eq!(fake.asked.borrow().len(), 4);
}

#[test]
fn a_music_folder_that_is_not_found_is_said_as_that() {
  let lib = library(&[("a.m4a", "abc")]);
  let fake = Fake::failed(3, "error listing: directory not found");
  let out = check(&fake, lib.path());
  assert_eq!((out.state.as_str(), out.list_ms), ("notfound", 1500));
  assert!(out.report.is_none());
  assert_eq!(fake.asked.borrow().len(), 1);
}

#[test]
fn every_failure_has_its_state_and_no_report() {
  let lib = library(&[]);
  for (log, want) in [
    ("Invalid refresh token (Code=10013, Status=422)", "login"),
    (
      "For security reasons, please complete CAPTCHA (Code=9001, Status=422)",
      "check",
    ),
    ("Too many recent API requests (Code=85131, Status=429)", "busy"),
    ("Get \"https://x\": Bad Gateway", "offline"),
    ("openpgp: unsupported feature", "changed"),
  ] {
    let out = check(&Fake::failed(1, log), lib.path());
    assert_eq!(out.state, want, "{log}");
    assert!(out.report.is_none());
  }
  for (end, want) in [
    (End::Stopped, "cancelled"),
    (End::Silent, "silent"),
    (End::Taken, "taken"),
    (End::Engine, "engine"),
    (End::Login, "login"),
    (End::Offline, "offline"),
  ] {
    let fake = Fake {
      end,
      ..Fake::new(&[("a.m4a", 1, None)])
    };
    let out = check(&fake, lib.path());
    assert_eq!(out.state, want);
    assert!(out.report.is_none(), "{want}");
    assert_eq!((fake.asked.borrow().len(), fake.left()), (1, 0));
  }
}

#[test]
fn a_list_that_is_not_whole_is_still_counted_and_said() {
  let lib = library(&[]);
  let mut fake = Fake::failed(1, "Too many recent API requests (Code=85131, Status=429)");
  fake.list = "[\n{\"Path\":\"A/a.m4a\",\"Size\":1},\n{\"Path\":\"A/b.m4a\",\"Size\":1}".into();
  let out = check(&fake, lib.path());
  assert_eq!(out.state, "busy");
  let r = out.report.unwrap();
  assert!(r.partial);
  assert_eq!((r.listed, r.compared.songs.only_proton.count), (2, 2));
  assert_eq!((r.folders.tested, fake.asked.borrow().len()), (0, 1));
  // One folder of the list could not be read: that is not "the music folder was not found".
  fake.exit = 3;
  fake.log = String::new();
  assert_eq!(check(&fake, lib.path()).state, "changed");
}

/// rclone signs in at every start, and a start that fails can empty the saved login: after a list that failed no
/// other rclone is started, whatever the reason.
#[test]
fn after_a_list_that_failed_rclone_is_not_started_again() {
  let lib = library(&[("A/a.m4a", "x")]);
  for (log, want) in [
    ("Invalid refresh token (Code=10013, Status=422)", "login"),
    (
      "For security reasons, please complete CAPTCHA (Code=9001, Status=422)",
      "check",
    ),
    ("Too many recent API requests (Code=85131, Status=429)", "busy"),
    ("Get \"https://x\": Bad Gateway", "offline"),
    ("openpgp: unsupported feature", "changed"),
  ] {
    let mut fake = Fake::failed(1, log);
    fake.list = "[\n{\"Path\":\"A/a.m4a\",\"Size\":1},\n{\"Path\":\"B/b.m4a\",\"Size\":1}".into();
    fake.folders = vec![("A", 0, 1), ("B", 0, 1)];
    let out = check(&fake, lib.path());
    assert_eq!((out.state.as_str(), fake.asked.borrow().len()), (want, 1), "{log}");
    let r = out.report.unwrap();
    // The rest of the result is there.
    assert_eq!((r.folders.tested, r.folders.found, r.compared.songs.both), (0, 0, 1));
  }
}

/// A backslash is a part of a name on Proton Drive, so no folder is looked for because of one.
#[test]
fn names_this_app_cannot_use_are_said_and_never_looked_for() {
  let lib = library(&[]);
  let fake = Fake::new(&[("AC\\DC.m4a", 1, None), ("b.m4a", 1, None), ("1: Intro/c.m4a", 1, None)]);
  let r = check(&fake, lib.path()).report.unwrap();
  assert_eq!((r.listed, r.bad_lines, r.compared.songs.only_proton.count), (3, 0, 1));
  assert_eq!(
    (r.unusable.count, r.unusable.names),
    (2, vec!["AC\\DC.m4a".into(), "c.m4a".into()])
  );
  assert_eq!((r.folders.tested, fake.asked.borrow().len()), (0, 1));
}

#[test]
fn an_empty_list_is_an_answer() {
  let lib = library(&[("a.m4a", "abc")]);
  let fake = Fake {
    list: "[\n]\n".into(),
    ..Fake::new(&[])
  };
  let out = check(&fake, lib.path());
  assert_eq!(out.state, "");
  let r = out.report.unwrap();
  assert_eq!(
    (r.listed, r.compared.songs.only_phone.count, r.folders.tested),
    (0, 1, 0)
  );
}

#[test]
fn a_phone_that_cannot_be_read_is_not_an_empty_one() {
  let lib = library(&[]);
  let out = check(&Fake::new(&[("a.m4a", 1, None)]), &lib.path().join("nowhere"));
  assert_eq!(out.state, "phone");
  assert!(out.report.is_none());
}

#[test]
fn a_stop_keeps_what_was_found() {
  let lib = library(&[("A/a.m4a", "abc"), ("A/b.m4a", "abc")]);
  let entries = [("A/a.m4a", 3, Some(ABC)), ("A/b.m4a", 3, Some(ABC))];
  let fake = || Fake {
    folders: vec![("A", 0, 2)],
    ..Fake::new(&entries)
  };
  // While the songs are compared.
  let (f, done) = (fake(), Cell::new(0));
  let tell = |p: Progress| {
    if p.stage == Stage::Songs {
      done.set(p.done);
    }
  };
  let out = run(&f, lib.path(), &[], &tell, &|| done.get() >= 1);
  let r = out.report.unwrap();
  assert_eq!(out.state, "");
  assert!(r.hashed.stopped);
  assert_eq!((r.hashed.same, r.hashed.done(), r.hashed.total), (1, 1, 2));
  assert_eq!((r.folders.found, r.compared.songs.both), (1, 2));

  // While the folders are looked for: no further rclone is started, and the rest stays.
  let (f, at) = (fake(), Cell::new(Stage::List));
  let out = run(&f, lib.path(), &[], &|p| at.set(p.stage), &|| at.get() != Stage::List);
  let r = out.report.unwrap();
  assert_eq!(f.asked.borrow().len(), 1);
  assert_eq!((r.folders.tested, r.hashed.done(), r.compared.songs.both), (0, 0, 2));

  // Before rclone has started: it is not started at all.
  let f = fake();
  let out = run(&f, lib.path(), &[], &|_| {}, &|| true);
  assert_eq!((out.state.as_str(), f.asked.borrow().len()), ("cancelled", 0));
}

#[test]
fn what_is_said_holds_no_account_no_token_and_few_names() {
  let lib = library(&[]);
  let fake = Fake::failed(
    1,
    "POST https://mail.proton.me/api: refused for some.one@example.com RefreshToken=q8f7aZ0kLm22pQxT (Code=8002)",
  );
  let hide = ["some.one@example.com".to_string(), "some.one".to_string()];
  let out = run(&fake, lib.path(), &hide, &|_| {}, &|| false);
  let text = serde_json::to_string(&out).unwrap();
  for gone in ["some.one", "example", "q8f7aZ0kLm22pQxT", "mail.proton"] {
    assert!(!text.contains(gone), "{text}");
  }
  assert!(text.contains("Code=8002"), "{text}");

  let rows: Vec<(String, u64, Option<&str>)> = (0..30).map(|i| (format!("Dir/{i:02}.m4a"), 1, None)).collect();
  let rows: Vec<_> = rows.iter().map(|(p, s, h)| (p.as_str(), *s, *h)).collect();
  let fake = Fake {
    folders: vec![("Dir", 0, 30)],
    ..Fake::new(&rows)
  };
  let out = check(&fake, lib.path());
  let text = serde_json::to_string(&out).unwrap();
  assert!(
    text.contains("04.m4a") && !text.contains("05.m4a") && !text.contains("Dir/"),
    "{text}"
  );
}

/// The page reads these names.
#[test]
fn the_page_is_handed_what_it_reads() {
  let lib = library(&[]);
  let out = check(&Fake::new(&[("a.m4a", 1, None)]), lib.path());
  let json = serde_json::to_value(&out).unwrap();
  let page = include_str!("../../../../src/features/sync/checkWords.ts");
  for object in [
    &json,
    &json["report"],
    &json["report"]["folders"],
    &json["report"]["hashed"],
    &json["report"]["songs"],
  ] {
    for name in object.as_object().unwrap().keys() {
      assert!(page.contains(&format!("{name}:")), "{name}");
    }
  }
  let p = serde_json::to_value(Progress {
    stage: Stage::Songs,
    done: 1,
    total: 2,
  })
  .unwrap();
  assert_eq!(p, serde_json::json!({ "stage": "songs", "done": 1, "total": 2 }));
}

#[test]
fn one_check_at_a_time_and_a_stop_is_forgotten_by_the_next() {
  let c = Checking::default();
  assert_eq!(c.ask_to_stop(), None);
  let turn = c.begin().unwrap();
  assert!(c.begin().is_err());
  assert_eq!(c.ask_to_stop(), Some(turn.run));
  assert!(turn.stopped());
  let first = turn.run;
  drop(turn);
  let turn = c.begin().unwrap();
  assert!(!turn.stopped());
  assert!(turn.run > first, "a stop for the run before must not stop this one");
}

/// Whatever moment a Cancel falls in: once it was told which check it stops, that check is stopped.
#[test]
fn a_stop_is_never_lost() {
  let checks: Vec<Checking> = (0..20_000).map(|_| Checking::default()).collect();
  let told = AtomicU64::new(0);
  std::thread::scope(|s| {
    // Presses Cancel without a pause, so that some of the presses fall into the middle of a start.
    s.spawn(|| {
      for c in &checks {
        while c.ask_to_stop().is_none() {
          std::hint::spin_loop();
        }
        told.fetch_add(1, Ordering::SeqCst);
      }
    });
    let mut lost = 0;
    for (i, c) in checks.iter().enumerate() {
      let turn = c.begin().unwrap();
      while told.load(Ordering::SeqCst) <= i as u64 {
        std::hint::spin_loop();
      }
      lost += usize::from(!turn.stopped());
    }
    assert_eq!(lost, 0);
  });
}

#[test]
fn a_check_that_is_refused_does_not_take_the_stop_away() {
  let c = Checking::default();
  let turn = c.begin().unwrap();
  assert_eq!(c.ask_to_stop(), Some(turn.run));
  assert!(c.begin().is_err());
  assert!(turn.stopped());
  assert_eq!(c.ask_to_stop(), Some(turn.run));
}

/// Kotlin's answer, as it is written there.
#[test]
fn what_kotlin_answers_is_read() {
  let r: Ran = serde_json::from_str(r#"{"end":"exited","exitCode":3,"millis":7,"list":"/c/l","log":"/c/g"}"#).unwrap();
  assert_eq!((r.end, r.exit_code, r.millis), (End::Exited, 3, 7));
  let r: Ran = serde_json::from_str(r#"{"end":"taken"}"#).unwrap();
  assert_eq!((r.end, r.exit_code), (End::Taken, 0));
  let kotlin = [
    include_str!("../android/src/main/java/com/mgmat/soundhood/ytdl/Rclone.kt"),
    include_str!("../android/src/main/java/com/mgmat/soundhood/ytdl/LookWords.kt"),
    include_str!("../android/src/main/java/com/mgmat/soundhood/ytdl/YtdlPlugin.kt"),
  ]
  .concat();
  for word in ["exited", "stopped", "silent", "taken", "engine", "login", "offline"] {
    assert!(kotlin.contains(&format!("\"{word}\"")), "{word}");
  }
  for name in ["end", "exitCode", "millis", "list", "log"] {
    assert!(kotlin.contains(&format!("put(\"{name}\"")), "{name}");
  }
  for name in ["words", "run"] {
    assert!(kotlin.contains(&format!("var {name}:")), "{name}");
  }
}
