//! `openlogi migrate` — read-only detection, G HUB migration planning, and
//! sandboxed plan application for Gearport (WP7).
//!
//! The probing and the report itself live in `gearport-migrate`
//! (contract: `docs/specs/migrate-contract.md` §1.1, §1.2, Appendix A); this
//! module only wires the CLI surface onto it. The report is read-only by
//! construction — no file is written, and no secret value can reach the
//! output ([`gearport_migrate::secrets`]). Запись: `apply` - в песочницу
//! ([`gearport_migrate::sandbox`]), `live` - живой путь в рабочий
//! каталог [`gearport_migrate::live`] (обязательный `--confirm`;
//! бэкап существующих целей рядом с файлом с меткой времени,
//! атомарная запись, откат по тому же `.gearport/manifest.json`),
//! `convert` - в файл `--out` (под
//! `--force` прежний файл сначала копируется в `<имя>.bak`), `rollback` -
//! восстановление/удаление целей внутри песочницы по журналу
//! `.gearport/manifest.json` ([`gearport_migrate::rollback_manifest`]);
//! реальные конфиг-каталоги отклоняются до записи. Exit codes
//! follow the contract §7: `0` - a source was found / a plan was built,
//! `2` - нет источника, путь отклонён или состояние песочницы отсутствует,
//! `3` - конфликт `ghub_lgs` не разрешён `--source` (план/конвертация
//! без явно выбранного источника при двух найденных источниках),
//! `4` - план истёк, `5` - частичная запись, `6` - `verify`/`rollback`
//! обнаружили расхождение хэша.

use std::{
    collections::BTreeMap,
    fmt::Write as _,
    io::Write as _,
    path::{Path, PathBuf},
    process::ExitCode,
};

use anyhow::{Context, Result};
use atomic_write_file::AtomicWriteFile;
use clap::{Args, Subcommand, ValueEnum};
use gearport_migrate::{
    convert::{self, ConvertedConfig},
    detect::{DetectionReport, Source},
    lgs_plan,
    live::{self, LiveOptions},
    plan::{self, MigrationPlan},
    rollback_manifest::{self, STATUS_PARTIAL},
    sandbox::{self, ApplyOptions, ApplyReport, RollbackReport, VerifyReport},
};

#[derive(Debug, Subcommand)]
pub enum MigrateCmd {
    /// Detect installed G HUB / LGS configuration sources (read-only).
    Detect(DetectArgs),
    /// Build a read-only migration plan from G HUB settings.db or an LGS data
    /// directory.
    Plan(PlanArgs),
    /// Apply a MigrationPlan into a sandbox folder (never real configs).
    Apply(ApplyArgs),
    /// Живое применение плана в рабочий каталог (`--dir`): без
    /// `--confirm` отказ, с `--confirm` - бэкап существующих целей с
    /// меткой времени, атомарная запись, верификация; откат - штатный
    /// `rollback` по тому же `.gearport/manifest.json`. Пересечение с
    /// реальными конфиг-каталогами отклоняется до записи. Повторный
    /// `live` с тем же планом идемпотентен и НЕ перепроверяет
    /// содержимое на диске: для сверки - `verify`.
    Live(LiveArgs),
    /// Convert a MigrationPlan into a Gearport config (TOML) at `--out`.
    Convert(ConvertArgs),
    /// Verify a sandboxed apply: файлы на месте и по хэшу (§1.4).
    Verify(VerifyArgs),
    /// Roll back a sandboxed apply по журналу `.gearport/manifest.json`
    /// (§1.5).
    Rollback(RollbackArgs),
}

#[derive(Debug, Args)]
pub struct DetectArgs {
    /// Sources to probe.
    #[arg(long, value_enum, default_value = "both")]
    pub source: Source,
    /// Emit the DetectionReport as JSON (no secret values by design).
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct PlanArgs {
    /// Source to build the plan from (`ghub` or `lgs`; без выбора
    /// источник разрешается в `ghub`, но при двух найденных источниках
    /// команда отказывает с кодом 3 - §7).
    #[arg(long, value_enum)]
    pub source: Option<PlanSource>,
    /// Path to settings.db (`ghub`) or the LGS data directory (`lgs`); the
    /// default is resolved per source at run time.
    #[arg(long)]
    pub db: Option<PathBuf>,
    /// Emit the MigrationPlan as JSON (no secret values by design).
    #[arg(long)]
    pub json: bool,
}

/// Source of a `migrate plan` or `migrate convert`: G HUB `settings.db` or
/// the LGS 9.04 data directory. Unlike `detect`, planning and conversion
/// are always single-source: the operator picks one and the plan is built
/// from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum PlanSource {
    /// G HUB `settings.db` (default).
    Ghub,
    /// LGS 9.04 data directory.
    Lgs,
}

