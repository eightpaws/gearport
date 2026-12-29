//! Per-app overlays and the application selectors that pick them.

use super::*;

use std::collections::BTreeMap;

#[test]
fn per_app_overlay_takes_precedence() {
    let mut cfg = Config::default();
    cfg.set_binding(
        "2b042",
        ButtonId::Back,
        Binding::Single(Action::BrowserBack),
    );
    cfg.set_binding(
        "2b042",
        ButtonId::Forward,
        Binding::Single(Action::BrowserForward),
    );
    cfg.set_per_app_binding(
        "2b042",
        "com.microsoft.VSCode",
        ButtonId::Back,
        Some(Action::Undo),
    );

    // Global: both buttons are browser nav.
    let global = cfg.effective_bindings("2b042", None);
    assert_eq!(
        global.get(&ButtonId::Back),
        Some(&Binding::Single(Action::BrowserBack))
    );
    assert_eq!(
        global.get(&ButtonId::Forward),
        Some(&Binding::Single(Action::BrowserForward))
    );

    // VSCode: Back overridden (wrapped as Single), Forward inherits.
    let vscode = cfg.effective_bindings("2b042", Some("com.microsoft.VSCode"));
    assert_eq!(
        vscode.get(&ButtonId::Back),
        Some(&Binding::Single(Action::Undo))
    );
    assert_eq!(
        vscode.get(&ButtonId::Forward),
        Some(&Binding::Single(Action::BrowserForward))
    );

    // Unrelated app falls through.
    let other = cfg.effective_bindings("2b042", Some("com.apple.Safari"));
    assert_eq!(
        other.get(&ButtonId::Back),
        Some(&Binding::Single(Action::BrowserBack))
    );
}

#[test]
fn per_app_binding_removal_prunes_empty_app() {
    let mut cfg = Config::default();
    cfg.set_per_app_binding(
        "2b042",
        "com.example.App",
        ButtonId::Back,
        Some(Action::Copy),
    );
    cfg.set_per_app_binding("2b042", "com.example.App", ButtonId::Back, None);
    assert!(
        cfg.devices["2b042"].per_app_bindings.is_empty(),
        "removing last override should prune the app entry"
    );
}

#[test]
fn windows_exe_selector_matches_versioned_path() {
    let mut cfg = Config::default();
    cfg.set_binding(
        "2b042",
        ButtonId::Back,
        Binding::Single(Action::BrowserBack),
    );
    cfg.set_per_app_binding(
        "2b042",
        "exe:sharex.exe",
        ButtonId::Back,
        Some(Action::Copy),
    );
    cfg.set_per_app_binding(
        "2b042",
        "exe:sharex.exe",
        ButtonId::Forward,
        Some(Action::Paste),
    );

    let store_path = r"c:\program files\windowsapps\sharex_14.0.0.0_x64__abc\sharex.exe";
    let effective = cfg.effective_bindings("2b042", Some(store_path));
    assert_eq!(
        effective.get(&ButtonId::Back),
        Some(&Binding::Single(Action::Copy))
    );
    assert_eq!(
        effective.get(&ButtonId::Forward),
        Some(&Binding::Single(Action::Paste))
    );
    assert!(cfg.has_app_override("2b042", store_path));

    // Forward slash separators still resolve (hand-authored configs).
    let unixish = r"c:/tools/sharex/sharex.exe";
    assert_eq!(
        cfg.effective_bindings("2b042", Some(unixish))
            .get(&ButtonId::Back),
        Some(&Binding::Single(Action::Copy))
    );

    // Extension match is case-insensitive; selector key is lower-cased.
    let mixed = r"C:\Tools\ShareX\ShareX.EXE";
    assert_eq!(
        cfg.effective_bindings("2b042", Some(mixed))
            .get(&ButtonId::Back),
        Some(&Binding::Single(Action::Copy))
    );
}

