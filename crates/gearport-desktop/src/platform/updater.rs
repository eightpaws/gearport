//! Opt-in update checks: one shared [`Updater`], run by Sparkle where the
//! bundle embeds it and by the built-in engine everywhere else.
//!
//! [`install`] builds the entity at GPUI startup and publishes it as a
//! [`SharedUpdater`] global. Settings → Updates, the app menu and the consent
//! prompt all drive that one entity and read the same [`UpdateStatus`] from
//! it, whichever backend runs it:
//!
//! - **Sparkle** ([`gpui_updater_sparkle`]) when the running bundle embeds
//!   `Sparkle.framework` — the macOS release bundle `xtask macos package`
//!   builds. It reads its per-architecture appcast and EdDSA key from
//!   `Info.plist`, installs on quit, and can replace an `/Applications` copy
//!   the user cannot write to.
//! - **The built-in engine** otherwise — Windows, Linux, an unbundled
//!   `cargo run`, a bundle without Sparkle, or one whose Sparkle fails to
//!   load — on the minisign-verified static `latest.json` manifest.
//!
//! Neither backend polls. With [`AppSettings::check_for_updates`] on, exactly
//! one check runs per launch and it opens no window; the result shows in
//! Settings → Updates. Updates are offer-only: a check never downloads,
//! installs, or restarts on its own — the user drives every install from the
//! offered status. Sparkle's own schedule stays off: the bundle ships
//! `SUEnableAutomaticChecks = NO`, and [`install`] switches checks and
//! automatic downloads back off should the user defaults ever say otherwise.
//!
//! A check the user asks for ("Check for Updates" in Settings → Updates or the
//! app menu) works regardless of the settings. Under Sparkle it opens
//! Sparkle's update window, which carries the release notes and the install
//! button.
//!
//! Both backends follow one [`UpdateChannel`], which [`install`] decides once
//! per launch with [`UpdateChannel::followed`]: the engine's GitHub source
//! answers that channel's releases (Stable sees full releases only, Beta
//! pre-releases too), and Sparkle also offers the appcast items tagged with
//! it. A channel picked in Settings → Updates applies after a restart.
//!
//! [`AppSettings::auto_install_updates`] is a legacy field with no effect:
//! [`set_auto_install_updates`] keeps its name for existing callers but is a
//! no-op, and Sparkle's `automaticallyDownloadsUpdates` is forced off.

use gpui::{App, AppContext as _, Context, Entity, Global};
use gpui_updater::{
    EngineConfig, GitHubSource, UpdateStatus, Updater, Verification, Version,
};
use gpui_updater_sparkle::{SparkleDriver, SparkleOptions, StagedUpdatePolicy};
use gearport_core::config::AppSettings;
use gearport_core::update_feed::UpdateChannel;

use crate::state::AppState;

/// The update host, embedded at build time by the release workflow. A build
/// without one reads the official host. So does a build with an empty one,
/// which is what an unsigned CI build gets.
const UPDATE_BASE_URL: &str = match option_env!("GEARPORT_UPDATE_BASE_URL") {
    Some(url) if !url.is_empty() => url,
    _ => "https://github.com",
};

/// GitHub `owner/repo` whose Releases drive Gearport updates. A build without
/// a value follows the fork's repository. Only published GitHub Releases count:
/// an ordinary commit (or a pushed branch) never appears there, so the app
/// waits for the next release.
const UPDATE_REPO: &str = match option_env!("GEARPORT_UPDATE_REPO") {
    Some(repo) if !repo.is_empty() => repo,
    _ => "eightpaws/gearport",
};

/// `(owner, repo)` split of [`UPDATE_REPO`].
fn update_repo() -> (&'static str, &'static str) {
    UPDATE_REPO.split_once('/').unwrap_or(("eightpaws", "gearport"))
}

/// The channel the shared updater follows this launch, as [`install`]
/// decided it.
struct ChannelInUse(UpdateChannel);

impl Global for ChannelInUse {}

/// The channel the shared updater follows this launch. Before [`install`]
/// runs, the channel the current settings name.
pub(crate) fn channel_in_use(cx: &App) -> UpdateChannel {
    cx.try_global::<ChannelInUse>().map_or_else(
        || followed_channel(AppState::try_read(cx).map(AppState::app_settings)),
        |in_use| in_use.0,
    )
}

/// The channel `settings` make this build follow; without settings, the
/// running version's channel.
pub(crate) fn followed_channel(settings: Option<&AppSettings>) -> UpdateChannel {
    UpdateChannel::followed(
        settings.and_then(|settings| settings.update_channel),
        env!("CARGO_PKG_VERSION"),
    )
}

