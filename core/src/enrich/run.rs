//! One run over many songs: cache first, then the services, one request at a time.

use super::cache::{self, Cache};
use super::musicbrainz::Share;
use super::net::{CallError, Gate, HttpTransport, Net, SystemClock, PAGE};
use super::text::{self, Agree, Artists, Extra, Kind, Place, Reading};
use super::{genre, lrclib, musicbrainz};
use super::{Allowed, Ask, Clock, Needs, Part, Proposal, Reason, ReasonCode, Request, Service, SongFacts};
use super::{Confidence, Names, Stop, StopCode, Transport, YearFound};
use crate::error::Result;
use crate::titles::{is_own_version, singer_behind};
use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Pages of recordings read for one song; a song with more is refused, not guessed.
const MAX_PAGES: u32 = 3;

/// How far a run is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Progress {
  /// Songs dealt with, those that needed nothing included.
  pub done: usize,
  pub total: usize,
  /// Network requests so far.
  pub requests: u32,
  pub years: usize,
  pub albums: usize,
  pub lyrics: usize,
  pub genres: usize,
  pub names: usize,
}

/// How a run ended.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RunReport {
  pub progress: Progress,
  /// Songs that had everything asked for: not looked up.
  pub complete: usize,
  /// Songs that need only a service the user switched off.
  pub service_off: usize,
  /// Songs without a proposal because the run, or the service they need, stopped before them.
  pub not_reached: usize,
  /// Songs dealt with without a request: from the cache, or without a title, artist or length to ask with.
  pub from_cache: usize,
  /// `None`: every song was dealt with.
  pub stopped: Option<Stop>,
  /// One plain line per service that dropped out on the way.
  pub notes: Vec<String>,
}

/// Looks songs up. Make one per run: it holds the user's permission, which the host can take back at
/// any time ([`Allowed::off_switch`]). It can be moved to another thread.
pub struct Enricher {
  allowed: Allowed,
  transport: Box<dyn Transport>,
  clock: Arc<dyn Clock>,
  musicbrainz: Arc<Gate>,
  lrclib: Arc<Gate>,
  cache: Cache,
}

/// What the two services said about one song, as it is kept in the cache.
type YearAnswer = std::result::Result<musicbrainz::Found, Reason>;
type LyricsAnswer = std::result::Result<lrclib::Found, Reason>;
type GenreAnswer = std::result::Result<genre::Found, Reason>;
type NamesAnswer = std::result::Result<NamesFound, Reason>;

/// What was said about who a song is by.
#[derive(Serialize, Deserialize)]
struct NamesFound {
  /// `None`: the title and artist the song has are right.
  names: Option<Names>,
  confidence: Confidence,
  why: String,
}

/// What the search for one song gave: the year before the albums it rests on are asked about, and the votes.
#[derive(Serialize, Deserialize)]
struct Searched {
  year: YearAnswer,
  genre: std::result::Result<genre::Evidence, Reason>,
}

impl Enricher {
  /// The real one: HTTPS to musicbrainz.org and lrclib.net, named after the app's version, through
  /// the one queue per service this process has.
  pub fn live(allowed: Allowed, app_version: &str, cache: Cache) -> Result<Enricher> {
    Ok(Enricher {
      allowed,
      transport: Box::new(HttpTransport::new(app_version)?),
      clock: Arc::new(SystemClock),
      musicbrainz: Gate::shared(Service::Musicbrainz),
      lrclib: Gate::shared(Service::Lrclib),
      cache,
    })
  }

  /// With another transport and clock, for tests. Its queues are its own.
  pub fn with_parts(allowed: Allowed, transport: Box<dyn Transport>, clock: Arc<dyn Clock>, cache: Cache) -> Enricher {
    Enricher {
      allowed,
      transport,
      clock,
      musicbrainz: Arc::new(Gate::new(Service::Musicbrainz)),
      lrclib: Arc::new(Gate::new(Service::Lrclib)),
      cache,
    }
  }

