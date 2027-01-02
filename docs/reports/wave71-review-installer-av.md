# Wave 71 review: installer-av (beta 0.1.2-beta.4)

Раунд loop-code-review, тема: установочный контур и его пересечение с
антивирусной/доверительной политикой (подпись, автозапуск, чистка при
удалении, веб-камерные эвристики AV). Ревью только чтение, HEAD `29fd6bc2`
(ветка `wave71/w7`). Формат находок: приоритет, файл:строка, evidence,
влияние. Код не менялся.

Проверенные области: `packaging/windows/Gearport.wxs`,
`packaging/linux/install.sh`, `scripts/package-msi.cmd`,
`scripts/publish-beta.cmd`, `scripts/publish-release.cmd`,
`scripts/build-release.cmd`, `.github/workflows/release.yml`,
`.github/workflows/build.yml` (windows-msi job),
`xtask/src/support/release_tag.rs`, `xtask/src/commands/release/*`,
`crates/gearport-desktop/src/platform/updater.rs`,
`crates/gearport-desktop/src/runtime.rs`, `crates/gearport-agent/src/autostart/*`,
`crates/gearport-guard/src/policy.rs`, `crates/gearport-guard/src/vendor_process.rs`.

## P1

### P1-1. Linux install.sh скачивает пакеты из чужого репозитория

- `packaging/linux/install.sh:7`: `REPOSITORY=AprilNEA/Gearport`.
- Фактический publisher этого форка: `origin` = `eightpaws/gearport`
  (`git remote -v`), `Cargo.toml:58` (`repository = "https://github.com/eightpaws/gearport"`),
  дефолт апдейтера `crates/gearport-desktop/src/platform/updater.rs:80`
  (`UPDATE_REPO` -> `eightpaws/gearport`), документация
  `docs/INSTALL-linux.md:25` (`curl ... github.com/eightpaws/gearport/releases/latest/download/install.sh`).
- Upstream-ремote здесь - `AprilNEA/OpenLogi`, репозитория
  `AprilNEA/Gearport` у издателя нет.

Влияние: онлайн-режим (`install_release`) резолвит `latest` и качает
`gearport-v<ver>-linux-<arch>.<fmt>` из ненастоящего (или чужого) репозитория.
Minisign-проверка, скорее всего, уронит установку громко (ключ
`MINISIGN_PUBLIC_KEY` в скрипте - ключ издателя eightpaws), но сам сценарий
«скачал install.sh из релизов eightpaws, он тянет пакеты из другом места»
сломан по определению: либо 404, либо подмена источника дистрибутива. Это
прямое нарушение контракта «один источник истины» для релизного хоста.

Рекомендация: `REPOSITORY=eightpaws/gearport`; вынести репозиторий в один
конфигурируемый источник вместе с `UPDATE_REPO` и документацией, добавить
smoke-assert в `packaging/linux/tests/install-smoke.sh` на совпадение
`RELEASES_URL` с ожидаемым хостом издателя.

### P1-2. Локальный beta-путь кладёт semver-prerelease в MSI ProductVersion

- `scripts/publish-beta.cmd:44-52`: читает `version = "0.1.2-beta.N"` из
  заштампованного `Cargo.toml` и зовёт `scripts\package-msi.cmd`.
- `scripts/package-msi.cmd:20-21,41-42`: тот же парсинг `findstr` и
  `wix build ... -d Version=%VERSION%`, то есть в `Package/@Version` уходит
  строка `0.1.2-beta.4`.
- Контракт другой: `xtask/src/support/release_tag.rs:178-197` (`BuildVersion`)
  - числовая версия для инсталляторов, beta = `B.N` (например `0.1.2.4`);
  CI именно так и делает: `.github/workflows/build.yml:780-808`
  (`GEARPORT_BUILD_VERSION` -> `-d Version=$version`, иначе `0.0.0`).

