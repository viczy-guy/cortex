//! The music (#314): the Spotify already on the Mac, shown and controlled.
//! Spotify says by itself when a song starts, pauses or ends; what is asked
//! of it is AppleScript, worded here and only here. Time is an argument.

use serde::{Deserialize, Serialize};

pub mod roll;
pub mod site;

pub const APP: &str = "com.spotify.client";
/// Ten minutes paused, and it may be closed, when you chose so.
pub const IDLE_MS: u64 = 10 * 60 * 1000;
const MAX_TEXT: usize = 200;
/// What played lately, without the one on now.
const MAX_PLAYED: usize = 10;
/// "Only this song" goes back to its start this long before its end: later,
/// Spotify may have gone on to the next one.
const BEFORE_END_MS: u64 = 900;
/// The longest blend of one song into the next Spotify offers, and a little.
const BLEND_MS: u64 = 13_000;
/// A song you skipped yourself is not brought back.
const SKIPPED_MS: u64 = 4_000;
/// As many songs as the site says come next.
const MAX_SKIP: u8 = 20;
/// What Spotify told this long before a skip ended is of a song on the way.
const TOLD_BEFORE_MS: u64 = 250;
/// Between what a script answers: in no song's name.
const BETWEEN: char = '\u{1f}';

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Track {
    pub id: String,
    pub name: String,
    pub artist: String,
    pub album: String,
    /// Its length; 0 when Spotify did not say.
    pub ms: u64,
    /// Where its album's cover is, the smallest one.
    pub cover: Option<String>,
}

impl Track {
    /// `None` without a name: an ad, or nothing. Texts are cut, never refused.
    pub fn new(id: &str, name: &str, artist: &str, album: &str, ms: u64) -> Option<Self> {
        let name = cut(name);
        (!name.is_empty() && !id.starts_with("spotify:ad:")).then(|| Self {
            id: cut(id),
            name,
            artist: cut(artist),
            album: cut(album),
            ms,
            cover: None,
        })
    }
}

fn cut(text: &str) -> String {
    let text = text.chars().filter(|c| !c.is_control());
    text.take(MAX_TEXT).collect::<String>().trim().to_owned()
}

/// One of Spotify's own addresses for a song or an episode: what may go in a script.
fn is_playable(id: &str) -> bool {
    let of = |kind: &str| id.strip_prefix("spotify:")?.strip_prefix(kind);
    of("track:")
        .or_else(|| of("episode:"))
        .is_some_and(|id| id.len() == 22 && id.bytes().all(|b| b.is_ascii_alphanumeric()))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Repeat {
    #[default]
    Off,
    /// The playlist or the album, Spotify's own.
    List,
    /// Only this song: Spotify lets nobody else ask for it, so Ferlo takes
    /// the song back to its start.
    One,
}

/// What plays, as of `at`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Playing {
    pub playing: bool,
    pub track: Option<Track>,
    pub position: u64,
    pub at: u64,
}

impl Playing {
    /// What Spotify told by itself: its state's word, the song, and where it is, in seconds.
    pub fn told(state: &str, track: Option<Track>, seconds: f64, at: u64) -> Self {
        let playing = state == "Playing" && track.is_some();
        let track = track.filter(|_| state != "Stopped");
        let seconds = if seconds.is_finite() { seconds } else { 0.0 };
        Self {
            playing,
            position: (seconds.clamp(0.0, 86_400.0) * 1000.0) as u64,
            track,
            at,
        }
    }

    pub fn position_at(&self, now: u64) -> u64 {
        let gone = if self.playing {
            now.saturating_sub(self.at)
        } else {
            0
        };
        let end = self.track.as_ref().map_or(0, |track| track.ms);
        let at = self.position.saturating_add(gone);
        if end > 0 {
            at.min(end)
        } else {
            at
        }
    }

    fn is_song(&self, other: &Self) -> bool {
        self.track.as_ref().map(|t| &t.id) == other.track.as_ref().map(|t| &t.id)
    }
}

