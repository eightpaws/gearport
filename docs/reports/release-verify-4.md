# Release verification — 4 — wave28/w8

Date: 2026-12-28 (RTZ 2, UTC+03)
Tree: `D:\work\gearport-wt\w8`, branch `wave28/w8`, HEAD `0d0f1132`
Toolchain: cargo 1.101.0 (6b5fa4792 2026-12-16), MSVC, через `D:\work\gearport\cargo-msvc.cmd`

## Build

`scripts\build-release.cmd` → exit 0. Лог: `build-release.log`.

- Step 1/4: `cargo build --release -p openlogi-cli -p openlogi-desktop` —
  Finished за 9m 02s (release, workspace `lto=fat`, `codegen-units=1`).
  Только некритичные предупреждения: unused `workspace.package.description`,
  dead_code `surface`/`value_entry` в `openlogi-desktop`, unused dependency
  `openlogi-permissions` в `openlogi-desktop`.
- Step 2/4: артефакты застажены в `dist\` (устаревшие `.exe` собранной
  14:31–14:37 удалены предварительно).
- Step 3/4: встроенный smoke застаженного `openlogi-desktop.exe` — процесс
  жив через 8 s, завершён. OK.
- Step 4/4: `dist\MANIFEST.txt` записан, commit `0d0f1132 (wave28/w8)`,
  версия 0.9.0, тулчейн прочитан из обёртки, не продублирован вручную.

## Package

`scripts\package-release.cmd` → exit 0. Лог: `package-release.log`.

- Предусловия в `dist\` проверены (gearport.exe, openlogi-desktop.exe,
  MANIFEST.txt).
- `dist\gearport-0.1.zip`, 20 392 258 байт, содержит: `gearport.exe`,
  `openlogi-desktop.exe`, `MANIFEST.txt`, `SHA256SUMS.txt`.
- Сайдкар `dist\gearport-0.1.zip.sha256`:
  `8DA9AF2A62C01410E3538D9A5D06D006C0F241088DB0B0302A9418F238E9DE61  gearport-0.1.zip`.
- Скрипт сам развернул архив и сверил каждый entry по `SHA256SUMS.txt` —
  разопадений нет.

## Независимый пересчёт хэшей (Python hashlib)

SHA-256 пересчитан на застаженных копиях (`dist\`) и на результатах
сборки (`target\release\`); оба совпадают с манифестом (точный размер и
дайджест, регистронезависимо):

| Артефакт | Размер (bytes) | SHA-256 |
|---|---|---|
| gearport.exe | 13 467 648 | `A38B5882B5A34BD9F8D0ADDF34808CD1BCE23A3B1312BA4EE6C0655A445ABD5C` |
| openlogi-desktop.exe | 43 722 240 | `0B7E6B724689A51A1C753AF71C261A4D43865A9E676ABC9A74118A1F6A95F6AD` |

Хэши внутри `SHA256SUMS.txt` (заставленные копии) совпадают; хэш
распакованного `MANIFEST.txt` из архива тоже совпадает (`E9CC1164…F9E7B`,
полный: `E9CC116405D702204FB110850CC004C661EE63E11652E31F2798BA32E6859E7B`).
Сайдкар-хэш архива пересчитан независимо — совпадает с записанным.

## Проверка манифеста на наличие данных хоста (CLEAN)

`dist\MANIFEST.txt` не содержит имени хоста, пути чекы, юзернейм —
только время генерации, commit/branch, версия, тулчейн, профиль и по
артефакту имя/размер/SHA-256. Проверка по подстрокам и паттернам:

- `megasuper` (hostname): не встречается
- `greensneak` (USERNAME): не встречается
- `gearport-wt`, абсолютные пути (`d:\`, `c:\`, `users\`, `d:/`, `c:/`):
  не встречаются

## UI-проверка (окно)

Застаженный `dist\openlogi-desktop.exe` запущен, ожида 8 s:

```
MainWindowTitle=[Gearport]
Responding=True
alive_after_8s=True
still_alive_after_kill=False
```

Окно создано, заголовок «Gearport», процесс отзывчив и был завершён
после проверки.

## CLI-проверка

`dist\gearport.exe --version` → `openlogi 0.9.0`, exit 0.

## Smoke (smoke-launch.py, 6 s)

```
python crates/openlogi-desktop/scripts/smoke-launch.py D:\work\gearport-wt\w8\dist\openlogi-desktop.exe 6
PASS: process stayed alive for 6s (no startup crash)
```

exit 0 — релизный GUI-бинарник не падает на старте.

## Вердикт

- Артефакты в `dist\` соответствуют `0d0f1132 (wave28/w8)`.
- `dist\gearport-0.1.zip` собран, верифицирован (разворачивание + ре-хэш),
  сайдкар-хэш совпадает.
- Манифест проверен на корректность хэшей и на отсутствие дампов хоста.
- GUI-бинарник стартует, окно «Gearport» живо, CLI отвечает
  `openlogi 0.9.0`.