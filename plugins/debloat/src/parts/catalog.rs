//! Le catalogue : services, valeurs du registre, tâches par groupe.
//!
//! Règle d'entrée : une action n'est ici que si son effet est démontré, c'est-à-dire documenté par Microsoft (stratégie, réglage
//! de Paramètres) ou observable sur le PC (un processus, un service ou une tâche qui ne tourne plus). `items::evidence` dit
//! laquelle des deux pour chaque action, et un test refuse une action sans preuve. Ce qui a été retiré pour cette raison
//! (valeurs que Windows 11 ne lit plus, stratégies réservées à l'édition Entreprise, services qui ne tournaient déjà pas,
//! réglages au gain jamais mesuré) reste dans `LEGACY_*` : un ancien journal doit pouvoir être annulé.
pub(super) const SECURITY_WARNING: &str = "ATTENTION : cela réduit la sécurité du PC.";

// (service, what it is for)
pub(super) fn services() -> Vec<(&'static str, &'static str)> {
    vec![
        ("DiagTrack", "le service qui envoie les données de diagnostic à Microsoft est arrêté"),
        ("MapsBroker", "le service des cartes hors connexion ne démarre plus avec Windows"),
        // PcaSvc stays on (older games)
    ]
}

/// Services retirés du groupe de base : ils ne démarrent qu'à la demande (aucun gain à les désactiver) ou leur arrêt casse
/// plus qu'il ne rapporte (dépannage, barre des tâches). Seulement pour annuler un ancien journal.
pub(super) const LEGACY_SVCS: &[&str] = &["dmwappushservice", "RetailDemo", "WerSvc", "Fax", "DPS", "WdiServiceHost", "WdiSystemHost", "whesvc", "TrkWks", "WSAIFabricSvc"];

