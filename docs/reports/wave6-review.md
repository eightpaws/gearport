# Wave6 review: 74a461fb

Диапазон: `e8e5f787..74a461fb` (12 коммитов, 18 файлов, +2637/-106).
Проверено в отдельном worktree `D:\work\gearport-wt\w6chk` (detached 74a461fb),
сборка/тесты - только `D:\work\gearport\cargo-msvc.cmd`.

## Найденные проблемы

### C1 (Critical): `gearport migrate detect --json` печатает не ту обложку, которую требует контракт

`docs/specs/migrate-contract.md` §1.1 и §8 (изменены в этой же волне,
00d2a768 "contracts-fix"; `devinfo-contract.md` §1 - то же требование):
вывод обязан быть обёрнут в `{"schema_version": 1, "ok": true, "data": {<DetectionReport>}}`,
причём `kind` - часть `data`, а не обложки.

Фактический код `crates/gearport-cli/src/cmd/migrate.rs::render`:
`report.to_json()` - голый `DetectionReport` (`schema_version`, `kind` на
верхушке, без `ok`, без `data`). Аналогично `gearport-migrate/src/main.rs`.

Хуже всего, что юнит-тест `render_json_is_contract_shaped`
(`crates/gearport-cli/src/cmd/migrate.rs`, mod tests) ассертит именно
нарушающую форму (`value["schema_version"]` на верхнем уровне) под
именем "contract shaped". Тесты зелёные, контракт нарушен - ложная
уверенность. В `crates/gearport-migrate/src/detect.rs` тесты
(`empty_report_shape`, `json_carries_no_secret_shaped_tokens`) тоже
проверяют голый отчёт без обложки.

Фикс: обёртка в `render`/`to_json` (или отдельный `envelope()` по образцу
`api/output.rs`) + правка обоих тестов.

### H1 (High): `cargo fmt --all -- --check` красный на 74a461fb

Падают (проверено на w6chk): `crates/gearport-cli/src/cmd/devices.rs`
(маркеры 206, 679),
`crates/gearport-legacy/src/{error:28,events:56,game_mode:120,led:108,lib:55,mapping:151}.rs`,
`crates/gearport-core/src/binding/gaming.rs:592`.

Файлы вне зоны волны 6: `git log e8e5f787..74a461fb -- <эти пути>` пуст -
дефект внесён коммитами wave3/wave4 (например 1a554dc1) и не починен в
волне 6. CI-джоба rustfmt на develop красная. Файлы самой волны 6
(`gearport-qa/src/differential.rs`, `gearport-cli/src/cmd/migrate.rs`)
fmt-чистые.

### M1 (Medium): `sandbox_apply.py` rollback/verify доверяют путям из state-файла

`cmd_rollback`/`cmd_verify` берут `state["sandbox"]` и `ent["target"]` из
JSON-состояния без повторной проверки `resolve_target`/`ensure_sandbox`:
при подмене или ручной правке state-файла `shutil.copyfile(ent["backup"],
target)` (строка 458) может записать за пределы песочницы. Это локальный
инструмент, риск низкий, но класс "проверять вход второй раз" нарушен.

### Наблюдения (не блокеры)

- `probe_common.py` - чёрный список имён (`name_is_secret`) только по
  названиям полей верхнего уровня; вложенные `config/secret`-поля не
  фильтруются. Для QA-утилиты приемлемо, зафиксировать в спецификации.
- `f3df0fb0 g710-usbpcap-plan` - документ; фиксация G710-001 в корпусном
  реестре сделана только после 74a461fb (5859e4eb) - на момент ревью
  `corpus_id`-диагностика не покрывает новый fixture.
- Exit-коды `detect` (0/2) соответствуют `migrate-contract.md` §7;
  `devinfo-contract.md` §1 делает для `migrate` явное исключение.

## Секреты

Полный дифф `e8e5f787..74a461fb` просканирован на `api_key/token/secret/
password/bearer/PRIVATE KEY/AKIA/ghp_/xox*`: совпадений нет.
`sha256`/`settings_db` в отчётах - хэши контента и пути, не секреты.
Утечек нет.

## Проверка (всё на 74a461fb, через D:\work\gearport\cargo-msvc.cmd)

- `test -p gearport-qa`: 26/26 OK; `test -p gearport-cli`: 226/226 OK;
  `test -p gearport-migrate`: 34/34 OK.
- `clippy -p gearport-qa -p gearport-cli -p gearport-migrate --all-targets
  -- -D warnings`: чисто.
- `fmt --all -- --check`: см. H1 (красный, файлы вне волны 6; файлы волны
  6 - чистые: `fmt -p gearport-qa -p gearport-cli -- --check` падает
  только на `devices.rs`).
- `python tools/tests/test_sandbox_apply.py`: 22/22 OK.

## Итог

Main - C1 (контракт `migrate detect --json` нарушен, тесты закрепляют
нарушение). H1 - fmt-ред, унаследованный от wave3/wave4. Секретов нет.
