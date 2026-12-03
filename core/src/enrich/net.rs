//! The only place that talks to the network: what may be asked ([`Request`]), how it is carried
//! ([`Transport`]), and the waiting, retrying and giving up ([`Gate`]).

use super::{Allowed, Reason, ReasonCode, Stop, StopCode};
use crate::error::{Error, Result};
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, TryLockError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The two services. Both are free and need no account or key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Service {
  Musicbrainz,
  Lrclib,
}

impl Service {
  /// The only host the service is asked at.
  pub fn host(self) -> &'static str {
    match self {
      Service::Musicbrainz => "musicbrainz.org",
      Service::Lrclib => "lrclib.net",
    }
  }

  pub fn name(self) -> &'static str {
    match self {
      Service::Musicbrainz => "MusicBrainz",
      Service::Lrclib => "LRCLIB",
    }
  }
}

/// Everything the app can ask. There is no other way to make an address, so nothing but a title, an
/// artist, an album and a duration (and an id MusicBrainz itself just gave) can leave the device.
#[derive(Clone, Debug, PartialEq)]
pub enum Request {
  /// Recordings by title, artist and length (a range in milliseconds). `studio`: leave out
  /// recordings whose comment says "live".
  Recordings {
    title: String,
    artist: String,
    from_ms: u64,
    to_ms: u64,
    studio: bool,
    offset: u32,
  },
  /// The first release date of an album or single and what it and its artists were voted to be, by the public id
  /// from the answer before.
  ReleaseGroup {
    id: String,
  },
  /// What an artist was voted to be, by the public id from an answer before.
  Artist {
    id: String,
  },
  LyricsGet {
    title: String,
    artist: String,
    album: String,
    seconds: u64,
  },
  LyricsSearch {
    title: String,
    artist: String,
  },
}

/// Recordings asked for per page.
pub(crate) const PAGE: u32 = 100;
/// Longest text sent in one field.
const MAX_FIELD: usize = 200;

impl Request {
  pub fn service(&self) -> Service {
    match self {
      Request::Recordings { .. } | Request::ReleaseGroup { .. } | Request::Artist { .. } => Service::Musicbrainz,
      Request::LyricsGet { .. } | Request::LyricsSearch { .. } => Service::Lrclib,
    }
  }

  /// About an album or artist, by its id.
  fn is_by_id(&self) -> bool {
    matches!(self, Request::ReleaseGroup { .. } | Request::Artist { .. })
  }

  /// Largest answer read. The biggest real page is about 0.5 MB (a song on 350 releases).
  pub fn max_bytes(&self) -> usize {
    match self {
      Request::Recordings { .. } => 2 << 20,
      Request::ReleaseGroup { .. } | Request::Artist { .. } => 512 << 10,
      Request::LyricsGet { .. } => 1 << 20,
      Request::LyricsSearch { .. } => 4 << 20,
    }
  }

  /// The address: https, the service's fixed host, every value percent-encoded.
  pub fn url(&self) -> String {
    let (path, params): (&str, Vec<(&str, String)>) = match self {
      Request::Recordings {
        title,
        artist,
        from_ms,
        to_ms,
        studio,
        offset,
      } => {
        let mut q = format!("recording:{}", quoted(title));
        let names: Vec<String> = and_spellings(artist)
          .iter()
          .flat_map(|a| [format!("artist:{}", quoted(a)), format!("artistname:{}", quoted(a))])
          .collect();
        q += &format!(
          " AND ({}) AND dur:[{from_ms} TO {to_ms}] AND status:official",
          names.join(" OR ")
        );
        if *studio {
          q += " AND NOT comment:live";
        }
        let mut params = vec![("query", q), ("fmt", "json".to_string()), ("limit", PAGE.to_string())];
        if *offset > 0 {
          params.push(("offset", offset.to_string()));
        }
        ("/ws/2/recording", params)
      }
      Request::ReleaseGroup { id } => {
        let path = format!("/ws/2/release-group/{}?inc=genres+artist-credits&fmt=json", encode(id));
        return format!("https://{}{path}", self.service().host());
      }
      Request::Artist { id } => {
        let path = format!("/ws/2/artist/{}?inc=genres&fmt=json", encode(id));
        return format!("https://{}{path}", self.service().host());
      }
      Request::LyricsGet {
        title,
        artist,
        album,
        seconds,
      } => {
        let mut params = vec![("track_name", cut(title)), ("artist_name", cut(artist))];
        if !album.trim().is_empty() {
          params.push(("album_name", cut(album)));
        }
        params.push(("duration", seconds.to_string()));
        ("/api/get", params)
      }
      Request::LyricsSearch { title, artist } => (
        "/api/search",
        vec![("track_name", cut(title)), ("artist_name", cut(artist))],
      ),
    };
    let query: Vec<String> = params.iter().map(|(k, v)| format!("{k}={}", encode(v))).collect();
    format!("https://{}{path}?{}", self.service().host(), query.join("&"))
  }
}

