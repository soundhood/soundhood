//! Every name here is made up.

use super::*;

/// The other songs of the library.
fn library() -> Known {
  Known::of([
    "Mira Velloux",
    "Mira Velloux",
    "Mira Velloux, Orrin Tal",
    "The Paper Kites Club",
    "The Paper Kites Club",
    "Harlow & Pine",
    "Harlow & Pine",
    "Velvet Motorway",
    "Velvet Motorway",
    "Velvet Motorway",
    "Once Heard",
    "a-ro",
    "a-ro",
    "Various Artists",
    "Various Artists",
    "",
  ])
}

/// A song that came from a link, in a file of its title as a download names it.
fn link(title: &str, artist: &str) -> Option<TitleFix> {
  let file = format!("{title}.m4a");
  let song = SongText {
    title,
    artist,
    album: "",
    file_name: &file,
    from_link: true,
  };
  suggest(&song, &library())
}

/// A song from anywhere else, in a file named "Title - Artist".
fn other(title: &str, artist: &str) -> Option<TitleFix> {
  let file = format!("{title} - {artist}.m4a");
  let song = SongText {
    title,
    artist,
    album: "Some Album",
    file_name: &file,
    from_link: false,
  };
  suggest(&song, &library())
}

#[track_caller]
fn certain(got: Option<TitleFix>, title: &str, artist: &str) {
  let got = got.unwrap_or_else(|| panic!("nothing for {title:?}"));
  let want = (title, artist, true);
  assert_eq!((got.title.as_str(), got.artist.as_str(), got.certain), want, "{got:?}");
}

#[track_caller]
fn check(got: Option<TitleFix>, title: &str, artist: &str) {
  let got = got.unwrap_or_else(|| panic!("nothing for {title:?}"));
  let want = (title, artist, false);
  assert_eq!((got.title.as_str(), got.artist.as_str(), got.certain), want, "{got:?}");
}

#[test]
fn the_songs_own_artist_goes_from_either_side() {
  let band = "Salt Harbour";
  for title in [
    "Glass Morning - Salt Harbour",
    "Salt Harbour - Glass Morning",
    "Salt Harbour \u{2013} Glass Morning",
    "Salt Harbour \u{2014} Glass Morning",
    "Salt Harbour \u{2212} Glass Morning",
    "Salt Harbour | Glass Morning",
    "Salt Harbour|Glass Morning",
    "Glass Morning \u{ff5c} Salt Harbour",
    "SALT HARBOUR - Glass Morning",
    "Salt Harbour -- Glass Morning",
    "Salt\u{a0}Harbour\u{a0}-\u{a0}Glass Morning",
    "Salt Harbour \"Glass Morning\"",
    "Salt Harbour - Glass Morning (Official Video)",
    "Salt Harbour: \u{201c}Glass Morning\u{201d}",
    "Salt Harbour \u{300c}Glass Morning\u{300d}",
    "Salt Harbour \u{ab}Glass Morning\u{bb}",
    "Salt Harbour 'Glass Morning'",
    "Salt Harbour \u{2018}Glass Morning\u{2019} Official MV",
    "Salt Harbour\u{300e}Glass Morning\u{300f}",
  ] {
    certain(link(title, band), "Glass Morning", band);
  }
  // Without a link too: such a title is nobody's.
  let bare = SongText {
    title: "Salt Harbour - Glass Morning",
    artist: band,
    file_name: "Salt Harbour - Glass Morning.mp3",
    ..SongText::default()
  };
  certain(suggest(&bare, &library()), "Glass Morning", band);
  certain(other("Glass Morning - Salt Harbour", band), "Glass Morning", band);
  // A hyphen inside a name is no separator, and nothing is cut in brackets or quotes.
  for title in [
    "a-ro",
    "Ice-Cold",
    "Glass-Salt Harbour",
    "Song (Salt Harbour - Demo)",
    "\"Salt Harbour - Glass\"",
  ] {
    assert_eq!(link(title, band), None, "{title}");
  }
}

