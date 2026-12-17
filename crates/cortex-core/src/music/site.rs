//! Spotify's site (#315): the Spotify app says which song plays, only its
//! site says which ones its playlist has. You sign in there with an app of
//! your own, only to read; what is asked and how it is read is here.

use serde::Serialize;
use serde_json::Value;

use super::{is_playable, Track};

pub const ACCOUNTS: &str = "https://accounts.spotify.com";
pub const API: &str = "https://api.spotify.com/v1";
/// Where you are sent back to, on this computer: what is registered with
/// your app. Busy, another port will do: the site looks only at the rest.
pub const PORT: u16 = 8888;
/// What plays and what comes next, your playlists and the songs you liked;
/// nothing that changes them.
const MAY: &str =
    "user-read-currently-playing user-read-playback-state playlist-read-private playlist-read-collaborative user-library-read";
const MAX_KEY: usize = 2048;
/// Songs read at a time; the rest, once you ask for more.
pub const STEP: usize = 500;

/// The app of yours at the site. Not a secret.
pub fn is_client_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

/// What the site hands over: these letters only, so that it can go in a
/// command or a setting of `curl`'s as it is.
pub fn is_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= MAX_KEY
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._~+/=".contains(&b))
}

/// Bytes as letters an address takes.
pub fn letters(bytes: &[u8]) -> String {
    let text = crate::photos::base64(bytes);
    let text = text.trim_end_matches('=');
    text.replace('+', "-").replace('/', "_")
}

pub fn back(port: u16) -> String {
    format!("http://127.0.0.1:{port}/callback")
}

fn pairs(all: &[(&str, &str)]) -> String {
    let safe = |text: &str| -> String {
        text.bytes().fold(String::new(), |mut out, b| {
            if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
                out.push(char::from(b));
            } else {
                out.push_str(&format!("%{b:02X}"));
            }
            out
        })
    };
    let all = all
        .iter()
        .map(|(key, value)| format!("{key}={}", safe(value)));
    all.collect::<Vec<_>>().join("&")
}

/// The page where you let Ferlo in; `state` comes back with the answer, and
/// `challenge` is what only the one who asked can answer.
pub fn enter_url(accounts: &str, client: &str, port: u16, state: &str, challenge: &str) -> String {
    let asks = pairs(&[
        ("response_type", "code"),
        ("client_id", client),
        ("scope", MAY),
        ("redirect_uri", &back(port)),
        ("state", state),
        ("code_challenge_method", "S256"),
        ("code_challenge", challenge),
        // Always shows which account it is: the browser may have another.
        ("show_dialog", "true"),
    ]);
    format!("{accounts}/authorize?{asks}")
}

/// What a browser asked for at [`back`]: your yes, with its code, or your no.
/// `None` for anything else, and for an answer to a question not asked here.
pub fn came_back(request: &str, state: &str) -> Option<Result<String, ()>> {
    let path = request.lines().next()?.strip_prefix("GET /callback?")?;
    let query = path.split(' ').next()?;
    let value = |key: &str| {
        let mut all = query.split('&').filter_map(|pair| pair.split_once('='));
        all.find(|(k, _)| *k == key).map(|(_, value)| value)
    };
    if value("state") != Some(state) {
        return None;
    }
    match (value("code"), value("error")) {
        (Some(code), None) if is_key(code) => Some(Ok(code.to_owned())),
        (None, Some(_)) => Some(Err(())),
        _ => None,
    }
}

pub fn code_form(client: &str, code: &str, port: u16, verifier: &str) -> String {
    pairs(&[
        ("grant_type", "authorization_code"),
        ("code", code),
        ("redirect_uri", &back(port)),
        ("client_id", client),
        ("code_verifier", verifier),
    ])
}

pub fn again_form(client: &str, kept: &str) -> String {
    pairs(&[
        ("grant_type", "refresh_token"),
        ("refresh_token", kept),
        ("client_id", client),
    ])
}

/// What lets Ferlo read for `secs`, and what gets the next one, when it changed.
#[derive(Clone, PartialEq, Eq)]
pub struct Keys {
    pub access: String,
    pub kept: Option<String>,
    pub secs: u64,
    /// All of what is asked for today: who signed in before has less.
    pub all: bool,
}

