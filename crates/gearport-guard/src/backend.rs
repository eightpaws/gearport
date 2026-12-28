//! Абстрактный бэкенд реестра для [`crate::apply`]. Реальный `winreg`
//! сюда не подключается: крейт не знает хост. Бэкенды получают путь
//! и имя значения строками и отвечают `RegValue`; [`MemoryBackend`] —
//! тестовый бэкенд (walk-и на `HashMap`).

use std::{
    collections::BTreeMap,
    error::Error,
    fmt::{self, Display},
};

/// Значение реестра: только `REG_DWORD` (все политики спеки —
/// `REG_DWORD`); `Option`-форма нужна журналу §9 («отсутствовало»).
pub type RegValue = u32;

/// Ошибка установки значения бэкендом.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetValueError {
    /// Канал, в котором бэкенд отказал.
    pub key: String,
    /// Имя значения.
    pub name: String,
    /// Причина бэкенда.
    pub reason: String,
}

impl Display for SetValueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}\\{}: {}",
            self.key, self.name, self.reason
        )
    }
}

impl Error for SetValueError {}

/// Бэкенд реестра: точечные чтение и запись. Реестр здесь — канал
/// доставки решений спеки, а не источник истины: источник — [`crate::
/// policy`].
pub trait RegistryBackend {
    /// Старое значение по пути+имени, если значение уже было
    /// установлено.
    fn get(&mut self, key: &str, name: &str) -> Result<Option<RegValue>, SetValueError>;

    /// Установить `value`. Бэкенд обязан хранить старое значение для
    /// журнала (откат §9).
    fn set(&mut self, key: &str, name: &str, value: RegValue) -> Result<(), SetValueError>;

    /// Удалить значение. Нужен откату §9: значение, которого не было,
    /// должно вернуться в состояние «нет».
    fn remove(&mut self, key: &str, name: &str) -> Result<(), SetValueError>;
}

/// Тестовый бэкенд: `BTreeMap` поверх строк, без хостовой
/// стороны.
#[derive(Debug, Default)]
pub struct MemoryBackend {
    /// Хранит `(путь, имя) -> значение`.
    values: BTreeMap<(String, String), RegValue>,
}

impl MemoryBackend {
    /// Пустой бэкенд (пустой реестр).
    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    /// Прямой доступ к текущему значению (для тестов и отладки).
    #[must_use]
    pub fn peek(&self, key: &str, name: &str) -> Option<RegValue> {
        self.values.get(&(key.into(), name.into())).copied()
    }
}

impl RegistryBackend for MemoryBackend {
    fn get(&mut self, key: &str, name: &str) -> Result<Option<RegValue>, SetValueError> {
        Ok(self.values.get(&(key.into(), name.into())).copied())
    }

    fn set(&mut self, key: &str, name: &str, value: RegValue) -> Result<(), SetValueError> {
        self.values.insert((key.into(), name.into()), value);
        Ok(())
    }

    fn remove(&mut self, key: &str, name: &str) -> Result<(), SetValueError> {
        self.values.remove(&(key.into(), name.into()));
        Ok(())
    }
}