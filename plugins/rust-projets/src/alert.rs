//! La notification d'un rappel : une notification Windows de type « rappel », qui reste à l'écran jusqu'à sa croix (une bulle de
//! la zone de notification disparaît seule). Un clic l'ouvre par le protocole `oxyde-projets:`, inscrit pour l'utilisateur.
use oxyde_common::reg;
use windows::{
    Data::Xml::Dom::XmlDocument,
    UI::Notifications::{ToastNotification, ToastNotificationManager},
    core::HSTRING,
};

/// L'identité sous laquelle Windows affiche les notifications, et le protocole qui rouvre le programme.
const APP_ID: &str = "Oxyde.GestionDeProjets";
pub const SCHEME: &str = "oxyde-projets";

/// Inscrit, pour l'utilisateur, le nom affiché par les notifications et le protocole de leur clic.
pub fn register() {
    let Ok(exe) = std::env::current_exe() else { return };
    let id = format!(r"HKCU\Software\Classes\AppUserModelId\{APP_ID}");
    let protocol = format!(r"HKCU\Software\Classes\{SCHEME}");
    let command = format!("\"{}\" \"%1\"", exe.display());
    let ok = reg::set_text(&id, "DisplayName", 1, "Gestion de projets")
        && reg::set_text(&protocol, "", 1, "URL:Gestion de projets")
        && reg::set_text(&protocol, "URL Protocol", 1, "")
        && reg::set_text(&format!(r"{protocol}\shell\open\command"), "", 1, &command);
    if !ok {
        eprintln!("projets : notifications non inscrites");
    }
}

/// Le projet demandé par `oxyde-projets:12` (0 : l'accueil) ; `None` si l'argument n'est pas de ce protocole.
pub fn target(arg: &str) -> Option<u64> {
    let rest = arg.strip_prefix(SCHEME)?.strip_prefix(':')?;
    Some(rest.trim_matches('/').parse().unwrap_or(0))
}

/// Le texte d'un nœud XML (les caractères de contrôle n'y ont pas leur place).
fn escape(s: &str) -> String {
    s.chars()
        .filter(|&c| !c.is_control() || c == '\n')
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// `scenario="reminder"` garde la notification à l'écran ; Windows ne l'applique qu'avec au moins un bouton.
fn xml(title: &str, text: &str, project: u64) -> String {
    let open = format!("{SCHEME}:{project}");
    let (title, text) = (escape(title), escape(text));
    format!(
        r#"<toast scenario="reminder" activationType="protocol" launch="{open}"><visual><binding template="ToastGeneric"><text>{title}</text><text>{text}</text></binding></visual><actions><action content="Ouvrir" activationType="protocol" arguments="{open}"/><action content="Fermer" activationType="system" arguments="dismiss"/></actions></toast>"#
    )
}

/// Affiche la notification ; `false` si Windows l'a refusée.
pub fn show(title: &str, text: &str, project: Option<u64>) -> bool {
    let send = || -> windows::core::Result<()> {
        let doc = XmlDocument::new()?;
        doc.LoadXml(&HSTRING::from(xml(title, text, project.unwrap_or(0))))?;
        let toast = ToastNotification::CreateToastNotification(&doc)?;
        ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP_ID))?.Show(&toast)
    };
    send().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reminder_stays_on_screen_and_escapes_its_text() {
        let x = xml("A & <B>", "dire \"oui\"\u{7}", 7);
        assert!(x.contains(r#"scenario="reminder""#) && x.contains("<action "));
        assert!(x.contains("A &amp; &lt;B&gt;") && x.contains("dire &quot;oui&quot;<") && x.contains("oxyde-projets:7"));
    }

    #[test]
    fn the_protocol_names_a_project() {
        assert_eq!(target("oxyde-projets:12"), Some(12));
        assert_eq!(target("oxyde-projets:0/"), Some(0));
        assert_eq!(target("--background"), None);
    }
}
