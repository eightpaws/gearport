//! LGS 9.04 -> MigrationPlan (WP7, contract `docs/specs/migrate-contract.md`
//! §3): read-only Rust twin of `tools/migrate_plan.py::lgs_plan`.
//!
//! Sources (never written):
//! - `settings.json` in the LGS data directory — only the whitelisted keys
//!   `current_profile_id`, `profiler.defaultProfile`, `profiler.lastProfile`,
//!   `mainapp.autostart`, `mainwindow.lastUsedDevice`, and
//!   `gameApplets[*].launch.type` (contract §4.2);
//! - `profiles\*.xml` — macros, assignments (grouped by `contextid`),
//!   pointers (reportrate, dpitable, movement), backlight, script (length as
//!   data, never executed);
//! - `HKCU` / `HKLM` — only via [`crate::lgs::detect`]: the version marker is
//!   copied into the plan source; secret-named and `Log\*` values are never
//!   read or echoed (the `lgs` probe already classifies them).
//!
//! Diagnostics (errors, notes) are kept OUTSIDE the plan object: contract §3
//! has `additionalProperties: false`, so the plan JSON carries only the schema
//! fields and [`crate::sandbox::validate_plan`] passes on it.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::{
    files,
    lgs::{self, LgsDetection},
    secrets::name_is_secret,
    timestamp,
};

/// Whitelisted `settings.json` keys (contract §4.2). `mobile.service_guid`
/// and every other key are outside the whitelist and never read.
pub const LGS_SETTINGS_WHITELIST: [&str; 5] = [
    "current_profile_id",
    "profiler.defaultProfile",
    "profiler.lastProfile",
    "mainapp.autostart",
    "mainwindow.lastUsedDevice",
];

/// Contract §3: `shift_states` is an enum of 1/2/3 only.
pub const LGS_SHIFT_STATES_OK: [u32; 3] = [1, 2, 3];

/// One `items[]` entry of the contract §3 plan.
#[derive(Debug, Clone, Serialize)]
pub struct PlanItem {
    /// Unique item id within the plan.
    pub id: String,
    /// Source artifact and path inside it.
    pub source_ref: SourceRef,
    /// Target Gearport entity.
    pub target: TargetRef,
    /// Shift states covered by this item (1/2/3 only), when applicable.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shift_states: Option<Vec<u32>>,
    /// sha256 of the source artifact this item was built from; at apply time
    /// it is replaced by the target state hash (contract §1.2).
    pub sha256: String,
}

/// `source_ref` of a plan item.
#[derive(Debug, Clone, Serialize)]
pub struct SourceRef {
    /// `lgs-xml-path` or `lgs-json-path`.
    pub kind: &'static str,
    /// Path (or JSON path) inside the source artifact.
    pub path: String,
}

/// `target` of a plan item.
#[derive(Debug, Clone, Serialize)]
pub struct TargetRef {
    /// One of the contract §3 `target.kind` values.
    pub kind: &'static str,
    /// Target path inside the Gearport profile.
    pub path: String,
}

/// The contract §3 `MigrationPlan`, LGS source. Serializes with exactly the
/// schema fields and nothing else.
#[derive(Debug, Clone, Serialize)]
pub struct LgsPlan {
    /// Always 1 (§3).
    pub schema_version: u8,
    /// Always `gearport-migration-plan` (§3).
    pub kind: &'static str,
    /// Build time, UTC ISO-8601.
    pub built_at: String,
    /// Source identity.
    pub source: LgsPlanSource,
    /// Plan items.
    pub items: Vec<PlanItem>,
    /// Backup entries; empty until `apply` writes backups.
    pub backup: Vec<BackupRef>,
    /// Crosschecks recorded by the builder.
    pub crosschecks: Vec<Crosscheck>,
}

/// `source` block of the plan.
#[derive(Debug, Clone, Serialize)]
pub struct LgsPlanSource {
    /// Always `lgs` (§3 enum).
    pub id: &'static str,
    /// LGS version, when the registry probe found it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

/// `backup[]` entry (contract §3); the plan stage keeps it empty.
#[derive(Debug, Clone, Serialize)]
pub struct BackupRef {
    /// Item id this backup belongs to.
    pub item_id: String,
    /// Backup file path.
    pub path: String,
    /// sha256 of the backup copy.
    pub sha256: String,
    /// True when the target file did not exist before.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub was_absent: Option<bool>,
}

/// `crosschecks[]` entry (contract §3).
#[derive(Debug, Clone, Serialize)]
pub struct Crosscheck {
    /// `no-assignment-duplicates` or `autostart-matches`.
    pub name: &'static str,
}

/// Diagnostics of one [`plan_lgs`] build; kept outside the plan object
/// because contract §3 forbids extra properties.
#[derive(Debug, Default)]
pub struct LgsPlanDiagnostics {
    /// Human-readable errors (missing directory, bad XML, ...).
    pub errors: Vec<String>,
    /// Explanatory notes (script lengths, out-of-contract shift states).
    pub notes: Vec<String>,
}

/// Built LGS plan plus diagnostics.
#[derive(Debug)]
pub struct LgsPlanOutput {
    /// The contract §3 plan.
    pub plan: LgsPlan,
    /// Errors and notes from the build (not part of the plan JSON).
    pub diagnostics: LgsPlanDiagnostics,
}

impl LgsPlan {
    /// Serialize to pretty JSON (the shape `sandbox::validate_plan` checks).
    pub fn to_json(&self) -> serde_json::Result<String> {
        serde_json::to_string_pretty(self)
    }
}

/// Read a dot-separated path out of a JSON object (`a.b.c`).
fn json_get<'a>(value: &'a Value, dotpath: &str) -> Option<&'a Value> {
    let mut cur = value;
    for part in dotpath.split('.') {
        cur = cur.get(part)?;
    }
    Some(cur)
}

