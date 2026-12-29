//! Поиск по базе советов: по устройству (`vid:pid`, алиас) и
//! подстроке в тексте ответов. Сеть не используется.

use crate::validate::Advice;

/// Одно совпадение: имя файла и сумма метчей.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Match {
    /// Slug устройства (имя файла советов).
    pub device: String,
    /// Все ключи совпадения файла.
    pub matches: Vec<String>,
    /// Совпавшие подстроки в `q`/`a`/`topic`.
    pub hits: Vec<String>,
}

/// Ищет файлы по устройству или `vid:pid`: точное совпадение
/// `device` или любого ключа `matches` (без учёта регистра).
///
/// # Errors
///
/// Никогда.
#[must_use]
pub fn by_device<'a>(base: &'a [Advice], query: &str) -> Vec<&'a Advice> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return Vec::new();
    }
    base.iter()
        .filter(|advice| {
            advice.device.to_lowercase() == query
                || advice.matches.iter().any(|key| key.to_lowercase() == query)
        })
        .collect()
}

/// Ищет подстроку в `topic`/`q`/`a` по всему корпусу (без учёта
/// регистра); возвращает совпавшие файлы и подстроки.
///
/// # Errors
///
/// Никогда.
#[must_use]
pub fn by_substring<'a>(base: &'a [Advice], needle: &str) -> Vec<(&'a Advice, Vec<String>)> {
    let needle = needle.trim().to_lowercase();
    if needle.is_empty() {
        return Vec::new();
    }
    base.iter()
        .filter_map(|advice| {
            let hits: Vec<String> = advice
                .items
                .iter()
                .filter(|item| {
                    item.topic.to_lowercase().contains(&needle)
                        || item.q.to_lowercase().contains(&needle)
                        || item.a.to_lowercase().contains(&needle)
                })
                .flat_map(|item| {
                    [item.topic.clone(), item.q.clone(), item.a.clone()]
                        .into_iter()
                        .filter(|text| text.to_lowercase().contains(&needle))
                        .collect::<Vec<String>>()
                })
                .collect();
            if hits.is_empty() {
                None
            } else {
                Some((advice, hits))
            }
        })
        .collect()
}

/// Совпадение по устройству + подстроке в одном проходе.
#[must_use]
pub fn search(base: &[Advice], query: &str) -> Vec<Match> {
    let devices = by_device(base, query);
    if !devices.is_empty() {
        return devices
            .into_iter()
            .map(|advice| Match {
                device: advice.device.clone(),
                matches: advice.matches.clone(),
                hits: Vec::new(),
            })
            .collect();
    }
    by_substring(base, query)
        .into_iter()
        .map(|(advice, hits)| Match {
            device: advice.device.clone(),
            matches: advice.matches.clone(),
            hits,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::validate::AdviceItem;

    fn base() -> Vec<Advice> {
        vec![
            Advice {
                device: "g502x".into(),
                matches: vec!["g502x".into(), "046d:c547".into()],
                items: vec![AdviceItem {
                    topic: "Wheel".into(),
                    q: "Как сменить DPI?".into(),
                    a: "Через фичу 0x2202.".into(),
                    steps: vec![],
                    source: "docs".into(),
                    updated: "2026-12-29".into(),
                }],
            },
            Advice {
                device: "g710".into(),
                matches: vec!["g710".into()],
                items: vec![AdviceItem {
                    topic: "Smart shift".into(),
                    q: "Как настроить колесо?".into(),
                    a: "Меняется в приложении.".into(),
                    steps: vec![],
                    source: "docs".into(),
                    updated: "2026-12-29".into(),
                }],
            },
        ]
    }

    #[test]
    fn by_device_matches_device_and_alias() {
        assert_eq!(by_device(&base(), "g502x").len(), 1);
        assert_eq!(by_device(&base(), "G502X").len(), 1);
        assert_eq!(by_device(&base(), "046d:c547").len(), 1);
        assert_eq!(by_device(&base(), "046D:C547").len(), 1);
        assert!(by_device(&base(), "zzz").is_empty());
        assert!(by_device(&base(), "").is_empty());
    }

    #[test]
    fn by_substring_matches_text() {
        let fixture = base();
        let hits = by_substring(&fixture, "dpi");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].0.device, "g502x");
        // Совпало в вопросе и теме.
        assert!(hits[0].1.iter().any(|h| h.contains("DPI")));
        // Пустая подстрока не матчит ничего.
        assert!(by_substring(&fixture, "").is_empty());
        assert!(by_substring(&fixture, "нет-такого").is_empty());
    }

    #[test]
    fn search_prefers_device_then_substring() {
        let m = search(&base(), "046d:c547");
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].device, "g502x");
        assert!(m[0].hits.is_empty());

        let m = search(&base(), "колесо");
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].device, "g710");
        assert!(!m[0].hits.is_empty());
    }
}
