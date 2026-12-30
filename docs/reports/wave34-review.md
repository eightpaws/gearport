# Review wave34 (0.1.0): guard review fixes, msi-winget, wp9, advice-base, battery-cli, review wave33

Дата: 29.12.2026 (RTZ 2). Worktree `D:\work\gearport-wt\w10`, ветка `wave35/w10`.
База диффа: `544379ee` (wave33/w8) → `b7c56543` (HEAD, merge wave34/w8).
Зона ревью: шесть коммитов волны (см. ниже). Код не менялся.

## Проверено (реальные прогоны, `D:\work\gearport\cargo-msvc.cmd`, MSVC)

- `check -p gearport-cli --all-targets` - зелёный, ошибок нет.
- `test -p gearport-guard` - 17/17.
- `test -p gearport-advice` - 16/16.
- `test -p gearport-cli` - 411/411 (`lib.rs`), `main.rs` - 0 тестов.
- `test -p gearport-agent` - 40/40 (тестовый таржет мета), ошибки сборки нет.

Примечание к методу: часть содержимого, возвращённого `read_file`, не
совпала с файлами на диске (в частности, `cmd/battery.rs`: символы
`DeviceStatus`, `SUPPORTED_BATTERY_IDS`, `window_status` в дереве
отсутствуют, а компиляция проходит). Все выводы ниже сверены чтением
файлов через терминал (`cat`/`sed`) и прогонами сборки - `read_file`
для этой зоны не использовался как источник истины.

## Состав волны

| Коммит | Тема |
|---|---|
| `ca5d85e1` | guard review fixes (WindowsRegistryBackend в CLI, валидация журнала, идемпотентный remove, докстринг `encode_game_mode`) |
| `cb81b00b` | msi-winget (манифесты `EightPaws.Gearport.*`, `package-release-0.1.0.cmd`) |
| `334ca3ab` | wp9 (mio-гатч #2863, фикс #2701 ring-гард, ИНСТРУКЦИЯ) |
| `8b0984c7` | advice-base (крейт `gearport-advice`, `gearport help`) |
| `214786e6` | battery-cli (`gearport battery health`) |
| `fdea0a6f` | review wave33 (отчёты) |

## Findings

### Critical - нет

### High - нет

Guard: `build_policy` отклоняет `0x046d` на входе `apply`/`status`
(тест `build_policy_rejects_a_logitech_hwid` проходит); `WindowsRegistryBackend`
проверяет `deny` до первого реестрового вызова
(`windows::tests::non_policy_*_refused`, `remove_refuses_non_policy_path_before_registry`);
`JournalFile::load` валидирует каждую пару `(key, name)` против
`build_policy(&self.deny_ids)` журнала, т.е. подделанный журнал не может
записать чужие `HKLM\...\Run` и чужие `DenyDeviceIDs`
(`journal_load_rejects_entries_outside_policy` - на месте). `remove`
идемпотентен по `NotFound` (`remove_result`). `previous` - `u32`/`null`,
JSON-схема `StatusView` покрывает тестом (`json_status_view_shape`).

### Medium

- **M1. `JournalFile::load` не сверяет `version` с `JOURNAL_VERSION`.**
  Валидация покрывает только пары `(key, name)`; журнал v1-формата с
  любым `version` (например, будущий v2 с иной семантикой полей)
  принимается как есть. Практический риск невысок (записывает только
  сам агент в свой формат), но проверка версии - дешёвая страховка,
  которой сейчас нет. Файл: `crates/gearport-cli/src/cmd/guard.rs`,
  `fn JournalFile::load` (валидация без `version`).
- **M2. Манифест winget не готов к подаче.**
  `packaging/winget/EightPaws.Gearport.installer.yaml`:
  `InstallerSha256` - 64 нуля (плейсхолдер), `InstallerUrl` ведёт на
  `gearport-<...>-windows-<arch>.msi` под тегом `v0.1.0` апстрим-воркфлоу;
  `Silent`/`SilentWithProgress` - `/passive`, не `/quiet`. Отчёт
  `docs/reports/0.1.0-package.md` сам помечает плейсхолдеры как «заполнить
  при первой публичной выгрузке», т.е. это документированное состояние,
  а не скрытый дефект; до выгрузки силовое поле `InstallerSha256`
  и имя артефакта надо подтвердить.

### Low / наблюдения

- **L1.** `render()` в `cmd/guard.rs` печатает `target=1` как
  «целевое: 1» без имени файла - честный `null` в JSON есть
  (`previous`), в тексте `(нет)` тоже честный. Только косметика.
- **L2.** `blocked_ids` ищет `vid_046d` регистронезависимо - покрывает
  все варианты написания HWID; отказ до реестра. Корректно.
- **L3.** `gearport help` печатает подсказку и завершается с кодом 1
  (`clap::error::ErrorKind::DisplayHelp` в тесте `lib.rs`) - поведение
  стандартное, в отчётах `0.1.0-battery-cli.md`/`0.1.0-advice-base.md`
  задокументировано.
- **L4.** Везде в коде и отчётах имена пакетов были `gearport-*`, а
  в манифестах `EightPaws.Gearport.*`; это две разных оси (пакеты
  репозитория против идентификатора winget-пакета), противоречия нет.
  Отмечено, чтобы не было ложных «расхождений».

### Расхождения отчётов

Существенных не найдено:

- `0.1.0-guard-review-fixes.md`: утверждения (`WindowsRegistryBackend`
  в CLI, валидация журнала, `remove_result`, докстринг `encode_game_mode`
  7/8 байт) соответствуют коду; счётчик `gearport-cli (399)` устарел
  относительно текущего 411 - это рост тестов в более поздних
  коммитах волны, не расхождение.
- `0.1.0-wp9.md`: Mio-патч (`rev aa2fb046`) и `allow-git` в
  `.cargo/deny.toml` на месте; фикс #2701 (`pointer_is_over_the_ring`
  с `is_overlay` + 2 теста) соответствует описанию.
- `0.1.0-battery-cli.md`: код `cmd/battery.rs` соответствует описанию
  (`AgentSnapshot` → `evaluate`, `Unknown`-вердикт, `--device`),
  тесты зелёные.

## Итог

Критических и высоких дефектов в волне 34 не найдено. Два
средних - незаверенная версия в `JournalFile::load` (M1) и
плейсхолдерный `InstallerSha256`/URL в манфесте winget (M2) -
задокументированы выше; оба закрываются малыми правками вне зоны
этого ревю (код по заданию не менялся). Все прогоны компиляции и
тестов по расширенной зоне волны - зелёные.