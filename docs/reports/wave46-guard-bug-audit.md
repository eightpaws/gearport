# Wave 46 — Аудит багов: `gearport-guard` + `gearport-cli cmd/guard`

Дата: 2026-12-29. Ветка: `wave46/w2`, worktree `D:\work\gearport-wt\w2`.
Область: `crates/gearport-guard/{lib,windows,apply,journal,policy,backend}.rs`,
вызов из `crates/gearport-cli/src/cmd/guard.rs`. Контракт — `docs/specs/vendor-autoinstall-block.md`.
Сырые тесты крейтов зелёные (17/17, 13/13) — ниже найдено то, что тесты не ловят.

Формат: severity · файл:строка · суть · воспроизведение.

## HIGH-1. `apply` выбрасывает частичный журнал при потере на середине политики

- `crates/gearport-cli/src/cmd/guard.rs:253-254`
- Суть: `apply_policy` возвращает `Err(ApplyError { error, journal })`, где `journal` —
  честный журнал уже сделанных шагов (спека §9.4: «без журнала откат невозможен»).
  CLI делает `.map_err(|error| anyhow!("применение прервано: {error}"))` —
  поле `.journal` теряется и на диск не пишется, и пользователю не показывается.
  Реестр при этом уже изменён частично, а откат стал невозможен.
- Воспроизведение: `gearport guard apply --confirm`, где `set` падает на середине
  (например, GPO или ACL на `HKLM\...\DeviceInstall\Restrictions`; либо уже
  существующее `DenyDeviceIDs` типа `REG_MULTI_SZ` — `get_value::<u32>` на нём
  даёт не-NotFound ошибку, windows.rs:114). Команда падает, часть значений записана,
  журнала нет.

## HIGH-2. Журнал пишется ПОСЛЕ изменения реестра; сбой записи = необкатываемые изменения

- `crates/gearport-cli/src/cmd/guard.rs:253-264`
- Суть: порядок «`apply_policy` (пишет реестр) → `write_journal`». Если `write_journal`
  падает (оба кандидата `%PROGRAMDATA%` и `%LOCALAPPDATA%` недоступны для записи —
  locked-down машина, read-only профиль, UAC-ограничения), команда возвращает Err,
  но реестр УЖЕ переписан, и журнала на диске нет. Прямое нарушение §9.4
  «без снимка изменения не применяются» — наоборот: изменения применены без снимка.
- Воспроизведение: `gearport guard apply --confirm` на машине, куда запись в
  `%PROGRAMDATA%` и `%LOCALAPPDATA%` запрещена → ошибка «не удалось сохранить журнал
  ни в один каталог», при этом `ExcludeWUDriversInQualityUpdate` и др. уже записаны.

## MED-1. `rollback` выбирает первый СУЩЕСТВУЮЩИЙ кандидат, а не самый свежий

- `crates/gearport-cli/src/cmd/guard.rs:292-295` + `144-153`
- Суть: `write_journal` всегда пробует `%PROGRAMDATA%` первым; `rollback` без
  `--journal` берёт `journal_candidates().find(|c| c.exists())` — снова `%PROGRAMDATA%`.
  Сценарий: (1) `apply --confirm` под админом → журнал в `%PROGRAMDATA%\Gearport`;
  (2) позже `apply --confirm` под обычным пользователем (PROGRAMDATA не пишется) →
  новый журнал в `%LOCALAPPDATA%`. Оба файла на диске; `rollback` молча берёт
  СТАРЫЙ из ProgramData → откатывает не тот снимок, «EXACT» (§9.3) сломан.
  `created_unix` в журнале есть, но для выбора не используется.
- Воспроизведение: два `apply` с разных прав (см. выше) → `rollback` без `--journal`
  восстанавливает значения из первого прогона, а не из второго.

## MED-2. Повторный `apply` перезаписывает единственный журнал — изначальный снимок теряется

