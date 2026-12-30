//! G HUB -> Gearport migration plan, built read-only from `settings.db`
//! (WP7 plan stage; contract `docs/specs/migrate-contract.md` §1.2, §2.1, §4).
//!
//! The Rust twin of `tools/migrate_plan.py`: opens `settings.db` through the
//! read-only SQLite reader ([`crate::sqlite_ro`], WAL-aware), consults only
//! the whitelisted table/columns (`data`: `_id`, `_date_created`, `file`) and
//! whitelisted `data.file` paths, masks every secret-named value
//! ([`crate::secrets::name_is_secret`]) with a SHA-256 prefix fingerprint, and
//! produces a `MigrationPlan` with devices, profiles, and the per-assignment
//! mapping onto Gearport ButtonIds. Nothing is written, modified, or synced;
//! secret values never enter the plan.

use std::{collections::BTreeMap, path::Path};

use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::{
    secrets::name_is_secret,
    sqlite_ro::{Db, SqliteValue},
};

/// Tables and columns the plan builder is allowed to read. Anything else in
/// the database is reported by name and never queried.
pub const TABLE_WHITELIST: [(&str, &[&str]); 2] = [
    ("data", &["_id", "_date_created", "file"]),
    (
        "snapshots",
        &["_id", "_date_created", "uuid", "label", "file"],
    ),
];

/// Top-level keys of the `data.file` JSON blob the plan may consult.
pub const BLOB_KEY_WHITELIST: [&str; 2] = ["devices/known", "profiles"];

/// Device fields copied out of `devices/known.knownList[]` (contract §4.1).
/// `serialNumber` is intentionally not read at all.
pub const DEVICE_FIELD_WHITELIST: [&str; 4] = ["modelId", "baseModelId", "type", "signature"];

/// One entry of the G HUB slot -> Gearport ButtonId map.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct SlotMapping {
    /// Candidate Gearport control (`ButtonId::G6`, `UNMAPPED`, ...).
    pub target: &'static str,
    /// `verified`, `inferred`, `unmapped`, `settings`, `unparsed`.
    pub confidence: &'static str,
    /// Why this confidence (empty for verified).
    pub reason: &'static str,
}

/// Verified G HUB slot -> candidate Gearport ButtonId (mirror of
/// `tools/migrate_plan.py`; 1:1 entries match `gearport-core`
/// `bindings/button.rs` `G_BUTTONS = G6..G9`).
pub const SLOT_BUTTON_MAP: [(&str, SlotMapping); 13] = [
    (
        "g6",
        SlotMapping {
            target: "ButtonId::G6",
            confidence: "verified",
            reason: "",
        },
    ),
    (
        "g7",
        SlotMapping {
            target: "ButtonId::G7",
            confidence: "verified",
            reason: "",
        },
    ),
    (
        "g8",
        SlotMapping {
            target: "ButtonId::G8",
            confidence: "verified",
            reason: "",
        },
    ),
    (
        "g9",
        SlotMapping {
            target: "ButtonId::G9",
            confidence: "verified",
            reason: "",
        },
    ),
    (
        "g1",
        SlotMapping {
            target: "UNMAPPED",
            confidence: "unmapped",
            reason: "нет 1:1 ButtonId; на G502 X это физическая кнопка поверх OS-hook-поверхности",
        },
    ),
    (
        "g2",
        SlotMapping {
            target: "UNMAPPED",
            confidence: "unmapped",
            reason: "нет 1:1 ButtonId; на G502 X это физическая кнопка поверх OS-hook-поверхности",
        },
    ),
    (
        "g3",
        SlotMapping {
            target: "UNMAPPED",
            confidence: "unmapped",
            reason: "нет 1:1 ButtonId; на G502 X это физическая кнопка поверх OS-hook-поверхности",
        },
    ),
    (
        "g4",
        SlotMapping {
            target: "UNMAPPED",
            confidence: "unmapped",
            reason: "нет 1:1 ButtonId; на G502 X это физическая кнопка поверх OS-hook-поверхности",
        },
    ),
    (
        "g5",
        SlotMapping {
            target: "UNMAPPED",
            confidence: "unmapped",
            reason: "нет 1:1 ButtonId; на G502 X это физическая кнопка поверх OS-hook-поверхности",
        },
    ),
    (
        "g10",
        SlotMapping {
            target: "UNMAPPED",
            confidence: "unmapped",
            reason: "нет 1:1 ButtonId",
        },
    ),
    (
        "g11",
        SlotMapping {
            target: "UNMAPPED",
            confidence: "unmapped",
            reason: "нет 1:1 ButtonId",
        },
    ),
    (
        "scroll1",
        SlotMapping {
            target: "WheelTilt/Scroll (кандидат)",
            confidence: "inferred",
            reason: "направление зависит от геометрии модели",
        },
    ),
    (
        "scroll2",
        SlotMapping {
            target: "WheelTilt/Scroll (кандидат)",
            confidence: "inferred",
            reason: "направление зависит от геометрии модели",
        },
    ),
];