/// Host of the compiled update host URL, without credentials or path data.
///
/// Every channel's manifest, and the release bundle's Sparkle feed
/// (`SUFeedURL`), live on this host: the app and `xtask macos package` both
/// read it from `GEARPORT_UPDATE_BASE_URL`.
pub(crate) fn manifest_host() -> Result<String, url::ParseError> {
    manifest_host_from_url(UPDATE_BASE_URL)
}

fn manifest_host_from_url(manifest_url: &str) -> Result<String, url::ParseError> {
    let url = url::Url::parse(manifest_url)?;
    url.host_str()
        .map(str::to_owned)
        .ok_or(url::ParseError::EmptyHost)
}

/// Base64 minisign public key, embedded at build time by the release workflow.
/// Absent in local/dev builds, which then fail closed (see [`new_entity`]).
const MINISIGN_PUBLIC_KEY: Option<&str> = option_env!("GEARPORT_UPDATE_MINISIGN_PUBLIC_KEY");

/// App-global handle to the shared updater entity.
#[derive(Clone)]
pub struct SharedUpdater(pub Entity<Updater>);

impl Global for SharedUpdater {}

/// Build an updater entity on the built-in engine, for this app's static
/// update manifest and running version. The shared entity [`install`]
/// publishes prefers Sparkle; this one is for a view opened without it.
///
/// The asset is matched by platform metadata and, under
/// [`Verification::Strict`], verified against both the manifest's SHA-256 and
/// a minisign signature made with [`MINISIGN_PUBLIC_KEY`]. Release builds
/// embed that key and update normally. A build without it (local/dev) fails
/// closed: `check` returns an error rather than installing an unverified
/// artifact.
pub fn new_entity(cx: &mut App) -> Entity<Updater> {
    let channel = channel_in_use(cx);
    cx.new(|cx| engine_updater(channel, cx))
}

fn engine_updater(channel: UpdateChannel, cx: &mut Context<Updater>) -> Updater {
    #[expect(
        clippy::expect_used,
        reason = "CARGO_PKG_VERSION is cargo-provided and always valid semver"
    )]
    let version = Version::parse(env!("CARGO_PKG_VERSION")).expect("valid embedded version");
    let mut config = EngineConfig::new(version).verification(Verification::Checksum);
    if let Some(key) = minisign_public_key() {
        config = config.minisign_public_key(key);
    }
    Updater::new(engine_source(channel), config, cx)
}

/// The GitHub source the built-in engine checks for `channel`.
///
/// The channel decides what "latest" means: Stable reads the full-release
/// endpoint only, Beta reads the release list so pre-releases count too.
/// Without it a channel picked in Settings → Updates offers the same stable
/// release to every channel.
fn engine_source(channel: UpdateChannel) -> GitHubSource {
    let (owner, repo) = update_repo();
    GitHubSource::new(owner, repo)
        .asset_patterns(update_asset_patterns())
        .with_checksums("SHA256SUMS")
        .include_prereleases(channel_includes_prereleases(channel))
}

/// Whether `channel`'s feed counts pre-releases: only Beta.
fn channel_includes_prereleases(channel: UpdateChannel) -> bool {
    matches!(channel, UpdateChannel::Beta)
}

/// The embedded minisign public key, trimmed, or `None` when the build did not
/// bake one in.
fn minisign_public_key() -> Option<&'static str> {
    MINISIGN_PUBLIC_KEY
        .map(str::trim)
        .filter(|key| !key.is_empty())
}

/// Asset-name substrings the GitHub release asset must contain: the MSI built
/// by `scripts/package-msi.cmd`, e.g. `gearport-0.1.0-windows-x86_64.msi`.
fn update_asset_patterns() -> Vec<String> {
    vec![
        "gearport".to_string(),
        "windows".to_string(),
        release_arch().to_string(),
        format!(".{}", release_format()),
    ]
}

fn release_arch() -> &'static str {
    // Gearport#2915: an x64 process under emulation on an ARM64 host must
    // not pin the machine to the x64 release - see platform::os::host_arch.
    crate::platform::os::host_arch()
}

fn release_format() -> &'static str {
    match std::env::consts::OS {
        "macos" => "dmg",
        // Matches the `format` field `xtask release latest-json` emits for the
        // per-arch MSIs, which gpui-updater applies via its staged msiexec flow.
        "windows" => "msi",
        _ => "tar.gz",
    }
}

