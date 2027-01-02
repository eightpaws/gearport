# gate-0.1.2.md - локальный 0.1.2 тест-гейт (волна 62 / w14; скрипт переименован в w12)

Date: 2026-12-30. Worktree: D:\work\gearport-wt\w14, branch wave62/w14.
Скрипт переименован из `gate-0.1.1.cmd` волной 62 (w12); шаги и поведение
не изменились. Волна 65 переименовала скрипт в `gate-0.1.2.cmd`
(и `check-wxs-0.1.2.ps1`); команды ниже приведены под текущими именами.

## What it is

scripts/gate-0.1.2.cmd запускает cargo-тесты, обеспечивающие релизную
поверхность 0.1.2, плюс WXS-проверку инсталлятора, если
`scripts/check-wxs-0.1.2.ps1` присутствует (опционально; без файла шаг
пропускается). Полный прогон занявает более 15 минут, поэтому для
точечной проверки используйте `--only <package>`.

## Commands (каждый через D:\work\gearport\cargo-msvc.cmd)

1. `cargo test -p gearport-ipc -p gearport-agent-core -p gearport-agent`
   `-p gearport-guard -p gearport-migrate -p gearport-cli`
2. `cargo test -p gearport-desktop --lib`
3. `cargo test -p gearport-ui`
4. `powershell -NoProfile -ExecutionPolicy Bypass -File scripts\check-wxs-0.1.2.ps1`
   (пропускается при отсутствии файла)

Поведение: все шаги выполняются даже после падения; скрипт печатает
сводку PASS/FAIL/SKIP по шагам; exit 0 - все выполненные шаги прошли,
exit 1 - хотя бы один упал, exit 2 - ошибка использования. Каждый cargo
-шаг идёт в своём `cmd /c`-процессе (VsDevCmd-обёртка переполняет команду
после нескольких `call` в одной сессии). Сборки всегда идут в этот
чекаут: скрипт сам делает `cd` в свой корень репозитория (`%~dp0..`).

## Usage

    cd /d <worktree root>
    scripts\gate-0.1.2.cmd                 полный гейт
    scripts\gate-0.1.2.cmd --only PKG      тест одного пакета (проверка)
    scripts\gate-0.1.2.cmd --help          справка и список команд

## Что покрыто поверх 0.1.1

- `gearport-desktop --lib`: тесты панели G710, страницы обновлений
  (без авто-тумблера), камеры (открытие по явному действию),
  update consent;
- `gearport-agent`: тесты трей-модели с G710+;
- `gearport-ui`: паритет локалей (новые ключи `updates.later`,
  `updates.update_consent_no_auto_install`, `camera.access_note`);
- `gearport-core`: конфиг с легким `auto_install_updates` (SCHEMA 12);
- `gearport-device`/`gearport-device-registry`: детект G710+ в
  инвентаре (входит в шаг 1 через crates; при точечной проверке
  используйте `--only gearport-device`).

## Not covered here

fmt, clippy и широкий воркспейс-тир живут в `scripts/ci-check.cmd`;
этот файл - только 0.1.2 тест-гейт. macOS/Linux-тиры вне зоны
ответственности (Windows-хост).