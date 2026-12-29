# Волна 50 - независимый триаж находок (поток w8)

- Дата: 29.12.2026. Ветка: `wave51/w8`, база `3b5707e3`.
- База верификации: `3b5707e3` (база волны 50; цитаты сверялись
  терминалом (`grep`/`sed`) по рабочему дереву w8). Отличие текущего
  `develop` (`4ccd5569`, зафиксировано 23:15 MSK) от `3b5707e3` -
  только фиксы волны 51: `632b9230` (w3-1, w2), `fd66104c` (w5-1, w1),
  `f23f75c2` (w5-2/w5-3, w4), `75092e2a` (w8-1/w8-2, w7). Код не
  менялся, сборка не запускалась; состояние `develop` продолжает
  двигаться, статусы ниже - на момент написания.
- Волны 48-49 (в базе): `f5b6107f` (migrate-HIGH-1), `dc8614d9` (guard-MED),
  `4c8602be` (migrate-MED), `81eb07bf` (desktop), `fe93d0bf` (cli-F).
  Ни одна из находок волны 50 ими не закрыта - все цитаты ниже актуальны
  на текущем дереве.
- Волна 51: `wave51/w1`, `w2`, `w4`, `w7` уже закоммитили и влили в
  `develop` фиксы w5-1, w3-1, w5-2/w5-3, w8-1/w8-2 (см. детали).
  `wave51/w3`, `w5`, `w6` - на `3b5707e3` без коммитов.

## Итоговая таблица

| # | Находка | Вердикт | Важность (было -> стало) | Статус на `develop` |
|---|---------|---------|--------------------------|---------------------|
| w3-1 | `DpiCapabilities` deserialize обходит проверку | подтверждена (на волне 50) | P2 -> P2 | закрыта: `632b9230` (w2) |
| w4-1 | `let _ =` на `write_manifest` в `rollback_step` | опровергнута | - | открыта, но не баг |
| w5-1 | `rollback` копирует из произвольного `backup` | подтверждена (на волне 50) | P1 -> P1 | закрыта: `fd66104c` (w1) |
| w5-2 | будущее `built_at` обходит `check_plan_age` | подтверждена | P2 -> P2 | закрыта: `f23f75c2` (w4) |
| w5-3 | гонка `unique_backup_path` (check-then-copy) | подтверждена | P2 -> P2 | закрыта: `f23f75c2` (w4) |
| w6-1 | `--deny ""`/пробел проходит валидацию | подтверждена | P2 -> P3 | открыта |
| w6-2 | `status`/dry-run на не-Windows - пустой `MemoryBackend` | подтверждена | P2 -> P3 | открыта |
| w6-3 | ротация журнала сиротит штампованный снимок | подтверждена | P3 -> P3 | открыта |
| w7-1 | help "RED" против фактического `<redacted>` | подтверждена | P2 -> P3 | открыта |
| w7-2 | паника сессии показана как `Timeout` | подтверждена | P2 -> P3 | открыта |
| w8-1 | `engine_updater` игнорирует канал | подтверждена | P2 -> P2 | закрыта: `75092e2a` (w7) |
| w8-2 | мастер импорта показывает сырой i18n-ключ | подтверждена | P2 -> P2 | закрыта: `75092e2a` (w7) |
| LOW-2 | `DenyDeviceIDsRetroactive` пишется безусловно | подтверждена | - -> P3 | открыта |
| LOW-3 | `blocked_ids` не видит `VEN_046D` | подтверждена | - -> P3 | открыта |
| LOW-5 | `rollback` печатает `target: 1` | подтверждена | - -> P3 | открыта |
| LOW-6 | `SetValueError` с пустым `name` | подтверждена | - -> P3 | открыта |

