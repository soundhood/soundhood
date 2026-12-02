//! Reads what `rclone lsjson` wrote: one JSON object per line between `[` and `]`. A field that is missing or
//! odd is taken as not known, and a line that cannot be read costs that line only.

use super::compare::Group;
use crate::model::RelPath;
use serde_json::{Map, Value};
use std::io::BufRead;

/// One file as Proton Drive lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteFile {
  pub rel: RelPath,
  pub size: Option<u64>,
  /// 40 lower case hex digits, as whoever uploaded the file stored it.
  pub sha1: Option<String>,
}

/// Everything a listing holds, folders left out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listing {
  pub files: Vec<RemoteFile>,
  /// Lines and entries that could not be read.
  pub bad: usize,
  /// Files whose names this app cannot use: it would take a backslash for a folder, and a colon after the first
  /// letter for a drive.
  pub unusable: Group,
  /// It begins and ends as a list does. One that was cut off does not.
  pub whole: bool,
}

/// Reads a listing to its end, or to where the file can be read no further.
pub fn read(mut from: impl BufRead) -> Listing {
  let mut out = Listing::default();
  let (mut begun, mut ended, mut first) = (false, false, true);
  let mut line = Vec::new();
  loop {
    line.clear();
    match from.read_until(b'\n', &mut line) {
      Ok(0) => break,
      Ok(_) => {}
      Err(_) => {
        ended = false;
        out.bad += 1;
        break;
      }
    }
    let text = String::from_utf8_lossy(&line);
    let text = text.trim();
    if text.is_empty() {
      continue;
    }
    begun |= first && text.starts_with('[');
    first = false;
    ended = text.ends_with(']');
    // An object begins and ends with a brace, so what stands around it is the list's.
    let objects = text.trim_matches(|c: char| c.is_whitespace() || matches!(c, '[' | ']' | ','));
    if objects.is_empty() {
      continue;
    }
    match serde_json::from_str::<Vec<Value>>(&format!("[{objects}]")) {
      Ok(values) => values.iter().for_each(|v| entry(v, &mut out)),
      // Half a line may end in a bracket of a name.
      Err(_) => {
        out.bad += 1;
        ended = false;
      }
    }
  }
  out.whole = begun && ended;
  out
}

fn entry(value: &Value, out: &mut Listing) {
  let Some(object) = value.as_object() else {
    out.bad += 1;
    return;
  };
  if object.get("IsDir").and_then(Value::as_bool) == Some(true) {
    return;
  }
  let Some(path) = object.get("Path").and_then(Value::as_str).filter(|p| !p.is_empty()) else {
    out.bad += 1;
    return;
  };
  match RelPath::new(path) {
    Ok(rel) if !path.contains('\\') => out.files.push(RemoteFile {
      rel,
      size: object.get("Size").and_then(Value::as_u64),
      sha1: sha1(object),
    }),
    _ => out.unusable.add_name(path.rsplit('/').next().unwrap_or(path)),
  }
}

fn sha1(object: &Map<String, Value>) -> Option<String> {
  let hashes = object.get("Hashes")?.as_object()?;
  let (_, value) = hashes
    .iter()
    .find(|(name, _)| name.eq_ignore_ascii_case("sha1") || name.eq_ignore_ascii_case("sha-1"))?;
  let hex = value.as_str()?.trim().to_ascii_lowercase();
  (hex.len() == 40 && hex.bytes().all(|b| b.is_ascii_hexdigit())).then_some(hex)
}

#[cfg(test)]
mod tests {
  use super::*;

  const SHA: &str = "a9993e364706816aba3e25717850c26c9cd0d89d";

  fn read_text(text: &str) -> Listing {
    read(text.as_bytes())
  }

  fn paths(l: &Listing) -> Vec<&str> {
    l.files.iter().map(|f| f.rel.as_str()).collect()
  }

  #[test]
  fn a_listing_as_rclone_writes_it() {
    let l = read_text(&format!(
      "[\n{{\"Path\":\"Chill/a.m4a\",\"Name\":\"a.m4a\",\"Size\":12,\"ModTime\":\"2026-11-01T10:00:00Z\",\
       \"IsDir\":false,\"Hashes\":{{\"sha1\":\"{}\"}},\"ID\":\"x==\"}},\n\
       {{\"Path\":\"b.mp3\",\"Name\":\"b.mp3\",\"Size\":0,\"IsDir\":false}}\n]\n",
      SHA.to_uppercase()
    ));
    assert!(l.whole);
    assert_eq!(l.bad, 0);
    assert_eq!(paths(&l), ["Chill/a.m4a", "b.mp3"]);
    assert_eq!((l.files[0].size, l.files[0].sha1.as_deref()), (Some(12), Some(SHA)));
    assert_eq!((l.files[1].size, l.files[1].sha1.as_deref()), (Some(0), None));
  }

