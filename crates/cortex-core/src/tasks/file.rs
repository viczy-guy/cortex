//! `Tarefas.md`: one line a task, as Obsidian's Tasks writes it, with what
//! it is and its steps indented under it, so the file reads and changes by
//! hand. What only Ferlo needs goes in a comment Obsidian does not show.

use super::{Link, Priority, Repeat, Step, Task, Tasks, MAX_TASKS};
use crate::tasks::clock::At;
use serde::{Deserialize, Serialize};
use std::hash::{DefaultHasher, Hash, Hasher};

const TITLE: &str = "# Tarefas";
const META: &str = "%% ferlo ";

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Meta {
    id: String,
    #[serde(skip_serializing_if = "is_zero")]
    lead: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    later: Option<At>,
    #[serde(skip_serializing_if = "Option::is_none")]
    told: Option<At>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    links: Vec<Link>,
}

fn is_zero(n: &u16) -> bool {
    *n == 0
}

const REPEATS: [(Repeat, &str); 3] = [
    (Repeat::Daily, "every day"),
    (Repeat::Weekdays, "every weekday"),
    (Repeat::Weekly, "every week"),
];

pub fn write(tasks: &Tasks) -> String {
    let mut out = String::new();
    if tasks.other.is_empty() {
        out += TITLE;
        out += "\n\n";
    }
    for line in &tasks.other {
        out += line;
        out.push('\n');
    }
    for task in &tasks.tasks {
        out += if task.done.is_some() {
            "- [x] "
        } else {
            "- [ ] "
        };
        out += &task.title;
        if let Some(time) = task.time {
            out += &format!(" ⏰ {time}");
        }
        out += match task.priority {
            Priority::Normal => "",
            Priority::Important => " ⏫",
            Priority::Urgent => " 🔺",
        };
        if let Some((_, words)) = REPEATS.iter().find(|(r, _)| Some(*r) == task.repeat) {
            out += &format!(" 🔁 {words}");
        }
        if let Some(day) = task.day {
            out += &format!(" 📅 {day}");
        }
        if let Some(day) = task.done {
            out += &format!(" ✅ {day}");
        }
        out.push('\n');
        // Quoted: a line of it never reads as a step.
        for line in task.note.lines() {
            out += format!("  > {line}").trim_end();
            out.push('\n');
        }
        for step in &task.steps {
            out += &format!(
                "  - [{}] {}\n",
                if step.done { 'x' } else { ' ' },
                step.text
            );
        }
        let meta = Meta {
            id: task.id.clone(),
            lead: task.lead,
            later: task.later,
            told: task.told,
            links: task.links.clone(),
        };
        let meta = serde_json::to_string(&meta).unwrap_or_default();
        // "%%" would end the comment.
        out += &format!("  {META}{} %%\n", meta.replace("%%", "%\\u0025"));
    }
    out
}

/// "- [ ] text" or "- [x] text"; "-" is called off, any other mark is still to do.
fn checkbox(line: &str) -> Option<(bool, &str)> {
    let rest = line
        .strip_prefix("- [")
        .or_else(|| line.strip_prefix("* ["))?;
    let mark = rest.chars().next()?;
    let text = rest[mark.len_utf8()..].strip_prefix("] ")?;
    Some((['x', 'X', '-'].contains(&mark), text.trim()))
}

/// The line's signs, from its end back, and the name they leave.
fn title(all: &str, checked: bool) -> Task {
    let mut task = Task::default();
    let mut text = all.trim_end();
    let mut done = None;
    while let Some(at) = text.rfind(['⏰', '⏫', '🔺', '🔁', '📅', '✅']) {
        let (before, sign) = text.split_at(at);
        let mark = sign.chars().next().unwrap_or_default();
        // An emoji may carry its variation mark.
        let value = sign[mark.len_utf8()..]
            .trim_start_matches('\u{fe0f}')
            .trim();
        let read = match mark {
            '⏰' => value.parse().map(|time| task.time = Some(time)).is_ok(),
            '📅' => value.parse().map(|day| task.day = Some(day)).is_ok(),
            '✅' => value.parse().map(|day| done = Some(day)).is_ok(),
            '🔁' => REPEATS
                .iter()
                .find(|(_, words)| *words == value)
                .map(|(repeat, _)| task.repeat = Some(*repeat))
                .is_some(),
            _ if value.is_empty() => {
                task.priority = if mark == '🔺' {
                    Priority::Urgent
                } else {
                    Priority::Important
                };
                true
            }
            _ => false,
        };
        if !read {
            break;
        }
        text = before.trim_end();
    }
    let no_day = task.day.is_none() && (task.time.is_some() || task.repeat.is_some());
    if text.is_empty() || no_day {
        // Signs alone, or an hour of no day: they stay in its name, as written.
        (task, text) = (Task::default(), all.trim());
    }
    if checked {
        // Checked by hand, without its day: as if done when it was due.
        task.done = done.or(task.day).or_else(|| "2000-01-01".parse().ok());
    }
    task.title = text.to_owned();
    task
}

pub fn read(text: &str) -> Tasks {
    let mut tasks = Tasks::default();
    // Whether the lines indented come under a task.
    let mut under = false;
    for raw in text.lines() {
        let indented = raw.starts_with([' ', '\t']);
        let line = raw.trim();
        let task = tasks.tasks.last_mut().filter(|_| under && indented);
        if let Some(task) = task {
            if let Some(meta) = line.strip_prefix(META).and_then(|m| m.strip_suffix("%%")) {
                if let Ok(meta) = serde_json::from_str::<Meta>(meta) {
                    task.id = meta.id;
                    task.lead = meta.lead;
                    task.later = meta.later;
                    task.told = meta.told;
                    task.links = meta.links;
                }
            } else if let Some((done, text)) = checkbox(line) {
                let text = text.to_owned();
                task.steps.push(Step { text, done });
            } else if !line.is_empty() {
                let note = line.strip_prefix('>').unwrap_or(line);
                let note = note.strip_prefix(' ').unwrap_or(note);
                if !task.note.is_empty() || !note.is_empty() {
                    task.note += note;
                    task.note.push('\n');
                }
            }
        } else if let Some((done, text)) = checkbox(line).filter(|_| tasks.tasks.len() < MAX_TASKS)
        {
            tasks.tasks.push(title(text, done));
            under = true;
        } else if !(line.is_empty() && under) {
            tasks.other.push(raw.trim_end().to_owned());
            under = false;
        }
    }
    let read = std::mem::take(&mut tasks.tasks);
    for task in read {
        if let Some(mut task) = task.checked() {
            // Written by hand, or copied with its comment: an id of its own, the
            // same at each reading though other lines come before it.
            if task.id.is_empty() || tasks.tasks.iter().any(|t| t.id == task.id) {
                let mut hash = DefaultHasher::new();
                task.title.hash(&mut hash);
                task.id = format!("h{:x}", hash.finish());
                while tasks.tasks.iter().any(|t| t.id == task.id) {
                    task.id.push('x');
                }
            }
            tasks.tasks.push(task);
        }
    }
    tasks
}
