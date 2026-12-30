# 72h-F-live: живая read-инспекция на этом ПК (WP2/WP4)

Дата: 28.12.2026. Ветка: `wave9/w3`, worktree `D:\work\gearport-wt\w3`.

Задача: собрать и запустить `devices --json` и `diag mouse-buttons` (команда
существует как `gearport diag mouse-buttons`), зафиксировать реальный вывод
по G502 X через C547 и по G710, без записи в устройства. Код не менялся.

## Сборка

- Бинарь: `target/debug/gearport.exe` (crate-имя `gearport`, не переименовывалось;
  в задании оно названо `gearport` — это тот же CLI: `--help` печатает
  "Gearport: a local-first companion for Logitech HID++ peripherals").
- Команда: `cmd /c "call D:\work\gearport\cargo-msvc.cmd build -p gearport"`
  → `Finished dev profile ... in 17.67s`, exit 0.

## Что реально на инвентаре сейчас

`gearport devices --json` (exit 0, `source: "direct"` — агента на ПК нет,
`tasklist` не находит ни `gearport*`, ни `gearport*`; читать инвентарь CLI
пошёл напрямую):

```json
{
  "count": 3,
  "devices": [
    { "category": "receiver", "kind": "unknown",
      "vid": "046d", "pid": "c547", "product": "Lightspeed Receiver",
      "transport": "lightspeed", "battery": null, "firmware": null,
      "features_count": 0, "serial": null },
    { "category": "paired", "kind": "mouse",
      "vid": "046d", "pid": "409f", "product": "G502 X LS",
      "transport": "unknown", "battery": null, "firmware": null,
      "features_count": 0, "serial": null },
    { "category": "camera", "kind": "camera",
      "vid": "046d", "pid": "081b", "product": "Logi C310 HD WebCam",
      "transport": "uvc", "battery": null, "firmware": null,
      "features_count": 0, "serial": null }
  ],
  "private_suppressed": true,
  "schema_version": 1,
  "source": "direct"
}
```

Стандартный вывод `gearport list` подтверждает: приёмник `046d/c547`,
слот 1 `○ G502 X LS (mouse, wpid=409f, battery=—)`, камера C310.
`○` — не онлайн. (UID приёмника в отчёте не привожу — это идентификатор
железа, как и серийник.)

Наблюдения по контракту: `serial: null` у всех строк (`private_suppressed:
true`, дефолт `Suppress`), `firmware: null` везде (§7), `battery: null`
(устройство офлайн, показаний нет).

## G502 X через C547

Приёмник C547 виден, спаренная G502 X LS (046d/409f) присутствует в инвентаре,
но **не онлайн** — сигналы на неё не проходят:

- `diag mouse-buttons --duration 3` (автовыбор) →
  `Error: no online HID++ device found — is a Logi device paired and awake?`
  (exit 1).
- `diag mouse-buttons --device G502 --duration 3` → то же.
- `diag features` → `no online HID++ devices found`.
- `diag onboard` → `Error: no online HID++ device found ...` (exit 1).

Причина — диспетчер `select_device` (`crates/gearport-cli/src/cmd/diag.rs`)
берёт только `online`-парные устройства; нашим прогонам мышь не отвечает.

Вариант без устройства отработал полностью, таблица слотов G502 X
подтверждена:

```text
$ gearport diag mouse-buttons --slots
G502 X LIGHTSPEED — 0x8110 slot table (read-only)
  slot 0 (g1): Left Click       native
  slot 1 (g2): Right Click      native
  slot 2 (g3): Middle Click     native
  slot 3 (g4): Back             native
  slot 4 (g5): G6               host mode
  slot 5 (g6): Forward          native
  slot 6 (g7): Tilt Left        host mode
  slot 7 (g8): Tilt Right       host mode
  slot 8 (g9): G9               host mode
  slot 9 (g10): G8               host mode
  slot 10 (g11): G7              host mode
```

(11 слотов, 6 из них в host mode — совпадает с тестами
`the_slot_table_marks_the_host_silent_slots` / `the_slot_table_numbers_each_slot_plus_one`.)

## G710

**Отсутствует в инвентаре.** `devices --json` дал три строки (приёмник,
G502 X, камера), G710 нигде не значится; `list` тоже. Никакого вывода
по G710 на этом ПК зафиксировать нельзя — устройства в инвентаре нет
(оно либо не подключено, либо не опознано). Справка: G710+ в Форке
покрыт отдельным краейтом `crates/gearport-legacy` — это legacy raw-HID
(LGS) без HID++, `046d:c24d`; в текущем HID++-инвентаре этот путь
не появляется.

## Безопасность (read-only инвариант)

- `devices` документирован как read-only: `crates/gearport-cli/src/cmd/devices.rs`
  ("Read-only: no device is opened for writing"), онлайн-устройств нет,
  прямое чтение не шло.
- `mouse-buttons --slots` не открывает устройство и не трогает хост-режим
  (стр. 1-4, 46-49 `mouse_buttons.rs`); тест
  `mouse_buttons_slots_is_read_only_and_excludes_the_device_filter` это
  фиксирует.
- Живой `mouse-buttons` не запустился (устройства нет), хост-режим не
  включался. Записи в устройства не было ни на одном прогоне.

## Тесты

`cmd /c "call D:\work\gearport\cargo-msvc.cmd test -p gearport-cli mouse_buttons"`
→ 6/6 OK (`mouse_buttons_listens_a_minute_unless_told_otherwise`,
`mouse_buttons_slots_is_read_only_and_excludes_the_device_filter`,
тесты форматирования слотов/маппинга).

## Итог

- `devices --json` —exit 0, JSON приведён выше: C547 + G502 X LS (офлайн) +
  C310, `source: direct`, приватика подавлена.
- `diag mouse-buttons` — существует; `--slots` отдал полную read-only
  таблицу G502 X; live-режимы падают честно ("no online HID++ device"),
  записи не было.
- G502 X через C547 — не онлайн (нужно разбудить мышь/проверить приёмник);
  G710 на этом ПК отсутствует.
- Код не менялся; единственный новый файл — этот отчёт.