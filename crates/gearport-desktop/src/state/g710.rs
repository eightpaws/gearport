//! G710+ control state: the agent's versioned JSON report as a typed view,
//! the confirmation gate as an issue the panel can render, and the G-key
//! remap target table the binding pickers offer.
//!
//! The agent answers [`gearport_ipc::Agent::run_g710`] with a versioned JSON
//! report (`kind` + `schema_version` + the step's payload). The GUI never
//! parses raw frames itself: it reads the report fields this module exposes,
//! so a schema bump is a change here and nowhere else.

use std::ops::Range;

use gearport_core::config::{G710_KEYS_PER_LAYER, G710Profiles};
use gearport_device_registry::g710::{G710_DRIVER_ID, G710_PRODUCT_ID};
use gearport_ipc::{G710CommandError, G710Response};
use serde_json::Value;

use super::{AppState, DeviceRecord};

/// The G-keys on the keyboard, G1..G6 (`docs/specs/g710-protocol.md`
/// section 4) - one feature 9 mapping entry each.
pub const GKEY_COUNT: usize = 6;
const _: () = assert!(GKEY_COUNT == G710_KEYS_PER_LAYER);

/// One selectable target command for a G-key assignment: the display
/// label and the USB HID keyboard-page usage code the firmware emits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GKeyTarget {
    /// The locale-neutral hardware key name shown in the picker (`F1`,
    /// `A`, `Page Up`), like the panel's `M1`..`M-R` labels.
    pub label: &'static str,
    /// The USB HID keyboard-page usage (`0x07`) carried in the feature 9
    /// mapping entry for this target.
    pub usage: u16,
}

