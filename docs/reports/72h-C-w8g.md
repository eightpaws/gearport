# Отчёт WP3 (72h-C-w8g): `ReceiverPairingPlan` - чистый план pairing + симулятор приёмника

Дата: 28.12.2026. Ветка: `wave21/w8`, worktree `D:\work\gearport-wt\w8`.
Сборка/тесты только через `D:\work\gearport\cargo-msvc.cmd`.

## Что сделано

Новый модуль `crates/gearport-device/src/pairing/plan.rs`, подключён через
`pub mod plan` в `pairing.rs` и реэкспорт в `lib.rs`. Реального HID нет -
всё поверх сущностей, которые уже живут в крейте.

1. `ReceiverPairingPlan` - чистое описание flow: семья (`ReceiverFamily`)
   плюс `PlanStep` (метка + `ReceiverRequest`), по одному на запись в
   регистр. Пакеты никогда не дублируются: `plan.encode()` вызывает тот же
   `ReceiverRequest::encode()` (single source: `pairing::requests`), поэтому
   план не может разойтись с байтами, которые пишет живая сессия.
2. Конструкторы под известные flows сессии: `bolt_pair` (открыть окно
   discovery → спарить адрес → закрыть окно), `bolt_discovery` (только
   жизненный цикл окна), `bolt_unpair`, `unifying_pair` (открыть/закрыть
   pairing lock), `unifying_unpair`.
3. `ReceiverSimulator` - модель приёмника без channelId/девайса/хоста:
   проверка окно discovery (открыто/закрыто, длина окна stop = длине
   старта), энтропия ≤ 20 бит, unifying-лок (один открыт, закрытие только
   открытого), слоты в пределах `MAX_SLOTS`, чужая семья - отказ
   (`SimulatorReject::WrongFamily`).
4. `ReceiverPairingPlan::verify_with(&sim)` - реплей шагов через
   симулятор; первый отказ останавливает реплей и приносит
   `PlanError::WrongFamily`/`Rejected` с индексом шага.

Побочно в зоне: `ReceiverRequest` получил `#[derive(Clone, Debug)]`
(без них модуль плана не собирается).

## Чем проверено

- `D:\work\gearport\cargo-msvc.cmd test -p gearport-device` - 907 passed,
  0 failed, 0 ignored; doc-tests 0. Из них `pairing::plan::tests` - 16:
  кодирование через общие энкодеры (Bolt/Unifying), реплей планов на
  симуляторе, отказ чужой семьи, отказ пары до открытия окна, несоответствие
  окна по длине, отмена окна, слоты вне ёмкости, энтропия > 20 бит,
  однократность лок-оупен, стоп на первом шаге, который симулятор отверг.
- `cargo-msvc.cmd clippy -p gearport-device --all-targets -- -D warnings` -
  чисто (осталось только штатное предупреждение манифеста воркспейса).
- `cargo-msvc.cmd fmt -p gearport-device -- --check` - чисто.

## Файлы

- `crates/gearport-device/src/pairing/plan.rs` (новый, ~640 строк с тестами)
- `crates/gearport-device/src/pairing.rs` (модуль + реэкспорт)
- `crates/gearport-device/src/lib.rs` (реэкспорт типов)
- `crates/gearport-device/src/pairing/requests.rs` (derive на `ReceiverRequest`)

Коммит: `wave21: receiver-pair-plan`.