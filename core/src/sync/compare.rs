//! How Proton Drive's list and the phone's files differ. Files are the same file when their paths are equal in
//! comparison form (NFC, lower case); only names, sizes and whether a SHA1 is there are looked at.

use super::listing::RemoteFile;
use super::phone::PhoneFile;
use super::scope::{is_lyrics_text, scope, stem, Scope};
use crate::model::RelPath;
use serde::Serialize;
use std::collections::{BTreeMap, HashSet};

/// The most file names kept of one group. What is found is copied and sent around, so never a whole list.
pub const EXAMPLES: usize = 5;

/// How many files, and the names of the first few (without their folders).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Group {
  pub count: usize,
  pub names: Vec<String>,
}

impl Group {
  pub fn add(&mut self, rel: &RelPath) {
    self.add_name(rel.file_name());
  }

  pub fn add_name(&mut self, name: &str) {
    self.count += 1;
    if self.names.len() < EXAMPLES {
      self.names.push(name.to_string());
    }
  }
}

/// One kind of file on the two sides.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Kind {
  /// With the same size, another one or one Proton Drive does not say.
  pub both: usize,
  /// Of those, the ones whose size is another.
  pub other_size: Group,
  pub only_proton: Group,
  pub only_phone: Group,
}

/// A song on both with the same size, to compare byte by byte with the SHA1 Proton Drive has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pair {
  /// As the phone spells it.
  pub rel: RelPath,
  pub size: u64,
  pub sha1: String,
}

/// What [`compare`] found.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Compared {
  pub songs: Kind,
  pub lyrics: Kind,
  pub playlists: Kind,
  /// Songs on both with the same size, but nothing on Proton Drive to compare their bytes with.
  pub not_comparable: usize,
  pub no_sha1: Group,
  pub no_size: Group,
  pub empty_proton: Group,
  pub empty_phone: Group,
  /// Names that exist more than once on one side. Their files are in no other count.
  pub twice_proton: Group,
  pub twice_phone: Group,
  pub clashes: Group,
  #[serde(skip)]
  pub pairs: Vec<Pair>,
  /// Folders with songs, to find again by their path: those with the most songs only Proton Drive has first.
  #[serde(skip)]
  pub folders: Vec<RelPath>,
}

#[derive(Default)]
struct Spot<'a> {
  proton: Vec<&'a RemoteFile>,
  phone: Vec<&'a PhoneFile>,
}

