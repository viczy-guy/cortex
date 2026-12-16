use super::*;

/// A Wednesday.
const NOW: &str = "2026-12-16T15:00";

fn at(text: &str) -> At {
    text.parse().unwrap()
}

struct Kit(Tasks, u64);

impl Kit {
    fn new() -> Kit {
        Kit(Tasks::default(), 1)
    }
    /// Does it, then goes through the file as the app does.
    fn go(&mut self, change: Change, now: &str) -> Result<Option<Added>, &'static str> {
        self.1 += 1;
        let done = self.0.change(change, at(now), 10, self.1);
        let read = Tasks::from_text(&self.0.to_text());
        assert_eq!(read.tasks, self.0.tasks);
        self.0 = read;
        done
    }
    fn add(&mut self, text: &str, now: &str) -> String {
        let text = text.to_owned();
        self.go(Change::Add { text }, now).unwrap().unwrap().id
    }
    /// The reminders standing, by their ids.
    fn due(&self, now: &str) -> String {
        self.0.view(at(now), None).due.join(" ")
    }
    fn task(&self, id: &str) -> Task {
        self.0.tasks.iter().find(|t| t.id == id).unwrap().clone()
    }
    fn when(&self, id: &str, now: &str) -> When {
        let view = self.0.view(at(now), None);
        view.tasks.iter().find(|s| s.task.id == id).unwrap().when
    }
}

#[test]
fn a_meeting_is_told_before_it_starts_and_once_answered_no_more() {
    let mut kit = Kit::new();
    let id = kit.add("reunião às 18 com o João", NOW);
    assert_eq!(kit.task(&id).lead, 10);
    assert_eq!(kit.0.view(at(NOW), None).next, at("2026-12-16T17:50"));
    assert!(kit.due("2026-12-16T17:49").is_empty());
    assert_eq!(kit.due("2026-12-16T17:50"), id);
    kit.go(Change::Told { id: id.clone() }, "2026-12-16T17:51")
        .unwrap();
    assert!(kit.due("2026-12-16T18:00").is_empty());
    // Moved to another hour, it tells again.
    let mut task = kit.task(&id);
    task.time = Some("19:00".parse().unwrap());
    kit.go(Change::Edit { task }, "2026-12-16T18:00").unwrap();
    assert_eq!(kit.due("2026-12-16T18:50"), id);
}

#[test]
fn a_meeting_about_to_start_is_told_when_it_starts_and_a_past_one_never() {
    let mut kit = Kit::new();
    let soon = kit.add("reunião em 5 min", NOW);
    assert_eq!(kit.task(&soon).lead, 0);
    let past = kit.add("reunião hoje às 14h", NOW);
    assert!(kit.due(NOW).is_empty());
    assert_eq!(kit.due("2026-12-16T15:05"), soon);
    assert_eq!(kit.when(&past, NOW), When::Today);
}

#[test]
fn put_off_it_comes_back_then_and_tomorrow_moves_its_day() {
    let mut kit = Kit::new();
    let id = kit.add("ligar para o banco às 16h", NOW);
    let later = |minutes| Change::Later {
        id: id.clone(),
        minutes,
    };
    kit.go(later(10), "2026-12-16T16:02").unwrap();
    assert!(kit.due("2026-12-16T16:11").is_empty());
    assert_eq!(kit.due("2026-12-16T16:12"), id);
    kit.go(Change::Tomorrow { id: id.clone() }, "2026-12-16T16:13")
        .unwrap();
    assert!(kit.due("2026-12-16T23:00").is_empty());
    assert_eq!(kit.when(&id, NOW), When::Tomorrow);
    assert_eq!(kit.due("2026-12-17T16:00"), id);
}

#[test]
fn the_most_urgent_comes_first_and_a_normal_one_is_told_on_its_day_only() {
    let mut kit = Kit::new();
    let normal = kit.add("regar às 16h", NOW);
    let important = kit.add("enviar a ata às 17h, importante", NOW);
    let urgent = kit.add("renovar o certificado às 18h, urgente", NOW);
    let all = [&urgent, &important, &normal].map(String::as_str).join(" ");
    assert_eq!(kit.due("2026-12-16T19:00"), all);
    assert_eq!(kit.due("2026-12-17T08:00"), format!("{urgent} {important}"));
    assert_eq!(kit.when(&normal, "2026-12-17T08:00"), When::Late);
}

