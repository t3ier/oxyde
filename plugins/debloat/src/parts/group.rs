//! Les groupes et leur description.
use super::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Group {
    Base,
    Updaters,
    Background,
    Privacy,
    Interface,
    Widgets,
    Edge,
    Gaming,
    Services,
    Tasks,
    Defender,
    Vbs,
    /// Removed groups: only `--undo` / `--status` of an older journal.
    LegacyNtfs,
    LegacyDns,
}

pub(super) const ALL: [Group; 12] = [
    Group::Base,
    Group::Updaters,
    Group::Background,
    Group::Privacy,
    Group::Interface,
    Group::Widgets,
    Group::Edge,
    Group::Gaming,
    Group::Services,
    Group::Tasks,
    Group::Defender,
    Group::Vbs,
];

impl Group {
    pub(super) fn name(self) -> &'static str {
        match self {
            Group::Base => "base",
            Group::Updaters => "updaters",
            Group::Background => "background",
            Group::Privacy => "privacy",
            Group::Interface => "interface",
            Group::Widgets => "widgets",
            Group::Edge => "edge",
            Group::Gaming => "gaming",
            Group::Services => "services",
            Group::Tasks => "tasks",
            Group::Defender => "defender",
            Group::Vbs => "vbs",
            Group::LegacyNtfs => "ntfs",
            Group::LegacyDns => "dns",
        }
    }
    /// The groups `--apply` knows (the base one has no name on the command line).
    pub(super) fn parse(s: &str) -> Option<Group> {
        ALL.iter().copied().find(|g| *g != Group::Base && g.name() == s)
    }
    /// `parse` plus the removed groups (undo/status only).
    pub(super) fn parse_any(s: &str) -> Option<Group> {
        Group::parse(s).or(match s {
            "ntfs" => Some(Group::LegacyNtfs),
            "dns" => Some(Group::LegacyDns),
            _ => None,
        })
    }
    pub(super) fn description(self) -> &'static str {
        match self {
            Group::Base => "Service de télémétrie arrêté, données de diagnostic au minimum, Edge hors de la mémoire une fois fermé, plus de résultats web ni de suggestions",
            Group::Updaters => "Services et tâches de mise à jour tiers désactivés (--with-winget ajoute une mise à niveau winget hebdomadaire)",
            Group::Background => "Applications du Store hors de l'arrière-plan, pas de partage de mises à jour en pair à pair",
            Group::Privacy => "Quinze réglages de plus : envois à Microsoft, suivi des lancements, publicité ciblée, écrans de promotion",
            Group::Interface => "Suggestions de Démarrer, de la recherche et de Paramètres retirées, fonctions IA de Paint et du Bloc-notes désactivées",
            Group::Widgets => "Panneau Widgets désactivé et son bouton retiré de la barre, processus arrêtés ; rien n'est remplacé",
            Group::Edge => "Barre latérale, recommandations, achats, Rewards et envois d'Edge désactivés par stratégie",
            Group::Gaming => "Pas d'enregistrement vidéo en arrière-plan pendant les jeux",
            Group::Services => "Découverte UPnP et géolocalisation désactivées",
            Group::Tasks => "Une quinzaine de tâches planifiées de télémétrie et de collecte désactivées",
            Group::Defender => "Exclusions de Defender pour les caches de compilation et les bibliothèques de jeux (RÉDUIT LA SÉCURITÉ)",
            Group::Vbs => "Sécurité basée sur la virtualisation et intégrité de la mémoire désactivées (RÉDUIT LA SÉCURITÉ)",
            Group::LegacyNtfs | Group::LegacyDns => "groupe supprimé (annulation uniquement)",
        }
    }
    /// The journal's file stem; None for a removed group (it only has the old file).
    pub(super) fn journal(self) -> Option<String> {
        match self {
            Group::Base => Some("debloat".into()),
            Group::LegacyNtfs | Group::LegacyDns => None,
            g => Some(format!("debloat-{}", g.name())),
        }
    }
    pub(super) fn legacy_file(self) -> PathBuf {
        let f = match self {
            Group::Base => "undo.txt".to_string(),
            g => format!("undo-{}.txt", g.name()),
        };
        PathBuf::from(env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".into())).join("oxyde-debloat").join(f)
    }
    pub(super) fn applied(self) -> bool {
        self.journal().is_some_and(|n| Journal::open(&n).is_ok_and(|j| j.exists())) || self.legacy_file().is_file()
    }
}

