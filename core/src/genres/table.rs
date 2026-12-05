//! The table of real genres: every name in it, and the broad genre it belongs to, if any.
//!
//! `musicbrainz.txt` is the official list of MusicBrainz as it was fetched (LEGAL.md has the source, the
//! date and the licence). `table.tsv` gives each of its names a broad genre, or `-` for none;
//! `more.tsv` adds the names of ID3 and iTunes, of other shops and a few in other languages. Both were
//! gone through by hand and are only looked up here: no rule guesses a genre from a word.
//!
//! `-` means "a real name, but it says nothing about the broad genre" (Instrumental, Christmas Music), or
//! "nobody here could say for sure". A wrong genre is worse than none.

use super::{genre_key, GENRES};
use std::collections::HashMap;
use std::sync::LazyLock;

/// The genres songs are grouped under, as they are shown and written to files. Plain text without `/`,
/// `;` and `,`, which players take for the end of a genre.
pub const BROAD_GENRES: [&str; 25] = [
  "Rock",
  "Metal",
  "Punk",
  "Indie & Alternative",
  "Pop",
  "Singer-Songwriter",
  "Italian Songwriters",
  "Folk",
  "Country",
  "Blues",
  "Jazz",
  "Soul & R&B",
  "Funk & Disco",
  "Hip-Hop",
  "Electronic",
  "House & Techno",
  "Drum & Bass and Dubstep",
  "Ambient",
  "Reggae",
  "Dub",
  "Classical",
  "Film & Game Music",
  "Latin",
  "World",
  "Vocal & Easy Listening",
];

/// One genre of the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KnownGenre {
  /// Its name as the table has it ("thrash metal").
  pub name: &'static str,
  /// The one of [`BROAD_GENRES`] it belongs to; `None` when the name does not say.
  pub broad: Option<&'static str>,
  /// It is in the official list of MusicBrainz.
  pub official: bool,
}

/// The table's entry for a genre, however it is spelled ([`genre_key`]): `None` when it is no known genre.
pub fn known_genre(genre: &str) -> Option<KnownGenre> {
  TABLE.get(&genre_key(genre)).copied()
}

/// The same for MusicBrainz' own name of a genre, letter for letter: what users vote for under another spelling
/// ("hip-hop" for "hip hop") is no genre there.
pub fn official_genre(name: &str) -> Option<KnownGenre> {
  OFFICIAL_NAMES.get(name).copied()
}

const OFFICIAL: &str = include_str!("table.tsv");
const MORE: &str = include_str!("more.tsv");

/// The name of ID3 code 133. The standard's own name for this kind of punk is a slur; the app never
/// shows it.
pub(super) const CODE_133: &str = "Punk";

static TABLE: LazyLock<HashMap<String, KnownGenre>> = LazyLock::new(|| {
  let mut table = HashMap::new();
  for (text, official) in [(OFFICIAL, true), (MORE, false)] {
    for (name, broad) in rows(text) {
      // The first of two spellings is kept; the tests hold both to one broad genre.
      table
        .entry(genre_key(name))
        .or_insert(KnownGenre { name, broad, official });
    }
  }
  table
});

static OFFICIAL_NAMES: LazyLock<HashMap<&'static str, KnownGenre>> = LazyLock::new(|| {
  let of = |(name, broad)| {
    let g = KnownGenre {
      name,
      broad,
      official: true,
    };
    (name, g)
  };
  rows(OFFICIAL).map(of).collect()
});

/// The rows of a table file: a name, a tab, its broad genre or `-`.
fn rows(text: &'static str) -> impl Iterator<Item = (&'static str, Option<&'static str>)> {
  text.lines().filter_map(|line| {
    let (name, broad) = line.split_once('\t')?;
    Some((name, BROAD_GENRES.iter().find(|b| **b == broad.trim()).copied()))
  })
}

/// The name of an ID3 genre code by its number.
pub(super) fn numbered(code: usize) -> Option<&'static str> {
  match code {
    133 => Some(CODE_133),
    i => GENRES.get(i).copied(),
  }
}

#[cfg(test)]
mod tests {
  use super::super::code_name;
  use super::*;
  use std::collections::BTreeMap;