/// One device from `devices/known.knownList[]` with secrets masked.
pub type DevicePlan = BTreeMap<String, Value>;

/// One assignment of a profile slot.
#[derive(Debug, Clone, Serialize)]
pub struct AssignmentPlan {
    /// G HUB slot id, verbatim.
    #[serde(rename = "slotId")]
    pub slot_id: Option<String>,
    /// G HUB card id (`card_in_db` says whether its definition is in the DB).
    #[serde(rename = "cardId")]
    pub card_id: Option<String>,
    /// The card definition is present in `cards.cards[]`.
    #[serde(rename = "card_in_db")]
    pub card_in_db: bool,
    /// Candidate Gearport control.
    #[serde(rename = "gearport_control")]
    pub gearport_control: String,
    /// Confidence level of the mapping.
    pub confidence: String,
    /// Parsed modifier tokens, when the slot carried any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub modifiers: Option<Vec<String>>,
    /// Reason recorded for unmapped/inferred entries.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// One profile from `profiles.profiles[]`.
#[derive(Debug, Clone, Serialize)]
pub struct ProfilePlan {
    /// Profile uuid.
    pub id: Option<String>,
    /// Display name.
    pub name: Option<String>,
    /// Application the profile is bound to.
    #[serde(rename = "applicationId")]
    pub application_id: Option<String>,
    /// Whether the profile is active for its application.
    #[serde(rename = "activeForApplication")]
    pub active_for_application: Option<bool>,
    /// Slot assignments with the Gearport mapping.
    pub assignments: Vec<AssignmentPlan>,
}

/// Whitelist surface actually consulted, recorded in the plan.
#[derive(Debug, Clone, Serialize)]
pub struct WhitelistInfo {
    /// Tables -> allowed columns.
    pub tables: BTreeMap<String, Vec<String>>,
    /// Allowed top-level blob key prefixes.
    pub blob_keys: Vec<String>,
    /// Slot -> Gearport mapping table.
    pub slot_map: BTreeMap<String, SlotMapping>,
}

/// The read-only G HUB migration plan (Rust twin of `tools/migrate_plan.py`).
#[derive(Debug, Clone, Serialize)]
pub struct MigrationPlan {
    /// Tool discriminator.
    pub tool: &'static str,
    /// Path of the database that was read.
    pub db: String,
    /// Database size in bytes, when the file exists.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub db_size: Option<u64>,
    /// True when the blob parsed and the plan was built.
    pub ok: bool,
    /// Human-readable errors; empty when `ok`.
    pub errors: Vec<String>,
    /// Whitelisted tables present in the database.
    pub tables_used: Vec<String>,
    /// Tables present but outside the whitelist (never read).
    pub tables_not_whitelisted: Vec<String>,
    /// The whitelist surface.
    pub whitelist: WhitelistInfo,
    /// Devices with secrets masked.
    pub devices: Vec<DevicePlan>,
    /// Profiles with mapped assignments.
    pub profiles: Vec<ProfilePlan>,
    /// Slots that could not be mapped.
    pub unmapped_assignments: Vec<String>,
    /// Explanatory notes.
    pub notes: Vec<String>,
}

impl MigrationPlan {
    /// Serialize to pretty JSON.
    pub fn to_json(&self) -> serde_json::Result<String> {
        serde_json::to_string_pretty(self)
    }
}

/// Masked placeholder for a secret value: type + SHA-256 prefix fingerprint.
/// The value itself is never included.
#[must_use]
pub fn mask_value(value: &Value) -> String {
    if value.is_null() {
        return "[СЕКРЕТ - замаскирован]".to_string();
    }
    format!(
        "[СЕКРЕТ - замаскирован, {}, sha256:{}]",
        type_name(value),
        sha256_prefix(value)
    )
}

/// First 12 hex chars of SHA-256: dedup fingerprint only, never the value.
#[must_use]
pub fn sha256_prefix(value: &Value) -> String {
    let bytes: Vec<u8> = match value {
        Value::String(s) => s.as_bytes().to_vec(),
        other => other.to_string().into_bytes(),
    };
    let digest = Sha256::digest(&bytes);
    let mut hex = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(hex, "{byte:02x}");
    }
    hex.truncate(12);
    hex
}

