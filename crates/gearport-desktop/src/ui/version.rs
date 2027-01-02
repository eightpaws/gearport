//! The clickable app-version stamp and its update popover.
//!
//! The bottom-right corner of every main-window and Settings frame carries the
//! current build's version, so "which build is this?" never needs an About
//! excursion. The stamp is interactive: clicking it opens the update popover
//! anchored above the corner - the release channel (Stable / Beta), the opt-in
//! auto-update switch, an "Update now" action driving the shared updater, and
//! the newest section of the repository `CHANGELOG.md`, embedded at compile
//! time so the notes need neither disk nor network.

use gpui::{
    Anchor, App, Context, Div, Entity, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, Styled as _, div, px, prelude::FluentBuilder as _,
};
use gpui_kit::component::{
    Disableable as _, Selectable as _,
    button::{Button, ButtonGroup, ButtonVariants as _},
    checkbox::Checkbox,
    popover::{Popover, PopoverState},
    scroll::ScrollableElement as _,
    v_flex,
};
use gpui_updater::{UpdateStatus, Updater};
use gearport_core::update_feed::UpdateChannel;

use crate::state::AppState;
use crate::ui::components::control_button;
use crate::ui::theme;
use crate::ui::theme::{Palette, SelectableStyle as _, Typography as _};

/// The label every stamped frame shows — `v0.1.0`, built from the crate's own
/// version.
pub fn version_label() -> SharedString {
    let version = env!("CARGO_PKG_VERSION");
    let channel = gearport_core::update_feed::UpdateChannel::followed(None, version);
    format!("v{version} ({})", channel.as_str()).into()
}

/// The repository changelog, embedded at compile time: the popover's "What is
/// new" block reads it from the binary, never from disk or the network.
const CHANGELOG_MD: &str = include_str!("../../../../CHANGELOG.md");

/// Display lines of the newest changelog section: `(text, is_heading)` pairs,
/// heading markers stripped, blank lines dropped. `None` when the markdown has
/// no `## ` section.
fn top_section_lines(markdown: &str) -> Option<Vec<(String, bool)>> {
    // Locate the first `## ` heading, then stop at the next one: everything
    // between is the newest release's section, whatever follows stays out.
    let mut offset = 0usize;
    let mut start: Option<usize> = None;
    let mut end = markdown.len();
    for line in markdown.split_inclusive('\n') {
        if line.starts_with("## ") {
            if start.is_none() {
                start = Some(offset);
            } else {
                end = offset;
                break;
            }
        }
        offset += line.len();
    }
    let section = &markdown[start?..end];
    let lines: Vec<(String, bool)> = section
        .lines()
        .map(|line| {
            let heading = line.starts_with('#');
            (line.trim_start_matches('#').trim().to_string(), heading)
        })
        .filter(|(text, _)| !text.is_empty())
        .collect();
    (!lines.is_empty()).then_some(lines)
}

/// The small bottom-right overlay stamped onto a relative-positioned frame:
/// the version caption, clickable — it opens the update popover above the
/// corner. The caption keeps its `version-stamp` debug selector so the shell
/// tests keep finding it where they always did.
pub fn version_stamp(cx: &App) -> impl IntoElement {
    let pal = theme::palette(cx);
    div()
        .absolute()
        .bottom(px(6.))
        .right(px(10.))
        .debug_selector(|| "version-stamp".into())
        .child(
            Popover::new("version-popover")
                .anchor(Anchor::BottomRight)
                .trigger(
                    Button::new("version-popover-trigger")
                        .text()
                        .label(version_label())
                        .text_size(px(11.))
                        .text_color(pal.text_muted),
                )
                .content(|_, _, cx| update_panel(cx)),
        )
}

/// The popover surface: channel pick, auto-update switch, the update action,
/// and the newest changelog section. Everything is read live at render time;
/// the panel refreshes whenever the window redraws while it is open.
fn update_panel(cx: &mut Context<PopoverState>) -> Div {
    let pal = theme::palette(cx);
    let channel =
        crate::platform::updater::followed_channel(AppState::try_read(cx).map(AppState::app_settings));
    let auto_update =
        AppState::try_read(cx).is_some_and(|state| state.app_settings().auto_update);
    let updater = crate::platform::updater::shared(cx);
    let busy = updater.as_ref().is_some_and(|updater| {
        matches!(
            updater.read(cx).status(),
            UpdateStatus::Checking | UpdateStatus::Downloading { .. } | UpdateStatus::Installing
        )
    });

    v_flex()
        .debug_selector(|| "version-popover".into())
        .w(px(340.))
        .gap_3()
        .child(channel_row(channel, &pal, cx))
        .child(auto_update_row(auto_update))
        .child(update_now_row(updater, busy))
        .child(notes_row(&pal))
}

