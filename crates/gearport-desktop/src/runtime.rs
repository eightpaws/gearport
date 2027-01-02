//! The GUI's event loop: everything the app does that isn't a render.
//!
//! One task, spawned onto GPUI's executor, owning the state that outlives any
//! single event — the merged device set, the asset resolver, the asset cache —
//! and one `select!` arm per source that can change it: the agent's IPC
//! updates, the Settings → Assets commands, finished downloads, and
//! `gearport://` deeplinks.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use gpui::{AppContext as _, AsyncApp, Task};
use gearport_core::brand::DeeplinkCommand;
use gearport_core::config::{AssetSourcePreference, AppSettings, Config};
use gearport_core::device::{DeviceInventory, StandaloneDevice};
use gearport_ipc::AgentSnapshot;
use swr_core::SwrClient;
use swr_gpui::GpuiRuntime;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use tracing::warn;

use crate::services::assets::sync::{AssetCommand, AssetTarget};
use crate::services::assets::{self, sync};
use crate::services::ipc;
use crate::state::{self, AppState, ConfigPersistence, Sources};
use crate::{app, windows};

/// Deliver a saved-reload verdict only to the transaction that requested it.
fn apply_saved_config_reload(
    context: ipc::ConfigReloadContext,
    result: Result<gearport_ipc::SavedConfigVerdict, gearport_ipc::ConfigReloadError>,
    cx: &mut gpui::App,
) {
    AppState::apply(cx, |state| match context {
        ipc::ConfigReloadContext::General => state.apply_saved_config_reload_result(result),
        ipc::ConfigReloadContext::DisableKeys(context) => {
            state.apply_disable_keys_reload_result(context, result)
        }
        ipc::ConfigReloadContext::Reconciled(request_id) => {
            state.apply_reconciled_config_reload_result(request_id, result)
        }
    });
}

/// Deliver a plain config-load result to the general configuration state.
fn apply_config_load(result: Result<(), gearport_ipc::ConfigReloadError>, cx: &mut gpui::App) {
    AppState::apply(cx, |state| state.apply_config_reload_result(result));
}

/// What process startup hands the event loop.
pub(crate) struct Startup {
    pub(crate) config: Config,
    pub(crate) persistence: ConfigPersistence,
    /// Device commands the UI sends the agent.
    pub(crate) ipc_commands: UnboundedSender<ipc::Command>,
    /// Agent state, pushed by the IPC client thread.
    pub(crate) updates: UnboundedReceiver<ipc::GuiUpdate>,
    /// Manual asset actions from Settings → Assets.
    pub(crate) asset_commands: UnboundedReceiver<AssetCommand>,
    /// `gearport://` URLs, from the tray or another app.
    pub(crate) deeplinks: UnboundedReceiver<DeeplinkCommand>,
}

async fn await_optional_task<T: Unpin + 'static>(task: &mut Option<Task<T>>) -> T {
    match task.as_mut() {
        Some(pending) => pending.await,
        None => std::future::pending().await,
    }
}

fn initialize_window_and_state(
    config: Config,
    persistence: ConfigPersistence,
    ipc_commands: UnboundedSender<ipc::Command>,
    initial_resolver: &assets::AssetResolver,
    cx: &mut gpui::App,
) -> SwrClient {
    let swr_runtime: Arc<dyn swr_core::Runtime> = Arc::new(GpuiRuntime::new(cx));
    let swr = SwrClient::builder()
        .default_options(assets::queries::default_options())
        .build(swr_runtime.clone());
    if AppState::try_global(cx).is_none() {
        let state = cx.new(|_| {
            let mut state = AppState::new(Sources {
                config,
                inventories: &[],
                standalone: &[],
                resolver: initial_resolver,
                cameras: &[],
                persistence,
                ipc_commands,
            });
            state.connect_device_reads(swr.clone(), swr_runtime.clone());
            state
        });
        AppState::set_global(state, cx);
        AppState::load_current_device_reads(cx);
    } else {
        AppState::update(cx, |state, _| {
            state.connect_device_reads(swr.clone(), swr_runtime);
        });
    }
    windows::main_window::open(cx);
    // Mark the first painted frame: `on_next_frame` fires when the window
    // draws, which is the milestone the perf budget is written against.
    if let Some(handle) = cx.default_global::<windows::WindowRegistry>().main {
        let _ = handle.update(cx, |_, window, _| {
            window.on_next_frame(|_, _| gearport_core::perf::mark("first_frame"));
        });
    }
    // First launch only: explain what the launch check does and record the
    // answer. The gate is purely "prompt not seen yet" - `check_for_updates`
    // defaults to true, so requiring it false would make the window
    // unreachable on fresh installs (wave63 review w10 P1-1). Either answer
    // marks the prompt seen so it shows just once.
    if AppState::try_global(cx).is_some_and(|state| {
        let settings = state.read(cx).app_settings().clone();
        update_consent_pending(&settings)
    }) {
        windows::update_consent::open(cx);
    }
    swr
}

