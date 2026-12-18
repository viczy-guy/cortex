use super::*;

const MIN: u64 = 60_000;

fn song(n: u8, ms: u64) -> Track {
    let id = format!("spotify:track:{n:022}");
    Track::new(
        &id,
        &format!("Faixa {n}"),
        "Os Plantonistas",
        "Madrugada",
        ms,
    )
    .unwrap()
}

fn on(n: u8, position: u64, at: u64) -> Playing {
    Playing {
        playing: true,
        track: Some(song(n, 3 * MIN)),
        position,
        at,
    }
}

fn paused(n: u8, position: u64, at: u64) -> Playing {
    Playing {
        playing: false,
        ..on(n, position, at)
    }
}

#[test]
fn what_spotify_tells_by_itself_is_read() {
    let told = Playing::told("Playing", Some(song(1, 3 * MIN)), 72.5, 1_000);
    assert_eq!((told.playing, told.position), (true, 72_500));
    assert_eq!(told.position_at(2_000), 73_500);
    assert_eq!(
        told.position_at(1_000 + 10 * MIN),
        3 * MIN,
        "no further than its end"
    );
    let still = Playing::told("Paused", Some(song(1, 3 * MIN)), 72.5, 1_000);
    assert_eq!(still.position_at(9_000), 72_500);
    assert_eq!(
        Playing::told("Stopped", Some(song(1, 1)), 0.0, 1).track,
        None
    );
    assert!(!Playing::told("Playing", None, f64::NAN, 1).playing);
}

#[test]
fn an_ad_and_a_song_with_no_name_are_none() {
    assert_eq!(Track::new("spotify:ad:1", "Anúncio", "", "", 1), None);
    assert_eq!(Track::new("spotify:track:1", " \n ", "", "", 1), None);
    let long = Track::new("x", &"a".repeat(900), "b\nc", "", 1).unwrap();
    assert_eq!((long.name.len(), long.artist.as_str()), (MAX_TEXT, "bc"));
}

#[test]
fn a_script_never_opens_spotify_nor_carries_what_is_not_its_own() {
    let all = [
        Ask::Play,
        Ask::Seek { ms: 72_900 },
        Ask::Volume { level: 200 },
        Ask::Repeat { mode: Repeat::List },
        Ask::Shuffle { on: false },
        Ask::Again,
    ];
    for ask in &all {
        let script = script(Some(ask), 10).unwrap();
        assert!(script
            .starts_with("if application id \"com.spotify.client\" is not running then return"));
    }
    let of = |ask: &Ask| script(Some(ask), 10).unwrap_or_default();
    assert!(of(&all[1]).contains("\nset player position to 72\n"));
    assert!(of(&all[2]).contains("\nset sound volume to 100\n"));
    assert!(of(&all[3]).contains("\nset repeating to true\n"));
    assert!(of(&Ask::Track {
        id: song(1, 1).id,
        list: None
    })
    .contains("play track \"spotify:track:0000000000000000000001\""));
    for bad in [
        "spotify:track:x\" & (do shell script \"ls\")",
        "spotify:playlist:0000000000000000000001",
        "",
        "spotify:local:a:b:c:1",
    ] {
        let track = Ask::Track {
            id: bad.into(),
            list: None,
        };
        assert_eq!(script(Some(&track), 10), None, "{bad}");
    }
    let of_list = |list: &str| Ask::Track {
        id: song(1, 1).id,
        list: Some(list.into()),
    };
    assert!(of(&of_list("spotify:playlist:0123456789abcdefABCDEF")).contains(
        "\nplay track \"spotify:track:0000000000000000000001\" in context \"spotify:playlist:0123456789abcdefABCDEF\"\n"
    ));
    let bad = of_list("spotify:playlist:0123\" & (do shell script \"ls\") & \"");
    assert_eq!(script(Some(&bad), 10), None);
}

