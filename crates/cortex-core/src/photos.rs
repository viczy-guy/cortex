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

/// The photo as a `data:` URL: a PNG, JPEG, GIF or WebP no bigger than
/// [`MAX_PHOTO_BYTES`]; anything else is none.
pub fn data_url(bytes: &[u8]) -> Option<String> {
    if bytes.len() > MAX_PHOTO_BYTES {
        return None;
    }
    let mime = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        "image/png"
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "image/jpeg"
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        "image/gif"
    } else if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        "image/webp"
    } else {
        return None;
    };
    Some(format!("data:{mime};base64,{}", base64(bytes)))
}

fn base64(bytes: &[u8]) -> String {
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

/// The people a summary names whose photos the island shows, the most in
/// sight first: whose words a notice shows or who did it, who asks for a
/// review (or opened the pull request), who approved or asked for changes.
pub fn people(summary: &GithubSummary) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let named = summary
        .notices
        .iter()
        .filter_map(|n| n.by.clone())
        .chain(
            summary
                .review_requests
                .iter()
                .filter_map(|p| p.requested_by.clone().or_else(|| p.author.clone())),
        )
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
    pub fn due(&self, people: &[String], now_ms: u64, limit: usize) -> Vec<String> {
        let mut counted = BTreeSet::new();
        let mut due = Vec::new();
        for login in people {
            if due.len() == limit || counted.len() == MAX_PHOTOS {
                break;
            }
            let key = login.to_ascii_lowercase();
            if !is_valid_login(login) || !counted.insert(key.clone()) {
                continue;
            }
            let ready = self.kept.get(&key).is_none_or(|kept| {
                let wait = if kept.photo.is_some() && !kept.failed {
                    STALE_MS
                } else {
                    RETRY_MS
                };
                now_ms.saturating_sub(kept.at) >= wait
            });
            if ready {
                due.push(key);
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
            if is_valid_login(login) {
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
    const KINDS: [(&str, &str); 4] = [
        ("image/png", "iVBORw0KGgo"),
        ("image/jpeg", "/9j/"),
        ("image/gif", "R0lGOD"),
        ("image/webp", "UklGR"),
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
            data_url(png).as_deref(),
            Some("data:image/png;base64,iVBORw0KGgoAAA==")
        );
        assert!(data_url(&[0xFF, 0xD8, 0xFF, 0xE0])
            .unwrap()
            .starts_with("data:image/jpeg;base64,"));
        assert!(data_url(b"GIF89a")
            .unwrap()
            .starts_with("data:image/gif;base64,"));
        assert!(data_url(b"RIFF\0\0\0\0WEBPVP8 ")
            .unwrap()
            .starts_with("data:image/webp;base64,"));
        // Not an image, or too big for a small photo: none.
        assert_eq!(data_url(b"<svg onload=alert(1)>"), None);
        assert_eq!(data_url(b"RIFF\0\0\0\0WAVE"), None);
        let mut big = png.to_vec();
        big.resize(MAX_PHOTO_BYTES + 1, 0);
        assert_eq!(data_url(&big), None);
        // What is made is what the file may keep, and nothing else.
        assert!(is_photo(&data_url(png).unwrap()));
        assert!(!is_photo("data:image/svg+xml;base64,PHN2Zz4="));
        assert!(!is_photo("data:image/png;base64,<b>"));
        // An image type over bytes of another kind, or of none.
        assert!(!is_photo("data:image/png;base64,AA=="));
        assert!(!is_photo("data:image/jpeg;base64,iVBORw0KGgo="));
        for bytes in [
            &b"GIF87a"[..],
            b"GIF89a",
            b"RIFF\0\0\0\0WEBP",
            &[0xFF, 0xD8, 0xFF],
        ] {
            assert!(is_photo(&data_url(bytes).unwrap()));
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
        let people: Vec<String> = ["Ana", "bruno", "ana", "carla", "dependabot[bot]", "davi"]
            .map(String::from)
            .to_vec();
        // Never tried: a few a check, each person once, never a bot.
        assert_eq!(photos.due(&people, 0, 3), ["ana", "bruno", "carla"]);
        let ana = data_url(b"\x89PNG\r\n\x1a\n").unwrap();
        photos.record("Ana", Some(ana.clone()), 0);
        photos.record("bruno", None, 0);
        assert_eq!(photos.due(&people, 1, 3), ["carla", "davi"]);
        // A failure is tried again half an hour later.
        assert!(photos.due(&people[1..2], RETRY_MS - 1, 3).is_empty());
        assert_eq!(photos.due(&people[1..2], RETRY_MS, 3), ["bruno"]);
        // A photo, a week later; a failure then keeps the one there was,
        // and is tried again half an hour on.
        assert!(photos.due(&people[..1], STALE_MS - 1, 3).is_empty());
        assert_eq!(photos.due(&people[..1], STALE_MS, 3), ["ana"]);
        photos.record("ana", None, STALE_MS);
        assert_eq!(photos.urls(), BTreeMap::from([("ana".to_string(), ana)]));
        assert!(photos
            .due(&people[..1], STALE_MS + RETRY_MS - 1, 3)
            .is_empty());
        assert_eq!(photos.due(&people[..1], STALE_MS + RETRY_MS, 3), ["ana"]);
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
        let people: Vec<String> = (0..=MAX_PHOTOS).map(|i| format!("p{i}")).collect();
        let due = Photos::default().due(&people, 0, usize::MAX);
        assert_eq!(due.len(), MAX_PHOTOS);
        assert!(!due.contains(&format!("p{MAX_PHOTOS}")));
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
}