/// First 8 hex chars of SHA-256: deterministic short id tag.
fn sha_prefix8(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(8);
    for byte in digest.iter().take(4) {
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

/// sha256 of a file, hex; empty string when unreadable.
fn file_sha(path: &Path) -> String {
    files::sha256_file(path).unwrap_or_default()
}

/// Build the contract §3 `MigrationPlan` from the LGS data directory
/// (default: `%LOCALAPPDATA%\Logitech\Logitech Gaming Software`).
///
/// Read-only: no file is created or modified anywhere; failures are recorded
/// in [`LgsPlanDiagnostics::errors`] and the plan stays item-empty instead
/// of panicking. The LGS version comes from the registry probe
/// ([`lgs::detect`], read-only, secret names never echoed).
#[must_use]
pub fn plan_lgs(lgs_dir: &Path) -> LgsPlanOutput {
    let detection = lgs::detect();
    build(lgs_dir, &detection)
}

/// Inner builder; the detection input is injectable so tests stay hermetic
/// (no registry access).
fn build(lgs_dir: &Path, detection: &LgsDetection) -> LgsPlanOutput {
    let mut diagnostics = LgsPlanDiagnostics {
        errors: Vec::new(),
        notes: vec![
            "read-only: ничего не пишется; целевые файлы создаёт только apply"
                .to_string(),
            "скрипт LGS переносится как данные (длина в отчёте), не выполняется"
                .to_string(),
            "белый список полей - миграционный контракт §4.2; остальное не читается"
                .to_string(),
        ],
    };
    let mut items: Vec<PlanItem> = Vec::new();

    if !lgs_dir.is_dir() {
        diagnostics
            .errors
            .push(format!("каталог LGS не найден: {}", lgs_dir.display()));
        return LgsPlanOutput {
            plan: empty_plan(detection),
            diagnostics,
        };
    }

    // --- settings.json (whitelist §4.2) ---
    let settings_path = lgs_dir.join("settings.json");
    if settings_path.is_file() {
        match std::fs::read_to_string(&settings_path) {
            Ok(text) => match serde_json::from_str::<Value>(&text) {
                Ok(json) if json.is_object() => {
                    let sj_sha = file_sha(&settings_path);
                    build_settings_items(&json, &sj_sha, &mut items);
                }
                Ok(_) => {
                    diagnostics
                        .errors
                        .push("settings.json: не JSON-объект".to_string());
                }
                Err(e) => diagnostics.errors.push(format!("settings.json: {e}")),
            },
            Err(e) => diagnostics.errors.push(format!("settings.json: {e}")),
        }
    } else {
        diagnostics
            .errors
            .push("settings.json не найден".to_string());
    }

    // --- profiles\*.xml (whitelist §4.2) ---
    let profiles_dir = lgs_dir.join("profiles");
    let mut xml_files: Vec<PathBuf> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&profiles_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let is_xml = path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("xml"));
            if is_xml {
                xml_files.push(path);
            }
        }
    }
    xml_files.sort();
    if xml_files.is_empty() {
        diagnostics
            .errors
            .push("нет профилей: profiles\\*.xml".to_string());
    }
    for xf in &xml_files {
        build_profile_items(xf, &mut items, &mut diagnostics);
    }

    // --- duplicate ids (crosscheck no-assignment-duplicates) ---
    let mut seen = std::collections::BTreeSet::new();
    let mut dupes = std::collections::BTreeSet::new();
    for item in &items {
        if !seen.insert(item.id.clone()) {
            dupes.insert(item.id.clone());
        }
    }
    if !dupes.is_empty() {
        let list: Vec<String> = dupes.into_iter().collect();
        diagnostics
            .errors
            .push(format!("дублирующиеся id в плане: {list:?}"));
    }
    // --- duplicate targets: `sandbox::apply` отклоняет план, когда две
    // цели пишут в один файл; строим защиту на стороне построителя, а не
    // песочницы (ошибка видна до применения).
    let mut seen_targets = std::collections::BTreeSet::new();
    let mut dup_targets = std::collections::BTreeSet::new();
    for item in &items {
        if !seen_targets.insert(item.target.path.clone()) {
            dup_targets.insert(item.target.path.clone());
        }
    }
    if !dup_targets.is_empty() {
        let list: Vec<String> = dup_targets.into_iter().collect();
        diagnostics
            .errors
            .push(format!("дублирующиеся цели в плане: {list:?}"));
    }

    let mut plan = empty_plan(detection);
    plan.items = items;
    LgsPlanOutput { plan, diagnostics }
}

/// The plan skeleton: schema fields only, no items.
fn empty_plan(detection: &LgsDetection) -> LgsPlan {
    LgsPlan {
        schema_version: 1,
        kind: "gearport-migration-plan",
        built_at: timestamp::utc_now(),
        source: LgsPlanSource {
            id: "lgs",
            version: detection.version.clone(),
        },
        items: Vec::new(),
        backup: Vec::new(),
        crosschecks: vec![
            Crosscheck {
                name: "no-assignment-duplicates",
            },
            Crosscheck {
                name: "autostart-matches",
            },
        ],
    }
}

/// Whitelisted `settings.json` keys -> plan items.
fn build_settings_items(json: &Value, sj_sha: &str, items: &mut Vec<PlanItem>) {
    for key in LGS_SETTINGS_WHITELIST {
        if name_is_secret(key) {
            continue;
        }
        let Some(value) = json_get(json, key) else {
            continue;
        };
        if key == "mainapp.autostart" {
            if value.as_bool().is_some() {
                items.push(PlanItem {
                    id: "lgs-autostart".to_string(),
                    source_ref: SourceRef {
                        kind: "lgs-json-path",
                        path: "settings.json:mainapp.autostart".to_string(),
                    },
                    target: TargetRef {
                        kind: "gearport-autostart",
                        path: "autostart.flag".to_string(),
                    },
                    shift_states: None,
                    sha256: sj_sha.to_string(),
                });
            }
        } else if value.as_str().is_some() {
            items.push(PlanItem {
                id: format!("lgs-setting-{}", key.replace('.', "-")),
                source_ref: SourceRef {
                    kind: "lgs-json-path",
                    path: format!("settings.json:{key}"),
                },
                target: TargetRef {
                    kind: "gearport-profile",
                    path: format!("profile.json#{key}"),
                },
                shift_states: None,
                sha256: sj_sha.to_string(),
            });
        }
    }
    // gameApplets[*].launch.type: deterministic id from the app key.
    // Each applet gets its own target path: several applets must not share
    // one target, or `sandbox::apply` rejects the plan as a duplicate
    // target (the real LGS shape has 6+ applets).
    if let Some(ga) = json.get("gameApplets").and_then(Value::as_object) {
        let mut keys: Vec<&String> = ga.keys().collect();
        keys.sort();
        for appkey in keys {
            if name_is_secret(appkey) {
                continue;
            }
            if json_get(&ga[appkey], "launch.type").is_none() {
                continue;
            }
            let tag = sha_prefix8(appkey.as_bytes());
            items.push(PlanItem {
                id: format!("lgs-gameapplet-{tag}"),
                source_ref: SourceRef {
                    kind: "lgs-json-path",
                    path: format!("settings.json:gameApplets[{appkey:?}].launch.type"),
                },
                target: TargetRef {
                    kind: "gearport-profile",
                    path: format!("profile.json#game-applets/{tag}"),
                },
                shift_states: None,
                sha256: sj_sha.to_string(),
            });
        }
    }
}

