# G710+ (046d:c24d): живая обратимая проверка управления — отчёт

Дата: 2026-12-28 (RTZ 2). Worktree: `D:\work\gearport-wt\w3`, ветка
`wave28/w3` (HEAD 0d1811f7). Сборка и тесты только через
`D:\work\gearport\cargo-msvc.cmd` (toolchain `stable-x86_64-pc-windows-msvc`).
Бинарь: `target/debug/gearport.exe`.

Задача (wave28 §10): безопасная обратимая живая проверка управления на
подключённой G710+ — прочитать pre-state, изменить LED/подсветку через
`gearport g710 --yes`, верифицировать, вернуть pre-state, зафиксировать
фактические выводы и коды возврата. Правки кода не потребовались:
все пути прошли с первого прогона, изменения в `cmd/g710*.rs` и
`gearport-legacy/**` не вносились.

## Ход проверки (фактический вывод, неизменённый)

Порядок: чтение → запись → verify (status) → восстановление → повторный
бэкап. Бэкап и `status` — только чтение, никогда не пишут.

1. **`gearport g710 status`** — RC=0, read-only:

       Logitech G710 Keyboard (G710+)
         M1-M3/M-R LEDs: 0x02 (1 of 4 bits lit)
         backlight report: 0x00 (GET answers the firmware default)
         game mode: not read
         notes: feature 5: expected 7 bytes, got 8

2. **`gearport g710 backup`** — RC=0, бэкап pre-state:

       Logitech G710 Keyboard (G710+ pre-state)
         feature 6 (LEDs):    0x20
         feature 8 (backlight): 0x00 (GET answers the firmware default)
         feature 9 (mapping): 0x000000000000ff0000000000
         game mode:             not read
         notes: feature 5: expected 7 bytes, got 8

3. **Запись LED: `gearport g710 leds 0x10 --yes`** — RC=0, вердикт
   `Verified`, read-back совпал с записанным (feature 6, GET доверенный):

       Logitech G710 Keyboard (G710+ live session)
         write feature 6: [10] -> Verified
           readback: [10]
         cache: brightness 0x00 (set seen: false)

4. **`gearport g710 status`** — RC=0, независимое подтверждение буквы:
   ниббл сменился `0x02` (M2) на `0x01` (M1) — запись реально доработала
   до состояния; подсветка и игровой режим не тронуты:

       Logitech G710 Keyboard (G710+)
         M1-M3/M-R LEDs: 0x01 (1 of 4 bits lit)
         ...

5. **Восстановление: `gearport g710 leds 0x20 --yes`** — RC=0,
   `Verified`, read-back `[20]` — вернулось к значению бэкапа:

       Logitech G710 Keyboard (G710+ live session)
         write feature 6: [20] -> Verified
           readback: [20]

6. **`gearport g710 backup` (финальный)** — RC=0, состояние идентично
   шагу 2 (LED `0x20`, подсветка `0x00`, mapping тот же): клавиатура
   полностью возвращена к pre-state.

7. **Негативный путь (гейт): `gearport g710 leds 0x30`** — RC=1, без
   `--yes` запись ОТКАЗЫВАЕТ до всякого транспорта:

       Error: `g710 leds` writes to the device; rerun it with `--yes` to confirm the write

8. **Подсветка: `g710 backlight 3 --yes`** — RC=0, `NotTrusted` (GET
   фичи 8 всегда отвечает дефолт прошивки; авторитет — кэш хоста,
   `set seen: true`), затем **`g710 backlight 0 --yes`** — RC=0,
   `NotTrusted`, кэш возвращён к `0x00`. Финальный бэкап подтвердил
   `feature 8: 0x00`.

## Гейты (команды и фактический вывод)

- `cargo-msvc.cmd build -p openlogi-cli --bin gearport` — OK.
- `cargo-msvc.cmd test -q -p gearport-legacy` — PASS: 86 либ-тестов,
  5 `decode_corrupt`, 3 `replay`, 2 живых теста `#[ignore]`.
- `cargo-msvc.cmd test -q -p openlogi-cli g710` — PASS: 15 тестов
  (`cmd::g710::*`), включая проверку гейта и парсинга подкоманд.
- `cargo-msvc.cmd test -q -p gearport-legacy --test g710_live -- --ignored`
  — 1 passed (живой read-only транспорт, вывод идентичен шагу 1).
- `cargo-msvc.cmd test -q -p gearport-legacy --test g710_control -- --ignored`
  — 1 passed (живая сессия: бэкап → запись M2 → восстановление).
- `cargo-msvc.cmd clippy -p gearport-legacy -p openlogi-cli --all-targets
  -- -D warnings` — OK, предупреждений нет (единоразовое
  `cargo::unused_workspace_package_fields` в корневом `Cargo.toml` —
  предсуществующее, вне зоны правок, не трогал).

## Выводы

- Feature 6 (LED): запись и верификация по доверенному read-back
  работают на живом DUT; смена ниббла `0x02 -> 0x01 -> 0x02` полностью
  обратима, состояние восстановлено и подтверждено бэкапом.
- Feature 8 (подсветка): запись проходит, GET не верифицирует —
  хост-кэш остаётся авторитетом (`NotTrusted`, `set seen`); восстановление
  подтверждено бэкапом.
- Гейт `--yes`: без флага сессия не стартует (RC=1), к устройству не
  обращении.
- Feature 9 (mapping): в этом прогоне не записывался — расхождение
  read-back, зафиксированное в `hw-g710-write.md` (п.7), остаётся
  предметом USBPcap-захвата; трогать без нужды не стали.
- Кадр `0x0305` (игровой режим): устройство по-прежнему отвечает
  8 байт на GET при декодере на 7 байт (note `feature 5: expected 7
  bytes, got 8`), открытый пункт захвата — не блокирует запись LED
  и подсветки.

## Итог

Живая обратимая проверка выполнена: LED записана и верифицирована,
восстановлена в pre-state и подтверждена повторным бэкапом; подсветка
пройдена через кэш хоста; гейт `--yes` и все тесты зон зелёные.
Правки кода не потребовались.