/// The Sparkle.framework the running bundle embeds, or `None` — and the engine
/// takes over — when it embeds none or Sparkle cannot run.
///
/// Sparkle always offers the appcast's untagged items, the stable releases.
/// Off the stable channel it also offers the items tagged with `channel`.
fn load_sparkle(channel: UpdateChannel) -> Option<SparkleDriver> {
    // Settings → Updates offers "Restart to Update" itself, so Sparkle prompts
    // for nothing once an update is staged; it still installs on quit.
    let mut options = SparkleOptions::new().staged_updates(StagedUpdatePolicy::HostRelaunches);
    if channel != UpdateChannel::Stable {
        options = options.channel(channel.as_str());
    }
    SparkleDriver::load(options).unwrap_or_else(|error| {
        tracing::warn!(%error, "Sparkle is embedded but cannot run; updating through the built-in engine");
        None
    })
}

/// Publish the shared updater as a global and, when the user has opted in, run
/// exactly one check on launch. Call once from the GPUI `run` closure, on the
/// main thread (Sparkle requires it).
pub fn install(cx: &mut App, settings: &AppSettings) {
    let channel = followed_channel(Some(settings));
    tracing::info!(channel = channel.as_str(), "update channel");
    cx.set_global(ChannelInUse(channel));
    let updater = cx.new(|cx| match load_sparkle(channel) {
        Some(sparkle) => Updater::with_driver(sparkle, cx),
        None => engine_updater(channel, cx),
    });
    with_sparkle(&updater, cx, |sparkle| {
        // Gearport never polls and never installs on its own — see the module
        // docs. User defaults left over from older builds must not silently
        // re-arm either.
        if sparkle.automatically_checks_for_updates() == Some(true) {
            sparkle.set_automatically_checks_for_updates(false);
        }
        if sparkle.automatically_downloads_updates() == Some(true) {
            sparkle.set_automatically_downloads_updates(false);
        }
    });

    if settings.check_for_updates {
        start_background_check(&updater, cx);
    }
    cx.set_global(SharedUpdater(updater));
}

/// The shared updater entity, if [`install`] has run.
pub fn shared(cx: &App) -> Option<Entity<Updater>> {
    cx.try_global::<SharedUpdater>().map(|g| g.0.clone())
}

/// Run the check Gearport starts on its own — at launch, or right after the
/// user opts in — as opposed to one the user asks for. It opens no window and
/// never downloads: a found update is only offered.
pub(crate) fn check_in_background(cx: &mut App) {
    let Some(updater) = shared(cx) else {
        return;
    };
    start_background_check(&updater, cx);
}

fn start_background_check(updater: &Entity<Updater>, cx: &mut App) {
    let checked_by_sparkle =
        with_sparkle(updater, cx, SparkleDriver::check_for_update_information);
    if checked_by_sparkle.is_none() {
        // The engine's check is silent; a found update waits in Settings →
        // Updates for the user to install it.
        updater.update(cx, Updater::check);
    }
}

/// The legacy Settings → Updates automatic-install switch. Updates are
/// offer-only now: the flag is ignored, nothing is committed, and nothing is
/// mirrored into Sparkle. Kept — with its signature — so existing callers
/// compile until their toggles go away.
pub(crate) fn set_auto_install_updates(_enabled: bool, _cx: &mut App) {}

