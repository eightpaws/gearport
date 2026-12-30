# Changelog

## Gearport 0.1.1 - 2026-12-30

Bugfix-выпуск поверх 0.1.0, без внешних изменений состава.

### Fixed
- G710: формат LED на проводе зафиксирован тестом (бит `0x08` передачается как `80`, старший ниббл; остальные биты сохраняются).
- Очистка предупреждений сборки: неиспользуемая переменная и мёртвый `status_button` в панели G710+, неиспользуемая зависимость `gearport-core` в `gearport-ui`, clippy-чисто.
- Тестовая стабильность: обертка `scripts/test-workspace.cmd` с повтором известных флаков (`gearport-flow session_manager`, `gearport-cli cmd::guard::tests`).
- Скрипты релиза: `publish-release.cmd` без принудительного тега (ошибка, если тег уже есть), `build-release.cmd` с переносимым путем `cargo-msvc.cmd`.
- Автообновление: переход `0.1.0` -> `0.1.1` без ручного MSI.

## Gearport 0.1.0 alpha - 2026-12-30

Первый релиз Gearport под собственным именем: форк открытого проекта AprilNEA (MIT/Apache-2.0), переименованный целиком.

### Added
- Полный ребрендинг: крейты и каталоги `gearport-*`, бинарники `gearport-desktop`, `gearport-agent`, `gearport-overlay`, `gearport`, `gearport-cli`, `gearport-agent-mock`; пакет `gearport`; иконки, WXS, systemd/udev/flatpak, документация, локали, тесты и скрипты.
- Версия всех компонентов и сборки - `0.1.0`; публикация MSI и SHA256SUMS через `scripts/publish-release.cmd`.
- Панель G710+ (статус, яркость 0..15, LED M, GameMode, Backup), CSV-мастер импорта, страница отключения сервисов Logitech, ресиверы с подтверждением, быстрые действия мыши, версия в окне, ресайз модели, новая иконка.
- Guard: `gearport guard vendor` (dry-run, `--confirm`, rollback, журнал), P2-`rollback_copied_files`, `remove_run_value` с честными ошибками.
- LGS CLI: `--source ghub|lgs`, конфликт источников - код 3; async-конфиг с коалесценцией записи.
- Тесты, гейты и скрипты проверки: `gate-0.1.0.cmd`, `acceptance-0.1.0.ps1`, `check-wxs-0.1.0.ps1`, `check-release-manifest.ps1`.

### Changed
- Локальная зависимость `gearport-async-hid` вендорена в workspace; внешние зависимости не переименовывались.
- Апстрим-атрибуция сохранена в `NOTICE` и лицензиях.
