//! Which tag items are extras a download left behind, and which the app keeps. Every list is
//! explicit; an item none of them names is kept, except a freeform one, which is an "unknown field".

use super::CleanKind;

/// What becomes of one item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Verdict {
  /// Music data the app always keeps.
  Keep,
  /// Nothing the app knows: kept, and reported as kept.
  Unsure,
  /// An extra of this kind.
  Extra(CleanKind),
  /// A genre: an extra only when every genre in the file is a video category.
  Genre,
}

use Verdict::{Extra, Genre, Keep, Unsure};

/// The upload categories of YouTube that are no music genre. "Comedy" is left out: it is a real
/// (ID3v1) genre too, so it is kept.
const VIDEO_CATEGORIES: [&str; 14] = [
  "Film & Animation",
  "Autos & Vehicles",
  "Music",
  "Pets & Animals",
  "Sports",
  "Travel & Events",
  "Gaming",
  "People & Blogs",
  "Entertainment",
  "News & Politics",
  "Howto & Style",
  "Education",
  "Science & Technology",
  "Nonprofits & Activism",
];

/// The genre is only a video category.
pub(super) fn is_video_category(genre: &str) -> bool {
  let g = genre.trim();
  VIDEO_CATEGORIES.iter().any(|c| c.eq_ignore_ascii_case(g))
}

/// Names that start like this are kept, whatever follows: loudness, gapless info, database ids, the
/// cue data of DJ programs, chapters, lyrics, ratings. Lower case, compared as written and also
/// without spaces, `_` and `-`.
const KEPT_PREFIXES: [&str; 23] = [
  "replaygain",
  "r128_",
  "mp3gain",
  "itunsmpb",
  "itunnorm",
  "itunpgap",
  "musicbrainz",
  "acoustid",
  "discogs",
  "serato",
  "traktor",
  "rekordbox",
  "mixedinkey",
  "chapter",
  "fmps_",
  "lyrics",
  "synclyric",
  "syncedlyric",
  "unsynclyric",
  "unsyncedlyric",
  "cuepoint",
  "energy",
  "rating",
];

/// Names of freeform items (MP4 freeform atoms, TXXX frames, Vorbis comments) that hold music data,
/// lower case, without spaces, `_` and `-`.
const KEPT_NAMES: [&str; 102] = [
  "title",
  "titlesort",
  "titlesortorder",
  "subtitle",
  "version",
  "artist",
  "artists",
  "artistsort",
  "artistssort",
  "artistsortorder",
  "album",
  "albumsort",
  "albumsortorder",
  "albumartist",
  "albumartists",
  "albumartistsort",
  "albumartistssort",
  "albumartistsortorder",
  "date",
  "year",
  "recordingdate",
  "origyear",
  "originaldate",
  "originalyear",
  "originalreleasedate",
  "originalalbum",
  "originalartist",
  "releasedate",
  "releasetime",
  "tracknumber",
  "tracknum",
  "track",
  "tracktotal",
  "totaltracks",
  "discnumber",
  "discnum",
  "disc",
  "disctotal",
  "totaldiscs",
  "discsubtitle",
  "setsubtitle",
  "composer",
  "composersort",
  "composersortorder",
  "lyricist",
  "lyric",
  "writer",
  "author",
  "arranger",
  "conductor",
  "ensemble",
  "orchestra",
  "performer",
  "performers",
  "soloist",
  "soloists",
  "band",
  "remixer",
  "mixartist",
  "involvedpeople",
  "musiciancredits",
  "producer",
  "engineer",
  "mixer",
  "djmixer",
  "grouping",
  "contentgroup",
  "work",
  "movement",
  "movementname",
  "movementnumber",
  "movementtotal",
  "showmovement",
  "part",
  "opus",
  "key",
  "initialkey",
  "mood",
  "bpm",
  "tempo",
  "language",
  "script",
  "isrc",
  "iswc",
  "barcode",
  "upc",
  "ean",
  "catalog",
  "catalognumber",
  "catalogid",
  "label",
  "publisher",
  "organization",
  "media",
  "compilation",
  "itunescompilation",
  "releasetype",
  "releasestatus",
  "releasecountry",
  "asin",
  "playcount",
  // Which speaker each channel of a FLAC is for: without it the sound changes.
  "waveformatextensiblechannelmask",
];

/// Pictures and cue sheets stored as text: kept as they are (a picture is judged as a picture).
const KEPT_BLOBS: [&str; 4] = ["metadatablockpicture", "coverart", "coverartmime", "cuesheet"];