fn cut(s: &str) -> String {
  let s: String = s
    .chars()
    .map(|c| if c.is_control() { ' ' } else { c })
    .take(MAX_FIELD)
    .collect();
  s.trim().to_string()
}

/// A phrase of MusicBrainz' search language; inside quotes only `\` and `"` mean something.
fn quoted(s: &str) -> String {
  format!("\"{}\"", cut(s).replace('\\', "\\\\").replace('"', "\\\""))
}

/// "A & B" is also asked for as "A and B", and the other way round.
fn and_spellings(artist: &str) -> Vec<String> {
  let mut all = vec![artist.to_string()];
  let (amp, word) = (artist.replace(" and ", " & "), artist.replace(" & ", " and "));
  for other in [amp, word] {
    if !all.contains(&other) {
      all.push(other);
    }
  }
  all
}

fn encode(s: &str) -> String {
  let mut out = String::with_capacity(s.len() * 3);
  for b in s.bytes() {
    match b {
      b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => out.push(b as char),
      b => out.push_str(&format!("%{b:02X}")),
    }
  }
  out
}

/// One answer as it came.
#[derive(Clone, Debug, Default)]
pub struct Reply {
  pub status: u16,
  pub content_type: String,
  pub retry_after: String,
  pub body: Vec<u8>,
}

/// Why no answer came.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetError {
  /// No route, no DNS, airplane mode.
  Offline,
  Timeout,
  /// The secure connection could not be set up (a sign-in page, a filter, a wrong clock).
  NotSecure,
  /// The connection broke off in the middle.
  Broken,
  /// More than [`Request::max_bytes`].
  TooBig,
}

/// Carries a request. The app has one that uses HTTPS; tests bring their own.
pub trait Transport: Send + Sync {
  fn get(&self, request: &Request) -> std::result::Result<Reply, NetError>;
}

/// Time, so tests need not wait.
pub trait Clock: Send + Sync {
  /// Milliseconds that only ever go up.
  fn now_ms(&self) -> u64;
  /// Unix seconds.
  fn unix(&self) -> i64;
  fn sleep(&self, time: Duration);
}

pub(crate) struct SystemClock;

impl Clock for SystemClock {
  fn now_ms(&self) -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
  }
  fn unix(&self) -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map(|d| d.as_secs() as i64).unwrap_or_default()
  }
  fn sleep(&self, time: Duration) {
    std::thread::sleep(time);
  }
}

/// HTTPS to the two fixed hosts, set up like `sidecars`: rustls with bundled roots, no compression
/// (so the size caps count what is read). A redirect is never followed, whatever it points at.
pub(crate) struct HttpTransport {
  agent: ureq::Agent,
}