/// Counts what the two sides have. `proton` and `phone` may be in any order and may hold files of any kind.
pub fn compare(proton: &[RemoteFile], phone: &[PhoneFile]) -> Compared {
  let mut out = Compared::default();
  let songs: HashSet<String> = proton
    .iter()
    .map(|f| &f.rel)
    .chain(phone.iter().map(|f| &f.rel))
    .filter(|rel| scope(rel) == Scope::Song)
    .map(stem)
    .collect();
  let of = |rel: &RelPath| match scope(rel) {
    Scope::Text if is_lyrics_text(rel, &songs) => Scope::Lyrics,
    Scope::Text => Scope::Out,
    other => other,
  };

  // Sorted, so the same files give the same examples.
  let mut spots: BTreeMap<String, Spot> = BTreeMap::new();
  for f in proton {
    spots.entry(f.rel.key()).or_default().proton.push(f);
  }
  for f in phone {
    spots.entry(f.rel.key()).or_default().phone.push(f);
  }

  // Per folder: songs on Proton Drive, and those of them only there.
  let mut folders: BTreeMap<String, (RelPath, usize, usize)> = BTreeMap::new();
  for spot in spots.values() {
    let Some(rel) = spot
      .proton
      .first()
      .map(|f| &f.rel)
      .or(spot.phone.first().map(|f| &f.rel))
    else {
      continue;
    };
    let scope = of(rel);
    if scope == Scope::Out {
      continue;
    }
    if scope == Scope::Clash {
      out.clashes.add(rel);
      continue;
    }
    for f in &spot.proton {
      if f.sha1.is_none() {
        out.no_sha1.add(&f.rel);
      }
      match f.size {
        None => out.no_size.add(&f.rel),
        Some(0) => out.empty_proton.add(&f.rel),
        Some(_) => {}
      }
    }
    for f in spot.phone.iter().filter(|f| f.size == 0) {
      out.empty_phone.add(&f.rel);
    }
    if spot.proton.len() > 1 {
      out.twice_proton.add(rel);
    }
    if spot.phone.len() > 1 {
      out.twice_phone.add(rel);
    }
    if spot.proton.len() > 1 || spot.phone.len() > 1 {
      continue;
    }
    if let (Scope::Song, Some(f)) = (scope, spot.proton.first()) {
      if let Some(folder) = f.rel.parent() {
        let seen = folders.entry(folder.key()).or_insert((folder, 0, 0));
        seen.1 += 1;
        seen.2 += usize::from(spot.phone.is_empty());
      }
    }
    let kind = match scope {
      Scope::Song => &mut out.songs,
      Scope::Lyrics => &mut out.lyrics,
      Scope::Playlist => &mut out.playlists,
      // Counted above where something is odd about it; a cover is only ever added, never compared.
      _ => continue,
    };
    match (spot.proton.first(), spot.phone.first()) {
      (Some(there), Some(here)) => {
        kind.both += 1;
        match there.size {
          None => {}
          Some(size) if size != here.size => kind.other_size.add(&here.rel),
          Some(size) if scope == Scope::Song => match &there.sha1 {
            Some(sha1) => out.pairs.push(Pair {
              rel: here.rel.clone(),
              size,
              sha1: sha1.clone(),
            }),
            None => out.not_comparable += 1,
          },
          Some(_) => {}
        }
      }
      (Some(there), None) => kind.only_proton.add(&there.rel),
      (None, Some(here)) => kind.only_phone.add(&here.rel),
      (None, None) => {}
    }
  }
  let mut folders: Vec<_> = folders.into_values().collect();
  folders.sort_by(|a, b| (b.2, b.1).cmp(&(a.2, a.1)).then_with(|| a.0.cmp(&b.0)));
  out.folders = folders.into_iter().map(|(rel, _, _)| rel).collect();
  out
}

#[cfg(test)]
mod tests {
  use super::*;

  const SHA: &str = "a9993e364706816aba3e25717850c26c9cd0d89d";

  fn there(path: &str, size: Option<u64>, sha1: bool) -> RemoteFile {
    RemoteFile {
      rel: RelPath::new(path).unwrap(),
      size,
      sha1: sha1.then(|| SHA.into()),
    }
  }

  fn on_proton(path: &str, size: u64) -> RemoteFile {
    there(path, Some(size), true)
  }

  fn here(path: &str, size: u64) -> PhoneFile {
    PhoneFile {
      rel: RelPath::new(path).unwrap(),
      size,
    }
  }

  fn counts(k: &Kind) -> [usize; 4] {
    [k.both, k.other_size.count, k.only_proton.count, k.only_phone.count]
  }

  #[test]
  fn each_kind_is_counted_for_itself() {
    let c = compare(
      &[
        on_proton("Chill/a.m4a", 1),
        on_proton("Chill/b.m4a", 2),
        on_proton("Chill/c.m4a", 3),
        on_proton("Chill/a.lrc", 4),
        on_proton("Chill/c.txt", 4),
        on_proton("Chill/readme.txt", 4),
        on_proton("_Playlists/Gym.m3u8", 5),
        on_proton("_Playlists/_covers/Gym.jpg", 5),
        on_proton("_Soundhood/journal/x/2026-12.jsonl", 6),
        on_proton("Chill/cover.jpg", 7),
      ],
      &[
        here("Chill/a.m4a", 1),
        here("Chill/b.m4a", 22),
        here("Chill/d.m4a", 3),
        here("Chill/a.lrc", 4),
        here("Chill/d.txt", 4),
        here("_Playlists/Gym.m3u8", 55),
        here("_Playlists/Old.m3u8", 5),
      ],
    );
    assert_eq!(counts(&c.songs), [2, 1, 1, 1]);
    assert_eq!(counts(&c.lyrics), [1, 0, 1, 1]);
    assert_eq!(counts(&c.playlists), [1, 1, 0, 1]);
    assert_eq!(c.songs.other_size.names, ["b.m4a"]);
    assert_eq!(c.songs.only_proton.names, ["c.m4a"]);
    assert_eq!(c.songs.only_phone.names, ["d.m4a"]);
    let paths: Vec<_> = c.pairs.iter().map(|p| (p.rel.as_str(), p.size)).collect();
    assert_eq!(paths, [("Chill/a.m4a", 1)]);
    assert_eq!(c.not_comparable, 0);
  }

