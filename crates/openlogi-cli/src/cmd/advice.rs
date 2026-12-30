//! `gearport advice <device|vid:pid|слова> [--topic T] [--json]` - ответы
//! на частые вопросы по устройствам из вкомпилированной базы
//! `gearport-advice` (AC3): данные в репозитории, валидация на каждый
//! ответ, без сети. Приватные значения маскируются по той же схеме
//! [`SerialPolicy`], что `mic` и `devices`: по умолчанию скрыты,
//! `--include-private` и `--redact-serial` - явные choices.

use std::fmt::Write as _;

use anyhow::{Result, anyhow};
use clap::Args;
use gearport_advice::search::Match;

/// Справочник по устройствам: ответы на частые вопросы из базы в
/// репозитории (`gearport-advice`).
///
/// Запрос - имя устройства (`g502x`, `g710`, `c547`, `c310`, `mic-c310`,
/// `common`), USB-пара `vid:pid` (например, `046d:c547`) или одно/несколько
/// слов вопроса/ответа. Поиск по словам: файл проходит, когда в одном
/// пункте встречаются все слова запроса (ближе к точному совпадению),
/// иначе - подстрока по `topic`/`q`/`a`.
///
/// `--topic <тема>` сужает выдачу до пунктов с этой темой (регистр не
/// важен, подстрока): `gearport advice g502x --topic battery`, либо без
/// запроса - `gearport advice --topic battery` по всей базе.
///
/// Примеры:
///   gearport advice g502x
///   gearport advice 046d:c547 --json
///   gearport advice "изменить dpi"
///   gearport advice g502x --topic battery
///
/// (`help` - видимый алиас команды.)
#[derive(Debug, Args)]
pub struct AdviceArgs {
    /// Имя устройства (`g502x`, `g710`, `c547`, `c310`, `mic-c310`,
    /// `common`), USB-пара `vid:pid` (например, `046d:c547`) или слова
    /// вопроса/ответа для поиска.
    pub query: Option<String>,
    /// Оставить только советы с этой темой (регистр не важен, подстрока):
    /// `battery`, `dpi`, `pairing`, `connection`, `troubleshooting`, ...
    #[arg(long, value_name = "TOPIC")]
    pub topic: Option<String>,
    /// Print the matched advice as a stable JSON document.
    #[arg(long)]
    pub json: bool,
    /// Print private values as they are. Diagnostics only; off by
    /// default.
    #[arg(long, conflicts_with = "redact_serial")]
    pub include_private: bool,
    /// Replace private values with `<redacted>` instead of hiding them,
    /// so a reader can tell "withheld" from "absent". The advice base
    /// carries no per-device private values, so the output is identical
    /// to the default; the flag exists to mirror the `mic`/`devices`
    /// contract.
    #[arg(long)]
    pub redact_serial: bool,
}

impl AdviceArgs {
    /// Privacy choices for the emitted document, mirroring `mic` and
    /// `devices`: the base itself carries no per-device private values
    /// (aliases and `vid:pid` are public identifiers), but the document
    /// reports the choice so consumers can rely on one stable contract.
    #[must_use]
    pub fn private_suppressed(&self) -> bool {
        !self.include_private
    }
}

/// The `schema_version` of the stable JSON document this command emits.
///
/// 2 - переименованы поля `q`/`a` в `question`/`answer`, добавлены `query`,
/// `matched_devices`, `topic_filter` ( увидеть, чем и по какой теме выдача).
const SCHEMA_VERSION: u32 = 2;

/// One rendered advice item: the matched device plus the question,
/// answer, steps, provenance and the search context.
#[derive(Debug, serde::Serialize)]
pub struct AdviceItem {
    /// Slug устройства-файла (`g502x`, `g710`, ...).
    device: String,
    /// Ключи совпадения файла (алиасы и `vid:pid`).
    matches: Vec<String>,
    /// Тема блока.
    topic: String,
    /// Вопрос (бывшее поле `q`).
    question: String,
    /// Ответ (бывшее поле `a`).
    answer: String,
    /// Шаги (список строк).
    steps: Vec<String>,
    /// Источник ответа.
    source: String,
    /// Дата обновления `ГГГГ-ММ-ДД`.
    updated: String,
    /// Слова запроса, найденные в пункте (пусто при совпадении по
    /// устройству/теме).
    hits: Vec<String>,
}