impl HttpTransport {
  pub fn new(app_version: &str) -> Result<HttpTransport> {
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+');
    if app_version.is_empty() || app_version.len() > 40 || !app_version.chars().all(plain) {
      return Err(Error::Refused("the app version is not usable in a request".into()));
    }
    let agent = ureq::Agent::config_builder()
      .https_only(true)
      .max_redirects(0)
      .max_redirects_will_error(false)
      .http_status_as_error(false)
      .accept("application/json")
      .accept_encoding("identity")
      .max_response_header_size(32 << 10)
      .timeout_connect(Some(Duration::from_secs(10)))
      .timeout_per_read(Some(Duration::from_secs(15)))
      .timeout_global(Some(Duration::from_secs(40)))
      .user_agent(user_agent(app_version))
      .build()
      .new_agent();
    Ok(HttpTransport { agent })
  }
}

/// The name the app gives itself (DECISIONS, 2026-11-06).
pub(crate) fn user_agent(app_version: &str) -> String {
  format!("Soundhood v{app_version} (https://github.com/soundhood/soundhood)")
}

impl Transport for HttpTransport {
  fn get(&self, request: &Request) -> std::result::Result<Reply, NetError> {
    let resp = self.agent.get(request.url()).call().map_err(net_error)?;
    let header = |name: &str| {
      let value = resp.headers().get(name).and_then(|v| v.to_str().ok());
      value.unwrap_or_default().to_string()
    };
    let (status, content_type, retry_after) = (resp.status().as_u16(), header("content-type"), header("retry-after"));
    let max = request.max_bytes();
    if resp.body().content_length().is_some_and(|n| n > max as u64) {
      return Err(NetError::TooBig);
    }
    Ok(Reply {
      status,
      content_type,
      retry_after,
      body: read_capped(resp.into_body().into_reader(), max)?,
    })
  }
}

fn read_capped(reader: impl Read, max: usize) -> std::result::Result<Vec<u8>, NetError> {
  let mut body = Vec::new();
  let read = reader.take(max as u64 + 1).read_to_end(&mut body);
  read.map_err(|e| net_error(ureq::Error::from(e)))?;
  if body.len() > max {
    return Err(NetError::TooBig);
  }
  Ok(body)
}

fn net_error(e: ureq::Error) -> NetError {
  use std::io::ErrorKind as K;
  match e {
    ureq::Error::Timeout(ureq::Timeout::Resolve) | ureq::Error::HostNotFound | ureq::Error::ConnectionFailed => {
      NetError::Offline
    }
    ureq::Error::Timeout(_) => NetError::Timeout,
    ureq::Error::Tls(_) | ureq::Error::Rustls(_) | ureq::Error::TlsRequired | ureq::Error::RequireHttpsOnly(_) => {
      NetError::NotSecure
    }
    ureq::Error::Io(e) => match e.kind() {
      K::TimedOut | K::WouldBlock => NetError::Timeout,
      // rustls reports a bad certificate or a non-TLS answer this way.
      K::InvalidData => NetError::NotSecure,
      K::UnexpectedEof | K::ConnectionReset | K::ConnectionAborted | K::BrokenPipe => NetError::Broken,
      // No route, refused, a failed name lookup: nothing came back at all.
      _ => NetError::Offline,
    },
    _ => NetError::Broken,
  }
}

/// How a request can fail.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum CallError {
  /// The run is over (cancelled, offline, a sign-in page).
  Stop(Stop),
  /// This service is out for the rest of the run.
  ServiceOut(String),
  /// Only this answer failed; the next song may do better.
  Answer(Reason),
}

/// A request that failed for good counts once; this many in a row and the service is left alone.
const FAILURES_TO_PAUSE: u32 = 3;
/// How long a service is left alone after that.
const PAUSE: Duration = Duration::from_secs(10 * 60);
/// A longer wait than this is not slept through: the service is out for the run instead.
const MAX_WAIT: Duration = Duration::from_secs(60);
/// How long a refusal (403 and the like) keeps the app away.
const REFUSED_PAUSE: Duration = Duration::from_secs(60 * 60);

/// The queue in front of one service. The app has exactly one per service (`Gate::shared`), so two
/// runs at once still make one request at a time, spaced out.
pub(crate) struct Gate {
  service: Service,
  spacing: Duration,
  state: Mutex<GateState>,
}

