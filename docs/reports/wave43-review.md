# Ревью смерженного wave43 (postmerge-verify, ui-shots-0.3, light-write-gate, review wave42, advice-matrix, final-docs-0.3, 72h-final, plan-0.4)

Дата: 29.12.2026 (RTZ 2). Worktree `D:\work\gearport-wt\w4`, ветка
`wave44/w4`, хед `2e521ac5` (merge wave43: wave43/w2 (ui-shots-0.3)).
Сборка и тесты - только `D:\work\gearport\cargo-msvc.cmd`
(MSVC, `stable-x86_64-pc-windows-msvc`). Код не менялся; файлы вне
зоны ревью не тронуты.

## 1. Зона ревью

`git diff 97009a35..2e521ac5` (волна 43 целиком): 38 файлов, из них
код - только два файла:

- `crates/gearport-cli/src/cmd/light.rs` (+79/-6): правка doc-текстов
  гейта `--confirm` (поле `confirm` и структура
  `ConfirmDeviceArgs`) + два новых теста + `expect_err` в трёх
  `unwrap_err` теста `usb_ids_accept_hex_prefix_and_decimal`;
- `crates/gearport-advice/src/lib.rs` (+51/-20): гейт покрытия 10 ->
  12 тем (`COVERAGE_TOPICS`), новый тест `no_duplicate_questions`;
- данные: `data/c310.json` (удалён дубль прошивки),
  `data/mic-c310.json` (удалён дубль подсветки, добавлен ответ про
  `--uid`), `data/common.json` (исправлен путь `source`);
- остальное - отчёты (`docs/reports/*`), `.verify-logs/*`,
  `CHANGELOG.md`, `README-GEARPORT.md`, скриншоты.

## 2. Что проверено (артефакты и прогоны)

### 2.1 Код и гейт `--confirm`

- `set_power`/`set_brightness`/`set_temperature`
  (`light.rs:310,320,344`) - каждая проверка `if !args.confirm`
  возвращает `print_plan`; `apply` (единственный вызов
  `gearport_hid::apply_litra` в `gearport-cli` - подтверждено grep
  по воркспейсу: второй вызов в `gearport-agent-core`, вне CLI)
  достижим только с `--confirm`. Утверждение
  `0.3-light-write-gate.md` §1 («единственный вызов `apply_litra`
  во всём `gearport-cli` - внутри `apply`») - истинно.
- `plan`/`describe` не пишет; `--confirm` в `plan` принимается и
  игнорируется (контракт заявлен честно).
- Рантайм (прогон через `cargo-msvc.cmd run`):
  `light on --help` показывает «…prints the dry-run plan and writes
  nothing»; `light on` без подключённого света - «no supported
  standalone light found», в железо не отправлено ничего. Совпадает
  с `0.3-light-write-gate.md` §4.
- Тесты: `test -p gearport-cli -p gearport-advice` - RC 0,
  `gearport-cli` 435 passed / 0 failed (совпадает с заявленным
  433+2), `gearport-advice` 18 passed / 0 failed (совпадает).
- `fmt --all -- --check` - RC 0; `clippy -p gearport-advice
  --all-targets -- -D warnings` - RC 0.

### 2.2 Advice-матрица (данные)

Пересчитано независимо (Python, JSON): `c310` 20, `c547` 20,
`common` 20, `g502x` 21, `g710` 20, `mic-c310` 20 - совпадает с
`0.3-advice-matrix.md` §1. Счётчик `source: "проверить"`: c310=3,
c547=7, common=2, g502x=0, g710=0, mic-c310=8 - совпадает с §3.
Дублей `q` (trim+lower) - ноль во всех файлах; заявленный удалённый
дубль `c310` действительно удалён, `mic-c310` остался на 20
(подсветка покрыта оставшимся ответом - `подсвет` в `q`/`a` есть).
Новый ответ `mic-c310` про `--uid` соответствует `pick()`
(`crates/gearport-cli/src/cmd/mic.rs:118-141`): точный id ->
подстрока id/USB-пути -> первый эндпоинт -> ошибка.
`common.json`: путь `.claude/skills/gearport-macos-permissions/
SKILL.md` существует (`.agents/...` - действительно нет) - исправление
корректно.

### 2.3 Пост-merge-верификация (w1)

`.verify-logs/test-workspace.log`: 68 таргетов, 5605 passed,
7 failed, 7 ignored; красных таргета 2 (gearport-overlay 4,
xtask 3) - цифры в отчёте совпадают с фактическим логом; утверждение
«67/68» в `72h-final.md` §2.3 относится к более раннему прогону
(база `04c01084`), не противоречит.

### 2.4 UI-тур (w2)

