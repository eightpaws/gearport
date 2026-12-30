//! WP7: `convert` — [`MigrationPlan`] -> Gearport config (TOML).
//!
//! Формат выбран по существующему конфигу `openlogi-core`
//! (`crates/openlogi-core/src/config.rs`): тот персистится как TOML
//! (`schema_version` + `devices` + `bindings`), поэтому `convert`
//! выдаёт TOML-документ — без JSON и без sippy, на `toml` 0.8 из
//! workspace-зависимостей.
//!
//! Правила переноса (контракт `docs/specs/migrate-contract.md` §4):
//! - в конфиг попадают только **verified**-назначения (1:1 `ButtonId::`);
//!   `inferred`/`unparsed`/`settings` привязкой не становятся и
//!   фиксируются в `unmapped_assignments`/`notes`;
//! - секреты не переносятся: [`MigrationPlan`] маскирует секретные
//!   значения уже на стадии плана, а `convert` читает только
//!   `modelId`/`type`/`plan_type` и `slotId`/`cardId` — значения под
//!   `secrets::name_is_secret` никогда не досюда доходят.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::lgs_plan;
use crate::plan::{MigrationPlan, parse_slot};

/// Схема версия, которую объявляет сконвертированный конфиг.
///
/// Зеркало `openlogi_core::config::SCHEMA_VERSION` (значение 11):
/// владелец формата — `openlogi-core`, и объявлять более старую версию
/// значит заставить загрузчик миграций или отказ. Держать в синхроне —
/// ответственность вызывающей стороны.
pub const CONVERT_SCHEMA_VERSION: u32 = 11;

/// Причина, по которой [`convert`] отказал.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ConvertError {
    /// [`MigrationPlan`] не построен (`ok = false`); ошибки плана
    /// перечислены.
    #[error("план не построен: {}", .0.join("; "))]
    PlanNotBuilt(Vec<String>),
}

/// One migrated Gearport button binding: a single verified G HUB slot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MigratedBinding {
    /// G HUB-слот-источник, дословно (`g502x-lightspeed_g6_m1`).
    pub slot: String,
    /// Card-идентификатор из G HUB, когда он есть.
    pub card: Option<String>,
}

/// One migrated device entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MigratedDevice {
    /// `modelId` из плана, как есть.
    pub model_id: String,
    /// Класс устройства из плана (`plan_type`), по умолчанию `unknown`.
    pub kind: String,
    /// Verified-привязки: `ButtonId`-имя (`G6`..`G9`) -> источник.
    pub bindings: BTreeMap<String, MigratedBinding>,
}

/// The converted Gearport config document (TOML).
///
/// Порядок полей важен для TOML: скаляры и массивы объявлены до
/// `devices`, потому что TOML-таблицы обязаны идти после всех пар
/// ключ-значение этого уровня.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConvertedConfig {
    /// Declared schema version; mirrors `openlogi_core::config::SCHEMA_VERSION`.
    pub schema_version: u32,
    /// Slots, перечисленные планом как `unmapped`; не становятся
    /// привязками, а остаются в отчёте.
    pub unmapped_assignments: Vec<String>,
    /// Explanatory notes: что не переносилось и почему.
    pub notes: Vec<String>,
    /// Devices, keyed by a normalized slug of the G HUB `modelId`.
    pub devices: BTreeMap<String, MigratedDevice>,
}

impl ConvertedConfig {
    /// Serialize to TOML.
    pub fn to_toml(&self) -> Result<String, toml::ser::Error> {
        toml::to_string(self)
    }

    /// Parse a TOML document back (round-trip check).
    pub fn from_toml(source: &str) -> Result<Self, toml::de::Error> {
        toml::from_str(source)
    }
}