#[test]
fn one_that_repeats_goes_to_its_next_day_once_done_or_missed() {
    let mut kit = Kit::new();
    let id = kit.add("bater o ponto dias úteis às 18h", "2026-12-18T15:00");
    let mut task = kit.task(&id);
    task.steps = vec![Step {
        text: "Abrir o site".into(),
        done: true,
    }];
    kit.go(Change::Edit { task }, "2026-12-18T15:00").unwrap();
    // Done on Friday: Monday, with its steps to do again.
    kit.go(
        Change::Done {
            id: id.clone(),
            done: true,
        },
        "2026-12-18T18:01",
    )
    .unwrap();
    assert_eq!(kit.task(&id).day, "2026-12-21".parse().ok());
    assert!(!kit.task(&id).steps[0].done);
    assert!(kit.due("2026-12-18T18:02").is_empty());
    // Missed on Monday and Tuesday, it is Wednesday's.
    assert_eq!(kit.when(&id, "2026-12-23T09:00"), When::Today);
    assert!(kit.due("2026-12-23T09:00").is_empty());
    assert_eq!(kit.due("2026-12-23T18:00"), id);
    // Put off to tomorrow, its days stay: on Thursday it is Thursday's.
    kit.go(Change::Tomorrow { id: id.clone() }, "2026-12-23T18:01")
        .unwrap();
    assert_eq!(kit.when(&id, "2026-12-23T18:02"), When::Tomorrow);
    assert_eq!(kit.due("2026-12-24T18:00"), id);

    // On the agenda, each of its days; the weekly one, its own.
    let weekly = kit.add("toda segunda às 10 retro", "2026-12-23T18:02");
    let days = |id: &String| -> Vec<String> {
        let view = kit.0.view(at("2026-12-23T18:02"), None);
        let on = view.agenda.into_iter().filter(|p| p.ids.contains(id));
        on.map(|p| p.day.to_string()[8..].to_owned()).collect()
    };
    assert_eq!(days(&id), ["24", "25", "28", "29"]);
    assert_eq!(days(&weekly), ["28"]);
}

#[test]
fn undo_puts_back_exactly_what_was_there() {
    let mut kit = Kit::new();
    let id = kit.add("tomar remédio todo dia às 22h", NOW);
    let before = kit.task(&id);
    kit.go(
        Change::Done {
            id: id.clone(),
            done: true,
        },
        NOW,
    )
    .unwrap();
    assert_ne!(kit.task(&id), before);
    kit.go(
        Change::Restore {
            task: before.clone(),
        },
        NOW,
    )
    .unwrap();
    assert_eq!(kit.task(&id), before);
    kit.go(Change::Delete { id: id.clone() }, NOW).unwrap();
    assert_eq!(kit.go(Change::Told { id: id.clone() }, NOW), Err(GONE));
    kit.go(
        Change::Restore {
            task: before.clone(),
        },
        NOW,
    )
    .unwrap();
    assert_eq!(kit.task(&id), before);
}

#[test]
fn done_by_mistake_it_is_to_do_again_without_telling_what_passed() {
    let mut kit = Kit::new();
    let id = kit.add("enviar a ata às 16h, importante", NOW);
    let done = |done| Change::Done {
        id: id.clone(),
        done,
    };
    kit.go(done(true), "2026-12-16T16:05").unwrap();
    assert_eq!(kit.when(&id, NOW), When::Done);
    assert!(kit.due("2026-12-16T16:06").is_empty());
    kit.go(done(false), "2026-12-16T16:06").unwrap();
    assert!(kit.due("2026-12-16T16:07").is_empty());
    assert_eq!(kit.when(&id, NOW), When::Today);
}

#[test]
fn a_day_or_an_hour_written_in_the_open_task_changes_only_that() {
    let mut kit = Kit::new();
    let id = kit.add("revisar o contrato sexta às 10h, importante", NOW);
    let mut set = |text: &str| {
        let (id, text) = (id.clone(), text.to_owned());
        kit.go(
            Change::When {
                id: id.clone(),
                text,
            },
            NOW,
        )?;
        let task = kit.task(&id);
        assert_eq!(
            (task.title.as_str(), task.priority),
            ("Revisar o contrato", Priority::Important)
        );
        Ok::<_, &str>(task.starts().unwrap().to_string())
    };
    assert_eq!(set("15h30"), Ok("2026-12-18T15:30".into()));
    assert_eq!(set("20/12"), Ok("2026-12-20T15:30".into()));
    // For today, an hour gone is tomorrow's.
    assert_eq!(set("hoje"), Ok("2026-12-16T15:30".into()));
    assert_eq!(set("8h"), Ok("2026-12-17T08:00".into()));
    assert_eq!(set("toda segunda às 9h"), Ok("2026-12-21T09:00".into()));
    assert!(set("banana").is_err());
    assert_eq!(kit.task(&id).repeat, Some(Repeat::Weekly));
}

