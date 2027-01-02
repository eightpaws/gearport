//! Updates settings page.

use super::{
    App, AppState, Button, ButtonGroup, Disableable, Entity, FontWeight, IconName,
    InteractiveElement as _, IntoElement, ParentElement, RELEASES_URL, Selectable, SettingField,
    SettingGroup, SettingItem, SettingPage, Sizable, StatefulInteractiveElement as _, Styled, Tag,
    UpdateStatus, Updater, div, h_flex, img, px, v_flex,
};
use crate::platform::installation::{HomebrewCask, Installation, InstallationSource, LinuxPackage};
use crate::ui::theme::FocusRingStyle as _;
use crate::ui::theme::PressableStyle as _;
use crate::ui::theme::SelectableStyle as _;
use crate::ui::theme::Typography as _;
use gpui_kit::base::Link;
use gpui_kit::component::ActiveTheme as _;
use gearport_core::update_feed::UpdateChannel;

/// The Updates page: a hero card with the running build, its update status, and
/// the contextual check / install / restart action; the opt-in auto-check
/// switch and the update channel; installation ownership and where updates come
/// from. Updates are offered only — nothing installs without an explicit click.
pub(super) fn updates_page(updater: Entity<Updater>) -> SettingPage {
    let hero = SettingGroup::new().item(SettingItem::render(move |_, _, cx| {
        update_hero(&updater, cx)
    }));

    let toggles = SettingGroup::new()
        .item(
            SettingItem::new(
                tr!("app.check_for_updates_setting"),
                SettingField::switch(
                    |cx| AppState::try_read(cx).is_some_and(|s| s.app_settings().check_for_updates),
                    |enabled, cx| {
                        AppState::apply(cx, |state| state.commit_check_for_updates(enabled));
                    },
                ),
            )
            .description(tr!("app.update_check_frequency_description")),
        )
        .item(
            SettingItem::new(
                tr!("updates.update_channel"),
                SettingField::render(|_, _, cx| channel_segment(cx)),
            )
            .description(tr!("updates.update_channel_description")),
        );

    let source = SettingGroup::new()
        .item(SettingItem::new(
            tr!("updates.installation_source"),
            SettingField::render(|_, _, cx| installation_value(cx)),
        ))
        .item(SettingItem::new(
            tr!("updates.update_source"),
            SettingField::render(|_, _, cx| release_link(cx)),
        ))
        .gap_2()
        .footer(|_, cx| {
            // Kit aligns footers with the surface edge; this note follows the
            // filled group's setting labels and their standard content inset.
            div().px_4().child(
                div()
                    .text_caption()
                    .text_color(crate::ui::theme::palette(cx).text_muted)
                    .debug_selector(|| "update-connection-policy".into())
                    .child(tr!("updates.update_connection_policy")),
            )
        });
    SettingPage::new(tr!("updates.updates"))
        .icon(IconName::ArrowDown)
        .resettable(false)
        .description(tr!("updates.update_network_privacy_description"))
        .group(hero)
        .group(toggles)
        .group(source)
}

/// The hero's contextual action(s): an offered update carries two side by
/// side - take it, or set the offer aside with "Later" - while every other
/// state keeps its single button.
fn hero_action(updater: &Entity<Updater>, status: &UpdateStatus, busy: bool) -> gpui::AnyElement {
    match status {
        UpdateStatus::Available(_) => {
            let u = updater.clone();
            let install = Button::new("update-install")
                .outline()
                .label(tr!("updates.download_install"))
                .debug_selector(|| "update-install".into())
                .on_click(move |_, _, cx| {
                    u.update(cx, Updater::download_and_install);
                });
            let u = updater.clone();
            let later = Button::new("update-later")
                .outline()
                .label(tr!("updates.later"))
                .debug_selector(|| "update-later".into())
                .on_click(move |_, _, cx| {
                    crate::platform::updater::dismiss_current_offer(&u, cx);
                });
            h_flex().gap_2().child(install).child(later).into_any_element()
        }
        UpdateStatus::Staged(_) => {
            let u = updater.clone();
            Button::new("update-restart")
                .outline()
                .label(tr!("updates.restart_to_update"))
                .disabled(busy)
                .on_click(move |_, _, cx| {
                    u.update(cx, Updater::restart);
                })
                .into_any_element()
        }
        _ => {
            let u = updater.clone();
            Button::new("update-check")
                .outline()
                .label(tr!("updates.check_for_updates_action"))
                .debug_selector(|| "update-check".into())
                .disabled(busy)
                .on_click(move |_, _, cx| {
                    u.update(cx, Updater::check);
                })
                .into_any_element()
        }
    }
}