/// Convert a [`MigrationPlan`] into a Gearport config draft.
///
/// Отказ ([`ConvertError::PlanNotBuilt`]) — когда план не построен.
/// Иначе: устройства из плана (ключ = нормализованный `modelId`),
/// привязки только из `verified`-назначений с `ButtonId::`-целью,
/// остальное — в `unmapped_assignments` и `notes`. Ничего не пишет.
#[must_use = "результат нужно проверить или использовать"]
pub fn convert(plan: &MigrationPlan) -> Result<ConvertedConfig, ConvertError> {
    if !plan.ok {
        return Err(ConvertError::PlanNotBuilt(plan.errors.clone()));
    }

    let mut devices: BTreeMap<String, MigratedDevice> = BTreeMap::new();
    // Конфликты (одна и та же ButtonId в двух профилях с разными
    // картами) не молча перезаписываются: первое значение остаётся
    // в привязке, а о съёмленном фиксируется заметка.
    let mut conflicts: Vec<String> = Vec::new();
    for dev in &plan.devices {
        let hint = dev
            .get("gearport_device_hint")
            .and_then(Value::as_str)
            .or_else(|| dev.get("modelId").and_then(Value::as_str));
        let Some(model_id) = hint else { continue };
        let key = device_slug(model_id);
        if key.is_empty() {
            continue;
        }
        devices.entry(key).or_insert_with(|| MigratedDevice {
            model_id: model_id.to_string(),
            kind: dev
                .get("plan_type")
                .and_then(Value::as_str)
                .unwrap_or("unknown")
                .to_string(),
            bindings: BTreeMap::new(),
        });
    }

    for profile in &plan.profiles {
        for assignment in &profile.assignments {
            if assignment.confidence != "verified" {
                continue;
            }
            let Some(button) = assignment.gearport_control.strip_prefix("ButtonId::") else {
                continue;
            };
            if button.is_empty() {
                continue;
            }
            let Some((slot_device, _control, _modifiers)) =
                assignment.slot_id.as_deref().and_then(parse_slot)
            else {
                continue;
            };
            let key = device_slug(&slot_device);
            if key.is_empty() {
                continue;
            }
            let entry = devices.entry(key).or_insert_with(|| MigratedDevice {
                model_id: slot_device.clone(),
                kind: "unknown".to_string(),
                bindings: BTreeMap::new(),
            });
            match entry.bindings.get(button) {
                // Первое значение побеждает; съёмемое фиксируется заметкой.
                Some(existing) if existing.card != assignment.card_id => {
                    conflicts.push(format!(
                        "конфликт {button} на {slot_device}: сохранено {} (карты {} и {})",
                        existing.card.as_deref().unwrap_or("без карты"),
                        existing.card.as_deref().unwrap_or("нет"),
                        assignment.card_id.as_deref().unwrap_or("нет"),
                    ));
                }
                _ => {
                    entry.bindings.insert(
                        button.to_string(),
                        MigratedBinding {
                            slot: assignment.slot_id.clone().unwrap_or_default(),
                            card: assignment.card_id.clone(),
                        },
                    );
                }
            }
        }
    }

    let mut notes: Vec<String> = vec![
        "принесены только verified-привязки ButtonId (G6..G9)".to_string(),
        "секреты не переносились: значения маскируются на стадии плана".to_string(),
    ];
    if !plan.unmapped_assignments.is_empty() {
        notes.push(format!(
            "unmapped-слотов: {} (см. unmapped_assignments)",
            plan.unmapped_assignments.len()
        ));
    }
    notes.extend(conflicts);

    Ok(ConvertedConfig {
        schema_version: CONVERT_SCHEMA_VERSION,
        unmapped_assignments: plan.unmapped_assignments.clone(),
        notes,
        devices,
    })
}

