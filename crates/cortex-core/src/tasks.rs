//! Tasks and reminders (#307): what a task holds, when the island tells it,
//! how it repeats, and what each click does to it. The sentence it comes
//! from is `words`, the file it is kept in is `file`.

pub mod clock;
mod file;
pub mod words;

use clock::{At, Day, Time};
use serde::{Deserialize, Serialize};

/// How far before a task its reminder may come, in minutes: a week.
pub const MAX_LEAD: u16 = 7 * 24 * 60;
/// More than this is not a list any more, and the file is read at each change.
pub const MAX_TASKS: usize = 500;
/// The done ones kept, the last first; one more of the same day stays too.
const MAX_DONE: usize = 50;
/// A task as it is written in one go.
const MAX_TEXT: usize = 500;
const MAX_LINK: usize = 300;
/// The file's, read and written: what bounds a name, a description and the
/// steps, for what you wrote there by hand is never cut.
pub const MAX_BYTES: u64 = 2 * 1024 * 1024;
/// How many days the agenda shows.
const AGENDA: i64 = 7;

/// How much the island insists: once, until answered, or with a sound until answered.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Priority {
    #[default]
    Normal,
    Important,
    Urgent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Repeat {
    Daily,
    Weekdays,
    Weekly,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    pub text: String,
    pub done: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkKind {
    Pr,
    Plan,
    Session,
}

/// What it is tied to; the island opens it at a click, while it is in sight.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Link {
    pub kind: LinkKind,
    pub to: String,
    pub label: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Task {
    pub id: String,
    pub title: String,
    pub note: String,
    pub steps: Vec<Step>,
    pub links: Vec<Link>,
    pub priority: Priority,
    pub day: Option<Day>,
    pub time: Option<Time>,
    /// Minutes before it the island tells.
    pub lead: u16,
    pub repeat: Option<Repeat>,
    /// The day it was done.
    pub done: Option<Day>,
    /// Put off from the island: it tells again then.
    pub later: Option<At>,
    /// The start whose reminder was answered: another start tells again.
    pub told: Option<At>,
}

/// Where a task goes in the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum When {
    Late,
    Today,
    Tomorrow,
    Soon,
    None,
    Done,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Seen {
    #[serde(flatten)]
    pub task: Task,
    pub when: When,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Planned {
    pub day: Day,
    /// Its tasks, by their ids: the ones that repeat on each of their days.
    pub ids: Vec<String>,
}

/// What the island draws, at one moment.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct View {
    /// In the list's order: by when, then the most urgent, then the hour.
    pub tasks: Vec<Seen>,
    /// The reminders not answered yet, by their ids, the most urgent first.
    pub due: Vec<String>,
    pub agenda: Vec<Planned>,
    /// When any of it changes by itself.
    pub next: At,
    /// The task just written, and whether its hour had passed today.
    pub added: Option<Added>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Added {
    pub id: String,
    pub moved: bool,
}

/// What a click does.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Change {
    /// As it was written.
    Add {
        text: String,
    },
    /// The agenda's empty hour.
    AddAt {
        text: String,
        day: Day,
        time: Time,
    },
    /// Changed by hand in the open task.
    Edit {
        task: Task,
    },
    /// Its day, its hour or how it repeats, as written: "20/12 às 15h".
    When {
        id: String,
        text: String,
    },
    /// Undo: exactly as it was.
    Restore {
        task: Task,
    },
    Done {
        id: String,
        done: bool,
    },
    /// Put off by minutes.
    Later {
        id: String,
        minutes: u16,
    },
    Tomorrow {
        id: String,
    },
    /// The reminder was seen.
    Told {
        id: String,
    },
    Delete {
        id: String,
    },
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Tasks {
    pub tasks: Vec<Task>,
    /// Lines of the file that are no task: kept as they are, on top.
    other: Vec<String>,
}

const GONE: &str = "That task is no longer there.";

/// The first `max` characters.
fn first(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

/// One line, without control characters.
fn line(text: &str) -> String {
    let flat: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    flat.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Task {
    fn starts(&self) -> Option<At> {
        Some(At {
            day: self.day?,
            time: self.time?,
        })
    }

    /// When the island tells it; `None` once answered, and without an hour.
    fn alert(&self) -> Option<At> {
        let starts = self.starts().filter(|_| self.done.is_none())?;
        self.later
            .or_else(|| (self.told != Some(starts)).then(|| starts.plus(-i64::from(self.lead))))
    }

    /// The day it is for, once put off.
    fn on(&self) -> Option<Day> {
        self.later.map(|at| at.day).or(self.day)
    }

    fn when(&self, today: Day) -> When {
        match self.on() {
            _ if self.done.is_some() => When::Done,
            None => When::None,
            Some(day) if day < today => When::Late,
            Some(day) if day == today => When::Today,
            Some(day) if day == today.plus(1) => When::Tomorrow,
            Some(_) => When::Soon,
        }
    }

    /// Whether it repeats on `day`, after its own.
    fn repeats_on(&self, day: Day) -> bool {
        let (Some(from), Some(repeat)) = (self.day, self.repeat) else {
            return false;
        };
        day > from
            && match repeat {
                Repeat::Daily => true,
                Repeat::Weekdays => day.weekday() < 5,
                Repeat::Weekly => day.weekday() == from.weekday(),
            }
    }

    /// One that repeats is for its last day come, not for one it missed.
    fn roll(&mut self, today: Day) {
        if self.done.is_some() {
            return;
        }
        let last = (0..AGENDA)
            .map(|back| today.plus(-back))
            .find(|&day| self.repeats_on(day));
        let Some(day) = last else { return };
        // Put off past midnight, it is told first: "23:55, in 10 min".
        let comes = self
            .time
            .map(|time| At { day, time }.plus(-i64::from(self.lead)));
        let first = self
            .later
            .is_some_and(|later| later.day >= today && comes.is_some_and(|comes| later < comes));
        if !first {
            self.turn_to(day);
        }
    }

    /// Its next day: the steps start over.
    fn turn_to(&mut self, day: Day) {
        self.day = Some(day);
        self.later = None;
        for step in &mut self.steps {
            step.done = false;
        }
    }

    /// Set to a day and an hour just now: what has passed is not told, and
    /// a warning that would have come already comes when it starts.
    fn arm(&mut self, now: At) {
        self.later = None;
        self.told = self.starts().filter(|&starts| starts <= now);
        if self.told.is_none() && self.alert().is_some_and(|alert| alert <= now) {
            self.lead = 0;
        }
    }

    /// As the file can keep it; `None` without a name.
    fn checked(mut self) -> Option<Task> {
        self.title = line(&self.title);
        self.id = self
            .id
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .take(32)
            .collect();
        let note: String = self
            .note
            .chars()
            .filter(|&c| c == '\n' || c == '\t' || !c.is_control())
            .collect();
        self.note = note.trim_end().to_owned();
        for step in &mut self.steps {
            step.text = line(&step.text);
        }
        self.steps.retain(|step| !step.text.is_empty());
        for link in &mut self.links {
            link.to = first(&line(&link.to), MAX_LINK);
            link.label = first(&line(&link.label), 80);
        }
        self.links.retain(|link| !link.to.is_empty());
        self.lead = self.lead.min(MAX_LEAD);
        if self.day.is_none() {
            self.time = None;
            self.repeat = None;
        }
        (!self.title.is_empty()).then_some(self)
    }
}

impl Tasks {
    pub fn from_text(text: &str) -> Tasks {
        file::read(text)
    }

    pub fn to_text(&self) -> String {
        file::write(self)
    }

    fn at(&mut self, id: &str) -> Result<&mut Task, &'static str> {
        self.tasks.iter_mut().find(|t| t.id == id).ok_or(GONE)
    }

    /// An id no other has.
    fn new_id(&self, seed: u64) -> String {
        (seed..)
            .map(|n| format!("t{n:x}"))
            .find(|id| self.tasks.iter().all(|t| t.id != *id))
            .unwrap_or_default()
    }

    fn add(&mut self, task: Task, now: At, seed: u64) -> Result<String, &'static str> {
        if self.tasks.len() >= MAX_TASKS {
            return Err("There are too many tasks.");
        }
        let mut task = task.checked().ok_or("Write what the task is.")?;
        task.id = self.new_id(seed);
        task.arm(now);
        let id = task.id.clone();
        self.tasks.push(task);
        Ok(id)
    }

    /// `meeting` is how long before a meeting to tell, when the words do not say; `seed` makes its id.
    pub fn change(
        &mut self,
        change: Change,
        now: At,
        meeting: u16,
        seed: u64,
    ) -> Result<Option<Added>, &'static str> {
        self.roll(now.day);
        match change {
            Change::Add { text } => {
                let draft = words::read(&first(&text, MAX_TEXT), now);
                let moved = draft.moved;
                let id = self.add(draft.into_task(meeting), now, seed)?;
                return Ok(Some(Added { id, moved }));
            }
            Change::AddAt { text, day, time } => {
                let mut draft = words::read(&first(&text, MAX_TEXT), now);
                // The hour clicked; a day or an hour written wins.
                if draft.guessed || draft.day.is_none() {
                    draft.day = Some(day);
                }
                draft.time = draft.time.or(Some(time));
                let id = self.add(draft.into_task(meeting), now, seed)?;
                return Ok(Some(Added { id, moved: false }));
            }
            Change::Edit { mut task } => {
                if task.repeat.is_some() {
                    task.day = task.day.or(Some(now.day));
                }
                let mut task = task.checked().ok_or("Write what the task is.")?;
                let old = self.at(&task.id)?;
                (task.later, task.told, task.done) = (old.later, old.told, old.done);
                if (task.starts(), task.lead) != (old.starts(), old.lead) {
                    task.arm(now);
                }
                *old = task;
            }
            Change::When { id, text } => {
                let draft = words::read(&first(&text, MAX_TEXT), now);
                if draft.day.is_none() {
                    return Err("That is not a day or an hour.");
                }
                let task = self.at(&id)?;
                // An hour alone keeps the day to come it has.
                if !(draft.guessed && task.day.is_some_and(|day| day > now.day)) {
                    task.day = draft.day;
                }
                task.time = draft.time.or(task.time);
                task.repeat = draft.repeat.or(task.repeat);
                task.arm(now);
            }
            Change::Restore { task } => {
                let task = task.checked().ok_or(GONE)?;
                if let Ok(old) = self.at(&task.id) {
                    *old = task;
                } else if self.tasks.len() < MAX_TASKS && !task.id.is_empty() {
                    self.tasks.push(task);
                } else {
                    return Err(GONE);
                }
            }
            Change::Done { id, done } => {
                let task = self.at(&id)?;
                let from = task.day.map_or(now.day, |day| day.max(now.day));
                let next = (1..=AGENDA)
                    .map(|n| from.plus(n))
                    .find(|&day| task.repeats_on(day));
                match next.filter(|_| done) {
                    Some(day) => task.turn_to(day),
                    None => {
                        task.done = done.then_some(now.day);
                        task.later = None;
                        if !done {
                            task.arm(now);
                        }
                    }
                }
            }
            Change::Later { id, minutes } => {
                let task = self.at(&id)?;
                if task.starts().is_some() && task.done.is_none() {
                    task.later = Some(now.plus(i64::from(minutes.clamp(1, MAX_LEAD))));
                }
            }
            Change::Tomorrow { id } => {
                let task = self.at(&id)?;
                let tomorrow = now.day.plus(1);
                if task.repeat.is_some() {
                    // It keeps its days: only this time goes.
                    task.later = Some(At {
                        day: tomorrow,
                        time: task.time.unwrap_or(Time::MIDNIGHT),
                    });
                } else {
                    task.day = Some(tomorrow);
                    task.arm(now);
                }
            }
            Change::Told { id } => {
                let task = self.at(&id)?;
                task.told = task.starts();
                task.later = None;
            }
            Change::Delete { id } => {
                let before = self.tasks.len();
                self.tasks.retain(|t| t.id != id);
                if self.tasks.len() == before {
                    return Err(GONE);
                }
            }
        }
        Ok(None)
    }

    fn roll(&mut self, today: Day) {
        for task in &mut self.tasks {
            task.roll(today);
        }
        // The done ones, the last first: the rest goes.
        let mut done: Vec<Day> = self.tasks.iter().filter_map(|t| t.done).collect();
        done.sort_unstable_by(|a, b| b.cmp(a));
        if let Some(&last) = done.get(MAX_DONE - 1) {
            self.tasks.retain(|t| t.done.is_none_or(|day| day >= last));
        }
    }

    pub fn view(&self, now: At, added: Option<Added>) -> View {
        let mut all = self.clone();
        all.roll(now.day);
        let order = |t: &Task| (std::cmp::Reverse(t.priority), t.time.is_none(), t.time);
        let mut tasks: Vec<Seen> = all
            .tasks
            .into_iter()
            .map(|task| Seen {
                when: task.when(now.day),
                task,
            })
            .collect();
        tasks.sort_by_key(|s| {
            let late = s.task.done.map(std::cmp::Reverse);
            // Days apart only where the group has several.
            let day = (s.when == When::Soon).then(|| s.task.on()).flatten();
            (s.when, late, day, order(&s.task))
        });
        let mut due: Vec<(&Task, At)> = tasks
            .iter()
            .filter_map(|s| Some((&s.task, s.task.alert()?)))
            // A normal one is told on its day only: after, it waits in the list, as late.
            .filter(|(t, at)| {
                let today = at.day == now.day || t.on() == Some(now.day);
                *at <= now && (t.priority > Priority::Normal || today)
            })
            .collect();
        due.sort_by_key(|(t, at)| (std::cmp::Reverse(t.priority), *at));
        let due = due.into_iter().map(|(t, _)| t.id.clone()).collect();
        let midnight = At {
            day: now.day.plus(1),
            time: Time::MIDNIGHT,
        };
        let next = tasks
            .iter()
            .filter_map(|s| s.task.alert())
            .filter(|&at| at > now)
            .fold(midnight, At::min);
        let agenda = (0..AGENDA)
            .map(|n| {
                let day = now.day.plus(n);
                Planned {
                    day,
                    ids: tasks
                        .iter()
                        .filter(|s| s.when != When::Done)
                        .filter(|s| s.task.on() == Some(day) || s.task.repeats_on(day))
                        .map(|s| s.task.id.clone())
                        .collect(),
                }
            })
            .collect();
        View {
            tasks,
            due,
            agenda,
            next,
            added,
        }
    }
}

impl words::Draft {
    fn into_task(self, meeting: u16) -> Task {
        let lead = self.lead.unwrap_or_else(|| {
            if words::is_meeting(&self.title) {
                meeting
            } else {
                0
            }
        });
        Task {
            title: self.title,
            priority: self.priority,
            day: self.day,
            time: self.time,
            lead,
            repeat: self.repeat,
            ..Task::default()
        }
    }
}

/// How long before a meeting the island tells, as Settings offers it.
pub const MEETING_LEADS: [u16; 3] = [0, 10, 30];
/// Every how many minutes an urgent reminder sounds again.
pub const URGENT_AGAIN: [u8; 3] = [5, 10, 15];

#[cfg(test)]
mod tests;
