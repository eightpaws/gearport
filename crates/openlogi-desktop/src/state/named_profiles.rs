//! Named device profiles: the list a device carries, and creating, renaming,
//! deleting, and assigning applications to them.
//!
//! The configuration layer (`openlogi_core::config::Config`) owns validation
//! and storage of [`NamedProfile`](openlogi_core::config::NamedProfile) and its
//! application assignments; this module is the GUI's commit boundary: it
//! resolves the active device, refuses UI-level conflicts (a duplicate name, an
//! empty application key), persists through the shared rollback boundary, and
//! announces the device's configuration change.

use std::collections::BTreeMap;

use openlogi_core::config::{NamedProfile, ProfileError};
use tracing::debug;

use super::events::StateEvents;
use super::{AppState, DeviceRecord, StateEvent};

/// Why a named-profile edit was refused before it reached the configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NamedProfileEditError {
    /// The configuration layer refused the name or assignment.
    Config(ProfileError),
    /// The device already carries a profile under this name.
    DuplicateName(String),
    /// The application key was empty once trimmed.
    EmptyApplication,
}

impl From<ProfileError> for NamedProfileEditError {
    fn from(error: ProfileError) -> Self {
        Self::Config(error)
    }
}

impl AppState {
    /// The persistent configuration key of the active device, if it has one.
    fn named_profile_device_key(&self) -> Option<String> {
        self.current_record()
            .and_then(DeviceRecord::persistent_config_key)
            .map(str::to_string)
    }

    /// The named profiles the active device carries, in name order.
    #[must_use]
    pub fn named_profiles(&self) -> BTreeMap<String, NamedProfile> {
        self.named_profile_device_key()
            .map_or_else(BTreeMap::new, |key| self.config.named_profiles(&key))
    }

    /// The active device's application assignments: application key -> named
    /// profile, in application-key order, as authored in the configuration.
    #[must_use]
    pub fn named_profile_assignments(&self) -> BTreeMap<String, String> {
        self.named_profile_device_key()
            .and_then(|key| self.config.devices.get(&key))
            .map_or_else(BTreeMap::new, |device| device.app_profiles.clone())
    }

    /// Create an empty named profile on the active device under `name` and
    /// persist it. The name is trimmed and validated by the configuration
    /// layer; a name the device already carries is refused so creating never
    /// wipes an existing profile's assignments or DPI.
    pub fn commit_create_named_profile(
        &mut self,
        name: &str,
    ) -> Result<StateEvents, NamedProfileEditError> {
        let Some(key) = self.named_profile_device_key() else {
            debug!("no persistent device key — named profile not created");
            return Ok(StateEvents::none());
        };
        let trimmed = name.trim();
        if self.config.named_profiles(&key).contains_key(trimmed) {
            return Err(NamedProfileEditError::DuplicateName(trimmed.to_string()));
        }
        let events = self.for_current_device(StateEvent::DeviceConfigChanged);
        self.config
            .edit(|config| config.set_named_profile(&key, name, NamedProfile::default()))?;
        self.persist_and_reload("named profile");
        Ok(events)
    }

    /// Rename `old` to `new` on the active device, keeping its button
    /// assignments, DPI, and every application assigned to it. A name another
    /// profile already carries is refused; renaming to the stored name (after
    /// trimming) is a no-op.
    pub fn commit_rename_named_profile(
        &mut self,
        old: &str,
        new: &str,
    ) -> Result<StateEvents, NamedProfileEditError> {
        let Some(key) = self.named_profile_device_key() else {
            debug!("no persistent device key — named profile not renamed");
            return Ok(StateEvents::none());
        };
        let profiles = self.config.named_profiles(&key);
        let Some(profile) = profiles.get(old).cloned() else {
            return Err(NamedProfileEditError::Config(
                ProfileError::UnknownProfile {
                    device: key,
                    name: old.to_string(),
                },
            ));
        };
        let trimmed = new.trim();
        if trimmed == old {
            return Ok(StateEvents::none());
        }
        if profiles.contains_key(trimmed) {
            return Err(NamedProfileEditError::DuplicateName(trimmed.to_string()));
        }
        let assigned: Vec<String> = self
            .config
            .devices
            .get(&key)
            .into_iter()
            .flat_map(|device| device.app_profiles.iter())
            .filter(|(_, assigned)| assigned.as_str() == old)
            .map(|(app, _)| app.clone())
            .collect();
        let events = self.for_current_device(StateEvent::DeviceConfigChanged);
        self.config.edit(|config| {
            config.set_named_profile(&key, new, profile)?;
            let stored_new = trimmed.to_string();
            config.remove_named_profile(&key, old);
            for app in &assigned {
                if let Err(error) = config.assign_app_profile(&key, app, &stored_new) {
                    debug!(%error, app, "could not move an assignment to the renamed profile");
                }
            }
            Ok::<(), ProfileError>(())
        })?;
        self.persist_and_reload("named profile rename");
        Ok(events)
    }

    /// Delete the named profile `name` from the active device and persist it.
    /// Every application assigned to it is unassigned with it (the
    /// configuration layer drops those assignments). Announces nothing when
    /// the device did not carry the name.
    pub fn commit_remove_named_profile(&mut self, name: &str) -> StateEvents {
        let Some(key) = self.named_profile_device_key() else {
            debug!("no persistent device key — named profile not removed");
            return StateEvents::none();
        };
        let events = self.for_current_device(StateEvent::DeviceConfigChanged);
        let removed = self
            .config
            .edit(|config| config.remove_named_profile(&key, name));
        if !removed {
            return StateEvents::none();
        }
        self.persist_and_reload("named profile removal");
        events
    }

    /// Assign the application key `app` to the named profile `name` on the
    /// active device and persist it. The application key is trimmed; an empty
    /// key is refused. The configuration layer refuses a profile name the
    /// device does not carry (`UnknownProfile`).
    pub fn commit_assign_named_profile(
        &mut self,
        app: &str,
        name: &str,
    ) -> Result<StateEvents, NamedProfileEditError> {
        let Some(key) = self.named_profile_device_key() else {
            debug!("no persistent device key — named profile not assigned");
            return Ok(StateEvents::none());
        };
        let app = app.trim();
        if app.is_empty() {
            return Err(NamedProfileEditError::EmptyApplication);
        }
        let events = self.for_current_device(StateEvent::DeviceConfigChanged);
        self.config
            .edit(|config| config.assign_app_profile(&key, app, name))?;
        self.persist_and_reload("named profile assignment");
        Ok(events)
    }

    /// Unassign the application key `app` from whichever named profile it runs
    /// under on the active device, and persist it. Returns no event when no
    /// assignment existed.
    pub fn commit_unassign_named_profile(&mut self, app: &str) -> StateEvents {
        let Some(key) = self.named_profile_device_key() else {
            return StateEvents::none();
        };
        let events = self.for_current_device(StateEvent::DeviceConfigChanged);
        let removed = self
            .config
            .edit(|config| config.unassign_app_profile(&key, app.trim()));
        if !removed {
            return StateEvents::none();
        }
        self.persist_and_reload("named profile unassignment");
        events
    }
}