#[test]
fn windows_exe_selector_exact_path_takes_precedence() {
    let mut cfg = Config::default();
    let exact = r"c:\program files\windowsapps\sharex_14.0.0.0_x64__abc\sharex.exe";
    cfg.set_per_app_binding(
        "2b042",
        "exe:sharex.exe",
        ButtonId::Back,
        Some(Action::Copy),
    );
    cfg.set_per_app_binding("2b042", exact, ButtonId::Back, Some(Action::Undo));

    assert_eq!(
        cfg.effective_bindings("2b042", Some(exact))
            .get(&ButtonId::Back),
        Some(&Binding::Single(Action::Undo))
    );

    // A different install path still falls back to the stable selector.
    let other = r"c:\program files\windowsapps\sharex_15.0.0.0_x64__abc\sharex.exe";
    assert_eq!(
        cfg.effective_bindings("2b042", Some(other))
            .get(&ButtonId::Back),
        Some(&Binding::Single(Action::Copy))
    );
}

#[test]
fn windows_exe_selector_ignores_non_exe_identifiers() {
    let mut cfg = Config::default();
    cfg.set_binding(
        "2b042",
        ButtonId::Back,
        Binding::Single(Action::BrowserBack),
    );
    cfg.set_per_app_binding("2b042", "exe:code.exe", ButtonId::Back, Some(Action::Undo));

    // macOS bundle ids must not be treated as Windows paths.
    assert_eq!(
        cfg.effective_bindings("2b042", Some("com.microsoft.VSCode"))
            .get(&ButtonId::Back),
        Some(&Binding::Single(Action::BrowserBack))
    );
    assert!(!cfg.has_app_override("2b042", "com.microsoft.VSCode"));
}

/// Load `source` from a file, through every check a real load runs.
fn load(source: &str) -> Result<Config, ConfigError> {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("config.toml");
    fs::write(&path, source).expect("write config");
    Config::load_from_path(&path)
}

/// `source` with `PLATFORM` replaced by the `[apps.<alias>]` field of the
/// platform the tests run on, so one fixture exercises the live matcher on
/// every CI host.
fn on_this_platform(source: &str) -> String {
    // CI runs these tests on every platform, so the fixture's `[apps]` table
    // must be valid under each field, not only under this host's: a Windows
    // identifier must be lower-case.
    for platform in crate::app::AppPlatform::ALL {
        let field = platform.field();
        let fixture: toml::Table = source
            .replace("PLATFORM", field)
            .parse()
            .expect("fixture must be TOML");
        let apps = fixture
            .get("apps")
            .cloned()
            .expect("fixture defines [apps]");
        if let Err(error) = apps.try_into::<crate::app::AppAliases>() {
            panic!("fixture must be valid under `{field}`: {error}");
        }
    }
    source.replace("PLATFORM", crate::app::AppPlatform::CURRENT.field())
}

#[test]
fn the_documented_alias_profile_applies_on_this_platform() {
    let config = load(include_str!("../../../../../docs/config.example.toml"))
        .expect("documented config must load");
    let (_, chrome) = config
        .apps
        .for_profile_key("app:chrome")
        .expect("the example defines the chrome alias");
    assert_eq!(chrome.display_name(), Some("Google Chrome"));
    let here = chrome
        .identifiers_here()
        .first()
        .expect("the example names Chrome on every platform");
    let device = "receiver:aabbccdd:slot:1";
    assert_eq!(config.app_profile_for(device, here), Some("app:chrome"));
    assert_eq!(
        config
            .effective_bindings(device, Some(here))
            .get(&ButtonId::Back),
        Some(&Binding::Single(Action::PrevTab))
    );
}

#[test]
fn an_alias_profile_drives_the_buttons_and_the_actions_ring() {
    use crate::binding::{ActionRingEntry, ActionRingSlot, RingAction};
    let config = load(&on_this_platform(
        r#"schema_version = 9
[devices.mouse.bindings]
Back = "BrowserBack"
[devices.mouse.per_app_bindings."app:editor"]
Back = "Undo"
[devices.mouse.action_ring.default.slots]
Top = { action = "Copy" }
[devices.mouse.action_ring.per_app."app:editor".slots]
Top = { action = "Paste" }
[apps.editor]
PLATFORM = ["com.example.editor", "com.example.editorbeta"]
"#,
    ))
    .expect("alias profiles must load");
    let ring = config.action_ring("mouse");
    let paste = ActionRingEntry::new(RingAction::new(Action::Paste).expect("ring action"));
    for app in ["com.example.editor", "com.example.editorbeta"] {
        assert!(config.has_app_override("mouse", app), "{app}");
        assert_eq!(config.app_profile_for("mouse", app), Some("app:editor"));
        assert_eq!(
            config
                .effective_bindings("mouse", Some(app))
                .get(&ButtonId::Back),
            Some(&Binding::Single(Action::Undo)),
            "{app}"
        );
        assert_eq!(ring.profile_for(&config.apps, app), Some("app:editor"));
        assert_eq!(
            ring.effective_layout(&config.apps, Some(app))
                .slots
                .get(&ActionRingSlot::Top),
            Some(&paste),
            "{app}"
        );
    }
    let other = "com.example.other";
    assert!(!config.has_app_override("mouse", other));
    assert_eq!(config.app_profile_for("mouse", other), None);
    assert_eq!(ring.profile_for(&config.apps, other), None);
    assert_eq!(
        config
            .effective_bindings("mouse", Some(other))
            .get(&ButtonId::Back),
        Some(&Binding::Single(Action::BrowserBack))
    );
}