/// The full audited target catalog for G-key assignments, in display
/// order: the function keys F1..F12, the letters A-Z, the digits 1-0,
/// then the editing and navigation keys.
///
/// This mirrors `gearport-legacy`'s audited `GKEY_COMMANDS`
/// (`crates/gearport-legacy/src/mapping.rs`) - the owner of the wire-side
/// decision. `gearport-desktop` is a pure IPC client and does not link the
/// legacy crate, so this copy feeds the picker only; the agent validates
/// every [`G710Request::Remap`] through `validated_remap_table` against
/// its own catalog before it reaches the encoder, and remains the sole
/// authority on acceptance. Consumer-page (media) codes stay absent: no
/// spec, capture, or fixture shows feature 9 accepting them, and the
/// agent refuses every usage outside its catalog.
pub const GKEY_TARGETS: &[GKeyTarget] = &[
    // Function keys F1..F12 (0x003a..0x0045).
    GKeyTarget {
        label: "F1",
        usage: 0x003a,
    },
    GKeyTarget {
        label: "F2",
        usage: 0x003b,
    },
    GKeyTarget {
        label: "F3",
        usage: 0x003c,
    },
    GKeyTarget {
        label: "F4",
        usage: 0x003d,
    },
    GKeyTarget {
        label: "F5",
        usage: 0x003e,
    },
    GKeyTarget {
        label: "F6",
        usage: 0x003f,
    },
    GKeyTarget {
        label: "F7",
        usage: 0x0040,
    },
    GKeyTarget {
        label: "F8",
        usage: 0x0041,
    },
    GKeyTarget {
        label: "F9",
        usage: 0x0042,
    },
    GKeyTarget {
        label: "F10",
        usage: 0x0043,
    },
    GKeyTarget {
        label: "F11",
        usage: 0x0044,
    },
    GKeyTarget {
        label: "F12",
        usage: 0x0045,
    },
    // Letters A-Z (0x0004..0x001d).
    GKeyTarget {
        label: "A",
        usage: 0x0004,
    },
    GKeyTarget {
        label: "B",
        usage: 0x0005,
    },
    GKeyTarget {
        label: "C",
        usage: 0x0006,
    },
    GKeyTarget {
        label: "D",
        usage: 0x0007,
    },
    GKeyTarget {
        label: "E",
        usage: 0x0008,
    },
    GKeyTarget {
        label: "F",
        usage: 0x0009,
    },
    GKeyTarget {
        label: "G",
        usage: 0x000a,
    },
    GKeyTarget {
        label: "H",
        usage: 0x000b,
    },
    GKeyTarget {
        label: "I",
        usage: 0x000c,
    },
    GKeyTarget {
        label: "J",
        usage: 0x000d,
    },
    GKeyTarget {
        label: "K",
        usage: 0x000e,
    },
    GKeyTarget {
        label: "L",
        usage: 0x000f,
    },
    GKeyTarget {
        label: "M",
        usage: 0x0010,
    },
    GKeyTarget {
        label: "N",
        usage: 0x0011,
    },
    GKeyTarget {
        label: "O",
        usage: 0x0012,
    },
    GKeyTarget {
        label: "P",
        usage: 0x0013,
    },
    GKeyTarget {
        label: "Q",
        usage: 0x0014,
    },
    GKeyTarget {
        label: "R",
        usage: 0x0015,
    },
    GKeyTarget {
        label: "S",
        usage: 0x0016,
    },
    GKeyTarget {
        label: "T",
        usage: 0x0017,
    },
    GKeyTarget {
        label: "U",
        usage: 0x0018,
    },
    GKeyTarget {
        label: "V",
        usage: 0x0019,
    },
    GKeyTarget {
        label: "W",
        usage: 0x001a,
    },
    GKeyTarget {
        label: "X",
        usage: 0x001b,
    },
    GKeyTarget {
        label: "Y",
        usage: 0x001c,
    },
    GKeyTarget {
        label: "Z",
        usage: 0x001d,
    },
    // Digits 1-9 then 0 (0x001e..0x0027).
    GKeyTarget {
        label: "1",
        usage: 0x001e,
    },
    GKeyTarget {
        label: "2",
        usage: 0x001f,
    },
    GKeyTarget {
        label: "3",
        usage: 0x0020,
    },
    GKeyTarget {
        label: "4",
        usage: 0x0021,
    },
    GKeyTarget {
        label: "5",
        usage: 0x0022,
    },
    GKeyTarget {
        label: "6",
        usage: 0x0023,
    },
    GKeyTarget {
        label: "7",
        usage: 0x0024,
    },
    GKeyTarget {
        label: "8",
        usage: 0x0025,
    },
    GKeyTarget {
        label: "9",
        usage: 0x0026,
    },
    GKeyTarget {
        label: "0",
        usage: 0x0027,
    },
    // Editing and navigation keys.
    GKeyTarget {
        label: "Enter",
        usage: 0x0028,
    },
    GKeyTarget {
        label: "Esc",
        usage: 0x0029,
    },
    GKeyTarget {
        label: "Backspace",
        usage: 0x002a,
    },
    GKeyTarget {
        label: "Tab",
        usage: 0x002b,
    },
    GKeyTarget {
        label: "Home",
        usage: 0x004a,
    },
    GKeyTarget {
        label: "Page Up",
        usage: 0x004b,
    },
    GKeyTarget {
        label: "Delete",
        usage: 0x004c,
    },
    GKeyTarget {
        label: "End",
        usage: 0x004d,
    },
    GKeyTarget {
        label: "Page Down",
        usage: 0x004e,
    },
    GKeyTarget {
        label: "Right",
        usage: 0x004f,
    },
    GKeyTarget {
        label: "Left",
        usage: 0x0050,
    },
    GKeyTarget {
        label: "Down",
        usage: 0x0051,
    },
    GKeyTarget {
        label: "Up",
        usage: 0x0052,
    },
];

/// Per-group row counts of [`GKEY_TARGETS`], in display order.
const FUNCTION_KEY_ROWS: usize = 12;
const LETTER_ROWS: usize = 26;
const DIGIT_ROWS: usize = 10;
const NAVIGATION_ROWS: usize = 13;

/// The number of selectable targets: the length of [`GKEY_TARGETS`].
pub const GKEY_TARGET_COUNT: usize = GKEY_TARGETS.len();

/// The catalog's display groups, in order: function keys, letters,
/// digits, then editing and navigation. The ranges partition
/// [`GKEY_TARGETS`] end to end; the panel renders one section per group.
pub const FUNCTION_KEY_GROUP: Range<usize> = 0..FUNCTION_KEY_ROWS;
pub const LETTER_GROUP: Range<usize> =
    FUNCTION_KEY_ROWS..FUNCTION_KEY_ROWS + LETTER_ROWS;