/// Parse one `profiles\{GUID}.xml` and append its items. A parse failure is
/// recorded as an error and contributes no items.
#[expect(
    clippy::too_many_lines,
    reason = "связный построитель элементов профиля §4.2: разбиение на \
              макросы/привязки/pointers/backlight только усложнит \
              сопоставление paths с разделами контракта"
)]
fn build_profile_items(
    xf: &Path,
    items: &mut Vec<PlanItem>,
    diagnostics: &mut LgsPlanDiagnostics,
) {
    let xsha = file_sha(xf);
    let text = match std::fs::read_to_string(xf) {
        Ok(text) => text,
        Err(e) => {
            diagnostics
                .errors
                .push(format!("{}: {e}", xf.display()));
            return;
        }
    };
    let parsed = match parse_profile_xml(&text) {
        Ok(parsed) => parsed,
        Err(e) => {
            diagnostics
                .errors
                .push(format!("{}: невалидный XML: {e}", xf.display()));
            return;
        }
    };
    let prefix = format!(
        "./{}",
        xf.file_name().and_then(|s| s.to_str()).unwrap_or("profile")
    );
    for m in &parsed.macros {
        let mid = if m.guid.is_empty() {
            format!("n{}-{}", m.index, m.name)
        } else {
            m.guid.clone()
        };
        items.push(PlanItem {
            id: format!("lgs-macro-{mid}"),
            source_ref: SourceRef {
                kind: "lgs-xml-path",
                path: format!("{prefix}:macros/macro[{}]", m.name),
            },
            target: TargetRef {
                kind: "gearport-macro",
                path: format!(
                    "macros/{}",
                    if m.guid.is_empty() {
                        m.name.clone()
                    } else {
                        m.guid.clone()
                    }
                ),
            },
            shift_states: None,
            sha256: xsha.clone(),
        });
    }
    for a in &parsed.assignments {
        let ss: Vec<u32> = a
            .shift_states
            .iter()
            .copied()
            .filter(|s| LGS_SHIFT_STATES_OK.contains(s))
            .collect();
        let ss_count = ss.len();
        items.push(PlanItem {
            id: format!("lgs-binding-{}", a.contextid),
            source_ref: SourceRef {
                kind: "lgs-xml-path",
                path: format!(
                    "{prefix}:assignments/assignment[@contextid='{}']",
                    a.contextid
                ),
            },
            target: TargetRef {
                kind: "gearport-binding",
                path: format!("bindings/{}", a.contextid.to_lowercase()),
            },
            shift_states: if ss.is_empty() { None } else { Some(ss) },
            sha256: xsha.clone(),
        });
        if ss_count != a.shift_states.len() {
            let out_of_range: Vec<u32> = a
                .shift_states
                .iter()
                .copied()
                .filter(|s| !LGS_SHIFT_STATES_OK.contains(s))
                .collect();
            diagnostics.notes.push(format!(
                "{}: вне контракта shiftstate {out_of_range:?} - записаны только 1/2/3",
                a.contextid
            ));
        }
    }
    for p in &parsed.pointers {
        let model = if p.devicemodel.is_empty() {
            "unknown"
        } else {
            &p.devicemodel
        };
        // Each mode needs its own target path: the real G600 shape has
        // modes with shiftstate 1/2/3, and sharing `dpi/{model}/reportrate`
        // makes `sandbox::apply` reject the plan as duplicate targets.
        let mut mode_idx = 0usize;
        for m in &p.modes {
            mode_idx += 1;
            let mode_key = if m.shiftstate.is_empty() {
                format!("mode{mode_idx}")
            } else {
                m.shiftstate.clone()
            };
            if !m.reportrate.is_empty() {
                items.push(PlanItem {
                    id: format!("lgs-reportrate-{model}-{}", m.shiftstate),
                    source_ref: SourceRef {
                        kind: "lgs-xml-path",
                        path: format!(
                            "{prefix}:pointers/pointer[@devicemodel='{model}']/mode[@shiftstate='{}']/reportrate",
                            m.shiftstate
                        ),
                    },
                    target: TargetRef {
                        kind: "gearport-dpi",
                        path: format!("dpi/{model}/{mode_key}/reportrate"),
                    },
                    shift_states: None,
                    sha256: xsha.clone(),
                });
            }
            if !m.dpi_levels.is_empty() {
                items.push(PlanItem {
                    id: format!("lgs-dpi-{model}-{}", m.shiftstate),
                    source_ref: SourceRef {
                        kind: "lgs-xml-path",
                        path: format!(
                            "{prefix}:pointers/pointer[@devicemodel='{model}']/mode[@shiftstate='{}']/dpitable",
                            m.shiftstate
                        ),
                    },
                    target: TargetRef {
                        kind: "gearport-dpi",
                        path: format!("dpi/{model}/{mode_key}/levels"),
                    },
                    shift_states: None,
                    sha256: xsha.clone(),
                });
            }
        }
    }
    for bl in &parsed.backlight {
        items.push(PlanItem {
            id: format!("lgs-backlight-{}", bl.devicemodel),
            source_ref: SourceRef {
                kind: "lgs-xml-path",
                path: format!(
                    "{prefix}:backlight[@devicemodel='{}']",
                    bl.devicemodel
                ),
            },
            target: TargetRef {
                kind: "gearport-backlight",
                path: format!("backlight/{}", bl.devicemodel),
            },
            shift_states: None,
            sha256: xsha.clone(),
        });
    }
    if parsed.script_bytes > 0 {
        diagnostics.notes.push(format!(
            "{}: скрипт {} байт - как данные, не выполнять",
            xf.display(),
            parsed.script_bytes
        ));
    }
}

