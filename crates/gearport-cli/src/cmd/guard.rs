//! `gearport guard` - блокировка автоустановки софта производителя
//! (Logitech G HUB, LGS, Logi Options+) по контракту
//! `docs/specs/vendor-autoinstall-block.md` (§3-§5, §9).
//!
//! CLI - тонкая надстройка над кре"йтом `gearport-guard`: политику
//! строит `policy::default_policy` (три канала + `DenyDeviceIDs`),
//! применение и откат идут через абстрактный `RegistryBackend`,
//! журнал - в JSON, атомарно (temp + rename) и ДО записи в
//! реестр (§9.4): сбой записи журнала не трогает реестр, сбой
//! записи реестра оставляет полный журнал для отката. `status` - только чтение, без записи. `apply` и
//! `rollback` по умолчанию работают как dry-run: политики и текущие
//! значения показаны, запись - только с `--confirm`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, anyhow};
use clap::{Args, Subcommand};
use gearport_guard::policy::{PolicyValue, default_policy};
use gearport_guard::vendor_process::{
    HKCU_RUN, RollbackValue, VendorAction, VendorJournalEntry, VendorPlan, is_known_run_key,
    is_vendor_service,
};
use gearport_guard::{
    apply::{commit_policy, plan_policy, rollback_journal},
    apply_plan,
    backend::RegistryBackend,
    journal::JournalEntry,
    journal_for, vendor_rollback,
};
use serde::{Deserialize, Serialize};

/// Версия формата журнала, записанного в JSON.
const JOURNAL_VERSION: u32 = 1;
/// Имя файла журнала внутри каталога программы.
const JOURNAL_FILE: &str = "guard-journal.json";
/// Имя файла журнала вендорских остановок: тот же каталог, свой
/// формат (`VendorJournalEntry` - не `DWORD`-политика).
const VENDOR_JOURNAL_FILE: &str = "vendor-journal.json";

#[derive(Debug, Args)]
pub struct GuardArgs {
    #[command(subcommand)]
    pub command: GuardCommand,
}

#[derive(Debug, Subcommand)]
pub enum GuardCommand {
    /// Показать политику и текущие значения (чтение, без записи).
    Status(GuardOptions),
    /// Применить политику: по умолчанию только показ; запись
    /// в реестр - только с `--confirm`.
    Apply(ApplyOptions),
    /// Откатить применённую политику по журналу (§9).
    Rollback(RollbackOptions),
    /// Отключить вендорские службы, остановить процессы и снять
    /// автозапуск Logitech (спека §7). По умолчанию - только
    /// план; остановка - только с `--confirm`.
    Vendor(VendorOptions),
    /// Откатить остановку вендоров по журналу `vendor` (§9):
    /// EXACT-возврат `Start` служб и `Run`-значений.
    VendorRollback(VendorRollbackOptions),
}

#[derive(Debug, Args)]
pub struct GuardOptions {
    /// HWID для `DenyDeviceIDs`; HWID `0x046d` (само Logitech)
    /// отклоняются.
    #[arg(long = "deny", value_name = "HWID")]
    pub deny: Vec<String>,
    /// JSON-вывод вместо текста.
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct ApplyOptions {
    #[command(flatten)]
    pub opts: GuardOptions,
    /// Выполнить запись (иначе - только план, ничего не меняется).
    #[arg(long)]
    pub confirm: bool,
}

#[derive(Debug, Args)]
pub struct RollbackOptions {
    /// Путь к журналу; по умолчанию `%PROGRAMDATA%\Gearport\guard-journal.json`
    /// (или `%LOCALAPPDATA%`, если `PROGRAMDATA` недоступна).
    #[arg(long, value_name = "PATH")]
    pub journal: Option<PathBuf>,
    /// Выполнить откат (иначе - только показ журнала, ничего не меняется).
    #[arg(long)]
    pub confirm: bool,
    /// JSON-вывод вместо текста.
    #[arg(long)]
    pub json: bool,
}

/// `vendor`: план остановки вендоров; `--confirm` - живая остановка.
#[derive(Debug, Args)]
pub struct VendorOptions {
    /// Выполнить остановку (иначе - только план, ничего не меняется).
    #[arg(long)]
    pub confirm: bool,
    /// JSON-вывод вместо текста.
    #[arg(long)]
    pub json: bool,
}

/// `vendor-rollback`: EXACT-откат по журналу `vendor` (§9).
#[derive(Debug, Args)]
pub struct VendorRollbackOptions {
    /// Путь к журналу; по умолчанию `%PROGRAMDATA%\Gearport\vendor-journal.json`
    /// (или `%LOCALAPPDATA%`, если `PROGRAMDATA` недоступна).
    #[arg(long, value_name = "PATH")]
    pub journal: Option<PathBuf>,
    /// Выполнить откат (иначе - только показ журнала, ничего не меняется).
    #[arg(long)]
    pub confirm: bool,
    /// JSON-вывод вместо текста.
    #[arg(long)]
    pub json: bool,
}

/// Строка для отображения: путь, имя, целевое значение, старое
/// значение (`None` - значения в реестре не было). `target` -
/// `None` - «удалить» (w6/LOW-5: в `rollback` цель это
/// `previous` журнала).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
struct EntryView {
    key: String,
    name: String,
    target: Option<u32>,
    previous: Option<u32>,
}

/// Снимок для `--json`: режим, список запрещённых HWID, журнал,
/// записи политики.
#[derive(Serialize, Deserialize, Debug)]
struct StatusView {
    mode: String,
    deny_ids: Vec<String>,
    journal: Option<String>,
    entries: Vec<EntryView>,
}

/// Файл журнала на диске: `<path>` -> JSON (спека §9 п.2: читаемый).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
struct JournalFile {
    version: u32,
    /// Время создания, сек от UNIX-эпохи (дата - для человека).
    created_unix: u64,
    deny_ids: Vec<String>,
    entries: Vec<JournalEntry>,
}

/// Собирает политику; `--deny` с HWID `0x046d` отклоняется (§5 п.1).
fn build_policy(deny: &[String]) -> Result<Vec<PolicyValue>> {
    default_policy(deny).map_err(|error| {
        anyhow!(
            "HWID `{}` запрещён: HWID `0x046d` - железо Logitech, оно ломает инбоксовый драйвер",
            error.hwid
        )
    })
}

/// Читаемые кандидаты каталогов журнала: сначала `%PROGRAMDATA%`,
/// затем `%LOCALAPPDATA%` (спека §9 п.3: `WindowsPortable` без
/// админ-прав - тот же журнал в `%LOCALAPPDATA%`).
pub(super) fn journal_candidates_from(
    programdata: Option<&Path>,
    localappdata: Option<&Path>,
) -> Vec<PathBuf> {
    [programdata, localappdata]
        .into_iter()
        .flatten()
        .map(|base| base.join("Gearport").join(JOURNAL_FILE))
        .collect()
}

/// Путь журнала по переменным окружения хоста.
fn journal_candidates() -> Vec<PathBuf> {
    journal_candidates_from(
        std::env::var_os("PROGRAMDATA").as_deref().map(Path::new),
        std::env::var_os("LOCALAPPDATA").as_deref().map(Path::new),
    )
}

/// Число попыток записи одного кандидата перед отведением:
/// кратковременная блокировка файла (антивирус, Windows
/// индексатор) между ротацией и записью не считается отказом
/// каталога.
const JOURNAL_WRITE_ATTEMPTS: u32 = 5;
/// Пауза между попытками записи журнала.
const JOURNAL_RETRY_DELAY: Duration = Duration::from_millis(17);

/// Писабельный путь журнала: первый кандидат, куда можно
/// записать. Перед перезаписью существующего журнала старый
/// снимок ротируется в `guard-journal.<created_unix>.json`
/// (MED-2), а не теряется: исходный снимок остаётся на диске
/// и доступен `rollback --journal`.
fn write_journal(file: &JournalFile, candidates: &[PathBuf]) -> Result<PathBuf> {
    'candidates: for candidate in candidates {
        for attempt in 1..=JOURNAL_WRITE_ATTEMPTS {
            // Ротация неудачна (каталог не пишется) - кандидат
            // отпадает, пробуем следующий; временная блокировка
            // файла - повод для повторной попытки.
            let Ok(rotated) = rotate_existing_journal(candidate) else {
                if attempt < JOURNAL_WRITE_ATTEMPTS {
                    std::thread::sleep(JOURNAL_RETRY_DELAY);
                    continue;
                }
                continue 'candidates;
            };
            if file.save(candidate).is_ok() {
                return Ok(candidate.clone());
            }
            // Запись не удалась - возвращаем старый снимок на
            // канонический путь, чтобы он не потерялся.
            if let Some(rotated) = rotated {
                let _ = std::fs::rename(&rotated, candidate);
            }
            // Запись не удалась - краткая пауза и повторная
            // попытка; только после всех отведений кандидат
            // отпадает.
            if attempt < JOURNAL_WRITE_ATTEMPTS {
                std::thread::sleep(JOURNAL_RETRY_DELAY);
            }
        }
    }
    Err(anyhow!(
        "не удалось сохранить журнал ни в один каталог; реестр не тронут"
    ))
}