#[test]
fn the_before_and_after_of_a_title_stay_as_written() {
  // Letters, signs and case of the title are the video's own.
  certain(
    link(
      "Salt Harbour - \u{c9}T\u{c9} (Part II) [feat. Orrin Tal]",
      "Salt Harbour",
    ),
    "\u{c9}T\u{c9} (Part II) [feat. Orrin Tal]",
    "Salt Harbour",
  );
  certain(link("Salt Harbour - ???", "Salt Harbour"), "???", "Salt Harbour");
  certain(
    link("Salt Harbour - Anti\u{2013}Hero", "Salt Harbour"),
    "Anti\u{2013}Hero",
    "Salt Harbour",
  );
  certain(
    link("Salt Harbour - Glass Morning (Club Mix)", "Salt Harbour"),
    "Glass Morning (Club Mix)",
    "Salt Harbour",
  );
  certain(
    link("Salt Harbour - Glass Morning (Live at Nowhere)", "Salt Harbour"),
    "Glass Morning (Live at Nowhere)",
    "Salt Harbour",
  );
  certain(
    link("Salt Harbour - Glass Morning - 2011 Remaster", "Salt Harbour"),
    "Glass Morning - 2011 Remaster",
    "Salt Harbour",
  );
  certain(
    link("Glass Morning - Live - Salt Harbour", "Salt Harbour"),
    "Glass Morning - Live",
    "Salt Harbour",
  );
  // Unchanged: there is nothing to say.
  for title in [
    "Glass Morning",
    "Glass Morning - Live",
    "Glass Morning (feat. Orrin Tal)",
    "Glass - Morning",
  ] {
    assert_eq!(link(title, "Salt Harbour").filter(|f| f.certain), None, "{title}");
  }
}

#[test]
fn several_artists_the_and_guests() {
  certain(
    link("Once Heard & Salt Harbour - Glass", "Salt Harbour, Once Heard"),
    "Glass",
    "Salt Harbour, Once Heard",
  );
  certain(
    link("Glass - Salt Harbour, Once Heard", "Salt Harbour & Once Heard"),
    "Glass",
    "Salt Harbour & Once Heard",
  );
  certain(
    link("Salt Harbour - Glass", "Salt Harbour, Once Heard"),
    "Glass",
    "Salt Harbour, Once Heard",
  );
  certain(
    link("Paper Kites Club - Glass", "The Paper Kites Club"),
    "Glass",
    "The Paper Kites Club",
  );
  certain(
    link("The Salt Harbour - Glass", "Salt Harbour"),
    "Glass",
    "Salt Harbour",
  );
  // A guest the tag does not have goes to the title, once.
  certain(
    link("Salt Harbour feat. Orrin Tal - Glass", "Salt Harbour"),
    "Glass (feat. Orrin Tal)",
    "Salt Harbour",
  );
  certain(
    link("Glass - Salt Harbour ft. Orrin Tal, Nell Ode", "Salt Harbour"),
    "Glass (feat. Orrin Tal, Nell Ode)",
    "Salt Harbour",
  );
  certain(
    link("Salt Harbour (feat. Orrin Tal) - Glass", "Salt Harbour"),
    "Glass (feat. Orrin Tal)",
    "Salt Harbour",
  );
  certain(
    link("Salt Harbour feat. Orrin Tal - Glass (with Orrin Tal)", "Salt Harbour"),
    "Glass (with Orrin Tal)",
    "Salt Harbour",
  );
  certain(
    link("Salt Harbour feat. Orrin Tal - Glass", "Salt Harbour, Orrin Tal"),
    "Glass",
    "Salt Harbour, Orrin Tal",
  );
  certain(
    link("Salt Harbour - Glass ft. Orrin Tal", "Salt Harbour"),
    "Glass ft. Orrin Tal",
    "Salt Harbour",
  );
  // The title names more artists than the tag: who they are is not sure.
  check(
    link("Salt Harbour x Mira Velloux - Glass", "Salt Harbour"),
    "Glass",
    "Salt Harbour, Mira Velloux",
  );
  check(
    link("Salt Harbour & Orrin Tal - Glass", "Salt Harbour"),
    "Glass",
    "Salt Harbour & Orrin Tal",
  );
  // A piece of a name that can be two is not the artist.
  check(link("Harlow - Glass", "Harlow & Pine"), "Glass", "Harlow & Pine");
  check(link("Pine - Glass", "Harlow & Pine"), "Glass", "Harlow & Pine");
  assert_eq!(other("Harlow - Glass", "Harlow & Pine"), None);
  certain(link("Pine & Harlow - Glass", "Harlow & Pine"), "Glass", "Harlow & Pine");
  certain(
    link("Salt Harbour - Don't 'Go'", "Salt Harbour"),
    "Don't 'Go'",
    "Salt Harbour",
  );
  certain(
    link("Salt Harbour 'Don't Go'", "Salt Harbour"),
    "Don't Go",
    "Salt Harbour",
  );
  assert_eq!(link("Rockin' 'round", "Salt Harbour"), None);
  // Only a second artist of the tag: it may be who made the remix.
  check(
    link("Glass - Once Heard", "Salt Harbour, Once Heard"),
    "Glass",
    "Salt Harbour, Once Heard",
  );
  assert_eq!(other("Glass - Once Heard", "Salt Harbour, Once Heard"), None);
  assert_eq!(
    other("Glass - Salt Harbour vs Once Heard", "Salt Harbour, Once Heard"),
    None
  );
}

