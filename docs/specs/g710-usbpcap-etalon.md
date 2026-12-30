# G710+ (046d:c24d): эталонный USBPcap-захват для контрольного слоя записи

Статус: wave32/w4, 29.12.2026. Worktree `D:\work\gearport-wt\w4`.

Эталонная инструкция захвата для верификации контрольного слоя записи
(`crates/gearport-legacy/src/control.rs`: `run_session`, `read_pre_state`,
`verify_readback`, `rollback_plan`). Общая методика - в
`docs/specs/g710-usbpcap-plan.md` (адаптер, сценарии A-G); этот документ
даёт конкретные команды и критерии приёмки для захватов, на которых
закрываются вердикты 0.1.0.

Связанные документы:

- `docs/specs/g710-usbpcap-plan.md` - протокол захвата, выбор адаптера;
- `docs/specs/g710-hidpp10-ids.md` - реестр ID/репортов (строки 4-7);
- `docs/reports/hw-g710-write.md`, `hw-g710-live.md` - живые факты
  (8-байтовый GET кадра `0x0305`);
- `tools/usbpcap_g710_parse.py` - разбор .pcap в markdown/JSON/фикстуру.

## 0. Окружение (обязательные условия)

- Elevated-терминал (администратор): USBPcap открывает `\\.\USBPcapN`.
- `USBPcapCMD.exe` 1.5.4.0: `C:\Program Files\USBPcap\USBPcapCMD.exe`.
- DUT: G710+ `VID_046D&PID_C24D`, usage page `0xff00`.

## 1. Команды захвата (по сцена)

Все команды - из elevated-терминала. Номера адаптеров (`\\.\USBPcapN`)
- из `docs/specs/g710-usbpcap-plan.md` § 1 (после первого `-d`-запуска).

| Сцена | Что делаем | Команда |
|---|---|---|
| S0: pre-state (GET 6/8/9/5) | читаем без записи | `USBPcapCMD -d \\.\USBPcap2 -o pre-state.pcapng`, затем `gearport g710 backup` |
| S1: запись mapping (feature 9) | `gearport g710 remap 0x3a 0x3b 0x3c` | `USBPcapCMD -d \\.\USBPcap2 -o remap.pcapng` |
| S2: запись LED (feature 6) | `gearport g710 leds 0x20` | `USBPcapCMD -d \\.\USBPcap2 -o leds.pcapng` |
| S3: запись подсветки (feature 8) | `gearport g710 backlight 0x06` | `USBPcapCMD -d \\.\USBPcap2 -o backlight.pcapng` |
| S4: игровой режим (0x0305) | `gearport g710 game-mode on` | `USBPcapCMD -d \\.\USBPcap2 -o game-mode.pcapng` |
| S5: откат (расхождение) | прерываем сессию намеренно | см. § 3 |

## 2. Разбор

```
python tools/usbpcap_g710_parse.py remap.pcapng --json
python tools/usbpcap_g710_parse.py game-mode.pcapng --fixture fixtures/raw-hid/g710-wave32/records.json
```

Парсер сам находит адрес DUT по дескриптору (bLength=0x12, VID 046D,
PID C24D) или принимает `--device <addr>`.

## 3. Критерии приёмки захвата (вердикты 0.1.0)

| Фича | Ожидаем в захвате | Вердикт сессии |
|---|---|---|
| 6 (LED) | INT/CTRL-запись 1 байт, GET отвечает латч | `Verified` |
| 8 (подсветка) | запись 1 байт; GET всегда отвечает дефолт прошивки | `NotTrusted` + `BacklightCache` |
| 9 (маппинг) | 2 байта/клавишу LE, GET отвечает латч | `Verified` |
| `0x0305` | запись 7 байт `05 [state] 19 49 51 ff ff`; GET живой клавиатуры отвечает 8 байт `05 [state] 19 49 51 ff ff ff` | `Verified` (8 байт декодируются) |

Сцена S5 (откат): захватываем сессию, в которой read-back фичи 9
намеренно не совпадает с записанным (например, физически извлекаем DUT
между записью и read-back, либо воспроизводим NVRAM-лосс из
`hw-g710-write.md` item 7). Expected: сессия останавливается (никогда
не ретраит), перезаписывает pre-state в обратном порядке написанного
(фича 9 - сохранённый латч или дефолт G1..G6 -> F1..F6 с пометкой,
фича 8 - байт бэкапа или `DEFAULT_BRIGHTNESS`, фича 6 без бэкапа -
пропуск с пометкой), и в .pcap видны именно эти кадры, а не повторы.

## 4. Что захват закрывает

1. Формат GET-ответа `0x0305`: 7 или 8 байт (строка 7 § 2
   `g710-hidpp10-ids.md`); `decode_game_mode` уже принимает обе формы
   (`crates/gearport-legacy/src/game_mode.rs`), захват решает, какая
   форма единственная для записи.
2. Поведение фич 6/8/9 при записи (строки 4-6 § 2).
3. Доверенность GET фич 8 (всегда дефолт) - обоснование `NotTrusted`.
4. Формат кадра отката (перезапись pre-state) - сценарий S5.