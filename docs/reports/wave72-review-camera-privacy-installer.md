# Wave 72 review: camera check flow / privacy + installer-AV остаток

Ревью только чтение, HEAD `e046f6ff` (ветка `wave72/w11`, база - локальный
`beta`). Проверялись два свежих коммита (`c0b8a4de` - релизный фикс,
`e046f6ff` - имя действия камеры и подсказка Kaspersky) против находок
`docs/reports/wave71-review-installer-av.md`. Формат: приоритет, файл:строка,
evidence, влияние. Код не менялся.

Области: `packaging/linux/install.sh`, `packaging/linux/tests/install-smoke.sh`,
`scripts/package-msi.cmd`, `scripts/publish-beta.cmd`,
`packaging/windows/Gearport.wxs`, `xtask/src/support/release_tag.rs`,
`crates/gearport-desktop/src/runtime.rs`, `crates/gearport-desktop/src/app/widgets.rs`,
`crates/gearport-desktop/src/app/detail.rs`, `crates/gearport-ui/locales/*`,
`README.md`, `CHANGELOG.md`.

## Закрыто корректно

- **P1-1 (чужой репозиторий в Linux-установщике) - закрыт для самого скрипта.**
  `packaging/linux/install.sh:7`: `REPOSITORY=eightpaws/gearport`, совпадает с
  `Cargo.toml` (`repository`), дефолтом апдейтера и документацией. Но фикс
  оставил смоук-тест красным (см. W1).
- **Ключ локали `camera.check_camera` добавлен во все 24 каталога** (проверка
  `grep -L` по `crates/gearport-ui/locales/*.toml` - пропусков нет), кнопка на
  вкладке камеры использует его (`detail.rs:988`), `debug_selector` не тронут, так что
  существующий тест доступности кнопки (`detail.rs:1624`) продолжает работать.
- Minisign/чексуммовый контур `install.sh` и guard `check-wxs-0.1.2.ps1` не
  затрагивались и остались в прежнем (признанном корректным) состоянии.

## Находки

### W1 (P1). Фикс репозитория сломал `install-smoke.sh` - тест красный

- `packaging/linux/tests/install-smoke.sh:101-105`: мок curl принимает только
  `https://github.com/AprilNEA/Gearport/releases/latest`; любой другой URL -
  ветвь `*)` с `unexpected curl URL` и `exit 1`.
- Evidence (запуск на чистых файлах из HEAD, LF-копии через `git show`, т.к.
  autocrlf в рабочем дереве конвертирует скрипты в CRLF):

        unexpected curl URL: https://github.com/eightpaws/gearport/releases/latest
        Error: could not resolve the latest GitHub release
        Expected ... to contain: GitHub returned an invalid release tag

  Тест падает на первом же онлайн-сценарии (строки 250-258): установщик
  теперь ходит за `eightpaws`, мок его не знает.
- Влияние: единственный автоматический тест установщика, упомянутый в
  `docs/DEVELOPMENT.md:489`, красный; рекомендация wave71 «добавить
  smoke-assert на хост издателя» выполнена наоборот - старый assert стал
  якорем на чужой репозиторий. Любая будущая правка URL снова уедет незамеченной.
- Рекомендация: в моке принимать `https://github.com/eightpaws/gearport/releases/latest`
  (и, лучше, параметризовать ожидаемого publisher одной переменной, чтобы мок и
  `install.sh` ссылались на один источник; минимум - заменить URL в двух ветвях
  case и ответе мок-тега).

### W2 (P2). `package-msi.cmd`: числовая версия получена, но не та база

- `scripts/package-msi.cmd:27-29` (новый блок): `set "MSI_VERSION=%VERSION:-beta.=.%"`,
  комментарий обещает «matching xtask BuildVersion used by the CI release path».
- Контракт другой: `xtask/src/support/release_tag.rs` (док BuildVersion, строки
  ~178-192) - билд-версия беты это `B.N`, где `B` - ПРЕДЫДУЩИЙ стабильный релиз
  (`0.8.17-beta.12` после `0.8.16` собирается как `0.8.16.12`); `beta_base()`
  выбирает максимальный стабильный тег меньше версии беты. Для `v0.1.2-beta.5`
  CI-путь (`prerelease.yml` -> `release next-beta` -> `BUILD_VERSION`) даёт
  `0.1.1.5`, а локальный скрипт - `0.1.2.5`.
- Влияние: ровно то расхождение, ради которого P1-2 называл двумя источниками
  истины. MSI сравнивает только первые три поля (комментарий в `Gearport.wxs:55`),
  поэтому CI-бета выглядит для инсталлятора как `0.1.1`, а локальная - как `0.1.2`;
  порядок upgrade-решений между путями разный, и будущая стабильная `0.1.2`
  конфликтует с локальной бетой без `AllowSameVersionUpgrades` (его wxs сознательно
  нет, WIX0035). Комментарий «matching xtask» делает расход особенно коварным.
