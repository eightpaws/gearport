# 72h-B-w8f: карта кода v6 после волны 16 (WP-документация)

Дата: 28.12.2026. Worktree: `D:\work\gearport-wt\w8`, ветка
`wave17/w8` (база `179ea8c0` - merge `wave16: wave16/w8`).
Зона: `docs/GEARPORT-CODE-MAP.md`, этот отчёт. Код не менялся.

## Что сделано

`docs/GEARPORT-CODE-MAP.md` обновлён с v5 (срез `ad9b0ff2`, хвост
волны 14) до v6 (срез `179ea8c0`, хвост волны 16):

1. **Объём**: 409 094 строк Rust (было 406 910, `find crates xtask ...
   | xargs cat | wc -l`); 5 672 тест-атрибута (было 5 635, методика -
   `git grep -E` по `crates`/`xtask` на двух ревичах: `ad9b0ff2` =
   5 636, `HEAD` = 5 672, дельта +36; расхождение ±1 строки -
   счёт по строкам против атрибутов); `tools/`: 8 Python-модулей + 5
   тест-файлов (было 7 + 4); фикстуры 21 + 1 - без изменений.
2. **Таблица крейтов (§1)** - свежие строки/атрибуты/прогоны:
   `gearport-device` 60 121/891 (891/891, свежий прогон; `pairing/
   requests.rs`), `gearport-cli` 15 828/284 (282/284, 2 атрибута под
   `#[cfg(unix)]`; `camera_audio` в `devices --json`), `gearport-
   migrate` 7 454/100 (100/100; `rollback_manifest`), `gearport-
   camera` 9 130/140 (80/80, волна 15; `inventory.rs`), `gearport-
   legacy` 2 944/71, `gearport-qa` 1 907/40 (код с волн 13/15 не
   менялся, прогоны - волна 15), `xtask` 204.
3. **Новый раздел 1.4** - что нового после v5: волна 15 (`inventory.rs`
   643 строки + MMDevice, `migrate plan --source ghub|lgs`,
   `--fixture`-конвертер, `convert` с детектом конфликтов,
   `security-fixes`, `wave15-review` с M1/L1/L2) и волна 16 (камера/
   микрофоны/гарнитуры в `devices --json` - WP6; `pairing::requests` -
   WP3, единый владелец байтов; `rollback_manifest` - WP7;
   `vendor_autostart_audit.py` - 21 тест, реальный прогон 11 находок;
   спека `camera-audio-cli.md`; `wave15-review`, `autoinstall-review`,
   `ci-final`).
4. **Раздел 5/5.1** - WP-статусы: **WP3** новая строка - `pairing/
   requests.rs` (чистые энкодеры `ReceiverRequest`/`slot_read`,
   891/891); **WP6** - было «нет данных в дереве», стало «есть
   (волна 16)»: `camera_audio` + `camera-audio-cli.md` (`details` и
   `AgentSnapshot` - не v1, `Microphone` в `DeviceKind` нет); WP2
   (+`requests::slot_read`), WP7 (100/100, `rollback_manifest`),
   WP14 (частично: спека + `vendor_autostart_audit.py`, применение не
   реализовано).
5. **Раздел 7** - хвосты волн 15/16 с хешами (`104eb033`…`06c5acdc`,
   `20699ef4`…`179ea8c0`), волна 17 - этот документ.
6. **Раздел 8** - свежие прогоны (ниже) и сводка пересчитана:
   1 273 зелёных Rust + 139/139 Python; с волн 8/13/15 - 3 054 имени
   прогонов, 3 053 зелёных (единственное падение - `gearport-
   desktop`, не волновое).

## Чем проверено

Только `D:\work\gearport\cargo-msvc.cmd`, из `D:\work\gearport-wt\w8`,
28.12.2026 (свежие прогоны - волна 17):

- `test -p gearport-cli --no-fail-fast` - 282/282, 0 failed (2
  атрибута из 284 не исполняются на Windows: `#[cfg(unix)]` в
  `cmd/diag/controls.rs:248` и `cmd/fixture/record_case.rs:478`).
- `test -p gearport-device --no-fail-fast` - 891/891, 0 failed
  (включая 7 тестов `pairing::requests`).
- `test -p gearport-migrate --no-fail-fast` - 100/100, 0 failed
  (включая 6 тестов `rollback_manifest`).
- `python -m unittest discover -s tools/tests` - 139/139 OK
  (27 + 17 + 22 + 52 + 21).
- Статика: `git grep -E '#\[(tokio::|gpui::)?test(\(|\])'` на
  `ad9b0ff2` и `HEAD` (5 636 / 5 672, дельта по крейтам: cli +9,
  device +7, migrate +12, остальные 0 - по файлам волн 15-16);
  `find crates xtask -name '*.rs' | xargs cat | wc -l` = 409 094.
- `gearport-core` 529/529, `gearport-device-registry` 30/30,
  `gearport-desktop` 945/946, `gearport-flow` 86 - по прогонам волн
  8/13; код этих крейтов в волнах 15-16 не менялся
  (`git diff --name-only ad9b0ff2..HEAD -- crates`: правки только в
  `gearport-migrate`, `gearport-camera`, `gearport-cli`,
  `gearport-device`). `gearport-camera` 80/80 - по прогону волны 15
  (`wave15-review`).
- Чтения сверены с деревом: `pairing/requests.rs` - `ReceiverRequest`,
  `slot_read`; `slots.rs` - `requests::slot_read` вместо
  `PAIRING_SUB_REGISTER_BASE`; `rollback_manifest.rs` - `Rollback-
  Manifest`/`write_manifest`/`read_manifest`/`rollback`; `devices.rs` -
  `camera_audio_sections`/`project_private_fields`; `vendor_autostart_
  audit.py` - `--mock`, `--markdown`, `--json`; `tools/tests/` - 5
  файлов; `camera-audio-cli.md` - волна 16/w8, `72h-C-w3f`, `72h-C-
  w1f`, `72h-D-w4i` - отчёты волн 15-16 прочитаны целиком.

Хеши волн 15/16 взяты из `git log` дерева, не из памяти.

## Откат

`git revert` коммита `wave17: code-map-v6` - затрагивает только
`docs/GEARPORT-CODE-MAP.md` и этот отчёт.

## Коммит

`wave17: code-map-v6` - `git add -A` в зоне волны:
`docs/GEARPORT-CODE-MAP.md`, `docs/reports/72h-B-w8f.md`.