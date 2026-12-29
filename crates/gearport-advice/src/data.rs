//! Вкомпилированные файлы советов: `(имя, JSON)`. Имя - ожидаемый
//! слаг устройства: данные живут в `data/<имя>.json`, а `include_str!`
//! вкомпилирует их в бинарь - ни сети, ни чтения с диска при работе.

/// Имена и содержимое всех файлов советов в порядке объявления.
pub const FILES: &[(&str, &str)] = &[
    ("common", include_str!("../data/common.json")),
    ("g502x", include_str!("../data/g502x.json")),
    ("g710", include_str!("../data/g710.json")),
    ("c547", include_str!("../data/c547.json")),
    ("c310", include_str!("../data/c310.json")),
    ("mic-c310", include_str!("../data/mic-c310.json")),
];
