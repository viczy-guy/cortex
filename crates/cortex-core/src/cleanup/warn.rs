//! When Cleanup tells you by itself (#312): memory short, disk almost full,
//! something an agent left running. Each has its switch; the app looks once a
//! minute and says here what it saw. One goes by itself once it is over.

use super::memory::Pressure;
use super::programs::Left;
use crate::prefs::Prefs;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// "Almost full" is less than this free, in GB as the Finder counts them.
pub const DISK_UNDER: [u8; 3] = [10, 20, 50];
const DISK_UNDER_GB: u8 = 20;
const GB: u64 = 1_000_000_000;
const MINUTE_MS: u64 = 60_000;
/// The Mac says it lacks memory for this long without a break.
const SHORT_MS: u64 = 2 * MINUTE_MS;
/// Not looked at for this long (the computer slept): what was counted starts over.
const GAP_MS: u64 = 3 * MINUTE_MS;
/// Told again no sooner than this.
const MEMORY_AGAIN_MS: u64 = 60 * MINUTE_MS;
const DISK_AGAIN_MS: u64 = 24 * 60 * MINUTE_MS;
/// Its conversation over for this long, what an agent left is told.
const LEFT_MS: u64 = 60 * MINUTE_MS;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum About {
    Memory,
    Disk,
    Left,
}

/// What you chose in Settings, and when the disk was last told of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choices {
    pub memory: bool,
    pub disk: bool,
    pub left: bool,
    pub disk_under: u8,
    pub disk_told: Option<u64>,
}

impl From<&Prefs> for Choices {
    fn from(prefs: &Prefs) -> Self {
        Self {
            memory: prefs.warn_memory.unwrap_or(true),
            disk: prefs.warn_disk.unwrap_or(true),
            left: prefs.warn_left.unwrap_or(false),
            disk_under: prefs.warn_disk_under.unwrap_or(DISK_UNDER_GB),
            disk_told: prefs.disk_told,
        }
    }
}

/// What was looked at now; none: not this time.
#[derive(Default)]
pub struct Seen<'a> {
    pub pressure: Option<Pressure>,
    /// Bytes free on your disk.
    pub free: Option<u64>,
    pub left: Option<&'a [Left]>,
}

/// What stands now.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Warnings {
    pub memory: bool,
    pub disk: bool,
    /// What agents left running, the process of each.
    pub left: Vec<u32>,
}

impl Warnings {
    pub fn any(&self) -> bool {
        self.memory || self.disk || !self.left.is_empty()
    }
}

#[derive(Debug, Default)]
pub struct Watch {
    on: Warnings,
    short_since: Option<u64>,
    /// When the memory was last looked at, and last told of.
    looked: u64,
    memory_told: Option<u64>,
    /// What runs with its conversation over, and since when Ferlo sees it so.
    over: HashMap<(u32, String), u64>,
    put_away: HashSet<(u32, String)>,
}

/// Never told, long enough ago, or by a clock that was ahead.
fn again(told: Option<u64>, now_ms: u64, every: u64) -> bool {
    told.is_none_or(|at| now_ms < at || now_ms - at >= every)
}

impl Watch {
    pub fn on(&self) -> &Warnings {
        &self.on
    }