- `crates/gearport-guard/src/journal.rs:20-25`, `crates/gearport-cli/src/cmd/guard.rs:28,386`
- Суть: журнал — один файл `guard-journal.json`, `std::fs::write` перезаписывает
  его целиком, без ротации/апенда. Второй `apply --confirm` (ретрай после частичного
  сбоя из HIGH-1, или с другим `--deny`) фиксирует `previous` = значения, записанные
  ПЕРВЫМ прогоном. Последующий `rollback` возвращает не исходное состояние системы,
  а промежуточное — «EXACT-возврат» к снимку шага 1 (§10.5) недостижим.
- Воспроизведение: чистый реестр → `apply --confirm` (журнал: `previous=None` для
  всех ключей) → второй `apply --confirm` (журнал: `previous=Some(1)`) →
  `rollback --confirm` → значения equal 1, а не удалены; оригинальное «не было»
  потеряно безвозвратно.

## MED-3. Журнал пишется неатомарно — краш в момент записи делает откат невозможен

- `crates/gearport-cli/src/cmd/guard.rs:386`
- Суть: `std::fs::write` в финальный путь без «temp + rename». Обрыв записи
  (краш, влажный выключил машина во время `apply`) → обрезанный JSON → `load`
  падает «журнал … повреждён» → откатиться нечем; в связке с HIGH-1/2
  изменения уже в реестре.
- Воспроизведение: прервать процесс `guard apply --confirm` сразу после вывода
  «применение…» и до конца записи файла (или записать журнал на полный диск) →
  `rollback --confirm` отказывает.

## MED-4. `status`/dry-run `apply` глотают ошибки чтения бэкенда как «нет»

- `crates/gearport-cli/src/cmd/guard.rs:207, 234`
- Суть: `backend.get(&value.key, &value.name).ok().flatten()`. Это расходится с
  собственной политикой крейта: `windows.rs:61-66` прямо разделяет «не было»
  (`NotFound`) и отка (например, `PermissionDenied`). В `status` и в «перед»
  `apply` любая ошибка чтения показывается как «текущее: нет» — пользователь видит
  недостоверную картину (и не видит, что `--confirm` затем упадёт).
- Воспроизведение: `gearport guard status` под учёткой без прав на чтение
  соответствующих ключей (или на доменной машине с GPO-ограничением) →
  «текущее: нет» для всех записей.

## LOW-1. `DenyDeviceIDs` пишется как `REG_DWORD`, а Windows GPO ждёт `REG_MULTI_SZ`

- `crates/gearport-guard/src/policy.rs:53-67`, `crates/gearport-guard/src/windows.rs:126`
- Суть: спека §5 фиксирует `DenyDeviceIDs /t REG_DWORD /d 1`, код ей следует
  (DWORD=1 в `Restrictions` + каждый HWID отдельным DWORD-значением в подразделе).
  Реальный GPO-механизм Windows — `REG_MULTI_SZ`-значение `DenyDeviceIDs` под
  `Restrictions`; DWORD-значение и подраздел ОС, вероятно, проигнорирует →
  «блокировка» сработает в пустоту (тихий no-op). Спека сама требует проверки
  на чистой ВМ (§10) — до этого момента канал §5 считается непроверенным.
- Воспроизведение: чистая ВМ, `apply --confirm`, `pnputil`/установка по чужому
  HWID — механиз `DenyDeviceIDs` не срабатывает (требует подтверждения на ВМ).

## LOW-2. `DenyDeviceIDsRetroactive=1` пишется даже при пустом списке `--deny`

- `crates/gearport-guard/src/policy.rs:44-50`
- Суть: три базовых значения (включая `Restrictions`/`DenyDeviceIDsRetroactive`)
  добавляются безусловно; `--deny` без аргументов всё равно создаёт ветку
  `Restrictions` и пишет в неё `DenyDeviceIDsRetroactive=1` — побочное влияние
  на машину, хотя пользователь не просил блокировку по HWID.
- Воспроизведение: `gearport guard apply --confirm` (без `--deny`) →
  в реестре появляется `HKLM\...\DeviceInstall\Restrictions` с
  `DenyDeviceIDsRetroactive=1`.

## LOW-3. `blocked_ids` не ловит `HDAUDIO\...\VEN_046D` и другие формы HWID Logitech

