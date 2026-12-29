//! `gearport help <device|vid:pid> [--json]` - ответы на частые вопросы
//! по устройствам из вкомпилированной базы `gearport-advice` (AC3):
//! данные в репозитории, валидация на каждый ответ, без сети.

use anyhow::{Result, anyhow};
use clap::Args;

/// Справочник по устройствам: ответы на частые вопросы.
///
/// Accepts a device name (`g502x`, `g710`, `c547`, `c310`, `mic-c310`,
/// `common`), a USB `vid:pid` pair (for example `046d:c547`), or a
/// substring of a question/answer.
#[derive(Debug, Args)]
pub struct HelpArgs {
    /// Device name, `vid:pid`, or a substring.
    pub query: String,
    /// Print the matched advice as JSON.
    #[arg(long)]
    pub json: bool,
}

/// Loads the embedded advice base, matches the query, and renders either
/// text or JSON.
///
/// # Errors
///
/// Propagates a load/validation failure from `gearport-advice`, or
/// reports "no advice found" for a query with no match.
pub fn run(args: &HelpArgs) -> Result<()> {
    let advice = gearport_advice::load_all()?;
    let matched = gearport_advice::search::search(&advice, &args.query);
    if matched.is_empty() {
        return Err(anyhow!(
            "нет советов по `{}`: укажите имя устройства, `vid:pid` или подстроку вопроса",
            args.query
        ));
    }

    if args.json {
        let mut rendered: Vec<HelpItem<'_>> = Vec::new();
        for m in &matched {
            let file = advice_file(&advice, &m.device)?;
            for item in &file.items {
                rendered.push(HelpItem {
                    device: &m.device,
                    matches: &m.matches,
                    topic: &item.topic,
                    q: &item.q,
                    a: &item.a,
                    steps: &item.steps,
                    source: &item.source,
                    updated: &item.updated,
                    hits: &m.hits,
                });
            }
        }
        let output = serde_json::to_string_pretty(&HelpOutput { items: &rendered })?;
        println!("{output}");
        return Ok(());
    }

    for m in &matched {
        let file = advice_file(&advice, &m.device)?;
        println!("== {} ==", file.device);
        for item in &file.items {
            println!("[{}] {}", item.topic, item.q);
            println!("{}", item.a);
            for step in &item.steps {
                println!("  - {step}");
            }
            println!("  (источник: {}; обновлено {})", item.source, item.updated);
        }
    }
    Ok(())
}

/// Finds the single loaded file for a device slug.
fn advice_file<'a>(
    advice: &'a [gearport_advice::validate::Advice],
    device: &str,
) -> Result<&'a gearport_advice::validate::Advice> {
    advice
        .iter()
        .find(|a| a.device == device)
        .ok_or_else(|| anyhow!("отсутствует файл советов `{device}` в базе"))
}

/// JSON-вид одного совета.
#[derive(serde::Serialize)]
struct HelpItem<'a> {
    device: &'a str,
    matches: &'a [String],
    topic: &'a str,
    q: &'a str,
    a: &'a str,
    steps: &'a [String],
    source: &'a str,
    updated: &'a str,
    hits: &'a [String],
}

/// JSON-корень вывода.
#[derive(serde::Serialize)]
struct HelpOutput<'a> {
    items: &'a [HelpItem<'a>],
}

#[cfg(test)]
mod tests {
    use super::super::Command;
    use super::*;
    use clap::Parser;

    /// Локальный корень `Command` для разбора: имя бинаря
    /// (`gearport` в живой жизни) + поддерево. `disable_help_subcommand`
    /// - как в живом `Cli` (`lib.rs`): `help` - наша подкоманда.
    #[derive(Parser)]
    #[command(name = "gearport", disable_help_subcommand = true)]
    struct Cli {
        #[command(subcommand)]
        cmd: Command,
    }

    /// Разбирает аргументы `help` и возвращает `HelpArgs`.
    fn parse_help(parts: &[&str]) -> HelpArgs {
        let argv: Vec<&str> = std::iter::once("gearport")
            .chain(std::iter::once("help"))
            .chain(parts.iter().copied())
            .collect();
        match Cli::try_parse_from(argv)
            .expect("аргументы `help` разбираются")
            .cmd
        {
            Command::Help(help_args) => help_args,
            other => panic!("ожидался `help`, получен {other:?}"),
        }
    }

    /// Подкоманда разбирается: запрос + `--json`.
    #[test]
    fn help_subcommand_parses_query_and_json() {
        let args = parse_help(&["g502x", "--json"]);
        assert_eq!(args.query, "g502x");
        assert!(args.json);
    }

    /// Базовый запрос: только устройство.
    #[test]
    fn help_subcommand_parses_device_only() {
        let args = parse_help(&["g710"]);
        assert_eq!(args.query, "g710");
        assert!(!args.json);
    }

    /// Поиск по вкомпилированной базе: G502 X по имени и по `vid:pid`.
    #[test]
    fn search_in_embedded_base_finds_g502x() {
        let advice = gearport_advice::load_all().expect("база валидна");
        let m = gearport_advice::search::by_device(&advice, "g502x");
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].device, "g502x");
        let m = gearport_advice::search::by_device(&advice, "046d:409f");
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].device, "g502x");
    }
}