fn type_name(value: &Value) -> &'static str {
    match value {
        Value::Null => "none",
        Value::Bool(_) => "bool",
        Value::Number(n) if n.is_f64() => "float",
        Value::Number(_) => "int",
        Value::String(_) => "str",
        Value::Array(_) => "list",
        Value::Object(_) => "dict",
    }
}

/// Parse a G HUB slot id: `'g502x-lightspeed_g3_m1_shifted'` ->
/// `("g502x-lightspeed", "g3", ["m1", "shifted"])`.
#[must_use]
pub fn parse_slot(slot_id: &str) -> Option<(String, String, Vec<String>)> {
    let (device, rest) = slot_id.split_once('_')?;
    if !is_device_slug(device) || rest.is_empty() {
        return None;
    }
    let mut parts = rest.split('_');
    let control = parts.next()?;
    if control.is_empty()
        || !control
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
    {
        return None;
    }
    let modifiers: Vec<String> = parts
        .filter(|p| !p.is_empty())
        .map(str::to_string)
        .collect();
    // The regex permits only [a-z0-9_] in the modifiers tail.
    if modifiers.iter().any(|m| {
        !m.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
    }) {
        return None;
    }
    Some((device.to_string(), control.to_string(), modifiers))
}

fn is_device_slug(slug: &str) -> bool {
    slug.contains('-')
        && slug
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && slug
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphanumeric())
        && slug
            .chars()
            .last()
            .is_some_and(|c| c.is_ascii_alphanumeric())
}

fn default_plan(db_path: &Path) -> MigrationPlan {
    let tables = TABLE_WHITELIST
        .iter()
        .map(|(t, cols)| {
            (
                (*t).to_string(),
                cols.iter().map(|c| (*c).to_string()).collect::<Vec<_>>(),
            )
        })
        .collect();
    let slot_map = SLOT_BUTTON_MAP
        .iter()
        .map(|(slot, mapping)| ((*slot).to_string(), *mapping))
        .collect();
    MigrationPlan {
        tool: "migrate_plan",
        db: db_path.display().to_string(),
        db_size: None,
        ok: false,
        errors: Vec::new(),
        tables_used: Vec::new(),
        tables_not_whitelisted: Vec::new(),
        whitelist: WhitelistInfo {
            tables,
            blob_keys: BLOB_KEY_WHITELIST
                .iter()
                .map(|s| (*s).to_string())
                .collect(),
            slot_map,
        },
        devices: Vec::new(),
        profiles: Vec::new(),
        unmapped_assignments: Vec::new(),
        notes: vec![
            "read-only: settings.db открывается только на чтение; ничего не пишется".to_string(),
            "значения секретных ключей не раскрываются".to_string(),
            "маппинг на ButtonId: см. gearport-core bindings/button.rs; UNPARSED = слот не распознан"
                .to_string(),
        ],
    }
}

