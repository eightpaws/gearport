//! Opt-in update checks: one shared [`Updater`], run by Sparkle where the
//! bundle embeds it and by the built-in engine everywhere else.
//!
//! [`install`] builds the entity at GPUI startup and publishes it as a
//! [`SharedUpdater`] global. Settings → Updates, the app menu and the consent
//! prompt all drive that one entity and read the same [`UpdateStatus`] from
//! it, whichever backend runs it:
//!
//! - **Sparkle** ([`gpui_updater_sparkle`]) when the running bundle embeds
//!   `Sparkle.framework` - the macOS release bundle `xtask macos package`
//!   builds. It reads its per-architecture appcast and EdDSA key from
//!   `Info.plist`, installs on quit, and can replace an `/Applications` copy
//!   the user cannot write to.
//! - **The built-in engine** otherwise - an unbundled `cargo run`, a bundle
//!   without Sparkle, or one whose Sparkle fails to load - against the
//!   repository's published GitHub Releases, verifying every download
//!   against the release's SHA256SUMS. Its asset patterns carry the running
//!   platform's own release marker, so a Windows install matches the
//!   published MSI and a macOS install without Sparkle matches the DMG;
//!   Linux distribution packages are not in-app artifacts - those installs
//!   update through their package manager, the policy the release manifest
//!   follows too. Minisign signatures are verified when a release
//!   advertises one on the release object, but detached `.minisig` assets
//!   are not requested yet: the engine's pattern
//!   matcher would also match a signature file as the artifact.
//!
//! Neither backend polls. With [`AppSettings::check_for_updates`] on, exactly
//! one check runs per launch and it opens no window; the result shows in
//! Settings → Updates. Installation is offer-only by default: a check never
//! downloads, installs, or restarts on its own - the user drives every install
//! from the offered status. The single exception is the opt-in
//! [`AppSettings::auto_update`]: turned on, an offer found by a check is
//! downloaded and installed without asking, but a staged update still waits
//! for the user to restart into it. Sparkle's own schedule stays off: the
//! bundle ships `SUEnableAutomaticChecks = NO`, and [`install`] switches
//! checks and automatic downloads back off should the user defaults ever say
//! otherwise.
//!
//! A check the user asks for ("Check for Updates" in Settings → Updates or the
//! app menu) works regardless of the settings. Under Sparkle it opens
//! Sparkle's update window, which carries the release notes and the install
//! button.
//!
//! Both backends follow one [`UpdateChannel`], which [`install`] seeds once
//! per launch with [`UpdateChannel::followed`]: the engine's GitHub source
//! answers that channel's releases (Stable sees full releases only, Beta
//! pre-releases too), and Sparkle also offers the appcast items tagged with
//! it. A channel picked in Settings → Updates applies within this launch at
//! once: [`switch_channel`] records the pick and re-checks on it right away,
//! and the persisted setting carries it into the next launch either way.
//! Under Sparkle the appcast tag filter stays what launch loaded, so a
//! mid-launch pick reaches the bundle feed from the next launch on.
//!
//! [`AppSettings::auto_install_updates`] is a legacy field with no effect:
//! its value is discarded on load, it is never written back, and Sparkle's
//! `automaticallyDownloadsUpdates` is forced off.

use std::sync::atomic::{AtomicU8, Ordering};