pub fn keys(text: &str) -> Option<Keys> {
    let v: Value = serde_json::from_str(text).ok()?;
    let key = |name: &str| Some(v[name].as_str()?.to_owned()).filter(|key| is_key(key));
    Some(Keys {
        access: key("access_token")?,
        kept: key("refresh_token"),
        secs: v["expires_in"].as_u64().unwrap_or(3600).min(86_400),
        // Not told: what was asked for.
        all: v["scope"].as_str().is_none_or(|given| {
            MAY.split(' ')
                .all(|one| given.split(' ').any(|given| given == one))
        }),
    })
}

/// The site no longer takes what Ferlo kept: six months went by, you took it
/// back, or your app there is gone.
pub fn is_over(text: &str) -> bool {
    let v: Value = serde_json::from_str(text).unwrap_or_default();
    v["error"] == "invalid_grant" || v["error"] == "invalid_client"
}

/// What `curl` wrote: what came, then its status and how many seconds to wait.
pub fn answer(text: &str) -> Option<(&str, u16, u64)> {
    let (body, end) = text.rsplit_once('\n')?;
    let (status, wait) = end.split_once(' ')?;
    Some((body, status.parse().ok()?, wait.trim().parse().unwrap_or(0)))
}

/// A list of songs: what a song plays from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum From {
    Playlist(String),
    Album(String),
    /// The ones you liked; the address is yours, by your name there.
    Liked(String),
}

impl From {
    /// `None` for a list that is not one of these (an artist, a radio, a podcast).
    pub fn read(uri: &str) -> Option<Self> {
        let parts: Vec<&str> = uri.split(':').collect();
        let id = |id: &str| {
            let good = id.len() == 22 && id.bytes().all(|b| b.is_ascii_alphanumeric());
            good.then(|| id.to_owned())
        };
        let name = |name: &str| {
            let good = |b: u8| b.is_ascii_alphanumeric() || b"-_.%".contains(&b);
            !name.is_empty() && name.len() <= 200 && name.bytes().all(good)
        };
        match parts[..] {
            ["spotify", "playlist", one] | ["spotify", "user", _, "playlist", one] => {
                id(one).map(Self::Playlist)
            }
            ["spotify", "album", one] => id(one).map(Self::Album),
            ["spotify", "user", who, "collection"] if name(who) => {
                Some(Self::Liked(uri.to_owned()))
            }
            ["spotify", "collection"] | ["spotify", "collection", "tracks"] => {
                Some(Self::Liked(uri.to_owned()))
            }
            _ => None,
        }
    }

    pub fn uri(&self) -> String {
        match self {
            Self::Playlist(id) => format!("spotify:playlist:{id}"),
            Self::Album(id) => format!("spotify:album:{id}"),
            Self::Liked(uri) => uri.clone(),
        }
    }

    pub fn kind(&self) -> Kind {
        match self {
            Self::Playlist(_) => Kind::Playlist,
            Self::Album(_) => Kind::Album,
            Self::Liked(_) => Kind::Liked,
        }
    }

    /// Where its name is; the ones you liked have none.
    pub fn about(&self) -> Option<String> {
        match self {
            Self::Playlist(id) => Some(format!("/playlists/{id}?fields=name,snapshot_id")),
            Self::Album(id) => Some(format!("/albums/{id}")),
            Self::Liked(_) => None,
        }
    }

    /// Its songs from the one at `at` on, as many as the site gives at a time.
    pub fn songs(&self, at: usize) -> String {
        match self {
            Self::Playlist(id) => {
                let song =
                    "(uri,name,duration_ms,artists(name),show(name),album(name,images),images)";
                format!("/playlists/{id}/items?limit=100&offset={at}&additional_types=track,episode&fields=total,items(item{song},track{song})")
            }
            Self::Album(id) => format!("/albums/{id}/tracks?limit=50&offset={at}"),
            Self::Liked(_) => format!("/me/tracks?limit=50&offset={at}"),
        }
    }
}

/// How it plays now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct How {
    /// `None` when nothing plays, or not from one of these.
    pub from: Option<From>,
    pub shuffled: bool,
    /// The list starts again at its end.
    pub repeats: bool,
}

pub fn how(text: &str) -> How {
    let v: Value = serde_json::from_str(text).unwrap_or_default();
    How {
        from: v["context"]["uri"].as_str().and_then(From::read),
        shuffled: v["shuffle_state"] == true,
        repeats: v["repeat_state"] == "context",
    }
}

/// The song on now, as [`how`]'s answer tells it.
pub fn on(text: &str) -> Option<Track> {
    let v: Value = serde_json::from_str(text).ok()?;
    song(&v["item"])
}

