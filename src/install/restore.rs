//! Points de restauration du système : liste, création, suppression, pour la page « Points de restauration ».
use std::time::Duration;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Point {
    /// Le numéro que Windows donne au point : c'est par lui qu'on le supprime.
    pub(crate) seq: u32,
    pub(crate) date: String,
    pub(crate) desc: String,
}

const KEY: &str = r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\SystemRestore";
const UTF8: &str = "[Console]::OutputEncoding=[Text.Encoding]::UTF8;";

/// Windows PowerShell, sans fenêtre ; l'erreur est le message de l'exception seul (pas le script ni sa trace).
fn ps(body: &str) -> Result<String, String> {
    let script = format!("{UTF8} try {{ {body} }} catch {{ [Console]::Error.WriteLine($_.Exception.Message); exit 1 }}");
    let o = oxyde_common::exec::run_hidden_timeout("powershell", &["-NoProfile", "-NonInteractive", "-Command", &script], Duration::from_secs(180)).map_err(|e| e.to_string())?;
    if o.status.success() {
        Ok(String::from_utf8_lossy(&o.stdout).into_owned())
    } else {
        let e = String::from_utf8_lossy(&o.stderr).trim().to_string();
        Err(if e.is_empty() { "la commande a échoué".into() } else { e })
    }
}

/// Une ligne `numéro|date|description` par point ; une ligne illisible est ignorée (la description peut contenir des `|`).
pub(crate) fn parse(out: &str) -> Vec<Point> {
    out.lines()
        .filter_map(|l| {
            let mut p = l.trim().splitn(3, '|');
            let (seq, date, desc) = (p.next()?.parse().ok()?, p.next()?, p.next()?);
            Some(Point { seq, date: date.to_string(), desc: desc.to_string() })
        })
        .collect()
}

/// Les points existants, le plus récent d'abord.
pub(crate) fn list() -> Result<Vec<Point>, String> {
    let out = ps("Add-Type -AssemblyName System.Management; Get-CimInstance -Namespace root/default -ClassName SystemRestore -ErrorAction Stop | ForEach-Object { '{0}|{1}|{2}' -f $_.SequenceNumber, [Management.ManagementDateTimeConverter]::ToDateTime($_.CreationTime).ToString('yyyy-MM-dd HH:mm'), $_.Description }")?;
    let mut v = parse(&out);
    v.sort_by(|a, b| b.seq.cmp(&a.seq));
    Ok(v)
}

/// La protection du système est-elle active ? (désactivée, Windows ne garde ni ne crée aucun point)
pub(crate) fn protection_on() -> bool {
    oxyde_common::reg::get_dword(KEY, "RPSessionInterval") == Some(1)
}

pub(crate) fn enable() -> Result<(), String> {
    ps("Enable-ComputerRestore -Drive \"$env:SystemDrive\\\" -ErrorAction Stop").map(|_| ())
}

/// Crée un point maintenant. Windows ignore sans rien dire une création à moins de 24 h de la précédente : la fréquence
/// minimale est levée le temps de la création, puis remise comme elle était.
pub(crate) fn create() -> Result<(), String> {
    ps("$k='HKLM:\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\SystemRestore'; $n='SystemRestorePointCreationFrequency'; \
        $old=(Get-ItemProperty $k -Name $n -ErrorAction SilentlyContinue).$n; \
        Set-ItemProperty $k -Name $n -Value 0 -Type DWord -ErrorAction Stop; \
        try { Checkpoint-Computer -Description 'Oxyde' -RestorePointType MODIFY_SETTINGS -ErrorAction Stop } \
        finally { if ($null -eq $old) { Remove-ItemProperty $k -Name $n -ErrorAction SilentlyContinue } else { Set-ItemProperty $k -Name $n -Value $old -Type DWord } }")
    .map(|_| ())
}

#[link(name = "srclient", kind = "raw-dylib")]
unsafe extern "system" {
    fn SRRemoveRestorePoint(seq: u32) -> u32;
}

/// Supprime le point `seq` (définitif).
pub(crate) fn remove(seq: u32) -> Result<(), String> {
    // SAFETY: fonction système sans pointeur ; un numéro inconnu rend un code d'erreur.
    match unsafe { SRRemoveRestorePoint(seq) } {
        0 => Ok(()),
        code => Err(format!("point {seq} : {}", std::io::Error::from_raw_os_error(code as i32))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restore_points_are_read_from_the_listing() {
        let v = parse("12|2026-12-01 09:30|Windows Update\r\n13|2026-12-17 10:00|Avant | après\r\nbruit\r\nx|y|z\r\n");
        assert_eq!(v.len(), 2);
        assert_eq!(v[0], Point { seq: 12, date: "2026-12-01 09:30".into(), desc: "Windows Update".into() });
        assert_eq!(v[1].desc, "Avant | après");
        assert!(parse("").is_empty());
    }
}
