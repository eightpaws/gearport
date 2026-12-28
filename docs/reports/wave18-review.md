# Ревью волны 18 (7a859b05..bacb76d7, 7 коммитов)

Дата: 28.12.2026. Worktree: `D:\work\gearport-wt\w5`, ветка `wave20/w5`.
Код волны не менялся; артефакт - только этот отчёт. Все прогоны - через
`D:\work\gearport\cargo-msvc.cmd` из корня worktree.

## Состав волны

| Коммит | Тема | Файлы |
|---|---|---|
| `b93952f2` | desktop-build | `docs/reports/72h-H-w1.md` (+34) |
| `efcfff53` | ui-inspector-plan | `docs/specs/ui-inspector-plan.md` (+313), `72h-H-w2.md` (переписан) |
| `0408a9a1` | final-demo | `scripts/demo-dry-run.cmd`, `docs/reports/demo-dry-run.log`, `72h-final-demo.md` (+2391), `72h-H-w8.md` (+80) |
| `b478d5d2` | privacy-fixes | `crates/openlogi-cli/src/cmd/devices.rs` (+24/-3), `72h-C-w7d.md` (+75) |
| `e30b58c4` | 72h-итог-update | `docs/reports/72h-итог.md` (+259/-327) |
| `d9d50966` | review-wave17 | `docs/reports/wave17-review.md` (+100) |
| `a80bfe1c` | receiver pair/unpair dry-run | `cmd/receiver.rs` (+473), `cmd.rs` (+3/-2), `pairing.rs` (+5), `72h-C-w3h.md` (+93) |

## Проверки (свежие, на `55f029b3`; Rust-код между `bacb76d7` и HEAD не менялся)

1. `cargo-msvc.cmd test -p openlogi-cli` - **299 passed, 0 failed** (EXIT 0).
2. `cargo-msvc.cmd fmt --all -- --check` - **EXIT 1, 87 блоков** в 14 файлах.
   В `crates/openlogi-cli/src/cmd/receiver.rs` - **10 блоков** (строки 231,
   241, 286, 313, 327, 444, 458, 475, 593, 784). На базе `7a859b05` тот же
   файл даёт **6 блоков** (`rustfmt --check` на извлечённом файле), т.е.
   волна 18 добавила **+4 блока** в `receiver.rs`. Остальные 77 - долг волн
   11-17 (`sandbox.rs` 29, `lgs_plan.rs` 17, `wal.rs` 7, `fixture_manifests.rs` 6
   и т.д.).
3. `cargo-msvc.cmd clippy -p openlogi-cli -p openlogi-device --all-targets -- -D warnings`
   - **EXIT 101**, но падает на зависимости `gearport-migrate` (те же 11 ошибок
   lib, что в волнах 16-17); до проверки `openlogi-cli`/`openlogi-device`
   прогон не доходит. Своих ошибок в новых файлах не видно (отчёт и
   `acceptance.md` утверждают то же), но независимо подтвердить это на HEAD
   нельзя, пока не зелёный `gearport-migrate`.

## Находки

### HIGH-1. Формат-гейт красный, и часть красноты внесена волной 18

`receiver.rs` в волне 18 вырос с 6 до 10 fmt-блоков: новый код `pair/unpair`
(`bolt_pair_packets`, `pair`, `unpair`, `print_packets`, тесты) не отформатирован.
CI-джоба rustfmt падает на любом коммите волны. Волна 19 Rust-код не трогала,
т.е. долг перешёл дальше без изменений.

### HIGH-2. `openlogi-desktop.exe` падает stack overflow при прямом запуске