Влияние: MSI, собранный локальным путём, носит невалидный/нечисловой
ProductVersion. Windows Installer сравнивает версии числовыми полями;
пререлизная строка ломает порядок upgrade-решений (beta должна заменять
следующее за ней стабильное, стабильное - заменять beta, см. комментарий в
`release_tag.rs:181-192`), а staging-поток gpui-updater (`msiexec /passive`)
опирается на те же сравнения. Расхождение локального и CI-пути - это два
источника истины для одного решения, расходящиеся по формату.

Рекомендация: `package-msi.cmd` должен брать числовой build version (или
`publish-beta.cmd` передавать её явно, как CI), а не semver-строку; ideally
единственная точка - `xtask release` (BuildVersion), потребляемая обоими
путями.

### P1-3. Автостарт-обход: перечисление камер на старте противоречит зафиксированной политике и поднимает AV-экспозицию

- HEAD-коммит `29fd6bc2` меняет `crates/gearport-desktop/src/runtime.rs:163-170`:
  `camera_load` теперь инициализируется `Some(spawn(enumerate_cameras()))` -
  автоматическое перечисление UVC-камер при каждом запуске.
- `README.md:48` обещает: "Keep camera access strictly user-initiated and
  document the Kaspersky / antivirus trust prompt."
- `crates/gearport-desktop/src/app/widgets.rs:175-179`: комментарий
  `find_cameras_button` по-прежнему утверждает "one background
  `enumerate_cameras()` on click, **never at startup** or on a timer".
- Прошлый раунд уже зафиксировал риск: `docs/reports/wave70-review-w10.md:45-51`
  ("Kaspersky / antivirus exposure"): AV-эвристики следят за веб-камерной
  активностью десктопных приложений, и *автоматическая* активность на
  старте - триггер доверие-промпта. CHANGELOG 0.1.x фиксирует этот класс
  инцидентов ("antivirus (e.g. Kaspersky) may ask once").

Влияние: поведение разошлось с документированной политикой приватности и с
выводами предыдущего ревью. На машинах с агрессивными AV (Kaspersky и т.п.)
каждый запуск приложения теперь генерирует веб-камерный API-вызов без явного
действия пользователя - типичный сценарий карантин-промпта/блокировки, то
есть регресс по теме именно этого раунда (installer/AV-доверие). Тест
`a_fresh_runtime_enumerates_nothing` обновлён под новую реальность, но
README и пользовательские обещания - нет.

Рекомендация: либо откатить автостарт-перечисление, либо синхронно обновить
`README.md`, комментарий виджета и записать решение в CHANGELOG с упоминанием
AV-промпта; решение должно жить в одном месте (политика камеры), а не в
комментариях трёх файлов.

## P2

### P2-1. Устаревший комментарий-контракт после изменения поведения камер

- `crates/gearport-desktop/src/app/widgets.rs:175-179`: "never at startup"
  прямо противоречит `runtime.rs:163-170` (старт-энумерация). Comment-контракт
  в этом репозитории используется как спецификация (см. wave70 w15 trace),
  поэтому расход - ошибка чтения, а не косметика. Исправляется вместе с
  решением по P1-3.

### P2-2. Противоречие о `AllowSameVersionUpgrades` между xtask и packaging

- `xtask/src/support/release_tag.rs:187-189`: "`Gearport.wxs` sets
  `AllowSameVersionUpgrades` for that reason."
- Факт: `packaging/windows/Gearport.wxs:55-66` - `AllowSameVersionUpgrades`
  сознательно не задан (MSI запрещает пару с `AllowDowngrades="yes"`, WIX0035),
  и guard-скрипт `scripts/check-wxs-0.1.2.ps1:78` прямо проверяет его
  отсутствие (`AllowSameVersionUpgrades -eq ''`).

Влияние: документ по версионированию(beta-порядок) описывает механизм,
которого в пакете нет, и гуард его наличие запрещает. Следующий человек
починит «расхождение» в неверную сторону. Один источник истины нарушен:
решение живёт в wxs, а копия - в xtask-комментарии.

