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
  // As it stands there: one name can be two, or have a sign in it.
  for guest in [
    "AC/DX",
    "Harlow & Pine",
    "Flora + the Engine",
    "50/50",
    "Earth and Moon",
    "Sons With Wings",
    "Mira x Lo",
    "Orrin, The Maker",
    "Mira (of Pine)",
    "Anna\u{2013}Lena",
  ] {
    let want = format!("Glass (feat. {guest})");
    for side in [
      format!("Salt Harbour feat. {guest}"),
      format!("Salt Harbour (ft. {guest})"),
    ] {
      certain(link(&format!("{side} - Glass"), "Salt Harbour"), &want, "Salt Harbour");
      certain(link(&format!("Glass - {side}"), "Salt Harbour"), &want, "Salt Harbour");
    }
  }
  certain(
    link("Salt Harbour feat. AC/DX - Glass", "Salt Harbour, AC/DX"),
    "Glass",
    "Salt Harbour, AC/DX",
  );
  // Named only where a title names its guests.
  certain(
    link("Salt Harbour feat. Love - Love Me", "Salt Harbour"),
    "Love Me (feat. Love)",
    "Salt Harbour",
  );
  certain(
    link("Salt Harbour feat. AC/DX - Glass [ft. AC/DX]", "Salt Harbour"),
    "Glass [ft. AC/DX]",
    "Salt Harbour",
  );
  // The two places do not say the same.
  check(
    link("Salt Harbour feat. Mira & Lo - Glass (feat. Mira)", "Salt Harbour"),
    "Glass (feat. Mira) (feat. Mira & Lo)",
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
    "Glass Morning (Official Video Version)",
    "Glass Morning - Official Video - HD",
    "Glass Morning | Official Video | HD",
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
    // One word in brackets can be the title's own where no video is behind it.
    let one = ["(Lyrics)", "(Visualizer)", "(Audio)", "[HD]"];
    match one.iter().any(|o| title.ends_with(o)) {
      true => assert_eq!(other(title, "Salt Harbour"), None, "{title}"),
      false => certain(other(title, "Salt Harbour"), "Glass Morning", "Salt Harbour"),
    }
  }
  certain(link("Nell - Glass - Official Video - HD", "Nell"), "Glass", "Nell");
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
    "Glass Morning (In the Video)",
    "Glass Morning (In HD)",
    "Glass Morning (The Audio)",
    "Glass Morning - The Music Video",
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
    "Her Official Video",
    "First Lyric Video",
    "Our First Official Video",
    "My Best Official Video",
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
  // What is left is an artist of other songs.
  for channel in [CHANNEL_NAME, "NightlyLyrics", "NellOdeVEVO"] {
    assert_eq!(
      link("Velvet Motorway | Official Video", channel).filter(|f| f.title != "Velvet Motorway | Official Video"),
      None
    );
  }
  for title in ["Velvet Motorway (Official Video)", "Velvet Motorway | Official Video"] {
    check(link(title, "Nell Ode"), "Velvet Motorway", "Nell Ode");
    assert_eq!(other(title, "Nell Ode"), None);
    certain(link(title, "Mira Velloux"), "Velvet Motorway", "Mira Velloux");
  }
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
  // The band's name in front can be the song's: nothing without a link, at most a look with one.
  for version in [
    "Remix 2020",
    "Remixed by Orrin Tal",
    "Remixed 2018",
    "Mix by Orrin",
    "Mix 1",
    "Reimagined",
    "Re-Recorded",
    "Rerecorded",
    "Alternate Take",
    "Early Take",
    "Take Two",
    "Film Version",
    "Official Live Video",
    "Music Video Version",
    "Japan Bonus Track",
    "Tour Edition",
    "2020 Edition",
    "Club Version",
    "Christmas Version",
    "Duet Version",
    "Orrin's Version",
    "Reprise (Live)",
    "In Concert",
    "Directo",
    "Directo 2019",
    "Akustik",
    "Akustik Version",
    "Version Originale",
    "Version Fran\u{e7}aise",
    "Langversion",
    "en public",
    "en concert",
    "Backing Track",
    "Slowed Down",
    "Vocals Only",
    "Produced by Orrin",
    "Recorded at Nowhere Hall",
    "From \"A Made Up Film\"",
    "From the Vault",
    "Music from the Film",
    "with Orrin Tal",
    "Duet with Orrin",
    "Solo Piano",
    "8D Audio",
    "Dolby Atmos",
    "Unreleased",
    "(Reimagined)",
    "\u{30e9}\u{30a4}\u{30d6}",
    "(\u{30e9}\u{30a4}\u{30d6})",
    "\u{30ea}\u{30df}\u{30c3}\u{30af}\u{30b9}",
    "\u{30ab}\u{30e9}\u{30aa}\u{30b1}",
    "\u{30a2}\u{30b3}\u{30fc}\u{30b9}\u{30c6}\u{30a3}\u{30c3}\u{30af}",
    "\u{420}\u{435}\u{43c}\u{438}\u{43a}\u{441}",
    "\u{41b}\u{430}\u{439}\u{432}",
    "\u{410}\u{43a}\u{443}\u{441}\u{442}\u{438}\u{43a}\u{430}",
    "\u{b77c}\u{c774}\u{be0c}",
    "Intro",
    "B-Side",
  ] {
    let title = format!("Salt Harbour - {version}");
    let file = format!("01 {title}.mp3");
    let song = SongText {
      title: &title,
      artist: "Salt Harbour",
      album: "Salt Harbour",
      file_name: &file,
      from_link: false,
    };
    assert_eq!(suggest(&song, &library()), None, "{title}");
    let got = link(&title, "Salt Harbour").filter(|f| f.certain);
    assert_eq!(got, None, "{title}");
    let got = link(&format!("Mira Velloux - {version}"), CHANNEL_NAME).filter(|f| f.certain);
    assert_eq!(got, None, "{title}");
  }
  // Real titles with such a word in them.
  for song in [
    "Take the Ferry Along",
    "Any Road We Both Take",
    "Off the Side Track",
    "From the Orchard",
    "Live Like Rivers",
    "With a Lantern",
    "Mixed Weather",
    "Conversion Day",
    "Glass Morning (Club Mix)",
    "Glass Morning (Reimagined)",
    "Glass Morning (\u{30e9}\u{30a4}\u{30d6})",
    "Remarkable Nell",
    "Edit Me Out",
  ] {
    certain(
      link(&format!("Salt Harbour - {song}"), "Salt Harbour"),
      song,
      "Salt Harbour",
    );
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

/// A name only a channel has.
const CHANNEL_NAME: &str = "Nightly Lyrics";

#[test]
fn an_uploader_is_not_the_artist() {
  // "Artist - Song", exactly the first is an artist of other songs, and the tag is a channel's name.
  for channel in [
    CHANNEL_NAME,
    "NightlyLyrics",
    "Harbour Records",
    "Nightly TV",
    "Night Videos",
  ] {
    certain(link("Mira Velloux - Glass", channel), "Glass", "Mira Velloux");
  }
  certain(
    link("MIRA VELLOUX \u{2013} Glass (Live)", CHANNEL_NAME),
    "Glass (Live)",
    "Mira Velloux",
  );
  for extra in [
    "(Live at Nowhere)",
    "(2011 Remaster)",
    "[Remastered]",
    "(feat. Nell Ode)",
    "(Official Video)",
  ] {
    let want = format!("Glass {extra}").replace(" (Official Video)", "");
    certain(
      link(&format!("Mira Velloux - Glass {extra}"), CHANNEL_NAME),
      &want,
      "Mira Velloux",
    );
  }
  certain(
    link("Paper Kites Club - Glass", CHANNEL_NAME),
    "Glass",
    "The Paper Kites Club",
  );
  certain(link("Harlow and Pine - Glass", CHANNEL_NAME), "Glass", "Harlow & Pine");
  certain(
    link("Mira Velloux feat. Nell Ode - Glass", CHANNEL_NAME),
    "Glass (feat. Nell Ode)",
    "Mira Velloux",
  );
  certain(link("Mira Velloux \"Glass\"", CHANNEL_NAME), "Glass", "Mira Velloux");
  // The name can be a word of the song's title, and the tag an artist whose first song this is.
  for title in ["Glass - Mira Velloux", "Glass | Mira Velloux"] {
    for tag in [CHANNEL_NAME, "Nell Ode"] {
      check(link(title, tag), "Glass", "Mira Velloux");
    }
  }
  for tag in [
    "Nell Ode",
    "Some Uploader",
    "Nell Music",
    "The Nell Band",
    "NellOdeVEVO",
    "Nell Ode - Topic",
    "Nell Ode Official",
    "LyricVault",
    "Lyrics",
    "",
  ] {
    check(link("Mira Velloux - Glass", tag), "Glass", "Mira Velloux");
  }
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

/// Somebody else's song of the same name: never the known artist's without a look.
#[test]
fn a_cover_is_not_the_known_artists_song() {
  for extra in [
    "(Nell Ode Version)",
    "(Nell Ode)",
    "by Nell Ode",
    "(by Nell Ode)",
    "(performed by Nell Ode)",
    "(arr. Nell Ode)",
    "(Live by Nell Ode)",
    "(Acoustic Nell Ode)",
    "(Piano)",
    "(Piano Version)",
    "(Acoustic)",
    "(Metal Version)",
    "(Reggae Version)",
    "(Violin)",
    "(Female Version)",
    "(Drumless)",
    "(Guitar Playthrough)",
    "(Live Drum Cam)",
    "(Live Piano)",
    "(Live by Orrin)",
    "(Extended)",
    "(Demo)",
    "en espa\u{f1}ol",
    "by Orrin",
    "~ Nell Ode",
    "x Morning",
    "Fabric 2019",
  ] {
    for tag in ["Nell Ode", "Nell Ode Lyrics", CHANNEL_NAME] {
      let got = link(&format!("Mira Velloux - Glass {extra}"), tag).filter(|f| f.certain);
      assert_eq!(got, None, "{extra}, {tag}");
    }
    let got = link(&format!("Glass {extra} - Mira Velloux"), CHANNEL_NAME).filter(|f| f.certain);
    assert_eq!(got, None, "{extra}");
  }
  // The tag's own name in the title, also glued.
  for (title, tag) in [
    ("Mira Velloux - Nell Ode", "Nell Ode Lyrics"),
    ("Mira Velloux - Nell's Ode", "NellsOdeRecords"),
  ] {
    assert_eq!(link(title, tag).filter(|f| f.certain), None, "{title}");
  }
}

#[test]
fn what_is_no_single_song_is_left_alone() {
  for title in [
    "Mira Velloux - Type Beat",
    "Mira Velloux - Glass (Type Beat)",
    "Mira Velloux - Glass Review",
    "Mira Velloux - Press Conference",
    "Mira Velloux - Full Show",
    "Mira Velloux - Glass Guitar Playthrough",
    "Mira Velloux - Live Stream",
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
    for uploader in ["Some Uploader", CHANNEL_NAME] {
      let got = link(title, uploader).filter(|f| f.artist != uploader || f.certain);
      assert!(
        got.is_none_or(|f| f.title == "Glass" && f.artist == uploader),
        "{title}"
      );
    }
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
    ("Mira Velloux - Glass (Live)", CHANNEL_NAME),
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

/// What may be wrong about the artist of a song from a link: the offer, and the other way round.
fn offered(title: &str, artist: &str) -> Option<Offer> {
  let song = SongText {
    title,
    artist,
    file_name: "some video.m4a",
    from_link: true,
    ..SongText::default()
  };
  offer(&song, &library())
}

#[test]
fn another_artist_is_offered_both_ways_round() {
  let names = |title: &str, artist: &str| Names {
    title: title.into(),
    artist: artist.into(),
  };
  for (title, first, other) in [
    (
      "Nell Ode - Glass",
      names("Glass", "Nell Ode"),
      Some(names("Nell Ode", "Glass")),
    ),
    // An artist of other songs goes first, wherever the name stands, written as they write it.
    (
      "mira velloux - Glass",
      names("Glass", "Mira Velloux"),
      Some(names("mira velloux", "Glass")),
    ),
    (
      "Glass - Mira Velloux",
      names("Glass", "Mira Velloux"),
      Some(names("Mira Velloux", "Glass")),
    ),
    (
      "Nell Ode feat. Orrin Tal - Glass",
      names("Glass (feat. Orrin Tal)", "Nell Ode"),
      Some(names("Nell Ode feat. Orrin Tal", "Glass")),
    ),
    // The words about the video are certain to go, so they are gone here.
    (
      "Nell Ode - Glass (Official Video)",
      names("Glass", "Nell Ode"),
      Some(names("Nell Ode", "Glass")),
    ),
    // A number with a word can be a name.
    (
      "Nell Ode - 99 Nights",
      names("99 Nights", "Nell Ode"),
      Some(names("Nell Ode", "99 Nights")),
    ),
  ] {
    let got = offered(title, "Some Uploader").unwrap_or_else(|| panic!("nothing for {title:?}"));
    assert_eq!((got.names, got.other_way), (first, other), "{title}");
    assert!(!got.reason.is_empty());
  }
}

#[test]
fn nothing_is_offered_that_is_certain_or_keeps_the_artist() {
  for (title, artist) in [
    // Certain: a download writes it, nobody has to be asked.
    ("Glass - Salt Harbour", "Salt Harbour"),
    ("Salt Harbour - Glass (Official Video)", "SaltHarbourVEVO"),
    ("Mira Velloux - Glass", "Nightly Lyrics"),
    ("Glass (Official Video)", "Some Uploader"),
    // Somebody's own version, or no song.
    ("Nell Ode - Glass (Cover)", "Some Uploader"),
    ("Nell Ode - Glass (Karaoke Version)", "Some Uploader"),
    ("Nell Ode - Glass Reaction", "Some Uploader"),
    ("Glass", "Some Uploader"),
    ("", "Some Uploader"),
  ] {
    assert_eq!(offered(title, artist), None, "{title}");
  }
  // The artist is the tag's own, spelled out: one way only.
  let got = offered("Glass", "SaltHarbourVEVO").unwrap();
  assert_eq!((got.names.artist.as_str(), got.other_way), ("Salt Harbour", None));
}

#[test]
fn a_singer_is_looked_for_behind_a_channels_name() {
  for channel in [
    "Juna Vale Music",
    "JunaValeVEVO",
    "JunaVale",
    "Juna Vale - Topic",
    "Juna Vale Official",
    "JunaValeOfficial",
    "Juna Vale Covers",
    "JunaValeCovers",
    "Juna Vale | Guitar Covers",
    "Juna Vale Music Channel",
    "Juna Vale TV",
  ] {
    assert_eq!(singer_behind(channel).as_deref(), Some("Juna Vale"), "{channel}");
  }
  for name in ["Juna Vale", "Discover", "Music", "VEVO", "", "Unknown Artist"] {
    assert_eq!(singer_behind(name), None, "{name}");
  }
}
