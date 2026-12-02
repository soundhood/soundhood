//! What a failed run of rclone means for the user, from its exit code and its JSON log, and the log's last lines
//! made safe to keep: rclone and Proton write account names, addresses and tokens into their messages.

use serde::Serialize;
use serde_json::Value;

/// The plain states the screen has words for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Trouble {
  /// Proton no longer takes the saved login.
  Login,
  /// Proton wants a person to prove it is one, on a page this app cannot show.
  Check,
  Busy,
  Offline,
  /// The folder is not there, or cannot be found by its name.
  NotFound,
  /// Anything else: this version and Proton Drive do not understand each other.
  Changed,
}

/// rclone's own exit code for "Directory not found".
const EXIT_NO_FOLDER: i32 = 3;

/// The messages that say what went wrong; everything else when none is marked as that.
fn messages(log: &str) -> Vec<String> {
  let mut all = Vec::new();
  let mut bad = Vec::new();
  for line in log.lines().map(str::trim).filter(|l| !l.is_empty()) {
    let parsed: Option<Value> = serde_json::from_str(line).ok().filter(Value::is_object);
    let level = parsed.as_ref().and_then(|v| v["level"].as_str()).unwrap_or("error");
    // A name in the message must not look like a reason: rclone keeps those in fields of their own.
    let message = match &parsed {
      Some(v) => v["msg"].as_str().unwrap_or_default().to_string(),
      None => line.to_string(),
    };
    if !matches!(level, "debug" | "info" | "notice" | "warning") {
      bad.push(message.clone());
    }
    all.push(message);
  }
  if bad.is_empty() {
    all
  } else {
    bad
  }
}

/// `text` without what stands between double quotes: rclone and Go put names and addresses there, and a name must
/// not look like a reason. A quote without a partner takes nothing away.
fn without_quoted(text: &str) -> String {
  let mut out = String::new();
  let mut rest = text;
  while let Some(open) = rest.find('"') {
    let inside = &rest[open + 1..];
    let mut escaped = false;
    let close = inside.char_indices().find(|(_, c)| {
      let ends = *c == '"' && !escaped;
      escaped = *c == '\\' && !escaped;
      ends
    });
    let Some((close, _)) = close else { break };
    out.push_str(&rest[..open]);
    rest = &inside[close + 1..];
  }
  out.push_str(rest);
  out
}

/// `field` ("code=2028") stands in `text` as it is, and not as a part of a longer name or number.
fn has_field(text: &str, field: &str) -> bool {
  text.match_indices(field).any(|(at, _)| {
    let before = text[..at].chars().next_back();
    let after = text[at + field.len()..].chars().next();
    !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
  })
}

/// What ended a run that did not end well.
pub fn trouble(exit: i32, log: &str) -> Trouble {
  let said: Vec<String> = messages(log).iter().map(|m| without_quoted(m)).collect();
  let said = said.join("\n").to_lowercase();
  let any = |words: &[&str]| words.iter().any(|w| said.contains(w));
  let field = |fields: &[&str]| fields.iter().any(|f| has_field(&said, f));
  if any(&["captcha", "human verification"]) || field(&["code=9001", "code=12087"]) {
    Trouble::Check
  } else if any(&["too many", "service unavailable"]) || field(&["status=429", "code=2028", "status=503"]) {
    Trouble::Busy
  } else if any(&[
    "refresh token",
    "access token",
    "incorrect login",
    "username and password",
    "unauthorized",
  ]) || field(&["status=401", "code=10013", "code=8002"])
  {
    Trouble::Login
  } else if exit == EXIT_NO_FOLDER || any(&["directory not found"]) {
    Trouble::NotFound
  } else if any(&[
    "no such host",
    "dial tcp",
    "proxyconnect",
    "bad gateway",
    "connection refused",
    "connection reset",
    "network is unreachable",
    "timeout",
    "deadline exceeded",
    "unexpected eof",
    ": eof",
  ]) || field(&["status=502"])
  {
    Trouble::Offline
  } else {
    Trouble::Changed
  }
}

/// The last `count` messages, each safe to keep ([`scrub`]).
pub fn last_lines(log: &str, count: usize, hide: &[String]) -> Vec<String> {
  let all = messages(log);
  all[all.len().saturating_sub(count)..]
    .iter()
    .map(|m| scrub(m, hide))
    .collect()
}

const LONGEST: usize = 300;