/// What a list says of itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct About {
    pub name: Option<String>,
    /// Its version, which a playlist tells.
    pub version: Option<String>,
    /// An album's: its songs come with none.
    pub cover: Option<String>,
}

pub fn about(text: &str) -> About {
    let v: Value = serde_json::from_str(text).unwrap_or_default();
    let word = |key: &str| Some(super::cut(v[key].as_str()?)).filter(|word| !word.is_empty());
    About {
        name: word("name"),
        version: word("snapshot_id"),
        cover: picture(&v),
    }
}

/// The smallest of its pictures: the widest comes first.
fn picture(of: &Value) -> Option<String> {
    super::small(of["images"].as_array()?.last()?["url"].as_str()?)
}

/// A song, or a podcast's episode.
fn song(one: &Value) -> Option<Track> {
    let words = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    let by = one["artists"].as_array().map(|all| {
        let all = all.iter().map(|by| words(&by["name"]));
        all.collect::<Vec<_>>().join(", ")
    });
    let uri = words(&one["uri"]);
    let mut track = Track::new(
        // A file of yours shows, and cannot be asked for.
        if is_playable(&uri) { &uri } else { "" },
        &words(&one["name"]),
        &by.unwrap_or_else(|| words(&one["show"]["name"])),
        &words(&one["album"]["name"]),
        one["duration_ms"].as_u64().unwrap_or(0),
    )?;
    track.cover = picture(&one["album"]).or_else(|| picture(one));
    Some(track)
}

/// What plays and what comes next, as far as the site tells: twenty songs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Next {
    pub now: Option<Track>,
    pub songs: Vec<Track>,
}

pub fn next(text: &str) -> Next {
    let v: Value = serde_json::from_str(text).unwrap_or_default();
    let all = v["queue"].as_array().into_iter().flatten();
    let now = song(&v["currently_playing"]);
    let songs = super::roll::once(all.filter_map(song).collect(), now.as_ref());
    Next { now, songs }
}

/// The refusal is of what may be read, not of your account: a key may come
/// with no word of what it opens.
pub fn lacks(said: Option<&str>) -> bool {
    said.is_some_and(|said| said.to_lowercase().contains("scope"))
}

/// Some songs of a list, and how many it has.
#[derive(Debug, PartialEq, Eq)]
pub struct Page {
    pub songs: Vec<Track>,
    /// How many came, those with nothing to show too.
    pub came: usize,
    pub total: usize,
}

pub fn page(text: &str) -> Option<Page> {
    let v: Value = serde_json::from_str(text).ok()?;
    let items = v["items"].as_array()?;
    let inside = |one: &Value| {
        // In a playlist or among the ones you liked, inside; in an album, as it is.
        let mut all = ["item", "track"].into_iter().map(|key| &one[key]);
        song(all.find(|inside| inside.is_object()).unwrap_or(one))
    };
    Some(Page {
        songs: items.iter().filter_map(inside).collect(),
        came: items.len(),
        total: v["total"].as_u64().unwrap_or(0) as usize,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Playlist,
    Album,
    Liked,
}

/// The list playing now, as far as it was read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct List {
    pub uri: String,
    pub kind: Kind,
    pub name: Option<String>,
    /// The one of these that was read, for the lists that tell it.
    #[serde(skip)]
    pub version: Option<String>,
    pub total: usize,
    /// Read so far, those with nothing to show too.
    pub read: usize,
    /// Told apart from them, in what is shown.
    #[serde(skip)]
    pub songs: Vec<Track>,
    #[serde(skip)]
    pub cover: Option<String>,
}

impl List {
    pub fn new(from: &From, about: About) -> Self {
        Self {
            uri: from.uri(),
            kind: from.kind(),
            name: about.name,
            version: about.version,
            cover: about.cover,
            total: 0,
            read: 0,
            songs: Vec::new(),
        }
    }

    /// The same list, of the same version: what was read of it still holds.
    /// An album has no other.
    pub fn is_still(&self, now: &Self) -> bool {
        let same = self.version.is_some() && self.version == now.version;
        self.uri == now.uri && (same || self.kind == Kind::Album)
    }

    /// For one that tells no version: its first songs and how many it has are
    /// still these. What you like goes in at the start.
    pub fn begins(&self, page: &Page) -> bool {
        self.total == page.total && self.songs.starts_with(&page.songs)
    }

    /// `true` while there is more to read.
    pub fn add(&mut self, page: Page) -> bool {
        self.total = page.total;
        self.read += page.came;
        self.songs.extend(page.songs.into_iter().map(|song| Track {
            cover: song.cover.or_else(|| self.cover.clone()),
            ..song
        }));
        page.came > 0 && self.read < self.total
    }
}

/// Why the list is not there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Problem {
    /// What plays is of no list, or of one that is not a playlist, an album or your likes.
    Single,
    /// The site does not tell: a playlist of Spotify's own.
    Own,
    /// The site does not let: no Premium, or an account your app does not know.
    Refused,
    /// Asked too much: later.
    Busy,
    Offline,
    /// The Mac did not hand over what Ferlo kept: its Keychain is locked.
    Locked,
    /// What Ferlo kept is no longer good: sign in again.
    Over,
}

