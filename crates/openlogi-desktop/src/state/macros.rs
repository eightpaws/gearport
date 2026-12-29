//! The GUI's macro library: simple creation, repeat edits, deletion, replay
//! requests, and the create-form parsers.
//!
//! The library lives in [`AppState`] so every view reads the same macros. The
//! agent owns the input hook, so [`MacroState::request_replay`] only records
//! the request until an IPC contract for replay exists; the panel shows the
//! counter rather than pretending keys were typed.

use openlogi_core::macros::{MAX_REPEAT, Macro, MacroError, MacroLibrary, MacroStep};

use super::events::StateEvents;
use super::{AppState, StateEvent};

/// Largest HID usage code the key parser accepts.
const MAX_KEY_USAGE: u32 = 0xFFFF;

/// Parse the key field: a single printable key (`a`, `Z`, `4`, ` `, `-`, `=`)
/// names that key on a US layout, a longer number is a HID usage code in
/// decimal or with a `0x` prefix (`0x04` is `a`).
pub(crate) fn parse_key_usage(input: &str) -> Option<u32> {
    let text = input.trim();
    if text.is_empty() {
        // A single space is the space key; any other whitespace-only input is
        // empty.
        return (input == " ").then_some(0x2C);
    }
    if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        let code = u32::from_str_radix(hex, 16).ok()?;
        return (1..=MAX_KEY_USAGE).contains(&code).then_some(code);
    }
    let mut chars = text.chars();
    let first = chars.next()?;
    if chars.next().is_none()
        && let Some(code) = key_usage_for_char(first)
    {
        return Some(code);
    }
    let code = text.parse::<u32>().ok()?;
    (1..=MAX_KEY_USAGE).contains(&code).then_some(code)
}

/// The HID usage code of a printable key on a US layout.
fn key_usage_for_char(c: char) -> Option<u32> {
    match c {
        'a'..='z' => Some(0x04 + (c as u32 - 'a' as u32)),
        'A'..='Z' => Some(0x04 + (c as u32 - 'A' as u32)),
        '1'..='9' => Some(0x1E + (c as u32 - '1' as u32)),
        '0' => Some(0x27),
        ' ' => Some(0x2C),
        '-' => Some(0x2D),
        '=' => Some(0x2E),
        _ => None,
    }
}

/// Parse the delay field: a positive number of milliseconds.
pub(crate) fn parse_delay_ms(input: &str) -> Option<u32> {
    let text = input.trim();
    if text.is_empty() {
        return None;
    }
    text.parse::<u32>().ok().filter(|ms| *ms > 0)
}

/// Parse the repeat field: `1..=MAX_REPEAT`, with an empty field meaning one
/// pass.
pub(crate) fn parse_repeat(input: &str) -> Option<u32> {
    let text = input.trim();
    if text.is_empty() {
        return Some(1);
    }
    text.parse::<u32>()
        .ok()
        .filter(|repeat| (1..=MAX_REPEAT).contains(repeat))
}

/// The macro library plus the panel's selection and replay bookkeeping.
#[derive(Debug, Default)]
pub(crate) struct MacroState {
    library: MacroLibrary,
    next_id: u32,
    selected: Option<u32>,
    replay_requests: u32,
    last_replay: Option<u32>,
}

impl MacroState {
    /// Every stored macro, in id order.
    pub(crate) fn library(&self) -> &MacroLibrary {
        &self.library
    }

    /// The selected macro's id, if any.
    pub(crate) fn selected_id(&self) -> Option<u32> {
        self.selected
    }

    /// The macro whose steps the panel shows.
    pub(crate) fn selected(&self) -> Option<&Macro> {
        self.selected.and_then(|id| self.library.get(id))
    }

    /// Number of replay requests recorded in this window.
    pub(crate) fn replay_requests(&self) -> u32 {
        self.replay_requests
    }

    /// The macro the last replay request named.
    pub(crate) fn last_replay(&self) -> Option<u32> {
        self.last_replay
    }

    /// Select `id`, or clear the selection with `None`. An unknown id clears
    /// the selection instead of pointing at nothing.
    pub(crate) fn select(&mut self, id: Option<u32>) -> bool {
        let next = id.filter(|id| self.library.get(*id).is_some());
        if self.selected == next {
            return false;
        }
        self.selected = next;
        true
    }

    /// Add a macro of one key press, a delay, and the key release, then select
    /// it. The next id is only consumed when validation succeeds.
    pub(crate) fn create_simple(
        &mut self,
        name: &str,
        key_usage: u32,
        delay_ms: u32,
        repeat: u32,
    ) -> Result<u32, MacroError> {
        let id = self.next_id;
        let macro_ = Macro::new(
            id,
            name.trim(),
            vec![
                MacroStep::KeyPress(key_usage),
                MacroStep::DelayMs(delay_ms),
                MacroStep::KeyRelease(key_usage),
            ],
            repeat,
        )?;
        self.library.add(macro_)?;
        self.next_id = self.next_id.wrapping_add(1);
        self.selected = Some(id);
        Ok(id)
    }