  /// Looks up `songs` in order on the calling thread. `on` is called after every song that needed
  /// something. Setting `cancel` ends the run before the next request, also during a wait.
  pub fn run(
    &self,
    songs: &[SongFacts],
    ask: &Ask,
    cancel: &AtomicBool,
    on: &mut dyn FnMut(&Proposal, &Progress),
  ) -> RunReport {
    self.cache.tidy(self.clock.unix());
    let requests = Cell::new(0);
    let net = Net {
      allowed: &self.allowed,
      transport: self.transport.as_ref(),
      clock: self.clock.as_ref(),
      cancel,
      requests: &requests,
    };
    let mut run = Run {
      enricher: self,
      net,
      out: HashMap::new(),
      failed: HashMap::new(),
      pages: Vec::new(),
    };
    let mut report = RunReport {
      progress: Progress {
        total: songs.len(),
        ..Progress::default()
      },
      complete: 0,
      service_off: 0,
      not_reached: 0,
      from_cache: 0,
      stopped: None,
      notes: Vec::new(),
    };
    let left: Vec<Needs> = songs.iter().map(|s| ask.needs(s)).collect();
    const BOTH: [Service; 2] = [Service::Musicbrainz, Service::Lrclib];
    for (i, song) in songs.iter().enumerate() {
      if cancel.load(Ordering::Relaxed) {
        report.stopped = Some(Stop::new(StopCode::Cancelled));
        break;
      }
      if !self.allowed.any() {
        report.stopped = Some(Stop::new(StopCode::SwitchedOff));
        break;
      }
      let needs = left[i];
      if !needs.any() {
        report.complete += 1;
        report.progress.done += 1;
        continue;
      }
      if !BOTH.iter().any(|s| needs.service(*s) && self.allowed.service(*s)) {
        report.service_off += 1;
        report.progress.done += 1;
        continue;
      }
      if !BOTH.iter().any(|s| needs.service(*s) && run.usable(*s)) {
        continue; // its service dropped out: not reached, the note says why
      }
      let before = requests.get();
      match run.song(song, &needs) {
        Ok(p) => {
          let progress = &mut report.progress;
          progress.done += 1;
          progress.requests = requests.get();
          progress.years += usize::from(matches!(p.year, Part::Found { .. }));
          progress.albums += usize::from(matches!(p.album, Part::Found { .. }));
          progress.lyrics += usize::from(matches!(p.lyrics, Part::Found { .. }));
          progress.genres += usize::from(matches!(p.genre, Part::Found { .. }));
          progress.names += usize::from(matches!(p.names, Part::Found { .. }));
          report.from_cache += usize::from(requests.get() == before && run.out.is_empty());
          on(&p, &report.progress);
        }
        Err(stop) => report.stopped = Some(stop),
      }
      // With every service the rest needs out, going on would only repeat the same reason.
      let rest = &left[i + 1..];
      let useful = |s: &Service| run.usable(*s) && rest.iter().any(|n| n.service(*s));
      let more = rest
        .iter()
        .any(|n| BOTH.iter().any(|s| n.service(*s) && self.allowed.service(*s)));
      if report.stopped.is_none() && !run.out.is_empty() && more && !BOTH.iter().any(useful) {
        let mut text: Vec<String> = run.out.values().cloned().collect();
        text.sort();
        report.stopped = Some(Stop {
          code: StopCode::ServicesOut,
          text: text.join(" "),
        });
      }
      if report.stopped.is_some() {
        break;
      }
    }
    report.progress.requests = requests.get();
    report.not_reached = songs.len() - report.progress.done;
    report.notes = run.out.into_values().collect();
    report.notes.sort();
    report
  }

  /// One song, for instance one just downloaded. `None`: it has everything asked for, or the service
  /// for what it lacks is switched off.
  pub fn one(&self, song: &SongFacts, ask: &Ask, cancel: &AtomicBool) -> std::result::Result<Option<Proposal>, Stop> {
    let mut found = None;
    let report = self.run(std::slice::from_ref(song), ask, cancel, &mut |p, _| {
      found = Some(p.clone())
    });
    match report.stopped {
      Some(stop) if found.is_none() => Err(stop),
      _ => Ok(found),
    }
  }

  #[cfg(test)]
  pub(super) fn cache(&self) -> &Cache {
    &self.cache
  }

  fn gate(&self, s: Service) -> &Gate {
    match s {
      Service::Musicbrainz => &self.musicbrainz,
      Service::Lrclib => &self.lrclib,
    }
  }
}

struct Run<'a> {
  enricher: &'a Enricher,
  net: Net<'a>,
  /// Services that are out for the rest of the run, and why.
  out: HashMap<Service, String>,
  /// Albums and artists the service did not answer about, by cache key: not asked about again in this run.
  failed: HashMap<String, Reason>,
  /// What was asked about the song at hand: a title and an artist read in two ways can be one question.
  pages: Vec<(Request, Rc<musicbrainz::Search>)>,
}

/// Why a song's question has no answer yet.
enum Halt {
  Stop(Stop),
  Reason(Reason),
}