#[test]
fn what_was_written_by_hand_is_never_cut_nor_lost() {
    let long = "palavra ".repeat(900).trim().to_owned();
    let steps: String = (0..40).map(|n| format!("  - [ ] passo {n}\n")).collect();
    let others: String = (0..300).map(|n| format!("linha {n}\n")).collect();
    let done: String = (0..60).map(|n| format!("- [x] velha {n}\n")).collect();
    let text = format!(
        "{others}- [ ] {long}\n  > {long}\n{steps}- [/] começada\n- [ ] 📅 2026-12-20\n- [ ] sem dia ⏰ 18:00 🔺\n{done}"
    );
    let mut tasks = Tasks::from_text(&text);
    let ids: Vec<_> = tasks.tasks.iter().map(|t| t.id.clone()).collect();
    tasks
        .change(
            Change::Add {
                text: "outra".into(),
            },
            at(NOW),
            10,
            1,
        )
        .unwrap();
    let again = Tasks::from_text(&tasks.to_text());
    assert_eq!(again, tasks);
    assert_eq!(again.other.len(), 300);
    assert_eq!(again.tasks.len(), 65);
    assert_eq!(
        (&again.tasks[0].title, again.tasks[0].steps.len()),
        (&long, 40)
    );
    assert_eq!(again.tasks[0].note, long);
    assert_eq!(
        (again.tasks[1].title.as_str(), again.tasks[1].done),
        ("começada", None)
    );
    assert_eq!(again.tasks[2].title, "📅 2026-12-20");
    assert_eq!(again.tasks[3].title, "sem dia ⏰ 18:00 🔺");
    // A line written above moves no id.
    let moved = Tasks::from_text(&format!("- [ ] nova\n{text}"));
    assert_eq!(
        moved.tasks[1..]
            .iter()
            .map(|t| t.id.clone())
            .collect::<Vec<_>>(),
        ids
    );
}

#[test]
fn one_that_repeats_put_off_to_tomorrow_keeps_its_day_of_the_week() {
    let mut kit = Kit::new();
    let id = kit.add("toda quarta regar as plantas", NOW);
    kit.go(Change::Tomorrow { id: id.clone() }, NOW).unwrap();
    let task = kit.task(&id);
    assert_eq!(task.day.unwrap().to_string(), "2026-12-16");
    assert_eq!(task.on().unwrap().to_string(), "2026-12-17");
}

#[test]
fn around_midnight_nothing_is_lost() {
    let mut kit = Kit::new();
    let later = |id: &str| Change::Later {
        id: id.to_owned(),
        minutes: 10,
    };
    // Put off past midnight, one of every day is told before its next time.
    let id = kit.add("todo dia às 23h55 fechar o caixa, importante", NOW);
    assert_eq!(kit.due("2026-12-16T23:55"), id);
    kit.go(later(&id), "2026-12-16T23:55").unwrap();
    assert_eq!(kit.due("2026-12-17T00:04"), "");
    assert_eq!(kit.due("2026-12-17T00:05"), id);
    let done = Change::Done {
        id: id.clone(),
        done: true,
    };
    kit.go(done, "2026-12-17T00:06").unwrap();
    assert_eq!(kit.task(&id).day.unwrap().to_string(), "2026-12-18");
    // Never answered: the next day it is for its own time again.
    kit.go(later(&id), "2026-12-18T23:55").unwrap();
    assert_eq!(kit.due("2026-12-20T12:00"), "");
    assert_eq!(kit.due("2026-12-20T23:55"), id);
    kit.go(Change::Delete { id }, NOW).unwrap();
    // Told the day before, seen on its own.
    let id = kit.add("reunião dia 18 às 0h05", NOW);
    assert_eq!(kit.due("2026-12-17T23:55"), id);
    assert_eq!(kit.due("2026-12-18T00:01"), id);
    assert_eq!(kit.due("2026-12-19T00:01"), "");
}

#[test]
fn an_empty_hour_of_the_agenda_sets_the_day_and_the_hour_unless_written() {
    let mut kit = Kit::new();
    let mut put = |text: &str| {
        let change = Change::AddAt {
            text: text.into(),
            day: "2026-12-18".parse().unwrap(),
            time: "11:00".parse().unwrap(),
        };
        let id = kit.go(change, NOW).unwrap().unwrap().id;
        kit.task(&id).starts().unwrap().to_string()
    };
    assert_eq!(put("almoço com a Ana"), "2026-12-18T11:00");
    assert_eq!(put("almoço com a Ana às 12h30"), "2026-12-18T12:30");
    assert_eq!(put("almoço amanhã às 12h"), "2026-12-17T12:00");
}

