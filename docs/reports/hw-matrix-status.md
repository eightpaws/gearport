# HW-матрица 0.1 §10 — живой прогон (wave26/w4)

Дата: 28.12.2026 (RTZ 2). Ветка: `wave26/w4`, worktree
`D:\work\gearport-wt\w4`, база `66b595b9` (merge wave25: wave25/w9).
Сборка и тесты — только `D:\work\gearport\cargo-msvc.cmd`
(`stable-x86_64-pc-windows-msvc`). Зона правок:
`crates/gearport-cli/src/cmd/devices.rs` + этот отчёт.

Основание: `plan-0.1.md` §10 (`C:\Users\Greensneak\Documents\Gearport\`).
Матрица 0.1 (все строки обязательны; макросы с редактором — 0.1.0).

## 1. Окружение (только чтение)

| Факт | Значение |
|---|---|
| Приёмник | `USB\VID_046D&PID_C547` (PnP, `Get-PnpDevice -PresentOnly`) |
| G710+ | `USB\VID_046D&PID_C24D&MI_00` (PnP) |
| C310 | `USB\VID_046D&PID_081B` + `MI_00`/`MI_02` (PnP) |
| G HUB | запущен: `lghub_agent.exe`, `lghub_system_tray.exe`, `lghub_updater.exe` |
| Агент Gearport | не запущен: `devices` печатает `source: direct` |

## 2. Команды и фактический вывод

### 2.1 `gearport devices --json` — RC=0, `count: 4`, `source: direct`

| # | category | vid:pid | product | kind | ключевые поля |
|---|---|---|---|---|---|
| 1 | receiver | 046d:c547 | Lightspeed Receiver | unknown | `slots: {capacity: null, slots: [{slot: 1, product: "G502 X LS", online: false}]}`, `transport: lightspeed` |
| 2 | paired | 046d:409f | G502 X LS | mouse | `battery: null`, `firmware: null`, `features_count: 0` — мышь в спячке, поля честны |
| 3 | camera | 046d:081b | Logi C310 HD WebCam | camera | `transport: uvc`; `camera_audio.cameras[0]`: 10 UVC-контролов (exposure, brightness, contrast, saturation, sharpness, gain, white balance, …), активна |
| 4 | standalone | 046d:c24d | Logitech G710 Keyboard | **keyboard** | `transport: raw`; `g710: {leds: "0x02", m_keys_lit: 1, game_mode: null, backlight_report: 0}` — живой legacy-зонд |

`camera_audio.microphones`: 13 capture-эндпоинтов; C310-эндпоинт
`USB\VID_046D&PID_081B&MI_02` — `active`, `volume_pct: 76`,
`is_default: true` (проверено `--include-private`; под `Suppress`
`name`/`id`/`device_path` — `null` по контракту §4).
`private_suppressed: true` по умолчанию.

### 2.2 `gearport receiver slots --json` — RC=0, `count: 0`

`stderr: receiver USB Receiver (c547) : slot read failed: receiver slot
read failed: no pairing slot could be read`. Это известное поведение
этого ПК при запущенном G HUB (волна 18, `docs/reports/72h-C-w3g.md`;
волна 25, `docs/reports/72h-final-demo.md` — тот же вывод): `lghub_agent`
конфликтует за 0xB5-чтения. `046d:c547` в реестре есть (`lightspeed`),
приёмник найден, но его слоты не прочитаны — `devices --json` при этом
показывает слот 1 из инвентаря (матричная строка «слоты и
paired-устройства» закрыта на уровне инвентаря). Поведение команды
честное: код 0, пометка в stderr, пустой список.

## 3. Матрица §10 — строка за строкой

| Строка матрицы §10 | Факт (живой прогон 28.12.2026) | Чем проверено | Статус |
|---|---|---|---|
| G502 X LS + C547: детект, слоты, категория mouse, `diag features/mouse-buttons/battery/dpi`, чтение DPI/кнопок, маскировка приватных полей | Детект есть (`paired`, `046d:409f`, `mouse`); слот 1 в `slots`; `battery/firmware/features_count` — `null`/`0` (мышь в спячке, честное состояние, подтверждено `hw-g502-fields.md`); приватные поля маскированы (`serial: null`, `private_suppressed: true`) | `gearport devices --json` (этот прогон); `docs/reports/hw-g502-fields.md` | ЧАСТИЧНО: детект и слоты — да; `diag *` и живой round-trip — ручной чек-лист `g502x-live-checklist.md` §8 (0/8, мышь спит) |
| G710+ (046d:c24d): детект в `devices --json` и UI как keyboard/legacy; живое чтение (LED, game mode); запись — 0.1.0 | Строка есть: `standalone`, `kind: keyboard`, `pid: c24d`; живой зонд `gearport-legacy` прочитал `leds: 0x02`, `m_keys_lit: 1`, `backlight_report: 0`; `game_mode: null` (8-байтовый кадр не декодируется — `hw-g710-live.md`); запись в устройство — 0.1.0 по плану | `gearport devices --json` (этот прогон); `docs/reports/hw-g710-devices.md`; `docs/reports/hw-g710-live.md` | ЧАСТИЧНО: детект и живое чтение — да; запись с verify/rollback — 0.1.0 |
| Logi C310 + микрофон: камера в `devices --json` с контролами; микрофонный эндпоинт в `microphones`; `list_microphones` не пуст | Камера `camera`, `046d:081b`, 10 UVC-контролов (exposure, brightness, contrast, saturation, sharpness, gain, white balance, …); `microphones` — 13 эндпоинтов, C310 (`USB\VID_046D&PID_081B&MI_02`) `active`, `is_default: true`, `volume_pct: 76`; живой тест контроли/громкости — ручной шаг | `gearport devices --json` [+`--include-private` для фильтра по `device_path`]; `docs/reports/hw-c310-mic.md` | ЗАКРЫТО (в объёме 0.1): энумерация и чтение есть; живой set контроля — ручной шаг |
| C547 receiver: слоты и paired-устройства в CLI/UI; pair/unpair — dry-run; c231/c232 не путать с физическими | `devices --json`: `lightspeed`, слот 1 (G502 X LS) из инвентаря; `receiver slots --json` — живой 0xB5-чтение падает при запущенном G HUB (известное поведение этой машины, RC=0); `pair/unpair` — `--dry-run` по плану | `gearport devices --json`, `gearport receiver slots --json` (этот прогон); `72h-C-w3g.md`, `72h-final-demo.md` | ЧАСТИЧНО: слоты из инвентаря — да; живой 0xB5 — блокируется G HUB (ср. §4) |
| Виртуальные G HUB/LGS (c231/c232): не показываются как физические | В `devices --json` нет `c231`/`c232` (только c547, 409f, 081b, c24d); PnP показывает `LGHUBDEVICE\VID_046D&PID_C231/C232` и `HID\...C231/C232` — виртуальные ноды G HUB, в инвентарь CLI не попадают | `gearport devices --json` (этот прогон); `Get-PnpDevice -PresentOnly` (фильтр `VID_046D`); `docs/reports/hw-live-audio-verify.md` §3.5 | ЗАКРЫТО: виртуальные не выказываются физическими |

## 4. Поперечная проверка: G HUB против `receiver slots`

`0xB5`-чтение C547 не проходит, пока `lghub_agent.exe` держит
ресивер (две независимые группы волн зафиксировали тот же вывод;
`docs/specs/receiver-slots.md` §7 — риск конфликта). Это не код-дефект
и не регрессия: инвентарь (`devices --json`) слоты видит, слот-команда
честно сообщает об ошибке и не падает. Для живого 0xB5-прогона G HUB
нужно остановить — ручной шаг владельца.

## 5. Правка в `devices.rs` (волна 26, строка §10)

Найдено и исправлено (wave24-review H1, `docs/reports/wave24-review.md`):
`run()` безусловно вызывала `enrich_firmware()` — прямой `0x0003`-зонд в
устройство, — даже когда инвентарь получен от агента, который держит
HID++-сеанс. Теперь:

- `host_owns_firmware_reads(source)` — гейт: прямое чтение прошивки
  только когда инвентарь прочитан хостом напрямую (`direct`); при
  `source == "agent"` строки остаются с `firmware: null` (агентное
  читание — не зона CLI).
- Тест `only_the_hosts_own_inventory_justifies_a_direct_firmware_read`.
- Форматирование `devices.rs` (8 блоков, введено волнами 24-25;
  `0.1-release.md` §5) — `cargo fmt -p gearport-cli` применён,
  `fmt --check` зелёный; попутно 1 форматная правка в `receiver.rs`
  (тот же крейт, `cargo fmt -p` трогает оба файла).

Поведение на этом ПК не изменилось (агент не запущен, `source: direct`):
живой прогон после правки даёт тот же `count: 4`.

## 6. Итог по матрице

Полностью по матрице на живом железе приняты две строки:
**C310+микрофон** и **виртуальные c231/c232**. Прочие строки —
частично: G502 X LS (детект/слоты — да, `diag`-чек-лист — ручной шаг,
мышь спит), G710+ (детект/чтение — да, запись — 0.1.0), C547 (слоты из
инвентаря — да, живой 0xB5-чтение блокируется G HUB). Согласно
`0.1-release.md`, 0.1 не считается готовым, пока все строки не приняты.

## 7. Команды проверки

- `cargo-msvc.cmd build -p gearport-cli --bin gearport` — OK.
- `cargo-msvc.cmd test -p gearport-cli` — 356+1 passed, 0 failed.
- `cargo-msvc.cmd clippy -p gearport-cli --all-targets -- -D warnings` — чисто.
- `cargo-msvc.cmd fmt -p gearport-cli -- --check` — чисто.
- `gearport devices --json` / `receiver slots --json` — см. §2.

## 8. Откат

`git revert <коммит волны>` (единственные изменённые файлы:
`crates/gearport-cli/src/cmd/devices.rs`, `crates/gearport-cli/src/cmd/receiver.rs`
(формат), этот отчёт).