/// Build the migration plan from `db_path` (usually
/// `%LOCALAPPDATA%\LGHUB\settings.db`). Read-only: no file is created or
/// modified; failures are recorded in [`MigrationPlan::errors`] with `ok =
/// false` instead of panicking.
#[must_use]
pub fn plan(db_path: &Path) -> MigrationPlan {
    let mut plan = default_plan(db_path);
    let Ok(meta) = std::fs::metadata(db_path) else {
        plan.errors
            .push(format!("БД не найдена: {}", db_path.display()));
        return plan;
    };
    plan.db_size = Some(meta.len());

    let mut db = match Db::open(db_path) {
        Ok(db) => db,
        Err(e) => {
            plan.errors
                .push(format!("не удалось открыть read-only: {e}"));
            return plan;
        }
    };

    let actual = match db.table_names() {
        Ok(names) => names,
        Err(e) => {
            plan.errors.push(format!("ошибка чтения: {e}"));
            return plan;
        }
    };
    let whitelisted: Vec<&str> = TABLE_WHITELIST.iter().map(|(t, _)| *t).collect();
    let mut used: Vec<String> = actual
        .iter()
        .filter(|t| whitelisted.contains(&t.as_str()))
        .cloned()
        .collect();
    used.sort();
    let mut not_whitelisted: Vec<String> = actual
        .iter()
        .filter(|t| !whitelisted.contains(&t.as_str()))
        .cloned()
        .collect();
    not_whitelisted.sort();
    let has_data = used.iter().any(|t| t == "data");
    plan.tables_used = used;
    plan.tables_not_whitelisted = not_whitelisted;
    if !has_data {
        plan.errors.push("в БД нет таблицы 'data'".to_string());
        return plan;
    }

    let blob = match read_data_file(&mut db) {
        Ok(Some(blob)) => blob,
        Ok(None) => {
            plan.errors.push("data.file пуст или не BLOB".to_string());
            return plan;
        }
        Err(e) => {
            plan.errors.push(format!("ошибка чтения: {e}"));
            return plan;
        }
    };

    let Ok(doc) = serde_json::from_slice::<Value>(&blob) else {
        plan.errors
            .push("data.file не JSON, план не строится".to_string());
        return plan;
    };

    // devices/known -> device plans, secrets masked (never copied verbatim).
    plan.devices = device_plans(&doc);

    // profiles -> profile plans + assignment mapping.
    let cards_index: Vec<String> = doc
        .get("cards")
        .and_then(|v| v.get("cards"))
        .and_then(Value::as_array)
        .map_or_default(|cards| {
            cards
                .iter()
                .filter_map(|c| c.get("id").and_then(Value::as_str).map(str::to_string))
                .collect()
        });
    let (profiles, unmapped) = profile_plans(&doc, &cards_index);
    plan.profiles = profiles;
    plan.unmapped_assignments = unmapped;

    plan.ok = true;
    plan
}

/// `devices/known.knownList` entries -> [`DevicePlan`]s with secrets masked
/// (never copied verbatim).
fn device_plans(doc: &Value) -> Vec<DevicePlan> {
    let mut devices = Vec::new();
    let Some(known) = doc
        .get("devices/known")
        .and_then(|v| v.get("knownList"))
        .and_then(Value::as_array)
    else {
        return devices;
    };
    for entry in known {
        let Some(obj) = entry.as_object() else {
            continue;
        };
        let mut dev = DevicePlan::new();
        for field in DEVICE_FIELD_WHITELIST {
            let Some(value) = obj.get(field) else {
                continue;
            };
            if name_is_secret(field) {
                dev.insert(field.to_string(), Value::String(mask_value(value)));
            } else {
                dev.insert(field.to_string(), value.clone());
            }
        }
        let kind = obj.get("type").and_then(Value::as_str).unwrap_or("");
        dev.insert(
            "plan_type".to_string(),
            Value::String(if kind == "MOUSE" {
                "MOUSE (lightspeed)".to_string()
            } else if kind.is_empty() {
                "unknown".to_string()
            } else {
                // Прочие классы (KEYBOARD, ...) не теряются: класс
                // разъезжается дословно, иначе клавиатура приедет
                // как "unknown" и потеряет узнаваемость (WP7
                // roundtrip, G710).
                kind.to_string()
            }),
        );
        dev.insert(
            "gearport_device_hint".to_string(),
            obj.get("modelId").cloned().unwrap_or(Value::Null),
        );
        devices.push(dev);
    }
    devices
}