/// Переименовывает существующий журнал в Filename-снимок
/// `guard-journal.<created_unix>.json` (MED-2): повторный
/// `apply` не затирает единственный журнал, а сохраняет
/// прежний снимок рядом. Имя берётся из `created_unix` самого
/// файла; файл не читается - текущее время. `Ok(None)`, если
/// файла нет.
fn rotate_existing_journal(path: &Path) -> Result<Option<PathBuf>> {
    if !path.exists() {
        return Ok(None);
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let stamp = std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<JournalFile>(&text).ok())
        .map_or(now, |file| file.created_unix);
    // Коллизия имён (два прогона в ту же секунду) - счётчик.
    let mut rotated = path.with_file_name(format!("guard-journal.{stamp}.json"));
    let mut counter = 1u32;
    while rotated.exists() {
        rotated = path.with_file_name(format!("guard-journal.{stamp}.{counter}.json"));
        counter += 1;
    }
    std::fs::rename(path, &rotated)
        .with_context(|| format!("не удалось сохранить прежний журнал {}", path.display()))?;
    Ok(Some(rotated))
}

/// Кандидат журнала для `rollback` (MED-1): среди существующих
/// выбирается самый свежий по `created_unix`, а не первый
/// найденный - иначе `%PROGRAMDATA%` со старым журналом
/// затмевал `%LOCALAPPDATA%` с новым.
fn newest_journal(candidates: &[PathBuf]) -> Result<PathBuf> {
    let mut best: Option<(u64, PathBuf)> = None;
    for candidate in candidates {
        if !candidate.exists() {
            continue;
        }
        let created = std::fs::read_to_string(candidate)
            .ok()
            .and_then(|text| serde_json::from_str::<JournalFile>(&text).ok())
            .map(|file| file.created_unix);
        match (created, best.as_ref()) {
            (Some(stamp), None) => best = Some((stamp, candidate.clone())),
            (Some(stamp), Some((best_stamp, _))) if stamp > *best_stamp => {
                best = Some((stamp, candidate.clone()));
            }
            _ => {}
        }
    }
    best.map(|(_, path)| path)
        .ok_or_else(|| anyhow!("журнал не найден; укажите `--journal <PATH>`"))
}

/// Бэкенд реестра для применения и отката: на Windows -
/// [`gearport_guard::windows::WindowsRegistryBackend`] (allowlist из
/// `default_policy`, только `HKLM\…`, отказ до первого системного
/// вызова), на остальных ОС - `MemoryBackend` (живых записей в
/// тестах нет).
fn backend_for_writes(deny: &[String]) -> Result<Box<dyn RegistryBackend>> {
    #[cfg(windows)]
    {
        let backend = gearport_guard::windows::WindowsRegistryBackend::new(deny)
            .map_err(|error| {
                anyhow!(
                    "HWID `{}` запрещён: HWID `0x046d` - железо Logitech, оно ломает инбоксовый драйвер",
                    error.hwid
                )
            })?;
        Ok(Box::new(backend))
    }
    #[cfg(not(windows))]
    {
        let _ = deny;
        Ok(Box::new(gearport_guard::backend::MemoryBackend::empty()))
    }
}

/// w6-2: чистая точка отказа - единая для всех ОС. `false`
/// (хост без живого реестра Windows) - отказ; `true` (Windows) -
/// проход. Поведение на Windows не меняется.
fn live_registry_refusal(live: bool) -> Result<()> {
    if live {
        Ok(())
    } else {
        Err(anyhow!(
            "реестр Windows доступен только на Windows; на этой ОС политика не пишется"
        ))
    }
}

/// Запрет «живой» записи/чтения на ОС без реестра: `--confirm`,
/// `status` и `--dry-run` должны честно отказывать, а не
/// притворяться, что прочитали реестр (w6-2).
#[cfg(not(windows))]
fn require_live_registry() -> Result<()> {
    live_registry_refusal(false)
}

// На Windows проверка всегда проходит; `Result` здесь - ради
// единого вызова на всех ОС.
#[cfg(windows)]
fn require_live_registry() -> Result<()> {
    live_registry_refusal(true)
}

/// w6/LOW-5: строка вида для `rollback` - цель отката это
/// `previous` журнала (`None` - «удалить»), а не константа `1`;
/// «текущее» - значение, возвращённое к снимку.
fn rollback_entry_view(entry: &JournalEntry) -> EntryView {
    EntryView {
        key: entry.key.clone(),
        name: entry.name.clone(),
        target: entry.previous,
        previous: entry.previous,
    }
}

/// `Status`: политика + текущие значения (чтение).
fn status(opts: &GuardOptions) -> Result<()> {
    // w6-2: на хосте без живого реестра `status` отказывается -
    // пустой `MemoryBackend` не должен молча рисовать «нет».
    require_live_registry()?;
    let deny = opts.deny.clone();
    let policy = build_policy(&deny)?;
    let mut backend = backend_for_writes(&deny)?;
    let entries = current_entries(&policy, &mut *backend)?;
    let view = StatusView {
        mode: "status".into(),
        deny_ids: deny,
        journal: None,
        entries,
    };
    println!("{}", render(&view, opts.json)?);
    Ok(())
}

/// Текущие значения политики через бэкенд (MED-4): ошибки
/// чтения не глотаются как «нет» - каждый `get`-отказ
/// становится ошибкой команды с путём и именем, иначе
/// `status` и «перед» `apply` рисуют недостоверную картину
/// (`windows.rs` разделяет «не было» и «отказ»).
fn current_entries(
    policy: &[PolicyValue],
    backend: &mut dyn RegistryBackend,
) -> Result<Vec<EntryView>> {
    policy
        .iter()
        .map(|value| {
            let previous = backend.get(&value.key, &value.name).map_err(|error| {
                anyhow!(
                    "не удалось прочитать {}\\{}: {error}",
                    value.key,
                    value.name
                )
            })?;
            Ok(EntryView {
                key: value.key.clone(),
                name: value.name.clone(),
                target: Some(value.dword),
                previous,
            })
        })
        .collect()
}

/// Подтверждённое применение (§9.4): журнал ПИШЕТСЯ на диск
/// атомарно (temp + rename) ДО первой записи в реестр. Сбой
/// записи журнала - реестр не тронут; сбой записи реестра -
/// журнал уже на диске, `rollback` восстанавливает снимок.
fn apply_confirmed(
    backend: &mut dyn RegistryBackend,
    policy: &[PolicyValue],
    deny: &[String],
    candidates: &[PathBuf],
) -> Result<PathBuf> {
    // Фаза 1: снимок старых значений - только чтение, реестр не
    // трогаем; сбой чтения означает, что применять нечего.
    let journal = plan_policy(backend, policy)
        .map_err(|error| anyhow!("снимок не удался, изменения не применены: {error}"))?;
    // Фаза 2: журнал на диск - ДО записи в реестр.
    let file = JournalFile {
        version: JOURNAL_VERSION,
        created_unix: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs(),
        deny_ids: deny.to_vec(),
        entries: journal.entries.clone(),
    };
    let path = write_journal(&file, candidates)?;
    // Фаза 3: запись целевых значений. Сбой на середине - журнал
    // уже на диске; сообщение ведёт к `rollback`.
    commit_policy(backend, policy).map_err(|error| {
        anyhow!(
            "применение прервано: {error}; реестр изменён частично, \
             журнал {} - откатите `gearport guard rollback`",
            path.display()
        )
    })?;
    Ok(path)
}