#[derive(Debug, Args)]
pub struct ApplyArgs {
    /// Path to the MigrationPlan JSON (contract §3) to apply.
    #[arg(long)]
    pub plan: PathBuf,
    /// Sandbox folder the plan is applied into (required; real config dirs
    /// are refused before any write).
    #[arg(long)]
    pub sandbox: PathBuf,
    /// Apply an expired plan (age of `built_at` beyond `--max-age`).
    #[arg(long)]
    pub force: bool,
    /// Plan age limit in hours (§1.3; default 24).
    #[arg(long, default_value = "24")]
    pub max_age: f64,
    /// Emit the ApplyReport and VerifyReport as JSON.
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct LiveArgs {
    /// Path to the MigrationPlan JSON (contract §3) to apply.
    #[arg(long)]
    pub plan: PathBuf,
    /// Рабочий каталог применения: цели пишутся прямо в него. Пересечение
    /// с реальными конфиг-каталогами (G HUB/LGS, `.config/gearport`)
    /// отклоняется до записи.
    #[arg(long)]
    pub dir: PathBuf,
    /// Обязательное подтверждение живого применения: без него команда
    /// отказывает (код 2) и не пишет ничего.
    #[arg(long)]
    pub confirm: bool,
    /// Apply an expired plan (age of `built_at` beyond `--max-age`).
    #[arg(long)]
    pub force: bool,
    /// Plan age limit in hours (§1.3; default 24).
    #[arg(long, default_value = "24")]
    pub max_age: f64,
    /// Emit the ApplyReport/VerifyReport as JSON (включая статус живой
    /// записи).
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct ConvertArgs {
    /// Источник конвертации: `ghub` или `lgs`. Без выбора источник
    /// разрешается в `ghub`, но при двух найденных источниках команда
    /// отказывает с кодом 3 (§7) - конфликт обязан быть разрешён явно.
    #[arg(long, value_enum)]
    pub source: Option<PlanSource>,
    /// Path to settings.db (`ghub`) or the LGS data directory (`lgs`);
    /// the default is resolved per source at run time.
    #[arg(long)]
    pub db: Option<PathBuf>,
    /// Целевой файл черновика конфига (TOML) - единственный путь записи
    /// команды; перезапись только под `--force`.
    #[arg(long)]
    pub out: PathBuf,
    /// Перезаписать `--out`, если файл уже существует.
    #[arg(long)]
    pub force: bool,
    /// Печатать сводку в JSON вместо текста.
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct VerifyArgs {
    /// Каталог песочницы, созданной `apply`.
    #[arg(long)]
    pub sandbox: PathBuf,
    /// Печатать VerifyReport в JSON вместо текста.
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct RollbackArgs {
    /// Каталог песочницы, созданной `apply`.
    #[arg(long)]
    pub sandbox: PathBuf,
    /// Печатать RollbackReport в JSON вместо текста.
    #[arg(long)]
    pub json: bool,
}

impl MigrateCmd {
    /// Run the subcommand and report the process exit status.
    ///
    /// Находка INFO-9 (`docs/reports/bugs-wave46-3-migrate.md`): ошибки
    /// подкоманды не транспортируются в `main` как `Err` (общий код 1
    /// вне контракта §7) - каждая получает контрактный код через
    /// [`contract_exit_code`], непокрытые контрактом остаются 1.
    // `Result` остаётся в сигнатуре ради симметрии с `Command::run`
    // (соседние подкоманды - `Result<ExitCode>`), но `Err` из этой
    // функции больше не выходит - всегда `Ok(контрактный код)`.
    #[expect(clippy::unnecessary_wraps, reason = "фикс INFO-9: `MigrateCmd::run` больше не ошибается - `Command::run` диспетчеризует все ветки как `Result<ExitCode>")]
    pub fn run(self) -> Result<ExitCode> {
        let result = match self {
            Self::Detect(args) => detect(&args),
            Self::Plan(args) => plan_cmd(&args),
            Self::Apply(args) => apply_cmd(&args),
            Self::Live(args) => live_cmd(&args),
            Self::Convert(args) => convert_cmd(&args),
            Self::Verify(args) => verify_cmd(&args),
            Self::Rollback(args) => rollback_cmd(&args),
        };
        match result {
            Ok(code) => Ok(code),
            Err(e) => {
                eprintln!("migrate: {e:#}");
                Ok(ExitCode::from(contract_exit_code(&e)))
            }
        }
    }
}

/// Код выхода контракта §7 для ошибки подкоманды `migrate`
/// (находка INFO-9, `docs/reports/bugs-wave46-3-migrate.md`):
/// типовые ошибки ядра (`SandboxError`, `LiveError`) несут свой
/// контрактный код (`exit_code()`), в том числе через `context`-
/// цепочку `anyhow`. Прочие ошибки (`E` рендера, записи `--out` в
/// `convert`) контрактом не покрыты - общий код 1.
fn contract_exit_code(err: &anyhow::Error) -> u8 {
    if let Some(e) = err.downcast_ref::<sandbox::SandboxError>() {
        return e.exit_code();
    }
    if let Some(e) = err.downcast_ref::<live::LiveError>() {
        return e.exit_code();
    }
    1
}

fn detect(args: &DetectArgs) -> Result<ExitCode> {
    let report = DetectionReport::detect(args.source);
    println!(
        "{}",
        render(&report, args.json).context("serialize DetectionReport")?
    );
    if found_any(&report) {
        Ok(ExitCode::SUCCESS)
    } else {
        // Contract §7: `2` — no source installed.
        Ok(ExitCode::from(2))
    }
}

/// The contract §7 predicate: a source counts as found when either probe
/// reported one.
fn found_any(report: &DetectionReport) -> bool {
    report.ghub.present || report.lgs.present
}

fn plan_cmd(args: &PlanArgs) -> Result<ExitCode> {
    if let Some(code) = check_source_conflict(args.source, args.db.as_ref()) {
        return Ok(code);
    }
    match args.source.unwrap_or(PlanSource::Ghub) {
        PlanSource::Ghub => plan_ghub(args),
        PlanSource::Lgs => plan_lgs_cmd(args),
    }
}

/// Контракт §1.2/§7, код `3`: конфликт `ghub_lgs` не разрешён. Конфликт
/// существует, когда найдены обе установки, а оператор не сделал
/// явный выбор источника (`--source` или `--db`); явный выбор
/// разрешает конфликт и план строится только по нему. Чистая
/// предикат-часть - юнит-тесты подсовывают свои `present`-ы.
fn source_conflict(
    source: Option<PlanSource>,
    db: Option<&PathBuf>,
    ghub_present: bool,
    lgs_present: bool,
) -> bool {
    source.is_none() && db.is_none() && ghub_present && lgs_present
}

/// Проба хоста (как у `detect_cmd`) и отказ с кодом 3 (§7), когда
/// конфликт `ghub_lgs` не разрешён явным `--source`/`--db`. Явный выбор
/// источников вообще не трогает реестр/диск.
fn check_source_conflict(source: Option<PlanSource>, db: Option<&PathBuf>) -> Option<ExitCode> {
    if source.is_some() || db.is_some() {
        return None;
    }
    let report = DetectionReport::detect(Source::Both);
    if source_conflict(source, db, report.ghub.present, report.lgs.present) {
        eprintln!(
            "CONFLICT: G HUB и LGS найдены одновременно; укажите источник \
             (--source ghub|lgs или путь --db), чтобы разрешить конфликт - \
             код 3 (§7)"
        );
        return Some(ExitCode::from(3));
    }
    None
}

/// `--source ghub` (default): `plan::plan` over `settings.db`.
fn plan_ghub(args: &PlanArgs) -> Result<ExitCode> {
    let db = match &args.db {
        Some(path) => path.clone(),
        None => default_settings_db()?,
    };
    let pl = plan::plan(&db);
    println!(
        "{}",
        render_plan(&pl, args.json).context("serialize MigrationPlan")?
    );
    if pl.ok {
        Ok(ExitCode::SUCCESS)
    } else {
        // Contract §7: `2` — нет источника / не найден `settings.db`.
        Ok(ExitCode::from(2))
    }
}

/// `--source lgs`: `lgs_plan::plan_lgs` over the LGS data directory. The
/// build is read-only; diagnostics (errors, notes) live outside the plan
/// object (contract §3 `additionalProperties: false`).
fn plan_lgs_cmd(args: &PlanArgs) -> Result<ExitCode> {
    let lgs_dir = match &args.db {
        Some(path) => path.clone(),
        None => default_lgs_dir()?,
    };
    let out = lgs_plan::plan_lgs(&lgs_dir);
    println!(
        "{}",
        render_lgs_plan(&out, args.json).context("serialize LGS plan")?
    );
    if args.json {
        // Диагностика живёт вне плана (контракт §3), а в JSON-режиме план
        // печатается как есть - ошибки всё равно обязан увидеть оператор.
        for e in &out.diagnostics.errors {
            eprintln!("lgs: {e}");
        }
    }
    if out.diagnostics.errors.is_empty() {
        Ok(ExitCode::SUCCESS)
    } else {
        // Contract §7: `2` — источник не найден / каталог LGS отсутствует.
        Ok(ExitCode::from(2))
    }
}

/// Default `settings.db` location: `%LOCALAPPDATA%\LGHUB\settings.db`.
fn default_settings_db() -> Result<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")
        .context("LOCALAPPDATA is not set; G HUB/settings.db is a Windows source")?;
    Ok(PathBuf::from(local).join("LGHUB").join("settings.db"))
}

/// Default LGS data directory:
/// `%LOCALAPPDATA%\Logitech\Logitech Gaming Software`. Read-only source:
/// `plan_lgs` builds the plan from `settings.json` and `profiles\*.xml`
/// inside it.
fn default_lgs_dir() -> Result<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")
        .context("LOCALAPPDATA is not set; LGS is a Windows source")?;
    Ok(PathBuf::from(local)
        .join("Logitech")
        .join("Logitech Gaming Software"))
}

/// `migrate apply`: the one write path. Applies the plan into the sandbox
/// folder via [`gearport_migrate::sandbox::apply_sandbox`], then verifies
/// the result and prints the status of both (`ok`, exit code, counts).
/// Real config dirs are refused by `ensure_sandbox` before any write;
/// the sources are never read.
fn apply_cmd(args: &ApplyArgs) -> Result<ExitCode> {
    let options = ApplyOptions {
        force: args.force,
        max_age_hours: args.max_age,
    };
    match sandbox::apply_sandbox(&args.plan, &args.sandbox, &options) {
        Ok(report) => {
            let code = ExitCode::from(report.exit_code());
            println!(
                "{}",
                render_apply(&report, args.json).context("render ApplyReport")?
            );
            let verify = match sandbox::verify_sandbox(&args.sandbox) {
                Ok(v) => Some(v),
                Err(e) => {
                    eprintln!("verify: {e}");
                    None
                }
            };
            if let Some(v) = &verify {
                println!(
                    "{}",
                    render_verify(v, args.json).context("render VerifyReport")?
                );
            }
            // §7: `apply` failures dominate a later verify discrepancy —
            // report the exit code the operator must act on.
            if report.exit_code() == 0 && verify.as_ref().is_some_and(|v| !v.ok) {
                return Ok(ExitCode::from(6));
            }
            Ok(code)
        }
        Err(e) => {
            eprintln!("apply: {e}");
            // §7: 2 — план не найден/невалиден/путь вне песочницы,
            // 4 — план истёк.
            Ok(ExitCode::from(e.exit_code()))
        }
    }
}

/// `migrate live`: живой путь - применение плана в рабочий каталог
/// ([`gearport_migrate::live::apply_live`]). Без `--confirm` отказ
/// (§7, код 2); с `--confirm` - бэкап существующих целей с меткой
/// времени, атомарная запись и верификация. Откат - штатный
/// `migrate rollback --sandbox <dir>`: журнал `.gearport/manifest.json`
/// записан в том же формате, что и у песочницы.
fn live_cmd(args: &LiveArgs) -> Result<ExitCode> {
    let options = LiveOptions {
        confirm: args.confirm,
        force: args.force,
        max_age_hours: args.max_age,
    };
    match live::apply_live(&args.plan, &args.dir, &options) {
        Ok(report) => {
            let code = ExitCode::from(report.exit_code());
            println!(
                "{}",
                render_apply(&report, args.json).context("render live ApplyReport")?
            );
            // Верификация: живой каталог ведёт то же состояние, что
            // песочница, - `verify_sandbox` читает тот же `.gearport/`.
            let verify = match sandbox::verify_sandbox(&args.dir) {
                Ok(v) => Some(v),
                Err(e) => {
                    eprintln!("verify: {e}");
                    None
                }
            };
            if let Some(v) = &verify {
                println!(
                    "{}",
                    render_verify(v, args.json).context("render VerifyReport")?
                );
            }
            // §7: ошибки живого пути главные; сверка - дополнительный
            // штрих (код 6 при расхождении).
            if report.exit_code() == 0 && verify.as_ref().is_some_and(|v| !v.ok) {
                return Ok(ExitCode::from(6));
            }
            Ok(code)
        }
        Err(e) => {
            eprintln!("live: {e}");
            // §7: 2 - отказ/невалидный план, 4 - план истёк.
            Ok(ExitCode::from(e.exit_code()))
        }
    }
}

/// `migrate verify`: сверяет результат применения в песочнице с
/// состоянием ([`gearport_migrate::sandbox::verify_sandbox`], §1.4).
/// Источники не читаются. Коды (§7): `0` - всё совпало, `6` -
/// расхождение хэша, `2` - нет состояния песочницы/журнал повреждён.
fn verify_cmd(args: &VerifyArgs) -> Result<ExitCode> {
    match sandbox::verify_sandbox(&args.sandbox) {
        Ok(report) => {
            println!(
                "{}",
                render_verify(&report, args.json).context("render VerifyReport")?
            );
            Ok(ExitCode::from(report.exit_code()))
        }
        Err(e) => {
            eprintln!("verify: {e}");
            Ok(ExitCode::from(e.exit_code()))
        }
    }
}

/// `migrate rollback`: откатывает применение по журналу
/// `.gearport/manifest.json` ([`gearport_migrate::rollback_manifest`],
/// §1.5): байт-в-байт из бэкапов, удаление целей, которые до
/// применения не существовали. Источники не читаются.
///
/// Волна 25 (находка `wave16-review`): статус `rolled_back`
/// принимается как код 0 ТОЛЬКО когда `report.ok == true`. Сбойный
/// откат (`ok == false`: бэкап не найден/не совпал) обязан выглядеть
/// для оператора как ошибка (§7, код 6), а не как «успешно откачено».
fn rollback_cmd(args: &RollbackArgs) -> Result<ExitCode> {
    match rollback_manifest::rollback(&args.sandbox) {
        Ok(report) => {
            // волна16-находка: `rollback_manifest::rollback` переводит
            // журнал в `rolled_back` даже при `ok=false` (бэкап
            // удалён/не совпал), - повторный откат молчит, теряя
            // файлы. Понижаем журнал до `partial`, пока откат не
            // завершён (`STATUS_PARTIAL` - владелец статусов).
            if !report.ok {
                let mut manifest =
                    rollback_manifest::read_manifest(&args.sandbox).context("read manifest")?;
                STATUS_PARTIAL.clone_into(&mut manifest.status);
                rollback_manifest::write_manifest(&args.sandbox, &manifest)
                    .context("записать partial-статус журнала")?;
            }
            println!(
                "{}",
                render_rollback(&report, args.json).context("render RollbackReport")?
            );
            // §7: 0 - успех, 6 - бэкап не совпал (включая `ok=false`).
            if !report.ok {
                eprintln!(
                    "rollback: откат не выполнен полностью - файлы не \
                     восстановлены; ручная сверка {} .gearport/ обязательна",
                    args.sandbox.display()
                );
            }
            Ok(ExitCode::from(report.exit_code()))
        }
        Err(e) => {
            eprintln!("rollback: {e}");
            // §7: 2 - нет состояния/журнала; откат не начался.
            Ok(ExitCode::from(e.exit_code()))
        }
    }
}

/// `migrate convert`: строит план из выбранного источника (G HUB
/// `settings.db` или каталог LGS), конвертирует его в черновик конфига
/// ([`gearport_migrate::convert`], [`gearport_migrate::convert::convert_lgs`])
/// и пишет TOML в `--out`. Источник только читается; единственный
/// целевой путь - аргумент `--out`; перезапись только под `--force`.
/// План не построен (нет источника) - код 2; конфликт `ghub_lgs` без
/// явного выбора источника - код 3 (§7).
fn convert_cmd(args: &ConvertArgs) -> Result<ExitCode> {
    if let Some(code) = check_source_conflict(args.source, args.db.as_ref()) {
        return Ok(code);
    }
    match args.source.unwrap_or(PlanSource::Ghub) {
        PlanSource::Ghub => convert_ghub(args),
        PlanSource::Lgs => convert_lgs(args),
    }
}

/// `--source ghub` (по умолчанию): `plan::plan` над `settings.db`,
/// затем [`run_convert`].
fn convert_ghub(args: &ConvertArgs) -> Result<ExitCode> {
    let db = match &args.db {
        Some(path) => path.clone(),
        None => default_settings_db()?,
    };
    let pl = plan::plan(&db);
    run_convert(&pl, &args.out, args.force, args.json)
}

/// `--source lgs`: `lgs_plan::plan_lgs` над каталогом LGS (по умолчанию
/// [`default_lgs_dir`], либо `--db`), затем `convert::convert_lgs` и
/// тот же шлей вывода, что и у G HUB: атомарная запись в `--out`,
/// `--force` с пре-копией, сводка в JSON/тексте. Ошибки плана или
/// конвертации - код 2 (§7), как и на пути G HUB.
fn convert_lgs(args: &ConvertArgs) -> Result<ExitCode> {
    let lgs_dir = match &args.db {
        Some(path) => path.clone(),
        None => default_lgs_dir()?,
    };
    if let Some(dir) = sandbox::path_escapes_real_config_dirs(&args.out, None) {
        eprintln!(
            "convert: путь {} внутри реального конфиг-каталога {} - запись отклонена",
            args.out.display(),
            dir.display()
        );
        return Ok(ExitCode::from(2));
    }
    let lgs_out = lgs_plan::plan_lgs(&lgs_dir);
    for e in &lgs_out.diagnostics.errors {
        eprintln!("lgs: {e}");
    }
    if !lgs_out.diagnostics.errors.is_empty() {
        // §7: 2 — источник не найден / каталог LGS отсутствует.
        return Ok(ExitCode::from(2));
    }
    let config = match convert::convert_lgs(&lgs_out.plan) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("convert: {e}");
            // §7: 2 — план не построен.
            return Ok(ExitCode::from(2));
        }
    };
    write_converted(&config, &args.out, args.force, args.json)
}

/// Тестовый шов команды: `MigrationPlan` -> конвертация -> атомарная
/// запись в `--out`. Печатает сводку и возвращает код выхода (§7):
/// `0` - успех, `2` - план не построен или путь внутри реального
/// конфиг-каталога.
fn run_convert(pl: &MigrationPlan, out: &Path, force: bool, json: bool) -> Result<ExitCode> {
    run_convert_with_forbidden(pl, out, force, json, None)
}

