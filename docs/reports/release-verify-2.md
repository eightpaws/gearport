# Release verification — 2 — wave25/w8

Date: 2026-12-28 (RTZ 2, UTC+03)
Tree: `D:\work\gearport-wt\w8`, branch `wave25/w8`, HEAD `e566fac0`
Toolchain: cargo 1.101.0 (6b5fa4792 2026-12-16), MSVC, через `D:\work\gearport\cargo-msvc.cmd`

## Build

`scripts\build-release.cmd` → exit 0. Лог: `build-release.log` (не коммитится).

- Step 1/4: `cargo build --release -p openlogi-cli -p openlogi-desktop` — Finished
  за 10m 09s (release, workspace `lto=fat`, `codegen-units=1`). Только
  некритичные предупреждения.
- Step 2/4: артефакты застажены в `dist\` (устаревшие `.exe` удалены
  предварительно).
- Step 3/4: встроенный smoke застаженного `openlogi-desktop.exe` — процесс
  жив через 8 s, завершён. OK.
- Step 4/4: `dist\MANIFEST.txt` записан.

`dist\` ранее отсутствовал — это чистый прогон на этой ветке; манифест
подтверждает сборку `e566fac0 (wave25/w8)`.

## Проверка артефактов (независимый пересчёт)

SHA-256 пересчитан Python `hashlib` на застаженных копиях (`dist\`) и на
результатах сборки (`target\release\`); оба совпадают с манифестом
(точный размер и дайджест, регистронезависимо):

| Артефакт | Размер (bytes) | SHA-256 |
|---|---|---|
| gearport.exe | 13 201 408 | `7AB17BEB958867FBFD4E3D813C894142EB0E8B8E382FD8160321A6FABC844756` |
| openlogi-desktop.exe | 43 094 528 | `76593507BB1165842E02689BB6DBDE526C60360382F979F7118DC27FF17BC52E` |

Манифест: `dist\MANIFEST.txt` = 691 байт:

```
gearport.exe 13201408 7AB17BEB958867FBFD4E3D813C894142EB0E8B8E382FD8160321A6FABC844756
openlogi-desktop.exe 43094528 76593507BB1165842E02689BB6DBDE526C60360382F979F7118DC27FF17BC52E
```

## Проверка манифеста на наличие данных хоста (CLEAN)

`dist\MANIFEST.txt` не содержит имени хоста, пути чекы, юзернейм — только
время генерации, commit/branch, версия, тулчейн, профиль и по артефакту
имя/размер/SHA-256. Проверка по подстрокам и паттернам:

- `hostname` / `COMPUTERNAME` (`megasuper`): не встречается
- `USERNAME` (`greensneak`): не встречается
- обсолютные пути (`[A-Za-z]:[\...]`), `gearport-wt`, `D:\`: не встречаются

## Smoke (smoke-launch.py)

```
python crates/openlogi-desktop/scripts/smoke-launch.py D:\work\gearport-wt\w8\dist\openlogi-desktop.exe 8
PASS: process stayed alive for 8s (no startup crash)
```

Процесс живёт минимум 8 секунд — подтверждение, что релизный бинарник не падает
на старте.

## Вердикт

- Артефакты в `dist\` соответствуют `e566fac0 (wave25/w8)`.
- Манифест проверен на корректность хэшей и на отсутствие дампов хоста.
- Релизные бинарники стартуют без падений.