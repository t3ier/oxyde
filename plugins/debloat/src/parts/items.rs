//! Les actions unitaires (page « Appliquer la sélection »).
use super::*;

pub(super) enum ItemAct {
    Svc(&'static str, &'static str),
    Reg(RegItem),
    Tasks(Vec<String>),
    Defender,
}

pub(super) struct Item {
    pub(super) id: String,
    pub(super) group: Group,
    pub(super) title: String,
    pub(super) change: String,
    pub(super) why: String,
    pub(super) in_place: bool,
    pub(super) act: ItemAct,
}

pub(super) fn up(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// The category a group's actions are listed under, in the order the page shows them.
pub(super) fn category(g: Group) -> (&'static str, u8) {
    match g {
        Group::Base | Group::Privacy | Group::Tasks => ("Télémétrie et confidentialité", 0),
        Group::Interface => ("Interface de Windows", 1),
        Group::Widgets => ("Widgets", 1),
        Group::Edge => ("Microsoft Edge", 2),
        Group::Gaming => ("Jeux", 3),
        Group::Services => ("Services inutiles", 4),
        Group::Background => ("Arrière-plan", 5),
        Group::Updaters => ("Mises à jour tierces désactivées", 6),
        Group::Defender | Group::Vbs | Group::LegacyNtfs | Group::LegacyDns => ("Sécurité (réduit la protection)", 7),
    }
}

pub(super) fn risk(g: Group) -> u8 {
    match g {
        Group::Defender | Group::Vbs => 2,
        Group::Services | Group::Updaters | Group::Background | Group::Edge | Group::Tasks => 1,
        _ => 0,
    }
}

/// Every single action of every group that makes sense on this PC (a service that does not exist is not listed).
pub(super) fn items() -> Vec<Item> {
    let mut v = vec![];
    for g in ALL {
        for (n, why) in g.svcs() {
            let Some(mode) = start_mode(n) else { continue };
            v.push(Item { id: format!("{}:s:{n}", g.name()), group: g, title: up(why), change: format!("Service {n} : démarrage « {mode} » → désactivé"), why: why.into(), in_place: mode == "disabled", act: ItemAct::Svc(n, why) });
        }
        for (i, r) in g.regs_of().into_iter().enumerate() {
            let (key, value, data, why) = r;
            let (now, in_place) = match reg_val(key, value) {
                Val::Dword(d) => (d.to_string(), d == data),
                Val::Missing => ("(absent)".to_string(), false),
                Val::Other => ("(autre type)".to_string(), false),
            };
            let in_place = in_place || replaces(key, value).is_some_and(|(k, v, d)| reg_val(k, v) == Val::Dword(d));
            v.push(Item { id: format!("{}:r:{i}", g.name()), group: g, title: up(why), change: format!("{value} : {now} → {data} ({})", key.split('\\').next().unwrap_or("")), why: why.into(), in_place, act: ItemAct::Reg(r) });
        }
        match g {
            Group::Updaters => {
                let t = updater_tasks();
                if !t.is_empty() {
                    let in_place = t.iter().all(|x| task_enabled(x) == Some(false));
                    v.push(Item { id: "updaters:tasks".into(), group: g, title: format!("Tâches planifiées de mise à jour ({})", t.len()), change: "Tâches planifiées des programmes tiers : activée → désactivée".into(), why: "mises à jour automatiques des programmes tiers".into(), in_place, act: ItemAct::Tasks(t) });
                }
            }
            Group::Tasks => {
                for t in telemetry_tasks() {
                    let short = t.rsplit('\\').next().unwrap_or(&t).to_string();
                    v.push(Item { id: format!("tasks:t:{t}"), group: g, title: format!("Tâche « {short} »"), change: format!("Tâche planifiée {t} : activée → désactivée"), why: "collecte de télémétrie ou de diagnostics".into(), in_place: task_enabled(&t) == Some(false), act: ItemAct::Tasks(vec![t]) });
                }
            }
            Group::Defender => v.push(Item { id: "defender:all".into(), group: g, title: "Exclure de l'analyse les dossiers de compilation et de jeux".into(), change: "Exclusions de Defender : caches (.cargo, .rustup, npm, pip, NuGet, Gradle), bibliothèques Steam et Epic, cargo.exe et rustc.exe".into(), why: "compilations et chargements de jeux plus rapides".into(), in_place: g.applied(), act: ItemAct::Defender }),
            _ => {}
        }
    }
    v
}

/// Ce qui démontre l'effet d'une action : la documentation de Microsoft (stratégie ou réglage de Paramètres que la valeur
/// pilote) ou ce qu'on constate sur le PC. None = pas de preuve : l'action n'a pas sa place dans le catalogue (test).
pub(super) fn evidence(act: &ItemAct) -> Option<&'static str> {
    const TOGGLE: &str = "C'est la valeur qu'écrit l'interrupteur correspondant de Paramètres : il passe sur Désactivé.";
    const EDGE_POLICY: &str = "Stratégie d'Edge documentée par Microsoft ; elle apparaît dans edge://policy.";
    Some(match act {
        ItemAct::Svc(n, _) => match *n {
            "DiagTrack" => "Le service « Expériences des utilisateurs connectés et télémétrie » n'apparaît plus parmi les services en cours du Gestionnaire des tâches.",
            "MapsBroker" => "Service en démarrage automatique différé : il n'est plus lancé à chaque démarrage (onglet Services du Gestionnaire des tâches).",
            "SSDPSRV" => "Le port UDP 1900 n'est plus en écoute (netstat -an).",
            "upnphost" => "Le port TCP 2869 n'est plus en écoute (netstat -an).",
            "lfsvc" => "Paramètres > Confidentialité > Localisation indique que la localisation est indisponible.",
            // un service de mise à jour tiers n'est listé que s'il est installé : son arrêt se voit dans les services
            _ if upd_services().iter().any(|(s, _)| s == n) => "Ce service démarrait avec Windows : il n'apparaît plus parmi les services en cours du Gestionnaire des tâches.",
            _ => return None,
        },
        ItemAct::Reg((k, v, _, _)) => match *v {
            "AllowTelemetry" => "Stratégie « Autoriser les données de diagnostic » documentée par Microsoft ; Paramètres > Confidentialité > Diagnostics affiche le niveau imposé.",
            "DoNotShowFeedbackNotifications" => "Stratégie « Ne pas afficher les notifications de commentaires » documentée par Microsoft ; la fréquence des commentaires est grisée dans Paramètres.",
            "DisableAIDataAnalysis" => "Stratégie de Recall documentée par Microsoft (« Désactiver l'enregistrement des captures instantanées ») ; sans objet sur un PC qui n'est pas Copilot+.",
            "DisableClickToDo" => "Stratégie de Click to Do documentée par Microsoft ; sans objet sur un PC qui n'est pas Copilot+.",
            "DisableCloudOptimizedContent" => "Stratégie « Désactiver le contenu optimisé pour le cloud » documentée par Microsoft.",
            "DisableConsumerAccountStateContent" => "Stratégie « Désactiver le contenu d'état du compte consommateur » documentée par Microsoft ; les bannières disparaissent de l'accueil de Paramètres.",
            "DisabledByGroupPolicy" => "Stratégie « Désactiver l'identifiant de publicité » documentée par Microsoft ; l'interrupteur est grisé dans Paramètres > Confidentialité > Général.",
            "PublishUserActivities" | "UploadUserActivities" => "Stratégie de l'historique d'activité documentée par Microsoft ; Paramètres > Confidentialité > Historique d'activité est grisé.",
            "AllowGameDVR" => "Stratégie « Activer ou désactiver l'enregistrement et la diffusion de jeux Windows » documentée par Microsoft.",
            "StartupBoostEnabled" | "BackgroundModeEnabled" => "Stratégie d'Edge documentée par Microsoft ; plus aucun msedge.exe dans le Gestionnaire des tâches quand Edge est fermé.",
            "DisableSearchBoxSuggestions" => "Stratégie documentée par Microsoft ; une recherche dans Démarrer ne montre plus de résultats Bing.",
            "LetAppsRunInBackground" => "Stratégie « Permettre aux applications Windows de s'exécuter en arrière-plan » documentée par Microsoft.",
            "DODownloadMode" => "Stratégie d'Optimisation de la distribution documentée par Microsoft (mode 0 : HTTP seul) ; Paramètres > Windows Update > Optimisation de la distribution est grisé.",
            "DisableInventory" => "Stratégie « Désactiver le collecteur d'inventaire » documentée par Microsoft.",
            "AITEnable" => "Stratégie « Désactiver la télémétrie applicative » documentée par Microsoft.",
            "Disabled" => "Stratégie « Désactiver le rapport d'erreurs Windows » documentée par Microsoft.",
            "LimitDiagnosticLogCollection" => "Stratégie « Limiter la collecte des journaux de diagnostic » documentée par Microsoft.",
            "DisableOneSettingsDownloads" => "Stratégie « Désactiver les téléchargements OneSettings » documentée par Microsoft.",
            "DisableWidgetsBoard" => "Stratégie « Désactiver un tableau de widgets » documentée par Microsoft ; le bouton Widgets disparaît de la barre des tâches.",
            "DisableWidgetsOnLockScreen" => "Stratégie « Désactiver les widgets sur l'écran de verrouillage » documentée par Microsoft.",
            "DisableCocreator" | "DisableImageCreator" | "DisableGenerativeFill" => "Stratégie de Paint documentée par Microsoft ; le bouton disparaît de Paint.",
            "DisableAIFeatures" => "Stratégie du Bloc-notes documentée par Microsoft ; le menu Copilot disparaît du Bloc-notes.",
            "EnableVirtualizationBasedSecurity" => "Informations système (msinfo32) indique « Sécurité basée sur la virtualisation : non activée » après le redémarrage ; Microsoft reconnaît son coût en jeu.",
            "Enabled" if k.ends_with("HypervisorEnforcedCodeIntegrity") => "Sécurité Windows > Isolation du noyau montre l'intégrité de la mémoire désactivée après le redémarrage ; Microsoft reconnaît son coût en jeu.",
            "GameDVR_Enabled" | "AppCaptureEnabled" => "C'est la valeur de Paramètres > Jeux > Captures (« Enregistrer ce qui s'est passé ») : l'interrupteur passe sur Désactivé.",
            _ if k.starts_with(r"HKLM\SOFTWARE\Policies\Microsoft\Edge") => EDGE_POLICY,
            // le reste : les interrupteurs de Paramètres (confidentialité, notifications, personnalisation) et de l'Explorateur
            "Enabled" | "TailoredExperiencesWithDiagnosticDataEnabled" | "HttpAcceptLanguageOptOut" | "Start_TrackProgs" | "ShowSyncProviderNotifications" | "ScoobeSystemSettingEnabled" | "Start_IrisRecommendations"
            | "Start_AccountNotifications" | "IsDynamicSearchBoxEnabled" | "RotatingLockScreenOverlayEnabled" => TOGGLE,
            _ if v.starts_with("SubscribedContent-") => TOGGLE,
            _ => return None,
        },
        ItemAct::Tasks(t) if t.len() == 1 && t[0].to_lowercase().contains("compatibility appraiser") => "La tâche ne lance plus CompatTelRunner.exe, connu pour ses pics de processeur et de disque ; le Planificateur de tâches l'affiche désactivée.",
        ItemAct::Tasks(_) => "Le Planificateur de tâches affiche la tâche désactivée : sa dernière exécution ne change plus.",
        ItemAct::Defender => "Microsoft documente le coût de l'analyse en temps réel sur les compilations (d'où ses exclusions et son mode performances) ; les exclusions sont listées dans Sécurité Windows.",
    })
}