  fn broad(name: &str) -> Option<&'static str> {
    known_genre(name)
      .unwrap_or_else(|| panic!("{name} is not in the table"))
      .broad
  }

  #[test]
  fn the_table_is_the_official_list_and_nothing_else() {
    let official: Vec<&str> = include_str!("musicbrainz.txt")
      .lines()
      .filter(|l| !l.is_empty())
      .collect();
    let mut want = official.clone();
    let mut have: Vec<&str> = rows(OFFICIAL).map(|(n, _)| n).collect();
    want.sort_unstable();
    have.sort_unstable();
    assert_eq!(have, want);
    assert_eq!(official.len(), 2228);
    assert_eq!(rows(OFFICIAL).filter(|(_, b)| b.is_some()).count(), 1935);
    assert_eq!(rows(MORE).count(), 433);
    assert_eq!(rows(MORE).filter(|(_, b)| b.is_some()).count(), 388);
  }

  #[test]
  fn an_official_name_is_one_to_the_letter() {
    assert_eq!(official_genre("hip hop").map(|g| g.broad), Some(Some("Hip-Hop")));
    for spelling in [
      "hip-hop",
      "hiphop",
      "hip-hop/rap",
      "Hip Hop",
      "rap",
      "psy-trance",
      "soundtrack",
    ] {
      assert_eq!(official_genre(spelling), None, "{spelling}");
    }
    assert!(rows(OFFICIAL).all(|(name, _)| name == name.to_lowercase()));
  }

  #[test]
  fn every_row_is_whole_and_means_one_thing() {
    let mut seen: BTreeMap<String, (&str, Option<&str>)> = BTreeMap::new();
    for text in [OFFICIAL, MORE] {
      for line in text.lines() {
        let (name, to) = line.split_once('\t').expect(line);
        assert!(
          to == "-" || BROAD_GENRES.contains(&to),
          "{line}: no such broad genre (is a row misspelled?)"
        );
        assert_eq!(name, name.trim(), "{line}");
      }
      for (name, broad) in rows(text) {
        let key = genre_key(name);
        assert!(!key.is_empty(), "{name}");
        let first = *seen.entry(key).or_insert((name, broad));
        assert_eq!(first.1, broad, "{name} and {} are one genre", first.0);
      }
    }
  }

  #[test]
  fn the_broad_genres_are_their_own_and_can_be_written_to_files() {
    assert_eq!(BROAD_GENRES.len(), 25);
    for b in BROAD_GENRES {
      assert_eq!(broad(b), Some(b), "{b}");
      assert_eq!(
        super::super::split_genres(b),
        [b],
        "{b} is one genre, spelled like this"
      );
      assert!(b.is_ascii() && !b.contains(['/', ';', ',']), "{b}");
      let used = rows(OFFICIAL).chain(rows(MORE)).filter(|(_, x)| *x == Some(b)).count();
      assert!(used >= 2, "{b}");
    }
  }

  #[test]
  fn every_id3_code_names_a_known_genre() {
    for (i, name) in GENRES.iter().enumerate() {
      let shown = code_name(&i.to_string()).unwrap();
      // "Pop/Funk" is two genres of the table (broad_genres takes it apart).
      assert!(known_genre(shown).is_some() || shown == "Pop/Funk", "{i} {name}");
    }
    assert_eq!(numbered(17), Some("Rock"));
    assert_eq!(numbered(133), Some("Punk"));
    assert_eq!(numbered(192), None);
  }

  /// A sample of every broad genre, above all the names that are easy to get wrong.
  #[test]
  fn names_people_know_are_where_they_belong() {
    for (to, names) in [
      ("Rock", "hard rock, classic rock, progressive rock, psychedelic rock, new wave, krautrock, rockabilly, Rock & Roll, rock'n'roll, gothic rock, soft rock, pop rock, surf rock, power pop"),
      ("Metal", "heavy metal, thrash metal, nu metal, metalcore, black metal, grindcore, djent, Hair Metal"),
      ("Punk", "punk rock, hardcore punk, pop punk, emo, post-hardcore, ska punk, Oi"),
      ("Indie & Alternative", "indie, indie rock, alternative, Alternative Rock, shoegaze, dream pop, noise pop, jangle pop, grunge, britpop, post-punk, post-rock"),
      ("Pop", "synth-pop, Synthpop, electropop, indie pop, art pop, k-pop, J-Pop, dance-pop, city pop, kayokyoku, schlager"),
      ("Singer-Songwriter", "singer/songwriter, chanson, liedermacher"),
      ("Italian Songwriters", "canzone d'autore, cantautori, Cantautorato"),
      ("Folk", "irish folk, celtic, sea shanty, polka, Folk, World, & Country, folktronica, tarantella"),
      ("Country", "bluegrass, americana, honky tonk, Country & Western"),
      ("Blues", "delta blues, chicago blues, boogie-woogie"),
      ("Jazz", "bebop, swing, jazz fusion, acid jazz, nu jazz, big band, smooth jazz, ragtime"),
      ("Soul & R&B", "r&b, RnB, R&B/Soul, contemporary r&b, motown, gospel, neo-soul, doo wop"),
      ("Funk & Disco", "funk, disco, nu disco, italo-disco, boogie, go-go"),
      ("Hip-Hop", "hip hop, Rap, trap, Hip-Hop/Rap, boom bap, grime, drill, lo-fi hip hop, g-funk"),
      ("Electronic", "electronica, Elettronica, idm, trip-hop, downtempo, synthwave, industrial, chillwave, big beat, chiptune, vaporwave"),
      ("House & Techno", "house, deep house, techno, trance, psytrance, hardstyle, edm, dance, eurodance, french house, amapiano"),
      ("Drum & Bass and Dubstep", "drum and bass, DnB, jungle, dubstep, uk garage, breakbeat, neurofunk"),
      ("Ambient", "dark ambient, new age, drone, chillout, Meditation"),
      ("Reggae", "ska, dancehall, roots reggae, rocksteady, lovers rock, dub poetry, Roots/Lovers Rock/One Drop"),
      ("Dub", "dub, ambient dub, Dub Reggae"),
      ("Classical", "baroque, opera, symphony, string quartet, minimalism, gregorian chant, Neoclassical"),
      ("Film & Game Music", "soundtrack, Film Score, OST, Video Game Music, Anime, Colonna sonora"),
      ("Latin", "salsa, reggaeton, bossa nova, samba, tango, cumbia, latin jazz, afro-cuban jazz, son cubano, bachata"),
      ("World", "afrobeat, fado, flamenco, klezmer, bhangra, highlife, Worldwide, calypso, gamelan, rebetiko"),
      ("Vocal & Easy Listening", "easy listening, lounge, traditional pop, cabaret, chanson r\u{e9}aliste, Musicals, a cappella"),
    ] {
      // "Folk, World, & Country" is one name, as it is in a tag.
      let (one, rest) = match names.split_once("Folk, World, & Country, ") {
        Some((a, b)) => (Some("Folk, World, & Country"), format!("{a}{b}")),
        None => (None, names.to_string()),
      };
      for name in rest.split(", ").chain(one) {
        assert_eq!(broad(name), Some(to), "{name}");
      }
    }
  }

  #[test]
  fn some_real_names_have_no_broad_genre() {
    for name in [
      "instrumental",
      "experimental",
      "Christmas Music",
      "comedy",
      "spoken word",
      "Audiobook",
      "noise",
      "Other",
      "Oldies",
      "Garage",
      // Of several styles: "Reggae, Conscious", "rap, beat", "Jazz, Waltz", a rock ballad.
      "Conscious",
      "Beat",
      "waltz",
      "ballad",
    ] {
      assert_eq!(broad(name), None, "{name}");
    }
  }

  #[test]
  fn what_is_no_genre_is_not_in_the_table() {
    for text in [
      "",
      "dj set",
      "deep house mix",
      "techno mix",
      "The Beatles",
      "Queen",
      "Abbey Road",
      "official video",
      "summer",
      "party",
      "2015",
      "live",
      "Music",
      "People & Blogs",
    ] {
      assert_eq!(known_genre(text), None, "{text}");
    }
  }
}