#[derive(Default)]
struct GateState {
  /// No request before this.
  not_before: u64,
  /// Failures in a row, of the questions for a song and of those for an album or artist: searches that go well
  /// say nothing about the others.
  failures: [u32; 2],
  /// Left alone until then, and why.
  paused: Option<(u64, String)>,
}

impl GateState {
  /// No request before `at`; of two waits the later one counts.
  fn wait_for(&mut self, at: u64) {
    self.not_before = self.not_before.max(at);
  }

  fn pause(&mut self, until: u64, why: &str) {
    if self.paused.as_ref().is_none_or(|p| p.0 < until) {
      self.paused = Some((until, why.to_string()));
    }
  }
}

/// What a request needs around it.
pub(crate) struct Net<'a> {
  /// Looked at before every request.
  pub allowed: &'a Allowed,
  pub transport: &'a dyn Transport,
  pub clock: &'a dyn Clock,
  pub cancel: &'a AtomicBool,
  /// Requests made, retries included.
  pub requests: &'a std::cell::Cell<u32>,
}

impl Net<'_> {
  /// Whether a request may still be made: not cancelled, and not switched off since.
  fn check(&self, service: Service) -> std::result::Result<(), CallError> {
    if self.cancel.load(Ordering::Relaxed) {
      return Err(CallError::Stop(Stop::new(StopCode::Cancelled)));
    }
    if !self.allowed.any() {
      return Err(CallError::Stop(Stop::new(StopCode::SwitchedOff)));
    }
    if !self.allowed.service(service) {
      return Err(CallError::Answer(Reason::about(ReasonCode::ServiceOff, service)));
    }
    Ok(())
  }

  /// Waits in short steps, so a cancel or the switch takes effect at once.
  fn wait_until(&self, service: Service, at: u64) -> std::result::Result<(), CallError> {
    loop {
      self.check(service)?;
      let left = at.saturating_sub(self.clock.now_ms());
      if left == 0 {
        return Ok(());
      }
      self.clock.sleep(Duration::from_millis(left.min(100)));
    }
  }
}

impl Gate {
  pub fn new(service: Service) -> Gate {
    Gate {
      service,
      spacing: match service {
        // MusicBrainz allows one request a second; LRCLIB about 90 a minute.
        Service::Musicbrainz => Duration::from_millis(1000),
        Service::Lrclib => Duration::from_millis(700),
      },
      state: Mutex::default(),
    }
  }

  /// The process's one gate for `service`.
  pub fn shared(service: Service) -> Arc<Gate> {
    static MUSICBRAINZ: OnceLock<Arc<Gate>> = OnceLock::new();
    static LRCLIB: OnceLock<Arc<Gate>> = OnceLock::new();
    let slot = match service {
      Service::Musicbrainz => &MUSICBRAINZ,
      Service::Lrclib => &LRCLIB,
    };
    slot.get_or_init(|| Arc::new(Gate::new(service))).clone()
  }