/// JSON-корень вывода: стабильный документ в духе `mic list --json`
/// (`schema_version`, `count`, `private_suppressed`, ...), с эхом запроса,
/// темы и затронутых устройств, чтобы потребитель знал, чем выдано.
#[derive(Debug, serde::Serialize)]
pub struct AdviceOutput {
    /// Версия схемы документа (отправная точка для потребителя).
    schema_version: u32,
    /// Исходный запрос (или `null`, если выдача только по теме).
    query: Option<String>,
    /// Число выданных пунктов.
    count: usize,
    /// Затронутые устройства (слаг файла), без дублей: по фактически
    /// выданным пунктам - файл, у которого фильтр оставил ни одного
    /// пункта, здесь не появляется.
    matched_devices: Vec<String>,
    /// Скрыты ли приватные значения (контракт [`SerialPolicy`]).
    private_suppressed: bool,
    /// Активный `--topic` (или `null`, если фильтр не задан).
    topic_filter: Option<String>,
    /// Пункты выдачи.
    items: Vec<AdviceItem>,
}

/// Loads the embedded advice base, matches the query, and renders either
/// text or the stable JSON document.
///
/// # Errors
///
/// Propagates a load/validation failure from `gearport-advice`, or
/// reports "no advice found" for a query with no match.
pub fn run(args: &AdviceArgs) -> Result<()> {
    let output = advise(&gearport_advice::load_all()?, args)?;
    let rendered = if args.json {
        serde_json::to_string_pretty(&output)?
    } else {
        render_text(&output)
    };
    println!("{rendered}");
    Ok(())
}

/// Loads, matches and projects the query into [`AdviceOutput`].
///
/// Порядок матчинга: точное совпадение по устройству/алиасу/`vid:pid`,
/// затем слово-поиск (`by_words`: все слова в одном пункте), затем
/// `--topic` сужает выдачу. Пустой запрос допустим, если задан `--topic`.
///
/// # Errors
///
/// Propagates a load/validation failure from `gearport-advice`, или
/// "нет советов" для запроса без совпадений или темы без пунктов.
pub fn advise(
    base: &[gearport_advice::validate::Advice],
    args: &AdviceArgs,
) -> Result<AdviceOutput> {
    let query = args.query.as_deref().map_or("", str::trim);
    let topic = args
        .topic
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty());
    if query.is_empty() && topic.is_none() {
        return Err(anyhow!(
            "укажите запрос - имя устройства (`g502x`, `g710`, `c547`, `c310`, \
             `mic-c310`, `common`), USB-пару `vid:pid` или слова вопроса/ответа - \
             или `--topic <тема>`"
        ));
    }

    // Файлы-кандидаты: пустой запрос + тема -> весь корпус; иначе точное
    // совпадение по устройству/алиасу/`vid:pid`, затем слово-поиск.
    // Слово-поиск печатает только пункты, где встречаются все слова.
    let words = gearport_advice::search::split_words(query);
    let mut word_search = false;
    let selections: Vec<Match> = if query.is_empty() {
        base.iter()
            .map(|advice| Match {
                device: advice.device.clone(),
                matches: advice.matches.clone(),
                hits: Vec::new(),
            })
            .collect()
    } else {
        let devices = gearport_advice::search::by_device(base, query);
        if devices.is_empty() {
            word_search = true;
            gearport_advice::search::by_words(base, query)
        } else {
            devices
                .into_iter()
                .map(|advice| Match {
                    device: advice.device.clone(),
                    matches: advice.matches.clone(),
                    hits: Vec::new(),
                })
                .collect()
        }
    };

    if selections.is_empty() {
        return Err(no_advice_error(query, topic));
    }

    let topic_needle = topic.map(str::to_lowercase);
    let mut items = Vec::new();
    for selection in &selections {
        let file = advice_file(base, &selection.device)?;
        for item in &file.items {
            // Слово-поиск: пункт обязан нести все слова запроса.
            if word_search && !gearport_advice::search::item_has_words(item, &words) {
                continue;
            }
            if let Some(needle) = &topic_needle
                && !item.topic.to_lowercase().contains(needle)
            {
                continue;
            }
            // Для слово-поиска `hits` - слова, найденные в самом пункте;
            // иначе - хвост совпадения файла (пусто для устройства/темы).
            let hits = if word_search {
                let blob = format!("{} {} {}", item.topic, item.q, item.a).to_lowercase();
                words
                    .iter()
                    .filter(|w| blob.contains(w.as_str()))
                    .cloned()
                    .collect()
            } else {
                selection.hits.clone()
            };
            items.push(AdviceItem {
                device: file.device.clone(),
                matches: selection.matches.clone(),
                topic: item.topic.clone(),
                question: item.q.clone(),
                answer: item.a.clone(),
                steps: item.steps.clone(),
                source: item.source.clone(),
                updated: item.updated.clone(),
                hits,
            });
        }
    }

    if items.is_empty() {
        return Err(no_advice_error(query, topic));
    }

    // M1: устройства - только те, чьи пункты попадают в выдачу; `--topic`
    // и фильтр слов не завышают `matched_devices`.
    let matched_devices = distinct_devices(&items);

    Ok(AdviceOutput {
        schema_version: SCHEMA_VERSION,
        query: (!query.is_empty()).then(|| query.to_string()),
        count: items.len(),
        matched_devices,
        private_suppressed: args.private_suppressed(),
        topic_filter: topic.map(str::to_string),
        items,
    })
}

