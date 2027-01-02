//! The always-visible app-version stamp.
//!
//! The bottom-right corner of every main-window and Settings frame carries the
//! current build's version, so "which build is this?" never needs an About
//! excursion. Absolute and non-interactive: plain text that pages cannot push
//! out of the corner and that blocks no clicks.

use gpui::{
    App, Div, InteractiveElement as _, ParentElement as _, SharedString, Styled as _, div, px,
};

use crate::ui::theme;

/// The label every stamped frame shows — `v0.1.0`, built from the crate's own
/// version.
pub fn version_label() -> SharedString {
    let version = env!("CARGO_PKG_VERSION");
    let channel = gearport_core::update_feed::UpdateChannel::followed(None, version);
    format!("v{version} ({})", channel.as_str()).into()
}

/// The small bottom-right overlay stamped onto a relative-positioned frame.
/// Pure caption text: no hover, cursor, or hit area, so it cannot intercept
/// the clicks underneath it.
pub fn version_stamp(cx: &App) -> Div {
    let pal = theme::palette(cx);
    div()
        .absolute()
        .bottom(px(6.))
        .right(px(10.))
        .text_size(px(11.))
        .text_color(pal.text_muted)
        .debug_selector(|| "version-stamp".into())
        .child(version_label())
}

#[cfg(test)]
mod tests {
    use gpui::{AppContext as _, TestAppContext};
    use gpui_kit::component::Root;

    use super::version_label;
    use crate::services::assets::AssetResolver;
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
            Root::new(view, window, cx)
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
}