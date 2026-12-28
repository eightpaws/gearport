# Отчёт WP1 (72h-C-w8h): QA-стенд - полная выборка корпуса + битые входы без паник

Дата: 28.12.2026. Ветка: `wave23/w8`, worktree `D:\work\gearport-wt\w8`.
Сборка/тесты только через `D:\work\gearport\cargo-msvc.cmd`.

## Что сделано

Зона: `crates/gearport-qa/**`. Два новых тестовых файла-стенда и
файл-уровневый атрибут конвенции в существующем.

1. НОВЫЙ `crates/gearport-qa/tests/corrupt_replay.rs` (3 теста):
   - `every_devices_specimen_loads_and_replays` - каждый из 21 образцов
     `fixtures/devices` проходит строгий загрузчик (`load_fixture`) и
     самореплей всех кассет (`replay_fixture`), без паник.
     `g710-001` здесь профиль-онли: у него 0 кассет (сырые отчёты живут
     в `fixtures/raw-hid`), что легитимно и зафиксировано комментарием.
   - `corrupted_requests_never_answer_with_unrecorded_responses` - для
     каждого записанного запроса каждой кассеты всего корпуса: три
     повреждения байта (0, 1, последний; `^= 0xff`) в `CassetteReplay`.
     Ответ на битый запрос никогда не выходит за записи кассеты: либо
     `NoMatch`, либо ровно записанный ответ - подделанные ответы
     невозможны.
   - `corrupted_fixture_files_are_rejected_without_panic` - четыре фигуры
     порчи файлов образца: испорченный первый байт манифеста, обрезанный
     в ноль манифест, испорченный файл кейса, удалённый манифест:
     строгий `Fixture::load` отвечает типизированной
     `LoadError`, имя повреждённого актива попадает в сообщение, паник нет.

2. `crates/gearport-qa/tests/g710_replay.rs` - тест
   `corrupted_recorded_steps_never_panic_the_legacy_decoders`: все 19
   записанных кадров `raw-hid/g710-001` × 64 детерминированные мутации
   (xorshift64, фиксированное семя, детерминизм на любой платформе):
   битовые сдвиги (включая байт ID репорта), усечения (вплоть до пустого
   пейлоада), дописывания и перезаписи. Каждый случай: результат
   стабилен (повторный декор идентичен), обёртка (`decode_report`)
   всегда согласован с `decode_record`, ошибки - ровно
   `LegacyError::BadLength`/`UnknownCode` или валидная запись; у
   `GKeyMapping` число записей = длине пейлоада / 2. Проверка
   непустоты: путь отклонений реально достижим (ошибки появляются).

3. `crates/gearport-qa/tests/fixture_manifests.rs` - файл-уровневый
   `#![expect(clippy::tests_outside_test_module, ...)]` по конвенции
   `.agents/rules/rust.md` и по образцу `g710_replay.rs`: без него
   `clippy --all-targets -D warnings` падал на уже существующем файле
   (три его теста до этого не имели атрибута).

## Чем проверено

- `D:\work\gearport\cargo-msvc.cmd test -p gearport-qa` - 35 (unit) + 3
  (`corrupt_replay`) + 3 (`fixture_manifests`) + 3 (`g710_replay`) = 44
  пройдено, 0 провалено; док-тестов 0.
- `...\cargo-msvc.cmd clippy -p gearport-qa --all-targets -- -D warnings`
  - чисто (осталось только штатное предупреждение манифеста
  воркспейса `workspace.package.description`).
- `...\cargo-msvc.cmd fmt -p gearport-qa -- --check` - чисто (после
  прогона `fmt` по крейту).

## Наблюдения по окружению

- Обёртка `D:\work\gearport\cargo-msvc.cmd` в главном дереве сейчас без
  строки `cd /d D:\work\gearport` (незакоммиченное изменение в рабочем
  дереве `D:\work\gearport`, не трогал): при вызове из w8 cargo
  наследует cwd и собирает ворк-дерево w8 - пути исходников в логах
  сборок это подтверждают (`...gearport-wt\w8\crates\gearport-qa`).
- Полные гейты воркспейса не запускались: пуш не запрашивался, зона
  изменения - один крейт; целевая проверка - `test -p gearport-qa`.

## Файлы

- `crates/gearport-qa/tests/corrupt_replay.rs` (новый, ~170 строк)
- `crates/gearport-qa/tests/g710_replay.rs` (+137 строк, новый тест)
- `crates/gearport-qa/tests/fixture_manifests.rs` (атрибут + fmt)

Коммит: `wave23: qa-corrupt-replay`.