impl Run<'_> {
  fn usable(&self, s: Service) -> bool {
    self.enricher.allowed.service(s) && !self.out.contains_key(&s)
  }

  fn song(&mut self, song: &SongFacts, needs: &Needs) -> std::result::Result<Proposal, Stop> {
    self.pages.clear();
    let mut p = Proposal::nothing_asked(song);
    let mut all = match readings(song) {
      Ok(readings) => readings,
      Err(reason) => {
        p.names = nothing(needs.names, &reason);
        p.year = nothing(needs.year, &reason);
        p.album = nothing(needs.album, &reason);
        p.lyrics = nothing(needs.lyrics, &reason);
        p.genre = nothing(needs.genre, &reason);
        return Ok(p);
      }
    };
    let named;
    let mut song = song;
    if needs.names {
      p.names = match self.kept(&names_key(song), |_| true, |run| run.names(song, &all)) {
        Ok(answer) => names_part(answer),
        Err(Halt::Reason(reason)) => Part::Nothing { reason },
        Err(Halt::Stop(stop)) => return Err(stop),
      };
      // The rest is about the song as it is now known to be.
      if let Some(names) = p.names.sure() {
        named = song.named(names);
        if let Ok(readings) = readings(&named) {
          (song, all) = (&named, readings);
        }
      }
    }
    let readings = all;
    if needs.year || needs.album {
      match self.kept(&answer_key(song, "year"), |_| true, |run| run.year(song, &readings)) {
        Ok(Ok(found)) => fill_year(&mut p, found, song, needs),
        Ok(Err(reason)) | Err(Halt::Reason(reason)) => {
          p.year = nothing(needs.year, &reason);
          p.album = nothing(needs.album, &reason);
        }
        Err(Halt::Stop(stop)) => return Err(stop),
      }
    }
    if needs.genre {
      p.genre = match self.genre(song, &readings) {
        Ok(answer) => genre_part(answer),
        Err(Halt::Reason(reason)) => Part::Nothing { reason },
        Err(Halt::Stop(stop)) => return Err(stop),
      };
    }
    if needs.lyrics {
      // "No words" is asked again sooner: somebody may add them.
      let lasting = |f: &lrclib::Found| f.lyrics != super::Lyrics::Instrumental;
      p.lyrics = match self.kept(&answer_key(song, "lyrics"), lasting, |run| run.lyrics(song, &readings)) {
        Ok(answer) => lyrics_part(answer),
        Err(Halt::Reason(reason)) => Part::Nothing { reason },
        Err(Halt::Stop(stop)) => return Err(stop),
      };
    }
    Ok(p)
  }

  /// The answer from the cache, or `ask`ed for and kept: 180 days when it is `lasting`, else 30.
  fn kept<T: Serialize + for<'d> Deserialize<'d>>(
    &mut self,
    key: &str,
    lasting: impl Fn(&T) -> bool,
    ask: impl FnOnce(&mut Self) -> std::result::Result<std::result::Result<T, Reason>, Halt>,
  ) -> std::result::Result<std::result::Result<T, Reason>, Halt> {
    let now = self.enricher.clock.unix();
    if let Some(answer) = self.enricher.cache.get(key, now) {
      return Ok(answer);
    }
    let answer = ask(self)?;
    if !matches!(&answer, Err(r) if r.code.is_temporary()) {
      let lasting = answer.as_ref().is_ok_and(lasting);
      self.enricher.cache.put(key, lasting, &answer, now);
    }
    Ok(answer)
  }

  /// [`Run::remembered`] for an album or an artist. One that could not be asked about is left alone for this run:
  /// its songs get no answer, and a later run asks.
  fn asked_once<T: Serialize + for<'d> Deserialize<'d>>(
    &mut self,
    key: &str,
    lasting: impl Fn(&T) -> bool,
    ask: impl FnOnce(&mut Self) -> std::result::Result<T, Halt>,
  ) -> std::result::Result<T, Halt> {
    if let Some(reason) = self.failed.get(key) {
      return Err(Halt::Reason(reason.clone()));
    }
    let answer = self.remembered(key, lasting, ask);
    if let Err(Halt::Reason(reason)) = &answer {
      self.failed.insert(key.to_string(), reason.clone());
    }
    answer
  }

  /// The same for what is no answer about a song by itself.
  fn remembered<T: Serialize + for<'d> Deserialize<'d>>(
    &mut self,
    key: &str,
    lasting: impl Fn(&T) -> bool,
    ask: impl FnOnce(&mut Self) -> std::result::Result<T, Halt>,
  ) -> std::result::Result<T, Halt> {
    let now = self.enricher.clock.unix();
    if let Some(answer) = self.enricher.cache.get(key, now) {
      return Ok(answer);
    }
    let answer = ask(self)?;
    self.enricher.cache.put(key, lasting(&answer), &answer, now);
    Ok(answer)
  }

  /// One question to one service.
  fn call<T>(&mut self, request: &Request, parse: impl Fn(&[u8]) -> Option<T>) -> std::result::Result<Option<T>, Halt> {
    let service = request.service();
    if !self.enricher.allowed.any() {
      return Err(Halt::Stop(Stop::new(StopCode::SwitchedOff)));
    }
    if !self.enricher.allowed.service(service) {
      return Err(Halt::Reason(Reason::about(ReasonCode::ServiceOff, service)));
    }
    if let Some(text) = self.out.get(&service) {
      return Err(Halt::Reason(Reason::new(ReasonCode::ServiceBusy, text.clone())));
    }
    match self.enricher.gate(service).call(&self.net, request, parse) {
      Ok(answer) => Ok(answer),
      Err(CallError::Stop(stop)) => Err(Halt::Stop(stop)),
      Err(CallError::Answer(reason)) => Err(Halt::Reason(reason)),
      Err(CallError::ServiceOut(text)) => {
        self.out.insert(service, text.clone());
        Err(Halt::Reason(Reason::new(ReasonCode::ServiceBusy, text)))
      }
    }
  }

  fn year(&mut self, song: &SongFacts, readings: &[Reading]) -> std::result::Result<YearAnswer, Halt> {
    match self.searched(song, readings)?.year {
      Ok(found) => self.check_groups(found),
      Err(reason) => Ok(Err(reason)),
    }
  }

  /// Whether the title and artist the song may have instead ([`SongFacts::offer`]) are right. Two things have to be
  /// known for that: MusicBrainz has that song, and the artist tag is nobody who could have sung it, nor somebody's
  /// own channel who could. At most five searches.
  fn names(&mut self, song: &SongFacts, as_it_is: &[Reading]) -> std::result::Result<NamesAnswer, Halt> {
    let Some(offer) = &song.offer else {
      return Ok(Err(not_known()));
    };
    let tag = Artists::parse(&song.artist);
    // The artist of the offer can be the tag's own, spelled out or with more names: then nobody else is in question.
    let uploader = (!tag.is_empty() && !is_by(&tag, &offer.names)).then(|| Uploader::new(tag, &song.artist));
    if uploader.is_some() {
      if is_own_version(&song.title) {
        let text = "The title says it is a version of its own, so who sings is not certain.";
        return Ok(Err(Reason::new(ReasonCode::Unsure, text)));
      }
      if let Some(reading) = as_it_is.iter().find(|r| r.sure) {
        match self.matched(&musicbrainz::Wanted::new(reading, song))? {
          Ok(_) => {
            return Ok(Ok(right_as_it_is(
              "MusicBrainz knows the song by this title and artist.",
            )))
          }
          Err(r) if is_miss(&r) => {}
          Err(r) => return Ok(Err(r)),
        }
      }
    }
    let mut first_miss = None;
    for names in [Some(&offer.names), offer.other_way.as_ref()].into_iter().flatten() {
      let named = song.named(names);
      let Ok(readings) = readings(&named) else { continue };
      let found = match self.searched(&named, &readings)?.genre {
        // Found with another dash of the title read as the artist's: not what was asked.
        Ok(found) if !found.sure && readings.len() > 1 => continue,
        Ok(found) => found,
        Err(r) if is_miss(&r) => {
          first_miss.get_or_insert(r);
          continue;
        }
        Err(r) => return Ok(Err(r)),
      };
      return self.judge(&named, names, &found, uploader.as_ref());
    }
    Ok(Err(first_miss.unwrap_or_else(not_known)))
  }

  /// MusicBrainz has the song under `names`: how sure they are. `named`: the song with them.
  fn judge(
    &mut self,
    named: &SongFacts,
    names: &Names,
    found: &genre::Evidence,
    uploader: Option<&Uploader>,
  ) -> std::result::Result<NamesAnswer, Halt> {
    if found.composer {
      let text = "The artist is a composer, so the recording could be anyone's.";
      return Ok(Err(Reason::new(ReasonCode::Ambiguous, text)));
    }
    let says = format!("MusicBrainz has \"{}\" by {}", names.title, names.artist);
    let answer = |confidence, why| {
      Ok(Ok(NamesFound {
        names: Some(names.clone()),
        confidence,
        why,
      }))
    };
    if !found.plain {
      return answer(Confidence::Medium, format!("{says}, in this version."));
    }
    // A guest only the answer names, or a comment nobody can read.
    if !found.sure {
      let why = format!("{says}, but says more about it than the title does.");
      return answer(Confidence::Medium, why);
    }
    let too_many = || answer(Confidence::Medium, format!("{says}, and too many others to be sure."));
    if let Some(uploader) = uploader {
      match self.share(named, &uploader.tag)? {
        // A singer who put their own version online: the title only says whose song it was first.
        Some(Share::Own) => return Ok(Ok(right_as_it_is("The artist has a version of their own of the song."))),
        // Written, the tag's artist would be gone from a song they may be on.
        Some(Share::Named) if !names_too(names, &uploader.tag) => {
          let why = format!("{says}, and also with {} on it.", uploader.tag.lead());
          return answer(Confidence::Medium, why);
        }
        Some(_) => {}
        None => return too_many(),
      }
      // "Juna Vale Music" may be Juna Vale, or not. So their own version is neither kept nor written over unasked.
      if let Some(singer) = uploader.singer.as_ref().filter(|s| !is_by(s, names)) {
        match self.share(named, singer)? {
          Some(Share::None) => {}
          Some(Share::Named) if names_too(names, singer) => {}
          Some(_) => {
            let why = format!(
              "{says}, but {} has recorded it too, and this may be theirs.",
              singer.lead()
            );
            return answer(Confidence::Medium, why);
          }
          None => return too_many(),
        }
      }
    }
    answer(Confidence::High, format!("{says} in this length."))
  }

  /// What `artist` has to do with `song`'s title, in whatever version. `None`: too many recordings to say.
  fn share(&mut self, song: &SongFacts, artist: &Artists) -> std::result::Result<Option<Share>, Halt> {
    let title = text::parse_title(&song.title);
    let asked = Request::Recordings {
      title: title.base.clone(),
      artist: artist.lead().to_string(),
      from_ms: song.duration_ms.saturating_sub(musicbrainz::NEARBY_MS),
      to_ms: song.duration_ms + musicbrainz::NEARBY_MS,
      studio: false,
      offset: 0,
    };
    let mut share = Share::None;
    let all = self.pages(&asked, &mut |page| share = share.max(page.share(&title, artist)))?;
    Ok((share != Share::None || all).then_some(share))
  }

  fn genre(&mut self, song: &SongFacts, readings: &[Reading]) -> std::result::Result<GenreAnswer, Halt> {
    let e = match self.searched(song, readings)?.genre {
      Ok(e) => e,
      Err(reason) => return Ok(Err(reason)),
    };
    // Neither would count.
    if e.restyled {
      return Ok(genre::decide(&e, None, &genre::Votes::default()));
    }
    let album = match &e.album {
      Some(id) => Some(self.album(id)?),
      None => None,
    };
    let artist = self.artist(&e.artist)?;
    Ok(genre::decide(&e, album.as_ref(), &artist))
  }

  /// The one search for a song, for its year, album and genre.
  fn searched(&mut self, song: &SongFacts, readings: &[Reading]) -> std::result::Result<Searched, Halt> {
    let lasting = |s: &Searched| s.year.is_ok() && s.genre.is_ok();
    self.remembered(&answer_key(song, "search"), lasting, |run| run.search(song, readings))
  }

  fn search(&mut self, song: &SongFacts, readings: &[Reading]) -> std::result::Result<Searched, Halt> {
    let nothing = |reason: Reason| Searched {
      year: Err(reason.clone()),
      genre: Err(reason),
    };
    let mut first_miss = None;
    for reading in readings {
      let want = musicbrainz::Wanted::new(reading, song);
      match self.matched(&want)? {
        Ok(matched) => {
          return Ok(Searched {
            genre: Ok(matched.evidence(&want)),
            year: musicbrainz::decide(&want, matched),
          })
        }
        // Only a song that is not there is worth a second reading; an unsure one stays unsure.
        Err(r) if is_miss(&r) => {
          first_miss.get_or_insert(r);
        }
        Err(r) => return Ok(nothing(r)),
      }
    }
    Ok(nothing(first_miss.unwrap_or_else(no_artist)))
  }

  /// An album or single with its votes, asked for once. The votes of its artists come along.
  fn album(&mut self, id: &str) -> std::result::Result<genre::Album, Halt> {
    let lasting = |a: &genre::Album| a.year.is_some() && !a.votes.is_empty();
    self.asked_once(&cache::key(&["album", id]), lasting, |run| {
      let answer = run.call(&Request::ReleaseGroup { id: id.into() }, musicbrainz::Group::read)?;
      let (album, artists) = answer.unwrap_or_default();
      let now = run.enricher.clock.unix();
      for (artist, votes) in artists {
        let key = cache::key(&["artist", &artist]);
        run.enricher.cache.put(&key, !votes.is_empty(), &votes, now);
      }
      Ok(album)
    })
  }

  fn artist(&mut self, id: &str) -> std::result::Result<genre::Votes, Halt> {
    if id.is_empty() {
      return Ok(genre::Votes::default());
    }
    let lasting = |v: &genre::Votes| !v.is_empty();
    self.asked_once(&cache::key(&["artist", id]), lasting, |run| {
      let answer = run.call(&Request::Artist { id: id.into() }, musicbrainz::read_artist)?;
      Ok(answer.unwrap_or_default())
    })
  }

  /// The recordings that are the song as `want` reads it.
  fn matched(
    &mut self,
    want: &musicbrainz::Wanted,
  ) -> std::result::Result<std::result::Result<musicbrainz::Matched, Reason>, Halt> {
    let pile = self.recordings(want)?;
    Ok(pile.and_then(|pile| musicbrainz::matched(want, pile)))
  }

  /// Every recording that fits the question, over as many pages as it takes. Of each page only what
  /// the decision needs is kept.
  fn recordings(
    &mut self,
    want: &musicbrainz::Wanted,
  ) -> std::result::Result<std::result::Result<musicbrainz::Pile, Reason>, Halt> {
    let mut all = musicbrainz::Pile::default();
    let asked = Request::Recordings {
      title: want.reading.title.base.clone(),
      artist: want.reading.artist.lead().to_string(),
      from_ms: want.duration_ms.saturating_sub(want.window()),
      to_ms: want.duration_ms + want.window(),
      studio: want.reading.title.is_plain(),
      offset: 0,
    };
    if self.pages(&asked, &mut |page| all.add(want, page))? || all.seen == 0 {
      return Ok(Ok(all));
    }
    Ok(Err(Reason::new(
      ReasonCode::Ambiguous,
      "MusicBrainz has too many recordings of this song to be sure.",
    )))
  }

  /// The pages of an answer from its first on, each asked for once per song; false when there are more than are read.
  fn pages(&mut self, asked: &Request, on: &mut dyn FnMut(&musicbrainz::Search)) -> std::result::Result<bool, Halt> {
    let mut seen = 0;
    for page in 0..MAX_PAGES {
      let mut request = asked.clone();
      if let Request::Recordings { offset, .. } = &mut request {
        *offset = page * PAGE;
      }
      let known = self.pages.iter().find(|p| p.0 == request).map(|p| p.1.clone());
      let found = match known {
        Some(found) => found,
        None => {
          let Some(found) = self.call(&request, musicbrainz::Search::read)? else {
            break;
          };
          let found = Rc::new(found);
          self.pages.push((request, found.clone()));
          found
        }
      };
      seen += found.recordings.len() as u64;
      on(&found);
      if found.recordings.is_empty() || seen >= found.count {
        return Ok(true);
      }
    }
    Ok(false)
  }

  /// The albums a year rests on are compared with their own first year: a song that first shows up on
  /// a later edition of an older album may be older than its recording says.
  fn check_groups(&mut self, mut found: musicbrainz::Found) -> std::result::Result<YearAnswer, Halt> {
    for id in std::mem::take(&mut found.check_groups) {
      // Asked before there were genres: the year alone.
      let known = self.enricher.cache.group_year(&id, self.enricher.clock.unix());
      let first = match known {
        Some(first) => first,
        None => self.album(&id)?.year,
      };
      match first {
        Some(y) if y < found.year => {
          return Ok(Err(Reason::new(
            ReasonCode::Unsure,
            format!(
              "The song is known only from a {} edition of an album from {y}.",
              found.year
            ),
          )))
        }
        Some(y) if y == found.year => {}
        _ => found.confidence = super::Confidence::Medium,
      }
    }
    Ok(Ok(found))
  }

  fn lyrics(&mut self, song: &SongFacts, readings: &[Reading]) -> std::result::Result<LyricsAnswer, Halt> {
    let mut first_miss = None;
    for reading in readings {
      if reading.title.kinds.contains(&Kind::Instrumental) {
        return Ok(Err(Reason::new(
          ReasonCode::Wordless,
          "The title says the song has no words.",
        )));
      }
      let want = lrclib::Wanted::new(reading, &song.album, song.duration_ms);
      let get = Request::LyricsGet {
        title: lrclib::ask_title(reading),
        artist: reading.artist.whole.clone(),
        album: song.album.clone(),
        seconds: (song.duration_ms + 500) / 1000,
      };
      let entry = self.call(&get, |b| serde_json::from_slice::<lrclib::Entry>(b).ok())?;
      if let Some(found) = entry.as_ref().and_then(|e| lrclib::from_get(&want, e)) {
        return Ok(Ok(found));
      }
      // What the direct question gave is weighed with the rest.
      let mut entries: Vec<lrclib::Entry> = entry.into_iter().collect();
      let mut answer = Err(no_artist());
      for title in lrclib::search_titles(reading) {
        let search = Request::LyricsSearch {
          title,
          artist: reading.artist.lead().to_string(),
        };
        lrclib::merge(
          &mut entries,
          self.call(&search, lrclib::read_search)?.unwrap_or_default(),
        );
        answer = lrclib::from_search(&want, &entries);
        if !matches!(&answer, Err(r) if matches!(r.code, ReasonCode::NotKnown | ReasonCode::NoMatch)) {
          break;
        }
      }
      match answer {
        Ok(found) => return Ok(Ok(found)),
        Err(r) if matches!(r.code, ReasonCode::NotKnown | ReasonCode::NoMatch) => {
          first_miss.get_or_insert(r);
        }
        Err(r) => return Ok(Err(r)),
      }
    }
    Ok(Err(first_miss.unwrap_or_else(no_artist)))
  }
}

