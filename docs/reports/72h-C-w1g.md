# 72h-C-w1g: WP6 — `devices --json` на этом ПК, секции cameras/microphones/headsets, C547

Дата: 28.12.2026. Ветка: `wave17/w1`, worktree `D:\work\gearport-wt\w1`, база `179ea8c0`.

Задача: собрать и запустить `gearport devices --json` на этом ПК, проверить секции
`camera_audio` (cameras/microphones/headsets) и ресивер C547, зафиксировать вывод,
исправить ошибки в `crates/gearport-cli/src/cmd/devices.rs` и добавить тесты.

## Сборка

- Бинарь: `target/debug/gearport.exe` (имя бинаря `gearport`, крейт `gearport-cli`; переименований не было).
- Команда: `D:\work\gearport\cargo-msvc.cmd build -p gearport-cli` → `Finished dev profile … in 3.83s`, exit 0
  (повторная сборка после правки; контрольный размер 25 584 640 байт, 09:02).

## Запуск

`gearport devices --json` → **exit 0**, `source: "direct"` (агента на ПК нет,
инвентарь читается напрямую), `count: 3`, `private_suppressed: true`.

Строки `devices` (полный JSON — ниже, в выводе фиксируется как есть):

1. `receiver` — `046d:c547` «Lightspeed Receiver», `transport: "lightspeed"`,
   `slots: { capacity: null, slots: [{ slot: 1, product: "G502 X LS", online: false }] }`.
2. `paired` — `046d:409f` «G502 X LS», `kind: mouse`, `transport: "unknown"`, `battery: null`.
3. `camera` — `046d:081b` «Logi C310 HD WebCam», `kind: camera`, `transport: "uvc"`.

### Ресивер C547

- Строка `slots.capacity: null` — корректно: реестр не фиксирует ёмкость слотов
  для C547/Lightspeed (`docs/specs/receiver-slots.md` §5, `pairing_slots() = None`).
- Слот 1 «G502 X LS», `online: false` — мышь спит; совпадает с наблюдением
  `72h-C-w6e.md` и `receiver-slots.md` §5 (на момент замера мышь спала,
  `battery=--`). Приёмник видим (`USB\VID_046D&PID_C547`), слоты перечисляются.
- `serial` приёмника (уникальный `4F4C5201`) под `Suppress` → `null` (в отчёт
  не выводится; под `--include-private` вышел бы как есть — не запускалось).

### Секция `camera_audio`

- `cameras`: 1 — «Logi C310 HD WebCam» (`vendor_id: 1133` = `0x046d`,
  `product_id: 2075` = `0x081b` — числа в JSON, как сериализует `CameraInfo`),
  `usb_link.speed: "USB 2.0 (480 Mbps)"`, `super_speed_capable: false`,
  `max_resolution`/`max_fps: null`, 10 контролов: `exposure(-13..0, current -6)`,
  `power_line_frequency(0..2)`, `low_light_compensation(0..1)`,
  `brightness(0..255)`, `contrast(0..255)`, `saturation(0..255)`,
  `sharpness(0..255)`, `gain(0..255)`, `backlight_compensation(0..1)`,
  `white_balance(0..10000)`. `serial`/`unique_id` → `null` (`Suppress`).
- `microphones`: `[]` — проверено хостом (`Get-PnpDevice | … 'Audio|Realtek|…'`):
  активен только `Динамики (Realtek(R) Audio)` (render) и неактивные
  `Q2712RUC (NVIDIA High Definition Audio)`; capture-эндпоинтов на ПК нет.
  Пустой массив — честное состояние, не баг вывода.
- `headsets`: `[]` — Logitech-гарнитур из реестра `GAMING_HEADSETS` на USB нет.
- Пустые секции сериализуются как `[]`, не `null` (контракт).

## Найденная ошибка и фикс (`crates/gearport-cli/src/cmd/devices.rs`)

`project_private_fields` в режиме `SerialPolicy::Redact` ставил маркер
`"<redacted>"` в каждое приватное поле JSON, **даже если значение было `null`**.
Это расходится с `devinfo-contract.md` §4: «`--redact-serial` — маскировать
значения строкой `"<redacted>"` (отличимо от `null`: `null` = данных нет)» и
с `mask_serial` в том же файле (там `None` остаётся `None`). На живом выводе
камера без серийника под `--redact-serial` выдавала бы `serial: "<redacted>"` —
«серийник есть, но скрыт» — вместо честного `null`.

Фикс: в `project_private_fields` маркер пишется только если значение не `null`;
`null` остаётся `null` при любой политике. Новый тест:
`redaction_keeps_absent_private_fields_null_not_marked` (плюс существующий
`redaction_marks_private_camera_audio_fields` остался зелёным).

Прогон: `cargo test -p gearport-cli devices` → **40 passed, 0 failed**.

Перезапуск после фикса (оба exit 0):

- `gearport devices --json` — вывод неизменен (фикс задевает только `--redact-serial`).
- `gearport devices --json --redact-serial` — `camera_audio.cameras[0].serial: null`
  (данных нет), `unique_id: "<redacted>"` (значение есть), `usb_link` не тронут;
  `devices[0].serial: "<redacted>"` (у приёмника `unique_id` есть), остальные
  `serial: null`.

## Известная краснота (пред-существующая, вне зоны)

`cargo clippy -p gearport-cli --all-targets -- -D warnings` падает и на чистом
дереве (`git stash` → тот же прогон ≈ 19 `error:`): все ошибки в зависимом
`gearport-migrate` (`too_many_lines` 177/100, `unnecessary use of to_string`,
`collapsible_if`, `let...else` и др.), не в `gearport-cli`. Это красный HEAD
`179ea8c0`, мой диф `crates/gearport-cli/src/cmd/devices.rs` на него не влияет
(проверено на stash). Не чинил — крейт вне зоны этой задачи; кандидат на
отдельную волну.

## Наблюдение (вне зоны, для отдельной волны)

`gearport_camera::list_microphones` вызывает `CoCreateInstance(CLSID_MMDeviceEnumerator)`
без входа в COM-апартамент: `win::enumerator()` в комментариях ссылается на
«текущий апартамент держит вызывающий», но в `devices --json` вызывающий
(CLI-процесс) апартамент не держит — `list_cameras`/`enumerate_cameras` входят
в `ComApartment` (`uvc_windows.rs`), а микрофонный путь — нет. На этом ПК результат
совпадает с реальностью (capture-эндпоинтов нет), поэтому вывод не пострадал,
но на машине с микрофоном секция может молча пуститься. Требует проверки
отдельной волной в `gearport-camera` (зона вне этой задачи).

## Итог

- Коммичено: `wave17: devices-camera-live` (только `crates/gearport-cli/src/cmd/devices.rs`
  + этот отчёт).
- Проверено: сборка, `test -p gearport-cli devices` (40 passed), живой запуск
  `devices --json` и `--json --redact-serial` (оба exit 0), хостовая сверка
  capture-эндпоинтов.
- Не выполнялось: `clippy --workspace` (пред-существующий красный, см. выше).