### P2-3. После удаления MSI остаётся висящий автозапуск `HKCU\...\Run\GearportAgent`

- Заводит значение только агент: `crates/gearport-agent/src/autostart/windows.rs:12-35`
  (`RUN_VALUE = "GearportAgent"`, запись `current_exe` при reconcile).
- Удаляет только сам агент при `enabled=false` (`windows.rs:37-44`).
- В `packaging/windows/Gearport.wxs` нет ни одного `RemoveRegistry`/компонента,
  который снимал бы этот Run-ключ при uninstall; деинсталляция
    чистит лишь свои компоненты (`StartMenuShortcut` и PATH, wxs:176-182, 256-273).

Влияние: после штатного удаления программы при следующем входе Windows
пытается запустить удалённый exe (тихий провал/ошибка), а в реестре
остаётся персистентная запись - ровно тот класс «подозрительного остатка»,
который AV/EDR читают как мусор от малвари. Для темы installer-av это
мелкий, но реальный дефект жизненного цикла установщика.

Рекомендация: компонент в .wxs, удаляющий `GearportAgent` из Run-ключа при
uninstall (или документация осознанного остатка + чистка деинсталлятором).

### P2-4. Два расходящихся пути нарезки beta

- Контракт репозитория (AGENTS.md, раздел Releases): beta-теги создаёт
  ТОЛЬКО `.github/workflows/prerelease.yml` (через `release next-beta` +
  push тега, который стартует `release.yml` c подписью/публикацией),
  «never hand-create either tag».
- nevertheless `scripts/publish-beta.cmd:95-114` вручную создаёт аннотированный
  тег `v<ver>-beta.N` (через `next-beta-build.ps1`, max N + 1) и публикует
  GitHub prerelease через `gh release create`, минуя `release.yml` и весь
  подписывающий конвейер (локальная сборка `build-release.cmd`/`package-msi.cmd`
  не имеет шага Authenticode - подпись появляется только в CI,
  `build.yml:832-856`).

Влияние: две независимые реализации одного решения (номер beta, источник
тега, подпись). Ручной путь даёт неподписанные артефакты - прямой вход в
SmartScreen/Defender-промпты (то, что README:55 признаёт открытым пунктом),
и номер тега может разойтись с счётчиком коммитов, который проверяет
`release version` (`version.rs:65-76`, `BuildVersion::of` требует N == число
коммитов). Как минимум задокументировать, что `publish-beta.cmd` - черновой
локальный путь без права публикации, или удалить/переориентировать его на
CI-контракт.

## Проверено и признано корректным (без находок)

- `updater.rs`: offer-only по умолчанию, `Verification::Checksum` обязателен,
  minisign опционален и задокументирован ( detached `.minisig` сознательно не
  запрашиваются из-за collision паттернов, строки 241-247) - согласуется с
  тестами (строки 954-1107).
- `Gearport.wxs`: per-user scope, `MSIRESTARTMANAGERCONTROL=Disable` +
  `StopGearportBeforeInstall` (taskkill по трём именам) обоснованы комментарием
  (wx s:186-251); пробел с CLI `gearport.exe` задокументирован как сознательный
  (wxs:218-225).
- `gearport-guard` (policy.rs, vendor_process.rs): белые списки служб/процессов/
  Run-токенов, EXACT-журнал и откат, инъектоподобные формы отклоняются -
  чисто, с тестами.
- `install.sh` (кроме P1-1): https-only curl, minisign + выборочная проверка
  SHA256SUMS ДО sudo, запрет запуска под root, аккуратный `--from-source`.

## Итог

1 x P1 (чужой репозиторий в Linux-установщике), 2 x P1 (нечисловой
ProductVersion в локальном beta-MSI; автостарт-камеры против политики
приватности/AV), 4 x P2 (устаревшие комментарии/доки по камерам и версиям,
висячий Run-ключ после удаления, дублирующий beta-путь мимо подписи).