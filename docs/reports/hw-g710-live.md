# Живой G710+ (046d:c24d): read-only транспорт, прогон на клавиатуре

Дата: 2026-12-28 (RTZ 2). Worktree: `D:\work\gearport-wt\w1`, ветка `wave24/w1`.
Сборка и тесты только через `D:\work\gearport\cargo-msvc.cmd`
(toolchain `stable-x86_64-pc-windows-msvc`, rust 1.101.0).

## Что сделано

- `crates/gearport-legacy/src/live.rs` - живой read-only транспорт G710+:
  - публичный API `gearport_legacy::probe_g710_live() ->
    Result<G710LiveSnapshot, G710LiveError>`;
  - открывает устройство по `(046d, c24d, usage page 0xff00)` через
    `async-hid` (Windows-бэкенд в крейте FFI не использует - никакого FFI
    в `gearport-legacy`);
  - GET-ит feature 6 (LED M1-M3/M-R), feature 8 (яркость подсветки) и
    report 5 (кадр `0x0305`, игровой режим);
  - handle закрывается по дропу; запись на устройство не производится
    ни одной операцией (только `IOCTL_HID_GET_FEATURE`);
  - ошибки чтения не фатальны: каждая несостоятельная строка уходит в
    `notes`, сырые фреймы сохраняются в `frames`;
  - прочие платформы: `G710LiveError::Unsupported`.
- `crates/gearport-legacy/examples/g710_live.rs` - живое демо без записи.
- `crates/gearport-legacy/tests/g710_live.rs` - интеграционный тест,
  `#[ignore]` по умолчанию, для машины с подключённой клавиатурой.
- `crates/gearport-legacy/Cargo.toml` - новые Windows-зависимости
  (`async-hid`, `futures-lite`, обе - из workspace); `Cargo.lock` вырос
  на две строки (рёбра зависимостей `gearport-legacy`).
- Декодирование не дублируется: кадры идут через штатный
  `crate::record::decode_record`; игровой кадр дополнительно терпит две
  формы (`0x05` внутри и снаружи payload).

## Тесты и проверки (команды и фактический вывод)

`cargo-msvc.cmd check -p gearport-legacy` - OK (после двух ошибок
формы/импортов, исправленных в ходе работы).

`cargo-msvc.cmd clippy -p gearport-legacy --all-targets -- -D warnings`
- OK, предупреждений нет. Единоразовое
`cargo::unused_workspace_package_fields` в корневом `Cargo.toml` -
предсуществующее, вне зоны правок, не трогал.

`cargo-msvc.cmd test -q -p gearport-legacy` - PASS:

    running 74 tests   (включая 6 новых live::tests::*)
    test result: ok. 74 passed; 0 failed
    running 5 tests    (tests/decode_corrupt.rs)
    test result: ok. 5 passed; 0 failed
    running 1 test     (tests/g710_live.rs, ignored)
    running 3 tests    (tests/replay.rs)
    test result: ok. 3 passed; 0 failed

`cargo-msvc.cmd run -p gearport-legacy --example g710_live` - живой
прогон на клавиатуре (фактический вывод, неизменённый):

    Logitech G710 Keyboard (G710+)
      M1-M3/M-R LEDs: 0x02 (1 of 4 bits lit)
      backlight report: 0x00 (GET answers the firmware default)
      game mode: not read
      notes: feature 5: expected 7 bytes, got 8

    read-only: no write, no set - the keyboard is untouched

`cargo-msvc.cmd test -q -p gearport-legacy --test g710_live -- --ignored`
- 1 passed (интеграционный тест с живой клавиатуры, тот же вывод, что
  выше, плюс инвариант «только id 5/6/8»).

## Что показал живой прогон

- Feature 6 (LED): ответ 1 байт значения, `0x20` -> ниббл `0x02`,
  одна литая кнопка. Декод совпал с документированной сдвиговой
  схемой `leds << 4`.
- Feature 8 (подсветка): GET вернул `0x00` - дефолт прошивки, как
  описано в `g710-protocol.md` §6 (GET никогда не отдаёт установленное);
  это отчёт, не авторитетное состояние.
- Report 5 (`0x0305`): устройство ответило 8 байт, включая id:
  `[05 01 19 49 51 ff ff ff]`. Транспорт залогировал
  `expected 7 bytes, got 8`: `decode_game_mode` в крейте жёстко
  требует 7-байтовый кадр, а железо возвращает 8-байтовый. Это
  независимое подтверждение 8-токенной строки K900/g710, о которой
  говорит `game_mode.rs` (стр. 14-18). Правку длины декодера не
  делал: длина - предмет захвата USBPcap (спецификация §7, сценарий 5);
  вывод ушёл в `notes` - доказательство, а не догадка. Байт состояния
  `0x01` (= On) вместе с суффиксом подтверждает формат кадра; форма
  «`0x05` снаружи payload» (id отдельно, как его отдаёт Windows GET)
  для живого железа - рабочая, `decode_live_record` пробует обе.
- `read-only`: в прогоне не было ни `HidD_SetFeature`,
  ни `SetOutputReport`, ни `WriteFile` - только GET-фичи; демо и тест
  это фиксируют в названиях и инвариантах.

## Замечания

- `Gearport/HUB` не трогал: `openlogi-cli` не тронут (зона -
  `crates/gearport-legacy/**`), транспорт не интегрируется в
  inventory/реестр - в `openlogi-device-registry` нет `matches_g710`
  (известный пробел g710-code-review.md E6), для живой пробы это не
  требовалось: устройство открывается по VID/PID/usage напрямую.
- декодирование игрового кадра 8 байт - следующий шаг после захвата:
  правка `game_mode.rs` + спека `g710-protocol.md` §6; оставлено
  как запись в `notes`, не как правка.

## Итог

- Транспорт готов, публичное API `probe_g710_live()` с
  graceful-ошибками (`DeviceNotFound`, `Open`, `Unsupported`) и
  тестами; живая клавиатура прочитана без записи;
  вывод воспроизводим команды из этого отчёта.
- Коммит: `wave24: g710-live-backend`.