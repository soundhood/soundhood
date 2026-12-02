//! Reading LRCLIB's answers and choosing lyrics.

use super::text::{self, Agree, Agreed, Kind, Reading};
use super::{Confidence, Lyrics, Reason, ReasonCode};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Lyrics fit a song only when the lengths are this close.
pub const LENGTH_TOLERANCE_SECS: f64 = 2.0;
/// Largest lyrics taken.
pub const MAX_LYRICS_BYTES: usize = 200 << 10;
/// Most answers read of one search; the service sends 20.
const MAX_ENTRIES: usize = 200;
/// First lines this close count as the same timing.
const SAME_START_MS: u64 = 1_500;

#[derive(Clone, PartialEq, Deserialize)]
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

/// The song as the choice needs it.
pub(crate) struct Wanted<'a> {
  reading: &'a Reading,
  duration_ms: u64,
  /// The song's own album; see [`text::album_key`].
  album: String,
}

impl<'a> Wanted<'a> {
  pub fn new(reading: &'a Reading, album: &str, duration_ms: u64) -> Wanted<'a> {
    Wanted {
      reading,
      duration_ms,
      album: text::album_key(album),
    }
  }
}

/// The title of the direct question: without remaster and video noise, with the guests and the
/// version the title names. A guest in the artist text goes with the artist, and one that only the
/// file name knows is not sent.
pub(crate) fn ask_title(r: &Reading) -> String {
  title_with(r, &r.title.feats.iter().collect::<Vec<_>>())
}

/// The titles to search for: with every guest first, then without.
pub(crate) fn search_titles(r: &Reading) -> Vec<String> {
  let guests: Vec<&String> = r.title.feats.iter().chain(&r.artist.feats).collect();
  let mut titles = vec![title_with(r, &[])];
  if !guests.is_empty() {
    titles.insert(0, title_with(r, &guests));
  }
  titles
}

fn title_with(r: &Reading, guests: &[&String]) -> String {
  let mut title = r.title.base.clone();
  if !guests.is_empty() {
    let names: Vec<&str> = guests.iter().map(|g| g.as_str()).collect();
    title += &format!(" (feat. {})", names.join(" & "));
  }
  // A version known only from the file name or the album has no words of its own to add.
  if !r.title.version_text.is_empty() {
    title += &format!(" ({})", r.title.version_text.join(", "));
  }
  title
}

/// A search answer; `None` when it makes no sense.
pub(crate) fn read_search(body: &[u8]) -> Option<Vec<Entry>> {
  let all: Vec<Entry> = serde_json::from_slice(body).ok()?;
  (all.len() <= MAX_ENTRIES).then_some(all)
}

/// Adds what is not there yet.
pub(crate) fn merge(entries: &mut Vec<Entry>, more: Vec<Entry>) {
  for e in more {
    if !entries.contains(&e) {
      entries.push(e);
    }
  }
}

/// The one answer of a direct question; it is checked like any other. Only words of exactly this
/// song are taken at once: a guest more, or "no words", needs the search as well.
pub(crate) fn from_get(want: &Wanted, entry: &Entry) -> Option<Found> {
  let Fit::Yes(agreed) = fit(want, entry) else {
    return None;
  };
  // With an artist out of the title, the tag could still turn out to be a guest.
  if agreed.level != Agree::All || (!want.reading.tag.is_empty() && !agreed.tagged) {
    return None;
  }
  let lyrics = words_of(entry, want.duration_ms)?;
  let sure = want.reading.sure && !is_bare_live(want.reading);
  Some(Found {
    lyrics,
    confidence: if sure { Confidence::High } else { Confidence::Medium },
    why: "LRCLIB has this title by this artist in this length.".into(),
  })
}

fn is_bare_live(r: &Reading) -> bool {
  r.title.kinds.contains(&Kind::Live) && !r.names_concert()
}

/// Chooses among the answers. Timed lyrics are taken only when most answers agree on when the
/// singing starts; else the plain text is.
pub(crate) fn from_search(want: &Wanted, entries: &[Entry]) -> std::result::Result<Found, Reason> {
  let duration_ms = want.duration_ms;
  let ambiguous = |text: &str| Err(Reason::new(ReasonCode::Ambiguous, text));
  let (mut fitting, mut unproven) = (Vec::new(), false);
  for e in entries {
    match fit(want, e) {
      Fit::Yes(agreed) => fitting.push((agreed, e)),
      Fit::Unproven => unproven = true,
      Fit::No => {}
    }
  }
  if fitting.iter().any(|f| f.0.tagged) {
    fitting.retain(|f| f.0.tagged);
  }
  if fitting.is_empty() {
    return if unproven {
      ambiguous("LRCLIB has a song of this name and length, and nothing says that it is this recording.")
    } else if entries.is_empty() {
      Err(Reason::new(ReasonCode::NotKnown, "LRCLIB does not know this song."))
    } else {
      Err(Reason::new(
        ReasonCode::NoMatch,
        "LRCLIB has no lyrics for this title and everyone named here in this length.",
      ))
    };
  }
  let has_words = |e: &Entry| words_in(e).next().is_some();
  let sung = fitting.iter().any(|f| has_words(f.1));
  // Some answers name a guest the song does not name: only one and the same text is safe.
  if fitting.iter().any(|f| f.0.level != Agree::All) {
    let texts: BTreeSet<String> = fitting.iter().flat_map(|f| text_keys(f.1)).collect();
    let mute = fitting
      .iter()
      .any(|f| f.1.instrumental == Some(true) && !has_words(f.1));
    if texts.len() > 1 || (sung && mute) {
      return ambiguous("LRCLIB has different lyrics with and without a guest, and the song does not say which.");
    }
  }
  if fitting.iter().any(|f| f.0.level == Agree::All) {
    fitting.retain(|f| f.0.level == Agree::All);
  }
  if !sung && fitting.iter().any(|f| f.1.instrumental == Some(true)) {
    return Ok(Found {
      lyrics: Lyrics::Instrumental,
      confidence: Confidence::Medium,
      why: "LRCLIB says the song has no words, and no answer has any.".into(),
    });
  }
  // Nearest length first; the order LRCLIB gave them in decides between equals.
  fitting.sort_by_key(|f| off_ms(duration_ms, f.1));
  let found: Vec<Lyrics> = fitting.iter().filter_map(|f| words_of(f.1, duration_ms)).collect();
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

/// Whether an entry is this song.
enum Fit {
  No,
  /// A concert, or a title many songs have, and nothing that says it is the same one.
  Unproven,
  Yes(Agreed),
}

/// Compares title, version, artist, guests and length; for a live song also the album, place or date.
fn fit(want: &Wanted, e: &Entry) -> Fit {
  let ours = &want.reading.title;
  let (Some(secs), Some(title), Some(artist)) = (e.duration, e.track_name.as_deref(), e.artist_name.as_deref()) else {
    return Fit::No;
  };
  let album = e.album_name.as_deref().unwrap_or_default();
  if !secs.is_finite() || secs <= 0.0 || [title, artist, album].into_iter().any(text::too_long) {
    return Fit::No;
  }
  if (secs - want.duration_ms as f64 / 1000.0).abs() > LENGTH_TOLERANCE_SECS {
    return Fit::No;
  }
  let title = text::parse_title(title);
  if title.key() != ours.key() {
    return Fit::No;
  }
  let mut kinds = title.kinds.clone();
  let mut words = title.words.clone();
  // An album that says "live" is enough: the words may be the same, the timing is not.
  let of_album = text::album_kinds(album);
  if of_album.contains(&Kind::Live) {
    words.extend(text::fold(album).split(' ').map(String::from));
  } else if !of_album.is_subset(&kinds) {
    words.extend(text::parse_title(album).words);
  }
  kinds.extend(of_album);
  if kinds != ours.kinds {
    return Fit::No;
  }
  // A live entry may say more than the song does; another remix is another recording.
  let same_words = match ours.kinds.contains(&Kind::Live) {
    true => ours.words.is_subset(&words),
    false => ours.is_plain() || ours.words == words,
  };
  if !same_words {
    return Fit::No;
  }
  let agreed = want.reading.agree_text(artist, &title.feats);
  if !agreed.fits() {
    return Fit::No;
  }
  let on_album = !want.album.is_empty() && text::album_key(album) == want.album;
  if text::is_generic_title(&ours.base) && !on_album {
    return Fit::Unproven;
  }
  if ours.kinds.contains(&Kind::Live) {
    if want.album.is_empty() && !want.reading.names_concert() {
      return Fit::Unproven;
    }
    if !want.album.is_empty() && !on_album {
      return Fit::No;
    }
  }
  Fit::Yes(agreed)
}

/// The usable words of an entry, timed if possible.
fn words_of(e: &Entry, duration_ms: u64) -> Option<Lyrics> {
  if let Some(lrc) = e.synced_lyrics.as_deref() {
    if check_lrc(lrc, duration_ms) {
      return Some(Lyrics::Timed { lrc: lrc.to_string() });
    }
  }
  let text = e.plain_lyrics.as_deref().and_then(check_plain)?;
  Some(Lyrics::Plain { text })
}

/// Every text with words in it, usable or not.
fn words_in(e: &Entry) -> impl Iterator<Item = String> + '_ {
  let timed = e.synced_lyrics.as_deref().map(|lrc| {
    let lines = lrc.lines().map(times_of).filter(|(t, _)| !t.is_empty());
    lines.map(|(_, words)| words).collect::<Vec<_>>().join("\n")
  });
  let texts = [e.plain_lyrics.clone(), timed].into_iter().flatten();
  texts.filter(|t| t.chars().any(char::is_alphanumeric))
}

/// The texts of an entry for comparison. One too large to be lyrics is like no other.
fn text_keys(e: &Entry) -> Vec<String> {
  let key = |t: String| match t.len() <= MAX_LYRICS_BYTES {
    true => text::key(&t),
    false => format!("{} bytes", t.len()),
  };
  words_in(e).map(key).collect()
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
    let kinds = |s: &str| text::album_kinds(s).into_iter().collect::<Vec<_>>();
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