  fn lock(&self, net: &Net) -> std::result::Result<MutexGuard<'_, GateState>, CallError> {
    loop {
      net.check(self.service)?;
      match self.state.try_lock() {
        Ok(state) => return Ok(state),
        Err(TryLockError::Poisoned(p)) => return Ok(p.into_inner()),
        Err(TryLockError::WouldBlock) => net.clock.sleep(Duration::from_millis(50)),
      }
    }
  }

  /// Asks, and asks again where that makes sense. `Ok(None)`: the service does not know it (404).
  /// `parse` turns the bytes into an answer, or gives `None` when they make no sense.
  pub fn call<T>(
    &self,
    net: &Net,
    request: &Request,
    parse: impl Fn(&[u8]) -> Option<T>,
  ) -> std::result::Result<Option<T>, CallError> {
    let mut tries = 0u32;
    loop {
      tries += 1;
      if let Some(done) = self.turn(net, request, tries, &parse) {
        return done;
      }
    }
  }

  /// One request, alone and spaced. The lock is held from the wait until everything the answer says
  /// about later requests is stored, so nothing of it is lost when the song fails, the run is
  /// cancelled or another run is waiting. `None`: ask again.
  fn turn<T>(
    &self,
    net: &Net,
    request: &Request,
    tries: u32,
    parse: &impl Fn(&[u8]) -> Option<T>,
  ) -> Option<std::result::Result<Option<T>, CallError>> {
    let mut state = match self.lock(net) {
      Ok(state) => state,
      Err(e) => return Some(Err(e)),
    };
    if let Some((until, why)) = &state.paused {
      let left = until.saturating_sub(net.clock.now_ms());
      if left > 0 {
        let minutes = left.div_ceil(60_000);
        let unit = if minutes == 1 { "minute" } else { "minutes" };
        let text = format!("{why} Try again in {minutes} {unit}.");
        return Some(Err(CallError::ServiceOut(text)));
      }
      state.paused = None;
    }
    if let Err(e) = net.wait_until(self.service, state.not_before) {
      return Some(Err(e));
    }
    net.requests.set(net.requests.get() + 1);
    let reply = net.transport.get(request);
    let now = net.clock.now_ms();
    state.wait_for(now + self.spacing.as_millis() as u64);
    // Whatever the answer is, a wait it asks for holds. A 511 is a Wi-Fi's, not the service's.
    let asked = match &reply {
      Ok(r) if r.status >= 400 && r.status != 511 => retry_after(&r.retry_after, net.clock.unix()),
      _ => None,
    };
    if let Some(wish) = asked {
      let until = now + wish.as_millis() as u64;
      if wish > MAX_WAIT {
        state.pause(until, &format!("{} asked for a break.", self.service.name()));
      } else {
        state.wait_for(until);
      }
    }
    let kind = usize::from(request.is_by_id());
    Some(match self.judge(reply, tries, asked, parse) {
      Step::Answer(answer) => {
        state.failures[kind] = 0;
        Ok(answer)
      }
      Step::Again(wait) => {
        state.wait_for(now + wait.as_millis() as u64);
        return None;
      }
      Step::Failed(code) => {
        state.failures[kind] += 1;
        if state.failures[kind] >= FAILURES_TO_PAUSE {
          let text = format!("{} does not answer properly right now.", self.service.name());
          state.failures = [0; 2];
          state.pause(now + PAUSE.as_millis() as u64, &text);
          Err(CallError::ServiceOut(text))
        } else {
          Err(CallError::Answer(Reason::about(code, self.service)))
        }
      }
      Step::Pause(time, text) => {
        state.pause(now + time.as_millis() as u64, &text);
        Err(CallError::ServiceOut(text))
      }
      Step::Stop(code) => Err(CallError::Stop(Stop::about(code, self.service))),
    })
  }

  fn judge<T>(
    &self,
    reply: std::result::Result<Reply, NetError>,
    tries: u32,
    asked: Option<Duration>,
    parse: &impl Fn(&[u8]) -> Option<T>,
  ) -> Step<T> {
    let again_once = |wait: u64, otherwise| match tries {
      1 => Step::Again(Duration::from_secs(wait)),
      _ => otherwise,
    };
    let r = match reply {
      Ok(r) => r,
      // A phone changing networks is offline for a moment: one more try, then the run ends.
      Err(NetError::Offline) => return again_once(2, Step::Stop(StopCode::Offline)),
      Err(NetError::NotSecure) => return Step::Stop(StopCode::NotSecure),
      Err(NetError::Timeout) => return again_once(2, Step::Failed(ReasonCode::ServiceBusy)),
      Err(NetError::Broken) => return again_once(2, Step::Failed(ReasonCode::BadAnswer)),
      Err(NetError::TooBig) => return Step::Failed(ReasonCode::BadAnswer),
    };
    let web_page = is_web_page(&r);
    let long_wish = asked.filter(|w| *w > MAX_WAIT);
    match r.status {
      200 if web_page => Step::Stop(StopCode::SignInPage),
      300..=399 | 511 => Step::Stop(StopCode::SignInPage),
      200 => match parse(&r.body) {
        Some(answer) => Step::Answer(Some(answer)),
        None => again_once(2, Step::Failed(ReasonCode::BadAnswer)),
      },
      404 if !web_page => Step::Answer(None),
      429 | 503 => {
        let wait = asked
          .unwrap_or_default()
          .max(Duration::from_millis(1500 << (tries - 1).min(4)));
        // MusicBrainz sheds load often (503 with "Retry-After: 1"); a 429 says this app is too fast.
        let most = if r.status == 503 { 5 } else { 3 };
        if let Some(wish) = long_wish {
          Step::Pause(wish, format!("{} asked for a break.", self.service.name()))
        } else if tries < most {
          Step::Again(wait.min(MAX_WAIT))
        } else {
          Step::Failed(ReasonCode::ServiceBusy)
        }
      }
      500..=599 => match long_wish {
        Some(wish) => Step::Pause(wish, format!("{} asked for a break.", self.service.name())),
        None => again_once(4, Step::Failed(ReasonCode::ServiceBusy)),
      },
      400 | 414 | 404 => Step::Failed(ReasonCode::BadAnswer),
      s => Step::Pause(
        REFUSED_PAUSE.max(asked.unwrap_or_default()),
        format!("{} refused the request ({s}).", self.service.name()),
      ),
    }
  }
}

