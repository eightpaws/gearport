# Usage (CLI)

The `gearport` command-line tool. For install and configuration, see the
[README](../README.md).

Русскоязычное пошаговое руководство для владельца (первый запуск,
устройства, импорт, откат, диагностика) -
[help/user-guide-0.1.md](help/user-guide-0.1.md).

For the desktop app's Add Device flow, see [wireless pairing](PAIRING.md).

## Gearport 0.1.2 (Windows)

Установка и само приложение (сводка по финальному релизу 0.1.2;
подробности - [help/user-guide-0.1.md](help/user-guide-0.1.md) и
`CHANGELOG.md`):

- Обновления только предлагаются: страница `Settings -> Updates`
  показывает доступную версию и контекстные кнопки - `Check`, а при
  найденном обновлении `Download & Install` и `Later` (откладывает
  предложение до следующей проверки или запуска), после установки -
  `Restart`. То же самое предложение висит баннером под шапкой
  главного окна. Автоматическая загрузка и установка удалены,
  `auto_install_updates` в `config.toml` игнорируется (старый конфиг
  загружается, ключ при сохранении исчезает).
- Две ветки релизов: `stable` (стабильные версии без предрелизов) и `beta`
  (бета-сборки `0.1.2-beta.N`, где `N` - номер билда). Канал выбирается в
  `Settings -> Updates`: `Stable` получает только обычные релизы, `Beta` -
  бета-сборки и следующие стабильные, когда они новее. Выбор канала
  применяется сразу: переключение запускает повторную проверку на новой
  ветке без перезапуска, а сам выбор сохраняется в конфиге. В правом нижнем
  углу окна, на странице About и в Updates показана установленная версия
  вместе с веткой, например
  `v0.1.2-beta.3 (beta)`. Бета-сборка публикуется скриптом
  `scripts\publish-beta.cmd` из ветки `beta` тегом `v0.1.2-beta.N`
  (GitHub prerelease); стабильный релиз - `scripts\publish-release.cmd`
  из ветки `stable`.
- Версия `0.1.2` в `Cargo.toml` (включая локальные зависимости);
  `Cargo.lock` и все бинари - тоже `0.1.2`.