pub const DIGIT_GROUP: Range<usize> =
    FUNCTION_KEY_ROWS + LETTER_ROWS..FUNCTION_KEY_ROWS + LETTER_ROWS + DIGIT_ROWS;
pub const NAVIGATION_GROUP: Range<usize> = FUNCTION_KEY_ROWS
    + LETTER_ROWS
    + DIGIT_ROWS..FUNCTION_KEY_ROWS + LETTER_ROWS + DIGIT_ROWS + NAVIGATION_ROWS;

/// The factory-default selection: G1..G6 mapped to F1..F6, as target
/// indices into [`GKEY_TARGETS`] (`g710-protocol.md` section 4).
pub const DEFAULT_GKEY_SELECTION: [usize; GKEY_COUNT] = [0, 1, 2, 3, 4, 5];

/// The display label of remap target `index`: the target's locale-neutral
/// hardware key name (`F1`, `A`, `Page Up`, …). An index past the catalog
/// clamps to its last entry instead of panicking, like [`remap_usages`].
#[must_use]
pub fn remap_target_label(index: usize) -> String {
    GKEY_TARGETS[index.min(GKEY_TARGET_COUNT - 1)].label.to_string()
}

/// Build the `G710Request::Remap` usage list for a per-G-key selection of
/// target indices: one usage per G key, in G1.. order, exactly the shape
/// the agent's `validated_remap_table` expects. An index past the target
/// table clamps to its last entry instead of panicking; the pickers only
/// ever produce in-range indices.
#[must_use]
pub fn remap_usages(selection: &[usize; GKEY_COUNT]) -> Vec<u16> {
    selection
        .iter()
        .map(|&index| GKEY_TARGETS[index.min(GKEY_TARGET_COUNT - 1)].usage)
        .collect()
}


/// One picker selection (catalog indices, G1.. order) as the usage row a
/// hardware layer persists.
#[must_use]
pub fn usages_from_layer(selection: &[usize; GKEY_COUNT]) -> [u16; GKEY_COUNT] {
    std::array::from_fn(|gkey| {
        GKEY_TARGETS[selection[gkey].min(GKEY_TARGET_COUNT - 1)].usage
    })
}

/// One persisted usage row back as catalog indices, or `None` when the row
/// carries a code outside [`GKEY_TARGETS`]: a stale or hand-edited value
/// must not half-restore a layer, so the caller keeps the factory selection.
#[must_use]
pub fn layer_from_usages(row: &[u16; GKEY_COUNT]) -> Option<[usize; GKEY_COUNT]> {
    let mut selection = [0; GKEY_COUNT];
    for (slot, &usage) in selection.iter_mut().zip(row) {
        *slot = GKEY_TARGETS.iter().position(|target| target.usage == usage)?;
    }
    Some(selection)
}

/// Saved layer tables restored into fresh factory tables: every layer whose
/// row parses fully against the catalog replaces the factory selection.
#[must_use]
pub fn tables_from_profiles(profiles: &G710Profiles) -> [[usize; GKEY_COUNT]; 3] {
    let G710Profiles { m1, m2, m3 } = *profiles;
    let mut tables = [DEFAULT_GKEY_SELECTION; 3];
    for (table, saved) in tables.iter_mut().zip([m1, m2, m3]) {
        if let Some(selection) = saved.and_then(|row| layer_from_usages(&row)) {
            *table = selection;
        }
    }
    tables
}

impl AppState {
    /// The G710+ panel's saved per-layer tables, if any layer was saved.
    #[must_use]
    pub fn g710_saved_profiles(&self) -> Option<G710Profiles> {
        self.config.app_settings.g710_profiles
    }

    /// Persist the panel's edited per-layer tables through the tracked config
    /// file. Display state only: the write reaches `config.toml`, never the
    /// device - the panel's Apply button is the sole sender.
    pub fn commit_g710_profiles(&mut self, profiles: G710Profiles) {
        self.config
            .edit(|config| config.app_settings.g710_profiles = Some(profiles));
        self.persist_config("g710 layer tables");
    }
}

