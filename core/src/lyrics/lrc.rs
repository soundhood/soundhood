//! Lyrics text to lines: LRC where the lines have time stamps, plain text where they have none.
//! The text comes from the user's files, so anything goes in: nothing here may panic, and the work
//! and the output stay bounded.

use super::{LyricLine, Lyrics, LyricsKind};

/// Bounds on the output: a line with thousands of stamps repeats its text for each of them.
const MAX_LINES: usize = 5000;
const MAX_LINE_CHARS: usize = 500;

/// The first line that says a speech recogniser wrote the words.
const GENERATED: &str = "[re:yt-asr]";

/// The LRC tags about the song (`[ar:...]`, `[offset:...]`). Only these are taken out: in plain
/// lyrics "[Chorus: both]" is a heading, not a tag.
const TAGS: [&str; 18] = [
  "ar", "al", "ti", "au", "by", "re", "ve", "la", "id", "lr", "lang", "tool", "length", "offset", "encoding", "total",
  "hash", "#",
];

/// `text` from its first line on that is not the mark of a speech recogniser.
pub(super) fn without_generated_mark(text: &str) -> &str {
  let mut rest = text.trim_start_matches(['\u{feff}', '\r', '\n', ' ', '\t']);
  while let Some(head) = rest.get(..GENERATED.len()) {
    if !head.eq_ignore_ascii_case(GENERATED) {
      break;
    }
    rest = rest[GENERATED.len()..].trim_start();
  }
  rest
}

/// `parse` for a file's bytes. `None` also when they are not text.
pub(super) fn parse_bytes(bytes: &[u8]) -> Option<Lyrics> {
  parse(&decode(bytes)?)
}

/// The lyrics in `text`, or `None` when no line holds a word. They are timed when at least as many
/// lines have a stamp as have none (a stray "[3:20]" does not make plain lyrics timed).
pub(super) fn parse(text: &str) -> Option<Lyrics> {
  let text = text.trim_start_matches('\u{feff}');
  let mut lines = split_lines(text).map(str::trim).peekable();
  while lines.next_if(|l| l.is_empty()).is_some() {}
  let generated = lines.peek().is_some_and(|l| l.eq_ignore_ascii_case(GENERATED));

  let mut offset_ms = 0;
  let mut rows: Vec<(Vec<u32>, &str)> = Vec::new();
  for line in lines {
    if let Some((tag, value)) = tag_of(line) {
      if tag.eq_ignore_ascii_case("offset") {
        offset_ms = value.parse::<i64>().unwrap_or(0);
      }
      continue;
    }
    rows.push(stamps_of(line));
  }
  let stamped = rows.iter().filter(|(times, _)| !times.is_empty()).count();
  let bare = rows
    .iter()
    .filter(|(times, rest)| times.is_empty() && !rest.is_empty())
    .count();
  let (kind, lines) = if stamped > 0 && stamped >= bare {
    (LyricsKind::Timed, timed(&rows, offset_ms))
  } else {
    (LyricsKind::Plain, plain(&rows))
  };
  lines
    .iter()
    .any(|l| !l.text.is_empty())
    .then_some(Lyrics { kind, generated, lines })
}

/// One line per stamp, in time order. An empty stamped line is a break; a line without a stamp
/// carries on the one above it.
fn timed(rows: &[(Vec<u32>, &str)], offset_ms: i64) -> Vec<LyricLine> {
  let mut joined: Vec<(&[u32], String)> = Vec::new();
  for (times, rest) in rows {
    let text = without_word_stamps(rest);
    if !times.is_empty() {
      joined.push((times, text));
    } else if let (false, Some((_, above))) = (text.is_empty(), joined.last_mut()) {
      if !above.is_empty() {
        above.push(' ');
      }
      above.push_str(&text);
    }
  }
  let mut out: Vec<(i64, String)> = joined
    .iter()
    .flat_map(|(times, text)| times.iter().map(move |t| (*t, text)))
    .take(MAX_LINES)
    // A positive offset shows the words earlier.
    .map(|(t, text)| (i64::from(t).saturating_sub(offset_ms).max(0), shortened(text)))
    .collect();
  out.sort_by_key(|(ms, _)| *ms);
  out
    .into_iter()
    .map(|(ms, text)| LyricLine {
      time: Some(ms as f64 / 1000.0),
      text,
    })
    .collect()
}

/// The lines as they are, empty ones as breaks, without empty ones at either end.
fn plain(rows: &[(Vec<u32>, &str)]) -> Vec<LyricLine> {
  let texts: Vec<String> = rows
    .iter()
    .take(MAX_LINES)
    .map(|(_, rest)| shortened(&without_word_stamps(rest)))
    .collect();
  let start = texts.iter().position(|t| !t.is_empty()).unwrap_or(texts.len());
  let end = texts.iter().rposition(|t| !t.is_empty()).map_or(start, |i| i + 1);
  texts[start..end]
    .iter()
    .map(|t| LyricLine {
      time: None,
      text: t.clone(),
    })
    .collect()
}

fn shortened(text: &str) -> String {
  text.chars().take(MAX_LINE_CHARS).collect()
}