/// Start the event loop. Returns once it is spawned; the task runs for the life
/// of the process.
pub(crate) fn spawn(startup: Startup, cx: &mut gpui::App) {
    cx.spawn(async move |cx| {
        let Startup {
            config,
            persistence,
            ipc_commands,
            mut updates,
            mut asset_commands,
            mut deeplinks,
        } = startup;

        // Open the main window immediately without waiting for the
        // disk-backed `AssetResolver` index parsing. It runs concurrently on
        // the background executor right after first paint and folds into
        // `Runtime` as soon as it finishes.
        let initial_resolver = assets::AssetResolver::empty();
        let swr = cx.update(|cx| {
            initialize_window_and_state(config, persistence, ipc_commands, &initial_resolver, cx)
        });

        // One-time sweep of the legacy pre-rendered glow PNGs the old overlay
        // baked into the user cache; the glow is painted live now, so they're
        // dead bytes. Off-thread so it never delays the first paint.
        std::thread::spawn(assets::cleanup_legacy_glow_pngs);

        #[cfg(target_os = "macos")]
        ensure_registration_at_startup(cx);

        let (sync_tx, mut sync_done) = tokio::sync::mpsc::unbounded_channel::<()>();
        let mut rt = Runtime::new(sync_tx, swr, initial_resolver);
        // Kick off the disk asset-index load off the UI thread so it does not
        // delay window creation or block IPC.
        let mut resolver_load: Option<Task<assets::AssetResolver>> = Some(
            cx.background_executor()
                .spawn(async { assets::AssetResolver::new() }),
        );
        // One background camera enumeration at a time. The app start runs one
        // metadata-only enumeration so the camera card is present on launch;
        // the Find cameras button starts another after it settles. No timer,
        // no capture open here.
        let mut camera_load: Option<Task<Vec<gearport_camera::Camera>>> = Some(
            cx.background_executor()
                .spawn(async { gearport_camera::enumerate_cameras() }),
        );
        // Cleared when the IPC update channel closes (the client thread died),
        // so the select stops polling a closed receiver.
        let mut ipc_open = true;
        loop {
            tokio::select! {
                update = updates.recv(), if ipc_open => {
                    // `None` means the IPC client thread is gone (runtime /
                    // thread spawn failure) — without this the window would
                    // show its connecting spinner forever. Every answer it sent
                    // has been drained, so the commands it still held will never
                    // be answered.
                    let Some(update) = update else {
                        ipc_open = false;
                        warn!("IPC update channel closed — agent state unavailable");
                        cx.update(|cx| {
                            set_agent_link(state::AgentLink::Unreachable { retrying: false }, cx);
                            AppState::apply(cx, AppState::abandon_light_writes);
                        });
                        continue;
                    };
                    rt.on_agent_update(update, cx);
                }
                loaded = await_optional_task(&mut resolver_load), if resolver_load.is_some() => {
                    resolver_load = None;
                    rt.on_resolver_loaded(loaded, cx);
                }
                Some(cmd) = asset_commands.recv() => {
                    if cmd == AssetCommand::RefreshCameras {
                        if camera_load.is_none() {
                            camera_load = Some(cx.background_executor().spawn(async {
                                gearport_camera::enumerate_cameras()
                            }));
                        }
                    } else if rt.on_asset_command(cmd, cx) == ResolverReload::Reload {
                        resolver_load = Some(
                            cx.background_executor()
                                .spawn(async { assets::AssetResolver::new() }),
                        );
                    }
                }
                cameras = await_optional_task(&mut camera_load), if camera_load.is_some() => {
                    camera_load = None;
                    rt.on_cameras_loaded(cameras, cx);
                }
                // Unguarded: we hold a live `sync_tx`, so this arm simply pends
                // between downloads. The old guard existed to let `else => break`
                // fire; as written it would never be reachable anyway because
                // the channel's other senders outlive it. Manual commands no
                // longer queue behind a sync — per-key in-flight state makes
                // the exclusion the cache's job.
                Some(()) = sync_done.recv() => {
                    assets::refresh_scaled_image_cache();
                    resolver_load = Some(
                        cx.background_executor()
                            .spawn(async { assets::AssetResolver::new() }),
                    );
                }
                Some(cmd) = deeplinks.recv() => {
                    cx.update(|cx| rt.deeplinks.dispatch(cmd, cx));
                }
                else => break,
            }
        }
    })
    .detach();
}