/// Which `DeviceRecord` is the G710+ (046d:c24d). One owner for both the
/// Home grouping and the panel gating: the snapshot supplies the
/// driver family (`G710_DRIVER_ID`), falling back to the raw product key
/// for a record that never carried one.
#[must_use]
pub fn is_g710_record(record: &DeviceRecord) -> bool {
    if record.driver_id.as_deref() == Some(G710_DRIVER_ID) {
        return true;
    }
    record.model_key == format!("raw:{G710_PRODUCT_ID:04x}")
}

/// One parsed agent report: the readable slice of a `Status`, `Backup`, or
/// write report. `None` fields are fields the agent did not report.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct G710Report {
    /// The `kind` the report names itself with (`gearport-g710-status`, …).
    pub kind: Option<String>,
    /// The device's own name, as the probe read it.
    pub device_name: Option<String>,
    /// The LED nibble as the wire byte answers it (hex, shift not removed).
    pub leds: Option<String>,
    /// The backlight brightness as the GET answered it (hex, `0xNN`).
    pub backlight: Option<String>,
    /// The game-mode state as a lowercase label (`on`/`off`).
    pub game_mode: Option<String>,
    /// How many M-keys the keyboard reports lit.
    pub m_keys_lit: Option<u32>,
    /// The agent's notes about the read or write.
    pub notes: Vec<String>,
    /// Whether a write session rolled its steps back.
    pub rolled_back: Option<bool>,
    /// How many steps a rollback took.
    pub rollback_steps: Option<usize>,
}

impl G710Report {
    /// Parse one report JSON into the typed view, or `None` when the payload
    /// is not a G710+ report at all: arrays, scalars, and malformed JSON are
    /// not report objects and never yield an empty-but-"parsed" report.
    #[must_use]
    pub fn parse(json: &str) -> Option<Self> {
        let value: Value = serde_json::from_str(json).ok()?;
        if !value.is_object() {
            return None;
        }
        let text = |field: &str| {
            value
                .get(field)
                .and_then(Value::as_str)
                .map(str::to_string)
        };
        let array = |field: &str| {
            value
                .get(field)
                .and_then(Value::as_array)
                .map_or_default(|items| {
                    items
                        .iter()
                        .filter_map(|item| item.as_str().map(str::to_string))
                        .collect()
                })
        };
        let count = |field: &str| {
            value.get(field).and_then(Value::as_array).map(Vec::len)
        };
        Some(Self {
            kind: text("kind"),
            device_name: text("device_name"),
            leds: text("leds"),
            backlight: text("backlight"),
            game_mode: text("game_mode"),
            m_keys_lit: value
                .get("m_keys_lit")
                .and_then(Value::as_u64)
                .and_then(|n| u32::try_from(n).ok()),
            notes: array("notes"),
            rolled_back: value.get("rolled_back").and_then(Value::as_bool),
            rollback_steps: count("rollback"),
        })
    }
}

/// Why a `run_g710` request did not come back served: the agent's refusal
/// (there is no agent-side "unreachable" variant; a dead agent never answers).
/// Each variant has one label key the panel renders.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum G710Issue {
    /// The write needs the user's confirmation before it is sent again.
    ConfirmationRequired,
    /// The live G710+ control transport is not available on this host.
    Unsupported,
    /// A rollback was asked for, but the agent recorded no pre-state to restore.
    NoSavedState,
    /// The device could not be reached or opened.
    Device {
        /// The transport's reason.
        message: String,
    },
    /// The payload could not be encoded into a feature frame.
    Encoding {
        /// The encoder's reason.
        message: String,
    },
    /// The device refused or failed a write the plan accepted.
    Write {
        /// The transport's reason.
        message: String,
    },
}

impl G710Issue {
    /// The catalog key of this issue's label.
    #[must_use]
    pub fn label_key(&self) -> &'static str {
        match self {
            Self::ConfirmationRequired => "g710.issue_confirmation_required",
            Self::Unsupported => "g710.issue_unsupported",
            Self::NoSavedState => "g710.issue_no_saved_state",
            Self::Device { .. } => "g710.issue_device",
            Self::Encoding { .. } => "g710.issue_encoding",
            Self::Write { .. } => "g710.issue_write",
        }
    }

    /// The interpolated reason, when the issue carries one.
    #[must_use]
    pub fn message(&self) -> Option<&str> {
        match self {
            Self::Device { message } | Self::Encoding { message } | Self::Write { message } => {
                Some(message)
            }
            Self::ConfirmationRequired | Self::Unsupported | Self::NoSavedState => None,
        }
    }
}