/// `Apply`: план всегда; запись - только с `--confirm`.
fn apply(opts: &ApplyOptions) -> Result<()> {
    // w6-2: без живого реестра Windows даже `--dry-run` отказывает -
    // «текущее: нет» из `MemoryBackend` недопустимо.
    require_live_registry()?;
    let deny = opts.opts.deny.clone();
    let policy = build_policy(&deny)?;
    let mut backend = backend_for_writes(&deny)?;

    // Текущие значения показываем в обоих режимах: это входит в
    // «показ политики и текущих значений».
    let before = current_entries(&policy, &mut *backend)?;

    if !opts.confirm {
        let view = StatusView {
            mode: "dry-run".into(),
            deny_ids: deny,
            journal: None,
            entries: before,
        };
        println!("{}", render(&view, opts.opts.json)?);
        println!("запись не выполнена: повторите с `--confirm`, чтобы применить политику");
        return Ok(());
    }
    require_live_registry()?;

    // `&mut *backend` - `dyn RegistryBackend` (не `Box`), а `apply`
    // принимает `?Sized`.
    let path = apply_confirmed(&mut *backend, &policy, &deny, &journal_candidates())?;

    // После применения старый снимок = то, что записал `get` до
    // записи; целевое значение - из политики.
    let entries = current_entries(&policy, &mut *backend)?;
    let view = StatusView {
        mode: "applied".into(),
        deny_ids: deny,
        journal: Some(path.display().to_string()),
        entries,
    };
    println!("{}", render(&view, opts.opts.json)?);
    Ok(())
}

/// `Rollback`: читает журнал, откатывает EXACT-значения (§9 п.3).
fn rollback(opts: RollbackOptions) -> Result<()> {
    let path = match opts.journal {
        Some(explicit) => explicit,
        // MED-1: самый свежий журнал по `created_unix`, а не
        // первый существующий кандидат.
        None => newest_journal(&journal_candidates())?,
    };
    let file = JournalFile::load(&path)?;
    let journal = gearport_guard::journal::RollbackJournal {
        entries: file.entries.clone(),
    };

    if !opts.confirm {
        let view = StatusView {
            mode: "dry-run".into(),
            deny_ids: file.deny_ids.clone(),
            journal: Some(path.display().to_string()),
            entries: file.entries.iter().map(rollback_entry_view).collect(),
        };
        println!("{}", render(&view, opts.json)?);
        println!("откат не выполнен: повторите с `--confirm`");
        return Ok(());
    }
    require_live_registry()?;
    // Allowlist бэкенда строится из `deny_ids` журнала: откат
    // трогает только пары, решённые политикой этого же прогона.
    let mut backend = backend_for_writes(&file.deny_ids)?;
    // `RollbackError` не несёт `Display`.
    rollback_journal(&mut *backend, &journal)
        .map_err(|error| anyhow!("откат не удался: {error:?}"))?;

    // После отката значения возвращены к снимку.
    let entries = journal.entries.iter().map(rollback_entry_view).collect();
    let view = StatusView {
        mode: "rollback".into(),
        deny_ids: file.deny_ids,
        journal: Some(path.display().to_string()),
        entries,
    };
    println!("{}", render(&view, opts.json)?);
    Ok(())
}

/// Печатный вывод: JSON или текст (чистая функция - без терминала
/// в тестах).
fn render(view: &StatusView, json: bool) -> Result<String> {
    if json {
        return serde_json::to_string_pretty(view).context("не удалось сериализовать отчёт в JSON");
    }
    let mut lines = vec![format!(
        "Политика блокировки автоустановки (режим: {})",
        view.mode
    )];
    for entry in &view.entries {
        // w6/LOW-5: «удалить» - честная цель отката, когда
        // значения в снапшоте не было.
        let target = entry
            .target
            .map_or_else(|| "удалить".to_string(), |value| value.to_string());
        let previous = entry
            .previous
            .map_or_else(|| "нет".to_string(), |value| value.to_string());
        lines.push(format!(
            "  {}\\{} = {} (текущее: {})",
            entry.key, entry.name, target, previous
        ));
    }
    if let Some(journal) = &view.journal {
        lines.push(format!("  журнал: {journal}"));
    }
    Ok(lines.join("\n"))
}

impl JournalFile {
    /// Атомарная запись (MED-3): во временный файл в том же
    /// каталоге, затем `rename` - краш во время записи не
    /// оставляет обрезанный JSON по финальному пути.
    fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("не удалось создать каталог {}", parent.display()))?;
        }
        let text = serde_json::to_string_pretty(self).context("не удалось сериализовать журнал")?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, &text)
            .with_context(|| format!("не удалось записать временный журнал {}", tmp.display()))?;
        std::fs::rename(&tmp, path).with_context(|| {
            let _ = std::fs::remove_file(&tmp);
            format!("не удалось заменить журнал {}", path.display())
        })
    }

    fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("не удалось прочитать журнал {}", path.display()))?;
        let file: JournalFile = serde_json::from_str(&text)
            .with_context(|| format!("журнал {} повреждён", path.display()))?;
        file.validate()?;
        Ok(file)
    }

    /// Проверка журнала перед откатом (§12): версия формата -
    /// EXACT `JOURNAL_VERSION` (M1: журнал иной версии/семантики
    /// отклоняется, а не принимается молча), каждая запись - пара
    /// `(key, name)` из [`build_policy`] для `deny_ids` самого
    /// журнала; чужой `HKLM\…`-путь отклоняется, а не уходит
    /// бэкенду. `previous` - `u32` по типу, что и есть DWORD.
    fn validate(&self) -> Result<()> {
        // M1 (wave34 M1 / wave35 M1): будущий v2 с иной семантикой
        // полей не должен тихо пройти как v1 - отказ до всякого
        // отката.
        if self.version != JOURNAL_VERSION {
            return Err(anyhow!(
                "версия журнала {} не поддерживается: ожидается версия {}",
                self.version,
                JOURNAL_VERSION
            ));
        }
        let allowed = build_policy(&self.deny_ids)?;
        // w6/LOW-2 (миграция): старый `apply` при пустом `--deny`
        // писал `DenyDeviceIDsRetroactive`; такие журналы
        // загружаются - пара легаси признана.
        let legacy = self
            .deny_ids
            .is_empty()
            .then(gearport_guard::policy::legacy_retroactive_pair);
        for entry in &self.entries {
            let known = allowed
                .iter()
                .any(|value| value.key == entry.key && value.name == entry.name)
                || legacy
                    .as_ref()
                    .is_some_and(|(key, name)| &entry.key == key && &entry.name == name);
            if !known {
                return Err(anyhow!(
                    "журнал содержит запись вне политики: {}\\{}",
                    entry.key,
                    entry.name
                ));
            }
        }
        Ok(())
    }
}

/// Строка отображения вендора: вид (`service`/`run`), имя, цель,
/// прежнее значение (`None` - «нет»).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
struct VendorEntryView {
    kind: String,
    name: String,
    detail: String,
    previous: Option<String>,
}

/// Снимок для `--json`: режим, журнал, действия.
#[derive(Serialize, Deserialize, Debug)]
struct VendorStatusView {
    mode: String,
    journal: Option<String>,
    entries: Vec<VendorEntryView>,
}

/// Файл журнала вендорских остановок: тот же каталог и имя, что и
/// у реестрового журнала, но записи - [`VendorJournalEntry`]
/// (строковые `Run`-значения и `Start` служб).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
struct VendorJournalFile {
    version: u32,
    created_unix: u64,
    entries: Vec<VendorJournalEntry>,
}

/// Кандидаты журнала вендоров в каталогах программы.
fn vendor_journal_candidates_from(
    programdata: Option<&Path>,
    localappdata: Option<&Path>,
) -> Vec<PathBuf> {
    [programdata, localappdata]
        .into_iter()
        .flatten()
        .map(|base| base.join("Gearport").join(VENDOR_JOURNAL_FILE))
        .collect()
}

/// Путь журнала вендоров по переменным окружения хоста.
fn vendor_journal_candidates() -> Vec<PathBuf> {
    vendor_journal_candidates_from(
        std::env::var_os("PROGRAMDATA").as_deref().map(Path::new),
        std::env::var_os("LOCALAPPDATA").as_deref().map(Path::new),
    )
}

/// Время создания журнала: сек от UNIX-эпохи (дата - для человека).
fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

/// Пишет журнал вендоров атомарно (temp + rename), как реестровый.
fn write_vendor_journal(file: &VendorJournalFile, candidates: &[PathBuf]) -> Result<PathBuf> {
    for candidate in candidates {
        if let Some(parent) = candidate
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            let _ = std::fs::create_dir_all(parent);
        }
        let text = serde_json::to_string_pretty(file)
            .context("не удалось сериализовать журнал вендоров")?;
        let tmp = candidate.with_extension("json.tmp");
        if std::fs::write(&tmp, &text).is_ok() && std::fs::rename(&tmp, candidate).is_ok() {
            return Ok(candidate.clone());
        }
        let _ = std::fs::remove_file(&tmp);
    }
    Err(anyhow!(
        "не удалось сохранить журнал вендоров ни в один каталог; ничего не изменено"
    ))
}