/// `text` without anything that could be an account, an address, a path or a token. Takes out too much rather
/// than too little; what is left still says what went wrong. `hide`: words that go wherever they stand.
pub fn scrub(text: &str, hide: &[String]) -> String {
  let words = text.split_whitespace();
  let words = words.map(|w| if w.contains("://") { "(address)" } else { w });
  let mut text = words.collect::<Vec<_>>().join(" ");
  // A name of one or two letters is in many plain words, so it goes only where it stands alone.
  for word in hide.iter().filter(|w| !w.is_empty()) {
    text = replace_any_case(&text, word, word.chars().count() < 3);
  }
  let mut out = String::new();
  let mut token = String::new();
  for c in text.chars().chain(std::iter::once(' ')) {
    if c.is_whitespace() || "\"'`()<>[]{},;=|".contains(c) {
      out.push_str(safe(&token));
      token.clear();
      out.push(c);
    } else {
      token.push(c);
    }
  }
  let out = out.trim_end();
  match out.char_indices().nth(LONGEST) {
    Some((at, _)) => format!("{}...", &out[..at]),
    None => out.to_string(),
  }
}

/// ASCII case only: an address is ASCII, and this keeps the positions in the text right. `alone`: only where no
/// letter or digit is next to it.
fn replace_any_case(text: &str, word: &str, alone: bool) -> String {
  let (low, needle) = (text.to_ascii_lowercase(), word.to_ascii_lowercase());
  let joined = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
  let mut out = String::new();
  let mut from = 0;
  for (at, found) in low.match_indices(&needle) {
    let end = at + found.len();
    if alone && (joined(text[..at].chars().next_back()) || joined(text[end..].chars().next())) {
      continue;
    }
    out.push_str(&text[from..at]);
    out.push_str("(account)");
    from = end;
  }
  out.push_str(&text[from..]);
  out
}

