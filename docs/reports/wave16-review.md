# Волна 16 — ревью (до 179ea8c0)

Дата: 28.12.2026. Ветка: `wave17/w5`, worktree `D:\work\gearport-wt\w5`.
Зона: `06c5acdc..179ea8c0` (8 рабочих коммитов + мержи `wave16/w1`…`w8`),
23 файла, +2843/−66. Код не менялся.

| Коммит | Содержание |
|---|---|
| `20699ef4` | `devices-camera-audio` — `openlogi-cli/src/cmd/devices.rs` (+196): `camera_audio`-секция, `SerialPolicy`, баг-гейт онлайн-батареи |
| `449b1375` | `ci-final` — прогон CI-гейта волна 16 (отчёт, код не менялся) |
| `af7c67eb` | `autoinstall-review` — ревью спеки `vendor-autoinstall-block.md` |
| `38c16900` | `review-wave15` — отчёт (документ) |
| `80b29b0d` | `migrate-rollback` — `rollback_manifest.rs` (409) + `sandbox.rs`: манифест и откат песочницы |
| `f14bed32` | `camera-cli-spec` — спека `docs/specs/camera-audio-cli.md` (288) |
| `7c62581b` | `vendor-autostart-audit` — `tools/vendor_autostart_audit.py` (605) + тесты (268) |
| `aa62d58b` | `receiver-encoders` — `pairing/requests.rs`: шлюз записей приёмников, тело тестов |

## Итог: критических и высоких находок нет, утечек нет

### Утечки

- Поиск по всему диффу волны (`AKIA|ASIA|password *=|secret *=|token *=|
  api_key|BEGIN … PRIVATE`) — совпадения только в тексте отчётов
  (`wave15-review.md` пересказывает собственный поиск), реальных значений нет.
- `tools/vendor_autostart_audit.py` — только чтение: `winreg` с `KEY_READ`,
  `schtasks /query`, ни одного `subprocess`-исполнения, ни одного сетевый
  вызова, в отчёт печатаются только значения реестра уже на машине.
  Тесты (`tools/tests/test_vendor_autostart_audit.py`, 21 шт) работают на
  фиктивных словарях, реальный реестр/планировщик не трогают (проверено
  чтением кода; `--mock`-прогон в подпроцессе помечен как опциональный).
- `devices.rs`: приватные поля камер/аудио (`unique_id`, `serial`, `id`,
  `device_path`) по умолчанию `null`, `--include-private` — опциональный
  диагностический флаг; обложка `private_suppressed` отражает политику.

### Что проверено и подтверждено

1. `aa62d58b` (receiver-encoders): `requests.rs` — рефакторинг без смены
   протокола. Байты совпадают 1:1 со старыми `write_register(`:
   `open_unifying_lock` = `01 00 07`, Bolt `start/stop discovery` = `07 01/02 00`,
   `bolt_pair` = `01 00 <8 байт адреса> <auth> <30 байт энтропии>`,
   `bolt_unpair` = `03 <slot>`; ошибки (`Timeout`, `DeviceBusy`, `Feature`)
   прежние. Тесты зафиксировали таблицы байт (`pairing/tests.rs:73-81`) и
   перенесли существовавшие тесты открытия лок/дисквери.
2. `80b29b0d` (migrate-rollback): `resolve_target` отклоняет `..`,
   абсолютный путь и симлинк-побег до записи; десериализация манифеста
   валидируется (`from_items`); `remove_file` только на пути внутри
   песочницы; тесты покрывают семантику (`remove_a_recorded_item`,
   `restore_rejects_an_outside_target`).
3. `20699ef4` (devices): баг-гейт `paired.online.then(|| battery).flatten()`
   соответствует контракту §3 (`online: false` ⇒ `battery: null`) и покрыт
   тестами; `camera_audio` — пустой секции `[]`, не `null`.
4. `449b1375` (ci-final): отчёт честный — гейт сам зафиксировал красный
   `fmt` (79 блоков) и `clippy` (`gearport-migrate`, 11+17); это вход для
   следующей волны, не находка волны 16.

### Находки (medium/low, вне зоны правок — код не менялся)

1. **[medium, логика] `rollback_manifest.rs:238` — сбойный откат записывается
   как успех.** `rollback()` вызывает `restore_items(...)?`, затем
   безусловно `write_state(..., STATUS_ROLLED_BACK)` и печатает `ok` из
   `report`; если бэкап-файл удалён/повреждён (`restore_items` вернул
   `ok=false`, `report.ok=false`), состояние песочницы всё равно пишется
   как `rolled_back`. Повторный `rollback` увидит состояние `!= APPLIED` и
   вернёт пустой `empty_rollback_report` — файлы не восстановлены, а
   манифест уже удалён: потеря молчит на диске. Константа
   `STATUS_PARTIAL:41` определена, но не используется нигде (мёртвая).
   Предложение: при `!ok` писать `STATUS_PARTIAL` и завершаться ошибкой.
2. **[low, код↔контракт] `vendor_autostart_audit.py:32,540,579` — обещанный
   exit-код 2 не выдаётся.** Докстринг обещает `2 - ошибка сбора данных`,
   но `main()` возвращает 0/1 только по `worst_severity()` находок;
   `report.errors` (реестр/`schtasks` недоступен) на exit-код не влияют —
   CI не отличит «чисто» от «данные не собраны».
3. **[low, спека↔код] `docs/specs/camera-audio-cli.md` §2 — обложка
   расходится с `devices.rs`.** Спека показывает `data.devices[]` /
   `data.camera_audio`, фактический вывод `run()` — обложка верхнего
   уровня (`schema_version`, `source`, `count`, `devices`,
   `camera_audio`) без `data`-обёртки (волна 16, `devices.rs:260-277`).
4. **[info] `RollbackItem::backup` — абсолютный путь вне песочницы не
   проверяется**: манифест, записанный не самим инструментом, мог бы
   заставить `rollback` скопировать произвольный файл в песочницу.
   Угроза локальная и низкая (манифест пишет сам инструмент, а проверка
   `backup_*` в `ensure_sandbox` уже перекрывает основной вектор).

## Проверка (только через `D:\work\gearport\cargo-msvc.cmd`)

- `cargo check -p openlogi-device -p gearport-migrate -p openlogi-cli
  --tests` — GREEN (18.09 s, 0 ошибок; единственное предупрежение —
  манифест-поле `description` в `workspace.package`, вне волны).
- `cargo test -p openlogi-device -p gearport-migrate -p openlogi-cli` —
  GREEN: 100 + 282 + 891 = 1273 теста, 0 падений (unit + doc).
- `receiver.rs`/`roster.rs` в зоне волны не менялись (проверено `git diff`).

## Откат

`git revert` коммита `wave17: review-wave16` (этот отчёт, один файл).
Причина правок в зоне: волна 16 в исходном виде не содержит изменений
кода — правки этого ревью не требуются; находки 1-2 вынести в задачи
волны 18.