use gpui::{App, AppContext as _, Context, Entity, Global};
use gpui_updater::{
    EngineConfig, GitHubSource, Release, UpdateSource, UpdateStatus, Updater, Verification,
    Version,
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

/// Sentinel for "nothing recorded yet" in [`CHECK_CHANNEL`], kept apart from
/// every encoded channel so [`decode_channel`] reads it as unset.
const CHANNEL_UNSET: u8 = u8::MAX;

/// The channel this launch's checks and downloads follow, once anything has
/// been recorded. One decision, one owner: [`install`] seeds the launch
/// channel and [`switch_channel`] records a later pick; the engine source
/// reads it per fetch and [`channel_in_use`] reports it. Readers run off the
/// main thread (the engine fetches on a background task), so this is an
/// atomic rather than a GPUI global. While nothing is recorded it reads as
/// unset and the current settings decide, exactly as before [`install`] ran.
static CHECK_CHANNEL: AtomicU8 = const { AtomicU8::new(CHANNEL_UNSET) };

/// The encoded form of `channel`; inverse of [`decode_channel`]. The two
/// mappings must stay adjacent: a third channel breaks [`encode_channel`] at
/// compile time and would silently read as unset in the decoder.
fn encode_channel(channel: UpdateChannel) -> u8 {
    match channel {
        UpdateChannel::Stable => 0,
        UpdateChannel::Beta => 1,
    }
}

fn decode_channel(value: u8) -> Option<UpdateChannel> {
    match value {
        0 => Some(UpdateChannel::Stable),
        1 => Some(UpdateChannel::Beta),
        _ => None,
    }
}

/// Record `channel` as the channel this launch's checks and downloads follow.
fn record_channel(channel: UpdateChannel) {
    CHECK_CHANNEL.store(encode_channel(channel), Ordering::Relaxed);
}

/// The channel last recorded by [`record_channel`], or `None` while nothing
/// has been recorded.
fn recorded_channel() -> Option<UpdateChannel> {
    decode_channel(CHECK_CHANNEL.load(Ordering::Relaxed))
}

/// The channel the shared updater follows this launch: what [`install`]
/// seeded, or what [`switch_channel`] recorded since. Before either ran, the
/// channel the current settings name.
pub(crate) fn channel_in_use(cx: &App) -> UpdateChannel {
    recorded_channel()
        .unwrap_or_else(|| followed_channel(AppState::try_read(cx).map(AppState::app_settings)))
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
/// Absent in local/dev builds, which then verify downloads against the
/// checksum alone (see [`new_entity`]).
const MINISIGN_PUBLIC_KEY: Option<&str> = option_env!("GEARPORT_UPDATE_MINISIGN_PUBLIC_KEY");

/// App-global handle to the shared updater entity.
#[derive(Clone)]
pub struct SharedUpdater(pub Entity<Updater>);

impl Global for SharedUpdater {}

/// Build an updater entity on the built-in engine, for this app's published
/// GitHub Releases and running version. The shared entity [`install`]
/// publishes prefers Sparkle; this one is for a view opened without it.
///
/// The asset is matched by platform metadata and verified under
/// [`Verification::Checksum`]: the release must publish a SHA-256 (through
/// its `SHA256SUMS` asset) that the download matches, or the operation ends
/// in [`gpui_updater::UpdateStatus::Errored`] - nothing installs unverified.
/// Builds embedding [`MINISIGN_PUBLIC_KEY`] additionally verify the release's
/// detached minisign signature when one is published; builds without the key
/// (local/dev) verify the checksum alone.
pub fn new_entity(cx: &mut App) -> Entity<Updater> {
    // Seed the slot for an entity built without [`install`]: the source
    // resolves its channel per fetch off the main thread, where settings are
    // not readable, so the decision made here is recorded for the entity's
    // whole life. A recorded pick reads back unchanged.
    let channel = channel_in_use(cx);
    record_channel(channel);
    cx.new(engine_updater)
}

fn engine_updater(cx: &mut Context<Updater>) -> Updater {
    Updater::new(ChannelFollowedSource, engine_config(), cx)
}

/// The engine source that resolves its feed channel per check.
///
/// The engine fixes its source when it is constructed, but a channel picked
/// mid-launch must redirect this launch's checks and downloads without
/// rebuilding the shared entity open views observe. Every fetch therefore
/// reads the recorded channel ([`record_channel`]'s decision) and builds that
/// channel's GitHub source: Beta counts pre-releases too, Stable reads full
/// releases only. With nothing recorded - before [`install`] or
/// [`record_channel`] ran - the running version's own channel decides.
struct ChannelFollowedSource;

impl UpdateSource for ChannelFollowedSource {
    fn fetch_latest(&self) -> gpui_updater::Result<Release> {
        let channel = recorded_channel().unwrap_or_else(|| followed_channel(None));
        tracing::debug!(channel = channel.as_str(), "resolving the update feed channel");
        engine_source(channel).fetch_latest()
    }
}

/// The engine configuration Gearport ships: the running version, the
/// checksum-required policy, and the embedded release key when the build has
/// one. Split out so tests can pin the policy the app actually runs with.
fn engine_config() -> EngineConfig {
    #[expect(
        clippy::expect_used,
        reason = "CARGO_PKG_VERSION is cargo-provided and always valid semver"
    )]
    let version = Version::parse(env!("CARGO_PKG_VERSION")).expect("valid embedded version");
    let mut config = EngineConfig::new(version).verification(Verification::Checksum);
    if let Some(key) = minisign_public_key() {
        config = config.minisign_public_key(key);
    }
    config
}

/// The GitHub source the built-in engine checks for `channel`.
///
/// The channel decides what "latest" means: Stable reads the full-release
/// endpoint only, Beta reads the release list so pre-releases count too.
/// Without it a channel picked in Settings → Updates offers the same stable
/// release to every channel.
///
/// Downloads are verified against the release's `SHA256SUMS` entry under the
/// checksum-required policy. Detached minisign signatures are not requested:
/// the engine matches the artifact by name substrings, and a published
/// `<asset>.minisig` also contains every pattern (`.msi` inside `.msi.minisig`),
/// so it can be selected as the artifact and fail every check closed. Enable
/// signatures again once the engine excludes the signature suffix.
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