fn safe(token: &str) -> &str {
  let word = token.trim_matches(|c: char| !c.is_alphanumeric());
  let digits = word.chars().filter(char::is_ascii_digit).count();
  let letters = word.chars().filter(|c| c.is_alphabetic()).count();
  let inner_dot = word.char_indices().any(|(_, c)| c == '.');
  let colons = word.chars().filter(|c| *c == ':').count();
  if token.contains('@') || inner_dot || colons > 1 {
    "(address)"
  } else if word.contains('/') || word.contains('\\') {
    "(path)"
  } else if word.chars().count() >= 20 || (word.chars().count() >= 8 && digits > 0 && letters > 0) || digits >= 8 {
    "(hidden)"
  } else {
    token
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn line(level: &str, msg: &str) -> String {
    format!(
      "{}\n",
      serde_json::json!({"time":"2026-12-02T10:00:00Z","level":level,"msg":msg,"source":"x.go:1"})
    )
  }

  fn of(exit: i32, msg: &str) -> Trouble {
    trouble(exit, &line("error", msg))
  }

  #[test]
  fn each_state_from_what_rclone_and_proton_say() {
    let start = "Failed to create file system for \"proton:Music\": couldn't initialize a new proton drive instance: ";
    for (msg, want) in [
      ("422 POST https://mail.proton.me/api/auth/v4: For security reasons, please complete CAPTCHA (Code=9001, Status=422)", Trouble::Check),
      ("422 POST https://mail.proton.me/api/auth/v4: Human verification required (Code=9001, Status=422)", Trouble::Check),
      ("429 POST https://mail.proton.me/api/auth/v4: Too many recent logins (Code=2028, Status=429)", Trouble::Busy),
      ("503 GET https://mail.proton.me/api/drive: (Code=0, Status=503)", Trouble::Busy),
      ("422 POST https://mail.proton.me/api/auth/v4/refresh: Invalid refresh token (Code=10013, Status=422)", Trouble::Login),
      ("401 GET https://mail.proton.me/api/core/v4/users: Invalid access token (Code=401, Status=401)", Trouble::Login),
      ("422 POST https://mail.proton.me/api/auth/v4: Incorrect login credentials. Please try again (Code=8002, Status=422)", Trouble::Login),
      ("username and password are required", Trouble::Login),
      ("Get \"https://mail.proton.me/api/core/v4/users\": Bad Gateway", Trouble::Offline),
      ("Get \"https://x\": proxyconnect tcp: dial tcp 127.0.0.1:4711: connect: connection refused", Trouble::Offline),
      ("Get \"https://x\": context deadline exceeded", Trouble::Offline),
      ("Get \"https://x\": EOF", Trouble::Offline),
      ("404 GET https://mail.proton.me/api/drive/shares: Path not found (Code=404, Status=404)", Trouble::Changed),
      ("openpgp: unsupported feature", Trouble::Changed),
    ] {
      assert_eq!(of(1, &format!("{start}{msg}")), want, "{msg}");
    }
    assert_eq!(of(3, "error listing: directory not found"), Trouble::NotFound);
    assert_eq!(of(1, "error in ListJSON: directory not found"), Trouble::NotFound);
    assert_eq!(trouble(3, ""), Trouble::NotFound);
    assert_eq!(trouble(2, ""), Trouble::Changed);
  }

  #[test]
  fn only_the_lines_that_say_what_went_wrong_count() {
    // A retry that worked out is no reason.
    let log = line("notice", "429 Too many requests, waiting") + &line("critical", "openpgp: unsupported feature");
    assert_eq!(trouble(1, &log), Trouble::Changed);
    // Nor is the name of a song.
    let log =
      "{\"level\":\"error\",\"msg\":\"openpgp: unsupported feature\",\"object\":\"429 Too many CAPTCHA.m4a\"}\n";
    assert_eq!(trouble(1, log), Trouble::Changed);
    // Lines that are not JSON count as errors (a program that could not start).
    assert_eq!(trouble(1, "panic: dial tcp: no such host\n"), Trouble::Offline);
    // Nothing marked as an error: the rest has to say it.
    assert_eq!(trouble(1, &line("notice", "Too many requests")), Trouble::Busy);
  }

  #[test]
  fn a_name_or_a_number_in_a_message_is_no_reason() {
    let start = "Failed to create file system for \"proton:Music/";
    let end = "\": openpgp: unsupported feature";
    for name in [
      "429 Too Many",
      "401 Unauthorized",
      "CAPTCHA (Code=9001, Status=422)",
      "No such host",
      "Directory not found",
      "12\\\" 429 Too many",
    ] {
      assert_eq!(of(1, &format!("{start}{name}{end}")), Trouble::Changed, "{name}");
    }
    for msg in [
      "block 3429 of 5000 is broken",
      "2401 GET: odd answer",
      "x.go:429 +0x1b",
      "odd (Code=20281, Status=4290)",
      "odd (Subcode=2028)",
    ] {
      assert_eq!(of(1, msg), Trouble::Changed, "{msg}");
    }
    // The reason after a name still counts, and so does one behind a quote that has no partner.
    for msg in [
      "Failed to create file system for \"proton:Music/x\": 429 POST https://x: (Code=2028, Status=429)",
      "12\" mix: 429 POST https://x: (Code=2028, Status=429)",
    ] {
      assert_eq!(of(1, msg), Trouble::Busy, "{msg}");
    }
  }

  #[test]
  fn a_short_account_name_is_hidden_as_a_word() {
    let hide = ["jo@example.com".to_string(), "jo".to_string()];
    assert_eq!(
      scrub("jo refused, JO@example.com refused, for \"Jo\": join the job", &hide),
      "(account) refused, (account) refused, for \"(account)\": join the job"
    );
    assert_eq!(scrub("\u{e9}jo jo\u{e9} jo", &hide), "\u{e9}jo jo\u{e9} (account)");
    // No account is known: nothing to hide.
    assert_eq!(scrub("a b", &[String::new()]), "a b");
  }

  #[test]
  fn nothing_that_could_be_a_token_an_account_or_an_address_stays() {
    let hide = ["some.one@example.com".to_string(), "Some.One".to_string()];
    let raw = "422 POST https://mail.proton.me/api/auth/v4?uid=abc: refused for Some.One@Example.com \
               (RefreshToken=q8f7aZ0kLm22pQxT, ip 198.51.100.7:443, host mail.proton.me, [2001:db8::1]:443, \
               uid ab12cd34ef, key \"x9/ab+c==\", path /data/user/0/app/rclone.conf, num 1234567890, \
               long abcdefghijklmnopqrstuvwxyz) for SOME.ONE: Invalid refresh token (Code=10013, Status=422)";
    let said = scrub(raw, &hide);
    for gone in [
      "mail.proton",
      "uid=abc",
      "xample",
      "ome.",
      "OME.",
      "q8f7aZ0kLm22pQxT",
      "198.51.100.7",
      "2001:db8",
      "ab12cd34ef",
      "x9/ab",
      "/data",
      "rclone.conf",
      "1234567890",
      "abcdefghij",
    ] {
      assert!(!said.contains(gone), "{gone} in {said}");
    }
    assert!(
      said.contains("Invalid refresh token (Code=10013, Status=422)"),
      "{said}"
    );
    assert!(
      said.starts_with("422 POST (address) refused for (account) (RefreshToken=(hidden),"),
      "{said}"
    );
  }

  #[test]
  fn plain_words_stay_and_a_line_is_not_endless() {
    let plain = "error listing: directory not found";
    assert_eq!(scrub(plain, &["d".into()]), plain);
    assert_eq!(scrub("two\nlines\tof it", &[]), "two lines of it");
    assert!(scrub(&"word ".repeat(200), &[]).chars().count() <= LONGEST + 3);
  }

  #[test]
  fn the_last_lines_are_the_messages_alone() {
    let log = (1..=9)
      .map(|i| line("error", &format!("reason {i} for a@example.com")))
      .collect::<String>();
    assert_eq!(
      last_lines(&log, 2, &[]),
      ["reason 8 for (address)", "reason 9 for (address)"]
    );
    assert!(last_lines("", 5, &[]).is_empty());
  }
}