/// Whitelisted excerpt of one profile XML (contract §4.2). Only whitelisted
/// attributes are kept; everything else in the document is ignored, never
/// stored. Tag names are matched by local name (namespaces stripped), like
/// `_local()` in `tools/migrate_plan.py::lgs_parse_xml`.
#[derive(Debug, Default)]
pub struct ParsedProfile {
    /// Profile `name` attribute.
    pub name: String,
    /// Profile `guid` attribute.
    pub guid: String,
    /// Macros in document order.
    pub macros: Vec<ParsedMacro>,
    /// Assignments grouped by `contextid`, sorted by contextid.
    pub assignments: Vec<ParsedAssignment>,
    /// Pointers per `devicemodel`.
    pub pointers: Vec<ParsedPointer>,
    /// Backlight blocks.
    pub backlight: Vec<ParsedBacklight>,
    /// Script body length in bytes (data only, never executed).
    pub script_bytes: usize,
}

/// One `<macro>` element.
#[derive(Debug)]
pub struct ParsedMacro {
    /// `name` attribute.
    pub name: String,
    /// `guid` attribute (may be empty).
    pub guid: String,
    /// Document-order index, used for ids when `guid` is empty.
    pub index: usize,
    /// `repeatmode` attribute.
    pub repeatmode: String,
    /// `keystroke` / `mousefunction` / `multikey` / `unknown`.
    pub kind: &'static str,
}

/// One `contextid` group of `<assignment>` elements.
#[derive(Debug)]
pub struct ParsedAssignment {
    /// `contextid` attribute.
    pub contextid: String,
    /// Unique `shiftstate` values seen for this context, sorted; the same
    /// context recurs in several `<assignments>` blocks of one profile, so
    /// raw occurrences would duplicate covered modes (contract §3:
    /// «какие режимы покрыты настроением»).
    pub shift_states: Vec<u32>,
    /// `macroguid` attribute of the last assignment with one.
    pub macroguid: String,
}

/// One `<pointer>` element.
#[derive(Debug)]
pub struct ParsedPointer {
    /// `devicemodel` attribute.
    pub devicemodel: String,
    /// `<mode>` children.
    pub modes: Vec<ParsedMode>,
}

/// One `<mode>` inside a pointer or backlight.
#[derive(Debug, Default)]
pub struct ParsedMode {
    /// `shiftstate` attribute.
    pub shiftstate: String,
    /// `rate` attribute of the child `<reportrate>` (empty when absent).
    pub reportrate: String,
    /// `<dpi>` rows of the child `<dpitable>` (x, y, enabled).
    pub dpi_levels: Vec<(String, String, String)>,
    /// `speed` attribute of the child `<movement>` (empty when absent).
    pub movement_speed: String,
    /// `acceleration` attribute of the child `<movement>` (empty when absent).
    pub movement_acceleration: String,
}

/// One `<backlight>` block.
#[derive(Debug)]
pub struct ParsedBacklight {
    /// `devicemodel` attribute.
    pub devicemodel: String,
    /// `<mode>` children.
    pub modes: Vec<ParsedMode>,
}

/// Strip a namespaced tag name (`{ns}local` / `prefix:local` -> `local`).
fn local_name(name: &str) -> &str {
    if let Some((_, rest)) = name.rsplit_once('}') {
        return rest;
    }
    name.rsplit(':').next().unwrap_or(name)
}

/// Local tag name of an element, UTF-8 decoded (LGS tags are plain ASCII).
fn tag_name(qn: impl AsRef<[u8]>) -> String {
    let raw = std::str::from_utf8(qn.as_ref()).unwrap_or_default();
    local_name(raw).to_string()
}

/// Read one attribute value (empty string when absent; HTML entities
/// unescaped).
fn attr(e: &quick_xml::events::BytesStart, key: &str) -> String {
    match e
        .attributes()
        .flatten()
        .find(|a| a.key.as_ref() == key.as_bytes())
    {
        Some(a) => {
            let raw = String::from_utf8_lossy(&a.value);
            match quick_xml::escape::unescape(&raw) {
                Ok(cow) => cow.into_owned(),
                Err(_) => raw.into_owned(),
            }
        }
        None => String::new(),
    }
}

/// One open `<mode>` and the container it belongs to.
struct OpenMode {
    owner: ModeOwner,
    mode: ParsedMode,
}

/// Which container an open `<mode>` writes into.
#[derive(Clone, Copy)]
enum ModeOwner {
    /// Index into the open pointers.
    Pointer(usize),
    /// Index into the open backlights.
    Backlight(usize),
}