/// What one action gains (with what demonstrates it) and what it can break, written for that action (not the group): the specific
/// case when known, else built from what the action does.
pub(super) fn item_texts(i: &Item) -> (String, String) {
    let gain = format!("{}. {}", up(&i.why), evidence(&i.act).unwrap_or_default());
    let named = match &i.act {
        ItemAct::Svc(n, _) => match *n {
            "DiagTrack" => Some("Les diagnostics de Windows Update envoyés à Microsoft deviennent moins précis ; rien d'utile au quotidien ne s'arrête."),
            "MapsBroker" => Some("Les cartes hors connexion de l'application Cartes ne se mettent plus à jour."),
            "lfsvc" => Some("Aucune application ne peut plus vous géolocaliser : Météo, Cartes, « Localiser mon appareil » et le fuseau horaire automatique."),
            "SSDPSRV" | "upnphost" => Some("Certains jeux, imprimantes et téléviseurs ne se trouvent plus automatiquement sur le réseau (UPnP, DLNA)."),
            _ if upd_services().iter().any(|(s, _)| s == n) => Some("Ce programme ne se met plus à jour seul : une version ancienne peut garder une faille connue."),
            _ => None,
        }
        .map(String::from),
        ItemAct::Reg((k, v, _, _)) => match *v {
            "DisableAIDataAnalysis" => Some("Recall n'enregistre plus l'écran : sa recherche dans l'historique n'existe plus."),
            "AllowTelemetry" => Some("Les données obligatoires partent toujours : seule l'édition Entreprise permet de tout couper. Certains diagnostics de Windows Update deviennent moins précis."),
            "AllowGameDVR" | "GameDVR_Enabled" | "AppCaptureEnabled" => Some("La Xbox Game Bar ne peut plus enregistrer de clips vidéo de vos parties."),
            "PublishUserActivities" | "UploadUserActivities" => Some("Reprendre une activité sur un autre appareil ne fonctionne plus."),
            "EnableVirtualizationBasedSecurity" => Some("Le noyau est moins bien protégé contre les pilotes malveillants ; effet après un redémarrage."),
            "Enabled" if k.ends_with("HypervisorEnforcedCodeIntegrity") => Some("Un pilote malveillant peut s'exécuter dans le noyau ; certains jeux à anti-triche refusent de démarrer. Effet après un redémarrage."),
            "DisableSearchBoxSuggestions" => Some("La recherche de Démarrer n'affiche plus de résultats Internet, et l'Explorateur de Windows ne garde plus vos recherches récentes."),
            "StartupBoostEnabled" | "BackgroundModeEnabled" => Some("Edge démarre un peu plus lentement et ne tient plus ses notifications ouvertes une fois fermé."),
            "LetAppsRunInBackground" => Some("Les applications du Store fermées n'envoient plus de notifications (courrier, calendrier, messagerie)."),
            "DODownloadMode" => Some("Les mises à jour ne viennent plus que des serveurs de Microsoft : un peu plus lent sur un réseau de plusieurs PC."),
            "Disabled" => Some("Microsoft ne reçoit plus vos plantages : un bogue sera plus difficile à lui signaler."),
            "Start_TrackProgs" => Some("Démarrer n'affiche plus la liste des applications les plus utilisées."),
            "Enabled" if k.ends_with("TIPC") => Some("Les suggestions de saisie sont moins personnalisées."),
            "DisableWidgetsBoard" => Some("Win + W n'ouvre plus rien."),
            "DisableWidgetsOnLockScreen" => Some("La météo n'apparaît plus sur l'écran de verrouillage."),
            "HubsSidebarEnabled" => Some("Toute la barre latérale d'Edge disparaît, pas seulement Copilot."),
            "NewTabPageContentEnabled" => Some("La page Nouvel onglet d'Edge reste sans actualités ; on ne peut plus les réactiver dans Edge."),
            "DisableCocreator" | "DisableImageCreator" | "DisableGenerativeFill" | "DisableAIFeatures" | "DisableClickToDo" => Some("Cette fonction IA n'est plus proposée tant que l'action est en place."),
            _ if k.starts_with(r"HKLM\SOFTWARE\Policies\Microsoft\Edge") => Some("Le réglage est verrouillé dans Edge, qui affiche « géré par votre organisation »."),
            _ => None,
        }
        .map(String::from),
        ItemAct::Tasks(t) if t.len() == 1 && t[0].to_lowercase().contains("maps") => Some("Les cartes hors connexion ne se mettent plus à jour seules.".to_string()),
        ItemAct::Tasks(t) if t.len() == 1 && t[0].to_lowercase().contains("appraiser") => Some("Windows Update évalue moins précisément la compatibilité du PC avant une mise à niveau.".to_string()),
        ItemAct::Tasks(t) => Some(if t.len() > 1 { "Ces tâches ne s'exécutent plus : les programmes concernés ne se mettront à jour qu'à votre demande.".to_string() } else { "Microsoft ne reçoit plus ces données ; une mise à jour majeure de Windows peut réactiver la tâche.".to_string() }),
        ItemAct::Defender => Some("Un fichier malveillant déposé dans ces dossiers ne serait pas analysé à l'ouverture.".to_string()),
    };
    let warn = named.unwrap_or_else(|| match &i.act {
        ItemAct::Svc(n, _) => format!("Ce qui dépend de « {n} » ({}) ne fonctionne plus tant qu'il est désactivé.", i.why),
        ItemAct::Reg(_) => "Aucune conséquence connue pour un usage normal.".to_string(),
        _ => String::new(),
    });
    (gain, warn)
}