/// Текст ошибки "нет советов" с подсказкой запроса и темы. Пустой
/// запрос не даёт фрагмент "по ``".
fn no_advice_error(query: &str, topic: Option<&str>) -> anyhow::Error {
    let query_part = if query.is_empty() {
        String::new()
    } else {
        format!(" по `{query}`")
    };
    let topic_part = match topic {
        Some(t) => format!(" по теме `{t}`"),
        None => String::new(),
    };
    anyhow!(
        "нет советов{query_part}{topic_part}: укажите имя устройства \
         (`g502x`, `g710`, `c547`, `c310`, `mic-c310`, `common`), USB-пару \
         `vid:pid` или слова вопроса/ответа"
    )
}

/// Уникальные слаги устройств из фактически выданных пунктов, в порядке
/// появления.
fn distinct_devices(items: &[AdviceItem]) -> Vec<String> {
    let mut devices: Vec<String> = Vec::new();
    for item in items {
        if !devices.iter().any(|d| d == &item.device) {
            devices.push(item.device.clone());
        }
    }
    devices
}

/// Text rendering of [`AdviceOutput`], grouped per device.
fn render_text(output: &AdviceOutput) -> String {
    let mut out = String::new();
    let mut printed_device: Option<&str> = None;
    for item in &output.items {
        if printed_device != Some(item.device.as_str()) {
            let _ = writeln!(out, "== {} ==", item.device);
            printed_device = Some(&item.device);
        }
        let _ = writeln!(out, "[{}] {}", item.topic, item.question);
        let _ = writeln!(out, "{}", item.answer);
        for step in &item.steps {
            let _ = writeln!(out, "  - {step}");
        }
        let _ = writeln!(
            out,
            "  (источник: {}; обновлено {})",
            item.source, item.updated
        );
        if !item.hits.is_empty() {
            let _ = writeln!(out, "  (совпадения: {})", item.hits.join(", "));
        }
    }
    out.trim_end().to_string()
}

/// Finds the single loaded file for a device slug.
fn advice_file<'a>(
    base: &'a [gearport_advice::validate::Advice],
    device: &str,
) -> Result<&'a gearport_advice::validate::Advice> {
    base.iter()
        .find(|a| a.device == device)
        .ok_or_else(|| anyhow!("отсутствует файл советов `{device}` в базе"))
}

#[cfg(test)]
mod tests {
    use super::super::Command;
    use super::*;
    use clap::Parser;

    /// Локальный корень `Command` для разбора: имя бинаря
    /// (`gearport` в живой жизни) + поддерево. `disable_help_subcommand`
    /// - как в живом `Cli` (`lib.rs`).
    #[derive(Debug, Parser)]
    #[command(name = "gearport", disable_help_subcommand = true)]
    struct Cli {
        #[command(subcommand)]
        cmd: Command,
    }

    /// Разбирает аргументы `advice` и возвращает `AdviceArgs`.
    fn parse_advice(parts: &[&str]) -> AdviceArgs {
        let argv: Vec<&str> = std::iter::once("gearport")
            .chain(std::iter::once("advice"))
            .chain(parts.iter().copied())
            .collect();
        match Cli::try_parse_from(argv)
            .expect("аргументы `advice` разбираются")
            .cmd
        {
            Command::Advice(parsed) => parsed,
            other => panic!("ожидался `advice`, получен {other:?}"),
        }
    }

    /// Собирает `AdviceArgs` для чистого вызова `advise`.
    fn args(query: Option<&str>, topic: Option<&str>) -> AdviceArgs {
        AdviceArgs {
            query: query.map(str::to_string),
            topic: topic.map(str::to_string),
            json: false,
            include_private: false,
            redact_serial: false,
        }
    }

