# Gearport

**A local-first, native alternative to Logitech Options+, G HUB, and LGS for Logitech devices, written in Rust.**

Gearport talks directly to Logitech hardware over HID++ and UVC, keeps your settings in a plain TOML file, and works without an account, cloud service, or telemetry.

[Download the latest release](https://github.com/eightpaws/gearport/releases/latest) · [Changelog](CHANGELOG.md) · [Usage](docs/USAGE.md) · [User guide](docs/help/user-guide-0.1.md)

---

## Why Gearport

Vendor software for Logitech hardware is large, account-driven, and tied to the vendor's cloud and update pipeline. Gearport is a small native app that does the same everyday jobs locally:

- **No account, no cloud, no telemetry.** All settings stay on your machine.
- **Direct device control.** HID++ for mice, keyboards, receivers, and lighting; UVC for supported Logitech cameras.
- **Plain-text configuration.** One `config.toml` you can read, back up, and sync yourself.
- **Scriptable.** A real CLI next to the GUI, with a JSON automation API and hardware diagnostics.
- **Light and native.** Rust and GPUI instead of an Electron shell.

## What Gearport does today

- **Mice and keyboards:** button and gesture remapping, DPI, SmartShift, report rate, scroll settings, battery status and notifications, profiles.
- **Logitech G710+:** dedicated panel with LED status, brightness 0..15, M1-M3 / M-R keys, Game mode (the keyboard's hardware Win-lock toggle - Gearport adds no separate software Win-lock), and a manual snapshot (Backup) control.
- **Receivers:** Bolt and Unifying receiver inventory and pairing actions with confirmation.
- **Import and rollback:** import profiles from G HUB and LGS with conflict detection, dry-run plans, and rollback.
- **Vendor software guard:** inspect Logitech services, processes, and autostart entries, then disable or restore them explicitly with a journal.
- **Cameras and lighting:** UVC camera controls and preview, plus lighting settings for supported devices. At launch the app runs one metadata-only enumeration - it lists camera devices but opens no stream. Opening a camera takes an explicit action: **Find cameras** in the Home header refreshes the device list, **Check camera** in the Camera tab starts the preview. Nothing scans on a timer. Antivirus software (for example Kaspersky) may ask for camera permission the first time a preview opens; allow it once and it stays quiet.
- **Overlay:** optional actions ring and input indicators as a separate lightweight process.
- **Updates:** Gearport checks GitHub Releases once at launch and offers a new version - as a banner under the Home header and on the Settings -> Updates page (`Download & Install` / `Later`). It does not download or install anything until you press the button yourself.

## Current status

**Version 0.1.2 - active development, early 0.1.x.**

- **Windows 11 x64 is the tested target.** The release ships a per-user MSI with `Gearport.exe`, `gearport-agent.exe`, `gearport-overlay.exe`, and `gearport.exe` (CLI).
- **The codebase builds for macOS and Linux**, but this fork does not publish or validate those installers yet.
- **Feature set is still changing.** This is a young fork; expect rough edges, missing device models, and occasional breaking config changes. Please report bugs with your exact device model, Windows version, and the relevant log lines.
- **Auto-update policy from 0.1.2:** offer-only - one silent check per launch, nothing downloads or installs without an explicit click; 0.1.2 was installed manually because 0.1.1 did not have the offer-only update flow; later releases will appear as an update offer.
- **No affiliation with Logitech.** Logitech, Options+, G HUB, and LGS are trademarks of their respective owner.

## Roadmap

Near term (0.1.x):

- Finish live validation of full G710+ support on real hardware: all keys, lighting, Game mode, profiles, reconnect and sleep.
- Verify the offer-only update flow end to end on the next release, including `SHA256SUMS`, cancellation, and network errors.
- Keep opening camera streams strictly user-initiated (the launch-time
  list stays metadata-only) and keep the Kaspersky / antivirus trust
  prompt documented.
- Close remaining compatibility and cleanup items: legacy config migration, locale parity, release notes, and known warnings.
- Fix bugs reported by real users instead of growing the feature list.

Later:

- Broader tested Logitech device coverage, especially newer mice and keyboards.
- Code-signed Windows binaries to reduce antivirus prompts.
- Linux and macOS packages if there is demand and someone can test them on real hardware.

## Install (Windows)

1. Open the [latest release](https://github.com/eightpaws/gearport/releases/latest) and download `gearport-0.1.2-windows-x86_64.msi`.
2. Run the MSI. Installation is per-user in `%LOCALAPPDATA%\Programs\Gearport`; administrator rights are not required.
3. Start Gearport from the Start menu. The background agent and overlay start with it.
4. Verify the CLI if needed: `"%LOCALAPPDATA%\Programs\Gearport\bin\gearport.exe" --version`.

Configuration lives in `%USERPROFILE%\.config\gearport\config.toml`.

## How it is built

Gearport is a small set of processes:

- **`gearport-desktop` / `Gearport.exe`** - the GPUI desktop app.
- **`gearport-agent` / `gearport-agent.exe`** - device I/O, HID++ sessions, profiles, and the background service.
- **`gearport-overlay` / `gearport-overlay.exe`** - the optional actions ring and input indicators.
- **`gearport` / `gearport.exe`** - the CLI: devices, diagnostics, migration, and a JSON automation API.

The desktop and agent talk over a versioned IPC protocol. Hardware access stays in the agent; the GUI and overlay are clients.

## Build from source

Requirements: Rust stable and the platform toolchain (on Windows, the MSVC toolchain and WiX for the MSI). See [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) and the scripts in [`scripts/`](scripts/).

Typical local checks:

```text
cargo check --workspace
cargo test --workspace --no-fail-fast
cargo clippy --workspace --all-targets -- -D warnings
```

On Windows the repository uses `cargo-msvc.cmd`; release builds use `scripts/build-release.cmd` and `scripts/package-msi.cmd`.

Those local scripts are a draft path: everything they produce is unsigned and meant for testing on your own machine. Published releases and beta builds are cut only by the CI workflows, which sign the binaries - treat anything packaged locally as unofficial.

## Documentation

- [Usage and CLI](docs/USAGE.md)
- [User guide](docs/help/user-guide-0.1.md)
- [Development](docs/DEVELOPMENT.md)
- [Changelog](CHANGELOG.md)
- [Release notes](https://github.com/eightpaws/gearport/releases)

## License and attribution

Licensed under MIT or Apache-2.0, at your option. See `LICENSE-MIT` and `LICENSE-APACHE`.

Gearport is a fork of an open-source project by AprilNEA. The original copyright and license notices remain in force; see [NOTICE](NOTICE) for attribution details.