/// The Updates hero row: logo, name + version, a status pill, the live status
/// message (or channel), and the contextual action buttons. An offered update
/// carries two actions - install it, or set the offer aside with "Later".
fn update_hero(updater: &Entity<Updater>, cx: &mut App) -> gpui::Div {
    let pal = crate::ui::theme::palette(cx);
    let status = updater.read(cx).status().clone();
    // "Later" sets this offer aside for the launch: present the settled row
    // (no pill, channel label, Check action) until the next manual check or
    // the next launch. Nothing running is cancelled - see platform::updater.
    let status = if crate::platform::updater::offer_is_dismissed(&status, cx) {
        UpdateStatus::Idle
    } else {
        status
    };
    let channel = crate::platform::updater::channel_in_use(cx);

    // A short status tag for the settled states (semantic colours from the theme);
    // transient states carry their detail in the message line instead.
    let pill = match &status {
        UpdateStatus::UpToDate => Some(Tag::success().child(tr!("updates.up_to_date"))),
        UpdateStatus::Available(_) => Some(Tag::info().child(tr!("updates.update_available"))),
        UpdateStatus::Staged(_) => Some(Tag::success().child(tr!("updates.update_ready"))),
        UpdateStatus::Errored(_) => Some(Tag::danger().child(tr!("updates.update_failed"))),
        _ => None,
    };

    let message = match &status {
        UpdateStatus::Idle | UpdateStatus::UpToDate => None,
        UpdateStatus::Checking => Some(tr!("updates.checking_for_updates")),
        UpdateStatus::Available(v) => Some(tr!("updates.update_version_available", version => v)),
        UpdateStatus::Downloading { downloaded, total } => Some(match total {
            Some(t) if *t > 0 => {
                tr!("updates.update_downloading_percent", percent => (*downloaded * 100 / *t).to_string())
            }
            // Sparkle reports no byte counts; its own window shows the progress.
            _ if *downloaded == 0 => tr!("updates.update_downloading"),
            _ => {
                tr!("updates.update_downloading_size", size => (*downloaded / 1_048_576).to_string())
            }
        }),
        UpdateStatus::Installing => Some(tr!("updates.installing")),
        UpdateStatus::Staged(v) => Some(tr!("updates.update_version_ready", version => v)),
        UpdateStatus::Errored(e) => Some(tr!("updates.update_failed_message", error => e.clone())),
    };

    let busy = matches!(
        status,
        UpdateStatus::Checking | UpdateStatus::Downloading { .. } | UpdateStatus::Installing
    );

    let action = hero_action(updater, &status, busy);

    h_flex()
        .w_full()
        .items_center()
        .justify_between()
        .gap_4()
        .child(
            // The left block yields and ellipsizes; the action button never
            // shrinks — mirrors the library's own SettingItem rows, which
            // otherwise protect themselves the same way. Without this a long
            // status line (or a wide UI font) shoves the button past the
            // window edge.
            h_flex()
                .items_center()
                .gap_3()
                .flex_1()
                .min_w_0()
                .child(img(crate::app_assets::LOGO).w(px(52.)).h(px(52.)))
                .child(
                    v_flex()
                        .gap_1()
                        .min_w_0()
                        .child(
                            h_flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(format!("Gearport {}", crate::ui::version::version_label())),
                                )
                                .children(pill.map(|tag| tag.small().rounded_full())),
                        )
                        .child(
                            div()
                                .text_caption()
                                .text_color(pal.text_muted)
                                .truncate()
                                .child(message.unwrap_or_else(|| channel_label(channel))),
                        ),
                ),
        )
        .child(div().flex_shrink_0().child(action))
}

/// The hero line's name for the channel this launch follows.
fn channel_label(channel: UpdateChannel) -> gpui::SharedString {
    match channel {
        UpdateChannel::Stable => tr!("updates.stable_channel"),
        UpdateChannel::Beta => tr!("updates.beta_channel"),
    }
}

