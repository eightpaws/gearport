//! Валидация базы советов: каждый ответ обязан иметь `source` и
//! `updated` (дата `ГГГГ-ММ-ДД`), тема/вопрос/текст непустые, `matches`
//! - уникальный набор в нижнем регистре. Сеть не используется.

use serde::{Deserialize, Serialize};

/// Ответ на вопрос: тема, вопрос, ответ, шаги, источник и дата.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdviceItem {
    /// Тема блока (короткая строка).
    pub topic: String,
    /// Вопрос (что спрашивают).
    pub q: String,
    /// Ответ (текст).
    pub a: String,
    /// Шаги (список строк).
    pub steps: Vec<String>,
    /// Источник - файл в репозитории, URL или документация (обязателен).
    #[serde(default)]
    pub source: String,
    /// Дата обновления в формате `ГГГГ-ММ-ДД` (обязательна).
    #[serde(default)]
    pub updated: String,
}

/// Один файл советов: устройство, ключи совпадения, ответы.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Advice {
    /// Slug устройства (`g502x`, `g710`, …).
    pub device: String,
    /// Ключи совпадения: алиасы и `vid:pid` (нижний регистр).
    pub matches: Vec<String>,
    /// Ответы.
    pub items: Vec<AdviceItem>,
}

/// Ошибка валидации: файл/устройство и причина.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdviceError {
    /// Slug устройства (или файла).
    pub device: String,
    /// Причина отказа.
    pub reason: String,
    /// Позиция (например, `items[2]`).
    pub location: Option<String>,
}

impl AdviceError {
    fn new(device: &str, reason: impl Into<String>) -> Self {
        Self {
            device: device.to_string(),
            reason: reason.into(),
            location: None,
        }
    }
    fn at(mut self, location: impl Into<String>) -> Self {
        self.location = Some(location.into());
        self
    }
}

impl std::fmt::Display for AdviceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.location {
            Some(location) => write!(f, "[{}/{}]: {}", self.device, location, self.reason),
            None => write!(f, "[{}] {}", self.device, self.reason),
        }
    }
}

impl std::error::Error for AdviceError {}

/// Проверяет[`Advice`]: непустые `device`/`matches`/`items`; `topic`,
/// `q`, `a`, `source` - непустые; `updated` - `ГГГГ-ММ-ДД`; `matches`
/// - без дублей и в нижнем регистре.
///
/// # Errors
///
/// Возвращает [`AdviceError`] при первом нарушении; без сети и
/// побочных эффектов.
pub fn validate(advice: &Advice) -> Result<(), AdviceError> {
    let device = advice.device.clone();

    if advice.device.trim().is_empty() {
        return Err(AdviceError::new(
            &advice.device,
            "устройство (`device`) - пустое",
        ));
    }
    if advice.device != advice.device.to_lowercase() || !is_slug(&advice.device) {
        return Err(AdviceError::new(
            &device,
            format!(
                "устройство `{}`: слаг - нижний регистр и `[a-z0-9-]`, без пробелов",
                advice.device
            ),
        ));
    }
    if advice.matches.is_empty() {
        return Err(AdviceError::new(
            &device,
            "нет ни одного ключа совпадения (`matches`)",
        ));
    }
    for (index, key) in advice.matches.iter().enumerate() {
        if key.trim().is_empty() {
            return Err(AdviceError::new(&device, "ключ совпадения - пустой")
                .at(format!("matches[{index}]")));
        }
        if key != &key.to_lowercase() || !is_key(key) {
            return Err(AdviceError::new(
                &device,
                format!("ключ совпадения `{key}`: нижний регистр, допустимы `[a-z0-9:/_-]`"),
            )
            .at(format!("matches[{index}]")));
        }
    }
    if let Some(duplicate) = advice_matches_duplicate(&advice.matches) {
        return Err(AdviceError::new(
            &device,
            format!("ключ совпадения `{duplicate}` повторяется"),
        ));
    }
    if advice.items.is_empty() {
        return Err(AdviceError::new(&device, "нет ни одного ответа (`items`)"));
    }
    for (index, item) in advice.items.iter().enumerate() {
        let location = format!("items[{index}]");
        for (name, value) in [
            ("topic", &item.topic),
            ("q", &item.q),
            ("a", &item.a),
            ("source", &item.source),
            ("updated", &item.updated),
        ] {
            if value.trim().is_empty() {
                return Err(AdviceError::new(
                    &device,
                    format!("поле `{name}` - пустое, обязательно"),
                )
                .at(location.clone()));
            }
        }
        if !is_date(&item.updated) {
            return Err(AdviceError::new(
                &device,
                format!("поле `updated`: `{}` - не дата `ГГГГ-ММ-ДД`", item.updated),
            )
            .at(location.clone()));
        }
    }
    Ok(())
}

/// Ключи `matches` без дублей.
fn advice_matches_duplicate(matches: &[String]) -> Option<String> {
    let mut seen = std::collections::HashSet::new();
    for key in matches {
        if !seen.insert(key.clone()) {
            return Some(key.clone());
        }
    }
    None
}

/// Слаг `device`: `[a-z0-9-]`, длина > 0.
fn is_slug(value: &str) -> bool {
    !value.is_empty()
        && value
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-')
}

/// Ключ `matches`: `[a-z0-9:/_-]` (`:` для `vid:pid`, `_` и `/` -
/// допустимые символы алиасов).
fn is_key(value: &str) -> bool {
    !value.is_empty()
        && value.chars().all(|ch| {
            ch.is_ascii_lowercase() || ch.is_ascii_digit() || matches!(ch, '-' | '_' | ':' | '/')
        })
}