Итог: 15 подтверждено (6 из них уже закрыты в `develop`: w3-1, w5-1,
w5-2, w5-3, w8-1, w8-2), 1 опровергнута (w4-1). Понижена важность у
4 находок (w6-1, w6-2, w7-1, w7-2: P2 -> P3); для LOW-2/3/5/6 источник
P-уровни не присваивал - триаж присваивает P3. Открытые для
исправления: 9 x P3 (w6-1, w6-2, w6-3, w7-1, w7-2, LOW-2, LOW-3,
LOW-5, LOW-6); на `4ccd5569` среди открытых P1/P2 не осталось.

## Детали

### w3-1 - P2, подтверждена, уже закрыта в `develop`

Цитата (база волны 50, `crates/openlogi-core/src/hid/dpi.rs:63-97`):
`#[derive(..., Serialize, Deserialize)] pub struct DpiCapabilities { values:
Vec<Dpi> }`, `min()`/`max()` индексируют `values` без проверки; инвариант
«список непустой» только в `new()` (`WriteError::EmptyDpiList`). `DpiInfo`
вложен в `DpiCapabilities` (`dpi.rs:159-165`) и едет по IPC (`read_dpi`).

На текущем `develop` исправлено коммитом `632b9230` ("fix: validate
DpiCapabilities on deserialize"): `#[serde(try_from = "DpiCapabilitiesWire")]`
+ `TryFrom<Vec<Dpi>>` с проверкой непустоты; десериализация больше не может
построить паникующий `min()`/`max()`. Фикс использует тот же приём,
что у `RingAction`. Вердикт: находка была верна на базе
волны 50; на `develop` закрыта.

### w4-1 - опровергнута

Цитата (`crates/openlogi-agent-core/src/migrate.rs:164-169`):

```rust
if !report.ok
    && let Ok(mut manifest) = gearport_migrate::rollback_manifest::read_manifest(&dir)
{
    manifest.status = gearport_migrate::rollback_manifest::STATUS_PARTIAL.to_string();
    let _ = gearport_migrate::rollback_manifest::write_manifest(&dir, &manifest);
}
```

Опровержение: описанный сценарий «на диске остаётся устаревший `applied`»
невозможен. `rollback_manifest::rollback()` (`rollback_manifest.rs:253-264`)
перед возвратом `Ok` сама пишет `STATUS_PARTIAL` в state и в манифест
через атомарные `write_state`/`write_manifest` с `?`: если запись упала,
`rollback()` вернула `Err`, и ветка `Ok(report)` в `rollback_step` не
достигается. Ветка `!report.ok` исполняется только когда `rollback()` уже
успешно записал `STATUS_PARTIAL`; `let _ =` в `rollback_step` перезаписывает
то же самое значение и его провал ничего не меняет. `status_step` увидит
`partial`, не `applied`. Сам `let _` - безобидная избыточная запись, не
расхождение. Важности нет (не находка).

### w5-1 - P1, подтверждена, уже закрыта в `develop`

Цитаты (база волны 50, `crates/gearport-migrate/src/rollback_manifest.rs`):
`pub backup: Option<PathBuf>` (строки 58, 91) - из JSON как есть;
`read_manifest` валидирует только `entry.target` через `resolve_target`
(строка 139); `fs::copy(backup, &target)?` (строка 171) - без проверки
источника. Живой путь использует ту же функцию (`live.rs:421`).

На текущем `develop` исправлено коммитом `fd66104c` ("fix: validate
rollback backup source path"): `validate_backup_source` требует, чтобы
`backup` лежал внутри `<sandbox>/.gearport/backups/` (лексическая проверка
компонентов + канонизация самого глубокого существующего предка против
симлинков), до копирования. Фикс покрывает оба бэкенда (песочница и live).
Вердикт: находка была верна; закрыта.

### w5-2 - P2, подтверждена, закрыта в `develop`

Цитата (`crates/gearport-migrate/src/sandbox.rs:1376-1382`):

```rust
let age = now - built;
if age > 0 && f64::from(u32::try_from(age).unwrap_or(u32::MAX)) > max_age {
    return Err(SandboxError::Expired { ... });
}
```

`age <= 0` (план с будущим `built_at`, например 2030) проходит молча;
вызовы без `--force`: `sandbox.rs:1023`, `live.rs:163`. Существующий тест
покрывает только абсурдные годы, отклоняемые парсером (`sandbox.rs:2250`:
`i64::MAX` и `1000001` -> `None`), а 2030 парсится нормально: ветка
`age > 0` не срабатывает для отрицательного возраста, и охрана свежести
обходится одной подделанной датой. Дрейф часов вперёд на машине-генераторе
даёт тот же эффект. Важность P2 - верна.

На текущем `develop` исправлено коммитом `f23f75c2` ("fix: migrate
sandbox future plan and backup race"): условие стало `if age < 0 || ...`
("План из будущего - невалидный по контракту: отказ `Expired`"), добавлен
тест `future_plan_rejected_without_force`. Закрыта (ветка `wave51/w4`).

### w5-3 - P2, подтверждена, закрыта в `develop`

Цитаты: `unique_backup_path` (`sandbox.rs:946-958`) выбирает путь по
`exists()`, затем `backup_existing`/`backup_live_target` (`sandbox.rs:976`,
`live.rs:436-443`) делают `fs::copy(target, &dst)`. `grep` по
`crates/gearport-migrate` не нашёл ни `flock`, ни `create_new`, ни
межпроцессной блокировки; `read_state` тоже check-then-act. Два одновременных
`apply` в один и тот же каталог в ту же секунду пишут в один `dst`;
`fs::copy` на Windows затирает. Сценарий редкий (нужна гонка), но исход -
восстановление не того файла и `partial` (код 6) без возможности отличить
подмену. P2 - верна.

На текущем `develop` исправлено `f23f75c2`: `unique_backup_path` резервирует
путь атомарно (`OpenOptions::new().write(true).create_new(true)` вместо
`exists()` + `fs::copy`), при коллизии - счётчик `-2`, `-3`, …. Закрыта
(ветка `wave51/w4`).

### w6-1 - P2 -> P3, подтверждена

Цитата (`crates/gearport-guard/src/policy.rs:82-88`):

```rust
let upper = id.to_ascii_uppercase();
// Ищем `VID_046D` в любом контексте (USB\, HDA\\, …).
if upper.contains(&format!("VID_{LOGITECH_VENDOR_ID:04X}")) {
```

Пустая строка и строка из пробелов не содержат `VID_046D`, проходят
`blocked_ids`; `default_policy` кладёт в политику `PolicyValue { name: "" }`
(`policy.rs:53-66`), allowlist бэкенда (`windows.rs:37-58`) эту пару
пропускает. Итог - значение с пустым именем в
`HKLM\...\Restrictions\DenyDeviceIDs`. Важность P3 (завышена): вход валидируется
только по вендор-токену, пустое имя безвредно для работы механизма ОС;
дефект - лакуна входной валидации, чинится гейтом в `blocked_ids`.

### w6-2 - P2 -> P3, подтверждена

Цитата (`crates/openlogi-cli/src/cmd/guard.rs:244-248`):

```rust
#[cfg(not(windows))]
{
    let _ = deny;
    Ok(Box::new(gearport_guard::backend::MemoryBackend::empty()))
}
```

`status` (`guard.rs:269-282`) и dry-run `apply` (`guard.rs:351-370`) строится
на пустом `MemoryBackend`, `get` -> `Ok(None)` (`backend.rs:75-77`), рендер
печат `"  {}\{} = {} (текущее: {})"` с «текущее: нет» (`guard.rs:467`,
закреплено тестом `guard.rs:671`). На не-Windows хосте реестра нет, а вывод
утверждает, что политика не записана. Чтение - ложная картина, запись
защищена `require_live_registry` (только `--confirm`, `guard.rs:253-258`).
Важность P3 (завышена): чисто информационный дефект, данные не страдают.

### w6-3 - P3, подтверждена

Цитата (`crates/openlogi-cli/src/cmd/guard.rs:162-164`):

```rust
if let Some(rotated) = rotated {
    let _ = std::fs::rename(&rotated, candidate);
}
```

`rotate_existing_journal` (`guard.rs:180-201`) переименовывает журнал в
`guard-journal.<stamp>.json`; если `file.save` падает и откатный `rename`
тоже падает (или процесс обрывается), снимок остаётся под штампованным
именем, а `newest_journal` (`guard.rs:205-225`) сканирует только
канонические кандидаты -> «журнал не найден». Воспроизводится в тесте
с гарантированным отказом записи. P3 - верна (крайний сценарий, обход через
`--journal <PATH>`).

### w7-1 - P2 -> P3, подтверждена

Цитата (`crates/openlogi-cli/src/cmd/receiver.rs:122-123`):

```rust
/// Mask slot unit ids and stored names with "RED" instead of hiding
/// them, so a reader can tell "withheld" from "empty".
```

Фактический маркер - `const REDACTED: &str = "<redacted>"`
(`crates/openlogi-cli/src/cmd/devices.rs:99`), используется в `slot_detail`
(`receiver.rs:377`, `385-388`); контракт `docs/specs/devinfo-contract.md:169`
фиксирует `"<redacted>"`. Help обещает маркер "RED", которого в выводе нет.
Важность P3 (завышена): рассинхрон документация/факт, поведение не
ломается; минимальная правка - докстринг.

### w7-2 - P2 -> P3, подтверждена

Цитаты (`crates/openlogi-cli/src/cmd/receiver.rs:916`, `:933`):

```rust
if let Ok(Err(error)) = handle.await {
    failure = Some(error);
}
...
let error = failure.unwrap_or(PairingError::Timeout);
```

`handle = tokio::spawn(run_pairing(...))` (`receiver.rs:873`). Паника или
отмена задачи даёт `Err(JoinError)`, который паттерн `Ok(Err(..))` молча не
берёт, `failure` остаётся `None`, пользователь видит `Timeout` вместо
источника сбоя. Важность P3 (завышена): путь срабатывает только при панике
сессии; дефект - классификация ошибки, не потеря данных.

### w8-1 - P2, подтверждена, закрыта в `develop`

Цитата (`crates/openlogi-desktop/src/platform/updater.rs:156-171`):

```rust
fn engine_updater(channel: UpdateChannel, cx: &mut Context<Updater>) -> Updater {
    ...
    let mut config = EngineConfig::new(version).verification(Verification::Checksum);
    let _ = channel;
    ...
}
```

Модульная документация (`updater.rs:31-34`) обещает «the engine reads that
channel's manifest»; по всему `openlogi-desktop` нет ни `include_prereleases`,
ни чтения `channels/<channel>/latest.json` (единственные упоминания
`channels/` - URL в тестах `manifest_host_from_url`, `updater.rs:406-439`).
Выбор канала на движке не работает: `GitHubSource` строится без канала.
Важность P2 - верна (видимый отказ функциональности, обещанного модулем).

На текущем `develop` исправлено коммитом `75092e2a` ("fix: updater
channel handling and import wizard error key"): `engine_updater` строит
`GitHubSource` через `engine_source(channel)` с
`include_prereleases(channel_includes_prereleases(channel))` (Beta
учитывает pre-releases). Закрыта (ветка `wave51/w7`).

### w8-2 - P2, подтверждена, закрыта в `develop`

Цитаты (`crates/openlogi-desktop/src/windows/import_wizard.rs:306`, `:320`,
`:1073-1079`):

```rust
self.last_error = Some("import_wizard.status_agent_unavailable".to_string());
...
let key = match error.as_str() {
    "agent_unavailable" => "import_wizard.status_agent_unavailable",
    "import_wizard.error_missing_sandbox" => "import_wizard.error_missing_sandbox",
    other => return SharedString::from(other),
};
tr!(key)
```

В `last_error` кладётся полный ключ, рендерер матчит только короткий
`agent_unavailable` и полный `import_wizard.error_missing_sandbox`; полное
значение падает в `other` и показывается литералом. Ключ существует в
каталогах (`crates/openlogi-ui/locales/en.toml`, секция `[import_wizard]`,
используется и в самом файле, строка 1060). Сопутствующее наблюдение:
первая ветка ошибки (`import_wizard.rs:305-307`) не делает `cx.notify()`,
в отличие от второй (`:312-321`), - гипотеза 2 отчёта w8 только усиливает
находку. Важность P2 - верна (сырой ключ виден пользователю на обычном
отказе агента).

На текущем `develop` исправлено `75092e2a`: рендерер матчит и полный ключ
`"agent_unavailable" | "import_wizard.status_agent_unavailable"`; добавлен
тест `footer_error_line_translates_the_stored_keys`. Закрыта (ветка
`wave51/w7`).

### LOW-2 - P3, подтверждена

Цитата (`crates/gearport-guard/src/policy.rs:44-49`): `DenyDeviceIDsRetroactive`
= 1 кладётся в `values` безусловно, в том числе при пустом `--deny`
(гейт есть только у `DenyDeviceIDs`, `policy.rs:53`).
Параметр `DenyDeviceIDsRetroactive` без deny-списка безвреден (нечего
ретроактивно блокировать) - избыточный DWORD, не поломка. Важность: P3
(триаж; в источнике P-уровень не присваивался). Осторожно при фиксе: `JournalFile::validate`
(`crates/openlogi-cli/src/cmd/guard.rs:525`) пересобирает политику из
`deny_ids` журнала - старые журналы (пустой deny + запись
`DenyDeviceIDsRetroactive`) перестанут загружаться; фикс должен
версионировать запись в журнале, как отмечено в отчёте w6.

### LOW-3 - P3, подтверждена

Цитата (`crates/gearport-guard/src/policy.rs:84-88`): проверка только
`VID_046D` (`upper.contains(&format!("VID_{LOGITECH_VENDOR_ID:04X}"))`).
Форма `HDAUDIO\FUNC_01&VEN_046D&DEV_10ED` содержит `VEN_046D`, не
`VID_046D`, и проходит в `DenyDeviceIDs` - спека §5 п.1 запрещает ломать
«и его интерфейсы». Важность: P3 (триаж; в источнике P-уровень не
присваивался): сценарий условный
(оператор сам вводит HDAUDIO-форму), восстановим через откат; фикс
тривиален - отклонять любой токен `046D` (`VID_`/`VEN_`).

### LOW-5 - P3, подтверждена

Цитаты (`crates/openlogi-cli/src/cmd/guard.rs:414`, `:438`): `target: 1`
зашит в dry-run и в «после» `rollback`, хотя цель отката - `entry.previous`
(`None` => удалить); рендер печатает `target` как есть
(`guard.rs:463-468`). Чистая логика вывода, P3 - верна.

### LOW-6 - P3, подтверждена

Цитата (`crates/gearport-guard/src/windows.rs:80-86`):

```rust
fn policy_subpath(key: &str) -> Result<&str, SetValueError> {
    key.strip_prefix(HKLM_PREFIX).ok_or_else(|| SetValueError {
        key: key.to_owned(),
        name: String::new(),
        reason: "политика решает только HKLM\\-пути".to_owned(),
    })
}
```

Пустое `name` -> `Display` печатает `key\: `. Вызывающий `set`/`get`/
`remove` имя имеет; P3 - верна.

## Покрытие триажа

- Все 12 находок шести отчётов и 4 оценки guard-LOW сверены по коду
  (`grep`/`sed`), цитаты и строки подтверждены на текущем дереве.
- Проверено, что фиксы волн 48-49 и волны 50 w1/w2 (`20368dfe`
  ipc-N1/N2, `ccf11f39` migrate-INFO-9) не закрывают ни одной из находок.
- Волна 51: w1, w2, w4, w7 закрыли w3-1, w5-1, w5-2/w5-3, w8-1/w8-2
  (в `develop`); w3, w5, w6 - без коммитов.
- Сборка и тесты не запускались (read-only задача); вердикты - по коду.
