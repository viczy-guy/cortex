//! A task as you write it ("me lembra da reunião às 14 com o João,
//! importante"), read with no AI: the day, the hour, the urgency, the
//! repeat and how long before to tell, in Portuguese and English. What is
//! left is its title.

use super::clock::{At, Day, Time, DAY_MINUTES};
use super::{Priority, Repeat};

/// What was read; `title` may be left empty ("me lembra às 14").
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Draft {
    pub title: String,
    pub day: Option<Day>,
    pub time: Option<Time>,
    pub priority: Priority,
    /// Minutes before it to tell, when the words say so.
    pub lead: Option<u16>,
    pub repeat: Option<Repeat>,
    /// No day was written: the hour's own, today or tomorrow.
    pub guessed: bool,
    /// Its hour had passed today: it went to tomorrow.
    pub moved: bool,
}

struct Word<'a> {
    raw: &'a str,
    /// Lower case, no accents, no punctuation around it.
    key: String,
    /// Written "às": an hour comes.
    grave: bool,
    /// Punctuation ends it: a pause.
    stop: bool,
    used: bool,
}

/// Before a day or an hour, they go with it.
const BEFORE_WHEN: [&str; 30] = [
    "para", "pra", "pro", "ao", "das", "em", "no", "na", "nos", "nas", "de", "do", "da", "dia",
    "as", "a", "ate", "este", "esta", "neste", "nesta", "at", "on", "in", "for", "by", "the",
    "this", "next", "las",
];
/// After an hour written bare ("às 14 com o João"), a word that does not count things.
const AFTER_HOUR: [&str; 30] = [
    "com", "no", "na", "nos", "nas", "em", "para", "pra", "de", "do", "da", "e", "eu", "que",
    "hoje", "amanha", "with", "in", "on", "for", "to", "and", "about", "today", "tomorrow",
    "every", "todo", "toda", "todos", "todas",
];
const REMIND: [&str; 9] = [
    "lembra", "lembre", "lembrar", "avisa", "avise", "avisar", "remind", "tell", "warn",
];
const LINKS: [&str; 12] = [
    "de", "que", "da", "do", "das", "dos", "pra", "para", "to", "that", "about", "of",
];

/// Written with no day around them, they are parts of something: "cano 3/4".
const FRACTIONS: [&str; 5] = ["1/2", "1/3", "2/3", "1/4", "3/4"];

/// Lower case, without the accents Portuguese has.
fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'ê' | 'è' => 'e',
            'í' => 'i',
            'ó' | 'ô' | 'õ' => 'o',
            'ú' | 'ü' => 'u',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

/// "10min" is 10 and "min"; "14h30" is 14 and "h30".
fn number(key: &str) -> Option<(u32, &str)> {
    let end = key.bytes().take_while(u8::is_ascii_digit).count();
    (1..=4)
        .contains(&end)
        .then(|| Some((key[..end].parse().ok()?, &key[end..])))
        .flatten()
}

/// A word for a number, in "uma hora".
fn counted(key: &str) -> Option<u32> {
    Some(match key {
        "um" | "uma" | "a" | "an" | "one" => 1,
        "dois" | "duas" | "two" => 2,
        "tres" | "three" => 3,
        _ => return None,
    })
}

/// The minutes of a unit of time.
fn unit(key: &str) -> Option<i64> {
    Some(match key {
        "min" | "mins" | "minuto" | "minutos" | "minute" | "minutes" => 1,
        "h" | "hr" | "hrs" | "hora" | "horas" | "hour" | "hours" => 60,
        "dia" | "dias" | "day" | "days" => DAY_MINUTES,
        "semana" | "semanas" | "week" | "weeks" => 7 * DAY_MINUTES,
        _ => return None,
    })
}

/// Monday is 0; the whole name, with or without "-feira" or its plural.
fn weekday(key: &str) -> Option<i64> {
    let key = key.strip_suffix("-feira").unwrap_or(key);
    Some(match key.strip_suffix('s').unwrap_or(key) {
        "segunda" | "monday" => 0,
        "terca" | "tuesday" => 1,
        "quarta" | "wednesday" => 2,
        "quinta" | "thursday" => 3,
        "sexta" | "friday" => 4,
        "sabado" | "saturday" => 5,
        "domingo" | "sunday" => 6,
        _ => return None,
    })
}