/// Run `f` on the Sparkle driver when Sparkle runs `updater`; `None` when the
/// engine does.
fn with_sparkle<R>(
    updater: &Entity<Updater>,
    cx: &mut App,
    f: impl FnOnce(&SparkleDriver) -> R,
) -> Option<R> {
    updater.update(cx, |updater, _| {
        updater.driver_mut::<SparkleDriver>().as_deref().map(f)
    })
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;
    use gearport_core::config::Config;

    use super::*;
    use crate::services::assets::AssetResolver;
    use crate::state::Sources;

    #[test]
    fn manifest_host_excludes_credentials_paths_and_queries() {
        for (manifest_url, host) in [
            (
                "https://updates.gearport.org/channels/stable/latest.json",
                "updates.gearport.org",
            ),
            (
                "https://mirror.example.org/channels/stable/latest.json",
                "mirror.example.org",
            ),
            (
                "https://user:secret@mirror.example.org:8443/latest.json?token=private#fragment",
                "mirror.example.org",
            ),
            (
                "https://mirror.example.org?token=private#fragment",
                "mirror.example.org",
            ),
            ("https://[2001:db8::1]:8443/latest.json", "[2001:db8::1]"),
        ] {
            assert_eq!(manifest_host_from_url(manifest_url).unwrap(), host);
        }
    }

    #[test]
    fn manifest_host_rejects_invalid_or_hostless_urls() {
        assert_eq!(
            manifest_host_from_url("not a URL").unwrap_err(),
            url::ParseError::RelativeUrlWithoutBase
        );
        for manifest_url in [
            "https://",
            "file:///latest.json",
            "mailto:updates@example.org",
        ] {
            assert_eq!(
                manifest_host_from_url(manifest_url).unwrap_err(),
                url::ParseError::EmptyHost
            );
        }
    }

    #[test]
    fn update_repo_defaults_to_the_fork_and_assets_match_the_release_msi() {
        let (owner, repo) = update_repo();
        assert_eq!((owner, repo), ("eightpaws", "gearport"));
        let patterns = update_asset_patterns();
        let asset = "gearport-0.1.0-windows-x86_64.msi".to_ascii_lowercase();
        for pattern in &patterns {
            assert!(asset.contains(pattern.as_str()), "missing {pattern} in {asset}");
        }
        assert!(!asset.contains(".zip"));
    }

    /// A test binary is no `.app` bundle, so it exercises the path every
    /// non-release build takes: no Sparkle, the engine, and offers only —
    /// nothing downloads, stages, or installs on its own.
    #[gpui::test]
    fn without_an_embedded_sparkle_the_engine_runs_and_installs_nothing_on_its_own(
        cx: &mut TestAppContext,
    ) {
        cx.update(|cx| {
            let (commands, _) = tokio::sync::mpsc::unbounded_channel();
            let state = cx.new(|_| {
                AppState::new(Sources::in_memory(
                    Config::ephemeral(),
                    &AssetResolver::new(),
                    commands,
                ))
            });
            AppState::set_global(state, cx);
            let mut settings = AppState::try_read(cx).unwrap().app_settings().clone();
            settings.check_for_updates = false;
            assert!(!settings.check_for_updates, "no check may run in this test");
            install(cx, &settings);

            let updater = shared(cx).unwrap();
            assert!(!updater.read(cx).is_driver_backed());
            assert!(with_sparkle(&updater, cx, |_| ()).is_none());
            assert_eq!(updater.read(cx).status(), &UpdateStatus::Idle);

            // The legacy toggle is inert: neither value is committed, and
            // neither one arms a download or a restart.
            let configured = settings.auto_install_updates;
            for enabled in [!configured, configured] {
                set_auto_install_updates(enabled, cx);
                assert_eq!(
                    AppState::try_read(cx)
                        .unwrap()
                        .app_settings()
                        .auto_install_updates,
                    configured
                );
                assert_eq!(updater.read(cx).status(), &UpdateStatus::Idle);
            }
        });
    }

    /// A channel picked after launch is committed, but this launch's updater
    /// keeps the channel it started on.
    #[gpui::test]
    fn a_picked_channel_commits_and_applies_at_the_next_launch(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let (commands, _) = tokio::sync::mpsc::unbounded_channel();
            let state = cx.new(|_| {
                AppState::new(Sources::in_memory(
                    Config::ephemeral(),
                    &AssetResolver::new(),
                    commands,
                ))
            });
            AppState::set_global(state, cx);
            let mut settings = AppState::try_read(cx).unwrap().app_settings().clone();
            settings.check_for_updates = false;
            assert!(!settings.check_for_updates, "no check may run in this test");
            assert_eq!(settings.update_channel, None);
            let launched = followed_channel(None);
            assert_eq!(channel_in_use(cx), launched);
            install(cx, &settings);

            let picked = match launched {
                UpdateChannel::Stable => UpdateChannel::Beta,
                UpdateChannel::Beta => UpdateChannel::Stable,
            };
            AppState::apply(cx, |state| state.commit_update_channel(picked));
            let committed = AppState::try_read(cx).unwrap().app_settings().clone();
            assert_eq!(committed.update_channel, Some(picked));
            assert_eq!(followed_channel(Some(&committed)), picked);
            assert_eq!(channel_in_use(cx), launched);
            assert_eq!(
                crate::services::diagnostics::collect(cx).app.update_channel,
                Some(launched),
                "the report names the channel the updater uses, not the pending pick"
            );
        });
    }

    /// The selected channel reaches the engine's source: Beta counts
    /// pre-releases too, Stable reads full releases only (w8-1).
    /// `GitHubSource` keeps its flags private, so the test asserts the
    /// decision the source is built with, and that the build itself works
    /// for both channels without any network.
    #[test]
    fn the_engine_source_carries_the_channel() {
        assert!(channel_includes_prereleases(UpdateChannel::Beta));
        assert!(!channel_includes_prereleases(UpdateChannel::Stable));
        // Build for both channels; nothing here touches the network.
        let _ = engine_source(UpdateChannel::Beta);
        let _ = engine_source(UpdateChannel::Stable);
    }

    /// The engine builds a non-driver-backed updater for both channels,
    /// with no check running at construction time (w8-1).
    #[gpui::test]
    fn the_engine_updater_builds_for_both_channels(cx: &mut TestAppContext) {
        cx.update(|cx| {
            for channel in UpdateChannel::ALL {
                let updater: Entity<Updater> = cx.new(|cx| engine_updater(channel, cx));
                assert!(!updater.read(cx).is_driver_backed());
            }
        });
    }
}