/// LGS-версия [`convert`]: план LGS (`lgs_plan::Plan`) - в черновик
/// конфига.
///
/// Правила те же, что и у G HUB-пути, но без карточек: у LGS нет
/// `CardId`, а привязки помечены `contextid` (`G1`…`Button9`), а не
/// `ButtonId::`. Поэтому:
/// - ключом устройства служит файл профиля-источника (`{GUID}.xml`),
///   нормализованный так же, как `modelId` в G HUB-пути;
/// - ключом привязки - `contextid` из `target.path` (`bindings/g6`);
/// - `card` всегда `None`;
/// - макросы, DPI, подсветка, автозапуск и настройки не становятся
///   привязками (в черновике конфига для них нет полей) и учитываются
///   в `notes` счётчиками.
///
/// Пустой план (каталог LGS не найден, профилей нет) - ошибка
/// [`ConvertError::PlanNotBuilt`]. Ничего не пишет.
#[must_use = "результат нужно проверить или использовать"]
pub fn convert_lgs(lgs: &lgs_plan::LgsPlan) -> Result<ConvertedConfig, ConvertError> {
    if lgs.items.is_empty() {
        return Err(ConvertError::PlanNotBuilt(vec![
            "LGS-план пуст: каталог LGS не найден или не содержит профилей".to_string(),
        ]));
    }

    let mut devices: BTreeMap<String, MigratedDevice> = BTreeMap::new();
    let mut conflicts: Vec<String> = Vec::new();
    // Сколько элементов каждого целевого вида не стало привязками.
    let mut counts: BTreeMap<&'static str, usize> = BTreeMap::new();

    for item in &lgs.items {
        *counts.entry(item.target.kind).or_insert(0) += 1;
        if item.target.kind != "gearport-binding" {
            continue;
        }
        // `./{GUID}.xml:assignments/...` -> файл профиля.
        let Some((artifact, _)) = item.source_ref.path.split_once(':') else {
            continue;
        };
        let stem = std::path::Path::new(artifact)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(artifact);
        let key = device_slug(stem);
        if key.is_empty() {
            continue;
        }
        // `bindings/g6` -> ключ привязки.
        let Some(binding) = item.target.path.strip_prefix("bindings/") else {
            continue;
        };
        if binding.is_empty() {
            continue;
        }
        let entry = devices.entry(key).or_insert_with(|| MigratedDevice {
            model_id: artifact.to_string(),
            kind: "unknown".to_string(),
            bindings: BTreeMap::new(),
        });
        match entry.bindings.get(binding) {
            // Один и тот же контекст из разных артефактов не молча
            // затирается: первое значение остаётся, фиксация - в notes.
            Some(existing) if existing.slot != item.source_ref.path => {
                conflicts.push(format!(
                    "конфликт {binding}: сохранено {} (источники {} и {})",
                    existing.slot, existing.slot, item.source_ref.path
                ));
            }
            _ => {
                entry.bindings.insert(
                    binding.to_string(),
                    MigratedBinding {
                        slot: item.source_ref.path.clone(),
                        card: None,
                    },
                );
            }
        }
    }

    let mut notes = vec![
        "принесены только LGS-привязки кнопок (target = gearport-binding)".to_string(),
        "у LGS нет карточек: card у каждой привязки - None".to_string(),
    ];
    for (kind, n) in counts {
        if kind != "gearport-binding" && n > 0 {
            notes.push(format!("{kind}: {n} шт. не перенесены в привязки (см. план)"));
        }
    }
    notes.extend(conflicts);

    Ok(ConvertedConfig {
        schema_version: CONVERT_SCHEMA_VERSION,
        unmapped_assignments: Vec::new(),
        notes,
        devices,
    })
}

/// Normalize a device/model identifier into a stable TOML table key:
/// lowercase, `_`/` ` -> `-`, only `[a-z0-9-]` remain. This keeps the
/// G HUB slot-id device (`g502x-lightspeed`) joined with the model id
/// (`g502x_lightspeed`) in one entry.
fn device_slug(model_id: &str) -> String {
    model_id
        .chars()
        .filter(|c| {
            c.is_ascii_lowercase()
                || c.is_ascii_digit()
                || *c == '-'
                || c.is_ascii_uppercase()
                || *c == '_'
                || *c == ' '
        })
        .map(|c| match c {
            '_' | ' ' => '-',
            _ => c.to_ascii_lowercase(),
        })
        .collect()
}

#[cfg(test)]
mod slug_tests {
    use super::device_slug;

    #[test]
    fn model_id_and_slot_device_normalize_alike() {
        assert_eq!(
            device_slug("g502x_lightspeed"),
            device_slug("g502x-lightspeed")
        );
    }

