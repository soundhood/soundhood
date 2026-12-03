//! The artists the library has songs of.

use crate::index::artists::split_artists;
use crate::text::{is_stand_in, key, name_key};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Who the songs of a library are by, counted by song.
#[derive(Clone, Debug, Default)]
pub struct Known {
  /// By [`name_key`].
  names: HashMap<String, Name>,
  /// The name keys behind a name without its spaces ("theknack").
  glued: HashMap<String, BTreeSet<String>>,
}

#[derive(Clone, Debug, Default)]
struct Name {
  songs: usize,
  /// How it is written, with how many songs write it so.
  spellings: BTreeMap<String, usize>,
}

/// The names one artist tag counts for: each credited artist, and the whole text when it is several.
fn names_in(artist: &str) -> BTreeMap<String, String> {
  let mut out = BTreeMap::new();
  let each = split_artists(artist).into_iter().map(|(name, _)| name);
  for name in each.chain([artist.trim().to_string()]) {
    if !name.is_empty() && !is_stand_in(&name) {
      out.entry(name_key(&name)).or_insert(name);
    }
  }
  out
}

impl Known {
  /// From the artist tag of every song, the ones asked about among them: each is left out when it is asked about.
  pub fn of<'a>(artists: impl IntoIterator<Item = &'a str>) -> Known {
    let mut out = Known::default();
    for artist in artists {
      for (id, name) in names_in(artist) {
        out.glued.entry(key(&name)).or_default().insert(id.clone());
        let n = out.names.entry(id).or_default();
        n.songs += 1;
        *n.spellings.entry(name).or_default() += 1;
      }
    }
    out
  }

  /// How many other songs `name` is an artist of: the one whose artist tag is `own` does not count.
  pub(super) fn songs(&self, name: &str, own: &str) -> usize {
    let id = name_key(name);
    let all = self.names.get(&id).map_or(0, |n| n.songs);
    all.saturating_sub(usize::from(names_in(own).contains_key(&id)))
  }

  /// `name` as other songs write it most often.
  pub(super) fn spelling(&self, name: &str, own: &str) -> Option<String> {
    let id = name_key(name);
    let mine = names_in(own).remove(&id);
    let spellings = &self.names.get(&id)?.spellings;
    let left = spellings
      .iter()
      .map(|(s, n)| (n - usize::from(mine.as_ref() == Some(s)), s));
    // The first in the alphabet when two are as frequent, so that the answer never changes by itself.
    let best = left
      .filter(|(n, _)| *n > 0)
      .reduce(|a, b| if b.0 > a.0 { b } else { a })?;
    Some(best.1.clone())
  }

  /// The artist of other songs that is `name` but for the spaces ("TheGlassMen" is "The Glass Men"), as they write it.
  /// `None` too when several are.
  pub(super) fn unglued(&self, name: &str, own: &str) -> Option<String> {
    let ids = self.glued.get(&key(name))?;
    let mut found = ids
      .iter()
      .filter_map(|id| self.names.get(id)?.spellings.keys().next())
      .filter_map(|any| self.spelling(any, own));
    let one = found.next()?;
    found.next().is_none().then_some(one)
  }
}