const COMMENT_NAMES: [&str; 3] = ["comment", "comments", "cmt"];

const DESCRIPTION_NAMES: [&str; 8] = [
  "description",
  "synopsis",
  "longdescription",
  "podcastdescription",
  "videodescription",
  "summary",
  "desc",
  "ldes",
];

const LINK_NAMES: [&str; 14] = [
  "purl",
  "url",
  "www",
  "website",
  "webpageurl",
  "webpage",
  "link",
  "contact",
  "podcasturl",
  "wwwaudiofile",
  "wwwaudiosource",
  "wwwartist",
  "wwwpublisher",
  "wwwcommercialinfo",
];

const ENCODER_NAMES: [&str; 17] = [
  "encoder",
  "encoded",
  "encodedby",
  "encodedusing",
  "encodersettings",
  "encoderoptions",
  "encoding",
  "encodingparams",
  "encodingtime",
  "cdec",
  "tool",
  "software",
  "majorbrand",
  "minorversion",
  "compatiblebrands",
  "creationtime",
  "handlername",
];

const PURCHASE_NAMES: [&str; 10] = [
  "copyright",
  "license",
  "licence",
  "termsofuse",
  "account",
  "owner",
  "purchasedate",
  "purchaser",
  "uits",
  "xid",
];

const TEXT_NAMES: [&str; 14] = [
  "keywords",
  "tags",
  "category",
  "categories",
  "podcastkeywords",
  "podcastcategory",
  "uploader",
  "uploaderid",
  "channel",
  "channelid",
  "show",
  "network",
  "episodeid",
  "originalfilename",
];

/// A freeform item by its name (an MP4 freeform atom's name, a TXXX description, a Vorbis key).
pub(super) fn named(name: &str) -> Verdict {
  let name = name.trim().to_lowercase();
  let plain: String = name.chars().filter(|c| !matches!(c, ' ' | '_' | '-' | '.')).collect();
  if KEPT_PREFIXES
    .iter()
    .any(|p| name.starts_with(p) || plain.starts_with(p))
  {
    return Keep;
  }
  let is = |list: &[&str]| list.contains(&plain.as_str());
  if plain == "genre" {
    Genre
  } else if is(&KEPT_NAMES) || is(&KEPT_BLOBS) {
    Keep
  } else if is(&COMMENT_NAMES) {
    Extra(CleanKind::Comment)
  } else if is(&DESCRIPTION_NAMES) {
    Extra(CleanKind::Description)
  } else if is(&LINK_NAMES) {
    Extra(CleanKind::Link)
  } else if is(&ENCODER_NAMES) {
    Extra(CleanKind::Encoder)
  } else if is(&PURCHASE_NAMES) {
    Extra(CleanKind::Purchase)
  } else if is(&TEXT_NAMES) {
    Extra(CleanKind::Text)
  } else {
    Extra(CleanKind::Other)
  }
}

/// Programs that keep their own working data in freeform atoms under their own name space.
const KEPT_OWNERS: [&str; 8] = [
  "serato",
  "mixedinkey",
  "traktor",
  "native-instruments",
  "rekordbox",
  "pioneer",
  "musicbrainz",
  "acoustid",
];

/// An MP4 freeform (`----`) atom by its `mean` and `name`.
pub(super) fn mp4_freeform(mean: &str, name: &str) -> Verdict {
  let mean = mean.to_lowercase();
  if KEPT_OWNERS.iter().any(|o| mean.contains(o)) {
    return Keep;
  }
  if name.trim().is_empty() {
    return Unsure;
  }
  named(name)
}

