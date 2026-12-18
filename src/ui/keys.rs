//! Ce que fait chaque touche de la fenêtre principale, sans la fenêtre. Std et constantes Win32 seulement : c'est aussi une cible de test.
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

/// Ce qu'une touche demande, indépendamment de la fenêtre : `proc` ne fait que l'exécuter.
#[derive(Debug, PartialEq)]
pub(crate) enum Key {
    CloseDialog(bool),
    MoveFocus(bool),
    Activate(usize),
    /// Flèche gauche/droite sur l'élément qui a le focus : règle un curseur, sinon déplace le focus.
    Nudge(usize, bool),
    Scroll(f32),
    Ignore,
}

/// `confirmable` : la boîte ouverte accepte Entrée (une boîte dangereuse veut le clic).
pub(crate) fn key_action(vk: u16, shift: bool, dialog: bool, confirmable: bool, focus: Option<usize>) -> Key {
    match (vk, focus) {
        (VK_ESCAPE, _) if dialog => Key::CloseDialog(false),
        (VK_TAB, _) => Key::MoveFocus(shift),
        (VK_RETURN | VK_SPACE, Some(i)) => Key::Activate(i),
        (VK_RETURN, _) if confirmable => Key::CloseDialog(true),
        (VK_LEFT | VK_RIGHT, Some(i)) => Key::Nudge(i, vk == VK_LEFT),
        (VK_UP | VK_DOWN, Some(_)) if !dialog => Key::MoveFocus(vk == VK_UP),
        (VK_UP, _) => Key::Scroll(-32.0),
        (VK_DOWN, _) => Key::Scroll(32.0),
        (VK_PRIOR, _) => Key::Scroll(-300.0),
        (VK_NEXT, _) => Key::Scroll(300.0),
        (VK_HOME, _) => Key::Scroll(-1e6),
        (VK_END, _) => Key::Scroll(1e6),
        _ => Key::Ignore,
    }
}

#[cfg(test)]
mod key_tests {
    use super::*;

    #[test]
    fn enter_activates_the_focus_before_it_confirms_a_dialog() {
        assert_eq!(key_action(VK_RETURN, false, true, true, Some(3)), Key::Activate(3));
        assert_eq!(key_action(VK_RETURN, false, true, true, None), Key::CloseDialog(true));
        assert_eq!(key_action(VK_RETURN, false, true, false, None), Key::Ignore); // boîte dangereuse : le clic
    }

    #[test]
    fn arrows_move_the_focus_on_the_page_and_scroll_in_a_dialog() {
        assert_eq!(key_action(VK_DOWN, false, false, false, Some(0)), Key::MoveFocus(false));
        assert_eq!(key_action(VK_DOWN, false, true, false, Some(0)), Key::Scroll(32.0));
        assert_eq!(key_action(VK_UP, false, false, false, None), Key::Scroll(-32.0));
        assert_eq!(key_action(VK_LEFT, false, false, false, Some(2)), Key::Nudge(2, true));
        assert_eq!(key_action(VK_LEFT, false, false, false, None), Key::Ignore);
    }

    #[test]
    fn escape_only_closes_a_dialog_and_tab_follows_shift() {
        assert_eq!(key_action(VK_ESCAPE, false, false, false, None), Key::Ignore);
        assert_eq!(key_action(VK_ESCAPE, false, true, false, None), Key::CloseDialog(false));
        assert_eq!(key_action(VK_TAB, true, false, false, None), Key::MoveFocus(true));
    }
}
