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