/// Ensure the agent's launchd service is registered, at startup: a fresh
/// install registers on first GUI launch, an app update triggers the
/// re-registration Apple requires for a changed executable. The spawn
/// cascade in `services::ipc` also registers on demand — whichever runs
/// first wins; this one still covers the update re-register while the agent
/// is alive. Preference-independent (see `platform::registration`), so there
/// is no stale input to stage around. On the background executor (XPC must
/// not delay first paint); skipped for dev profiles, whose registration
/// stays an explicit toggle.
#[cfg(target_os = "macos")]
fn ensure_registration_at_startup(cx: &mut gpui::AsyncApp) {
    if gearport_core::paths::is_dev_profile() {
        return;
    }
    cx.background_executor()
        .spawn(async {
            if let Err(error) = crate::platform::registration::ensure_registered() {
                tracing::warn!(error, "startup service registration failed");
            }
        })
        .detach();
}

/// State the event loop carries between events.
struct Runtime {
    /// Perf instrumentation helper: the first update from the client thread
    /// marks the IPC link as live; one mark, ever.
    ipc_first_update_marked: bool,
    /// Same idea for the first agent snapshot: one mark, ever.
    snapshot_marked: bool,
    /// The asset resolver stats the cache roots and parses the (possibly
    /// hundreds-of-KB) index.json, and remembers every asset it has read from
    /// disk, so it is built once and reused across snapshots: each one
    /// rebuilds the device list, and a keyboard render alone costs
    /// milliseconds to read. Replacing it is the only way its answers change,
    /// so every path that changes the files on disk reloads it off the UI
    /// thread and installs it through [`Self::on_resolver_loaded`].
    resolver: assets::AssetResolver,
    /// The process-wide swr cache, shared with `AppState`'s device reads. This
    /// runtime owns the asset mirror probe and depot-download subscriptions —
    /// see [`assets::queries`].
    swr: SwrClient,
    /// Whether the *automatic* download path runs in this build at all: a
    /// release bundle already ships the art. Manual actions ignore it.
    auto_sync: bool,
    /// One live cache subscription per [`AssetWatch`], keyed by [`watch_key`].
    /// Holding the task is what holds the subscription; dropping it
    /// unsubscribes.
    asset_subs: Subscriptions<Task<()>>,
    sync_tx: UnboundedSender<()>,
    /// Most recent completed enumeration, kept so a manual Refresh / Clear can
    /// sync the current devices without waiting for the next snapshot.
    inventories: Vec<DeviceInventory>,
    standalone: Vec<StandaloneDevice>,
    /// Most recent explicit on-demand camera enumeration. Empty until the user
    /// asks for it; never filled at startup or by a timer.
    cameras: Vec<gearport_camera::Camera>,
    /// `gearport://` commands, including a link waiting for the device list
    /// each snapshot refreshes.
    deeplinks: app::deeplink::Deeplinks,
}