/// Cut short, they are words of their own ("ter", "sat"): only beside an hour.
fn short_weekday(key: &str) -> Option<i64> {
    const SHORT: [[&str; 2]; 7] = [
        ["seg", "mon"],
        ["ter", "tue"],
        ["qua", "wed"],
        ["qui", "thu"],
        ["sex", "fri"],
        ["sab", "sat"],
        ["dom", "sun"],
    ];
    SHORT
        .iter()
        .position(|names| names.contains(&key))
        .map(|i| i as i64)
}

/// In Portuguese, then in English: only these come before their day ("Dec 20"; "set 2 alarms" is no date).
fn month(key: &str, english: bool) -> Option<u32> {
    const MONTHS: [[&str; 4]; 12] = [
        ["janeiro", "jan", "january", "jan"],
        ["fevereiro", "fev", "february", "feb"],
        ["marco", "mar", "march", "mar"],
        ["abril", "abr", "april", "apr"],
        ["maio", "mai", "may", "may"],
        ["junho", "jun", "june", "jun"],
        ["julho", "jul", "july", "jul"],
        ["agosto", "ago", "august", "aug"],
        ["setembro", "set", "september", "sep"],
        ["outubro", "out", "october", "oct"],
        ["novembro", "nov", "november", "nov"],
        ["dezembro", "dez", "december", "dec"],
    ];
    MONTHS
        .iter()
        .position(|names| names[if english { 2 } else { 0 }..].contains(&key))
        .map(|i| i as u32 + 1)
}

struct Reader<'a> {
    words: Vec<Word<'a>>,
    now: At,
}