    /// Подкоманда разбирается: запрос + `--json`.
    #[test]
    fn advice_subcommand_parses_query_and_json() {
        let args = parse_advice(&["g502x", "--json"]);
        assert_eq!(args.query.as_deref(), Some("g502x"));
        assert!(args.json);
    }

    /// Базовый запрос: только устройство.
    #[test]
    fn advice_subcommand_parses_device_only() {
        let args = parse_advice(&["g710"]);
        assert_eq!(args.query.as_deref(), Some("g710"));
        assert_eq!(args.topic, None);
        assert!(!args.json);
    }

    /// `--topic` разбирается вместе с запросом и без него.
    #[test]
    fn advice_subcommand_parses_topic_filter() {
        let args = parse_advice(&["g502x", "--topic", "battery"]);
        assert_eq!(args.query.as_deref(), Some("g502x"));
        assert_eq!(args.topic.as_deref(), Some("battery"));

        // Только тема: запрос не задан.
        let args = parse_advice(&["--topic", "dpi"]);
        assert_eq!(args.query, None);
        assert_eq!(args.topic.as_deref(), Some("dpi"));
    }

    /// Приватные флаги взаимоисключающи, как в `mic`/`devices`.
    #[test]
    fn advice_private_flags_are_mutually_exclusive() {
        let conflicting = [
            "gearport",
            "advice",
            "g502x",
            "--include-private",
            "--redact-serial",
        ];
        Cli::try_parse_from(conflicting)
            .expect_err("--include-private и --redact-serial конфликтуют");

        // По умолчанию приватные значения скрыты.
        let plain = ["gearport", "advice", "g502x"];
        let parsed = match Cli::try_parse_from(plain).expect("парсится").cmd {
            Command::Advice(args) => args,
            other => panic!("ожидался `advice`, получен {other:?}"),
        };
        assert!(parsed.private_suppressed());
    }