    /// Change one macro's repeat count. The old macro stays untouched when
    /// the new repeat is rejected.
    pub(crate) fn set_repeat(&mut self, id: u32, repeat: u32) -> Result<(), MacroError> {
        let Some(current) = self.library.get(id).cloned() else {
            return Err(MacroError::UnknownId { id });
        };
        let updated = Macro::new(id, current.name, current.steps, repeat)?;
        self.library.replace(updated)
    }

    /// Remove a macro and clear its selection. Returns whether it existed.
    pub(crate) fn remove(&mut self, id: u32) -> bool {
        if self.library.remove(id).is_none() {
            return false;
        }
        if self.selected == Some(id) {
            self.selected = None;
        }
        true
    }

    /// Record a replay request for `id`. Returns `false` for an unknown id.
    pub(crate) fn request_replay(&mut self, id: u32) -> bool {
        if self.library.get(id).is_none() {
            return false;
        }
        self.replay_requests = self.replay_requests.saturating_add(1);
        self.last_replay = Some(id);
        self.selected = Some(id);
        true
    }
}

impl AppState {
    /// The macro library shown by the Macros screen.
    #[must_use]
    pub fn macros(&self) -> &MacroLibrary {
        self.macros.library()
    }

    /// Id of the macro whose steps the panel shows, if any.
    #[must_use]
    pub fn selected_macro_id(&self) -> Option<u32> {
        self.macros.selected_id()
    }

    /// The macro whose steps the panel shows.
    #[must_use]
    pub fn selected_macro(&self) -> Option<&Macro> {
        self.macros.selected()
    }

    /// Number of replay requests recorded in this window.
    #[must_use]
    pub fn macro_replay_requests(&self) -> u32 {
        self.macros.replay_requests()
    }

    /// The macro the last replay request named.
    #[must_use]
    pub fn last_replayed_macro(&self) -> Option<u32> {
        self.macros.last_replay()
    }

    /// Select a macro for the step view, or clear the selection with `None`.
    pub fn select_macro(&mut self, id: Option<u32>) -> StateEvents {
        if self.macros.select(id) {
            StateEvent::MacrosChanged.into()
        } else {
            StateEvents::none()
        }
    }

    /// Add a simple key press, delay, key release macro to the library.
    ///
    /// # Errors
    ///
    /// Whatever [`Macro::new`] rejects: an empty name, a zero or over-limit
    /// delay, or a repeat outside `1..=99`.
    pub fn create_simple_macro(
        &mut self,
        name: &str,
        key_usage: u32,
        delay_ms: u32,
        repeat: u32,
    ) -> Result<StateEvents, MacroError> {
        self.macros
            .create_simple(name, key_usage, delay_ms, repeat)?;
        Ok(StateEvent::MacrosChanged.into())
    }

    /// Change a macro's repeat count.
    ///
    /// # Errors
    ///
    /// [`MacroError::InvalidRepeat`] outside `1..=99`, or
    /// [`MacroError::UnknownId`] for an id the library does not hold.
    pub fn set_macro_repeat(&mut self, id: u32, repeat: u32) -> Result<StateEvents, MacroError> {
        self.macros.set_repeat(id, repeat)?;
        Ok(StateEvent::MacrosChanged.into())
    }

    /// Remove a macro; clears the step view when it showed that macro.
    pub fn remove_macro(&mut self, id: u32) -> StateEvents {
        if self.macros.remove(id) {
            StateEvent::MacrosChanged.into()
        } else {
            StateEvents::none()
        }
    }

    /// Record a replay request for `id`. The agent owns the input hook, so the
    /// GUI records the request and the panel shows the counter.
    pub fn replay_macro(&mut self, id: u32) -> StateEvents {
        if self.macros.request_replay(id) {
            StateEvent::MacrosChanged.into()
        } else {
            StateEvents::none()
        }
    }
}

#[cfg(test)]
mod tests {
    use openlogi_core::macros::MAX_DELAY_MS;

    use super::*;

    #[test]
    fn key_parser_maps_characters_and_usage_codes() {
        assert_eq!(parse_key_usage("a"), Some(0x04));
        assert_eq!(parse_key_usage("A"), Some(0x04));
        assert_eq!(parse_key_usage("z"), Some(0x1D));
        assert_eq!(parse_key_usage("1"), Some(0x1E));
        assert_eq!(parse_key_usage("9"), Some(0x26));
        assert_eq!(parse_key_usage("0"), Some(0x27));
        assert_eq!(parse_key_usage(" "), Some(0x2C));
        assert_eq!(parse_key_usage("-"), Some(0x2D));
        assert_eq!(parse_key_usage("="), Some(0x2E));
        assert_eq!(parse_key_usage("0x04"), Some(0x04));
        assert_eq!(parse_key_usage("0X28"), Some(0x28));
        assert_eq!(parse_key_usage("40"), Some(40));
        assert_eq!(parse_key_usage("0x0"), None);
        assert_eq!(parse_key_usage("0x10000"), None);
        assert_eq!(parse_key_usage("enter"), None);
        assert_eq!(parse_key_usage(""), None);
    }

