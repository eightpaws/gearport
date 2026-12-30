# Волна 50 (w6): аудит `gearport-guard` + `cmd/guard.rs` + `gearport-legacy`

Дата: 29.12.2026. Worktree `D:\work\gearport-wt\w6`, ветка `wave50/w6`.
Режим: read-only, код не менялся, сборка не запускалась, файлы не тронуты.
Метод: чтение полных файлов зоны + терминальные `grep`/`sed` для цитат
(по методичке волны 49: выводы опираются на терминальную проверку).

## Итог

| Метрика | Значение |
|---|---|
| Файлов кода в зоне | 22 (`gearport-guard`: 6, `cmd/guard.rs`: 1, `gearport-legacy`: 15) |
| Строк кода | 7775 (942 + 1201 + 5632) |
| Документов сверено | 6 (`bugs-summary.md`, `wave46-guard-bug-audit.md`, спека `vendor-autoinstall-block.md`, `0.1.0-guard-vm-scenario.md`, `wave47-fix-guard-journal.md`, `wave47-fix-legacy-overflow.md`) |
| Кандидатов оценено | 26 |
| Новых находок | 3 (w6-1..w6-3) |
| Отклонённых ложных | 8 (см. раздел «Ложные») |
| Гипотез | 5 |

## Оценка открытых guard-LOW-1..6

| id | Вердикт | Обоснование |
|---|---|---|
| LOW-1 | **нужна ВМ** | `DenyDeviceIDs` пишется как `REG_DWORD=1` + подраздел на HWID (`policy.rs:53-67`, `windows.rs:126`); спека §5 сама требует проверки на чистой ВМ (§10), сценарий `0.1.0-guard-vm-scenario.md` не выполнялся («VM нет, прогон не выполнялся»). Реакцию ОС на наш формат (DWORD+подраздел против `REG_MULTI_SZ`) код и тестами не подтвердить - это поведение ОС, а не наша логика. |
| LOW-2 | **можно без ВМ** | `DenyDeviceIDsRetroactive=1` пишется безусловно (`policy.rs:44-49`), даже при пустом `--deny`. Фикс - гейт за `!deny_device_ids.is_empty()` (по образцу уже существующего гейта `DenyDeviceIDs`, `policy.rs:53`). Тест: `default_policy(&[])` не содержит `DenyDeviceIDsRetroactive`. **Осторожно:** `JournalFile::validate` (`cmd/guard.rs:525`) пересобираёт политику из `deny_ids` журнала - старые журналы (пустой deny + запись `DenyDeviceIDsRetroactive`) перестанут загружаться; фикс должен это предусмотреть (версионировать запись в журнал). |
| LOW-3 | **можно без ВМ** | `blocked_ids` (`policy.rs:82-91`) ищет только `VID_046D`; `HDAUDIO\FUNC_01&VEN_046D&DEV_...` (Logitech-аудиоинтерфейсы) проходит валидацию и попадёт в `DenyDeviceIDs` - риск сломать железо, что спека §5 п.1 запрещает («и его интерфейсы»). Фикс - отклонять любую форму с токеном вендора `046D` (`VID_046D` и `VEN_046D`). Тест: `blocked_ids(&["HDAUDIO\\FUNC_01&VEN_046D&DEV_10ED"])` => `Err`. |
| LOW-4 | **частично без ВМ** | Механизм лока (файл-лок вокруг `apply`/`rollback`) и тест контенции (два потока на один лок-файл, второй отказ) - без ВМ. Полноценное доказательство гонки `apply`-в-одном-терминале/`rollback`-в-другом на живом реестре - только ВМ. Фикс (добавить лок) не требует ВМ, но полный тест гонки остаётся частью ВМ-шага. |
| LOW-5 | **можно без ВМ** | `rollback` печатает `target: 1` и в dry-run, и в «после» (`cmd/guard.rs:414, 438`), хотя цель отката - `entry.previous` (`None` => удалить). Фикс - вычислять `target` из журнала; тест: `render` показывает фактическое значение/«удалить». Чистая логика вывода. |
| LOW-6 | **можно без ВМ** | `policy_subpath` (`windows.rs:80-86`) строит `SetValueError { name: String::new() }` - `Display` печатает `key\: `. Фикс - передавать `name` в ошибку (вызывающий `set`/`get`/`remove` его имеет). Тест: `err.name == "x"` для HKCU-пути. |

