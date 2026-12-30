//! The actions the quick strip in the button inspector offers: common
//! choices applied to one button with a single click.

use openlogi_core::binding::{Action, ButtonId};

/// The quick-strip actions for `button`. The held actions stay out: they
/// need a press-and-release the strip does not model. The DPI presets only
/// appear when the device's sensor answers them, like the rest of the
/// inspector.
pub(super) fn quick_actions(_button: ButtonId, dpi_actions: bool) -> Vec<Action> {
    let mut actions = vec![
        Action::Copy,
        Action::Paste,
        Action::Cut,
        Action::Undo,
        Action::Redo,
        Action::BrowserBack,
        Action::BrowserForward,
        Action::NewTab,
        Action::CloseTab,
    ];
    if dpi_actions {
        actions.extend([
            Action::CycleDpiPresets,
            Action::NextDpiPreset,
            Action::PreviousDpiPreset,
        ]);
    }
    actions.retain(|action| !action.is_held());
    actions
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_actions_skip_the_held_ones() {
        let actions = quick_actions(ButtonId::Back, true);
        assert!(actions.iter().all(|action| !action.is_held()));
        assert!(actions.contains(&Action::Copy));
        assert!(actions.contains(&Action::Paste));
    }

    #[test]
    fn the_dpi_presets_need_a_sensor_that_answers_them() {
        let without = quick_actions(ButtonId::Forward, false);
        assert!(!without.contains(&Action::CycleDpiPresets));
        assert!(!without.contains(&Action::NextDpiPreset));
        assert!(!without.contains(&Action::PreviousDpiPreset));

        let with = quick_actions(ButtonId::Forward, true);
        assert!(with.contains(&Action::CycleDpiPresets));
        assert!(with.contains(&Action::NextDpiPreset));
        assert!(with.contains(&Action::PreviousDpiPreset));
    }

    #[test]
    fn quick_actions_have_no_duplicates() {
        let actions = quick_actions(ButtonId::MiddleClick, true);
        let unique: std::collections::HashSet<&Action> = actions.iter().collect();
        assert_eq!(unique.len(), actions.len());
    }
}