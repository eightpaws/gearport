# WP0 — проверка базовой сборки на Windows

Дата: 27.12.2026. Проверка окружения, код не менялся, коммитов нет.
База: форк eightpaws/gearport (Gearport), коммит fe60c43f.

## 1. Тулчейн

Путь: `C:\Users\Greensneak\.cargo\bin` — в PATH не добавлен, команды находились
только после `export PATH="/c/Users/Greensneak/.cargo/bin:$PATH"`.

```
rustc 1.101.0 (4fe83d837 2026-12-22)
cargo 1.101.0 (6b5fa4792 2026-12-16)
rustup default: stable-x86_64-pc-windows-gnu (active, default)
```

Активен **gnu-хост**, причём `rustup show` сообщает, что toolchain
переопределён `D:\work\gearport\rust-toolchain.toml` (`channel = "stable"`,
компоненты rustfmt+clippy) — то есть внутри репо всегда используется gnu-сборка
stable, target `x86_64-pc-windows-gnu` единственный установленный.

## 2. MSVC Build Tools — отсутствуют полностью

- `vswhere.exe` не найден: каталога
  `C:\Program Files (x86)\Microsoft Visual Studio\Installer` нет.
- Поиска `cl.exe` / `link.exe` под `Program Files (x86)/Microsoft Visual Studio`
  и `Program Files/Microsoft Visual Studio` — пусто.
- Windows Kits нет (`C:\Program Files (x86)\Windows Kits` отсутствует).
- msys64 нет.

## 3. cargo check -p gearport-core

Команда: `cargo check -p gearport-core` (из D:\work\gearport, gnu toolchain).

Зависимости начали компилироваться (toml, thiserror, regex и др.), сборка
упала на `getrandom` и `windows-sys`:

```
error: error calling dlltool 'dlltool.exe': program not found
error: could not compile `getrandom` (lib) due to 1 previous error
error: could not compile `windows-sys` (lib) due to 1 previous error
```

Причина: для `x86_64-pc-windows-gnu` при линковке статических lib-таргетов
rustc вызывает `dlltool.exe` из binutils mingw-w64, а mingw-w64 gcc/binutils
не установлен (в Git for Windows их тоже нет — проверено).

## 4. Главный вывод

Базовая сборка сейчас **заблокирована дважды**:

1. Нет MSVC Build Tools (нет vswhere/cl.exe/link.exe/Windows SDK) — апстрим
   Gearport целится в `x86_64-pc-windows-msvc` (см. WP9: MSI x64/ARM64),
   без него MSVC-сборка невозможна.
2. Текущий gnu-тулчейн неработоспособен: нет mingw-w64 binutils (`dlltool.exe`),
   `cargo check` падает даже на чистом `-p gearport-core`.

### Что нужно доустановить (вариант A — рекомендуемый, MSVC)

1. VS Build Tools: `winget install Microsoft.VisualStudio.2022.BuildTools`
   + workload `Microsoft.VisualStudio.Workload.VCTools` (включает MSVC
   compiler, Windows SDK; ~2-4 ГБ) — либо инсталлятором с галкой
   «Desktop development with C++».
2. Добавить MSVC target: `rustup target add x86_64-pc-windows-msvc`
   (и при желании сделать его default / прописать в rust-toolchain.toml
   `targets = ["x86_64-pc-windows-msvc"]` — решение за WP0).
3. Повторить `cargo check -p gearport-core` под msvc.

Итого доустановить: VS Build Tools (C++ workload + Windows SDK), rustup target
x86_64-pc-windows-msvc. Тяжёлых установок не выполнял — по условию только
фиксация.

### Вариант B (не рекомендуется) — починить gnu

Поставить mingw-w64 (msys2: `pacman -S mingw-w64-x86_64-toolchain`, ~1-2 ГБ)
и положить его bin в PATH. Работает для check, но апстримный CI и MSI-упаковка
идут через MSVC — gnu останется вторым сортом и будет расходиться с CI.

## 5. Замечания для WP0 дальше

- `.cargo/bin` не в PATH — для CI/скриптов либо добавить в PATH, либо
  вызывать по абсолютному пути.
- `rust-toolchain.toml` не фиксирует targets и host — при переходе на MSVC
  стоит указать `targets` явно.
- Проверка ограничена `gearport-core` (чистые типы, без I/O) — после установки
  MSVC имеет смысл прогнать ещё `gearport-hid`/`gearport-agent` как первые
  платформенные крейты.


## Дополнение 27.12.2026 23:06

MSVC Build Tools установлены (MSVC 14.44.35207, Windows SDK 10.0.1.06100.0), тулчейн stable-x86_64-pc-windows-msvc установлен.
Причина прошлой ошибки link: в git-bash /usr/bin/link перебивал MSVC link.exe. Решение: запускать cargo через `D:\work\gearport\cargo-msvc.cmd` (вызывает VsDevCmd.bat, выставляет LIB/INCLUDE, RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-msvc) и с CRLF.
Проверка: `cargo-msvc.cmd check -p gearport-core` -> EXIT 0, 16,77 с. Установщик VS Build Tools ещё завершает работу.


## Дополнение 27.12.2026 23:09

`cargo-msvc.cmd check --workspace` -> EXIT 0 за 2 м 05 с. Ошибок нет. Warnings: неиспользуемые зависимости gearport-permissions в gearport-desktop, gearport-inject в gearport-hook, gearport-hook в gearport-overlay, gearport-core в gearport-ui (4 manifest warning апстрима, не наши).

## Дополнение 27.12.2026 23:10

`cargo-msvc.cmd test -p gearport-core` -> EXIT 0 за 16,33 с. test result: ok. 514 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.55s; test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

## Дополнение 27.12.2026 23:11

`cargo-msvc.cmd check --workspace --all-targets` -> EXIT 0 за 52,91 с, только 5 manifest warning апстрима о неиспользуемых зависимостях. Все цели (lib, bin, tests, benches, examples) компилируются.