Итого без ВМ закрываются: **LOW-2, LOW-3, LOW-5, LOW-6** (LOW-4 - механизм;
доказательство гонки - ВМ).

## Новые находки

### w6-1 (P2): `--deny ""` и HWID из пробелов проходят валидацию и пишут пустое имя значения в реестр

- `crates/gearport-guard/src/policy.rs:82-91` (`blocked_ids`),
  `crates/gearport-cli/src/cmd/guard.rs:53-54` (`--deny`-параметр).
- Цитата (`policy.rs:84-88`):

  ```rust
  let upper = id.to_ascii_uppercase();
  // Ищем `VID_046D` в любом контексте (USB\, HDA\\, …).
  if upper.contains(&format!("VID_{LOGITECH_VENDOR_ID:04X}")) {
  ```

- Сценарий: `gearport guard apply --confirm --deny ""` - `blocked_ids`
  принимает пустую строку (в ней нет `VID_046D`), `default_policy`
  (`policy.rs:53-66`) кладёт в политику `PolicyValue { name: "", ... }`,
  бэкенд-allowlist (`windows.rs:37-58`) эту пару пропускает, и в
  `HKLM\...\Restrictions\DenyDeviceIDs` пишется значение с пустым именем.
  То же для `--deny " "` (пробел). Валидации формата HWID нет вообще:
  любая строка становится именем значения реестра.
- Воспроизведение: юнит-тест на `default_policy(&["".to_string()])` -
  сейчас `Ok` (должно быть `Err`).
- Тест: `default_policy`/`build_policy` отклоняет пустую и
  состоящую-из-пробелов строку; покрывается без ВМ (чистая логика).
- ВМ: не нужна.

### w6-2 (P2): `status` и dry-run `apply` на не-Windows молча показывают «текущее: нет» из пустого `MemoryBackend`

- `crates/gearport-cli/src/cmd/guard.rs:232-249` (`backend_for_writes`),
  `269-282` (`status`), `351-370` (dry-run `apply`).
- Цитата (`cmd/guard.rs:244-248`):

  ```rust
  #[cfg(not(windows))]
  {
      let _ = deny;
      Ok(Box::new(gearport_guard::backend::MemoryBackend::empty()))
  }
  ```

