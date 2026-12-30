# Этап разработки 29.12 закрыт

Состояние: ветка `develop`, хед `04713100` (merge wave45/w8). Рабочее
дерево по коду чистое (untracked: `metrics/`, `docs/workers-wave1.md`).

Все теги версий, выданные волнами 0.2/0.2.1/0.3-alpha, сняты по
требованию владельца: релизов нет до живой приёмки 0.1 на железе.
Остался исходный тег `0.1`.

Проверки на этом хеде: `cargo-msvc.cmd check --workspace` - OK;
`fmt --all -- --check` - OK; `clippy -D warnings` по ключевым крейтам - OK;
тесты: gearport-desktop 1024, gearport-cli 441, gearport-migrate 125,
gearport-legacy 123, gearport-advice 19, gearport-guard 17,
gearport-ui 7 - 0 failed.

Живая приёмка (только чтение): `devices --json` видит C547 + слот 1
G502 X, G710+, C310; `mic list`, `guard status`, `migrate detect`
отрабатывают; `battery health` = Unknown (нет напряжения в инвентаре);
`receiver slots` не читает слоты при запущенном G HUB.

Не проверено на железе: живая запись G710+ (game mode/LED/remap),
pair/unpair C547, макросы/профили в UI, запись Litra, Options+ на
реальном settings.db, guard apply на VM, legacy G110/G500/G600/G602/G700.

Следующий шаг: поиск ошибок в коде (баг-хантинг), затем живые
испытания 0.1 по чек-листу с подтверждением владельца.