/// What you ask of it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "do", rename_all = "lowercase")]
pub enum Ask {
    Play,
    Pause,
    Next,
    Previous,
    Seek {
        ms: u64,
    },
    Volume {
        level: u8,
    },
    Repeat {
        mode: Repeat,
    },
    Shuffle {
        on: bool,
    },
    /// One of those that played, again; or one of `list`, which goes on from it.
    Track {
        id: String,
        #[serde(default)]
        list: Option<String>,
    },
    /// On to a song `by` places ahead, as so many presses of next: what comes
    /// after it stays as it was. `past`: the times the same song comes before it.
    Skip {
        to: String,
        by: u8,
        #[serde(default)]
        past: u8,
    },
    /// Ferlo's own, for "only this song": back to its start, if it is ending.
    #[serde(skip)]
    Again,
}

impl Ask {
    /// The line that asks for it; `None` for one that is not to be asked.
    fn line(&self) -> Option<String> {
        Some(match self {
            Self::Play => "play".into(),
            Self::Pause => "pause".into(),
            Self::Next => "next track".into(),
            Self::Previous => "previous track".into(),
            Self::Seek { ms } => format!("set player position to {}", ms / 1000),
            Self::Volume { level } => format!("set sound volume to {}", (*level).min(100)),
            Self::Repeat { mode: Repeat::One } => String::new(),
            Self::Repeat { mode } => format!("set repeating to {}", *mode == Repeat::List),
            Self::Shuffle { on } => format!("set shuffling to {on}"),
            Self::Track { id, .. } if !is_playable(id) => return None,
            Self::Track { id, list: None } => format!("play track \"{id}\""),
            Self::Track { id, list: Some(list) } => {
                let list = site::From::read(list)?.uri();
                format!("play track \"{id}\" in context \"{list}\"")
            }
            Self::Skip { to, .. } if !is_playable(to) => return None,
            // One at a time: the next is asked for once this one is there.
            Self::Skip { to, by, past } => format!(
                "set copies to {past}
repeat {} times
set was to id of current track
next track
repeat 12 times
delay 0.05
try
if id of current track is not was then exit repeat
end try
end repeat
set went to false
try
set went to (id of current track is \"{to}\")
end try
if went and copies is 0 then exit repeat
if went then set copies to copies - 1
end repeat",
                (*by).clamp(1, MAX_SKIP)
            ),
            Self::Again => "if (duration of current track) - ((player position) * 1000) < 3000 then set player position to 0".into(),
        })
    }

    /// A skip counted again from what comes next by now: you may have queued a
    /// song since it was shown. `None`: that song is on already.
    pub fn counted(self, next: &site::Next) -> Option<Self> {
        let Self::Skip { to, by, past } = self else {
            return Some(self);
        };
        let mut its = (1..).zip(&next.songs).filter(|(_, one)| one.id == to);
        let by = match its.nth(past.into()) {
            Some((at, _)) => at,
            None if past == 0 && next.now.as_ref().is_some_and(|now| now.id == to) => return None,
            None => by,
        };
        Some(Self::Skip { to, by, past })
    }

    /// How long it takes beyond the others, in seconds.
    pub fn takes(&self) -> u64 {
        match self {
            Self::Skip { by, .. } => (*by).min(MAX_SKIP).into(),
            _ => 0,
        }
    }

    /// It changes which song plays: what comes next is your doing.
    fn skips(&self) -> bool {
        matches!(
            self,
            Self::Next | Self::Previous | Self::Track { .. } | Self::Skip { .. }
        )
    }
}

/// Asks `what`, then how everything is; only how it is, without `what`. A
/// closed Spotify answers nothing, and no script opens it; one that does not
/// answer is waited for `seconds`. [`read`] reads it.
pub fn script(what: Option<&Ask>, seconds: u64) -> Option<String> {
    let (line, wait) = match what {
        // What it was asked shows a moment later.
        Some(ask) => (ask.line()?, "delay 0.2"),
        None => (String::new(), ""),
    };
    // Numbers as whole ones: the others are written with your region's comma.
    Some(format!(
        "if application id \"{APP}\" is not running then return \"\"
try
with timeout of {seconds} seconds
tell application id \"{APP}\"
{line}
{wait}
set d to character id 31
set said to (player state as text) & d & (sound volume as integer) & d & repeating & d & shuffling
try
set said to said & d & (((player position) * 1000) as integer)
set one to current track
set said to said & d & (duration of one as integer) & d & (id of one) & d & (name of one) & d & (artist of one) & d & (album of one)
set said to said & d & (artwork url of one)
end try
return said
end tell
end timeout
on error number failed
return \"error\" & failed
end try"
    ))
}

/// What came back from a script.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Said {
    Answer(Answer),
    /// It is not open, or not yet.
    Closed,
    /// The Mac does not let Ferlo ask things of it.
    Refused,
    /// It did not answer, or not in words known here.
    Nothing,
}

