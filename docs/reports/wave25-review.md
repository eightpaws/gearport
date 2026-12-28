# Wave25 review — 66b595b9..HEAD (wave26/w5)

Дата ревью: 2026-12-28. Ревьюер: wave26/w5 (статический, без правок кода).

## Область

Коммиты wave25 (11): `6d2df73b` g710-devices-integrate, `4c78f990`
cli-verify-rollback, `a22ed25a` privacy-medium-fixes, `2423d76b`
review-wave24, `f203ea97` ui-inspector (flash), `0f7ff614`
live-audio-verify, `270f7655` release-build-verify, `dedce2cc`
release-doc-draft, `034b5e72` g502-live-check, `343ce0f3`, `90e3f939`.

Проверено: диффы каждого коммита, `enrich_firmware`/`g710_row*`/
`mask_serial`/`rollback`/`migrate verify` (актуальный код), локализации
(`openlogi-ui/locales`, все 24 файла), `build-release.log`, гейты
агента в `devices.rs`.

## Вердикт: 1 HIGH, критических дефектов кода не найдено

### H1 — приватные идентификаторы железа закоммичены в репозиторий (повтор нарушения контракта §4)

`0f7ff614` (wave25: live-audio-verify) добавил `docs/reports/hw-live-devices-priv.json`
и `docs/reports/hw-live-devices.json`. В **приватном** файле закоммичены:

- серийный номер приёмника `<REDACTED_SERIAL>` (строка 260);
- `unique_id` камеры — полный Windows device-instance-path
  `\\?\usb#vid_046d&pid_081b&mi_00#7&17733897&0&0000#{…}` (строка 82).

В не-приватной версии `unique_id`/`serial` корректно `null` — значит
маскирование работает, но приватный файл с сырыми значениями попадает
в git-историю. Это повтор: `2423d76b` (wave24 review) сам требовал
заменить `<REDACTED_SERIAL>` на плейсхолдер (см. `docs/reports/wave4-review.md:184`).
`034b5e72` (g502-live-check) дополнительно вкладывает серийник в
`docs/reports/hw-g502-live-check.md:32`; `hw-live-audio-verify.md:37`
показывает префикс `unique_id` (усечён — ок).

Действие: удалить/заменить плейсхолдером в обоих файлах и в
`hw-g502-live-check.md`; при необходимости — история чистки, но это
решение мейнтейнера.

### H2 (наследие, не закрыто в wave25) — `enrich_firmware` без гейта агента

`crates/openlogi-cli/src/cmd/devices.rs:303, 410-455`: чтение `0x0003`
выполняется безусловно, даже когда инвентаризация пришла от живого
агента (`--source agent`); прямой `read(route)` идёт параллельно с
HID++-сессией агента. Нарушение H1 из wave24; в wave25 не тронуто.
Помечено как плавающий риск, не регрессия wave25.

## Medium / Low (кратко, без действий в этом обходе)

- M1 — `g710_row_from_live()` (devices.rs:405-415) выполняется на каждый
  `openlogi devices`, в том числе под `--source agent`: синхронный
  `future::block_on` + полная HID-энумерация на каждый вызов. Только
  чтение (GET-фичи), дедуп `already_listed` по vid/pid есть; шум при
  `Err(_)` уже гасится (`DeviceNotFound`/`Unsupported` → `None`).
  Итог: вопрос производительности, не корректности.
- M2 — `render_rollback` (migrate.rs:167-175) при `!ok` печатает
  «Состояние не переведено…» — формулировка сбивает с толку (откат не
  выполнялся, а не «состояние не переведено»). Косметика.
- M3 — `verify_round_trip`: две записи (`--test`, затем восстановление)
  без атомарности; падение между ними оставляет тестовую DPI. Приемлемо
  для диагностики.
- L1 — `0.1-release.md` — черновик перед публикацией; в нём нет ни
  «beta», ни приватных данных (проверено grep'ом).

## Проверки (выполнено через `D:\work\gearport\cargo-msvc.cmd`)

- `test -p openlogi-cli` — 356/356 OK.
- `test -p openlogi-desktop inspector` — 18/18 OK (включая
  `sidebar_toggles_respect_the_second_click_contract`,
  `keys_and_state_agree_after_real_hardware_refresh`,
  `camera_table_matches_the_scan_result_filter`).
- `test -p gearport-legacy` — OK (юнит-тесты декодера).
- `clippy -p openlogi-cli --all-targets -- -D warnings` — OK.
- i18n: 31 ключ `[inspector]` во всех 24 локалях; все `device.*` и
  `camera.camera` присутствуют во всех 24 файлах.
- `build-release.log` — паттерны `token|password|secret|private key|BEGIN`
  не найдены.

## Итог

Код wave25: без критических дефектов; два риска с приватными данными
(H1 — сырые идентификаторы в git; H2 — наследие без гейта агента). H1
требует действия мейнтейнера до следующего волнового среза.