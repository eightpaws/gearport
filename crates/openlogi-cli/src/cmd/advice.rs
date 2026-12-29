//! `gearport advice <device|vid:pid|подстрока> [--json]` - ответы на
//! частые вопросы по устройствам из вкомпилированной базы
//! `gearport-advice` (AC3): данные в репозитории, валидация на каждый
//! ответ, без сети. Приватные значения маскируются по той же схеме
//! [`SerialPolicy`], что `mic` и `devices`: по умолчанию скрыты,
//! `--include-private` и `--redact-serial` - явные choices.

use std::fmt::Write as _;

use anyhow::{Result, anyhow};
use clap::Args;

/// Справочник по устройствам: ответы на частые вопросы.
///
/// Accepts a device name (`g502x`, `g710`, `c547`, `c310`, `mic-c310`,
/// `common`), a USB `vid:pid` pair (for example `046d:c547`), or a
/// substring of a question/answer.
#[derive(Debug, Args)]
pub struct AdviceArgs {
    /// Device name (`g502x`, `g710`, `c547`, `c310`, `mic-c310`,
    /// `common`), a USB `vid:pid` pair (for example `046d:c547`), or a
    /// substring of a question/answer.
    pub query: String,
    /// Print the matched advice as a stable JSON document.
    #[arg(long)]
    pub json: bool,
    /// Print private values as they are. Diagnostics only; off by
    /// default.
    #[arg(long, conflicts_with = "redact_serial")]
    pub include_private: bool,
    /// Replace private values with `<redacted>` instead of hiding them,
    /// so a reader can tell "withheld" from "absent".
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
const SCHEMA_VERSION: u32 = 1;

/// One rendered advice item: the matched device plus the question,
/// answer, steps, provenance and the search context.
#[derive(Debug, serde::Serialize)]
pub struct AdviceItem {
    device: String,
    matches: Vec<String>,
    topic: String,
    q: String,
    a: String,
    steps: Vec<String>,
    source: String,
    updated: String,
    hits: Vec<String>,
}

/// JSON-корень вывода: тот же стабильный документ, что `mic list --json`
/// (`schema_version`, `count`, `private_suppressed`, ...).
#[derive(Debug, serde::Serialize)]
pub struct AdviceOutput {
    schema_version: u32,
    count: usize,
    private_suppressed: bool,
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
/// # Errors
///
/// Propagates a load/validation failure from `gearport-advice`, or a
/// "no advice found" failure for a query with no match.
pub fn advise(
    base: &[gearport_advice::validate::Advice],
    args: &AdviceArgs,
) -> Result<AdviceOutput> {
    let matched = gearport_advice::search::search(base, &args.query);
    if matched.is_empty() {
        return Err(anyhow!(
            "нет советов по `{}`: укажите имя устройства (`g502x`, `g710`, `c547`,\
             `c310`, `mic-c310`, `common`), USB-пару `vid:pid` или подстроку вопроса",
            args.query
        ));
    }
    let mut items = Vec::new();
    for m in &matched {
        let file = advice_file(base, &m.device)?;
        items.extend(file.items.iter().map(|item| AdviceItem {
            device: file.device.clone(),
            matches: m.matches.clone(),
            topic: item.topic.clone(),
            q: item.q.clone(),
            a: item.a.clone(),
            steps: item.steps.clone(),
            source: item.source.clone(),
            updated: item.updated.clone(),
            hits: m.hits.clone(),
        }));
    }
    Ok(AdviceOutput {
        schema_version: SCHEMA_VERSION,
        count: items.len(),
        private_suppressed: args.private_suppressed(),
        items,
    })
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
        let _ = writeln!(out, "[{}] {}", item.topic, item.q);
        let _ = writeln!(out, "{}", item.a);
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
    /// (`openlogi` в живой жизни) + поддерево. `disable_help_subcommand`
    /// - как в живом `Cli` (`lib.rs`).
    #[derive(Debug, Parser)]
    #[command(name = "openlogi", disable_help_subcommand = true)]
    struct Cli {
        #[command(subcommand)]
        cmd: Command,
    }

    /// Разбирает аргументы `advice` и возвращает `AdviceArgs`.
    fn parse_advice(parts: &[&str]) -> AdviceArgs {
        let argv: Vec<&str> = std::iter::once("openlogi")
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

    /// Подкоманда разбирается: запрос + `--json`.
    #[test]
    fn advice_subcommand_parses_query_and_json() {
        let args = parse_advice(&["g502x", "--json"]);
        assert_eq!(args.query, "g502x");
        assert!(args.json);
    }

    /// Базовый запрос: только устройство.
    #[test]
    fn advice_subcommand_parses_device_only() {
        let args = parse_advice(&["g710"]);
        assert_eq!(args.query, "g710");
        assert!(!args.json);
    }

    /// Приватные флаги взаимоисключающи, как в `mic`/`devices`.
    #[test]
    fn advice_private_flags_are_mutually_exclusive() {
        let conflicting = [
            "openlogi",
            "advice",
            "g502x",
            "--include-private",
            "--redact-serial",
        ];
        Cli::try_parse_from(conflicting)
            .expect_err("--include-private и --redact-serial конфликтуют");

        // По умолчанию приватные значения скрыты.
        let plain = ["openlogi", "advice", "g502x"];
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

    /// JSON-документ: стабильные ключи, `count` равен числу пунктов,
    /// маскировка отражена в `private_suppressed`.
    #[test]
    fn json_output_is_a_stable_document() {
        let base = gearport_advice::load_all().expect("база валидна");
        let args = AdviceArgs {
            query: "g710".into(),
            json: true,
            include_private: false,
            redact_serial: false,
        };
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
        let first = &rendered["items"][0];
        for key in [
            "device", "matches", "topic", "q", "a", "steps", "source", "updated", "hits",
        ] {
            assert!(first.get(key).is_some(), "в JSON-пункте нет `{key}`");
        }
        assert_eq!(first["device"], "g710");
    }

    /// `--include-private` снимает маскировку.
    #[test]
    fn include_private_reveals_private_values() {
        let base = gearport_advice::load_all().expect("база валидна");
        let args = AdviceArgs {
            query: "g502x".into(),
            json: true,
            include_private: true,
            redact_serial: false,
        };
        let output = advise(&base, &args).expect("запрос находится");
        assert!(!output.private_suppressed);
    }

    /// Пустой запрос - ошибка с подсказкой устройств.
    #[test]
    fn unmatched_query_is_an_error() {
        let base = gearport_advice::load_all().expect("база валидна");
        let args = AdviceArgs {
            query: "нет-такого-устройства".into(),
            json: false,
            include_private: false,
            redact_serial: false,
        };
        let error = advise(&base, &args).expect_err("нет советов - ошибка");
        assert!(error.to_string().contains("нет советов"));
    }

    /// Хелп-вывод перечисляет устройства базы.
    #[test]
    fn advice_help_lists_every_device() {
        let help = Cli::try_parse_from(["openlogi", "advice", "--help"])
            .expect_err("help завершается без обращения к железу")
            .to_string();
        for device in ["g502x", "g710", "c547", "c310", "mic-c310", "common"] {
            assert!(help.contains(device), "в help нет `{device}`: {help}");
        }
    }

    /// Текстовый рендер содержит заголовки устройств и вопросы.
    #[test]
    fn text_rendering_groups_items_per_device() {
        let base = gearport_advice::load_all().expect("база валидна");
        let args = AdviceArgs {
            query: "c310".into(),
            json: false,
            include_private: false,
            redact_serial: false,
        };
        let output = advise(&base, &args).expect("запрос находится");
        let text = render_text(&output);
        assert!(text.starts_with("== c310 =="));
        assert!(text.contains("[Battery]"));
    }
}