/// How everything is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    pub playing: Playing,
    pub volume: u8,
    pub repeating: bool,
    pub shuffling: bool,
    pub cover: Option<String>,
}

pub fn read(text: &str, at: u64) -> Said {
    match text.trim() {
        "" | "error-600" => Said::Closed,
        "error-1743" => Said::Refused,
        _ => answer(text, at).map_or(Said::Nothing, Said::Answer),
    }
}

fn answer(text: &str, at: u64) -> Option<Answer> {
    let parts: Vec<&str> = text.trim_end_matches('\n').split(BETWEEN).collect();
    let part = |i: usize| parts.get(i).copied().unwrap_or_default();
    let number = |i: usize| part(i).trim().parse::<u64>().unwrap_or(0);
    let state = match part(0) {
        "playing" => "Playing",
        "paused" => "Paused",
        "stopped" => "Stopped",
        _ => return None,
    };
    let mut track = Track::new(part(6), part(7), part(8), part(9), number(5));
    if let Some(track) = &mut track {
        track.cover = small(part(10));
    }
    Some(Answer {
        playing: Playing::told(state, track, number(4) as f64 / 1000.0, at),
        volume: part(1).trim().parse::<u8>().ok()?.min(100),
        repeating: part(2) == "true",
        shuffling: part(3) == "true",
        cover: cover(part(10)),
    })
}

/// The sizes it keeps of an album's cover: 640, 300 and 64 points wide.
const COVERS: [&str; 3] = ["ab67616d0000b273", "ab67616d00001e02", "ab67616d00004851"];

/// The album's cover, on Spotify's own pictures server, whichever of its
/// names was told; the middle size, enough for the island.
fn cover(url: &str) -> Option<String> {
    sized(url, COVERS[1])
}

/// The smallest one, for a song in a list.
pub fn small(url: &str) -> Option<String> {
    sized(url, COVERS[2])
}

fn sized(url: &str, size: &str) -> Option<String> {
    let (host, id) = url.trim().strip_prefix("https://")?.split_once("/image/")?;
    let its = host == "i.scdn.co" || host.ends_with(".spotifycdn.com");
    let hex = !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_hexdigit());
    // Another picture, a podcast's, has no other size known here.
    let (size, rest) = match COVERS.iter().find_map(|one| id.strip_prefix(one)) {
        Some(rest) => (size, rest),
        None => ("", id),
    };
    (its && hex).then(|| format!("https://i.scdn.co/image/{size}{rest}"))
}

/// What plays, what played, and what Ferlo itself has to do about it.
#[derive(Debug, Default)]
pub struct Player {
    now: Playing,
    /// Only this song.
    one: bool,
    paused_at: Option<u64>,
    skipped_at: Option<u64>,
    /// When the last skip ended.
    went_at: u64,
    played: Vec<Track>,
    /// Of those, the ones a skip went over (#316), the newest first.
    skipped: Vec<String>,
}

/// What is due by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Due {
    /// The song is ending, and it is the one to repeat.
    Again,
    /// Paused for ten minutes.
    Close,
}

impl Player {
    pub fn now(&self) -> &Playing {
        &self.now
    }

    pub fn repeats_one(&self) -> bool {
        self.one
    }

    /// The last ones, the newest first, without the one on now.
    pub fn played(&self) -> &[Track] {
        let on = self.now.track.as_ref();
        let before = match self.played.first() {
            Some(first) if on.is_some_and(|on| on.id == first.id) => &self.played[1..],
            _ => &self.played,
        };
        &before[..before.len().min(MAX_PLAYED)]
    }

    /// Those of [`Self::played`] a skip went over, never heard.
    pub fn skipped(&self) -> &[String] {
        &self.skipped
    }

