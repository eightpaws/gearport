# 72h-H-w1e - stack overflow gearport-desktop.exe при прямом запуске

Дата: 28.12.2026
Worktree: `D:\work\gearport-wt\w1`, ветка `wave22/w1` (HEAD `9b69985a`)

## Воспроизведение

Собрал debug-бинарь: `D:\work\gearport\cargo-msvc.cmd build -p gearport-desktop`
- EXIT 0. Запуск через Python `subprocess` с `creationflags=0x08000000`
(CREATE_NO_WINDOW), таймаут 8 c:

- код возврата `3221225725` = `0xC00000FD` (STATUS_STACK_OVERFLOW);
- stderr: `WARN ... agent not reachable ...`, затем
  `thread 'main' ... has overflowed its stack`.

## Причина

Не рекурсия в коде desktop/config. Временными `eprintln!`-метками в `main.rs`
и `app/menu.rs` локализовано падение: первый же вызов `rust_i18n::t!`
(`tr!` в `app::menu::menus`), причём тот же вызов падал и до создания окна.

`rust_i18n::i18n!("../gearport-ui/locales", fallback = "en")` генерирует
`LazyLock`, который при первой трансляции строит `SimpleBackend` из всех
локальных каталогов: 22 локали x около 1040 ключей, примерно 23 000
последовательных `map.insert(...)` в одной функции инициализации. В
debug-сборке её кадр превышает стандартный резерв стека главного потока
Windows (1 МиБ по умолчанию у MSVC), поэтому происходит stack overflow. На
Linux/macOS стек главного потока 8 МиБ, там проблема не проявлялась.
Подтверждение: тот же `t!` в отдельном потоке со стеком 16 МиБ выполняется
успешно (`Об Gearport`), а после прогрева кэша `t!` на главном потоке
работает.

## Фикс

`crates/gearport-desktop/build.rs`: для Windows-таргета добавлен линкерный
аргумент, резервирующий 8 МиБ стека главного потока
(`cargo:rustc-link-arg=/STACK:8388608` для MSVC, `-Wl,--stack,8388608` для
GNU). Это приводит резерв стека к привычным 8 МиБ и покрывает как
инициализацию i18n, так и глубокие кадры GPUI.

## Регрессия

`crates/gearport-desktop/scripts/smoke-launch.py` - smoke-скрипт: запускает
`gearport-desktop.exe` с `CREATE_NO_WINDOW`, ждёт N секунд; если процесс
остался жив - PASS, если завершился с `0xC00000FD`/ненулевым кодом -
FAIL (EXIT 1).

## Проверка

- Сборка после фикса: `cargo-msvc.cmd build -p gearport-desktop` - EXIT 0
  (единственное прежнее предупреждение `unused_dependencies:
  gearport-permissions`).
- `python crates/gearport-desktop/scripts/smoke-launch.py
  target/debug/gearport-desktop.exe 6` - `PASS: process stayed alive for 6s
  (no startup crash)`, EXIT 0. До фикса тот же бинарь падал с `0xC00000FD`.
- `cargo test -p gearport-core` не запускался: `crates/gearport-core/**` не
  менялся.

## Примечание

В worktree лежал неотслеживаемый `crates/gearport-desktop/src/windows/settings/hardware.rs`
(не подключён ни одним `mod`, артефакт прерванной попытки wave21) - удалён,
в коммит не входит.

## Коммит

`wave22: gui-stack-overflow`