- Рекомендация: не переизобретать подстановку - звать `cargo xtask release`
  (он уже печатает build version) либо брать базу из последнего стабильного тега;
  если осознанно оставляют упрощение, убрать слово «matching» и зафиксировать
  отличие в комментарии.

### W3 (P2, наследие wave71 P1-3/P2-1). Старт-энумерация камер по-прежнему против задокументированной политики

- `crates/gearport-desktop/src/runtime.rs:163-171`: при старте по-прежнему
  спавнится `enumerate_cameras()` («The app start runs one metadata-only
  enumeration»).
- При этом `README.md:48` обещает «Keep camera access strictly user-initiated»,
  `widgets.rs:175-179` - «one background enumerate_cameras() on click, never at
  startup», а `CHANGELOG.md` (секция 0.1.2) - «фонового сканирования нет во
  всех процессах». Новый `access_note` (en/ru) говорит «Камера открывается
  только по кнопке» - формально правда (энумерация metadata-only, capture не
  открывается), но обещания в трёх местах всё ещё читаются как запрет
  стартового вызова.
- Влияние: расхождение поведения с документацией осталось нерешённым (wave71
  требовал либо отката, либо синхронизации README/комментария/CHANGELOG).
  Коммит `e046f6ff` менял только текст UI-подсказки.
- Рекомендация: одно решение в одном месте - либо переформулировать три
  обещания под «metadata-only энумерация на старте, захват только по кнопке»,
  либо убрать старт-энумерацию.

### W4 (P2). Паритет локалей: новый смысл `access_note` только в en/ru

- `e046f6ff` переписал `access_note` в `en.toml`/`ru.toml` (инструкция
  «Allow now / Remember» для Kaspersky), а в остальных 22 каталогах
  `access_note` остался старым («доступ запрашивается только при нажатии
  Проверить; Kaspersky может спросить один раз») - например `de.toml:729`,
  `fr.toml:729`, `uk.toml:729`. При этом ключ `check_camera` добавлен везде.
- Влияние: в не-en/ru UI кнопка уже называется «Kamera prüfen» / «Перевірити
  камеру», а подсказка ссылается на старую кнопку «Prüfen» и не даёт новой
  инструкции AV; 22 языка показывают устаревший текст. К тому же ru-вариант
  «выбери» - неформальный императив, тогда как каталог выдержан в вежливом
  регистре («Нажмите», «Выберите» - см. строки 147, 239, 256 того же файла).
- Рекомендация: перевести новый `access_note` во все каталоги (или вернуть
  общую короткую формулировку) и выдержать регистр в ru.

### W5 (P2, наследие, без изменений)

Подтверждаю, что на HEAD ничего не двинулось:

- P2-2: `release_tag.rs:~188-190` всё ещё утверждает «`Gearport.wxs` sets
  `AllowSameVersionUpgrades`», хотя wxs его сознательно не задаёт
  (`Gearport.wxs:55-66`) и guard-скрипт проверяет отсутствие (строка 78).
- P2-3: в `Gearport.wxs` по-прежнему нет компонента, удаляющего
  `HKCU\...\Run\GearportAgent` при uninstall (пишет только агент,
  `autostart/windows.rs`); осознанный остаток нигде не задокументирован.
- P2-4: `publish-beta.cmd` по-прежнему сам создаёт аннотированный тег и
  публикует неподписанные артефакты мимо `release.yml`, вопреки разделу
  Releases в AGENTS.md («only prerelease.yml creates a beta tag»).

### Наблюдение (вне приоритетов)

Метаданные пакетов форка ссылаются на несуществующий для издателя репозиторий:
`packaging/linux/flatpak/org.gearport.Gearport.metainfo.xml:11,44-46`
(`<name>AprilNEA</name>`, homepage/bugtracker `AprilNEA/Gearport`),
`packaging/linux/nfpm.yaml:14,19,111`, `packaging/linux/package.nix:224`.
Если это осознанная атрибуция апстрима - стоит пометить комментарием; иначе
пользователь пакета ведёт баг-репорт не туда.

## Итог

1 x P1 (смоук-тест установщика красный после фикса репозитория), 1 x P2 (локальный
MSI получает числа, но не ту базу - расход с CI-путём сохранён, комментарий врёт),
1 x P2 (старт-энумерация камер против README/комментария/CHANGELOG - наследие
не решено), 1 x P2 (parity: новый `access_note` только в двух из 24 локалей,
регистр ru), плюс неподвижные наследники P2-2/P2-3/P2-4 и наблюдение по
метаданным пакетов.