- В MSI устанавливаются `Gearport.exe` (главный каталог),
  `gearport-agent.exe` (фоновый агент), `gearport-overlay.exe` (оверлей)
  и `gearport.exe` в `bin\` (добавляется в `PATH`). Агент запускается
  сам; автозапуск ищет `gearport-agent.exe` рядом с GUI.
- Проверка через `scripts\acceptance-0.1.2.ps1`: версия
  установленного приложения, живые процессы и `GEARPORT_PERF`
  (`scripts\perf-smoke.ps1`).
- G710+ (`046d:c24d`) распознаётся в standalone-инвентаре, показывается
  в списке устройств и в трее; метки `M1`/`M2`/`M3`/`M-R` (фича 6:
  биты `0x01`/`0x02`/`0x04`/`0x08`, бит 4 - не `M4`) и карточка -
  исправлены; кнопка-дубль «Откат» удалена (она отправляла `Backup`),
  осталась одна кнопка «Бэкап» - чтение пре-состояния.
- Камера: при запуске и в фоне десктоп камеру не сканирует и не
  открывает; список камер подгружается только по явному действию -
  кнопка `Refresh` в шапке главного окна (или `Refresh` / `Check` на
  вкладке камеры). На Windows доступ к камере запрашивается только при
  таком действии; антивирус (например Kaspersky) может спросить
  разрешение один раз.
- `v<версия>` всегда показана в правом нижнем углу каждого окна
  приложения; главное окно можно масштабировать и разворачивать -
  модель мыши и панели подстраиваются под размер и на весь экран.
- G710+ (`046d:c24d`) живёт в своей карточке `Device`: панель
  управления идёт через `Agent::run_g710` - чтение состояния и
  снимок прежнего состояния (кнопка «Бэкап»; восстановление из
  снимка отдельной кнопкой пока не реализовано), яркость
  подсветки слайдером 0..15 с записью при отпускании, игровой
  режим, M-светодиоды M1/M2/M3/M-R и кнопки слоёв профиля M1-M3.
  Каждая запись подтверждается, а сессия записи снимает прежнее
  состояние до первой отправки; агент сообщает, откатил ли он шаги
  в своей сессии. Проверка чтением и ограничения по командам - ниже,
  в разделе про `gearport g710`.
- Честные ограничения G710+: встроенной памяти макросов у клавиатуры
  нет - макросы остаются в драйвере (LGS/G HUB), Gearport не хранит
  макросы на клавиатуре; G-клавиши поддерживают зеркалирование на
  цифровой ряд и слои M1-M3, действия G-клавиш по приложениям пока
  недоступны; Win-lock переключается игровым режимом самой клавиатуры
  (аппаратный Game mode), отдельного программного Win-lock у Gearport
  нет.
- Мастер импорта: проверенная песочница коммитится в рабочий конфиг
  (`MigrateRequest::Commit`, `62f3cfa4`); прогресс, откат и
  человекочитаемые ошибки на месте.
- Ресиверы: на странице настроек доступны действия Подключить и
  Отвязать для слотов (`97d4887c`).
- Guard: `gearport guard vendor` и `gearport guard vendor-rollback`
  в CLI (`0a173a17`); IPC-слой `GuardRequest`/`GuardResponse` и
  `Agent::run_guard` добавлены (`f717a3af`, протокол v51); страница
  настройки вендор-гарда в приложении есть (`vendor_guard`).
- LGS 9.04: `lgs_plan::plan_lgs` и API `convert_lgs` в
  `gearport-migrate` (`d88f1735`); CLI-обвязка LGS-конвертации есть:
  `gearport migrate plan|convert --source lgs`.
- Релиз 0.1.0: `scripts/publish-release.cmd` по умолчанию собирает и
  ставит локальный тег, но ничего не пушит; публикация на GitHub -
  только с явным `--push` (`8430e750`). Старый удалённый тег
  `v0.1.0` (апстримный `4df7e37e`) не трогается.

## Gearport 0.1.0 (Windows)

The `gearport` binary (crate `gearport-cli`, `[[bin]] name = "gearport"`)
carries the same command set as `gearport`; `gearport` is a thin wrapper
over the same crate. 0.1.0 additions and changes, verified against
`crates/gearport-cli/src/cmd.rs` (detailed docs: `README-GEARPORT.md`,
`docs/reports/acceptance-0.1.0.md`):

- `gearport guard status|apply|rollback` - anti-autoinstall registry
  policies (WP14/WP20). `status` is read-only, with no `--dry-run`
  flag. `apply` is dry-run by default: it writes to `HKLM\...`
  only with `--confirm`; `rollback` restores from the JSON journal
  (default `%PROGRAMDATA%\Gearport\guard-journal.json`) and also needs
  `--confirm`. The journal is versioned (a `version` field, format
  pinned in 0.1.0): a journal of another version is rejected, never
  applied silently. `--deny HWID` blocks vendor devices; `0x046d`
  (Logitech itself) is rejected.
- `gearport battery health [--json] [--device NAME]` - battery health
  verdict (`Good`/`Fair`/`Degraded`/`Unknown`, `est_capacity_pct`,
  `est_cycles`) from the running agent's inventory, falling back to this
  process's own enumeration.
- `gearport mic list [--json] | volume N --confirm | mute on|off --confirm [--uid SUBSTR]` -
  Core Audio capture endpoints. Writes change the system-wide audio
  state (MMDevice `IAudioEndpointVolume`) and refuse to run without
  `--confirm`. `--uid` selects an endpoint by exact id, a substring of
  the id or USB path, or none (first endpoint). Names and ids are
  masked like everywhere else (`--include-private`, `--redact-serial`).
  `mic list --json` emits the same list as a stable document
  (`schema_version`, `count`, `private_suppressed`, `endpoints[]` with
  `name`, `id`, `default`, `volume_pct`, `muted`, `state`).
- `gearport advice QUERY [--json]` (visible alias `help`) - device
  Q&A from the embedded `gearport-advice` base. QUERY is a device
  name (`g502x`, `g710`, `c547`, `c310`, `mic-c310`, `common`), a
  USB `vid:pid`, or a substring; the substring is matched against
  each item's `topic`, `q`, and `a`, so a topic keyword finds the
  matching advice - there is no separate `--topic` flag. `--json`
  emits a stable document whose `items[]` carry `device`, `matches`,
  `topic`, `q`, `a`, `steps`, `source`, `updated`, `hits`. No
  network; no match is an error.
- `gearport receiver pair/unpair` now offers `--dry-run` (packet
  preview) and `--confirm` (live session through `gearport-device::pairing`)
  as mutually exclusive modes; without either the command fails with a
  nonzero exit code. A receiver held by `lghub_agent` yields a clear
  error.
- `gearport migrate live --plan PLAN.json --dir DIR --confirm` - live
  apply into an operator directory: timestamped backups of existing
  targets (`.gearport/backups/<plan_sha>/...`), atomic `.tmp` + rename
  writes, sha256 verification, idempotent repeat, rollback via the same
  `.gearport/manifest.json`. `migrate apply` stays sandbox-only.
  Overlap with real config directories is refused before any write.

## Standalone lights (Litra) and MX Creative Keypad (0.1.0)

The `gearport` binary works with standalone lights and the keypad
directly, without an agent: it opens the device itself and reads or
writes over the vendor channel.

```bat
:: what the host lists as lights (brightness, temperature, power ranges)
gearport light list