#[test]
fn a_platform_profile_wins_over_an_alias_profile_for_the_same_app() {
    let config = load(&on_this_platform(
        r#"schema_version = 9
[devices.mouse.per_app_bindings."com.example.editor"]
Back = "Redo"
[devices.mouse.per_app_bindings."app:editor"]
Back = "Undo"
[apps.editor]
PLATFORM = "com.example.editor"
"#,
    ))
    .expect("both profiles must load");
    assert_eq!(
        config.app_profile_for("mouse", "com.example.editor"),
        Some("com.example.editor")
    );
    assert_eq!(
        config
            .effective_bindings("mouse", Some("com.example.editor"))
            .get(&ButtonId::Back),
        Some(&Binding::Single(Action::Redo))
    );
}

#[test]
fn a_profile_for_an_undefined_alias_fails_to_load() {
    for profile in [
        "[devices.mouse.per_app_bindings.\"app:editr\"]\nBack = \"Undo\"\n",
        "[devices.mouse.action_ring.per_app.\"app:editr\".slots]\nTop = { action = \"Copy\" }\n",
    ] {
        let source = format!("schema_version = 9\n{profile}[apps.editor]\nlinux = \"editor\"\n");
        assert_matches!(
            load(&source).expect_err("a misspelled alias must not load"),
            ConfigError::UndefinedAppAlias { device, key, .. }
                if device == "mouse" && key == "app:editr",
            "{profile}"
        );
    }
}

#[test]
fn an_invalid_alias_table_fails_to_parse() {
    assert_matches!(
        load("schema_version = 9\n[apps.chrome]\nwindows = \"exe:Chrome.exe\"\n")
            .expect_err("an upper-case Windows identifier must not load"),
        ConfigError::Parse { .. }
    );
}

#[test]
fn aliases_and_their_profiles_survive_a_save() {
    let config = load(&on_this_platform(
        r#"schema_version = 9
[devices.mouse.per_app_bindings."app:editor"]
Back = "Undo"
[apps.editor]
name = "Editor"
PLATFORM = ["com.example.editor", "com.example.editorbeta"]
"#,
    ))
    .expect("alias profile must load");
    let reloaded = write_and_read(&config);
    assert_eq!(reloaded.apps, config.apps);
    assert_eq!(
        reloaded.app_profile_for("mouse", "com.example.editorbeta"),
        Some("app:editor")
    );
    assert!(
        !toml::to_string(&Config::default())
            .expect("serialize")
            .contains("[apps"),
        "an empty alias table is not written"
    );
}

