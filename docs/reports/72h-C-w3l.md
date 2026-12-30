# Отчёт 72h-C-w3l: `ReceiverPairingPlan` в спецификации пейринга

Дата: 28.12.2026. Ветка: `wave23/w3` (worktree `D:\work\gearport-wt\w3`).
Зона: `docs/specs/receiver-pairing-protocol.md`; код не менялся.
Источник кода плана: `d8f27873` (`wave21: receiver-pair-plan`).

## Что сделано

Обновлена `docs/specs/receiver-pairing-protocol.md` — добавлен раздел 5
«Чистый план и симулятор (`pairing/plan.rs`)», описывающий код
`ReceiverPairingPlan` из `gearport-device`:

1. **Шаги (5.1-5.2):** модель `ReceiverPairingPlan { family, steps }` и
   `PlanStep { label, request }` — один шаг на запись в регистр; байты
   план не хранит, `encode()` идёт через тот же `ReceiverRequest::encode()`
   (`pairing::requests`), что используют живая сессия и CLI
   `receiver pair|unpair --dry-run`. Таблица всех шести конструкторов
   (`bolt_pair`, `bolt_discovery`, `bolt_unpair`, `unifying_pair`,
   `unifying_unpair`, `new`+`push`) с метками шагов.
2. **Пакеты (5.3):** байты каждой записи идентичны разделу 1.1; адресация
   фиксирована семьёй плана (`bolt_*` → `0xc0`/`0xc1`, `unifying_*` →
   `0xb2`); пример трёхшагового `bolt_pair` с байтами.
3. **Проверки (5.4-5.6):** `ReceiverSimulator` как чистая модель
   ресивера (`bolt_window: Option<u8>`, `unifying_lock_open: bool`) —
   полная таблица условий отказа (`SimulatorReject::WrongFamily` /
   `Rejected`, включая довлинну окна, энтропию > 20 бит, слоты вне
   `1..=MAX_SLOTS`, однократность лок-оупен); `verify_with` — реплей
   с остановкой на первом отказе, `PlanError` с нулевым индексом шага,
   `Verification { steps_checked }`; границы: план не заменяет сессию,
   симулятор не моделирует нотификации, единственный арбитр — живое
   железо.
4. **Тесты (5.7):** перечислены и описаны все 16 тестов
   `pairing::plan::tests` из `plan.rs`.

Параллельно: шапка и область обновлены (ветка `wave23/w3`, план в
области), заголовок дополнен «план», разделы 5-8 перенумерованы в 6-9,
в «Источники» добавлен `pairing/plan.rs`. Разделы 1-4, 6-8 не
трогались: с момента написания спеки (`7f3e0ce2`) в крейте
единственное изменение — `plan.rs` и реэкспорты (`git log
7f3e0ce2..HEAD -- crates/gearport-device`). CLI-раздел перепроверен:
`bbedf57b` (`wave22`) в `cmd/receiver.rs` только переформатировал код,
вывод `--dry-run` не изменился.

## Чем проверено

- `D:\work\gearport\cargo-msvc.cmd test -p gearport-device
  pairing::plan` — `test result: ok. 16 passed; 0 failed` (все тесты
  плана, перечисленные в 5.7).
- `D:\work\gearport\cargo-msvc.cmd test -p gearport-device` —
  907 passed, 0 failed, 0 ignored (полный прогон крейта).
- Константы спеки сверены с кодом: `RECEIVER_INDEX = 0xff`,
  `SESSION_TIMEOUT = 90 с`, `DISCOVERY_TIMEOUT = 30 с`,
  `LOCK_CONFIRMATION_TIMEOUT = 2 с`, `RECEIVER_REGISTER_TIMEOUT = 10 с`,
  `MAX_SLOTS = 6` (`gearport-device-registry::receiver::BOLT_PAIRING_SLOTS`).
- Ветка не переключалась, не пушилась, не мержилась в develop;
  файлы вне зоны не тронуты, код не менялся.

## Коммит

`wave23: receiver-spec-update` — `docs/specs/receiver-pairing-protocol.md`
и этот отчёт.