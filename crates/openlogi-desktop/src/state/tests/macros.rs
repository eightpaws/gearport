//! The macro library driven through `AppState`, beside the pure `MacroState`
//! tests in `state/macros.rs`.

use super::*;

#[test]
fn app_state_announces_macro_library_changes() {
    let mut state = state_with_a_known_mouse();
    assert!(state.macros().is_empty());

    let events = state.create_simple_macro("Copy", 0x04, 120, 2).unwrap();
    assert_eq!(events, [StateEvent::MacrosChanged]);
    assert_eq!(state.macros().len(), 1);
    let id = state
        .selected_macro_id()
        .expect("the new macro is selected");
    assert_eq!(state.selected_macro().unwrap().name, "Copy");

    let events = state.set_macro_repeat(id, 5).unwrap();
    assert_eq!(events, [StateEvent::MacrosChanged]);
    assert_eq!(state.macros().get(id).unwrap().repeat, 5);

    let events = state.replay_macro(id);
    assert_eq!(events, [StateEvent::MacrosChanged]);
    assert_eq!(state.macro_replay_requests(), 1);
    assert_eq!(state.last_replayed_macro(), Some(id));

    let events = state.select_macro(None);
    assert_eq!(events, [StateEvent::MacrosChanged]);
    assert_eq!(state.selected_macro(), None);

    let events = state.remove_macro(id);
    assert_eq!(events, [StateEvent::MacrosChanged]);
    assert!(state.macros().is_empty());

    // Removing or replaying a missing macro announces nothing.
    assert!(state.remove_macro(id).is_empty());
    assert!(state.replay_macro(id).is_empty());
    assert!(state.macros().is_empty());
}

#[test]
fn invalid_macro_creation_announces_nothing_and_keeps_the_library() {
    let mut state = state_with_a_known_mouse();
    assert!(
        state
            .create_simple_macro("", 0x04, 50, 1)
            .is_err_and(|error| error == gearport_core::macros::MacroError::EmptyName)
    );
    assert!(state.macros().is_empty());
    assert_eq!(state.selected_macro_id(), None);
}