    #[test]
    fn separators_become_dashes_and_other_chars_are_dropped() {
        assert_eq!(device_slug("Model ID!"), "model-id");
        assert_eq!(device_slug("MX Master 3S"), "mx-master-3s");
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{CONVERT_SCHEMA_VERSION, ConvertError, ConvertedConfig, convert, convert_lgs};
    use crate::lgs_plan;
    use crate::plan::{self, MigrationPlan};
    use crate::sqlite_ro::test_db;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "gearport-migrate-convert-{name}-{}",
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
                "serialNumber": "SN-SECRET-VALUE"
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
                  {"cardId": "card-2", "slotId": "g502x-lightspeed_g7"},
                  {"cardId": "card-3", "slotId": "g502x-lightspeed_g1"},
                  {"cardId": "card-4", "slotId": "g502x-lightspeed_scroll1"},
                  {"cardId": "not-in-db", "slotId": "weird slot"}
                ]
              }
            ]
          }
        }"#
        .to_vec()
    }

    fn sample_plan(tag: &str) -> MigrationPlan {
        let dir = temp_dir(tag);
        let path = dir.join("settings.db");
        std::fs::write(&path, test_db::build_db(512, &sample_blob())).expect("write db");
        let plan = plan::plan(&path);
        std::fs::remove_dir_all(&dir).ok();
        assert!(plan.ok, "errors: {:?}", plan.errors);
        plan
    }

    #[test]
    fn converts_verified_bindings_only() {
        let plan = sample_plan("verified");
        let converted = convert(&plan).expect("convert");
        assert_eq!(converted.schema_version, CONVERT_SCHEMA_VERSION);
        assert_eq!(converted.devices.len(), 1);
        let device = &converted.devices["g502x-lightspeed"];
        assert_eq!(device.model_id, "g502x_lightspeed");
        assert_eq!(device.kind, "MOUSE (lightspeed)");
        assert_eq!(device.bindings.len(), 2, "только G6 и G7 (verified)");
        assert!(device.bindings.contains_key("G6"));
        assert!(device.bindings.contains_key("G7"));
        assert_eq!(
            device.bindings["G6"].slot, "g502x-lightspeed_g6_m1",
            "модификатор не мешает переносу"
        );
        assert_eq!(device.bindings["G6"].card.as_deref(), Some("card-1"));
    }

    #[test]
    fn inferred_and_unparsed_do_not_become_bindings() {
        let plan = sample_plan("inferred");
        let converted = convert(&plan).expect("convert");
        let device = &converted.devices["g502x-lightspeed"];
        assert!(
            device.bindings.len() == 2,
            "scroll1 (inferred) и g1 (unmapped) не становятся привязками"
        );
        assert!(
            converted
                .unmapped_assignments
                .contains(&"weird slot".to_string())
        );
        assert!(
            converted
                .notes
                .iter()
                .any(|n| n.contains("unmapped-слотов: 1")),
            "notes фиксируют расстройство: {}",
            converted.notes.join(" | ")
        );
    }

    #[test]
    fn toml_round_trip() {
        let plan = sample_plan("roundtrip");
        let converted = convert(&plan).expect("convert");
        let toml = converted.to_toml().expect("to_toml");
        let parsed = ConvertedConfig::from_toml(&toml).expect("from_toml");
        assert_eq!(parsed, converted);
        assert!(toml.contains("schema_version = 11"));
        assert!(toml.contains("[devices.g502x-lightspeed.bindings.G6]"));
    }

    #[test]
    fn output_never_leaks_secret_values() {
        let plan = sample_plan("leak");
        let toml = convert(&plan).expect("convert").to_toml().expect("to_toml");
        for secret in ["SN-SECRET-VALUE", "SIG-SECRET-VALUE", "СЕКРЕТ"] {
            assert!(!toml.contains(secret), "convert leaked {secret}");
        }
    }

    #[test]
    fn fails_on_unbuilt_plan() {
        let mut plan = sample_plan("unbuilt");
        plan.ok = false;
        plan.errors.push("намеренная ошибка".to_string());
        assert_eq!(
            convert(&plan),
            Err(ConvertError::PlanNotBuilt(vec![
                "намеренная ошибка".to_string()
            ]))
        );
    }

    /// Двух-устройствоальная БД: G502 X (мышь) + G710 (клавиатура),
    /// два профиля с пересечением G6 и один verified-слот без карточки.
    fn dual_device_blob() -> Vec<u8> {
        br#"{
          "devices/known": {
            "knownList": [
              {
                "modelId": "g502x_lightspeed",
                "baseModelId": "g502x",
                "type": "MOUSE",
                "signature": "SIG-A"
              },
              {
                "modelId": "g710_keyboard",
                "baseModelId": "g710",
                "type": "KEYBOARD",
                "signature": "SIG-B"
              }
            ]
          },
          "profiles": {
            "profiles": [
              {
                "id": "p-1",
                "name": "Default",
                "activeForApplication": true,
                "assignments": [
                  {"cardId": "card-m-g6", "slotId": "g502x-lightspeed_g6_m1"},
                  {"cardId": "card-m-g7", "slotId": "g502x-lightspeed_g7"},
                  {"cardId": "card-m-scroll2", "slotId": "g502x-lightspeed_scroll2"},
                  {"cardId": "card-m-g1", "slotId": "g502x-lightspeed_g1"},
                  {"slotId": "g502x-lightspeed_g8"},
                  {"cardId": "card-kb-g6", "slotId": "g710-keyboard_g6"},
                  {"cardId": "card-kb-g9", "slotId": "g710-keyboard_g9"}
                ]
              },
              {
                "id": "p-2",
                "name": "Game",
                "activeForApplication": false,
                "assignments": [
                  {"cardId": "card-m-g6-second-profile", "slotId": "g502x-lightspeed_g6_m1"},
                  {"slotId": "g710-keyboard_g1"},
                  {"cardId": "card-bad", "slotId": "weird slot"}
                ]
              }
            ]
          }
        }"#
        .to_vec()
    }

    fn dual_device_plan(dir: &std::path::Path) -> MigrationPlan {
        let path = dir.join("settings.db");
        std::fs::write(&path, test_db::build_db(512, &dual_device_blob())).expect("write db");
        let plan = plan::plan(&path);
        assert!(plan.ok, "errors: {:?}", plan.errors);
        plan
    }

    #[test]
    fn dual_device_roundtrip_keeps_every_field() {
        let dir = temp_dir("dual-roundtrip");
        let plan = dual_device_plan(&dir);
        std::fs::remove_dir_all(&dir).ok();

        let converted = convert(&plan).expect("convert");
        let toml = converted.to_toml().expect("to_toml");
        let parsed = ConvertedConfig::from_toml(&toml).expect("from_toml");
        assert_eq!(parsed, converted, "поля потеряны при парсинге");

        // G502 X: класс и verified-привязки доживают до разбора.
        let mouse = &parsed.devices["g502x-lightspeed"];
        assert_eq!(mouse.model_id, "g502x_lightspeed");
        assert_eq!(mouse.kind, "MOUSE (lightspeed)");
        for key in ["G6", "G7", "G8"] {
            assert!(
                mouse.bindings.contains_key(key),
                "потеряна привязка {key} у G502 X"
            );
        }
        // Слот без карточки: None сохраняется, ключ не выдумывается.
        assert_eq!(mouse.bindings["G8"].card, None);
        assert_eq!(mouse.bindings["G6"].card.as_deref(), Some("card-m-g6"));

        // G710: клавиатурный класс доживает (не "unknown").
        let keyboard = &parsed.devices["g710-keyboard"];
        assert_eq!(keyboard.model_id, "g710_keyboard");
        assert_eq!(keyboard.kind, "KEYBOARD");
        assert!(keyboard.bindings.contains_key("G6"));
        assert!(keyboard.bindings.contains_key("G9"));

        // Неперенесённое видно в отчёте: unmapped и заметки.
        assert!(parsed.notes.iter().any(|n| n.contains("unmapped")));
        assert_eq!(
            parsed.unmapped_assignments, converted.unmapped_assignments,
            "unmapped-список потерялся"
        );
    }

    #[test]
    fn verified_binding_conflict_is_reported_not_dropped() {
        let dir = temp_dir("dual-conflict");
        let plan = dual_device_plan(&dir);
        std::fs::remove_dir_all(&dir).ok();

        // p-1 и p-2 оба биндят G6 на G502 X, но разными картами:
        // карта второй не может исчезнуть без следа.
        let converted = convert(&plan).expect("convert");
        assert_eq!(
            converted.devices["g502x-lightspeed"].bindings["G6"]
                .card
                .as_deref(),
            Some("card-m-g6"),
            "первая карта остаётся значением"
        );
        assert!(
            converted
                .notes
                .iter()
                .any(|n| n.contains("card-m-g6-second-profile")),
            "конфликт молча съеден; notes: {}",
            converted.notes.join(" | ")
        );
    }
    fn lgs_plan_with(items: Vec<lgs_plan::PlanItem>) -> lgs_plan::LgsPlan {
        lgs_plan::LgsPlan {
            schema_version: 1,
            kind: "gearport-migration-plan",
            built_at: "2026-12-30T00:00:00Z".to_string(),
            source: lgs_plan::LgsPlanSource { id: "lgs", version: None },
            items,
            backup: Vec::new(),
            crosschecks: Vec::new(),
        }
    }

    fn lgs_binding_item(id: &str, artifact: &str, binding: &str) -> lgs_plan::PlanItem {
        lgs_plan::PlanItem {
            id: id.to_string(),
            source_ref: lgs_plan::SourceRef {
                kind: "lgs-xml-path",
                path: format!("{artifact}:assignments/{binding}"),
            },
            target: lgs_plan::TargetRef {
                kind: "gearport-binding",
                path: format!("bindings/{binding}"),
            },
            shift_states: None,
            sha256: "0".repeat(64),
        }
    }

    #[test]
    fn convert_lgs_empty_plan_is_an_error() {
        let plan = lgs_plan_with(Vec::new());
        assert!(matches!(convert_lgs(&plan), Err(ConvertError::PlanNotBuilt(_))));
    }

    #[test]
    fn convert_lgs_maps_bindings_and_reports_conflicts() {
        let plan = lgs_plan_with(vec![
            lgs_binding_item("i-1", "./mouse.xml", "G6"),
            lgs_binding_item("i-2", "./other/mouse.xml", "G6"),
        ]);
        let converted = convert_lgs(&plan).expect("convert_lgs");
        assert_eq!(converted.devices.len(), 1);
        assert_eq!(converted.devices["mouse"].bindings["G6"].card, None);
        assert!(converted.notes.iter().any(|n| n.contains("конфликт G6")));
    }
}
