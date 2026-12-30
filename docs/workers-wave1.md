# Волна 1: владение файлами (8 потоков qwen4)

Старт: 27.12.2026 23:20. Модель: только qwen4 :8103. Не более 8 потоков.
Каждый поток работает в своём worktree D:\work\gearport-wt\wN, ветка wp/wN. Мерж в develop только интегратором.

| Поток | Профиль | Worktree | Зона (файлы) | Задача |
|---|---|---|---|---|
| 1 | code-local | w1 | crates/gearport-qa/**, корневой Cargo.toml (единственный владелец) | WP1 каркас gearport-qa + replay фикстуры g502-x-lightspeed-001 |
| 2 | code-local | w2 | crates/openlogi-desktop/src/**, crates/openlogi-core/src/config/**, crates/openlogi-ui/** | WP0 брендинг Gearport, заголовок, app-id, путь конфига с миграцией |
| 3 | code-cloud | w3 | crates/openlogi-cli/src/** | WP2 подкоманда devices --json (read-only) |
| 4 | code-cloud | w4 | crates/openlogi-core/src/binding/gaming.rs, crates/openlogi-desktop/src/features/mouse/**, crates/openlogi-agent-core/** (минимально) | WP4 ребейз PR #2230 для G502 X |
| 5 | review-local | w5 | docs/specs/g710-protocol.md, docs/reports/72h-B-w5.md | WP5 спецификация протокола G710+ и план USBPcap |
| 6 | review-local | w6 | docs/specs/ghub-settings-schema.md, docs/reports/72h-B-w6.md | WP7 схема settings.db G HUB (read-only, без секретов) |
| 7 | review-cloud | w7 | docs/specs/lgs-settings.md, docs/reports/72h-B-w7.md | WP7 LGS реестр и файлы (read-only) |
| 8 | review-cloud | w8 | docs/specs/fixtures-replay.md, docs/reports/72h-B-w8.md | WP1 формат фикстур и replay, differential runner |

Запрещено: править чужие файлы, переименовывать крейты, пушить, мержить в develop, выводить секреты.
Сборки: только через D:\work\gearport\cargo-msvc.cmd из своего worktree, не более 4 сборок одновременно (потоки 1-4).
