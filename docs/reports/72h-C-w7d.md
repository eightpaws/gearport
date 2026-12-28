# 72h-C-w7d: приватность `devices --json` — закрытие находки §6.3

Дата: 28.12.2026. Ветка: `wave18/w7`, worktree `D:\work\gearport-wt\w7`,
база `7a859b05`. Зона: `crates/openlogi-cli/src/cmd/devices.rs`,
`crates/openlogi-camera/**` (только чтение). Источник:
`docs/reports/privacy-readonly-review.md` (28.12.2026).

## Что проверено (верификация отчёта по коду)

Отчёт `privacy-readonly-review.md` прямо пишет: «Критических или серьёзных
утечек данных нет» — градации high/critical в нём нет; зафиксированы три
открытых риска (§6). Проверил их по текущему дереву:

1. **§6.1 `redact_home` (Windows)** — подтверждается: `openlogi-desktop/src/
   services/diagnostics.rs` берёт `HOME`, на Windows он не задан. Зона
   `openlogi-desktop` — вне задачи, не тронут.
2. **§6.2 ключ `config.toml` с серийником** — подтверждается:
   `openlogi-core/src/device_order.rs` строит `serial:`-ключ. Зона
   `openlogi-core` — вне задачи, не тронут.
3. **§6.3 дружелюбные имена аудиоточек под `Suppress`** — подтверждается:
   `ENDPOINT_PRIVATE_FIELDS` в `devices.rs` не включал `name`;
   `AudioEndpointInfo::name` с хоста (`PKEY_Device_FriendlyName`) попадал в
   JSON как есть. Это единственная находка внутри заданной зоны — закрыта.

Отдельно проверил, что `list_microphones`/`list_headsets` не имеют
потребителей с сериализацией наружу, кроме `openlogi-cli devices`
(единственный потребитель в `crates/`) — утверждение §1 отчёта верно.

## Что исправлено

`crates/openlogi-cli/src/cmd/devices.rs`:

- `ENDPOINT_PRIVATE_FIELDS` расширено полем `name`: микрофонный friendly
  name — данные хоста, могут нести имя человека («Микрофон (Ирина)»);
  под `Suppress` теперь `null`, под `Redact` — `<redacted>`,
  `--include-private` оставляет как есть (диагностический путь).
- `CameraInfo::name` и `HeadsetInfo::name` **сознательно не тронуты**:
  имя камеры — USB-строка продукта, имена гарнитур берутся из статического
  реестра `openlogi-device-registry`, не с хоста, PII не несут. Зафиксировано
  в комменте над `HEADSET_PRIVATE_FIELDS`.
- Правка минимальна: поведение `--include-private`/`--redact-serial` не
  менялось, новые флаги не вводились.

Тесты (`devices.rs`):

- `private_camera_audio_fields_stay_null_by_default` — добавлен assert
  `microphones[0].name == null` и `headsets[0].name == "G735 …"` (имена,
  не являющиеся PII, переживают `Suppress`);
- `redaction_marks_private_camera_audio_fields` — `microphones[0].name ==
  "<redacted>"`;
- `the_camera_audio_sections_carry_all_three_lists` — под `Include`
  `microphones[0].name == "Микрофон (Realtek)"`.

## Проверка

- `D:\work\gearport\cargo-msvc.cmd test -p openlogi-cli -p openlogi-camera`
  → **exit 0**: `openlogi-cli` 289 passed / 0 failed, `openlogi-camera`
  80 passed / 0 failed (на 8 больше прежнего — прирост прошлых волн).
- `cargo-msvc.cmd fmt -p openlogi-cli -p openlogi-camera -- --check`:
  `devices.rs` чист; пять диффов в `cmd/receiver.rs` — предсуществующие
  (файл не менялся, откат не выполнялся).
- `cargo-msvc.cmd clippy -p openlogi-cli --all-targets -- -D warnings`:
  падает на зависимости — 11 ошибок в `gearport-migrate` (lib), совпадает
  с зафиксированным в `acceptance.md` (критерий 7, гейты красные до волн).
  `openlogi-cli` собственный компилируется (тесты выше), ошибок в
  `devices.rs` нет.
- `git status`: изменён только `devices.rs`; `openlogi-camera` не изменялся.

## Границы

`§6.1` и `§6.2` из `privacy-readonly-review.md` за пределами зоны
(`openlogi-desktop`, `openlogi-core`) — не исправлялись, зафиксированы
выше как подтверждённые. Рекомендация для следующей волны:
`redact_home` должен читать `USERPROFILE` на Windows; ключи конфига с
серийником — отдельная задача в `openlogi-core`.