    pub fn look(&mut self, choices: &Choices, seen: Seen, now_ms: u64) {
        if !choices.memory {
            self.short_since = None;
            self.on.memory = false;
        } else if let Some(pressure) = seen.pressure {
            // "High", the Activity Monitor's yellow, is how a busy Mac spends its day.
            let short = pressure == Pressure::Critical;
            // Or the clock went back.
            let slept = now_ms
                .checked_sub(self.looked)
                .is_none_or(|gap| gap > GAP_MS);
            let since = self.short_since.filter(|_| !slept).unwrap_or(now_ms);
            self.looked = now_ms;
            self.short_since = short.then_some(since);
            let long = short && now_ms.saturating_sub(since) >= SHORT_MS;
            if !short {
                self.on.memory = false;
            } else if long && again(self.memory_told, now_ms, MEMORY_AGAIN_MS) {
                self.on.memory = true;
                self.memory_told = Some(now_ms);
            }
        }
        if !choices.disk {
            self.on.disk = false;
        } else if let Some(free) = seen.free {
            let low = free < u64::from(choices.disk_under) * GB;
            self.on.disk = low && (self.on.disk || again(choices.disk_told, now_ms, DISK_AGAIN_MS));
        }
        if !choices.left {
            self.over.clear();
            self.on.left.clear();
        } else if let Some(left) = seen.left {
            let over: Vec<_> = left
                .iter()
                .filter(|one| !one.open)
                .map(|one| (one.pid, one.name.clone()))
                .collect();
            self.over.retain(|one, _| over.contains(one));
            self.put_away.retain(|one| over.contains(one));
            for one in &over {
                let since = self.over.entry(one.clone()).or_insert(now_ms);
                *since = now_ms.min(*since);
            }
            self.on.left = over
                .into_iter()
                .filter(|one| !self.put_away.contains(one))
                .filter(|one| now_ms.saturating_sub(self.over[one]) >= LEFT_MS)
                .map(|(pid, _)| pid)
                .collect();
        }
    }

