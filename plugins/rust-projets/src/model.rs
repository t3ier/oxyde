//! Données des projets et logique pure (dates, rappels, recherche, adresses). Aucun accès au disque ni à Windows.
use serde::{Deserialize, Serialize};
use oxyde_common::design::{self, Teinte};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    #[default]
    PasCommence,
    Planifie,
    EnCours,
    EnAttente,
    Termine,
}

impl State {
    /// La couleur de l'état, la même partout.
    pub fn color(self) -> u32 {
        match self {
            State::PasCommence => design::atone(),
            State::Planifie => design::teinte(Teinte::Violet),
            State::EnCours => design::teinte(Teinte::Bleu),
            State::EnAttente => design::teinte(Teinte::Orange),
            State::Termine => design::teinte(Teinte::Vert),
        }
    }

    /// Ordre d'affichage de la liste, les terminés en bas.
    pub const LIST: [State; 5] = [State::EnCours, State::Planifie, State::EnAttente, State::PasCommence, State::Termine];
    /// Les états proposés sur la fiche, du début à la fin.
    pub const CHOICES: [State; 5] = [State::PasCommence, State::Planifie, State::EnCours, State::EnAttente, State::Termine];

    pub fn label(self) -> &'static str {
        match self {
            State::PasCommence => "Pas commencé",
            State::Planifie => "Planifié",
            State::EnCours => "En cours",
            State::EnAttente => "En attente",
            State::Termine => "Terminé",
        }
    }

    pub fn group(self) -> &'static str {
        if self == State::Termine { "Terminés" } else { self.label() }
    }

    /// La date facultative de l'état : début prévu, reprise ou fin.
    pub fn date_label(self) -> Option<&'static str> {
        match self {
            State::Planifie => Some("Début prévu"),
            State::EnAttente => Some("Reprise prévue"),
            State::Termine => Some("Terminé le"),
            _ => None,
        }
    }
}

#[derive(Clone, Default, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Link {
    pub id: u64,
    pub name: String,
    pub url: String,
    /// Import seulement : icône déjà connue, en base64 ; elle passe dans le cache puis disparaît.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub icon_b64: String,
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

#[derive(Clone, Default, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Check {
    pub id: u64,
    pub text: String,
    pub done: bool,
    /// Quand une tâche a été cochée (ms depuis 1970) ; 0 : pas cochée, ou cochée avant ce champ.
    #[serde(skip_serializing_if = "is_zero")]
    pub done_at: u64,
}

#[derive(Clone, Default, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Note {
    pub id: u64,
    pub title: String,
    /// Texte mis en forme ; `text` en est la version brute, pour la recherche et l'aperçu.
    pub rtf: String,
    pub text: String,
}

#[derive(Clone, Default, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Reminder {
    pub id: u64,
    pub text: String,
    /// « AAAA-MM-JJ HH:MM », heure du poste : l'ordre des chaînes est celui du temps.
    pub at: String,
    pub notified: bool,
    /// Rappel de l'accueil seulement : coché, ou passé depuis un jour.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub done: bool,
    /// Quand il a été terminé (ms depuis 1970).
    #[serde(skip_serializing_if = "is_zero")]
    pub done_at: u64,
}

impl Reminder {
    /// Passé depuis au moins un jour (`now` : « AAAA-MM-JJ HH:MM »).
    pub fn expired(&self, now: &str) -> bool {
        Day::parse_iso(&self.at).is_some_and(|d| format!("{} {}", d.plus(1).iso(), self.at.get(11..).unwrap_or("")).as_str() <= now)
    }
}

#[derive(Clone, Default, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Project {
    pub id: u64,
    /// Absent : fichier d'avant ce champ, le nom « CLIENT – Titre » est alors séparé à la lecture.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client: Option<String>,
    pub name: String,
    pub state: State,
    /// « AAAA-MM-JJ » ou vide.
    pub date: String,
    pub date_notified: bool,
    pub links: Vec<Link>,
    pub checks: Vec<Check>,
    pub notes: Vec<Note>,
    pub reminders: Vec<Reminder>,
}

