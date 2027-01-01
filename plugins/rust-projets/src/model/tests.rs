use super::*;

const TODAY: Day = Day { y: 2030, m: 6, d: 15 };

#[test]
fn french_dates_take_the_next_occurrence_and_reject_impossible_days() {
    assert_eq!(Day::parse_fr("20/6", TODAY), Some(Day { y: 2030, m: 6, d: 20 }));
    assert_eq!(Day::parse_fr("1/2", TODAY), Some(Day { y: 2031, m: 2, d: 1 }));
    assert_eq!(Day::parse_fr("05/03/31", TODAY), Some(Day { y: 2031, m: 3, d: 5 }));
    // une fin est passée : la dernière occurrence, sauf si l'année est écrite
    assert_eq!(Day::parse_fr_past("20/6", TODAY), Some(Day { y: 2029, m: 6, d: 20 }));
    assert_eq!(Day::parse_fr_past("15/6", TODAY), Some(TODAY));
    assert_eq!(Day::parse_fr_past("1/2", TODAY), Some(Day { y: 2030, m: 2, d: 1 }));
    assert_eq!(Day::parse_fr_past("05/03/31", TODAY), Some(Day { y: 2031, m: 3, d: 5 }));
    for bad in ["31/2", "0/1", "12", "a/b", "1/13", "1/1/1/1"] {
        assert_eq!(Day::parse_fr(bad, TODAY), None, "{bad}");
    }
    assert_eq!(Day { y: 2030, m: 12, d: 31 }.plus(1).iso(), "2031-01-01");
    assert_eq!(Day { y: 2028, m: 2, d: 28 }.plus(1).d, 29);
    assert_eq!(Day { y: 2027, m: 1, d: 1 }.weekday(), 4, "vendredi");
    assert_eq!(TODAY.month_shift(-6).iso(), "2029-12-01");
}

#[test]
fn times_are_normalised() {
    assert_eq!(parse_time("9").as_deref(), Some("09:00"));
    assert_eq!(parse_time("14h30").as_deref(), Some("14:30"));
    assert_eq!(parse_time("14H").as_deref(), Some("14:00"));
    assert_eq!(parse_time("24:00"), None);
    assert_eq!(parse_time("12:60"), None);
}

#[test]
fn only_web_addresses_are_accepted() {
    assert_eq!(clean_url("example.org/a?b=1").as_deref(), Some("https://example.org/a?b=1"));
    assert_eq!(clean_url("HTTP://intranet").as_deref(), Some("HTTP://intranet"));
    for bad in ["--inprivate", "file:///c:/x", "javascript://x", "mot", "a b.com", "", "\"x.org"] {
        assert_eq!(clean_url(bad), None, "{bad}");
    }
    assert_eq!(origin_of("https://u@h.example:8443/p?q"), "https://h.example:8443");
}

fn sample() -> Data {
    let mut p = Project { id: 1, name: "Été".into(), state: State::EnAttente, date: "2030-06-15".into(), ..Default::default() };
    p.reminders = vec![
        Reminder { id: 2, text: "passé".into(), at: "2030-06-14 08:00".into(), ..Default::default() },
        Reminder { id: 3, text: "futur".into(), at: "2030-06-15 18:00".into(), ..Default::default() },
    ];
    p.notes = vec![Note { id: 4, title: "Contexte".into(), text: "Serveur à remplacer".into(), ..Default::default() }];
    Data { projects: vec![p], ..Default::default() }
}

#[test]
fn a_due_reminder_is_announced_once_and_a_missed_one_is_not_lost() {
    let mut d = sample();
    start_due(&mut d, TODAY);
    let due = take_due(&mut d, "2030-06-15 09:00");
    assert_eq!(due.iter().map(|x| x.text.as_str()).collect::<Vec<_>>(), ["passé", "Passé en cours, comme prévu le 15/06/2030"]);
    assert!(take_due(&mut d, "2030-06-15 09:00").is_empty());
    assert_eq!(take_due(&mut d, "2030-06-16 00:00").len(), 1);
    let mut done = sample();
    done.projects[0].state = State::Termine;
    assert!(take_due(&mut done, "2031-01-01 00:00").is_empty(), "un projet terminé se tait");
}

#[test]
fn search_ignores_accents_and_looks_in_the_whole_project() {
    let d = sample();
    assert!(matches(&d.projects[0], "ete serveur"));
    assert!(!matches(&d.projects[0], "ete absent"));
    assert_eq!(group(&d, State::EnAttente, "REMPLACER").len(), 1);
    assert!(group(&d, State::EnCours, "").is_empty());
}

#[test]
fn a_home_reminder_is_announced_then_finished_a_day_later() {
    let of = |id, at: &str| Reminder { id, text: format!("Rappel {id}"), at: at.into(), ..Default::default() };
    let mut d = Data { reminders: vec![of(1, "2030-06-16 09:00"), of(2, "2030-06-15 09:00"), Reminder { done: true, done_at: 5, ..of(3, "2030-06-15 08:00") }], ..Default::default() };
    assert_eq!(d.new_id(), 4);
    let ids = |v: &[&Reminder]| v.iter().map(|r| r.id).collect::<Vec<_>>();
    let (active, done) = split_reminders(&d.reminders, "");
    assert_eq!((ids(&active), ids(&done)), (vec![2, 1], vec![3]));
    assert_eq!(ids(&split_reminders(&d.reminders, "RAPPEL 1").0), [1]);

    // pas encore annoncé (poste éteint) : il ne se termine pas en silence
    assert!(!finish_reminders(&mut d, "2030-06-30 09:00", 9));
    let due = take_due(&mut d, "2030-06-15 09:00");
    assert_eq!(due, [Due { project: None, reminder: Some(2), name: "Rappel".into(), text: "Rappel 2".into() }], "un rappel coché ne prévient plus");
    assert!(!finish_reminders(&mut d, "2030-06-16 08:59", 9));
    assert!(finish_reminders(&mut d, "2030-06-16 09:00", 9));
    assert_eq!(d.reminders.iter().map(|r| r.done).collect::<Vec<_>>(), [false, true, true]);
    assert_eq!(ids(&split_reminders(&d.reminders, "").1), [2, 3], "le dernier terminé en tête");
}