#[test]
fn words_about_the_video_go() {
  for title in [
    "Glass Morning (Official Video)",
    "Glass Morning (Official\u{a0}Video)",
    "Glass Morning [Official Music Video]",
    "Glass Morning (Official Video) [4K]",
    "Glass Morning (Official Archive Video)",
    "Glass Morning (Lyric Video)",
    "Glass Morning (Lyrics)",
    "Glass Morning (Visualizer)",
    "Glass Morning (Audio)",
    "Glass Morning [HD]",
    "Glass Morning (Video Oficial)",
    "Glass Morning (Clip Officiel)",
    "Glass Morning (Offizielles Musikvideo)",
    "Glass Morning (Official M/V)",
    "Glass Morning \u{3010}Official Video\u{3011}",
    "Glass Morning | Official Video",
    "Glass Morning \u{ff5c} Official Video",
    "Glass Morning // Official Video",
    "Glass Morning - Official Video",
    "Glass Morning - Official Lyric Video HD",
    "Glass Morning Official Video",
    "Glass Morning Official Music Video HD",
    "Glass Morning Lyric Video",
    "(Official Video) Glass Morning",
  ] {
    certain(link(title, "Salt Harbour"), "Glass Morning", "Salt Harbour");
    certain(other(title, "Salt Harbour"), "Glass Morning", "Salt Harbour");
  }
  certain(
    link("Glass (Official Video) ft. Orrin Tal", "Salt Harbour"),
    "Glass ft. Orrin Tal",
    "Salt Harbour",
  );
  certain(
    link("Glass (Official Video) (Live)", "Salt Harbour"),
    "Glass (Live)",
    "Salt Harbour",
  );
  certain(
    link("Someone Official Video", "Salt Harbour"),
    "Someone",
    "Salt Harbour",
  );
  // These can be the title's own words: shown, never done by itself, and only where a video can be behind it.
  for title in [
    "Glass Morning | Audio",
    "Glass Morning | Lyrics",
    "Glass Morning HD",
    "Glass Morning with Lyrics",
  ] {
    check(link(title, "Salt Harbour"), "Glass Morning", "Salt Harbour");
    assert_eq!(other(title, "Salt Harbour"), None, "{title}");
  }
}

