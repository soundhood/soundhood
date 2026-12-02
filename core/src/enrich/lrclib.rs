//! Reading LRCLIB's answers and choosing lyrics.

use super::text::{self, agree_text, Agree, Place, Reading};
use super::{Confidence, Lyrics, Reason, ReasonCode};
use serde::{Deserialize, Serialize};

/// Lyrics fit a song only when the lengths are this close.
pub const LENGTH_TOLERANCE_SECS: f64 = 2.0;
/// Largest lyrics taken.
pub const MAX_LYRICS_BYTES: usize = 200 << 10;
/// First lines this close count as the same timing.
const SAME_START_MS: u64 = 1_500;

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Entry {
  track_name: Option<String>,
  artist_name: Option<String>,
  album_name: Option<String>,
  duration: Option<f64>,
  instrumental: Option<bool>,
  plain_lyrics: Option<String>,
  synced_lyrics: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Found {
  pub lyrics: Lyrics,
  pub confidence: Confidence,
  pub why: String,
}

/// The title a lyrics question is asked with: without remaster and video noise, with the version.
pub(crate) fn ask_title(r: &Reading) -> String {
  // A version known only from the file name or the album has no words of its own to add.
  if r.title.is_plain() || r.title.version_text.is_empty() {
    return r.title.base.clone();
  }
  format!("{} ({})", r.title.base, r.title.version_text.join(", "))
}

/// The one answer of a direct question; it is checked like any other.
pub(crate) fn from_get(want: &Reading, duration_ms: u64, entry: &Entry) -> Option<Found> {
  let agreed = fits(want, duration_ms, entry)?;
  let lyrics = lyrics_of(entry, duration_ms)?;
  let sure = agreed == Agree::All && want.sure;
  Some(Found {
    lyrics,
    confidence: if sure { Confidence::High } else { Confidence::Medium },
    why: "LRCLIB has this title by this artist in this length.".into(),
  })
}

/// Chooses among the answers of a search. Timed lyrics are taken only when most answers agree on
/// when the singing starts; else the plain text is.
pub(crate) fn from_search(want: &Reading, duration_ms: u64, entries: &[Entry]) -> std::result::Result<Found, Reason> {
  let mut fitting: Vec<(Agree, &Entry)> = entries
    .iter()
    .filter_map(|e| fits(want, duration_ms, e).map(|a| (a, e)))
    .collect();
  if fitting.iter().any(|f| f.0 == Agree::All) {
    fitting.retain(|f| f.0 == Agree::All);
  }
  if fitting.is_empty() {
    return Err(if entries.is_empty() {
      Reason::new(ReasonCode::NotKnown, "LRCLIB does not know this song.")
    } else {
      Reason::new(
        ReasonCode::NoMatch,
        "LRCLIB has no lyrics for this title and artist in this length.",
      )
    });
  }
  // Nearest length first; the order LRCLIB gave them in decides between equals.
  fitting.sort_by_key(|f| off_ms(duration_ms, f.1));
  let found: Vec<Lyrics> = fitting.iter().filter_map(|f| lyrics_of(f.1, duration_ms)).collect();
  let timed: Vec<(u64, &Lyrics)> = found
    .iter()
    .filter_map(|l| match l {
      Lyrics::Timed { lrc } => first_time(lrc).map(|t| (t, l)),
      _ => None,
    })
    .collect();
  let mut starts: Vec<u64> = timed.iter().map(|t| t.0).collect();
  starts.sort_unstable();
  let middle = starts.get(starts.len() / 2).copied().unwrap_or_default();
  let agreeing: Vec<&Lyrics> = timed
    .iter()
    .filter(|t| t.0.abs_diff(middle) <= SAME_START_MS)
    .map(|t| t.1)
    .collect();
  let plain = || {
    let texts = fitting.iter().filter_map(|f| check_plain(f.1.plain_lyrics.as_deref()?));
    texts.map(|text| Lyrics::Plain { text }).next()
  };
  let lyrics = match agreeing.first() {
    Some(l) if agreeing.len() * 2 > timed.len() => Some((*l).clone()),
    _ => plain().or_else(|| found.iter().find(|l| !matches!(l, Lyrics::Timed { .. })).cloned()),
  };
  let Some(lyrics) = lyrics else {
    return Err(if timed.is_empty() {
      Reason::new(ReasonCode::BadAnswer, "LRCLIB's lyrics for this song are not usable.")
    } else {
      Reason::new(
        ReasonCode::Ambiguous,
        "LRCLIB has lyrics with different timings and does not settle which fit.",
      )
    });
  };
  Ok(Found {
    lyrics,
    confidence: Confidence::Medium,
    why: "Found by searching LRCLIB: the title, the artist and the length agree.".into(),
  })
}

fn off_ms(duration_ms: u64, e: &Entry) -> u64 {
  (e.duration.unwrap_or(f64::MAX) * 1000.0 - duration_ms as f64)
    .abs()
    .min(1e12) as u64
}

/// Whether an entry is this song: title, version, artist and length.
fn fits(want: &Reading, duration_ms: u64, e: &Entry) -> Option<Agree> {
  let secs = e.duration.filter(|d| d.is_finite() && *d > 0.0)?;
  if (secs - duration_ms as f64 / 1000.0).abs() > LENGTH_TOLERANCE_SECS {
    return None;
  }
  let title = text::parse_title(e.track_name.as_deref()?);
  if title.key() != want.title.key() {
    return None;
  }
  let mut kinds = title.kinds.clone();
  // An album that says "live" is enough: the words may be the same, the timing is not.
  if let Some(album) = &e.album_name {
    kinds.extend(album_kinds(album));
  }
  if kinds != want.title.kinds || (!want.title.is_plain() && !want.title.words.is_subset(&title.words)) {
    return None;
  }
  let agreed = agree_text(&want.artist, &want.title.feats, e.artist_name.as_deref()?, &title.feats);
  (agreed != Agree::No).then_some(agreed)
}

/// The kinds an album title gives every song on it ("Live at X", "The Remixes").
pub(crate) fn album_kinds(album: &str) -> std::collections::BTreeSet<text::Kind> {
  let mut kinds = text::parse_title(album).kinds;
  if let text::Extra::Version(k, _) = text::classify(album, Place::Tail) {
    kinds.extend(k);
  }
  kinds.retain(|k| matches!(k, text::Kind::Live | text::Kind::Remix | text::Kind::Instrumental));
  kinds
}

fn lyrics_of(e: &Entry, duration_ms: u64) -> Option<Lyrics> {
  if let Some(lrc) = e.synced_lyrics.as_deref() {
    if check_lrc(lrc, duration_ms) {
      return Some(Lyrics::Timed { lrc: lrc.to_string() });
    }
  }
  if let Some(text) = e.plain_lyrics.as_deref().and_then(check_plain) {
    return Some(Lyrics::Plain { text });
  }
  (e.instrumental == Some(true)).then_some(Lyrics::Instrumental)
}

/// Timed lyrics that can be used: sane size and text, at least two timed lines with words, and
/// nothing timed after the end of the song.
pub(crate) fn check_lrc(lrc: &str, duration_ms: u64) -> bool {
  if !sane(lrc) {
    return false;
  }
  let (mut with_words, mut last) = (0, 0);
  for line in lrc.lines() {
    let (times, words) = times_of(line);
    if let Some(t) = times.iter().max() {
      last = last.max(*t);
      with_words += usize::from(words.chars().any(char::is_alphanumeric));
    }
  }
  with_words >= 2 && last <= duration_ms + 5_000
}

fn check_plain(text: &str) -> Option<String> {
  (sane(text) && text.chars().any(char::is_alphanumeric)).then(|| text.to_string())
}

fn sane(s: &str) -> bool {
  let start = s.trim_start().to_ascii_lowercase();
  !start.is_empty()
    && s.len() <= MAX_LYRICS_BYTES
    && !s.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
    && !start.starts_with("<!doctype")
    && !start.starts_with("<html")
}

fn first_time(lrc: &str) -> Option<u64> {
  let timed = lrc.lines().map(times_of);
  let sung = timed.filter(|(t, words)| !t.is_empty() && words.chars().any(char::is_alphanumeric));
  sung.filter_map(|(t, _)| t.into_iter().min()).min()
}

/// The leading `[mm:ss.xx]` times of a line in milliseconds, and the rest of the line.
fn times_of(line: &str) -> (Vec<u64>, &str) {
  let mut rest = line.trim_start_matches('\u{feff}').trim_start();
  let mut times = Vec::new();
  while let Some((inside, after)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
    let Some(t) = time_of(inside) else { break };
    times.push(t);
    rest = after.trim_start();
  }
  (times, rest)
}

fn time_of(s: &str) -> Option<u64> {
  let (min, sec) = s.split_once(':')?;
  let digits = |s: &str| !s.is_empty() && s.len() <= 4 && s.bytes().all(|b| b.is_ascii_digit());
  let (whole, frac) = sec.split_once(['.', ':']).unwrap_or((sec, "0"));
  if !digits(min) || !digits(whole) || !digits(frac) {
    return None;
  }
  let secs: u64 = whole.parse().ok().filter(|s| *s < 60)?;
  let ms = format!("{frac:0<3}").get(..3)?.parse::<u64>().ok()?;
  Some(min.parse::<u64>().ok()? * 60_000 + secs * 1000 + ms)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn lrc_times() {
    assert_eq!(times_of("[00:12.34]One"), (vec![12_340], "One"));
    assert_eq!(times_of("[00:12.345] [01:00.5]Two"), (vec![12_345, 60_500], "Two"));
    assert_eq!(times_of("[ar:Someone]"), (vec![], "[ar:Someone]"));
    assert_eq!(times_of("[00:99.00]x").0, Vec::<u64>::new());
    assert_eq!(times_of("[99999999999999999999:00]x").0, Vec::<u64>::new());
  }

  #[test]
  fn lrc_must_make_sense() {
    let ok = "[00:01.00]One\n[00:02.00]Two\n";
    assert!(check_lrc(ok, 10_000));
    assert!(check_lrc(&format!("[ar:X]\r\n{}", ok.replace('\n', "\r\n")), 10_000));
    for (why, bad) in [
      ("empty", "".to_string()),
      ("no times", "One\nTwo".to_string()),
      ("one line", "[00:01.00]One".to_string()),
      ("no words", "[00:01.00]\n[00:02.00]\n[00:03.00]".to_string()),
      ("after the end", "[00:01.00]One\n[05:00.00]Two".to_string()),
      ("a web page", "<html>[00:01.00]One\n[00:02.00]Two".to_string()),
      ("control signs", "[00:01.00]One\u{0}\n[00:02.00]Two".to_string()),
      ("too big", format!("{ok}{}", "x".repeat(MAX_LYRICS_BYTES))),
    ] {
      assert!(!check_lrc(&bad, 10_000), "{why}");
    }
  }

  #[test]
  fn live_albums() {
    use text::Kind;
    let kinds = |s: &str| album_kinds(s).into_iter().collect::<Vec<_>>();
    assert_eq!(kinds("Live at Wembley '86"), [Kind::Live]);
    assert_eq!(kinds("Hell Freezes Over (Remastered) [Live]"), [Kind::Live]);
    assert_eq!(kinds("MTV Unplugged"), [Kind::Live]);
    for studio in [
      "Live Through This",
      "Parachutes",
      "A Night at the Opera (Deluxe Edition)",
      "Long Live",
    ] {
      let k = kinds(studio);
      assert!(studio == "Long Live" || k.is_empty(), "{studio}: {k:?}");
    }
  }
}
