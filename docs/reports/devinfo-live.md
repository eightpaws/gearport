# WP2: `devices --json` вживую на этом ПК

Дата: 28.12.2026. Worktree: `D:\work\gearport-wt\w7`, ветка `wave5/w7`.
Бинарь: `openlogi` (пакет `crates/openlogi`); `openlogi-cli` — библиотека
без bin-цели. Сборка/запуск — только через
`D:\work\gearport\cargo-msvc.cmd`.

## Команда

```
MSYS2_ARG_CONV_EXCL='*' MSYS_NO_PATHCONV=1 cmd /c 'D:\work\gearport\cargo-msvc.cmd run -p openlogi -- devices --json'
```

Первая попытка ровно с `-p openlogi-cli` (как в задании) упала:
`error: a bin target must be available for cargo run` — это ошибка
выбора пакета, не дефект `devices.rs`; исполняемая цель — `openlogi`.

## Реальные устройства (вывод, exit 0)

`source: direct` — агент не запущен, инвентарь прочитан напрямую с железа.

| # | category | product | vid:pid | transport | battery |
|---|---|---|---|---|---|
| 1 | receiver | Lightspeed Receiver | 046d:c547 | lightspeed | — |
| 2 | paired | G502 X LIGHTSPEED | 046d:409f | equad | 25 %, low, discharging |
| 3 | camera | Logi C310 HD WebCam | 046d:081b | uvc | — |

Полный JSON (ключевое): `schema_version: 1`, `count: 3`,
`private_suppressed: true`, у всех строк `serial: null`, `firmware: null`
(контракт §4, §7 соблюдается). У G502 X `features_count: 6`.

## Ошибки и расхождения

- Ошибок выполнения нет: код 0, JSON валиден, `(inventory read from the direct)`
  в stderr — информационное сообщение.
- Приёмка WP2 из плана («печатает G710, G502 X и MX Brio») на этом ПК
  выполняется частично: G502 X — есть; G710+ не распознаётся (нет записи
  в реестре, ожидаемо — волна «G710»); MX Brio на этом ПК отсутствует,
  вместо него веб-камера Logi C310 HD (`081b`, uvc).
- `cargo`-предупреждение (не наше, не блокирует): `unused field description
  in workspace.package` (корневой `Cargo.toml:46`).

## Правки кода

`crates/openlogi-cli/src/cmd/devices.rs` не менялся: поведение команды
корректно и совпадает с `docs/specs/devinfo-contract.md`
(обложка `schema_version`, `serial: null` по умолчанию, `firmware: null`,
пустой инвентарь — не ошибка).

## Чем проверено

- `... cargo-msvc.cmd run -p openlogi -- devices --json` — exit 0,
  3 устройства, JSON как выше.
- `... cargo-msvc.cmd test -p openlogi-cli devices` — 23 passed, 0 failed.