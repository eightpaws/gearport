//! Фаза 0.2: база советов в репозитории (AC3). Данные вкомпилированы
//! (`include_str!`), валидация на каждый ответ (`validate`), поиск
//! по устройству/подстроке (`search`). Сеть не используется.
//!
//! Схема файла: `{device, matches, items[{topic,q,a,steps,source,updated}]}`
//! (см. `docs/reports/0.2-advice-base.md`).

use anyhow::{Context, Result};

pub mod search;
pub mod validate;

mod data;

pub use search::Match;

/// Загружает и валидирует все вкомпилированные файлы советов.
///
/// # Errors
///
/// Возвращает [`anyhow::Error`] при ошибке JSON или валидации одного
/// из файлов (включая текст `AdviceError`).
pub fn load_all() -> Result<Vec<validate::Advice>> {
    data::FILES
        .iter()
        .map(|(name, text)| {
            let advice: validate::Advice = serde_json::from_str(text).with_context(|| {
                format!("не удалось разобрать JSON советов `{name}.json`")
            })?;
            validate::validate(&advice)
                .map_err(|error| anyhow::anyhow!("файл `{name}.json`: {error}"))?;
            Ok(advice)
        })
        .collect()
}

/// Общий вход CLI: поиск по устройству (`vid:pid`, имя) и подстроке.
///
/// # Errors
///
/// Ошибка загрузки или валидации базы.
pub fn search(query: &str) -> Result<Vec<search::Match>> {
    let advice = load_all()?;
    Ok(search::search(&advice, query))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Все вкомпилированные файлы валидны и непусты.
    #[test]
    fn all_files_load_and_validate() {
        let advice = load_all().expect("база советов валидна");
        assert!(!advice.is_empty());
        assert_eq!(advice.len(), data::FILES.len());
        for item in &advice {
            assert!(!item.items.is_empty(), "у `{}` есть ответы", item.device);
            // без источника/даты не проходит валидацию
            for item in &item.items {
                assert!(!item.source.trim().is_empty());
                assert!(!item.updated.trim().is_empty());
            }
        }
    }

    /// Поиск `046d:409f` находит G502 X (её беспроводной PID).
    #[test]
    fn search_finds_g502x_by_vid_pid() {
        let advice = load_all().expect("база");
        let m = search::by_device(&advice, "046d:409f");
        assert_eq!(m.len(), 1, "одно совпадение по vid:pid");
        assert_eq!(m[0].device, "g502x");
    }

    /// Поиск `g502x` - то же устройство.
    #[test]
    fn search_finds_g502x_by_name() {
        let advice = load_all().expect("база");
        let m = search::by_device(&advice, "g502x");
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].device, "g502x");
    }

    /// Поиск по подстроке - по всему корпусу.
    #[test]
    fn search_by_substring_finds_any_device() {
        let advice = load_all().expect("база");
        let hits = search::by_substring(&advice, "DPI");
        assert!(hits.iter().any(|(a, _)| a.device == "g502x"));
    }

    /// Гейт контента (задача 0.2): у каждого файл-устройства 10+ ответов
    /// и все десять тем покрытия (батарея, сопряжение, подключение,
    /// кнопки, DPI, макросы, прошивка, драйвер, чистка, подсветка)
    /// представлены ключевыми подстроками в `topic`/`q`/`a`.
    #[test]
    fn content_coverage_gate() {
        let advice = load_all().expect("база валидна");
        let topics: &[(&str, &[&str])] = &[
            ("common",
             &["батар", "сопряж", "подключ", "кнопк", "dpi", "макрос", "прошив", "драйвер", "чист", "подсвет"]),
            ("g502x",
             &["батар", "сопряж", "подключ", "кнопк", "dpi", "макрос", "прошив", "драйвер", "чист", "подсвет"]),
            ("g710",
             &["батар", "сопряж", "подключ", "кнопк", "dpi", "макрос", "прошив", "драйвер", "чист", "подсвет"]),
            ("c547",
             &["батар", "сопряж", "подключ", "кнопк", "dpi", "макрос", "прошив", "драйвер", "чист", "подсвет"]),
            ("c310",
             &["батар", "сопряж", "подключ", "кнопк", "dpi", "макрос", "прошив", "драйвер", "чист", "подсвет"]),
            ("mic-c310",
             &["батар", "сопряж", "подключ", "кнопк", "dpi", "макрос", "прошив", "драйвер", "чист", "подсвет"]),
        ];
        for (device, needles) in topics {
            let entry = advice
                .iter()
                .find(|a| a.device == *device)
                .unwrap_or_else(|| panic!("файл `{device}.json` существует"));
            assert!(
                entry.items.len() >= 10,
                "`{device}`: меньше 10 ответов ({})",
                entry.items.len()
            );
            let blob = entry
                .items
                .iter()
                .map(|i| format!("{} {} {}", i.topic, i.q, i.a))
                .collect::<Vec<_>>()
                .join(" ")
                .to_lowercase();
            for needle in *needles {
                assert!(
                    blob.contains(needle),
                    "`{device}`: тема `{needle}` не покрыта контентом"
                );
            }
        }
    }
}