#[test]
fn the_file_reads_as_obsidian_writes_it_and_keeps_what_is_not_a_task() {
    let text = "---\ntags: casa\n---\n# Minhas coisas\n\n- [ ] Renovar o certificado ⏰ 18:00 🔺 🔁 every week 📅 2026-12-15\n  Vence no dia 20.\n\tFalta trocar.\n  - [x] Pedir\n  - [ ] Trocar\n- [x] Ler ✅ 2026-12-10\n* [ ] Só um nome 📅 amanhã\nUm texto solto\n";
    let tasks = Tasks::from_text(text);
    let [first, read, loose] = &tasks.tasks[..] else {
        panic!("{:?}", tasks.tasks)
    };
    assert_eq!(first.title, "Renovar o certificado");
    assert_eq!(first.starts(), Some(at("2026-12-15T18:00")));
    assert_eq!(
        (first.priority, first.repeat),
        (Priority::Urgent, Some(Repeat::Weekly))
    );
    assert_eq!(first.note, "Vence no dia 20.\nFalta trocar.");
    assert_eq!(
        first.steps.iter().map(|s| s.done).collect::<Vec<_>>(),
        [true, false]
    );
    assert_eq!(read.done, "2026-12-10".parse().ok());
    assert_eq!(loose.title, "Só um nome 📅 amanhã");
    let written = tasks.to_text();
    for kept in ["tags: casa", "# Minhas coisas", "Um texto solto"] {
        assert!(written.contains(kept), "{kept}");
    }
    assert_eq!(Tasks::from_text(&written), tasks);
    assert_eq!(Tasks::from_text(&written).to_text(), written);
}

#[test]
fn what_is_written_never_reads_as_something_else() {
    let mut kit = Kit::new();
    let id = kit.add("uma tarefa", NOW);
    let mut task = kit.task(&id);
    task.note =
        "- [ ] não é um passo\n\n%% ferlo {\"id\":\"outra\"} %%\n- [x] nem isto\n> citação".into();
    task.steps = vec![Step {
        text: "- [ ] passo\ncom quebra".into(),
        done: false,
    }];
    task.links = vec![Link {
        kind: LinkKind::Pr,
        to: "https://github.com/acme/api/pull/7".into(),
        label: "100%% %%% \"api\" #7".into(),
    }];
    kit.go(Change::Edit { task: task.clone() }, NOW).unwrap();
    let read = kit.task(&id);
    assert_eq!(read.note, task.note);
    assert_eq!(read.links, task.links);
    assert_eq!(read.steps[0].text, "- [ ] passo com quebra");
    assert_eq!(kit.0.tasks.len(), 1);
}

#[test]
fn sizes_are_capped_and_the_old_done_ones_go() {
    let mut kit = Kit::new();
    let id = kit.add(&"a".repeat(9_000), NOW);
    assert_eq!(kit.task(&id).title.chars().count(), MAX_TEXT);
    for n in 0..60 {
        let id = kit.add(&format!("tarefa {n}"), NOW);
        let day = if n < 5 {
            "2026-12-01T10:00"
        } else {
            "2026-12-15T10:00"
        };
        kit.go(Change::Done { id, done: true }, day).unwrap();
    }
    let done = kit
        .0
        .view(at(NOW), None)
        .tasks
        .iter()
        .filter(|s| s.when == When::Done)
        .count();
    // The five older ones went; the others, all of one day, stay.
    assert_eq!(done, 55);
    assert!(kit.go(Change::Add { text: "  ".into() }, NOW).is_err());
}

#[test]
fn garbage_in_the_file_is_no_panic() {
    for text in [
        "",
        "- [",
        "- [ ]",
        "- [ ] ",
        "- [x] ✅",
        "- [ ] ⏰",
        "  %% ferlo {} %%",
        "- [ ] a\n  %% ferlo {\"lead\":99999999} %%",
        "- [é] a",
        "- [ ] a 📅 2026-99-99 ✅ x",
        "\u{0}\u{0}",
        "- [ ] 🔺",
    ] {
        let tasks = Tasks::from_text(text);
        assert_eq!(
            Tasks::from_text(&tasks.to_text()).tasks,
            tasks.tasks,
            "{text}"
        );
        tasks.view(at(NOW), None);
    }
}