- `crates/gearport-guard/src/policy.rs:82-91`
- Суть: проверка — подстрока `VID_046D` в верхнем регистре. Значения вида
  `HDAUDIO\FUNC_01&VEN_046D&DEV_...` (аудио-интерфейсы Logitech) проходят
  валидацию и попадут в `DenyDeviceIDs` → риск сломать железо, что спека §5 п.1
  («и его интерфейсы») запрещает.
- Воспроизведение: `gearport guard apply --deny "HDAUDIO\FUNC_01&VEN_046D&DEV_10ED"`
  — принимается (`build_policy` без ошибки).

## LOW-4. Нет взаимного исключения между процессами: гонки `apply`/`rollback` и безlocks-запись

- `crates/gearport-cli/src/cmd/guard.rs` (весь модуль), `crates/gearport-guard/src/windows.rs:99-140`
- Суть: обе `guard`-команды не берут лок; `apply` читает `previous` (`get`),
  затем пишет (`set`) — без атомарности; два параллельных `apply`/`rollback`
  чередуют записи, а `write_journal` (неатомарный, см. MED-3) может быть прочитан
  `rollback` в полусостоянии. Плюс `rollback` не удаляет/не помечает журнал после
  успеха (`cmd/guard.rs:327-348`) — устаревший журнал переиспользуется
  последующими `rollback` без `--journal` и затирает чужие (в пределах allowlist)
  значения.
- Воспроизведение: два терминала: `apply --confirm` в одном, `rollback --confirm`
  в другом на тех же ключах → значения в реестре и журнал расходятся.

## LOW-5. Вывод `rollback` врёт про `target`

- `crates/gearport-cli/src/cmd/guard.rs:310-316, 331-340`
- Суть: `EntryView { target: 1, ... }` — жёстко «1» в dry-run и в «после»
  `rollback`, хотя фактическая цель отката — `entry.previous`. Текст/JSON-отчёт
  вводит в заблуждение ( COSMETIC).
- Воспроизведение: `gearport guard rollback` (dry-run) при `previous=Some(0)` →
  строка «… = 1 (текущее: 0)».

##LOW-6. `setValueError.name` пуст при отказе по префиксу пути

- `crates/gearport-guard/src/windows.rs:81-86`
- Суть: `policy_subpath` создаёт `SetValueError { name: String::new() }` —
  потребители (`Display` в `SetValueError`, backend.rs:29) печатают `key\: ` с
  пустым именем. КОСМЕТИКА.
- Воспроизведение: любой путь не-HKLM → сообщение «…\: политика решает только…».

## Что НЕ сломано (проверено)

- Валидация `version` в `JournalFile::load` — EXACT-сравнение с `JOURNAL_VERSION`,
  чужие версии отклоняются (тест `journal_load_rejects_a_foreign_version`).
- `blocked_ids` — регистронезависим, `USB\VID_046D&PID_...` отклоняется.
- Паники: в аудируемом коде нет `unwrap`/`expect` на данных хоста; `display()` и
  `unwrap_or_default()` безопасны.
- `winreg`-ошибки: `io::Error::from_raw_os_error(2)` → `ErrorKind::NotFound`,
  `is_missing` (windows.rs:64-66) корректно разделяет «нет» и «отказ».
- `remove_result` (windows.rs:91-97): `NotFound` → `Ok(())` — идемпотентный
  откат работает.
- Дубликаты HWID в `--deny`: `HashSet` в allowlist дедуплицирует; `apply_policy`
  с дублями отрабатывает корректно (порядок отката в обратном порядке съедает
  дубль).

## Приоритет фикса

1. HIGH-1 + HIGH-2 (один фикс: журнал ПИСАТЬСЯ ДО применения и НЕ теряаться
   при сбое; `ApplyError.journal` — на диск/в вывод).
2. MED-1/MED-2 (единый журнал с ротацией или выборка по `created_unix`;
   апенд/версионирование).
3. MED-3 (temp+rename), MED-4 (не глотать ошибки чтения).
4. LOW-1 — проверить на чистой ВМ (§10) до следующего релиза.