/// A profile's whole shape — bindings, DPI, assignments — plus the device's
/// other state survives a save and reload.
#[test]
fn named_profiles_round_trip_through_a_file() {
    let mut config = Config::default();
    config
        .set_named_profile(
            "2b042",
            "Browsing",
            NamedProfile {
                bindings: BTreeMap::from([
                    (ButtonId::Back, Action::BrowserBack),
                    (ButtonId::Forward, Action::BrowserForward),
                ]),
                dpi: Some(Dpi::new(1600)),
            },
        )
        .expect("a plain name stores");
    config
        .set_named_profile(
            "2b042",
            "Gaming",
            NamedProfile {
                bindings: BTreeMap::from([(ButtonId::Back, Action::Undo)]),
                dpi: None,
            },
        )
        .expect("a plain name stores");
    config
        .assign_app_profile("2b042", "exe:sharex.exe", "Browsing")
        .expect("the assignment stores");
    config
        .assign_app_profile("2b042", "com.example.Editor", "Gaming")
        .expect("the assignment stores");

    let reloaded = write_and_read(&config);
    assert_eq!(reloaded.devices["2b042"], config.devices["2b042"]);
    assert_eq!(
        reloaded.devices["2b042"]
            .profiles
            .keys()
            .collect::<Vec<_>>(),
        ["Browsing", "Gaming"],
        "key order survives the file"
    );

    let text = toml::to_string(&config).expect("serialize");
    assert!(text.contains("Browsing"), "{text}");
    assert!(text.contains("app_profiles"), "{text}");
    let plain = toml::to_string(&Config::default()).expect("serialize empty");
    assert!(!plain.contains("Browsing"), "{plain}");
    assert!(!plain.contains("app_profiles"), "{plain}");
}

#[test]
fn set_named_profile_validates_and_trims_the_name() {
    let mut config = Config::default();
    let profile = NamedProfile::default();

    assert_eq!(
        config.set_named_profile("2b042", "   ", profile.clone()),
        Err(ProfileError::EmptyName)
    );
    assert_eq!(
        config.set_named_profile("2b042", "no\u{7}control", profile.clone()),
        Err(ProfileError::ControlCharacters)
    );
    let long = "x".repeat(65);
    assert_eq!(
        config.set_named_profile("2b042", &long, profile),
        Err(ProfileError::NameTooLong(65))
    );
    assert!(
        !config.devices.contains_key("2b042"),
        "a rejected name leaves no device entry"
    );

    config
        .set_named_profile("2b042", "  Browsing  ", NamedProfile::default())
        .expect("a trimmable name stores");
    assert_eq!(
        config.devices["2b042"].profiles.keys().collect::<Vec<_>>(),
        ["Browsing"],
        "the stored key is the trimmed name"
    );
    config
        .set_named_profile("2b042", "Browsing", NamedProfile::default())
        .expect("the same trimmed name replaces");
    assert_eq!(config.devices["2b042"].profiles.len(), 1);
}

#[test]
fn remove_named_profile_drops_every_assignment_pointing_at_it() {
    let mut config = Config::default();
    config
        .set_named_profile("2b042", "Work", NamedProfile::default())
        .expect("the name stores");
    config
        .assign_app_profile("2b042", "com.example.Editor", "Work")
        .expect("the assignment stores");
    assert_eq!(
        config.assigned_profile_name("2b042", "com.example.Editor"),
        Some("Work")
    );

    assert!(config.remove_named_profile("2b042", "Work"));
    assert!(!config.remove_named_profile("2b042", "Work"));
    assert!(
        config.devices["2b042"].app_profiles.is_empty(),
        "an assignment to a removed profile is dropped"
    );
    assert_eq!(config.assigned_profile("2b042", "com.example.Editor"), None);

    assert_eq!(
        config.assign_app_profile("2b042", "com.example.Editor", "Work"),
        Err(ProfileError::UnknownProfile {
            device: "2b042".to_string(),
            name: "Work".to_string(),
        })
    );
}

#[test]
fn assigned_profile_resolves_like_the_per_app_overlays() {
    let mut config = Config::default();
    config
        .set_named_profile(
            "2b042",
            "Native",
            NamedProfile {
                bindings: BTreeMap::from([(ButtonId::Back, Action::Undo)]),
                dpi: Some(Dpi::new(800)),
            },
        )
        .expect("the name stores");
    config
        .assign_app_profile("2b042", "com.example.Editor", "Native")
        .expect("the assignment stores");

    assert_eq!(
        config
            .assigned_profile("2b042", "com.example.Editor")
            .map(|p| p.dpi),
        Some(Some(Dpi::new(800)))
    );
    assert_eq!(config.assigned_profile("2b042", "com.other"), None);
    assert_eq!(
        config.assigned_profile("absent-device", "com.example.Editor"),
        None
    );

    // A bare executable path resolves through the same `exe:` fallback the
    // binding overlays use: the key stays stable across install versions.
    config
        .assign_app_profile("2b042", "exe:tool.exe", "Native")
        .expect("the assignment stores");
    assert_eq!(
        config.assigned_profile("2b042", r"c:\tools\tool.exe"),
        config.assigned_profile("2b042", "com.example.Editor")
    );
}

