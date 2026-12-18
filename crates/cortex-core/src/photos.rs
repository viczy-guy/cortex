//! The photos of the people GitHub names (#90). The island's page takes no
//! image from the web, which its CSP forbids: the app downloads each small
//! photo once, keeps it and hands the island a `data:` URL.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};

use crate::github::{is_valid_login, GithubSummary};

/// A photo's side in pixels: 20 pt at most on a 2x screen.
pub const PHOTO_PX: u32 = 40;
/// A bigger file is no small photo.
pub const MAX_PHOTO_BYTES: usize = 16 * 1024;
/// Downloads a check.
pub const MAX_PHOTO_FETCH: usize = 3;
/// The people whose photos are kept; the least recently tried go first.
pub const MAX_PHOTOS: usize = 100;
/// A failed download is tried again after half an hour.
const RETRY_MS: u64 = 30 * 60 * 1000;
/// A photo is downloaded again after a week: people change theirs.
const STALE_MS: u64 = 7 * 24 * 60 * 60 * 1000;

/// Where `login`'s photo is: GitHub's avatars server, by login. Not
/// `github.com/<login>.png`, which sends a sign-in page for the accounts an
/// enterprise manages.
pub fn photo_url(login: &str) -> Option<String> {
    is_valid_login(login)
        .then(|| format!("https://avatars.githubusercontent.com/{login}?s={PHOTO_PX}"))
}

/// A picture as a `data:` URL: a PNG, JPEG or GIF no bigger than `max`
/// bytes; anything else is none. GitHub sends `curl` a PNG or
/// a JPEG.
pub fn data_url(bytes: &[u8], max: usize) -> Option<String> {
    if bytes.len() > max {
        return None;
    }
    let mime = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        "image/png"
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "image/jpeg"
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        "image/gif"
    } else {
        return None;
    };
    Some(format!("data:{mime};base64,{}", base64(bytes)))
}

pub(crate) fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, byte)| n | (u32::from(*byte) << (16 - 8 * i)));
        for i in 0..4 {
            out.push(if i <= chunk.len() {
                char::from(LETTERS[((n >> (18 - 6 * i)) & 63) as usize])
            } else {
                '='
            });
        }
    }
    out
}

/// A photo to have: whose it is (a login in lower case, a robot's with
/// "[bot]" after it, as GitHub writes them), and where it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Face {
    pub key: String,
    pub url: String,
}

/// A robot's, where GitHub said its image is: never by its login, which
/// brings a drawing made up of squares (#308).
pub fn robot_face(login: &str, logo: Option<&str>) -> Option<Face> {
    let path = logo?
        .strip_prefix("https://avatars.githubusercontent.com/")?
        .split('?')
        .next()?;
    let safe = (1..=60).contains(&path.len())
        && path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'/' || b == b'-');
    (safe && is_valid_login(login)).then(|| Face {
        key: format!("{}[bot]", login.to_ascii_lowercase()),
        url: format!("https://avatars.githubusercontent.com/{path}?s={PHOTO_PX}"),
    })
}

pub fn person_face(login: &str) -> Option<Face> {
    Some(Face {
        key: login.to_ascii_lowercase(),
        url: photo_url(login)?,
    })
}

/// The people and the robots a summary names, whose photos the island shows.
pub fn faces(summary: &GithubSummary) -> Vec<Face> {
    let pulls = || {
        let asked = summary.review_requests.iter().chain(&summary.hidden);
        asked.chain(&summary.mine).chain(&summary.approved_merged)
    };
    let mut out: Vec<Face> = people(summary)
        .iter()
        .filter_map(|login| person_face(login))
        .collect();
    let robots = pulls()
        .flat_map(|pull| &pull.robots)
        .filter_map(|robot| robot_face(&robot.id, robot.logo.as_deref()));
    let authors = pulls().filter_map(|pull| {
        let login = pull.author.as_deref()?;
        if pull.author_bot {
            robot_face(login, pull.author_logo.as_deref())
        } else {
            person_face(login)
        }
    });
    for face in robots.chain(authors) {
        if !out.iter().any(|kept| kept.key == face.key) {
            out.push(face);
        }
    }
    out
}