#[derive(Clone, Default, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Data {
    pub next_id: u64,
    /// La liste de tâches, hors de tout projet.
    pub tasks: Vec<Check>,
    /// Les rappels de l'accueil, hors de tout projet.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub reminders: Vec<Reminder>,
    pub projects: Vec<Project>,
    /// Ce qui a été supprimé, restaurable.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub trash: Vec<crate::trash::Trashed>,
}

impl Project {
    pub fn client(&self) -> &str {
        self.client.as_deref().unwrap_or("")
    }

    /// « Client – Titre », pour les notifications.
    pub fn label(&self) -> String {
        if self.client().is_empty() { self.name.clone() } else { format!("{} – {}", self.client(), self.name) }
    }
}

impl Data {
    /// Sépare le client du titre dans les projets qui n'ont pas encore le champ.
    pub fn split_clients(&mut self) {
        for p in self.projects.iter_mut().filter(|p| p.client.is_none()) {
            let split = p.name.split_once(" – ").map(|(c, n)| (c.trim().to_string(), n.trim().to_string()));
            match split {
                Some((c, n)) if !c.is_empty() && !n.is_empty() => (p.client, p.name) = (Some(c), n),
                _ => p.client = Some(String::new()),
            }
        }
    }

    /// Identifiant unique dans tout le fichier.
    pub fn new_id(&mut self) -> u64 {
        let max = self.projects.iter().flat_map(|p| {
            std::iter::once(p.id)
                .chain(p.links.iter().map(|x| x.id))
                .chain(p.checks.iter().map(|x| x.id))
                .chain(p.notes.iter().map(|x| x.id))
                .chain(p.reminders.iter().map(|x| x.id))
        });
        let tasks = self.tasks.iter().map(|t| t.id).chain(self.reminders.iter().map(|r| r.id));
        let binned = self.trash.iter().flat_map(|t| t.ids());
        self.next_id = self.next_id.max(max.chain(tasks).chain(binned).max().unwrap_or(0)) + 1;
        self.next_id
    }

    pub fn project(&self, id: u64) -> Option<&Project> {
        self.projects.iter().find(|p| p.id == id)
    }

    pub fn project_mut(&mut self, id: u64) -> Option<&mut Project> {
        self.projects.iter_mut().find(|p| p.id == id)
    }

    /// Ajoute les projets, les tâches et les rappels importés dont l'identifiant n'existe pas encore : un import relancé ne double rien.
    pub fn merge(&mut self, other: Data) -> usize {
        let new: Vec<Project> = other.projects.into_iter().filter(|p| self.project(p.id).is_none() && !self.trash.iter().any(|t| t.ids().contains(&p.id))).collect();
        let n = new.len();
        self.projects.extend(new);
        for t in other.tasks {
            if !self.tasks.iter().any(|x| x.id == t.id) && !self.trash.iter().any(|x| x.ids().contains(&t.id)) {
                self.tasks.push(t);
            }
        }
        for r in other.reminders {
            if !self.reminders.iter().any(|x| x.id == r.id) {
                self.reminders.push(r);
            }
        }
        n
    }
}

/// Place l'élément `id` juste avant `before` (à la fin si `None`) ; `true` si l'ordre a changé.
pub fn move_before<T>(list: &mut Vec<T>, key: impl Fn(&T) -> u64, id: u64, before: Option<u64>) -> bool {
    let Some(from) = list.iter().position(|x| key(x) == id) else { return false };
    if before == Some(id) {
        return false;
    }
    let item = list.remove(from);
    let to = before.and_then(|b| list.iter().position(|x| key(x) == b)).unwrap_or(list.len());
    list.insert(to, item);
    to != from
}

