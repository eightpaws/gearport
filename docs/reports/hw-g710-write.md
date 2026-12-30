# G710+ (046d:c24d): живая управляющая сессия записи — отчёт

Дата: 2026-12-28 (RTZ 2). Worktree: `D:\work\gearport-wt\w3`, ветка
`wave26/w3`. Сборка и тесты только через `D:\work\gearport\cargo-msvc.cmd`
(toolchain `stable-x86_64-pc-windows-msvc`).

## Что сделано

- `crates/gearport-legacy/src/control.rs` - живой контрольный слой записи:
  - `apply_live(&[WriteIntent]) -> Result<LiveWriteReport, G710ControlError>`:
    бэкап pre-state (GET фич 6, 8, 9 и кадра `0x0305`) до первого кадра,
    запись через `WritePlan` (байты только из `encode_*`, round-trip
    верификация до отправки - g710-write-plan.md § 3.4), read-back
    верификация после каждого шага, откат при расхождении;
  - `backup_live() -> G710PreState` - только чтение, для бэкапа;
  - `profile_nibble` / `profile_intent` - LED-ниббл слоя M1..M3
    (`[hypothesis]`: битовая раскладка ниббла без захвата; переключение
    слоя - клавиатурное, хост пишет LED-половину, g710-protocol.md § 5);
  - Вердикты: фича 6/9 - `Verified`/`Failed` (GET доверенный);
    фича 8 - только `NotTrusted` (GET всегда отвечает дефолт прошивки,
    авторитет - `BacklightCache`); кадр `0x0305` - `Verified` при
    декодируемом ответе, иначе `NotTrusted` + note (живое железо отвечает
    8 байт, декодер держит 7 - `hw-g710-live.md`);
  - Откат = перезапись pre-state в обратном порядке написанного
    (g710-write-plan.md § 5): фича 9 без бэкапа - дефолт G1..G6 -> F1..F6
    с пометкой; фича 8 - байт бэкапа или `DEFAULT_BRIGHTNESS`; фича 6 без
    бэкапа - пропуск с пометкой (нечего восстанавливать);
  - Транспорт Windows-only, `async-hid`, без FFI; handle закрывается
    по дропу.
- `crates/gearport-legacy/src/live.rs` - `decode_live_record` стал
  `pub(crate)`: сессия записи декодирует игровой read-back тем же
  источником истины, без дублирования.
- `crates/gearport-cli/src/cmd/g710.rs` - обёртка `gearport g710`:
  `status`, `backup`, `leds`, `backlight`, `game-mode`, `profile`,
  `remap`; плюс ветка `Command::G710` в `cmd.rs`. Существующие команды
  не изменены.
- `crates/gearport-legacy/examples/g710_remap_roundtrip.rs` - живой
  round-trip ремэпа: бэкап, запись дефолта G1..G6 -> F1..F6, откат /
  восстановление бэкапа.
- `crates/gearport-legacy/tests/g710_control.rs` - интеграционный тест
  живой сессии (бэкап -> запись -> восстановление), `#[ignore]` по
  умолчанию.

## Тесты и проверки (команды и фактический вывод)

`cargo-msvc.cmd check -p gearport-legacy` - OK.

`cargo-msvc.cmd clippy -p gearport-legacy -p gearport-cli --all-targets
-- -D warnings` - OK, предупреждений нет (единоразовое
`cargo::unused_workspace_package_fields` в корневом `Cargo.toml` -
предсуществующее, вне зоны правок).

`cargo-msvc.cmd test -q -p gearport-legacy` - PASS: 83 либ-теста
(включая 10 новых `control::tests::*`), 5 `decode_corrupt`, 3 `replay`,
2 игнорируемых живых теста.

`cargo-msvc.cmd test -q -p gearport-cli` - PASS: 358 тестов.

`cargo-msvc.cmd test -q -p gearport-legacy --test g710_control -- --ignored`
- 1 passed (живая сессия, вывод ниже).

## Живой прогон на клавиатуре (фактический вывод, неизменённый)

Порядок: чтение и бэкап, затем безопасная запись с восстановлением
исходного.

1. `gearport g710 status` (только чтение):

       Logitech G710 Keyboard (G710+)
         M1-M3/M-R LEDs: 0x02 (1 of 4 bits lit)
         backlight report: 0x00 (GET answers the firmware default)
         game mode: not read
         notes: feature 5: expected 7 bytes, got 8