/// Дата `ГГГГ-ММ-ДД`, 0001..9999; високосные годы - по правилу.
fn is_date(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return false;
    }
    let year = &bytes[0..4];
    let month = &bytes[5..7];
    let day = &bytes[8..10];
    if year.is_empty()
        || !year.iter().all(u8::is_ascii_digit)
        || !month.iter().all(u8::is_ascii_digit)
        || !day.iter().all(u8::is_ascii_digit)
    {
        return false;
    }
    let year: u32 = value[0..4].parse().unwrap_or(0);
    let month: u32 = value[5..7].parse().unwrap_or(0);
    let day: u32 = value[8..10].parse().unwrap_or(0);
    if year == 0 || month == 0 || month > 12 || day == 0 {
        return false;
    }
    let leap = year.is_multiple_of(400) || (year % 4 == 0 && year % 100 != 0);
    let max_day = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if leap => 29,
        _ => 28,
    };
    day <= max_day
}

#[cfg(test)]
mod tests {
    use super::*;

    fn advice() -> Advice {
        Advice {
            device: "g502x".into(),
            matches: vec!["g502x".into(), "046d:c547".into()],
            items: vec![AdviceItem {
                topic: "DPI".into(),
                q: "Вопрос?".into(),
                a: "Ответ.".into(),
                steps: vec!["шаг".into()],
                source: "docs/DEVELOPMENT.md".into(),
                updated: "2026-12-29".into(),
            }],
        }
    }

    #[test]
    fn advice_validates_ok() {
        validate(&advice()).expect("валидный набор проходит");
    }

    #[test]
    fn advice_rejects_empty_source() {
        let mut a = advice();
        a.items[0].source = "  ".into();
        let error = validate(&a).expect_err("пустой `source` - ошибка");
        assert_eq!(error.device, "g502x");
        assert_eq!(error.location.as_deref(), Some("items[0]"));
        assert!(error.to_string().contains("source"));
    }

    #[test]
    fn advice_rejects_empty_updated() {
        let mut a = advice();
        a.items[0].updated = String::new();
        assert!(validate(&a).is_err(), "пустой `updated` - ошибка");
    }

    #[test]
    fn advice_rejects_bad_date() {
        for bad in [
            "2026-13-01",
            "2026-02-30",
            "2026-29-01",
            "2026-12-1",
            "26-12-29",
            "2026/12/29",
            "2026-12-32",
            "2026-00-10",
        ] {
            let mut a = advice();
            a.items[0].updated = bad.into();
            assert!(validate(&a).is_err(), "`{bad}` - не дата");
        }
        // 29 февраля - високосный год.
        let mut a = advice();
        a.items[0].updated = "2024-02-29".into();
        validate(&a).expect("2024 - високосный");
        // 29 февраля - не високосный.
        let mut a = advice();
        a.items[0].updated = "2023-02-29".into();
        assert!(validate(&a).is_err());
    }

    #[test]
    fn advice_rejects_empty_topic_q_a() {
        for field in ["topic", "q", "a"] {
            let mut a = advice();
            match field {
                "topic" => a.items[0].topic = " ".into(),
                "q" => a.items[0].q = String::new(),
                _ => a.items[0].a = String::new(),
            }
            assert!(validate(&a).is_err(), "пустой `{field}` - ошибка");
        }
    }

    #[test]
    fn advice_rejects_empty_matches_and_device() {
        let mut a = advice();
        a.matches.clear();
        assert!(validate(&a).is_err(), "пустой `matches` - ошибка");
        let mut a = advice();
        a.device = "G502X".into();
        assert!(validate(&a).is_err(), "слаг - нижний регистр");
    }

    #[test]
    fn advice_rejects_duplicate_match_keys() {
        let mut a = advice();
        a.matches.push(a.matches[0].clone());
        assert!(validate(&a).is_err(), "дубли `matches` - ошибка");
    }

    #[test]
    fn advice_rejects_uppercase_match_key() {
        let mut a = advice();
        a.matches.push("046D:C547".into());
        assert!(validate(&a).is_err(), "`matches` - нижний регистр");
    }

    /// Регрессия M6: реализация `is_key` и текст ошибки согласованы -
    /// допустимы `[a-z0-9:/_-]` (`_` и `/` - символы алиасов).
    #[test]
    fn is_key_charset_matches_the_error_message() {
        for good in ["a_b", "a/b", "046d:c547", "g502-x"] {
            assert!(is_key(good), "`{good}` - допустимый ключ");
        }
        for bad in ["A", "a b", "a+b", "a.b", ""] {
            assert!(!is_key(bad), "`{bad}` - не ключ");
        }
        // Ключ с `_` и `/` проходит валидацию.
        let mut a = advice();
        a.matches.push("alias/1_x".into());
        validate(&a).expect("`alias/1_x` - валидный ключ");
        // Текст ошибки называет реальный алфавит.
        let mut a = advice();
        a.matches.push("Bad".into());
        let error = validate(&a).expect_err("верхний регистр - ошибка");
        assert!(
            error.to_string().contains("[a-z0-9:/_-]"),
            "в ошибке нет алфавита: {error}"
        );
    }

    #[test]
    fn is_date_accepts_common_dates() {
        assert!(is_date("2026-12-29"));
        assert!(is_date("2024-02-29"));
        assert!(!is_date("2023-02-29"));
        assert!(!is_date("2026-1-29"));
    }
}
