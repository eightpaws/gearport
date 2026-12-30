# Живой G710+ в `gearport devices --json` (волна 25, железо 0.1)

Дата: 2026-12-28 (RTZ 2). Worktree: `D:\work\gearport-wt\w1`, ветка `wave25/w1`.
Сборка и тесты только через `D:\work\gearport\cargo-msvc.cmd`
(toolchain `stable-x86_64-pc-windows-msvc`, rust 1.101.0).

## Что сделано

Зона правок: `crates/gearport-cli/src/cmd/devices.rs` (+193 строки, ни один
другой файл крейта, `Cargo.toml` не тронут — `gearport-legacy` уже
зависимость `gearport-cli`, строка 26).

- `DeviceRow` получил поле `g710: Option<G710Live>` — ключ присутствует
  всегда, `null` на всех не-G710 строках (контракт `devinfo-contract.md`:
  отсутствие = `null`)
- `G710Live { leds, m_keys_lit, game_mode, backlight_report }` — только то,
  что железо ответило; позиция битов M1-M3/M-R — `[hypothesis]`
  (`g710-protocol.md`), не утверждение
- `g710_row_from_live()` — тонкий шов над `gearport_legacy::probe_g710_live()`:
  `DeviceNotFound`/`Unsupported` => нет строки (команда не падает),
  прочие ошибки => пометка в `stderr`, строки нет; живой зонд — только
  чтение (`IOCTL_HID_GET_FEATURE`), запись на клавиатуру не производится
- `g710_row(&G710LiveSnapshot)` — чистая проекция снапшота в строку:
  `category: "standalone"`, `kind: "keyboard"`, `vid: "046d"`,
  `pid: "c24d"`, `transport: "raw"`, состояние в `g710`
- `already_listed()` — когда хост сам перечислил `046d:c24d` (обход
  `hid-only` срабатывает только на пустом хосте), зонд не дублирует строку
- `game_mode` остаётся `null` при 8-байтовом кадре: `decode_game_mode`
  требует ровно 7 байт, Windows GET отдаёт 8 — честный `null`, а не
  догадка (`hw-g710-live.md`); решение — USBPcap-захват (`g710-protocol.md`
  §7)

Ничего вне зоны не тронуто; в `docs/GEARPORT-CODE-MAP.md` строка
«живой канал нет» устарела (в `gearport-legacy` уже есть `live.rs`), но файл
вне зоны правок этой волны.

## Тесты и проверки (команды и фактический вывод)

`cargo-msvc.cmd test -p gearport-cli` — PASS:

    running 329 tests
    test result: ok. 329 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out

(325 до волны + 4 новых: проекция строки, ошибки зонда, JSON-форма,
дедупликация.)

`cargo-msvc.cmd clippy -p gearport-cli --all-targets -- -D warnings` — OK,
предупреждений нет (две ошибки формы исправлены в ходе работы:
`unnested_or_patterns`, `redundant_closure_for_method_calls`).
Единоразовое `cargo::unused_workspace_package_fields` (корневой
`Cargo.toml`, `description`) — предсуществующее, вне зоны.

`cargo-msvc.cmd run -p gearport-cli --bin gearport -- devices --json` —
живой прогон на подключённой клавиатуре (фактический вывод, неизменённый):

    {
      "count": 4,
      "devices": [
        { "category": "receiver", ... "g710": null },
        { "category": "paired", ... "g710": null },
        { "category": "camera", ... "g710": null },
        {
          "category": "standalone",
          "kind": "keyboard",
          "vid": "046d",
          "pid": "c24d",
          "product": "Logitech G710 Keyboard",
          "transport": "raw",
          "g710": {
            "backlight_report": 0,
            "game_mode": null,
            "leds": "0x02",
            "m_keys_lit": 1
          }
        }
      ]
    }

Состояние читается ровно так, как ответило железо: LED-ниббл `0x02`
(1 из 4 бит), подсветка `0x00` (GET-дефолт прошивки), игровой режим
`null` (кадр 8 байт — `feature 5: expected 7 bytes, got 8`).

## Расхождения для Maintainer

- В задании строка описана как «категория `keyboard`»; в контракте
  (`devinfo-contract.md` §10.1.0, ожидаемый вид после распознавания G710+)
  категория — `standalone`, класс — `kind: "keyboard"`. Проверил реализацию
  по контракту: строка `category: "standalone"`, `kind: "keyboard"`.
- `game_mode: null` — ожидание USBPcap-захвата (8-байтный кадр у Windows
  GET); живой зонд (`hw-g710-live.md`) фиксирует это же.
- `usage_id`/`id`-строка `raw 046d:c24d usage ff00:NNNN` — плейсхолдер до
  захвата (`devinfo-contract.md` §6); в `devices --json` строка `id` не
  выводит, добавлена только строка состояния.

## Коммит

`wave25: g710-devices-integrate` (ветка `wave25/w1`, без пуша/мержа).