/// Parse one profile XML with `quick-xml`, keeping only whitelisted values.
/// Returns an error string when the document is not well-formed or when a
/// container is left unbalanced.
#[expect(
    clippy::too_many_lines,
    reason = "единый событийный цикл парсера: события читателя и стек \
              контейнеров неразделимы, разбиение только скроет связи"
)]
fn parse_profile_xml(text: &str) -> Result<ParsedProfile, String> {
    let mut reader = quick_xml::Reader::from_str(text);
    reader.config_mut().trim_text(true);
    let mut out = ParsedProfile::default();

    // Open containers (stacks).
    let mut pointers: Vec<ParsedPointer> = Vec::new();
    let mut backlights: Vec<ParsedBacklight> = Vec::new();
    let mut open_modes: Vec<OpenMode> = Vec::new();
    // In-scope context flags set by the enclosing tag.
    let mut in_macro = false;
    let mut macro_index = 0usize;
    let mut current: ParsedMacro = ParsedMacro {
        name: String::new(),
        guid: String::new(),
        index: 0,
        repeatmode: String::new(),
        kind: "unknown",
    };
    // Assignments grouped, deterministic output order.
    let mut assignments: BTreeMap<String, ParsedAssignment> = BTreeMap::new();
    let mut in_script = false;
    let mut script_len = 0usize;
    // Depth of the current <dpitable> so its <dpi> children are collected.
    let mut dpi_depth: Option<usize> = None;
    let mut depth = 0usize;

    loop {
        let event = match reader.read_event() {
            Ok(event) => event,
            Err(e) => return Err(format!("{e:?}")),
        };
        let is_empty = matches!(&event, quick_xml::events::Event::Empty(_));
        match event {
            quick_xml::events::Event::Start(e) | quick_xml::events::Event::Empty(e) => {
                let name = tag_name(e.name());
                depth += 1;
                match name.as_str() {
                    "profile" if !in_macro => {
                        if out.name.is_empty() {
                            out.name = attr(&e, "name");
                            out.guid = attr(&e, "guid");
                        }
                    }
                    "macro" => {
                        current = ParsedMacro {
                            name: attr(&e, "name"),
                            guid: attr(&e, "guid"),
                            index: macro_index,
                            repeatmode: attr(&e, "repeatmode"),
                            kind: "unknown",
                        };
                        macro_index += 1;
                        in_macro = true;
                        if is_empty {
                            out.macros.push(std::mem::replace(
                                &mut current,
                                ParsedMacro {
                                    name: String::new(),
                                    guid: String::new(),
                                    index: macro_index,
                                    repeatmode: String::new(),
                                    kind: "unknown",
                                },
                            ));
                            in_macro = false;
                        }
                    }
                    "keystroke" | "mousefunction" | "multikey" if in_macro => {
                        current.kind = match name.as_str() {
                            "keystroke" => "keystroke",
                            "mousefunction" => "mousefunction",
                            _ => "multikey",
                        };
                    }
                    "assignment" => {
                        let contextid = attr(&e, "contextid");
                        if !contextid.is_empty() {
                            let entry = assignments
                                .entry(contextid.clone())
                                .or_insert_with(|| ParsedAssignment {
                                    contextid,
                                    shift_states: Vec::new(),
                                    macroguid: String::new(),
                                });
                            if let Ok(s) = attr(&e, "shiftstate").parse::<u32>() {
                                entry.shift_states.push(s);
                            }
                            let mg = attr(&e, "macroguid");
                            if !mg.is_empty() {
                                entry.macroguid = mg;
                            }
                        }
                    }
                    "pointer" => {
                        pointers.push(ParsedPointer {
                            devicemodel: attr(&e, "devicemodel"),
                            modes: Vec::new(),
                        });
                    }
                    "mode" => {
                        // Inside a pointer -> open mode on the last pointer;
                        // inside a backlight -> on the last backlight.
                        if let Some(pi) = pointers.len().checked_sub(1) {
                            open_modes.push(OpenMode {
                                owner: ModeOwner::Pointer(pi),
                                mode: ParsedMode {
                                    shiftstate: attr(&e, "shiftstate"),
                                    ..ParsedMode::default()
                                },
                            });
                        } else if let Some(bi) = backlights.len().checked_sub(1) {
                            open_modes.push(OpenMode {
                                owner: ModeOwner::Backlight(bi),
                                mode: ParsedMode {
                                    shiftstate: attr(&e, "shiftstate"),
                                    ..ParsedMode::default()
                                },
                            });
                        }
                        if is_empty {
                            // Self-closing <mode/>: close it immediately.
                            close_mode(&mut open_modes, &mut pointers, &mut backlights);
                        }
                    }
                    "reportrate" => {
                        if let Some(m) = last_mode_mut(&mut open_modes) {
                            m.reportrate = attr(&e, "rate");
                        }
                        if is_empty {
                            depth -= 1;
                            continue;
                        }
                    }
                    "movement" => {
                        if let Some(m) = last_mode_mut(&mut open_modes) {
                            m.movement_speed = attr(&e, "speed");
                            m.movement_acceleration = attr(&e, "acceleration");
                        }
                        if is_empty {
                            depth -= 1;
                            continue;
                        }
                    }
                    "dpitable" => {
                        dpi_depth = Some(depth);
                        if is_empty {
                            dpi_depth = None;
                            depth -= 1;
                            continue;
                        }
                    }
                    "dpi" => {
                        // Only inside an open dpitable of the current mode.
                        if let Some(m) = last_mode_mut(&mut open_modes)
                            && dpi_depth.is_some_and(|d| depth >= d)
                        {
                            m.dpi_levels.push((
                                attr(&e, "x"),
                                attr(&e, "y"),
                                attr(&e, "enabled"),
                            ));
                        }
                        if is_empty {
                            depth -= 1;
                            continue;
                        }
                    }
                    "backlight" => {
                        backlights.push(ParsedBacklight {
                            devicemodel: attr(&e, "devicemodel"),
                            modes: Vec::new(),
                        });
                    }
                    "script" => {
                        in_script = true;
                        script_len = 0;
                        if is_empty {
                            in_script = false;
                            depth -= 1;
                            continue;
                        }
                    }
                    _ => {}
                }
                if is_empty {
                    depth -= 1;
                }
            }
            quick_xml::events::Event::End(e) => {
                let name = tag_name(e.name());
                depth -= 1;
                match name.as_str() {
                    "macro" => {
                        if in_macro {
                            out.macros.push(std::mem::replace(
                                &mut current,
                                ParsedMacro {
                                    name: String::new(),
                                    guid: String::new(),
                                    index: macro_index,
                                    repeatmode: String::new(),
                                    kind: "unknown",
                                },
                            ));
                            in_macro = false;
                        }
                    }
                    "mode" => {
                        close_mode(&mut open_modes, &mut pointers, &mut backlights);
                    }
                    "pointer" => {
                        if let Some(p) = pointers.pop() {
                            out.pointers.push(p);
                        }
                    }
                    "backlight" => {
                        if let Some(b) = backlights.pop() {
                            out.backlight.push(b);
                        }
                    }
                    "dpitable" => {
                        dpi_depth = None;
                    }
                    "script" => {
                        in_script = false;
                        out.script_bytes = script_len;
                    }
                    _ => {}
                }
            }
            quick_xml::events::Event::Text(e) => {
                if in_script {
                    script_len += e.len();
                }
            }
            quick_xml::events::Event::CData(e) => {
                if in_script {
                    script_len += e.len();
                }
            }
            quick_xml::events::Event::Eof => break,
            _ => {}
        }
    }

    if in_macro || !open_modes.is_empty() || depth != 0 {
        return Err("несбалансированные теги".to_string());
    }
    // Один `contextid` может повторяться в нескольких `<assignments>`-блоках
    // профиля; покрытые режимы (§3) - уникальные значения, отсортированные
    // (эталон: `sorted(set(...))` в `tools/migrate_plan.py`).
    out.assignments = assignments
        .into_values()
        .map(|mut a| {
            a.shift_states.sort_unstable();
            a.shift_states.dedup();
            a
        })
        .collect();
    Ok(out)
}

/// Close the last open mode into its owner container.
fn close_mode(
    open_modes: &mut Vec<OpenMode>,
    pointers: &mut [ParsedPointer],
    backlights: &mut [ParsedBacklight],
) {
    let Some(open) = open_modes.pop() else {
        return;
    };
    let target = match open.owner {
        ModeOwner::Pointer(pi) => pointers.get_mut(pi).map(|p| &mut p.modes),
        ModeOwner::Backlight(bi) => backlights.get_mut(bi).map(|b| &mut b.modes),
    };
    if let Some(modes) = target {
        modes.push(open.mode);
    }
}