/// Whether a manual asset command changed on-disk files in a way that needs a
/// fresh background [`assets::AssetResolver`] load.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ResolverReload {
    Keep,
    Reload,
}

impl Runtime {
    fn new(
        sync_tx: UnboundedSender<()>,
        swr: SwrClient,
        resolver: assets::AssetResolver,
    ) -> Self {
        Self {
            ipc_first_update_marked: false,
            snapshot_marked: false,
            resolver,
            swr,
            // Held off until the background `AssetResolver::new()` finishes and
            // reports whether a release bundle root exists.
            auto_sync: false,
            asset_subs: Subscriptions::new(),
            sync_tx,
            inventories: Vec::new(),
            standalone: Vec::new(),
            cameras: Vec::new(),
            deeplinks: app::deeplink::Deeplinks::default(),
        }
    }

    /// One update from the agent.
    #[expect(
        clippy::too_many_lines,
        reason = "one arm per agent update, each handing it to its AppState owner"
    )]
    fn on_agent_update(&mut self, update: ipc::GuiUpdate, cx: &AsyncApp) {
        if !self.ipc_first_update_marked {
            self.ipc_first_update_marked = true;
            gearport_core::perf::mark("ipc_connected");
        }
        if !self.snapshot_marked && matches!(update, ipc::GuiUpdate::Snapshot(_)) {
            self.snapshot_marked = true;
            gearport_core::perf::mark("first_snapshot");
        }
        match update {
            ipc::GuiUpdate::Snapshot(snapshot) => {
                self.apply_snapshot(&snapshot, cx);
            }
            ipc::GuiUpdate::Reconnecting => {
                cx.update(|cx| AppState::apply(cx, AppState::agent_link_lost));
            }
            ipc::GuiUpdate::Unreachable => {
                cx.update(|cx| {
                    set_agent_link(state::AgentLink::Unreachable { retrying: false }, cx);
                });
            }
            ipc::GuiUpdate::OutdatedGui => {
                cx.update(|cx| set_agent_link(state::AgentLink::OutdatedGui, cx));
            }
            ipc::GuiUpdate::LightCommandResult {
                key,
                request_id,
                command,
                result,
            } => {
                cx.update(|cx| {
                    AppState::apply(cx, |state| {
                        state.apply_light_command_result(key, request_id, command, result)
                    });
                });
            }
            ipc::GuiUpdate::DisableKeysWriteResult { context, result } => cx.update(|cx| {
                AppState::apply(cx, |state| {
                    state.apply_disable_keys_write_result(context, result)
                });
            }),
            ipc::GuiUpdate::PairingUndeliverable(failure) => {
                cx.update(|cx| windows::add_device::apply_undeliverable(cx, failure));
            }
            ipc::GuiUpdate::PairingCancelled => {
                cx.update(windows::add_device::apply_cancelled);
            }
            ipc::GuiUpdate::FlowPairingRefused(refusal) => cx.update(|cx| {
                AppState::apply(cx, |state| state.apply_flow_pairing_refusal(refusal));
            }),
            ipc::GuiUpdate::ConfigLoadResult { result } => {
                cx.update(|cx| apply_config_load(result, cx));
            }
            ipc::GuiUpdate::ConfigReloadResult { context, result } => {
                cx.update(|cx| apply_saved_config_reload(context, result, cx));
            }
            ipc::GuiUpdate::DpiWritten {
                key,
                write,
                dpi,
                result,
            } => {
                cx.update(|cx| {
                    AppState::apply(cx, |state| {
                        state.apply_dpi_written(&key, write, dpi, result)
                    });
                });
            }
            ipc::GuiUpdate::FnLockWritten { key, result } => {
                cx.update(|cx| {
                    AppState::apply(cx, |state| state.apply_fn_lock_written(&key, result));
                });
            }
            ipc::GuiUpdate::ReportRateWritten { key, route, result } => {
                cx.update(|cx| {
                    AppState::apply(cx, |state| {
                        state.apply_report_rate_written(&key, &route, result)
                    });
                });
            }
            ipc::GuiUpdate::PointerSpeedWritten { key, result } => {
                cx.update(|cx| {
                    AppState::apply(cx, |state| state.apply_pointer_speed_written(&key, result));
                });
            }
            ipc::GuiUpdate::SidetoneWritten { key, result } => {
                cx.update(|cx| {
                    AppState::apply(cx, |state| state.apply_sidetone_written(&key, result));
                });
            }
            ipc::GuiUpdate::ForceSensingWritten {
                key,
                write,
                force,
                result,
            } => {
                cx.update(|cx| {
                    AppState::apply(cx, |state| {
                        state.apply_force_sensing_written(&key, write, force, result)
                    });
                });
            }
            ipc::GuiUpdate::BacklightWritten {
                key,
                route,
                write,
                result,
            } => {
                cx.update(|cx| {
                    AppState::apply(cx, |state| {
                        state.apply_backlight_written(&key, &route, write, result)
                    });
                });
            }
            ipc::GuiUpdate::EasySwitchHostRenamed {
                key,
                route,
                write,
                result,
            } => {
                cx.update(|cx| {
                    AppState::apply(cx, |state| {
                        state.apply_easy_switch_host_renamed(&key, &route, write, result)
                    });
                });
            }
            ipc::GuiUpdate::DeviceUnpaired {
                route,
                intent,
                result,
            } => {
                cx.update(|cx| {
                    AppState::apply(cx, |state| state.apply_unpaired(&route, intent, result));
                });
            }
        }
    }

    /// Merge one agent snapshot into the UI state, then offer the result to
    /// the background asset sync.
    fn apply_snapshot(&mut self, snapshot: &AgentSnapshot, cx: &AsyncApp) {
        // Keep the latest completed enumeration for the manual Refresh / Clear
        // arm — a not-yet-ready agent's empty pre-enumeration list must not
        // shrink it.
        let inventory_ready = snapshot.status.inventory == gearport_ipc::InventoryHealth::Ready;
        if inventory_ready {
            self.inventories.clone_from(&snapshot.inventory);
            self.standalone.clone_from(&snapshot.standalone);
        }
        cx.update(|cx| {
            windows::add_device::apply_state(cx, snapshot.pairing.clone());
        });
        let (auto_download, asset_source, models) = cx.update(|cx| {
            let (changes, auto_download, asset_source, models) =
                AppState::update(cx, |state, cx| {
                    let changes = state.apply_agent_snapshot(snapshot, &self.resolver, &self.cameras);
                    changes.events.clone().emit(cx);
                    let settings = state.app_settings();
                    (
                        changes,
                        settings.auto_download_assets,
                        settings.asset_source,
                        state.asset_models(),
                    )
                });
            #[cfg(target_os = "macos")]
            crate::platform::permission_guide::dismiss_once_granted(&snapshot.status, cx);
            // A reconnect can drop an in-flight reply without changing the
            // inventory. Retry any cache entry that the reply lifecycle reset
            // to Unknown on every completed snapshot; resolved entries no-op.
            if changes.inventory_ready {
                AppState::load_current_device_reads(cx);
            }
            if changes.inventory_changed() {
                app::menu::rebuild(cx);
            }
            self.deeplinks.retry(cx);
            (auto_download, asset_source, models)
        });
        // Offer the merged set to the cache on every snapshot and let it decide:
        // a model synced this session is fresh and answers instantly, and two
        // snapshots racing the same model join one request. Use the UI's merged
        // device set so persisted identities are covered when a live probe
        // temporarily lacks model info.
        if auto_download && self.auto_sync {
            let targets = models;
            self.ensure_assets(asset_source, targets.into_iter(), cx);
        }
    }

    /// Install a freshly built [`assets::AssetResolver`] loaded off the UI
    /// thread (initial launch, settled download, or post-clear reload).
    fn on_resolver_loaded(&mut self, resolver: assets::AssetResolver, cx: &AsyncApp) {
        self.auto_sync = sync::should_run(resolver.has_bundle_root());
        self.resolver = resolver;
        self.refresh_devices(cx);
        if self.auto_sync {
            let (auto_download, asset_source, models) = cx.update(|cx| {
                let state = AppState::global(cx);
                let state = state.read(cx);
                let settings = state.app_settings();
                (
                    settings.auto_download_assets,
                    settings.asset_source,
                    state.asset_models(),
                )
            });
            if auto_download && !models.is_empty() {
                let targets = models;
                self.ensure_assets(asset_source, targets.into_iter(), cx);
            }
        }
    }

    /// A manual Refresh / Clear from Settings → Assets. Both bypass the
    /// auto-download setting and the release-bundle gate, and both mark the
    /// tier stale so the refetch is real rather than a cache hit. Clear wipes
    /// the per-user cache first.
    ///
    /// Clear does not wait for in-flight downloads to finish. A racing write
    /// lands a registry-hashed file through the same atomic replace it always
    /// used, and Clear's own semantics are "wipe, then fetch again" — so the
    /// worst case is the wipe missing a file that was about to be re-fetched
    /// anyway.
    fn on_asset_command(&mut self, cmd: AssetCommand, cx: &AsyncApp) -> ResolverReload {
        let (models, asset_source) = cx.update(|cx| {
            let state = AppState::global(cx);
            let state = state.read(cx);
            (state.asset_models(), state.app_settings().asset_source)
        });
        let reload = if cmd == AssetCommand::ClearCache {
            if let Err(e) = assets::clear_cache() {
                warn!(error = %e, "could not clear asset cache");
            }
            // The on-disk cache is gone: drop the in-memory index immediately
            // so cleared art falls back right away, then reload off-thread to
            // pick up any read-only bundled assets without stalling the UI.
            self.resolver = assets::AssetResolver::empty();
            self.refresh_devices(cx);
            ResolverReload::Reload
        } else {
            ResolverReload::Keep
        };
        assets::queries::invalidate_all(&self.swr);
        let targets = models;
        self.ensure_assets(asset_source, targets.into_iter(), cx);
        reload
    }

    /// Install one completed explicit camera enumeration and rebuild the
    /// device list so the cameras appear as selectable records.
    fn on_cameras_loaded(&mut self, cameras: Vec<gearport_camera::Camera>, cx: &AsyncApp) {
        self.cameras = cameras;
        self.refresh_devices(cx);
    }

    /// Rebuild the UI's device records against the current resolver.
    fn refresh_devices(&self, cx: &AsyncApp) {
        cx.update(|cx| {
            let changed = AppState::update(cx, |state, cx| {
                let events = state.refresh_inventories(
                    &self.inventories,
                    &self.standalone,
                    &self.resolver,
                    &self.cameras,
                );
                let changed = !events.is_empty();
                events.emit(cx);
                changed
            });
            if changed {
                AppState::load_current_device_reads(cx);
                app::menu::rebuild(cx);
            }
        });
    }

    /// Keep exactly one cache subscription per thing we want fetched: the
    /// shared registry, plus every device model we want art for.
    ///
    /// One subscription per model rather than one batch: each key carries its
    /// own in-flight state, so a slow depot no longer holds up the rest and a
    /// failure retries on its own schedule instead of stalling every model
    /// behind one shared backoff. The fetchers run on the background executor —
    /// the HTTP layer blocks, and must never do so on the UI thread.
    ///
    /// The registry rides the same reconciliation rather than being held apart:
    /// keeping it separate meant it also had to grow its own answer to the
    /// source changing, and it has none of its own.
    fn ensure_assets(
        &mut self,
        source: AssetSourcePreference,
        targets: impl Iterator<Item = AssetTarget>,
        cx: &AsyncApp,
    ) {
        let (swr, tx) = (&self.swr, &self.sync_tx);
        // Nothing has a device behind the registry, so it is named here.
        let wanted = std::iter::once(AssetWatch::Index)
            .chain(targets.map(AssetWatch::Model))
            .map(|watch| (watch_key(source, &watch), watch));
        self.asset_subs.reconcile(wanted, |watch| match watch {
            AssetWatch::Index => assets::queries::watch_index(swr, source, tx.clone(), cx),
            AssetWatch::Model(target) => {
                assets::queries::watch_model(swr, source, target, tx.clone(), cx)
            }
        });
    }
}