/// Why an action may not have been applied, in words (what the likeliest cause is for that kind of action).
pub(super) fn failure_reason(act: &ItemAct) -> &'static str {
    match act {
        ItemAct::Svc(..) => "Windows protège ce service ou un autre programme le verrouille",
        ItemAct::Reg(_) => "Windows refuse ce changement, même à un administrateur (valeur protégée par le système ou par votre organisation)",
        ItemAct::Tasks(_) => "la tâche planifiée est protégée par le système ou n'existe plus",
        ItemAct::Defender => "la protection contre les falsifications de Defender refuse les exclusions ; désactivez-la dans Sécurité Windows",
    }
}

pub(super) fn item_lines() -> Vec<String> {
    let clean = |s: &str| s.replace(['|', '\n', '\r'], "/");
    items().iter().map(|i| {
        let (cat, order) = category(i.group);
        let (gain, warn) = item_texts(i);
        format!("{}|{cat}|{order}|{}|{}|{}|{}|{}|{}|{}", i.id, clean(&i.title), clean(&i.change), clean(&i.why), risk(i.group), i.in_place as u8, clean(&gain), clean(&warn))
    }).collect()
}

/// Applies the listed actions, each through the journal of its group (so `--undo <group>` restores them). Actions already in place are skipped.
pub(super) fn apply_items(ids: &[String]) -> Result<(), String> {
    let all = items();
    let mut failed = 0;
    for g in ALL {
        let mine: Vec<&Item> = ids.iter().filter_map(|id| all.iter().find(|i| &i.id == id)).filter(|i| i.group == g && !i.in_place).collect();
        if mine.is_empty() {
            continue;
        }
        if matches!(g, Group::Defender | Group::Vbs) {
            println!("{SECURITY_WARNING}");
        }
        let name = g.journal().ok_or("groupe supprimé")?;
        let j = Journal::open(&name).map_err(|e| format!("{e} (lancez en administrateur)"))?;
        for i in mine {
            println!("{}", i.title);
            let n = match &i.act {
                ItemAct::Svc(n, why) => apply_services(&[(*n, *why)], &j)?,
                ItemAct::Reg(r) => apply_regs(&[*r], &j)?,
                ItemAct::Tasks(t) => disable_tasks(t, &j)?,
                ItemAct::Defender => apply_defender(&j)?,
            };
            if n > 0 {
                println!("NONAPPLIQUE|{}|{}", i.title, failure_reason(&i.act));
            }
            failed += n;
        }
        if g == Group::Widgets {
            stop_widgets();
        }
    }
    if failed > 0 { Err(format!("{failed} modification(s) en échec")) } else { Ok(()) }
}