/// Stable / Beta. The selected one is the channel this launch follows now and
/// the settings carry into the next launch; clicking one commits the pick,
/// points this launch's updater at it, and re-checks on it right away.
///
/// Each button commits its own channel. `ButtonGroup::on_click` runs only on
/// a pointer click on the group, so Enter and Space on a focused button would
/// not reach it.
fn channel_segment(cx: &App) -> ButtonGroup {
    let current = crate::platform::updater::followed_channel(
        AppState::try_read(cx).map(AppState::app_settings),
    );
    ButtonGroup::new("update-channel")
        .outline()
        .children(UpdateChannel::ALL.map(|channel| {
            let (id, label) = match channel {
                UpdateChannel::Stable => ("update-channel-stable", tr!("updates.channel_stable")),
                UpdateChannel::Beta => ("update-channel-beta", tr!("updates.channel_beta")),
            };
            Button::new(id)
                .label(label)
                .selected(current == channel)
                .selected_segment(current == channel, cx)
                .debug_selector(move || id.into())
                .on_click(move |_, _, cx| {
                    AppState::apply(cx, |state| state.commit_update_channel(channel));
                    // Apply the pick within this launch: the engine resolves
                    // its feed channel per check, so the re-check the switch
                    // starts queries the newly selected channel at once.
                    crate::platform::updater::switch_channel(cx, channel);
                })
        }))
}

/// Read the published snapshot only; rendering must never probe the filesystem.
fn installation_value(cx: &App) -> gpui::Stateful<gpui::Div> {
    let label = installation_label(*cx.global::<Installation>());
    div()
        .id("installation-source")
        .role(gpui::Role::Status)
        .aria_label(label.clone())
        .text_right()
        .text_sm()
        .text_color(crate::ui::theme::palette(cx).text_muted)
        .debug_selector(|| "installation-source-value".into())
        .child(label)
}

fn installation_label(installation: Installation) -> gpui::SharedString {
    match installation {
        Installation::Detecting => tr!("updates.installation_detecting"),
        Installation::Detected(source) => match source {
            InstallationSource::Homebrew(HomebrewCask::Official) => "Homebrew (gearport)".into(),
            InstallationSource::Homebrew(HomebrewCask::Latest) => {
                "Homebrew (gearport@latest)".into()
            }
            InstallationSource::LinuxPackage(LinuxPackage::Deb) => "DEB (dpkg)".into(),
            InstallationSource::LinuxPackage(LinuxPackage::Rpm) => "RPM".into(),
            InstallationSource::LinuxPackage(LinuxPackage::Arch) => "Arch Linux (pacman)".into(),
            InstallationSource::Nix => "Nix".into(),
            InstallationSource::WindowsMsi => tr!("updates.installation_windows_msi"),
            InstallationSource::WindowsPortable => tr!("updates.installation_windows_portable"),
            InstallationSource::MacAppBundle => tr!("updates.installation_macos_bundle"),
            InstallationSource::Unknown => tr!("updates.installation_unknown"),
        },
    }
}