#[test]
fn device_profiles_deserialize_straight_from_toml() -> Result<(), Box<dyn std::error::Error>> {
    let device: DeviceConfig = toml::from_str(
        r#"
[profiles.Work]
dpi = 800

[profiles.Work.bindings]
Back = "Undo"

[app_profiles]
"com.example.Editor" = "Work"
"#,
    )?;
    assert_eq!(device.profiles["Work"].bindings.len(), 1);
    assert_eq!(device.profiles["Work"].dpi, Some(Dpi::new(800)));
    assert_eq!(device.app_profiles["com.example.Editor"], "Work");

    let round_trip: DeviceConfig = toml::from_str(&toml::to_string(&device)?)?;
    assert_eq!(round_trip, device);
    Ok(())
}

/// A file saved before named profiles existed — the current schema or an
/// older one — loads both tables empty and keeps everything else it does
/// carry.
#[test]
fn old_format_files_load_empty_named_profiles() -> Result<(), Box<dyn std::error::Error>> {
    let config = load(&on_this_platform(
        r#"schema_version = 11
[devices.mouse.bindings]
Back = "BrowserBack"
[devices.mouse.per_app_bindings."com.example.editor"]
Forward = "Undo"
[apps.editor]
PLATFORM = "com.example.editor"
"#,
    ))?;
    assert!(config.devices["mouse"].profiles.is_empty());
    assert!(config.devices["mouse"].app_profiles.is_empty());
    assert!(config.named_profiles("mouse").is_empty());
    // The legacy overlays keep resolving through their own matcher.
    assert_eq!(
        config.app_profile_for("mouse", "com.example.editor"),
        Some("com.example.editor")
    );

    // A v1 file with the legacy split bindings still loads through the shim.
    let v1 = load("schema_version = 1\n[devices.mouse.button_bindings]\nBack = \"BrowserBack\"\n")?;
    assert!(v1.devices["mouse"].profiles.is_empty());
    assert_eq!(
        v1.devices["mouse"].bindings[&ButtonId::Back],
        Binding::Single(Action::BrowserBack)
    );
    Ok(())
}

#[test]
fn an_invalid_hand_authored_profile_name_fails_to_load() {
    // Each key is valid TOML — the plain-parse stage cannot see it — but
    // none satisfies the profile-name check a load applies.
    let long_name = "x".repeat(65);
    for name in ["", "   ", &long_name[..]] {
        let source = format!(
            "schema_version = 11\n[devices.mouse.profiles.{name:?}.bindings]\nBack = \"Undo\"\n"
        );
        assert_matches!(
            load(&source).expect_err("an invalid hand-authored name must not load"),
            ConfigError::Parse { .. },
            "{name:?}"
        );
    }
}
/// The desktop app never edits `[apps]`, so a save it makes for another
/// setting leaves the hand-written table, and its comments, in place.
#[test]
fn a_tracked_save_keeps_the_hand_written_alias_table() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("config.toml");
    let source = on_this_platform(
        r#"schema_version = 9
[devices.mouse.per_app_bindings."app:editor"]
Back = "Undo"
# Editor ships two bundles.
[apps.editor]
name = "Editor" # shown in the profile selector
PLATFORM = ["com.example.editor", "com.example.editorbeta"]
"#,
    );
    fs::write(&path, &source).expect("write config");
    let (mut config, mut file) = ConfigFile::load_from_path(&path).expect("load tracked");
    config.set_selected_device(Some("mouse".into()));
    file.save(&config).expect("save tracked");
    let saved = fs::read_to_string(&path).expect("read saved");
    for kept in [
        "# Editor ships two bundles.",
        "name = \"Editor\" # shown in the profile selector",
        "\"com.example.editorbeta\"",
        "[devices.mouse.per_app_bindings.\"app:editor\"]",
    ] {
        assert!(saved.contains(kept), "{kept:?} missing from:\n{saved}");
    }
    let reloaded = Config::load_from_path(&path).expect("saved config loads");
    assert_eq!(reloaded.apps, config.apps);
}