impl Group {
    pub(super) fn svcs(self) -> Vec<(&'static str, &'static str)> {
        match self {
            Group::Base => services(),
            Group::Updaters => upd_services(),
            Group::Services => extra_services(),
            _ => vec![],
        }
    }
    pub(super) fn regs_of(self) -> Vec<RegItem> {
        match self {
            Group::Base => regs(),
            Group::Background => bg_regs(),
            Group::Privacy => privacy_regs(),
            Group::Interface => interface_regs(),
            Group::Widgets => widgets_regs(),
            Group::Edge => edge_regs(),
            Group::Gaming => gaming_regs(),
            Group::Vbs => vbs_regs(),
            _ => vec![],
        }
    }
    /// What the user gains, in one or two sentences.
    pub(super) fn gain(self) -> &'static str {
        match self {
            Group::Base => "Le service de télémétrie et les processus d'Edge ne restent plus en mémoire, moins de données quittent le PC, et la recherche de Démarrer redevient locale.",
            Group::Updaters => "Quelques services et tâches en moins au démarrage et en arrière-plan : de la mémoire libérée et un démarrage un peu plus court.",
            Group::Background => "Moins de processus qui tournent sans que vous les utilisiez, et une connexion qui ne sert plus à envoyer des mises à jour à d'autres PC.",
            Group::Privacy => "Moins d'informations sur vos logiciels et vos habitudes quittent le PC, et la publicité n'est plus ciblée.",
            Group::Interface => "Un menu Démarrer, une recherche et des Paramètres sans promotion, et des applications Windows sans fonction IA imposée.",
            Group::Widgets => "Widgets.exe et WidgetService.exe ne tournent plus (de la mémoire libérée, quelques dizaines de Mo en général), plus de panneau d'actualités ni de publicités sur la barre.",
            Group::Edge => "Un Edge plus sobre : moins de panneaux, aucune publicité, et moins d'envois vers Microsoft.",
            Group::Gaming => "Le jeu ne partage plus le processeur graphique ni le disque avec un enregistrement vidéo permanent.",
            Group::Services => "Deux ports d'écoute réseau fermés (UPnP) et plus aucune application ne peut localiser le PC.",
            Group::Tasks => "Moins de pics de disque et de processeur en arrière-plan (analyse de compatibilité, collecte de diagnostics) et moins de données envoyées.",
            Group::Defender => "Les compilations et les chargements de jeux vont nettement plus vite : Defender ne relit plus chaque fichier de ces dossiers.",
            Group::Vbs => "Un gain de quelques pour cent en jeu et en compilation sur certains processeurs, car l'hyperviseur de sécurité n'intercepte plus la mémoire.",
            Group::LegacyNtfs | Group::LegacyDns => "",
        }
    }
    /// The side effects, one per line.
    pub(super) fn warnings(self) -> &'static [&'static str] {
        match self {
            Group::Base => &[
                "Edge affiche « géré par votre organisation » tant que ses deux stratégies sont posées.",
                "Edge démarre un peu moins vite et n'affiche plus ses notifications une fois fermé.",
                "La recherche de Démarrer ne propose plus de résultats web.",
                "Recall et l'enregistrement de jeux par la Game Bar ne sont plus disponibles.",
            ],
            Group::Updaters => &[
                "Adobe, Dropbox, CCleaner, Opera, Zoom et OneDrive (tâches de mise à jour autonomes) ne se mettent plus à jour d'eux-mêmes : mettez-les à jour à la main ou avec l'option winget.",
                "Une version obsolète peut garder une faille de sécurité connue : vérifiez de temps en temps.",
                "Les navigateurs ne sont pas touchés : ils se mettent à jour seuls.",
            ],
            Group::Background => &[
                "Les applications du Store fermées ne reçoivent plus de notifications (messagerie, courrier, calendrier).",
                "Les mises à jour Windows ne sont plus partagées en pair à pair : le téléchargement se fait uniquement depuis Microsoft.",
            ],
            Group::Privacy => &[
                "Sans identifiant publicitaire, les publicités restent là mais sont moins pertinentes.",
                "La prédiction de saisie perd son apprentissage : les suggestions sont moins personnalisées.",
                "Sans rapports d'erreurs, Microsoft ne reçoit plus vos plantages : certains correctifs arrivent moins vite.",
                "Démarrer n'affiche plus la liste des applications les plus utilisées.",
            ],
            Group::Interface => &[
                "Windows ne vous suggère plus de nouvelles fonctions : vous les découvrirez dans Paramètres.",
                "Les fonctions IA de Paint (Cocreator, création d'images, remplissage génératif) et du Bloc-notes ne sont plus proposées.",
                "Certains réglages ne prennent effet qu'après une réouverture de session.",
            ],
            Group::Widgets => &[
                "Le raccourci Win + W n'ouvre plus rien : le panneau Widgets (météo, actualités, cartes) n'est plus disponible tant que le groupe est appliqué.",
                "Sur l'écran de verrouillage, la météo et les cartes d'actualités n'apparaissent plus.",
                "Le panneau et son bouton reviennent avec « Annuler » ; le bouton peut demander une réouverture de session.",
            ],
            Group::Edge => &[
                "Edge affiche « géré par votre organisation » : c'est normal, ce sont des stratégies.",
                "Ces réglages sont verrouillés dans Edge : on ne peut plus les modifier dans ses Paramètres tant que le groupe est appliqué.",
                "La barre latérale, Copilot et les outils d'achat disparaissent d'Edge.",
            ],
            Group::Gaming => &[
                "Plus d'enregistrement des « derniers instants » avec Xbox Game Bar (Win + Alt + R, clips automatiques).",
            ],
            Group::Services => &[
                "Plus de découverte UPnP : certains jeux, consoles et applications DLNA n'ouvrent plus tout seuls leurs ports ni ne trouvent les appareils du réseau.",
                "Plus de géolocalisation : Météo, Cartes, « Localiser mon appareil » et le fuseau horaire automatique ne savent plus où est le PC.",
            ],
            Group::Tasks => &[
                "Les rapports de compatibilité avant une mise à niveau de Windows deviennent moins précis.",
                "Les cartes hors connexion ne se mettent plus à jour seules.",
                "Une mise à jour majeure de Windows peut réactiver certaines tâches : relancez le groupe après.",
            ],
            Group::Defender => &[
                "Un logiciel malveillant placé dans ces dossiers (cache de compilation, bibliothèque de jeux) n'est plus détecté.",
                "N'ajoutez des exclusions que pour des dossiers dont vous maîtrisez le contenu.",
            ],
            Group::Vbs => &[
                "Sans l'intégrité de la mémoire, un pilote malveillant peut s'exécuter au niveau du noyau : c'est une défense de moins contre les attaques modernes.",
                "Credential Guard et certaines fonctions d'entreprise ne fonctionnent plus.",
                "Un redémarrage est nécessaire ; si VBS est verrouillé dans l'UEFI, rien ne change.",
                "Certains jeux à anti-triche récent exigent l'intégrité de la mémoire : ils pourraient refuser de démarrer.",
            ],
            Group::LegacyNtfs | Group::LegacyDns => &[],
        }
    }
    /// What the group does, item by item (for the « Informations » button).
    pub(super) fn changes(self) -> Vec<String> {
        let up = |s: &str| {
            let mut c = s.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        };
        let mut v: Vec<String> = self.svcs().iter().map(|(n, why)| format!("Service {n} désactivé : {why}")).collect();
        v.extend(self.regs_of().iter().map(|(_, _, _, why)| up(why)));
        match self {
            Group::Updaters => v.push("Tâches planifiées de mise à jour d'Adobe, Mozilla, Dropbox, CCleaner, Opera, Apple, OneDrive et Zoom désactivées".into()),
            Group::Tasks => v.extend(TELEMETRY_TASKS.iter().map(|t| format!("Tâche « {} » désactivée", t.rsplit('\\').next().unwrap_or(t)))),
            Group::Defender => v.extend(["Dossiers de compilation exclus de l'analyse (.cargo, .rustup, npm, pip, NuGet, Gradle, Maven…)".to_string(), "Bibliothèques Steam et Epic Games exclues de l'analyse".into(), "Processus cargo.exe et rustc.exe exclus".into()]),
            _ => {}
        }
        v
    }
}

/// Task paths of the installed tasks that belong to the telemetry list.
pub(super) fn telemetry_tasks() -> Vec<String> {
    installed_task_names().iter().filter(|n| TELEMETRY_TASKS.iter().any(|p| n.to_lowercase().starts_with(&p.to_lowercase()))).cloned().collect()
}

/// The `name|applied|description|gain|changes|warnings` lines: changes and warnings are joined with `¦`.
pub(super) fn list_lines(applied: impl Fn(Group) -> bool) -> Vec<String> {
    ALL.iter().map(|g| format!("{}|{}|{}|{}|{}|{}", g.name(), applied(*g) as u8, g.description(), g.gain(), g.changes().join("¦"), g.warnings().join("¦"))).collect()
}