#[test]
fn titles_with_such_words_of_their_own_stay() {
  for title in [
    "Video Ended the Radio Days",
    "Gone to Video",
    "Audio",
    "Video",
    "Lyrics",
    "Official Girl",
    "Official",
    "HD",
    "Not an Official Video",
    "This Is Not a Music Video",
    "Love in HD",
    "Glass (Live)",
    "Glass (Official Live Video)",
    "Glass (Acoustic Video)",
    "Glass (Video Edit)",
    "Glass (Radio Edit)",
    "Glass (Official Remix)",
    "Glass (HD Remaster)",
    "Glass (Official Video Remastered)",
    "Glass (Extended Video Version)",
    "Glass (Official Instrumental)",
    "Glass (Demo Audio)",
    "Glass (Video Games)",
    "Glass (Part 2)",
    "Glass (1999)",
    "Glass (Full Moon)",
    "(Official Video)",
    "Live (Official Video)",
  ] {
    assert_eq!(link(title, "Salt Harbour"), None, "{title}");
    assert_eq!(other(title, "Salt Harbour"), None, "{title}");
  }
  // The other side is the title, whatever it is called; alone it would be the artist's name or a version.
  for title in [
    "Salt Harbour - Official Video",
    "Salt Harbour (Official Video)",
    "Salt Harbour | Official Audio",
  ] {
    assert_eq!(link(title, "Salt Harbour"), None, "{title}");
  }
  check(link("Salt Harbour - Audio", "Salt Harbour"), "Audio", "Salt Harbour");
  check(link("Salt Harbour - Video", "Salt Harbour"), "Video", "Salt Harbour");
  certain(
    link("Salt Harbour - Official Girl", "Salt Harbour"),
    "Official Girl",
    "Salt Harbour",
  );
  assert_eq!(
    link("Velvet Motorway | Official Video", "Some Uploader"),
    None,
    "an artist of other songs"
  );
}

#[test]
fn versions_are_never_titles() {
  for title in [
    "Salt Harbour - 2015 Remaster",
    "Salt Harbour - Remastered",
    "Salt Harbour - Live",
    "Salt Harbour - Live at Nowhere",
    "Salt Harbour - Radio Edit",
    "Salt Harbour - Orrin Tal Remix",
    "Salt Harbour - Acoustic",
    "Salt Harbour - Part 2",
    "Salt Harbour - Pt. II",
    "Salt Harbour - feat. Orrin Tal",
    "Salt Harbour - Vs Once Heard",
    "Salt Harbour - Salt Harbour",
    "Salt Harbour - ",
    "Salt Harbour - ()",
    "Salt Harbour -",
  ] {
    assert_eq!(link(title, "Salt Harbour"), None, "{title}");
    assert_eq!(other(title, "Salt Harbour"), None, "{title}");
  }
  // A song named after the band, and songs whose other side is a version.
  for (title, artist) in [
    ("Once Heard - 2015 Remaster", "Once Heard"),
    ("Glass - Remastered 2011", "Salt Harbour"),
    ("Glass - Once Heard Remix", "Salt Harbour, Once Heard"),
    ("Salt Harbour - Once Heard Remix", "Salt Harbour, Once Heard"),
    ("Glass - From \"A Made Up Film\"", "Salt Harbour"),
    ("Glass - 1997", "Salt Harbour"),
    ("Glass - Otro Nombre", "Salt Harbour"),
    ("Glass - feat. Once Heard", "Salt Harbour, Once Heard"),
    ("Salt Harbour - Some Cut", "Salt Harbour"),
  ] {
    assert_eq!(other(title, artist), None, "{title}");
  }
  // A word that is a version or a song, and a year: only to check.
  check(link("Salt Harbour - Radio", "Salt Harbour"), "Radio", "Salt Harbour");
  check(link("Salt Harbour - 1987", "Salt Harbour"), "1987", "Salt Harbour");
  check(
    link("Salt Harbour - Glass Live", "Salt Harbour"),
    "Glass Live",
    "Salt Harbour",
  );
  // A band with a version's name.
  check(link("Glass Morning - Live", "Live"), "Glass Morning", "Live");
  assert_eq!(other("Glass Morning - Live", "Live"), None);
}

