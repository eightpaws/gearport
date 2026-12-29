//! Поиск по базе советов: по устройству (`vid:pid`, алиас), словам
//! запроса и подстроке в тексте ответов. Сеть не используется.

use crate::validate::{Advice, AdviceItem};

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

/// Разбивает `query` на слова в нижнем регистре, отбрасывая пробелы.
/// Пустые запросы дают пустой список.
#[must_use]
pub fn split_words(query: &str) -> Vec<String> {
    query
        .split_whitespace()
        .map(str::to_lowercase)
        .filter(|word| !word.is_empty())
        .collect()
}

/// Встречаются ли в `item` (`topic`/`q`/`a`, без учёта регистра) все
/// `words`. Владелец предиката «пункт содержит все слова»: его используют
/// `by_words` (на уровне файла) и CLI (на уровне пункта).
#[must_use]
pub fn item_has_words(item: &AdviceItem, words: &[String]) -> bool {
    let haystack = item_blob(item);
    words.iter().all(|word| haystack.contains(word.as_str()))
}

/// Ищет файлы по словам запроса: файл проходит, когда в его `topic`/`q`/`a`
/// встречается **каждое** слово запроса (без учёта регистра) хотя бы в одном
/// и том же пункте. Пустые слова и пробелы игнорируются; пустой запрос не
/// матчит ничего. Возвращает [`Match`] с ключами файла и списком слов,
/// которые реально нашлись в этом файле (для отчёта о совпадениях).
///
/// # Errors
///
/// Никогда.
#[must_use]
pub fn by_words(base: &[Advice], query: &str) -> Vec<Match> {
    let words = split_words(query);
    if words.is_empty() {
        return Vec::new();
    }
    base.iter()
        .filter_map(|advice| {
            // Файл проходит, если есть пункт, где встречаются все слова.
            let has_all_words = advice.items.iter().any(|item| item_has_words(item, &words));
            if !has_all_words {
                return None;
            }
            // Слова, которые действительно встретились в файле.
            let file_blob = advice
                .items
                .iter()
                .map(item_blob)
                .collect::<Vec<String>>()
                .join(" ");
            let hits: Vec<String> = words
                .iter()
                .filter(|word| file_blob.contains(word.as_str()))
                .cloned()
                .collect();
            Some(Match {
                device: advice.device.clone(),
                matches: advice.matches.clone(),
                hits,
            })
        })
        .collect()
}

/// Нижний регистр `topic`/`q`/`a` пункта - поле поиска по словам.
fn item_blob(item: &AdviceItem) -> String {
    format!(
        "{} {} {}",
        item.topic.to_lowercase(),
        item.q.to_lowercase(),
        item.a.to_lowercase()
    )
}

/// Совпадение по устройству + словам + подстроке в одном проходе.
///
/// Порядок как в CLI `advice`: точное совпадение (устройство/алиас/
/// `vid:pid`), затем [`by_words`] (все слова запроса в одном пункте),
/// затем [`by_substring`] по всему корпусу.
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
    // M9: мультисловный запрос раньше искал целиком подстроку и терял
    // запросы вроде "сменить dpi"; слово-поиск делает семантику
    // одинаковой у GUI и CLI.
    let words = by_words(base, query);
    if !words.is_empty() {
        return words;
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
    fn search_prefers_device_then_words_then_substring() {
        let m = search(&base(), "046d:c547");
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].device, "g502x");
        assert!(m[0].hits.is_empty());

        let m = search(&base(), "колесо");
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].device, "g710");
        assert!(!m[0].hits.is_empty());
    }

    /// Регрессия M9: мультисловный запрос обрабатывается как в CLI
    /// `advice` - все слова в одном пункте (подстрока фразы не
    /// требуется), так что инспектор и терминал согласованы.
    #[test]
    fn search_multiword_matches_like_cli() {
        let m = search(&base(), "сменить dpi");
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].device, "g502x");
        assert_eq!(m[0].hits, vec!["сменить", "dpi"]);
        // Слова, не встречющиеся в одном пункте, не проходят.
        assert!(search(&base(), "сменить колесо").is_empty());
    }

    #[test]
    fn by_words_requires_every_word_in_one_item() {
        // Оба слова в одном пункте g502x -> файл проходит, hits - слова.
        let m = by_words(&base(), "сменить dpi");
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].device, "g502x");
        assert_eq!(m[0].matches, vec!["g502x", "046d:c547"]);
        assert_eq!(m[0].hits, vec!["сменить", "dpi"]);

        // Одно слово работает как подстрока по topic/q/a.
        let m = by_words(&base(), "колесо");
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].device, "g710");

        // Ни одного: "dpi" есть в g502x, "колесо" - в g710, но ни один
        // пункт не содержит оба слова.
        assert!(by_words(&base(), "dpi колесо").is_empty());

        // Регистр и лишние пробелы не важны.
        assert_eq!(by_words(&base(), "  СМЕНИТЬ   DPI ").len(), 1);

        // Пустой запрос / только пробелы - пусто.
        assert!(by_words(&base(), "").is_empty());
        assert!(by_words(&base(), "   ").is_empty());
    }
}