/// A muted caption line over a popover section.
fn caption(text: impl Into<SharedString>, pal: &Palette) -> Div {
    let text: SharedString = text.into();
    div()
        .text_caption()
        .text_color(pal.text_muted)
        .child(text)
}

/// Stable / Beta. Same contract as the Settings page segment: committing the
/// pick persists it and points this launch's updater at the choice right away,
/// so the re-check the switch starts queries the selected feed at once.
fn channel_row(channel: UpdateChannel, pal: &Palette, cx: &App) -> Div {
    v_flex()
        .gap_1()
        .child(caption(tr!("updates.update_channel"), pal))
        .child(
            ButtonGroup::new("version-update-channel")
                .outline()
                .children(UpdateChannel::ALL.map(|candidate| {
                    let (id, label) = match candidate {
                        UpdateChannel::Stable => {
                            ("update-channel-stable", tr!("updates.channel_stable"))
                        }
                        UpdateChannel::Beta => ("update-channel-beta", tr!("updates.channel_beta")),
                    };
                    Button::new(id)
                        .label(label)
                        .selected(channel == candidate)
                        .selected_segment(channel == candidate, cx)
                        .debug_selector(move || id.into())
                        .on_click(move |_, _, cx| {
                            AppState::apply(
                                cx,
                                |state| state.commit_update_channel(candidate),
                            );
                            crate::platform::updater::switch_channel(cx, candidate);
                        })
                })),
        )
}

/// The opt-in auto-update switch. Controlled by the persisted setting: the
/// click commits it, and the next render reads the new value back. The debug
/// selector sits on the checkbox itself - its bounds are the hit target.
fn auto_update_row(enabled: bool) -> impl IntoElement {
    Checkbox::new("version-auto-update")
        .debug_selector(|| "auto-update-check".into())
        .label(tr!("updates.auto_update"))
        .checked(enabled)
        .on_click(move |enabled, _, cx| {
            let enabled = *enabled;
            AppState::apply(cx, |state| state.commit_auto_update(enabled));
        })
}

/// The contextual update action: install the offer when one is pending,
/// otherwise ask for a check. Disabled while the updater is mid-flight, and
/// while no shared updater exists — there would be nothing to drive.
fn update_now_row(updater: Option<Entity<Updater>>, busy: bool) -> Div {
    div().w_full().child(
        control_button("update-now")
            .outline()
            .label(tr!("updates.update_now"))
            .debug_selector(|| "update-now".into())
            .disabled(busy || updater.is_none())
            .when_some(updater, |button, updater| {
                button.on_click(move |_, _, cx| {
                    let install =
                        matches!(updater.read(cx).status(), UpdateStatus::Available(_));
                    if install {
                        updater.update(cx, Updater::download_and_install);
                    } else {
                        updater.update(cx, Updater::check);
                    }
                })
            }),
    )
}

/// "What is new": the newest `CHANGELOG.md` section, embedded at compile
/// time. It scrolls once the section outgrows the panel, and says so plainly
/// when the changelog carries no section yet.
fn notes_row(pal: &Palette) -> Div {
    let body: gpui::AnyElement = match top_section_lines(CHANGELOG_MD) {
        Some(lines) => v_flex()
            .id("version-popover-notes")
            .debug_selector(|| "version-popover-notes".into())
            .max_h(px(180.))
            .overflow_y_scrollbar()
            .text_sm()
            .text_color(pal.text_primary)
            .children(lines.into_iter().map(|(text, heading)| {
                div()
                    .when(heading, |this| this.font_weight(FontWeight::SEMIBOLD))
                    .child(text)
            }))
            .into_any_element(),
        None => div()
            .text_sm()
            .text_color(pal.text_muted)
            .child(tr!("updates.no_notes"))
            .into_any_element(),
    };
    v_flex()
        .gap_1()
        .child(caption(tr!("updates.latest_changes"), pal))
        .child(body)
}

#[cfg(test)]
mod tests {
    use gpui::{
        AppContext as _, Context, Entity, IntoElement, Modifiers, Render, TestAppContext,
        VisualTestContext, Window, div, px, size,
    };
    use gpui_updater::UpdateStatus;
    use gearport_core::config::Config;