/// The external release-notes field, using the standard setting-row type size.
fn release_link(cx: &App) -> Link {
    let pal = crate::ui::theme::palette(cx);
    let link_color = cx.theme().link;
    Link::new("update-changelog")
        .href(RELEASES_URL)
        .accessibility_label(tr!("updates.view_changelog"))
        .open_with(|href, _, _, cx| cx.open_url(href))
        .flex()
        .items_center()
        .flex_shrink_0()
        .gap_1()
        .py_1()
        .text_sm()
        .text_color(link_color)
        .rounded(pal.control_radius)
        .cursor_pointer()
        .pressable_fill(false, pal)
        .focus_visible(move |style| style.focus_ring(pal))
        .debug_selector(|| "update-source-link".into())
        .child(div().underline().child("GitHub Releases"))
        .child(gpui_kit::component::Icon::new(IconName::ExternalLink).size_3p5())
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, rc::Rc};

    use gpui::{
        AppContext as _, Context, IntoElement, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers,
        ParentElement as _, Render, ScrollDelta, ScrollEvent, Styled as _, TestAppContext,
        VisualTestContext, Window, div, point,
    };
    use gearport_core::config::{Config, UiScale};

    use super::*;
    use crate::services::{assets::AssetResolver, i18n::LOCALE_LOCK};
    use crate::state::Sources;
    use crate::windows::settings::{SettingsPage, SettingsView};

    #[test]
    fn installation_labels_distinguish_sources_and_pending_from_unknown() {
        let _locale = LOCALE_LOCK.lock().unwrap();
        rust_i18n::set_locale("en");
        assert_eq!(installation_label(Installation::Detecting), "Detecting…");
        for (source, expected) in [
            (
                InstallationSource::Homebrew(HomebrewCask::Official),
                "Homebrew (gearport)",
            ),
            (
                InstallationSource::Homebrew(HomebrewCask::Latest),
                "Homebrew (gearport@latest)",
            ),
            (
                InstallationSource::LinuxPackage(LinuxPackage::Deb),
                "DEB (dpkg)",
            ),
            (InstallationSource::LinuxPackage(LinuxPackage::Rpm), "RPM"),
            (
                InstallationSource::LinuxPackage(LinuxPackage::Arch),
                "Arch Linux (pacman)",
            ),
            (InstallationSource::Nix, "Nix"),
            (InstallationSource::WindowsMsi, "Windows installer (MSI)"),
            (InstallationSource::WindowsPortable, "Portable ZIP"),
            (InstallationSource::MacAppBundle, "macOS app bundle"),
            (InstallationSource::Unknown, "Not identified"),
        ] {
            assert_eq!(installation_label(Installation::Detected(source)), expected);
        }
        rust_i18n::set_locale("zh-CN");
        assert_eq!(installation_label(Installation::Detecting), "检测中…");
        assert_eq!(
            installation_label(Installation::Detected(InstallationSource::Unknown)),
            "无法识别"
        );
        assert_eq!(
            installation_label(Installation::Detected(InstallationSource::MacAppBundle)),
            "macOS 应用包"
        );
        rust_i18n::set_locale("en");
    }

    #[gpui::test]
    fn installation_completion_refreshes_open_settings(cx: &mut TestAppContext) {
        let _locale = LOCALE_LOCK.lock().unwrap();
        rust_i18n::set_locale("en");
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::ui::theme::register_builtin_themes(cx);
            let (commands, _) = tokio::sync::mpsc::unbounded_channel();
            let state = cx.new(|_| {
                AppState::new(Sources::in_memory(
                    Config::ephemeral(),
                    &AssetResolver::new(),
                    commands,
                ))
            });
            AppState::set_global(state, cx);
            cx.set_global(Installation::Detecting);
        });
        let mut view = None;
        let handle = cx.open_window(gpui::size(px(920.), px(640.)), |window, cx| {
            let settings = cx.new(|cx| SettingsView::new(SettingsPage::Updates, window, cx));
            view = Some(settings.clone());
            gpui_kit::component::Root::new(settings, window, cx)
        });
        let view = view.unwrap();
        let mut visual = VisualTestContext::from_window(handle.into(), cx);
        visual.update(|window, cx| window.draw(cx).clear(cx));
        scroll_to_sources(&mut visual);
        assert_source_geometry(&mut visual);
        assert_release_link_activation(&mut visual);
        let notified = Rc::new(Cell::new(false));
        let _observer = visual.update(|_, cx| {
            let notified = notified.clone();
            cx.observe(&view, move |_, _| notified.set(true))
        });
        cx.run_until_parked();

        for source in [
            InstallationSource::Homebrew(HomebrewCask::Latest),
            InstallationSource::Unknown,
        ] {
            notified.set(false);
            cx.update(|cx| cx.set_global(Installation::Detected(source)));
            cx.run_until_parked();
            assert!(
                notified.get(),
                "the open Settings view must observe detection completion"
            );
            visual.update(|window, cx| window.draw(cx).clear(cx));
            scroll_to_sources(&mut visual);
            assert_source_geometry(&mut visual);
        }

        for (locale, scale) in [("zh-CN", UiScale::Normal), ("de", UiScale::ExtraLarge)] {
            cx.update(|cx| cx.set_global(Installation::Detected(InstallationSource::WindowsMsi)));
            cx.run_until_parked();
            notified.set(false);
            cx.update(|cx| {
                AppState::apply(cx, |state| state.commit_ui_scale(scale));
                AppState::apply(cx, |state| state.commit_language(Some(locale.into())));
            });
            cx.run_until_parked();
            assert!(
                notified.get(),
                "a live locale change must refresh installation metadata"
            );
            visual.update(|window, cx| window.draw(cx).clear(cx));
            scroll_to_sources(&mut visual);
            assert_source_geometry(&mut visual);
        }
        rust_i18n::set_locale("en");
    }

    /// Pointer clicks and Enter or Space on a focused button each pick their
    /// channel, commit it, and apply it within this launch right away.
    /// Clicking the channel already picked records it.
    #[gpui::test]
    fn channel_buttons_commit_by_pointer_and_keyboard(cx: &mut TestAppContext) {
        struct Harness;
        impl Render for Harness {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                div().size_full().child(channel_segment(cx))
            }
        }
        fn picked(visual: &mut VisualTestContext) -> Option<UpdateChannel> {
            visual.update(|_, cx| {
                AppState::try_read(cx)
                    .unwrap()
                    .app_settings()
                    .update_channel
            })
        }
        fn in_use(visual: &mut VisualTestContext) -> UpdateChannel {
            visual.update(|_, cx| crate::platform::updater::channel_in_use(cx))
        }
        fn press(visual: &mut VisualTestContext, key: &'static str) {
            let keystroke = Keystroke::parse(key).unwrap();
            visual.simulate_event(KeyDownEvent {
                keystroke: keystroke.clone(),
                is_held: false,
                prefer_character_input: false,
            });
            visual.simulate_event(KeyUpEvent { keystroke });
        }

        let _locale = LOCALE_LOCK.lock().unwrap();
        // The clicks record the process-wide channel slot; keep concurrent
        // readers of that slot in other tests out while this one runs.
        let _slot = crate::platform::updater::test_support::channel_slot_lock();
        rust_i18n::set_locale("en");
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::ui::theme::register_builtin_themes(cx);
            let (commands, _) = tokio::sync::mpsc::unbounded_channel();
            let state = cx.new(|_| {
                AppState::new(Sources::in_memory(
                    Config::ephemeral(),
                    &AssetResolver::new(),
                    commands,
                ))
            });
            AppState::set_global(state, cx);
        });
        let handle = cx.open_window(gpui::size(px(400.), px(120.)), |window, cx| {
            let harness = cx.new(|_| Harness);
            gpui_kit::component::Root::new(harness, window, cx)
        });
        let mut visual = VisualTestContext::from_window(handle.into(), cx);
        visual.update(|window, cx| window.draw(cx).clear(cx));
        assert_eq!(picked(&mut visual), None);

        let followed = crate::platform::updater::followed_channel(None);
        let id = match followed {
            UpdateChannel::Stable => "update-channel-stable",
            UpdateChannel::Beta => "update-channel-beta",
        };
        let button = visual.debug_bounds(id).unwrap();
        visual.simulate_click(button.center(), Modifiers::default());
        assert_eq!(picked(&mut visual), Some(followed));
        assert_eq!(in_use(&mut visual), followed, "the click applies at once");

        // The harness has two tab stops, in `UpdateChannel::ALL` order.
        for (key, channel) in [
            ("enter", UpdateChannel::Beta),
            ("space", UpdateChannel::Stable),
            ("space", UpdateChannel::Beta),
            ("enter", UpdateChannel::Stable),
        ] {
            let stops = UpdateChannel::ALL
                .iter()
                .position(|candidate| *candidate == channel)
                .unwrap()
                + 1;
            visual.update(|window, cx| {
                window.blur(cx);
                for _ in 0..stops {
                    window.focus_next(cx);
                }
            });
            press(&mut visual, key);
            assert_eq!(picked(&mut visual), Some(channel), "{key} on {channel:?}");
            assert_eq!(in_use(&mut visual), channel, "{key} applies at once");
        }
        rust_i18n::set_locale("en");
    }

    /// The offered update renders "Download & Install" and "Later" side by
    /// side; choosing "Later" swaps the pair for the plain Check action.
    #[gpui::test]
    fn the_offer_carries_install_and_later_until_dismissed(cx: &mut TestAppContext) {
        struct Harness(Entity<Updater>);
        impl Render for Harness {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                div().size_full().child(update_hero(&self.0, cx))
            }
        }

        let _locale = LOCALE_LOCK.lock().unwrap();
        rust_i18n::set_locale("en");
        let updater = cx.update(|cx| {
            gpui_kit::init(cx);
            crate::ui::theme::register_builtin_themes(cx);
            let (commands, _) = tokio::sync::mpsc::unbounded_channel();
            let state = cx.new(|_| {
                AppState::new(Sources::in_memory(
                    Config::ephemeral(),
                    &AssetResolver::new(),
                    commands,
                ))
            });
            AppState::set_global(state, cx);
            let updater: Entity<Updater> = cx.new(|cx| {
                Updater::with_driver(
                    crate::platform::updater::test_support::ScriptedDriver::new("9.9.0"),
                    cx,
                )
            });
            crate::platform::updater::watch_for_new_checks(&updater, cx);
            updater
        });
        cx.update(|cx| updater.update(cx, Updater::check));
        cx.run_until_parked();

        let handle = cx.open_window(gpui::size(px(760.), px(140.)), |window, cx| {
            let harness = cx.new(|_| Harness(updater.clone()));
            gpui_kit::component::Root::new(harness, window, cx)
        });
        let mut visual = VisualTestContext::from_window(handle.into(), cx);
        visual.update(|window, cx| window.draw(cx).clear(cx));

        assert!(
            visual.debug_bounds("update-install").is_some(),
            "the offer must carry the install action"
        );
        let later = visual
            .debug_bounds("update-later")
            .expect("the offer must carry the Later action");
        visual.simulate_click(later.center(), Modifiers::default());
        visual.update(|window, cx| window.draw(cx).clear(cx));

        assert!(
            visual.debug_bounds("update-later").is_none()
                && visual.debug_bounds("update-install").is_none(),
            "Later must remove both offer actions"
        );
        assert!(
            visual.debug_bounds("update-check").is_some(),
            "the dismissed row falls back to the Check action"
        );
        rust_i18n::set_locale("en");
    }

    /// Scroll the page to its end, where the source group is, and redraw.
    ///
    /// The second scroll works around a `SettingPage` limitation, not a test
    /// framework one. `SettingPage` keeps the virtualized list state of a page
    /// and resets it only when the page's group count changes, so after a
    /// scale change the first scroll still uses the group heights measured at
    /// the old scale and can stop short of the end. The redraw remeasures the
    /// groups it draws, and the second scroll uses those heights.
    fn scroll_to_sources(visual: &mut VisualTestContext) {
        for _ in 0..2 {
            visual.simulate_event(ScrollEvent {
                position: point(px(700.), px(500.)),
                delta: ScrollDelta::Pixels(point(px(0.), px(-1000.))),
                ..Default::default()
            });
            visual.update(|window, cx| window.draw(cx).clear(cx));
        }
    }

    fn assert_source_geometry(visual: &mut VisualTestContext) {
        let value = visual.debug_bounds("installation-source-value").unwrap();
        let link = visual.debug_bounds("update-source-link").unwrap();
        let policy = visual.debug_bounds("update-connection-policy").unwrap();
        assert_eq!(value.right(), policy.right());
        assert_eq!(link.right(), value.right());
        assert!(value.left() > policy.left());
        assert!(link.left() > policy.left());
        assert!(link.top() >= value.bottom());
        assert!(value.top() >= px(0.) && value.bottom() <= px(640.));
        assert!(policy.right() <= px(920.));
        assert!(policy.bottom() <= px(640.));
        visual.update(|window, cx| {
            // Source fields are primary row text, not captions. Native
            // SettingItem owns both labels, including their size and weight.
            let expected_size = Some(gpui::rems(0.875).into());
            assert_eq!(installation_value(cx).style().text.font_size, expected_size);
            assert_eq!(release_link(cx).style().text.font_size, expected_size);
            let scale = window.scale_factor();
            let quads = window.painted_quads();
            let card = quads
                .iter()
                .rev()
                .find(|quad| {
                    quad.background == cx.theme().tokens.group_box.into()
                        && quad.bounds.contains(&value.center().scale(scale))
                })
                .expect("the installation row must have a painted card surface");
            assert!(card.bounds.contains(&link.center().scale(scale)));
            assert_eq!(
                policy.left().scale(scale),
                card.bounds.left() + window.rem_size().scale(scale),
                "the footer must align with the standard setting labels' content inset"
            );
            assert!(
                policy.top().scale(scale) > card.bounds.bottom(),
                "the policy must be below the painted card, not a row within its fill"
            );
        });
    }

    fn assert_release_link_activation(visual: &mut VisualTestContext) {
        let link = visual.debug_bounds("update-source-link").unwrap();
        assert_eq!(visual.opened_url(), None);
        visual.simulate_click(link.center(), Modifiers::default());
        assert_eq!(visual.opened_url().as_deref(), Some(RELEASES_URL));
        visual.update(|window, cx| window.draw(cx).clear(cx));

        for key in ["enter", "space"] {
            // Clear the preceding outcome so a missing keyboard handler fails.
            visual.update(|_, cx| cx.open_url("about:blank"));
            let keystroke = Keystroke::parse(key).unwrap();
            visual.simulate_event(KeyDownEvent {
                keystroke: keystroke.clone(),
                is_held: false,
                prefer_character_input: false,
            });
            visual.simulate_event(KeyUpEvent { keystroke });
            assert_eq!(visual.opened_url().as_deref(), Some(RELEASES_URL));
        }
    }
}
