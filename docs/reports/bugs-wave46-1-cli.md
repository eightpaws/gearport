# Поиск ошибок: `crates/gearport-cli` (волна 46, Часть 1)

Дата: 29.12.2026 (RTZ 2, зима). Worktree `D:\work\gearport-wt\w1`,
ветка `wave46/w1`, база `2e1e5584` (merge wave45: wave45/w11).
Зона поиска: `crates/gearport-cli/src/cmd/{light,advice,guard,receiver,
migrate,mic,battery}.rs`, `cmd.rs`, `lib.rs`, `main.rs`.
Код не менялся. Базовая линия: `cargo test -p gearport-cli`
(VsDevCmd amd64, `RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-msvc`) —
441 тест, 0 провалов, `CARGO_EXIT=0`. Гипотезы о паниках и обходе
проверок проверялись автономными прогонами `rustc` вне репозитория
(см. §4), файлы проб — в `cache\scratch` рабочей машины.

## 1. Вердикт

Семь находок: 1 HIGH (обход песочной проверки `migrate convert`),
3 MEDIUM (паника на вводе, утечка серийника в выводе, порядок
записи реестра/журнала в `guard apply`), 3 LOW. Все воспроизводимы
или доказуемы чтением с точной строкой кода.

## 2. Находки

### F-1 (HIGH). `migrate convert --out`: проверка реальных конфиг-
каталогогов обходится на Windows (регистр и `..` не нормализуются)

`crates/gearport-cli/src/cmd/migrate.rs:475-487` (`run_convert`):

```rust
for dir in sandbox::real_config_dirs() {
    if out.starts_with(&dir) { /* отклонить, код 2 */ }
}
```

`real_config_dirs()` (`gearport-migrate/src/sandbox.rs:591-614`)
возвращает канонические пути (`canonicalize`), но `out` проверяется
как есть: `Path::starts_with` — посимвольное (побайтовое) сравнение
компонентов, **регистрозависимое** и **без нормализации `..`**.
Файловая система Windows регистронезависима и разрешает `..` при
открытии файла, поэтому `AtomicWriteFile` (строка 542) запишет в
реальный конфиг-каталог, минуя отклонение.

Воспроизведение (Windows, `%LOCALAPPDATA%\LGHUB` существует):

1. `gearport migrate convert --out "%LOCALAPPDATA%\LGHUB\..\LGHUB\evil.toml"`
   - `starts_with` даёт `false` (компонент `..`), запись уходит в
   реальную папку LGHUB;
2. или `--out "c:\users\<user>\appdata\local\lghub\evil.toml"`
   (строчными) - тот же обход из-за регистра.

Проверено: проба `probe4.exe` (вне репозитория) - `starts_with`
возвращает `false` и для регистра-варианта, и для пути с `..` при
реальном префиксе; код `run_convert` прочитан построчно.
Влияние: конвертированный черновик TOML ложится внутрь конфиг-
каталога приложения, который контракт (`§7`, `docs/specs/migrate-
contract.md`) обещает защищать до записи.

### F-2 (MEDIUM). `receiver pair bolt --address`: паника на 12-
байтной строке с не-ASCII символами

`crates/gearport-cli/src/cmd/receiver.rs:784-795` (`bolt_address`):

```rust
let clean = text.replace([':', ' '], "");
if clean.len() != 12 { bail!(...) }          // длина в БАЙТАХ
for (index, byte) in bytes.iter_mut().enumerate() {
    *byte = u8::from_str_radix(&clean[index * 2..index * 2 + 2], 16)
```

Срез по байтовым индексам паникует, если граница попадает внутрь
многобайтового символа. Ровно 12 байт набирается, например, смешан
ASCII+кириллица: `--address "aууууу"` ('a' + 5×'у' + 'b' = 1+10+1).
Дальше в `pair()` (строка 967) и `live_pair()` (строка 820) паника
не перехватывается - процесс падает со stack-trace вместо штатной
ошибки `--address не является корректным hex`.

Проверено: проба `probe3.exe` (вне репозитория) - `catch_unwind`
ловит `end byte index 2 is not a char boundary; it is inside 'у'
(bytes 1..3 of string)`; чистый ASCII и чистые 2-байтные символы
(все срезы на границах) паники не дают - то есть дефект именно в
смешанных/нечётных раскладках 12-байтного ввода. Воспроизведение:
`gearport receiver pair bolt --dry-run --address "aууууу"`
(или `--confirm` - паника до обращения к железу в обоих путях).

### F-3 (MEDIUM). `light list`: `address.identity` (серийник) печатается
без маскировки, вопреки политике приватности остальных команд

`crates/gearport-cli/src/cmd/light.rs:221-231`:

```rust
println!(
    "{} — {} ({:04x}:{:04x} usage {:04x}:{:04x})",
    device.display_name,
    address.identity,   // <- серийник, если есть
    ...
```

`RawDeviceAddress::identity` (`gearport-core/src/device.rs:699-716`)
- «serial if available, otherwise ephemeral OS-node identity».
Остальные команды (`mic`, `devices`, `battery`-путь `SerialPolicy`)
скрывают серийники/имена по умолчанию (`(private)`/`<redacted>`,
`cmd/mic.rs:60-68`, `cmd/devices.rs`), `light` - нет: нет ни
флагов `--include-private`/`--redact-serial`, ни маски. additionally
`select()` (строки 504-512) матчит `--device` по `identity`, т.е.
поиск по подстроке серийника - тоже без гейта.

