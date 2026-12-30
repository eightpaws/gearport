# приёмка 0.1.0

Дата: 29.12.2026. Worktree `D:\work\gearport-wt\w2`, ветка `wave41/w2`,
HEAD `b9da9769` (merge wave40: wave40/w8) — то же, что на `develop`.
Сборка и тесты только через `D:\work\gearport\cargo-msvc.cmd`
(`stable-x86_64-pc-windows-msvc`). Код не менялся.

> Обновлено 29.12.2026 (волна 43, `wave43/w6`, хед `821c60fa`):
> 1. **Фикс H-1** (`light detect` принимает `0x`/`0X`-префикс и
>    десятичные USB-ids; `14b500ac`, `crates/gearport-cli/src/
>    cmd/light.rs::parse_hex_u16`) вошёл в состав артефактов и
>    проверен в релизной сборке - `0.1.0-release.md` §3,
>    `0.1.0-release-verify.md` §5, `0.1.0-light-detect-verify.md` §3.
> 2. **Пересборка 0.1.0**: `dist\gearport-0.1.0.zip`
>    (35 254 656 байт, `1D9BC0D3...3DA091`) пересобран после H-1
>    (14:20) и пересверен на `821c60fa` (14:41, `Get-FileHash` +
>    `hashlib`/`ZipFile`) - без расхождений. Тег `0.1.0`
>    создан локально на `821c60fa`.

## 1. Что вошло в 0.1.0

| Область | Что вошло | Отчёты |
|---|---|---|
| Legacy-каркас | `gearport-legacy`: `LegacyDevice` (G110/G500/G600/G602/G700), `detect(vendor, pid, usage_page, usage_id)`, парсеры и фикстуры, детект только подтверждённых устройств | `0.1.0-legacy-start`, `0.1.0-legacy-parsers`, `0.1.0-legacy-spec-advance`, `0.1.0-legacy-more`, `0.1.0-legacy-more-2` |
| Litra/Keypad: detect + CLI | `gearport light list/status/on/off/brightness/temperature`, `gearport-device` (`write/litra`, `illumination 0x1990` + raw-фолбэк), распознавание в инвентаре; спека `docs/specs/litra-keypad-0.1.0.md`, `DeviceKind::Numpad` в `gearport-core` | `0.1.0-litra-control`, `0.1.0-litra-keypad`, `0.1.0-litra-keypad-2`, `0.1.0-litra-keypad-3` |
| UI: свет и Keypad | секции `DeviceGroup::Light` / `DeviceGroup::Keypad` в списке устройств, translations, read-only инспектор | `0.1.0-ui-light-keypad` |
| Советы 20+ | `gearport-advice/data/*.json` - все шесть файлов до 20+ ответов | `0.1.0-advice-20` |
| WP9 - остаток | #2915 (`host_arch` по `IsWow64Process2`), перепроверка #2863 (`mio`-патч) и #2701 (`ring_guard`), #2642/#2777/#2911/#2837 - ждут железа/апстрима | `0.1.0-wp9-remain` |
| CI workflow | `.github/workflows/windows-x64.yml` - автономный Windows x64-гейт | `0.1.0-arm64-ci` |
| Guard VM-сценарий | текст сценария в `docs/reports/0.1.0-guard-vm-scenario.md` + read-only `scripts/guard-vm-check.ps1` (`dump`/`compare`) | `0.1.0-guard-vm-scenario` |

## 2. Тесты по факту (этот HEAD, прогон 29.12.2026, `cargo-msvc.cmd test -p ...`)

| Крейт | Сейчас | База `04c01084` (0.1.0-workspace-tests) |
|---|---|---|
| `gearport-desktop` (bin) | 1020 passed, 0 failed | 1017 |
| `gearport-cli` (lib, bin) | 423 passed, 0 failed | 420 |
| `gearport-device` (lib) | 909 passed, 0 failed | 909 |
| `gearport-legacy` (lib) | 120 passed, 0 failed | 115 |
| `gearport-legacy` (integration) | 5+6+6+0+3, 2 ignored - все ок | 5+6+0+0+3, 2 ignored |
| `gearport-qa` (lib; тесты) | 35 + 3+3+3+4+5+5 = 58, все ок | 35 + 3+3+3+4+5+5 |
| `gearport-migrate` (lib, bin) | 125 passed, 0 failed | 122 |
| `gearport-guard` (lib) | 17 passed, 0 failed | 17 |
| `gearport-advice` (lib) | 17 passed, 0 failed | 17 |

Все перечисленные прогоны - зелёные, 0 провалено. По полному воркспейсу
(база `04c01084`, `0.1.0-workspace-tests`): 67 бинарников, 2 красных -
`gearport-overlay` (4, бренд-расхождение `Gearport`/`Gearport` в тестах)
и `xtask` (3: хук «прямой коммит в main» в тестовых репо и брендинг
`identity::tests`) — все предсуществующие, к 0.1.0-альфе отношения не
имеют. Для крейтов волны выше (legacy, litra/keypad, guard, advice,
migrate, qa) — ноль падений.

## 3. Открытые пункты

1. **Winget-плейсхолдеры** - `packaging/winget/EightPaws.Gearport.yaml`:
   `InstallerSha256` = 64 нолей (заглушка), `InstallerUrl`/`PackageVersion`
   0.1.0 под замени на фактический артефакт; заполняется при первой
   публичной загрузке в winget-pkgs, не этой волной.
2. **VM-прогон не выполнялся** - сценарий и `scripts/guard-vm-check.ps1`
   готовы и проверены локально (read-only), но чистой Windows VM нет;
   запуск - отдельный шаг (`0.1.0-guard-vm-scenario`, строка 1 чек-листа).
3. **Litra - запись не подтверждена на железе** - в репозитории нет
   USB-захвата Litra; `0x1990 Illumination` проверен на скриптованных
   фонарях (DECISIONS 2026-10); живая проверка на устройстве - следующий
   шаг. Покрыта только CLI-поверхность.
4. **ARM64 не собран** - таргет `aarch64-pc-windows-msvc` не установлен
   ни в одном тулчейне; `cargo-msvc.cmd check --workspace --target
   aarch64-pc-windows-msvc` упал на общих зависимостях до кода проекта
   (`0.1.0-arm64-ci`); сборка требует `rustup target add` и отдельного
   прохода.

## 4. Верификация этой приёмки

- HEAD `b9da9769` == `develop`; рабочее дерево чистое до правки этого
  отчёта.
- Прогон `cargo-msvc.cmd test` по всем крейтам раздела 2 (вывод в сессии
  `proc_7107e1ce7e33`): все таргеты `ok`, 0 провалено.
- Факты по пунктам 1-4 - из файлов репозитория:
  `packaging/winget/EightPaws.Gearport.yaml`, `0.1.0-guard-vm-scenario.md`,
  `0.1.0-litra-control.md` («Честные границы»), `0.1.0-arm64-ci.md`
  («Реальный результат попытки»).