/// The people it names, the most in sight first: whose words a notice shows
/// or who did it, who asks for a review (or opened the pull request), who
/// approved or asked for changes.
fn people(summary: &GithubSummary) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let named = summary
        .notices
        .iter()
        .filter_map(|n| n.by.clone())
        .chain(summary.review_requests.iter().filter_map(|p| {
            let author = p.author.clone().filter(|_| !p.author_bot);
            p.requested_by.clone().or(author)
        }))
        .chain(summary.mine.iter().flat_map(|p| {
            p.approved_by
                .iter()
                .cloned()
                .chain(p.changes.iter().map(|c| c.by.clone()))
        }))
        .chain(
            summary
                .approved_merged
                .iter()
                .filter_map(|p| p.merged_by.clone()),
        );
    for login in named {
        if is_valid_login(&login) && !out.iter().any(|o| o.eq_ignore_ascii_case(&login)) {
            out.push(login);
        }
    }
    out
}

/// Each person's photo, kept between launches.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Photos {
    kept: BTreeMap<String, Kept>,
}

/// One person's: when it was last tried, the photo (kept when a later try
/// fails) and whether that try failed.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Kept {
    at: u64,
    photo: Option<String>,
    failed: bool,
}

impl Photos {
    /// The people due a download, up to `limit`: never tried, a failure half
    /// an hour on, a photo a week on. Only the first [`MAX_PHOTOS`] people
    /// count: past them, each download would push out someone in sight.
    pub fn due(&self, faces: &[Face], now_ms: u64, limit: usize) -> Vec<Face> {
        let mut counted = BTreeSet::new();
        let mut due = Vec::new();
        for face in faces {
            if due.len() == limit || counted.len() == MAX_PHOTOS {
                break;
            }
            if !counted.insert(&face.key) {
                continue;
            }
            let ready = self.kept.get(&face.key).is_none_or(|kept| {
                let wait = if kept.photo.is_some() && !kept.failed {
                    STALE_MS
                } else {
                    RETRY_MS
                };
                now_ms.saturating_sub(kept.at) >= wait
            });
            if ready {
                due.push(face.clone());
            }
        }
        due
    }

    /// A download's result.
    pub fn record(&mut self, login: &str, photo: Option<String>, now_ms: u64) {
        let key = login.to_ascii_lowercase();
        let failed = photo.is_none();
        let photo = photo.or_else(|| self.kept.get(&key).and_then(|kept| kept.photo.clone()));
        self.kept.insert(
            key,
            Kept {
                at: now_ms,
                photo,
                failed,
            },
        );
        while self.kept.len() > MAX_PHOTOS {
            let Some(oldest) = self
                .kept
                .iter()
                .min_by_key(|(_, kept)| kept.at)
                .map(|(login, _)| login.clone())
            else {
                break;
            };
            self.kept.remove(&oldest);
        }
    }

    /// Each person's photo, by login in lower case, for the island.
    pub fn urls(&self) -> BTreeMap<String, String> {
        self.kept
            .iter()
            .filter_map(|(login, kept)| Some((login.clone(), kept.photo.clone()?)))
            .collect()
    }

    /// What is kept between launches.
    pub fn to_json(&self) -> String {
        let kept: Map<String, Value> = self
            .kept
            .iter()
            .map(|(login, kept)| {
                let entry = serde_json::json!([kept.at, kept.photo, kept.failed]);
                (login.clone(), entry)
            })
            .collect();
        Value::Object(kept).to_string()
    }

    /// What a launch kept, each entry checked: a person, a time and a photo
    /// that is one, or nothing.
    pub fn from_json(text: &str) -> Self {
        let mut photos = Self::default();
        let Ok(Value::Object(kept)) = serde_json::from_str::<Value>(text) else {
            return photos;
        };
        for (login, entry) in kept.iter().take(MAX_PHOTOS) {
            let Some(at) = entry[0].as_u64() else {
                continue;
            };
            let photo = entry[1].as_str().filter(|url| is_photo(url));
            if is_valid_login(login.strip_suffix("[bot]").unwrap_or(login)) {
                let kept = Kept {
                    at,
                    photo: photo.map(str::to_owned),
                    failed: entry[2].as_bool().unwrap_or(false),
                };
                photos.kept.insert(login.to_ascii_lowercase(), kept);
            }
        }
        photos
    }
}