impl Reader<'_> {
    /// The word at `i`, not read yet; empty past the ends.
    fn key(&self, i: usize) -> &str {
        self.words
            .get(i)
            .filter(|w| !w.used)
            .map_or("", |w| w.key.as_str())
    }

    fn before(&self, i: usize) -> &str {
        i.checked_sub(1).map_or("", |i| self.key(i))
    }

    /// `i` ends the sentence, or a pause follows it.
    fn ends(&self, i: usize) -> bool {
        self.words.get(i).is_some_and(|w| w.stop) || self.words[i + 1..].iter().all(|w| w.used)
    }

    /// These words are read, with the ones before them that go along.
    fn take(&mut self, from: usize, to: usize, along: &[&str]) {
        for word in &mut self.words[from..to] {
            word.used = true;
        }
        let mut i = from;
        while i > 0 && along.contains(&self.key(i - 1)) {
            i -= 1;
            self.words[i].used = true;
        }
    }

    /// "10 min", "2h", "1h30", "uma hora", "meia hora": its minutes and how many words.
    fn amount(&self, i: usize) -> Option<(i64, usize)> {
        let key = self.key(i);
        if key == "meia" && self.key(i + 1) == "hora" {
            return Some((30, 2));
        }
        if key == "half" && self.key(i + 1) == "an" && self.key(i + 2) == "hour" {
            return Some((30, 3));
        }
        if let Some((n, rest)) = number(key) {
            if rest.is_empty() {
                return Some((i64::from(n) * unit(self.key(i + 1))?, 2));
            }
            if let Some(minutes) = rest.strip_prefix('h').and_then(|m| m.parse::<u8>().ok()) {
                return Some((i64::from(n) * 60 + i64::from(minutes), 1));
            }
            return Some((i64::from(n) * unit(rest)?, 1));
        }
        Some((i64::from(counted(key)?) * unit(self.key(i + 1))?, 2))
    }

    /// "me avisa 30 min antes".
    fn lead(&mut self) -> Option<u16> {
        let at = (0..self.words.len())
            .find(|&i| ["antes", "before", "earlier"].contains(&self.key(i)))?;
        let (from, minutes) = (1..=3).find_map(|back| {
            let from = at.checked_sub(back)?;
            let (minutes, len) = self.amount(from)?;
            (from + len == at).then_some((from, minutes))
        })?;
        let lead = u16::try_from(minutes)
            .ok()
            .filter(|&m| m <= super::MAX_LEAD)?;
        let along: Vec<&str> = REMIND
            .iter()
            .copied()
            .chain(["me", "e", "and", "com"])
            .collect();
        self.take(from, at + 1, &along);
        Some(lead)
    }

    /// "em 10 min", "daqui a 2 dias": the moment, and whether it has an hour.
    fn in_a_while(&mut self) -> Option<(At, bool)> {
        for i in 0..self.words.len() {
            let skip = match self.key(i) {
                "em" | "in" | "dentro" | "daqui" => 1,
                _ => continue,
            };
            let start = i
                + skip
                + usize::from(
                    ["a", "de"].contains(&self.key(i + skip))
                        && self.key(i) != "in"
                        && self.key(i) != "em",
                );
            let Some((minutes, len)) = self.amount(start) else {
                continue;
            };
            if minutes > 366 * DAY_MINUTES {
                continue;
            }
            self.take(i, start + len, &[]);
            return Some((self.now.plus(minutes), minutes < DAY_MINUTES));
        }
        None
    }

    /// "todo dia", "dias úteis", "toda segunda": how it repeats, and the day of the week it says.
    fn repeat(&mut self) -> Option<(Repeat, Option<i64>)> {
        const EVERY: [&str; 6] = ["todo", "toda", "todos", "todas", "every", "each"];
        for i in 0..self.words.len() {
            let key = self.key(i);
            if EVERY.contains(&key) {
                let next = i + 1 + usize::from(["os", "as", "o", "a"].contains(&self.key(i + 1)));
                let (found, len) = match self.key(next) {
                    "dia" | "dias" | "day" if ["uteis", "util"].contains(&self.key(next + 1)) => {
                        ((Repeat::Weekdays, None), 2)
                    }
                    "dia" | "dias" | "day" => ((Repeat::Daily, None), 1),
                    "weekday" | "weekdays" => ((Repeat::Weekdays, None), 1),
                    "semana" | "semanas" | "week" => ((Repeat::Weekly, None), 1),
                    other => match weekday(other) {
                        Some(day) => ((Repeat::Weekly, Some(day)), 1),
                        None => continue,
                    },
                };
                self.take(i, next + len, &[]);
                return Some(found);
            }
            // "a daily" is a meeting; "daily", at the end, is how often.
            let often = i > 0
                && !["a", "o", "da", "do", "na", "the", "de", "uma"].contains(&self.before(i));
            let (found, len) = match key {
                "diariamente" => (Repeat::Daily, 1),
                "daily" if often => (Repeat::Daily, 1),
                "semanalmente" => (Repeat::Weekly, 1),
                "weekly" if often && self.ends(i) => (Repeat::Weekly, 1),
                "weekdays" => (Repeat::Weekdays, 1),
                "dias" if self.key(i + 1) == "uteis" => (Repeat::Weekdays, 2),
                _ => continue,
            };
            self.take(i, i + len, &["em", "nos", "on"]);
            return Some((found, None));
        }
        None
    }

    /// The next such day of the week, a week from now when it is today's.
    fn next_weekday(&self, day: i64) -> Day {
        let ahead = (day - self.now.day.weekday()).rem_euclid(7);
        self.now.day.plus(if ahead == 0 { 7 } else { ahead })
    }

    /// "20/12", "dia 20", "20 de dezembro", "December 20": the next one, when no year is said.
    fn date(&self, i: usize) -> Option<(Day, usize)> {
        let today = self.now.day;
        let (year, this_month, _) = today.parts();
        let coming = |month: u32, day: u32| {
            (year..year + 2)
                .filter_map(|y| Day::new(y, month, day))
                .find(|&d| d >= today)
        };
        let key = self.key(i);
        if FRACTIONS.contains(&key) && !BEFORE_WHEN.contains(&self.before(i)) && !self.hour_after(i)
        {
            return None;
        }
        if let Some((day, rest)) = key.split_once('/') {
            let (day, _) = number(day).filter(|(_, rest)| rest.is_empty())?;
            let (month, said) = rest
                .split_once('/')
                .map_or((rest, None), |(m, y)| (m, Some(y)));
            let (month, _) = number(month).filter(|(_, rest)| rest.is_empty())?;
            // "12/20" can only be December.
            let (month, day) = if month > 12 {
                (day, month)
            } else {
                (month, day)
            };
            let found = match said {
                Some(y) if y.len() == 2 => Day::new(2000 + y.parse::<i64>().ok()?, month, day),
                Some(y) => Day::new(y.parse().ok()?, month, day),
                None => coming(month, day),
            };
            return found.map(|d| (d, 1));
        }
        if let Some(month) = month(key, true) {
            let (day, rest) = number(self.key(i + 1))?;
            return ["", "st", "nd", "rd", "th"]
                .contains(&rest)
                .then(|| coming(month, day))
                .flatten()
                .map(|d| (d, 2));
        }
        let (day, rest) = number(key)?;
        let ordinal = ["st", "nd", "rd", "th"].contains(&rest);
        if !rest.is_empty() && !ordinal {
            return None;
        }
        let of = i + 1 + usize::from(["de", "of"].contains(&self.key(i + 1)));
        if let Some(month) = month(self.key(of), false) {
            return coming(month, day).map(|d| (d, of + 1 - i));
        }
        if self.before(i) == "dia" || (ordinal && self.before(i) == "the") {
            // The month that has it, from this one on.
            return (0..4)
                .filter_map(|ahead| {
                    let month = this_month - 1 + ahead;
                    Day::new(year + i64::from(month / 12), month % 12 + 1, day)
                })
                .find(|&d| d >= today)
                .map(|d| (d, 1));
        }
        None
    }

    /// An hour follows: "sexta 9h", "sexta às 10".
    fn hour_after(&self, i: usize) -> bool {
        let next = i + 1 + usize::from(["as", "at"].contains(&self.key(i + 1)));
        self.time(next).is_some()
    }

    fn day(&mut self) -> Option<Day> {
        let today = self.now.day;
        for i in 0..self.words.len() {
            let (key, next) = (self.key(i), self.key(i + 1));
            let found = match key {
                "depois" if next == "de" && self.key(i + 2) == "amanha" => Some((today.plus(2), 3)),
                "day" if next == "after" && self.key(i + 2) == "tomorrow" => {
                    Some((today.plus(2), 3))
                }
                "hoje" | "today" | "tonight" => Some((today, 1)),
                "amanha" | "tomorrow" => Some((today.plus(1), 1)),
                "semana" if next == "que" && self.key(i + 2) == "vem" => Some((today.plus(7), 3)),
                "next" if next == "week" => Some((today.plus(7), 2)),
                _ => self.date(i).or_else(|| {
                    let sure = [
                        "na", "no", "nesta", "neste", "esta", "este", "proxima", "proximo", "ate",
                        "para", "pra", "on", "next", "this", "by", "for",
                    ]
                    .contains(&self.before(i))
                        || REMIND.contains(&self.before(i))
                        || key.ends_with("-feira")
                        || next == "feira"
                        || self.ends(i)
                        || self.hour_after(i);
                    let named = weekday(key)
                        .filter(|_| sure)
                        .or_else(|| short_weekday(key).filter(|_| self.hour_after(i)))?;
                    Some((self.next_weekday(named), 1 + usize::from(next == "feira")))
                }),
            };
            if let Some((day, len)) = found {
                let mut along = BEFORE_WHEN.to_vec();
                along.extend(["proxima", "proximo"]);
                self.take(i, i + len, &along);
                return Some(day);
            }
        }
        None
    }

    /// "14:30", "14h", "às 14", "2pm", "meio-dia" at `i`: the hour and how many words.
    fn time(&self, i: usize) -> Option<(Time, usize)> {
        let (key, next) = (self.key(i), self.key(i + 1));
        match key {
            "meio-dia" | "noon" => return Some((Time::new(12, 0)?, 1)),
            "meia-noite" | "midnight" => return Some((Time::new(0, 0)?, 1)),
            "meio" if next == "dia" => return Some((Time::new(12, 0)?, 2)),
            "meia" if next == "noite" => return Some((Time::new(0, 0)?, 2)),
            _ => {}
        }
        let said = ["as", "at", "a"].contains(&self.before(i));
        // "por 2h" is how long it takes.
        if ["por", "durante"].contains(&self.before(i)) {
            return None;
        }
        let one = said && key == "uma";
        let (hour, rest) = if one { (1, "") } else { number(key)? };
        let mut len = 1;
        let mut minute = 0;
        let mut half = None;
        if let Some(rest) = rest.strip_prefix(':') {
            let (m, after) = number(rest)?;
            if rest.len() - after.len() != 2 {
                return None;
            }
            minute = m;
            half = ["am", "pm"].into_iter().find(|&h| h == after);
            if !after.is_empty() && half.is_none() && after != "h" {
                return None;
            }
        } else if ["am", "pm"].contains(&rest) {
            half = Some(if rest == "am" { "am" } else { "pm" });
        } else if let Some(rest) = rest.strip_prefix('h') {
            match rest {
                "" | "s" | "rs" | "r" => {}
                m => {
                    let (m, after) = number(m)?;
                    if !after.is_empty() && after != "min" {
                        return None;
                    }
                    minute = m;
                }
            }
        } else if !rest.is_empty() {
            return None;
        } else if ["h", "hs", "hrs", "hora", "horas"].contains(&next) {
            len = 2;
        } else if ["am", "pm"].contains(&next) {
            // Below.
        } else {
            // A number alone is an hour only after "às", and when it counts nothing.
            // "das 10 às 11".
            let range = self.before(i) == "das" && next == "as";
            let grave = i > 0 && self.words[i - 1].grave;
            let bare = range || grave || ["as", "at"].contains(&self.before(i)) || one;
            let alone = range
                || self.ends(i)
                || AFTER_HOUR.contains(&next)
                || weekday(next).is_some()
                || (grave && !next.ends_with('s'));
            if !bare || !alone {
                return None;
            }
            // In English an hour goes by twelve: "at 2" is the afternoon's.
            if self.before(i) == "at" && (1..=6).contains(&hour) && !key.starts_with('0') {
                half = Some("pm");
            }
        }
        if half.is_none() || ["am", "pm"].contains(&self.key(i + len)) {
            if let Some(h) = ["am", "pm"].into_iter().find(|&h| h == self.key(i + len)) {
                half = Some(h);
                len += 1;
            }
        }
        if self.key(i + len) == "e" && self.key(i + len + 1) == "meia" && minute == 0 {
            minute = 30;
            len += 2;
        }
        let part = if ["da", "de", "in", "a"].contains(&self.key(i + len)) {
            let the = usize::from(self.key(i + len + 1) == "the");
            (self.key(i + len + 1 + the), 2 + the)
        } else {
            ("", 0)
        };
        match part.0 {
            "manha" | "madrugada" | "morning" => {
                half = Some("am");
                len += part.1;
            }
            "tarde" | "noite" | "afternoon" | "evening" => {
                half = Some("pm");
                len += part.1;
            }
            _ => {}
        }
        let hour = match half {
            Some("pm") if hour < 12 => hour + 12,
            Some("am") if hour == 12 => 0,
            _ => hour,
        };
        Time::new(hour, minute).map(|time| (time, len))
    }

    fn priority(&mut self) -> Priority {
        for i in 0..self.words.len() {
            let found = match self.key(i) {
                "urgente" | "urgencia" | "critico" | "critica" | "urgent" | "critical" => {
                    Priority::Urgent
                }
                "importante" | "important" => Priority::Important,
                _ => continue,
            };
            // "enviar o documento importante ao cliente" keeps its word.
            let aside = i == 0 || self.ends(i) || self.words[i - 1].stop || self.words[i - 1].used;
            if aside {
                self.take(i, i + 1, &["e", "eh", "muito", "very", "is", "com"]);
            }
            return found;
        }
        Priority::Normal
    }

    /// What nobody read, without the words around the request ("cara, me lembra de…").
    fn title(&self) -> String {
        let mut left: Vec<&Word> = self.words.iter().filter(|w| !w.used).collect();
        let key = |left: &[&Word], i: usize| left.get(i).map_or(String::new(), |w| w.key.clone());
        loop {
            let first = key(&left, 0);
            let drop = match first.as_str() {
                "cara" | "mano" | "ei" | "oi" | "ola" | "ferlo" | "please" | "hey" | "hi" | "" => 1,
                "por" if key(&left, 1) == "favor" => 2,
                "tarefa" | "task" | "lembrete" | "reminder" if left[0].stop => 1,
                _ => 0,
            };
            if drop == 0 || left.is_empty() {
                break;
            }
            left.drain(..drop);
        }
        let before = left.len();
        let verb = usize::from(key(&left, 0) == "me");
        if REMIND.contains(&key(&left, verb).as_str()) {
            let me = verb == 1 || key(&left, verb + 1) == "me";
            let next = verb + 1 + usize::from(verb == 0 && me);
            // "avisar o time" is the task itself; "me avisa…" and "lembrar de…" ask for it.
            if me || next >= left.len() || LINKS.contains(&key(&left, next).as_str()) {
                left.drain(..next);
                while LINKS.contains(&key(&left, 0).as_str()) {
                    left.remove(0);
                }
            }
        }
        // "amanhã às 10 da reunião": what came first was read.
        if self.words.first().is_some_and(|w| w.used) {
            while LINKS.contains(&key(&left, 0).as_str()) {
                left.remove(0);
            }
        }
        let asked = left.len() < before;
        let mut have = usize::from(["eu", "i"].contains(&key(&left, 0).as_str()));
        have += usize::from(key(&left, have) == "vou" && key(&left, have + 1) == "ter");
        // "Ter paciência" is a task; "me lembra que vou ter reunião" has one.
        let have_one = ["ter", "have"].contains(&key(&left, have).as_str()) && (asked || have > 0);
        if have_one || ["tenho", "preciso", "need"].contains(&key(&left, have).as_str()) {
            left.drain(..=have);
            while ["que", "de", "um", "uma", "a", "an", "to"].contains(&key(&left, 0).as_str()) {
                left.remove(0);
            }
        }
        // A word left hanging by the day or the hour that followed it.
        let hangs = self.words.last().is_some_and(|w| w.used);
        while left.last().is_some_and(|w| {
            hangs
                && !w.stop
                && (BEFORE_WHEN.contains(&w.key.as_str())
                    || ["e", "and", "com", "with", ""].contains(&w.key.as_str()))
        }) {
            left.pop();
        }
        let text = left.iter().map(|w| w.raw).collect::<Vec<_>>().join(" ");
        let text = text.trim_matches(|c: char| c.is_whitespace() || ",.;:-–—".contains(c));
        let mut chars = text.chars();
        chars.next().map_or(String::new(), |first| {
            first.to_uppercase().chain(chars).collect()
        })
    }
}