/// Кандидат журнала вендоров: самый свежий по `created_unix`.
fn newest_vendor_journal(candidates: &[PathBuf]) -> Result<PathBuf> {
    let mut best: Option<(u64, PathBuf)> = None;
    for candidate in candidates {
        if !candidate.exists() {
            continue;
        }
        let created = std::fs::read_to_string(candidate)
            .ok()
            .and_then(|text| serde_json::from_str::<VendorJournalFile>(&text).ok())
            .map(|file| file.created_unix);
        match (created, best.as_ref()) {
            (Some(stamp), None) => best = Some((stamp, candidate.clone())),
            (Some(stamp), Some((best_stamp, _))) if stamp > *best_stamp => {
                best = Some((stamp, candidate.clone()));
            }
            _ => {}
        }
    }
    best.map(|(_, path)| path)
        .ok_or_else(|| anyhow!("журнал вендоров не найден; укажите `--journal <PATH>`"))
}

impl VendorJournalFile {
    fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("не удалось прочитать журнал вендоров {}", path.display()))?;
        let file: VendorJournalFile = serde_json::from_str(&text)
            .with_context(|| format!("журнал вендоров {} повреждён", path.display()))?;
        file.validate()?;
        Ok(file)
    }

    /// Проверка перед откатом: версия EXACT, вид записи - только
    /// `service`/`run`, имя службы - в белом списке, ключ `Run` -
    /// известный. Чужие цели не доходят до бэкенда.
    fn validate(&self) -> Result<()> {
        if self.version != JOURNAL_VERSION {
            return Err(anyhow!(
                "версия журнала вендоров {} не поддерживается: ожидается версия {}",
                self.version,
                JOURNAL_VERSION
            ));
        }
        for entry in &self.entries {
            match entry.kind.as_str() {
                "service" => {
                    if !is_vendor_service(&entry.name) {
                        return Err(anyhow!(
                            "журнал вендоров содержит службу вне белого списка: {}",
                            entry.name
                        ));
                    }
                }
                "run" => {
                    if !is_known_run_key(&entry.key) {
                        return Err(anyhow!(
                            "журнал вендоров содержит неизвестный ключ автозапуска: {}",
                            entry.key
                        ));
                    }
                }
                other => {
                    return Err(anyhow!(
                        "журнал вендоров содержит неизвестный вид записи: {other}"
                    ));
                }
            }
        }
        Ok(())
    }
}

/// Строка отображения из действия плана: вид, имя, цель.
fn vendor_action_view(
    action: &VendorAction,
    previous_services: &BTreeMap<String, u32>,
) -> VendorEntryView {
    match action {
        VendorAction::DisableService { name } => VendorEntryView {
            kind: "service".into(),
            name: name.clone(),
            detail: format!("Start={}", gearport_guard::SERVICE_START_DISABLED),
            previous: previous_services.get(name).map(ToString::to_string),
        },
        VendorAction::KillProcess { image } => VendorEntryView {
            kind: "process".into(),
            name: image.clone(),
            detail: "останов (taskkill)".into(),
            previous: None,
        },
        VendorAction::RemoveRunValue { name, previous, .. } => VendorEntryView {
            kind: "run".into(),
            name: name.clone(),
            detail: "удалить значение".into(),
            previous: previous.clone(),
        },
    }
}

/// Строка отображения из записи журнала (для `vendor-rollback`):
/// цель - `previous` (EXACT), а не константа.
fn vendor_journal_entry_view(entry: &VendorJournalEntry) -> VendorEntryView {
    let (detail, previous) = match &entry.previous {
        Some(RollbackValue::Dword(start)) => {
            (format!("вернуть Start={start}"), Some(start.to_string()))
        }
        Some(RollbackValue::Text(text)) => (format!("вернуть строку {text}"), Some(text.clone())),
        Some(RollbackValue::Absent) => ("удалить значение".into(), None),
        None => ("нет".to_string(), None),
    };
    VendorEntryView {
        kind: entry.kind.clone(),
        name: entry.name.clone(),
        detail,
        previous,
    }
}

/// Печатный вывод вендора: JSON или текст (чистая функция).
fn render_vendor(view: &VendorStatusView, json: bool) -> Result<String> {
    if json {
        return serde_json::to_string_pretty(view).context("не удалось сериализовать отчёт в JSON");
    }
    let mut lines = vec![format!("План остановки вендоров (режим: {})", view.mode)];
    for entry in &view.entries {
        let previous = entry.previous.as_deref().unwrap_or("нет");
        lines.push(format!(
            "  {} {}: {} (текущее: {})",
            entry.kind, entry.name, entry.detail, previous
        ));
    }
    if let Some(journal) = &view.journal {
        lines.push(format!("  журнал: {journal}"));
    }
    Ok(lines.join("\n"))
}

/// `vendor` (Windows): наблюдения → план → снимок журнала →
/// остановка. План показывается всегда; остановка - только с
/// `--confirm`.
#[cfg(windows)]
fn vendor_apply(opts: &VendorOptions) -> Result<()> {
    use gearport_guard::sc;

    // Фаза 0: наблюдение хоста - только чтение.
    let observed =
        sc::observe().map_err(|error| anyhow!("наблюдение хоста не удалось: {error}"))?;
    let plan = VendorPlan::build(
        &observed.services,
        &observed.processes,
        &observed.run_values,
        HKCU_RUN,
    )
    .context("план остановки не построен")?;

    let entries = plan
        .actions
        .iter()
        .map(|action| vendor_action_view(action, &observed.services))
        .collect();

    if !opts.confirm {
        let view = VendorStatusView {
            mode: "dry-run".into(),
            journal: None,
            entries,
        };
        println!("{}", render_vendor(&view, opts.json)?);
        println!("останов не выполнена: повторите с `--confirm`");
        return Ok(());
    }

    // Фаза 1: снимок прежних значений (§9.4) - только чтение.
    let mut backend = sc::ScVendorBackend;
    let snapshot = journal_for(&mut backend, &plan)
        .map_err(|error| anyhow!("снимок не удался, изменения не применены: {error}"))?;

    // Фаза 2: журнал на диск - ДО записи в реестр/службы.
    let file = VendorJournalFile {
        version: JOURNAL_VERSION,
        created_unix: now_unix(),
        entries: snapshot.entries.clone(),
    };
    let path = write_vendor_journal(&file, &vendor_journal_candidates())?;

    // Фаза 3: остановка служб/процессов. Сбой - журнал уже на
    // диске; сообщение ведёт к `vendor-rollback`.
    apply_plan(&mut backend, &plan).map_err(|error| {
        anyhow!(
            "остановка прервана: {error}; журнал {} - \
             откатите `gearport guard vendor-rollback`",
            path.display()
        )
    })?;

    let view = VendorStatusView {
        mode: "applied".into(),
        journal: Some(path.display().to_string()),
        entries,
    };
    println!("{}", render_vendor(&view, opts.json)?);
    Ok(())
}

/// `vendor` на хосте без Windows: честный отказ, а не молчаливый
/// «нечего останавливать».
#[cfg(not(windows))]
fn vendor_apply(opts: &VendorOptions) -> Result<()> {
    let _ = opts;
    Err(anyhow!(
        "остановка вендорских служб и автозапуска доступна только на Windows"
    ))
}

/// `vendor-rollback`: читает журнал вендоров, откатывает EXACT.
#[cfg(windows)]
fn vendor_rollback_action(opts: VendorRollbackOptions) -> Result<()> {
    use gearport_guard::sc;

    let path = match opts.journal {
        Some(explicit) => explicit,
        None => newest_vendor_journal(&vendor_journal_candidates())?,
    };
    let file = VendorJournalFile::load(&path)?;

    if !opts.confirm {
        let view = VendorStatusView {
            mode: "dry-run".into(),
            journal: Some(path.display().to_string()),
            entries: file.entries.iter().map(vendor_journal_entry_view).collect(),
        };
        println!("{}", render_vendor(&view, opts.json)?);
        println!("откат не выполнен: повторите с `--confirm`");
        return Ok(());
    }

    let mut backend = sc::ScVendorBackend;
    vendor_rollback(
        &gearport_guard::VendorJournal {
            entries: file.entries.clone(),
        },
        &mut backend,
    )
    .map_err(|error| anyhow!("откат не удался: {error}"))?;

    let view = VendorStatusView {
        mode: "rollback".into(),
        journal: Some(path.display().to_string()),
        entries: file.entries.iter().map(vendor_journal_entry_view).collect(),
    };
    println!("{}", render_vendor(&view, opts.json)?);
    Ok(())
}

