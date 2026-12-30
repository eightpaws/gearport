# Волна 50: аудит `gearport-desktop` + `gearport-overlay` (поток w8)

Дата: 29.12.2026. Основа: HEAD `6769d7b3`, ветка `wave50/w8`. Read-only: сборка,
тесты и изменения кода не выполнялись; находки верифицированы чтением и
`grep`/`sed`-цитатами. Облачные модели не использовались.

## Покрытие

| Метрика | Значение |
|---|---|
| Файлов `gearport-desktop/src` | 225 (99 618 строк) |
| Файлов `gearport-overlay/src` | 18 (7 221 строк) |
| Файлов с продакшн-кандидатами в сканере | 71 |
| Всего кандидатов сканера (прод) | 260 |
| Классы хитов | `let _ = {...}`, `.ok()`, `unwrap`, `expect`, `panic`, `spawn`, `persist_and_reload`, `index0` - разобраны по контексту |
| i18n: уникальных `tr!()`-ключей в зоне | 922 |
| i18n: ключей, отсутствующих в любой из 24 локалей | 0 |

## Подтверждённые находки

### w8-1 (P2) - движок обновления игнорирует канал

`crates/gearport-desktop/src/platform/updater.rs:156-171`

```rust
fn engine_updater(channel: UpdateChannel, cx: &mut Context<Updater>) -> Updater {
    ...
    let mut config = EngineConfig::new(version).verification(Verification::Checksum);
    let _ = channel;
    ...
    Updater::new(source, config, cx)
}
```

Сценарий: пользователь на Windows (ветка форка; `GitHubSource` - единственный
бэкенд) в Settings -> Updates выбирает канал Beta. Настройка коммитится и
показывается как "применится после перезапуска". После перезапуска тот же
`engine_updater` строит `GitHubSource::new(owner, repo)` без
`include_prereleases(...)` и без чтения `channels/<channel>/latest.json` -
движок предлагает тот же `releases/latest`, что и на Stable. Выбор канала на
движке не работает, хотя документация модуля (строки 31-34) обещает "the engine
reads that channel's manifest".

Как воспроизвести: выбрать канал Beta, перезапустить, запустить проверку -
получаем тот же результат, что и на Stable.

Тест: интеграционный тест на `channel_in_use == Beta` должен требовать
`include_prereleases(true)` или чтение `manifest_url` канала; сейчас проверка
невыполнима - канал не покидает `engine_updater`. Существующий тест
`a_picked_channel_commits_and_applies_at_the_next_launch` покрывает только
коммит настройки, не поведение движка.

### w8-2 (P2) - мастер импорта показывает сырой i18n-ключ

`crates/gearport-desktop/src/windows/import_wizard.rs:306,320 + 1073-1079`

```rust
306|  self.last_error = Some("import_wizard.status_agent_unavailable".to_string());
...
1073| let error_text: Option<SharedString> = view.last_error.as_ref().map(|error| {
1074|     let key = match error.as_str() {
1075|         "agent_unavailable" => "import_wizard.status_agent_unavailable",
1076|         "import_wizard.error_missing_sandbox" => "import_wizard.error_missing_sandbox",
1077|         other => return SharedString::from(other),
1078|     };
1079|     tr!(key)
```

В `last_error` кладётся полный ключ `import_wizard.status_agent_unavailable`,
но рендерер матчит только короткий `agent_unavailable` и полный
`import_wizard.error_missing_sandbox`. Значение
`import_wizard.status_agent_unavailable` падает в ветку `other` и показывается
в футере как есть.

Сценарий: запустить мастер импорта без агента/IPC (`AppState` не прочитан или
`sender.send` отклонён) - в футере вместо "The background agent is unavailable."
показывается литерал "import_wizard.status_agent_unavailable".

Как воспроизвести: `cargo run -p gearport-desktop`, остановить агент, открыть
мастер импорта - строка ошибки.

Тест: рендер `error_text` для входа `"import_wizard.status_agent_unavailable"`
должен возвращать `tr!("import_wizard.status_agent_unavailable")`; сейчас
падает в `other` и возвращает сырой ключ.

## Гипотезы (требуют подтверждения)

1. `platform/updater.rs:267-274` - `AUTO_RESTART_ARMED` одноразовый:
   `if !AUTO_RESTART_ARMED.swap(true, Ordering::SeqCst) { ... }`; после
   первого арминга ошибка `updater.update(cx, |updater, cx| updater.restart(cx))`
   молча дропается, повторного арминга нет - пользователь может застрять в
   `Staged`-состоянии без сигнала.
2. `windows/import_wizard.rs:305-307` - в первой ветке ошибки (`AppState::try_read`
   == `None`) нет `cx.notify()`, в отличие от второй ветки (строка 320) -
   UI не рефрешится, сырой ключ (w8-2) может не появиться.
3. `windows/settings/updates.rs:288` - "GitHub Releases" зашит без `tr!()`;
   возможно намеренное брендовое имя, но стоит перепроверить по контрактам
   i18n-правил.

## Ложные срабатывания

- `expect`-хиты в `state/disable_keys.rs` - все на строках 726+ при
  `#[cfg(test)]` на строке 669, это тесты.
- `let _ = channel;` (w8-1) мог бы выглядеть безобидным, но связка "доки
  обещают канал + тест не покрывает движок" делает это багом.
- Индексы `model_ids[0..2]`, `pair[0..1]`, `address[0..5]` - фиксированные
  массивы или `Vec` фиксированной длины, не паникуют.
- `let _ = (has_camera, cx);` (`windows/settings/permissions.rs:93`) и
  `drop(view)` (`permissions.rs:96`) - гасит предупреждения
  `clippy::needless_pass_by_value`, это не баг.
- `let _` в `services/ipc.rs`, `windows/add_device.rs:185`, `windows.rs:219` -
  команды/апдейты в `try_send`, потеря допустима по контракту сокета.