    /// A skip went over `songs`, the first passed first (#316): they stay
    /// among those that played, marked, instead of leaving the list.
    pub fn skipped_over(&mut self, to: &str, songs: Vec<Track>) {
        // Spotify may tell of the song skipped to before it answers: they go under it.
        let under = usize::from(self.played.first().is_some_and(|first| first.id == to));
        let over = songs
            .into_iter()
            .filter(|track| is_playable(&track.id) && track.id != to);
        for track in over {
            self.played.retain(|one| one.id != track.id);
            self.skipped.retain(|id| *id != track.id);
            self.skipped.insert(0, track.id.clone());
            self.played.insert(under.min(self.played.len()), track);
        }
        self.played.truncate(MAX_PLAYED + 1);
        let played = &self.played;
        self.skipped
            .retain(|id| played.iter().any(|one| one.id == *id));
    }

    /// What was due is done, or could not be: it is not due again by itself.
    pub fn settled(&mut self, due: Due, worked: bool) {
        match due {
            Due::Again if !worked => self.one = false,
            Due::Again => {}
            Due::Close => self.paused_at = None,
        }
    }

    /// You asked for something.
    pub fn asked(&mut self, ask: &Ask, now: u64) {
        if ask.skips() {
            self.skipped_at = Some(now);
        }
        if let Ask::Repeat { mode } = ask {
            self.one = *mode == Repeat::One;
        }
    }

    /// It did what you asked, at `now`: a skip takes a while.
    pub fn done(&mut self, ask: &Ask, now: u64) {
        if matches!(ask, Ask::Skip { .. }) {
            self.went_at = now;
            self.skipped_at = Some(now);
        }
    }

    /// Told before the last skip ended, and heard after it: the songs on the way.
    pub fn is_past(&self, told: &Playing) -> bool {
        told.at + TOLD_BEFORE_MS < self.went_at
    }

    /// What plays now. `true` when the song to repeat ended before Ferlo took
    /// it back (one song blending into the next): the one before is to play.
    pub fn hear(&mut self, next: Playing, now: u64) -> bool {
        let before = std::mem::replace(&mut self.now, next);
        // What Spotify tells by itself has no cover.
        if self.now.is_song(&before) {
            if let (Some(now), Some(was)) = (&mut self.now.track, &before.track) {
                now.cover = now.cover.take().or_else(|| was.cover.clone());
            }
        }
        if self.now.playing || self.now.track.is_none() {
            self.paused_at = None;
        } else if before.playing || self.paused_at.is_none() {
            self.paused_at = Some(now);
        }
        // A file of yours cannot be asked for again: it is not listed.
        let on = self.now.track.as_ref();
        if let Some(track) = on.filter(|track| self.now.playing && is_playable(&track.id)) {
            if self.played.first().is_none_or(|last| last.id != track.id) {
                self.played.retain(|one| one.id != track.id);
                self.skipped.retain(|id| *id != track.id);
                self.played.insert(0, track.clone());
                self.played.truncate(MAX_PLAYED + 1);
                let played = &self.played;
                self.skipped
                    .retain(|id| played.iter().any(|one| one.id == *id));
            } else if track.cover.is_some() {
                self.played[0].cover.clone_from(&track.cover);
            }
        }
        let yours = self
            .skipped_at
            .is_some_and(|at| now.saturating_sub(at) < SKIPPED_MS);
        let ended = before.track.as_ref().is_some_and(|track| {
            before.playing && track.ms > 0 && before.position_at(now) + BLEND_MS >= track.ms
        });
        self.one && ended && !yours && self.now.playing && !self.now.is_song(&before)
    }

    /// How long until something is due, `close`: you chose to close it when paused.
    pub fn wait(&self, now: u64, close: bool) -> Option<u64> {
        let again = self.now.track.as_ref().filter(|track| {
            self.one && self.now.playing && track.ms > BEFORE_END_MS + self.now.position
        });
        let again =
            again.map(|track| (track.ms - BEFORE_END_MS).saturating_sub(self.now.position_at(now)));
        let idle = self.paused_at.filter(|_| close);
        let idle = idle.map(|at| at.saturating_add(IDLE_MS).saturating_sub(now));
        [again, idle].into_iter().flatten().min()
    }

    /// What is due now.
    pub fn due(&self, now: u64, close: bool) -> Option<Due> {
        if self.wait(now, close)? > 0 {
            return None;
        }
        Some(if self.now.playing {
            Due::Again
        } else {
            Due::Close
        })
    }
}

#[cfg(test)]
mod tests;
