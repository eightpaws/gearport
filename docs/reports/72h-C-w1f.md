# WP6: секции cameras/microphones/headsets в `devices --json`

Дата: 28.12.2026. Ветка: wave16/w1. Модель: qwen4.

## Что сделано

- `crates/openlogi-cli/src/cmd/devices.rs`:
  - в JSON-документ `devices --json` добавлена секция `camera_audio`
    (`cameras`, `microphones`, `headsets`), наполняемая из
    `openlogi_camera::{list_cameras, list_microphones, list_headsets}`;
  - `camera_audio_sections(...)` и `project_private_fields(...)`
    проецируют `CameraInfo`/`AudioEndpointInfo`/`HeadsetInfo` в JSON с
    маской приватных полей по `SerialPolicy` (devinfo-contract §4):
    `unique_id`, `serial`, `id`, `device_path` — по умолчанию `null`,
    под `--redact-serial` — `"<redacted>"`, под `--include-private` —
    как есть; перечни пустые, не `null`;
  - `openlogi-camera` уже был в `crates/openlogi-cli/Cargo.toml`,
    зависимости не добавлялись;
  - табличный вывод (`print_rows`) не изменился.
- Тесты (4): все три списка несут данные; приватные поля `null`
  по умолчанию; `Redact`-маркер; пустые секции — пустые массивы.

## Чем проверено

- `D:\work\gearport\cargo-msvc.cmd test -p openlogi-cli` — 282 passed,
  0 failed.
- `cargo fmt -p openlogi-cli -- --check` — чисто (после форматирования
  новых тестов).

## Коммит

`wave16: devices-camera-audio`

Примечание: `list_microphones`/`list_headsets` сейчас возвращают
данные только на Windows (на прочих хостах — пустые списки), что
соответствует спеке camera-audio-info.md.