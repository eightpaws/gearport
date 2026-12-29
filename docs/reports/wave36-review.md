# Ревью слитого wave36 (0.2): getList + гейты

Дата: 29.12.2026 (RTZ 2). Метки: `Ревью`, `0.2`, `гейты`.
Ветка: `wave36/w8`, worktree `D:\work\gearport-wt\w8`.
Зона: `openlogi-core`, `openlogi-advice`, `openlogi-migrate`, `openlogi-guard`,
`openlogi-legacy`, `openlogi-cli`, `openlogi-desktop`, `openlogi-ipc`,
`dist/`, `docs/reports/*`, `docs/CONFIGURATION.md`, `docs/USAGE.md`,
`CHANGELOG.md`, `README-GEARPORT.md`.
Сборка/тесты: только `D:\work\gearport\cargo-msvc.cmd`
(`RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-msvc`).

## Кратко

Код волн 23–36 чистый: ни паник, ни `unwrap`/`expect` в новом коде,
ни выдуманных идентичностей, ни утечек доступа. Гейты из
`0.2-gates-final.md` воспроизведены мной реально (см. «Проверено»).
Настоящих находок уровня «критический/высокий» нет — ниже три замечания уровня
**средний** (формулировка релиза-отчёта) и **средний** (соответствие
артефактов), плюс два инфо-пункта.

---

## Замечания

### Средний — кадр `0x0305` назван «8-байтным» в релизных доках, код пишет 7

`CHANGELOG.md:39-40` и `docs/reports/0.2-release.md:20` описывают G710+
игровой режим как «8-байтный кадр `0x0305`». Реальный код строит
фрейм длиной **7 байт**:

- `crates/gearport-legacy/src/game_mode.rs:17` — `GAME_MODE_REPORT_LEN = 7`;
- `crates/gearport-legacy/src/encode.rs:107` — `encode_game_mode` печатает
  `[u8; GAME_MODE_REPORT_LEN]` = 7 байт (`05 [state] 19 49 51 ff ff`);
- декодер принимает 7 и 8 (8-й байт обязан быть `0xff`), `game_mode.rs:5-9`.

То есть запись идёт 7-байтовым кадром, а 8 байт — это только форма
живого GET-ответа от клавиатуры. История выбора объяснена в
`docs/reports/0.2-g710-game-mode.md:47-69` (интегратор выбрал вариант
`w4`), но заголовки в `CHANGELOG.md`, `0.2-release.md` и `README-GEARPORT.md`
оставлены на «8-байтный» и вводят в заблуждение: тот, кто читает релиз-
ноты и думает, что устройство получает 8-байтный кадр, ошибётся про
записываемый кадр. Исправить — заменить формулировку на «7-байтный
запись-кадр (живой GET-ответ 8-байтный)» в трёх местах.

### Средний — артефакты 0.2 не воспроизводятся из тела этого дерева

