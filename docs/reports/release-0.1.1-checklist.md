# Чек-лист релиза 0.1.1 (Windows, оператор)

Дата: 2026-12-30. Ветка: `develop` (форк `eightpaws/gearport`), версия
`0.1.1` в `Cargo.toml` (`[workspace.package]`, строка 49; bump - волна
58, w7). Релиз публикуется скриптом `scripts\publish-release.cmd`; тег
`v0.1.1` создаёт скрипт и пушит вместе с `develop` и GitHub-релизом
(см. `CHANGELOG.md`, секция `[0.1.1]`, Notes).

Порядок: разделы 1-7 выполняются до публикации; раздел 8 - после
публикации и приёмки; раздел 9 - публикация. Все команды - из
`D:\work\gearport` (основное дерево, ветка `develop`), если не
сказано иное.

## 0. Предусловия

- Дерево чистое: `git status --short` - пустой вывод.
- Ветка: `git rev-parse --abbrev-ref HEAD` -> `develop`.
- Версия: `git grep -n "^version" -- Cargo.toml` ->
  `49:version = "0.1.1"`.
- Все ветки волны 58 смержены: `git log --oneline -5 develop`.
- Инструменты доступны: `D:\work\gearport\cargo-msvc.cmd` (VsDevCmd +
  `stable-x86_64-pc-windows-msvc`), WiX v6 (`D:\work\tools\wix\wix.exe`
  или `wix` в PATH), `gh` (авторизован на `eightpaws/gearport`).
- На ПК владельца установлен 0.1.0 - переход на 0.1.1 выполняется
  через автообновление (раздел 8); для машины с 0.9.x - только ручная
  установка (раздел 5).

## 1. Сверка версии

    git rev-parse --abbrev-ref HEAD
    git status --short
    git grep -n "^version" -- Cargo.toml
    git log -1 --oneline

Ожидание: `develop`, пусто, `49:version = "0.1.1"`, релизный коммит.

## 2. Гейт (тесты)

    scripts\gate-0.1.1.cmd

Что внутри (скрипт унаследован от `wave56/gate-script`, переименован
под 0.1.1 - волна 58, w8):
`cargo-msvc.cmd test` для `gearport-ipc gearport-agent-core gearport-agent
gearport-guard gearport-migrate gearport-cli`; затем `gearport-desktop
--lib`; затем `gearport-ui`; затем `scripts\check-wxs-0.1.1.ps1` (если
файл есть). Каждый шаг в своём `cmd /c` ребёнке (перезапуск VsDevCmd в
одном сеансе переполняет командную строку). Полный прогон > 15 минут;
для быстрой проверки - `scripts\gate-0.1.1.cmd --only <пакет>`.

Ожидание: код 0 (все шаги PASS). Код 1 - упавший шаг, релиз НЕ публикуем.

## 3. Сборка без публикации

    set "GEARPORT_PROFILE=dev"
    scripts\publish-release.cmd --no-push

Что делает (`scripts\publish-release.cmd`, `scripts\build-release.cmd`,
`scripts\package-msi.cmd`):

