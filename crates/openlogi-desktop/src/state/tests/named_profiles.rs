//! Named device profiles: the state commit boundary over `Config`'s
//! `NamedProfile` table.

use gearport_core::config::{ConfigFile, NamedProfile, ProfileError};

use super::*;
use crate::state::NamedProfileEditError;

/// The known mouse saving to `path`, plus the IPC receiver so a test can
/// observe the reloads a commit sends.
fn state_with_file(
    path: &std::path::Path,
) -> (
    AppState,
    tokio::sync::mpsc::UnboundedReceiver<crate::services::ipc::Command>,
) {
    let (config, file) = ConfigFile::load_from_path(path).expect("fixture config loads");
    let resolver = AssetResolver::new();
    let (commands, receiver) = tokio::sync::mpsc::unbounded_channel();
    let state = AppState::new(Sources {
        inventories: &[direct_inventory([0xa3, 0x93, 0xca, 0xe0])],
        persistence: ConfigPersistence::UserFile(file),
        ..Sources::in_memory(config, &resolver, commands)
    });
    (state, receiver)
}

#[test]
fn named_profiles_create_assign_rename_and_delete_round_trip_to_disk() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join(gearport_core::paths::CONFIG_FILE);
    let (mut state, receiver) = state_with_file(&path);
    let key = DeviceKey::from(KNOWN_MOUSE_KEY);

    let events = state
        .commit_create_named_profile("  Work  ")
        .expect("create succeeds");
    assert_eq!(events, [StateEvent::DeviceConfigChanged(key.clone())]);
    assert_eq!(
        state.named_profiles().keys().collect::<Vec<_>>(),
        ["Work"],
        "the stored name is trimmed"
    );

    let events = state
        .commit_assign_named_profile("  com.apple.Safari  ", "Work")
        .expect("assign succeeds");
    assert_eq!(events, [StateEvent::DeviceConfigChanged(key.clone())]);
    assert_eq!(
        state
            .named_profile_assignments()
            .get("com.apple.Safari")
            .map(String::as_str),
        Some("Work")
    );

    let events = state
        .commit_rename_named_profile("Work", " Office ")
        .expect("rename succeeds");
    assert_eq!(events, [StateEvent::DeviceConfigChanged(key.clone())]);
    assert_eq!(
        state.named_profiles().keys().collect::<Vec<_>>(),
        ["Office"]
    );
    assert_eq!(
        state
            .named_profile_assignments()
            .get("com.apple.Safari")
            .map(String::as_str),
        Some("Office"),
        "the assignment follows the renamed profile"
    );
    let saved = Config::load_from_path(&path).expect("saved config loads");
    assert!(saved.named_profiles(KNOWN_MOUSE_KEY).contains_key("Office"));
    assert_eq!(
        saved.assigned_profile_name(KNOWN_MOUSE_KEY, "com.apple.Safari"),
        Some("Office")
    );

    let events = state.commit_unassign_named_profile("com.apple.Safari");
    assert_eq!(events, [StateEvent::DeviceConfigChanged(key.clone())]);
    assert!(state.named_profile_assignments().is_empty());
    let saved = Config::load_from_path(&path).expect("saved config loads");
    assert!(
        saved
            .devices
            .get(KNOWN_MOUSE_KEY)
            .is_some_and(|device| { device.app_profiles.is_empty() })
    );

    let events = state.commit_remove_named_profile("Office");
    assert_eq!(events, [StateEvent::DeviceConfigChanged(key)]);
    assert!(state.named_profiles().is_empty());
    let saved = Config::load_from_path(&path).expect("saved config loads");
    assert!(saved.named_profiles(KNOWN_MOUSE_KEY).is_empty());
    let _ = receiver;
}

#[test]
fn renaming_keeps_the_profile_contents_and_moves_only_its_assignments() {
    let mut config = Config::ephemeral();
    let work = NamedProfile {
        bindings: BTreeMap::from([(ButtonId::Back, Action::Undo)]),
        dpi: Some(Dpi::new(1600)),
    };
    config
        .set_named_profile(KNOWN_MOUSE_KEY, "Work", work.clone())
        .expect("fixture profile");
    config
        .set_named_profile(KNOWN_MOUSE_KEY, "Play", NamedProfile::default())
        .expect("fixture profile");
    config
        .assign_app_profile(KNOWN_MOUSE_KEY, "com.apple.Safari", "Work")
        .expect("fixture assignment");
    config
        .assign_app_profile(KNOWN_MOUSE_KEY, "com.apple.Mail", "Play")
        .expect("fixture assignment");
    let resolver = AssetResolver::new();
    let (commands, _receiver) = tokio::sync::mpsc::unbounded_channel();
    let mut state = AppState::new(Sources {
        inventories: &[direct_inventory([0xa3, 0x93, 0xca, 0xe0])],
        ..Sources::in_memory(config, &resolver, commands)
    });

    let _ = state
        .commit_rename_named_profile("Work", "Office")
        .expect("rename succeeds");

    let profiles = state.named_profiles();
    assert!(!profiles.contains_key("Work"));
    assert_eq!(profiles.get("Office"), Some(&work));
    assert_eq!(
        state
            .named_profile_assignments()
            .get("com.apple.Safari")
            .map(String::as_str),
        Some("Office")
    );
    assert_eq!(
        state
            .named_profile_assignments()
            .get("com.apple.Mail")
            .map(String::as_str),
        Some("Play"),
        "an assignment to another profile is untouched"
    );
}