/// An `ilst` atom by its type.
pub(super) fn mp4_atom(kind: [u8; 4]) -> Verdict {
  match &kind {
    b"\xa9nam" | b"\xa9ART" | b"\xa9alb" | b"aART" | b"\xa9day" | b"trkn" | b"disk" | b"covr" | b"gnre"
    | b"\xa9lyr" | b"cpil" | b"pgap" | b"\xa9wrt" | b"\xa9grp" | b"tmpo" | b"sonm" | b"soar" | b"soaa" | b"soal"
    | b"soco" | b"sosn" | b"\xa9wrk" | b"\xa9mvn" | b"\xa9mvi" | b"\xa9mvc" | b"shwm" | b"rtng" | b"stik" | b"hdvd"
    | b"rate" => Keep,
    b"\xa9gen" => Genre,
    b"\xa9cmt" => Extra(CleanKind::Comment),
    b"desc" | b"ldes" | b"sdes" | b"\xa9des" | b"dscp" => Extra(CleanKind::Description),
    b"purl" | b"egid" | b"\xa9url" => Extra(CleanKind::Link),
    b"\xa9too" | b"\xa9enc" | b"\xa9swr" | b"tool" => Extra(CleanKind::Encoder),
    b"cprt" | b"\xa9cpy" | b"apID" | b"cnID" | b"atID" | b"geID" | b"plID" | b"sfID" | b"cmID" | b"akID" | b"purd"
    | b"ownr" | b"xid " => Extra(CleanKind::Purchase),
    b"keyw" | b"catg" | b"tvsh" | b"tvnn" | b"tven" | b"\xa9inf" => Extra(CleanKind::Text),
    _ => Unsure,
  }
}

/// Owners of PRIV frames that say where a file was bought.
const PURCHASE_OWNERS: [&str; 4] = ["amazon", "google/", "itunes.apple", "7digital"];

/// Descriptions of a COMM frame that make it a plain comment.
const PLAIN_COMMENTS: [&str; 3] = ["", "comment", "id3v1 comment"];