Заявление «для `046d:b034` в базе нет файла» - истинно: `b034` не
входит ни в один `matches` (проверено по data/*.json), `by_device`
- точное совпадение, `046d` из `common` не срабатывает на
`046d:b034`. Прочие заявления о рамках (мок-агент, честные
границы) не противоречат коду.

### 2.5 Теги релизов

`git for-each-ref refs/tags`: `0.2` -> `fa1ee02d` (соответствует),
`0.2.1` -> `7482ef8f` (соответствует), `0.3-alpha` ->
`2e521ac5` (СХОДИТСЯ - см. H-1).

## 3. Находки

### H-1. Тег `0.3-alpha` указывает не на тот хед, что заявлен в шести

Документах (`CHANGELOG.md` «Тег 0.3-alpha создан локально на
финальном хеде 821c60fa (wave43/w6)»; `README-GEARPORT.md`;
`docs/reports/72h-final.md` §1.3/§3; `0.3-release.md` §8 и хедер;
`0.3-release-verify.md` постскриптум; `acceptance-0.3.md`)
утверждается, что аннотированный тег `0.3-alpha` создан на
`821c60fa` с сообщением «Gearport 0.3 alpha (rebuild with light
detect H-1 fix)…». Фактически (`git cat-file -p 0.3-alpha`):
тег - `tag 0.3-alpha`, `tagger Anton <anton@korovin.info>
2026-12-29 14:59:27 +0300`, объект - `2e521ac5` (merge wave43:
wave43/w2), сообщение «Gearport 0.3 alpha final: legacy skeleton,
Litra/Keypad detect, advice 20+/CLI, light --confirm gate,
docs/UI shots». То есть указатель тега не `821c60fa`, а финальный
merge-хед линии, и текст тега другой. Это либо тег был пересоздан
при волна-43-мерже (документы не обновлены), либо изначальный
заявный тег не сохранился. В любом случае текущее состояние репо
противоречит утверждениям шести файлов волны 43.
Последствия: релизные отчёты и acceptance-критерии ссылаются на
хед, не являющийся целью тега; верификатор не воспроизведёт
«тег на 821c60fa». Коду это не вредит (`821c60fa` - предок
`2e521ac5`, всё содержимое волны в теге), но это ложное
(устаревшее) утверждение в релизной документации - исправить
тексты под фактический(`2e521ac5`) или пересоздать тег на
`821c60fa` явно.

### H-2 (предсуществующее, не регрессия wave43). `gearport
backlight` - запись в NVRAM без `--confirm`

`crates/gearport-cli/src/cmd/backlight.rs`: `Off`/`On`/`Auto`/
`Level`/`BatterySaving`/`Duration` вызывают
`client.set_backlight` (постоянная запись в память клавиатуры,
`setBacklightConfig`) без любого гейта - `gearport backlight off`
применяется сразу. Введёно коммитом `fe60c43f` (до волны 43) и не
является регрессией волны 43, но `0.3-light-write-gate.md` §1
заявляет соответствие контракту «соседних поверхностей»
( receiver/migrate/guard/mic), а `backlight` - та же поверхность
записи в устройство без гейта. Не блокирует, но стоит закрыть
(тот же паттерн `--confirm`, что у `light`).

### M-1. `72h-final.md` §1.1: хеши 0.2-артефактов

Таблица хешей `dist\` 0.2/0.2.1/0.3-alpha взята из отчётов волн;
в текущем дереве (`w4`) нет `gearport-0.3.0-alpha.zip`, а есть
артефакты 0.2.0 (`dist\` не в git) - переверить хеши заново в
этом дереве нельзя; отчёт сам это оговаривает («зипа … в этом
дереве нет»). Принято как есть, без претензии.

### L-1. Мелкие огрехи формулировок

- `0.3-advice-matrix.md` §4: «dубли» (литера `d` вместо «д») в
  заголовке и тексте - косметика.
- `0.3-light-write-gate.md` §6: «Изменения … локальны одному
  файлу … и этому отчёту» - точка, но имя волны в заголовке §6
  (`wave43/w3`) расходится с фактическим мерж-порядком; не влияет.

## 4. Итог

- Критических ошибок в коде волны 43 не найдено: гейт `--confirm`
  для `light on/off/brightness/temperature` цел и протестирован;
  `plan` не пишет; `apply_litra` в CLI - один путь, за гейтом.
- Регрессий тестов нет: 435 (cli) и 18 (advice) - зелёные,
  форматирование и clippy чистые.
- Один важный документальный дефект (H-1): тег `0.3-alpha`
  указывает на `2e521ac5`, а шесть файлов заявляют `821c60fa` -
  утверждения в релизных отчётах/CHANGELOG/README надо
  привести к факту.
- Один предсуществующий вызов к рассмотрению владельца (H-2):
  `backlight` пишет без гейта - не волна 43, но смежная
  поверхность.

Откат: `git revert` этого файла (`wave44/w4`).