  #[test]
  fn an_empty_list_is_whole_and_nothing_at_all_is_not() {
    let empty = Listing {
      whole: true,
      ..Listing::default()
    };
    assert_eq!(read_text("[\n]\n"), empty);
    assert_eq!(read_text("[]"), empty);
    assert_eq!(read_text(""), Listing::default());
  }

  #[test]
  fn missing_and_odd_fields_are_not_known() {
    let l = read_text(&format!(
      "[\n{{\"Path\":\"a.m4a\"}},\n{{\"Path\":\"b.m4a\",\"Size\":-1,\"Hashes\":null}},\n\
       {{\"Path\":\"c.m4a\",\"Size\":\"12\",\"Hashes\":{{\"md5\":\"00\"}}}},\n\
       {{\"Path\":\"d.m4a\",\"Size\":1,\"Hashes\":{{\"sha1\":\"\"}}}},\n\
       {{\"Path\":\"e.m4a\",\"Size\":1.5,\"Hashes\":{{\"sha1\":\"not a hash, and as long as one would be.\"}}}},\n\
       {{\"Path\":\"f.m4a\",\"Size\":1,\"Hashes\":{{\"SHA-1\":\"{SHA}\"}}}},\n\
       {{\"Path\":\"Folder\",\"Size\":-1,\"IsDir\":true}}\n]"
    ));
    assert!(l.whole);
    assert_eq!(l.bad, 0);
    assert_eq!(paths(&l), ["a.m4a", "b.m4a", "c.m4a", "d.m4a", "e.m4a", "f.m4a"]);
    let sizes: Vec<_> = l.files.iter().map(|f| f.size).collect();
    assert_eq!(sizes, [None, None, None, Some(1), None, Some(1)]);
    let hashed: Vec<_> = l.files.iter().map(|f| f.sha1.is_some()).collect();
    assert_eq!(hashed, [false, false, false, false, false, true]);
  }

  #[test]
  fn a_bad_line_costs_that_line_only() {
    let mut text = b"[\n{\"Path\":\"a.m4a\",\"Size\":1},\n{\"Path\":\"b.m4a\",\"Si\n".to_vec();
    text.extend(b"{\"Path\":\"\"},\n{\"Path\":5},\n{\"Size\":3},\n7,\n");
    text.extend(b"{\"Path\":\"\xff.m4a\"},\n{\"Path\":\"c.m4a\"}\n]\n");
    let l = read(&text[..]);
    assert!(l.whole);
    // A name that is not valid text is kept as it can be shown.
    assert_eq!(paths(&l), ["a.m4a", "\u{fffd}.m4a", "c.m4a"]);
    assert_eq!(l.bad, 5);
  }

  #[test]
  fn names_this_app_cannot_use_are_listed_and_become_no_folders() {
    let l = read_text(
      "[\n{\"Path\":\"AC\\\\DC.m4a\"},\n{\"Path\":\"Rock/A\\\\B/c.m4a\"},\n{\"Path\":\"A:B.m4a\"},\n\
       {\"Path\":\"1: Intro/Song.m4a\"},\n{\"Path\":\"../up.m4a\"},\n{\"Path\":\"Rock/D: x.m4a\"}\n]",
    );
    assert!(l.whole);
    // A colon further on is no trouble.
    assert_eq!(paths(&l), ["Rock/D: x.m4a"]);
    assert_eq!(
      (l.bad, l.unusable.count, l.unusable.names.join("|").as_str()),
      (0, 5, "AC\\DC.m4a|c.m4a|A:B.m4a|Song.m4a|up.m4a")
    );
  }

  #[test]
  fn several_objects_on_a_line_and_brackets_in_names() {
    let l = read_text("[{\"Path\":\"[Live] a.m4a\"},{\"Path\":\"b [2024].m4a\"}]");
    assert!(l.whole);
    assert_eq!(paths(&l), ["[Live] a.m4a", "b [2024].m4a"]);
  }

  #[test]
  fn a_cut_off_list_is_not_whole() {
    let l = read_text("[\n{\"Path\":\"a.m4a\"},\n{\"Path\":\"b.m");
    assert_eq!((l.whole, l.bad, l.files.len()), (false, 1, 1));
    let l = read_text("[\n{\"Path\":\"a.m4a\"}");
    assert_eq!((l.whole, l.bad, l.files.len()), (false, 0, 1));
    assert!(!read_text("{\"Path\":\"a.m4a\"}\n]").whole);
    assert!(!read_text("[\n{\"Path\":\"b [2024]").whole);
  }
}