/// An ID3v2 frame by its id, and by its description (COMM, TXXX) or owner (PRIV) where it has one.
pub(super) fn id3_frame(id: &str, described: Option<&str>) -> Verdict {
  let about = described.map(|d| d.trim().to_lowercase());
  match id {
    "TCON" => Genre,
    "COMM" => match about.as_deref() {
      Some(d) if PLAIN_COMMENTS.contains(&d) => Extra(CleanKind::Comment),
      Some("description" | "synopsis") => Extra(CleanKind::Description),
      // iTunNORM, iTunSMPB and the like: loudness and gapless info.
      Some(d) if d.starts_with("itun") => Keep,
      _ => Unsure,
    },
    "TXXX" => match about.as_deref() {
      Some("") | None => Unsure,
      Some(d) => named(d),
    },
    "PRIV" => match about.as_deref() {
      Some(d) if PURCHASE_OWNERS.iter().any(|o| d.contains(o)) => Extra(CleanKind::Purchase),
      _ => Unsure,
    },
    "TDES" => Extra(CleanKind::Description),
    "TSSE" | "TENC" | "TDEN" | "TDTG" => Extra(CleanKind::Encoder),
    "TCOP" | "TOWN" | "TPRO" | "OWNE" | "COMR" | "USER" => Extra(CleanKind::Purchase),
    "TKWD" | "TCAT" | "TGID" | "TOFN" => Extra(CleanKind::Text),
    "TIT1" | "TIT2" | "TIT3" | "TPE1" | "TPE2" | "TPE3" | "TPE4" | "TALB" | "TDRC" | "TYER" | "TDAT" | "TIME"
    | "TRDA" | "TDOR" | "TORY" | "TDRL" | "TRCK" | "TPOS" | "TCMP" | "TSOP" | "TSOA" | "TSOT" | "TSO2" | "TSOC"
    | "TBPM" | "TKEY" | "TLAN" | "TCOM" | "TEXT" | "TOLY" | "TOPE" | "TOAL" | "TMOO" | "TSRC" | "TPUB" | "TMED"
    | "TLEN" | "TDLY" | "TSST" | "TIPL" | "TMCL" | "IPLS" | "GRP1" | "MVNM" | "MVIN" | "APIC" | "USLT" | "SYLT"
    | "RVA2" | "RVAD" | "EQUA" | "EQU2" | "RGAD" | "UFID" | "CHAP" | "CTOC" | "POPM" | "PCNT" | "MCDI" | "ETCO"
    | "MLLT" | "SYTC" | "POSS" | "GEOB" | "XSOP" | "XDOR" => Keep,
    _ if id.starts_with('W') => Extra(CleanKind::Link),
    _ => Unsure,
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn only_whole_video_category_names_count() {
    for yes in [
      "Music",
      " music ",
      "Film & Animation",
      "People & Blogs",
      "Entertainment",
    ] {
      assert!(is_video_category(yes), "{yes}");
    }
    for no in [
      "",
      "Rock",
      "Comedy",
      "Dance Music",
      "Music; Pop",
      "World Music",
      "Ambient",
      "(12)",
    ] {
      assert!(!is_video_category(no), "{no}");
    }
  }

  #[test]
  fn what_soundhood_and_other_players_need_is_kept() {
    for name in [
      "iTunSMPB",
      "iTunNORM",
      "REPLAYGAIN_TRACK_GAIN",
      "replaygain_album_peak",
      "R128_TRACK_GAIN",
      "MusicBrainz Track Id",
      "MUSICBRAINZ_ALBUMID",
      "Acoustid Id",
      "ACOUSTID_FINGERPRINT",
      "TITLE",
      "Album Artist",
      "ALBUMARTISTSORT",
      "DATE",
      "ORIGINALYEAR",
      "TRACKTOTAL",
      "LYRICS",
      "UNSYNCEDLYRICS",
      "ISRC",
      "SERATO_PLAYCOUNT",
      "CHAPTER001NAME",
      "COMPILATION",
      "METADATA_BLOCK_PICTURE",
      // The channel map of a FLAC with more than two channels: the sound depends on it.
      "WAVEFORMATEXTENSIBLE_CHANNEL_MASK",
      "MP3GAIN_MINMAX",
      "MP3GAIN_UNDO",
      "mp3gain_album_minmax",
      "ORIGYEAR",
      "RECORDINGDATE",
      "Recording Date",
      "ARTISTSORTORDER",
      "ALBUMARTISTSORTORDER",
      "ALBUMSORTORDER",
      "TITLESORTORDER",
      "COMPOSERSORTORDER",
      "ALBUMARTISTSSORT",
      "INVOLVEDPEOPLE",
      "MUSICIANCREDITS",
      "TRACKNUM",
      "DISCNUM",
      "LYRIC",
      "SYNCLYRICS",
      "SYNCEDLYRIC",
      "UNSYNCED LYRICS",
      "UnsyncLyrics",
      "RATING",
      "RATING WMP",
      "Rating:BANSHEE",
      "CUEPOINTS",
      "Cue Points",
      "ENERGY",
      "EnergyLevel",
    ] {
      assert_eq!(named(name), Keep, "{name}");
    }
    assert_eq!(mp4_freeform("com.serato.dj", "markersv2"), Keep);
    assert_eq!(id3_frame("COMM", Some("iTunSMPB")), Keep);
    assert_eq!(id3_frame("GEOB", None), Keep);
    for atom in [
      b"\xa9nam", b"trkn", b"covr", b"\xa9lyr", b"cpil", b"pgap", b"\xa9day", b"gnre",
    ] {
      assert_eq!(mp4_atom(*atom), Keep);
    }
  }

  #[test]
  fn what_a_download_leaves_is_an_extra_of_its_kind() {
    use CleanKind::*;
    for (name, kind) in [
      ("comment", Comment),
      ("DESCRIPTION", Description),
      ("synopsis", Description),
      ("Long Description", Description),
      ("purl", Link),
      ("WEBSITE", Link),
      ("ENCODER", Encoder),
      ("Encoding Params", Encoder),
      ("major_brand", Encoder),
      ("COPYRIGHT", Purchase),
      ("keywords", Text),
      ("iTunes_CDDB_1", Other),
      ("something_nobody_knows", Other),
    ] {
      assert_eq!(named(name), Extra(kind), "{name}");
    }
    assert_eq!(named("Genre"), Genre);
    assert_eq!(mp4_atom(*b"\xa9cmt"), Extra(Comment));
    assert_eq!(mp4_atom(*b"ldes"), Extra(Description));
    assert_eq!(mp4_atom(*b"\xa9too"), Extra(Encoder));
    assert_eq!(id3_frame("WXXX", None), Extra(Link));
    assert_eq!(id3_frame("TSSE", None), Extra(Encoder));
    assert_eq!(id3_frame("COMM", Some("ID3v1 Comment")), Extra(Comment));
    assert_eq!(id3_frame("PRIV", Some("www.amazon.com")), Extra(Purchase));
  }

  #[test]
  fn in_doubt_it_is_kept() {
    assert_eq!(mp4_atom(*b"zzzz"), Unsure);
    assert_eq!(id3_frame("XYZW", None), Unsure);
    assert_eq!(id3_frame("PRIV", Some("WM/MediaClassPrimaryID")), Unsure);
    assert_eq!(id3_frame("COMM", Some("Songs-DB_Custom1")), Unsure);
    assert_eq!(id3_frame("COMM", None), Unsure, "a description that cannot be read");
    assert_eq!(mp4_freeform("com.apple.iTunes", ""), Unsure);
  }
}
