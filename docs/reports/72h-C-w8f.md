# Отчёт WP6 (72h-C-w8f): спека `camera-audio-cli.md` — JSON-форма камер/микрофонов/гарнитур

Дата: 28.12.2026. Ветка: `wave16/w8`, worktree `D:\work\gearport-wt\w8`.
Код не менялся, сборка/тесты не выполнялись (задача - документация):
`cargo-msvc.cmd` не вызывался; коммит - `wave16: camera-cli-spec`.

## Что сделано

`docs/specs/camera-audio-cli.md` (новый) - спека о том, как классы
«вебкамеры / микрофоны / гарнитуры» выглядят в JSON `gearport
devices --json` и как это совместимо с `devinfo-contract.md`.
Структура:

1. **§1 «Владелец формы»** - границы single source of truth:
   обложка/`SerialPolicy`/коды ошибок - `devinfo-contract.md` (контракт);
   `details`/`details.camera|headset|audio` - `devinfo-extension.md`
   (расширение); поля `camera_audio` - `camera-audio-info.md`
   (WP11-спека); строка `devices[]` (`DeviceRow`-проекции) - эта
   спека. Дублирование полей из владельца не допускается.
2. **§2 «Что печатает `gearport devices --json`» (факт)** - обложка
   `schema_version|source|count|private_suppressed|devices`
   (`crates/openlogi-cli/src/cmd/devices.rs`, `run`); строка
   `category|kind|vid|pid|product|serial|transport|driver|battery|
   firmware|features_count|slots`; классы в JSON: `camera`
   (`kind: camera`, `transport: uvc`, есть), `standalone`-гарнитура
   (`kind: headset`, `transport: raw`, `driver:
   logitech-gaming-headset`, реестр `headset.rs`, G735
   `046d:0ad8/0xff00:0x0001`), `paired`-гарнитура (`kind: headset`,
   аудио-фичи `0x8300/0x8310` - в срез не входят); **микрофон в
   `devices[]` не попадает** (`DeviceKind` не имеет `Microphone`;
   `list_microphones` в `devices.rs` не вызывается). Порядок строк:
   `receiver, paired, standalone, camera, hid-only`.
3. **§3 `data.camera_audio` (предложение)** - аддитивный объект
   рядом с `devices` (волна «Инспектор»): поля - по WP11-спеке §2
   (`CameraInfo`/`AudioEndpointInfo`/`HeadsetInfo` + `usb_link`,
   `controls`); микрофон = `audio_endpoints[]` с `kind: "microphone"`
   (отдельного массива `microphones[]` у владельца формы нет).
4. **§4 `details`** - подтверждение, что `details.camera`/`.headset`/
   `.audio` (расширение §7-§9) в `AgentSnapshot`/`devices --json`
   не входят - граница v1/«Инспектор».
5. **§5 примеры** - C310 (`046d:081b`, `devinfo-live.md`), G735
   (`raw 046d:0ad8 usage ff00:0001`), пустой инвентарь (успешный
   выход); значения, не взятые из живого источника, помечены
   `[synthetic]`.
6. **§6 ограничения** - G533/G735/G930 только идентичность
   (`managed: false`); MMDevice/CM/DirectShow - только Windows
   (`#[cfg]`-ветки `list_microphones`/`list_headsets`: на других
   ОС - пустой `Vec`); `camera_audio`/`details` - не в
   `AgentSnapshot`; `Set*`/`Initialize` не вызываются (только
   `GET`); `unique_id`/`id`/`device_path` - под `SerialPolicy`.
7. **§7 материальная основа** - пути + разделы специй, на которые
   спека ссылается.

## Чем проверено

- Чтение кода (источники правды): `crates/openlogi-cli/src/cmd/
  devices.rs` (обложка, `DeviceRow`, `camera_row`, `standalone_row`,
  `receiver_row`, `device_rows`, `SerialPolicy`), `crates/
  openlogi-cli/src/cmd.rs` (`Command`), `crates/openlogi-cli/
  Cargo.toml` (`[[bin]] gearport`), `crates/openlogi/src/main.rs`
  (`openlogi_cli::run`), `crates/openlogi-core/src/device.rs`
  (`DeviceKind`: `Headset`/`Camera` есть, `Microphone` нет),
  `crates/openlogi-camera/src/inventory.rs` (формы
  `CameraInfo`/`AudioEndpointInfo`/`HeadsetInfo`,
  `list_microphones`/`list_headsets`, `#[cfg]`-ветки),
  `crates/openlogi-device-registry/src/headset.rs` (`GAMING_HEADSETS`),
  `crates/openlogi-ipc/src/ipc.rs` (`AgentSnapshot`: `camera_active`
  есть, `camera_audio` нет), `docs/specs/devinfo-contract.md` §1-§9,
  `docs/specs/devinfo-extension.md` §1-§12,
  `docs/specs/camera-audio-info.md` §1-§8,
  `docs/reports/devinfo-live.md` (живые C310), `GEARPORT-
  CODE-MAP.md` §5, §5.1 (WP6 - «нет данных в дереве» до этой
  спеки).
- Формулировки о поведении (`git-orport`/`openlogi` = один и тот же
  `openlogi_cli::run`; `list_microphones` в `devices.rs` не
  вызывается; порядок строк; `serial: null` по умолчанию) -
  сверены по коду этого дерева, не по памяти.
- `D:\work\gearport\cargo-msvc.cmd` не запускался: код не
  менялся, прогон тестов не требуется (задача - документация);
  для волн 5-15 в этом формате принят тот же порядок
  (`72h-C-w1e.md`, `72h-C-w8e.md`).

## Коммит

`wave16: camera-cli-spec` - `docs/specs/camera-audio-cli.md`
(новый) + этот отчёт. Никаких сторонних файлов в ворктри нет
(проверено `git status`).