Воспроизведение: `gearport light list` на машине с Litra с
серийником печатает серийник открыто; `gearport devices --json`
тот же серийник скрывает. Контракт `devinfo-contract §4`
(приватность id) нарушен для `light`. Проверено чтением; `light`
тестов на маски не имеет.

### F-4 (MEDIUM). `guard apply`: реестр пишется ДО журнала; сбой
записи журнала оставляет применённую политику без записи для отката

`crates/gearport-cli/src/cmd/guard.rs:249-264`:

```rust
require_live_registry()?;
let journal = apply_policy(&mut *backend, &policy)...;  // ЗАПИСЬ В РЕЕСТР
let file = JournalFile { ... };
let path = write_journal(&file)?;                        // ПОСЛЕ
```

Если `write_journal` падает (оба кандидата `%PROGRAMDATA%` и
`%LOCALAPPDATA%` - строки 144-153), команда выходит с ошибкой, но
реестр уже изменён: `rollback` (строка 289) не найдёт журнал и не
сможет откатить - состояние «применено, но не записано» недостижимо
для отката. Порядок обратный безопасному: сначала журнал (или
журнал-намерение), потом реестр.

Воспроизведение: `gearport guard apply --confirm` в окружении, где
оба каталога недоступны для записи (например, без прав на
`%PROGRAMDATA%` и с `LOCALAPPDATA` на только-что-подключённом
диске) - команда падает после изменения живого реестра. Проверено
чтением (`apply_policy` - `gearport_guard`, порядок в `guard.rs`
очевиден); на реестр без `--confirm` не выходит (строка 238).

### F-5 (LOW). `receiver live_pair`: результат `command_tx.send`
игнорируется

`crates/gearport-cli/src/cmd/receiver.rs:860-862`:

```rust
if family == ReceiverFamily::Bolt && device.address == address {
    let _ = command_tx.send(PairingCommand::Pair(device));
}
```

Если сессия уже завершилась (канал закрыт), `Pair` молча теряется:
пользователь получает `PairingError::Timeout` (строка 898) вместо
честной ошибки сессии. Проверено чтением; `let _ =` прозрачен.

### F-6 (LOW). `migrate convert --force`: пре-копия молча
перезаписывает прежний `.bak`

`crates/gearport-cli/src/cmd/migrate.rs:521-533`: `std::fs::copy`
в `<имя>.bak` zатирает существующий бэкап без проверки. Повторный
`--force` теряет предыдущую копию прежнего черновика - та самая
цена, от которой защищалась пре-копия (комментарий строки 506-509).
Проверено чтением.

### F-7 (LOW). `mic parse_percent`: принимает `+50` вопреки
«digits only»

`crates/gearport-cli/src/cmd/mic.rs:96-104`: `"+50".parse::<u8>()`
даёт `Ok(50)`; документация и тест (строка 300-302) обещают
«только цифры». Косметика ввода: `+100` пройдёт гейт. Проверено
чтением (семантика `str::parse` для `u8`).

## 3. Гипотезы, НЕ подтвердившиеся (для полноты)

- `brightness_command` `unreachable!` (light.rs:336): двусторонний
  `conflicts_with` clap действительно блокирует `--percent`+`--lumens`;
  тест (light.rs:908) подтверждает. Не дефект.
- Потеря `ExitCode` в `cmd.rs::run`: все ветки, объявленные как
  `Result<()>`, намеренно гасятся в `Ok(ExitCode::SUCCESS)`;
  `Migrate`/`Receiver`/`Battery`/`List`/`Api` возвращают коды явно
  (строки 85-110). Не дефект.
- `guard --deny 0x046d`: `build_policy`/`WindowsRegistryBackend`
  отклоняют до записи (тест guard.rs:509). Не дефект.
- `advice --redact-serial`: база не несёт приватных значений,
  `private_suppressed` честен (advice.rs:57-66, тесты 539-566).
  Не дефект.
- `select()`/`select_match()` в `light`/`battery`: неоднозначность
  и пустой список дают штатные ошибки (light.rs:491-522, тест
  558-576; battery.rs:326-348). Не дефект.

## 4. Методика

- Чтение целевых файлов целиком; `search_files` по `unwrap/expect/
  panic/unreachable` во всех семи модулях - продуктовых паник, кроме
  F-2, не найдено (все `expect` в `#[cfg(test)]`).
- Автономные пробы `rustc -O` вне репозитория (Windows, MSVC):
  `probe3.exe` - паника F-2 (смешанный 12-байтовый ввод);
  `probe4.exe` - `starts_with` регистрозависим и без нормализации
  `..` (основа F-1). Файлы проб: `D:\Programs\hermes\profiles\
  code-local\cache\scratch\`.
- `cargo test -p gearport-cli` - 441/441 зелёные (лог
  `cache\scratch\cli-test.log`, `CARGO_EXIT=0`).
- Код не изменялся; артефакты вне репозитория.

## 5. Итог

Семь находок (1 HIGH, 3 MEDIUM, 3 LOW). Ни одна не требует
остановки волны; F-1 и F-3 - кандидаты на фикс в волне 47
(нормализация/каноникация `--out` перед проверкой; маскировка
`identity` в `light`).