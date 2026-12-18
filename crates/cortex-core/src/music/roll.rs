//! The roll (#315): what played, the song on now and what comes next, in one
//! list. The site tells the next twenty songs, and a playlist the rest of it.

use serde::Serialize;

use super::site::{List, Next};
use super::Track;

/// How a song of the roll is asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum By {
    /// By its name in its list, which goes on from it.
    List,
    /// Going on to it, one song at a time: what comes after it stays.
    Skip,
    /// By its name alone, out of any list.
    Alone,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Song {
    #[serde(flatten)]
    pub track: Track,
    pub by: By,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Roll {
    pub songs: Vec<Song>,
    /// Where the one on now is.
    pub at: Option<usize>,
}

impl Roll {
    /// The songs between the one on and the `past`+1-th `to` after it, as
    /// shown when you clicked it: what a skip to it goes over (#316).
    pub fn passed(&self, to: &str, past: u8) -> Vec<Track> {
        let Some(at) = self.at else {
            return Vec::new();
        };
        let after = self.songs.iter().enumerate().skip(at + 1);
        let end = after
            .filter(|(_, song)| song.track.id == to)
            .nth(past.into());
        end.map_or_else(Vec::new, |(end, _)| {
            self.songs[at + 1..end]
                .iter()
                .map(|song| song.track.clone())
                .collect()
        })
    }

    /// One that played has the cover it had when it was to come.
    pub fn covers_from(&mut self, before: &Self) {
        for Song { track, .. } in &mut self.songs {
            if track.cover.is_none() {
                let was = before.songs.iter().find(|song| is(&song.track, track));
                track.cover = was.and_then(|song| song.track.cover.clone());
            }
        }
    }
}

fn is(one: &Track, other: &Track) -> bool {
    !one.id.is_empty() && one.id == other.id
}

/// The same song: another edition of it plays under another id.
fn is_like(one: &Track, other: &Track) -> bool {
    is(one, other) || (one.name == other.name && one.ms.abs_diff(other.ms) < 2000)
}

fn place(of: &Track, among: &[Track]) -> Option<usize> {
    let exact = among.iter().position(|one| is(one, of));
    exact.or_else(|| among.iter().position(|one| is_like(one, of)))
}

/// What comes next, without what the site tells again: with fewer than twenty
/// songs left, it starts over to fill them.
pub fn once(mut songs: Vec<Track>, now: Option<&Track>) -> Vec<Track> {
    let again = (1..songs.len()).find(|&by| {
        let (later, sooner) = (&songs[by..], &songs[..songs.len() - by]);
        later.iter().zip(sooner).all(|(a, b)| is_like(a, b))
    });
    if let Some(by) = again {
        songs.truncate(by);
        // The list went round: the one on now is its last.
        if songs.last().zip(now).is_some_and(|(a, b)| is_like(a, b)) {
            songs.pop();
        }
    }
    songs
}

/// `list`: what plays is of it. `played`: the newest first.
pub fn roll(
    list: Option<&List>,
    next: &Next,
    played: &[Track],
    shuffled: bool,
    repeats: bool,
) -> Roll {
    let all = list.map_or(&[][..], |list| &list.songs);
    let within = |one: &Track| all.iter().any(|song| is(song, one));
    let song = |by: By| {
        move |track: &Track| Song {
            track: track.clone(),
            by,
        }
    };
    let named = |one: &Track| song(if within(one) { By::List } else { By::Alone })(one);
    // Shuffled, its own order says nothing of what played or comes.
    let order = if shuffled { &[][..] } else { all };
    let mut coming = &next.songs[..];
    // At its end it starts again only when you chose so, whatever the site
    // tells: from there on, all of it is the list's beginning. The first song
    // alone may be one you queued.
    if !repeats && !order.is_empty() {
        let again = |from: &usize| coming[*from..].iter().zip(order).all(|(a, b)| is(a, b));
        if let Some(end) = (0..coming.len()).find(again) {
            coming = &coming[..end];
        }
    }
    let told = !next.songs.is_empty();
    let on = next.now.as_ref().and_then(|now| {
        // More than once in the list: the one that what comes next follows.
        let follows = |at: &usize| {
            is(&order[*at], now)
                && order.get(at + 1).map_or(told && coming.is_empty(), |one| {
                    coming.iter().any(|next| is(next, one))
                })
        };
        let exact = (0..order.len()).find(follows);
        exact.or_else(|| place(now, order))
    });
    // The rest of the list, past the last song the site told of it.
    let rest = &order[on.map_or(0, |on| on + 1)..];
    let last = coming.last().map(|last| place(last, rest));
    let rest = match last {
        Some(Some(last)) => &rest[last + 1..],
        // The list ends before what the site told does.
        Some(None) if coming.iter().any(|one| place(one, rest).is_some()) => &[],
        // Further on than what was read of a long list: what was read is behind.
        _ if on.is_none() && told => &[],
        // Not one of them is of the list: yours, put before it.
        Some(None) | None => rest,
    };

    let mut songs: Vec<Song> = match on {
        Some(on) => order[..on].iter().map(song(By::List)).collect(),
        // Nothing to go by: the list as it is.
        None if next.now.is_none() || (!told && !order.is_empty()) => Vec::new(),
        None => {
            let before = played.iter().rev();
            let now = next.now.as_ref();
            let before = before.filter(|one| now.is_none_or(|now| !is_like(one, now)));
            before.map(named).collect()
        }
    };
    let mut at = None;
    if let Some(now) = &next.now {
        if on.is_some() || told || order.is_empty() {
            at = Some(songs.len());
            songs.push(named(now));
        }
    }
    let skip = song(By::Skip);
    songs.extend(coming.iter().map(|one| {
        if !shuffled && within(one) {
            named(one)
        } else {
            skip(one)
        }
    }));
    songs.extend(rest.iter().map(song(By::List)));
    Roll { songs, at }
}

#[cfg(test)]
mod tests {
    use super::super::site::{About, From, Page};
    use super::*;

    fn song(n: usize) -> Track {
        let id = format!("spotify:track:{n:022}");
        Track::new(&id, &format!("Faixa {n}"), "", "", 60_000 + n as u64).unwrap()
    }

    fn songs(of: impl IntoIterator<Item = usize>) -> Vec<Track> {
        of.into_iter().map(song).collect()
    }

    fn list(of: impl IntoIterator<Item = usize>) -> List {
        let mut list = List::new(
            &From::Playlist("0123456789abcdefABCDEF".into()),
            About::default(),
        );
        let songs = songs(of);
        list.add(Page {
            came: songs.len(),
            total: songs.len(),
            songs,
        });
        list
    }

    fn next(now: usize, of: impl IntoIterator<Item = usize>) -> Next {
        Next {
            now: Some(song(now)),
            songs: songs(of),
        }
    }

    /// The songs by their numbers, and where the one on is.
    fn seen(roll: &Roll) -> (Vec<usize>, Option<usize>) {
        let number = |one: &Song| one.track.name[6..].parse().unwrap();
        (roll.songs.iter().map(number).collect(), roll.at)
    }

    fn by(roll: &Roll, at: usize) -> By {
        roll.songs[at].by
    }

    #[test]
    fn a_lone_song_has_what_played_before_it_and_what_spotify_chose_after() {
        let roll = roll(None, &next(5, [6, 7, 8]), &songs([4, 3]), false, false);
        assert_eq!(seen(&roll), (vec![3, 4, 5, 6, 7, 8], Some(2)));
        assert_eq!((by(&roll, 0), by(&roll, 3)), (By::Alone, By::Skip));
    }

    #[test]
    fn a_playlist_goes_on_past_the_twenty_the_site_tells() {
        let list = list(1..=60);
        let roll = roll(Some(&list), &next(10, 11..=30), &songs([2]), false, false);
        assert_eq!(seen(&roll), ((1..=60).collect(), Some(9)));
        assert!(roll.songs.iter().all(|one| one.by == By::List));
    }

    #[test]
    fn a_song_you_put_in_the_queue_comes_before_the_rest_of_the_list() {
        let list = list(1..=40);
        let what = next(3, [90, 91].into_iter().chain(4..=21));
        let roll = roll(Some(&list), &what, &[], false, false);
        let (order, at) = seen(&roll);
        assert_eq!((&order[..7], at), (&[1, 2, 3, 90, 91, 4, 5][..], Some(2)));
        assert_eq!((order.len(), order.last()), (42, Some(&40)));
        assert_eq!((by(&roll, 3), by(&roll, 5)), (By::Skip, By::List));
        // As many of yours as the site tells: the list still comes after them.
        let full = next(3, 100..120);
        let roll = super::roll(Some(&list), &full, &[], false, false);
        assert_eq!(seen(&roll).0[22..25], [119, 4, 5]);
    }

    #[test]
    fn a_song_of_yours_playing_is_between_what_played_and_the_list() {
        let list = list(1..=30);
        let what = next(90, 4..=23);
        let roll = roll(Some(&list), &what, &songs([3, 2]), false, false);
        let (order, at) = seen(&roll);
        assert_eq!((&order[..5], at), (&[2, 3, 90, 4, 5][..], Some(2)));
        assert_eq!(order.last(), Some(&30));
        assert_eq!(by(&roll, 0), By::List);
    }

    #[test]
    fn shuffled_only_what_the_site_tells_comes_next() {
        let list = list(1..=60);
        let what = next(10, [44, 2, 31]);
        let roll = roll(Some(&list), &what, &songs([10, 7]), true, false);
        assert_eq!(seen(&roll), (vec![7, 10, 44, 2, 31], Some(1)));
        assert_eq!((by(&roll, 0), by(&roll, 2)), (By::List, By::Skip));
    }

    #[test]
    fn the_end_of_a_list_is_its_end_unless_it_repeats() {
        let list = list(1..=6);
        // The site tells it going round, as it does with fewer than twenty.
        let round = || Next {
            now: Some(song(4)),
            songs: once(songs((0..20).map(|n| (n + 4) % 6 + 1)), Some(&song(4))),
        };
        assert_eq!(round().songs, songs([5, 6, 1, 2, 3]));
        let ends = roll(Some(&list), &round(), &[], false, false);
        assert_eq!(seen(&ends), ((1..=6).collect(), Some(3)));
        let goes_on = roll(Some(&list), &round(), &[], false, true);
        assert_eq!(seen(&goes_on).0, [1, 2, 3, 4, 5, 6, 1, 2, 3]);
        // What Spotify plays by itself after it is not of the list.
        let after = roll(Some(&list), &next(5, [6, 70, 71]), &[], false, false);
        assert_eq!(seen(&after).0, [1, 2, 3, 4, 5, 6, 70, 71]);
        assert_eq!(by(&after, 6), By::Skip);
    }

    #[test]
    fn the_lists_first_song_queued_by_you_hides_nothing() {
        let list = list(1..=60);
        let what = next(10, [1, 90].into_iter().chain(11..=28));
        let roll = roll(Some(&list), &what, &[], false, false);
        let (order, at) = seen(&roll);
        assert_eq!((&order[9..14], at), (&[10, 1, 90, 11, 12][..], Some(9)));
        assert_eq!(order.last(), Some(&60));
    }

    #[test]
    fn past_what_was_read_of_a_long_list_its_start_does_not_come_next() {
        let list = list(1..=50);
        let far = roll(Some(&list), &next(80, 81..=100), &songs([79]), false, false);
        assert_eq!(seen(&far), ((79..=100).collect(), Some(1)));
        // Its last song, with the list told from the start again.
        let last = roll(Some(&list), &next(120, 1..=20), &[], false, false);
        assert_eq!(seen(&last), (vec![120], Some(0)));
    }

    #[test]
    fn a_song_twice_in_the_list_is_the_one_what_comes_next_follows() {
        let twice = list((1..=39).chain([3]).chain(41..=70));
        let at = |next: &Next| roll(Some(&twice), next, &[], false, false).at;
        assert_eq!(at(&next(3, 41..=60)), Some(39));
        assert_eq!(at(&next(3, 4..=23)), Some(2));
        let ends = list([1, 2, 3, 4, 2]);
        let last = roll(Some(&ends), &next(2, [1, 2, 3, 4]), &[], false, false);
        assert_eq!(seen(&last), (vec![1, 2, 3, 4, 2], Some(4)));
    }

    #[test]
    fn what_the_site_tells_twice_comes_once() {
        let twelve = (0..20).map(|n| n % 12);
        assert_eq!(once(songs(twelve), Some(&song(50))), songs(0..12));
        assert_eq!(once(songs([7; 20]), Some(&song(7))), songs([]));
        assert_eq!(once(songs(1..=20), None), songs(1..=20));
        // The same song twice, put there by you.
        assert_eq!(once(songs([1, 2, 1, 3]), None), songs([1, 2, 1, 3]));
    }

    #[test]
    fn a_song_that_played_keeps_the_cover_it_had_before() {
        let mut what = next(5, [6]);
        what.songs[0].cover = Some("six".into());
        let before = roll(None, &what, &[], false, false);
        let mut after = roll(None, &next(7, []), &songs([6]), false, false);
        after.covers_from(&before);
        assert_eq!(after.songs[0].track.cover.as_deref(), Some("six"));
        assert_eq!(after.songs[1].track.cover, None);
    }

    #[test]
    fn without_what_comes_next_the_list_still_shows() {
        let list = list(1..=5);
        let alone = roll(Some(&list), &Next::default(), &[], false, false);
        assert_eq!(seen(&alone), ((1..=5).collect(), None));
        let on = roll(Some(&list), &next(2, []), &[], false, false);
        assert_eq!(seen(&on), ((1..=5).collect(), Some(1)));
        // Past what was read of a long one: the list, with none on.
        let far = roll(Some(&list), &next(900, []), &songs([4]), false, false);
        assert_eq!(seen(&far), ((1..=5).collect(), None));
        let nothing = roll(None, &Next::default(), &songs([4]), false, false);
        assert_eq!(nothing, Roll::default());
    }

    #[test]
    fn another_edition_of_the_song_on_is_found_by_its_name() {
        let list = list(1..=5);
        let mut other = song(3);
        other.id = "spotify:track:zzzzzzzzzzzzzzzzzzzzzz".into();
        let what = Next {
            now: Some(other),
            songs: songs([4, 5]),
        };
        assert_eq!(
            roll(Some(&list), &what, &[], false, false).at,
            Some(2),
            "it is the third"
        );
    }

    #[test]
    fn a_skip_goes_over_the_songs_between_the_one_on_and_the_one_clicked() {
        let roll = roll(None, &next(5, [6, 7, 6, 8]), &songs([4, 3]), false, false);
        let names = |of: Vec<Track>| -> Vec<String> { of.into_iter().map(|t| t.name).collect() };
        assert_eq!(
            names(roll.passed(&song(8).id, 0)),
            ["Faixa 6", "Faixa 7", "Faixa 6"]
        );
        assert!(
            roll.passed(&song(6).id, 0).is_empty(),
            "the next one: nothing between"
        );
        assert_eq!(
            names(roll.passed(&song(6).id, 1)),
            ["Faixa 6", "Faixa 7"],
            "its second time"
        );
        // Not after the one on: nothing is marked.
        assert!(roll.passed(&song(4).id, 0).is_empty());
        assert!(roll.passed(&song(8).id, 1).is_empty());
        let unknown = Roll { at: None, ..roll };
        assert!(unknown.passed(&song(8).id, 0).is_empty());
    }
}
