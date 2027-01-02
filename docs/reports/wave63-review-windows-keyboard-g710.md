# Wave 63, поток w15: Windows клавиатурный путь G710+ (hook/inject/actions)

Дата: 02.01.2027. Ветка: `wave63/w15`, база `6b3e5048`. Зона обзора:
`crates/gearport-hook` (Windows backend), `crates/gearport-agent-core`
(runtime hook, g710), `crates/gearport-inject` (Windows), `crates/gearport-legacy`
(game mode, события G/M), `crates/gearport-cli` (cmd/g710), спецификация
`docs/specs/g710-protocol.md`. Source не менялся; файл только для отчёта.

## Вопросы задания и ответы

### 1. Можно ли заблокировать Win-lock?

Сегодня нет - и это заявленная позиция, а не дефект.

- Hook на Windows превращает в `KeyEvent` только Esc и F1-F19
  (`crates/gearport-hook/src/windows/hook.rs:621-654`, `mac_keycode`).
  Все прочие клавиши, включая `VK_LWIN`/`VK_RWIN`, уходят в `call_next`
  нетронутыми; Win-клавиши читаются лишь как состояние модификаторов
  (`current_modifiers`, `hook.rs:656-665`) и никогда не подавляются.
- Механизм, который предлагает Gearport, - device-side game mode: запись frame
  `0x0305` через `G710Request::GameMode` (агент `crates/gearport-agent-core/src/g710.rs:72-78`,
  CLI `gearport g710 game-mode`, `crates/gearport-cli/src/cmd/g710.rs:34-36`).
  Сам frame помечен `[hypothesis]` до USBPcap-захвата (см. P2-2 ниже).
