use super::*;

const TODAY: Day = Day { y: 2030, m: 6, d: 15 };

#[test]
fn french_dates_take_the_next_occurrence_and_reject_impossible_days() {
    assert_eq!(Day::parse_fr("20/6", TODAY), Some(Day { y: 2030, m: 6, d: 20 }));
    assert_eq!(Day::parse_fr("1/2", TODAY), Some(Day { y: 2031, m: 2, d: 1 }));
    assert_eq!(Day::parse_fr("05/03/31", TODAY), Some(Day { y: 2031, m: 3, d: 5 }));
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
        Reminder { id: 2, text: "passé".into(), at: "2030-06-14 08:00".into(), notified: false },
        Reminder { id: 3, text: "futur".into(), at: "2030-06-15 18:00".into(), notified: false },
    ];
    p.notes = vec![Note { id: 4, title: "Contexte".into(), text: "Serveur à remplacer".into(), ..Default::default() }];
    Data { projects: vec![p], ..Default::default() }
}

#[test]
fn a_due_reminder_is_announced_once_and_a_missed_one_is_not_lost() {
    let mut d = sample();
    let due = take_due(&mut d, "2030-06-15 09:00");
    assert_eq!(due.iter().map(|x| x.text.as_str()).collect::<Vec<_>>(), ["passé", "Reprise prévue : 15/06/2030"]);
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