/// What one asset subscription covers.
enum AssetWatch {
    /// The shared registry every model fetch reads.
    Index,
    /// One device model's download.
    Model(AssetTarget),
}

/// Identity of one subscription, and the reason the source is part of it: a
/// fetcher captures the source it was built with, so a subscription kept across
/// a source change would keep fetching from the old mirror — the Settings
/// dropdown would appear to do nothing until the process restarted. Naming the
/// source here makes a change re-key every entry, which reconciliation already
/// knows how to act on.
fn watch_key(source: AssetSourcePreference, watch: &AssetWatch) -> String {
    let source = sync::source_segment(source);
    match watch {
        AssetWatch::Index => format!("{source}/index"),
        AssetWatch::Model(target) => format!("{source}/model/{}", sync::model_key(target)),
    }
}

/// Live cache subscriptions, one per key, opened on demand and dropped once
/// their key stops being wanted.
///
/// Generic over the handle so the reconciliation can be tested without a GPUI
/// context or a real fetch: what matters is that a repeated key keeps its one
/// subscription and a vanished key has its handle *dropped*, since dropping is
/// what unsubscribes.
struct Subscriptions<H> {
    live: HashMap<String, H>,
}

impl<H> Subscriptions<H> {
    fn new() -> Self {
        Self {
            live: HashMap::new(),
        }
    }