#[test]
fn channels_lose_their_ending_where_the_name_is_written_down() {
  certain(
    link("The Glass Men - Morning", "TheGlassMenVEVO"),
    "Morning",
    "The Glass Men",
  );
  certain(
    link("Salt Harbour - Morning", "Salt Harbour - Topic"),
    "Morning",
    "Salt Harbour",
  );
  certain(
    link("SALT HARBOUR - Morning", "Salt Harbour Official"),
    "Morning",
    "Salt Harbour",
  );
  certain(
    link("Salt Harbour - Morning", "Salt Harbour Offiziell"),
    "Morning",
    "Salt Harbour",
  );
  certain(
    link("Morning - Salt Harbour", "SaltHarbourOfficial"),
    "Morning",
    "Salt Harbour",
  );
  certain(
    link("Salt Harbour - Morning (Official Video)", "SaltHarbourVEVO"),
    "Morning",
    "Salt Harbour",
  );
  certain(
    link("Salt Harbour feat. Orrin Tal - Morning", "SaltHarbourVEVO"),
    "Morning (feat. Orrin Tal)",
    "Salt Harbour",
  );
  certain(
    link("PAPER KITES CLUB - Morning", "ThePaperKitesClubVEVO"),
    "Morning",
    "The Paper Kites Club",
  );
  // The title is right: the name has to be known from other songs.
  certain(
    link("Morning", "ThePaperKitesClubVEVO"),
    "Morning",
    "The Paper Kites Club",
  );
  certain(other("Morning", "MiraVellouxVEVO"), "Morning", "Mira Velloux");
  certain(
    link("Morning (Official Video)", "MiraVellouxVEVO"),
    "Morning",
    "Mira Velloux",
  );
  check(link("Morning", "SaltHarbourVEVO"), "Morning", "Salt Harbour");
  check(link("Morning", "Salt Harbour Official"), "Morning", "Salt Harbour");
  // The sure part goes alone.
  certain(
    link("Morning (Official Video)", "SaltHarbourVEVO"),
    "Morning",
    "SaltHarbourVEVO",
  );
  // A word that can be part of the name.
  check(
    link("Salt Harbour - Morning", "Salt Harbour Music"),
    "Morning",
    "Salt Harbour",
  );
  for artist in [
    "Salt Harbour Music",
    "Unofficial",
    "Official Harbour",
    "Vevo",
    "Salt Official",
  ] {
    assert_eq!(other("Morning", artist), None, "{artist}");
  }
  assert_eq!(link("Morning", "Salt Harbour TV"), None);
  check(link("Morning", "Velvet Motorway TV"), "Morning", "Velvet Motorway");
}

#[test]
fn an_uploader_is_not_the_artist() {
  // Exactly one side is an artist of other songs.
  certain(link("Mira Velloux - Glass", "Some Uploader"), "Glass", "Mira Velloux");
  certain(link("Glass - Mira Velloux", "Some Uploader"), "Glass", "Mira Velloux");
  certain(
    link("MIRA VELLOUX \u{2013} Glass (Live)", "Some Uploader"),
    "Glass (Live)",
    "Mira Velloux",
  );
  certain(link("Paper Kites Club - Glass", ""), "Glass", "The Paper Kites Club");
  certain(
    link("Harlow and Pine - Glass", "Some Uploader"),
    "Glass",
    "Harlow & Pine",
  );
  certain(
    link("Mira Velloux feat. Nell Ode - Glass", "Some Uploader"),
    "Glass (feat. Nell Ode)",
    "Mira Velloux",
  );
  certain(link("Mira Velloux \"Glass\"", "Some Uploader"), "Glass", "Mira Velloux");
  // Known from one song, from none, or both sides known: only the usual order, to check.
  check(link("Once Heard - Glass", "Some Uploader"), "Glass", "Once Heard");
  check(link("Glass - Once Heard", "Some Uploader"), "Glass", "Once Heard");
  check(link("Nell Ode - Glass", "Some Uploader"), "Glass", "Nell Ode");
  check(
    link("Mira Velloux - Velvet Motorway", "Some Uploader"),
    "Velvet Motorway",
    "Mira Velloux",
  );
  check(
    link("Mira Velloux - Once Heard", "Some Uploader"),
    "Once Heard",
    "Mira Velloux",
  );
  check(
    link("Mira Velloux - Glass (Nell Ode Remix)", "Some Uploader"),
    "Glass (Nell Ode Remix)",
    "Mira Velloux",
  );
  // The uploader is an artist of other songs: then he may be right.
  check(link("Mira Velloux - Glass", "Velvet Motorway"), "Glass", "Mira Velloux");
  assert_eq!(link("Nell Ode - Glass", "Velvet Motorway"), None);
  // A song with details of its own, and one that came from elsewhere, keep their artist.
  for (album, file, from_link) in [
    ("Some Album", "Nell Ode - Glass.m4a", true),
    ("", "Nell Ode - Glass - Some Band.m4a", true),
    ("", "Nell Ode - Glass.m4a", false),
  ] {
    let song = SongText {
      title: "Nell Ode - Glass",
      artist: "Some Band",
      album,
      file_name: file,
      from_link,
    };
    assert_eq!(suggest(&song, &library()), None, "{file}");
  }
}

