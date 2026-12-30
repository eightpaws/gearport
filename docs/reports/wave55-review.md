# Волна 55: аудит состояния и открытых пунктов

Дата: 30.12.2026, ~07:10 MSK. Worktree `D:\work\gearport-wt\w16`, ветка
`wave55/audit`. Аудит только чтение: код не менялся, сборка не
запускалась. Метод: `git`/`grep` по `develop` и всем веткам
`wave55/*`, отчётам `docs/reports/team-72h/`, `docs/help/`,
`docs/reports/wave54-review.md` и плану
`C:\Users\Greensneak\Documents\Gearport\plan-0.1.1.md`.

## 1. Базовое состояние волны

`develop` в ходе аудита двигался дважды: сначала `b337a4bc`
(merge wave54), затем `e4ea44a6` (merge `wave55/rename`) и
`66b0136f` (merge `wave55/ui-resize`). Срез ниже - на момент
написания отчёта, `develop = 66b0136f`.

| Ветка | HEAD | Коммиты сверх базы | Состояние |
|---|---|---|---|
| `wave55/rename` | `4e96e0c0` | влит в `develop` (`e4ea44a6`) | готов (P0-1) |
| `wave55/ui-resize` | `27c4a19b` | влит в `develop` (`66b0136f`) | готов (P0-3) |
| `wave55/ui-version` | `b337a4bc` | 0 | не начат (P0-2) |
| `wave55/g710-controls` | `b337a4bc` | 0 | не начат (P0-5) |
| `wave55/import-commit` | `b337a4bc` | 0 | не начат (P0-4) |
| `wave55/guard-gui` | `b337a4bc` | 0 | не начат (P0-6) |
| `wave55/receivers-actions` | `b337a4bc` | 0 | не начат (P0-7) |
| `wave55/config-async` | `b337a4bc` | 0 | не начат (P0-8) |
| `wave55/scripts` | `b337a4bc` | 0 | не начат (P1-13, W6) |
| `wave55/lgs` | `b337a4bc` | 0 | не начат (P1-11, W7) |
| `wave55/mouse-buttons` | `b337a4bc` | 0 | не начат (P1-10, W8) |
| `wave55/icon` | `b337a4bc` | 0 | не начат (P1-12, W14; лог w14 показывает работу) |
| `wave55/acceptance` | `b337a4bc` | 0 | не начат (W12) |
| `wave55/docs` | `b337a4bc` | 0 | не начат (W13) |
| `wave55/audit` | `b337a4bc` | 0 | этот отчёт |

Из 16 задач волны 55 влита 2 (rename, ui-resize). 14 веток на базе
`b337a4bc` без единого коммита; `git status` в каждом worktree чистый
(единственное исключение - untracked `.hermes-tmp.M4KGYU` в
`w3/crates/openlogi-agent-core/src/`, не трогать). Логи сессий
`scratch/wave55/w*.log` пишутся до ~06:58 MSK: потоки в работе.

## 2. P0 по плану 0.1.1: статус

1. **Имена Gearport** - ГОТОВ, влит (`4e96e0c0`): MSI
   (`packaging/windows/OpenLogi.wxs`), `build.rs` трёх бинарников,
   `services/ipc/launch.rs`. Осталось: проверка на ПК владельца
   (нет `OpenLogi.exe`/`openlogi-agent.exe` в диспетчере, ярлык,
   `Gearport 0.1.0` в выводе CLI).

2. **Версия внизу справа** - НЕ НАЧАТ. `wave55/ui-version` пуст;
   `CARGO_PKG_VERSION` в `openlogi-desktop` используется только в
   `platform/updater.rs:162` и `platform/registration/macos.rs:109`,
   строки статуса версии нет.

3. **Ресайз и полноэкранный режим** - ГОТОВ, влит (`27c4a19b`,
   `features/mouse/view` - «responsive mouse view on resize and
   maximize»). Осталось: проверка на ПК владельца (максимизированное
   окно, ручной ресайз).