    #[test]
    fn delay_parser_requires_a_positive_number() {
        assert_eq!(parse_delay_ms("50"), Some(50));
        assert_eq!(parse_delay_ms(" 250 "), Some(250));
        assert_eq!(parse_delay_ms("0"), None);
        assert_eq!(parse_delay_ms("-5"), None);
        assert_eq!(parse_delay_ms("abc"), None);
        assert_eq!(parse_delay_ms(""), None);
    }

    #[test]
    fn repeat_parser_defaults_empty_to_one_and_enforces_the_ceiling() {
        assert_eq!(parse_repeat(""), Some(1));
        assert_eq!(parse_repeat("1"), Some(1));
        assert_eq!(parse_repeat("99"), Some(99));
        assert_eq!(parse_repeat("0"), None);
        assert_eq!(parse_repeat("100"), None);
        assert_eq!(parse_repeat("x"), None);
    }

    #[test]
    fn creating_a_simple_macro_stores_press_delay_release_and_selects_it() {
        let mut state = MacroState::default();
        let id = state.create_simple("  Copy  ", 0x04, 120, 3).unwrap();
        assert_eq!(id, 0);
        assert_eq!(state.selected_id(), Some(0));
        let macro_ = state.library().get(0).unwrap();
        assert_eq!(macro_.name, "Copy");
        assert_eq!(macro_.repeat, 3);
        assert_eq!(
            macro_.steps,
            vec![
                MacroStep::KeyPress(0x04),
                MacroStep::DelayMs(120),
                MacroStep::KeyRelease(0x04),
            ]
        );
        assert_eq!(macro_.total_delay_ms(), 120);
    }

    #[test]
    fn rejected_creation_keeps_the_library_and_the_next_id() {
        let mut state = MacroState::default();
        assert_eq!(
            state.create_simple("", 0x04, 50, 1),
            Err(MacroError::EmptyName)
        );
        assert_eq!(
            state.create_simple("zero delay", 0x04, 0, 1),
            Err(MacroError::ZeroDelay)
        );
        assert_eq!(
            state.create_simple("too long", 0x04, MAX_DELAY_MS + 1, 1),
            Err(MacroError::DelayTooLong {
                delay_ms: MAX_DELAY_MS + 1
            })
        );
        assert_eq!(
            state.create_simple("bad repeat", 0x04, 50, 0),
            Err(MacroError::InvalidRepeat { repeat: 0 })
        );
        assert!(state.library().is_empty());
        assert_eq!(state.selected_id(), None);
        assert_eq!(state.create_simple("ok", 0x04, 50, 1), Ok(0));
    }

    #[test]
    fn repeat_edits_validate_and_keep_the_old_value_on_error() {
        let mut state = MacroState::default();
        let id = state.create_simple("repeat", 0x04, 50, 1).unwrap();
        state.set_repeat(id, 10).unwrap();
        assert_eq!(state.library().get(id).unwrap().repeat, 10);
        assert_eq!(
            state.set_repeat(id, 0),
            Err(MacroError::InvalidRepeat { repeat: 0 })
        );
        assert_eq!(
            state.set_repeat(id, MAX_REPEAT + 1),
            Err(MacroError::InvalidRepeat {
                repeat: MAX_REPEAT + 1
            })
        );
        assert_eq!(state.library().get(id).unwrap().repeat, 10);
        assert_eq!(
            state.set_repeat(99, 2),
            Err(MacroError::UnknownId { id: 99 })
        );
    }

    #[test]
    fn removing_a_macro_clears_its_selection_and_keeps_others() {
        let mut state = MacroState::default();
        let first = state.create_simple("first", 0x04, 50, 1).unwrap();
        let second = state.create_simple("second", 0x05, 50, 1).unwrap();
        assert_ne!(first, second);
        assert_eq!(state.selected_id(), Some(second));
        assert!(state.remove(second));
        assert_eq!(state.selected_id(), None);
        assert_eq!(state.library().len(), 1);
        assert!(state.library().get(first).is_some());
        assert!(!state.remove(second));
    }

    #[test]
    fn selecting_only_accepts_stored_ids() {
        let mut state = MacroState::default();
        let id = state.create_simple("one", 0x04, 50, 1).unwrap();
        assert!(state.select(None));
        assert_eq!(state.selected_id(), None);
        assert!(!state.select(None));
        assert!(state.select(Some(id)));
        assert_eq!(state.selected_id(), Some(id));
        // An unknown id clears the selection rather than pointing at nothing.
        assert!(state.select(Some(42)));
        assert_eq!(state.selected_id(), None);
        assert!(!state.select(Some(42)));
    }

    #[test]
    fn replay_requests_are_counted_and_select_the_macro() {
        let mut state = MacroState::default();
        let id = state.create_simple("one", 0x04, 50, 1).unwrap();
        state.select(None);
        assert!(state.request_replay(id));
        assert_eq!(state.replay_requests(), 1);
        assert_eq!(state.last_replay(), Some(id));
        assert_eq!(state.selected_id(), Some(id));
        assert!(state.request_replay(id));
        assert_eq!(state.replay_requests(), 2);
        assert!(!state.request_replay(42));
        assert_eq!(state.replay_requests(), 2);
    }
}