/// Minuscules sans accents.
pub fn fold(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

/// Chaque mot cherché doit se trouver quelque part dans le projet (nom, liens, cases, notes, rappels).
pub fn matches(p: &Project, query: &str) -> bool {
    let mut all = fold(&p.label());
    let parts = p
        .links
        .iter()
        .flat_map(|l| [&l.name, &l.url])
        .chain(p.checks.iter().map(|c| &c.text))
        .chain(p.notes.iter().flat_map(|n| [&n.title, &n.text]))
        .chain(p.reminders.iter().map(|r| &r.text));
    for s in parts {
        all.push('\n');
        all.push_str(&fold(s));
    }
    fold(query).split_whitespace().all(|w| all.contains(w))
}

/// Les projets d'un groupe, filtrés : les datés d'abord (la date la plus proche en tête ; pour les terminés, la plus récente),
/// puis par nom.
pub fn group<'a>(d: &'a Data, s: State, query: &str) -> Vec<&'a Project> {
    let mut v: Vec<&Project> = d.projects.iter().filter(|p| p.state == s && matches(p, query)).collect();
    v.sort_by_key(|p| (fold(p.client()), fold(&p.name)));
    if s == State::Termine {
        // une date vide est la plus petite : elle finit en dernier
        v.sort_by(|a, b| b.date.cmp(&a.date));
    } else if s.date_label().is_some() {
        v.sort_by_key(|p| (p.date.is_empty(), p.date.clone()));
    }
    v
}

/// Chaque mot de `query` se trouve dans `text`.
fn has_words(text: &str, query: &str) -> bool {
    let text = fold(text);
    fold(query).split_whitespace().all(|w| text.contains(w))
}

/// Les rappels de l'accueil qui répondent à la recherche : à venir, le plus proche en tête, puis terminés, le dernier en tête.
pub fn split_reminders<'a>(reminders: &'a [Reminder], query: &str) -> (Vec<&'a Reminder>, Vec<&'a Reminder>) {
    let (mut done, mut active): (Vec<_>, Vec<_>) = reminders.iter().filter(|r| has_words(&r.text, query)).partition(|r| r.done);
    active.sort_by(|a, b| a.at.cmp(&b.at));
    done.sort_by_key(|r| std::cmp::Reverse(r.done_at));
    (active, done)
}

/// Termine les rappels annoncés depuis un jour ; `true` si l'un d'eux a changé.
pub fn finish_reminders(d: &mut Data, now: &str, now_ms: u64) -> bool {
    let mut changed = false;
    for r in d.reminders.iter_mut().filter(|r| !r.done && r.notified && r.expired(now)) {
        (r.done, r.done_at) = (true, now_ms);
        changed = true;
    }
    changed
}

/// Les tâches qui répondent à la recherche : les actives dans leur ordre, puis les terminées, la dernière cochée en tête.
pub fn split_tasks<'a>(tasks: &'a [Check], query: &str) -> (Vec<&'a Check>, Vec<&'a Check>) {
    let (mut done, active): (Vec<_>, Vec<_>) = tasks.iter().filter(|t| has_words(&t.text, query)).partition(|t| t.done);
    done.sort_by_key(|t| std::cmp::Reverse(t.done_at));
    (active, done)
}

/// L'adresse telle qu'on l'ouvre : `http` ou `https` seulement, pour qu'une saisie ne devienne jamais une option du navigateur
/// ni un programme à lancer. Sans schéma, `https://`.
pub fn clean_url(s: &str) -> Option<String> {
    let s = s.trim();
    if s.is_empty() || s.chars().any(|c| c.is_whitespace() || c.is_control() || c == '"') {
        return None;
    }
    let low = s.to_ascii_lowercase();
    let full = if low.starts_with("http://") || low.starts_with("https://") {
        s.to_string()
    } else if low.contains("://") || s.starts_with('-') || s.starts_with('/') {
        return None;
    } else {
        format!("https://{s}")
    };
    let host = host_of(&full);
    (!host.is_empty() && (host.contains('.') || host.contains(':') || host == "localhost" || low.starts_with("http"))).then_some(full)
}

