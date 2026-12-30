# Отчёт WP5 (72h-C-w6b): реестр ID G710+

Дата: 28.12.2026. Ветка: `wave3/w6`, worktree `D:\work\gearport-wt\w6`.

## Что сделано

Написан `docs/specs/g710-hidpp10-ids.md` - реестр всех ID G710+
(identity + репорты + LGS-фичи) с направлением (get/set/event),
размером и статусом подтверждения (код / документация / нужен
USBPcap) + чек-лист захвата USBPcap:

1. Идентичность USB: VID `0x046d`, PID `0xc24d`, usage page `0xff00`
   (подтверждены LGS-манифестом и `hid_only.rs`); `usage_id`
   неизвестен - пометка «нужен USBPcap».
2. Реестр репортов/фич второго интерфейса (по jk8978/Wattos/K900):
   report 1-3 (события G/M), feature 6 (LED M1-M3/M-R),
   feature 8 (подсветка, баг GET), feature 9 (маппинг, 2 Б/клавишу,
   13 x 0x00 - выкл. зеркалирования), `0x0305` (игровой режим,
   Windows). Всё помечено «[гипотеза]» - живого DUT не было.
3. Таблица «почему HID++ 1.0/2.0 не применима» - по
   `gearport-hidpp/src/feature/registry.rs` G710+ не отвечает ни
   на одну фичу; G-клавиатурный набор (`0x8010`/`0x8020`/`0x8030`)
   - для HUB-устройств.
4. Факты LGS 9.04.49 с диска: `Device_Manifest.xml` (usagepage,
   G1-G6 -> F1..F6, mstate 1-3), `LogitechGkey.dll`, `LGJoyHid`
   драйверы, HKCU `G710Device enabled=false`.
5. Чек-лист захвата: 6 сценариев (дескрипторы, события G/M,
   подсветка/M-слои, маппинг/зеркалирование, игровой режим,
   сверка с LGS) + `tshark`-фильтры; каждый сценарий закрывает
   конкретные строки таблиц.
6. План интеграции (`g710.rs` по образцу `g600.rs`,
   `standalone.rs`, `gearport-legacy`, фикстура `g710-001`), код
   не менялся.

## Чем проверено

- LGS на диске (`C:\Program Files\Logitech Gaming Software`):
  `Resources\G710\Manifest\Device_Manifest.xml` (usagepage/pid/vid,
  G-клавиши, mstate), `SDK\G-key\{x86,x64}\` (LogitechGkey.dll),
  `Drivers\LGJoyHid\` (LGHppFrc*.dll, LGJoy*.sys/dll), `LU_1\`;
  `reg query HKCU\...\Log\G710Device` (только чтение, `enabled=false`).
- Код: `gearport-hidpp/src/feature/registry.rs` (все известные фичи),
  `gaming_g_keys.rs` (0x8010), `gaming_m_keys.rs` (0x8020),
  `macro_record.rs` (0x8030), `protocol.rs` (ветка HID++1.0),
  `g600.rs` (образец standalone-регистра),
  `hid_only.rs` (0xc24d уже в тестах).
- Внешние источники из `g710-protocol.md` (Wattos, jk8978, K900) -
  использованы как пометка «[гипотеза]», не как факт.
- Итоговый файл: проверка Python на не-кириллические символы и
  длинные тире - найдены и исправлены 4 артефакта (китайский
  символ, «макчинг», «дефолы», лишние слова); длинных тире нет;
  внутренние ссылки на `g710-protocol.md`, `GEARPORT-CODE-MAP.md`,
  `fixtures/README.md` валидны (файлы на месте).
- Код не менялся; сборка/тесты не требовались (документ).

## Изменённые файлы

- `docs/specs/g710-hidpp10-ids.md` (новый, ~15 КБ)
- `docs/reports/72h-C-w6b.md` (этот отчёт, новый)

## Открытые точки (не решаем в WP5)

- `usage_id` 2-го интерфейса G710+ (в LGS-манифесте не указан) -
  захватом.
- Валидность `0x0305`-репорта игрового режима, формат `report 3`,
  битовая раскладка `feature 6`, фактическое поведение `feature 8`
  GET - все через USBPcap (§ 5 спека).