/// Last open mode, if any.
fn last_mode_mut(open_modes: &mut [OpenMode]) -> Option<&mut ParsedMode> {
    open_modes.last_mut().map(|om| &mut om.mode)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use serde_json::Value;

    use super::{
        LGS_SETTINGS_WHITELIST, LgsPlanOutput, build, parse_profile_xml, plan_lgs,
    };
    use crate::{lgs::LgsDetection, sandbox};

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "gearport-migrate-lgsplan-{name}-{}",
            std::process::id()
        ));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(dir.join("profiles")).expect("create dirs");
        dir
    }

    const SAMPLE_XML: &str = r##"<?xml version="1.0" encoding="utf-8"?>
<profiles xmlns="http://www.logitech.com/Cassandra/2010.7/Profile">
  <profile name="Test Profile" guid="{00000000-0000-0000-0000-000000000001}">
    <macros>
      <macro name="One" guid="{11111111-1111-1111-1111-111111111111}" repeatmode="holdToRepeat">
        <keystroke xmlns="http://www.logitech.com/Cassandra/2010.1/Macros/Keystroke">
          <key value="A"/>
        </keystroke>
      </macro>
      <macro name="Two" guid="" repeatmode="">
        <mousefunction xmlns="http://www.logitech.com/Cassandra/2010.1/Macros/MouseFunction">
          <do task="back"/>
        </mousefunction>
      </macro>
    </macros>
    <assignments devicecategory="Logitech.Gaming.Mouse">
      <assignment shiftstate="1" contextid="G1" macroguid="{11111111-1111-1111-1111-111111111111}"/>
      <assignment shiftstate="2" contextid="G1"/>
      <assignment shiftstate="4" contextid="G1"/>
      <assignment shiftstate="1" contextid="Button2"/>
    </assignments>
    <pointers>
      <pointer devicemodel="Logitech.Gaming.Mouse.G600">
        <mode shiftstate="1">
          <reportrate rate="500"/>
          <dpitable syncxy="true">
            <dpi x="400" y="400" enabled="true"/>
            <dpi x="800" y="800" enabled="true"/>
          </dpitable>
          <movement speed="1.5" acceleration="2"/>
        </mode>
      </pointer>
    </pointers>
    <backlight devicemodel="Logitech.Gaming.Mouse.G600">
      <mode shiftstate="1" color="#ff0000"/>
    </backlight>
    <script>print("hello")</script>
  </profile>
