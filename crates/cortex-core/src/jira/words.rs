//! The bot's answer, from its Markdown to lines the island draws as text: a
//! link only to a site that is yours, whatever a card's text had it write.

use std::collections::BTreeSet;

use serde::Serialize;

use super::seen::host_of;

const MAX_LINES: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Line {
    /// An item of a list.
    pub item: bool,
    pub pieces: Vec<Piece>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Piece {
    pub text: String,
    pub strong: bool,
    pub code: bool,
    pub url: Option<String>,
}

/// An https page of one of `sites`, with nothing odd in it.
pub fn is_page(url: &str, sites: &BTreeSet<String>) -> bool {
    url.starts_with("https://")
        && url.len() <= 2_000
        && url.bytes().all(|b| {
            b.is_ascii_graphic() && !matches!(b, b'"' | b'\'' | b'\\' | b'<' | b'>' | b'`')
        })
        && host_of(url).is_some_and(|host| sites.contains(host))
}

pub fn read_answer(text: &str, sites: &BTreeSet<String>) -> Vec<Line> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .take(MAX_LINES)
        .map(|line| {
            let line = line.trim_start_matches('#').trim_start();
            let (item, rest) = match ["- ", "* ", "• "].iter().find_map(|m| line.strip_prefix(m))
            {
                Some(rest) => (true, rest),
                None => (false, line),
            };
            Line {
                item,
                pieces: pieces(rest.trim(), sites),
            }
        })
        .filter(|line| !line.pieces.is_empty())
        .collect()
}

fn pieces(line: &str, sites: &BTreeSet<String>) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    let mut plain = String::new();
    let mut strong = false;
    let mut rest = line;
    let flush = |out: &mut Vec<Piece>, plain: &mut String, strong: bool| {
        if !plain.is_empty() {
            out.push(Piece {
                text: std::mem::take(plain),
                strong,
                ..Piece::default()
            });
        }
    };
    while let Some(next) = rest.chars().next() {
        if let Some(after) = rest.strip_prefix("**") {
            // A pair only: a lone one is text.
            if strong || after.contains("**") {
                flush(&mut out, &mut plain, strong);
                strong = !strong;
                rest = after;
                continue;
            }
        }
        if let Some((code, after)) = rest.strip_prefix('`').and_then(|r| r.split_once('`')) {
            if !code.is_empty() {
                flush(&mut out, &mut plain, strong);
                out.push(Piece {
                    text: code.to_owned(),
                    strong,
                    code: true,
                    url: None,
                });
                rest = after;
                continue;
            }
        }
        if let Some((label, url, after)) = link(rest) {
            flush(&mut out, &mut plain, strong);
            let label = label.replace("**", "").replace('`', "");
            let yours = is_page(url, sites);
            out.push(Piece {
                text: if label.is_empty() {
                    url.to_owned()
                } else {
                    label
                },
                strong,
                code: false,
                url: yours.then(|| url.to_owned()),
            });
            rest = after;
            continue;
        }
        plain.push(next);
        rest = &rest[next.len_utf8()..];
    }
    flush(&mut out, &mut plain, strong);
    out
}

/// `[label](url)` at the start of `text`, and what comes after it.
fn link(text: &str) -> Option<(&str, &str, &str)> {
    let (label, rest) = text.strip_prefix('[')?.split_once("](")?;
    let (url, after) = rest.split_at(link_end(rest)?);
    (!label.contains('[') && !url.contains(char::is_whitespace)).then_some((
        label,
        url,
        &after[1..],
    ))
}

/// The `)` that ends a link: a search's address has pairs of its own, as in
/// `currentUser()`. With one left open, the first there is. It reads only so
/// far: a hostile comment is thousands of these, each left open.
pub(crate) fn link_end(rest: &str) -> Option<usize> {
    let mut open = 0;
    for (at, c) in rest.char_indices().take(8_000) {
        match c {
            ')' if open == 0 => return Some(at),
            ')' => open -= 1,
            '(' => open += 1,
            _ if c.is_whitespace() => break,
            _ => {}
        }
    }
    rest.find(')')
}
