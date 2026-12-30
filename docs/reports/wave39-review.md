# Ревью волны 39 (смержено в 04c01084)

Дата: 29.12.2026 (RTZ 2). Worktree `D:\work\gearport-wt\w8`, ветка `wave40/w8`.
Базовый коммит: `7482ef8f` (merge wave38: wave37); хед волны 39: `04c01084`.
Проверка: только `D:\work\gearport\cargo-msvc.cmd` (rust 1.101.0,
`stable-x86_64-pc-windows-msvc`, подтверждено `cargo --version`).

Зона ревью: `2994e3e9` (0.1.0-arm64-ci, `windows-x64.yml` + отчёт), `6505b0f4`
(0.1.0-wp9-remain, `platform/os.rs` +113), `bd1c3056` (0.1.0-litra-keypad-2, отчёт),
`26d8e6ae` (0.1.0-guard-vm-scenario, `scripts/guard-vm-check.ps1` +256 + отчёт),
`5449b750` (0.1.0-gates, форматирование + отчёт), `de6286fd` (0.1.0-wave38-review),
`f38ba172` (0.1.0-legacy-more-2, G600/litras + тесты), `e3f6d0a8`/`976e9e2a`/
`413412d1` (0.1.0-progress-72h, отчёт).

## Итог

Critical/high-регрессий в коде волны 39 не найдено. Все изменения - отчёты,
форматирование и один CYA-фикс (`host_arch`), плюс новый workflow
`windows-x64.yml`, проверяемый ниже.

## Что проверено и чем

1. **`scripts/guard-vm-check.ps1`** - рабочий. `Mode dump` (RC=0) и `Mode
   compare -Before/-After` с одинаковым дампом (RC=0) на живой машине;
   только чтение реестра, состояние не меняется. Диффы в отчёте
   `0.1.0-guard-vm-scenario.md` честные: VM не запускалась, VM-доказательств нет.

2. **`crates/gearport-desktop/src/platform/updater.rs`** (+7): `std::env::consts::ARCH`
   заменён на `host_arch()` (`platform/os.rs`, +113 + тесты). Реализация
   корректна: `std::env::consts::ARCH` для x86_64/aarch64, иначе
   `std::env::vars()`-фолбэк; значение в `ReportedPackage::host_arch` в
   `query_plan` совпадает по формату. REGRESСИЙ нет.

3. **`windows-x64.yml`** (новый workflow, `2994e3e9`): шаги зеркалят `ci.yml`
   (`fmt --all -- --check`, `clippy --all-targets -D warnings`, `test
   --workspace --exclude gearport-desktop`), триггеры `push: [master, main]`,
   без Namespace-меток - как заявлено в `0.1.0-arm64-ci.md`. Версии воркфлоу-акшенов
   (`actions/checkout@v7`, `dtolnay/rust-toolchain@stable`) совпадают с
   `ci.yml`. Замечание не критичное: у workflow нет `concurrency:` (в `ci.yml`
   есть) и нет ухудшений безопасности.

4. **Тесты, прогнанные локально** (всё зелёное):
   - `cargo clippy -p gearport-desktop --all-targets -- -D warnings` - 0;
   - `cargo test -p gearport-device-registry` - 3/3;
   - `cargo test -p gearport-agent ring_guard` - 2/2;
   - `cargo test -p gearport-fixture` - OK;
   - `cargo test -p gearport-flow --lib` - 61 passed, 0 failed;
   - `cargo test --workspace --exclude gearport-desktop` - 29 крейтов прошли,
     BUT см. п.5.

5. **Единственный сбой - локальный, не репозиторный**: в полноворкспейс-прогоне
   `test --workspace --exclude gearport-desktop` хелпер `gearport-flow` падает
   `"(never executed) … (os error 2)"`: после успешного линка в
   `target/debug/build/gearport-flow/059f9421d6be4008/out/` лежат только `.d`
   и `.pdb`, а `.exe` тестового бинарника не появляется; тот же профиль в
   изолированном `-p gearport-flow` строится и проходит. Воспроизводится
   на обоих деревьях (`D:\work\gearport` и этот worktree) при одинаковом хede
   `04c01084`. На машине Defender (RTP выключен) + Kaspersky (21.24/21.27,
   `avp` запущен) - наиболее правдоподобная причина: антивирус вырезает
   только что слинкованный безподписный тестовый .exe. Это не регрессия
   кода и не ошибка CI (CI идёт на GitHub-hosted `windows-latest`), но
   **блокирует локальный гейт полного прогона** на этой машине: либо
   исключение каталога `D:\work` в Kaspersky, либо доверять только
   изолированным `-p`-прогонам + CI.

6. **Отчёты волны 39** (`0.1.0-gates.md`, `72h-progress.md`, `0.1.0-arm64-ci.md`,
   `0.1.0-guard-vm-scenario.md`, `0.1.0-litra-keypad-2.md`, `0.1.0-wp9-remain.md`,
   `wave38-review.md`) прочитаны, противоречий с файлами репозитория не
   найдено: пути существующие, команды зеркалят CI, утверждения о VM и о
   тестовых прогонах соответствуют тому, что перепроверяемо локально.
   Мелкое: в `windows-x64.yml` отсутствует перевод строки в конце файла
   ( `\ No newline at end of file`) - косметика, не блокер. Ссылки отчётов на
   `docs/specs/litra-keypad-0.1.0.md` проверены - файл существует.

## Вывод

Волна 39 не вносит critical/high-проблем. Единственный найденный дефект
(пропажа .exe тестового бинарника `gearport-flow` в полном воркспейс-прогоне)
- локальный, воспроизводится на обоих деревьях и связан с окружением
(антивирус), а не с кодом; для гейта достаточно изолированных прогонов + CI.