- Локализованная заметка `g710.winlock_note` ("use the keyboard's own Game
  mode toggle") соответствует факту: софтверного блокирования Win-клавиш
  в коде нет.

Технически `WH_KEYBOARD_LL` позволяет подавлять любые VK, но текущий
словарь намеренно узкий (см. "чисто" ниже) - расширение до Win-клавиш было
бы осознанным изменением поведения, а не багом.

### 2. Работают ли G-клавиши и M-клавиши через hook?

G-клавиши - да, но только при маппинге в словарь hook. Цепочка проверена по коду:

1. Клавиатура эмитит обычный USB HID usage (после remap через feature 9,
   `G710Request::Remap`, агент `g710.rs:82-86`; дефолт LGS - F1..F6,
   `docs/specs/g710-protocol.md` секция 4).
2. ОС доставляет как `WM_KEYDOWN`/`WM_KEYUP`; `translate_key` конвертирует
   VK в единый macOS-кодовый словарь (`hook.rs:621-654`).
3. `handle_key` (`crates/gearport-agent-core/src/runtime/hook.rs:669-722`)
   ищет триггер в глобальной карте `[keyboard] bindings` и диспатчит action
   через inject (SendInput).

Ограничения, честные на сегодня:

- Словарь - только Esc/F1-F19. Дефолтное зеркалирование G-клавиш в цифровой
  ряд 1-6 (прошивка, `g710-protocol.md` секция 4) и любые usage вне словаря
  проходят наружу без перехвата: перемапить их через Gearport нельзя.
- Привязки keyboard-карты глобальны (не per-app, M1 scope -
  `runtime/hook.rs:145-149`, осознанное non-goal спека).

M-клавиши - аппаратные модификаторы слоёв: переключение слоя происходит на
стороне клавиатуры (`g710-protocol.md` секция 5), hook видит уже итоговые
keycode, поэтому 6 клавиш x 3 слоя работают автоматически, в пределах того
же словаря F1-F19. Живое потребление событий репорта 3 (`Key3Event::GKey/MKey`)
в агенте не подключено - декодер существует только для CLI-диагностики и
QA-реплея (`crates/gearport-cli/src/cmd/diag/legacy.rs`,
`crates/gearport-qa/tests/g710_replay.rs`). Это согласуется с отсутствием
onboard-памяти макросов: макросы живут в драйвере, не в клавиатуре.

### 3. Что честно отсутствует сегодня

Сводно: софтверный Win-lock; перехват клавиш вне Esc/F1-F19; per-app и
per-device привязки клавиш; живые события G/M репорта 3 в рантайме;
`TypeText`/`Sleep`-инъекция на Windows. Всё перечислено ниже с evidence.

## Findings

### P0

Не найдено.

### P1

Не найдено.

### P2

- **P2-1. Одноразовые клавиш-привязки повторяются на автоповторе.**
  `HELD_KEYS` дедуплицирует только hold-действия
  (`crates/gearport-agent-core/src/runtime/hook.rs:691-693`); ветка
  одноразовых экшенов (`:718-720`) ставит action в очередь на каждый
  повторный `WM_KEYDOWN`. Доставка `WH_KEYBOARD_LL` включает повторные
  keydown при удержании, фильтр автоповтора в `translate_key` отсутствует
  (`crates/gearport-hook/src/windows/hook.rs:621-641`). macOS-путь ведёт
  себя так же (автоповтор не фильтруется и там,
  `crates/gearport-hook/src/macos/translate.rs:160-180`), то есть поведение
  кросс-платформенно консистентно, но удержание привязанной клавиши
  повторяет действие с частотой ОС. Если ожидается один выстрел на физическое
  нажатие - нужен дедуп на обоих путях. Вопрос поведения, не регресс.

- **P2-2. Frame игрового режима всё ещё `[hypothesis]`.**
  Развилка длины 7 против 8 байт и трактовка `0x0305` не закрыты захватом
  (`crates/gearport-legacy/src/game_mode.rs:13-27`; `g710-protocol.md`
  секция 6, сценарий 5 плана захвата). Блокировка Win-lock со стороны
  устройства опирается на непроверенный кадр. Риск ограничен: запись идёт
  под двойным confirm-гейтом (агент `g710.rs:93-104`, CLI `--yes`), состояние
  обратимо (`Off`). Заявить в release notes как known-limitation.

- **P2-3. Device-scoped экшены на клавишах тихо проходят мимо.**
  Hook не атрибутирует клавиатурные события к устройствам (у `KeyEvent` нет
  поля device, `crates/gearport-hook/src/lib.rs:248-257`; на Windows и мышь
  без атрибуции, `hook.rs:499-507`), поэтому экшен с `needs_firing_device`
  пропускается с одним info-логом (`runtime/hook.rs:702-707`). Пользователь,
  привязавший такой экшен к F-клавише, не получит ничего и не увидит причины
  в UI. Проверить, что docs/UI это коммуницируют.

- **P2-4. Дыры инъекции, влияющие на клавиатурные привязки.**
  `TypeText` не реализован на Windows (только warn,
  `crates/gearport-inject/src/inject/windows.rs:313-319`); `Sleep`
  пропускается (`:296-298`); браузерные/медиа-клавиши постятся без E0
  scan-префикса и игнорируются приложениями, читающими scan-коды
  (`:177-208`, документировано). Важно, если привязки G-клавиш нацелены на
  text- или макрос-подобные экшены.

## Areas verified clean (no gaps found)

- **Защита от петель:** синтезированной input фильтр `LLKHF_INJECTED`
  (`hook.rs:626-628`), покрыт тестом `translate_key_ignores_injected_keyboard_input`
  (`hook.rs:797-806`); macOS-аналог через `SYNTHETIC_EVENT_USER_DATA` и
  имя виртуальной клавиатуры (`macos/translate.rs:167-193`).
- **Изоляция словаря:** клавиши вне Esc/F1-F19 не доходят до callback,
  коллизии VK и kVK-кодоверба исключены; тесты
  `virtual_keys_map_onto_the_function_row`, `translate_key_passes_unmapped_keys_through`,
  `translate_key_reads_modifiers_only_for_remapped_keys` (`hook.rs:735-838`).
- **Fail-open жизненный цикл:** ошибка message loop очищает callback до
  unhook (`hook.rs:343-351`), терминальные фазы воркера покрыты тестами
  (`windows/worker.rs:134-161`); stop через `PostThreadMessageW` c bootstrap-
  созданием очереди (`hook.rs:159-178`, `:269-284`); повторный start
  отклоняется явной ошибкой (`hook.rs:251-267`).
- **Парность hold-жизненного цикла:** key-up завершает hold даже при смене
  конфига/модификаторов между нажатием и отпусканием
  (`runtime/hook.rs:682-693`, `:710-717`); `CaptureInterrupted` чистит
  `HELD_KEYS` и отменяет кнопки потока (`:769-775`).
- **Неблокирующий callback:** только `try_read`/`try_send`, ограниченная
  очередь 64, при переполнении - fail open с Physical-событием
  (`runtime/hook.rs:446-473`, `:694-721`).
- **Точность инъекции:** scan-коды по раскладке фонового окна, E0-префикс
  для расширенных клавиш, фиксированные исторические баги (#2026, #2170,
  #2347) закрыты и задокументированы в одном месте
  (`inject/windows.rs:72-208`).
- **Capacity-гейт remap:** энкодер отвергает таблицы больше 6 записей до
  отправки на устройство; тест `over_capacity_remaps_are_refused_by_the_encoder`
  (`crates/gearport-agent-core/src/g710.rs:493-503`).
- **Confirm-гейт записей G710:** незаподтверждённые записи отклоняются до
  открытия устройства; тест `unconfirmed_writes_are_refused_before_the_device_opens`
  (`g710.rs:299-328`).

## Проверка

- `cargo-msvc.cmd test -p gearport-hook --lib`: 36 passed, 0 failed,
  1 ignored (Windows-backend юнит-тесты компилируются и зелёные на этой
  машине).
- Код прочитан на HEAD `6b3e5048`; сравнение с базовым репозиторием
  `D:/work/gearport` (ветка `develop`) не выявило расхождений в затронутых
  файлах - обе trees на одном коммите.