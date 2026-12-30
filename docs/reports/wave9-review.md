# wave9-review

Ревью волны 9: диапазон `69b52821..e12cc2f6`. Задачные коммиты:
`48838d39` (migrate-live), `41d8b43d` (g710-usbpcap-try), `9c7cce40`
(live-readonly), `4593ae65` (receiver-slots), `c0df21cb` (code-map-v3),
`71bdba65` (qa-g710-replay), `6de26502` (review-wave8) + 7 merge
(`a2e82b6c`, `5bbef8e6`, `cea37315`, `f8edf967`, `f23fdcbf`, `042f7bb8`,
`e12cc2f6`). Итого 12 файлов, +1540/-111. Код волны - только
`crates/gearport-qa` (dev-зависимость + интеграционный тест); остальное -
документация и спеки. Проверено 2026-12-28 в `wave9/w5`
(`D:\work\gearport-wt\w5`); сборка и тесты - только
`D:\work\gearport\cargo-msvc.cmd`.

## Состав волны

- `48838d39` - живые прогоны `migrate detect/plan` (отчёт 72h-D-w1):
  exit 0, JSON валиден, `settings.db` SHA-256 совпал до/после.
- `41d8b43d` - отчёт 72h-E: G710+ (`046d:c24d`) в системе подтверждён
  (реестр + `Get-PnpDevice`, только чтение); USBPcap-захват без
  elevated-сессии не стартовал, система не изменена.
- `9c7cce40` - отчёт 72h-F: `gearport devices --json` (3 устройства)
  и `diag mouse-buttons` на живом железе, без записи.
- `4593ae65` - `docs/specs/receiver-slots.md` (329 строк) + отчёт
  72h-C-w6g: слоты ресиверов, факты сверены с `receiver.rs`.
- `c0df21cb` - `docs/GEARPORT-CODE-MAP.md` v2 -> v3 (24 крейта +
  xtask, тесты прогоном) + отчёт 72h-B-w8b.
- `71bdba65` - код: `crates/gearport-qa/Cargo.toml` (+1
  dev-зависимость `gearport-legacy`, комментарий) и
  `tests/g710_replay.rs` (371 строк, 2 теста); `Cargo.lock` +1 строка.
- `6de26502` - отчёт wave8-review (следующая волна прочитана).

## Проверка (фактические прогоны, сегодня)

| Команда | Результат |
|---|---|
| `cargo-msvc.cmd test -p gearport-qa --test g710_replay` | 2 passed |
| `cargo-msvc.cmd clippy -p gearport-qa --all-targets -- -D warnings` | чисто |
| `python`-разбор `fixtures/raw-hid/g710-001/records.json` | 19 шагов, 4 кейса (`m1-m3`, `g-keys`, `backlight`, `game-mode`), `specimen=g710-001`, `schema_version=1` - совпадает с ассертами теста |
| `Cargo.lock` (71bdba65) | +1 строка `gearport-legacy` у `gearport-qa`; других изменений нет |
| Сверка спеки с кодом: `pairing_slots()` (`receiver.rs:52`: Bolt/Unifying=Some, Nano/Lightspeed=None), `for_slot` default Bolt (`route.rs:198`), `0xc547` в реестре (`receiver.rs:126`), 24 крейта + xtask | совпадает |
| Скан `git diff 69b52821..e12cc2f6` на секреты (token/password/api_key/authorization/private key/AKIA/ghp_/IP/порт/ssh) | совпадений нет; единственные срабатывания - названия модулей (`secrets`) и слова в тексте отчётов |

## Находки

1. **Корректность теста (medium, не блокер).** `g710_replay.rs`
   жёстко зашивает `steps_seen == 19` и список имён кейсов
   (`g710_replay.rs:240`, `:216`). Это контракт фикстуры, а не
   регрессия: если фикстура расширится штатно, тест упадёт с внятным
   сообщением - для replay-стенда допустимо, но стоит помнить, что
   фикстура теперь двойным якорем (версия волны + счёт).
2. **`expect`-хелперы вне `#[test]` (низкий риск).** Файл открывает
   `#![expect(clippy::expect_used)]` с обоснованием
   (`g710_replay.rs:11-16`): хелперы `fixture()`/`steps_of()` паникуют
   на битой фикстуре. В тестовом крейте допустимо; в продакшн-коде
   так делать нельзя - в волне 9 продакшн-код не менялся.
3. `72h-D-live.md` фиксирует DX-занозу: `cargo run -p gearport-cli`
   не имеет bin-таргета (бинарь живёт в `gearport`). Это не баг
   волны 9, а замечание к упаковке; в задаче волне правка не
   поручалась.
4. Все живые прогоны (72h-D/E/F) - только чтение: реестр без записи,
   `settings.db` не тронут (SHA-256 в отчёте), USBPcap только
   несостоявшаяся попытка без изменения системы.

## Итог

- Critical: нет.
- High: нет.
- Medium: жёсткие счётчики фикстуры в `replays_every_recorded_step`
  (языдовой контракт, зафиксировать осознанно).
- Утечек секретов: не обнаружено (скан диффа и новых отчётов).

## Рекомендация для волны 10

- Если фикстура `g710-001` будет расширяться - обновлять счёт в
  `replays_every_recorded_step` вместе с фикстурой (или читать его из
  `records.json`, чтобы убрать дубль).
- DX-заноза `gearport-cli` без bin-таргета - в бэклог упаковки,
  отдельная задача.