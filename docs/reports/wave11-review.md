# Ревью волны 11 (до f03ead82)

Дата: 2026-12-28. Worktree: D:\work\gearport-wt\w5, ветка wave12/w5.
База: 828922e9..f03ead82. Область: 844744d0 (workspace-check), ae5f06f4
(gearport-bin), ffbfe62d (demo-dry-run), 3fa1cff0 (camera-audio-spec),
b238a980 (legacy-devices-spec), 48bacd45 (gshift-dpi-spec), 85ce96d5
(usbpcap-parser) + 8 merge-коммитов w1..w8.

## Итог

Critical: 0. High: 0. Секретных утечек: не обнаружено.
Средних/низких наблюдений: 4 (ниже).

## Проверено (все команды через D:\work\gearport\cargo-msvc.cmd)

- `check -p openlogi-cli --bin gearport` — OK (единственный изменение кода
  в волне: crates/openlogi-cli/src/main.rs, 11 строк).
- `test -p openlogi-cli --lib` — 259 passed, 0 failed.
- `clippy -p openlogi-cli --all-targets --no-deps -- -D warnings` — OK.
- `python tools/tests/test_usbpcap_g710_parse.py` — 30/30 OK.
- `scripts/demo-dry-run.cmd` — по документированному прогону (72h-H-w2)
  все 4 шага (devices --json, devices --install-detect, migrate detect,
  migrate plan) завершились exit 0; лог docs/reports/demo-dry-run.log
  (527 строк) соответствует.

## Секреты

- Grep по ключевым словам (api_key, token, secret, password, PRIVATE KEY,
  длинные hex, sk-/ghp_/xox) по tools/, scripts/, crates/openlogi-cli,
  docs/reports/, docs/specs/: совпадений-секретов нет.
- В логе и отчётах встречаются только маскированные значения
  (вида "[СЕКРЕТ - ...]", "*"), а также локальные пути профиля
  пользователя (C:\Users\...) — это не ключи.
  Вывод: утечек нет.

## Наблюдения (средние/низкие)

1. [СР] crates/openlogi-cli/src/main.rs — файл без завершающего
   переноса строки; `cargo fmt --all -- --check` на этом файле падает
   ("Diff in ...main.rs:9: +"). Единственный формат-дефект, введённый
   волной 11. Прочие fmt-диффы (gearport-legacy, gearport-migrate,
   gearport-openlogi, openlogi-cli/lib.rs, mouse_buttons) — файлы не
   менялись в волне, т.е. это пред-существующее состояние базы.
2. [СР] `cargo clippy -p openlogi-cli --all-targets` (без --no-deps)
   падает на 10 ошибках компиляции gearport-migrate; в саму волну они
   не введены (git log по затронутым файлам пуст до 828922e9).
   Пред-существующая проблема, но она ломает полный clippy-гейт,
   который сейчас проходит только с --no-deps.
3. [НЗ] demo-dry-run.cmd: жёстко зашит абсолютный путь
   `set MSVC=D:\work\gearport\cargo-msvc.cmd` (строка 26) — скрипт
   машинозависим; пути вычисляемых относительно себя
   (%~dp0..\..\gearport) не существует (D:\work\gearport-wt\gearport),
   поэтому хардкод по сути единственный рабочий вариант, но стоит
   пометить в документации.
4. [НЗ] В новой бинарке `gearport` (ae5f06f4) нет своего entry-отдела
   в packaging (.wxs по-прежнему пакует openlogi.exe из крейта
   openlogi); если gearport — целевое имя для релиза, пакетирование
   надо обновлять отдельно (вне зоны волны).

## Вердикт

Волна 11 безопасна для мержа: кодовых рис нет, единственный новый
формат-дефект (п.1) тривиально чинится `cargo fmt -p openlogi-cli`.
Пункты 2–4 — пред-существующие/организационные, к волне 11 не
относятся по вине, но зафиксированы для волны 12.