#[test]
fn what_you_ask_comes_from_the_page_as_told() {
    let ask = |text: &str| serde_json::from_str::<Ask>(text).ok();
    assert_eq!(ask(r#"{"do":"next"}"#), Some(Ask::Next));
    assert_eq!(
        ask(r#"{"do":"repeat","mode":"one"}"#),
        Some(Ask::Repeat { mode: Repeat::One })
    );
    assert_eq!(
        ask(r#"{"do":"volume","level":40}"#),
        Some(Ask::Volume { level: 40 })
    );
    for bad in [
        r#"{"do":"again"}"#,
        r#"{"do":"volume","level":-1}"#,
        r#"{"do":"quit"}"#,
    ] {
        assert_eq!(ask(bad), None, "{bad}");
    }
}

#[test]
fn an_answer_is_read_and_its_cover_only_from_spotify() {
    let parts = |cover: &str| {
        let all = [
            "playing",
            "40",
            "true",
            "false",
            "72500",
            "180000",
            "spotify:track:0000000000000000000001",
            "Deploy de Sexta",
            "Rollback",
            "Produção",
            cover,
        ];
        format!("{}\n", all.join("\u{1f}"))
    };
    let answer = answer(
        &parts("https://i.scdn.co/image/ab67616d0000b2730123abcd"),
        5,
    )
    .unwrap();
    assert_eq!(
        (answer.volume, answer.repeating, answer.shuffling),
        (40, true, false)
    );
    assert_eq!(answer.playing.position, 72_500);
    assert_eq!(answer.playing.track.unwrap().name, "Deploy de Sexta");
    assert_eq!(
        answer.cover.as_deref(),
        Some("https://i.scdn.co/image/ab67616d00001e020123abcd")
    );
    let other = "https://image-cdn-ak.spotifycdn.com/image/ab01";
    assert_eq!(
        super::answer(&parts(other), 5).unwrap().cover.as_deref(),
        Some("https://i.scdn.co/image/ab01")
    );
    for bad in [
        "https://spotifycdn.com.example.com/image/ab",
        "http://i.scdn.co/image/ab",
        "https://i.scdn.co/image/../x",
        "https://example.com/a",
        "",
    ] {
        assert_eq!(super::answer(&parts(bad), 5).unwrap().cover, None, "{bad}");
    }
    let bare = super::answer("stopped\u{1f}40\u{1f}false\u{1f}false", 5).unwrap();
    assert_eq!(bare.playing.track, None);
}

#[test]
fn what_is_not_an_answer_says_why() {
    let said = |text: &str| read(text, 5);
    assert_eq!(
        (said("\n"), said("error-600\n")),
        (Said::Closed, Said::Closed)
    );
    assert_eq!(said("error-1743\n"), Said::Refused);
    for text in ["error-1712\n", "missing value\n", "playing"] {
        assert_eq!(said(text), Said::Nothing, "{text}");
    }
    assert!(matches!(
        said("paused\u{1f}40\u{1f}false\u{1f}false\n"),
        Said::Answer(_)
    ));
}

#[test]
fn what_played_is_listed_once_newest_first_without_the_one_on() {
    let mut player = Player::default();
    for (n, at) in [(2, 0), (1, 5), (1, 10), (2, 20), (3, 30)] {
        player.hear(on(n, 0, at), at);
    }
    let names = |player: &Player| -> Vec<String> {
        player.played().iter().map(|t| t.name.clone()).collect()
    };
    assert_eq!(names(&player), ["Faixa 2", "Faixa 1"]);
    player.hear(Playing::default(), 40);
    assert_eq!(names(&player), ["Faixa 3", "Faixa 2", "Faixa 1"]);
    for n in 4..90 {
        player.hear(on(n, 0, 50), 50);
    }
    assert_eq!(player.played().len(), MAX_PLAYED);
    player.hear(Playing::default(), 60);
    assert_eq!(player.played().len(), MAX_PLAYED);
    // A file of yours plays, but nobody can ask Spotify for it again.
    let mut player = Player::default();
    let file = Track::new("spotify:local:a:b:c:1", "Ensaio", "", "", MIN);
    player.hear(Playing::told("Playing", file, 0.0, 0), 0);
    player.hear(on(1, 0, 10), 10);
    assert!(player.played().is_empty());
}

#[test]
fn only_this_song_goes_back_to_its_start_before_it_ends() {
    let mut player = Player::default();
    player.hear(on(1, 0, 0), 0);
    assert_eq!(player.wait(0, false), None, "nothing to repeat");
    player.asked(&Ask::Repeat { mode: Repeat::One }, 1_000);
    assert_eq!(player.wait(1_000, false), Some(3 * MIN - 900 - 1_000));
    assert_eq!(player.due(1_000, false), None);
    assert_eq!(player.due(3 * MIN - 900, false), Some(Due::Again));
    // Taken back: the whole song again.
    assert!(!player.hear(on(1, 0, 3 * MIN), 3 * MIN));
    assert_eq!(player.wait(3 * MIN, false), Some(3 * MIN - 900));
    // Paused, nothing ends; and what could not be done is not tried over and over.
    player.hear(paused(1, 10_000, 4 * MIN), 4 * MIN);
    assert_eq!(player.wait(4 * MIN, false), None);
    player.hear(on(1, 0, 5 * MIN), 5 * MIN);
    player.settled(Due::Again, false);
    assert_eq!(
        (player.wait(5 * MIN, false), player.repeats_one()),
        (None, false)
    );
}

#[test]
fn a_song_that_blended_into_the_next_comes_back_but_not_one_you_skipped() {
    let repeat = Ask::Repeat { mode: Repeat::One };
    let mut player = Player::default();
    player.asked(&repeat, 0);
    player.hear(on(1, 0, 0), 0);
    assert!(
        player.hear(on(2, 0, 3 * MIN - 5_000), 3 * MIN - 5_000),
        "five seconds of blend"
    );
    // Asked back by Ferlo: the next one, however short, did not end too.
    let short = Playing {
        track: Some(song(2, 9_000)),
        ..on(2, 0, 3 * MIN - 4_000)
    };
    player.hear(short, 3 * MIN - 4_000);
    player.asked(&Ask::Previous, 3 * MIN - 3_900);
    assert!(!player.hear(on(1, 0, 3 * MIN - 3_700), 3 * MIN - 3_700));

    let mut player = Player::default();
    player.asked(&repeat, 0);
    player.hear(on(1, 0, 0), 0);
    assert!(!player.hear(on(2, 0, MIN), MIN), "skipped in Spotify");
    player.asked(&Ask::Next, 4 * MIN - 2_000);
    assert!(
        !player.hear(on(3, 0, 4 * MIN - 1_000), 4 * MIN - 1_000),
        "skipped here, near its end"
    );
    // The one on now is the one to repeat.
    assert_eq!(player.wait(4 * MIN - 1_000, false), Some(3 * MIN - 900));

    let mut player = Player::default();
    player.hear(on(1, 0, 0), 0);
    assert!(
        !player.hear(on(2, 0, 3 * MIN), 3 * MIN),
        "nothing to repeat"
    );
}

#[test]
fn spotify_closes_after_ten_minutes_paused_only_when_you_chose_so() {
    let mut player = Player::default();
    player.hear(on(1, 0, 0), 0);
    assert_eq!(player.wait(0, true), None);
    player.hear(paused(1, MIN, MIN), MIN);
    // Told twice, the minutes go on from the first.
    player.hear(paused(1, MIN, 3 * MIN), 3 * MIN);
    assert_eq!(player.wait(3 * MIN, false), None);
    assert_eq!(player.wait(3 * MIN, true), Some(8 * MIN));
    assert_eq!(player.due(11 * MIN, true), Some(Due::Close));
    player.settled(Due::Close, true);
    assert_eq!(player.wait(11 * MIN, true), None);
    // Playing again, or closed: nothing to close.
    player.hear(paused(1, MIN, 20 * MIN), 20 * MIN);
    player.hear(Playing::default(), 21 * MIN);
    assert_eq!(player.wait(40 * MIN, true), None);
}

#[test]
fn going_on_to_a_song_stops_at_it_and_never_asks_for_more_than_the_site_told() {
    let skip = |to: &str, by| script(Some(&skip(to, by, 1)), 10);
    let to = song(7, 1).id;
    let line = skip(&to, 3).unwrap();
    assert!(line.contains("repeat 3 times\n"));
    assert!(line.contains("set copies to 1\n"));
    assert!(line.contains(&format!("(id of current track is \"{to}\")")));
    assert!(skip(&to, 200).unwrap().contains("repeat 20 times\n"));
    assert!(skip(&to, 0).unwrap().contains("repeat 1 times\n"));
    assert_eq!(skip("\" & (do shell script \"x\") & \"", 1), None);
    // From the page, as it writes it.
    let told: Ask = serde_json::from_str(r#"{"do":"skip","to":"x","by":2}"#).unwrap();
    assert_eq!(told, super::tests::skip("x", 2, 0));
}

fn skip(to: &str, by: u8, past: u8) -> Ask {
    let to = to.to_owned();
    Ask::Skip { to, by, past }
}

#[test]
fn a_skip_is_counted_from_what_comes_next_by_now() {
    let next = |now: u8, of: &[u8]| site::Next {
        now: Some(song(now, 1)),
        songs: of.iter().map(|n| song(*n, 1)).collect(),
    };
    let to = song(4, 1).id;
    let count = |next: &site::Next, past| skip(&to, 3, past).counted(next);
    // One of yours went in before it.
    assert_eq!(count(&next(1, &[9, 2, 3, 4]), 0), Some(skip(&to, 4, 0)));
    // The second of two.
    let twice = next(1, &[4, 2, 3, 4]);
    assert_eq!(count(&twice, 1), Some(skip(&to, 4, 1)));
    assert_eq!(count(&twice, 0), Some(skip(&to, 1, 0)));
    // It came on by itself meanwhile; or the site does not say.
    assert_eq!(count(&next(4, &[5]), 0), None);
    assert_eq!(count(&next(1, &[]), 0), Some(skip(&to, 3, 0)));
}

#[test]
fn a_long_skip_is_not_undone_by_only_this_song() {
    let mut player = Player::default();
    player.asked(&Ask::Repeat { mode: Repeat::One }, 0);
    player.hear(on(1, 3 * MIN - 5_000, 0), 0);
    let far = skip("x", 20, 0);
    player.asked(&far, 1_000);
    player.done(&far, 9_000);
    assert!(!player.hear(on(2, 0, 9_000), 9_000));
}

#[test]
fn the_songs_skipped_on_the_way_are_not_shown_after_the_one_asked_for() {
    let mut player = Player::default();
    player.done(&skip("x", 3, 0), 10_000);
    player.hear(on(9, 0, 10_000), 10_000);
    assert!(player.is_past(&on(7, 0, 9_000)));
    assert!(!player.is_past(&on(9, 0, 9_800)));
    assert!(!player.is_past(&on(10, 0, 12_000)));
}

#[test]
fn a_song_keeps_the_cover_spotify_tells_only_when_asked() {
    let covered = |n: u8, cover: Option<&str>| Playing {
        track: Some(Track {
            cover: cover.map(Into::into),
            ..song(n, 3 * MIN)
        }),
        ..on(n, 0, 0)
    };
    let mut player = Player::default();
    player.hear(covered(1, None), 0);
    player.hear(covered(1, Some("one")), 1);
    player.hear(covered(1, None), 2);
    let now = player.now().track.clone().unwrap();
    assert_eq!(now.cover.as_deref(), Some("one"));
    player.hear(covered(2, None), 3);
    assert_eq!(player.now().track.clone().unwrap().cover, None);
    assert_eq!(player.played()[0].cover.as_deref(), Some("one"));
}

#[test]
fn the_songs_a_skip_went_over_stay_among_those_that_played_marked() {
    let names = |player: &Player| -> Vec<String> {
        player.played().iter().map(|t| t.name.clone()).collect()
    };
    let mut player = Player::default();
    player.hear(on(1, 0, 0), 0);
    // Spotify told of the song skipped to before it answered.
    player.hear(on(5, 0, 10), 10);
    player.skipped_over(
        &song(5, 1).id,
        vec![song(2, MIN), song(3, MIN), song(5, MIN), song(4, MIN)],
    );
    assert_eq!(names(&player), ["Faixa 4", "Faixa 3", "Faixa 2", "Faixa 1"]);
    assert_eq!(
        player.skipped(),
        [song(4, 1).id, song(3, 1).id, song(2, 1).id]
    );
    // Or after: the song on goes above them.
    let mut later = Player::default();
    later.hear(on(1, 0, 0), 0);
    later.skipped_over(&song(4, 1).id, vec![song(2, MIN), song(3, MIN)]);
    later.hear(on(4, 0, 10), 10);
    assert_eq!(names(&later), ["Faixa 3", "Faixa 2", "Faixa 1"]);
    // Heard for real, it is no longer skipped.
    player.hear(on(3, 0, 20), 20);
    assert_eq!(player.skipped(), [song(4, 1).id, song(2, 1).id]);
    // Out of the list, out of the marks.
    for n in 10..30 {
        player.hear(on(n, 0, 30), 30);
    }
    assert!(player.skipped().is_empty());
}