    use super::*;
    use crate::services::{assets::AssetResolver, i18n::LOCALE_LOCK};
    use crate::state::{AppState, Sources};

    /// The label is built from the crate's own version, not a pinned literal:
    /// a version bump must move it with zero edits here.
    #[test]
    fn the_label_reads_the_crate_version() {
        let version = env!("CARGO_PKG_VERSION");
        let channel =
            gearport_core::update_feed::UpdateChannel::followed(None, version);
        assert_eq!(
            version_label(),
            format!("v{version} ({})", channel.as_str())
        );
        assert!(
            version_label().starts_with('v'),
            "the label keeps the compact v-prefixed form"
        );
    }

    /// The stamp renders as part of the main window's shell — the root view
    /// assembles it around page content, so every frame the window can show
    /// carries it.
    #[gpui::test]
    fn the_shell_stamps_the_version_inside_the_window(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::ui::theme::register_builtin_themes(cx);
            let (commands, _receiver) = tokio::sync::mpsc::unbounded_channel();
            let resolver = AssetResolver::new();
            let state = cx.new(|_| {
                AppState::new(Sources::in_memory(
                    gearport_core::config::Config::ephemeral(),
                    &resolver,
                    commands,
                ))
            });
            AppState::set_global(state, cx);
        });
        let (_, visual) = cx.add_window_view(|window, cx| {
            let view = cx.new(|cx| crate::app::AppView::new(window, cx));
            gpui_kit::component::Root::new(view, window, cx)
        });
        visual.update(|window, cx| {
            window.activate_window();
            window.draw(cx).clear(cx);
        });
        assert!(
            visual.debug_bounds("version-stamp").is_some(),
            "the window's bottom-right corner must carry the version stamp"
        );
    }

    // --- CHANGELOG extraction -------------------------------------------------

    /// The newest section is extracted whole, heading markers stripped, and
    /// the release below it stays out.
    #[test]
    fn the_newest_changelog_section_is_extracted_with_markers_stripped() {
        let markdown = "# Changelog\n\n## Two - today\n\n### Changed\n- one\n- two\n\n\
                          ## One - yesterday\n\n### Fixed\n- three\n";
        let section = extract_top(markdown);
        assert_eq!(section.as_deref(), Some("Two - today\nChanged\n- one\n- two"));
    }

    /// A changelog with no `## ` section - or none at all - offers no notes;
    /// the panel falls back to the localized "no release notes" line.
    #[test]
    fn a_changelog_without_sections_has_no_notes() {
        assert_eq!(extract_top("# Changelog\n\nintro only\n"), None);
        assert_eq!(extract_top(""), None);
    }

    /// The section runs to the end of the file when it is the only one.
    #[test]
    fn a_single_section_runs_to_the_end_of_the_file() {
        let markdown = "## Only - today\n\n- one\n- two\n";
        assert_eq!(extract_top(markdown).as_deref(), Some("Only - today\n- one\n- two"));
    }

    /// The embedded repository changelog really carries a release section for
    /// the popover: the guard against the `include_str!` path drifting.
    #[test]
    fn the_embedded_changelog_offers_its_newest_release() {
        let lines = top_section_lines(CHANGELOG_MD).expect("the repo changelog carries a release section");
        let first = lines.first().expect("a section has lines").0.clone();
        assert!(first.starts_with("Gearport"), "{first}");
        assert!(
            !lines.iter().any(|(text, _)| text.contains("## ")),
            "heading markers stay stripped"
        );
    }

    fn extract_top(markdown: &str) -> Option<String> {
        top_section_lines(markdown).map(|lines| {
            lines
                .iter()
                .map(|(text, _)| text.as_str())
                .collect::<Vec<_>>()
                .join("\n")
        })
    }

    // --- Popover rendering ----------------------------------------------------

    fn setup(cx: &mut TestAppContext) {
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
    }

    /// A frame shaped like the real ones: a relative full-size box carrying
    /// the stamped corner.
    struct StampFrame;

    impl Render for StampFrame {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div().relative().size_full().child(version_stamp(cx))
        }
    }

    fn open_frame(cx: &mut TestAppContext) -> VisualTestContext {
        let handle = cx.open_window(size(px(560.), px(640.)), |window, cx| {
            let frame = cx.new(|_| StampFrame);
            gpui_kit::component::Root::new(frame, window, cx)
        });
        let mut visual = VisualTestContext::from_window(handle.into(), cx);
        visual.update(|window, cx| window.draw(cx).clear(cx));
        visual
    }

    /// Click the stamp, then let the deferred popup capture its anchor and
    /// paint the content on the following frame.
    fn open_popover(visual: &mut VisualTestContext) {
        let stamp = visual
            .debug_bounds("version-stamp")
            .expect("the frame stamps the version");
        visual.simulate_click(stamp.center(), Modifiers::default());
        visual.update(|window, cx| window.draw(cx).clear(cx));
        visual.update(|window, cx| window.draw(cx).clear(cx));
    }

    /// The stamp opens the popover, and the popover carries every control the
    /// task names plus the changelog block.
    #[gpui::test]
    fn the_stamp_opens_a_popover_carrying_every_update_control(cx: &mut TestAppContext) {
        let _locale = LOCALE_LOCK.lock().unwrap();
        rust_i18n::set_locale("en");
        setup(cx);
        let mut visual = open_frame(cx);
        open_popover(&mut visual);
        for selector in [
            "version-popover",
            "update-channel-stable",
            "update-channel-beta",
            "auto-update-check",
            "update-now",
            "version-popover-notes",
        ] {
            assert!(
                visual.debug_bounds(selector).is_some(),
                "the popover must carry {selector}"
            );
        }
        rust_i18n::set_locale("en");
    }

    /// Both channels commit their pick - persisted setting and this launch's
    /// channel move together - and the auto-update checkbox flips the
    /// persisted setting.
    #[gpui::test]
    fn the_popover_channels_and_auto_update_commit_to_the_settings(cx: &mut TestAppContext) {
        let _locale = LOCALE_LOCK.lock().unwrap();
        // Channel clicks record the process-wide slot; keep concurrent readers
        // of that slot in other tests out while this one runs.
        let _slot = crate::platform::updater::test_support::channel_slot_lock();
        rust_i18n::set_locale("en");
        setup(cx);
        let mut visual = open_frame(cx);
        open_popover(&mut visual);

        let current = visual
            .update(|_, _| crate::platform::updater::followed_channel(None));
        let other = match current {
            UpdateChannel::Stable => UpdateChannel::Beta,
            UpdateChannel::Beta => UpdateChannel::Stable,
        };
        let id = match other {
            UpdateChannel::Stable => "update-channel-stable",
            UpdateChannel::Beta => "update-channel-beta",
        };
        let button = visual.debug_bounds(id).expect("the popover offers both channels");
        visual.simulate_click(button.center(), Modifiers::default());
        visual.update(|window, cx| window.draw(cx).clear(cx));
        assert_eq!(
            visual.update(|_, cx| AppState::try_read(cx)
                .unwrap()
                .app_settings()
                .update_channel),
            Some(other),
            "the pick persists"
        );
        assert_eq!(
            visual.update(|_, cx| crate::platform::updater::channel_in_use(cx)),
            other,
            "the pick applies within this launch"
        );

        let checkbox = visual
            .debug_bounds("auto-update-check")
            .expect("the popover carries the auto-update switch");
        visual.simulate_click(checkbox.center(), Modifiers::default());
        visual.update(|window, cx| window.draw(cx).clear(cx));
        assert!(
            visual.update(|_, cx| AppState::try_read(cx)
                .unwrap()
                .app_settings()
                .auto_update),
            "the checkbox flips the persisted setting"
        );
        rust_i18n::set_locale("en");
    }

    /// "Update now" drives the shared updater: with nothing offered it runs a
    /// check, and the scripted driver's offer settles on the entity.
    #[gpui::test]
    fn update_now_drives_the_shared_updater(cx: &mut TestAppContext) {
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
            cx.set_global(crate::platform::updater::SharedUpdater(updater.clone()));
            updater
        });
        let mut visual = open_frame(cx);
        open_popover(&mut visual);
        let button = visual
            .debug_bounds("update-now")
            .expect("the popover carries the update action");
        visual.simulate_click(button.center(), Modifiers::default());
        cx.run_until_parked();
        cx.update(|cx| {
            assert!(
                matches!(updater.read(cx).status(), UpdateStatus::Available(version)
                    if version.major == 9),
                "the click must run a check that offers the scripted release, got {:?}",
                updater.read(cx).status()
            );
        });
        rust_i18n::set_locale("en");
    }
}