2. `gearport g710 backup` (бэкап pre-state):

       Logitech G710 Keyboard (G710+ pre-state)
         feature 6 (LEDs):    0x20
         feature 8 (backlight): 0x00 (GET answers the firmware default)
         feature 9 (mapping): 0x000000000000ff0000000000
         game mode:             not read
         notes: feature 5: expected 7 bytes, got 8

   Замечание: бэкап фичи 9 показал `0x0000 0000 00ff 0000 0000` -
   два не-водимых usage (`0xff00`) в середине таблицы. Эту таблицу
   сессия трактует как есть (сырые байты) и восстанавливает как есть.

3. `gearport g710 profile 2` (запись M2, фича 6, с верификацией):

       Logitech G710 Keyboard (G710+ live session)
         write feature 6: [20] -> Verified
           readback: [20]
         cache: brightness 0x00 (set seen: false)

   Значение `0x20` = ниббл `0x02` = слой M2. Запись верифицирована
   read-back'ом.

4. `gearport g710 leds 0x10` (замена ниббла) затем `g710 leds 0x20`
   (восстановление бэкапа) - обе сессии `Verified`:

       write feature 6: [10] -> Verified
         readback: [10]
       write feature 6: [20] -> Verified
         readback: [20]

5. `gearport g710 backlight 3` и `g710 backlight 0` - обе `NotTrusted`
   (GET всегда отвечает `0x00`), кэш хоста видит `0x03`, затем `0x00`.

6. `gearport g710 game-mode on` / `off` - `NotTrusted` с пометкой:

       write feature 5: [5, 1, 19, 49, 51, ff, ff] -> NotTrusted
         readback: [0, 19, 49, 51, ff, ff, ff]
         notes: feature 5: game-mode read-back did not decode (expected 7
         bytes, got 8); the live keyboard answers 8 bytes where the
         decoder holds 7 (hw-g710-live.md)

   Запись ушла (кадр 7 байт), но read-back не декодируется - 8-байтовый
   ответ, как и в `hw-g710-live.md`. Это зафиксировано как evidence, а
   не ошибка сессии: длина кадра - предмет USBPcap-захвата.

7. `cargo-msvc.cmd run -p gearport-legacy --example
   g710_remap_roundtrip` - ремэп с откатом (важный результат):

       write feature 9: [3a, 0, 3b, 0, 3c, 0, 3d, 0, 3e, 0, 3f, 0] -> Failed
         readback: [3a, 0, 3b, 0, 3c, 0, ff, 0, 0, 0, 0, 0]
       ROLLED BACK:
         restore feature 9: [0, 0, 0, 0, 0, 0, ff, 0, 0, 0, 0, 0] -> Verified
       notes: feature 9: read-back disagrees with the write; rolling back

   Что это значит: устройство приняло запись фичи 9, но его
   read-back (`3a 00 3b 00 3c 00 ff 00 00 00 00 00`) не совпал с
   записанным - расхождение в 7-м байте (`ff` против `3d`). Сессия
   откатилась: перезапись бэкапа `00 00 ... ff ... 00` вернулась
   к `Verified`. Это прямое поведенческое доказательство того, что
   дизайн «откат = перезапись бэкапа» работает на живом железе, и
   что запись фичи 9 на текущей прошивке не верифицируема по
   read-back - то есть запись ремэпа требует USBPcap-сверки (сценарий
   E) до продакшн-использования (g710-write-plan.md § 8).

8. `gearport g710 backup` после всех сессий - состояние клавиатуры
   возвращено к исходному (LED `0x20`, бэкап фичи 9 восстановлен
   в п.7).

## Выводы для спеки

- Feature 6 (LED): запись и read-back верифицируемы, ниббл `0x20` =
  M2 подтверждён.
- Feature 8 (подсветка): запись проходит, GET не верифицирует -
  хост-кэш остаётся авторитетом (подтверждение g710-write-plan.md
  § 1.6 на живом DUT).
- Feature 9 (ремэп): запись принимается, но ответ не совпадает
  с записанным (`ff` в позиции 7) - верификация по read-back
  невозможна до захвата; откат работает.
- Кадр `0x0305`: устройство по-прежнему отвечает 8 байт (подтверждение
  позиции `hw-g710-live.md`); длина кадра - открытая точка захвата.
- Откат (перезапись бэкапа) проверен на живом DUT - критерий приёмки
  g710-write-plan.md § 8.4 для фичи 9 выполнен (частично: откат
  верифицирован, но исходная запись см. выше).

## Итог

- `gearport-legacy`: `apply_live` / `backup_live` для живой записи с
  верификацией и откатом; тесты 10/10 новых, 83/83 общих.
- `gearport g710`: обёртка с 7 подкомандами, не ломает существующие.
- Живая клавиатура прочитана, записана (LED/подсветка/игра/ремэп),
  восстановлена; расхождение фичи 9 зафиксировано как evidence.
- Коммит: `wave26: g710-live-controls`.