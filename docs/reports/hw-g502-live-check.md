# Отчёт §10 (wave25/w4): живая проверка G502 X LS — фактический вывод

Дата: 28.12.2026. Ветка: `wave25/w4`, worktree
`D:\work\gearport-wt\w4`. Задача: собрать CLI через
`D:\work\gearport\cargo-msvc.cmd` и прогнать на подключённой
G502 X LS read-only `diag mouse-buttons`, `diag features`,
`diag battery` (без `diag dpi`, без записи в устройство).
Код не менялся; файлы вне зоны не тронуты.

Сверка: `docs/specs/g502x-live-checklist.md` §8 (критерии
приёмки). Итог: чекбоксы не закрыты — мышь в спячке, живые
`diag *` не доходят до устройства; см. «Расхождения с §8».

## 1. Окружение (только чтение)

| Факт | Значение |
|---|---|
| Приёмник | `USB\VID_046D&PID_C547`, `LIGHTSPEED Receiver`, `Status OK` (`Get-PnpDevice`) |
| Агент | не запущен: `openlogi list` печатает `(no agent reachable — reading hardware directly)` |
| G HUB | запущен: `lghub_agent.exe`, `lghub_system_tray.exe`, `lghub_updater.exe` (правило 2 чек-листа: мешает хост-режиму/`0x8110`) |
| Сборка | `D:\work\gearport\cargo-msvc.cmd build -p openlogi --bin openlogi` → `Finished dev profile [unoptimized + debuginfo] target(s) in 21.67s`, без ошибок; бинарь `target\debug\openlogi.exe` |

## 2. Фактический вывод команд

Все команды — с бинарём из п.1, каталог `D:\work\gearport-wt\w4`.
Агент не запущен, поэтому весь ввод идёт напрямую в обмен.

### 2.1 `openlogi list` — код 0

```text
(no agent reachable — reading hardware directly)
Lightspeed Receiver (<REDACTED_SERIAL>, vid=046d pid=c547)
  └─ slot 1 ○ G502 X LS (mouse, wpid=409f, battery=—)

Cameras (1 Logitech UVC)
  └─ ● Logi C310 HD WebCam (camera, vid=046d pid=081b, id=\\?\usb#vid_046d&pid_081b&mi_00#7&17733897&0&0000#{65e8773d-8f56-11d0-a3b9-00a0c9223196}\global)
```

Признак чек-листа §1: `slot 1 ○` (не `●`), `battery=—` — мышь
в спячке. Повторные прогоны `openlogi list` (по два раза,
один `enumerate` = 4 попытки опроса в `openlogi-device/src/inventory.rs`)
— сон не снят: пробник приёмника спящую G502 X не будит,
нужен физический клик (правило 1 чек-листа).

### 2.2 `openlogi devices --json` — код 0 (кратко)

`count: 3`. Приёмник `046d:c547`, `transport: lightspeed`,
слот `1: { product: "G502 X LS", online: false }`; мышь
`046d:409f`, `kind: mouse`, `battery: null`, `transport:
unknown`; камера `046d:081b`, `kind: camera`. Она же по
`devices` (таблица) без `--json` — те же три устройства.

### 2.3 `openlogi diag features` — код 0

```text
no online HID++ devices found
```

Команда не считает пустой набор устройств ошибкой (`sections`
пуст → одна строка), поэтому RC=0. Фича-тейбл не прочитан.

### 2.4 `openlogi diag battery` — код 1

```text
Error: no online HID++ device found — is a Logi device paired and awake?
```

Тот же текст, что «Ожидаемый отказ» чек-листа §6 (мышь
спит/выключена). Действие по §6: разбудить мышь, повторить.

### 2.5 `openlogi diag mouse-buttons` — код 1

Базовый (`--duration 5`, без селектора; один ожидаемый
кандидат — фактически ноль онлайн):

```text
Error: no online HID++ device found — is a Logi device paired and awake?
```