/// A `data:` URL [`data_url`] could have made: an image type, and that
/// type's first bytes in base64.
fn is_photo(url: &str) -> bool {
    const KINDS: [(&str, &str); 3] = [
        ("image/png", "iVBORw0KGgo"),
        ("image/jpeg", "/9j/"),
        ("image/gif", "R0lGOD"),
    ];
    url.len() <= MAX_PHOTO_BYTES.div_ceil(3) * 4 + 30
        && KINDS.iter().any(|(mime, start)| {
            url.strip_prefix("data:")
                .and_then(|rest| rest.strip_prefix(mime))
                .and_then(|rest| rest.strip_prefix(";base64,"))
                .is_some_and(|data| {
                    data.starts_with(start)
                        && data.bytes().all(|b| {
                            b.is_ascii_alphanumeric() || b == b'+' || b == b'/' || b == b'='
                        })
                })
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::github::parse_summary;
    use serde_json::json;

    #[test]
    fn a_photo_is_a_small_image_made_into_a_data_url() {
        let encoded: Vec<String> = ["", "f", "fo", "foo", "foobar"]
            .iter()
            .map(|text| base64(text.as_bytes()))
            .collect();
        assert_eq!(encoded, ["", "Zg==", "Zm8=", "Zm9v", "Zm9vYmFy"]);
        let png = b"\x89PNG\r\n\x1a\n\0\0";
        assert_eq!(
            data_url(png, MAX_PHOTO_BYTES).as_deref(),
            Some("data:image/png;base64,iVBORw0KGgoAAA==")
        );
        assert!(data_url(&[0xFF, 0xD8, 0xFF, 0xE0], MAX_PHOTO_BYTES)
            .unwrap()
            .starts_with("data:image/jpeg;base64,"));
        assert!(data_url(b"GIF89a", MAX_PHOTO_BYTES)
            .unwrap()
            .starts_with("data:image/gif;base64,"));
        // Not an image, an image the file would not keep, or too big for a
        // small photo: none.
        assert_eq!(data_url(b"<svg onload=alert(1)>", MAX_PHOTO_BYTES), None);
        assert_eq!(data_url(b"RIFF\0\0\0\0WEBPVP8 ", MAX_PHOTO_BYTES), None);
        let mut big = png.to_vec();
        big.resize(MAX_PHOTO_BYTES + 1, 0);
        assert_eq!(data_url(&big, MAX_PHOTO_BYTES), None);
        // What is made is what the file may keep, and nothing else.
        assert!(is_photo(&data_url(png, MAX_PHOTO_BYTES).unwrap()));
        assert!(!is_photo("data:image/svg+xml;base64,PHN2Zz4="));
        assert!(!is_photo("data:image/png;base64,<b>"));
        // An image type over bytes of another kind, or of none.
        assert!(!is_photo("data:image/png;base64,AA=="));
        assert!(!is_photo("data:image/jpeg;base64,iVBORw0KGgo="));
        assert!(!is_photo("data:image/webp;base64,UklGRgAAAABXRUJQ"));
        for bytes in [&b"GIF87a"[..], b"GIF89a", &[0xFF, 0xD8, 0xFF]] {
            assert!(is_photo(&data_url(bytes, MAX_PHOTO_BYTES).unwrap()));
        }
        assert!(!is_photo("https://avatars.githubusercontent.com/u/1"));
        assert_eq!(
            photo_url("Ana-b").as_deref(),
            Some("https://avatars.githubusercontent.com/Ana-b?s=40")
        );
        assert_eq!(photo_url("dependabot[bot]"), None);
        assert_eq!(photo_url("../x"), None);
    }

    #[test]
    fn each_person_is_downloaded_once_a_failure_later_and_a_photo_again_a_week_on() {
        let mut photos = Photos::default();
        let people: Vec<Face> = ["Ana", "bruno", "ana", "carla", "davi"]
            .iter()
            .filter_map(|login| person_face(login))
            .collect();
        let due = |photos: &Photos, people: &[Face], now| -> Vec<String> {
            let due = photos.due(people, now, 3);
            due.into_iter().map(|face| face.key).collect()
        };
        // Never tried: a few a check, each person once.
        assert_eq!(due(&photos, &people, 0), ["ana", "bruno", "carla"]);
        let ana = data_url(b"\x89PNG\r\n\x1a\n", MAX_PHOTO_BYTES).unwrap();
        photos.record("Ana", Some(ana.clone()), 0);
        photos.record("bruno", None, 0);
        assert_eq!(due(&photos, &people, 1), ["carla", "davi"]);
        // A failure is tried again half an hour later.
        assert!(photos.due(&people[1..2], RETRY_MS - 1, 3).is_empty());
        assert_eq!(due(&photos, &people[1..2], RETRY_MS), ["bruno"]);
        // A photo, a week later; a failure then keeps the one there was,
        // and is tried again half an hour on.
        assert!(photos.due(&people[..1], STALE_MS - 1, 3).is_empty());
        assert_eq!(due(&photos, &people[..1], STALE_MS), ["ana"]);
        photos.record("ana", None, STALE_MS);
        assert_eq!(photos.urls(), BTreeMap::from([("ana".to_string(), ana)]));
        assert!(photos
            .due(&people[..1], STALE_MS + RETRY_MS - 1, 3)
            .is_empty());
        assert_eq!(due(&photos, &people[..1], STALE_MS + RETRY_MS), ["ana"]);
        // Kept between launches, and checked when read back.
        assert_eq!(Photos::from_json(&photos.to_json()), photos);
        let tampered =
            r#"{"ana": [1, "javascript:alert(1)"], "../x": [1, null], "bruno": ["x", null]}"#;
        assert!(Photos::from_json(tampered).urls().is_empty());
        assert_eq!(Photos::from_json("[1]"), Photos::default());
    }

    #[test]
    fn past_the_limit_the_least_recently_tried_go() {
        let mut photos = Photos::default();
        for at in 0..=MAX_PHOTOS as u64 {
            photos.record(&format!("p{at}"), None, at);
        }
        assert_eq!(photos.kept.len(), MAX_PHOTOS);
        assert!(!photos.kept.contains_key("p0"));
        assert!(photos.kept.contains_key(&format!("p{MAX_PHOTOS}")));
    }

    #[test]
    fn past_as_many_people_as_are_kept_nobody_more_is_due() {
        let people: Vec<Face> = (0..=MAX_PHOTOS)
            .filter_map(|i| person_face(&format!("p{i}")))
            .collect();
        let due = Photos::default().due(&people, 0, usize::MAX);
        assert_eq!(due.len(), MAX_PHOTOS);
        assert!(!due.contains(&people[MAX_PHOTOS]));
    }

    #[test]
    fn the_people_in_sight_come_first_each_once_never_a_bot() {
        let pull = |number: u64, author: &str| {
            json!({"number": number, "title": "t", "url": format!("https://github.com/o/r/pull/{number}"),
                "repository": {"nameWithOwner": "o/r"}, "author": {"login": author}})
        };
        let mut mine = pull(1, "me");
        mine["latestOpinionatedReviews"] = json!({"nodes": [
            {"state": "APPROVED", "submittedAt": "2026-12-05T10:00:00Z", "author": {"__typename": "User", "login": "Ana"}},
            {"state": "CHANGES_REQUESTED", "submittedAt": "2026-12-05T11:00:00Z", "fullDatabaseId": "7", "author": {"__typename": "User", "login": "davi"}},
        ]});
        let mut merged = pull(3, "x");
        merged["mergedAt"] = json!("2026-12-05T10:00:00Z");
        merged["mergedBy"] = json!({"login": "carla"});
        merged["latestOpinionatedReviews"] =
            json!({"nodes": [{"state": "APPROVED", "author": {"login": "me"}}]});
        let response = json!({"data": {
            "viewer": {"login": "me"},
            "mine": {"issueCount": 1, "nodes": [mine]},
            "reviews": {"issueCount": 2, "nodes": [pull(2, "ana"), pull(4, "renovate[bot]")]},
            "approved": {"nodes": [merged]},
        }});
        let mut s = parse_summary(&response.to_string(), 0).unwrap();
        s.notices = crate::notices::notices(&s);
        // Davi's change request and Carla's merge are notices: first. Ana
        // asks for a review and approved: once.
        assert_eq!(people(&s), ["davi", "carla", "ana"]);
    }

    #[test]
    fn a_robots_image_is_only_where_github_keeps_them() {
        let face = |logo: &str| robot_face("Cursor", Some(logo)).map(|face| (face.key, face.url));
        assert_eq!(
            face("https://avatars.githubusercontent.com/in/12?u=ab&v=4"),
            Some((
                "cursor[bot]".into(),
                "https://avatars.githubusercontent.com/in/12?s=40".into()
            ))
        );
        for bad in [
            "https://evil.example/in/12",
            "https://avatars.githubusercontent.com/",
            "https://avatars.githubusercontent.com/../x",
            "https://avatars.githubusercontent.com/in/1 -o/tmp/x",
        ] {
            assert_eq!(face(bad), None, "{bad}");
        }
        assert_eq!(robot_face("cursor", None), None);
        // Kept between launches beside the people's.
        let mut photos = Photos::default();
        photos.record(
            "cursor[bot]",
            data_url(b"\x89PNG\r\n\x1a\n", MAX_PHOTO_BYTES),
            1,
        );
        assert_eq!(Photos::from_json(&photos.to_json()), photos);
    }
}
