# HW: энумерация микрофонов и `device_path` у C310 (28.12.2026)

Задача §10: «на ПК есть аудио-эндпоинт Logi C310 HD WebCam, но
`gearport devices --json` показывает `microphones: []`».
Зона: `crates/gearport-camera/**`. Ветка: `wave24/w7`.

## 1. Вердикт по утверждению: не воспроизводится

На текущем HEAD (69473ea0) и на этом ПК `microphones` не пуст:

- `gearport devices --json` и `gearport devices --json` (оба
  `--include-private` и по умолчанию) перечисляют **13 capture-
  эндпоинтов**, C310 активен (`state: active`, `volume_pct: 76`,
  `is_default: true`), плюс активный BlackShark V3 (BT, 87%).
- Бинарники `target/debug/gearport.exe` и `target/debug/gearport.exe`
  пересобраны `cargo-msvc.cmd build` из текущих исходников;
  `cargo test -p gearport-camera` — 84/84 зелёные.
- Утверждение `microphones: []` не подтверждается ни одним
  прогоном на этом хосте; вероятно, оно относилось к устаревшему
  бинарнику или другой машине.

## 2. Настоящий дефект в той же зоне: `device_path: null` у всех

Живой вывод (до фикса) показывал `device_path: null` у **всех**
эндпоинтов, включая активный C310. Причина (зонд
`inventory::tests::probe_capture_endpoint_property_stores`,
`--ignored --nocapture`):

- `IMMDevice::OpenPropertyStore(STGM_READ).GetValue(PKEY_Device_InstanceId)`
  (`{78C34FC8-…}, 256`) на этом хосте возвращает `VT_EMPTY` для
  каждого эндпоинта (и актив, и disabled, и notpresent) — хранилище
  MMDevice не отдаёт этот ключ вообще.
- То же хранилище отдаёт путь экземпляра эндпоинта под ключом
  `{B3F8FA53-0004-438E-9003-51A46E139BFC}, 2` (айди аудио-движка,
  публичный `PKEY_Device_InstancePath`-неймспейс): для C310 это
  `{1}.USB\VID_046D&PID_081B&MI_02\7&17733897&0&0002`, для
  HDA-эндпоинтов — `HDAUDIO\FUNC_01&VEN_10EC&DEV_0892&…`.

Спека `docs/specs/camera-audio-info.md` §2 ожидае путь вида
`HDAUDIO\FUNC_01&VEN_10EC…`, то есть поле было структурно пустым —
это и есть корень, а не `[]`.

## 3. Фикс (`crates/gearport-camera/src/inventory.rs`)

- `win::endpoint_info`: `PKEY_Device_InstanceId` → при пустом ответе
  fallback `{B3F8FA53-0004-438E-9003-51A46E139BFC}, 2`
  (`AUDIO_ENGINE_INSTANCE_PATH`) с нормализацией `strip_audio_index_prefix`
  (срезает ведущий `{<node>}.`, остальные формы пропускает как есть).
- Документация `AudioEndpointInfo::device_path` уточнена.
- Зонд `win::probe_capture_endpoints` (`#[cfg(test)]`, `#[ignore]`)
  оставлен как инструмент живого fields-диагноза.

## 4. Тесты

- `strips_only_the_audio_engine_index_prefix` — чистая логика
  срезания префикса (включая `{12}.`, отсутствие префикса,
  `{1x}.`, `{1}` без точки, `USB\VID_{2}`) и связка
  `parse_usb_ids(…) == (0x046d, 0x081b)` на значениях C310.
- `reported_device_paths_are_bare_instance_ids` — живой
  инвариант: любой возвращённый путь — «голый» id экземпляра,
  без `{`; хост без аудио-эндпоинтов проходит тривиально.
- Существовавшие тесты энумерации/комнаты не тронуты.

## 5. Проверка (живой вывод, read-only)

После фикса `gearport devices --json --include-private`:

- `active | Микрофон (Logi C310 HD WebCam) | USB\VID_046D&PID_081B&MI_02\7&17733897&0&0002`,
  `is_default: true`, `volume_pct: 76`;
- все 13 эндпоинтов получили непустой `device_path`
  (USB для C310/BlackShark, `HDAUDIO\…` для встроенного) — форма
  ровно как в спеке;
- `cargo test -p gearport-camera` — 84 passed / 1 ignored / 0 failed;
  `cargo clippy -p gearport-camera --all-targets -- -D warnings` — чисто;
  `cargo fmt -p gearport-camera -- --check` — чисто.

## 6. Откат

`git revert` коммита `wave24: c310-microphone-fix` (единственный
изменённый файл кода — `crates/gearport-camera/src/inventory.rs`);
после отката `device_path` вернётся к `null`-форме, энумерация
эндпоинтов не пострадает — она и так работала.