    /// You put it away: it counts as told now (the disk's, `Choices` keeps).
    pub fn done(&mut self, about: About, now_ms: u64) {
        match about {
            About::Memory => {
                self.on.memory = false;
                self.memory_told = Some(now_ms);
            }
            About::Disk => self.on.disk = false,
            About::Left => {
                let told = std::mem::take(&mut self.on.left);
                let told = self.over.keys().filter(|(pid, _)| told.contains(pid));
                self.put_away.extend(told.cloned());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transcripts::Agent;

    const NOW: u64 = 1_800_000_000_000;
    const FACTORY: Choices = Choices {
        memory: true,
        disk: true,
        left: false,
        disk_under: 20,
        disk_told: None,
    };

    fn press(pressure: Pressure) -> Seen<'static> {
        Seen {
            pressure: Some(pressure),
            ..Seen::default()
        }
    }
    fn free(gb: u64) -> Seen<'static> {
        Seen {
            free: Some(gb * GB),
            ..Seen::default()
        }
    }
    fn at(minute: u64) -> u64 {
        NOW + minute * MINUTE_MS
    }

    #[test]
    fn the_factory_tells_of_memory_and_disk_and_not_of_what_agents_left() {
        assert_eq!(Choices::from(&Prefs::default()), FACTORY);
    }

    #[test]
    fn memory_is_told_after_two_minutes_short_and_goes_by_itself() {
        let mut watch = Watch::default();
        for (minute, on) in [(0, false), (1, false), (2, true), (3, true)] {
            watch.look(&FACTORY, press(Pressure::Critical), at(minute));
            assert_eq!(watch.on().memory, on, "minute {minute}");
        }
        watch.look(&FACTORY, press(Pressure::High), at(4));
        assert!(!watch.on().memory);
    }

    #[test]
    fn a_busy_mac_in_yellow_or_a_moment_in_red_tells_nothing() {
        let mut watch = Watch::default();
        for minute in 0..30 {
            watch.look(&FACTORY, press(Pressure::High), at(minute));
            assert!(!watch.on().memory);
        }
        for minute in 30..60 {
            let pressure = [Pressure::Critical, Pressure::Normal][minute as usize % 2];
            watch.look(&FACTORY, press(pressure), at(minute));
            assert!(!watch.on().memory);
        }
    }

    #[test]
    fn a_computer_that_slept_counts_from_the_start() {
        let mut watch = Watch::default();
        watch.look(&FACTORY, press(Pressure::Critical), at(0));
        watch.look(&FACTORY, press(Pressure::Critical), at(600));
        assert!(!watch.on().memory);
        watch.look(&FACTORY, press(Pressure::Critical), at(602));
        assert!(watch.on().memory);
    }

    #[test]
    fn a_clock_set_back_delays_nothing() {
        let on = Choices {
            left: true,
            ..FACTORY
        };
        let mut watch = Watch::default();
        let over = [left(7, false)];
        for minute in [600, 0, 1, 2, 60] {
            watch.look(&on, press(Pressure::Critical), at(minute));
            let seen = Seen {
                left: Some(&over),
                ..Seen::default()
            };
            watch.look(&on, seen, at(minute));
            assert_eq!(watch.on().memory, (2..=60).contains(&minute));
        }
        assert_eq!(watch.on().left, [7]);
    }

    #[test]
    fn memory_put_away_comes_back_no_sooner_than_an_hour() {
        let mut watch = Watch::default();
        let short = |from: u64, to: u64, watch: &mut Watch| {
            for minute in from..=to {
                watch.look(&FACTORY, press(Pressure::Critical), at(minute));
            }
        };
        short(0, 3, &mut watch);
        watch.done(About::Memory, at(3));
        short(4, 62, &mut watch);
        assert!(!watch.on().memory);
        short(63, 63, &mut watch);
        assert!(watch.on().memory);
    }

    #[test]
    fn the_disk_is_told_once_a_day_at_most() {
        let mut watch = Watch::default();
        watch.look(&FACTORY, free(20), NOW);
        assert!(!watch.on().disk, "not under 20 yet");
        watch.look(&FACTORY, free(19), NOW);
        assert!(watch.on().disk);
        let told = Choices {
            disk_told: Some(NOW),
            ..FACTORY
        };
        watch.look(&told, free(18), at(1));
        assert!(watch.on().disk, "it stands until it is over");
        watch.look(&told, free(40), at(2));
        assert!(!watch.on().disk);
        for minute in [3, 24 * 60 - 1] {
            watch.look(&told, free(5), at(minute));
            assert!(!watch.on().disk);
        }
        watch.look(&told, free(5), at(24 * 60));
        assert!(watch.on().disk);
        // Ferlo opened again the same day; a clock that was ahead.
        let mut new = Watch::default();
        new.look(&told, free(5), at(5));
        assert!(!new.on().disk);
        new.look(&told, free(5), NOW - 1);
        assert!(new.on().disk);
    }

    fn left(pid: u32, open: bool) -> Left {
        Left {
            pid,
            age_secs: 90_000,
            name: "npm run dev".into(),
            agent: Agent::Claude,
            open,
            all: vec![pid],
        }
    }

    #[test]
    fn what_an_agent_left_is_told_an_hour_after_its_conversation() {
        let on = Choices {
            left: true,
            ..FACTORY
        };
        let see = |watch: &mut Watch, choices: &Choices, left: &[Left], minute| {
            let left = Some(left);
            let seen = Seen {
                left,
                ..Seen::default()
            };
            watch.look(choices, seen, at(minute));
            watch.on().left.clone()
        };
        let mut watch = Watch::default();
        // Old as it is, the hour is of its conversation.
        assert!(see(&mut watch, &on, &[left(7, true)], 0).is_empty());
        assert!(see(&mut watch, &on, &[left(7, false)], 5).is_empty());
        assert_eq!(see(&mut watch, &on, &[left(7, false)], 65), [7]);
        watch.done(About::Left, at(66));
        assert!(see(&mut watch, &on, &[left(7, false)], 200).is_empty());
        // Another one is told all the same; one stopped is not.
        see(&mut watch, &on, &[left(7, false), left(8, false)], 201);
        assert_eq!(
            see(&mut watch, &on, &[left(7, false), left(8, false)], 261),
            [8]
        );
        assert!(see(&mut watch, &on, &[], 262).is_empty());
        assert!(see(&mut watch, &FACTORY, &[left(9, false)], 999).is_empty());
    }

    #[test]
    fn what_is_turned_off_goes_at_once() {
        let mut watch = Watch::default();
        watch.look(&FACTORY, free(1), NOW);
        watch.look(&FACTORY, press(Pressure::Critical), at(0));
        watch.look(&FACTORY, press(Pressure::Critical), at(2));
        assert!(watch.on().memory && watch.on().disk);
        let off = Choices {
            memory: false,
            disk: false,
            ..FACTORY
        };
        watch.look(&off, Seen::default(), at(2));
        assert!(!watch.on().any());
    }
}
