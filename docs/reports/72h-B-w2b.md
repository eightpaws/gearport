# 72h-B · W2b — волна 23: README-GEARPORT.md по ревью и текущему состоянию

Ветка: `wave23/w2`, worktree `D:\work\gearport-wt\w2`. Дата: 28.12.2026.
База: `2c41568d` (merge wave22: wave22/w9).

Примечание: этот файл заменяет прежний отчёт `72h-B-w2b.md`
(WP0.1: пути и идентификаторы, ветка `wave3/w2`, `ada25b1f`);
прежняя версия сохранена в истории git.

## Зона

`README-GEARPORT.md`, `docs/reports/72h-B-w2b.md`. Код не менялся; файлы
вне зоны не тронуты; секреты не выводились.

## Что сделано

`README-GEARPORT.md` обновлён по ревью (`acceptance.md`, `72h-итог`,
`wave21-review`, отчёты волн 19-22) и фактическому состоянию кода:

1. **Команды `gearport`** - разделы `devices`, `migrate`, `receiver`
   сверены с `crates/openlogi-cli/src/cmd/`: добавлены `--include-private` /
   `--redact-serial` (взаимное исключение), `plan --source ghub|lgs`
   (одиночный источник), `apply` (появился в волне 10, код 2/4/5/6),
   обязательный `--dry-run` у `pair`/`unpair`, спека
   `receiver-pairing-protocol.md`. В таблицу `diag` добавлена подкоманда
   `legacy` (декод `records.json` через продакшен-декодеры `gearport-legacy`,
   волна 20, `c0de5825` + `6f91fdf4`).
2. **Карта кода** - ссылка обновлена до v7 (28.12.2026), в списке
   отчётов исправлено: `72h-итог` покрывает волны 1-21 (не 1-17),
   `wave22-review` не существует - волна 22 фиксируется в `72h-*.md`.
3. **Ограничения** - переписаны под факт на текущем HEAD: статус
   `openlogi.exe` в `packaging/windows/OpenLogi.wxs` (подтверждено
   `acceptance.md` §5), отсутствие `verify`/`rollback` в CLI (контрактный
   двойник `tools/sandbox_apply.py`), `list` печатает серийник открыто
   (`72h-H-w8`), `gearport-guard` - без записи в реальный реестр, свежие
   измерения гейтов (см. ниже) вместо устаревших чисел волн 16-17.
4. **Что нового (волны 19-22)** - добавлен раздел: `gearport-guard` (WP20,
   `52f40634`) с открытыми Medium из `wave20-review`; камера/аудио
   (`openlogi-camera`, `camera_audio`-секция, `gearport camera` /
   `snapshot`, маскировка `ENDPOINT_PRIVATE_FIELDS` под `SerialPolicy`);
   `diag legacy`; волна 22 (фикс stack overflow `openlogi-desktop.exe`
   `f7e08293`, e2e-миграция на реальном LGS-плане RC=0, `2ceb6043`,
   дочищены `gearport-migrate` и `cmd/receiver.rs` в `bbedf57b`).
5. **Сборка** - уточнено поведение обёртки: файл, закоммиченный в
   репозиторий, содержит `cd /d D:\work\gearport`; фактический файл по
   этому пути на этой машине - без этой строки (отличается от
   `HEAD:cargo-msvc.cmd`), поэтому сборка идёт из каталога вызова.
   Добавлена comando сверки `locate-project --workspace` (проверено:
   возвращает `D:\work\gearport-wt\w2\Cargo.toml`).

## Чем проверено (свежие прогоны, 28.12.2026, `2c41568d`)

Инструменты: только `D:\work\gearport\cargo-msvc.cmd`, из каталога
`w2` (обёртка не задаёт каталог - сборка из этого worktree).

| Команда | Результат |
|---|---|
| `build -p openlogi-cli --bin gearport` | EXIT 0, `Finished dev profile ... in 4.96s` |
| `target/debug/gearport.exe --version` | `openlogi 0.9.0` |
| `gearport.exe --help` | 12 команд + `help`: api, list, devices, backlight, snapshot, camera, assets, diag, fixture, light, migrate, receiver |
| `gearport.exe diag --help` | `legacy` присутствует в списке подкоманд |
| `gearport.exe devices --json` | RC=0; `camera_audio`-секция на месте (Logi C310, контролы UVC) |
| `gearport.exe receiver slots --json` | RC=0; приёмник USB Receiver (c547) - `slot read failed` (не спаренный/Lightspeed-слот не читается), пустой инвентарь; поведение задокументировано как есть |
| `gearport.exe migrate detect --json` | RC=0; G HUB `settings.db` 90112 B, present=true |
| `gearport.exe diag legacy --fixture fixtures/raw-hid/g710-001/records.json` | RC=0; `summary: 19 steps, all decoded and matched` |
| `fmt --all -- --check` | EXIT 1: 33 блока (gearport-guard 13, gearport-legacy 9, gearport-qa 7, openlogi-desktop 2, openlogi-core 1, openlogi-camera 1) - красный, как в `acceptance.md` §3 (там 111; волна 22 сократила) |
| `clippy -p gearport-migrate -p openlogi-device --all-targets -- -D warnings` | EXIT 0 (в волне 22 дочищены) |
| `clippy -p openlogi-cli --lib -- -D warnings` | EXIT 101: 3 ошибки `expect()` в `cmd/devices.rs:154,161,168` (вне зоны волн, как и в `72h-D-w3b`) |

Замечание: `receiver slots` и `devices` - живое железо этого ПК;
`devices` прочитано, `slots` вернул ошибку чтения слотов приёмника
(c547), RC при этом 0 - найдено и отмечено, не чинилось (код не менялся).

## Откат

`git revert <коммит волны>` (затрагивает `README-GEARPORT.md` и этот
отчёт).