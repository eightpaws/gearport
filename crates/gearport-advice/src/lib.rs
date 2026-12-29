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
            let advice: validate::Advice = serde_json::from_str(text)
                .with_context(|| format!("не удалось разобрать JSON советов `{name}.json`"))?;
            validate::validate(&advice)
                .map_err(|error| anyhow::anyhow!("файл `{name}.json`: {error}"))?;
            Ok(advice)
        })
        .collect()
}

/// Общий вход CLI: поиск по устройству (`vid:pid`, имя) и словам
/// запроса (с подстрокой как завершающим фильтром).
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

    /// Дубликаты вопросов внутри одного файла - контент-дефект: два
    /// ответа на один и тот же вопрос путают поиск и пользователя.
    #[test]
    fn no_duplicate_questions() {
        let advice = load_all().expect("база валидна");
        for entry in &advice {
            let mut seen = std::collections::HashSet::new();
            for (index, item) in entry.items.iter().enumerate() {
                let key = item.q.trim().to_lowercase();
                assert!(
                    seen.insert(key),
                    "`{}`: дубль вопроса `{}` (items[{}])",
                    entry.device,
                    item.q,
                    index
                );
            }
        }
    }

    /// Регрессия M2: `046d:081a` - неподтверждённый ID; сам `mic-c310`
    /// объявляет его гипотезой, поэтому он не ключ `matches`. Слово-
    /// поиск по тексту FAQ файл находит.
    #[test]
    fn unconfirmed_vid_pid_is_not_a_match_key() {
        let advice = load_all().expect("база валидна");
        assert!(search::by_device(&advice, "046d:081a").is_empty());
        let m = search::by_words(&advice, "046d:081a");
        assert!(m.iter().any(|m| m.device == "mic-c310"));
    }

    /// Регрессия M4: `g710` регистрирует свой USB-ID `046d:c24d`.
    #[test]
    fn g710_registers_its_own_vid_pid() {
        let advice = load_all().expect("база валидна");
        let g710 = advice.iter().find(|a| a.device == "g710").unwrap();
        assert!(
            g710.matches.iter().any(|k| k == "046d:c24d"),
            "`046d:c24d` нет в `matches` g710"
        );
        assert_eq!(search::by_device(&advice, "046d:c24d")[0].device, "g710");
    }

    /// Регрессия M5: голый вендорный VID (`046d` = Logitech) не ключ
    /// `matches` и не матчит ничего - поиск по «любое Logitech» не
    /// должен уверенно вести к одному файлу; `vid:pid` - только с `:`.
    #[test]
    fn matches_have_no_bare_vendor_id() {
        let advice = load_all().expect("база валидна");
        for file in &advice {
            for key in &file.matches {
                assert_ne!(key, "046d", "`{}`: голый VID в `matches`", file.device);
                // Ключ вида `xxxx:yyyy` - настоящий `vid:pid`.
                if key.contains(':') {
                    let (vid, pid) = key.split_once(':').unwrap();
                    assert!(
                        vid.len() == 4
                            && pid.len() == 4
                            && vid.chars().all(|c| c.is_ascii_hexdigit())
                            && pid.chars().all(|c| c.is_ascii_hexdigit()),
                        "`{}`: `{}` - не `vid:pid`",
                        file.device,
                        key
                    );
                }
            }
        }
        // Голый вендорный VID не ведёт ни к одному файлу.
        assert!(search::by_device(&advice, "046d").is_empty());
    }

    /// Регрессия M3: советы по аккумулятору не советуют "полный цикл
    /// заряд/разряд" - глубокий разряд Li-Po прямо вреден.
    #[test]
    fn battery_advice_avoids_deep_discharge() {
        let advice = load_all().expect("база валидна");
        for file in &advice {
            let blob = file
                .items
                .iter()
                .map(|i| format!("{} {} {} {}", i.topic, i.q, i.a, i.steps.join(" ")))
                .collect::<Vec<String>>()
                .join(" ")
                .to_lowercase();
            assert!(
                !blob.contains("полный цикл"),
                "`{}`: «полный цикл заряд/разряд» опасен для Li-Po",
                file.device
            );
            if file.device == "g502x" {
                assert!(
                    blob.contains("глубокий разряд") && blob.contains("вреден"),
                    "`g502x`: обязан предупреждать о глубоком разряде"
                );
            }
        }
    }

    /// Регрессия M7: `046d:409f` - беспроводной wpid (модельный ID), а
    /// не USB `vid:pid`; данные это помечают.
    #[test]
    fn g502x_marks_409f_as_wireless_wpid() {
        let advice = load_all().expect("база валидна");
        let g502x = advice.iter().find(|a| a.device == "g502x").unwrap();
        // Ключ-алиас работает (контракт поиска), ...
        assert!(g502x.matches.iter().any(|k| k == "046d:409f"));
        // ... но данные помечают его как wpid, а не USB-идентификатор.
        let blob = g502x
            .items
            .iter()
            .map(|i| format!("{} {} {}", i.topic, i.q, i.a))
            .collect::<Vec<String>>()
            .join(" ")
            .to_lowercase();
        assert!(
            blob.contains("046d:409f") && blob.contains("wpid"),
            "g502x: `046d:409f` обязан быть помечен как wpid"
        );
    }

    /// Регрессия M10 (данные): падеж в шаге C547 - "кабелем", не
    /// "кабелю".
    #[test]
    fn c547_battery_step_wording_is_correct() {
        let advice = load_all().expect("база валидна");
        let c547 = advice.iter().find(|a| a.device == "c547").unwrap();
        for item in &c547.items {
            for step in &item.steps {
                assert!(
                    !step.contains("кабелю"),
                    "`{}`: шаблон «кабелю» - ошибка падежа: `{step}`",
                    c547.device,
                );
            }
        }
    }

    /// Тема покрытия для гейта контента: для каждой темы - допустимые
    /// подстроки в `topic`/`q`/`a` (достаточно любой).
    const COVERAGE_TOPICS: &[(&str, &[&str])] = &[
        ("battery", &["батар"]),
        ("pairing", &["сопряж"]),
        ("connection", &["подключ"]),
        ("lighting", &["подсвет"]),
        ("buttons", &["кнопк"]),
        ("dpi", &["dpi"]),
        ("macros", &["макрос"]),
        ("firmware", &["прошив"]),
        ("driver", &["драйвер"]),
        ("cleaning", &["чист"]),
        ("warranty", &["гарант"]),
        (
            "troubleshooting",
            &[
                "что делать",
                "не отвечает",
                "не определя",
                "не видно",
                "занят",
                "ошибк",
            ],
        ),
    ];

    /// Файлы-устройства, подпадающие под гейт контента.
    const COVERAGE_DEVICES: &[&str] = &["common", "g502x", "g710", "c547", "c310", "mic-c310"];

    /// Минимум ответов на файл-устройство: гейт контента задачи 0.3
    /// (`docs/reports/0.3-advice-20.md`).
    const MIN_ITEMS_PER_DEVICE: usize = 20;

    /// Гейт контента (задача 0.3): у каждого файл-устройства 20+ ответов
    /// и все двенадцать тем покрытия (battery, pairing, connection,
    /// lighting, buttons, DPI, macros, firmware, driver, cleaning,
    /// warranty, troubleshooting) представлены ключевыми подстроками
    /// в `topic`/`q`/`a`.
    #[test]
    fn content_coverage_gate() {
        let advice = load_all().expect("база валидна");
        for device in COVERAGE_DEVICES {
            let entry = advice
                .iter()
                .find(|a| a.device == *device)
                .unwrap_or_else(|| panic!("файл `{device}.json` существует"));
            assert!(
                entry.items.len() >= MIN_ITEMS_PER_DEVICE,
                "`{device}`: меньше {MIN_ITEMS_PER_DEVICE} ответов ({})",
                entry.items.len()
            );
            let blob = entry
                .items
                .iter()
                .map(|i| format!("{} {} {}", i.topic, i.q, i.a))
                .collect::<Vec<_>>()
                .join(" ")
                .to_lowercase();
            for (topic, needles) in COVERAGE_TOPICS {
                assert!(
                    needles.iter().any(|n| blob.contains(n)),
                    "`{device}`: тема `{topic}` не покрыта контентом"
                );
            }
        }
    }
}
