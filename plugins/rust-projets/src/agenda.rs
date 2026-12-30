//! Les projets de la page « Accueil » et le nombre de la pastille. Logique pure.
use crate::model::{self, Data, Day, Project, Reminder, State};

/// L'accueil montre les projets planifiés jusqu'à ce nombre de jours après aujourd'hui.
const DAYS_AHEAD: u32 = 5;

/// Les groupes non vides de l'accueil : les projets en cours, puis les planifiés des prochains jours. Une recherche porte sur tous les
/// projets.
pub fn projects<'a>(d: &'a Data, today: Day, query: &str) -> Vec<(State, Vec<&'a Project>)> {
    let last = today.plus(DAYS_AHEAD);
    let near = |p: &Project| match p.state {
        State::EnCours => true,
        State::Planifie => Day::parse_iso(&p.date).is_some_and(|day| day <= last),
        _ => false,
    };
    State::LIST
        .into_iter()
        .map(|s| {
            let mut list = model::group(d, s, query);
            list.retain(|p| !query.is_empty() || near(p));
            (s, list)
        })
        .filter(|(_, list)| !list.is_empty())
        .collect()
}

/// Ce que signale la pastille de l'icône : les projets passés en cours à leur date, aujourd'hui, et les rappels encore à venir ce jour (`now` :
/// « HH:MM »). Les projets terminés ne comptent pas.
pub fn waiting(d: &Data, today: Day, now: &str) -> usize {
    let day = today.iso();
    let moment = format!("{day} {now}");
    let coming = |r: &&Reminder| !r.done && r.at.starts_with(&day) && r.at > moment;
    d.reminders.iter().filter(coming).count() + d.projects.iter().filter(|p| p.state != State::Termine).map(|p| {
        let reminders = p.reminders.iter().filter(coming).count();
        let started = p.state == State::EnCours && p.date == day;
        reminders + started as usize
    }).sum::<usize>()
}

#[cfg(test)]
mod tests {
    use super::*;

    const TODAY: Day = Day { y: 2026, m: 3, d: 10 };

    fn project(id: u64, state: State, date: &str) -> Project {
        Project { id, state, date: date.into(), ..Default::default() }
    }

    #[test]
    fn the_home_page_shows_current_projects_and_those_planned_within_five_days() {
        let d = Data {
            projects: vec![
                project(1, State::EnCours, ""),
                project(2, State::Planifie, "2026-03-10"),
                project(3, State::Planifie, "2026-03-09"),
                project(4, State::Planifie, "2026-03-16"),
                project(9, State::Planifie, "2026-03-15"),
                project(5, State::Planifie, ""),
                project(6, State::EnAttente, "2026-03-10"),
                project(7, State::PasCommence, ""),
                project(8, State::Termine, ""),
            ],
            ..Default::default()
        };
        let ids = |d: &Data, query: &str| projects(d, TODAY, query).iter().map(|(s, v)| (*s, v.iter().map(|p| p.id).collect::<Vec<_>>())).collect::<Vec<_>>();
        assert_eq!(ids(&d, ""), [(State::EnCours, vec![1]), (State::Planifie, vec![3, 2, 9])]);
        // la recherche trouve aussi ce que la page ne montre pas
        let mut named = d.clone();
        named.projects[8].name = "Toiture".into();
        assert_eq!(ids(&named, "toiture"), [(State::Termine, vec![8])]);
    }

    #[test]
    fn the_badge_counts_projects_started_today_and_reminders_still_to_come() {
        let reminder = |id, at: &str| Reminder { id, text: "r".into(), at: at.into(), ..Default::default() };
        let mut d = Data::default();
        let reminders = vec![reminder(2, "2026-03-10 08:00"), reminder(3, "2026-03-10 18:00"), reminder(4, "2026-03-12 09:00")];
        d.projects.push(Project { reminders, ..project(1, State::EnCours, "2026-03-10") });
        d.projects.push(project(7, State::EnCours, "2026-03-09"));
        d.projects.push(Project { reminders: vec![reminder(6, "2026-03-10 18:00")], ..project(5, State::Termine, "") });
        assert_eq!(waiting(&d, TODAY, "12:00"), 2, "un rappel passé ne compte plus");
        d.reminders = vec![reminder(8, "2026-03-10 17:00"), Reminder { done: true, ..reminder(9, "2026-03-10 17:00") }];
        assert_eq!(waiting(&d, TODAY, "12:00"), 3);
    }
}
