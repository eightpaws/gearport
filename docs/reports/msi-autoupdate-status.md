# MSI и автообновление из GitHub Releases - состояние на 29.12 20:01

Коммит `918960d9` в `develop`, версия workspace 0.9.1.

Сделано:
- Автообновление: `crates/openlogi-desktop/src/platform/updater.rs` переведён
  со статического манифеста на `gpui_updater::GitHubSource` для
  `eightpaws/gearport`, активы `gearport-*-windows-<arch>.msi`, контрольная
  сумма из ассета `SHA256SUMS`, `Verification::Checksum`. Обновление
  предлагается только по опубликованному GitHub Release (endpoint
  `/releases/latest`, черновики и пререлизы не видны), обычный коммит или
  ветка релиз не создают. UI/настройки прежние: `check_for_updates` и
  `auto_install_updates` по умолчанию выключены, включаются в Settings.
- Тест `update_repo_defaults_to_the_fork_and_assets_match_the_release_msi` и
  проверка `platform::updater` 6/6, `openlogi-core config::tests` 166/166.
- MSI: локальный WiX v6.0.2 в `D:\work\tools\wix` (портативный .NET SDK 8.0.404
  в `D:\work\tools\dotnet`), `scripts/package-msi.cmd` собирает
  `dist\gearport-<version>-windows-x86_64.msi` + `dist\SHA256SUMS`.
  Пробная сборка из текущих `dist\` бинарников прошла:
  `dist/gearport-0.9.0-windows-x86_64.msi` (28 622 848 байт, unsigned).
- Релиз: `scripts/publish-release.cmd` (сборка, MSI, тег `v<version>`, push
  develop+тег, `gh release create` с MSI и SHA256SUMS).
- В форке `.github/workflows/release.yml` отключён триггер на теги `v*`
  (апстрим-пайплайн с подписью/R2 не запускается на наших тегах).

Не сделано (следующий запуск):
- `scripts\publish-release.cmd` не выполнялся: пересборка release под 0.9.1,
  боевой MSI 0.9.1, push develop, тег `v0.9.1` и GitHub Release не созданы.
  Живой тест автообновления на владельце не проводился.

# Состояние на 29.12 20:55 - релизы и живой тест пройдены

Коммиты: `918960d9` (GitHub-апдейтер и MSI), `c9ad0eb1` (автообновление
включено по умолчанию, автоперезапуск после подготовки MSI, брендинг Gearport),
`fe3d1940` (исправлен парсинг версии в скриптах), `aa7c19c1` (версия 0.9.2).

Релизы GitHub `eightpaws/gearport`:
- `v0.9.1` - 29.12 20:31, `gearport-0.9.1-windows-x86_64.msi` 28 557 312 байт,
  `SHA256SUMS`, тег и ветка `develop` отправлены.
- `v0.9.2` - 29.12 20:52, `gearport-0.9.2-windows-x86_64.msi`,
  `SHA256SUMS`, тег и `develop` отправлены.

Живой тест на ПК владельца:
- MSI 0.9.1 установлен в `C:\Users\Greensneak\AppData\Local\Programs\Gearport`
  (`OpenLogi.exe`, `openlogi-agent.exe`, `openlogi-overlay.exe`, `bin\gearport.exe`).
- Старый `openlogi-agent.exe` из worktree w1 остановлен.
- В `C:\Users\Greensneak\.config\gearport\config.toml` было явно
  `check_for_updates = false` и `auto_install_updates = false`; оба значения
  переведены в `true`.
- Запуск 0.9.1 при доступном релизе 0.9.2: приложение само скачало MSI,
  перезапустилось через `apply.cmd`, поставило 0.9.2 и вернулось в работу.
  Проверка: `gearport.exe --version` -> `openlogi 0.9.2`, файлы установки
  от 20:53, процессы `OpenLogi.exe` (pid 120516) и `openlogi-agent.exe`
  (pid 100484) запущены.
- Проверка обычного коммита без релиза отложена до мержа волны 49: релиз
  создаётся только `scripts\publish-release.cmd`, `/releases/latest` видит
  только опубликованные GitHub Releases.

Волна 49 (локальная qwen4, 8 потоков, worktrees `D:\work\gearport-wt\w1..w8`):
- смержено в `develop`: w1 (migrate-HIGH-1 усилен), w2 (guard-MED-1/2/4),
  w6 (cli-F5/F6/F7), w7 (базовое ревью), w8 (базовые тесты);
- w5: advice-фиксы уже в `develop` (`31820689`), новых правок не требуется;
- w3 (migrate-MED) и w4 (desktop-H1/M2) в работе на момент 20:55.
