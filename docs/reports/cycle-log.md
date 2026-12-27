# Журнал циклов Gearport (qwen4, 8 потоков)

## Wave1: 27.12 23:20 - 23:38 (18 мин)

- w1 (code-local, WP1 QA): exit 2, блокировка сжатия контекста, изменений нет. Ретрай в wave2.
- w2 (code-local, WP0 брендинг): exit 2, правки в worktree есть, но не закоммичены. Ретрай/доводка в wave2.
- w3 (code-cloud, WP2 devices): exit 2, блокировка сжатия, изменений нет. Ретрай в wave2.
- w4 (code-cloud, WP4 PR #2230): exit 0, коммит dcdd1d3f, 2 теста G502 X проходят, core 516 passed, agent-core 957 passed. Смержено (174c53ec).
- w5 (review-local, WP5 G710 spec): exit 0, коммит 2f151bfc. Смержено (aacac430).
- w6 (review-local, WP7 G HUB schema): exit 0, коммит 63e2f293. Смержено (6eb9e5f3).
- w7 (review-cloud, WP7 LGS settings): exit 0, коммит 3b7ef42b. Смержено (d8b10ba9).
- w8 (review-cloud, WP1 fixtures spec): exit 2, но коммит 9b8bd6f6 создан. Смержено (828c3fbf).

Причина сбоев w1/w2/w3/w8: по 2 одновременные сессии на одном профиле Hermes, конфликт блокировки сжатия контекста. Решение: созданы 4 копии профилей (code-local2, code-cloud2, review-local2, review-cloud2); в wave2 один профиль = одна сессия.

Метрики wave1 (vLLM /metrics, окно 1196 с):
- prompt 14 721 817 токенов, 12 309 tok/s prefill;
- generation 350 215 токенов, 292,8 tok/s суммарно;
- завершено 268 запросов.

Токены по state.db (4 профиля, 2 сессии на профиль, суммарно):
- input 8 980 066; output 165 593; reasoning 103 609; полезные (output - reasoning) 61 984.

## Wave2: старт 27.12 23:40, 8 потоков (по профилю на поток)

- w1 code-local: retry WP1 gearport-qa;
- w2 code-local2: доводка WP0 брендинга;
- w3 code-cloud: retry WP2 devices --json;
- w4 code-cloud2: контракт devinfo/migrate JSON;
- w5 review-local: ревью wave1;
- w6 review-local2: контракт migrate;
- w7 review-cloud: ревью G710-спеки;
- w8 review-cloud2: ревью fixtures-спеки.