  #[test]
  fn another_case_or_unicode_form_is_the_same_file() {
    let c = compare(
      &[on_proton("chill/Caf\u{e9}.M4A", 1)],
      &[here("Chill/CAFE\u{301}.m4a", 1)],
    );
    assert_eq!(counts(&c.songs), [1, 0, 0, 0]);
    // The phone's file is read, so its spelling counts.
    assert_eq!(c.pairs[0].rel.as_str(), "Chill/CAFE\u{301}.m4a");
  }

  #[test]
  fn what_proton_does_not_say_is_a_group_of_its_own() {
    let c = compare(
      &[
        there("a.m4a", Some(1), false),
        there("b.m4a", None, true),
        there("c.m4a", Some(0), true),
        there("d.m4a", None, false),
        there("_Playlists/_covers/x.jpg", Some(0), false),
      ],
      &[here("a.m4a", 1), here("b.m4a", 2), here("c.m4a", 0), here("e.lrc", 0)],
    );
    assert_eq!(counts(&c.songs), [3, 0, 1, 0]);
    assert_eq!(c.no_sha1.names, ["x.jpg", "a.m4a", "d.m4a"]);
    assert_eq!(c.no_size.names, ["b.m4a", "d.m4a"]);
    assert_eq!(c.empty_proton.names, ["x.jpg", "c.m4a"]);
    assert_eq!(c.empty_phone.names, ["c.m4a", "e.lrc"]);
    // No SHA1: not compared. No size: not known to be the same size.
    assert_eq!(c.not_comparable, 1);
    assert_eq!(c.pairs.len(), 1);
  }

  #[test]
  fn a_name_twice_is_listed_and_in_no_other_count() {
    let c = compare(
      &[on_proton("A/x.m4a", 1), on_proton("a/X.m4a", 2), on_proton("y.m4a", 1)],
      &[here("A/x.m4a", 1), here("y.m4a", 1), here("Y.m4a", 1), here("z.m4a", 1)],
    );
    assert_eq!((c.twice_proton.count, c.twice_phone.count), (1, 1));
    assert_eq!(c.twice_proton.names, ["x.m4a"]);
    assert_eq!(counts(&c.songs), [0, 0, 0, 1]);
    assert!(c.pairs.is_empty());
  }

  #[test]
  fn name_clashes_are_listed_and_not_compared() {
    let c = compare(&[on_proton("a (# Name clash 2026-11-03 #).m4a", 1)], &[]);
    assert_eq!(c.clashes.count, 1);
    assert_eq!(counts(&c.songs), [0, 0, 0, 0]);
  }

  #[test]
  fn at_most_five_names_and_never_a_folder() {
    let many: Vec<_> = (0..40).map(|i| on_proton(&format!("Secret/{i:02}.m4a"), 1)).collect();
    let c = compare(&many, &[]);
    assert_eq!(c.songs.only_proton.count, 40);
    assert_eq!(
      c.songs.only_proton.names,
      ["00.m4a", "01.m4a", "02.m4a", "03.m4a", "04.m4a"]
    );
    let json = serde_json::to_string(&c).unwrap();
    assert!(!json.contains("Secret") && !json.contains(SHA), "{json}");
  }

  #[test]
  fn folders_with_songs_only_there_come_first() {
    let c = compare(
      &[
        on_proton("root.m4a", 1),
        on_proton("Both/a.m4a", 1),
        on_proton("Both/b.m4a", 1),
        on_proton("Two/a.m4a", 1),
        on_proton("Two/b.m4a", 1),
        on_proton("One/Deep/a.m4a", 1),
        on_proton("Lyrics/a.lrc", 1),
      ],
      &[here("Both/a.m4a", 1), here("Both/b.m4a", 1), here("Phone/a.m4a", 1)],
    );
    let folders: Vec<_> = c.folders.iter().map(RelPath::as_str).collect();
    assert_eq!(folders, ["Two", "One/Deep", "Both"]);
  }
}