:: what a given USB identity resolves to (table lookup, no device opening)
gearport light detect --vid 046d --pid c900   :: 046d:c900 - Litra Glow (light) [illumination]
gearport light detect --vid 046d --pid c354   :: 046d:c354 - MX Creative Keypad (keypad) [dry-run]
gearport light detect                         :: every standalone light the host lists

:: read the light's current state (power, brightness, temperature)
gearport light status --device Glow
:: or, when the vendor channel answers nothing:
:: Litra Beam: reached only through its raw report, which reads nothing back

:: write: on/off, brightness in percent or lumens, temperature in Kelvin
:: every write requires --confirm; without it the command prints a dry-run
:: plan and touches nothing (the write path is not confirmed on live hardware)
gearport light on --device Glow --confirm
gearport light off --device Glow --confirm
gearport light brightness --percent 40 --device Glow --confirm
gearport light brightness --lumens 150 --device Glow --confirm
gearport light temperature --kelvin 4600 --device Glow --confirm

:: dry-run: the plan a confirmed write would carry, without writing
gearport light plan on --device Glow
gearport light describe temperature --kelvin 4600 --device Glow
```

- `light list` prints the recognized standalone lights with their
  advertised controls. `--device NAME` is a case-insensitive substring of
  the light name or identity; without it a lone light is selected
  automatically, and a second, ambiguous match is an error.
- `light detect` never opens a device: with `--vid`/`--pid` it is a
  table lookup (`--vid` requires `--pid`, and vice versa); without
  arguments it walks the host's standalone inventory. The verdict comes
  from `gearport-device-registry::category` - the single owner of the
  decision: `illumination` (HID++ `0x1990`) for Litra, `dry-run`
  (identity confirmed, no HID++ read/write) for the Keypad. An
  unknown pair gets no verdict.
- `status`, `on`, `off`, `brightness`, `temperature` reach the light
  over HID++ `0x1990` with the raw report as fallback (`0xff`-report
  path). Reading back fails with "reached only through its raw report"
  when the vendor channel answers nothing. `on`/`off`/`brightness`/
  `temperature` require `--confirm`: without it they print the dry-run
  plan and write nothing. `light plan <control>` (alias `describe`)
  prints the same plan explicitly.
- Dimensions are checked by the driver: `--percent` is 0-100 (parser),
  `--lumens` against the range the light reports, or the model's
  static range when only the raw report reaches it. Both scales at
  once are refused.
- Gate provenance: the released `dist\gearport-0.1.0.zip` was
  built from `14b500ac`, before `light plan`/`describe` and the
  `--confirm` gate existed: in that artifact the write commands send
  bytes without asking. The gate, the plan, and the corrected `--help`
  wording (wave 43, `1210c1db`) are in the tree of tag `0.1.0`
  (`2e521ac5`); build from that tree, or later, for writes.

### MX Creative Keypad

The MX Creative Keypad (046d:c354, wired USB-C only, HID++ 4.5) is
recognized by the tables but is not a light: `light list` does not
print it. Its verdict is `dry-run` - the identity is confirmed, there
is no HID++ read or write; the grid and the LCD ride the vendor
channel (`0x13` input, `0x14` output), which is hardware-verified but
not a HID++ feature. Nothing here writes to the keypad: detection only.

### Limitation: Litra writes are not confirmed on real hardware

The CLI write path exists and the driver is implemented
(`gearport-device`'s `0x1990 Illumination` + raw fallback), but the
repository has no USB capture of a Litra and nothing on a real light
was ever read back. The behaviour is verified against scripted lights
only (`docs/DECISIONS.md`, 2026-10). Treat `light on/off/brightness/
temperature` as unproven on real devices until a live run confirms it.

## Legacy keyboards (0.1.0)

Two surfaces, one library (`gearport-legacy`):

- `gearport diag legacy --fixture PATH` - a read-only decode of a
  recorded G710+ raw-HID session through the production
  `gearport-legacy` decoders, printed as a per-step summary. It
  never touches a device.
- `gearport g710 status|backup|leds|backlight|game-mode|profile|
  remap` - live control of the G710+ (`046d:c24d`) over the raw-HID
  vendor channel. Every write requires `--yes`. `leds`, `profile`,
  and `remap` are verified with rollback on mismatch; `backlight`
  writes the feature 8 byte without read-back verification (the host
  cache is the authority); `game-mode` writes the `0x0305` frame.
  Feature 9 (`remap`) is not read-back verifiable; a USBPcap
  reference is required before production.

Honest status of the `gearport-legacy` tables (`docs/specs/legacy-0.1.0.md`):
the G600 identity and profile lengths are confirmed; G110 and G500
are unconfirmed; G602 is receiver-only; G700 is a `[hypothesis]`.
An unconfirmed frame is refused (`LegacyError::UnconfirmedDevice`).

## Receiver slots in Settings

Open **Settings → Receivers** to inspect every pairing slot on each connected
receiver: which device sits in each slot, whether it is connected, which slots
are empty, and which hold an **old pairing** of a device that already appears as
one card in the device list. An old pairing is a leftover slot the app folded into
that card; use **Unpair** on that row to drop only that slot.

Bolt and Unifying receivers show all slots up to their fixed capacity (six on
both families). When the receiver family does not publish a fixed slot count,
the page lists only the occupied slots. A device on a direct USB or Bluetooth
link does not appear here - it has no receiver behind it.

`gearport list` remains the CLI view of receiver slots; the Settings page is the
same inventory in the GUI.

```sh
gearport list                 # paired devices: slot, codename, kind, online, battery
gearport assets sync          # pre-fetch device renders from the fastest available mirror
gearport diag features        # dump every HID++ feature the active device reports
gearport diag controls        # dump reprogrammable controls, their current reporting, and capability flags
gearport diag controls --reset # land every control back on native reporting (quit the agent first)
gearport diag hidpp --feature 0x1b05 --call 0   # call one HID++ 2.0 feature function with raw parameters
gearport diag mouse-buttons   # print the 0x8110 slot each G-series mouse button sends
gearport diag zones --device G515   # light each 0x8081 keyboard zone alone and record its key
gearport diag dpi             # read → write → read-back → restore DPI (smoke test)
gearport diag pointer-speed             # test 0x2205 pointer scaling and attempt to restore it
gearport diag smartshift                # toggle SmartShift and restore (smoke test)
gearport diag smartshift --torque 60    # set scrolling force / feedback intensity (1-100%)
gearport diag lighting ff0000           # solid colour for a wired RGB keyboard (any RRGGBB hex)
gearport diag host-switch --device "MX Master 3S" --host 1   # move a device to Easy-Switch channel 2
```

Running `gearport` with no subcommand defaults to `list`. Set
`GEARPORT_LOG=debug` for verbose tracing in the CLI, GUI, or agent.

`gearport diag pointer-speed` temporarily changes the selected device's pointer scaling. The command attempts to restore and verify the original scaling even when the test write fails. `--device NAME` selects a device; `--target RAW` sets the temporary 8.8 fixed-point value (`256` is 1×). By default, the command halves the current value, or doubles it when the raw value is `1`. Firmware may accept extreme values without clipping. A restoration error means the original speed could not be confirmed.

`gearport diag mouse-buttons` starts the HID++ `0x8110` button spy of a G-series mouse and prints the held slots on every press and release, with the G number G HUB shows for each slot. This is the slot order a new model's button layout needs. In onboard mode the active profile drives the buttons, and a button it leaves unbound may report nothing, so the command puts a mouse with `0x8100` in host mode for the watch, where every slot reports and each slot sends the HID button the printed mapping gives it (`0` sends nothing). It listens for `--duration SECS` (default 60), then stops the spy and restores onboard mode. Ctrl-C skips the restore; switch the mouse off and on to leave host mode. The command refuses to run while the Gearport agent runs, and keeps the agent from starting until it exits, because the agent arms host mode itself. It also refuses a mouse already in host mode, or one whose mode it cannot read, because G HUB or another program owns the spy then. A mouse left in host mode by an interrupted watch, or by a program that quit without restoring it, leaves host mode only when it is switched off and on.

`gearport diag hidpp` calls one HID++ 2.0 feature of a device, by feature id, and prints what each call answers: the 16-byte response, or the error the feature returned. `--call "FN HEX"` gives the function number (0-15) and up to sixteen hex parameter bytes, missing bytes zero; repeat it for several calls, sent in order over one connection. A call that gets no answer stops the rest, after the answers before it are printed. Without `--call`, calls are asked for one per line until `:q`. `--device NAME` selects a device; otherwise the first online device that offers the feature is used. The command does not know what a function does, and a call can change the device as easily as read it, so it is for learning undocumented features. It refuses to run while the Gearport agent runs, and keeps the agent from starting until it exits.

`gearport diag zones` lights each HID++ `0x8081` zone of a keyboard alone, in zone-id order, and asks which key lit. Type the key and press Enter; Enter alone records that nothing visible lit, `:b` goes back one zone, and `:q` or the end of input stops; any other answer, a single `q` or `<` included, is a key label. The answers go to `--output FILE` (default `zones.tsv`) as tab-separated zone ids and keys, saved after every answer; a destination that cannot be written stops the walk at the first answer. `--color RRGGBB` sets the lit colour (default white). With an `0x8071` effect engine the walk takes software control of the lighting and hands it back at the end, so the keyboard returns to its own effect. Ctrl-C skips the hand-back; switch the keyboard off and on, or reconnect it, to return it to its own effect, or stop with `:q` instead. The command refuses to run while the Gearport agent runs, and keeps the agent from starting until it exits.

`gearport diag host-switch` asks the running agent to move one device to another Easy-Switch channel through HID++ `0x1814`. `--host` is zero-based, so `--host 1` is channel 2. `--device NAME` must match exactly one online device; a unique exact name wins over longer matches. The agent refuses a channel the device does not have and a channel the device reports as unpaired, before anything is written. Success means the agent sent the switch. It does not confirm that the device arrived, because the device then leaves this computer's radio link.

A pointer or button that stays dead after Gearport was killed or uninstalled
(the device keeps its HID++ diversion bits in RAM, across hosts) is recovered
by `gearport diag controls --reset`: it prints which controls were still
diverted, releases them, and reads the table back. It refuses to run while the
Gearport agent runs, and keeps the agent from starting until it exits. A
running agent heals the same state itself when it next arms a mouse; on a
keyboard, only the reset does. On Linux the reset leaves the diversion that the
kernel itself puts on the Bluetooth Signature M650's Back and Forward.

## Keyboard backlight

`gearport backlight` reads and changes the white HID++ Backlight2 (`0x1982`)
backlight, for example on MX Keys. It requires a running, protocol-compatible
Gearport agent. Start Gearport normally and use the same `GEARPORT_PROFILE` for
the app and CLI. The command uses the agent's inventory and existing channel;
it never opens HID directly, starts the agent, or falls back to diagnostics.
It does not arm a dormant agent's input stack.

```sh
gearport backlight                         # status, no write
gearport backlight --device "MX Keys" status
gearport backlight --device "MX Keys" off
gearport backlight --device "MX Keys" on
gearport backlight --device "MX Keys" auto on
gearport backlight --device "MX Keys" level 3
gearport backlight --device "MX Keys" battery-saving on
```

`--device NAME` is a case-insensitive name substring, not the automation API's
opaque route ID. It must match exactly one online HID++ device. Without it,
automatic selection requires exactly one online device with measured backlight
support. Unknown capabilities require an explicit name and an agent read;
known unsupported devices are refused. An incomplete inventory, missing route,
or ambiguous selection fails before any backlight operation. Identical direct
devices sharing a route cannot be disambiguated by name.

**Compatibility change:** earlier versions could open hardware without an agent
and choose the first matching device. This command now fails instead. This does
not change `list` fallback, hardware diagnostics, or the JSON API's selection.

Bare invocation and `status` only read. Changes are saved in the keyboard's
non-volatile memory, not `config.toml`, and survive reconnects, host switches,
and power cycles. The agent confirms writes; the CLI prints that returned state
as `read-back` and only then reports success. `status` lists which additional
controls the firmware offers. The agent rejects unsupported modes or levels.
This command does not add timer or effect settings.

With the matching agent and GUI build, an already-open Backlight panel refreshes
after a CLI write; reopening the device or restarting the app is unnecessary.
The agent announces a device-settings revision and the GUI reads the keyboard
again. A failed write can also trigger a refresh because the keyboard may have
changed before confirmation failed; the refresh is not a success report.

Failures exit nonzero. If the agent times out or disconnects during a write,
the outcome is **unconfirmed**: the keyboard may already have applied it.
The command does not automatically retry. Reconnect to the matching agent and
read `status` before deciding whether another write is needed. Firmware's
temporary-manual mode cannot be restored by software; the command warns when
an otherwise mode-preserving change would return it to automatic mode.

## Automation API

`gearport api` is the JSON interface for launchers such as Raycast and local
scripts. It requires a running, protocol-compatible Gearport agent. It never
opens hardware directly, starts the agent, or falls back to diagnostic commands.
Start Gearport normally before using it. Existing human-readable commands are
unchanged.

```sh
gearport api status
gearport api devices
gearport api reload
# Copy an exact, non-null id from api devices; quote it as one argument.
gearport api dpi --device "$DEVICE_ID"
gearport api dpi --device "$DEVICE_ID" --set 1200
gearport api dpi --device "$DEVICE_ID" --set 1200 --save
gearport api smartshift --device "$DEVICE_ID"
gearport api smartshift --device "$DEVICE_ID" --mode free
gearport api smartshift --device "$DEVICE_ID" --mode ratchet --auto-disengage 255
gearport api fn-lock --device "$DEVICE_ID"
gearport api fn-lock --device "$DEVICE_ID" --set on
gearport api os-layout --device "$DEVICE_ID" --set off --save
gearport api report-rate --device "$DEVICE_ID"
gearport api report-rate --device "$DEVICE_ID" --set 1000 --save
gearport api easy-switch --device "$DEVICE_ID"
gearport api easy-switch --device "$DEVICE_ID" --channel 2 --name "Work laptop"
```

Run `gearport api reload` after editing `config.toml` outside Gearport to ask
the running agent to load the file again. The command takes no device ID and
does not write the file. Use it without `--save`.

### Output and compatibility

After arguments parse, stdout contains exactly one JSON object and a newline.
Success exits with status **0**; runtime failure exits with status **1**:

```json
{"schema_version":1,"ok":true,"data":{"inventory":"ready","devices":[]}}
```

```json
{"schema_version":1,"ok":false,"error":{"code":"agent_unavailable","message":"…"}}
```

Consumers must check `schema_version` and `ok`, ignore unknown object fields,
and handle unknown error codes as failures. Breaking changes to this JSON
contract require a schema version change; it is not the internal IPC version.
Error messages are explanatory text, not stable values to parse. CLI syntax
errors retain standard clap behavior (exit **2**, diagnostics on stderr);
`--help` and `--version` are text. Logging also goes to stderr. Failure to write
stdout cannot provide a JSON envelope.

| Command | `data` fields |
| --- | --- |
| `status` | `agent_version`, `inventory`, `accessibility_granted`, `input_monitoring_granted`, `hook_installed`, `hid_open_failures`, `launch_at_login` |
| `devices` | `inventory`, `devices`: array of `id`, `name`, `kind`, `online`, `battery`, `capabilities`, `light_capabilities` |
| `reload` | `reloaded` (true when the agent acknowledges the reload) |
| `dpi` | `device`, `persistence`, `current` (integer), `supported` (array of integers) |
| `smartshift` | `device`, `persistence`, `mode` (`free` or `ratchet`), `auto_disengage` (integer), `tunable_torque` (1-100, percent of the wheel's maximum force, or null) |
| `fn-lock` | `device`, `persistence`, `fn_lock`, `default_fn_lock` (boolean, or null when the keyboard reports no firmware default) |
| `os-layout` | `device`, `persistence`, `keep_os_layout` (boolean) |
| `report-rate` | `device`, `persistence`, `current` (integer, hertz), `supported` (array of integers in hertz, for the current connection) |
| `easy-switch` | `device`, `persistence`, `current_channel` (integer from 1, or null), `can_rename` (boolean), `channels`: array of `channel` (integer from 1), `paired` (boolean), `connection` (`unknown`, `unifying`, `usb`, `bluetooth`, or `bolt`), `name` (string or null), `name_max_len` (integer, UTF-8 bytes), `os` (string such as `macOS 15.2`, or null) |

`inventory` is `scanning`, `ready`, or `unavailable`. Only `ready` with an empty
device array means enumeration completed and found no peripherals. Device
operations are refused until inventory is ready. Status queries do not arm a
dormant agent's input stack; opening the desktop app follows the normal lifecycle.

Device IDs are opaque current-route identifiers, not persistent physical-device
keys. Refresh them after reconnects or updates; do not construct IDs, parse them,
or use array positions or names to address devices. Missing routes have a null
ID. Duplicate IDs are returned without deduplication, and operations against
them fail with `ambiguous_device`. In particular, the current transport cannot
distinguish identical direct-attached devices that share one route. IDs can
contain hardware identity information: keep them local and redact before sharing.

`name`, `battery`, and measured `capabilities` may be null; null does not mean
zero charge or an unsupported feature. Battery objects contain `percentage`,
`level`, and `status` (for example `charging` or `discharging`). `percentage`
is null when the device has no state-of-charge gauge and reports only a level,
or when the reading carries no charge figure; read `level` in that case.
Capabilities are the agent's measured feature flags, not guesses based on
device kind.
Not every readable setting has an inventory flag; a setting read can return
`unsupported_feature`. Standalone lights are listed with their light capability
descriptor and null battery. Cameras are not part of this agent inventory API.
The response excludes pairing passkeys, application history, and model serials.

### Immediate control and saved preferences

The DPI, SmartShift, Fn-lock, and report-rate commands read only unless a setting flag is supplied. Without
`--save`, writes return `persistence: "not_saved"`: they do not modify
`config.toml` or request a config reload. Saved preferences may be reapplied on
reconnect, wake, or later configuration changes; firmware may retain some values.

Add `--save` to an explicit DPI, SmartShift, Fn-lock, or report-rate change to save the verified
setting and request an agent config reload. Success returns `persistence: "saved"`.
The device must have a probed physical identity. Existing legacy configuration
entries are respected; CLI route IDs are never used directly as config keys.
Saving edits only the selected setting, preserving unrelated preferences and
comments. A per-link override of that setting is refused with `link_override`
rather than silently saving a default that the override would supersede.
There is no profile-switch API yet.

`os-layout` changes an agent setting rather than the device, so it requires
both `--set` and `--save`; without `--save` it fails with `invalid_value`. The
agent applies the saved value after the reload. `on`, the default for keyboards
that allow it, sets the keyboard's key layout (HID++ `0x4531`) to the host OS
when the keyboard connects, when the setting turns on, and after the keyboard
reports that a layout shortcut switched it. `off` leaves the keyboard's layout
as it is; it does not restore an earlier layout. A keyboard whose measured
capabilities lack `os_layout` returns `unsupported_feature`.

`report-rate --set` accepts only a rate in `supported`. That list belongs to
the device's current connection - a gaming mouse can offer more rates over its
receiver or a cable than over Bluetooth - so any other value fails with
`invalid_value` before anything is written. A saved rate is re-applied on
reconnect only over a connection that lists it. A device without HID++
`0x8060` or `0x8061` returns `unsupported_feature`.

`easy-switch` lists the device's Easy-Switch channels (HID++ `0x1815`) and the
name and OS each paired computer reported. `--channel` and `--name` together
rename the computer on that channel; the device stores the name itself, so
there is no `--save` (it fails with `invalid_value`) and the result is always
`persistence: "not_saved"`. Surrounding whitespace is trimmed. A name that is
empty, contains NUL, or is longer than the channel's `name_max_len` bytes, or a
channel with no paired computer, fails with `invalid_value` before anything is
written. A device that does not let software rename hosts (`can_rename` is
false) returns `unsupported_feature`, and a name the device does not read back
returns `readback_mismatch`. A device without `0x1815` returns
`unsupported_feature`.

The desktop app shows the same channels in an Easy-Switch card on the Device
tab and renames a paired channel under the same name rules. Neither the CLI
nor the app renames a channel on its own: unlike Logi Options+, Gearport does
not write this computer's name or OS onto the current channel when it starts.

Hardware writes, file persistence, and reload are separate steps, not an atomic
transaction. The config revision is checked under a writer lock; concurrent edits
are not overwritten. A lock conflict is reported immediately, without waiting.
The persistent `config.toml.lock` sidecar must not be deleted while writers run.
External editors that do not honor this lock can still race with a save.

If saving fails after verified hardware readback, the JSON error includes
`persistence: "not_saved"` with `config_conflict`, `config_busy`, or
`config_save_failed`. The live hardware has already changed; no rollback or
automatic retry is attempted. If saving succeeds but reload fails, the error
includes `persistence: "saved"`: `config_reload_failed` means rejection;
`config_reload_unknown` means timeout/disconnection with an unknown reload
outcome. Neither is reported as success. Other errors occur before persistence;
hardware outcomes after a failed write/readback may still be uncertain.

DPI must be in the device-reported supported list; values are never silently
rounded. SmartShift preserves unspecified fields, including wheel torque.
`auto_disengage` is 1-254 in firmware units of 0.1.05 turn/s; 255 means permanent
ratchet, and 0 is rejected. `--mode ratchet` alone does not disable automatic
release: use `--auto-disengage 255` as well. Fn lock `on` means bare function keys
send F1-F12; `off` means the printed media functions.
With `--save`, SmartShift must use the configuration-supported range 8-255;
this also validates a threshold retained from the device when only mode changes.

DPI and SmartShift are read back after writes; Fn lock returns the firmware
echo. Reads and writes are not a transaction against simultaneous GUI changes.
A timeout, disconnect, or readback error after a write means its outcome may
be uncertain: read the setting again rather than blindly retrying the write.

For `reload` itself, `config_reload_failed` means the agent rejected the
reload, and `config_reload_unknown` means the acknowledgement was lost and
the outcome is unknown.

Stable error codes: `agent_unavailable`, `handshake_failed`, `version_mismatch`,
`timeout`, `disconnected`, `inventory_not_ready`, `device_not_found`,
`device_offline`, `ambiguous_device`, `unsupported_feature`, `invalid_value`,
`readback_mismatch`, `device_error`, `identity_unavailable`, `link_override`,
`config_error`, `config_conflict`, `config_busy`, `config_save_failed`,
`config_reload_failed`, and `config_reload_unknown`. A protocol mismatch requires matching
Gearport CLI and agent builds; it never triggers direct-hardware fallback.

## Asset synchronization

Asset synchronization probes `assets.gearport.org`, the Cloudflare Pages alias
of the `0.1` asset release line, and the newest `0.1.x` npm release on jsDelivr
concurrently. The first mirror with a valid catalog supplies every file for that
synchronization run. On jsDelivr, Gearport also asks `data.jsdelivr.com` for the
newest release and waits at most one second for the answer. With the answer,
jsDelivr trails a new asset release by up to about an hour; without it, by up
to 12 hours.
Set `GEARPORT_ASSETS` or pass `gearport assets sync --base <URL>` to use one
uniform asset origin instead of automatic mirror selection.
