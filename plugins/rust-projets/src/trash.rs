//! La corbeille : tout ce qui se supprime y passe et peut revenir. Logique pure ; les fichiers sont déplacés par l'appelant.
use crate::model::{Check, Data, Link, Note, Project, Reminder};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Thing {
    Project(Box<Project>),
    Task(Check),
    Check(Check),
    Note(Note),
    Link(Link),
    Reminder(Reminder),
    /// Une pièce jointe seule, rangée dans `pieces\corbeille\<n° d'entrée>\`.
    Piece(String),
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Trashed {
    pub id: u64,
    /// « AAAA-MM-JJ ».
    pub deleted: String,
    /// Le projet d'où vient l'élément ; `None` pour un projet ou une tâche.
    pub project: Option<u64>,
    pub thing: Thing,
}

impl Trashed {
    /// Les identifiants qu'il réserve : ils ne sont jamais redonnés.
    pub fn ids(&self) -> Vec<u64> {
        let mut v = vec![self.id];
        match &self.thing {
            Thing::Project(p) => {
                v.push(p.id);
                v.extend(p.links.iter().map(|x| x.id).chain(p.checks.iter().map(|x| x.id)).chain(p.notes.iter().map(|x| x.id)).chain(p.reminders.iter().map(|x| x.id)));
            }
            Thing::Task(c) | Thing::Check(c) => v.push(c.id),
            Thing::Note(n) => v.push(n.id),
            Thing::Link(l) => v.push(l.id),
            Thing::Reminder(r) => v.push(r.id),
            Thing::Piece(_) => {}
        }
        v
    }

    /// Sa nature et son libellé.
    pub fn describe(&self) -> (&'static str, String) {
        match &self.thing {
            Thing::Project(p) => ("Projet", p.label()),
            Thing::Task(c) => ("Tâche", c.text.clone()),
            Thing::Check(c) => ("Case", c.text.clone()),
            Thing::Note(n) => ("Note", [n.title.as_str(), n.text.split(['\r', '\n']).next().unwrap_or("")].into_iter().find(|s| !s.trim().is_empty()).unwrap_or("Note").to_string()),
            Thing::Link(l) => ("Lien", if l.name.is_empty() { l.url.clone() } else { l.name.clone() }),
            Thing::Reminder(r) => ("Rappel", r.text.clone()),
            Thing::Piece(name) => ("Pièce jointe", name.clone()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum What {
    Project(u64),
    Task(u64),
    Check(u64, u64),
    Note(u64, u64),
    Link(u64, u64),
    Reminder(u64, u64),
}

fn take<T>(v: &mut Vec<T>, found: impl Fn(&T) -> bool) -> Option<T> {
    v.iter().position(found).map(|i| v.remove(i))
}

/// Déplace un élément à la corbeille ; rend le numéro de l'entrée.
pub fn bin(d: &mut Data, what: What, today: &str) -> Option<u64> {
    let (project, thing) = match what {
        What::Project(id) => (None, Thing::Project(Box::new(take(&mut d.projects, |p| p.id == id)?))),
        What::Task(id) => (None, Thing::Task(take(&mut d.tasks, |x| x.id == id)?)),
        What::Check(p, id) => (Some(p), Thing::Check(take(&mut d.project_mut(p)?.checks, |x| x.id == id)?)),
        What::Note(p, id) => (Some(p), Thing::Note(take(&mut d.project_mut(p)?.notes, |x| x.id == id)?)),
        What::Link(p, id) => (Some(p), Thing::Link(take(&mut d.project_mut(p)?.links, |x| x.id == id)?)),
        What::Reminder(p, id) => (Some(p), Thing::Reminder(take(&mut d.project_mut(p)?.reminders, |x| x.id == id)?)),
    };
    Some(put(d, project, thing, today))
}

pub fn put(d: &mut Data, project: Option<u64>, thing: Thing, today: &str) -> u64 {
    // l'élément retiré n'est plus compté par `new_id` : son identifiant est d'abord réservé
    d.next_id = d.next_id.max(Trashed { id: 0, deleted: String::new(), project, thing: thing.clone() }.ids().into_iter().max().unwrap_or(0));
    let id = d.new_id();
    d.trash.push(Trashed { id, deleted: today.to_string(), project, thing });
    id
}

/// Remet une entrée à sa place, avec son projet s'il est lui aussi à la corbeille. Rend les entrées retirées de la corbeille
/// (pour remettre les fichiers). Un rappel dépassé entre-temps (`now` : « AAAA-MM-JJ HH:MM ») revient comme déjà annoncé.
pub fn restore(d: &mut Data, id: u64, now: &str) -> Vec<Trashed> {
    let Some(entry) = d.trash.iter().find(|t| t.id == id).cloned() else { return vec![] };
    let mut done = vec![];
    if let Some(p) = entry.project
        && d.project(p).is_none()
    {
        let parent = d.trash.iter().find(|t| matches!(&t.thing, Thing::Project(x) if x.id == p)).map(|t| t.id);
        let Some(parent) = parent else { return vec![] };
        done = restore(d, parent, now);
    }
    d.trash.retain(|t| t.id != id);
    let past = |r: &mut Reminder| r.notified |= r.at.as_str() <= now;
    match entry.thing.clone() {
        Thing::Project(mut p) => {
            p.reminders.iter_mut().for_each(past);
            d.projects.push(*p);
        }
        Thing::Task(c) => d.tasks.push(c),
        other => {
            if let Some(p) = entry.project.and_then(|p| d.project_mut(p)) {
                match other {
                    Thing::Check(c) => p.checks.push(c),
                    Thing::Note(n) => p.notes.push(n),
                    Thing::Link(l) => p.links.push(l),
                    Thing::Reminder(mut r) => {
                        past(&mut r);
                        p.reminders.push(r);
                    }
                    _ => {}
                }
            }
        }
    }
    done.push(entry);
    done
}

/// Supprime pour de bon une entrée ; un projet emporte ses éléments restés à la corbeille. Rend ce qui est parti.
pub fn purge(d: &mut Data, id: u64) -> Vec<Trashed> {
    let Some(entry) = d.trash.iter().find(|t| t.id == id) else { return vec![] };
    let project = match &entry.thing {
        Thing::Project(p) => Some(p.id),
        _ => None,
    };
    let (gone, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut d.trash).into_iter().partition(|t| t.id == id || (project.is_some() && t.project == project));
    d.trash = kept;
    gone
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data() -> Data {
        let mut d = Data::default();
        d.projects.push(Project { id: 1, name: "Un".into(), ..Default::default() });
        let p = &mut d.projects[0];
        p.checks.push(Check { id: 2, text: "case".into(), done: false });
        p.notes.push(Note { id: 3, text: "note".into(), ..Default::default() });
        p.links.push(Link { id: 4, url: "https://example.org".into(), ..Default::default() });
        p.reminders.push(Reminder { id: 5, text: "rappel".into(), at: "2026-01-01 09:00".into(), notified: false });
        d.tasks.push(Check { id: 6, text: "tâche".into(), done: false });
        d
    }

    #[test]
    fn everything_goes_to_the_trash_and_comes_back() {
        let mut d = data();
        for what in [What::Task(6), What::Check(1, 2), What::Note(1, 3), What::Link(1, 4), What::Reminder(1, 5), What::Project(1)] {
            assert!(bin(&mut d, what, "2026-02-01").is_some(), "{what:?}");
        }
        assert!(d.projects.is_empty() && d.tasks.is_empty());
        // aucun identifiant de la corbeille n'est redonné
        let new = d.new_id();
        assert!(d.trash.iter().all(|t| !t.ids().contains(&new)));
        // restaurer une case remet d'abord son projet
        let check = d.trash.iter().find(|t| matches!(t.thing, Thing::Check(_))).map(|t| t.id).unwrap();
        assert_eq!(restore(&mut d, check, "2026-02-01 10:00").len(), 2);
        assert_eq!((d.projects.len(), d.projects[0].checks.len()), (1, 1));
        while let Some(id) = d.trash.first().map(|t| t.id) {
            restore(&mut d, id, "2026-02-01 10:00");
        }
        let p = &d.projects[0];
        assert_eq!((p.notes.len(), p.links.len(), p.reminders.len(), d.tasks.len()), (1, 1, 1, 1));
        assert!(p.reminders[0].notified, "un rappel dépassé ne sonne pas au retour");
    }

    #[test]
    fn purging_a_project_takes_its_things_along() {
        let mut d = data();
        bin(&mut d, What::Note(1, 3), "2026-02-01");
        let project = bin(&mut d, What::Project(1), "2026-02-01").unwrap();
        bin(&mut d, What::Task(6), "2026-02-01");
        assert_eq!(purge(&mut d, project).len(), 2);
        assert_eq!(d.trash.len(), 1);
    }
}