- `[1/5]` `cargo-msvc.cmd build --release -p gearport-cli
  -p gearport-desktop -p gearport-agent`; стейджинг в `dist\`
  (`gearport.exe`, `gearport-desktop.exe`, `gearport-agent.exe`);
  смоук: `gearport-desktop.exe` живёт 8 секунд под `GEARPORT_PROFILE=dev`
  из изолированной копии (`%TEMP%\gearport-smoke`), иначе ОТКАЗ;
  `dist\MANIFEST.txt` (version, commit, branch, toolchain; без путей
  хоста/чекаута). Смоуку нужен незапущенный `gearport-desktop.exe`
  (проверка `tasklist` внутри скрипта).
- Отдельная сборка `gearport-overlay` (`cargo-msvc.cmd build --release
  -p gearport-overlay --bin gearport-overlay`), копия в
  `dist\gearport-overlay.exe`.
- `[2/5]` MSI: `dist\gearport-0.1.1-windows-x86_64.msi` + `dist\SHA256SUMS`.
- `[3/5]` локальный тег `v0.1.1`. Если тег `v0.1.1` уже существует
  локально или на `origin`, скрипт печатает ошибку и выходит с кодом 1
  (волна 58, w1): сначала освободить имя тега (раздел 9).
- Ничего не пушится (по умолчанию и с `--no-push`).

Запускать из основного дерева на `develop`: скрипт пушит `HEAD:develop`
и требует чистое дерево; из волнового ворктри запуск запрещён.

`GEARPORT_PROFILE=dev` в внешней оболочке на содержимое сборки не
влияет (скрипт сам ставит dev-профиль только для смоука), но в
чек-листе оставлен по условию задачи.

## 4. Проверка dist: имя, версия, SHA

    dir dist
    type dist\MANIFEST.txt
    type dist\SHA256SUMS
    certutil -hashfile dist\gearport-0.1.1-windows-x86_64.msi SHA256
    git check-ignore dist && echo dist-ignored

Ожидание:

- `dist\gearport-0.1.1-windows-x86_64.msi` - имя содержит версию 0.1.1;
- `dist\MANIFEST.txt`: `version:   0.1.1`, `commit:`/`branch:` -
  значения без абсолютных путей хоста/чекаута;
- `dist\SHA256SUMS`: ровно одна строка `<sha256>  gearport-0.1.1-windows-x86_64.msi`
  (нижний регистр, два пробела);
- `certutil`-хэш совпадает с `SHA256SUMS` (независимый пересчёт:
  `powershell Get-FileHash -Algorithm SHA256`);
- `dist` игнорируется git (`/dist/` в `.gitignore`).

## 5. Тихая установка

    msiexec /i "%CD%\dist\gearport-0.1.1-windows-x86_64.msi" /qb

(`/qn` - вовсе без окна; `/L*V msi.log` - лог.) Per-user, админ-прав не
нужно. `MajorUpgrade` в `packaging\windows\Gearport.wxs` с
`AllowDowngrades="yes"` покрывает установку поверх любой установленной
версии (0.1.0, 0.9.x). Установщик сам закрывает запущенные
`Gearport.exe`, `gearport-agent.exe`, `gearport-overlay.exe`
(`CloseApplication` в WXS); перед установкой старый инстанс лучше
закрыть вручную.

Ожидание: RC = 0.

## 6. Проверка после установки

- Каталог: `dir "%LOCALAPPDATA%\Programs\Gearport"` -> `Gearport.exe`,
  `gearport-agent.exe`, `gearport-overlay.exe`, `bin\gearport.exe`.
- CLI: `"%LOCALAPPDATA%\Programs\Gearport\bin\gearport.exe" --version`
  -> `Gearport 0.1.1` (имя `Gearport` и версия из `Cargo.toml`).
- Автозапуск: `reg query "HKCU\Software\Microsoft\Windows\CurrentVersion\Run" /v GearportAgent`
  -> путь к `gearport-agent.exe` (значение создаёт агент при первом
  запуске; имя значения историческое - `GearportAgent`).
- Ярлык Пуск: `Gearport` -> `[INSTALLFOLDER]Gearport.exe`
  (`MainExecutable`/shortcut в WXS).
- Автоприёмка:

        powershell -ExecutionPolicy Bypass -File scripts\acceptance-0.1.1.ps1

  Проверяет: каталог установки; `gearport --version` содержит 0.1.1
  (`-Version 0.1.1` по умолчанию); до теста не запущен процесс
  приложения; запуск с `GEARPORT_PERF=1` и маркер `first_frame`
  (`%TEMP%\gearport-perf-desktop.log`); бюджеты: `first_frame` <= 3000
  мс, RAM <= 150 МБ, CPU в простое <= 1% (переопределяются
  `-StartBudgetMs`, `-RamBudgetMB`, `-CpuIdleBudgetPct`); отчёт в файл -
  `-OutFile`. Код 0 - всё прошло; 1 - есть FAIL; 2 - ошибка среды.

## 7. Живые пункты приёмки (железо)

- Ресайз: модель мыши масштабируется при изменении размера окна и на
  весь экран.
- Версия в углу: `v0.1.1` в правом нижнем углу каждого кадра.
- G710 (`046d:c24d`): `gearport g710 status`; `gearport g710 game-mode
  --yes`; `gearport g710 backlight --yes` (яркость 0..15, подтверждение
  и бэкап); `gearport g710 leds --yes`; `gearport g710 profile`;
  `gearport g710 remap ... --yes` (писатели требуют `--yes`);
  откат - backup/`--rollback`. В GUI: панель G710 в карточке устройства
  (статус, подсветка, игровой режим, M-светодиоды, бэкап).
- Ресиверы: `gearport receiver slots`; `gearport receiver pair`
  (печать пакетов без записи); `gearport receiver unpair`;
  `gearport receiver heal`. GUI: подключения/отвязка слотов.
- Импорт: `gearport migrate detect`; `gearport migrate plan`;
  `gearport migrate apply` (песочница, рабочие конфиги не трогаются);
  `gearport migrate verify`; `gearport migrate rollback`. В GUI-мастере:
  песочница -> Коммит в рабочий конфиг после явного подтверждения.
- Guard dry-run (чтение и план, без записи): `gearport guard status`;
  `gearport guard apply` (без `--confirm` - только план);
  `gearport guard vendor` (без `--confirm` - только план остановки
  служб/процессов Logitech).
- Vendor-применение (живая остановка, только если осознанно):
  `gearport guard apply --confirm`; `gearport guard vendor --confirm`;
  откат - `gearport guard rollback --confirm` и
  `gearport guard vendor-rollback --confirm` (EXACT-возврат по журналам
  `guard-journal.json` / `vendor-journal.json`, по умолчанию
  `%PROGRAMDATA%\Gearport\`, запасной `%LOCALAPPDATA%`).

## 8. Автообновление 0.1.0 -> 0.1.1 (после публикации v0.1.1)

Апдейтер (`crates/gearport-desktop/src/platform/updater.rs`):
`GitHubSource` с `UPDATE_REPO` по умолчанию `eightpaws/gearport`,
шаблоны имён ассетов `gearport-*-windows-x86_64.msi`, `with_checksums
("SHA256SUMS")`, `Verification::Checksum`. Обновление предлагается
только по опубликованному GitHub-релизу, нижнюю версию движок не
предлагает.

- [ ] ОБЯЗАТЕЛЬНО: автообновление 0.1.0 -> 0.1.1 наблюдается БЕЗ
      РУЧНОГО MSI - апдейтер сам предлагает, скачивает и применяет
      релиз; `msiexec` руками не запускается.

После раздела 9 на машине с 0.1.0: дождаться предложения обновления,
принять, дождаться тихого применения и перезапуска; затем
`gearport --version` -> `Gearport 0.1.1`.

Важно: машина на 0.9.x НЕ получит 0.1.1 автоматически (0.1.1 ниже по
сравнению) - для неё только ручная установка из раздела 5.

## 9. Публикация (только явный --push)

Блокер, который надо знать до начала: на `origin` (`eightpaws/gearport`)
висят СТАРЫЕ апстримные теги апреля-мая 2026 (AprilNEA):
`v0.1.1` -> `db7312ac`, `v0.1.2` -> `597e080f`, `v0.1.3` -> `6e782574`,
`v0.1.4` -> `dcd38abd` - это история апстрима, а не релизы Gearport.
Скрипт 0.1.1 (волна 58, w1) не переписывает существующий тег, а
отказывается с ошибкой, поэтому старый апстримный `v0.1.1` нужно
удалить до публикации:

    git ls-remote --tags origin "refs/tags/v0.1.1"
    git push origin :refs/tags/v0.1.1
    git tag -d v0.1.1
    git ls-remote --tags origin "refs/tags/v0.1.1"

Ожидание: пустой вывод (тег исчез и с `origin`, и локально). Теги
`v0.1.2`-`v0.1.4` НЕ трогаем.

Порядок:

    set "GEARPORT_PROFILE=dev"
    scripts\publish-release.cmd --push

Что делает `[4/5]`-`[5/5]`: `git push origin HEAD:develop`,
`git push origin v0.1.1`, затем
`gh release create v0.1.1 dist\gearport-0.1.1-windows-x86_64.msi
dist\SHA256SUMS --repo eightpaws/gearport --title "Gearport 0.1.1"
--notes ...`.

Проверка после публикации:

    gh release view v0.1.1 --repo eightpaws/gearport
    gh release list --repo eightpaws/gearport
    git ls-remote --tags origin "refs/tags/v0.1.1"

Ожидание: релиз `v0.1.1` с двумя ассетами (MSI + SHA256SUMS);
`v0.1.1` указывает на релизный коммит `develop`.

Аварийные тормоза: `GEARPORT_NO_PUSH=1` отклоняет пуш даже с `--push`;
неизвестный аргумент прерывает скрипт; грязное дерево - отказ на
входе; существующий тег `v0.1.1` (локально или на `origin`) - отказ
до сборки (волна 58, w1).

## 10. Итоговая сверка версии

- `Cargo.toml`: `version = "0.1.1"`.
- Тег на `origin`: `v0.1.1` = релизный коммит `develop`.
- GitHub: `gh release view v0.1.1` (MSI + SHA256SUMS).
- GUI: `v0.1.1` в правом нижнем углу.
- CLI: `gearport --version` -> `Gearport 0.1.1`.
- Апстримные теги `v0.1.2`-`v0.1.4` на `origin` не тронуты.

## Источники

`scripts/publish-release.cmd`, `scripts/build-release.cmd`,
`scripts/package-msi.cmd`, `scripts/gate-0.1.1.cmd`,
`scripts/acceptance-0.1.1.ps1`, `packaging/windows/Gearport.wxs`,
`crates/gearport-desktop/src/platform/updater.rs`,
`crates/gearport-cli/src/cmd/guard.rs`, `CHANGELOG.md` (`[0.1.1]`),
`docs/reports/acceptance-0.1.1.md`, `docs/reports/msi-autoupdate-status.md`,
`docs/reports/team-72h/qa-release.md` (4.1),
`docs/reports/gate-0.1.1.md`, `docs/reports/wxs-check.md`.