/// A meeting, a call, an appointment: told some minutes before.
pub fn is_meeting(title: &str) -> bool {
    const MEETINGS: [&str; 10] = [
        "reuniao",
        "reunioes",
        "call",
        "consulta",
        "entrevista",
        "dentista",
        "meeting",
        "interview",
        "appointment",
        "dentist",
    ];
    fold(title)
        .split(|c: char| !c.is_alphanumeric())
        .any(|word| MEETINGS.contains(&word))
}

/// Reads what was written, at `now`.
pub fn read(text: &str, now: At) -> Draft {
    let words = text
        .split_whitespace()
        .map(|raw| {
            let bare = raw.trim_matches(|c: char| !c.is_alphanumeric());
            Word {
                raw,
                // "nó" is a thing, not "no".
                key: if bare.to_lowercase() == "nó" {
                    "nó".into()
                } else {
                    fold(bare)
                },
                grave: bare.starts_with(['à', 'À']),
                stop: raw.ends_with([',', '.', ';', ':', '!', '?']),
                used: false,
            }
        })
        .collect();
    let mut reader = Reader { words, now };
    let lead = reader.lead();
    let in_a_while = reader.in_a_while();
    let repeat = reader.repeat();
    let mut day = reader.day();
    let mut time = None;
    for i in 0..reader.words.len() {
        if let Some((found, len)) = reader.time(i) {
            time = Some(found);
            reader.take(i, i + len, &BEFORE_WHEN);
            // When it ends is not kept.
            let end = i + len + 1;
            if ["as", "ate", "to", "until"].contains(&reader.key(end - 1)) {
                if let Some((_, len)) = reader.time(end) {
                    reader.take(end - 1, end + len, &[]);
                }
            }
            break;
        }
    }
    if let Some((at, has_time)) = in_a_while {
        day = Some(at.day);
        if has_time {
            time = Some(at.time);
        }
    }
    let priority = reader.priority();
    let mut moved = false;
    let mut guessed = false;
    let ahead = time.is_none_or(|time| time > now.time);
    if let (Some((repeat, on)), None) = (repeat, day) {
        // Its first day: today, when today is one of them and its hour is still to come.
        day = (0..8).map(|n| now.day.plus(n)).find(|d| {
            (*d > now.day || ahead)
                && on.is_none_or(|on| d.weekday() == on)
                && (repeat != Repeat::Weekdays || d.weekday() < 5)
        });
    } else if day.is_none() && time.is_some() {
        guessed = true;
        moved = !ahead;
        day = Some(now.day.plus(i64::from(moved)));
    }
    Draft {
        title: reader.title(),
        day,
        time,
        priority,
        lead,
        repeat: repeat.map(|(repeat, _)| repeat),
        guessed,
        moved,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Wednesday, at 15:00.
    const NOW: &str = "2026-12-16T15:00";

    /// "title | day time | the rest", as short as it can be said.
    fn say(text: &str) -> String {
        let d = read(text, NOW.parse().unwrap());
        let mut out = d.title.clone();
        out += " |";
        if let Some(day) = d.day {
            out += &format!(" {}", &day.to_string()[5..]);
        }
        if let Some(time) = d.time {
            out += &format!(" {time}");
        }
        out += match d.priority {
            Priority::Normal => "",
            Priority::Important => " !",
            Priority::Urgent => " !!",
        };
        if let Some(lead) = d.lead {
            out += &format!(" -{lead}");
        }
        if let Some(repeat) = d.repeat {
            out += &format!(" {repeat:?}");
        }
        if d.moved {
            out += " moved";
        }
        out
    }

    #[test]
    fn a_task_is_read_as_you_say_it_in_portuguese() {
        for (text, read) in [
            (
                "cara, me lembra que tenho uma reunião às 18 com o João",
                "Reunião com o João | 12-16 18:00",
            ),
            (
                "reunião às 14 com o João, importante",
                "Reunião com o João | 12-17 14:00 ! moved",
            ),
            ("comprar adaptador 3/4", "Comprar adaptador 3/4 |"),
            (
                "pagar o aluguel em 1/2 às 9h",
                "Pagar o aluguel | 02-01 09:00",
            ),
            ("teste 366/1/2026", "Teste 366/1/2026 |"),
            (
                "teste em 1h9223372036854775807",
                "Teste em 1h9223372036854775807 |",
            ),
            (
                "me lembra amanhã 9h de aplicar o plan",
                "Aplicar o plan | 12-17 09:00",
            ),
            (
                "me lembra de renovar o certificado sexta 9h30, urgente",
                "Renovar o certificado | 12-18 09:30 !!",
            ),
            (
                "Passar o sobreaviso na sexta-feira às 17h",
                "Passar o sobreaviso | 12-18 17:00",
            ),
            ("em 10 min ver o deploy", "Ver o deploy | 12-16 15:10"),
            (
                "me avisa daqui a 2 horas de ver o forno",
                "Ver o forno | 12-16 17:00",
            ),
            (
                "ligar para o fornecedor em meia hora",
                "Ligar para o fornecedor | 12-16 15:30",
            ),
            ("trocar a senha daqui a 3 dias", "Trocar a senha | 12-19"),
            (
                "toda segunda às 10 daily do time",
                "Daily do time | 12-21 10:00 Weekly",
            ),
            (
                "tomar remédio todo dia às 8h",
                "Tomar remédio | 12-17 08:00 Daily",
            ),
            (
                "tomar remédio todos os dias às 22h",
                "Tomar remédio | 12-16 22:00 Daily",
            ),
            (
                "bater o ponto dias úteis 9h",
                "Bater o ponto | 12-17 09:00 Weekdays",
            ),
            (
                "consulta dia 20 às 14:30, me avisa 30 min antes",
                "Consulta | 12-20 14:30 -30",
            ),
            (
                "me lembra 1 hora antes da reunião de amanhã às 10",
                "Reunião | 12-17 10:00 -60",
            ),
            ("pagar o boleto dia 5", "Pagar o boleto | 01-05"),
            ("entregar o relatório 20/12", "Entregar o relatório | 12-20"),
            ("férias 10 de janeiro", "Férias | 01-10"),
            ("almoço ao meio-dia", "Almoço | 12-17 12:00 moved"),
            ("jantar às 8 da noite", "Jantar | 12-16 20:00"),
            (
                "janela de manutenção amanhã às 2h",
                "Janela de manutenção | 12-17 02:00",
            ),
            (
                "corrida às 6 e meia da manhã",
                "Corrida | 12-17 06:30 moved",
            ),
            ("ler sobre Karpenter", "Ler sobre Karpenter |"),
            (
                "trocar o disco do nó amanhã",
                "Trocar o disco do nó | 12-17",
            ),
            ("amanhã às 10 da retro", "Retro | 12-17 10:00"),
            ("revisar o PR 812 hoje", "Revisar o PR 812 | 12-16"),
            (
                "me lembra de revisar o PR 812 às 16h urgente",
                "Revisar o PR 812 | 12-16 16:00 !!",
            ),
            (
                "me lembra que tenho que pagar o boleto depois de amanhã",
                "Pagar o boleto | 12-18",
            ),
            (
                "reunião com a Ana das 16 às 17",
                "Reunião com a Ana | 12-16 16:00",
            ),
            ("me lembra às 18", " | 12-16 18:00"),
        ] {
            assert_eq!(say(text), read, "{text}");
        }
    }

    #[test]
    fn and_in_english() {
        for (text, read) in [
            (
                "remind me to call the bank tomorrow at 2pm",
                "Call the bank | 12-17 14:00",
            ),
            (
                "set 2 environment variables",
                "Set 2 environment variables |",
            ),
            (
                "meeting with Ana at 4, important",
                "Meeting with Ana | 12-16 16:00 !",
            ),
            (
                "review the plan in 20 minutes",
                "Review the plan | 12-16 15:20",
            ),
            (
                "standup every weekday at 9:30",
                "Standup | 12-17 09:30 Weekdays",
            ),
            ("pay rent Dec 20", "Pay rent | 12-20"),
            (
                "send the report on Friday at 10am, remind me 15 minutes before",
                "Send the report | 12-18 10:00 -15",
            ),
            (
                "water the plants every Monday",
                "Water the plants | 12-21 Weekly",
            ),
            ("dentist on the 22nd at 8:15am", "Dentist | 12-22 08:15"),
        ] {
            assert_eq!(say(text), read, "{text}");
        }
    }

    #[test]
    fn words_that_are_not_a_date_stay_in_the_title() {
        for text in [
            "Pedir a segunda via do boleto de luz",
            "Comprar as 3 camisetas do evento",
            "Ter paciência com o build",
            "Avisar o time do novo nó",
            "Trocar o disco do nó",
            "Enviar o documento importante ao cliente",
            "Revisar o PR 812",
            "Subir a versão 1.31 do cluster",
            "Trabalhar no projeto por 2h seguidas",
        ] {
            assert_eq!(read(text, NOW.parse().unwrap()).title, text);
            assert_eq!(read(text, NOW.parse().unwrap()).time, None, "{text}");
        }
    }

    #[test]
    fn nothing_written_breaks_it() {
        for text in [
            "",
            " ",
            ",",
            "às",
            "às às às",
            "em",
            "dia",
            "dia 99",
            "99/99/9999",
            "25h",
            "às 99",
            "antes",
            "10 min antes",
            "todo",
            "🔥 🔥",
            "a 9999999999999 h",
            "1/",
            "/1",
            "12:",
            ":30",
            "00:00:00",
            "ção às ção",
            "me",
            "me lembra",
            "por favor",
        ] {
            let draft = read(text, NOW.parse().unwrap());
            assert!(draft.title.len() <= text.len() + 4, "{text}");
        }
    }
}
