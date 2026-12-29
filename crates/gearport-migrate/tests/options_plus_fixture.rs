//! 0.4: синтетические данные Options+ и проверка адаптера по факту.
//!
//! Фактическая схема, которую читает [`gearport_migrate::options_plus`], —
//! `cfg.json` в каталоге данных (модульный контракт wave 0.2, `options_plus.rs`),
//! а не SQLite `settings.db`: SQLite-хранилище в крейте принадлежит G HUB
//! (`sqlite_ro`/`plan`), адаптер Options+ его не открывает. Поэтому
//! фикстура [`fixture_dir`] — каталог `tests/fixtures/optionsplus`
//! (`cfg.json` + `profiles\*.json`), а `settings.db` здесь не нужен:
//! тест `plan_is_read_only_no_settings_db_created` дополнительно доказывает,
//! что plan/detect ничего не пишут, в том числе не создают `settings.db`.

#![expect(
    clippy::expect_used,
    reason = "тестовые хелперы каталога/снимка падают громко при сбое ОС, а не тихо"
)]
#![expect(
    clippy::tests_outside_test_module,
    reason = "интеграционный файл - сам по себе тестовый крейт"
)]

use std::collections::BTreeSet;
use std::path::Path;

use gearport_migrate::options_plus::{self, OptionsPlus};
use sha2::{Digest, Sha256};

fn fixture_dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("optionsplus")
}

fn temp_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "gearport-migrate-optionsplus-it-{name}-{}",
        std::process::id()
    ));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn plan_fixture_matches_expected_shape() {
    let dir = fixture_dir();
    let result = options_plus::plan(&dir);
    assert!(result.ok, "errors: {:?}", result.errors);
    // Сортировка по id: dev-mx-anywhere-3s первым.
    assert_eq!(result.devices.len(), 2);
    assert_eq!(result.devices[0].id, "dev-mx-anywhere-3s");
    assert_eq!(result.devices[1].id, "dev-mx-master-3s");
    assert_eq!(result.devices[1].profile_count, 2);
    assert_eq!(
        result.devices[1].active_profile.as_deref(),
        Some("prof-gaming")
    );
    assert_eq!(result.profiles.len(), 3);
    // 2 + 3 назначения в двух профилях + 0 в третьем.
    assert_eq!(result.assignments.len(), 5);
    let dpi = result
        .assignments
        .iter()
        .find(|a| a.slot == "button4")
        .expect("button4");
    assert_eq!(dpi.gearport_control, "DPI (кандидат)");
    let tilt = result
        .assignments
        .iter()
        .find(|a| a.slot == "tilt")
        .expect("tilt");
    assert_eq!(tilt.gearport_control, "WheelTilt/Scroll (кандидат)");
    // gesture/keystroke нет в ACTION_MAP -> UNMAPPED.
    let gesture = result
        .assignments
        .iter()
        .find(|a| a.slot == "g-button")
        .expect("g-button");
    assert_eq!(gesture.gearport_control, "UNMAPPED");
    assert_eq!(gesture.action, "gesture"); // значение не копируется
    // Значения действий из фикстуры не должны протекать в план.
    let json = result.to_json().expect("serialize");
    assert!(!json.contains("1600"));
    assert!(!json.contains("3200"));
    assert!(!json.contains("zoom"));
    assert_eq!(
        result.unmapped_assignments,
        vec![
            "dev-mx-master-3s/prof-gaming/g-button".to_string(),
            "dev-mx-master-3s/prof-work/button5".to_string(),
        ]
    );
}

#[test]
fn detect_fixture_is_installed_with_one_profile_file() {
    match options_plus::detect_in(&fixture_dir()) {
        OptionsPlus::Installed(install) => {
            assert!(install.config_file.is_some());
            assert_eq!(install.profile_files, 1);
            assert!(install.data_dir.is_some());
        }
        OptionsPlus::NotInstalled => panic!("ожидалась Installed"),
    }
}

#[test]
fn plan_is_read_only_no_settings_db_created() {
    // Копируем фикстуру в temp, чтобы читать/снимать хэши без контакта
    // с деревом репозитория.
    let dir = temp_dir("fixture-copy");
    copy_tree(&fixture_dir(), &dir);
    let before = snapshot(&dir);
    let result = options_plus::plan(&dir);
    assert!(result.ok, "errors: {:?}", result.errors);
    let _ = options_plus::detect_in(&dir);
    let after = snapshot(&dir);
    assert_eq!(before, after, "адаптер изменил файлы каталога");
    assert!(
        !after
            .iter()
            .any(|(p, _)| p.eq_ignore_ascii_case("settings.db")
                || p.ends_with("-wal")
                || p.ends_with("-shm")),
        "адаптер создал SQLite-артефакты: {after:?}"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn empty_cfg_file_is_an_error_not_a_panic() {
    let dir = temp_dir("empty");
    std::fs::write(dir.join("cfg.json"), "").expect("write empty cfg");
    let result = options_plus::plan(&dir);
    assert!(!result.ok);
    assert!(result.errors.iter().any(|e| e.contains("не JSON")));
    assert!(result.devices.is_empty());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn corrupt_and_partial_data_are_errors_not_panics() {
    // Обрезанный JSON.
    let dir = temp_dir("truncated");
    std::fs::write(dir.join("cfg.json"), r#"{"devices": [{"id": "dev-1""#).expect("write");
    let result = options_plus::plan(&dir);
    assert!(!result.ok);
    assert!(result.errors.iter().any(|e| e.contains("не JSON")));
    std::fs::remove_dir_all(&dir).ok();

    // devices не массив.
    let dir = temp_dir("devices-string");
    std::fs::write(dir.join("cfg.json"), r#"{"devices": "nope"}"#).expect("write");
    let result = options_plus::plan(&dir);
    assert!(!result.ok);
    assert!(
        result
            .errors
            .iter()
            .any(|e| e.contains("нет массива devices"))
    );
    std::fs::remove_dir_all(&dir).ok();

    // Элементы устройств не-объекты: не паника, но и не устройства.
    let dir = temp_dir("scalar-devices");
    std::fs::write(dir.join("cfg.json"), r#"{"devices": [1, 2, 3]}"#).expect("write");
    let result = options_plus::plan(&dir);
    assert!(result.ok, "ошибки: {:?}", result.errors);
    assert_eq!(result.devices.len(), 3);
    assert!(result.devices.iter().all(|d| d.id.is_empty()));
    std::fs::remove_dir_all(&dir).ok();
}

/// Копия дерева в `dest` (для снимков хэшей).
fn copy_tree(src: &Path, dest: &Path) {
    std::fs::create_dir_all(dest).expect("create dest");
    for entry in std::fs::read_dir(src).expect("read src") {
        let entry = entry.expect("entry");
        let target = dest.join(entry.file_name());
        if entry.path().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).expect("copy file");
        }
    }
}

/// Снимок каталога: (путь относительно корня, SHA-256 содержимого).
fn snapshot(dir: &Path) -> BTreeSet<(String, String)> {
    let mut out = BTreeSet::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        for entry in std::fs::read_dir(&current).expect("read dir") {
            let entry = entry.expect("entry");
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let bytes = std::fs::read(&path).expect("read file");
                let digest = format!("{:x}", Sha256::digest(&bytes));
                let rel = path
                    .strip_prefix(dir)
                    .expect("под каталогом")
                    .display()
                    .to_string();
                out.insert((rel, digest));
            }
        }
    }
    out
}
