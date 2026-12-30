//! Best-effort host OS version string for the diagnostics report, plus syncing
//! the native window chrome (titlebar) to the in-app appearance preference.

use gearport_core::config::Appearance;

/// The OS product version (e.g. `"15.5"` on macOS), or `None` when unavailable.
#[must_use]
// Only the macOS arm returns `Some`, so the lint fires there and nowhere else.
#[cfg_attr(
    target_os = "macos",
    expect(
        clippy::unnecessary_wraps,
        reason = "Option is the cross-platform contract; non-macOS arms return None"
    )
)]
pub fn os_version() -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        let v = objc2_foundation::NSProcessInfo::processInfo().operatingSystemVersion();
        Some(if v.patchVersion == 0 {
            format!("{}.{}", v.majorVersion, v.minorVersion)
        } else {
            format!("{}.{}.{}", v.majorVersion, v.minorVersion, v.patchVersion)
        })
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}

/// Sync the **whole app's** native chrome (system titlebar, traffic lights) to
/// the appearance preference, so a forced light/dark theme isn't betrayed by a
/// titlebar that still tracks the OS. `System` clears the override (the chrome
/// follows the OS, matching the resolved theme); `Light` / `Dark` pin the
/// matching `NSAppearance`. No-op off macOS, where window chrome isn't ours to
/// paint this way.
#[cfg(target_os = "macos")]
#[expect(
    unsafe_code,
    reason = "reading the framework's NSAppearanceName statics to set NSApp.appearance"
)]
pub fn set_app_appearance(appearance: Appearance) {
    use objc2_app_kit::{
        NSAppearance, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSApplication,
    };
    use objc2_foundation::MainThreadMarker;

    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let named = match appearance {
        Appearance::System => None,
        // SAFETY: `NSAppearanceNameAqua` is an AppKit `extern static` typed
        // `&'static NSAppearanceName`; its non-lazy binding is resolved when the
        // framework loads, before `main`, and AppKit never reassigns it — so
        // this is a shared read of a live `&'static` of the declared type.
        Appearance::Light => NSAppearance::appearanceNamed(unsafe { NSAppearanceNameAqua }),
        // SAFETY: `NSAppearanceNameDarkAqua` is an AppKit `extern static` typed
        // `&'static NSAppearanceName`; its non-lazy binding is resolved when the
        // framework loads, before `main`, and AppKit never reassigns it — so
        // this is a shared read of a live `&'static` of the declared type.
        Appearance::Dark => NSAppearance::appearanceNamed(unsafe { NSAppearanceNameDarkAqua }),
    };
    NSApplication::sharedApplication(mtm).setAppearance(named.as_deref());
}

#[cfg(not(target_os = "macos"))]
pub fn set_app_appearance(_appearance: Appearance) {}

/// The host CPU architecture name, exactly as the release manifest writes it
/// (`"arm64"` or the compile target, e.g. `"x86_64"`).
///
/// On Windows this is deliberately not just `std::env::consts::ARCH`: a x64
/// process running under emulation on an ARM64 host reports
/// `ARCH == "x86_64"` (Gearport#2915 - the updater then pins an ARM64
/// machine to the x64 release forever, because the process machine hides
/// the emulation). `IsWow64Process2` reports the **native** machine
/// alongside the process one, so the emulation is deniable. Fallback
/// (non-Windows, API failure, no emulation) is the compile-time
/// architecture - the same value consumers saw before, unchanged for
/// every real host.
#[must_use]
pub fn host_arch() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        if let Some(arch) = native_host_arch() {
            return arch;
        }
    }
    match std::env::consts::ARCH {
        "aarch64" => "arm64",
        other => other,
    }
}

/// Maps an `IsWow64Process2` result to a manifest arch, or `None` for
/// every pair that is not the emulated case - a genuinely x64 host, an
/// i386 process on x64, an unknown pair - so the caller keeps the
/// process architecture.
#[must_use]
fn host_arch_from_machines(process_machine: u16, native_machine: u16) -> Option<&'static str> {
    const IMAGE_FILE_MACHINE_AMD64: u16 = 0x8664;
    const IMAGE_FILE_MACHINE_ARM64: u16 = 0xAA64;
    // x64 process emulated on an ARM64 host: the manifest must follow the
    // host itself, not the emulated process machine.
    if process_machine == IMAGE_FILE_MACHINE_AMD64 && native_machine == IMAGE_FILE_MACHINE_ARM64 {
        Some("arm64")
    } else {
        None
    }
}

#[cfg(target_os = "windows")]
#[expect(
    unsafe_code,
    reason = "IsWow64Process2 reads a pseudo handle and two out-params via kernel32"
)]
fn native_host_arch() -> Option<&'static str> {
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, IsWow64Process2};
    let mut process_machine: u16 = 0;
    let mut native_machine: u16 = 0;
    // SAFETY: kernel32 reads the pseudo handle and writes the two
    // out-parameters; no pointers, threads or resources cross the call.
    let ok = unsafe {
        IsWow64Process2(
            GetCurrentProcess(),
            &raw mut process_machine,
            &raw mut native_machine,
        )
    };
    if ok == 0 {
        return None;
    }
    host_arch_from_machines(process_machine, native_machine)
}

#[cfg(test)]
mod host_arch_tests {
    use super::{host_arch, host_arch_from_machines};

    const IMAGE_FILE_MACHINE_I386: u16 = 0x014C;
    const IMAGE_FILE_MACHINE_AMD64: u16 = 0x8664;
    const IMAGE_FILE_MACHINE_ARM64: u16 = 0xAA64;

    #[test]
    fn emulated_x64_on_an_arm64_host_reports_arm64() {
        assert_eq!(
            host_arch_from_machines(IMAGE_FILE_MACHINE_AMD64, IMAGE_FILE_MACHINE_ARM64),
            Some("arm64")
        );
    }

    #[test]
    fn a_plain_x64_pair_reports_nothing() {
        assert_eq!(
            host_arch_from_machines(IMAGE_FILE_MACHINE_AMD64, IMAGE_FILE_MACHINE_AMD64),
            None
        );
    }

    #[test]
    fn unknown_and_i386_pairs_report_nothing() {
        assert_eq!(host_arch_from_machines(0, 0), None);
        assert_eq!(
            host_arch_from_machines(IMAGE_FILE_MACHINE_I386, IMAGE_FILE_MACHINE_AMD64),
            None
        );
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn live_call_matches_the_process_arch_on_a_real_host() {
        // Smoke for the FFI path: on this (x64) host the pair is
        // (AMD64, AMD64) → no override, same value as before.
        let expected = match std::env::consts::ARCH {
            "aarch64" => "arm64",
            other => other,
        };
        assert_eq!(host_arch(), expected);
    }
}