enum Step<T> {
  Answer(Option<T>),
  Again(Duration),
  Failed(ReasonCode),
  Pause(Duration, String),
  Stop(StopCode),
}

fn is_web_page(r: &Reply) -> bool {
  let start = r.body.iter().find(|b| !b.is_ascii_whitespace());
  r.content_type.to_ascii_lowercase().contains("html") || start == Some(&b'<')
}

/// `Retry-After`: seconds, or a date like "Wed, 21 Oct 2026 07:28:00 GMT". Anything else: none.
fn retry_after(value: &str, unix: i64) -> Option<Duration> {
  let v = value.trim();
  if let Ok(secs) = v.parse::<u64>() {
    return Some(Duration::from_secs(secs.min(24 * 60 * 60)));
  }
  let parts: Vec<&str> = v.split_whitespace().collect();
  let [_, day, month, year, time, "GMT"] = parts.as_slice() else {
    return None;
  };
  const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
  ];
  let month = MONTHS.iter().position(|m| m == month)? as i64 + 1;
  let day: i64 = day.parse().ok().filter(|d| (1..=31).contains(d))?;
  let year: i64 = year.parse().ok().filter(|y| (1970..=9999).contains(y))?;
  let hms: Vec<i64> = time.split(':').map(|n| n.parse().unwrap_or(-1)).collect();
  let [h, m, s] = hms.as_slice() else { return None };
  if !(0..24).contains(h) || !(0..60).contains(m) || !(0..61).contains(s) {
    return None;
  }
  // Days since 1970-01-01, counted with years that start in March.
  let (y, m0) = if month > 2 {
    (year, month - 3)
  } else {
    (year - 1, month + 9)
  };
  let days = y * 365 + y / 4 - y / 100 + y / 400 + (m0 * 306 + 5) / 10 + day - 1 - 719_468;
  let at = days * 86_400 + h * 3600 + m * 60 + s;
  Some(Duration::from_secs((at - unix).clamp(0, 24 * 60 * 60) as u64))
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn addresses_are_fixed_and_encoded() {
    let r = Request::Recordings {
      title: "Say \"Hi\" \\ & AND NOT\u{0}".into(),
      artist: "A & B".into(),
      from_ms: 1,
      to_ms: 2,
      studio: true,
      offset: 0,
    };
    let url = r.url();
    assert!(
      url.starts_with("https://musicbrainz.org/ws/2/recording?query="),
      "{url}"
    );
    assert!(
      url.contains("recording%3A%22Say%20%5C%22Hi%5C%22%20%5C%5C%20%26%20AND%20NOT%22"),
      "{url}"
    );
    assert!(url.contains("artist%3A%22A%20and%20B%22"), "{url}");
    assert!(url.is_ascii() && !url.contains(' '));
    let r = Request::LyricsGet {
      title: "T?x=1&y#z".into(),
      artist: "\u{5742}\u{672c}\u{4e5d}".into(),
      album: " ".into(),
      seconds: 10,
    };
    assert_eq!(
      r.url(),
      "https://lrclib.net/api/get?track_name=T%3Fx%3D1%26y%23z&artist_name=%E5%9D%82%E6%9C%AC%E4%B9%9D&duration=10"
    );
    let r = Request::ReleaseGroup { id: "../../x?y".into() };
    assert_eq!(
      r.url(),
      "https://musicbrainz.org/ws/2/release-group/..%2F..%2Fx%3Fy?inc=genres+artist-credits&fmt=json"
    );
    let r = Request::Artist { id: "a b/..".into() };
    assert_eq!(
      r.url(),
      "https://musicbrainz.org/ws/2/artist/a%20b%2F..?inc=genres&fmt=json"
    );
    let long = Request::LyricsSearch {
      title: "x".repeat(5000),
      artist: String::new(),
    };
    assert!(long.url().len() < 400);
  }

  #[test]
  fn retry_after_values() {
    let secs = |v: &str| retry_after(v, 1_792_567_000).map(|d| d.as_secs());
    assert_eq!(secs("1"), Some(1));
    assert_eq!(secs(" 120 "), Some(120));
    assert_eq!(secs("99999999999"), Some(86_400));
    // 2026-10-21 07:28:00 UTC is 1792567680.
    assert_eq!(secs("Wed, 21 Oct 2026 07:28:00 GMT"), Some(680));
    assert_eq!(secs("Wed, 21 Oct 2020 07:28:00 GMT"), Some(0));
    for bad in [
      "",
      "soon",
      "-5",
      "Wed, 99 Oct 2026 07:28:00 GMT",
      "Wed, 21 Oct 2026 7 GMT",
    ] {
      assert_eq!(secs(bad), None, "{bad}");
    }
  }

  #[test]
  fn a_body_is_read_up_to_its_cap() {
    assert_eq!(read_capped(&b"12345"[..], 5).unwrap(), b"12345");
    assert_eq!(read_capped(std::io::repeat(b'x'), 5), Err(NetError::TooBig));
  }

  #[test]
  fn errors_of_the_http_client() {
    use std::io::{Error as Io, ErrorKind as K};
    let io = |k: K| net_error(ureq::Error::Io(Io::from(k)));
    assert_eq!(net_error(ureq::Error::HostNotFound), NetError::Offline);
    // Windows reports a failed name lookup as a raw system error.
    assert_eq!(
      net_error(ureq::Error::Io(Io::from_raw_os_error(11001))),
      NetError::Offline
    );
    assert_eq!(io(K::ConnectionRefused), NetError::Offline);
    assert_eq!(io(K::NetworkUnreachable), NetError::Offline);
    assert_eq!(io(K::TimedOut), NetError::Timeout);
    assert_eq!(io(K::ConnectionReset), NetError::Broken);
    assert_eq!(io(K::UnexpectedEof), NetError::Broken);
    assert_eq!(io(K::InvalidData), NetError::NotSecure);
    assert_eq!(
      net_error(ureq::Error::Timeout(ureq::Timeout::Resolve)),
      NetError::Offline
    );
    assert_eq!(
      net_error(ureq::Error::Timeout(ureq::Timeout::Global)),
      NetError::Timeout
    );
  }

  #[test]
  fn the_client_names_itself_and_takes_only_a_version() {
    assert_eq!(
      user_agent("0.4.0"),
      "Soundhood v0.4.0 (https://github.com/soundhood/soundhood)"
    );
    assert!(HttpTransport::new("0.4.0").is_ok());
    for bad in ["", "0.4\r\nX: y", "a b", &"1".repeat(41)] {
      assert!(HttpTransport::new(bad).is_err(), "{bad:?}");
    }
  }
}
