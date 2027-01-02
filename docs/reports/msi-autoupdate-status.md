# MSI и автообновление из GitHub Releases - состояние на 29.12 20:01

Внимание: разделы ниже - историческая летопись состояний 0.1.0. Описанное там
поведение (автообновление включено по умолчанию, автоскачивание MSI и
автоперезапуск после подготовки) устарело: в 0.1.2 обновления только
предлагаются. Актуальное состояние - в последнем разделе файла.

Коммит `918960d9` в `develop`, версия workspace 0.1.0.

Сделано:
- Автообновление: `crates/gearport-desktop/src/platform/updater.rs` переведён
  со статического манифеста на `gpui_updater::GitHubSource` для
  `eightpaws/gearport`, активы `gearport-*-windows-<arch>.msi`, контрольная
  сумма из ассета `SHA256SUMS`, `Verification::Checksum`. Обновление
  предлагается только по опубликованному GitHub Release (endpoint
  `/releases/latest`, черновики и пререлизы не видны), обычный коммит или
  ветка релиз не создают. UI/настройки прежние: `check_for_updates` и
  `auto_install_updates` по умолчанию выключены, включаются в Settings.
- Тест `update_repo_defaults_to_the_fork_and_assets_match_the_release_msi` и
  проверка `platform::updater` 6/6, `gearport-core config::tests` 166/166.
- MSI: локальный WiX v6.0.1.0 в `D:\work\tools\wix` (портативный .NET SDK 8.0.1.004
  в `D:\work\tools\dotnet`), `scripts/package-msi.cmd` собирает
  `dist\gearport-<version>-windows-x86_64.msi` + `dist\SHA256SUMS`.
  Пробная сборка из текущих `dist\` бинарников прошла:
  `dist/gearport-0.1.0-windows-x86_64.msi` (28 622 848 байт, unsigned).
- Релиз: `scripts/publish-release.cmd` (сборка, MSI, тег `v<version>`, push
  develop+тег, `gh release create` с MSI и SHA256SUMS).
- В форке `.github/workflows/release.yml` отключён триггер на теги `v*`
  (апстрим-пайплайн с подписью/R2 не запускается на наших тегах).

Не сделано (следующий запуск):
- `scripts\publish-release.cmd` не выполнялся: пересборка release под 0.1.0,
  боевой MSI 0.1.0, push develop, тег `v0.1.0` и GitHub Release не созданы.
  Живой тест автообновления на владельце не проводился.

# Состояние на 29.12 20:55 - релизы и живой тест пройдены

Коммиты: `918960d9` (GitHub-апдейтер и MSI), `c9ad0eb1` (автообновление
включено по умолчанию, автоперезапуск после подготовки MSI, брендинг Gearport),
`fe3d1940` (исправлен парсинг версии в скриптах), `aa7c19c1` (версия 0.1.0).

Релизы GitHub `eightpaws/gearport`:
- `v0.1.0` - 29.12 20:31, `gearport-0.1.0-windows-x86_64.msi` 28 557 312 байт,
  `SHA256SUMS`, тег и ветка `develop` отправлены.
- `v0.1.0` - 29.12 20:52, `gearport-0.1.0-windows-x86_64.msi`,
  `SHA256SUMS`, тег и `develop` отправлены.

Живой тест на ПК владельца:
- MSI 0.1.0 установлен в `C:\Users\Greensneak\AppData\Local\Programs\Gearport`
  (`Gearport.exe`, `gearport-agent.exe`, `gearport-overlay.exe`, `bin\gearport.exe`).
- Старый `gearport-agent.exe` из worktree w1 остановлен.
- В `C:\Users\Greensneak\.config\gearport\config.toml` было явно
  `check_for_updates = false` и `auto_install_updates = false`; оба значения
  переведены в `true`.
- Запуск 0.1.0 при доступном релизе 0.1.0: приложение само скачало MSI,
  перезапустилось через `apply.cmd`, поставило 0.1.0 и вернулось в работу.
  Проверка: `gearport.exe --version` -> `gearport 0.1.0`, файлы установки
  от 20:53, процессы `Gearport.exe` (pid 120516) и `gearport-agent.exe`
  (pid 100484) запущены.
- Проверка обычного коммита без релиза отложена до мержа волны 49: релиз
  создаётся только `scripts\publish-release.cmd`, `/releases/latest` видит
  только опубликованные GitHub Releases.

Волна 49 (локальная qwen4, 8 потоков, worktrees `D:\work\gearport-wt\w1..w8`):
- смержено в `develop`: w1 (migrate-HIGH-1 усилен), w2 (guard-MED-1/2/4),
  w6 (cli-F5/F6/F7), w7 (базовое ревью), w8 (базовые тесты);
- w5: advice-фиксы уже в `develop` (`31820689`), новых правок не требуется;
- w3 (migrate-MED) и w4 (desktop-H1/M2) в работе на момент 20:55.

# Состояние на 02.01 - версия 0.1.2: обновления только предлагаются

Версия workspace 0.1.2 (`Cargo.toml`), база волны 63 - `6b3e5048`.

Что действует сейчас (заменяет всё вышеописанное про автовключение):

- Проверка обновлений не ставит и не скачивает ничего сама. При
  включённом `check_for_updates` при запуске выполняется одна фоновая
  проверка; найденная версия только предлагается в `Settings -> Updates`.
  Установка - только по явному нажатию: `Download & Install`, отложить -
  `Later` (скрыть предложение до следующей проверки), после установки -
  `Restart`.
- Ручной `Check` работает независимо от настройки и результата фона.
- Ключ `auto_install_updates` больше не влияет ни на что: схема 12
  принимает его из старых файлов и отбрасывает значение, при сохранении
  ключ не пишется и из файла исчезает. Пути автоматической установки
  нет: у Sparkle `automaticallyDownloadsUpdates` принудительно выключен,
  встроенный движок Windows только предлагает.
- Проверка целостности: MSI сверяется с ассетом `SHA256SUMS` релиза
  (`Verification::Checksum`); расхождение - ошибка, установка не
  начинается. Релизы GitHub неизменяемы, `/releases/latest` видит
  только опубликованные релизы (черновики и пререлизы - только на канале Beta).
- Публикация: `scripts\publish-release.cmd` - по умолчанию сборка, MSI и
  локальный тег без пуша; публикация на GitHub - только с явным `--push`.
- Ручной путь сохраняется: свежий MSI + `SHA256SUMS` с GitHub Releases
  `eightpaws/gearport`, установка поверх; откат - ручной MSI прежней
  версии.