impl Cache {
  /// What is already known about `song`, without asking anyone and without a permission: the answers of an
  /// earlier lookup of exactly these facts. A part whose answer is not kept any more is `NotAsked`.
  pub fn known(&self, song: &SongFacts, ask: &Ask) -> Proposal {
    self.known_at(song, ask, SystemClock.unix())
  }

  /// Forgets what LRCLIB said about the lyrics of `song`, so the next lookup asks it again: for a lookup of one
  /// song the user asked for by hand, which must not answer "none" from 30 days ago.
  pub fn forget_lyrics(&self, song: &SongFacts) {
    self.remove(&answer_key(song, "lyrics"));
  }

  /// What is kept about `was` is kept about `now` too: the same song after a part of its answer was written into
  /// it, its title and artist above all. What was not used yet is found again that way. An answer already kept about
  /// `now` stays. When the names written were not sure, the rest was judged without them, for another artist's song: that
  /// is not carried over, and a later lookup asks anew.
  pub fn carry_over(&self, was: &SongFacts, now: &SongFacts) {
    // What was offered, and where the song came from, is as true as before.
    let now = SongFacts {
      from_link: was.from_link,
      offer: was.offer.clone(),
      ..now.clone()
    };
    let copy = |from: &SongFacts, to: &SongFacts| {
      for what in ["year", "search", "lyrics"] {
        self.copy(&answer_key(from, what), &answer_key(to, what));
      }
    };
    let unnamed = was.title == now.title && was.artist == now.artist;
    if unnamed {
      copy(was, &now);
      self.copy(&names_key(was), &names_key(&now));
    }
    for names in was
      .offer
      .iter()
      .flat_map(|o| [Some(&o.names), o.other_way.as_ref()])
      .flatten()
    {
      if unnamed || (now.title == names.title && now.artist == names.artist) {
        copy(&was.named(names), &now.named(names));
      }
    }
  }