    /// Поиск по вкомпилированной базе: G502 X по имени и по `vid:pid`.
    #[test]
    fn search_in_embedded_base_finds_g502x() {
        let base = gearport_advice::load_all().expect("база валидна");
        let m = gearport_advice::search::by_device(&base, "g502x");
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].device, "g502x");
        let m = gearport_advice::search::by_device(&base, "046d:409f");
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].device, "g502x");
    }

    /// Все шесть устройств базы находятся по слагу.
    #[test]
    fn search_finds_every_device_in_the_base() {
        let base = gearport_advice::load_all().expect("база валидна");
        for device in ["common", "g502x", "g710", "c547", "c310", "mic-c310"] {
            let m = gearport_advice::search::by_device(&base, device);
            assert_eq!(m.len(), 1, "`{device}` не найдена");
            assert_eq!(m[0].device, device);
        }
    }

    /// Вывод совпадает с базой: у каждого устройства `count` равен числу
    /// пунктов файла и не меньше 20 (гейт контента 0.3).
    #[test]
    fn advice_count_matches_the_base_for_every_device() {
        let base = gearport_advice::load_all().expect("база валидна");
        for device in ["common", "g502x", "g710", "c547", "c310", "mic-c310"] {
            let file = base.iter().find(|a| a.device == device).expect("файл есть");
            let output = advise(&base, &args(Some(device), None)).expect("запрос находится");
            assert_eq!(
                output.count,
                file.items.len(),
                "`{device}`: count не совпадает с базой"
            );
            assert!(output.count >= 20, "`{device}`: меньше 20 пунктов");
            assert_eq!(output.matched_devices, vec![device.to_string()]);
            assert_eq!(
                output.items.iter().filter(|i| i.device == device).count(),
                file.items.len()
            );
        }
    }

    /// Слово-поиск: только пункты, где встречаются все слова запроса.
    #[test]
    fn word_search_matches_items_containing_all_words() {
        let base = gearport_advice::load_all().expect("база валидна");
        // "изменить" + "dpi" встречаются вместе в одном пункте g502x.
        let output = advise(&base, &args(Some("изменить dpi"), None)).expect("запрос находится");
        assert_eq!(output.count, 1, "один пункт с обоими словами");
        assert_eq!(output.items[0].device, "g502x");
        assert_eq!(output.items[0].topic, "DPI");
        assert_eq!(output.items[0].hits, vec!["изменить", "dpi"]);
        // Одно слово - только пункты с ним (не весь файл).
        let one = advise(&base, &args(Some("dpi"), None)).expect("запрос находится");
        assert!(
            one.items
                .iter()
                .all(|i| i.question.to_lowercase().contains("dpi")
                    || i.answer.to_lowercase().contains("dpi")
                    || i.topic.to_lowercase().contains("dpi"))
        );
        // Хвост по словам не проходит (нет общего пункта).
        advise(&base, &args(Some("несуществующий-слово"), None))
            .expect_err("несуществующее слово не находится");
    }

    /// `--topic` сужает выдачу до указанной темы.
    #[test]
    fn topic_filter_keeps_only_matching_topics() {
        let base = gearport_advice::load_all().expect("база валидна");
        let output =
            advise(&base, &args(Some("g502x"), Some("battery"))).expect("запрос находится");
        assert!(
            output
                .items
                .iter()
                .all(|i| i.topic.to_lowercase().contains("battery"))
        );
        assert_eq!(output.topic_filter.as_deref(), Some("battery"));

        // Тема без запроса - по всей базе.
        let all = advise(&base, &args(None, Some("dpi"))).expect("запрос находится");
        assert!(
            all.items
                .iter()
                .all(|i| i.topic.to_lowercase().contains("dpi"))
        );
        assert!(all.matched_devices.len() > 1);
    }

    /// JSON-документ: стабильные ключи, `count` равен числу пунктов,
    /// маскировка и эхо запроса/темы отражены.
    #[test]
    fn json_output_is_a_stable_document() {
        let base = gearport_advice::load_all().expect("база валидна");
        let mut args = args(Some("g710"), None);
        args.json = true;
        let output = advise(&base, &args).expect("запрос находится");
        assert_eq!(output.count, output.items.len());
        assert!(output.private_suppressed);
        assert_eq!(output.schema_version, SCHEMA_VERSION);

        let rendered = serde_json::to_value(&output).expect("сериализуется");
        assert_eq!(rendered["schema_version"], SCHEMA_VERSION);
        assert_eq!(
            rendered["count"],
            rendered["items"].as_array().map_or(0, Vec::len)
        );
        assert_eq!(rendered["private_suppressed"], true);
        assert_eq!(rendered["query"], "g710");
        assert_eq!(rendered["topic_filter"], serde_json::Value::Null);
        assert_eq!(rendered["matched_devices"][0], "g710");
        let first = &rendered["items"][0];
        for key in [
            "device", "matches", "topic", "question", "answer", "steps", "source", "updated",
            "hits",
        ] {
            assert!(first.get(key).is_some(), "в JSON-пункте нет `{key}`");
        }
        assert_eq!(first["device"], "g710");
    }

    /// `--include-private` снимает маскировку.
    #[test]
    fn include_private_reveals_private_values() {
        let base = gearport_advice::load_all().expect("база валидна");
        let mut args = args(Some("g502x"), None);
        args.include_private = true;
        let output = advise(&base, &args).expect("запрос находится");
        assert!(!output.private_suppressed);
    }

    /// Регрессия M8: `--redact-serial` - контрактный флаг; у базы советов
    /// нет приватных значений, вывод байт-в-байт равен выводу поумолчанию.
    #[test]
    fn redact_serial_keeps_output_identical() {
        let base = gearport_advice::load_all().expect("база валидна");
        let plain = advise(&base, &args(Some("g710"), None)).expect("запрос находится");
        let mut redacted = args(Some("g710"), None);
        redacted.redact_serial = true;
        let output = advise(&base, &redacted).expect("запрос находится");
        assert!(output.private_suppressed);
        assert_eq!(
            serde_json::to_string(&plain).expect("сериализуется"),
            serde_json::to_string(&output).expect("сериализуется")
        );
    }

    /// Регрессия M1: `matched_devices` содержит только устройства, чьи
    /// пункты реально выданы; `--topic` и фильтр слов не завышают его.
    #[test]
    fn matched_devices_reflect_emitted_items() {
        let base = gearport_advice::load_all().expect("база валидна");
        // Только тема: пункт `Snapshot` есть лишь у c310, остальные файлы
        // в выдаче не участвуют.
        let output = advise(&base, &args(None, Some("snapshot"))).expect("тема находится");
        assert_eq!(output.matched_devices, vec!["c310".to_string()]);
        // Слово + тема: `matched_devices` совпадает с устройствами `items`.
        let output =
            advise(&base, &args(Some("кабел"), Some("battery"))).expect("запрос находится");
        let mut expected: Vec<String> = Vec::new();
        for item in &output.items {
            if !expected.iter().any(|d| d == &item.device) {
                expected.push(item.device.clone());
            }
        }
        assert!(!expected.is_empty(), "кабел+battery что-то выдают");
        assert_eq!(output.matched_devices, expected);
    }

    /// Регрессия M10: при пустом запросе ошибка не печатает "по ``".
    #[test]
    fn empty_query_error_has_no_empty_quotes() {
        let base = gearport_advice::load_all().expect("база валидна");
        let error = advise(&base, &args(None, Some("ззз-темы"))).expect_err("тема пуста - ошибка");
        let text = error.to_string();
        assert!(text.contains("ззз-темы"), "в ошибке нет темы: {text}");
        assert!(!text.contains("``"), "пустые кавычки в ошибке: {text}");
    }

    /// Регрессии M2/M4/M5: ключи `matches` - настоящие ID: `046d:081a`
    /// (файл сам объявляет его гипотезой) и голый `046d` не матчатся,
    /// а `046d:081b`/`046d:c24d` находятся.
    #[test]
    fn match_keys_are_real_device_ids() {
        let base = gearport_advice::load_all().expect("база валидна");
        assert!(gearport_advice::search::by_device(&base, "046d:081a").is_empty());
        assert!(gearport_advice::search::by_device(&base, "046d").is_empty());
        assert_eq!(
            gearport_advice::search::by_device(&base, "046d:081b")[0].device,
            "c310"
        );
        assert_eq!(
            gearport_advice::search::by_device(&base, "046d:c24d")[0].device,
            "g710"
        );
    }

    /// Регрессия M11: советы c310 ссылаются на реальные команды и флаги
    /// CLI: `camera set <control> <value>` вместо `camera <control> <value>`,
    /// `--include-private`/`--redact-serial` вместо `--include-serial`.
    #[test]
    fn advice_data_references_real_cli_surface() {
        Cli::try_parse_from(["gearport", "camera", "set", "zoom", "50"])
            .expect("`camera set` - настоящая подкоманда");
        Cli::try_parse_from(["gearport", "camera", "zoom", "50"])
            .expect_err("`camera zoom` - не подкоманда");
        Cli::try_parse_from(["gearport", "devices", "--include-serial"])
            .expect_err("`--include-serial` не существует");
        for flag in ["--include-private", "--redact-serial"] {
            Cli::try_parse_from(["gearport", "devices", flag]).expect("настоящий флаг");
        }
    }

    /// Пустой запрос - ошибка с подсказкой устройств.
    #[test]
    fn unmatched_query_is_an_error() {
        let base = gearport_advice::load_all().expect("база валидна");
        let error = advise(&base, &args(Some("нет-такого-устройства"), None))
            .expect_err("нет советов - ошибка");
        assert!(error.to_string().contains("нет советов"));
    }

    /// Ни запроса, ни темы - ошибка.
    #[test]
    fn empty_query_and_topic_is_an_error() {
        let base = gearport_advice::load_all().expect("база валидна");
        let error = advise(&base, &args(None, None)).expect_err("пустой запрос - ошибка");
        assert!(error.to_string().contains("укажите запрос"));
    }

    /// Тема без совпадений - ошибка.
    #[test]
    fn unmatched_topic_is_an_error() {
        let base = gearport_advice::load_all().expect("база валидна");
        let error = advise(&base, &args(Some("g502x"), Some("нет-такой-темы")))
            .expect_err("нет советов по теме - ошибка");
        assert!(error.to_string().contains("нет советов"));
        assert!(error.to_string().contains("нет-такой-темы"));
    }

    /// Хелп-вывод перечисляет устройства базы и упоминает `--topic`.
    #[test]
    fn advice_help_lists_every_device() {
        let help = Cli::try_parse_from(["gearport", "advice", "--help"])
            .expect_err("help завершается без обращения к железу")
            .to_string();
        for device in ["g502x", "g710", "c547", "c310", "mic-c310", "common"] {
            assert!(help.contains(device), "в help нет `{device}`: {help}");
        }
        assert!(help.contains("--topic"), "в help нет `--topic`: {help}");
    }

    /// Текстовый рендер содержит заголовки устройств и вопросы.
    #[test]
    fn text_rendering_groups_items_per_device() {
        let base = gearport_advice::load_all().expect("база валидна");
        let output = advise(&base, &args(Some("c310"), None)).expect("запрос находится");
        let text = render_text(&output);
        assert!(text.starts_with("== c310 =="));
        assert!(text.contains("[Battery]"));
    }
}