/// `hôte[:port]` d'une adresse.
pub fn host_of(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |x| x.1);
    let auth = rest.split(['/', '?', '#']).next().unwrap_or("");
    auth.rsplit('@').next().unwrap_or("")
}

/// `schéma://hôte[:port]`.
pub fn origin_of(url: &str) -> String {
    let scheme = url.split_once("://").map_or("https", |x| x.0);
    format!("{scheme}://{}", host_of(url))
}

fn days_in(y: u32, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400)) => 29,
        2 => 28,
        _ => 0,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Day {
    pub y: u32,
    pub m: u32,
    pub d: u32,
}

impl Day {
    pub fn iso(self) -> String {
        format!("{:04}-{:02}-{:02}", self.y, self.m, self.d)
    }

    pub fn parse_iso(s: &str) -> Option<Day> {
        let mut it = s.get(..10)?.split('-').map(|x| x.parse::<u32>().ok());
        let day = Day { y: it.next()??, m: it.next()??, d: it.next()?? };
        day.valid().then_some(day)
    }

    /// « 5/3 », « 05/03/2027 », « 5/3/27 » ; sans année : la prochaine fois que ce jour tombe.
    pub fn parse_fr(s: &str, today: Day) -> Option<Day> {
        Self::parse(s, today, false)
    }

    /// La même saisie pour une date de fin ; sans année : la dernière fois que ce jour est tombé.
    pub fn parse_fr_past(s: &str, today: Day) -> Option<Day> {
        Self::parse(s, today, true)
    }

    fn parse(s: &str, today: Day, past: bool) -> Option<Day> {
        let v: Vec<&str> = s.trim().split(['/', '.', '-']).collect();
        if v.len() < 2 || v.len() > 3 {
            return None;
        }
        let n = |x: &str| x.trim().parse::<u32>().ok();
        let mut day = Day { d: n(v[0])?, m: n(v[1])?, y: today.y };
        match v.get(2) {
            Some(y) => day.y = n(y).map(|y| if y < 100 { y + 2000 } else { y })?,
            None if past && (day.m, day.d) > (today.m, today.d) => day.y -= 1,
            None if !past && (day.m, day.d) < (today.m, today.d) => day.y += 1,
            None => {}
        }
        (day.valid() && (2000..=2100).contains(&day.y)).then_some(day)
    }

    fn valid(self) -> bool {
        self.d >= 1 && self.d <= days_in(self.y, self.m)
    }

    pub fn fr(self) -> String {
        format!("{:02}/{:02}/{:04}", self.d, self.m, self.y)
    }

    pub fn plus(self, n: u32) -> Day {
        let mut x = self;
        for _ in 0..n {
            x.d += 1;
            if x.d > days_in(x.y, x.m) {
                x.d = 1;
                x.m += 1;
                if x.m > 12 {
                    x.m = 1;
                    x.y += 1;
                }
            }
        }
        x
    }