#[test]
fn what_is_no_single_song_is_left_alone() {
  for title in [
    "Mira Velloux - Deep Summer Mix 2024",
    "Mira Velloux - Live at Nowhere Festival (DJ Set)",
    "Mira Velloux - Boiler Room Nowhere",
    "Mira Velloux - Full Album",
    "Mira Velloux - Glass (Karaoke Version)",
    "Mira Velloux - Glass (Cover by Nell Ode)",
    "Mira Velloux - Glass (Nightcore)",
    "Mira Velloux - Glass (Slowed + Reverb)",
    "Mira Velloux - Glass Part 2",
    "Some Podcast - Episode 12",
    "Best of Mira Velloux - 2 Hours",
    "Nell Ode - Glass - Something Else",
    "Nell Ode | Glass | Something | Else",
    "01 - 02",
    "Glass - Official Video",
    "Glass - Nell Ode Remix",
    "Official Video - Glass",
  ] {
    let got = link(title, "Some Uploader").filter(|f| f.artist != "Some Uploader" || f.certain);
    assert!(
      got.is_none_or(|f| f.title == "Glass" && f.artist == "Some Uploader"),
      "{title}"
    );
  }
  assert_eq!(link("Glass - Various Artists", "Various Artists"), None);
}

#[test]
fn classical_works_keep_their_composer() {
  for (title, artist) in [
    ("Telemann - Nocturne in E Flat Major", "Some Uploader"),
    ("Scriabin - Raindrops", "Some Uploader"),
    ("Nell Smetana - Raindrops", "Nell Smetana"),
    ("Nell Ode - Sonata No. 3", "Nell Ode"),
    ("Nell Ode - Glass, Op. 27", "Some Uploader"),
    ("Nell Ode - Study in D Minor", "Nell Ode"),
    ("Glass in C Major - Nell Ode", "Nell Ode"),
  ] {
    assert_eq!(link(title, artist), None, "{title}");
  }
}

#[test]
fn more_parts_than_two() {
  check(
    link("Salt Harbour - Glass | Some Label", "Salt Harbour"),
    "Glass",
    "Salt Harbour",
  );
  certain(
    link("Salt Harbour - Glass | Official Video | Some Label", "Salt Harbour"),
    "Salt Harbour - Glass | Some Label",
    "Salt Harbour",
  );
  assert_eq!(link("Salt Harbour - Some Album - Glass", "Salt Harbour"), None);
  assert_eq!(link("Salt Harbour - Glass - Salt Harbour", "Salt Harbour"), None);
  assert_eq!(other("Salt Harbour - Glass | Some Label", "Salt Harbour"), None);
}

#[test]
fn a_colon_is_only_to_check() {
  check(link("Salt Harbour: Glass", "Salt Harbour"), "Glass", "Salt Harbour");
  assert_eq!(other("Salt Harbour: Glass", "Salt Harbour"), None);
  assert_eq!(link("Glass: Salt Harbour", "Salt Harbour"), None);
  assert_eq!(link("Suite: Glass", "Salt Harbour"), None);
}

#[test]
fn what_was_put_right_stays_so() {
  for (title, artist) in [
    (
      "Salt Harbour feat. Orrin Tal \u{2013} GLASS \u{ff5c} Official Video",
      "Salt Harbour",
    ),
    ("Salt Harbour - Morning", "SaltHarbourVEVO"),
    ("Mira Velloux - Glass (Live)", "Some Uploader"),
    ("Glass Morning (Official Video) [4K]", "Salt Harbour"),
    ("Salt Harbour - Glass - 2011 Remaster", "Salt Harbour"),
  ] {
    let file = format!("{title}.m4a");
    let first = link(title, artist).unwrap();
    assert!(first.certain, "{title}");
    let again = SongText {
      title: &first.title,
      artist: &first.artist,
      album: "",
      file_name: &file,
      from_link: true,
    };
    assert_eq!(suggest(&again, &library()), None, "{title}");
  }
}