/// `profiles.profiles` entries -> [`ProfilePlan`]s plus the slot ids that
/// could not be mapped onto Gearport controls.
fn profile_plans(doc: &Value, cards_index: &[String]) -> (Vec<ProfilePlan>, Vec<String>) {
    let mut profiles = Vec::new();
    let mut unmapped = Vec::new();
    let Some(profile_list) = doc
        .get("profiles")
        .and_then(|v| v.get("profiles"))
        .and_then(Value::as_array)
    else {
        return (profiles, unmapped);
    };
    for p in profile_list {
        let mut entry = ProfilePlan {
            id: p.get("id").and_then(Value::as_str).map(str::to_string),
            name: p.get("name").and_then(Value::as_str).map(str::to_string),
            application_id: p
                .get("applicationId")
                .and_then(Value::as_str)
                .map(str::to_string),
            active_for_application: p.get("activeForApplication").and_then(Value::as_bool),
            assignments: Vec::new(),
        };
        if let Some(assignments) = p.get("assignments").and_then(Value::as_array) {
            for a in assignments {
                let slot = a.get("slotId").and_then(Value::as_str).map(str::to_string);
                let card_id = a.get("cardId").and_then(Value::as_str).map(str::to_string);
                let card_in_db = card_id.as_ref().is_some_and(|id| cards_index.contains(id));
                let parsed = slot.as_deref().and_then(parse_slot);
                let mut item = AssignmentPlan {
                    slot_id: slot.clone(),
                    card_id,
                    card_in_db,
                    gearport_control: String::new(),
                    confidence: String::new(),
                    modifiers: None,
                    reason: None,
                };
                if let Some((_device, control, mods)) = parsed {
                    if !mods.is_empty() {
                        item.modifiers = Some(mods.clone());
                    }
                    if let Some((_, mapping)) = SLOT_BUTTON_MAP.iter().find(|(k, _)| *k == control)
                    {
                        item.gearport_control = mapping.target.to_string();
                        item.confidence = mapping.confidence.to_string();
                        if !mapping.reason.is_empty() {
                            item.reason = Some(mapping.reason.to_string());
                        }
                    } else if control == "mouse" && mods == ["settings"] {
                        item.gearport_control = "NOT-A-BINDING (настройка устройства)".to_string();
                        item.confidence = "settings".to_string();
                    } else {
                        item.gearport_control = "UNPARSED".to_string();
                        item.confidence = "unparsed".to_string();
                        if let Some(slot) = &slot {
                            unmapped.push(slot.clone());
                        }
                    }
                } else {
                    item.gearport_control = "UNPARSED".to_string();
                    item.confidence = "unparsed".to_string();
                    if let Some(slot) = &slot {
                        unmapped.push(slot.clone());
                    }
                }
                entry.assignments.push(item);
            }
        }
        profiles.push(entry);
    }
    (profiles, unmapped)
}