pub(super) type RegItem = (&'static str, &'static str, u32, &'static str);

const CDM: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager";
const ADVANCED: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
const EDGE: &str = r"HKLM\SOFTWARE\Policies\Microsoft\Edge";
const DATA: &str = r"HKLM\SOFTWARE\Policies\Microsoft\Windows\DataCollection";
const CLOUD: &str = r"HKLM\SOFTWARE\Policies\Microsoft\Windows\CloudContent";
const SYSTEM: &str = r"HKLM\SOFTWARE\Policies\Microsoft\Windows\System";
const WINDOWS_AI: &str = r"HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsAI";

// (key, value, DWORD data, what it does)
pub(super) fn regs() -> Vec<RegItem> {
    vec![
        (DATA, "AllowTelemetry", 0, "données de diagnostic réduites au niveau obligatoire, le plus bas que Windows Famille et Pro acceptent"),
        (DATA, "DoNotShowFeedbackNotifications", 1, "Windows ne demande plus votre avis par des notifications"),
        (WINDOWS_AI, "DisableAIDataAnalysis", 1, "Recall n'enregistre aucune capture de votre écran"),
        (CLOUD, "DisableCloudOptimizedContent", 1, "Microsoft n'épingle plus d'applications à la barre des tâches à distance"),
        (r"HKLM\SOFTWARE\Policies\Microsoft\Windows\AdvertisingInfo", "DisabledByGroupPolicy", 1, "les applications n'ont plus d'identifiant publicitaire pour vous suivre"),
        (SYSTEM, "PublishUserActivities", 0, "Windows n'enregistre plus l'historique de vos activités"),
        (r"HKLM\SOFTWARE\Policies\Microsoft\Windows\GameDVR", "AllowGameDVR", 0, "l'enregistrement vidéo des jeux par Windows est désactivé"),
        (EDGE, "StartupBoostEnabled", 0, "Edge ne se précharge plus à l'ouverture de session"),
        (EDGE, "BackgroundModeEnabled", 0, "Edge ne reste plus en mémoire après la fermeture de sa dernière fenêtre"),
        (r"HKCU\Software\Policies\Microsoft\Windows\Explorer", "DisableSearchBoxSuggestions", 1, "la recherche de Démarrer n'affiche plus de résultats web (Bing)"),
        (CDM, "SubscribedContent-338389Enabled", 0, "plus de notifications de conseils et de suggestions de Windows"),
        (CDM, "SubscribedContent-353694Enabled", 0, "plus de contenu suggéré dans Paramètres"),
        (CDM, "SubscribedContent-353696Enabled", 0, "plus de contenu suggéré dans Paramètres (seconde valeur du même réglage)"),
        (CDM, "RotatingLockScreenOverlayEnabled", 0, "plus d'anecdotes ni de conseils sur l'écran de verrouillage"),
    ]
}

/// (key, value) retirés des groupes écrits par l'ancien format de journal : seulement pour l'annuler.
pub(super) const LEGACY_REGS: &[(&str, &str)] = &[
    (r"HKLM\SYSTEM\CurrentControlSet\Control\FileSystem", "NtfsDisableLastAccessUpdate"),
    (r"HKLM\SYSTEM\CurrentControlSet\Control\FileSystem", "NtfsDisable8dot3NameCreation"),
    (r"HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsCopilot", "TurnOffWindowsCopilot"),
    (CLOUD, "DisableWindowsConsumerFeatures"),
    (CLOUD, "DisableSoftLanding"),
    (SYSTEM, "EnableActivityFeed"),
    (CDM, "SilentInstalledAppsEnabled"),
    (CDM, "PreInstalledAppsEnabled"),
    (CDM, "OemPreInstalledAppsEnabled"),
    (CDM, "SystemPaneSuggestionsEnabled"),
    (CDM, "SubscribedContent-338388Value"),
    (CDM, "SubscribedContent-338389Value"),
    (CDM, "SubscribedContent-353694Value"),
    (CDM, "SubscribedContent-353696Value"),
    (r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Serialize", "StartupDelayInMSec"),
];

/// Updater services of non-browser apps.
pub(super) fn upd_services() -> Vec<(&'static str, &'static str)> {
    vec![
        ("AdobeARMservice", "mise à jour d'Adobe Acrobat"),
        ("AdobeUpdateService", "mise à jour d'Adobe"),
        ("AGSService", "vérification Adobe Genuine Software"),
        ("AGMService", "Adobe Genuine Monitor"),
        ("MozillaMaintenance", "maintenance de Mozilla (Firefox se met toujours à jour lui-même pendant son exécution)"),
        ("dbupdate", "mise à jour de Dropbox"),
        ("dbupdatem", "mise à jour de Dropbox"),
        ("ccleaner", "mise à jour de CCleaner"),
        ("ccleanerm", "mise à jour de CCleaner"),
    ]
}

/// Scheduled tasks whose path starts with one of these (case ignored).
pub(super) const UPD_TASKS: &[&str] = &[
    r"\Adobe Acrobat Update Task",
    r"\AdobeGCInvoker",
    r"\Mozilla\Firefox Background Update",
    r"\Mozilla\Firefox Default Browser Agent",
    r"\DropboxUpdateTaskMachine",
    r"\CCleaner Update",
    r"\CCleanerSkipUAC",
    r"\Opera scheduled Autoupdate",
    r"\Opera GX scheduled Autoupdate",
    r"\Opera scheduled assistant Autoupdate",
    r"\AppleSoftwareUpdate",
    r"\OneDrive Standalone Update Task",
    r"\OneDrive Reporting Task",
    r"\ZoomUpdateTask",
];

/// The opt-in weekly task (`--with-winget`), and the path an older version created it under.
pub(super) const WINGET_TASK: &str = r"\Oxyde\Update apps";
pub(super) const LEGACY_WINGET_TASK: &str = r"\Oxyde\Update apps";

pub(super) fn bg_regs() -> Vec<RegItem> {
    vec![
        (r"HKLM\SOFTWARE\Policies\Microsoft\Windows\AppPrivacy", "LetAppsRunInBackground", 2, "les applications du Store ne s'exécutent plus en arrière-plan"),
        (r"HKLM\SOFTWARE\Policies\Microsoft\Windows\DeliveryOptimization", "DODownloadMode", 0, "les mises à jour ne sont plus envoyées à d'autres PC par votre connexion"),
    ]
}

/// « Vie privée, suite » : ce que le groupe de base ne couvre pas (envois à Microsoft, suivi local, publicité ciblée).
pub(super) fn privacy_regs() -> Vec<RegItem> {
    const APPCOMPAT: &str = r"HKLM\SOFTWARE\Policies\Microsoft\Windows\AppCompat";
    vec![
        (APPCOMPAT, "DisableInventory", 1, "l'inventaire de vos logiciels n'est plus envoyé à Microsoft"),
        (APPCOMPAT, "AITEnable", 0, "la télémétrie de compatibilité des applications est coupée"),
        (r"HKLM\SOFTWARE\Policies\Microsoft\Windows\Windows Error Reporting", "Disabled", 1, "les rapports d'erreurs ne sont plus envoyés à Microsoft"),
        (SYSTEM, "UploadUserActivities", 0, "l'historique de vos activités n'est plus envoyé à Microsoft"),
        (DATA, "LimitDiagnosticLogCollection", 1, "Windows n'envoie plus de journaux de diagnostic complémentaires"),
        (DATA, "DisableOneSettingsDownloads", 1, "Windows ne télécharge plus de réglages de télémétrie depuis Microsoft"),
        (r"HKCU\Software\Microsoft\Windows\CurrentVersion\AdvertisingInfo", "Enabled", 0, "identifiant publicitaire désactivé pour votre compte"),
        (r"HKCU\Software\Microsoft\Windows\CurrentVersion\Privacy", "TailoredExperiencesWithDiagnosticDataEnabled", 0, "vos données de diagnostic ne servent plus à personnaliser conseils et publicités"),
        (r"HKCU\Software\Microsoft\Input\TIPC", "Enabled", 0, "vos frappes et votre écriture ne sont plus envoyées à Microsoft"),
        (r"HKCU\Control Panel\International\User Profile", "HttpAcceptLanguageOptOut", 1, "les sites ne reçoivent plus la liste de vos langues"),
        (ADVANCED, "Start_TrackProgs", 0, "Windows ne suit plus les programmes que vous lancez"),
        (ADVANCED, "ShowSyncProviderNotifications", 0, "plus de publicité OneDrive ou Microsoft 365 dans l'Explorateur de Windows"),
        (r"HKCU\Software\Microsoft\Windows\CurrentVersion\UserProfileEngagement", "ScoobeSystemSettingEnabled", 0, "plus d'écran « Terminons la configuration de votre PC »"),
        (CDM, "SubscribedContent-310093Enabled", 0, "plus d'écran de bienvenue après une mise à jour"),
        (CDM, "SubscribedContent-338393Enabled", 0, "plus de contenu suggéré dans Paramètres (troisième valeur du même réglage)"),
    ]
}

/// Interface : les suggestions de Démarrer, de la recherche et de Paramètres, et les fonctions IA de Paint et du Bloc-notes.
pub(super) fn interface_regs() -> Vec<RegItem> {
    const PAINT: &str = r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\Paint";
    vec![
        (ADVANCED, "Start_IrisRecommendations", 0, "plus de recommandations d'applications ni d'astuces dans Démarrer"),
        (ADVANCED, "Start_AccountNotifications", 0, "plus de notifications de compte Microsoft dans Démarrer"),
        (r"HKCU\Software\Microsoft\Windows\CurrentVersion\SearchSettings", "IsDynamicSearchBoxEnabled", 0, "plus d'illustrations ni de contenu du jour dans la recherche"),
        (CLOUD, "DisableConsumerAccountStateContent", 1, "plus de bannières Microsoft 365 et OneDrive dans Paramètres"),
        (WINDOWS_AI, "DisableClickToDo", 1, "Click to Do (analyse de l'écran par l'IA) est désactivé"),
        (PAINT, "DisableCocreator", 1, "Paint : Cocreator désactivé"),
        (PAINT, "DisableImageCreator", 1, "Paint : création d'images par l'IA désactivée"),
        (PAINT, "DisableGenerativeFill", 1, "Paint : remplissage génératif désactivé"),
        (r"HKLM\SOFTWARE\Policies\WindowsNotepad", "DisableAIFeatures", 1, "Bloc-notes : réécriture et résumé par l'IA désactivés"),
    ]
}

const DSH: &str = r"HKLM\SOFTWARE\Policies\Microsoft\Dsh";

/// Widgets : le panneau (actualités, météo, publicités) et son bouton retirés, sans rien remplacer : Windows ne le relance plus.
/// `AllowNewsAndInterests`, l'ancienne stratégie, est refusée même à un administrateur (voir `WINDOWS_ONLY`).
pub(super) fn widgets_regs() -> Vec<RegItem> {
    vec![
        (DSH, "DisableWidgetsBoard", 1, "le panneau Widgets (actualités, météo, publicités) et son bouton sont retirés"),
        (DSH, "DisableWidgetsOnLockScreen", 1, "l'écran de verrouillage n'affiche plus de widgets (météo, actualités)"),
    ]
}

/// Valeurs que le pilote UCPD de Windows réserve aux programmes de Microsoft : toute autre écriture est refusée (accès refusé),
/// droits administrateur ou non. Le catalogue n'en contient aucune (test) ; un ancien journal peut en citer.
pub(super) const WINDOWS_ONLY: &[(&str, &str)] = &[
    (DSH, "AllowNewsAndInterests"),
    (ADVANCED, "TaskbarDa"),
    (r"HKCU\Software\Microsoft\Windows\CurrentVersion\Feeds", "ShellFeedsTaskbarViewMode"),
    (r"HKLM\SOFTWARE\Policies\Microsoft\Windows\Windows Feeds", "EnableFeeds"),
];

/// L'ancienne valeur (clé, nom, donnée) dont `value` a pris la suite : posée par une version précédente, elle compte comme
/// « en place » et se rétablit avec elle.
pub(super) fn replaces(key: &str, value: &str) -> Option<(&'static str, &'static str, u32)> {
    (key == DSH && value == "DisableWidgetsBoard").then_some((DSH, "AllowNewsAndInterests", 0))
}

pub(super) fn windows_only(key: &str, value: &str) -> bool {
    WINDOWS_ONLY.iter().any(|(k, v)| k.eq_ignore_ascii_case(key) && v.eq_ignore_ascii_case(value))
}

/// Les processus du panneau Widgets : arrêtés tout de suite pour libérer la mémoire (la stratégie les empêche de revenir).
pub(super) const WIDGET_PROCS: &[&str] = &["Widgets.exe", "WidgetBoard.exe", "WidgetService.exe"];

/// Edge : les stratégies qui retirent ses panneaux, ses publicités et ses envois (les mêmes que dans Edge > Paramètres, imposées).
pub(super) fn edge_regs() -> Vec<RegItem> {
    vec![
        (EDGE, "HubsSidebarEnabled", 0, "la barre latérale d'Edge (Copilot, Shopping, outils) est masquée"),
        (EDGE, "ShowRecommendationsEnabled", 0, "Edge ne propose plus de recommandations ni de notifications promotionnelles"),
        (EDGE, "EdgeShoppingAssistantEnabled", 0, "l'assistant d'achats et les coupons sont désactivés"),
        (EDGE, "PersonalizationReportingEnabled", 0, "votre navigation ne sert plus à personnaliser publicités et actualités"),
        (EDGE, "DiagnosticData", 0, "Edge n'envoie plus de données de diagnostic"),
        (EDGE, "UserFeedbackAllowed", 0, "plus de bouton ni de demande de commentaires"),
        (EDGE, "ShowMicrosoftRewards", 0, "plus de Microsoft Rewards"),
        (EDGE, "SpotlightExperiencesAndRecommendationsEnabled", 0, "plus d'arrière-plans ni de recommandations « à la une »"),
        (EDGE, "NewTabPageContentEnabled", 0, "la page Nouvel onglet ne charge plus le fil d'actualités"),
        (EDGE, "HideFirstRunExperience", 1, "plus d'assistant de première ouverture"),
        (EDGE, "ShowAcrobatSubscriptionButton", 0, "plus de bouton d'abonnement Acrobat dans le lecteur PDF"),
    ]
}

/// Jeux : l'enregistrement vidéo en arrière-plan, seul réglage de jeu dont le coût est reconnu par Microsoft.
pub(super) fn gaming_regs() -> Vec<RegItem> {
    vec![
        (r"HKCU\System\GameConfigStore", "GameDVR_Enabled", 0, "plus d'enregistrement vidéo permanent pendant les jeux"),
        (r"HKCU\Software\Microsoft\Windows\CurrentVersion\GameDVR", "AppCaptureEnabled", 0, "la Game Bar ne peut plus enregistrer ni capturer"),
    ]
}

/// Les services d'écoute réseau et de localisation : les seuls du lot dont l'arrêt se constate (port fermé, localisation refusée).
pub(super) fn extra_services() -> Vec<(&'static str, &'static str)> {
    vec![
        ("SSDPSRV", "le PC n'écoute plus les annonces d'appareils du réseau (UPnP)"),
        ("upnphost", "le PC n'héberge plus d'appareils UPnP"),
        ("lfsvc", "plus de géolocalisation du PC"),
    ]
}

/// Tâches planifiées de télémétrie de Windows (début de chemin, casse ignorée).
pub(super) const TELEMETRY_TASKS: &[&str] = &[
    r"\Microsoft\Windows\Application Experience\Microsoft Compatibility Appraiser",
    r"\Microsoft\Windows\Application Experience\ProgramDataUpdater",
    r"\Microsoft\Windows\Application Experience\StartupAppTask",
    r"\Microsoft\Windows\Application Experience\MareBackup",
    r"\Microsoft\Windows\Customer Experience Improvement Program\Consolidator",
    r"\Microsoft\Windows\Customer Experience Improvement Program\UsbCeip",
    r"\Microsoft\Windows\Feedback\Siuf\DmClient",
    r"\Microsoft\Windows\Feedback\Siuf\DmClientOnScenarioDownload",
    r"\Microsoft\Windows\Windows Error Reporting\QueueReporting",
    r"\Microsoft\Windows\DiskDiagnostic\Microsoft-Windows-DiskDiagnosticDataCollector",
    r"\Microsoft\Windows\Autochk\Proxy",
    r"\Microsoft\Windows\Maps\MapsToastTask",
    r"\Microsoft\Windows\Maps\MapsUpdateTask",
    r"\Microsoft\Windows\Device Information\Device",
];

pub(super) const VBS_KEY: &str = r"HKLM\SYSTEM\CurrentControlSet\Control\DeviceGuard";
pub(super) const HVCI_KEY: &str = r"HKLM\SYSTEM\CurrentControlSet\Control\DeviceGuard\Scenarios\HypervisorEnforcedCodeIntegrity";

pub(super) fn vbs_regs() -> Vec<RegItem> {
    vec![
        (VBS_KEY, "EnableVirtualizationBasedSecurity", 0, "sécurité basée sur la virtualisation désactivée"),
        (HVCI_KEY, "Enabled", 0, "intégrité de la mémoire (HVCI) désactivée"),
    ]
}

/// Les programmes exclus, par chemin complet : un nom seul exclurait tout fichier de ce nom, où qu'il soit.
pub(super) fn def_procs() -> Vec<String> {
    let Some(home) = std::env::var_os("USERPROFILE").map(std::path::PathBuf::from) else { return vec![] };
    ["cargo.exe", "rustc.exe"].iter().map(|n| home.join(".cargo").join("bin").join(n).to_string_lossy().into_owned()).collect()
}