#[test]
fn creating_and_renaming_refuse_invalid_or_existing_names_without_writing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join(gearport_core::paths::CONFIG_FILE);
    let (mut state, receiver) = state_with_file(&path);
    let _ = state
        .commit_create_named_profile("Work")
        .expect("first create succeeds");
    let _ = state
        .commit_create_named_profile("Play")
        .expect("second create succeeds");

    assert_eq!(
        state
            .commit_create_named_profile(" Work ")
            .expect_err("duplicate create is refused"),
        NamedProfileEditError::DuplicateName("Work".into())
    );
    assert_eq!(
        state
            .commit_create_named_profile("   ")
            .expect_err("an empty name is refused"),
        NamedProfileEditError::Config(ProfileError::EmptyName)
    );
    assert_eq!(
        state
            .commit_create_named_profile("Bad\nName")
            .expect_err("a control character is refused"),
        NamedProfileEditError::Config(ProfileError::ControlCharacters)
    );
    let too_long = "x".repeat(65);
    assert_eq!(
        state
            .commit_create_named_profile(&too_long)
            .expect_err("an over-long name is refused"),
        NamedProfileEditError::Config(ProfileError::NameTooLong(65))
    );
    assert_eq!(
        state
            .commit_rename_named_profile("Work", "Play")
            .expect_err("renaming onto another profile is refused"),
        NamedProfileEditError::DuplicateName("Play".into())
    );
    assert_eq!(
        state
            .commit_rename_named_profile("Ghost", "Office")
            .expect_err("renaming a missing profile is refused"),
        NamedProfileEditError::Config(ProfileError::UnknownProfile {
            device: KNOWN_MOUSE_KEY.to_string(),
            name: "Ghost".into(),
        })
    );
    assert_eq!(
        state
            .commit_assign_named_profile("com.apple.Safari", "Ghost")
            .expect_err("assigning to a missing profile is refused"),
        NamedProfileEditError::Config(ProfileError::UnknownProfile {
            device: KNOWN_MOUSE_KEY.to_string(),
            name: "Ghost".into(),
        })
    );
    assert_eq!(
        state
            .commit_assign_named_profile("   ", "Work")
            .expect_err("an empty application is refused"),
        NamedProfileEditError::EmptyApplication
    );

    let renamed_in_place = state
        .commit_rename_named_profile("Work", "  Work  ")
        .expect("renaming to the stored name is a no-op");
    assert!(renamed_in_place.is_empty());
    assert_eq!(
        state.named_profiles().keys().collect::<Vec<_>>(),
        ["Play", "Work"],
        "no refused edit changed the in-memory profiles"
    );
    let saved = Config::load_from_path(&path).expect("saved config loads");
    assert_eq!(
        saved
            .named_profiles(KNOWN_MOUSE_KEY)
            .keys()
            .collect::<Vec<_>>(),
        ["Play", "Work"],
        "no refused edit changed the file"
    );
    assert!(
        saved
            .devices
            .get(KNOWN_MOUSE_KEY)
            .is_some_and(|device| device.app_profiles.is_empty())
    );
    let _ = receiver;
}

#[test]
fn a_failed_save_rolls_back_a_named_profile_edit() {
    let mut config = Config::ephemeral();
    config
        .set_named_profile(KNOWN_MOUSE_KEY, "Work", NamedProfile::default())
        .expect("fixture profile");
    let resolver = AssetResolver::new();
    let (commands, _receiver) = tokio::sync::mpsc::unbounded_channel();
    let mut state = AppState::new(Sources {
        inventories: &[direct_inventory([0xa3, 0x93, 0xca, 0xe0])],
        persistence: ConfigPersistence::ReadOnly("read-only".into()),
        ..Sources::in_memory(config, &resolver, commands)
    });

    let events = state
        .commit_create_named_profile("Play")
        .expect("the commit reports its event");
    assert_eq!(
        events,
        [
            StateEvent::DeviceConfigChanged(DeviceKey::from(
                KNOWN_MOUSE_KEY
            )),
            // The failed save must reach the root view's fail-closed
            // config-error screen now, not at the next unrelated event.
            StateEvent::SettingsChanged
        ]
    );
    assert_eq!(
        state.named_profiles().keys().collect::<Vec<_>>(),
        ["Work"],
        "a failed save restores the persisted profile table"
    );
    assert_eq!(state.config_issue(), Some("read-only"));
}

#[test]
fn named_profile_edits_without_a_persistent_device_are_noops() {
    let resolver = AssetResolver::new();
    let (commands, _receiver) = tokio::sync::mpsc::unbounded_channel();
    let mut state = AppState::new(Sources::in_memory(Config::ephemeral(), &resolver, commands));

    assert!(state.named_profiles().is_empty());
    assert!(state.named_profile_assignments().is_empty());
    assert!(
        state
            .commit_create_named_profile("Work")
            .expect("no device")
            .is_empty()
    );
    assert!(
        state
            .commit_rename_named_profile("Work", "Office")
            .expect("no device")
            .is_empty()
    );
    assert!(
        state
            .commit_assign_named_profile("com.apple.Safari", "Work")
            .expect("no device")
            .is_empty()
    );
    assert!(
        state
            .commit_unassign_named_profile("com.apple.Safari")
            .is_empty()
    );
    assert!(state.commit_remove_named_profile("Work").is_empty());
}