  /// `song` as a lookup that also asks for names goes on with it: with the title and artist that are kept for it and
  /// sure. `None`: as it is.
  fn named(&self, song: &SongFacts, now: i64) -> Option<SongFacts> {
    match self.names(song, now)? {
      Ok(NamesFound {
        names: Some(names),
        confidence: Confidence::High,
        ..
      }) => Some(song.named(&names)),
      _ => None,
    }
  }

  fn names(&self, song: &SongFacts, now: i64) -> Option<NamesAnswer> {
    song.offer.as_ref()?;
    self.get(&names_key(song), now)
  }

  pub(crate) fn known_at(&self, song: &SongFacts, ask: &Ask, now: i64) -> Proposal {
    let needs = ask.needs(song);
    let mut p = Proposal::nothing_asked(song);
    let named = self.named(song, now).filter(|_| needs.names);
    if let Some(answer) = self.names(song, now).filter(|_| needs.names) {
      p.names = names_part(answer);
    }
    let song = named.as_ref().unwrap_or(song);
    if needs.year || needs.album {
      match self.get::<YearAnswer>(&answer_key(song, "year"), now) {
        Some(Ok(found)) => fill_year(&mut p, found, song, &needs),
        Some(Err(reason)) => {
          p.year = nothing(needs.year, &reason);
          p.album = nothing(needs.album, &reason);
        }
        None => {}
      }
    }
    if needs.genre {
      if let Some(answer) = self.genre(song, now) {
        p.genre = genre_part(answer);
      }
    }
    if needs.lyrics {
      if let Some(answer) = self.get::<LyricsAnswer>(&answer_key(song, "lyrics"), now) {
        p.lyrics = lyrics_part(answer);
      }
    }
    p
  }