- Сценарий: на Linux/macOS `gearport guard status` печатает таблицу
  «…= 1 (текущее: нет» - создаёт впечатление, что реестр прочитан и
  пуст. На самом деле реестра на этой ОС нет: бэкенд - пустой
  `MemoryBackend`, а `require_live_registry` (`cmd/guard.rs:253-258`)
  вызывается только для `--confirm`, не для чтения. Вывод вводит в
  заблуждение так же, как уже исправленный MED-4 (ошибки чтения как
  «нет» - `wave47-fix-guard-journal.md`), но на не-Windows хосте.
- Воспроизведение: `gearport guard status` на любой не-Windows машине.
- Тест: под `#[cfg(not(windows))]` - `status`/dry-run либо отказ
  («реестр Windows доступен только на Windows»), либо явная пометка
  «реестр недоступен на этой ОС»; на Windows поведение не меняется.
- ВМ: не нужна.

### w6-3 (P3): ротация журнала сиротит старый снимок: `newest_journal` не сканирует `guard-journal.<stamp>.json`

- `crates/gearport-cli/src/cmd/guard.rs:150-199` (`write_journal`,
  `rotate_existing_journal`), `205-225` (`newest_journal`).
- Цитата (`cmd/guard.rs:162-164`):

  ```rust
  if let Some(rotated) = rotated {
      let _ = std::fs::rename(&rotated, candidate);
  }
  ```

- Сценарий: (1) `rotate_existing_journal` переименовывает существующий
  журнал в `guard-journal.<created_unix>.json`; (2) `file.save` падает
  (диск/каталог), (3) откатный `rename` тоже падает или процесс
  обрывается - старый снимок остаётся под штампованным именем, а
  канонический путь пуст. `newest_journal` (`cmd/guard.rs:205-225`)
  смотрит **только** канонические кандидаты, поэтому `rollback` без
  `--journal` отвечает «журнал не найден», хотя снимок на диске.
  Разновидность: краш между `rotate` и `save` (окно) - тот же исход.
- Воспроизведение: tempdir + кандидат, где запись гарантированно
  падает (достаточно мок-кандидата с отказом записи).
- Тест: после неудачной записи журнал остаётся доступен
  (`newest_journal` находит штамп-файл, либо ошибка называет путь
  снимка). Покрывается без ВМ (реальные файловые операции).
- ВМ: не нужна.

## Связанное, не дублирующее

- Коды выхода: `guard::run` возвращает `Result<()>` (`cmd/guard.rs:543`),
  ошибки уходят в `Command::run` (`cmd.rs:107`) и выходят кодом 1.
  Это тот же класс, что открытый `migrate-INFO-9` (контракт 0/2/4/5/6);
  для `guard` контракт кодов в спеке не зафиксирован, поэтому находкой
  не считается.

## Гипотезы (не найдены в коде - на подтверждение железом/ВМ)

1. `G710Session::observe` (`session.rs:236`) кладёт ниббл feature 6 в
   `cache.record_led_nibble` - смешивает состояние слоёв (LED) и яркость
   (feature 8); на живом G710+ может «съедать» яркость. Задокументировано ли
   так - вопрос к спеке, в коде пометки нет.
2. `verify_readback` (`control.rs:446-454`): при честном `GET`,
   но ином порядке байт, чем в записи, легитимная запись помечается
   `Failed` => лишний откат. Проверить на живом железе.
3. `rollback_plan` (`control.rs:337-346`): откат яркости к
   `DEFAULT_BRIGHTNESS=0x00` при непрочитанном пресостоянии - на живом
   устройстве может погасить подсветку вместо прежнего уровня
   (в коде пометка «unconfirmed» есть).
4. `run_session` (`control.rs:544, 552-559`): при глухом `GET`
   (HID_QUIRK_NOGET) каждая сессия с feature 6/9 уходит в откат,
   хотя запись могла пройти - на реальном железе стоит проверить,
   отвечает ли G710+ на `GET` стабильно.
5. `profile_nibble` (`control.rs:617-625`): побитовое назначение
   M1/M2/M3 помечено `[hypothesis]` в коде - подтвердить USBPcap-
   захватом.

## Ложные (проверены и отклонены)

1. `events.rs:52-53` - `GKey(code - 0x01 + 1)`/`MKey(code - 0x11 + 1)`:
   границы `0x01..=0x06`/`0x11..=0x13` не переполняют `u8`.
2. `led.rs:37` - `value >> LED_REPORT_SHIFT`: сдвиг `u8` по `u32`
   допустим, результат в ниббл.
3. `mapping.rs:69-75` - переполнение индекса 255 закрыто
   (`u8::try_from` + `checked_add`, тесты `rejects_at_index_255...`).
4. `game_mode.rs:59-70` - `payload[1..7]`: длина проверена до
   индексации (7 или 8 байт).
5. `writer.rs:224` - `step.payload[0]` для feature 8:
   `encode_backlight` всегда 1 байт, `WritePlan::new` проверяет
   round-trip.
6. `control.rs:623` - `0x01u8 << (layer - 1)`: `layer` из `1..=3`.
7. `writer.rs:535, 569` - `payload[0]` для `FEATURE_ID_BACKLIGHT`:
   планировщик гарантирует непустой payload (round-trip через
   `decode_record`).
8. `g600.rs` - `parse`: длина 154 проверяется, побайтовый decode
   отсутствует by design.

## Покрытие

- `crates/gearport-guard/src/{lib,policy,windows,apply,journal,backend}.rs`
  - прочитано целиком (942 строки).
- `crates/gearport-cli/src/cmd/guard.rs` - прочитано целиком
  (1201 строка), цитаты проверены `sed`/`grep`.
- `crates/gearport-legacy/src/*` (13 файлов) + `legacy/{mod,g600}.rs` -
  прочитано целиком (5632 строки); `session.rs` - частичное чтение
  (строки 1-440), остальное - тестовая обвязка.
- Документация: `bugs-summary.md`, `wave46-guard-bug-audit.md`,
  `specs/vendor-autoinstall-block.md` (§5, §10),
  `0.1.0-guard-vm-scenario.md`, `wave47-fix-guard-journal.md`,
  `wave47-fix-legacy-overflow.md`.

## Вывод

Зона в целом чистая: волна 47 закрыла HIGH/MED (порядок журнала,
ротация, атомарность, ошибки чтения, переполнение декодера), тесты
покрыты. Открытыми остаются 4 из 6 guard-LOW, закрываемых без ВМ
(LOW-2, LOW-3, LOW-5, LOW-6) и LOW-1, требующий чистой ВМ. Новые
находки w6-1..w6-3 - P2/P3, все покрываются тестами без живого
железа.