</profiles>"##;

    fn sample_settings() -> String {
        r#"{
          "analytics": { "enabled": false },
          "current_profile_id": "{00000000-0000-0000-0000-000000000001}",
          "gameApplets": {
            "C:|Game|game.exe": { "id": "x", "launch": { "type": "always" } }
          },
          "mainwindow": { "lastUsedDevice": "Logitech.Gaming.Mouse.G600" },
          "mainapp": { "autostart": true },
          "mobile": { "service_guid": "{SECRET-GUID-VALUE}" },
          "profiler": {
            "defaultProfile": "{00000000-0000-0000-0000-000000000001}",
            "lastProfile": "{00000000-0000-0000-0000-000000000001}"
          }
        }"#
        .to_string()
    }

    fn sample_dir(name: &str) -> PathBuf {
        let dir = temp_dir(name);
        std::fs::write(dir.join("settings.json"), sample_settings()).expect("settings");
        std::fs::write(
            dir.join("profiles").join("{00000000-0000-0000-0000-000000000001}.xml"),
            SAMPLE_XML,
        )
        .expect("xml");
        dir
    }

    /// Hermetic build: no registry access, fixed version.
    fn build_sample(name: &str) -> LgsPlanOutput {
        let dir = sample_dir(name);
        let detection = LgsDetection {
            version: Some("9.04.49".to_string()),
            ..LgsDetection::not_probed()
        };
        let out = build(&dir, &detection);
        std::fs::remove_dir_all(&dir).ok();
        out
    }

    #[test]
    fn builds_full_plan_and_validates() {
        let out = build_sample("full");
        assert!(
            out.diagnostics.errors.is_empty(),
            "{:?}",
            out.diagnostics.errors
        );
        // The plan passes the contract §3 validator.
        let json = out.plan.to_json().expect("serialize");
        let value: Value = serde_json::from_str(&json).expect("json");
        let errs = sandbox::validate_plan(&value);
        assert_eq!(errs, Vec::<String>::new(), "validate_plan: {errs:?}");
        assert_eq!(value["schema_version"], 1);
        assert_eq!(value["kind"], "gearport-migration-plan");
        assert_eq!(value["source"]["id"], "lgs");
        assert_eq!(value["source"]["version"], "9.04.49");
        // Settings items: 4 whitelisted string keys + autostart + gameApplets.
        let ids: Vec<&str> = out.plan.items.iter().map(|i| i.id.as_str()).collect();
        assert!(ids.contains(&"lgs-setting-current_profile_id"), "{ids:?}");
        assert!(ids.contains(&"lgs-setting-profiler-defaultProfile"));
        assert!(ids.contains(&"lgs-setting-profiler-lastProfile"));
        assert!(ids.contains(&"lgs-setting-mainwindow-lastUsedDevice"));
        assert!(ids.contains(&"lgs-autostart"));
        assert!(ids.iter().any(|id| id.starts_with("lgs-gameapplet-")));
        // XML items: 2 macros, 2 bindings, reportrate, dpi, backlight.
        assert!(ids.contains(&"lgs-macro-{11111111-1111-1111-1111-111111111111}"));
        assert!(ids.contains(&"lgs-macro-n1-Two"));
        assert!(ids.contains(&"lgs-binding-G1"));
        assert!(ids.contains(&"lgs-binding-Button2"));
        assert!(ids.contains(&"lgs-reportrate-Logitech.Gaming.Mouse.G600-1"));
        assert!(ids.contains(&"lgs-dpi-Logitech.Gaming.Mouse.G600-1"));
        assert!(ids.contains(&"lgs-backlight-Logitech.Gaming.Mouse.G600"));
        // All sha256 values are 64 hex chars.
        for item in &out.plan.items {
            assert_eq!(item.sha256.len(), 64, "{}", item.id);
            assert!(item
                .sha256
                .chars()
                .all(|c| c.is_ascii_hexdigit()));
        }
        // G1 shiftstates: 4 is out of contract -> only 1,2 recorded + note.
        let g1 = out.plan.items.iter().find(|i| i.id == "lgs-binding-G1").unwrap();
        assert_eq!(g1.shift_states.as_deref(), Some(&[1u32, 2][..]));
        assert!(out
            .diagnostics
            .notes
            .iter()
            .any(|n| n.contains("shiftstate") && n.contains('4')));
        // Script length is noted, never executed.
        assert!(out
            .diagnostics
            .notes
            .iter()
            .any(|n| n.contains("14 байт")));
    }

    #[test]
    fn no_secrets_in_plan() {
        let out = build_sample("nosecret");
        let json = out.plan.to_json().expect("serialize");
        assert!(!json.contains("SECRET-GUID-VALUE"), "plan leaked service_guid");
        for secret in ["serialNumber", "service_guid", "hostId"] {
            assert!(!json.contains(secret), "plan leaked {secret}");
        }
        assert!(!out.plan.items.iter().any(|i| i.id.contains("mobile")));
    }

    #[test]
    fn missing_dir_reports_error_and_still_validates() {
        let dir = temp_dir("missing");
        std::fs::remove_dir_all(&dir).ok();
        let out = build(
            &dir,
            &LgsDetection {
                version: None,
                ..LgsDetection::not_probed()
            },
        );
        assert!(out.plan.items.is_empty());
        assert!(!out.diagnostics.errors.is_empty());
        let value: Value = serde_json::from_str(&out.plan.to_json().unwrap()).unwrap();
        assert_eq!(sandbox::validate_plan(&value), Vec::<String>::new());
    }

    #[test]
    fn bad_xml_is_an_error_not_a_panic() {
        let dir = sample_dir("badxml");
        std::fs::write(dir.join("profiles").join("broken.xml"), "<profile><unclosed>")
            .expect("xml");
        let detection = LgsDetection {
            version: None,
            ..LgsDetection::not_probed()
        };
        let out = build(&dir, &detection);
        assert!(
            out.diagnostics
                .errors
                .iter()
                .any(|e| e.contains("невалидный XML")),
            "{:?}",
            out.diagnostics.errors
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn xml_parser_keeps_whitelisted_values() {
        let parsed = parse_profile_xml(SAMPLE_XML).expect("parse");
        assert_eq!(parsed.name, "Test Profile");
        assert_eq!(parsed.guid, "{00000000-0000-0000-0000-000000000001}");
        assert_eq!(parsed.macros.len(), 2);
        assert_eq!(parsed.macros[0].kind, "keystroke");
        assert_eq!(parsed.macros[0].repeatmode, "holdToRepeat");
        assert_eq!(parsed.macros[1].kind, "mousefunction");
        assert_eq!(parsed.assignments.len(), 2);
        let g1 = parsed.assignments.iter().find(|a| a.contextid == "G1").unwrap();
        assert_eq!(g1.shift_states, vec![1, 2, 4]);
        assert_eq!(g1.macroguid, "{11111111-1111-1111-1111-111111111111}");
        assert_eq!(parsed.pointers.len(), 1);
        let mode = &parsed.pointers[0].modes[0];
        assert_eq!(mode.reportrate, "500");
        assert_eq!(mode.dpi_levels.len(), 2);
        assert_eq!(mode.dpi_levels[0], ("400".into(), "400".into(), "true".into()));
        assert_eq!(mode.movement_speed, "1.5");
        assert_eq!(parsed.backlight.len(), 1);
        assert_eq!(parsed.script_bytes, 14); // len("print(\"hello\")")
    }

    #[test]
    fn invalid_xml_errors() {
        assert!(parse_profile_xml("<not closed>").err().is_some());
    }

    /// Реальный профиль LGS дублирует `contextid` в нескольких
    /// `<assignments>`-блоках (на ПК с G710 - до 6 блоков с одним G1);
    /// покрытые режимы (§3) - уникальные значения, отсортированные.
    #[test]
    fn repeated_contextid_across_assignments_blocks_is_deduped_and_sorted() {
        let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<profiles xmlns="http://www.logitech.com/Cassandra/2010.7/Profile">
  <profile name="Dup" guid="{00000000-0000-0000-0000-000000000001}">
    <assignments devicecategory="Logitech.Gaming.Keyboard">
      <assignment shiftstate="1" contextid="G1"/>
      <assignment shiftstate="4" contextid="G1"/>
    </assignments>
    <assignments devicecategory="Logitech.Gaming.Mouse">
      <assignment shiftstate="3" contextid="G1"/>
      <assignment shiftstate="2" contextid="G1"/>
      <assignment shiftstate="1" contextid="G1"/>
    </assignments>
  </profile>
</profiles>"#;
        let parsed = parse_profile_xml(xml).expect("parse");
        assert_eq!(parsed.assignments.len(), 1);
        let g1 = &parsed.assignments[0];
        assert_eq!(g1.contextid, "G1");
        // Парсер сохраняет ВСЕ уникальные значения (включая 4); срез
        // 1/2/3 - на этапе построения плана.
        assert_eq!(g1.shift_states, vec![1, 2, 3, 4]);
        // План: те же уникальные режимы; 4 - вне контракта, только в note.
        let dir = temp_dir("dedup");
        std::fs::write(
            dir.join("settings.json"),
            r#"{"current_profile_id":"{00000000-0000-0000-0000-000000000001}","mainapp":{"autostart":true}}"#,
        )
        .expect("settings");
        std::fs::write(dir.join("profiles").join("dup.xml"), xml).expect("xml");
        let out = build(
            &dir,
            &LgsDetection {
                version: None,
                ..LgsDetection::not_probed()
            },
        );
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            out.diagnostics.errors.is_empty(),
            "{:?}",
            out.diagnostics.errors
        );
        let item = out
            .plan
            .items
            .iter()
            .find(|i| i.id == "lgs-binding-G1")
            .expect("binding");
        assert_eq!(item.shift_states.as_deref(), Some(&[1u32, 2, 3][..]));
        assert!(out
            .diagnostics
            .notes
            .iter()
            .any(|n| n.contains("G1") && n.contains('4')));
    }

    /// `source_ref.path` - путь внутри артефакта (имя файла), а не
    /// хостовый абсолютный путь: план детерминирован между машинами.
    #[test]
    fn source_ref_paths_stay_inside_the_artifact() {
        let out = build_sample("paths");
        for item in &out.plan.items {
            if item.source_ref.kind == "lgs-xml-path" {
                let path = &item.source_ref.path;
                assert!(path.starts_with("./"), "{}: {path}", item.id);
                let name = path.split(':').next().unwrap_or(path);
                assert!(
                    !name.contains('\\') && !name.contains(':') && !name.contains("C:"),
                    "абсолютный путь хоста в source_ref.path: {path}"
                );
            }
        }
    }

    #[test]
    fn whitelist_constants_are_not_secret() {
        for key in LGS_SETTINGS_WHITELIST {
            assert!(!crate::secrets::name_is_secret(key), "{key} is secret-named");
        }
    }

    #[test]
    fn plan_lgs_reads_registry_readonly() {
        // Real-host smoke: reads the actual HKCU/HKLM markers read-only and
        // still produces a plan-valid skeleton (empty on this machine).
        let dir = std::env::temp_dir().join(format!(
            "gearport-migrate-lgsplan-smoke-{}",
            std::process::id()
        ));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(dir.join("profiles")).expect("dirs");
        std::fs::write(dir.join("settings.json"), sample_settings()).expect("settings");
        let out = plan_lgs(&dir);
        let value: Value = serde_json::from_str(&out.plan.to_json().unwrap()).unwrap();
        assert_eq!(sandbox::validate_plan(&value), Vec::<String>::new());
        std::fs::remove_dir_all(&dir).ok();
    }

    // Форма реального G710/G600-профиля (`docs/reports/e2e-migrate.log`,
    // волна 19): 6 `gameApplets` + pointer с тремя `shiftstate`. Раньше
    // план дублировал цели (`profile.json#game-applets` x6,
    // `dpi/{model}/reportrate` x3, `dpi/{model}/levels` x3) и
    // `sandbox::apply` отклонял его как `DuplicateTarget`.
    const REAL_SETTINGS: &str = r#"{
      "current_profile_id": "{00000000-0000-0000-0000-000000000001}",
      "gameApplets": {
        "C:|Program Files|Logitech Gaming Software|ArxApplets|Assetto Corsa|AssettoCorsaArxApplet.exe": { "id": "1", "launch": { "type": "never" } },
        "C:|Program Files|Logitech Gaming Software|ArxApplets|Audio Visualizer|Audio_Visualizer_Arx_Applet.exe": { "id": "2", "launch": { "type": "always" } },
        "C:|Program Files|Logitech Gaming Software|ArxApplets|Counter Strike - GO|CS_GO_Arx_Applet.exe": { "id": "3", "launch": { "type": "always" } },
        "C:|Program Files|Logitech Gaming Software|ArxApplets|Discord|logitechg_discord.exe": { "id": "4", "launch": { "type": "always" } },
        "C:|Program Files|Logitech Gaming Software|ArxApplets|Dota 2|Dota2ArxApplet.exe": { "id": "5", "launch": { "type": "always" } },
        "C:|Program Files|Logitech Gaming Software|ArxApplets|Screen Sampler|ScreenSampler.exe": { "id": "6", "launch": { "type": "always" } }
      },
      "mainapp": { "autostart": true },
      "profiler": { "defaultProfile": "{00000000-0000-0000-0000-000000000001}" }
    }"#;

    const REAL_XML: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<profiles xmlns="http://www.logitech.com/Cassandra/2010.7/Profile">
  <profile name="Real Profile" guid="{00000000-0000-0000-0000-000000000001}">
    <pointers>
      <pointer devicemodel="Logitech.Gaming.Mouse.G600">
        <mode shiftstate="1">
          <reportrate rate="500"/>
          <dpitable syncxy="true">
            <dpi x="400" y="400" enabled="true"/>
          </dpitable>
        </mode>
        <mode shiftstate="2">
          <reportrate rate="500"/>
          <dpitable syncxy="true">
            <dpi x="800" y="800" enabled="true"/>
          </dpitable>
        </mode>
        <mode shiftstate="3">
          <reportrate rate="1000"/>
          <dpitable syncxy="true">
            <dpi x="1600" y="1600" enabled="true"/>
          </dpitable>
        </mode>
      </pointer>
    </pointers>
  </profile>