  /// The genre, when everything it rests on is kept.
  fn genre(&self, song: &SongFacts, now: i64) -> Option<GenreAnswer> {
    let e = match self.get::<Searched>(&answer_key(song, "search"), now)?.genre {
      Ok(e) => e,
      Err(reason) => return Some(Err(reason)),
    };
    if e.restyled {
      return Some(genre::decide(&e, None, &genre::Votes::default()));
    }
    let album: Option<genre::Album> = match &e.album {
      Some(id) => Some(self.get(&cache::key(&["album", id]), now)?),
      None => None,
    };
    let artist: genre::Votes = match e.artist.as_str() {
      "" => genre::Votes::default(),
      id => self.get(&cache::key(&["artist", id]), now)?,
    };
    Some(genre::decide(&e, album.as_ref(), &artist))
  }

  /// The first year of an album, when it is kept; `Some(None)`: MusicBrainz has none.
  fn group_year(&self, id: &str, now: i64) -> Option<Option<i32>> {
    let album = self.get::<genre::Album>(&cache::key(&["album", id]), now);
    album
      .map(|a| a.year)
      .or_else(|| self.get(&cache::key(&["group", id]), now))
  }

  /// What a lookup of `song`, its names too, would not have to ask for again.
  pub fn kept(&self, song: &SongFacts) -> Kept {
    self.kept_at(song, SystemClock.unix())
  }

