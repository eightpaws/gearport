//! User-recorded macros: a validated model of key/press/delay/text steps that
//! the agent replays, plus a searchable library of them.
//!
//! The model is pure data — no I/O, no host dependency — so it serializes to
//! JSON (and TOML via the crate's serde types) and stays checkable against the
//! portable wasm CI job like the rest of this crate.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Largest number of steps one macro may carry. Sized to stay within the
/// hardware-class onboard macro budgets (Logitech devices accept a few hundred
/// steps per macro); the agent refuses anything bigger so a replay never
/// outgrows the device.
pub const MAX_STEPS: usize = 1024;

/// Largest single delay a step may carry (10 minutes). Longer pauses belong to
/// the user, not the macro.
pub const MAX_DELAY_MS: u32 = 600_000;

/// Total delay budget per macro execution (10 minutes). Caps the worst case
/// when delays pile up across steps.
pub const MAX_TOTAL_DELAY_MS: u32 = 600_000;

/// Largest allowed `repeat` count. Macros are finite by design: an infinite
/// or runaway loop is the classic way a recording turns into an input storm,
/// so the ceiling is a parameter, and `repeat = 0` is rejected outright.
pub const MAX_REPEAT: u32 = 99;

/// Largest per-text length (in characters). Strings are typed key-by-key, so a
/// huge text is indistinguishable from a huge delay budget.
pub const MAX_TEXT_PATH_LENGTH: usize = 1024;

/// One step inside a macro. Key presses and releases are separate steps so the
/// user can record distinct hold durations; `Text` expands (agent-side) to the
/// key sequence of the string.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum MacroStep {
    /// Press a key (usage code, e.g. HID usage 0x04 = 'a').
    KeyPress(u32),
    /// Release a key.
    KeyRelease(u32),
    /// Wait `milliseconds` before the next step. A zero delay is rejected by
    /// [`Macro::validate`]: it does nothing and only masks a lost step.
    DelayMs(u32),
    /// Type the given text (expands to KeyPress/KeyRelease pairs, agent-side).
    Text(String),
}

/// What can make a macro or a library invalid.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum MacroError {
    /// A macro must have at least one step: an empty macro replays nothing.
    #[error("macro is empty: at least one step is required")]
    Empty,
    /// More than [`MAX_STEPS`] steps in one macro.
    #[error("macro has {steps} steps (limit {MAX_STEPS})")]
    TooManySteps {
        /// The actual step count.
        steps: usize,
    },
    /// A `DelayMs` step longer than [`MAX_DELAY_MS`].
    #[error("delay {delay_ms} ms exceeds the per-step limit of {MAX_DELAY_MS} ms")]
    DelayTooLong {
        /// The rejected delay.
        delay_ms: u32,
    },
    /// Zero-length delay: a no-op that hides a missing tap.
    #[error("zero delay is not allowed: it does nothing")]
    ZeroDelay,
    /// All delays together exceed [`MAX_TOTAL_DELAY_MS`].
    #[error("total delay {total_ms} ms exceeds the per-macro limit of {MAX_TOTAL_DELAY_MS} ms")]
    TotalDelayTooLong {
        /// The summed delay.
        total_ms: u32,
    },
    /// A `Text` step longer than [`MAX_TEXT_PATH_LENGTH`].
    #[error("text of length {len} exceeds the limit of {MAX_TEXT_PATH_LENGTH} characters")]
    TextTooLong {
        /// The rejected length.
        len: usize,
    },
    /// An empty macro name: unusable in a UI and a duplicate magnet.
    #[error("macro name must not be empty")]
    EmptyName,
    /// `repeat = 0`, or more than [`MAX_REPEAT`]: replay must be finite.
    #[error("repeat {repeat} is invalid: must be 1..={MAX_REPEAT}")]
    InvalidRepeat {
        /// The rejected repeat count.
        repeat: u32,
    },
    /// A library may not hold two macros under the same id.
    #[error("macro id {id} is already taken")]
    DuplicateId {
        /// The colliding id.
        id: u32,
    },
    /// No macro with this id is in the library.
    #[error("macro id {id} is not in the library")]
    UnknownId {
        /// The missing id.
        id: u32,
    },
}