Дословно команда из §2 чек-листа (`--device G502 --duration
120`) — тот же вывод, тот же код 1. До слот-спая `0x8110`
дело не дошло; хост-режим не ставился, записи не было.
`spy stopped, onboard mode restored` не печаталось (спай
не стартовал). `--slots` (таблица из каталога биндингов)
не запускался — в задании не требовался.

### 2.6 Сопутствующее наблюдение (вне §8)

`openlogi receiver slots --json` — код 0:

```text
receiver USB Receiver (c547) : slot read failed: receiver slot read failed: no pairing slot could be read
{ "count": 0, "receivers": [], "schema_version": 1 }
```

## 3. Расхождения с чек-листом `g502x-live-checklist.md` §8

§8 — 8 чекбоксов. По факту закрыт 1 из 8, остальные не
проверяемы: мышь в спячке (`○`, `battery=—`), G HUB запущен.

| # | Чекбокс §8 | Факт |
|---|---|---|
| 1 | `list`: `slot 1 ● … battery=<NN>% …` | НЕ ВЫПОЛНЕНО: `slot 1 ○ … battery=—` (сон); `battery` не читается |
| 2 | `mouse-buttons`: `slots: 11` и 11 строк `slot <n> (G<n+1>)` | НЕ ПРОВЕРЕНО: спай не стартовал — `no online HID++ device found` |
| 3 | `spy stopped, onboard mode restored` | НЕ ПРОВЕРЕНО: спай не стартовал; хост-режим не held, откат не требовался |
| 4 | `features` = фича-тейбл кассеты `g502-x-lightspeed-001` | НЕ ПРОВЕРЕНО: `no online HID++ devices found` (RC=0 — не ошибка, а пустой вывод) |
| 5 | `dpi`: `✓ DPI round-trip OK`, `current DPI` восстановлен | НЕ ЗАДАНО: `diag dpi` исключён из этой задачи (запись в устройство) + мышь спит |
| 6 | G-Shift слой `G8=Copy` / `G7=GShift` | НЕ ЗАДАНО: вне рамок этой задачи (GUI/конфиг), и мышь спит |
| 7 | `battery` читается, `list` совпадает | НЕ ПРОВЕРЕНО: `Error: no online HID++ device found — …` (совпадает с ожидаемым отказом §6) |
| 8 | сборка `cargo-msvc.cmd build -p openlogi` — `Finished`, без ошибок | ВЫПОЛНЕНО: `Finished dev profile … in 21.67s`, без ошибок |

Дополнительно к §0 чек-листа: G HUB запущен (правило 2 —
закрыть из трея), иначе `mouse-buttons` получит `HostMode`-
ошибку; пробник приёмника спящую G502 X не будит (правило 1
— физический клик). Отката не требуется: ни одна команда не
дошла до обмена с устройством, хост-режим не ставился,
`config.toml` не менялся.

## 4. Что требуется для продолжения живой проверки

1. Закрыть G HUB (иконка в трее → выход; процессы
   `lghub_agent`, `lghub_system_tray`, `lghub_updater`).
2. Разбудить мышь физическим кликом (правило 1);
   признак — `slot 1 ● … battery=<NN>%` в `openlogi list`.
3. Повторить §1–§3, §6 чек-листа (`list`, `devices`,
   `diag features`, `diag mouse-buttons --device G502
   --duration 120`, `diag battery`); при успехе — §7 откат
   и сверка §8.

## 5. Источники

- `docs/specs/g502x-live-checklist.md` — §0 правило 1/2, §1
  признак `●`/`○`, §6 ожидаемый отказ, §8 критерии;
- `crates/openlogi-cli/src/cmd/diag.rs` — `select_device`,
  текст `no online HID++ device found — …`;
- `crates/openlogi-cli/src/cmd/diag/{mouse_buttons,features,battery}.rs`
  — форматы вывода (`no online HID++ devices found` —
  пустой секции; RC=0);
- `crates/openlogi-device/src/inventory.rs` — `ONESHOT_ATTEMPTS = 4`,
  «A first probe usually wakes an asleep device» — для G502 X
  LS на C547 пробник сон не снимает (факт данного прогона).