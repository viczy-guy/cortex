//! A day and an hour where the user is: what a reminder is set by, whatever
//! the time zone does later. The island says what time it is.

use serde::{Deserialize, Serialize};

/// Minutes in a day.
pub const DAY_MINUTES: i64 = 24 * 60;

/// A day, counted from 1970-01-01; written "2026-12-16".
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Day(i64);

/// An hour of the day, in minutes; written "14:05".
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Time(u16);

/// A moment: "2026-12-16T14:05".
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct At {
    pub day: Day,
    pub time: Time,
}

impl Day {
    /// `None` for a day no calendar has, and outside 2000 to 2199.
    pub fn new(year: i64, month: u32, day: u32) -> Option<Day> {
        if !(2000..2200).contains(&year) || !(1..=12).contains(&month) || day == 0 {
            return None;
        }
        // Days from the civil date: years start in March, so a leap day is the last one.
        let y = if month <= 2 { year - 1 } else { year };
        let era = y.div_euclid(400);
        let of_year = (153 * (i64::from(month) + if month > 2 { -3 } else { 9 }) + 2) / 5
            + i64::from(day)
            - 1;
        let of_era = y.rem_euclid(400);
        let found =
            Day(era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468);
        (found.parts() == (year, month, day)).then_some(found)
    }

    /// Its year, month and day.
    pub fn parts(self) -> (i64, u32, u32) {
        let z = self.0 + 719_468;
        let era = z.div_euclid(146_097);
        let of_era = z.rem_euclid(146_097);
        let year = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
        let of_year = of_era - (365 * year + year / 4 - year / 100);
        let from_march = (5 * of_year + 2) / 153;
        let day = of_year - (153 * from_march + 2) / 5 + 1;
        let month = if from_march < 10 {
            from_march + 3
        } else {
            from_march - 9
        };
        let year = year + era * 400 + i64::from(month <= 2);
        (year, month as u32, day as u32)
    }

    /// Monday is 0, Sunday is 6.
    pub fn weekday(self) -> i64 {
        (self.0 + 3).rem_euclid(7)
    }

    pub fn plus(self, days: i64) -> Day {
        Day(self.0 + days)
    }
}

impl Time {
    pub const MIDNIGHT: Time = Time(0);

    pub fn new(hour: u32, minute: u32) -> Option<Time> {
        (hour < 24 && minute < 60).then(|| Time((hour * 60 + minute) as u16))
    }
}

impl At {
    pub fn plus(self, minutes: i64) -> At {
        let all = i64::from(self.time.0) + minutes;
        At {
            day: self.day.plus(all.div_euclid(DAY_MINUTES)),
            time: Time(all.rem_euclid(DAY_MINUTES) as u16),
        }
    }
}

impl std::fmt::Display for Day {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let (year, month, day) = self.parts();
        write!(f, "{year:04}-{month:02}-{day:02}")
    }
}

impl std::fmt::Display for Time {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{:02}:{:02}", self.0 / 60, self.0 % 60)
    }
}

impl std::fmt::Display for At {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}T{}", self.day, self.time)
    }
}

/// "16" of `len` digits: no sign, no space.
fn digits(text: &str, len: usize) -> Option<u32> {
    (text.len() == len && text.bytes().all(|b| b.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}

impl std::str::FromStr for Day {
    type Err = &'static str;
    fn from_str(text: &str) -> Result<Day, &'static str> {
        let mut parts = text.split('-');
        let mut next = |len| parts.next().and_then(|part| digits(part, len));
        let day = next(4)
            .zip(next(2))
            .zip(next(2))
            .and_then(|((year, month), day)| Day::new(i64::from(year), month, day));
        day.filter(|_| parts.next().is_none()).ok_or("Not a day.")
    }
}

impl std::str::FromStr for Time {
    type Err = &'static str;
    fn from_str(text: &str) -> Result<Time, &'static str> {
        text.split_once(':')
            .and_then(|(hour, minute)| Time::new(digits(hour, 2)?, digits(minute, 2)?))
            .ok_or("Not a time.")
    }
}

impl std::str::FromStr for At {
    type Err = &'static str;
    fn from_str(text: &str) -> Result<At, &'static str> {
        let (day, time) = text.split_once('T').ok_or("Not a moment.")?;
        Ok(At {
            day: day.parse()?,
            time: time.parse()?,
        })
    }
}

macro_rules! as_text {
    ($($kind:ty),*) => {$(
        impl TryFrom<String> for $kind {
            type Error = &'static str;
            fn try_from(text: String) -> Result<Self, &'static str> {
                text.parse()
            }
        }
        impl From<$kind> for String {
            fn from(value: $kind) -> String {
                value.to_string()
            }
        }
    )*};
}
as_text!(Day, Time, At);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_count_as_the_calendar_does() {
        let day = |text: &str| text.parse::<Day>().unwrap();
        assert_eq!(Day::new(2026, 12, 16), Some(Day(20_803)));
        // A Wednesday; the last day of a year, of a leap February, and of one that is not.
        assert_eq!(day("2026-12-16").weekday(), 2);
        assert_eq!(day("2026-12-31").plus(1), day("2027-01-01"));
        assert_eq!(day("2028-02-28").plus(1), day("2028-02-29"));
        assert_eq!(day("2027-02-28").plus(1), day("2027-03-01"));
        let mut walked = day("2024-01-01");
        for _ in 0..2_000 {
            let (y, m, d) = walked.parts();
            assert_eq!(Day::new(y, m, d), Some(walked));
            assert_eq!(walked.to_string().parse(), Ok(walked));
            walked = walked.plus(1);
        }
    }

    #[test]
    fn what_is_not_a_moment_is_refused() {
        for bad in [
            "2027-02-29",
            "2026-13-01",
            "2026-00-10",
            "2026-12-32",
            "2026-1-01",
            "26-12-16",
            "2026-12-16-1",
            "+026-12-16",
            "",
            "1999-01-01",
        ] {
            assert!(bad.parse::<Day>().is_err(), "{bad}");
        }
        for bad in ["24:00", "9:00", "09:60", "0900", "-9:00", ""] {
            assert!(bad.parse::<Time>().is_err(), "{bad}");
        }
        assert!("2026-12-16 09:00".parse::<At>().is_err());
    }

    #[test]
    fn minutes_go_over_midnight_both_ways() {
        let at: At = "2026-12-31T23:55".parse().unwrap();
        assert_eq!(at.plus(10).to_string(), "2027-01-01T00:05");
        assert_eq!(at.plus(10).plus(-10), at);
        assert_eq!(at.plus(-DAY_MINUTES).to_string(), "2026-12-30T23:55");
    }
}