/// A recorded macro: an ordered list of [`MacroStep`]s, replayed `repeat`
/// times, bound to a unique `id` and a human-readable `name`.
///
/// Producing a valid `Macro` goes through [`Macro::new`], which runs
/// [`Macro::validate`]; the deserialized form is checked the same way, so
/// unvalidated data from disk still cannot enter a library through
/// [`MacroLibrary::add`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Macro {
    /// Unique id inside a [`MacroLibrary`].
    pub id: u32,
    /// Human-readable name, unique-enforced through the library only for
    /// display (ids are the real key).
    pub name: String,
    /// Ordered steps to replay.
    pub steps: Vec<MacroStep>,
    /// Replay count, 1..=99; never zero, never infinite.
    pub repeat: u32,
}

impl Macro {
    /// A new macro after validating it. `repeat` must be `1..=MAX_REPEAT`.
    pub fn new(
        id: u32,
        name: impl Into<String>,
        steps: Vec<MacroStep>,
        repeat: u32,
    ) -> Result<Self, MacroError> {
        let m = Self {
            id,
            name: name.into(),
            steps,
            repeat,
        };
        m.validate()?;
        Ok(m)
    }

    /// The validation rule every `Macro` obeys, however it was constructed
    /// (directly, deserialized, or imported). A recorded file that fails here
    /// never reaches a library.
    pub fn validate(&self) -> Result<(), MacroError> {
        if self.name.is_empty() {
            return Err(MacroError::EmptyName);
        }
        if self.steps.is_empty() {
            return Err(MacroError::Empty);
        }
        if self.steps.len() > MAX_STEPS {
            return Err(MacroError::TooManySteps {
                steps: self.steps.len(),
            });
        }
        if self.repeat == 0 || self.repeat > MAX_REPEAT {
            return Err(MacroError::InvalidRepeat {
                repeat: self.repeat,
            });
        }
        let mut total: u32 = 0;
        for step in &self.steps {
            match step {
                MacroStep::KeyPress(_) | MacroStep::KeyRelease(_) => {}
                MacroStep::DelayMs(ms) => {
                    if *ms == 0 {
                        return Err(MacroError::ZeroDelay);
                    }
                    if *ms > MAX_DELAY_MS {
                        return Err(MacroError::DelayTooLong { delay_ms: *ms });
                    }
                    total = total.saturating_add(*ms);
                }
                MacroStep::Text(s) => {
                    if s.len() > MAX_TEXT_PATH_LENGTH {
                        return Err(MacroError::TextTooLong { len: s.len() });
                    }
                }
            }
        }
        if total > MAX_TOTAL_DELAY_MS {
            return Err(MacroError::TotalDelayTooLong { total_ms: total });
        }
        Ok(())
    }

    /// The delay budget of one pass, for replay-planning and UI display.
    #[must_use]
    pub fn total_delay_ms(&self) -> u32 {
        self.steps
            .iter()
            .map(|s| match s {
                MacroStep::DelayMs(ms) => *ms,
                _ => 0,
            })
            .sum()
    }
}

/// A searchable collection of macros keyed by `id`, with names as the search
/// handle. The single source of recorded macros for the agent and the GUI.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct MacroLibrary {
    macros: Vec<Macro>,
}

impl MacroLibrary {
    /// An empty library.
    #[must_use]
    pub fn new() -> Self {
        Self { macros: Vec::new() }
    }

    /// Add a validated macro; rejects duplicate ids. The deserialize-and-add
    /// path validates as well, so no invalid macro can enter the library.
    pub fn add(&mut self, m: Macro) -> Result<(), MacroError> {
        m.validate()?;
        if self.macros.iter().any(|e| e.id == m.id) {
            return Err(MacroError::DuplicateId { id: m.id });
        }
        self.macros.push(m);
        Ok(())
    }

