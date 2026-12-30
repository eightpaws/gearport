//! Diagnostics settings page: on macOS, flags other apps intercepting the
//! mouse event stream — a common pointer-lag cause — and, in debug builds,
//! dumps the full event-tap list plus a live event monitor. On Windows the
//! same page carries the app's own facts (version, config path, agent link)
//! a support ask starts from.

use crate::ui::theme::Typography as _;
#[cfg(all(target_os = "macos", not(debug_assertions)))]
use gearport_hook::Hook;

#[cfg(any(target_os = "windows", all(target_os = "macos", debug_assertions)))]
use super::AppState;
use super::App;
#[cfg(target_os = "macos")]
use super::{Axis, v_flex};
use super::{
    IconName, ParentElement, SettingField, SettingGroup, SettingItem, SettingPage, Styled, div,
};
#[cfg(all(target_os = "macos", debug_assertions))]
use super::{IntoElement, Palette};

/// The Diagnostics page (macOS): the curated input-conflict check, plus
/// (debug) the raw tap list and the live event monitor polled by
/// [`SettingsView`](super::SettingsView)'s task.
#[cfg(target_os = "macos")]
pub(super) fn diagnostics_page() -> SettingPage {
    SettingPage::new(tr!("diagnostics.diagnostics"))
        .icon(IconName::Info)
        .resettable(false)
        .group(
            SettingGroup::new().item(
                SettingItem::new(
                    tr!("diagnostics.input_interception"),
                    SettingField::render(move |_, _, cx| input_conflict_field(cx)),
                )
                .description(tr!("diagnostics.input_interception_description"))
                // Vertical: the status + tap list are wide, multi-line content,
                // not a compact right-side control — stacking them full-width
                // below the title lets the lines wrap instead of overflowing.
                .layout(Axis::Vertical),
            ),
        )
}

/// Live status: the curated known-conflict check over the current event taps
/// (see [`current_taps`]), plus (debug) the full tap list. Re-rendered whenever
/// the window repaints.
#[cfg(target_os = "macos")]
fn input_conflict_field(cx: &mut App) -> gpui::Div {
    let pal = crate::ui::theme::palette(cx);
    let taps = current_taps(cx);

    // Dedup the product names of input-gating taps owned by known conflicts.
    let mut conflicts: Vec<&'static str> = Vec::new();
    for tap in &taps {
        if tap.gates_input()
            && let Some(name) = tap.known_input_conflict()
            && !conflicts.contains(&name)
        {
            conflicts.push(name);
        }
    }

    let mut col = v_flex().w_full().gap_1();
    if conflicts.is_empty() {
        col = col.child(
            div()
                .text_caption()
                .text_color(pal.text_muted)
                .child(tr!("diagnostics.no_other_app_is_intercepting_mouse_input")),
        );
    } else {
        col = col.child(div().text_body().text_color(pal.text_primary).child(tr!(
            "diagnostics.input_interception_detected",
            apps => conflicts.join(", ")
        )));
    }

    #[cfg(debug_assertions)]
    {
        col = col.child(debug_tap_list(&taps, pal));
        col = col.child(monitor_list(pal, cx));
    }
    col
}

/// The event taps the conflict check inspects. Debug builds read the snapshot
/// [`SettingsView`](super::SettingsView)'s poll task refreshes every ~300ms, so
/// this per-frame render never issues `CGGetEventTapList` syscalls; release
/// builds (no such task) enumerate them live — the page renders only on
/// interaction there, not on a 300ms monitor cadence.
#[cfg(target_os = "macos")]
fn current_taps(cx: &App) -> Vec<gearport_hook::EventTapInfo> {
    #[cfg(debug_assertions)]
    {
        AppState::try_global(cx)
            .map(|state| state.read(cx))
            .map_or_else(Default::default, |s| s.event_taps().to_vec())
    }
    #[cfg(not(debug_assertions))]
    {
        let _ = cx;
        Hook::list_event_taps()
    }
}