  pub(crate) fn kept_at(&self, song: &SongFacts, now: i64) -> Kept {
    if readings(song).is_err() {
      return Kept {
        search: true,
        year: true,
        genre: true,
        lyrics: true,
        names: true,
        names_right: false,
        album: String::new(),
      };
    }
    let answer = self.names(song, now);
    let names = song.offer.is_none() || answer.is_some();
    let names_right = matches!(&answer, Some(Ok(found)) if found.names.is_none());
    let named = self.named(song, now);
    let song = named.as_ref().unwrap_or(song);
    let search = self.get::<Searched>(&answer_key(song, "search"), now);
    let genre = self.genre(song, now).is_some();
    let checked = |f: &musicbrainz::Found| f.check_groups.iter().all(|id| self.group_year(id, now).is_some());
    let year = self.get::<YearAnswer>(&answer_key(song, "year"), now).is_some()
      || search.as_ref().is_some_and(|s| s.year.as_ref().map_or(true, checked));
    let lyrics = self.get::<LyricsAnswer>(&answer_key(song, "lyrics"), now).is_some();
    let found = search.as_ref().and_then(|s| s.genre.as_ref().ok());
    let album = match found {
      Some(e) => e.album.clone().unwrap_or_else(|| e.artist.clone()),
      None if song.album.trim().is_empty() => song.id.clone(),
      None => format!("{}\n{}", text::name_key(&song.artist), text::album_key(&song.album)),
    };
    Kept {
      search: search.is_some(),
      year,
      genre,
      lyrics,
      names,
      names_right,
      album,
    }
  }
}

/// What is kept about a song ([`Cache::kept`]). Without `search` a lookup asks for the song once; what is needed
/// and not kept then takes one more question per `album`. Without `names` it first asks who the song is by: at most
/// three questions more (the offer, the other way round, and the tag's own name with that title). With them kept the
/// rest is said of the song they name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kept {
  pub search: bool,
  pub year: bool,
  pub genre: bool,
  pub lyrics: bool,
  /// True too when nobody else is offered.
  pub names: bool,
  /// The title and artist are right as they are, whatever the title looks like.
  pub names_right: bool,
  /// Songs with the same text here share that question.
  pub album: String,
}

impl Proposal {
  fn nothing_asked(song: &SongFacts) -> Proposal {
    Proposal {
      id: song.id.clone(),
      names: Part::NotAsked,
      year: Part::NotAsked,
      album: Part::NotAsked,
      lyrics: Part::NotAsked,
      genre: Part::NotAsked,
      musicbrainz: None,
    }
  }
}

/// `reason` for a part that was asked for.
fn nothing<T>(asked: bool, reason: &Reason) -> Part<T> {
  match asked {
    true => Part::Nothing { reason: reason.clone() },
    false => Part::NotAsked,
  }
}

fn names_part(answer: NamesAnswer) -> Part<Names> {
  match answer {
    Ok(NamesFound { names: None, .. }) => Part::AlreadyRight,
    Ok(NamesFound {
      names: Some(value),
      confidence,
      why,
    }) => Part::Found {
      value,
      source: Service::Musicbrainz,
      confidence,
      why,
    },
    Err(reason) => Part::Nothing { reason },
  }
}

fn lyrics_part(answer: LyricsAnswer) -> Part<super::Lyrics> {
  match answer {
    Ok(found) => Part::Found {
      value: found.lyrics,
      source: Service::Lrclib,
      confidence: found.confidence,
      why: found.why,
    },
    Err(reason) => Part::Nothing { reason },
  }
}

fn genre_part(answer: GenreAnswer) -> Part<String> {
  match answer {
    Ok(found) => Part::Found {
      value: found.genre.to_string(),
      source: Service::Musicbrainz,
      confidence: found.confidence,
      why: found.why,
    },
    Err(reason) => Part::Nothing { reason },
  }
}

/// The key of one answer about a song. The file name is in it because its "(Live)" can change the answer; a
/// key is a hash. A song from a link may be a little longer than its recording, so its year is another answer.
pub(super) fn answer_key(song: &SongFacts, what: &str) -> String {
  let seconds = (song.duration_ms / 1000).to_string();
  let mut parts = vec![what, &song.title, &song.artist, &song.album, &seconds, &song.file_name];
  if song.from_link && what != "lyrics" {
    parts.push("link");
  }
  cache::key(&parts)
}

/// The key of the answer to who a song is by: it depends on who else was offered.
fn names_key(song: &SongFacts) -> String {
  let seconds = (song.duration_ms / 1000).to_string();
  let mut parts = vec![
    "names",
    &song.title,
    &song.artist,
    &song.album,
    &seconds,
    &song.file_name,
  ];
  let ways = song.offer.iter().flat_map(|o| [Some(&o.names), o.other_way.as_ref()]);
  for names in ways.flatten() {
    parts.extend([names.title.as_str(), names.artist.as_str()]);
  }
  cache::key(&parts)
}

/// Whom the artist tag names, when the title names somebody else.
struct Uploader {
  tag: Artists,
  /// Who the tag's channel may be besides ([`singer_behind`]), when that is another name to search for.
  singer: Option<Artists>,
}