/// Map one agent answer to the issue the GUI shows, if any.
#[must_use]
pub fn issue_of(response: &G710Response) -> Option<G710Issue> {
    match &response.error {
        Some(G710CommandError::ConfirmationRequired) => Some(G710Issue::ConfirmationRequired),
        Some(G710CommandError::Unsupported) => Some(G710Issue::Unsupported),
        Some(G710CommandError::NoSavedState) => Some(G710Issue::NoSavedState),
        Some(G710CommandError::Device { message }) => {
            Some(G710Issue::Device { message: message.clone() })
        }
        Some(G710CommandError::Encoding { message }) => {
            Some(G710Issue::Encoding { message: message.clone() })
        }
        Some(G710CommandError::Write { message }) => {
            Some(G710Issue::Write { message: message.clone() })
        }
        None => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The default selection builds exactly the documented factory table:
    /// G1..G6 -> F1..F6, usages `0x003a..0x003f`, one entry per key in
    /// G1.. order - the shape `gearport-agent-core` feeds to
    /// `validated_remap_table`.
    #[test]
    fn default_selection_builds_the_documented_factory_table() {
        assert_eq!(
            remap_usages(&DEFAULT_GKEY_SELECTION),
            vec![0x003a, 0x003b, 0x003c, 0x003d, 0x003e, 0x003f]
        );
    }

    /// Every target index maps to its own usage, and a selection mixing
    /// targets across the whole F1..F12 range carries each chosen code in
    /// G-key order.
    #[test]
    fn remap_usages_maps_each_selected_target_in_order() {
        // G1->F3, G2->F12, G3->F7, G4->F1, G5->F10, G6->F5.
        let selection = [2, 11, 6, 0, 9, 4];
        assert_eq!(
            remap_usages(&selection),
            vec![0x003c, 0x0045, 0x0040, 0x003a, 0x0043, 0x003e]
        );
    }

    /// An index past the target table clamps to the last entry instead of
    /// panicking: the pickers never produce such an index, but the builder
    /// must stay total.
    #[test]
    fn remap_usages_clamps_an_out_of_range_index() {
        let selection = [usize::MAX, 0, 1, 2, 3, 4];
        assert_eq!(
            remap_usages(&selection)[0],
            GKEY_TARGETS[GKEY_TARGET_COUNT - 1].usage
        );
    }

    /// Target labels are the locale-neutral hardware key names of the
    /// catalog, from `F1` through the last navigation key.
    #[test]
    fn remap_target_labels_name_every_catalog_entry() {
        let labels: Vec<String> = (0..GKEY_TARGET_COUNT).map(remap_target_label).collect();
        assert_eq!(labels.first().map(String::as_str), Some("F1"));
        assert_eq!(labels.last().map(String::as_str), Some("Up"));
        assert_eq!(labels.len(), GKEY_TARGET_COUNT);
        // A label lookup past the catalog clamps like the usage builder.
        assert_eq!(remap_target_label(usize::MAX), "Up");
    }

    /// The mirrored catalog matches gearport-legacy's audited
    /// `GKEY_COMMANDS` (`crates/gearport-legacy/src/mapping.rs`): the head
    /// is the documented factory window F1..F6/F1..F12 at `0x003a..0x0045`,
    /// every group holds its documented row count, labels and usages are
    /// unique, and spot-checked codes sit on their exact keyboard-page
    /// values. If this test ever fails against a legacy bump, the picker
    /// copy here must move with the owner.
    #[test]
    fn gkey_targets_mirror_the_legacy_audited_catalog() {
        // The factory window keeps its documented identity: the first
        // twelve entries are F1..F12 value for value.
        let head: Vec<u16> = GKEY_TARGETS[..12].iter().map(|t| t.usage).collect();
        assert_eq!(
            head,
            [
                0x003a, 0x003b, 0x003c, 0x003d, 0x003e, 0x003f, 0x0040, 0x0041, 0x0042, 0x0043,
                0x0044, 0x0045,
            ]
        );
        // Group partition: contiguous ranges covering the whole catalog.
        let groups = [
            FUNCTION_KEY_GROUP.clone(),
            LETTER_GROUP.clone(),
            DIGIT_GROUP.clone(),
            NAVIGATION_GROUP.clone(),
        ];
        let mut cursor = 0;
        for range in &groups {
            assert_eq!(range.start, cursor, "groups must tile the catalog");
            cursor = range.end;
        }
        assert_eq!(cursor, GKEY_TARGET_COUNT, "the last group ends the catalog");
        assert_eq!(FUNCTION_KEY_GROUP.len(), 12, "F1..F12");
        assert_eq!(LETTER_GROUP.len(), 26, "A-Z");
        assert_eq!(DIGIT_GROUP.len(), 10, "1-0");
        assert_eq!(NAVIGATION_GROUP.len(), 13, "editing and navigation keys");
        // Spot checks across every group, at the exact codes.
        let usage_of = |label: &str| GKEY_TARGETS.iter().find(|t| t.label == label).map(|t| t.usage);
        assert_eq!(usage_of("F1"), Some(0x003a));
        assert_eq!(usage_of("F12"), Some(0x0045));
        assert_eq!(usage_of("A"), Some(0x0004));
        assert_eq!(usage_of("Z"), Some(0x001d));
        assert_eq!(usage_of("1"), Some(0x001e));
        assert_eq!(usage_of("0"), Some(0x0027));
        assert_eq!(usage_of("Enter"), Some(0x0028));
        assert_eq!(usage_of("Esc"), Some(0x0029));
        assert_eq!(usage_of("Backspace"), Some(0x002a));
        assert_eq!(usage_of("Tab"), Some(0x002b));
        assert_eq!(usage_of("Home"), Some(0x004a));
        assert_eq!(usage_of("Page Up"), Some(0x004b));
        assert_eq!(usage_of("Delete"), Some(0x004c));
        assert_eq!(usage_of("End"), Some(0x004d));
        assert_eq!(usage_of("Page Down"), Some(0x004e));
        assert_eq!(usage_of("Right"), Some(0x004f));
        assert_eq!(usage_of("Left"), Some(0x0050));
        assert_eq!(usage_of("Down"), Some(0x0051));
        assert_eq!(usage_of("Up"), Some(0x0052));
        // Uniqueness on both axes: duplicate targets would make the picker
        // ambiguous and defeat the agent-side validator's rules.
        for (index, target) in GKEY_TARGETS.iter().enumerate() {
            let earlier = &GKEY_TARGETS[..index];
            assert!(
                !earlier.iter().any(|t| t.label == target.label),
                "duplicate label {:?}",
                target.label
            );
            assert!(
                !earlier.iter().any(|t| t.usage == target.usage),
                "duplicate usage 0x{:04x}",
                target.usage
            );
        }
    }

    /// The fixture is the exact shape `gearport-agent-core::g710` writes for a
    /// `Status` reply: `kind` + `schema_version` + the pre-state fields.
    const STATUS_JSON: &str = r#"{"kind":"gearport-g710-status","schema_version":1,"device_name":"Logitech G710+","leds":"30","backlight":"0x08","mapping":null,"game_mode":"off","m_keys_lit":2,"notes":["probe ok"],"frames":[]}"#;

    #[test]
    fn g710_report_reads_the_agent_status_fields() {
        let report = G710Report::parse(STATUS_JSON).expect("the fixture is a G710+ report");
        assert_eq!(report.kind.as_deref(), Some("gearport-g710-status"));
        assert_eq!(report.device_name.as_deref(), Some("Logitech G710+"));
        assert_eq!(report.leds.as_deref(), Some("30"));
        assert_eq!(report.backlight.as_deref(), Some("0x08"));
        assert_eq!(report.game_mode.as_deref(), Some("off"));
        assert_eq!(report.m_keys_lit, Some(2));
        assert_eq!(report.notes, vec!["probe ok".to_string()]);
    }

    #[test]
    fn g710_report_reads_the_write_rollback_fields() {
        let json = r#"{"kind":"gearport-g710-leds","schema_version":1,"pre_state":{},"steps":[],"rolled_back":true,"rollback":[{"id":1}],"cache":{}}"#;
        let report = G710Report::parse(json).expect("a write report");
        assert_eq!(report.rolled_back, Some(true));
        assert_eq!(report.rollback_steps, Some(1));
    }

    /// `rollback_steps` is the length of the agent's rollback array, and the
    /// write report's nested `pre_state` stays nested: the flat view reads
    /// top-level fields only.
    #[test]
    fn g710_report_counts_rollback_steps_and_keeps_pre_state_nested() {
        let json = r#"{"kind":"gearport-g710-game-mode","schema_version":2,"pre_state":{"device_name":"Logitech G710+"},"steps":[],"rolled_back":true,"rollback":[{"id":1},{"id":2},{"id":3}],"cache":{}}"#;
        let report = G710Report::parse(json).expect("a write report");
        assert_eq!(report.rollback_steps, Some(3));
        assert_eq!(report.rolled_back, Some(true));
        assert_eq!(
            report.device_name, None,
            "the nested pre_state is not flattened into the view"
        );
    }

    /// A Backup reply carries the same flat pre-state fields as Status,
    /// under its own `kind`.
    #[test]
    fn g710_report_reads_the_backup_reply_fields() {
        let json = r#"{"kind":"gearport-g710-backup","schema_version":2,"device_name":"Logitech G710+","leds":"30","backlight":"0x0a","mapping":"0102","game_mode":"on","notes":["backup read"]}"#;
        let report = G710Report::parse(json).expect("a backup report");
        assert_eq!(report.kind.as_deref(), Some("gearport-g710-backup"));
        assert_eq!(report.device_name.as_deref(), Some("Logitech G710+"));
        assert_eq!(report.leds.as_deref(), Some("30"));
        assert_eq!(report.backlight.as_deref(), Some("0x0a"));
        assert_eq!(report.game_mode.as_deref(), Some("on"));
        assert_eq!(report.notes, vec!["backup read".to_string()]);
        assert_eq!(report.m_keys_lit, None);
        assert_eq!(report.rolled_back, None);
        assert_eq!(report.rollback_steps, None);
    }

    /// Payloads that are valid JSON but not report objects - arrays,
    /// scalars, malformed text - parse to `None` instead of an empty-but-
    /// "parsed" report, so the panel can say the report was unreadable.
    #[test]
    fn g710_report_parse_rejects_payloads_that_are_not_objects() {
        for json in [
            "[]",
            "[1, 2]",
            "42",
            "\"gearport-g710-status\"",
            "null",
            "true",
            "{",
            "",
        ] {
            assert_eq!(G710Report::parse(json), None, "{json:?} is not a report");
        }
    }

    /// Field types the agent never sends still must not corrupt the view: a
    /// lit count past `u32`, notes mixed with non-strings, and non-array /
    /// non-bool write fields degrade to `None` or get filtered, never panic.
    #[test]
    fn g710_report_degrades_wrong_field_types() {
        let json = r#"{"kind":"gearport-g710-status","m_keys_lit":4294967296,"notes":["ok",7,null],"rollback":5,"rolled_back":"yes"}"#;
        let report = G710Report::parse(json).expect("the object still parses");
        assert_eq!(report.m_keys_lit, None, "a count past u32::MAX does not fit");
        assert_eq!(report.notes, vec!["ok".to_string()], "non-string notes drop");
        assert_eq!(report.rollback_steps, None, "a non-array rollback is not counted");
        assert_eq!(report.rolled_back, None, "a non-bool rolled_back is ignored");
    }

    /// Every agent refusal maps to exactly one issue with its catalog key;
    /// only the three carrying reasons expose a message, and a served answer
    /// carries no issue at all.
    #[test]
    fn g710_issue_maps_every_command_error_variant() {
        let refused = |error: G710CommandError| G710Response {
            ok: false,
            json: String::new(),
            error: Some(error),
        };

        let unsupported =
            issue_of(&refused(G710CommandError::Unsupported)).expect("Unsupported maps");
        assert_eq!(unsupported, G710Issue::Unsupported);
        assert_eq!(unsupported.label_key(), "g710.issue_unsupported");
        assert_eq!(unsupported.message(), None);

        let encoding = issue_of(&refused(G710CommandError::Encoding {
            message: "layer outside M1..M3".to_string(),
        }))
        .expect("Encoding maps");
        assert_eq!(
            encoding,
            G710Issue::Encoding {
                message: "layer outside M1..M3".to_string()
            }
        );
        assert_eq!(encoding.label_key(), "g710.issue_encoding");
        assert_eq!(encoding.message(), Some("layer outside M1..M3"));

        let write = issue_of(&refused(G710CommandError::Write {
            message: "readback mismatch".to_string(),
        }))
        .expect("Write maps");
        assert_eq!(write, G710Issue::Write {
            message: "readback mismatch".to_string()
        });
        assert_eq!(write.label_key(), "g710.issue_write");
        assert_eq!(write.message(), Some("readback mismatch"));

        let served = G710Response {
            ok: true,
            json: "{}".to_string(),
            error: None,
        };
        assert_eq!(issue_of(&served), None, "a served answer has no issue");
    }

    #[test]
    fn g710_issue_maps_the_confirmation_gate() {
        let response = G710Response {
            ok: false,
            json: String::new(),
            error: Some(G710CommandError::ConfirmationRequired),
        };
        let issue = issue_of(&response).expect("the refusal maps to an issue");
        assert_eq!(issue, G710Issue::ConfirmationRequired);
        assert_eq!(issue.label_key(), "g710.issue_confirmation_required");
        assert_eq!(issue.message(), None);
    }

    /// A rollback the agent cannot honor - nothing was recorded to restore -
    /// surfaces as its own issue, never as a generic device failure.
    #[test]
    fn g710_issue_maps_the_missing_rollback_record() {
        let response = G710Response {
            ok: false,
            json: String::new(),
            error: Some(G710CommandError::NoSavedState),
        };
        let issue = issue_of(&response).expect("the refusal maps to an issue");
        assert_eq!(issue, G710Issue::NoSavedState);
        assert_eq!(issue.label_key(), "g710.issue_no_saved_state");
        assert_eq!(issue.message(), None);
    }

    #[test]
    fn g710_issue_keeps_the_device_reason() {
        let response = G710Response {
            ok: false,
            json: String::new(),
            error: Some(G710CommandError::Device {
                message: "the G710+ is not connected".to_string(),
            }),
        };
        let issue = issue_of(&response).expect("the refusal maps to an issue");
        assert_eq!(
            issue,
            G710Issue::Device {
                message: "the G710+ is not connected".to_string()
            }
        );
        assert_eq!(issue.label_key(), "g710.issue_device");
    }

    /// The snapshot's driver family names a G710+ record; a record that
    /// never carried one falls back to its raw product key.
    #[test]
    fn is_g710_record_reads_the_snapshot_driver_identity() {
        use crate::state::Presence;
        use gearport_core::device::DeviceKind;

        let record = |driver_id: Option<&str>, model_key: &str| DeviceRecord {
            config_key: "test".to_string(),
            canonical_key: None,
            persistent: false,
            route_key: "test".to_string(),
            model_key: model_key.to_string(),
            model_name: "any display name".to_string(),
            display_name: "any display name".to_string(),
            asset: None,
            model_info: None,
            codename: None,
            wpid: None,
            serial_number: None,
            unit_id: [0; 4],
            driver_id: driver_id.map(str::to_string),
            registry_model_id: None,
            route: None,
            receiver_brand: None,
            capture_id: None,
            camera_pan_tilt: None,
            kind: DeviceKind::Unknown,
            capabilities: None,
            hidpp10: false,
            light_capabilities: None,
            slot: 0,
            presence: Presence::Listed(crate::state::Link::Online),
            battery: None,
            settings_revision: 0,
            stale_pairings: Vec::new(),
        };

        assert!(is_g710_record(&record(
            Some(gearport_device_registry::g710::G710_DRIVER_ID),
            "raw:ffff"
        )));
        assert!(is_g710_record(&record(None, "raw:c24d")));
        assert!(!is_g710_record(&record(None, "raw:ffff")));
    }
}