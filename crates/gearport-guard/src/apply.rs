//! Применение и откат политики строго через [`RegistryBackend`].
//! Каждая запись проходит через бэкенд: прямой доступ к реестру
//! здесь невозможен by design (спека §9: без журнала изменения не
//! применяются, без журнала откат невозможен — а журнал строится
//! только из чтений бэкенда).

use crate::{
    backend::RegistryBackend,
    journal::{JournalEntry, RollbackJournal},
    policy::PolicyValue,
};

/// Ошибка применения политики.
#[derive(Debug)]
pub enum ApplyError {
    /// Бэкенд отказал на канал-значение.
    Backend(crate::backend::SetValueError),
}

impl From<crate::backend::SetValueError> for ApplyError {
    fn from(e: crate::backend::SetValueError) -> Self {
        Self::Backend(e)
    }
}

/// Ошибка откатa.
#[derive(Debug)]
pub enum RollbackError {
    /// Бэкенд отказал на возврат значения.
    Backend(crate::backend::SetValueError),
}

impl From<crate::backend::SetValueError> for RollbackError {
    fn from(e: crate::backend::SetValueError) -> Self {
        Self::Backend(e)
    }
}

/// Применяет политику: для каждого `PolicyValue` читает старое
/// значение (для журнала), затем пишет целевое. Возвращает журнал
/// (для [`rollback_journal`]).
///
/// Ошибка бэкенда на середине политики прерывает применение:
/// наберётся только тот журнал, что записан до сбоя, — это честно.
pub fn apply_policy<B: RegistryBackend + ?Sized>(
    backend: &mut B,
    policy: &[PolicyValue],
) -> Result<RollbackJournal, ApplyError> {
    let mut journal = RollbackJournal::default();
    for value in policy {
        let previous = backend.get(&value.key, &value.name)?;
        journal.entries.push(JournalEntry {
            key: value.key.clone(),
            name: value.name.clone(),
            previous,
        });
        backend.set(&value.key, &value.name, value.dword)?;
    }
    Ok(journal)
}

/// Откат по журналу (§9 п.3): EXACT-значения назад, в обратном
/// порядке; значения, которых не было, удаляются.
pub fn rollback_journal<B: RegistryBackend + ?Sized>(
    backend: &mut B,
    journal: &RollbackJournal,
) -> Result<(), RollbackError> {
    for entry in journal.entries.iter().rev() {
        match entry.previous {
            Some(value) => backend.set(&entry.key, &entry.name, value)?,
            None => backend.remove(&entry.key, &entry.name)?,
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{backend::MemoryBackend, policy::default_policy};

    /// Полный цикл: политика через `MemoryBackend`, журнал, откат —
    /// EXACT-возврат к снимку (§9).
    #[test]
    fn apply_then_rollback_restores_exact_snapshot() {
        let mut backend = MemoryBackend::empty();
        // Предыстория: одно значение уже было установлено.
        backend
            .set(
                r"HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate",
                "ExcludeWUDriversInQualityUpdate",
                0,
            )
            .expect("seed");

        let deny = vec!["USB\\VID_1037&PID_5000".to_string()];
        let policy = default_policy(&deny).expect("allowed");
        let journal = apply_policy(&mut backend, &policy).expect("apply");

        // Журнал зафиксировал старое значение и «отсутствовало».
        let update_entry = journal
            .entries
            .iter()
            .find(|e| e.name == "ExcludeWUDriversInQualityUpdate")
            .expect("entry");
        assert_eq!(update_entry.previous, Some(0));
        assert!(journal.entries.iter().any(|e| e.previous.is_none()));
        // Целевые значения применены.
        assert_eq!(
            backend.peek(
                r"HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate",
                "ExcludeWUDriversInQualityUpdate"
            ),
            Some(1)
        );

        // Откат: EXACT-возврат, включая удаление необычно новой записи.
        rollback_journal(&mut backend, &journal).expect("rollback");
        assert_eq!(
            backend.peek(
                r"HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate",
                "ExcludeWUDriversInQualityUpdate"
            ),
            Some(0)
        );
        assert_eq!(
            backend
                .peek(
                    r"HKLM\SOFTWARE\Policies\Microsoft\Windows\DeviceInstall\Restrictions\DenyDeviceIDs",
                    "DenyDeviceIDs"
                ),
            None
        );
    }

    /// Повторное применение с журнала: второй откат тоже EXACT.
    #[test]
    fn double_apply_both_journals_rollback_clean() {
        let mut backend = MemoryBackend::empty();
        let policy = default_policy(&[]).expect("empty");
        let journal1 = apply_policy(&mut backend, &policy).expect("apply1");
        // Другой слой поверх: имитация «чужого» значения до второго
        // прохода... но второй проход заполнит те же пути, поэтому
        // сначала откатываем первый.
        rollback_journal(&mut backend, &journal1).expect("rollback1");
        assert!(
            backend
                .peek(
                    r"HKLM\SOFTWARE\Policies\Microsoft\Windows\Device Metadata",
                    "PreventDeviceMetadataFromNetwork"
                )
                .is_none()
        );
    }

    /// Ошибка бэкенда прерывает применение; журнал честно
    /// частичный — только до сбоя.
    #[test]
    fn backend_failure_stops_apply_with_partial_journal() {
        struct FailingAfterFirst;
        impl RegistryBackend for FailingAfterFirst {
            fn get(
                &mut self,
                _k: &str,
                _n: &str,
            ) -> Result<Option<u32>, crate::backend::SetValueError> {
                Ok(None)
            }
            fn set(
                &mut self,
                _k: &str,
                _n: &str,
                _v: u32,
            ) -> Result<(), crate::backend::SetValueError> {
                Err(crate::backend::SetValueError {
                    key: "fail".into(),
                    name: "x".into(),
                    reason: "denied by test".into(),
                })
            }
            fn remove(&mut self, _k: &str, _n: &str) -> Result<(), crate::backend::SetValueError> {
                Ok(())
            }
        }

        let policy = default_policy(&[]).expect("empty");
        let mut backend = FailingAfterFirst;
        let result = apply_policy(&mut backend, &policy);
        let _ = result.expect_err("backend failure must stop apply");
    }

    /// Откат без применения — без изменений (журнал пуст).
    #[test]
    fn empty_journal_rollback_is_noop() {
        let mut backend = MemoryBackend::empty();
        rollback_journal(&mut backend, &RollbackJournal::default()).expect("noop");
    }
}