/// Decode `SELECT file FROM data ORDER BY _id LIMIT 1` through the read-only
/// b-tree reader (whitelisted table `data`: `_id`, `_date_created`, `file`).
fn read_data_file(db: &mut Db) -> Result<Option<Vec<u8>>, crate::sqlite_ro::DbError> {
    let Some(root) = db.table_root("data")? else {
        return Ok(None);
    };
    let rows = db.read_table(root)?;
    // Rowids are ascending in table b-tree order, so the first row with a
    // BLOB in the `file` column is `ORDER BY _id LIMIT 1`. (`_id INTEGER
    // PRIMARY KEY` is an alias for the rowid, so SQLite stores NULL in the
    // record column itself and the value lives in the cell header.)
    for row in rows {
        if let Some(SqliteValue::Blob(blob)) = row.get(2) {
            return Ok(Some(blob.clone()));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use serde_json::Value;

    use super::{MigrationPlan, parse_slot, plan};
    use crate::sqlite_ro::test_db;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "gearport-migrate-plan-{name}-{}",
            std::process::id()
        ));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn sample_blob() -> Vec<u8> {
        br#"{
          "devices/known": {
            "knownList": [
              {
                "modelId": "g502x_lightspeed",
                "baseModelId": "g502x",
                "type": "MOUSE",
                "signature": "SIG-SECRET-VALUE",
                "serialNumber": "SN-SECRET-VALUE",
                "reportedToAnalytics": true
              }
            ]
          },
          "profiles": {
            "profiles": [
              {
                "id": "11111111-1111-1111-1111-111111111111",
                "name": "PROFILE_NAME_DEFAULT",
                "applicationId": "420fd454-0000-0000-0000-146823b16147",
                "activeForApplication": true,
                "assignments": [
                  {"cardId": "card-1", "slotId": "g502x-lightspeed_g6_m1"},
                  {"cardId": "card-2", "slotId": "g502x-lightspeed_g1"},
                  {"cardId": "card-3", "slotId": "g502x-lightspeed_scroll1"},
                  {"cardId": "card-4", "slotId": "g502x-lightspeed_mouse_settings"},
                  {"cardId": "not-in-db", "slotId": "weird slot"}
                ]
              }
            ]
          },
          "cards": {
            "cards": [
              {"id": "card-1", "name": "G6"},
              {"id": "card-2", "name": "G1"},
              {"id": "card-3", "name": "Scroll"},
              {"id": "card-4", "name": "Settings"}
            ]
          }
        }"#
        .to_vec()
    }

    fn write_db(dir: &Path, blob: &[u8]) -> PathBuf {
        let path = dir.join("settings.db");
        let db = test_db::build_db(512, blob);
        std::fs::write(&path, db).expect("write db");
        path
    }

    #[test]
    fn missing_db_reports_error() {
        let dir = temp_dir("missing");
        let plan = plan(&dir.join("nope.db"));
        assert!(!plan.ok);
        assert!(!plan.errors.is_empty());
        assert!(plan.devices.is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn builds_devices_profiles_and_mapping() {
        let dir = temp_dir("sample");
        let path = write_db(&dir, &sample_blob());
        let plan = plan(&path);
        assert!(plan.ok, "errors: {:?}", plan.errors);
        assert_eq!(plan.tables_used, vec!["data".to_string()]);
        assert!(plan.tables_not_whitelisted.is_empty());

        assert_eq!(plan.devices.len(), 1);
        let dev = &plan.devices[0];
        assert_eq!(dev["modelId"], "g502x_lightspeed");
        assert_eq!(dev["baseModelId"], "g502x");
        assert_eq!(dev["type"], "MOUSE");
        assert_eq!(dev["plan_type"], "MOUSE (lightspeed)");
        assert_eq!(dev["gearport_device_hint"], "g502x_lightspeed");
        // signature is secret-named: masked with a fingerprint, never verbatim.
        let sig = dev["signature"].as_str().expect("signature string");
        assert!(
            sig.starts_with("[СЕКРЕТ - замаскирован, str, sha256:"),
            "{sig}"
        );
        assert!(!sig.contains("SIG-SECRET-VALUE"));
        // serialNumber is not whitelisted and not even read.
        assert!(!dev.contains_key("serialNumber"));
        assert!(!dev.contains_key("reportedToAnalytics"));

        assert_eq!(plan.profiles.len(), 1);
        let p = &plan.profiles[0];
        assert_eq!(p.name.as_deref(), Some("PROFILE_NAME_DEFAULT"));
        assert_eq!(p.active_for_application, Some(true));
        assert_eq!(p.assignments.len(), 5);

        let a0 = &p.assignments[0];
        assert_eq!(a0.gearport_control, "ButtonId::G6");
        assert_eq!(a0.confidence, "verified");
        assert_eq!(a0.modifiers.as_deref(), Some(&["m1".to_string()][..]));
        assert!(a0.card_in_db);

        let a1 = &p.assignments[1];
        assert_eq!(a1.gearport_control, "UNMAPPED");
        assert_eq!(a1.confidence, "unmapped");
        assert!(a1.reason.is_some());

        let a2 = &p.assignments[2];
        assert_eq!(a2.gearport_control, "WheelTilt/Scroll (кандидат)");
        assert_eq!(a2.confidence, "inferred");

        let a3 = &p.assignments[3];
        assert_eq!(a3.gearport_control, "NOT-A-BINDING (настройка устройства)");
        assert_eq!(a3.confidence, "settings");
        assert_eq!(a3.modifiers.as_deref(), Some(&["settings".to_string()][..]));

        let a4 = &p.assignments[4];
        assert_eq!(a4.gearport_control, "UNPARSED");
        assert_eq!(a4.confidence, "unparsed");
        assert!(!a4.card_in_db);
        assert_eq!(plan.unmapped_assignments, vec!["weird slot".to_string()]);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn plan_json_never_leaks_secret_values() {
        let dir = temp_dir("leak");
        let path = write_db(&dir, &sample_blob());
        let plan = plan(&path);
        let json = plan.to_json().expect("serialize");
        for secret in ["SN-SECRET-VALUE", "SIG-SECRET-VALUE"] {
            assert!(!json.contains(secret), "plan leaked {secret}");
        }
        let parsed: Value = serde_json::from_str(&json).expect("valid JSON");
        assert_eq!(parsed["ok"], true);
        assert_eq!(parsed["tool"], "migrate_plan");
        assert_eq!(parsed["whitelist"]["blob_keys"][0], "devices/known");
        // slot map carries the mapping table.
        assert_eq!(
            parsed["whitelist"]["slot_map"]["g6"]["target"],
            "ButtonId::G6"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn large_blob_over_overflow_pages_parses() {
        let dir = temp_dir("overflow");
        // > 512-byte pages: forces the b-tree record onto overflow pages.
        let mut entries = Vec::new();
        for i in 0..120 {
            entries.push(format!(
                r#"{{"modelId":"model-{i}","type":"MOUSE","signature":"sig-{i}"}}"#
            ));
        }
        let blob = format!(
            r#"{{"devices/known":{{"knownList":[{}]}}}}"#,
            entries.join(",")
        )
        .into_bytes();
        assert!(blob.len() > 6000);
        let path = write_db(&dir, &blob);
        let plan = plan(&path);
        assert!(plan.ok, "errors: {:?}", plan.errors);
        assert_eq!(plan.devices.len(), 120);
        assert_eq!(plan.devices[119]["modelId"], "model-119");
        let json = plan.to_json().expect("serialize");
        assert!(!json.contains("sig-119"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn non_json_blob_reports_error() {
        let dir = temp_dir("notjson");
        let path = write_db(&dir, b"definitely not json");
        let plan = plan(&path);
        assert!(!plan.ok);
        assert!(plan.errors.iter().any(|e| e.contains("JSON")));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn wal_committed_page_overrides_main_file() {
        let dir = temp_dir("wal");
        let old = br#"{"profiles":{"profiles":[{"id":"old","name":"OLD"}]}}"#;
        let db_bytes = test_db::build_db(512, old);
        let path = dir.join("settings.db");
        std::fs::write(&path, &db_bytes).expect("write db");

        // Build a page-2 image with a NEW blob and put it in a committed WAL.
        let new = br#"{"profiles":{"profiles":[{"id":"new","name":"NEW"}]}}"#;
        let new_db = test_db::build_db(512, new);
        let page2 = &new_db[512..1024];
        let wal = crate::wal::test_wal(&[(2, 2, page2)], 512, 0x377f_0682);
        std::fs::write(dir.join("settings.db-wal"), wal).expect("write wal");

        let plan = plan(&path);
        assert!(plan.ok, "errors: {:?}", plan.errors);
        assert_eq!(plan.profiles.len(), 1);
        assert_eq!(plan.profiles[0].name.as_deref(), Some("NEW"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn slot_parser_matches_reference_shapes() {
        assert_eq!(
            parse_slot("g502x-lightspeed_g3_m1_shifted"),
            Some((
                "g502x-lightspeed".to_string(),
                "g3".to_string(),
                vec!["m1".to_string(), "shifted".to_string()]
            ))
        );
        assert_eq!(
            parse_slot("g502x-lightspeed_mouse_settings"),
            Some((
                "g502x-lightspeed".to_string(),
                "mouse".to_string(),
                vec!["settings".to_string()]
            ))
        );
        assert_eq!(
            parse_slot("g502x-lightspeed_scroll1"),
            Some((
                "g502x-lightspeed".to_string(),
                "scroll1".to_string(),
                Vec::new()
            ))
        );
        assert_eq!(parse_slot("weird slot"), None);
        assert_eq!(parse_slot("nodash_g6"), None);
        assert_eq!(parse_slot(""), None);
    }

    #[test]
    fn plan_defaults_are_serializable() {
        let plan = MigrationPlan {
            ..super::default_plan(std::path::Path::new("x"))
        };
        let json = plan.to_json().expect("serialize");
        assert!(json.contains("\"tool\": \"migrate_plan\""));
    }
}
