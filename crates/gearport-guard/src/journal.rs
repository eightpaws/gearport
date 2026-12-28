//! Журнал применённой политики (§9 спеки): путь+имя → старое значение
//! («отсутствовало» до применения). Журнал — единственный путь
//! откатa: без него `rollback` не выполняется ([`crate::apply`]).

use serde::{Deserialize, Serialize};

/// Одна строка журнала: что было до записи.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JournalEntry {
    /// Путь реестра (как в политике).
    pub key: String,
    /// Имя значения.
    pub name: String,
    /// Старое значение; `None` — значения не было.
    pub previous: Option<u32>,
}

/// Журнал целиком: записывается на диск вызывающей стороной (§9 п.1-3,
/// JSON); в этом крейте остаётся как данные.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RollbackJournal {
    /// Записи по порядке применения (обратный порядок — порядок
    /// откатa через [`crate::apply::rollback_journal`]).
    pub entries: Vec<JournalEntry>,
}