/// Why, in the site's own words: to show, never to decide by.
pub fn said(text: &str) -> Option<String> {
    let text = text.trim();
    let json = serde_json::from_str::<Value>(text);
    let said = match &json {
        Ok(v) => v["error"]["message"].as_str()?,
        // A page of some server's on the way.
        Err(_) if text.starts_with('<') => return None,
        Err(_) => text,
    };
    // No word is this long: a key sent back would be.
    if said.split_whitespace().any(|word| word.len() > 80) {
        return None;
    }
    Some(super::cut(said)).filter(|said| !said.is_empty())
}

/// What a status that brought nothing means.
pub fn problem(status: u16) -> Problem {
    match status {
        403 => Problem::Refused,
        404 => Problem::Own,
        429 => Problem::Busy,
        _ => Problem::Offline,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "0123456789abcdefABCDEF";
    const APP: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn only_a_client_id_passes() {
        assert!(is_client_id(APP));
        for bad in ["", "0123", &format!("{APP}0"), &APP.replace('0', "g")] {
            assert!(!is_client_id(bad), "{bad}");
        }
    }

    #[test]
    fn the_page_asks_only_to_read_and_comes_back_to_this_computer() {
        let url = enter_url(ACCOUNTS, APP, 8888, "st", "ch");
        assert!(url.starts_with("https://accounts.spotify.com/authorize?response_type=code&"));
        assert!(url.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A8888%2Fcallback"));
        assert!(url.contains("code_challenge_method=S256&code_challenge=ch"));
        assert!(url.contains("playlist-read-private%20"));
        assert!(url.contains("user-read-playback-state%20"));
        assert!(!url.contains("modify"));
    }

    #[test]
    fn only_the_answer_to_what_was_asked_is_taken() {
        let asked = |path: &str| came_back(&format!("GET {path} HTTP/1.1\r\nHost: x"), "st");
        assert_eq!(
            asked("/callback?code=AQ-b_1&state=st"),
            Some(Ok("AQ-b_1".into()))
        );
        assert_eq!(
            asked("/callback?error=access_denied&state=st"),
            Some(Err(()))
        );
        for other in [
            "/callback?code=AQ&state=another",
            "/callback?code=AQ",
            "/callback?state=st",
            "/callback?code=a%22b&state=st",
            "/favicon.ico",
            "/",
        ] {
            assert_eq!(asked(other), None, "{other}");
        }
        assert_eq!(
            came_back("POST /callback?code=AQ&state=st HTTP/1.1", "st"),
            None
        );
        assert_eq!(came_back("", "st"), None);
    }

    #[test]
    fn the_keys_are_taken_only_in_letters_safe_in_a_command() {
        let good = r#"{"access_token":"BQ-a_1","expires_in":3600,"refresh_token":"AQ.b"}"#;
        let keys = keys(good).unwrap();
        assert_eq!((keys.access.as_str(), keys.secs), ("BQ-a_1", 3600));
        assert_eq!(keys.kept.as_deref(), Some("AQ.b"));
        // The one kept goes on when no other comes.
        assert!(super::keys(r#"{"access_token":"BQ"}"#)
            .unwrap()
            .kept
            .is_none());
        for bad in [
            r#"{"access_token":"a\"b"}"#,
            r#"{"access_token":"a\nb"}"#,
            "{}",
            "",
        ] {
            assert!(super::keys(bad).is_none(), "{bad}");
        }
        assert!(is_over(
            r#"{"error":"invalid_grant","error_description":"x"}"#
        ));
        assert!(is_over(r#"{"error":"invalid_client"}"#));
        assert!(!is_over(r#"{"error":"server_error"}"#));
    }

    #[test]
    fn who_signed_in_before_more_was_asked_for_is_known_by_the_keys() {
        let given = |scope: &str| {
            let text = format!(r#"{{"access_token":"BQ","scope":"{scope}"}}"#);
            super::keys(&text).unwrap().all
        };
        assert!(given(MAY));
        assert!(given(&format!("{MAY} another")));
        assert!(!given(&MAY.replace("user-read-playback-state ", "")));
        assert!(super::keys(r#"{"access_token":"BQ"}"#).unwrap().all);
    }

    #[test]
    fn a_refusal_of_what_may_be_read_is_not_of_the_account() {
        assert!(lacks(Some("Insufficient client scope")));
        assert!(!lacks(Some(
            "User not registered in the Developer Dashboard"
        )));
        assert!(!lacks(None));
    }

    #[test]
    fn what_comes_next_has_its_covers_in_the_smallest_size() {
        let wide = "https://i.scdn.co/image/ab67616d0000b2730011223344556677";
        let least = "https://i.scdn.co/image/ab67616d000048510011223344556677";
        let song = |name: &str, images: &str| {
            format!(
                r#"{{"uri":"spotify:track:{ID}","name":"{name}","artists":[],"album":{{"images":[{images}]}}}}"#
            )
        };
        let one = song("One", &format!(r#"{{"url":"{wide}","width":640}}"#));
        let two = song("Two", r#"{"url":"https://elsewhere.example/image/00"}"#);
        let text = format!(r#"{{"currently_playing":{one},"queue":[{two},null]}}"#);
        let next = next(&text);
        assert_eq!(next.now.unwrap().cover.as_deref(), Some(least));
        assert_eq!(next.songs.len(), 1);
        assert_eq!(next.songs[0].cover, None, "only from Spotify's server");
        assert_eq!(super::next("no"), Next::default());
    }

    #[test]
    fn an_albums_songs_have_its_cover() {
        let of = about(
            r#"{"name":"Turno","images":[{"url":"https://i.scdn.co/image/ab67616d0000b27300"}]}"#,
        );
        let mut list = List::new(&From::Album(ID.into()), of);
        let text = r#"{"total":1,"items":[{"uri":"","name":"One","artists":[]}]}"#;
        list.add(page(text).unwrap());
        let cover = list.songs[0].cover.as_deref();
        assert_eq!(cover, Some("https://i.scdn.co/image/ab67616d0000485100"));
    }

    #[test]
    fn letters_are_the_ones_an_address_takes() {
        assert_eq!(letters(&[0xfb, 0xff, 0xfe]), "-__-");
        assert_eq!(letters(&[0]), "AA");
        assert!(is_key(&letters(&[0xff; 32])));
    }

    #[test]
    fn an_answer_has_its_status_and_how_long_to_wait() {
        assert_eq!(answer("{\n}\n200 "), Some(("{\n}", 200, 0)));
        assert_eq!(answer("\n429 17"), Some(("", 429, 17)));
        assert_eq!(answer(""), None);
        assert_eq!(problem(429), Problem::Busy);
        assert_eq!(problem(404), Problem::Own);
        assert_eq!(problem(500), Problem::Offline);
    }

    #[test]
    fn a_list_is_a_playlist_an_album_or_what_you_liked() {
        let of = |uri: &str| From::read(uri).map(|from| (from.kind(), from.uri()));
        let playlist = format!("spotify:playlist:{ID}");
        assert_eq!(of(&playlist), Some((Kind::Playlist, playlist.clone())));
        // As it was written years ago.
        let old = format!("spotify:user:someone:playlist:{ID}");
        assert_eq!(of(&old), Some((Kind::Playlist, playlist)));
        assert!(of(&format!("spotify:album:{ID}")).is_some());
        assert!(of("spotify:user:some.one-1:collection").is_some());
        for other in [
            &format!("spotify:artist:{ID}"),
            &format!("spotify:playlist:{ID}\""),
            "spotify:playlist:short",
            "spotify:user:a\" & b:collection",
            "spotify:user::collection",
            "",
        ] {
            assert_eq!(of(other), None, "{other}");
        }
    }

    #[test]
    fn what_plays_says_its_list_or_none() {
        let at = |context: &str| how(&format!(r#"{{"context":{context}}}"#)).from;
        let list = at(&format!(r#"{{"uri":"spotify:album:{ID}"}}"#));
        assert_eq!(list, Some(From::Album(ID.into())));
        assert_eq!(at("null"), None);
        assert_eq!(how(""), How::default());
        let how = how(r#"{"shuffle_state":true,"repeat_state":"context","context":null}"#);
        assert!(how.shuffled && how.repeats && how.from.is_none());
    }

    #[test]
    fn a_page_is_read_in_every_shape_the_site_has() {
        let song = format!(
            r#"{{"uri":"spotify:track:{ID}","name":"One","duration_ms":1000,"artists":[{{"name":"A"}},{{"name":"B"}}],"album":{{"name":"C"}}}}"#
        );
        let shapes = [
            format!(r#"{{"total":3,"items":[{{"item":{song}}}]}}"#),
            format!(r#"{{"total":3,"items":[{{"item":null,"track":{song}}}]}}"#),
            format!(r#"{{"total":3,"items":[{song}]}}"#),
        ];
        for text in shapes {
            let page = page(&text).unwrap();
            let one = &page.songs[0];
            assert_eq!(
                (one.name.as_str(), one.artist.as_str(), one.ms),
                ("One", "A, B", 1000)
            );
            assert_eq!((page.came, page.total), (1, 3));
        }
    }

    #[test]
    fn a_song_gone_counts_and_one_of_yours_cannot_be_asked_for() {
        let text = r#"{"total":2,"items":[{"item":null},{"item":{"uri":"spotify:local:a:b:c:1","name":"Mine","duration_ms":5,"artists":[]}}]}"#;
        let page = page(text).unwrap();
        assert_eq!(page.came, 2);
        assert_eq!(page.songs.len(), 1);
        assert_eq!(page.songs[0].id, "");
        let mut list = List::new(&From::Album(ID.into()), About::default());
        assert!(!list.add(page));
        assert_eq!((list.read, list.total, list.songs.len()), (2, 2, 1));
    }

    #[test]
    fn a_refusal_is_told_in_the_sites_words() {
        let told = "Check settings on https://developer.spotify.com/dashboard, the user may not be registered.";
        assert_eq!(said(told).as_deref(), Some(told));
        let json = r#"{"error":{"status":403,"message":"Insufficient client scope"}}"#;
        assert_eq!(said(json).as_deref(), Some("Insufficient client scope"));
        let key = format!("not allowed: Bearer {}", "k".repeat(180));
        for nothing in ["", "  ", "{}", "<html>403</html>", &key] {
            assert_eq!(said(nothing), None, "{nothing}");
        }
    }

    #[test]
    fn a_list_is_still_the_same_while_its_version_is() {
        let list = |text: &str| List::new(&From::Playlist(ID.into()), about(text));
        let old = list(r#"{"name":"Focus","snapshot_id":"AAA="}"#);
        assert_eq!(old.name.as_deref(), Some("Focus"));
        assert!(old.is_still(&list(r#"{"name":"Focus","snapshot_id":"AAA="}"#)));
        assert!(!old.is_still(&list(r#"{"name":"Focus","snapshot_id":"AAB="}"#)));
        let untold = list("{}");
        assert!(!untold.is_still(&untold));
        let album = List::new(&From::Album(ID.into()), About::default());
        assert!(album.is_still(&album));
    }

    #[test]
    fn a_list_read_again_changed_when_its_start_or_its_length_did() {
        let page = |names: &[&str], total| Page {
            songs: names
                .iter()
                .filter_map(|name| Track::new("", name, "", "", 1))
                .collect(),
            came: names.len(),
            total,
        };
        let mut list = List::new(&From::Playlist(ID.into()), About::default());
        list.add(page(&["a", "b", "c"], 3));
        assert!(list.begins(&page(&["a", "b"], 3)));
        assert!(!list.begins(&page(&["a", "b"], 4)));
        assert!(!list.begins(&page(&["b", "a"], 3)));
    }

    #[test]
    fn a_list_is_read_until_its_end_and_never_for_ever() {
        let page = |came, total| Page {
            songs: Vec::new(),
            came,
            total,
        };
        let mut list = List::new(&From::Playlist(ID.into()), About::default());
        assert!(list.add(page(100, 150)));
        assert!(!list.add(page(50, 150)));
        // It says there is more, and brings none.
        assert!(!list.add(page(0, 999)));
    }
}