    /// Make the live set match `wanted`: open what is missing, keep what is
    /// already there, and drop the rest.
    fn reconcile<T>(
        &mut self,
        wanted: impl Iterator<Item = (String, T)>,
        mut open: impl FnMut(T) -> H,
    ) {
        let mut keep = HashSet::new();
        for (key, item) in wanted {
            if !self.live.contains_key(&key) {
                let handle = open(item);
                self.live.insert(key.clone(), handle);
            }
            keep.insert(key);
        }
        self.live.retain(|key, _| keep.contains(key));
    }
}

/// Update [`AppState`]'s agent link, refreshing the windows only when it
/// actually changed (the IPC client may repeat a notice across reconnect
/// episodes).
fn set_agent_link(link: state::AgentLink, cx: &mut gpui::App) {
    AppState::apply(cx, |state| state.set_agent_link(link));
}

/// Whether the first-launch update-consent window must open: exactly when the
/// prompt has never been answered, regardless of the current
/// `check_for_updates` value. That value defaults to true (Gearport checks
/// the published release once per launch and nothing installs without a
/// click), so gating on it being false made the window unreachable on fresh
/// installs. Both answers mark the prompt seen via
/// [`AppState::record_update_consent`](crate::state::AppState), so the window
/// shows at most once.
fn update_consent_pending(app_settings: &AppSettings) -> bool {
    !app_settings.update_prompt_seen
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::sync::Arc;

    use gearport_core::config::{AppSettings, AssetSourcePreference};
    use gpui::TestAppContext;
    use swr_core::SwrClient;
    use swr_gpui::GpuiRuntime;

    use super::{AssetWatch, Runtime, Subscriptions, assets, update_consent_pending, watch_key};
    use crate::services::assets::sync::AssetTarget;

    /// A freshly built runtime knows of no cameras, device inventories, or
    /// standalone devices; the event loop starts one metadata-only camera
    /// enumeration at launch and the Find cameras button refreshes it, while
    /// timers and agent snapshots never fill these.
    #[gpui::test]
    fn a_fresh_runtime_enumerates_nothing(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let swr_runtime: Arc<dyn swr_core::Runtime> = Arc::new(GpuiRuntime::new(cx));
            let swr = SwrClient::builder().build(swr_runtime);
            let (sync_tx, _sync_done) = tokio::sync::mpsc::unbounded_channel();
            let rt = Runtime::new(sync_tx, swr, assets::AssetResolver::empty());
            assert!(
                rt.cameras.is_empty(),
                "cameras wait for an explicit user request"
            );
            assert!(rt.inventories.is_empty());
            assert!(rt.standalone.is_empty());
        });
    }

    #[test]
    fn consent_window_gate_follows_only_the_unseen_prompt() {
        // Default settings: checks on, prompt unseen - the window must open,
        // otherwise the fresh install never learns what the launch check does.
        let defaults = AppSettings::default();
        assert!(defaults.check_for_updates);
        assert!(!defaults.update_prompt_seen);
        assert!(update_consent_pending(&defaults));

        // Once answered either way it never opens again, whatever the user
        // chose for the check itself.
        let declined = AppSettings {
            check_for_updates: false,
            update_prompt_seen: true,
            ..AppSettings::default()
        };
        assert!(!update_consent_pending(&declined));

        let accepted = AppSettings {
            check_for_updates: true,
            update_prompt_seen: true,
            ..AppSettings::default()
        };
        assert!(!update_consent_pending(&accepted));
    }

    /// Stands in for a live subscription. Dropping a real one unsubscribes, so
    /// the tests below assert on drops rather than on any handle contents.
    struct DropSpy {
        key: String,
        dropped: Rc<RefCell<Vec<String>>>,
    }

    impl Drop for DropSpy {
        fn drop(&mut self) {
            self.dropped.borrow_mut().push(self.key.clone());
        }
    }

    /// Reconcile `keys`, recording every key a subscription was opened for.
    fn reconcile(
        subs: &mut Subscriptions<DropSpy>,
        keys: &[&str],
        opened: &Rc<RefCell<Vec<String>>>,
        dropped: &Rc<RefCell<Vec<String>>>,
    ) {
        let wanted = keys.iter().map(|k| ((*k).to_string(), (*k).to_string()));
        subs.reconcile(wanted, |key: String| {
            opened.borrow_mut().push(key.clone());
            DropSpy {
                key,
                dropped: Rc::clone(dropped),
            }
        });
    }

    #[test]
    fn a_repeated_target_keeps_its_one_subscription() {
        // The event loop offers the whole known set on every snapshot, so
        // re-subscribing per snapshot would refetch every model forever.
        let (opened, dropped) = (Rc::default(), Rc::default());
        let mut subs = Subscriptions::new();

        reconcile(&mut subs, &["a", "b"], &opened, &dropped);
        reconcile(&mut subs, &["a", "b"], &opened, &dropped);

        assert_eq!(opened.borrow().len(), 2, "each model subscribes once");
        assert!(dropped.borrow().is_empty(), "nothing was given up");
    }

    #[test]
    fn a_target_that_disappears_drops_its_subscription() {
        // Dropping the handle is what unsubscribes and lets the entry age out;
        // leaking it would pin every device ever seen for the session.
        let (opened, dropped) = (Rc::default(), Rc::default());
        let mut subs = Subscriptions::new();

        reconcile(&mut subs, &["a", "b"], &opened, &dropped);
        reconcile(&mut subs, &["b"], &opened, &dropped);

        assert_eq!(*dropped.borrow(), ["a"]);
        assert_eq!(opened.borrow().len(), 2, "`b` was not reopened");
    }

    #[test]
    fn a_returning_target_subscribes_again() {
        let (opened, dropped) = (Rc::default(), Rc::default());
        let mut subs = Subscriptions::new();

        reconcile(&mut subs, &["a"], &opened, &dropped);
        reconcile(&mut subs, &[], &opened, &dropped);
        reconcile(&mut subs, &["a"], &opened, &dropped);

        assert_eq!(*opened.borrow(), ["a", "a"]);
        assert_eq!(*dropped.borrow(), ["a"]);
    }

    #[test]
    fn a_source_change_rekeys_every_subscription() {
        // A fetcher captures the source it was built with, and reconciliation
        // leaves an already-live key alone — so a subscription kept across a
        // source change would go on fetching from the old mirror, and the
        // Settings dropdown would appear to do nothing until a restart.
        // Re-keying is what turns a source change into drop-and-reopen.
        let target = AssetTarget::Standalone {
            registry_model_id: "test-model".into(),
        };
        let watches = [AssetWatch::Index, AssetWatch::Model(target)];

        for watch in &watches {
            assert_ne!(
                watch_key(AssetSourcePreference::Gearport, watch),
                watch_key(AssetSourcePreference::Cloudflare, watch),
            );
        }
    }
}