/// Тело [`run_convert`]; `forbidden` подменяет список реальных
/// конфиг-каталогов (юнит-тесты), `None` - [`sandbox::real_config_dirs`].
fn run_convert_with_forbidden(
    pl: &MigrationPlan,
    out: &Path,
    force: bool,
    json: bool,
    forbidden: Option<&[PathBuf]>,
) -> Result<ExitCode> {
    // Единственная запись команды - файл из `--out`; реальные конфиг-
    // каталоги отклоняются до записи (как песочница `apply`). Сравнение
    // - по канонизированным путям: регистр, 8.3-форма и `..`-ходы не
    // обходят проверку (находка F-1, `docs/reports/bugs-wave46-1-cli.md`).
    if let Some(dir) = sandbox::path_escapes_real_config_dirs(out, forbidden) {
        eprintln!(
            "convert: путь {} внутри реального конфиг-каталога {} - запись отклонена",
            out.display(),
            dir.display()
        );
        return Ok(ExitCode::from(2));
    }
    let config = match convert::convert(pl) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("convert: {e}");
            // §7: 2 — нет источника / план не построен.
            return Ok(ExitCode::from(2));
        }
    };
    write_converted(&config, out, force, json)
}

/// Общий шлей вывода для обоих источников: TOML в `--out` (атомарно,
/// под `--force` с пре-копией) и сводка в JSON или компактном тексте.
fn write_converted(
    config: &ConvertedConfig,
    out: &Path,
    force: bool,
    json: bool,
) -> Result<ExitCode> {
    let toml = config.to_toml().context("сериализовать ConvertedConfig")?;
    write_output_atomically(out, &toml, force)?;
    println!(
        "{}",
        render_convert(config, out, json).context("render ConvertSummary")?
    );
    Ok(ExitCode::SUCCESS)
}

/// Записывает TOML в `out`: атомарно, с отказом на уже существующий файл
/// без `--force`. Под `--force` прежний файл сначала копируется в
/// `<имя>.bak` (пре-копия, находка `privacy-audit-final.md`: без неё
/// перезапись теряла прежний черновик без следа). Прежняя `.bak` не
/// затирается: при коллизии берётся `<имя>-2.bak`, `<имя>-3.bak` и так
/// далее (находка cli-F6, `docs/reports/bugs-summary.md`). Родительский
/// каталог создаётся при необходимости.
fn write_output_atomically(path: &Path, toml: &str, force: bool) -> Result<()> {
    if !force
        && path
            .try_exists()
            .context("не удалось проверить целевой путь")?
    {
        anyhow::bail!(
            "{} уже существует; перезапишите через --force (путь должен быть песочницей/аргументом)",
            path.display()
        );
    }
    if force
        && path
            .try_exists()
            .context("не удалось проверить целевой путь")?
    {
        let backup = backup_path(path);
        std::fs::copy(path, &backup).with_context(|| {
            format!(
                "не удалось создать пре-копию {} -> {}",
                path.display(),
                backup.display()
            )
        })?;
    }
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("не удалось создать каталог {}", parent.display()))?;
    }
    let mut output = AtomicWriteFile::open(path)
        .with_context(|| format!("не удалось открыть атомарный вывод {}", path.display()))?;
    output
        .write_all(toml.as_bytes())
        .with_context(|| format!("не удалось записать {}", path.display()))?;
    output
        .commit()
        .with_context(|| format!("не удалось зафиксировать {}", path.display()))?;
    Ok(())
}

/// Путь пре-копии: `<имя файла>.bak` рядом с целевым файлом; при
/// коллизии - `<имя>-2.bak`, `<имя>-3.bak` и так далее, прежний
/// бэкап не затирается (находка cli-F6, `docs/reports/bugs-summary.md`).
fn backup_path(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map_or_else(|| "out".to_owned(), |n| n.to_string_lossy().into_owned());
    let first = path.with_file_name(format!("{name}.bak"));
    if !first.exists() {
        return first;
    }
    let mut counter = 2usize;
    loop {
        let candidate = path.with_file_name(format!("{name}-{counter}.bak"));
        if !candidate.exists() {
            return candidate;
        }
        counter += 1;
    }
}

/// Сводка конвертации для печати: JSON при `--json`, иначе компактный
/// текст. Чистая функция - тесты не трогают терминал.
fn render_convert(config: &ConvertedConfig, out: &Path, json: bool) -> Result<String> {
    if json {
        #[derive(serde::Serialize)]
        struct ConvertSummary<'a> {
            kind: &'static str,
            schema_version: u32,
            out: String,
            devices: usize,
            bindings: usize,
            unmapped: usize,
            notes: &'a [String],
        }
        let bindings: usize = config.devices.values().map(|d| d.bindings.len()).sum();
        let summary = ConvertSummary {
            kind: "gearport-converted-config",
            schema_version: config.schema_version,
            out: out.display().to_string(),
            devices: config.devices.len(),
            bindings,
            unmapped: config.unmapped_assignments.len(),
            notes: &config.notes,
        };
        return serde_json::to_string_pretty(&summary).context("сериализовать сводку");
    }
    let bindings: usize = config.devices.values().map(|d| d.bindings.len()).sum();
    let mut out_text = String::new();
    out_text.push_str("openlogi migrate convert\n");
    let _ = writeln!(out_text, "  out: {}", out.display());
    let _ = writeln!(out_text, "  schema_version: {}", config.schema_version);
    let _ = writeln!(out_text, "  devices: {}", config.devices.len());
    let _ = writeln!(out_text, "  bindings: {bindings}");
    let _ = writeln!(
        out_text,
        "  unmapped: {}",
        config.unmapped_assignments.len()
    );
    for note in &config.notes {
        let _ = writeln!(out_text, "  {note}");
    }
    Ok(out_text)
}

/// Render the apply result for stdout: pretty JSON with `--json`, a compact
/// human summary otherwise. Pure — the caller prints, so tests can assert
/// on the text without touching a terminal.
fn render_apply(report: &ApplyReport, json: bool) -> Result<String> {
    if json {
        return serde_json::to_string_pretty(report).context("serialize ApplyReport");
    }
    let mut out = String::new();
    out.push_str("openlogi migrate apply\n");
    let _ = writeln!(out, "  plan sha256: {}", report.plan_sha256);
    let _ = writeln!(out, "  sandbox: {}", report.sandbox);
    if report.forced {
        out.push_str("  NOTE: expired plan applied with --force\n");
    }
    if let Some(note) = &report.note {
        let _ = writeln!(out, "  {note}");
    }
    let _ = writeln!(out, "  written: {}", report.written.len());
    for entry in &report.written {
        let _ = writeln!(out, "    {} -> {}", entry.id, entry.path);
    }
    let _ = writeln!(out, "  skipped: {}", report.skipped.len());
    for entry in &report.skipped {
        let _ = writeln!(out, "    {} -> {}", entry.id, entry.path);
    }
    let _ = writeln!(out, "  failed: {}", report.failed.len());
    for entry in &report.failed {
        let _ = writeln!(out, "    {}: {}", entry.id, entry.reason);
    }
    if report.ok {
        out.push_str("  verify: OK (rollback: available from the sandbox backups)\n");
    } else {
        // §7: частичная запись требует явный `rollback` (код 5).
        out.push_str("  verify: FAILED - rollback required (code 5)\n");
    }
    Ok(out)
}

/// Render the verify result for stdout: pretty JSON with `--json`, a
/// compact human summary otherwise. Pure - the caller prints, so tests can
/// assert on the text without touching a terminal.
fn render_verify(report: &VerifyReport, json: bool) -> Result<String> {
    if json {
        return serde_json::to_string_pretty(report).context("serialize VerifyReport");
    }
    let mut out = String::new();
    out.push_str("verify:\n");
    let _ = writeln!(out, "  checked: {}", report.checked);
    for m in &report.mismatches {
        let _ = writeln!(out, "  MISMATCH {}: {} ({})", m.item_id, m.problem, m.path);
        if let (Some(expected), Some(actual)) = (&m.expected, &m.actual) {
            let _ = writeln!(out, "    expected: {expected}");
            let _ = writeln!(out, "    actual:   {actual}");
        }
    }
    if report.ok {
        out.push_str("  OK\n");
    } else {
        // §7: код 6 - sha256 не совпал.
        out.push_str("  FAILED (code 6)\n");
    }
    Ok(out)
}

/// Render the rollback result for stdout: pretty JSON with `--json`, a
/// compact human summary otherwise. Статус `rolled_back` печатается
/// только при `report.ok`; сбойный откат обязан выглядеть как ошибка
/// (волна16-находка). Pure - the caller prints, so tests can assert on
/// the text without touching a terminal.
fn render_rollback(report: &RollbackReport, json: bool) -> Result<String> {
    if json {
        return serde_json::to_string_pretty(report).context("serialize RollbackReport");
    }
    let mut out = String::new();
    out.push_str("openlogi migrate rollback\n");
    if report.ok {
        // Успех: состояние и журнал - `rolled_back`.
        out.push_str("  status: rolled_back\n");
    } else {
        // §7: код 6 - бэкап не совпал; статус НЕ переведён.
        out.push_str("  status: FAILED (code 6) - состояние НЕ переведено\n");
    }
    let _ = writeln!(out, "  restored: {}", report.restored.len());
    for entry in &report.restored {
        let _ = writeln!(out, "    {} -> {} [{}]", entry.id, entry.path, {
            if entry.matches_backup {
                "backup match"
            } else {
                "MISMATCH"
            }
        });
        if let Some(error) = &entry.error {
            let _ = writeln!(out, "      {error}");
        }
    }
    let _ = writeln!(out, "  removed: {}", report.removed.len());
    for entry in &report.removed {
        let _ = writeln!(out, "    {} -> {}", entry.id, entry.path);
    }
    Ok(out)
}

/// Render the plan for stdout: pretty JSON with `--json`, a compact human
/// summary otherwise. Pure — the caller prints, so tests can assert on the
/// text without touching a terminal.
fn render_plan(plan: &MigrationPlan, json: bool) -> Result<String> {
    if json {
        return plan.to_json().context("serialize MigrationPlan");
    }

    let mut out = String::new();
    out.push_str("openlogi migrate plan\n");
    let _ = writeln!(out, "  db: {}", plan.db);
    if let Some(size) = plan.db_size {
        let _ = writeln!(out, "  db size: {size} B");
    }
    for error in &plan.errors {
        let _ = writeln!(out, "  ERROR: {error}");
    }
    let _ = writeln!(out, "  devices: {}", plan.devices.len());
    let _ = writeln!(out, "  profiles: {}", plan.profiles.len());
    let assignments: usize = plan.profiles.iter().map(|p| p.assignments.len()).sum();
    let _ = writeln!(out, "  assignments: {assignments}");
    let _ = writeln!(out, "  unmapped: {}", plan.unmapped_assignments.len());
    if !plan.ok {
        out.push_str("  (plan not built; see errors above)\n");
    }
    Ok(out)
}

/// Render the LGS plan for stdout: the contract §3 JSON as-is with
/// `--json`, a compact human summary otherwise. Diagnostics live outside
/// the plan object (contract §3 `additionalProperties: false`), so the
/// JSON mode prints errors to stderr instead — see `plan_lgs_cmd`.
/// Pure — the caller prints, so tests can assert on the text.
fn render_lgs_plan(out: &lgs_plan::LgsPlanOutput, json: bool) -> Result<String> {
    if json {
        return out.plan.to_json().context("serialize LgsPlan");
    }
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for item in &out.plan.items {
        *counts.entry(item.target.kind).or_insert(0) += 1;
    }
    let mut text = String::new();
    text.push_str("openlogi migrate plan --source lgs\n");
    if let Some(version) = &out.plan.source.version {
        let _ = writeln!(text, "  LGS version: {version}");
    }
    for error in &out.diagnostics.errors {
        let _ = writeln!(text, "  ERROR: {error}");
    }
    let _ = writeln!(text, "  items: {}", out.plan.items.len());
    for (kind, count) in counts {
        let _ = writeln!(text, "    {kind}: {count}");
    }
    for note in &out.diagnostics.notes {
        let _ = writeln!(text, "  {note}");
    }
    if out.diagnostics.errors.is_empty() {
        text.push_str("  (plan built; read-only)\n");
    } else {
        text.push_str("  (plan not built; see errors above)\n");
    }
    Ok(text)
}