</profiles>"#;

    #[test]
    fn real_lgs_shape_has_unique_targets_and_applies() {
        let dir = std::env::temp_dir().join(format!(
            "gearport-migrate-lgsplan-realshape-{}",
            std::process::id()
        ));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(dir.join("profiles")).expect("dirs");
        std::fs::write(dir.join("settings.json"), REAL_SETTINGS).expect("settings");
        std::fs::write(
            dir.join("profiles")
                .join("{00000000-0000-0000-0000-000000000001}.xml"),
            REAL_XML,
        )
        .expect("xml");

        let detection = LgsDetection {
            version: Some("9.04.49".to_string()),
            ..LgsDetection::not_probed()
        };
        let out = build(&dir, &detection);
        assert!(
            out.diagnostics.errors.is_empty(),
            "{:?}",
            out.diagnostics.errors
        );

        // Каждая цель уникальна: дубли отклоняет `sandbox::apply`.
        let targets: std::collections::BTreeSet<&str> = out
            .plan
            .items
            .iter()
            .map(|i| i.target.path.as_str())
            .collect();
        assert_eq!(targets.len(), out.plan.items.len(), "дубли целей");
        let ids: std::collections::BTreeSet<&str> =
            out.plan.items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids.len(), out.plan.items.len(), "дубли id");

        // План проходит валидацию §3 и реально применяется песочницей.
        let value: Value = serde_json::from_str(&out.plan.to_json().unwrap()).unwrap();
        assert_eq!(sandbox::validate_plan(&value), Vec::<String>::new());
        let sandbox_dir = std::env::temp_dir().join(format!(
            "gearport-migrate-lgsplan-realshape-sandbox-{}",
            std::process::id()
        ));
        std::fs::remove_dir_all(&sandbox_dir).ok();
        let plan_file = dir.join("plan.json");
        std::fs::write(&plan_file, out.plan.to_json().unwrap()).expect("plan file");
        let report =
            sandbox::apply_sandbox(&plan_file, &sandbox_dir, &sandbox::ApplyOptions::default())
                .expect("apply real-shape plan");
        assert!(report.ok, "{report:?}");
        assert!(report.failed.is_empty(), "{:?}", report.failed);
        assert_eq!(
            report.written.len() + report.skipped.len(),
            out.plan.items.len()
        );
        std::fs::remove_dir_all(&dir).ok();
        std::fs::remove_dir_all(&sandbox_dir).ok();
    }
}