`README-GEARPORT.md:23-27` («0.2 - запуск из `dist`») утверждает, что
`dist\` содержит четыре бинаря (`gearport.exe`, `openlogi-agent.exe`,
`openlogi-desktop.exe`, `openlogi-overlay.exe`), `MANIFEST.txt` и
`gearport-0.2.0.zip`. Фактический `dist/` в этом worktree содержит
только `gearport-0.1.zip`, `MANIFEST.txt` (коммит `b9cb5262`, эпоха
`wave30`, версия 0.1), `gearport.exe` и `openlogi-desktop.exe` —
`openlogi-agent.exe`, `openlogi-overlay.exe` и `gearport-0.2.0.zip`
здесь нет. `docs/reports/0.2-release.md:3,22` честно оговаривает, что
артефакты собраны в `D:\work\gearport-wt\w1`, не здесь. Следствие:
проверяющий, открывший `w8`, не может воспроизвести 0.2-релиз из
этого дерева; `dist/` не под версионированием, а несоответствие
«отчёт против факту» в этом дереве не закрывается. Не блокер для
релиза (0.2 собран в `w1`, `dist/` — артефакт вне git), но для
проверяющего это дыра — стоит либо зафиксировать в отчёте, что
артефакт остаётся в `w1`, либо воссоздать 0.2-дистрибутив в теле
этого дерева.

### Средний — `README-GEARPORT.md` содержит абсолютный путь хоста

`README-GEARPORT.md:55` как quick-start даёт `D:\work\gearport\cargo-msvc.cmd
run ...` — абсолютный путь хоста/разработчика. `0.2-release.md:33`
заявляет, что пользовательский артефакт «без имён хостов и путей
пользователя» проходит контроль. В документации это не блокер, но
семантически противоречит собственному правилу: путь хоста
проникает в `README`, по которому живёт `dist/`. Держать для
пользователей `dist\gearport.exe ...`, а путь к обёртке — только в
`DEVELOPMENT`/`contributing`.

### Инфо — глобальный подъём `RUST_MIN_STACK`

`478cbff2` (`.cargo/config.toml`, `[env] RUST_MIN_STACK = 16777216`)
— корректный фикс `STATUS_STACK_OVERFLOW` в GPUI-тестах после роста
локали. Замечание бесконфликтное: `[env]` применяется ко всему
`cargo test` в этом воркспейсе, а не только к GPUI. Это осознанный
компромисс, зафиксированный в `0.2-g710-game-mode.md`/`wave36`-заметках.
Security/безопасность не затрагивает.

### Инфо — дубль констант кадра между тестом и крейтом

`Gearport-qa::only_the_g600_carries_identity...` и `legacy::parse_g600_frame`
каждый держат свои `0xf0..=0xf5`/`154`. Это дубль для изоляции
теста — приемлемо; единственный владелец правил — `G600_FRAME_RULES`.
Правки не требует.

---

## Проверено (команды и фактический вывод)

Все через `D:\work\gearport\cargo-msvc.cmd`.

- `test -p gearport-legacy` — **98 + 5 + 3 = 106 passed, 0 failed,
  2 ignored** (`g710_control`, `g710_live` — нужны живые клавиши).
  Cчётчики совпадают с `0.3-legacy-start.md:49-51`.
- `test -p gearport-qa` — **35 + 3 + 3 + 3 + 4 = 48 passed**
  (`fixture_manifests`, `g710_replay`, `legacy_skeleton`). Совпадает
  с `0.3-legacy-start.md:52-54`.
- `test -p gearport-migrate` — **122 passed, 0 failed**. Совпадает
  с `0.2-gates-final.md:52`.
- `test -p gearport-advice` — **17 passed, 0 failed**. Совпадает
  с `0.2-gates-final.md:50`.
- `clippy -p gearport-{advice,migrate,guard,legacy} -p openlogi-{core,ipc,
  agent-core,cli,desktop} --all-targets -- -D warnings` — **exit 0,
  0 предупреждений**. Подтверждает `0.2-gates-final.md:44`.
- `fmt --all -- --check` — **exit 0**, без диффа.
- `PROTOCOL_VERSION = 49` (`openlogi-ipc/src/ipc.rs:209`) — совпадает
  с `CHANGELOG.md:40` («48 -> 49»).
- Версия воркспейса `0.9.0` (`Cargo.toml:48`) — согласуется с
  `0.2-release.md` («рабочее имя 0.2, версия 0.9.0»).
- Секреты/токены: `grep -rn "password\|token\|api_key\|secret\|AKIA\|
  -----BEGIN"` по `dist/`, `packaging/`, `scripts/`, `Cargo.lock` —
  ложные срабатывания (`rpassword`-зависимость, комментарии).
  Никаких секретов в репозитории нет.
- Данные `gearport-advice` (`g502x.json:89-102`) — советы по замене
  батареи Li-Pol помечены `source: 'проверить'`, параметры
  «напряжение/габариты/разъём — официально не опубликованы»,
  безопасность/утилизация в целом. Фабрикации нет.

---

## Итог

Ни одной критической или высокой находки: новый код (`gearport-legacy`) не
паникует, не выдумывает идентичности, не открывает сетевых сокетов;
гейты `0.2-gates-final.md` не выдуманы. Три средних замечания —
формулировка кадра «8-байтный» в релизных доках, несоответствие
артефактов `dist/` (`0.1` в теле `w8`), путь хоста в
`README-GEARPORT.md` — к исправлению не в этой волне (зона: релиз-
отчёты/`README` в `w1`).

Рекомендации мейнтейнеру: зафиксировать 7-байтовый кадр в
`CHANGELOG.md`/`0.2-release.md`/`README`; явно указать, что 0.2-дистрибутив
остаётся в `w1`; вынести путь к обёртке из пользовательского `README`.

Коммит: `wave37: review-wave36` (этот отчёт).