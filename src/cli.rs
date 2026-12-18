//! Command line: list / setup / install / update / uninstall / rollback (see README).
use crate::*;

//   oxyde list
//   oxyde setup                   (copies Oxyde into Program Files, registers it, starts it: what the welcome window does;
//                                  already installed = updates it from this exe; refuses an older version)
//   oxyde install <plugin>... --yes   (several names, or `all` for the defaults; without --yes it only prints warnings)
//   oxyde uninstall <plugin>...   (several: removed in reverse install order)
//   oxyde rollback --yes
// Exit code 0 = done, 1 = failed, 2 = bad arguments or --yes missing. Run it from an elevated terminal: the manifest
// demands admin, and from a normal one Windows opens a separate elevated console whose output is lost.

/// Plugin indexes in the order they must be removed: the reverse of the table (install order), without repeats.
pub(crate) fn uninstall_order(mut idx: Vec<usize>) -> Vec<usize> {
    idx.sort_unstable_by(|a, b| b.cmp(a));
    idx.dedup();
    idx
}

pub(crate) fn cli(args: &[String]) -> i32 {
    // A windows-subsystem exe has no console of its own: use stdout if the caller redirected it (pipe, file),
    // else attach to the parent's console and write to it directly.
    let redirected = unsafe { !GetStdHandle(STD_OUTPUT_HANDLE).is_null() && GetStdHandle(STD_OUTPUT_HANDLE) != INVALID_HANDLE_VALUE };
    let mut out: Box<dyn Write> = if redirected {
        Box::new(std::io::stdout())
    } else {
        unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
        oxyde_common::utf8_console();
        fs::OpenOptions::new().write(true).open("CONOUT$").map_or_else(|_| Box::new(std::io::sink()) as Box<dyn Write>, |f| Box::new(f))
    };
    let mut say = |s: &str| {
        let _ = writeln!(out, "{s}");
    };
    let yes = args.iter().any(|a| a == "--yes");
    let mut words: Vec<&str> = Vec::new();
    for a in args {
        if a != "--yes" {
            words.push(a);
        }
    }
    let find = |n: &str| PLUGINS.iter().position(|p| p.name == n);
    let usage = "utilisation : oxyde list | install <plugin>...|all --yes | update <plugin>|all | uninstall <plugin> | rollback --yes | setup";
    let result = match words.as_slice() {
        ["list"] => {
            for p in PLUGINS {
                say(&format!("{:<16}{}", p.name, if p.actions.is_none() { "ébauche" } else if (p.installed)() { "installé" } else { "non installé" }));
            }
            return 0;
        }
        ["install", names @ ..] if !names.is_empty() => {
            let mut idx = Vec::new();
            for n in names {
                match *n {
                    "all" => idx.extend(ready().filter(|&i| selected_by_default(PLUGINS[i].name, false))),
                    n => match find(n) {
                        Some(i) => idx.push(i),
                        None => return { say(&format!("plugin inconnu : {n}")); 2 },
                    },
                }
            }
            idx.sort_unstable();
            idx.dedup();
            if !yes {
                for &i in &idx {
                    say(&format!("{} : {}", PLUGINS[i].name, PLUGINS[i].desc));
                    for l in PLUGINS[i].info.replaces.iter().chain(PLUGINS[i].info.cautions) {
                        say(&format!("  - {l}"));
                    }
                }
                return { say("Rien n'a été modifié. Relancez avec --yes pour installer."); 2 };
            }
            // one that fails or is already there does not stop the rest
            let mut failed = false;
            for i in idx {
                if (PLUGINS[i].installed)() {
                    say(&format!("{} est déjà installé", PLUGINS[i].name));
                    continue;
                }
                match install_plugin(i) {
                    Ok(m) => say(&m),
                    Err(e) => {
                        failed = true;
                        say(&format!("erreur : {0} : {1}", PLUGINS[i].name, e));
                    }
                }
            }
            return if failed { 1 } else { 0 };
        }
        // every installed plugin in table order (one UAC prompt for all); one that fails does not stop the rest
        ["update", "all"] => {
            let mut failed = false;
            for i in (0..PLUGINS.len()).filter(|&i| PLUGINS[i].actions.is_some() && (PLUGINS[i].installed)()) {
                match install_plugin(i) {
                    Ok(m) => say(&m),
                    Err(e) => {
                        failed = true;
                        say(&format!("erreur : {0} : {1}", PLUGINS[i].name, e));
                    }
                }
            }
            return if failed { 1 } else { 0 };
        }
        ["update", n] => match find(n) {
            None => return { say(&format!("plugin inconnu : {n}")); 2 },
            Some(i) if !(PLUGINS[i].installed)() => return { say(&format!("{n} n'est pas installé (utilisez install)")); 2 },
            Some(i) => install_plugin(i),
        },
        // several names: removed in reverse table order
        ["uninstall", names @ ..] if !names.is_empty() => {
            let mut idx = Vec::new();
            for n in names {
                match find(n) {
                    Some(i) => idx.push(i),
                    None => return { say(&format!("plugin inconnu : {n}")); 2 },
                }
            }
            let mut failed = false;
            for i in uninstall_order(idx) {
                let n = PLUGINS[i].name;
                if !(PLUGINS[i].installed)() {
                    say(&format!("{n} n'est pas installé"));
                    continue;
                }
                match uninstall_plugin(i) {
                    Ok(m) => say(&m),
                    Err(e) => {
                        failed = true;
                        say(&format!("erreur : {0} : {1}", n, e));
                    }
                }
            }
            return if failed { 1 } else { 0 };
        }
        ["setup"] => setup(false),
        ["rollback"] if yes => rollback(),
        ["rollback"] => return { say("Supprime tous les plugins installés puis Oxyde lui-même. Relancez avec --yes."); 2 },
        _ => return { say(usage); 2 },
    };
    match result {
        Ok(m) => { say(&m); 0 }
        Err(e) => { say(&format!("erreur : {e}")); 1 }
    }
}