impl Uploader {
  fn new(tag: Artists, artist: &str) -> Uploader {
    let singer = singer_behind(artist).map(|s| Artists::parse(&s));
    let singer = singer.filter(|s| !s.is_empty() && text::fold(s.lead()) != text::fold(tag.lead()));
    Uploader { tag, singer }
  }
}

/// Whether `names` are a song of `artist`'s.
fn is_by(artist: &Artists, names: &Names) -> bool {
  text::agree_text(artist, &[], &names.artist, &[]).level != Agree::No
}

/// Whether `names` say that `artist` is on the song, as a second name or a guest too.
fn names_too(names: &Names, artist: &Artists) -> bool {
  let theirs = Artists::parse(&names.artist);
  let feats = text::parse_title(&names.title).feats;
  let lead = text::name_key(artist.lead());
  let is = |n: &String| text::name_key(n) == lead;
  [&theirs.main, &theirs.split, &theirs.feats, &feats]
    .iter()
    .any(|all| all.iter().any(is))
}

fn right_as_it_is(why: &str) -> NamesFound {
  NamesFound {
    names: None,
    confidence: Confidence::High,
    why: why.into(),
  }
}

/// The service does not have the song so: another way to read it may be the right one.
fn is_miss(r: &Reason) -> bool {
  matches!(r.code, ReasonCode::NotKnown | ReasonCode::NoMatch)
}

fn not_known() -> Reason {
  Reason::new(ReasonCode::NotKnown, "MusicBrainz does not know this song.")
}

fn no_artist() -> Reason {
  Reason::new(
    ReasonCode::NoArtist,
    "The song has no artist, so nothing can be looked up.",
  )
}

/// The ways to read a song, with what its file name and album say about the version added.
fn readings(song: &SongFacts) -> std::result::Result<Vec<Reading>, Reason> {
  if song.title.trim().is_empty() {
    return Err(Reason::new(
      ReasonCode::NoTitle,
      "The song has no title, so nothing can be looked up.",
    ));
  }
  if text::too_long(&song.title) {
    return Err(Reason::new(
      ReasonCode::NoTitle,
      "The song's title is too long to be one, so nothing can be looked up.",
    ));
  }
  if song.duration_ms == 0 {
    return Err(Reason::new(
      ReasonCode::NoDuration,
      "The song's length is not known, so no answer could be checked.",
    ));
  }
  let mut all = text::readings(&song.title, &song.artist);
  if all.is_empty() {
    return Err(no_artist());
  }
  let stem = song.file_name.rsplit(['/', '\\']).next().unwrap_or_default();
  // "Song (feat. X)" without an ending keeps its "X)".
  let ending = |s: &str| s.len() <= 5 && s.chars().all(|c| c.is_ascii_alphanumeric());
  let stem = stem.rsplit_once('.').filter(|s| ending(s.1)).map_or(stem, |s| s.0);
  let stem: String = stem.chars().take(text::MAX_TEXT).collect();
  let file = text::parse_title(&stem);
  // Without the artist's name at its end, a version after a dash shows: "Song - Live in X - Band".
  let inner = text::readings(&stem, &song.artist).into_iter().next().map(|r| r.title);
  let names: Vec<&text::Title> = [Some(&file), inner.as_ref()].into_iter().flatten().collect();
  let album = text::parse_title(&song.album);
  let album_kinds = text::album_kinds(&song.album);
  for r in &mut all {
    // A band called "Live" in the file name is no live recording.
    let of_artist = match text::classify(r.artist.lead(), Place::Tail) {
      Extra::Version(kinds, _) => kinds,
      _ => Default::default(),
    };
    let stated = r.title.kinds.clone();
    let new = |kinds: &BTreeSet<Kind>| kinds.iter().any(|k| !stated.contains(k) && !of_artist.contains(k));
    for t in &names {
      r.title.kinds.extend(t.kinds.difference(&of_artist).copied());
      // The words of a live song say where it was; those of another version, which one it is.
      if (t.kinds.contains(&Kind::Live) && r.title.kinds.contains(&Kind::Live)) || new(&t.kinds) {
        r.title.words.extend(t.words.iter().cloned());
      }
      r.hinted.extend(t.feats.iter().cloned());
    }
    if !album_kinds.contains(&Kind::Live) && new(&album_kinds) {
      r.title.words.extend(album.words.iter().cloned());
    }
    r.title.kinds.extend(album_kinds.difference(&of_artist).copied());
    // "Song (feat. X) - Single" names the guest of the song it is named after.
    if album.key() == r.title.key() {
      r.hinted.extend(album.feats.iter().cloned());
    }
  }
  Ok(all)
}

fn fill_year(p: &mut Proposal, found: musicbrainz::Found, song: &SongFacts, needs: &Needs) {
  if needs.year {
    p.year = if song.year == Some(found.year) {
      Part::AlreadyRight
    } else {
      Part::Found {
        value: YearFound {
          year: found.year,
          differs: song.year.is_some(),
          had: song.year,
        },
        source: Service::Musicbrainz,
        confidence: found.confidence,
        why: found.why,
      }
    };
  }
  if needs.album {
    p.album = match found.album {
      Ok(title) => Part::Found {
        why: format!("The first album with the song, \"{title}\"."),
        value: title,
        source: Service::Musicbrainz,
        confidence: found.confidence,
      },
      Err(reason) => Part::Nothing { reason },
    };
  }
  p.musicbrainz = Some(found.ids);
}