4. **Живой импорт из мастера** - НЕ НАЧАТ. Бэкенд готов:
   `MigrateRequest::Commit` в `crates/openlogi-ipc/src/ipc.rs:1366-1370`
   (v50, строка 209), агент
   `crates/openlogi-agent/src/server.rs:605`, ядро
   `crates/openlogi-agent-core/src/migrate.rs:321`. Но
   `windows/import_wizard.rs` `Commit` не вызывает (единственное
   вхождение - комментарий `:623` про inline-редактор). W3 не начат.

5. **G710+: реальные элементы управления** - НЕ НАЧАТ.
   `features/g710/panel.rs` - фиксированные значения:
   `Backlight` `0x08` (`:123-125`), `GameMode` (`:133`), `Leds`
   `0x0f` (`:143`), `confirm: true` (`:126,135,144`). Подписи
   захардкожены по-английски (`send_button("g710-backup", "Backup",
   ...)` `:148`). Кнопка Rollback шлёт `G710Request::Backup`
   (`:149`) - это не откат, а повторный бэкап; баг для W1. В
   `openlogi-ui/locales/*.toml` (24 файла) ключей `g710` НЕТ
   (0 вхождений в `en.toml`/`ru.toml`); `panel.rs` `tr!` не
   использует. W1 не начат.

6. **Отключение/возврат вендоров из GUI** - НЕ НАЧАТ. `GuardRequest`
   в `openlogi-ipc/src/ipc.rs` отсутствует; `windows/settings/`
   без `vendor_disable.rs`; `cmd/guard.rs` (CLI) не подключает
   `vendor_process` (вхождение `vendor` - только ссылка на спеку в
   шапке `:3`). Бэкенд `crates/gearport-guard/src/vendor_process.rs`
   существует (волна 54, `3e4a84e6`) и переиспользуем. W4/W15 не
   начаты.

7. **Ресиверы: действия в GUI** - НЕ НАЧАТ. `windows/settings/receivers.rs`:
   метки состояний захардкожены (`"Free"`/`"Connected"`/`"Occupied"`,
   `:89-91`, тесты `:215-241`); `tr!` используется только для
   `receivers.unpair` (`:132`). Кнопки подключения нет. В
   `locales/*.toml` секция `[receivers]` есть (`en.toml:948`,
   `ru.toml:948`), но ключей состояний слота (`free`/`occupied`/
   `connected`) нет - `empty_slot` есть, но `receivers.rs` его не
   использует. W9 не начат.

8. **Конфигурация и производительность** - НЕ НАЧАТ.
   `state/config.rs` (219 строк): `persist` (`:130`) синхронный,
   фонового воркера/дебаунса нет; `CARGO_PKG_VERSION`-стейтменты не
   связаны. `docs/reports/perf-0.1.x.md` отсутствует - перф-бюджеты
   на ПК владельца не зафиксированы (GEARPORT_PERF уже в волне 54,
   `86222020`, но замеров нет). W5 не начат.

9. **Живые проверки и багфиксы** - дневной блок владельца, не
   начат (по плану: утро-день 30.12).

## 3. P1 по плану 0.1.1: статус

10. **Экран кнопок мыши как в G HUB** (W8) - не начат; `features/
    mouse/` (11 модулей) и `features/binding_editor/` существуют,
    но отдельной схемы кнопок с выбором действий нет.

11. **LGS-конвертация и конфликт источников** (W7) - частично
    покрыто кодом волны 53/54, волна 55 не трогала: `lgs_plan.rs`
    (LGS -> MigrationPlan), `detect.rs:53,74` (`conflict_ghub_lgs`),
    предупреждение `main.rs:278-280` («CONFLICT: G HUB and LGS are
    both present»). `convert.rs` LGS-специфики не содержит
    (0 вхождений), но потребляет `MigrationPlan` - проверить живьём
    и при необходимости добавить тесты на конфликт.

12. **Иконка 32px** (W14) - не начат как коммит; лог w14 активен
    (рендер 16/24/32 px, `probe_small.py`). `design/icon/gearport/`
    уже содержит `gearport.ico` и `-tray*` png (волна 54,
    `f580815c`).

13. **`publish-release.cmd --no-push` и релиз 0.1.1** (W6, W12, W13)
    - не начаты: `scripts/publish-release.cmd:28` парсит только
    `%1` (`if "%~1"=="--no-push"`), без `GEARPORT_NO_PUSH`, дефолт
    - пуш (`:57-59`); `scripts/acceptance-0.1.1.ps1` отсутствует;
    в `CHANGELOG.md` нет секции `0.1.1` (есть `0.1.0 alpha` и
    `[Unreleased]`); `docs/help/user-guide-0.1.md` покрывает 0.1.0.

