//! La corbeille : les projets et les tâches supprimés y passent et peuvent revenir. Logique pure.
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

    /// Sa nature et son libellé, pour ce que la corbeille montre : les projets et les tâches.
    pub fn describe(&self) -> Option<(&'static str, String)> {
        match &self.thing {
            Thing::Project(p) => Some(("Projet", p.label())),
            Thing::Task(c) => Some(("Tâche", c.text.clone())),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum What {
    Project(u64),
    Task(u64),
}

fn take<T>(v: &mut Vec<T>, found: impl Fn(&T) -> bool) -> Option<T> {
    v.iter().position(found).map(|i| v.remove(i))
}

/// Déplace un élément à la corbeille ; rend le numéro de l'entrée.
pub fn bin(d: &mut Data, what: What, today: &str) -> Option<u64> {
    let thing = match what {
        What::Project(id) => Thing::Project(Box::new(take(&mut d.projects, |p| p.id == id)?)),
        What::Task(id) => Thing::Task(take(&mut d.tasks, |x| x.id == id)?),
    };
    let mut entry = Trashed { id: 0, deleted: today.to_string(), project: None, thing };
    // l'élément retiré n'est plus compté par `new_id` : son identifiant est d'abord réservé
    d.next_id = d.next_id.max(entry.ids().into_iter().max().unwrap_or(0));
    let id = d.new_id();
    entry.id = id;
    d.trash.push(entry);
    Some(id)
}

/// Remet un projet ou une tâche à sa place. Un rappel dépassé entre-temps (`now` : « AAAA-MM-JJ HH:MM ») revient comme déjà annoncé.
pub fn restore(d: &mut Data, id: u64, now: &str) {
    let Some(i) = d.trash.iter().position(|t| t.id == id && t.describe().is_some()) else { return };
    match d.trash.remove(i).thing {
        Thing::Project(mut p) => {
            p.reminders.iter_mut().for_each(|r| r.notified |= r.at.as_str() <= now);
            d.projects.push(*p);
        }
        Thing::Task(c) => d.tasks.push(c),
        _ => {}
    }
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
        p.checks.push(Check { id: 2, text: "case".into(), done: false, ..Default::default() });
        p.notes.push(Note { id: 3, text: "note".into(), ..Default::default() });
        p.links.push(Link { id: 4, url: "https://example.org".into(), ..Default::default() });
        p.reminders.push(Reminder { id: 5, text: "rappel".into(), at: "2026-01-01 09:00".into(), ..Default::default() });
        d.tasks.push(Check { id: 6, text: "tâche".into(), done: false, ..Default::default() });
        d
    }

    #[test]
    fn a_project_and_a_task_go_to_the_trash_and_come_back() {
        let mut d = data();
        for what in [What::Task(6), What::Project(1)] {
            assert!(bin(&mut d, what, "2026-02-01").is_some(), "{what:?}");
        }
        assert!(d.projects.is_empty() && d.tasks.is_empty());
        // aucun identifiant de la corbeille n'est redonné
        let new = d.new_id();
        assert!(d.trash.iter().all(|t| !t.ids().contains(&new)));
        while let Some(id) = d.trash.first().map(|t| t.id) {
            restore(&mut d, id, "2026-02-01 10:00");
        }
        let p = &d.projects[0];
        assert_eq!((p.checks.len(), p.notes.len(), p.links.len(), p.reminders.len(), d.tasks.len()), (1, 1, 1, 1, 1));
        assert!(p.reminders[0].notified, "un rappel dépassé ne sonne pas au retour");
    }

    /// Les versions précédentes y mettaient aussi le contenu des projets : il reste dans le fichier, sans être montré.
    #[test]
    fn older_entries_are_read_but_hidden_and_leave_with_their_project() {
        let mut d = data();
        let old = r#"{"id":20,"deleted":"2026-01-01","project":1,"thing":{"check":{"id":21,"text":"case","done":false}}}"#;
        d.trash.push(serde_json::from_str(old).unwrap());
        assert!(d.trash[0].describe().is_none());
        restore(&mut d, 20, "");
        assert_eq!(d.trash.len(), 1);
        let project = bin(&mut d, What::Project(1), "2026-02-01").unwrap();
        bin(&mut d, What::Task(6), "2026-02-01");
        assert_eq!(purge(&mut d, project).len(), 2);
        assert_eq!(d.trash.len(), 1);
    }
}