    /// 0 = lundi.
    pub fn weekday(self) -> u32 {
        const T: [u32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
        let y = if self.m < 3 { self.y - 1 } else { self.y };
        let sunday0 = (y + y / 4 - y / 100 + y / 400 + T[(self.m - 1) as usize] + self.d) % 7;
        (sunday0 + 6) % 7
    }

    pub fn month_len(self) -> u32 {
        days_in(self.y, self.m)
    }

    /// Le premier jour du mois voisin (`delta` = 1 ou -1).
    pub fn month_shift(self, delta: i32) -> Day {
        let n = (self.y * 12 + self.m - 1) as i32 + delta;
        Day { y: (n / 12) as u32, m: (n % 12) as u32 + 1, d: 1 }
    }
}

/// « 14:30 », « 14h30 », « 14h », « 9 » -> « HH:MM ».
pub fn parse_time(s: &str) -> Option<String> {
    let s = s.trim().to_lowercase().replace('h', ":");
    let (h, m) = s.split_once(':').unwrap_or((&s, ""));
    let h: u32 = h.trim().parse().ok()?;
    let m: u32 = if m.trim().is_empty() { 0 } else { m.trim().parse().ok()? };
    (h < 24 && m < 60).then(|| format!("{h:02}:{m:02}"))
}

/// « AAAA-MM-JJ HH:MM » -> « JJ/MM/AAAA à HH:MM ».
pub fn when_fr(at: &str) -> String {
    match Day::parse_iso(at) {
        Some(d) => format!("{} à {}", d.fr(), at.get(11..).unwrap_or("")),
        None => at.to_string(),
    }
}

/// Une notification à montrer : le projet concerné (aucun pour un rappel de l'accueil) et son texte.
#[derive(Debug, PartialEq)]
pub struct Due {
    pub project: Option<u64>,
    /// Le rappel annoncé ; aucun pour la date d'un projet.
    pub reminder: Option<u64>,
    pub name: String,
    pub text: String,
}

/// Un projet planifié ou en attente dont la date est arrivée passe « En cours » ; `true` si l'un d'eux a changé. Sa date reste : elle
/// sert à l'annoncer et à la pastille du jour.
pub fn start_due(d: &mut Data, today: Day) -> bool {
    let mut changed = false;
    for p in d.projects.iter_mut().filter(|p| matches!(p.state, State::Planifie | State::EnAttente)) {
        if Day::parse_iso(&p.date).is_some_and(|day| day <= today) {
            p.state = State::EnCours;
            changed = true;
        }
    }
    changed
}

/// L'heure à laquelle un projet passé « En cours » à sa date est annoncé.
const DATE_HOUR: &str = "09:00";

/// Les rappels et dates arrivés à `now` (« AAAA-MM-JJ HH:MM »), marqués comme annoncés. Ceux manqués (poste éteint) y sont.
/// Un projet terminé ne prévient plus.
pub fn take_due(d: &mut Data, now: &str) -> Vec<Due> {
    let mut out = vec![];
    for r in d.reminders.iter_mut().filter(|r| !r.done && !r.notified && r.at.as_str() <= now) {
        r.notified = true;
        out.push(Due { project: None, reminder: Some(r.id), name: "Rappel".into(), text: r.text.clone() });
    }
    for p in d.projects.iter_mut().filter(|p| p.state != State::Termine) {
        let name = p.label();
        for r in p.reminders.iter_mut().filter(|r| !r.notified && r.at.as_str() <= now) {
            r.notified = true;
            out.push(Due { project: Some(p.id), reminder: Some(r.id), name: name.clone(), text: r.text.clone() });
        }
        if p.state == State::EnCours
            && !p.date.is_empty()
            && !p.date_notified
            && format!("{} {DATE_HOUR}", p.date).as_str() <= now
        {
            p.date_notified = true;
            out.push(Due { project: Some(p.id), reminder: None, name: name.clone(), text: format!("Passé en cours, comme prévu le {}", Day::parse_iso(&p.date).map_or(p.date.clone(), Day::fr)) });
        }
    }
    out
}

/// La notification n'est pas partie : ce rappel, et lui seul, redevient à annoncer.
pub fn announce_again(d: &mut Data, due: &Due) {
    let list = match due.project {
        None => &mut d.reminders,
        Some(id) => {
            let Some(p) = d.project_mut(id) else { return };
            if due.reminder.is_none() {
                p.date_notified = false;
            }
            &mut p.reminders
        }
    };
    if let Some(r) = list.iter_mut().find(|r| Some(r.id) == due.reminder) {
        r.notified = false;
    }
}

pub fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    let (mut acc, mut bits) = (0u32, 0);
    for c in s.bytes().filter(|c| !c.is_ascii_whitespace() && *c != b'=') {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        acc = acc << 6 | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests;