## 4. Проверка тире в новых документах

`grep -P "\x{2014}"`:
- `docs/reports/team-72h/*.md` - 0 совпадений (чисто).
- `docs/help/user-guide-0.1.md` - 0.
- `docs/reports/wave54-review.md` - 0.
- `CHANGELOG.md` - 5 совпадений, но все в старых исторических
  записях (строки ~1024, 1025, 1122, 1147, 1192 - до 0.1.0,
  апстрим-история), не в новом контенте. Новые документы волн 54/55
  тире-дефисов не нарушают.

## 5. Открытые пункты (свод)

Для 0.1.1 осталось закрыть:
- P0-2: версия внизу справа (`wave55/ui-version`,
  `openlogi-desktop` - строка статуса).
- P0-4: `MigrateRequest::Commit` в `import_wizard.rs` (W3).
- P0-5: G710 панель + i18n 24 локали (W1; `features/g710/panel.rs`,
  `locales/*.toml`).
- P0-6: GuardRequest + GUI вендоров (W15; `ipc.rs`, `agent/src/
  server.rs`, `windows/settings/vendor_disable.rs`).
- P0-7: ресиверы - действия + i18n (W9; `windows/settings/receivers.rs`).
- P0-8: async persist(`state/config.rs`, W5) + перф-замер
  (`docs/reports/perf-0.1.x.md` - отсутствует).
- P1: W7 (тесты LGS/конфликт), W8 (экран кнопок), W14 (иконка),
  W6 (`publish-release.cmd`), W12 (acceptance-скрипт), W13
  (CHANGELOG 0.1.1, user guide), W16 (этот отчёт).
- Живые проверки владельца: G710+, мышь, импорт/откат, ресиверы,
  автообновление 0.1.0 -> 0.1.1.

## 6. Риски

1. **Окно сжимается.** 14 из 16 задач без коммита через ~15 минут
   после старта волны; до дневного блока владельца остаётся мало
   времени. Приоритет - P0-4/5/6/7 (это блоферы приёмки).
2. **Параллельные мержи в `develop`.** За время аудита
   `develop` менялся дважды; при мерже W1/W3/W5/W15 возможен
   конфликт
   в `ipc.rs` (версия протокола) и `panel.rs`/`receivers.rs`.
   Мержить по одной ветке, с `cargo test -p openlogi-ipc --test
   wire_format` после каждого `ipc.rs`-мержа.
3. **Баг отката в панели G710** (`panel.rs:149`): Rollback шлёт
   `Backup`; W1 должен заменить на явный запрос отката или пометить
   кнопку честно.
4. **Версия протокола.** Бэкенд `Commit` уже в v50 (`ipc.rs:209,
   212`); W15 (`GuardRequest`) обязан дописать строку `/// vN:` и
   не ломать append-only (правило `crates/openlogi-ipc/AGENTS.md`).
5. **`publish-release.cmd` опасен**: без `GEARPORT_NO_PUSH` и с
   дефолтным пушем запуск из git-bash может у уйти в `git push
   origin HEAD:develop` до готовности (известный инцидент W6).
6. **Нет приёмочных артефактов**: `acceptance-0.1.1.ps1` и
   `perf-0.1.x.md` не созданы - без них критерий готовности 0.1.1
   нечем проверить.

## 7. Итог

- Влито в `develop`: `wave55/rename` (P0-1), `wave55/ui-resize`
  (P0-3) - живая проверка на ПК владельца остаётся.
- Не начато: 14 задач волны 55 (см. таблицы выше), P0-4..P0-8 и
  все P1, кроме частично покрытого LGS-бэкенда.
- Тире в новых документах не обнаружено (в `CHANGELOG.md` только
  унаследованные записи до 0.1.0).
- Критерий B (гейт тестов) этим отчётом не выполнялся - аудит
  только чтение; для зелёного гейта нужен прогон `cargo-msvc.cmd`.

(Отчёт подготовлен потоком `wave55/audit` (review-cloud2), код не
менялся.)