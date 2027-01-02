//! The update offer banner under the Home header: what the shared [`Updater`]
//! proposes, presented where the window already is.
//!
//! The banner is offer-only, mirroring the rest of the update flow: it names
//! the version a check found and hands the decision to the user. "Download &
//! Install" drives the same [`Updater::download_and_install`] the Settings
//! page uses; "Later" defers the offer for this launch. Neither path installs
//! anything on its own, and a check that runs afterwards re-offers the version
//! even when the user deferred it earlier.
//!
//! Progress states (`Downloading`, `Installing`, errors) deliberately do not
//! appear here: the banner is the offer, Settings - Updates stays the place
//! that tracks and explains an install once it is under way.

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, Global, InteractiveElement as _,
    IntoElement, ParentElement, Render, Styled, Subscription, Window, div,
};
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    h_flex,
};
use gpui_updater::{UpdateStatus, Updater, Version};

use crate::ui::theme::{self, Typography as _};

/// Process-wide handle to the banner entity, so the Home header keeps showing
/// the same offer (and the same deferral) across every rebuild instead of
/// starting a new observation each time.
#[derive(Default)]
struct UpdateBannerSlot(Option<Entity<UpdateBanner>>);

impl Global for UpdateBannerSlot {}

/// The banner body. Owns the deferral decision and the observation of the
/// shared updater, so a check finishing while the window sits idle repaints
/// the banner without anything else having to notify.
struct UpdateBanner {
    updater: Entity<Updater>,
    /// The version "Later" deferred, if any. Cleared when a check starts, so
    /// the next check re-offers what the user turned down.
    dismissed: Option<Version>,
    _observation: Subscription,
}

impl UpdateBanner {
    fn new(updater: Entity<Updater>, cx: &mut Context<Self>) -> Self {
        let observation = cx.observe(&updater, |this: &mut Self, entity, cx| {
            let status = entity.read(cx).status().clone();
            if matches!(status, UpdateStatus::Checking) {
                this.dismissed = None;
            }
            cx.notify();
        });
        Self {
            updater,
            dismissed: None,
            _observation: observation,
        }
    }
}

impl Render for UpdateBanner {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let status = self.updater.read(cx).status().clone();
        let UpdateStatus::Available(version) = &status else {
            return div().into_any_element();
        };
        if self.dismissed.as_ref() == Some(version) {
            return div().into_any_element();
        }

        let pal = theme::palette(cx);
        let message = tr!("updates.update_version_available", version => version);
        let installer = self.updater.clone();
        let banner = cx.entity();
        let deferred = version.clone();

        h_flex()
            .debug_selector(|| "update-banner".into())
            .w_full()
            .flex_shrink_0()
            .px_5()
            .py_2()
            .gap_3()
            .items_center()
            .border_b_1()
            .border_color(pal.border)
            .child(div().flex_1().min_w_0().text_body().child(message))
            .child(
                Button::new("update-banner-install")
                    .outline()
                    .label(tr!("updates.download_install"))
                    .debug_selector(|| "update-banner-install".into())
                    .on_click(move |_, _, cx| {
                        installer.update(cx, Updater::download_and_install);
                    }),
            )
            .child(
                Button::new("update-banner-later")
                    .ghost()
                    .label(tr!("updates.later"))
                    .debug_selector(|| "update-banner-later".into())
                    .on_click(move |_, _, cx| {
                        banner.update(cx, |this, cx| {
                            this.dismissed = Some(deferred.clone());
                            cx.notify();
                        });
                    }),
            )
            .into_any_element()
    }
}

/// The banner element for the Home header: the entity behind the process-wide
/// slot when the shared updater exists, and nothing before
/// [`install`](crate::platform::updater::install) has run, so a missing
/// updater never blocks the header itself.
pub(super) fn element(cx: &mut App) -> Option<AnyElement> {
    let updater = crate::platform::updater::shared(cx)?;
    Some(banner_entity(cx, updater).into_any_element())
}