/// Asset-name substrings the GitHub release asset must contain: the product
/// name, the running platform's release-artifact marker, the host
/// architecture, and the format extension - together they pick e.g.
/// `gearport-0.1.0-windows-x86_64.msi` on Windows or
/// `Gearport-0.1.0-macos-arm64.dmg` on macOS. Release assets spell their
/// platform exactly as `std::env::consts::OS` does (`-windows-`, `-macos-`,
/// `-linux-`), so the marker is that constant rather than a hardcoded
/// `windows`: every platform matches its own published artifacts, and none
/// is told to look for another platform's.
fn update_asset_patterns() -> Vec<String> {
    vec![
        "gearport".to_string(),
        std::env::consts::OS.to_string(),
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

/// The Sparkle.framework the running bundle embeds, or `None` - and the engine
/// takes over - when it embeds none or Sparkle cannot run.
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
    record_channel(channel);
    let updater = cx.new(|cx| match load_sparkle(channel) {
        Some(sparkle) => Updater::with_driver(sparkle, cx),
        None => engine_updater(cx),
    });
    watch_for_new_checks(&updater, cx);
    watch_for_auto_install(&updater, settings.auto_update, cx);
    with_sparkle(&updater, cx, |sparkle| {
        // Gearport never polls and never installs on its own - see the module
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

/// Run the check Gearport starts on its own - at launch, or right after the
/// user opts in - as opposed to one the user asks for. It opens no window and
/// never downloads: a found update is only offered.
pub(crate) fn check_in_background(cx: &mut App) {
    let Some(updater) = shared(cx) else {
        return;
    };
    start_background_check(&updater, cx);
}

/// Point this launch's updater at `channel` now, then check there right away.
///
/// Persists nothing: the caller (Settings → Updates, the version popover)
/// records the pick through AppState; the persisted setting is what the next
/// launch seeds from, unchanged either way. The engine source resolves its
/// channel per check, so this launch's checks - starting with the one the
/// switch kicks off - and the downloads they lead query the chosen feed at
/// once, and nothing already running is cancelled. Under Sparkle the appcast
/// tag filter is fixed when the driver loads, so a mid-launch pick still
/// reaches the bundle feed from the next launch on.
pub(crate) fn switch_channel(cx: &mut App, channel: UpdateChannel) {
    tracing::info!(channel = channel.as_str(), "update channel switched");
    record_channel(channel);
    // The pick promises an answer now: re-check on the chosen channel rather
    // than leave this launch offering whatever the previous channel found.
    if let Some(updater) = shared(cx) {
        start_background_check(&updater, cx);
    }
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

/// The version whose offer the user set aside with "Later", for this launch.
/// Launch-scoped by design: a fresh process starts with none, and the next
/// check clears it (see [`watch_for_new_checks`]) so its outcome is offered.
#[derive(Default)]
struct DismissedOffer(Option<Version>);

impl Global for DismissedOffer {}

/// Set the offer carried by the updater's current status aside ("Later"):
/// the Updates page presents the settled row instead until the next check or
/// the next launch. This touches no setting and cancels no running operation -
/// a check in flight simply finishes unseen.
pub(crate) fn dismiss_current_offer(updater: &Entity<Updater>, cx: &mut App) {
    let UpdateStatus::Available(version) = updater.read(cx).status().clone() else {
        return;
    };
    cx.set_global(DismissedOffer(Some(version)));
    // The entity's own state did not change, but open views redraw off its
    // notifications: nudge one so the offer disappears at once.
    updater.update(cx, |_, cx| cx.notify());
}

/// Whether the offer carried by `status` is the one the user set aside with
/// "Later": such an offer presents as the idle row - channel label, no pill,
/// the Check action - instead of the install offer.
pub(crate) fn offer_is_dismissed(status: &UpdateStatus, cx: &App) -> bool {
    match (status, cx.try_global::<DismissedOffer>()) {
        (UpdateStatus::Available(version), Some(DismissedOffer(dismissed))) => {
            dismissed.as_ref() == Some(version)
        }
        _ => false,
    }
}

/// Clear any "Later" dismissal once the updater starts checking again, so
/// whatever the check finds - the dismissed version included - is offered.
/// Installed on the shared entity in [`install`]; this covers every check
/// entry point (Updates page, app menu, tray, deep links, opt-in toggle)
/// without each of them knowing the dismissal exists.
pub(crate) fn watch_for_new_checks(updater: &Entity<Updater>, cx: &mut App) {
    cx.observe(updater, |updater: Entity<Updater>, cx| {
        if matches!(updater.read(cx).status(), UpdateStatus::Checking)
            && cx.has_global::<DismissedOffer>()
        {
            cx.set_global(DismissedOffer(None));
        }
    })
    .detach();
}

/// The version this launch already handed to automatic installation, so the
/// same offer never triggers a second install (a driver reporting `Found`
/// again must not re-arm the flow).
#[derive(Default)]
struct AutoInstallStarted(Option<Version>);

impl Global for AutoInstallStarted {}

/// Whether a settled offer should be auto-installed: the user opted in, the
/// updater found an update, this launch has not already acted on that exact
/// version, and the user has not set the offer aside with "Later". The whole
/// decision lives here so the wiring below stays mechanical and the rules are
/// testable without an entity.
fn auto_install_decision(
    auto_update: bool,
    status: &UpdateStatus,
    started: Option<&Version>,
    dismissed: bool,
) -> bool {
    auto_update
        && !dismissed
        && matches!(status, UpdateStatus::Available(version) if Some(version) != started)
}

/// Install the opt-in automatic install on the shared updater: whenever a
/// check settles on an offer and [`AppSettings::auto_update`] was on for this
/// launch, start `download_and_install` without asking. Installation stops at
/// staging - nothing restarts on its own. Like the channel choice, the flag
/// is read once per launch, so a change applies at the next one.
fn watch_for_auto_install(updater: &Entity<Updater>, auto_update: bool, cx: &mut App) {
    cx.observe(updater, move |updater: Entity<Updater>, cx| {
        let status = updater.read(cx).status().clone();
        let started = cx
            .try_global::<AutoInstallStarted>()
            .and_then(|started| started.0.clone());
        let dismissed = offer_is_dismissed(&status, cx);
        if !auto_install_decision(auto_update, &status, started.as_ref(), dismissed) {
            return;
        }
        let UpdateStatus::Available(version) = &status else {
            unreachable!("the decision only accepts an available update");
        };
        cx.set_global(AutoInstallStarted(Some(version.clone())));
        tracing::info!(%version, "auto-update is on: installing the offered release");
        updater.update(cx, Updater::download_and_install);
    })
    .detach();
}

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

/// Test scaffolding shared with the Updates page tests: a driver whose check
/// immediately reports a fixed "newer" release, so the offer / dismiss flow
/// runs without any network.
#[cfg(test)]
pub(crate) mod test_support {
    use gpui_updater::{Asset, DriverEvent, DriverEvents, Release, UpdateDriver, Version};

    /// Serializes every test that records or reads `CHECK_CHANNEL`: the
    /// slot is process-global while cargo test runs tests on parallel
    /// threads, so record/switch/assert sequences must not interleave.
    pub(crate) fn channel_slot_lock() -> std::sync::MutexGuard<'static, ()> {
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Reports `version` as an available update on every check.
    pub(crate) struct ScriptedDriver {
        events: Option<DriverEvents>,
        version: Version,
    }

    impl ScriptedDriver {
        pub(crate) fn new(version: &str) -> Self {
            Self {
                events: None,
                version: Version::parse(version).expect("valid test version"),
            }
        }
    }

    impl UpdateDriver for ScriptedDriver {
        fn start(&mut self, events: DriverEvents) {
            self.events = Some(events);
        }

        fn check(&mut self) {
            let Some(events) = &self.events else {
                return;
            };
            events.emit(DriverEvent::Checking);
            events.emit(DriverEvent::Found(Release::new(
                self.version.clone(),
                Asset::new(
                    "gearport-test.msi",
                    "https://updates.example.invalid/gearport-test.msi",
                    0,
                ),
            )));
        }

        fn install(&mut self) {}

        fn relaunch(&mut self) {}
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;
    use gearport_core::config::Config;

    use super::*;
    use gpui_updater::{
        Asset, DriverEvent, DriverEvents, Release, UpdateDriver, UpdateEngine, UpdateSource,
        UpdateStatus,
    };
    use crate::services::assets::AssetResolver;
    use crate::state::Sources;

    /// A driver-backed updater whose every check finds version 9.9.0, watched
    /// for new checks exactly the way [`install`] watches the shared one.
    fn offered_update(cx: &mut TestAppContext) -> Entity<Updater> {
        let updater: Entity<Updater> = cx.update(|cx| {
            let updater =
                cx.new(|cx| Updater::with_driver(test_support::ScriptedDriver::new("9.9.0"), cx));
            watch_for_new_checks(&updater, cx);
            updater
        });
        cx.update(|cx| updater.update(cx, Updater::check));
        cx.run_until_parked();
        cx.update(|cx| {
            assert!(
                matches!(updater.read(cx).status(), UpdateStatus::Available(version)
                    if *version == Version::parse("9.9.0").unwrap()),
                "the scripted driver must offer 9.9.0, got {:?}",
                updater.read(cx).status()
            );
        });
        updater
    }

    /// "Later" hides the offer for this launch and touches nothing else: the
    /// status stays `Available`, so no check, download or setting was harmed.
    #[gpui::test]
    fn later_hides_the_offer_without_cancelling_anything(cx: &mut TestAppContext) {
        let updater = offered_update(cx);
        cx.update(|cx| {
            let status = updater.read(cx).status().clone();
            assert!(!offer_is_dismissed(&status, cx));

            dismiss_current_offer(&updater, cx);

            assert!(
                offer_is_dismissed(updater.read(cx).status(), cx),
                "the offered version must read as dismissed"
            );
            assert!(
                matches!(updater.read(cx).status(), UpdateStatus::Available(_)),
                "dismissing must leave the underlying status alone"
            );
        });
    }

    /// The next check - from any entry point - offers the result again, even
    /// when it is the very version the user set aside.
    #[gpui::test]
    fn a_new_check_offers_the_dismissed_version_again(cx: &mut TestAppContext) {
        let updater = offered_update(cx);
        cx.update(|cx| dismiss_current_offer(&updater, cx));
        cx.update(|cx| {
            assert!(offer_is_dismissed(updater.read(cx).status(), cx));
        });

        cx.update(|cx| updater.update(cx, Updater::check));
        cx.run_until_parked();

        cx.update(|cx| {
            assert!(matches!(updater.read(cx).status(), UpdateStatus::Available(_)));
            assert!(
                !offer_is_dismissed(updater.read(cx).status(), cx),
                "a check the user ran must re-offer its outcome"
            );
        });
    }

    /// Dismissing while nothing is offered is a no-op: no record is kept, so
    /// a later offer is never swallowed by a stale dismissal.
    #[gpui::test]
    fn dismissing_without_an_offer_changes_nothing(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let updater: Entity<Updater> =
                cx.new(|cx| Updater::with_driver(test_support::ScriptedDriver::new("9.9.0"), cx));
            assert_eq!(*updater.read(cx).status(), UpdateStatus::Idle);
            dismiss_current_offer(&updater, cx);
            assert!(
                !cx.has_global::<DismissedOffer>(),
                "a dismissed record must not exist when nothing was offered"
            );
        });
    }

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

    /// The engine looks for its own platform's published artifacts: the
    /// pattern set carries the running OS's marker - never a foreign one -
    /// and every pattern occurs in the canonical asset name that platform's
    /// packaging produces.
    #[test]
    fn update_repo_defaults_to_the_fork_and_asset_patterns_track_the_platform() {
        let (owner, repo) = update_repo();
        assert_eq!((owner, repo), ("eightpaws", "gearport"));
        let os = std::env::consts::OS;
        let patterns = update_asset_patterns();
        assert_eq!(patterns.len(), 4);
        assert_eq!(patterns[0], "gearport");
        assert_eq!(patterns[1], os, "the platform marker must be the running OS");
        assert_eq!(patterns[2], release_arch());
        // The extension is pinned independently of `release_format`.
        let expected_ext = match os {
            "macos" => "dmg",
            "windows" => "msi",
            _ => "tar.gz",
        };
        assert_eq!(patterns[3], format!(".{expected_ext}"));
        #[cfg(not(windows))]
        assert!(
            !patterns.iter().any(|pattern| pattern == "windows"),
            "a non-Windows engine must not demand a windows artifact"
        );
        // Containment against the literal published names: the MSI per
        // scripts/package-msi.cmd, the DMG per the macOS packaging leg.
        // Linux distribution packages are not in-app artifacts, so no
        // literal name is pinned there.
        let canonical = match (os, std::env::consts::ARCH) {
            ("windows", "x86_64") => Some("gearport-0.1.0-windows-x86_64.msi"),
            ("macos", "aarch64") => Some("Gearport-0.1.0-macos-arm64.dmg"),
            _ => None,
        };
        if let Some(canonical) = canonical {
            let asset = canonical.to_ascii_lowercase();
            for pattern in &patterns {
                assert!(
                    asset.contains(pattern.as_str()),
                    "missing {pattern} in {asset}"
                );
            }
        }
    }

    /// A test binary is no `.app` bundle, so it exercises the path every
    /// non-release build takes: no Sparkle, the engine, and offers only -
    /// nothing downloads, stages, or installs on its own.
    #[gpui::test]
    fn without_an_embedded_sparkle_the_engine_runs_and_installs_nothing_on_its_own(
        cx: &mut TestAppContext,
    ) {
        // `install` seeds the process-wide channel slot; keep concurrent
        // readers of that slot out while this test runs.
        let _slot = test_support::channel_slot_lock();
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
        });
    }

    /// Committing a pick persists it but leaves this launch's updater where
    /// it was; `switch_channel` moves the launch onto the pick and re-checks
    /// on it at once, persisting nothing itself - so the committed setting,
    /// not the switch, is what the next launch seeds from.
    #[gpui::test]
    fn a_switched_channel_applies_this_launch_without_rewriting_the_setting(
        cx: &mut TestAppContext,
    ) {
        let _slot = test_support::channel_slot_lock();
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
            // Seed the launch channel exactly as `install` does, then stand
            // the shared entity up with the scripted driver so the re-check
            // the switch starts settles without touching the network.
            let launched = channel_in_use(cx);
            record_channel(launched);
            let updater: Entity<Updater> =
                cx.new(|cx| Updater::with_driver(test_support::ScriptedDriver::new("9.9.0"), cx));
            watch_for_new_checks(&updater, cx);
            cx.set_global(SharedUpdater(updater.clone()));
            assert_eq!(channel_in_use(cx), launched);

            let picked = match launched {
                UpdateChannel::Stable => UpdateChannel::Beta,
                UpdateChannel::Beta => UpdateChannel::Stable,
            };
            AppState::apply(cx, |state| state.commit_update_channel(picked));
            assert_eq!(
                AppState::try_read(cx)
                    .unwrap()
                    .app_settings()
                    .update_channel,
                Some(picked),
                "the pick is committed to the persisted setting"
            );
            assert_eq!(
                channel_in_use(cx),
                launched,
                "a bare commit must not move the running updater"
            );
            assert_eq!(
                crate::services::diagnostics::collect(cx).app.update_channel,
                Some(launched),
                "until the switch, the report names the channel in use"
            );

            switch_channel(cx, picked);
            assert_eq!(
                channel_in_use(cx),
                picked,
                "the switch applies within this launch"
            );
            assert_eq!(
                crate::services::diagnostics::collect(cx).app.update_channel,
                Some(picked),
                "the report follows the channel actually in use"
            );
            assert_eq!(
                AppState::try_read(cx)
                    .unwrap()
                    .app_settings()
                    .update_channel,
                Some(picked),
                "the switch persists nothing; the earlier commit did"
            );
        });
        // The switch kicked off a check on the shared entity; let it settle
        // and confirm the re-check really ran on the switched-updater path.
        cx.run_until_parked();
        cx.update(|cx| {
            assert!(
                matches!(
                    shared(cx).unwrap().read(cx).status(),
                    UpdateStatus::Available(_)
                ),
                "the switch must re-check right away, got {:?}",
                shared(cx).unwrap().read(cx).status()
            );
        });
    }

    /// The channel slot codec round-trips every channel, and the sentinel
    /// decodes to `None` so an unseeded launch falls back to settings.
    #[test]
    fn the_channel_slot_codec_round_trips_and_reserves_the_sentinel() {
        for channel in UpdateChannel::ALL {
            assert_eq!(decode_channel(encode_channel(channel)), Some(channel));
        }
        assert_eq!(decode_channel(CHANNEL_UNSET), None);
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

    /// The engine builds one non-driver-backed updater on the channel-
    /// following source (w8): a single entity serves whichever channel is
    /// recorded, and nothing checks at construction time.
    #[gpui::test]
    fn the_engine_updater_builds_on_the_channel_following_source(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let updater: Entity<Updater> = cx.new(engine_updater);
            assert!(!updater.read(cx).is_driver_backed());
            assert_eq!(updater.read(cx).status(), &UpdateStatus::Idle);
        });
    }

    /// The shipped engine configuration, pinned: checksums are required (a
    /// release publishing no SHA-256 is refused, never installed) and the
    /// minisign key follows whatever the build embedded.
    #[test]
    fn the_shipped_engine_config_requires_checksums_and_wires_the_key() {
        let config = engine_config();
        assert_eq!(config.verification, Verification::Checksum);
        assert_eq!(config.minisign_public_key.as_deref(), minisign_public_key());
        assert_eq!(
            config.current_version,
            Version::parse(env!("CARGO_PKG_VERSION")).unwrap()
        );
    }

    /// A source handing out one canned release, standing in for GitHub so
    /// the tests stay offline.
    struct FixedSource(Release);

    impl UpdateSource for FixedSource {
        fn fetch_latest(&self) -> gpui_updater::Result<Release> {
            Ok(self.0.clone())
        }
    }

    fn fake_release(sha256: Option<&str>, url: &str) -> Release {
        let mut release = Release::new(
            Version::new(999, 0, 0),
            Asset::new("gearport-999.0.0-windows-x86_64.msi", url, 0),
        );
        release.sha256 = sha256.map(str::to_owned);
        release
    }

    /// Serve fixed bytes once over localhost and hand back the URL plus the
    /// server handle. Mirrors the fixture style the update library's own
    /// tests use: socket I/O on a plain thread, no sleeps, no live URLs.
    fn serve_bytes(body: Vec<u8>) -> (String, std::thread::JoinHandle<()>) {
        use std::io::Write;

        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!(
            "http://{}/gearport-fixture.msi",
            listener.local_addr().unwrap()
        );
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            while !request.ends_with(b"\r\n\r\n") {
                let mut byte = [0u8; 1];
                std::io::Read::read_exact(&mut stream, &mut byte).unwrap();
                request.push(byte[0]);
            }
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
                body.len()
            )
            .unwrap();
            stream.write_all(&body).unwrap();
        });
        (url, server)
    }

    /// A check that finds a newer version only offers it: the status lands
    /// on `Available` and stays there - no download, no install, no staging
    /// runs on its own.
    #[gpui::test]
    fn a_found_update_is_offered_and_never_installs_itself(cx: &mut TestAppContext) {
        let updater: Entity<Updater> = cx.new(|cx| {
            Updater::new(
                FixedSource(fake_release(
                    Some(&"d".repeat(64)),
                    "http://127.0.0.1:1/x.msi",
                )),
                engine_config(),
                cx,
            )
        });
        updater.update(cx, Updater::check);
        cx.run_until_parked();
        cx.read(|cx| {
            assert!(
                matches!(updater.read(cx).status(), UpdateStatus::Available(v) if v.major == 999),
                "the check must settle on offering the update, got {:?}",
                updater.read(cx).status()
            );
        });
    }

    /// Under the shipped policy a release publishing no checksum is refused
    /// at check time: it never becomes an offer, let alone an install.
    #[gpui::test]
    fn a_release_without_a_published_checksum_is_refused(cx: &mut TestAppContext) {
        let updater: Entity<Updater> = cx.new(|cx| {
            Updater::new(
                FixedSource(fake_release(None, "http://127.0.0.1:1/x.msi")),
                engine_config(),
                cx,
            )
        });
        updater.update(cx, Updater::check);
        cx.run_until_parked();
        cx.read(|cx| {
            assert!(
                matches!(updater.read(cx).status(), UpdateStatus::Errored(_)),
                "a checksum-less release must end errored, got {:?}",
                updater.read(cx).status()
            );
            assert!(updater.read(cx).available().is_none());
        });
    }

    /// A forged SHA256SUMS entry ends the download in `Errored` and the
    /// install target is never touched: nothing stages, nothing swaps.
    #[gpui::test]
    fn a_forged_checksum_errors_and_leaves_the_install_target_alone(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let install_root = dir.path().join("install");
        std::fs::create_dir(&install_root).unwrap();
        let marker = install_root.join("keep.bin");
        std::fs::write(&marker, b"previous install").unwrap();
        let (url, server) = serve_bytes(b"fixture payload".to_vec());

        // Forged: published, plausible-looking, but not the digest of the
        // bytes the server actually serves.
        let config = engine_config()
            .download_dir(dir.path().join("downloads"))
            .install_root(&install_root);
        let updater: Entity<Updater> = cx.new(|cx| {
            Updater::new(
                FixedSource(fake_release(Some(&"0".repeat(64)), &url)),
                config,
                cx,
            )
        });
        let states = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        cx.update(|cx| {
            let states = states.clone();
            cx.observe(&updater, move |entity, cx| {
                states.borrow_mut().push(entity.read(cx).status().clone());
            })
            .detach();
        });

        updater.update(cx, Updater::check);
        cx.run_until_parked();
        updater.update(cx, Updater::download_and_install);
        cx.run_until_parked();
        server.join().unwrap();
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(120));
        cx.run_until_parked();

        cx.read(|cx| match updater.read(cx).status() {
            UpdateStatus::Errored(message) => assert!(
                message.contains("checksum mismatch"),
                "expected a checksum mismatch, got: {message}"
            ),
            other => panic!("expected Errored, got {other:?}"),
        });
        let states = states.borrow();
        assert!(
            !states
                .iter()
                .any(|state| matches!(state, UpdateStatus::Installing | UpdateStatus::Staged(_))),
            "a failed verification must never reach install or staging: {states:?}"
        );
        drop(states);
        assert_eq!(std::fs::read(&marker).unwrap(), b"previous install");
    }

    /// A minisign public-key fixture taken from the verifier crate's own test
    /// suite. It pairs with no signature that verifies over our payload, which
    /// is exactly what these tests need: a well-formed key whose check fails.
    const FIXTURE_MINISIGN_KEY: &str = "RWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3";

    /// The shipped configuration plus one embedded key: what a signed release
    /// build runs with, minus the real release key.
    fn keyed_engine_config(download_root: &std::path::Path) -> EngineConfig {
        engine_config()
            .minisign_public_key(FIXTURE_MINISIGN_KEY)
            .download_dir(download_root.join("downloads"))
    }

    /// A release whose published checksum matches the served bytes but whose
    /// advertised minisign signature does not verify.
    fn signed_fixture_release(payload_path: &std::path::Path, url: &str) -> Release {
        let mut release = fake_release(
            Some(&gpui_updater::verify::sha256_hex(payload_path).unwrap()),
            url,
        );
        release.signature = Some("not a real minisign signature".to_string());
        release
    }

    /// Under the shipped Checksum policy the minisign wiring is load-bearing,
    /// not decorative: with a key configured, a release advertising a signature
    /// that does not verify over the downloaded bytes fails the download even
    /// though its checksum matches - the checksum alone cannot launder a bad
    /// signature once a key is embedded.
    #[test]
    fn a_signature_that_does_not_verify_blocks_the_download_under_an_embedded_key() {
        let dir = tempfile::tempdir().unwrap();
        let payload = dir.path().join("payload.bin");
        std::fs::write(&payload, b"fixture payload").unwrap();
        let (url, server) = serve_bytes(b"fixture payload".to_vec());

        let release = signed_fixture_release(&payload, &url);
        let engine = UpdateEngine::new(
            FixedSource(release.clone()),
            keyed_engine_config(dir.path()),
        );
        let error = engine
            .download(&release, |_, _| {})
            .expect_err("an unverifiable signature must fail the download");
        assert!(
            matches!(error, gpui_updater::Error::Signature(_)),
            "expected a signature failure, got: {error}"
        );
        server.join().unwrap();
    }

    /// The same release on a build without an embedded key verifies by checksum
    /// alone: the signature check is additive under [`Verification::Checksum`],
    /// which is the documented local/dev-build behavior (wave63 review P2-1).
    #[test]
    fn without_an_embedded_key_the_checksum_alone_verifies_the_download() {
        let dir = tempfile::tempdir().unwrap();
        let payload = dir.path().join("payload.bin");
        std::fs::write(&payload, b"fixture payload").unwrap();
        let (url, server) = serve_bytes(b"fixture payload".to_vec());

        let release = signed_fixture_release(&payload, &url);
        // Clear any key the build embedded so this exercises the documented
        // keyless local/dev path regardless of build environment.
        let mut config = engine_config();
        config.minisign_public_key = None;
        let config = config.download_dir(dir.path().join("downloads"));
        let engine = UpdateEngine::new(FixedSource(release.clone()), config);
        let artifact = engine
            .download(&release, |_, _| {})
            .expect("the matching checksum must carry the download");
        assert_eq!(std::fs::read(&artifact).unwrap(), b"fixture payload");
        server.join().unwrap();
    }

    /// The opt-in rule itself, pinned: off means offer-only regardless of the
    /// status; on means an unseen, undismissed offer installs - once per
    /// version per launch.
    #[test]
    fn the_auto_install_decision_is_opt_in_once_per_version() {
        let offered = UpdateStatus::Available(Version::parse("9.9.0").unwrap());
        let seen = Version::parse("9.9.0").unwrap();

        assert!(
            !auto_install_decision(false, &offered, None, false),
            "with the switch off an offer must stay offer-only"
        );
        assert!(auto_install_decision(true, &offered, None, false));
        assert!(
            !auto_install_decision(true, &offered, Some(&seen), false),
            "the version already handed to install must not install again"
        );
        assert!(
            !auto_install_decision(true, &offered, None, true),
            "an offer set aside with \"Later\" must not install"
        );
        assert!(
            !auto_install_decision(true, &UpdateStatus::UpToDate, None, false),
            "nothing to install when the channel is up to date"
        );
    }

    /// A driver that offers 9.9.0 on every check and counts the installs it
    /// receives, so the auto-install wiring is observable end to end.
    struct CountingInstallDriver {
        events: Option<DriverEvents>,
        installs: std::rc::Rc<std::cell::Cell<u32>>,
        version: Version,
    }

    impl UpdateDriver for CountingInstallDriver {
        fn start(&mut self, events: DriverEvents) {
            self.events = Some(events);
        }

        fn check(&mut self) {
            let Some(events) = &self.events else { return };
            events.emit(DriverEvent::Checking);
            events.emit(DriverEvent::Found(Release::new(
                self.version.clone(),
                Asset::new(
                    "gearport-test.msi",
                    "https://updates.example.invalid/gearport-test.msi",
                    0,
                ),
            )));
        }

        fn install(&mut self) {
            self.installs.set(self.installs.get() + 1);
        }

        fn relaunch(&mut self) {}
    }

    /// Opt-in auto-update turns the found offer straight into an install,
    /// exactly once: a later check reporting the same version must not arm a
    /// second install.
    #[gpui::test]
    fn auto_update_on_installs_the_offer_exactly_once(cx: &mut TestAppContext) {
        let installs = std::rc::Rc::new(std::cell::Cell::new(0));
        let updater: Entity<Updater> = cx.new(|cx| {
            Updater::with_driver(
                CountingInstallDriver {
                    events: None,
                    installs: std::rc::Rc::clone(&installs),
                    version: Version::parse("9.9.0").expect("valid test version"),
                },
                cx,
            )
        });
        cx.update(|cx| watch_for_auto_install(&updater, true, cx));
        cx.update(|cx| updater.update(cx, Updater::check));
        cx.run_until_parked();
        assert_eq!(installs.get(), 1, "the offer must install itself");

        cx.update(|cx| updater.update(cx, Updater::check));
        cx.run_until_parked();
        assert_eq!(
            installs.get(),
            1,
            "the same version must not install a second time"
        );
    }

    /// With the switch off the offer stays untouched: no install is received
    /// by the driver at all.
    #[gpui::test]
    fn auto_update_off_keeps_the_offer_manual(cx: &mut TestAppContext) {
        let installs = std::rc::Rc::new(std::cell::Cell::new(0));
        let updater: Entity<Updater> = cx.new(|cx| {
            Updater::with_driver(
                CountingInstallDriver {
                    events: None,
                    installs: std::rc::Rc::clone(&installs),
                    version: Version::parse("9.9.0").expect("valid test version"),
                },
                cx,
            )
        });
        cx.update(|cx| watch_for_auto_install(&updater, false, cx));
        cx.update(|cx| updater.update(cx, Updater::check));
        cx.run_until_parked();
        assert_eq!(installs.get(), 0, "offer-only must never install");
        cx.read(|cx| {
            assert!(matches!(updater.read(cx).status(), UpdateStatus::Available(_)));
        });
    }

    /// The legacy `auto_install_updates` flag changes nothing at install
    /// time: even forced to `true` in memory, the launch path stays
    /// offer-only - engine-backed, idle, no check armed.
    #[gpui::test]
    fn the_legacy_auto_install_flag_is_inert_at_install(cx: &mut TestAppContext) {
        let _slot = test_support::channel_slot_lock();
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
            settings.auto_install_updates = true;
            install(cx, &settings);

            let updater = shared(cx).unwrap();
            assert!(!updater.read(cx).is_driver_backed());
            assert_eq!(updater.read(cx).status(), &UpdateStatus::Idle);
        });
    }
}
