//! La vue « Aujourd'hui » : ce qui est en retard, pour aujourd'hui et dans la semaine. Logique pure.
use crate::model::{Data, Day, State};

#[derive(Debug, PartialEq)]
pub struct Entry {
    pub project: u64,
    pub title: String,
    pub detail: String,
    pub reminder: bool,
    /// L'heure est passée.
    pub past: bool,
    pub at: String,
}

#[derive(Default, Debug)]
pub struct Agenda {
    pub late: Vec<Entry>,
    pub today: Vec<Entry>,
    pub soon: Vec<Entry>,
}

impl Agenda {
    /// Ce que signale la pastille de l'icône : les retards, et ce qui reste à venir ou à faire aujourd'hui.
    pub fn count(&self) -> usize {
        self.late.len() + self.today.iter().filter(|e| !e.reminder || !e.past).count()
    }
}

/// `now` : « HH:MM ». Les projets terminés ne comptent pas.
pub fn agenda(d: &Data, today: Day, now: &str) -> Agenda {
    let mut out = Agenda::default();
    let (day, week) = (today.iso(), today.plus(7).iso());
    let moment = format!("{day} {now}");
    for p in d.projects.iter().filter(|p| p.state != State::Termine) {
        for r in &p.reminders {
            let Some(date) = r.at.get(..10) else { continue };
            let entry = || Entry { project: p.id, title: r.text.clone(), detail: format!("{}  ·  {}", r.at.get(11..).unwrap_or(""), p.label()), reminder: true, past: r.at <= moment, at: r.at.clone() };
            if date == day {
                out.today.push(entry());
            } else if date > day.as_str() && date <= week.as_str() {
                let mut e = entry();
                e.detail = format!("{}  ·  {}", crate::model::when_fr(&r.at), p.label());
                out.soon.push(e);
            }
        }
        if let Some(label) = p.state.date_label()
            && let Some(date) = Day::parse_iso(&p.date)
        {
            let entry = |late: bool| Entry { project: p.id, title: p.label(), detail: format!("{label} : {}", date.fr()), reminder: false, past: late, at: p.date.clone() };
            if date < today {
                out.late.push(entry(true));
            } else if date == today {
                out.today.push(entry(false));
            } else if p.date <= week {
                out.soon.push(entry(false));
            }
        }
    }
    for list in [&mut out.late, &mut out.today, &mut out.soon] {
        list.sort_by(|a, b| a.at.cmp(&b.at));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Project, Reminder};

    #[test]
    fn late_today_and_the_coming_week() {
        let reminder = |id, at: &str| Reminder { id, text: "r".into(), at: at.into(), notified: false };
        let mut d = Data::default();
        d.projects.push(Project { id: 1, state: State::Planifie, date: "2026-03-01".into(), reminders: vec![reminder(2, "2026-03-10 08:00"), reminder(3, "2026-03-12 09:00"), reminder(4, "2026-04-30 09:00")], ..Default::default() });
        d.projects.push(Project { id: 5, state: State::Termine, reminders: vec![reminder(6, "2026-03-10 08:00")], ..Default::default() });
        let a = agenda(&d, Day { y: 2026, m: 3, d: 10 }, "12:00");
        assert_eq!((a.late.len(), a.today.len(), a.soon.len(), a.count()), (1, 1, 1, 1), "un rappel passé ne compte plus");
        assert!(a.today[0].past);
    }
}
