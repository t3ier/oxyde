//! Carte « Vignettes » de la page de l'explorateur : occupation du cache disque, limite, mise en cache à la demande et son suivi.
use super::*;
use oxyde_common::guard::ResultExt;
use oxyde_common::thumbstore::{self, LIMITS_MB, Progress};

/// Ce que la carte montre, lu hors du thread d'interface.
#[derive(Clone, Copy)]
struct View {
    count: usize,
    bytes: u64,
    /// Le dernier avancement écrit, et s'il est encore en cours.
    progress: Option<(Progress, bool)>,
}

static VIEW: Mutex<Option<View>> = Mutex::new(None);
static WATCHING: AtomicBool = AtomicBool::new(false);

/// Juste après le clic, le programme n'a pas encore écrit son premier avancement : on l'attend ce nombre de lectures (6 s).
const GRACE: u32 = 12;

fn read() -> View {
    let (count, bytes) = thumbstore::dir().map_or((0, 0), |d| thumbstore::usage(&d));
    View { count, bytes, progress: thumbstore::progress_file().and_then(|f| thumbstore::read_progress(&f)) }
}

fn publish(hwnd: isize, v: View) {
    *VIEW.lock_safe() = Some(v);
    unsafe { PostMessageW(hwnd as HWND, WM_DB, 0, 0) };
}

/// Relit l'occupation du cache ; tant qu'une mise en cache tourne, la suit jusqu'au bout.
pub(crate) fn watch(hwnd: HWND, launched: bool) {
    if WATCHING.swap(true, Relaxed) {
        return;
    }
    let h = hwnd as isize;
    let started = oxyde_common::guard::spawn("oxyde", "vignettes_ui#1", move || {
        let mut grace = if launched { GRACE } else { 0 };
        loop {
            let v = read();
            publish(h, v);
            let running = v.progress.is_some_and(|(_, r)| r);
            if !running && grace == 0 {
                break;
            }
            grace = if running { 0 } else { grace - 1 };
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
        WATCHING.store(false, Relaxed);
    });
    if started.is_err() {
        WATCHING.store(false, Relaxed);
    }
}

fn launch() {
    let cmd = crate::pages::explorer_exe().map(|exe| format!("\"{}\" {}", exe.display(), oxyde_common::contract::EXPLORER_CACHE_THUMBS));
    // avec le jeton normal de l'utilisateur : le cache est dans son profil
    if cmd.is_some_and(|c| oxyde_common::launch::command_line(&c)) {
        watch(main_hwnd(), true);
    } else {
        *MSG.lock_safe() = ("La mise en cache n'a pas pu être lancée.".to_string(), false);
    }
    invalidate();
}

/// Écrit la limite, puis retire tout de suite ce qui la dépasse : l'occupation affichée ne reste pas au-dessus.
fn set_limit(mb: u32) {
    let p = crate::pages::paths();
    let mut e = oxyde_common::modcfg::explorer(&p);
    e.thumb_cache_mb = mb;
    if oxyde_common::modcfg::set_explorer(&p, &e).log_err("oxyde", "écriture de la limite du cache des vignettes").is_some() {
        let h = main_hwnd() as isize;
        let _ = oxyde_common::guard::spawn("oxyde", "vignettes_ui#2", move || {
            let max = (mb as u64) << 20;
            if let Some(d) = thumbstore::dir() {
                thumbstore::prune(&d, max, thumbstore::keep_bytes(max));
            }
            publish(h, read());
        });
    }
    changed();
}

pub(crate) fn limit_label(mb: u32) -> String {
    if mb >= 1024 { format!("{} Go", mb / 1024) } else { format!("{mb} Mo") }
}

pub(crate) fn usage_text(count: usize, bytes: u64, limit_mb: u32) -> String {
    format!("{} sur {} ({count} vignettes)", oxyde_common::fmt::size_fr(bytes), limit_label(limit_mb))
}

pub(crate) fn rows(limit_mb: u32, installed: bool) -> Vec<Row> {
    let demo = View { count: 5120, bytes: 184 << 20, progress: Some((Progress { done: 1240, total: 4300, finished: false, full: false }, true)) };
    let view = if PREVIEW.load(Relaxed) { Some(demo) } else { *VIEW.lock_safe() };
    let running = view.is_some_and(|v| v.progress.is_some_and(|(_, r)| r));
    let mut rows = vec![
        Row::info("Espace utilisé", view.map_or("Calcul…".to_string(), |v| usage_text(v.count, v.bytes, limit_mb))),
        Row::new("Limite", Ctl::Seg(LIMITS_MB.iter().map(|mb| limit_label(*mb)).collect(), LIMITS_MB.iter().position(|mb| *mb == limit_mb)), |i| {
            if let Some(mb) = LIMITS_MB.get(i as usize) {
                set_limit(*mb);
            }
        })
        .hint("Une fois atteinte, les vignettes les plus anciennes laissent la place aux nouvelles."),
        Row::button("Préparer les vignettes", "Lancer la mise en cache", Btn::Secondary, launch)
            .hint("Images, vidéos, PDF et documents du disque C: sont parcourus en arrière-plan, sauf Windows, les dossiers cachés et les dossiers synchronisés (OneDrive, Nextcloud). Sans cela, une vignette est gardée la première fois qu'on la voit.")
            .enabled(installed && !running),
    ];
    if let Some((p, r)) = view.and_then(|v| v.progress) {
        rows.push(Row::info(if r { "Mise en cache en cours" } else { "Dernière mise en cache" }, p.text(r)));
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_usage_is_shown_against_the_limit() {
        assert_eq!(limit_label(256), "256 Mo");
        assert_eq!(limit_label(1024), "1 Go");
        assert_eq!(limit_label(4096), "4 Go");
        let t = usage_text(5120, 184 << 20, 2048);
        assert!(t.contains("sur 2 Go") && t.contains("5120 vignettes"), "{t}");
    }
}
