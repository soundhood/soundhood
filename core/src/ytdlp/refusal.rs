//! Whether YouTube turned a download away: its robot check ("Sign in to confirm you're not a bot") or its limit on
//! requests. It comes and goes with the address the request comes from, so a later try may get through. The page decides
//! in the app (`app/src/refusal.ts`); both rules are held to one list, `tools/screenshot/refusals.json`.

use super::errors::{classify, Kind};

/// True when yt-dlp's own `ERROR:` lines in `output`, a download of `link`, say that YouTube turned it away.
pub fn refused_by_youtube(link: &str, output: &str) -> bool {
  output.lines().any(|line| {
    let c = classify(line);
    c.error && matches!(c.kind, Kind::BotWall | Kind::RateLimited429) && names_youtube(link, line)
  })
}

/// The site an `ERROR:` line is about: the one it names, else the link's own.
fn names_youtube(link: &str, line: &str) -> bool {
  let said = line.trim().strip_prefix("ERROR:").unwrap_or_default().trim();
  match said.strip_prefix('[').and_then(|s| s.split_once(']')) {
    Some((site, _)) if site.eq_ignore_ascii_case("download") => is_youtube_link(link),
    Some((site, _)) => site.to_ascii_lowercase().starts_with("youtube"),
    None => is_youtube_link(link),
  }
}

/// A link on one of YouTube's own hosts.
pub fn is_youtube_link(link: &str) -> bool {
  let Some((_, rest)) = link.trim().split_once("://") else {
    return false;
  };
  let authority = rest.split(['/', '?', '#', '\\']).next().unwrap_or_default();
  let host = authority.rsplit('@').next().unwrap_or_default();
  let host = host
    .split(':')
    .next()
    .unwrap_or_default()
    .trim_end_matches('.')
    .to_ascii_lowercase();
  ["youtube.com", "youtu.be", "youtube-nocookie.com", "youtubekids.com"]
    .iter()
    .any(|d| {
      host
        .strip_suffix(d)
        .is_some_and(|sub| sub.is_empty() || sub.ends_with('.'))
    })
}

#[cfg(test)]
mod tests {
  use super::*;

  const CASES: &str = include_str!("../../../tools/screenshot/refusals.json");

  #[test]
  fn the_shared_list_holds() {
    let v: serde_json::Value = serde_json::from_str(CASES).unwrap();
    let cases = v["cases"].as_array().unwrap();
    assert!(cases.len() >= 45, "the list lost entries");
    for c in cases {
      let text = |key: &str| c[key].as_str().unwrap();
      assert_eq!(
        refused_by_youtube(text("link"), text("output")),
        c["refused"].as_bool().unwrap(),
        "{}",
        text("name")
      );
    }
  }

  #[test]
  fn youtube_links() {
    for link in [
      "https://www.youtube.com/watch?v=x",
      "HTTPS://M.YouTube.com./watch",
      concat!("http://user", "@", "music.youtube.com:443/x"),
      "https://youtu.be/x",
      "https://www.youtube-nocookie.com/embed/x",
    ] {
      assert!(is_youtube_link(link), "{link}");
    }
    for link in [
      "",
      "youtube.com/x",
      "https://youtube.com.example/x",
      "https://example/youtube.com",
      "https://xyoutu.be/x",
    ] {
      assert!(!is_youtube_link(link), "{link}");
    }
  }
}
