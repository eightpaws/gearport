# Release verification — 3 — wave27/w8

Date: 2026-12-28 (RTZ 2, UTC+03)
Tree: `D:\work\gearport-wt\w8`, branch `wave27/w8`, HEAD `121565fa`
Toolchain: cargo 1.101.0 (6b5fa4792 2026-12-16), MSVC, через `D:\work\gearport\cargo-msvc.cmd`

## Build

`scripts\build-release.cmd` → exit 0. Лог: `build-release.log`.

- Step 1/4: `cargo build --release -p gearport-cli -p gearport-desktop` —
  Finished за 8m 42s (release, workspace `lto=fat`, `codegen-units=1`).
  Только некритичные предупреждения (unused `workspace.package.description`,
  dead_code `surface`/`value_entry`, unused dependency
  `gearport-permissions` в `gearport-desktop`).
- Step 2/4: артефакты застажены в `dist\` (устаревшие `.exe` удалены
  предварительно).
- Step 3/4: встроенный smoke застаженного `gearport-desktop.exe` — процесс
  жив через 8 s, завершён. OK.
- Step 4/4: `dist\MANIFEST.txt` записан (691 байт), commit `121565fa
  (wave27/w8)`, версия 0.9.0.

Предыдущие артефакты в `dist\` (сборка 14:03–14:08) перезаписаны свежей
сборкой этого прогона; манифест подтверждает `121565fa (wave27/w8)`.

## Package

`scripts\package-release.cmd` → exit 0. Лог: `package-release.log`.

- Предусловия в `dist\` проверены (gearport.exe, gearport-desktop.exe,
  MANIFEST.txt).
- `dist\gearport-0.1.zip`, 20 298 649 байт, содержит: `gearport.exe`,
  `gearport-desktop.exe`, `MANIFEST.txt`, `SHA256SUMS.txt`.
- Сайдкар `dist\gearport-0.1.zip.sha256`:
  `B47EC9508EB4C85741A897BBC7F3571F0A94FA7A95E556A019BAB9F63AA65ECF  gearport-0.1.zip`.
- Скрипт сам развернул архив и сверил каждый entry по `SHA256SUMS.txt` —
  разопадений нет.

## Независимый пересчёт хэшей (Python hashlib)

SHA-256 пересчитан на застаженных копиях (`dist\`) и на результатах
сборки (`target\release\`); оба совпадают с манифестом (точный размер и
дайджест, регистронезависимо):

| Артефакт | Размер (bytes) | SHA-256 |
|---|---|---|
| gearport.exe | 13 439 488 | `3E1AA956064EF857C97071210F26E7EECA27AD5BA12A88D32DF7D8D974B94F41` |
| gearport-desktop.exe | 43 406 336 | `5DA3EF11B6FCD5C96C16F3388EB8589CF49CAE717109B929973DD2787A01A566` |

Хэши внутри `SHA256SUMS.txt` (заставленные копии) совпадают; хэш
распакованного `MANIFEST.txt` из архива тоже совпадает с застенного.

`dist\MANIFEST.txt` (691 байт):

```
gearport.exe 13439488 3E1AA956064EF857C97071210F26E7EECA27AD5BA12A88D32DF7D8D974B94F41
gearport-desktop.exe 43406336 5DA3EF11B6FCD5C96C16F3388EB8589CF49CAE717109B929973DD2787A01A566
```

## Проверка манифеста на наличие данных хоста (CLEAN)

`dist\MANIFEST.txt` не содержит имени хоста, пути чекы, юзернейм —
только время генерации, commit/branch, версия, тулчейн, профиль и по
артефакту имя/размер/SHA-256. Проверка по подстрокам и паттернам:

- `megasuper` (hostname): не встречается
- `greensneak` (USERNAME): не встречается
- абсолютные пути (`[A-Za-z]:[\\/]`), `gearport-wt`, `D:\`: не встречаются

## UI-проверка (окно)

Застаженный `dist\gearport-desktop.exe` запущен, ожида 8 s:

```
MainWindowTitle=[Gearport]
Responding=True
alive_after_8s=True
still_alive_after_kill=False
```

Окно создано, заголовок «Gearport», процесс отзывчив и был завершён
после проверки.

## CLI-проверка

`dist\gearport.exe --version` → `gearport 0.9.0`, exit 0.

## Smoke (smoke-launch.py, 6 s)

```
python crates/gearport-desktop/scripts/smoke-launch.py D:\work\gearport-wt\w8\dist\gearport-desktop.exe 6
PASS: process stayed alive for 6s (no startup crash)
```

exit 0 — релизный GUI-бинарник не падает на старте.

## Вердикт

- Артефакты в `dist\` соответствуют `121565fa (wave27/w8)`.
- `dist\gearport-0.1.zip` собран, верифицирован (разворачивание + ре-хэш),
  сайдкар-хэш совпадает.
- Манифест проверен на корректность хэшей и на отсутствие дампов хоста.
- GUI-бинарник стартует, окно «Gearport» живо, CLI отвечает
  `gearport 0.9.0`.