/// Render the report for stdout: pretty JSON with `--json`, a compact
/// human summary otherwise. Pure — the caller prints, so tests can assert
/// on the text without touching a terminal.
fn render(report: &DetectionReport, json: bool) -> Result<String> {
    if json {
        return report.to_json().context("serialize DetectionReport");
    }

    let mut out = String::new();
    out.push_str("openlogi migrate detect\n");
    let _ = writeln!(
        out,
        "  G HUB: {}",
        if report.ghub.present {
            "found"
        } else {
            "not found"
        }
    );
    if let Some(db) = &report.ghub.settings_db {
        let _ = writeln!(out, "    {db}");
        if let Some(size) = report.ghub.size_bytes {
            let _ = writeln!(out, "    size: {size} B");
        }
        if let Some(sha) = &report.ghub.sha256 {
            let _ = writeln!(out, "    sha256: {sha}");
        }
        if let Some(wal) = report.ghub.wal_bytes {
            let _ = writeln!(out, "    wal: {wal} B");
        }
        if let Some(version) = report.ghub.user_version {
            let _ = writeln!(out, "    user_version: {version}");
        }
        if !report.ghub.header_ok {
            out.push_str("    WARNING: settings.db is not a readable SQLite header\n");
        }
    }
    let _ = writeln!(
        out,
        "  LGS:   {}",
        if report.lgs.present {
            "found"
        } else {
            "not found"
        }
    );
    if let Some(version) = &report.lgs.version {
        let _ = writeln!(out, "    version: {version}");
    }
    if let Some(dir) = &report.lgs.install_dir {
        let _ = writeln!(out, "    install: {dir}");
    }
    if let Some(dir) = &report.lgs.data_dir {
        let _ = writeln!(out, "    data:    {dir}");
    }
    let _ = writeln!(out, "    profiles: {}", report.lgs.profile_files);
    if report.conflict_ghub_lgs {
        out.push_str(
            "  CONFLICT: G HUB and LGS are both present; pick one with \
             --source before planning\n",
        );
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use clap::{Parser, ValueEnum};
    use gearport_migrate::{
        convert::CONVERT_SCHEMA_VERSION,
        detect::SilentModeMarkers,
        ghub::GhubDetection,
        lgs::LgsDetection,
        plan::{AssignmentPlan, DevicePlan, ProfilePlan, WhitelistInfo},
    };
    use serde_json::Value;
    use std::collections::BTreeMap;
    use std::path::Path;

    use super::super::Command;
    use super::*;

    /// The real `openlogi` parser surface, so tests exercise the shipped
    /// wiring rather than a mocked command tree. `disable_help_subcommand`
    /// - как в живом `Cli`: `help` занята командой советов (AC3).
    #[derive(Parser, Debug)]
    #[command(disable_help_subcommand = true)]
    struct Harness {
        #[command(subcommand)]
        cmd: Command,
    }

    fn parse(args: &[&str]) -> Command {
        Harness::try_parse_from(args).expect("parse").cmd
    }

    /// A not-probed report: nothing installed, nothing probed.
    fn empty_report() -> DetectionReport {
        DetectionReport {
            schema_version: 1,
            kind: "gearport-migration-detection",
            generated_at: "2026-12-28T00:00:00Z".to_string(),
            ghub: GhubDetection::not_probed(),
            lgs: LgsDetection::not_probed(),
            conflict_ghub_lgs: false,
            silent_mode_markers: SilentModeMarkers {
                analytics: 0,
                analytics_first_time: 0,
            },
        }
    }

    #[test]
    fn migrate_detect_is_wired_into_the_command_tree() {
        assert!(matches!(
            parse(&["openlogi", "migrate", "detect"]),
            Command::Migrate(MigrateCmd::Detect(_))
        ));
    }

    #[test]
    fn migrate_detect_defaults_to_both_sources_and_plain_text() {
        let Command::Migrate(MigrateCmd::Detect(args)) = parse(&["openlogi", "migrate", "detect"])
        else {
            panic!("expected migrate detect");
        };
        assert_eq!(args.source, Source::Both, "default source is `both`");
        assert!(!args.json);
    }

    #[test]
    fn migrate_detect_accepts_source_and_json_flags() {
        let Command::Migrate(MigrateCmd::Detect(args)) =
            parse(&["openlogi", "migrate", "detect", "--source", "lgs", "--json"])
        else {
            panic!("expected migrate detect");
        };
        assert_eq!(args.source, Source::Lgs);
        assert!(args.json);

        let Command::Migrate(MigrateCmd::Detect(args)) =
            parse(&["openlogi", "migrate", "detect", "--source", "ghub"])
        else {
            panic!("expected migrate detect");
        };
        assert_eq!(args.source, Source::Ghub);
        assert!(!args.json);
    }

    #[test]
    fn migrate_detect_rejects_an_unknown_source() {
        Harness::try_parse_from(["openlogi", "migrate", "detect", "--source", "nope"])
            .expect_err("an unknown source must be rejected");
    }

    #[test]
    fn migrate_detect_help_discloses_the_source_and_json_flags() {
        let help = Harness::try_parse_from(["openlogi", "migrate", "detect", "--help"])
            .expect_err("help exits without probing");
        let text = help.to_string();
        assert!(text.contains("--source"), "missing --source: {text}");
        assert!(text.contains("--json"), "missing --json: {text}");
    }

    #[test]
    fn render_json_is_contract_shaped() {
        let report = empty_report();
        let json = render(&report, true).expect("JSON render");
        let value: serde_json::Value = serde_json::from_str(&json).expect("parse");
        assert_eq!(value["schema_version"], 1);
        assert_eq!(value["kind"], "gearport-migration-detection");
        assert_eq!(value["ghub"]["present"], false);
        assert_eq!(value["lgs"]["present"], false);
        assert_eq!(value["conflict_ghub_lgs"], false);
        assert_eq!(value["silent_mode_markers"]["analytics"], 0);
        assert_eq!(value["silent_mode_markers"]["analytics_first_time"], 0);
    }

    #[test]
    fn render_human_lists_both_sources_and_the_conflict_warning() {
        let mut report = empty_report();
        let text = render(&report, false).expect("human render");
        assert!(text.contains("G HUB: not found"), "{text}");
        assert!(text.contains("LGS:   not found"), "{text}");
        assert!(!text.contains("CONFLICT"), "{text}");

        report.ghub.present = true;
        report.lgs.present = true;
        report.conflict_ghub_lgs = true;
        let text = render(&report, false).expect("human render");
        assert!(text.contains("CONFLICT"), "{text}");
        // A conflict is only a warning in the human output; the exit code
        // decision lives in the contract predicate, tested below.
        assert!(found_any(&report));
    }

    #[test]
    fn found_any_is_the_contract_section_7_exit_predicate() {
        assert!(!found_any(&empty_report()), "nothing installed is exit 2");
        let mut report = empty_report();
        report.ghub.present = true;
        assert!(found_any(&report));
        report.ghub.present = false;
        report.lgs.present = true;
        assert!(found_any(&report));
    }

    #[test]
    fn source_values_are_the_contract_cli_surface() {
        assert!(Source::value_variants().contains(&Source::Ghub));
        assert!(Source::value_variants().contains(&Source::Lgs));
        assert!(Source::value_variants().contains(&Source::Both));
    }

    #[test]
    fn migrate_plan_is_wired_into_the_command_tree() {
        assert!(matches!(
            parse(&["openlogi", "migrate", "plan"]),
            Command::Migrate(MigrateCmd::Plan(_))
        ));
    }

    #[test]
    fn migrate_plan_defaults_to_the_standard_db_ghub_source_and_plain_text() {
        let Command::Migrate(MigrateCmd::Plan(args)) = parse(&["openlogi", "migrate", "plan"])
        else {
            panic!("expected migrate plan");
        };
        assert_eq!(args.source, None, "по умолчанию источник не выбран");
        assert!(
            args.db.is_none(),
            "the default db path is resolved at run time"
        );
        assert!(!args.json);
    }

    #[test]
    fn migrate_plan_source_is_a_single_source_choice() {
        // `plan`, в отличие от `detect`, не принимает `both`: плана
        // «по двум источникам сразу» не бывает.
        assert!(PlanSource::value_variants().contains(&PlanSource::Ghub));
        assert!(PlanSource::value_variants().contains(&PlanSource::Lgs));
        assert_eq!(PlanSource::value_variants().len(), 2);
        Harness::try_parse_from(["openlogi", "migrate", "plan", "--source", "both"])
            .expect_err("`both` не значение `plan --source`");
    }

    #[test]
    fn migrate_plan_accepts_source_db_and_json_flags() {
        let Command::Migrate(MigrateCmd::Plan(args)) = parse(&[
            "openlogi", "migrate", "plan", "--source", "lgs", "--db", "C:/lgs", "--json",
        ]) else {
            panic!("expected migrate plan");
        };
        assert_eq!(args.source, Some(PlanSource::Lgs));
        assert_eq!(args.db, Some(PathBuf::from("C:/lgs")));
        assert!(args.json);
    }

    #[test]
    fn migrate_plan_rejects_an_unknown_source() {
        Harness::try_parse_from(["openlogi", "migrate", "plan", "--source", "nope"])
            .expect_err("неизвестный источник обязан быть отклонён");
    }

    /// §7, код 3: конфликт `ghub_lgs` существует, только если найдены
    /// ОБА источника и оператор не сделал явный выбор (`--source` или
    /// `--db`). Чистая предикат-часть - хост не трогаем.
    #[test]
    fn source_conflict_requires_both_present_and_no_explicit_choice() {
        // Оба найдены, выбора нет - конфликт.
        assert!(source_conflict(None, None, true, true));
        // Явный `--source` разрешает конфликт.
        assert!(!source_conflict(Some(PlanSource::Ghub), None, true, true));
        assert!(!source_conflict(Some(PlanSource::Lgs), None, true, true));
        // Явный `--db` тоже разрешает (цель уже указана оператором).
        let lgs = PathBuf::from("C:/lgs");
        assert!(!source_conflict(None, Some(&lgs), true, true));
        // Меньше двух найденных источников - не конфликт.
        assert!(!source_conflict(None, None, true, false));
        assert!(!source_conflict(None, None, false, true));
        assert!(!source_conflict(None, None, false, false));
    }

    #[test]
    fn convert_source_selects_ghub_or_lgs_and_defaults_to_unselected() {
        let Command::Migrate(MigrateCmd::Convert(args)) =
            parse(&["openlogi", "migrate", "convert", "--out", "config.toml"])
        else {
            panic!("expected migrate convert");
        };
        assert_eq!(args.source, None, "по умолчанию источник не выбран");

        let Command::Migrate(MigrateCmd::Convert(args)) = parse(&[
            "openlogi",
            "migrate",
            "convert",
            "--source",
            "lgs",
            "--out",
            "config.toml",
        ]) else {
            panic!("expected migrate convert");
        };
        assert_eq!(args.source, Some(PlanSource::Lgs));

        let Command::Migrate(MigrateCmd::Convert(args)) = parse(&[
            "openlogi",
            "migrate",
            "convert",
            "--source",
            "ghub",
            "--out",
            "config.toml",
        ]) else {
            panic!("expected migrate convert");
        };
        assert_eq!(args.source, Some(PlanSource::Ghub));

        Harness::try_parse_from([
            "openlogi", "migrate", "convert", "--source", "both", "--out", "x.toml",
        ])
        .expect_err("`both` не значение `convert --source`");
    }

    #[test]
    fn migrate_plan_help_discloses_the_source_db_and_json_flags() {
        let help = Harness::try_parse_from(["openlogi", "migrate", "plan", "--help"])
            .expect_err("help exits without planning");
        let text = help.to_string();
        assert!(text.contains("--source"), "missing --source: {text}");
        assert!(text.contains("--db"), "missing --db: {text}");
        assert!(text.contains("--json"), "missing --json: {text}");
    }

    /// A plan built from a missing database: read-only, errors recorded,
    /// `ok = false`. No file is created or touched.
    fn failing_plan() -> MigrationPlan {
        plan::plan(std::path::Path::new("no/such/settings.db"))
    }

    #[test]
    fn render_plan_json_is_contract_shaped() {
        let pl = failing_plan();
        let json = render_plan(&pl, true).expect("JSON render");
        let value: serde_json::Value = serde_json::from_str(&json).expect("parse");
        assert_eq!(value["ok"], false);
        assert_eq!(value["tool"], "migrate_plan");
        assert!(value["errors"].is_array());
        assert!(!value["errors"][0].is_null(), "errors must be surfaced");
    }

    #[test]
    fn render_plan_human_reports_errors_and_the_not_built_marker() {
        let pl = failing_plan();
        let text = render_plan(&pl, false).expect("human render");
        assert!(text.contains("openlogi migrate plan"), "{text}");
        assert!(text.contains("ERROR:"), "errors must be surfaced: {text}");
        assert!(
            text.contains("(plan not built"),
            "a failed plan must be visibly incomplete: {text}"
        );
        assert!(!pl.ok, "a missing db never builds");
    }

    #[test]
    fn migrate_plan_run_on_a_missing_db_reports_exit_two() {
        let code = MigrateCmd::Plan(PlanArgs {
            source: Some(PlanSource::Ghub),
            db: Some(PathBuf::from("no/such/settings.db")),
            json: false,
        })
        .run()
        .expect("run");
        assert_eq!(code, ExitCode::from(2), "contract §7: 2 — нет источника");
    }

    /// Минимальный валидный LGS-каталог: `settings.json` + один профильный
    /// XML (фикстуры - как в `lgs_plan::tests`, но сжимены до нужного).
    fn sample_lgs_dir(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "gearport-cli-wp7-lgs-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs())
        ));
        std::fs::create_dir_all(root.join("profiles")).expect("каталог LGS");
        std::fs::write(
            root.join("settings.json"),
            r#"{"current_profile_id":"{00000000-0000-0000-0000-000000000001}","profiler":{"defaultProfile":"{00000000-0000-0000-0000-000000000001}"},"mainapp":{"autostart":true}}"#,
        )
        .expect("settings.json");
        std::fs::write(
            root.join("profiles")
                .join("{00000000-0000-0000-0000-000000000001}.xml"),
            r#"<?xml version="1.0" encoding="utf-8"?>
<profiles xmlns="http://www.logitech.com/Cassandra/2010.7/Profile">
  <profile name="Test" guid="{00000000-0000-0000-0000-000000000001}">
    <macros>
      <macro name="One" guid="{11111111-1111-1111-1111-111111111111}" repeatmode="holdToRepeat">
        <keystroke xmlns="http://www.logitech.com/Cassandra/2010.1/Macros/Keystroke">
          <key value="A"/>
        </keystroke>
      </macro>
    </macros>
    <assignments devicecategory="Logitech.Gaming.Mouse">
      <assignment shiftstate="1" contextid="G1" macroguid="{11111111-1111-1111-1111-111111111111}"/>
    </assignments>
  </profile>
</profiles>"#,
        )
        .expect("profile xml");
        root
    }

    #[test]
    fn migrate_plan_lgs_run_builds_a_valid_plan_and_exits_zero() {
        let root = sample_lgs_dir("ok");
        let code = MigrateCmd::Plan(PlanArgs {
            source: Some(PlanSource::Lgs),
            db: Some(root.clone()),
            json: true,
        })
        .run()
        .expect("run");
        assert_eq!(
            code,
            ExitCode::SUCCESS,
            "валидный LGS-каталог строит план - код 0"
        );
        // Плечо вывода не перехватываем; проверяем библиотекой - тот же
        // путь, что и команда: каталог exists -> build читает только его.
        let out = lgs_plan::plan_lgs(&root);
        assert!(
            out.diagnostics.errors.is_empty(),
            "{:?}",
            out.diagnostics.errors
        );
        assert!(!out.plan.items.is_empty(), "план непустой");
        assert_eq!(out.plan.source.id, "lgs");
        assert_eq!(out.plan.kind, "gearport-migration-plan");
        // План проходит валидацию песочницы (форма §3).
        let plan_json = out.plan.to_json().expect("plan to_json");
        let json: serde_json::Value = serde_json::from_str(&plan_json).expect("json");
        let errs = sandbox::validate_plan(&json);
        assert!(errs.is_empty(), "форма плана невалидна: {errs:?}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn migrate_plan_lgs_run_on_a_missing_dir_reports_exit_two() {
        let root = std::env::temp_dir().join(format!(
            "gearport-cli-wp7-lgs-missing-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs())
        ));
        let code = MigrateCmd::Plan(PlanArgs {
            source: Some(PlanSource::Lgs),
            db: Some(root),
            json: false,
        })
        .run()
        .expect("run");
        assert_eq!(code, ExitCode::from(2), "§7: каталог LGS не найден - код 2");
    }

    /// Полный путь `--source lgs`: `lgs_plan::plan_lgs` строит план из
    /// каталога, `convert::convert_lgs` собирает конфиг и пишет TOML в
    /// `--out` (тот же шлей вывода, что и у G HUB) - код 0.
    #[test]
    fn convert_source_lg_end_to_end_writes_valid_toml() {
        let root = sample_lgs_dir("convert-e2e");
        let out_root = temp_sandbox("convert-e2e-out");
        let out = out_root.join("gearport-config.toml");
        let code = MigrateCmd::Convert(ConvertArgs {
            source: Some(PlanSource::Lgs),
            db: Some(root.clone()),
            out: out.clone(),
            force: false,
            json: false,
        })
        .run()
        .expect("run");
        assert_eq!(code, ExitCode::SUCCESS, "LGS-конвертация - код 0");
        assert!(out.is_file(), "файл записан в --out");
        let text = std::fs::read_to_string(&out).expect("read");
        let parsed = ConvertedConfig::from_toml(&text).expect("TOML парсится");
        assert_eq!(parsed.schema_version, CONVERT_SCHEMA_VERSION);
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&out_root);
    }

    /// `--source lgs` с отсутствующим каталогом: диагностика - в
    /// stderr, отказ до записи, код 2 (§7: нет источника).
    #[test]
    fn convert_source_lg_on_missing_dir_reports_exit_two() {
        let missing = std::env::temp_dir().join(format!(
            "gearport-cli-wp7-lgs-conv-missing-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs())
        ));
        let out_root = temp_sandbox("convert-lgs-missing-out");
        let out = out_root.join("gearport-config.toml");
        let code = MigrateCmd::Convert(ConvertArgs {
            source: Some(PlanSource::Lgs),
            db: Some(missing),
            out: out.clone(),
            force: false,
            json: false,
        })
        .run()
        .expect("run");
        assert_eq!(code, ExitCode::from(2), "§7: каталог LGS не найден - код 2");
        assert!(!out.exists(), "отказ до записи файла");
        let _ = std::fs::remove_dir_all(&out_root);
    }

    #[test]
    fn render_lgs_plan_human_lists_version_items_and_errors() {
        let root = sample_lgs_dir("human");
        let out = lgs_plan::plan_lgs(&root);
        let text = render_lgs_plan(&out, false).expect("render");
        assert!(
            text.contains("openlogi migrate plan --source lgs"),
            "{text}"
        );
        assert!(text.contains("items:"), "{text}");
        assert!(out.diagnostics.errors.is_empty());
        let mut bad = lgs_plan::plan_lgs(Path::new("no/such/lgs"));
        bad.diagnostics.errors.push("тестовая ошибка".to_string());
        let text = render_lgs_plan(&bad, false).expect("render");
        assert!(text.contains("ERROR: тестовая ошибка"), "{text}");
        assert!(text.contains("(plan not built"), "{text}");
        let _ = std::fs::remove_dir_all(&root);
    }

    fn temp_sandbox(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "gearport-cli-wp7-apply-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs())
        ));
        std::fs::create_dir_all(&root).expect("temp root");
        root
    }

    fn write_demo_plan(path: &Path) {
        std::fs::write(
            path,
            serde_json::to_vec_pretty(&gearport_migrate::sandbox::demo_plan())
                .expect("serialize demo plan"),
        )
        .expect("write demo plan");
    }

    #[test]
    fn migrate_apply_is_wired_into_the_command_tree() {
        assert!(matches!(
            parse(&[
                "openlogi",
                "migrate",
                "apply",
                "--plan",
                "plan.json",
                "--sandbox",
                "sbx",
            ]),
            Command::Migrate(MigrateCmd::Apply(_))
        ));
    }

    #[test]
    fn migrate_apply_defaults_are_the_contract_surface() {
        let Command::Migrate(MigrateCmd::Apply(args)) = parse(&[
            "openlogi",
            "migrate",
            "apply",
            "--plan",
            "plan.json",
            "--sandbox",
            "sbx",
        ]) else {
            panic!("expected migrate apply");
        };
        assert_eq!(args.plan, PathBuf::from("plan.json"));
        assert_eq!(args.sandbox, PathBuf::from("sbx"));
        assert!(!args.force, "default: не форсировать");
        assert_eq!(args.max_age, 24.0, "§1.3: по умолчанию 24 ч");
        assert!(!args.json);
    }

    #[test]
    fn migrate_apply_accepts_force_max_age_and_json() {
        let Command::Migrate(MigrateCmd::Apply(args)) = parse(&[
            "openlogi",
            "migrate",
            "apply",
            "--plan",
            "plan.json",
            "--sandbox",
            "sbx",
            "--force",
            "--max-age",
            "48",
            "--json",
        ]) else {
            panic!("expected migrate apply");
        };
        assert!(args.force);
        assert_eq!(args.max_age, 48.0);
        assert!(args.json);
    }

    #[test]
    fn migrate_apply_requires_plan_and_sandbox() {
        Harness::try_parse_from(["openlogi", "migrate", "apply"]).expect_err("--plan обязателен");
        Harness::try_parse_from(["openlogi", "migrate", "apply", "--plan", "p.json"])
            .expect_err("--sandbox обязателен");
    }

    #[test]
    fn migrate_apply_help_discloses_the_flags() {
        let help = Harness::try_parse_from(["openlogi", "migrate", "apply", "--help"])
            .expect_err("help exits without applying");
        let text = help.to_string();
        assert!(text.contains("--plan"), "missing --plan: {text}");
        assert!(text.contains("--sandbox"), "missing --sandbox: {text}");
        assert!(text.contains("--json"), "missing --json: {text}");
    }

    fn sample_apply_report() -> ApplyReport {
        use gearport_migrate::sandbox::WroteEntry;
        ApplyReport {
            kind: "gearport-sandbox-apply-report",
            schema_version: 1,
            plan_sha256: "a".repeat(64),
            sandbox: "C:/sbx".to_string(),
            forced: false,
            ok: true,
            written: vec![WroteEntry {
                id: "p1".to_string(),
                path: "profiles/main/profile.json".to_string(),
                sha256: "b".repeat(64),
            }],
            skipped: vec![],
            failed: vec![],
            note: None,
        }
    }

    #[test]
    fn render_apply_human_shows_counts_and_rollback_status() {
        let text = render_apply(&sample_apply_report(), false).expect("render");
        assert!(text.contains("openlogi migrate apply"), "{text}");
        assert!(text.contains("written: 1"), "{text}");
        assert!(text.contains("p1 -> profiles/main/profile.json"), "{text}");
        assert!(text.contains("skipped: 0"), "{text}");
        assert!(text.contains("failed: 0"), "{text}");
        assert!(
            text.contains("verify: OK") && text.contains("rollback"),
            "статус verify/rollback обязан быть на печати: {text}"
        );
    }

    #[test]
    fn render_apply_json_is_contract_shaped() {
        let json = render_apply(&sample_apply_report(), true).expect("json render");
        let value: serde_json::Value = serde_json::from_str(&json).expect("parse");
        assert_eq!(value["kind"], "gearport-sandbox-apply-report");
        assert_eq!(value["schema_version"], 1);
        assert_eq!(value["ok"], true);
        assert_eq!(value["written"][0]["id"], "p1");
        let failed = value["failed"].as_array().expect("failed[]");
        assert_eq!(failed.len(), 0);
    }

    #[test]
    fn render_apply_reports_partial_failure() {
        let mut report = sample_apply_report();
        report.ok = false;
        report.written.clear();
        report.failed.push(gearport_migrate::sandbox::FailedEntry {
            id: "p1".to_string(),
            reason: "IO".to_string(),
        });
        let text = render_apply(&report, false).expect("render");
        assert!(text.contains("verify: FAILED"), "{text}");
        assert!(text.contains("code 5"), "{text}");
        assert_eq!(report.exit_code(), 5, "§7: частичная запись - код 5");
    }

    #[test]
    fn render_verify_lists_mismatches_and_exit_code() {
        use gearport_migrate::sandbox::Mismatch;
        let mut report = VerifyReport {
            kind: "gearport-migration-verify-report",
            schema_version: 1,
            ok: true,
            checked: 1,
            mismatches: vec![],
        };
        let text = render_verify(&report, false).expect("render");
        assert!(text.contains("checked: 1"), "{text}");
        assert!(text.contains("OK"), "{text}");
        assert!(report.ok);
        report.ok = false;
        report.mismatches.push(Mismatch {
            item_id: "p1".to_string(),
            problem: "sha256 не совпал".to_string(),
            path: "profiles/main/profile.json".to_string(),
            expected: Some("a".repeat(64)),
            actual: Some("b".repeat(64)),
        });
        let text = render_verify(&report, false).expect("render");
        assert!(text.contains("MISMATCH p1"), "{text}");
        assert!(text.contains("expected:"), "{text}");
        assert_eq!(report.exit_code(), 6, "§7: расхождение - код 6");
        assert!(text.contains("(code 6)"), "{text}");
    }

    #[test]
    fn apply_run_writes_targets_verifies_and_is_idempotent() {
        let root = temp_sandbox("run");
        let plan = root.join("plan.json");
        let sandbox = root.join("sandbox");
        write_demo_plan(&plan);
        // Первый прогон: запись, верификация, статус на печать.
        let code = MigrateCmd::Apply(ApplyArgs {
            plan: plan.clone(),
            sandbox: sandbox.clone(),
            force: false,
            max_age: 24.0,
            json: false,
        })
        .run()
        .expect("apply run");
        assert_eq!(code, ExitCode::SUCCESS);
        for target in [
            sandbox.join("profiles/main/profile.json"),
            sandbox.join("profiles/main/dpi.json"),
            sandbox.join("settings/autostart.json"),
        ] {
            assert!(target.is_file(), "цель {} записана", target.display());
        }
        assert!(sandbox.join(".gearport/apply-state.json").is_file());
        assert!(sandbox.join(".gearport/apply-report.json").is_file());
        // Повторный прогон: идемпотентен (§0.4), файлы не меняются.
        let before = std::fs::read(sandbox.join("profiles/main/profile.json")).expect("read");
        let code = MigrateCmd::Apply(ApplyArgs {
            plan: plan.clone(),
            sandbox: sandbox.clone(),
            force: false,
            max_age: 24.0,
            json: false,
        })
        .run()
        .expect("повторный apply");
        assert_eq!(code, ExitCode::SUCCESS);
        let after = std::fs::read(sandbox.join("profiles/main/profile.json")).expect("read");
        assert_eq!(before, after, "идемпотентность: файлы не меняются");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn apply_run_reports_expire_exit_four() {
        // План с `built_at` в 2020 году - просрочен, без `--force`
        // `apply_sandbox` отказывает до записи (код 4, §7).
        let root = temp_sandbox("expired");
        let plan = root.join("plan.json");
        let mut demo = gearport_migrate::sandbox::demo_plan();
        demo["built_at"] = serde_json::json!("2020-01-01T00:00:00Z");
        std::fs::write(
            &plan,
            serde_json::to_vec_pretty(&demo).expect("сериализовать план"),
        )
        .expect("записать план");
        let sandbox = root.join("sandbox");
        let code = MigrateCmd::Apply(ApplyArgs {
            plan,
            sandbox: sandbox.clone(),
            force: false,
            max_age: 24.0,
            json: false,
        })
        .run()
        .expect("run");
        assert_eq!(code, ExitCode::from(4), "§7: просроченный план - код 4");
        // Отказ до записи: песочница не создана.
        assert!(!sandbox.exists(), "просроченный план не должен писать");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn apply_run_on_a_missing_plan_reports_exit_two() {
        let root = temp_sandbox("missing");
        let code = MigrateCmd::Apply(ApplyArgs {
            plan: root.join("no-such-plan.json"),
            sandbox: root.join("sandbox"),
            force: false,
            max_age: 24.0,
            json: false,
        })
        .run()
        .expect("run");
        assert_eq!(code, ExitCode::from(2), "§7: план не найден - код 2");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn apply_run_on_an_invalid_plan_reports_exit_two() {
        // Невалидный план (нет обязательных полей §3) - отказ до записи.
        let root = temp_sandbox("invalid");
        let plan = root.join("bad-plan.json");
        std::fs::write(&plan, "{\"kind\": \"not-a-plan\"}").expect("записать план");
        let sandbox = root.join("sandbox");
        let code = MigrateCmd::Apply(ApplyArgs {
            plan,
            sandbox: sandbox.clone(),
            force: false,
            max_age: 24.0,
            json: false,
        })
        .run()
        .expect("run");
        assert_eq!(code, ExitCode::from(2), "§7: невалидный план - код 2");
        assert!(!sandbox.exists(), "невалидный план не должен писать");
        let _ = std::fs::remove_dir_all(&root);
    }

    // === migrate convert ===

    #[test]
    fn convert_is_wired_into_the_command_tree() {
        assert!(matches!(
            parse(&["openlogi", "migrate", "convert", "--out", "config.toml"]),
            Command::Migrate(MigrateCmd::Convert(_))
        ));
    }

    #[test]
    fn convert_defaults_to_the_standard_db_path_and_plain_summary() {
        let Command::Migrate(MigrateCmd::Convert(args)) =
            parse(&["openlogi", "migrate", "convert", "--out", "config.toml"])
        else {
            panic!("expected migrate convert");
        };
        assert!(
            args.db.is_none(),
            "the default db path is resolved at run time"
        );
        assert_eq!(args.out, PathBuf::from("config.toml"));
        assert!(!args.force, "overwrite is opt-in");
        assert!(!args.json, "the summary defaults to text");
    }

    #[test]
    fn convert_accepts_db_out_force_and_json_flags() {
        let Command::Migrate(MigrateCmd::Convert(args)) = parse(&[
            "openlogi",
            "migrate",
            "convert",
            "--db",
            "C:/db/settings.db",
            "--out",
            "C:/out/config.toml",
            "--force",
            "--json",
        ]) else {
            panic!("expected migrate convert");
        };
        assert_eq!(args.db, Some(PathBuf::from("C:/db/settings.db")));
        assert_eq!(args.out, PathBuf::from("C:/out/config.toml"));
        assert!(args.force);
        assert!(args.json);
    }

    #[test]
    fn convert_requires_out() {
        Harness::try_parse_from(["openlogi", "migrate", "convert"]).expect_err("--out обязателен");
    }

    #[test]
    fn convert_help_discloses_the_flags() {
        let help = Harness::try_parse_from(["openlogi", "migrate", "convert", "--help"])
            .expect_err("help exits before any work");
        let text = help.to_string();
        assert!(text.contains("--db"), "missing --db: {text}");
        assert!(text.contains("--out"), "missing --out: {text}");
        assert!(text.contains("--force"), "missing --force: {text}");
        assert!(text.contains("--json"), "missing --json: {text}");
    }

    /// Минимальный [`MigrationPlan`], пригодный для проверки записи:
    /// одно устройство `g502x-lightspeed` и одна `verified`-привязка.
    fn sample_convert_plan() -> MigrationPlan {
        let mut device: DevicePlan = BTreeMap::new();
        device.insert(
            "modelId".to_string(),
            Value::String("g502x-lightspeed".to_string()),
        );
        device.insert("plan_type".to_string(), Value::String("mouse".to_string()));
        let assignment = AssignmentPlan {
            slot_id: Some("g502x-lightspeed_g6_m1".to_string()),
            card_id: Some("card-1".to_string()),
            card_in_db: true,
            gearport_control: "ButtonId::G6".to_string(),
            confidence: "verified".to_string(),
            modifiers: None,
            reason: None,
        };
        let profile = ProfilePlan {
            id: Some("profile-1".to_string()),
            name: Some("Default".to_string()),
            application_id: None,
            active_for_application: Some(true),
            assignments: vec![assignment],
        };
        MigrationPlan {
            tool: "migrate_plan",
            db: "settings.db".to_string(),
            db_size: None,
            ok: true,
            errors: vec![],
            tables_used: vec![],
            tables_not_whitelisted: vec![],
            whitelist: WhitelistInfo {
                tables: BTreeMap::new(),
                blob_keys: vec![],
                slot_map: BTreeMap::new(),
            },
            devices: vec![device],
            profiles: vec![profile],
            unmapped_assignments: vec![],
            notes: vec![],
        }
    }

    #[test]
    fn convert_end_to_end_writes_valid_toml_to_out() {
        let root = temp_sandbox("convert-e2e");
        let out = root.join("gearport-config.toml");
        let code = run_convert(&sample_convert_plan(), &out, false, false).expect("run");
        assert_eq!(code, ExitCode::SUCCESS, "успешная конвертация - код 0");
        assert!(out.exists(), "файл записан в --out");
        let text = std::fs::read_to_string(&out).expect("read");
        // пара ключ-значение до таблицы (требование TOML)
        assert!(text.contains("schema_version = 11"), "{text}");
        // устройство перенесено
        assert!(text.contains("g502x-lightspeed"), "{text}");
        assert!(text.contains("card-1"), "{text}");
        // обратная десериализация - контракт не потерялся
        let parsed = ConvertedConfig::from_toml(&text).expect("from_toml");
        assert_eq!(parsed.schema_version, CONVERT_SCHEMA_VERSION);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn convert_refuses_existing_file_without_force() {
        let root = temp_sandbox("convert-refuse");
        let out = root.join("gearport-config.toml");
        std::fs::write(&out, "pre-existing\n").expect("записать заглушку");
        let err = run_convert(&sample_convert_plan(), &out, false, false)
            .expect_err("существующий файл без --force - ошибка");
        let msg = format!("{err:?}");
        assert!(msg.contains("уже существует"), "{msg}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn convert_roundtrips_devices() {
        // прямым вызовом - план -> конфиг -> формат
        let cfg = convert::convert(&sample_convert_plan()).expect("convert");
        assert_eq!(cfg.devices.len(), 1);
        assert!(cfg.devices.contains_key("g502x-lightspeed"));
        let toml = cfg.to_toml().expect("to_toml");
        let parsed = ConvertedConfig::from_toml(&toml).expect("from_toml");
        assert_eq!(
            parsed.devices.keys().cloned().collect::<Vec<_>>(),
            vec!["g502x-lightspeed"]
        );
    }

    #[test]
    fn convert_run_on_a_missing_db_reports_exit_two() {
        // Полный путь команды: `settings.db` не найден. Отказ до записи:
        // файл не создаётся.
        let root = temp_sandbox("convert-missing-db");
        let out = root.join("gearport-config.toml");
        let code = MigrateCmd::Convert(ConvertArgs {
            source: Some(PlanSource::Ghub),
            db: Some(PathBuf::from("no/such/settings.db")),
            out: out.clone(),
            force: false,
            json: false,
        })
        .run()
        .expect("run");
        assert_eq!(code, ExitCode::from(2), "§7: нет источника - код 2");
        assert!(!out.exists(), "отказ до записи файла");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// F-1 (`bugs-wave46-1-cli.md`): проверка `--out` против реальных
    /// конфиг-каталогов должна схлопывать `..`-ходы, регистр и
    /// канонические формы; раньше `Path::starts_with` сравнивал
    /// побайтово, и обход был тривиален.
    #[test]
    fn convert_run_rejects_out_path_names_real_config_dir() {
        let root = temp_sandbox("convert-reject");
        let fake_cfg = root.join("real-config");
        std::fs::create_dir_all(&fake_cfg).expect("каталог");
        let forbidden = [fake_cfg.clone()];

        // Обычный путь внутри - отклоняется, файл не создан.
        let inside = fake_cfg.join("gearport-config.toml");
        let code = run_convert_with_forbidden(
            &sample_convert_plan(),
            &inside,
            false,
            false,
            Some(&forbidden),
        )
        .expect("run");
        assert_eq!(code, ExitCode::from(2), "внутри конфиг-каталога - код 2");
        assert!(!inside.exists(), "отказ до записи");

        // `..`-ход: канонически тот же каталог - отклоняется.
        let dotdot = fake_cfg.join("..").join("real-config").join("evil.toml");
        let code = run_convert_with_forbidden(
            &sample_convert_plan(),
            &dotdot,
            false,
            false,
            Some(&forbidden),
        )
        .expect("run");
        assert_eq!(code, ExitCode::from(2), "..-ход не обходит проверку");
        assert!(!dotdot.exists(), "отказ до записи");

        // Иной регистр пути: на Windows канонизируется в тот же
        // каталог - отклоняется.
        #[cfg(windows)]
        {
            let odd_case = PathBuf::from(fake_cfg.to_string_lossy().to_uppercase())
                .join("gearport-config.toml");
            let code = run_convert_with_forbidden(
                &sample_convert_plan(),
                &odd_case,
                false,
                false,
                Some(&forbidden),
            )
            .expect("run");
            assert_eq!(code, ExitCode::from(2), "регистр не обходит проверку");
            assert!(!odd_case.exists(), "отказ до записи");
        }

        // Путь вне конфиг-каталога - проходит проверка и код 0.
        let outside = root.join("outside").join("gearport-config.toml");
        let code = run_convert_with_forbidden(
            &sample_convert_plan(),
            &outside,
            false,
            false,
            Some(&forbidden),
        )
        .expect("run");
        assert_eq!(code, ExitCode::SUCCESS, "путь вне конфиг-каталога - код 0");
        assert!(outside.exists(), "запись вне конфиг-каталога допустима");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// finding cli-F6 (`docs/reports/bugs-summary.md`): `convert
    /// --force` не затирает прежний `.bak` - каждый `.bak` уникален,
    /// пре-копия не теряется при повторной конвертации.
    #[test]
    fn backup_path_is_unique_and_convert_force_keeps_the_first_backup() {
        let root = temp_sandbox("convert-backup");
        let dir = root.join("out");
        std::fs::create_dir_all(&dir).expect("каталог");
        let target = dir.join("gearport-config.toml");
        std::fs::write(&target, b"first draft").expect("исходный черновик");

        // Первый --force: .bak появляется рядом с целью.
        write_output_atomically(&target, "second draft", true).expect("первая запись");
        let first_backup = dir.join("gearport-config.toml.bak");
        assert_eq!(
            std::fs::read_to_string(&first_backup).expect("бэкап"),
            "first draft",
            "прежний черновик сохранён"
        );
        assert_eq!(
            std::fs::read_to_string(&target).expect("цель"),
            "second draft"
        );

        // Второй --force: прежний .bak не затирается, берётся новый путь.
        // До записи `backup_path` обещает уникальный путь для коллизии.
        assert_eq!(
            backup_path(&target),
            dir.join("gearport-config.toml-2.bak"),
            "коллизия `.bak` даёт `-2.bak` (cli-F6)"
        );
        std::fs::write(&target, b"third draft").expect("третий черновик");
        write_output_atomically(&target, "fourth draft", true).expect("вторая запись");
        assert_eq!(
            std::fs::read_to_string(&first_backup).expect("первый бэкап"),
            "first draft",
            "первый .bak не затирается (cli-F6)"
        );
        let second_backup = dir.join("gearport-config.toml-2.bak");
        assert_eq!(
            std::fs::read_to_string(&second_backup).expect("второй бэкап"),
            "third draft",
            "вторая пре-копия на уникальном пути"
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn render_convert_json_is_contract_shaped() {
        let config = convert::convert(&sample_convert_plan()).expect("convert");
        let text = render_convert(&config, Path::new("sbx/config.toml"), true).expect("json");
        let value: serde_json::Value = serde_json::from_str(&text).expect("parse");
        assert_eq!(value["kind"], "gearport-converted-config");
        assert_eq!(value["schema_version"], 11);
        assert_eq!(
            value["out"], "sbx/config.toml",
            "путь обязан быть на печати"
        );
        assert_eq!(value["devices"], 1);
        assert_eq!(value["bindings"], 1);
        assert_eq!(
            value["notes"]
                .as_array()
                .map_or(0, Vec::<serde_json::Value>::len),
            2
        );
    }

    #[test]
    fn convert_unbuilt_plan_reports_exit_two() {
        let root = temp_sandbox("convert-unbuilt");
        let mut plan = sample_convert_plan();
        plan.ok = false;
        plan.errors = vec!["источник не найден".to_string()];
        let out = root.join("gearport-config.toml");
        let code = run_convert(&plan, &out, false, false).expect("run");
        assert_eq!(code, ExitCode::from(2), "§7: источник не найден - код 2");
        assert!(!out.exists(), "ошибка не должна писать файл");
        let _ = std::fs::remove_dir_all(&root);
    }

    // === волна 25: verify / rollback / пре-копия / схема ===

    /// [`openlogi_core::config::SCHEMA_VERSION`] - владелец номера
    /// схемы формата; [`CONVERT_SCHEMA_VERSION`] обязан зеркалить его
    /// (волна12-находка: дублируемое решение без стража).
    #[test]
    fn convert_schema_version_mirrors_openlogi_core_owner() {
        assert_eq!(
            CONVERT_SCHEMA_VERSION,
            openlogi_core::config::SCHEMA_VERSION,
            "CONVERT_SCHEMA_VERSION рассинхронизирован с владельцем схемы"
        );
    }

    #[test]
    fn migrate_verify_is_wired_into_the_command_tree() {
        assert!(matches!(
            parse(&["openlogi", "migrate", "verify", "--sandbox", "sbx",]),
            Command::Migrate(MigrateCmd::Verify(_))
        ));
    }

    #[test]
    fn migrate_verify_defaults_to_plain_text() {
        let Command::Migrate(MigrateCmd::Verify(args)) =
            parse(&["openlogi", "migrate", "verify", "--sandbox", "sbx"])
        else {
            panic!("expected migrate verify");
        };
        assert_eq!(args.sandbox, PathBuf::from("sbx"));
        assert!(!args.json);
    }

    #[test]
    fn migrate_verify_requires_sandbox_and_discloses_flags() {
        Harness::try_parse_from(["openlogi", "migrate", "verify"])
            .expect_err("--sandbox обязателен");
        let help = Harness::try_parse_from(["openlogi", "migrate", "verify", "--help"])
            .expect_err("help exits without verifying");
        let text = help.to_string();
        assert!(text.contains("--sandbox"), "missing --sandbox: {text}");
        assert!(text.contains("--json"), "missing --json: {text}");
    }

    #[test]
    fn migrate_rollback_is_wired_into_the_command_tree() {
        assert!(matches!(
            parse(&["openlogi", "migrate", "rollback", "--sandbox", "sbx",]),
            Command::Migrate(MigrateCmd::Rollback(_))
        ));
    }

    #[test]
    fn migrate_rollback_defaults_to_plain_text() {
        let Command::Migrate(MigrateCmd::Rollback(args)) =
            parse(&["openlogi", "migrate", "rollback", "--sandbox", "sbx"])
        else {
            panic!("expected migrate rollback");
        };
        assert_eq!(args.sandbox, PathBuf::from("sbx"));
        assert!(!args.json);
    }

    #[test]
    fn migrate_rollback_requires_sandbox_and_discloses_flags() {
        Harness::try_parse_from(["openlogi", "migrate", "rollback"])
            .expect_err("--sandbox обязателен");
        let help = Harness::try_parse_from(["openlogi", "migrate", "rollback", "--help"])
            .expect_err("help exits without rolling back");
        let text = help.to_string();
        assert!(text.contains("--sandbox"), "missing --sandbox: {text}");
        assert!(text.contains("--json"), "missing --json: {text}");
    }

    #[test]
    fn verify_run_after_apply_exits_zero() {
        let root = temp_sandbox("verify-ok");
        let plan = root.join("plan.json");
        let sandbox = root.join("sandbox");
        write_demo_plan(&plan);
        let code = MigrateCmd::Apply(ApplyArgs {
            plan: plan.clone(),
            sandbox: sandbox.clone(),
            force: false,
            max_age: 24.0,
            json: false,
        })
        .run()
        .expect("apply run");
        assert_eq!(code, ExitCode::SUCCESS);
        let code = MigrateCmd::Verify(VerifyArgs {
            sandbox: sandbox.clone(),
            json: false,
        })
        .run()
        .expect("verify run");
        assert_eq!(code, ExitCode::SUCCESS, "§7: всё сошлось - код 0");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn verify_run_detects_corrupted_target_and_exits_six() {
        let root = temp_sandbox("verify-corrupt");
        let plan = root.join("plan.json");
        let sandbox = root.join("sandbox");
        write_demo_plan(&plan);
        let code = MigrateCmd::Apply(ApplyArgs {
            plan,
            sandbox: sandbox.clone(),
            force: false,
            max_age: 24.0,
            json: false,
        })
        .run()
        .expect("apply run");
        assert_eq!(code, ExitCode::SUCCESS);
        std::fs::write(sandbox.join("profiles/main/profile.json"), "corrupted")
            .expect("испортить цель");
        let code = MigrateCmd::Verify(VerifyArgs {
            sandbox: sandbox.clone(),
            json: false,
        })
        .run()
        .expect("verify run");
        assert_eq!(code, ExitCode::from(6), "§7: расхождение - код 6");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn verify_run_without_state_exits_two() {
        let root = temp_sandbox("verify-nostate");
        let code = MigrateCmd::Verify(VerifyArgs {
            sandbox: root.join("no-sandbox"),
            json: false,
        })
        .run()
        .expect("verify run");
        assert_eq!(code, ExitCode::from(2), "§7: нет состояния - код 2");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn rollback_run_after_apply_restores_and_exits_zero() {
        let root = temp_sandbox("rollback-ok");
        let plan = root.join("plan.json");
        let sandbox = root.join("sandbox");
        write_demo_plan(&plan);
        let code = MigrateCmd::Apply(ApplyArgs {
            plan,
            sandbox: sandbox.clone(),
            force: false,
            max_age: 24.0,
            json: false,
        })
        .run()
        .expect("apply run");
        assert_eq!(code, ExitCode::SUCCESS);
        let code = MigrateCmd::Rollback(RollbackArgs {
            sandbox: sandbox.clone(),
            json: false,
        })
        .run()
        .expect("rollback run");
        assert_eq!(code, ExitCode::SUCCESS, "§7: откат удалён - код 0");
        // Цели демо-плана отсутствовали до применения - удалены.
        assert!(!sandbox.join("profiles/main/profile.json").exists());
        assert!(!sandbox.join("profiles/main/dpi.json").exists());
        assert!(!sandbox.join("settings/autostart.json").exists());
        let manifest = gearport_migrate::rollback_manifest::read_manifest(&sandbox)
            .expect("журнал после отката");
        assert_eq!(
            manifest.status,
            gearport_migrate::rollback_manifest::STATUS_ROLLED_BACK
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn rollback_run_without_manifest_exits_two() {
        let root = temp_sandbox("rollback-nostate");
        let code = MigrateCmd::Rollback(RollbackArgs {
            sandbox: root.clone(),
            json: false,
        })
        .run()
        .expect("rollback run");
        assert_eq!(code, ExitCode::from(2), "§7: нет журнала - код 2");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn rollback_run_on_broken_backup_exits_six_and_not_rolled_back() {
        // волна16-находка: сбойный откат не должен принимать
        // `rolled_back`; журнал обязан остаться `partial`.
        let root = temp_sandbox("rollback-broken");
        let plan = root.join("plan.json");
        let sandbox = root.join("sandbox");
        // Цель, которая уже существовала, - её бэкап нужен для
        // восстановления; ломаем именно его.
        let existing = sandbox.join("profiles/main/profile.json");
        std::fs::create_dir_all(existing.parent().expect("родитель")).expect("каталог");
        std::fs::write(&existing, "{\"old\": true}\n").expect("старый файл");
        write_demo_plan(&plan);
        let code = MigrateCmd::Apply(ApplyArgs {
            plan,
            sandbox: sandbox.clone(),
            force: false,
            max_age: 24.0,
            json: false,
        })
        .run()
        .expect("apply run");
        assert_eq!(code, ExitCode::SUCCESS);
        // Ломаем бэкапы: откат не сможет восстановиться.
        std::fs::remove_dir_all(sandbox.join(".gearport/backups")).expect("удалить бэкапы");
        let code = MigrateCmd::Rollback(RollbackArgs {
            sandbox: sandbox.clone(),
            json: false,
        })
        .run()
        .expect("rollback run");
        assert_eq!(code, ExitCode::from(6), "§7: бэкап не совпал - код 6");
        let manifest = gearport_migrate::rollback_manifest::read_manifest(&sandbox)
            .expect("журнал после сбоя");
        assert_eq!(
            manifest.status,
            gearport_migrate::rollback_manifest::STATUS_PARTIAL,
            "сбойный откат не имеет права становиться `rolled_back`"
        );
        // Повторный откат обязан пробовать снова, а не молчать.
        let code = MigrateCmd::Rollback(RollbackArgs {
            sandbox: sandbox.clone(),
            json: false,
        })
        .run()
        .expect("повторный rollback");
        assert_eq!(
            code,
            ExitCode::from(6),
            "повторный сбойный откат не молчит успешно"
        );
        let manifest = gearport_migrate::rollback_manifest::read_manifest(&sandbox)
            .expect("журнал после повтора");
        assert_eq!(
            manifest.status,
            gearport_migrate::rollback_manifest::STATUS_PARTIAL
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn render_rollback_never_shows_rolled_back_on_failure() {
        let ok_report = gearport_migrate::sandbox::RollbackReport {
            kind: "gearport-sandbox-rollback-report",
            schema_version: 1,
            ok: true,
            restored: vec![],
            removed: vec![],
        };
        assert!(
            render_rollback(&ok_report, false)
                .expect("render")
                .contains("rolled_back")
        );
        let failed = gearport_migrate::sandbox::RollbackReport {
            kind: "gearport-sandbox-rollback-report",
            schema_version: 1,
            ok: false,
            restored: vec![gearport_migrate::sandbox::RestoredEntry {
                id: "p1".to_string(),
                path: "profiles/main/profile.json".to_string(),
                sha256: None,
                matches_backup: false,
                error: Some("бэкап не найден".to_string()),
            }],
            removed: vec![],
        };
        let text = render_rollback(&failed, false).expect("render");
        assert!(
            !text.contains("rolled_back"),
            "сбой без 'rolled_back': {text}"
        );
        assert!(text.contains("FAILED"), "{text}");
        let json: Value =
            serde_json::from_str(&render_rollback(&failed, true).expect("json")).expect("parse");
        assert_eq!(json["ok"], false);
    }

    #[test]
    fn write_output_atomically_precopies_existing_file_on_force() {
        // находка `privacy-audit-final.md`: `convert --force`
        // перезаписывал `--out` без пре-копии.
        let root = temp_sandbox("precopy");
        let out = root.join("gearport-config.toml");
        std::fs::write(&out, "старый черновик\n").expect("записать заглушку");
        write_output_atomically(&out, "новый\n", true).expect("force-запись");
        let backup = root.join("gearport-config.toml.bak");
        assert_eq!(
            std::fs::read_to_string(&backup).expect("пре-копия"),
            "старый черновик\n",
            "пре-копия обязана содержать прежний файл"
        );
        assert_eq!(std::fs::read_to_string(&out).expect("out"), "новый\n");
        // Без `--force` пре-копия не нужна: отказ до записи.
        write_output_atomically(&out, "ещё\n", false).expect_err("отказ без --force");
        assert_eq!(std::fs::read_to_string(&out).expect("out"), "новый\n");
        let _ = std::fs::remove_dir_all(&root);
    }

    // === волна 33: живой путь (`migrate live`) ===

    #[test]
    fn migrate_live_is_wired_into_the_command_tree() {
        assert!(matches!(
            parse(&[
                "openlogi",
                "migrate",
                "live",
                "--plan",
                "plan.json",
                "--dir",
                "wip",
            ]),
            Command::Migrate(MigrateCmd::Live(_))
        ));
    }

    /// Находка INFO-9 (`docs/reports/bugs-wave46-3-migrate.md`): ошибки
    /// подкоманд `migrate` маппятся в контрактные коды §7 вместо общего
    /// кода 1 - ядровые ошибки несут `exit_code()` (в том числе через
    /// `anyhow`-`context`), прочее - остаётся 1.
    #[test]
    fn contract_exit_code_maps_kernel_errors_to_contract_codes() {
        use gearport_migrate::{live::LiveError, sandbox::SandboxError};

        // Смерть через `context` (как в `apply`/`rollback`): 4.
        let expired: anyhow::Error = SandboxError::Expired {
            built_at: "2020-01-01T00:00:00Z".to_string(),
            max_age_hours: 24.0,
        }
        .into();
        assert_eq!(contract_exit_code(&expired.context("apply")), 4);

        // Невалидный план - 2.
        let invalid = SandboxError::InvalidPlan(vec!["нет поля `kind`".to_string()]);
        assert_eq!(contract_exit_code(&anyhow::Error::new(invalid)), 2);

        // Отказ `live` без `--confirm` - 2; `LiveError::Sandbox` - код ядра.
        assert_eq!(contract_exit_code(&anyhow::Error::new(LiveError::Refused)), 2);
        let live_exp = LiveError::Sandbox(SandboxError::Expired {
            built_at: "2020-01-01T00:00:00Z".to_string(),
            max_age_hours: 24.0,
        });
        assert_eq!(contract_exit_code(&anyhow::Error::new(live_exp)), 4);

        // Ошибки вне контракта §7 (рендер, запись `--out`) - 1.
        assert_eq!(contract_exit_code(&anyhow::anyhow!("сериализация")), 1);
        assert_eq!(contract_exit_code(&anyhow::anyhow!("запись").context("convert")), 1);
    }

    /// Находка INFO-9: `MigrateCmd::run` не транспортирует ошибку в
    /// `main` - даже для полностью битого плана код выходит
    /// контрактный (2), а не `anyhow::Error` -> 1.
    #[test]
    fn migrate_run_maps_errored_subcommands_to_contract_codes() {
        let root = temp_sandbox("info9-run");
        // Невалидный план: `apply_sandbox` отказывает до записи
        // (`SandboxError::InvalidPlan`), а ранее ошибка ушла бы в
        // `main` как `Err(...)` -> код 1.
        let plan = root.join("bad-plan.json");
        std::fs::write(&plan, "{\n\"kind\": \"not-a-plan\"\n}").expect("записать план");
        let code = MigrateCmd::Apply(ApplyArgs {
            plan,
            sandbox: root.join("sandbox"),
            force: false,
            max_age: 24.0,
            json: false,
        })
        .run()
        .expect("run не ошибается: контрактные коды");
        assert_eq!(code, ExitCode::from(2), "§7: невалидный план - код 2, не 1");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn migrate_live_defaults_refuse_not_confirm() {
        let Command::Migrate(MigrateCmd::Live(args)) = parse(&[
            "openlogi",
            "migrate",
            "live",
            "--plan",
            "plan.json",
            "--dir",
            "wip",
        ]) else {
            panic!("expected migrate live");
        };
        assert_eq!(args.plan, PathBuf::from("plan.json"));
        assert_eq!(args.dir, PathBuf::from("wip"));
        assert!(!args.confirm, "по умолчанию живой путь НЕ подтверждён");
        assert_eq!(args.max_age, 24.0, "§1.3: по умолчанию 24 ч");
        assert!(!args.json);
    }

    #[test]
    fn migrate_live_accepts_confirm_force_and_json() {
        let Command::Migrate(MigrateCmd::Live(args)) = parse(&[
            "openlogi",
            "migrate",
            "live",
            "--plan",
            "plan.json",
            "--dir",
            "wip",
            "--confirm",
            "--force",
            "--max-age",
            "48",
            "--json",
        ]) else {
            panic!("expected migrate live");
        };
        assert!(args.confirm);
        assert!(args.force);
        assert_eq!(args.max_age, 48.0);
        assert!(args.json);
    }

    #[test]
    fn migrate_live_requires_plan_and_dir() {
        Harness::try_parse_from(["openlogi", "migrate", "live"]).expect_err("--plan обязателен");
        Harness::try_parse_from(["openlogi", "migrate", "live", "--plan", "p.json"])
            .expect_err("--dir обязателен");
    }

    #[test]
    fn migrate_live_refuses_without_confirm_and_writes_nothing() {
        // Живой путь без `--confirm` обязан отказать и не писать -
        // даже рабочий каталог не создаётся.
        let root = temp_sandbox("live-refuse");
        let plan = root.join("plan.json");
        write_demo_plan(&plan);
        let dir = root.join("wip");
        let code = MigrateCmd::Live(LiveArgs {
            plan,
            dir: dir.clone(),
            confirm: false,
            force: false,
            max_age: 24.0,
            json: false,
        })
        .run()
        .expect("run");
        assert_eq!(code, ExitCode::from(2), "§7: отказ без --confirm - код 2");
        assert!(!dir.exists(), "отказ обязан быть без побочных эффектов");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn migrate_live_write_backup_verify_then_rollback() {
        // Полный живой цикл: --confirm пишёт, бэкап рядом с целью,
        // верификация проходит, штатный `rollback` восстанавливает.
        let root = temp_sandbox("live-e2e");
        let plan = root.join("plan.json");
        write_demo_plan(&plan);
        let dir = root.join("wip");
        // Цель, которая уже существует, - бэкап с меткой времени.
        std::fs::create_dir_all(dir.join("profiles/main")).expect("каталог");
        let existing = dir.join("profiles/main/profile.json");
        let original = b"{\n  \"old\": true\n}\n";
        std::fs::write(&existing, original).expect("старый файл");
        let code = MigrateCmd::Live(LiveArgs {
            plan: plan.clone(),
            dir: dir.clone(),
            confirm: true,
            force: false,
            max_age: 24.0,
            json: false,
        })
        .run()
        .expect("run");
        assert_eq!(code, ExitCode::SUCCESS, "живое применение - код 0");
        // Бэкап существующего цели: рядом, с меткой времени.
        let manifest =
            gearport_migrate::rollback_manifest::read_manifest(&dir).expect("журнал живой записи");
        assert_eq!(
            manifest.status,
            gearport_migrate::rollback_manifest::STATUS_APPLIED
        );
        let backup = dir.join(&manifest.entries[0].target);
        assert!(backup.is_file(), "цель записана");
        let backups = manifest
            .entries
            .iter()
            .find_map(|e| e.backup.clone())
            .expect("бэкап первой цели");
        assert!(backups.is_file(), "бэкап на месте: {}", backups.display());
        let name = backups.file_name().unwrap().to_string_lossy().into_owned();
        assert!(
            std::path::Path::new(&name)
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("bak")),
            "метка времени в имени: {name}"
        );
        assert_eq!(
            std::fs::read(&backups).expect("бэкап"),
            original,
            "бэкап байт-в-байт"
        );
        // Штатный `rollback` по тому же журналу откатывает живой путь.
        let code = MigrateCmd::Rollback(RollbackArgs {
            sandbox: dir.clone(),
            json: false,
        })
        .run()
        .expect("run");
        assert_eq!(code, ExitCode::SUCCESS, "откат живого пути - код 0");
        assert_eq!(
            std::fs::read(&existing).expect("файл"),
            original,
            "восстановление байт-в-байт"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
