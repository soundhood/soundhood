//! The songs one link has brought, as yt-dlp keeps them in its download archive: a line with the site and the id for
//! each that is done, with its tags and its cover. A link YouTube refused half way is tried again, and the next try
//! leaves these alone: it neither writes over what the user changed on them nor brings one that was moved a second
//! time. The file lives only while yt-dlp runs; the page keeps the lines between the tries (`app/src/lib/broughtSoFar.ts`).
//! The phone does the same in `YtdlPlugin.kt`.

/// The file's text for the songs that are done. A line that is not one of yt-dlp's is left out.
pub fn text(done: &[String]) -> String {
  done.iter().filter(|l| is_line(l)).map(|l| format!("{l}\n")).collect()
}

/// The songs a file names.
pub fn lines(text: &str) -> Vec<String> {
  text.lines().filter(|l| is_line(l)).map(str::to_string).collect()
}

/// "youtube AbCdEfGhIjK".
fn is_line(line: &str) -> bool {
  let word = |w: &str| !w.is_empty() && w.bytes().all(|b| b.is_ascii_graphic());
  line.split_once(' ').is_some_and(|(site, id)| word(site) && word(id))
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn what_was_written_is_read_again() {
    let done = ["youtube AbCdEfGhIjK".to_string(), "youtube -_aaaaaaaaa".to_string()];
    assert_eq!(text(&done), "youtube AbCdEfGhIjK\nyoutube -_aaaaaaaaa\n");
    assert_eq!(lines(&text(&done)), done);
    assert_eq!(lines("youtube AbCdEfGhIjK\r\n\r\n"), ["youtube AbCdEfGhIjK"]);
    assert_eq!(text(&[]), "");
  }

  #[test]
  fn nothing_else_gets_in() {
    for other in [
      "",
      "youtube",
      "youtube ",
      " x",
      "a b c",
      "youtube x\nyoutube y",
      "caf\u{e9} x",
      "youtube\tx",
    ] {
      assert_eq!(text(&[other.to_string()]), "", "{other:?}");
    }
  }
}