`72h-H-w1.md` честно фиксирует: `cargo build -p openlogi-desktop` - EXIT 0,
но запуск бинаря из консоли даёт `agent not reachable` и **stack overflow в
main**. Волна ограничилась сборкой, диагностику отложила. Это не косметика:
в волне 19 (`e74fab42`) этот же бинарь кладётся в release-артефакт `dist\`,
и `72h-H-w1b.md` проверяет запуском только `gearport.exe --version` -
сломанный GUI-бинарь уезжает в релиз непроверенным. Риск для приёмки
продукта высокий, пока причина не найдена (мок-агент? отсутствие сессии?
рекурсия в инициализации?).

### MEDIUM-1. Финальный демо-лог снят на базе волны, а не на её коде

`docs/reports/demo-dry-run.log`, шапка: `commit: 7a859b05`, `worktree w8`.
Это базовый коммит волны 18: `receiver pair/unpair --dry-run` (`a80bfe1c`) в
нём ещё отсутствует и в логе не участвует. Шесть команд демо покрывают
`devices`, `receiver slots`, `migrate detect/plan/plan lgs`, `list`, но не
новый код волны. При этом `72h-final-demo.md`/`acceptance.md` ссылаются на
лог как на финальный демо-прогон волны 18 - артефакт верифицирует состояние
до волны, а не хед. Формально `72h-H-w8.md` пишет базу `7a859b05`, но
итоговые документы читаются иначе.

Дополнительно: `receiver slots --json` в логе завершается EXIT 0, но с
`slot read failed: no pairing slot could be read` и `count: 0, receivers: []`
(на 046d:c547). `acceptance.md` (волна 19) считает это "все коды 0" - ошибка
по смыслу скрыта контрактом 0/2.

### MEDIUM-2. Пути и хэши локальной машины в закоммиченных артефактах

В `demo-dry-run.log`, `72h-final-demo.md`, позже в `e2e-migrate.log` и
`72h-H-w4.md` зафиксированы `C:\Users\Greensneak\AppData\Local\LGHUB\settings.db`,
`...\Logitech Gaming Software`, SHA-256 `settings.db` (`9f9741c9...`) и WAL
(`1c65d841...`), `D:\work\gearport-wt\wN`. Секретов (паролей, токенов, ключей,
серийников) в дифе не найдено; серийник ресивера и USB instance id камеры в
`list` заменены плейсхолдерами. Но имена пользователя и хэши личных БД - не
публичные данные; для публичного репозитория это утечка конфигурации
разработчика (класс MEDIUM, не critical).

### MEDIUM-3. `--address` / `--slot` в dry-run: валидация неполная

`receiver pair` чистит только `:` и пробел (`text.replace([':', ' '], "")`);
адрес с дефисами (`aa-bb-...`) отвергается как неверной длины, хотя формат
`aa:bb:...` и `aabb...` разрешён. `--address` для `unifying` молча
игнорируется (принимается любой мусор). `unpair --slot` проверяется на
`1..=MAX_SLOTS`, но для Unifying максимум может быть другим - здесь
используется общий `MAX_SLOTS = 6`. На запись это не влияет (dry-run), но
CLI-контракт неровный; лучше валидировать строго и отклонять лишние опции.

### MEDIUM-4. `pub mod requests` расширяет публичный API `openlogi-device`

`pairing.rs`: `pub(crate) mod requests` -> `pub mod requests`. Мотивация
(печатать те же байты, что шлёт устройство) понятна, комментарий есть, но это
публичная поверхность крейта и потенциально ломает semver-границу при
рефакторинге энкодеров. Альтернатива - узкая `pub` обёртка/функция-проекция.
Не блокер.

### LOW-1. `72h-H-w2.md` перезаписан поверх отчёта волны 11

Файл волны 11 `demo-dry-run` заменён содержимым UI-плана; старое доступно
только в git-истории. В отчёте это оговорено, но имя файла перестало
соответствовать единственному содержимому - путает навигацию по 72h-отчётам.

### LOW-2. `print_packets --json` собирает документ через `json!`

Схема (`schema_version: 1`, `dry_run: true`, `packets`) задана в одном месте
inline, без типизированной структуры `Document`. Раз формат объявлен
контрактом, стоит вынести в `Serialize`-структуру, иначе следующие поля
разъедутся с тестами.

## Утечки секретов

Не обнаружено. По диффу `7a859b05..bacb76d7` grep по `password|token|secret|
api_key|Bearer|-----BEGIN|@gmail|@yandex|192.168.` даёт только прозу отчётов
("0 вхождений", `secret_values_ignored: 0`) и тестовые фикстуры. `devices.rs`
в `b478d5d2` расширяет маскирование (`name` микрофона в
`ENDPOINT_PRIVATE_FIELDS` для `Suppress`/`Redact`), регресса нет - тесты на
три политики добавлены.

## Итог

Новый код волны 18 (`receiver pair/unpair --dry-run`) изолированный и
read-only: без `open_hidpp`, без записи в устройство, `--dry-run` обязателен
и проверяется в рантайме (`bail!`), `--json` и валидация слота есть, 299
тестов зелёные. Главные проблемы: красный fmt-гейт с +4 блоками от волны
(HIGH), stack overflow `openlogi-desktop.exe`, который волна 19 отгружает в
release (HIGH), и демо-артефакт, снятый на базе волны, а не на её коде, плюс
локальные пути/хэши в логах (MEDIUM). Открытых critical-находок и утечек
секретов нет.