/// Puts the listed actions back, one by one: the value the group's journal recorded before the change; without a record (the change
/// was made by something else) Windows' default: registry value deleted, task enabled, service on demand. The journal keeps its lines,
/// so the group's `--undo` still works and a later re-apply restores the same original.
pub(super) fn undo_items(ids: &[String]) -> Result<(), String> {
    let all = items();
    let mut failed = 0;
    for g in ALL {
        let mine: Vec<&Item> = ids.iter().filter_map(|id| all.iter().find(|i| &i.id == id)).filter(|i| i.group == g && i.in_place).collect();
        if mine.is_empty() {
            continue;
        }
        if g == Group::Defender {
            println!("Exclusions de Defender");
            undo(g)?; // one action stands for the whole group
            continue;
        }
        // un journal illisible n'est pas un journal vide : le défaut de Windows remplacerait l'ancienne valeur
        let entries = g.journal().map_or(Ok(vec![]), |n| Journal::open(&n)?.entries())?;
        for i in mine {
            println!("{}", i.title);
            let wanted: Vec<Entry> = match &i.act {
                ItemAct::Svc(n, _) => vec![Entry::Svc { name: n.to_string(), mode: String::new() }, Entry::SvcRun { name: n.to_string() }],
                ItemAct::Reg((k, v, _, _)) => {
                    let former = replaces(k, v).map(|(k, v, _)| (k, v));
                    [(*k, *v)].into_iter().chain(former).map(|(k, v)| Entry::Reg { key: k.to_string(), name: v.to_string(), old: None }).collect()
                }
                ItemAct::Tasks(t) => t.iter().map(|p| Entry::TaskOff { path: p.clone() }).collect(),
                ItemAct::Defender => vec![],
            };
            let mut found = false;
            for e in entries.iter().rev().filter(|e| wanted.iter().any(|w| w.same(e))) {
                found = true;
                if let Err(m) = restore_entry(e) {
                    println!("NONAPPLIQUE|{}|{m}", i.title);
                    failed += 1;
                }
            }
            if found {
                continue;
            }
            // no record: Windows' own default
            let ok = match &i.act {
                ItemAct::Svc(n, _) => svc::set_start(n, "demand"),
                ItemAct::Reg((k, v, _, _)) => reg::delete_value(&reg::user_path(k), v),
                ItemAct::Tasks(t) => t.iter().all(|p| run("schtasks.exe", &["/change", "/tn", p, "/enable"]).0),
                ItemAct::Defender => true,
            };
            if !ok {
                println!("NONAPPLIQUE|{}|{}", i.title, failure_reason(&i.act));
                failed += 1;
            }
        }
    }
    if failed > 0 { Err(format!("{failed} action(s) non rétablie(s)")) } else { Ok(()) }
}