/// Debug-only live event monitor: the events the agent's hook has observed,
/// newest first. Polled into [`AppState`] by
/// [`SettingsView`](super::SettingsView)'s task.
#[cfg(all(target_os = "macos", debug_assertions))]
fn monitor_list(pal: Palette, cx: &mut App) -> impl IntoElement {
    let lines: Vec<String> = AppState::try_global(cx)
        .map(|state| state.read(cx))
        .map_or_else(Vec::new, |s| {
            s.monitor_events()
                .iter()
                .rev()
                .take(20)
                .map(format_monitor_event)
                .collect()
        });

    let mut col = v_flex().w_full().mt_2().gap_1().child(
        div()
            .text_caption()
            .text_color(pal.text_muted)
            .child("Live events (newest first)"),
    );
    if lines.is_empty() {
        col = col.child(
            div()
                .text_caption()
                .text_color(pal.text_muted)
                .child("(click or scroll to see what the hook receives)"),
        );
    } else {
        for line in lines {
            col = col.child(
                div()
                    .text_caption()
                    .text_color(pal.text_primary)
                    .child(line),
            );
        }
    }
    col
}

#[cfg(all(target_os = "macos", debug_assertions))]
fn format_monitor_event(event: &gearport_ipc::MonitorEvent) -> String {
    use gearport_ipc::MonitorEvent;
    match event {
        MonitorEvent::Button { button, pressed } => {
            format!("button {button} {}", if *pressed { "down" } else { "up" })
        }
        MonitorEvent::Scroll { delta_x, delta_y } => {
            format!("scroll dx={delta_x:.1} dy={delta_y:.1}")
        }
        MonitorEvent::CaptureInterrupted => "capture interrupted".to_string(),
    }
}

/// Debug-only raw dump of every event tap: owner, location, mode, enabled. Taps
/// that gate the HID stream are highlighted, since those are the lag-relevant
/// ones. English-only by design — a developer aid, not a shipped string.
#[cfg(all(target_os = "macos", debug_assertions))]
fn debug_tap_list(taps: &[gearport_hook::EventTapInfo], pal: Palette) -> impl IntoElement {
    let mut col = v_flex().w_full().mt_2().gap_1().child(
        div()
            .text_caption()
            .text_color(pal.text_muted)
            .child(format!("{} event tap(s)", taps.len())),
    );
    for tap in taps {
        let owner = tap.owner_name.as_deref().unwrap_or("(unknown)");
        let mode = if tap.active { "active" } else { "listen" };
        let line = format!(
            "{owner} (pid {}) — {:?} {mode} enabled={}",
            tap.owner_pid, tap.location, tap.enabled
        );
        let row = div().text_caption().child(line);
        let row = if tap.gates_input() {
            row.text_color(pal.text_primary)
        } else {
            row.text_color(pal.text_muted)
        };
        col = col.child(row);
    }
    col
}

/// The Diagnostics page (Windows): the app's own facts a support ask starts
/// from — the version in use, the config file it reads, and whether the agent
/// is answering. All three are read from live state; none is cached.
#[cfg(target_os = "windows")]
pub(super) fn diagnostics_page() -> SettingPage {
    SettingPage::new(tr!("diagnostics.diagnostics"))
        .icon(IconName::Info)
        .resettable(false)
        .group(
            SettingGroup::new()
                .item(SettingItem::new(
                    tr!("diagnostics.app_version"),
                    SettingField::render(|_, _, _| {
                        div()
                            .text_body()
                            .child(env!("CARGO_PKG_VERSION").to_string())
                    }),
                ))
                .item(SettingItem::new(
                    tr!("diagnostics.config_path"),
                    SettingField::render(|_, _, cx| config_path_field(cx)),
                ))
                .item(SettingItem::new(
                    tr!("diagnostics.agent_status"),
                    SettingField::render(|_, _, cx| agent_status_field(cx)),
                )),
        )
}

/// The config file the agent and app read, or `Unavailable` before one
/// exists.
#[cfg(target_os = "windows")]
fn config_path_field(cx: &mut App) -> gpui::Div {
    let pal = crate::ui::theme::palette(cx);
    let path = gearport_core::paths::config_path()
        .map(|path| path.display().to_string())
        .unwrap_or_else(|_| String::from(tr!("common.unavailable")));
    div()
        .text_body()
        .text_color(pal.text_muted)
        .child(path)
}

/// Whether the agent answers right now: the live link, not a retained copy,
/// so a report copied while the agent is down says so.
#[cfg(target_os = "windows")]
fn agent_status_field(cx: &mut App) -> gpui::Div {
    let pal = crate::ui::theme::palette(cx);
    let connected = AppState::try_global(cx)
        .is_some_and(|state| state.read(cx).agent_status().is_some());
    let label = if connected {
        tr!("diagnostics.agent_connected")
    } else {
        tr!("diagnostics.agent_not_connected")
    };
    div()
        .text_body()
        .text_color(if connected {
            pal.text_primary
        } else {
            pal.text_muted
        })
        .child(label)
}