    /// Replace the macro carrying `m.id` after validating the replacement.
    /// Returns [`MacroError::UnknownId`] when the library has no such macro.
    pub fn replace(&mut self, m: Macro) -> Result<(), MacroError> {
        m.validate()?;
        let Some(slot) = self.macros.iter_mut().find(|e| e.id == m.id) else {
            return Err(MacroError::UnknownId { id: m.id });
        };
        *slot = m;
        Ok(())
    }

    /// Remove the macro with `id`, returning it when it was present.
    pub fn remove(&mut self, id: u32) -> Option<Macro> {
        let index = self.macros.iter().position(|m| m.id == id)?;
        Some(self.macros.remove(index))
    }

    /// The number of macros stored.
    #[must_use]
    pub fn len(&self) -> usize {
        self.macros.len()
    }

    /// Whether the library is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.macros.is_empty()
    }

    /// Look up a macro by `id`.
    #[must_use]
    pub fn get(&self, id: u32) -> Option<&Macro> {
        self.macros.iter().find(|m| m.id == id)
    }

    /// Search by id (exact) or by name (case-insensitive substring). Returns
    /// every match, ordered by id; `search` is the only membership check
    /// consumers need, so no path touches the raw storage.
    #[must_use]
    pub fn search(&self, query: &str) -> Vec<&Macro> {
        let needle = query.to_lowercase();
        let mut out: Vec<&Macro> = self
            .macros
            .iter()
            .filter(|m| m.id.to_string() == needle || m.name.to_lowercase().contains(&needle))
            .collect();
        out.sort_by_key(|m| m.id);
        out
    }

    /// Iterate the macros in id order.
    pub fn iter(&self) -> impl Iterator<Item = &Macro> + '_ {
        self.macros.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Macro {
        Macro::new(
            1,
            "Copy-paste",
            vec![
                MacroStep::KeyPress(0x16),
                MacroStep::KeyRelease(0x16),
                MacroStep::DelayMs(100),
                MacroStep::Text("git status".into()),
            ],
            3,
        )
        .unwrap()
    }

    #[test]
    fn sample_validates() {
        assert_eq!(sample().validate(), Ok(()));
    }

    #[test]
    fn json_round_trip() {
        let m = sample();
        let json = serde_json::to_string(&m).unwrap();
        let back: Macro = serde_json::from_str(&json).unwrap();
        assert_eq!(back, m);
    }

    #[test]
    fn library_json_round_trip_and_search() {
        let mut lib = MacroLibrary::new();
        lib.add(sample()).unwrap();
        lib.add(Macro::new(2, "Burn delay", vec![MacroStep::DelayMs(1000)], 1).unwrap())
            .unwrap();
        let json = serde_json::to_string(&lib).unwrap();
        let back: MacroLibrary = serde_json::from_str(&json).unwrap();
        assert_eq!(back, lib);
        assert_eq!(back.search("1").len(), 1);
        assert_eq!(back.search("burn").len(), 1);
        assert_eq!(back.search("BURN").len(), 1);
        assert_eq!(back.search("nomatch").len(), 0);
    }

    #[test]
    fn rejects_empty_macro() {
        let m = Macro {
            id: 3,
            name: "x".into(),
            steps: Vec::new(),
            repeat: 1,
        };
        assert_eq!(m.validate(), Err(MacroError::Empty));
    }

    #[test]
    fn rejects_empty_name() {
        let m = Macro {
            id: 3,
            name: String::new(),
            steps: vec![MacroStep::KeyPress(1)],
            repeat: 1,
        };
        assert_eq!(m.validate(), Err(MacroError::EmptyName));
    }

    #[test]
    fn rejects_zero_and_over_max_repeat() {
        let base = vec![MacroStep::KeyPress(1)];
        let z = Macro::new(1, "z", base.clone(), 0);
        assert_eq!(z, Err(MacroError::InvalidRepeat { repeat: 0 }));
        let big = Macro::new(2, "b", base, MAX_REPEAT + 1);
        assert_eq!(
            big,
            Err(MacroError::InvalidRepeat {
                repeat: MAX_REPEAT + 1
            })
        );
    }

    #[test]
    fn rejects_zero_delay() {
        let m = Macro::new(1, "z", vec![MacroStep::DelayMs(0)], 1);
        assert_eq!(m, Err(MacroError::ZeroDelay));
    }

    #[test]
    fn rejects_per_step_delay_over_limit() {
        let m = Macro::new(1, "z", vec![MacroStep::DelayMs(MAX_DELAY_MS + 1)], 1);
        assert_eq!(
            m,
            Err(MacroError::DelayTooLong {
                delay_ms: MAX_DELAY_MS + 1
            })
        );
    }

    #[test]
    fn rejects_total_delay_over_limit() {
        let steps = vec![MacroStep::DelayMs(MAX_DELAY_MS); 2];
        let m = Macro::new(1, "z", steps, 1);
        assert_eq!(
            m,
            Err(MacroError::TotalDelayTooLong {
                total_ms: MAX_DELAY_MS * 2
            })
        );
    }

    #[test]
    fn rejects_too_many_steps() {
        let steps = vec![MacroStep::KeyPress(1); MAX_STEPS + 1];
        let m = Macro::new(1, "z", steps, 1);
        assert_eq!(
            m,
            Err(MacroError::TooManySteps {
                steps: MAX_STEPS + 1
            })
        );
    }

    #[test]
    fn rejects_too_long_text() {
        let m = Macro::new(
            1,
            "z",
            vec![MacroStep::Text("x".repeat(MAX_TEXT_PATH_LENGTH + 1))],
            1,
        );
        assert_eq!(
            m,
            Err(MacroError::TextTooLong {
                len: MAX_TEXT_PATH_LENGTH + 1
            })
        );
    }

    #[test]
    fn library_rejects_duplicate_ids() {
        let mut lib = MacroLibrary::new();
        lib.add(sample()).unwrap();
        assert_eq!(lib.add(sample()), Err(MacroError::DuplicateId { id: 1 }));
        assert_eq!(lib.len(), 1);
    }

    #[test]
    fn library_validates_on_add() {
        let mut lib = MacroLibrary::new();
        let bad = Macro {
            id: 5,
            name: "bad".into(),
            steps: Vec::new(),
            repeat: 1,
        };
        assert_eq!(lib.add(bad), Err(MacroError::Empty));
        assert!(lib.is_empty());
    }

    #[test]
    fn total_delay_sums_only_delays() {
        let m = sample();
        assert_eq!(m.total_delay_ms(), 100);
    }

    #[test]
    fn library_replaces_an_existing_macro() {
        let mut lib = MacroLibrary::new();
        lib.add(sample()).unwrap();
        let updated = Macro::new(
            1,
            "Renamed",
            vec![MacroStep::KeyPress(0x04), MacroStep::KeyRelease(0x04)],
            5,
        )
        .unwrap();
        lib.replace(updated.clone()).unwrap();
        assert_eq!(lib.get(1), Some(&updated));
        assert_eq!(lib.len(), 1);
    }

    #[test]
    fn library_rejects_replacing_with_an_invalid_or_unknown_macro() {
        let mut lib = MacroLibrary::new();
        lib.add(sample()).unwrap();
        let invalid = Macro {
            id: 1,
            name: String::new(),
            steps: vec![MacroStep::KeyPress(1)],
            repeat: 1,
        };
        assert_eq!(lib.replace(invalid), Err(MacroError::EmptyName));
        assert_eq!(lib.get(1), Some(&sample()));

        let unknown = Macro::new(9, "Missing", vec![MacroStep::KeyPress(1)], 1).unwrap();
        assert_eq!(lib.replace(unknown), Err(MacroError::UnknownId { id: 9 }));
    }

    #[test]
    fn library_removes_a_macro_by_id() {
        let mut lib = MacroLibrary::new();
        lib.add(sample()).unwrap();
        assert_eq!(lib.remove(1), Some(sample()));
        assert!(lib.is_empty());
        assert_eq!(lib.remove(1), None);
    }
}