/// Get-or-create the banner entity for `updater`. The slot holds one entity
/// per app: the observation it carries is what makes a finished check repaint
/// the banner, and recreating it per rebuild would drop that subscription.
fn banner_entity(cx: &mut App, updater: Entity<Updater>) -> Entity<UpdateBanner> {
    let existing = cx
        .try_global::<UpdateBannerSlot>()
        .and_then(|slot| slot.0.clone());
    if let Some(entity) = existing {
        return entity;
    }
    let entity = cx.new(|cx| UpdateBanner::new(updater, cx));
    cx.set_global(UpdateBannerSlot(Some(entity.clone())));
    entity
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use gpui::{App, Entity, Modifiers, TestAppContext};
    use gpui_kit::component::Root;
    use gpui_updater::{Asset, DriverEvent, DriverEvents, Release, UpdateDriver, Updater, Version};

    use super::*;
    use crate::app::AppView;
    use crate::platform::updater::SharedUpdater;
    use crate::services::{assets::AssetResolver, i18n::LOCALE_LOCK};
    use crate::state::{AgentLink, AppState, Sources};

    /// The driver handle the test script drives, shared with the driver the
    /// updater starts so events can be emitted after construction.
    #[derive(Clone, Default)]
    struct ScriptedUpdates(Arc<Mutex<Option<DriverEvents>>>);

    #[derive(Default)]
    struct ScriptedDriver {
        updates: ScriptedUpdates,
    }

    impl UpdateDriver for ScriptedDriver {
        fn start(&mut self, events: DriverEvents) {
            *self.updates.0.lock().unwrap() = Some(events);
        }
        fn check(&mut self) {}
        fn install(&mut self) {}
        fn relaunch(&mut self) {}
    }

    fn release(version: &str) -> Release {
        Release::new(
            Version::parse(version).expect("a valid version"),
            Asset::new(
                "gearport-test.msi",
                "https://updates.example.invalid/gearport-test.msi",
                1024,
            ),
        )
    }

    fn agent_status() -> gearport_ipc::AgentStatus {
        gearport_ipc::AgentStatus {
            accessibility_granted: true,
            hook_installed: true,
            launch_at_login: false,
            inventory: gearport_ipc::InventoryHealth::Ready,
            protocol_version: gearport_ipc::PROTOCOL_VERSION,
            agent_version: "banner-test".to_string(),
            input_monitoring_granted: true,
            hid_open_failures: false,
            secure_input: gearport_ipc::SecureInput::Off,
            virtual_keyboard: gearport_ipc::VirtualKeyboardStatus::Unsupported,
        }
    }

    /// Install the app state and a scripted updater as the globals the main
    /// window reads, and hand the test the handle it emits through.
    fn install_scripted_updater(cx: &mut App, handle: &ScriptedUpdates) {
        let (commands, _receiver) = tokio::sync::mpsc::unbounded_channel();
        let resolver = AssetResolver::new();
        let state = cx.new(|_| {
            let mut state = AppState::new(Sources::in_memory(
                gearport_core::config::Config::ephemeral(),
                &resolver,
                commands,
            ));
            let _ = state.set_agent_link(AgentLink::Ready(agent_status()));
            state
        });
        AppState::set_global(state, cx);
        let entity: Entity<Updater> = cx.new(|cx| {
            Updater::with_driver(
                ScriptedDriver {
                    updates: handle.clone(),
                },
                cx,
            )
        });
        cx.set_global(SharedUpdater(entity));
    }

    fn redraw(cx: &mut gpui::VisualTestContext) {
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
        });
    }

    fn emit(cx_updates: &ScriptedUpdates, event: DriverEvent) {
        cx_updates
            .0
            .lock()
            .unwrap()
            .as_ref()
            .expect("the driver started")
            .emit(event);
    }

    /// An unchecked updater offers nothing; a found version shows the banner
    /// with both decisions; "Later" hides it; the next check re-offers it.
    #[gpui::test]
    fn the_update_banner_offers_the_found_version_and_later_defers_it(cx: &mut TestAppContext) {
        let _locale = LOCALE_LOCK.lock().unwrap();
        rust_i18n::set_locale("en");
        cx.update(gpui_kit::init);
        let updates = ScriptedUpdates::default();
        cx.update(|cx| install_scripted_updater(cx, &updates));
        let (_, cx) = cx.add_window_view(|window, cx| {
            let view = cx.new(|cx| AppView::new(window, cx));
            Root::new(view, window, cx)
        });
        redraw(cx);
        assert!(
            cx.debug_bounds("update-banner").is_none(),
            "an idle updater offers no banner"
        );

        emit(&updates, DriverEvent::Found(release("0.2.0")));
        redraw(cx);
        assert!(
            cx.debug_bounds("update-banner").is_some(),
            "a found version raises the banner"
        );
        assert!(
            cx.debug_bounds("update-banner-install").is_some(),
            "the banner offers Download & Install"
        );
        assert!(
            cx.debug_bounds("update-banner-later").is_some(),
            "the banner offers Later"
        );

        let later = cx
            .debug_bounds("update-banner-later")
            .expect("the banner is up");
        cx.simulate_click(later.center(), Modifiers::none());
        redraw(cx);
        assert!(
            cx.debug_bounds("update-banner").is_none(),
            "Later hides the offer for this launch"
        );

        emit(&updates, DriverEvent::Checking);
        emit(&updates, DriverEvent::Found(release("0.2.0")));
        redraw(cx);
        assert!(
            cx.debug_bounds("update-banner").is_some(),
            "the next check re-offers the deferred version"
        );
    }

    /// Up to date is settled, not offered: the banner stays away from the
    /// first paint through a completed check.
    #[gpui::test]
    fn the_update_banner_stays_hidden_when_up_to_date(cx: &mut TestAppContext) {
        let _locale = LOCALE_LOCK.lock().unwrap();
        rust_i18n::set_locale("en");
        cx.update(gpui_kit::init);
        let updates = ScriptedUpdates::default();
        cx.update(|cx| install_scripted_updater(cx, &updates));
        let (_, cx) = cx.add_window_view(|window, cx| {
            let view = cx.new(|cx| AppView::new(window, cx));
            Root::new(view, window, cx)
        });
        redraw(cx);
        assert!(
            cx.debug_bounds("update-banner").is_none(),
            "no banner before any check"
        );

        emit(&updates, DriverEvent::UpToDate);
        redraw(cx);
        assert!(
            cx.debug_bounds("update-banner").is_none(),
            "an up-to-date check raises no banner"
        );
    }
}
