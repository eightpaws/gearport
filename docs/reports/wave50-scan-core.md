# Wave 50 — Аудит кода: `crates/gearport-core`

- Branch: `wave50/w3`
- Date: 2026-12-29
- Scope: `crates/gearport-core` (config, bindings, identity, paths, macros, device model)
- Method: grep/паттерн-поиск по репозиторию `unwrap/expect/panic/todo/unreachable/let _ =/.ok().flatten()/
  [a..b]/as-casts/checked-арифметика/serde-десериализация/cfg-gated пути`, затем ручное чтение
  каждого кандидата вне тестов. Код не менялся, сборка не запускалась.

## Finding

### w3-1 — P2 — `DpiCapabilities`/`DpiInfo`: Deserialize обходит проверку на пустой список, `min()`/`max()` паникуют

- `crates/gearport-core/src/hid/dpi.rs:63-97`
- Цитата:

```rust
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DpiCapabilities {
    values: Vec<Dpi>,
}

impl DpiCapabilities {
    pub fn new(values: Vec<u16>) -> Result<Self, WriteError> {
        ...
        if values.is_empty() {
            return Err(WriteError::EmptyDpiList);
        }
        Ok(Self { values })
    }

    /// Minimum supported DPI.
    #[must_use]
    pub fn min(&self) -> Dpi {
        self.values[0]
    }

    /// Maximum supported DPI.
    #[must_use]
    pub fn max(&self) -> Dpi {
        self.values[self.values.len() - 1]
    }
```

- Сценарий сбоя: инвариант «список непустой» проверен только в `new()`. Десериализация
  (TOML/JSON/bincode) заполняет приватное поле `values` напрямую, поэтому
  `DpiCapabilities { values: [] }` строится без ошибки. `DpiInfo` этот тип вложенно
  (`crates/gearport-core/src/hid/dpi.rs:159-165`), и `DpiInfo` едет по IPC-каналу
  (`read_dpi`, `crates/gearport-ipc/src/ipc.rs:1032`). Любое испорченное
  значение `values = []` на приёме приводит к панике индексации в `min()`/`max()`/
  `nearest()`. GUI уже вызывает `capabilities.min()`/`capabilities.max()`
  (`crates/gearport-desktop/src/features/pointer/dpi.rs:100-101, 213, 281-282, 311-313`).
  Для доверенного агента риск невелик — поэтому P2, не P1, — но это дыра
  тип-инварианта, расходящаяся с практикой остальных типов этого крейта:
  `RingAction`, `KeyTrigger`, `Macro` проверяют себя в `try_from`/`TryFrom` и
  десериализруются только в валидном виде (см. тест
  `crates/gearport-core/src/binding/action_ring.rs:573`, где `ShowActionsRing`
  отвергается на десериализации).
- Воспроизведение:

```rust
let info: DpiInfo = toml::from_str(
    "current = 400\n[capabilities]\nvalues = []"
).unwrap();
info.capabilities.min(); // panics: index out of bounds
```

- Предлагаемый тест: десериализовать `DpiInfo`/`DpiCapabilities` с пустым
  `values` и потребовать `Err` (или хотя бы отсутствие паники в `min()` —
  например, через `Option`), либо проверка через `#[serde(try_from = ...)]`,
  как сделано для `RingAction` и `BareModifiers`.

## Гипотезы (не подтверждены как баг)

- H1 — `crates/gearport-core/src/color.rs:56-64`: `Rgb::from_str` принимает
  `"+xxxxx"` (6 символов с ведущим `+`): `u32::from_str_radix` допускает знак,
  так что строка вида `"+ff000"` проходит как валидный цвет вопреки ошибке
  «expected 6 hex digits». Практического сбоя нет (значение остаётся у
  допустимого диапазона), это лакуна валидации, а не паника.
- H2 — `crates/gearport-core/src/config/key_trigger.rs:81-118`: `KeyTrigger`
  публично конструируется с произвольным `keycode` (`crate`-потребители,
  например `crates/gearport-desktop/src/features/keyboard/function_row/key_points.rs:618`);
  `Display`/`Serialize` для неизвестного keycode вернут ошибку формата
  (`ok_or(std::fmt::Error)`), а не паника — но ошибка всплывёт далеко от места
  постройки. Все текущие потребители берут keycode из `FunctionKey`, так что
  путь не достигнут.
- H3 — `crates/gearport-core/src/device_order.rs:313-318`: `receiver_key_is_valid`
  принимает `slot` с ведущим `+` (`"+5".parse::<u8>() == Ok(5)`), так что
  `receiver:abc:slot:+5` валидируется как ключ slot 5. Косметика парсинга, не
  сбой.

## Отклонённые кандидаты (ложные срабатывания)

- `panic!`/`unreachable!` в `settings.rs:349-441`, `hid/smartshift.rs`,
  `hid/pointer_speed.rs`, `hid/sidetone.rs` — все внутри `const MIN/MAX/DEFAULT`
  со статически известными валидными границами (compile-time проверка) и внутри
  `#[cfg(test)]`.
- `action_ring.rs:307` `.expect("default ring actions must be valid")` — статический
  массив действий, `#[expect(clippy::expect_used)]` с обоснованием; достигается
  только в `Default` с захардкоженными валидными значениями.
- `action_ring.rs:97-98` `.toward()` — `rem_euclid(8)` на
  `round(atan2/π·4)` ∈ [-4,4]; NaN-вход сатурается в 0 через `as i32`.
- `key_trigger.rs:113` `key_part[0]` — `split('+')` не пуст, пустые сегменты
  отсеяны выше.
- `device/light.rs::percent_for_native` — деление на `span` защищено
  `if span == 0 { return Some(0) }`; `native_for_percent` — вход ≤ 100,
  `raw ≤ max` по построению, `u16::try_from().ok()`.
- `device_order.rs` `direct_route_of_key`/`PhysicalDeviceKey::parse` — все
  парсеры возвращают `Option`, `u16::from_str_radix().ok()` включён.
- `macros.rs::validate` — лимиты шагов, задержек, `repeat` и суммарного бюджета
  проверяются явно, `saturating_add`; `total_delay_ms` не переполняется при
  валидированном входе.
- `config/file.rs` `save()` — `try_lock`, атомарная запись, бэкапы, защита от
  конфликта ревизии; `write_atomic` через `AtomicWriteFile`.
- `diagnostics.rs` — `let _ = writeln!(out, …)` на `String`-буфер (не может
  пасть).
- Все `expect`/`unwrap` в тест-модулях (`binding/tests.rs`, `config/tests/*`,
  инлайн-тесты) — вне зоны.

## Покрытие

- Просмотрено файлов: ~55 `.rs` в `crates/gearport-core/src` (все не-тестовые
  модули зоны перечислены и либо прочитаны, либо покрыты паттерн-сканом).
- Проверено строк: 29 997 (весь крейт, включая тесты); 24 539 — не-тестовый код.
- Кандидатов по паттернам: ~210 совпадений `unwrap/expect/panic/let _ =/.ok()/
  as-cast/индексация`; после отсева тестов и `#[expect]`-обоснований на
  ручное чтение взято ~20 фрагментов.
- Находок: 1 (P2 = 1; P0 = 0; P1 = 0), 3 гипотезы.
- Ложных срабатываний отобрано и отброшено: >190 (тесты, конст-паники,
  обоснованные `expect`, защищённые арифметики).

Итог: крейт написан с большим вниманием к тип-инвариантам; единственная
реальная дыра — десериализационный обход непустого списка в `DpiCapabilities`.