#[test]
fn a_planned_or_waiting_project_starts_when_its_day_comes() {
    let of = |id, state, date: &str| Project { id, state, date: date.into(), ..Default::default() };
    let mut d = Data {
        projects: vec![of(1, State::EnAttente, "2030-06-15"), of(2, State::Planifie, "2030-06-01"), of(3, State::Planifie, "2030-06-16"), of(4, State::EnAttente, ""), of(5, State::Termine, "2030-06-01")],
        ..Default::default()
    };
    assert!(start_due(&mut d, TODAY));
    assert_eq!(d.projects.iter().map(|p| p.state).collect::<Vec<_>>(), [State::EnCours, State::EnCours, State::Planifie, State::EnAttente, State::Termine]);
    assert!(!start_due(&mut d, TODAY));
}

#[test]
fn finished_projects_are_listed_latest_first_and_undated_last() {
    let done = |id, name: &str, date: &str| Project { id, name: name.into(), state: State::Termine, date: date.into(), ..Default::default() };
    let d = Data { projects: vec![done(1, "B", ""), done(2, "A", ""), done(3, "C", "2030-01-05"), done(4, "D", "2030-06-01")], ..Default::default() };
    assert_eq!(group(&d, State::Termine, "").iter().map(|p| p.id).collect::<Vec<_>>(), [4, 3, 2, 1]);
}

#[test]
fn ids_are_unique_and_an_import_can_run_twice() {
    let mut d = sample();
    assert_eq!(d.new_id(), 5);
    assert_eq!(d.new_id(), 6);
    let other = Data { projects: vec![Project { id: 90, ..Default::default() }], tasks: vec![Check { id: 95, ..Default::default() }], ..Default::default() };
    assert_eq!(d.merge(other.clone()), 1);
    assert_eq!(d.merge(other), 0);
    assert_eq!((d.tasks.len(), d.new_id()), (1, 96));
    assert_eq!(base64_decode("YWJjZA==").unwrap(), b"abcd");
}

#[test]
fn the_client_is_split_from_the_title_once() {
    let mut d = Data { projects: vec![Project { id: 1, name: "ACME – Migration".into(), ..Default::default() }, Project { id: 2, client: Some(String::new()), name: "A – B".into(), ..Default::default() }, Project { id: 3, name: "Sans client".into(), ..Default::default() }], ..Default::default() };
    d.split_clients();
    let got: Vec<(&str, &str)> = d.projects.iter().map(|p| (p.client(), p.name.as_str())).collect();
    assert_eq!(got, [("ACME", "Migration"), ("", "A – B"), ("", "Sans client")]);
    assert_eq!(d.projects[0].label(), "ACME – Migration");
}

#[test]
fn move_before_reorders_up_and_down() {
    let mut v = vec![1u64, 2, 3];
    assert!(move_before(&mut v, |x| *x, 3, Some(1)));
    assert_eq!(v, [3, 1, 2]);
    assert!(move_before(&mut v, |x| *x, 3, None));
    assert_eq!(v, [1, 2, 3]);
    assert!(!move_before(&mut v, |x| *x, 2, Some(3)) && !move_before(&mut v, |x| *x, 2, Some(2)));
    assert_eq!(v, [1, 2, 3]);
}

#[test]
fn done_tasks_are_listed_last_done_first() {
    let task = |id, done_at: Option<u64>| Check { id, text: format!("Tâche {id}"), done: done_at.is_some(), done_at: done_at.unwrap_or(0) };
    // 3 et 6 : cochées avant que la date ne soit gardée
    let tasks = [task(1, None), task(2, Some(10)), task(3, Some(0)), task(4, Some(30)), task(5, None), task(6, Some(0))];
    let ids = |v: &[&Check]| v.iter().map(|t| t.id).collect::<Vec<_>>();
    let (active, done) = split_tasks(&tasks, "");
    assert_eq!((ids(&active), ids(&done)), (vec![1, 5], vec![4, 2, 3, 6]));
    let (active, done) = split_tasks(&tasks, "TACHE 4");
    assert_eq!((active.len(), ids(&done)), (0, vec![4]));
}

#[test]
fn only_the_notification_that_failed_is_announced_again() {
    let r = |id| Reminder { id, text: format!("r{id}"), at: "2030-06-15 08:00".into(), ..Default::default() };
    let mut d = Data { reminders: vec![r(2), r(3)], ..Default::default() };
    d.projects.push(Project { id: 1, state: State::EnCours, date: "2030-06-15".into(), reminders: vec![r(4), r(5)], ..Default::default() });
    let now = "2030-06-15 09:00";
    let due = take_due(&mut d, now);
    assert_eq!(due.len(), 5);
    for x in due.iter().filter(|x| matches!(x.reminder, Some(3 | 5) | None)) {
        announce_again(&mut d, x);
    }
    assert_eq!(take_due(&mut d, now).iter().map(|x| x.reminder).collect::<Vec<_>>(), [Some(3), Some(5), None]);
}