/// `vendor-rollback` на хосте без Windows: честный отказ.
#[cfg(not(windows))]
fn vendor_rollback_action(opts: VendorRollbackOptions) -> Result<()> {
    let _ = opts;
    Err(anyhow!(
        "откат остановки вендоров доступен только на Windows"
    ))
}

/// Открывает `GuardArgs` и запускает подкоманду.
pub fn run(args: GuardArgs) -> Result<()> {
    match args.command {
        GuardCommand::Status(opts) => status(&opts),
        GuardCommand::Apply(opts) => apply(&opts),
        GuardCommand::Rollback(opts) => rollback(opts),
        GuardCommand::Vendor(opts) => vendor_apply(&opts),
        GuardCommand::VendorRollback(opts) => vendor_rollback_action(opts),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::FromArgMatches;
    use gearport_guard::backend::MemoryBackend;

    /// Разбор поддерева `guard`: дерево строится и не ломается.
    #[test]
    fn the_guard_subtree_is_well_formed() {
        let command = clap::Command::new("guard");
        GuardCommand::augment_subcommands(command).build();
    }

    /// `Status --deny ...` разбирает HWID и флаг `--json`.
    #[test]
    fn status_accepts_deny_and_json() {
        let opts = parse_guard(&["status", "--deny", r"USB\VID_1037&PID_5000", "--json"]);
        match opts {
            GuardCommand::Status(options) => {
                assert_eq!(options.deny, vec![r"USB\VID_1037&PID_5000".to_string()]);
                assert!(options.json);
            }
            other => panic!("ожидался Status, получен {other:?}"),
        }
    }

    /// По умолчанию: без `--confirm` запись не выполняется.
    #[test]
    fn apply_defaults_to_dry_run_and_confirm_is_opt_in() {
        match parse_guard(&["apply", "--deny", r"USB\VID_1037&PID_5000"]) {
            GuardCommand::Apply(options) => assert!(!options.confirm),
            other => panic!("ожидался Apply, получен {other:?}"),
        }
        match parse_guard(&["apply", "--confirm"]) {
            GuardCommand::Apply(options) => assert!(options.confirm),
            other => panic!("ожидался Apply, получен {other:?}"),
        }
    }

    /// `Rollback` принимает `--journal` и `--confirm`.
    #[test]
    fn rollback_accepts_journal_and_confirm() {
        match parse_guard(&["rollback", "--journal", "journal.json", "--confirm"]) {
            GuardCommand::Rollback(options) => {
                assert_eq!(options.journal, Some(PathBuf::from("journal.json")));
                assert!(options.confirm);
            }
            other => panic!("ожидался Rollback, получен {other:?}"),
        }
    }

    /// `--deny` с HWID `0x046d` отклоняется до всякой записи (§5 п.1).
    #[test]
    fn build_policy_rejects_a_logitech_hwid() {
        let deny = vec![r"USB\VID_046D&PID_C53B".to_string()];
        let error = build_policy(&deny).expect_err("Logitech HWID не проходит");
        let message = error.to_string();
        assert!(
            message.contains("0x046d"),
            "отказ называет причину: {message}"
        );
    }

    /// Чужой HWID проходит в `DenyDeviceIDs`.
    #[test]
    fn build_policy_accepts_a_foreign_hwid() {
        let deny = vec![r"USB\VID_1037&PID_5000".to_string()];
        let policy = build_policy(&deny).expect("чужой HWID разрешён");
        assert!(policy.iter().any(|value| value.name == "DenyDeviceIDs"));
    }

    /// Формат JSON для `--json`: ключи, значения, `null` для
    /// «значения не было».
    #[test]
    fn json_status_view_shape() {
        let view = StatusView {
            mode: "applied".into(),
            deny_ids: vec![r"USB\VID_1037&PID_5000".to_string()],
            journal: Some("C:/ProgramData/Gearport/guard-journal.json".into()),
            entries: vec![
                EntryView {
                    key: r"HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate".into(),
                    name: "ExcludeWUDriversInQualityUpdate".into(),
                    target: Some(1),
                    previous: Some(0),
                },
                EntryView {
                    key: r"HKLM\SOFTWARE\Policy\None".into(),
                    name: "NotSeen".into(),
                    target: Some(1),
                    previous: None,
                },
            ],
        };
        let text = render(&view, true).expect("вид сериализуется");
        let value: serde_json::Value = serde_json::from_str(&text).expect("валидный JSON");
        assert_eq!(value["mode"], "applied");
        assert_eq!(value["deny_ids"][0], r"USB\VID_1037&PID_5000");
        assert_eq!(value["entries"][0]["target"], 1);
        assert_eq!(value["entries"][0]["previous"], 0);
        // «Значения не было» - честный `null`, а не пустая строка.
        assert_eq!(value["entries"][1]["previous"], serde_json::Value::Null);
    }

    /// Text-формат: ключ, имя, целевое значение, старое значение.
    #[test]
    fn text_status_names_key_and_current_value() {
        let view = StatusView {
            mode: "status".into(),
            deny_ids: Vec::new(),
            journal: None,
            entries: vec![EntryView {
                key: r"HKLM\SOFTWARE\Policies\Microsoft\Windows\DeviceInstall\Restrictions".into(),
                name: "DenyDeviceIDs".into(),
                target: Some(1),
                previous: None,
            }],
        };
        let text = render(&view, false).expect("вид сериализуется");
        assert!(text.contains("DenyDeviceIDs"), "имя в тексте: {text}");
        assert!(text.contains("текущее: нет"), "честное «нет»: {text}");
    }

    /// Формат журнала: `version`, `created_unix`, `deny_ids`,
    /// `entries`; `save`/`load` обмен - EXACT.
    #[test]
    fn journal_file_round_trips_through_json() {
        let dir = tempfile::tempdir().expect("временный каталог");
        let path = dir.path().join("Gearport").join(JOURNAL_FILE);
        let file = JournalFile {
            version: JOURNAL_VERSION,
            created_unix: 1_812_345_678,
            deny_ids: vec![r"USB\VID_1037&PID_5000".to_string()],
            entries: vec![JournalEntry {
                key: r"HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate".into(),
                name: "ExcludeWUDriversInQualityUpdate".into(),
                previous: Some(0),
            }],
        };
        file.save(&path).expect("запись журнала");
        let loaded = JournalFile::load(&path).expect("чтение журнала");
        assert_eq!(loaded, file);
        // Точечный JSON-формат: слоты на месте.
        let text = std::fs::read_to_string(&path).expect("текст журнала");
        let value: serde_json::Value = serde_json::from_str(&text).expect("валидный JSON");
        assert_eq!(value["version"], 1);
        assert_eq!(value["created_unix"], 1_812_345_678);
        assert_eq!(
            value["entries"][0]["key"],
            r"HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate"
        );
        assert_eq!(value["entries"][0]["previous"], 0);
    }

    /// Запись журнала вне политики отклоняется при `load`
    /// (HIGH-1): чужой `HKLM`-ключ не доходит до отката.
    #[test]
    fn journal_load_rejects_entries_outside_policy() {
        let dir = tempfile::tempdir().expect("временный каталог");
        let path = dir.path().join("journal.json");
        let file = JournalFile {
            version: JOURNAL_VERSION,
            created_unix: 0,
            deny_ids: vec![r"USB\VID_1037&PID_5000".to_string()],
            entries: vec![JournalEntry {
                key: r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Run".into(),
                name: "gearport".into(),
                previous: Some(1),
            }],
        };
        file.save(&path).expect("запись журнала");
        let error = JournalFile::load(&path).expect_err("запись вне политики");
        let message = error.to_string();
        assert!(
            message.contains("Run"),
            "отказ называет чужой ключ: {message}"
        );
    }

    /// Журнал чужой версии отклоняется при `load` (M1): будущий v2
    /// с иной семантикой полей не уходит в откат как v1.
    #[test]
    fn journal_load_rejects_a_foreign_version() {
        let dir = tempfile::tempdir().expect("временный каталог");
        let path = dir.path().join("journal.json");
        let file = JournalFile {
            version: JOURNAL_VERSION + 1,
            created_unix: 0,
            deny_ids: vec![r"USB\VID_1037&PID_5000".to_string()],
            entries: vec![JournalEntry {
                key: r"HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate".into(),
                name: "ExcludeWUDriversInQualityUpdate".into(),
                previous: Some(0),
            }],
        };
        file.save(&path).expect("запись журнала");
        let error = JournalFile::load(&path).expect_err("чужая версия");
        let message = error.to_string();
        assert!(
            message.contains("версия журнала 2"),
            "отказ называет найденную версию: {message}"
        );
        assert!(
            message.contains("ожидается версия 1"),
            "отказ называет ожидаемую версию: {message}"
        );
    }

    /// Слоты кандидатов журнала: сначала `%PROGRAMDATA%`, потом
    /// `%LOCALAPPDATA%`; путь строится из переданных каталогов.
    #[test]
    fn journal_candidates_prefer_programdata_then_localappdata() {
        let programdata = Path::new(r"D:\ProgramData");
        let localappdata = Path::new(r"D:\Users\test\AppData\Local");
        assert_eq!(
            journal_candidates_from(Some(programdata), Some(localappdata)),
            vec![
                PathBuf::from(r"D:\ProgramData\Gearport\guard-journal.json"),
                PathBuf::from(r"D:\Users\test\AppData\Local\Gearport\guard-journal.json"),
            ]
        );
        // Без `PROGRAMDATA` - только `LOCALAPPDATA`.
        assert_eq!(
            journal_candidates_from(None, Some(localappdata)),
            vec![PathBuf::from(
                r"D:\Users\test\AppData\Local\Gearport\guard-journal.json"
            )]
        );
        // Ни одного - пусто (ошибка на уровне вызывающего).
        assert!(journal_candidates_from(None, None).is_empty());
    }

    /// Полный цикл через `MemoryBackend`: применить, записать
    /// журнал, откатить EXACT. Живых записей в тестах нет.
    #[test]
    fn memory_backend_cycle_applies_and_rolls_back() {
        let mut backend = MemoryBackend::empty();
        backend
            .set(
                r"HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate",
                "ExcludeWUDriversInQualityUpdate",
                0,
            )
            .expect("предыстория");
        let deny = vec![r"USB\VID_1037&PID_5000".to_string()];
        let policy = build_policy(&deny).expect("политика");
        // Двухфазный порядок §9.4: снимок - на диск - запись.
        let journal = plan_policy(&mut backend, &policy).expect("снимок");
        commit_policy(&mut backend, &policy).expect("применение");

        // Целевое значение записано.
        assert_eq!(
            backend.peek(
                r"HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate",
                "ExcludeWUDriversInQualityUpdate"
            ),
            Some(1)
        );
        // Журнал сериализуется и читается обратно.
        let dir = tempfile::tempdir().expect("временный каталог");
        let path = dir.path().join("journal.json");
        let file = JournalFile {
            version: JOURNAL_VERSION,
            created_unix: 0,
            deny_ids: deny.clone(),
            entries: journal.entries.clone(),
        };
        file.save(&path).expect("журнал");
        let loaded = JournalFile::load(&path).expect("чтение");
        assert_eq!(loaded.deny_ids, deny);

        // Откат: EXACT-возврат к снимку (§9 п.3).
        rollback_journal(&mut backend, &journal).expect("откат");
        assert_eq!(
            backend.peek(
                r"HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate",
                "ExcludeWUDriversInQualityUpdate"
            ),
            Some(0)
        );
        // Значения, которых не было, вернулись в «нет».
        assert!(
            backend
                .peek(
                    r"HKLM\SOFTWARE\Policies\Microsoft\Windows\DeviceInstall\Restrictions",
                    "DenyDeviceIDs"
                )
                .is_none()
        );
    }

    /// w6-1: пустой и пробельный `--deny` отклоняется политикой.
    #[test]
    fn build_policy_rejects_blank_hwid() {
        assert!(build_policy(&[String::new()]).is_err(), "пустой HWID");
        assert!(build_policy(&[" ".to_string()]).is_err(), "пробелы");
    }

    /// LOW-2 (миграция): старый журнал (пустой `--deny` +
    /// `DenyDeviceIDsRetroactive`) загружается и откатывается
    /// после гейта ретроактивности.
    #[test]
    fn legacy_journal_with_retroactive_loads() {
        let dir = tempfile::tempdir().expect("временный каталог");
        let path = dir.path().join("journal.json");
        let file = JournalFile {
            version: JOURNAL_VERSION,
            created_unix: 0,
            deny_ids: vec![],
            entries: vec![JournalEntry {
                key: r"HKLM\SOFTWARE\Policies\Microsoft\Windows\DeviceInstall\Restrictions".into(),
                name: "DenyDeviceIDsRetroactive".into(),
                previous: None,
            }],
        };
        file.save(&path).expect("запись журнала");
        let loaded = JournalFile::load(&path).expect("легаси-журнал загружается");
        assert_eq!(loaded, file);
    }

    /// w6-2: чистая точка отказа - хост без живого реестра
    /// отказывается, а не рисует «текущее: нет».
    #[test]
    fn live_registry_refusal_is_explicit() {
        assert!(live_registry_refusal(true).is_ok(), "Windows - реестр есть");
        assert!(live_registry_refusal(false).is_err(), "чужой хост - отказ");
    }

    /// LOW-5: цель отката - `previous` журнала, а не константа
    /// `1`; `None` - «удалить».
    #[test]
    fn rollback_entry_view_target_comes_from_journal() {
        let entry = JournalEntry {
            key: r"HKLM\X".into(),
            name: "N".into(),
            previous: Some(2),
        };
        let view = rollback_entry_view(&entry);
        assert_eq!(view.target, Some(2), "цель - `previous` журнала");
        let removed = JournalEntry {
            key: r"HKLM\X".into(),
            name: "N2".into(),
            previous: None,
        };
        assert_eq!(
            rollback_entry_view(&removed).target,
            None,
            "`None` - удалить"
        );
    }

    /// Разбор аргументов через `GuardCommand`-дерево (первый элемент -
    /// имя бинарника, как в живой команде).
    fn parse_guard(parts: &[&str]) -> GuardCommand {
        let argv: Vec<&str> = std::iter::once("guard")
            .chain(parts.iter().copied())
            .collect();
        let matches = GuardCommand::augment_subcommands(clap::Command::new("guard"))
            .try_get_matches_from(&argv)
            .unwrap_or_else(|error| panic!("разбор аргументов: {error}"));
        GuardCommand::from_arg_matches(&matches).expect("дерево остаётся валидным")
    }

    /// Бэкенд со счётчиком `set` - для проверки порядка и сбоев.
    struct CountingBackend {
        inner: MemoryBackend,
        sets: u32,
        fail_after: Option<u32>,
    }

    impl CountingBackend {
        fn new(fail_after: Option<u32>) -> Self {
            Self {
                inner: MemoryBackend::default(),
                sets: 0,
                fail_after,
            }
        }
    }

    impl RegistryBackend for CountingBackend {
        fn get(
            &mut self,
            k: &str,
            n: &str,
        ) -> Result<Option<u32>, gearport_guard::backend::SetValueError> {
            self.inner.get(k, n)
        }
        fn set(
            &mut self,
            k: &str,
            n: &str,
            v: u32,
        ) -> Result<(), gearport_guard::backend::SetValueError> {
            self.sets += 1;
            if self.fail_after.is_some_and(|limit| self.sets > limit) {
                return Err(gearport_guard::backend::SetValueError {
                    key: k.into(),
                    name: n.into(),
                    reason: "denied by test".into(),
                });
            }
            self.inner.set(k, n, v)
        }
        fn remove(
            &mut self,
            k: &str,
            n: &str,
        ) -> Result<(), gearport_guard::backend::SetValueError> {
            self.inner.remove(k, n)
        }
    }

    /// HIGH-2/F-4: сбой записи журнала - реестр не тронут: `set`
    /// не вызван ни разу, применённых изменений нет.
    #[test]
    fn journal_write_failure_leaves_registry_untouched() {
        let mut backend = CountingBackend::new(None);
        let deny: Vec<String> = vec![];
        let policy = build_policy(&deny).expect("политика");
        // Пустой список кандидатов = ни один каталог не пишется.
        let error = apply_confirmed(&mut backend, &policy, &deny, &[])
            .expect_err("журнал не записан - ошибка");
        assert!(
            error.to_string().contains("журнал"),
            "отказ называет журнал: {error}"
        );
        assert_eq!(backend.sets, 0, "реестр не тронут при сбое журнала");
    }

    /// HIGH-1: сбой записи на середине - ошибка ведёт к `rollback`,
    /// журнал уже на диске, изменения восстанавливаются EXACT.
    #[test]
    fn partial_apply_failure_points_at_written_journal() {
        let dir = tempfile::tempdir().expect("временный каталог");
        let paths = journal_candidates_from(Some(dir.path()), None);
        let mut backend = CountingBackend::new(Some(1)); // падает на второй `set`
        let deny: Vec<String> = vec![];
        let policy = build_policy(&deny).expect("политика");
        let error = apply_confirmed(&mut backend, &policy, &deny, &paths)
            .expect_err("частичный сбой - ошибка");
        let message = error.to_string();
        assert!(
            message.contains("rollback") && message.contains("журнал"),
            "отказ ведёт к откату по журналу: {message}"
        );
        // Журнал записан полностью, до подхода к сбою.
        let path = paths[0].clone();
        let file = JournalFile::load(&path).expect("журнал на диске");
        assert_eq!(
            file.entries.len(),
            policy.len(),
            "журнал полон на момент сбоя"
        );
        // Откат по журналу - EXACT-возврат к «нет».
        let journal = gearport_guard::journal::RollbackJournal {
            entries: file.entries.clone(),
        };
        rollback_journal(&mut backend, &journal).expect("откат");
        assert_eq!(
            backend.inner.peek(
                r"HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate",
                "ExcludeWUDriversInQualityUpdate"
            ),
            None,
            "значения вернулись в «нет»"
        );
    }

    /// Полный `apply_confirmed` + `rollback`: значения восстановлены
    /// EXACT, включая исходное «значение было».
    #[test]
    fn apply_confirmed_then_rollback_restores_exact_snapshot() {
        let dir = tempfile::tempdir().expect("временный каталог");
        let paths = journal_candidates_from(Some(dir.path()), None);
        let mut backend = CountingBackend::new(None);
        backend
            .inner
            .set(
                r"HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate",
                "ExcludeWUDriversInQualityUpdate",
                0,
            )
            .expect("предыстория");
        let deny = vec![r"USB\VID_1037&PID_5000".to_string()];
        let policy = build_policy(&deny).expect("политика");
        let path = apply_confirmed(&mut backend, &policy, &deny, &paths).expect("применение");
        assert!(path.exists(), "журнал на диске: {}", path.display());
        assert_eq!(
            backend.inner.peek(
                r"HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate",
                "ExcludeWUDriversInQualityUpdate"
            ),
            Some(1),
            "целевое значение применено"
        );
        // Повторное применение поверх - журнал перезаписан, снимок
        // теперь фиксирует уже применённое значение.
        let path2 = apply_confirmed(&mut backend, &policy, &deny, &paths).expect("повтор");
        assert_eq!(path2, path, "тот же писабельный путь");
        let file = JournalFile::load(&path).expect("журнал");
        assert_eq!(
            file.entries
                .iter()
                .find(|e| e.name == "ExcludeWUDriversInQualityUpdate")
                .map(|e| e.previous),
            Some(Some(1)),
            "второй снимок зафиксирует первичное применение"
        );
        // Откат - EXACT к состоянию после первого `apply`.
        let journal = gearport_guard::journal::RollbackJournal {
            entries: file.entries.clone(),
        };
        rollback_journal(&mut backend, &journal).expect("откат");
        assert_eq!(
            backend.inner.peek(
                r"HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate",
                "ExcludeWUDriversInQualityUpdate"
            ),
            Some(1),
            "откат вернул значение, записанное первым прогоном"
        );
    }

    /// Пишет журнал в каталог кандидата (`<dir>/Gearport`) для
    /// проверок отбора кандидатов.
    fn write_journal_file(dir: &Path, created_unix: u64) -> PathBuf {
        let path = dir.join("Gearport").join(JOURNAL_FILE);
        let file = JournalFile {
            version: JOURNAL_VERSION,
            created_unix,
            deny_ids: vec![],
            entries: vec![],
        };
        file.save(&path).expect("запись журнала");
        path
    }

    /// MED-1: `rollback` выбирает самый свежий журнал по
    /// `created_unix`, а не первый существующий кандидат:
    /// старый `%PROGRAMDATA%`-журнал не затмевает новый
    /// `%LOCALAPPDATA%` и наоборот.
    #[test]
    fn newest_journal_picks_the_latest_by_created_unix_not_the_first() {
        let a = tempfile::tempdir().expect("временный каталог A");
        let b = tempfile::tempdir().expect("временный каталог B");
        // Первый кандидат - СТАРЫЙ журнал (снимок из первого
        // прогона), второй - НОВЫЙ (из второго).
        write_journal_file(a.path(), 100);
        write_journal_file(b.path(), 200);
        let candidates = journal_candidates_from(Some(a.path()), Some(b.path()));
        assert_eq!(
            newest_journal(&candidates).expect("кандидат"),
            candidates[1],
            "выбран самый свежий, а не первый существующий"
        );
        // Наоборот: первый кандидат стал свежим - он и побеждает.
        write_journal_file(a.path(), 300);
        assert_eq!(
            newest_journal(&candidates).expect("кандидат"),
            candidates[0],
            "порядок кандидатов не важен, важна свежесть"
        );
        // Ни одного журнала - ошибка с подсказкой.
        let empty = tempfile::tempdir().expect("пустышка");
        let none = journal_candidates_from(Some(empty.path()), None);
        let error = newest_journal(&none).expect_err("журнала нет");
        assert!(
            error.to_string().contains("--journal"),
            "ошибка ведёт к `--journal`: {error}"
        );
    }

    /// MED-2: повторная запись журнала НЕ затирает прежний
    /// снимок: старый сохраняется рядом как
    /// `guard-journal.<created_unix>.json`, новый - на
    /// каноническом пути.
    #[test]
    fn write_journal_rotates_previous_snapshot_instead_of_overwriting() {
        let dir = tempfile::tempdir().expect("временный каталог");
        // Первый журнал: `apply` под одними правами.
        let first = JournalFile {
            version: JOURNAL_VERSION,
            created_unix: 100,
            deny_ids: vec![],
            entries: vec![],
        };
        first
            .save(&dir.path().join("Gearport").join(JOURNAL_FILE))
            .expect("первый журнал");
        // Второй `apply`: пишет свежий журнал поверх.
        let second = JournalFile {
            version: JOURNAL_VERSION,
            created_unix: 200,
            deny_ids: vec![],
            entries: vec![],
        };
        let path = write_journal(&second, &journal_candidates_from(Some(dir.path()), None))
            .expect("запись второго журнала");
        // Канонический путь - свежий журнал.
        assert_eq!(
            JournalFile::load(&path).expect("чтение"),
            second,
            "на пути - новый журнал"
        );
        // Ротация: исходный снимок сохранён рядом, не потерян.
        let rotated = dir.path().join("Gearport").join("guard-journal.100.json");
        assert!(rotated.exists(), "исходный снимок на месте");
        assert_eq!(
            JournalFile::load(&rotated).expect("чтение снимка"),
            first,
            "снимок первого прогона читается без изменений"
        );
    }

    /// MED-4: `current_entries` не глотает ошибки чтения
    /// бэкенда как «нет»: отказ `get` - ошибка команды с
    /// путём и именем, а не честный `None`.
    #[test]
    #[cfg(windows)]
    fn current_entries_reports_backend_read_errors_not_silent_none() {
        // `WindowsRegistryBackend` на пути вне политики отказывает
        // до реестра - тот же класс «отказ ≠ отсутствие».
        let policy = vec![PolicyValue {
            key: r"HKCU\Software\Gearport".into(),
            name: "Outside".into(),
            dword: 1,
        }];
        let deny: Vec<String> = vec![];
        let mut backend =
            gearport_guard::windows::WindowsRegistryBackend::new(&deny).expect("бэкенд");
        let error = current_entries(&policy, &mut backend).expect_err("отказ чтения");
        let message = error.to_string();
        assert!(
            message.contains("HKCU") && message.contains("Outside"),
            "ошибка называет ключ и имя: {message}"
        );
    }

    /// MED-4 (кросс-ОС): любой `get`-отказ бэкенда - ошибка
    /// `current_entries`, а не молчаливое «нет».
    #[test]
    fn current_entries_propagates_backend_get_failures() {
        struct DeniedGet;
        impl RegistryBackend for DeniedGet {
            fn get(
                &mut self,
                k: &str,
                n: &str,
            ) -> Result<Option<u32>, gearport_guard::backend::SetValueError> {
                Err(gearport_guard::backend::SetValueError {
                    key: k.into(),
                    name: n.into(),
                    reason: "denied by test".into(),
                })
            }
            fn set(
                &mut self,
                _k: &str,
                _n: &str,
                _v: u32,
            ) -> Result<(), gearport_guard::backend::SetValueError> {
                Ok(())
            }
            fn remove(
                &mut self,
                _k: &str,
                _n: &str,
            ) -> Result<(), gearport_guard::backend::SetValueError> {
                Ok(())
            }
        }
        let deny: Vec<String> = vec![];
        let policy = build_policy(&deny).expect("политика");
        let error = current_entries(&policy, &mut DeniedGet).expect_err("отказ чтения");
        let message = error.to_string();
        assert!(
            message.contains("не удалось прочитать") && message.contains("denied"),
            "ошибка называет канал и причину: {message}"
        );
    }

    /// Атомарная запись журнала: после `save` временный файл
    /// отсутствует, финальный путь валиден (temp + rename).
    #[test]
    fn journal_save_is_atomic_temp_then_rename() {
        let dir = tempfile::tempdir().expect("временный каталог");
        let path = dir.path().join("Gearport").join(JOURNAL_FILE);
        let file = JournalFile {
            version: JOURNAL_VERSION,
            created_unix: 42,
            deny_ids: vec![],
            entries: vec![],
        };
        file.save(&path).expect("запись");
        assert!(path.exists(), "финальный путь на месте");
        let siblings = std::fs::read_dir(dir.path().join("Gearport"))
            .expect("каталог")
            .map(|entry| entry.expect("запись каталога").file_name())
            .collect::<Vec<_>>();
        assert_eq!(
            siblings,
            vec![std::ffi::OsString::from(JOURNAL_FILE)],
            "без временного файла"
        );
        // Перезапись поверх существующего журнала - в тот же путь.
        file.save(&path).expect("повторная запись");
        let loaded = JournalFile::load(&path).expect("чтение");
        assert_eq!(loaded, file);
    }

    /// Дерево `guard` принимает `vendor` и `vendor-rollback`;
    /// останов по умолчанию - только план, запись - с `--confirm`.
    #[test]
    fn vendor_subcommands_parse_with_confirm_opt_in() {
        match parse_guard(&["vendor"]) {
            GuardCommand::Vendor(options) => assert!(!options.confirm),
            other => panic!("ожидался Vendor, получен {other:?}"),
        }
        match parse_guard(&["vendor", "--confirm"]) {
            GuardCommand::Vendor(options) => assert!(options.confirm),
            other => panic!("ожидался Vendor, получен {other:?}"),
        }
        match parse_guard(&["vendor-rollback", "--journal", "j.json"]) {
            GuardCommand::VendorRollback(options) => {
                assert_eq!(options.journal, Some(PathBuf::from("j.json")));
                assert!(!options.confirm);
            }
            other => panic!("ожидался VendorRollback, получен {other:?}"),
        }
    }

    /// Валидация журнала вендоров: чужая версия, вид записи и
    /// чужие имена отклоняются - журнал не доходит до отката.
    #[test]
    fn vendor_journal_validate_rejects_foreign_shapes() {
        let base = VendorJournalFile {
            version: JOURNAL_VERSION,
            created_unix: 1,
            entries: vec![VendorJournalEntry {
                kind: "service".into(),
                key: r"HKLM\SYSTEM\CurrentControlSet\Services\LGHUBUpdaterService".into(),
                name: "LGHUBUpdaterService".into(),
                previous: Some(RollbackValue::Dword(2)),
            }],
        };
        base.validate().expect("валидный журнал проходит");

        // Чугая версия.
        let wrong_version = VendorJournalFile {
            version: JOURNAL_VERSION + 1,
            ..base.clone()
        };
        assert!(wrong_version.validate().is_err());

        // Чужая служба вне белого списка.
        let foreign_service = VendorJournalFile {
            entries: vec![VendorJournalEntry {
                kind: "service".into(),
                key: r"HKLM\SYSTEM\CurrentControlSet\Services\DefenderService".into(),
                name: "DefenderService".into(),
                previous: Some(RollbackValue::Dword(2)),
            }],
            ..base.clone()
        };
        assert!(foreign_service.validate().is_err());

        // Неизвестный вид записи.
        let foreign_kind = VendorJournalFile {
            entries: vec![VendorJournalEntry {
                kind: "driver".into(),
                key: "HKLM".into(),
                name: "X".into(),
                previous: None,
            }],
            ..base.clone()
        };
        assert!(foreign_kind.validate().is_err());

        // Неизвестный ключ `Run`.
        let foreign_run = VendorJournalFile {
            entries: vec![VendorJournalEntry {
                kind: "run".into(),
                key: r"HKLM\Software\X".into(),
                name: "X".into(),
                previous: Some(RollbackValue::Text("v".into())),
            }],
            ..base
        };
        assert!(foreign_run.validate().is_err());
    }

    /// Журнал вендоров: save + load - EXACT, атомарная запись.
    #[test]
    fn vendor_journal_file_round_trips() {
        let dir = tempfile::tempdir().expect("временный каталог");
        let path = dir.path().join("vendor-journal.json");
        let file = VendorJournalFile {
            version: JOURNAL_VERSION,
            created_unix: 7,
            entries: vec![VendorJournalEntry {
                kind: "run".into(),
                key: HKCU_RUN.into(),
                name: "LGHUB".into(),
                previous: Some(RollbackValue::Text(r"C:\Logi\lghub.exe".into())),
            }],
        };
        write_vendor_journal(&file, std::slice::from_ref(&path)).expect("запись");
        let loaded = VendorJournalFile::load(&path).expect("чтение");
        assert_eq!(loaded, file);
        // Временный файл не остаётся.
        let siblings = std::fs::read_dir(dir.path())
            .expect("каталог")
            .map(|entry| entry.expect("запись каталога").file_name())
            .collect::<Vec<_>>();
        assert_eq!(
            siblings,
            vec![std::ffi::OsString::from("vendor-journal.json")],
            "без временного файла"
        );
    }

    /// Рендер плана: текст содержит вид, имя, цель; JSON - те же
    /// слоты; `previous: null` - честное «нет».
    #[test]
    fn vendor_render_shows_kind_name_target_and_honest_absence() {
        let view = VendorStatusView {
            mode: "dry-run".into(),
            journal: None,
            entries: vec![
                VendorEntryView {
                    kind: "service".into(),
                    name: "LGHUBUpdaterService".into(),
                    detail: "Start=4".into(),
                    previous: Some("2".into()),
                },
                VendorEntryView {
                    kind: "run".into(),
                    name: "LGHUB".into(),
                    detail: "удалить значение".into(),
                    previous: None,
                },
            ],
        };
        let text = render_vendor(&view, false).expect("текст");
        assert!(text.contains("LGHUBUpdaterService"), "имя в тексте: {text}");
        assert!(text.contains("текущее: нет"), "честное «нет»: {text}");
        let json = render_vendor(&view, true).expect("JSON");
        let value: serde_json::Value = serde_json::from_str(&json).expect("валидный JSON");
        assert_eq!(value["mode"], "dry-run");
        assert_eq!(value["entries"][0]["name"], "LGHUBUpdaterService");
        assert_eq!(value["entries"][1]["previous"], serde_json::Value::Null);
    }

    /// Строка из записи журнала: цель - `previous` (EXACT), а не
    /// константа; «нет» - честный `None`.
    #[test]
    fn vendor_journal_entry_view_target_comes_from_journal() {
        let entry = VendorJournalEntry {
            kind: "service".into(),
            key: r"HKLM\SYSTEM\CurrentControlSet\Services\LGHUBUpdaterService".into(),
            name: "LGHUBUpdaterService".into(),
            previous: Some(RollbackValue::Dword(3)),
        };
        let view = vendor_journal_entry_view(&entry);
        assert_eq!(view.detail, "вернуть Start=3");
        assert_eq!(view.previous.as_deref(), Some("3"));
        let removed = VendorJournalEntry {
            previous: Some(RollbackValue::Absent),
            ..entry.clone()
        };
        let removed_view = vendor_journal_entry_view(&removed);
        assert_eq!(removed_view.detail, "удалить значение");
        assert_eq!(removed_view.previous, None);
    }
}