#[test]
fn reasons_are_plain() {
  let why = |title, artist| link(title, artist).unwrap().reason;
  assert_eq!(
    why("Glass - Salt Harbour", "Salt Harbour"),
    "The artist is in the title too."
  );
  assert_eq!(
    why("Glass (Official Video)", "Salt Harbour"),
    "The title has words about the video."
  );
  assert_eq!(
    why("Salt Harbour - Glass (Official Video)", "SaltHarbourVEVO"),
    "The artist is in the title too. The title has words about the video. The artist is the name of a channel."
  );
  assert_eq!(why("Glass", "SaltHarbourVEVO"), "The artist is the name of a channel.");
  assert_eq!(
    why("Mira Velloux - Glass", "Some Uploader"),
    "The title names an artist you have other songs of."
  );
  assert_eq!(
    why("Nell Ode - Glass", "Some Uploader"),
    "The title looks like artist and song. The artist may only be a channel."
  );
}

#[test]
fn known_artists_are_counted_without_the_song_itself() {
  let k = library();
  assert_eq!(k.songs("mira velloux", "Nobody"), 3);
  assert_eq!(k.songs("Mira Velloux", "Mira Velloux"), 2);
  assert_eq!(k.songs("Orrin Tal", "Mira Velloux, Orrin Tal"), 0);
  assert_eq!(k.songs("Paper Kites Club, The", ""), 2);
  assert_eq!(k.songs("Various Artists", ""), 0);
  assert_eq!(k.songs("", ""), 0);
  assert_eq!(k.spelling("MIRA VELLOUX", "").as_deref(), Some("Mira Velloux"));
  assert_eq!(k.spelling("once heard", "Once Heard"), None);
  assert_eq!(
    k.unglued("ThePaperKitesClub", "").as_deref(),
    Some("The Paper Kites Club")
  );
  assert_eq!(k.unglued("Nobody", ""), None);
}

/// Titles are other people's text: nothing in them may panic or run away.
#[test]
fn any_text_is_read_without_trouble() {
  let mut seed = 7u32;
  let mut next = |n: usize| {
    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    (seed >> 8) as usize % n
  };
  let parts = [
    "Salt Harbour",
    " - ",
    "-",
    " | ",
    "\u{ff5c}",
    "(",
    ")",
    "[",
    "]",
    "\"",
    "\u{201c}",
    "\u{201d}",
    "Official",
    "Video",
    " ",
    "\u{a0}",
    "feat. ",
    "x",
    "&",
    "\u{301}",
    "\u{1f3b5}",
    "\u{df}",
    "\u{130}",
    "VEVO",
    "Live",
    "//",
    ":",
    "\u{300c}",
    "\u{300d}",
    ", ",
    "\0",
    "1987",
  ];
  let known = library();
  for _ in 0..5_000 {
    let make =
      |next: &mut dyn FnMut(usize) -> usize| -> String { (0..next(9)).map(|_| parts[next(parts.len())]).collect() };
    let (title, artist, file_name) = (make(&mut next), make(&mut next), make(&mut next));
    let song = SongText {
      title: &title,
      artist: &artist,
      album: "",
      file_name: &file_name,
      from_link: next(2) == 0,
    };
    if let Some(f) = suggest(&song, &known) {
      assert!(
        !f.title.trim().is_empty() && f.title == f.title.trim(),
        "{title:?} {f:?}"
      );
      assert!(f.title != title.trim() || f.artist != artist.trim(), "{title:?} {f:?}");
    }
  }
  for long in [
    "(".repeat(5000),
    "a - ".repeat(5000),
    "\u{e9}".repeat(501),
    "\"a - ".repeat(100),
  ] {
    let _ = link(&long, "Salt Harbour");
    let _ = link("Glass - Salt Harbour", &long);
  }
}
