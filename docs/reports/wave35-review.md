# Review wave35+35b (0.1.0): guard review fixes, msi-winget, wp9, advice content, release-doc, UI macros/profiles/advice/battery, migrate review fixes

Дата: 29.12.2026 (RTZ 2). Worktree `D:\work\gearport-wt\w3`, ветка `wave36/w3`.
База диффа: `544379ee` (merge wave33/w8) → `478cbff2` (HEAD: `fix: raise
RUST_MIN_STACK...`), 112 файлов, +10 251/−362. код не менялся.

Состав волны (см. `acceptance-0.1.0.md`, `0.1.0-*.md`): `8b0984c7` (advice-base),
`214786e6` (battery-cli), `334ca3ab` (wp9-bugs: mio-патч #2863, гард #2701),
`cb81b00b` (msi-winget), `ca5d85e1` (guard review fixes), `fdea0a6f`
(ревю wave33), `9aa3ceea` (advice-content), `914986eb` (release-0.1.0),
`a3913e5c` (ревю wave34), `6edd8170` (migrate-review-fixes), `ad084298`
(gates-fmt-clippy), `758228ca` (приёмка), `9d261653` (ui-macros), `cfe6a47d`
(ui-profiles), `7ea6ac34` (ui-advice-battery), `8558af9a` (demo-shots),
`5925682e` (acceptance-0.1.0), `478cbff2` (RUST_MIN_STACK). Пункты волны 34
(guard, msi-winget, wp9) ранее проверялись в `wave34-review.md`, здесь
перепроверены на HEAD в связи с волной 35/35b поверх них.

## Проверено (реальные прогоны, `D:\work\gearport\cargo-msvc.cmd`, MSVC, rust 1.101)

- `test --workspace --no-fail-fast` на `478cbff2` (полный, ~5 000 тестов):
  все цели зелёные, кроме трёх задокументированных: `gearport-overlay`
  (72+4), `xtask` (200+3), `gearport-flow --test quic_protocol`
  (транзиент: «could not execute ... os error 2» - артефакт сборки,
  тот же, что зафиксирован в `acceptance-0.1.0.md` §6). Ключевые числа:
  guard 17/17, gearport-advice 17/17, migrate 122/122, legacy 93+5+3,
  qa 35+3+3+3, agent 97 + 40 (mock), agent-core 969/969, camera 85 (+1
  ignored), cli 411/411, core 566/566, device 907/907, device-registry
  30/30, fixture 42/42, flow 61+6, hid 70/70, hidpp 414/414, hook 37 (+1
  doc), inject 64 (+1 ignored), ipc 11+41, desktop 1009/1009 (в волн 33-35
  число выросло с отчётных 976), ui 7 + 1, xtask 200 (+3).
- `fmt --all -- --check` на `478cbff2` - **exit 1**, 14 дифф-блоков
  (`gearport-advice/src/lib.rs` - 3, `gearport-migrate/src/live.rs` - 10,
  `gearport-migrate/src/rollback_manifest.rs` - 1). Совпадает с
  подсчётом `acceptance-0.1.0.md` §6; на HEAD не исправлено.
- Локали: все 100 новых ключей UI (`macros.*`, `inspector.*`,
  `profiles.*`, `common.*`, `device.*`) присутствуют во всех 24
  каталогах `gearport-ui/locales/*.toml`.
- Данные советов: 6 файлов, 88 ответов (14-18 на устройство), все даты
  `2026-12-29`, валидация `validate.rs` строга (слаг, ключи `matches`,
  даты `ГГГГ-ММ-ДД`, непустые поля).
- Панель `RT_MAX`/`MAX_*` макросов: `MAX_REPEAT` 99, `MAX_STEPS` 1024,
  `MAX_DELAY_MS`/`MAX_TOTAL_DELAY_MS` 600 000; `MacroLibrary::add/replace`
  валидируют; повтор UI - только счётчик запросов, без инъекции и без
  рекурсии (агент владеет хуком).

## Findings

### Critical - нет

### High

- **H1. Формат-гейт красный на HEAD (DoD 1 не выполнен).**
  `cargo fmt --all -- --check` = exit 1, 14 блоков в трёх файлах
  (см. «Проверено»). Причина - порядок мержей: `ad084298` (гейты)
  отформатировал workspace, но мерж `063730a7`/ветки w3-w6 вернули
  `lib.rs`/`live.rs`/`rollback_manifest.rs` к непроформатированному
  состоянию. `acceptance-0.1.0.md` §6 эту регрессию зафиксировал и сам
  пометил «требует повтора `cargo fmt --all` и повторного гейта», но до
  `478cbff2` повтор не сделан. Продуктовый риск нулевой (только
  отступы), но гейт приёмки 0.1.0 на текущем дереве объективно красный:
  `DoD` 1 («fmt - exit 0») не закрыт. Лечится одним
  `cargo-msvc.cmd fmt --all` + повторным `fmt/clippy`-гейтом - правка
  вне зоны этого ревю (код не менялся).

### Medium

- **M1 (унаследовано, открыто).** `crates/gearport-cli/src/cmd/guard.rs:390-418`:
  `JournalFile::load`/`validate` не сверяют поле `version` с
  `JOURNAL_VERSION` - проверяются только пары `(key, name)` против
  `build_policy(&self.deny_ids)`. Безопасность журнала от чужих путей
  не страдает (проверка на месте), но журнал иной версии/семантики
  молча принимается. Требуется от волны 34 (она же в `wave34-review.md`
  M1), на HEAD не изменено.
- **M2 (унаследовано, открыто).** `packaging/winget/EightPaws.Gearport.yaml:32-36`:
  `InstallerSha256` = 64 нуля (плейсхолдер), `InstallerUrl` ведёт на
  неподтверждённый `Gearport-v0.1.0-windows-*.msi`, `Silent`/
  `SilentWithProgress` = `/passive` (для публикации - `/quiet`).
  Состояние задокументировано (`0.1.0-package.md`, `0.1.0-release.md` §4.2):
  заполнить и подтвердить перед первой публичной выкладкой; до выкладки
  не годится.
- **M3 (воспроизведено на HEAD).** Падения тестов, зафиксированные в
  `acceptance-0.1.0.md` §6, на `478cbff2` те же: `gearport-overlay`
  (4 теста: заголовки `Gearport ...` в коде против `Gearport ...` в
  тестах - бренд-строки волн 2, тесты не обновлены), `xtask` (2 теста
  `checkout_version_bump` - падение из-за глобального `core.hooksPath`
  хостовой машины; 1 тест `a_dev_bundle_fails_production_verification` -
  ожидание текста ошибки). Оба крейта в волнах 0.1.0 не менялись
  (кроме `Cargo.toml` в `ad084298`), но DoD 1 («тесты всех крейтов
  0 failed») этими падениями не выполнен.

### Low / наблюдения

- **L1 (унаследовано, открыто).** `crates/gearport-core/src/macros.rs:190-200`:
  `total_delay_ms()` - `sum()` без `saturating_*`; валидированный `Macro`
  даёт ≤ 600 000, но публичный конструктор `Macro { .. }` (поля публичны)
  теоретически обходит `Macro::new` и может переполниться в
  `u32`. Косметика.
- **L2.** `CHANGELOG.md`: запись 0.1.0 отсутствует, версия воркспейса
  `0.1.0` (унаследована от форка), релизная марка 0.1.0 ведётся отдельно
  (`VERSION=0.1.0`, теги запрещены до `release-plz`/`prerelease.yml`) -
  задокументировано в `acceptance-0.1.0.md` §2.3/§4.3; при выкладке
  синхронизировать.
- **L3.** `docs/reports/ui-0.1.0-main.png` - кадр из `dist/` сборки `b9cb5262`
  (0.1), честно помечен в `0.1.0-ui-screenshots.md` как «НЕ сборка 0.1.0»;
  для кадра 0.1.0 нужен пересборый `dist/` (`0.1.0-release.md` §4).
- **L4.** `docs/reports/demo-dry-run.log` фиксирует `commit: de3e5218` -
  лог снят до последних коммитов волны (косметика).
- **L5.** `0.1.0-gates.md`: на диске D: заканчивалось место (освобождено
  27 ГиБ через `cargo clean`); при повторных гейтах - риск
  прерванных сборок. Наблюдение хоста.
- **L6.** `478cbff2` (`RUST_MIN_STACK=16777216` в `.cargo/config.toml
  [env]`): корректно и дёшево - применяется к прогонам тестов/дево,
  релизные бинарники не затрагивает; инцидент `STATUS_STACK_OVERFLOW`
  в GPUI-тестах после роста ключей локалей закрыт (полный прогон
  `test --workspace` на HEAD зелёный, см. «Проверено»).
- **L7 (к сведению, не дефект).** `source: "проверить"` в 37 из 88 ответов
  советов (`mic-c310` 9/14, `c547`/`c310` 7/14, `g502x` 7/18, `common` 5/14,
  `g710` 2/14) - объявленная политика источника
  (`0.1.0-advice-content.md` §1.3: не подтверждено документом/кодом -
  `проверить`, формулировки без чисел). Перед публичной выдачей контента
  факты с этим марком стоит подтвердить.
- **L8.** `ast-grep`-правило `core-battery-health-reading-owner`
  (`crates/gearport-core/.ast-grep/rules/`) покрывает единый источник
  вердикта батареи (`from_reading`), зарегистрировано в `sgconfig.yml` -
  соответствует требованию AGENTS.md о гардах.

### Расхождения с отчётами

Существенных не найдено:

- `0.1.0-gates.md`: «fmt зелёный» противоречит HEAD, но
  `acceptance-0.1.0.md` §6 эту же регрессию фиксирует сам (соответствие
  отчётов между собой есть; H1 выше).
- Числа тестов в отчётах волн 33-35b и приёмки совпали с прогоном HEAD
  (17/17, 122, 411, 969, 907, 97+40, 1009 вместо 976 - рост из-за
 волн 35b, не расхождение; `gearport-core` 566 против 562 - старые +
  макросы).
- `8b0984c7`/`214786e6`/`334ca3ab`/`ca5d85e1`/`cb81b00b` - утверждения
  волн 33-34 (mio-патч `rev aa2fb046`, `allow-git` в `deny.toml`,
  `pointer_is_over_the_ring` с `is_overlay` + тесты, `build_policy`
  против `0x046d`, бэкапы/верификация `migrate live`) соответствуют
  коду на HEAD.
- `0.1.0-migrate-review-fixes.md`: все четыре находки `6edd8170`
  (Overlap до записи, восстановление `failed`-целей с бэкапом,
  уникальные метки бэкапов, пометка идемпотентности) на месте, тесты
  зелёные.

## Итог

Критических и высоких дефектов в коде волн 35/35b не найдено:
`migrate live` и `guard` защищены (отказ/`--confirm` до записи,
пересечение с конфиг-каталогами отклоняется, атомарная запись +
`sha256`-верификация + байтные бэкапы + откат по `manifest.json`;
политика `guard` нельзя подделать под Logitech HWID); макросы конечны
(лимиты, повтор - счётчик, рекурсии нет); новые UI-модули не паникуют
(`.unwrap`/`.expect` только в тестах). Высокий пункт один и он
процессный: формат-гейт красный на HEAD (H1) - лечится одним
`cargo fmt --all` и повторным гейтом. Средние три (версия журнала
`guard`, плейсхолдеры winget, падения `overlay`/`xtask`) - все три
известны из `acceptance-0.1.0.md` и на HEAD не закрыты. Все прогоны
компиляции и тестов по зонам волны - зелёные, кроме трёх
задокументированных целей.