/// Lines ended by CRLF, LF or a lone CR.
fn split_lines(text: &str) -> impl Iterator<Item = &str> {
  text
    .split('\n')
    .flat_map(|l| l.strip_suffix('\r').unwrap_or(l).split('\r'))
}

/// `[ar: Somebody]` as ("ar", "Somebody"), for the tags in `TAGS` only.
fn tag_of(line: &str) -> Option<(&str, &str)> {
  let (tag, value) = line.strip_prefix('[')?.strip_suffix(']')?.split_once(':')?;
  let tag = tag.trim();
  let known = TAGS.iter().any(|t| tag.eq_ignore_ascii_case(t));
  known.then(|| (tag, value.trim()))
}

/// The stamps a line starts with (in milliseconds) and the rest of the line.
fn stamps_of(line: &str) -> (Vec<u32>, &str) {
  let mut times = Vec::new();
  let mut rest = line;
  while let Some((ms, after)) = stamp(rest, '[', ']') {
    if times.len() < MAX_LINES {
      times.push(ms);
    }
    rest = after.trim_start();
  }
  (times, rest)
}

/// A stamp at the very start of `s`, between `open` and `close`: `mm:ss`, `mm:ss.x` to `mm:ss.xxx`,
/// or `mm:ss:xx`. Returns its milliseconds and what follows it.
fn stamp(s: &str, open: char, close: char) -> Option<(u32, &str)> {
  let (min, s) = digits(s.strip_prefix(open)?, 4)?;
  let (sec, s) = digits(s.strip_prefix(':')?, 2)?;
  let (frac, s) = match s.strip_prefix(['.', ':']) {
    Some(s) => {
      let (_, rest) = digits(s, 3)?;
      let part = &s[..s.len() - rest.len()];
      // "5" is 500 ms, "05" 50 ms, "005" 5 ms.
      (format!("{part:0<3}").parse::<u32>().ok()?, rest)
    }
    None => (0, s),
  };
  let rest = s.strip_prefix(close)?;
  Some((min * 60_000 + sec * 1000 + frac, rest))
}

/// One to `max` ASCII digits at the start of `s`, and what follows them.
fn digits(s: &str, max: usize) -> Option<(u32, &str)> {
  let n = s.bytes().take_while(u8::is_ascii_digit).count();
  if n == 0 || n > max {
    return None;
  }
  Some((s[..n].parse().ok()?, &s[n..]))
}

/// The line without the stamps inside it (`<00:12.40>` before a word, or `[00:12.40]`), its spaces
/// closed up where one was.
fn without_word_stamps(text: &str) -> String {
  let mut out = String::with_capacity(text.len());
  let mut rest = text;
  let mut found = false;
  while let Some(at) = rest.find(['<', '[']) {
    out.push_str(&rest[..at]);
    rest = &rest[at..];
    match stamp(rest, '<', '>').or_else(|| stamp(rest, '[', ']')) {
      Some((_, after)) => {
        found = true;
        rest = after;
      }
      // Both brackets are one byte long.
      None => {
        out.push_str(&rest[..1]);
        rest = &rest[1..];
      }
    }
  }
  out.push_str(rest);
  if found {
    return out.split_whitespace().collect::<Vec<_>>().join(" ");
  }
  out.trim().to_string()
}

/// The text of a file: UTF-16 when it starts with that mark, else UTF-8 (with or without its mark),
/// else Windows-1252. `None` for bytes that are no text (a zero byte).
fn decode(bytes: &[u8]) -> Option<String> {
  if let [0xff, 0xfe, rest @ ..] | [0xfe, 0xff, rest @ ..] = bytes {
    let little = bytes[0] == 0xff;
    let units: Vec<u16> = rest
      .chunks_exact(2)
      .map(|p| {
        let pair = [p[0], p[1]];
        if little {
          u16::from_le_bytes(pair)
        } else {
          u16::from_be_bytes(pair)
        }
      })
      .collect();
    return Some(String::from_utf16_lossy(&units));
  }
  if bytes.contains(&0) {
    return None;
  }
  Some(match std::str::from_utf8(bytes) {
    Ok(s) => s.to_string(),
    Err(_) => bytes.iter().map(|b| windows_1252(*b)).collect(),
  })
}

/// Windows-1252 differs from Latin-1 in 0x80..=0x9f only; its five unused bytes stay as they are.
fn windows_1252(b: u8) -> char {
  const HIGH: [u16; 32] = [
    0x20ac, 0x81, 0x201a, 0x0192, 0x201e, 0x2026, 0x2020, 0x2021, 0x02c6, 0x2030, 0x0160, 0x2039, 0x0152, 0x8d, 0x017d,
    0x8f, 0x90, 0x2018, 0x2019, 0x201c, 0x201d, 0x2022, 0x2013, 0x2014, 0x02dc, 0x2122, 0x0161, 0x203a, 0x0153, 0x9d,
    0x017e, 0x0178,
  ];
  match b {
    0x80..=0x9f => char::from_u32(u32::from(HIGH[usize::from(b - 0x80)])).unwrap_or('?'),
    _ => char::from(b),
  }
}
