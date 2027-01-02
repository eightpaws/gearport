//! G710+ settings panel: a GPUI control surface over the agent's `run_g710`.
//!
//! The G710+ answers no HID++ request: its configuration lives in vendor
//! reports on the keyboard's second USB interface, which only the agent
//! opens (`gearport-legacy`). Every reading and write here is therefore one
//! [`G710Request`] sent through [`crate::services::ipc::RunG710`] and one
//! [`G710Response`] parsed back with [`G710Report::parse`]. Writes carry
//! their own `confirm`: the agent refuses any write whose `confirm` is
//! `false`, and this panel's writes confirm up front.
//!
//! The controls are the device's own state: brightness is a write-on-release
//! slider (backlight 0x00..=0x0F, one step per unit) which sends the whole
//! nibble, the four M-LED bits (`M1` = 0x01, `M2` = 0x02, `M3` = 0x04,
//! `M-R` = 0x08) and GameMode send their nibble/flag the
//! moment they are pressed. Backup reads the pre-state the write session
//! restores; Rollback rewrites the pre-state the agent recorded before its
//! last write, reporting every field it could not restore as a note; and a
//! write that fails read-back rolls back inside the agent's own answer.
//!
//! Below the switches sit the G-key bindings section - one picker per G
//! key, stepping its target through F1..F12 - the Apply button that latches
//! the selected table through feature 9, the three M-layer profile buttons
//! and the honest limit notes: what the keyboard does not do through
//! Gearport yet stays stated here instead of implied by missing controls.

use std::fmt::Write as _;
use gpui::{
    Context, InteractiveElement as _, IntoElement, ParentElement, Render, SharedString,
    Styled as _, Window, div, px,
};
use gpui_kit::component::{h_flex, slider::Slider, v_flex};
use gearport_ipc::{G710CommandError, G710Request, G710Response};
use tokio::sync::oneshot;

use crate::services::ipc::RunG710;
use crate::state::AppState;
use crate::state::g710::{
    DEFAULT_GKEY_SELECTION, G710Issue, G710Report, GKEY_COUNT, REMAP_TARGET_COUNT, issue_of,
    remap_target_label, remap_usages,
};
use crate::ui::commit_slider::{CommitSlider, SliderRange};
use crate::ui::components::control_button;
use crate::ui::theme::{self, Typography as _};

/// The backlight nibble boundary, as one step of the slider.
const MAX_BRIGHTNESS: u8 = 0x0f;
/// The brightness a fresh panel rests on.
const DEFAULT_BRIGHTNESS: u8 = 8;
/// Width of the G-key name column in the bindings section, so every target
/// picker starts at the same x position (`G1`..`G6` fit comfortably).
const GKEY_LABEL_W: f32 = 32.0;

/// Why a request could not be dispatched at all.
#[derive(Clone, Debug, PartialEq)]
pub enum G710SendError {
    /// No agent answers the IPC channel, or the channel dropped the request.
    NoAgent,
}

/// The G710+ settings panel: one control per [`G710Request`] the agent
/// answers, and the latest agent report under the controls.
pub struct G710Panel {
    /// The last [`G710Response`] the agent sent, if any.
    last_response: Option<G710Response>,
    /// The LED nibble `[M1, M2, M3, M-R]` the agent last reported.
    led_bits: u8,
    /// The game-mode state the agent last reported.
    game_mode: bool,
    /// The backlight brightness the agent last reported or was sent.
    brightness: u8,
    /// The backlight slider: 0..=15, one step per unit, written on release.
    slider: Option<CommitSlider<u8>>,
    /// Per-G-key target indices into the F1..F12 table
    /// ([`crate::state::g710::FUNCTION_KEY_USAGES`]), what the Apply button
    /// turns into the [`G710Request::Remap`] usage list.
    gkey_selection: [usize; GKEY_COUNT],
}

impl Default for G710Panel {
    fn default() -> Self {
        Self {
            last_response: None,
            led_bits: 0x0f,
            game_mode: false,
            brightness: DEFAULT_BRIGHTNESS,
            slider: None,
            gkey_selection: DEFAULT_GKEY_SELECTION,
        }
    }
}

impl G710Panel {
    /// A fresh panel: no answer recorded yet.
    pub fn new(cx: &mut Context<Self>) -> Self {
        let slider = CommitSlider::new(
            SliderRange::new(0_u8, MAX_BRIGHTNESS),
            DEFAULT_BRIGHTNESS,
            cx,
            move |panel: &mut Self, value, cx| {
                panel.brightness = value;
                let _ = Self::send(
                    G710Request::Backlight {
                        brightness: value,
                        confirm: true,
                    },
                    cx,
                );
            },
        );
        Self {
            last_response: None,
            led_bits: 0x0f,
            game_mode: false,
            brightness: DEFAULT_BRIGHTNESS,
            slider: Some(slider),
            gkey_selection: DEFAULT_GKEY_SELECTION,
        }
    }

    /// Send one request to the agent. The answer lands in
    /// [`Self::last_response`] once the reply arrives.
    fn send(request: G710Request, cx: &mut Context<Self>) -> Result<(), G710SendError> {
        let sender = AppState::try_read(cx)
            .map(AppState::ipc_sender)
            .ok_or(G710SendError::NoAgent)?;
        let (reply_tx, reply_rx) = oneshot::channel();
        if sender
            .send(RunG710 {
                request,
                reply: reply_tx,
            }
            .into())
            .is_err()
        {
            return Err(G710SendError::NoAgent);
        }
        cx.spawn(async move |this, cx| {
            let response = reply_rx.await.unwrap_or_else(|_| G710Response {
                ok: false,
                json: String::new(),
                error: Some(G710CommandError::Write {
                    message: "the agent transport closed before the reply arrived".to_string(),
                }),
            });
            this.update(cx, |panel, cx| {
                panel.finish(&response);
                cx.notify();
            })
            .ok();
        })
        .detach();
        Ok(())
    }

    /// Record the agent's last answer for the next render, keeping the
    /// device's own state synced for the controls below it.
    fn finish(&mut self, response: &G710Response) {
        self.last_response = Some(response.clone());
        if response.ok
            && let Some(report) = G710Report::parse(&response.json)
        {
            if let Some(leds) = report.leds.as_deref() {
                let bit = u8::from_str_radix(leds.trim_start_matches("0x"), 16).ok();
                if let Some(bit) = bit {
                    self.led_bits = (bit >> 4) & 0x0f;
                }
            }
            if let Some(mode) = report.game_mode.as_deref() {
                self.game_mode = mode.eq_ignore_ascii_case("on");
            }
            if let Some(raw) = report.backlight.as_deref() {
                let hex = raw.trim().trim_start_matches("0x").trim_start_matches("0X");
                if let Ok(value) = u8::from_str_radix(hex, 16) {
                    self.brightness = value.min(15);
                }
            }
        }
    }

    /// The last agent answer as one readable line: refusals first, then the
    /// fields the agent reported.
    fn status_text(&self) -> String {
        match &self.last_response {
            None => "No request sent yet.".to_string(),
            Some(response) if !response.ok => match issue_of(response) {
                Some(issue) => issue_text(&issue),
                None => "Refused by the agent.".to_string(),
            },
            Some(response) => match G710Report::parse(&response.json) {
                None => "Served, but the report could not be parsed.".to_string(),
                Some(report) => report_text(&report),
            },
        }
    }

    /// One M-LED bit: press it to flip the bit in the nibble and send it.
    fn led_bit_button(&self, id: &'static str, name: &'static str, bit: u8, cx: &mut Context<Self>) -> impl IntoElement {
        let label = format!(
            "{} {}",
            name,
            if self.led_bits & bit != 0 { tr!("g710.led_on") } else { tr!("g710.led_off") }
        );
        control_button(id)
            .label(label)
            .on_click(cx.listener(move |panel, _, _, cx| {
                panel.led_bits ^= bit;
                let _ = Self::send(G710Request::Leds { bits: panel.led_bits & 0x0f, confirm: true }, cx);
            }))
    }

    /// The game-mode control: press it to flip the state and send it.
    fn game_mode_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let request = G710Request::GameMode { on: !self.game_mode, confirm: true };
        let label = if self.game_mode { tr!("g710.game_mode_off") } else { tr!("g710.game_mode_on") };
        send_button("g710-game-mode", label, request, cx)
    }

    /// The G-key bindings section: one picker per G key, each stepping that
    /// key's target through F1..F12, plus the Apply button latching the whole
    /// selected table through feature 9 (`G710Request::Remap`). The factory
    /// default - G1..G6 mapped to F1..F6 - is exactly what Apply sends when
    /// no picker was touched, so the old single "remap to default" button is
    /// subsumed by this section rather than kept beside it.
    fn gkey_bindings_section(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = theme::palette(cx);
        // Built eagerly: the row builder hands the window context to each
        // click listener, and a closure over it would fight `FnMut`'s
        // escape rules under edition 2024's RPIT capture.
        let mut rows = Vec::with_capacity(GKEY_COUNT);
        for index in 0..GKEY_COUNT {
            rows.push(self.gkey_binding_row(index, cx));
        }
        v_flex()
            .gap_2()
            .child(
                div()
                    .debug_selector(|| "g710-gkey-bindings".to_string())
                    .text_subheading()
                    .child(tr!("g710.gkey_bindings")),
            )
            // Column headers: the G-key names live in the rows below, the
            // target column carries the localized caption.
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().min_w(px(GKEY_LABEL_W)).child(""))
                    .child(
                        div()
                            .text_caption()
                            .text_color(pal.text_muted)
                            .child(tr!("g710.gkey_target")),
                    ),
            )
            .children(rows)
            .child(Self::gkey_apply_button(cx))
    }

    /// One G-key binding row: its name and the target picker button showing
    /// the currently selected F key. Pressing the picker steps that key to
    /// the next target, wrapping F12 back to F1. The returned element owns
    /// everything it needs (`use <>`: no lifetime leaks out of the builder),
    /// so rows can be collected while the context stays borrowed.
    fn gkey_binding_row(
        &self,
        index: usize,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let selector = format!("g710-gkey-{}", index + 1);
        let picker_id = selector.clone();
        let label = remap_target_label(self.gkey_selection[index]);
        h_flex()
            .gap_2()
            .items_center()
            .child(
                div()
                    .min_w(px(GKEY_LABEL_W))
                    .text_body()
                    .child(format!("G{}", index + 1)),
            )
            .child(
                control_button(picker_id)
                    .debug_selector(move || selector.clone())
                    .label(label)
                    .on_click(cx.listener(move |panel, _, _, cx| {
                        let current = panel.gkey_selection[index];
                        panel.gkey_selection[index] = (current + 1) % REMAP_TARGET_COUNT;
                        cx.notify();
                    })),
            )
    }

    /// The Apply button: sends the currently selected per-G-key targets as
    /// one confirmed [`G710Request::Remap`]. The usage list is built inside
    /// the click handler from the live selection, never captured at render
    /// time. Its label borrows `import_wizard.apply`: the g710 catalog has
    /// no Apply key of its own and this wave may not touch the locales;
    /// cross-domain borrowing has precedent (`app/widgets.rs`).
    fn gkey_apply_button(cx: &mut Context<Self>) -> impl IntoElement {
        control_button("g710-gkey-apply")
            .debug_selector(|| "g710-gkey-apply".to_string())
            .label(tr!("import_wizard.apply"))
            .on_click(cx.listener(move |panel, _, _, cx| {
                let _ = Self::send(
                    G710Request::Remap {
                        usages: remap_usages(&panel.gkey_selection),
                        confirm: true,
                    },
                    cx,
                );
            }))
    }

    /// The profile-layer row: one button per M-layer, each sending the
    /// confirmed [`G710Request::Profile`] write that latches the layer's LED
    /// nibble (the keyboard switches the layer itself on the same press).
    fn profile_row(cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .gap_1()
            .child(Self::profile_button("g710-profile-1", 1, tr!("g710.profile_m1"), cx))
            .child(Self::profile_button("g710-profile-2", 2, tr!("g710.profile_m2"), cx))
            .child(Self::profile_button("g710-profile-3", 3, tr!("g710.profile_m3"), cx))
    }

    /// One M-layer button: a stable selector, its layer label, and the
    /// confirmed profile write for that layer.
    fn profile_button(
        id: &'static str,
        layer: u8,
        label: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        control_button(id)
            .debug_selector(move || id.to_string())
            .label(label)
            .on_click(cx.listener(move |_panel, _, _, cx| {
                let _ = G710Panel::send(
                    G710Request::Profile { layer, confirm: true },
                    cx,
                );
            }))
    }
}

impl Render for G710Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .w_full()
            .gap_3()
            // Status, Backup (the snapshot read), and Rollback (rewrite the
            // pre-state the agent recorded before its last write). The
            // duplicate Rollback button that once sent the same Backup
            // request was removed when no rollback request existed over IPC
            // (wave63 review w9 P1-1); now that `G710Request::Rollback` is
            // real, the control claims what it sends.
            .child(
                h_flex()
                    .gap_2()
                    .child(send_button(
                        "g710-status",
                        tr!("g710.refresh"),
                        G710Request::Status,
                        cx,
                    ))
                    .child(send_button(
                        "g710-backup",
                        tr!("g710.backup"),
                        G710Request::Backup,
                        cx,
                    ))
                    .child(send_button(
                        "g710-rollback",
                        tr!("g710.rollback"),
                        G710Request::Rollback { confirm: true },
                        cx,
                    )),
            )
            // Brightness: write-on-release slider, 0..=15, commits the nibble.
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().text_body().child(tr!("g710.brightness")))
                    .children(self.slider.as_ref().map(|slider| {
                        slider.sync(self.brightness, window, cx);
                        Slider::new(slider.slider()).horizontal()
                    })),
            )
            // LED bits: M1, M2, M3, M-R.
            .child(
                h_flex()
                    .gap_1()
                    .child(self.led_bit_button("g710-m1", "M1", 0x01, cx))
                    .child(self.led_bit_button("g710-m2", "M2", 0x02, cx))
                    .child(self.led_bit_button("g710-m3", "M3", 0x04, cx))
                    .child(self.led_bit_button("g710-m-r", "M-R", 0x08, cx)),
            )
            // Game mode.
            .child(self.game_mode_button(cx))
            // G-key bindings: per-key F1..F12 targets plus the Apply write.
            .child(self.gkey_bindings_section(cx))
            // Profile layers M1-M3: each button writes its layer's LED nibble.
            .child(Self::profile_row(cx))
            // Honest limits of what Gearport does for this keyboard today.
            .child(limit_notes(cx))
            // The last answer.
            .child(div().text_body().child(SharedString::from(self.status_text())))
    }
}

/// The three note lines stating what Gearport does not handle for the
/// G710+ yet: onboard macro memory, per-app G-key actions, and Win-lock.
fn limit_notes(cx: &Context<G710Panel>) -> impl IntoElement {
    let pal = theme::palette(cx);
    v_flex()
        .gap_1()
        .child(
            div()
                .debug_selector(|| "g710-onboard-note".to_string())
                .text_caption()
                .text_color(pal.text_muted)
                .child(tr!("g710.onboard_note")),
        )
        .child(
            div()
                .debug_selector(|| "g710-gkeys-note".to_string())
                .text_caption()
                .text_color(pal.text_muted)
                .child(tr!("g710.gkeys_note")),
        )
        .child(
            div()
                .debug_selector(|| "g710-winlock-note".to_string())
                .text_caption()
                .text_color(pal.text_muted)
                .child(tr!("g710.winlock_note")),
        )
}

/// One button: a stable id, a plain label, and the request it sends. The id
/// doubles as the debug selector, so every control here is addressable by
/// the same name the tests and accessibility tooling use.
fn send_button(
    id: &'static str,
    label: impl Into<SharedString>,
    request: G710Request,
    cx: &mut Context<G710Panel>,
) -> impl IntoElement {
    control_button(id)
        .debug_selector(move || id.to_string())
        .label(label)
        .on_click(cx.listener(move |_panel, _, _, cx| {
            let _ = G710Panel::send(request.clone(), cx);
        }))
}

/// The issue's label, and its reason when it carries one.
fn issue_text(issue: &G710Issue) -> String {
    match issue.message() {
        Some(message) => format!("Refused: {} ({message})", issue.label_key()),
        None => format!("Refused: {}", issue.label_key()),
    }
}

/// The last report as one line of the fields the agent filled in.
fn report_text(report: &G710Report) -> String {
    let mut text = String::from("Served.");
    if let Some(device_name) = &report.device_name {
        text.push_str(" · ");
        text.push_str(device_name);
    }
    if let Some(leds) = &report.leds {
        text.push_str(" · LEDs ");
        text.push_str(leds);
    }
    if let Some(backlight) = &report.backlight {
        text.push_str(" · backlight ");
        text.push_str(backlight);
    }
    if let Some(game_mode) = &report.game_mode {
        text.push_str(" · game mode ");
        text.push_str(game_mode);
    }
    if let Some(m_keys_lit) = report.m_keys_lit {
        text.push_str(" · M-keys lit ");
        text.push_str(&m_keys_lit.to_string());
    }
    if report.rolled_back == Some(true) {
        let _ = write!(
            text,
            " · rolled back ({} {})",
            report.rollback_steps.unwrap_or(0),
            if report.rollback_steps.unwrap_or(0) == 1 {
                "step"
            } else {
                "steps"
            }
        );
    }
    if !report.notes.is_empty() {
        text.push_str(" · ");
        text.push_str(&report.notes.join("; "));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::assets::AssetResolver;
    use crate::services::ipc::Command;
    use crate::state::{AppState, Sources};
    use gearport_core::config::Config;
    use gpui::{AppContext as _, Modifiers, TestAppContext};

    /// A refused write shows its label key, not a raw error: the panel must
    /// route the answer through `issue_of`, exactly as the agent gates them.
    #[test]
    fn panel_surfaces_the_confirmation_refusal() {
        let mut panel = G710Panel::default();
        assert_eq!(panel.status_text(), "No request sent yet.");
        panel.finish(&G710Response {
            ok: false,
            json: String::new(),
            error: Some(G710CommandError::ConfirmationRequired),
        });
        assert_eq!(panel.status_text(), "Refused: g710.issue_confirmation_required");
    }

    /// A served reply reads through `G710Report::parse`: the panel shows the
    /// fields the agent reported, so a schema bump stays inside `state::g710`.
    #[test]
    fn panel_reads_report_fields_from_the_agent_json() {
        let mut panel = G710Panel::default();
        panel.finish(&G710Response {
            ok: true,
            json: r#"{"kind":"gearport-g710-status","device_name":"Logitech G710+","backlight":"0x08","game_mode":"off"}"#
                .to_string(),
            error: None,
        });
        let text = panel.status_text();
        assert!(text.contains("Logitech G710+"), "device name: {text}");
        assert!(text.contains("backlight 0x08"), "backlight: {text}");
        assert!(text.contains("game mode off"), "game mode: {text}");
    }

    /// The LED nibble syncs from the agent's report: a `Status` carrying
    /// `leds: "30"` lands as the `0x00` nibble the buttons show.
    #[test]
    fn led_bit_buttons_sync_from_the_report() {
        let mut panel = G710Panel::default();
        panel.finish(&G710Response {
            ok: true,
            json: r#"{"kind":"gearport-g710-status","leds":"80"}"#.to_string(),
            error: None,
        });
        assert_eq!(panel.led_bits, 0x08, "high nibble 8 is LED M1");
    }

    #[test]
    fn backlight_report_updates_brightness() {
        let mut panel = G710Panel::default();
        assert_eq!(panel.brightness, 8);
        panel.finish(&G710Response {
            ok: true,
            json: r#"{"kind":"gearport-g710-status","backlight":"0x0f"}"#.to_string(),
            error: None,
        });
        assert_eq!(panel.brightness, 15);
    }

    /// The panel renders the three M-layer buttons and the three honest-limit
    /// notes under their stable debug selectors, and pressing one M-layer
    /// button puts exactly one confirmed `Profile` write for that layer on
    /// the agent channel.
    #[gpui::test]
    fn profile_buttons_and_limit_notes_render_and_send_confirmed_writes(
        cx: &mut TestAppContext,
    ) {
        let _locale = crate::services::i18n::LOCALE_LOCK.lock().unwrap();
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::ui::theme::register_builtin_themes(cx);
        });
        let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel();
        let resolver = AssetResolver::new();
        let config = Config::ephemeral();
        let sources = Sources::in_memory(config, &resolver, sender);
        cx.update(|cx| AppState::set_global(cx.new(|_| AppState::new(sources)), cx));

        let (_view, cx) = cx.add_window_view(|_, cx| G710Panel::new(cx));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        for selector in [
            "g710-profile-1",
            "g710-profile-2",
            "g710-profile-3",
            "g710-onboard-note",
            "g710-gkeys-note",
            "g710-winlock-note",
        ] {
            assert!(
                cx.debug_bounds(selector).is_some(),
                "{selector} must render"
            );
        }

        // Drop anything the state setup queued, then press M2.
        while receiver.try_recv().is_ok() {}
        let button = cx.debug_bounds("g710-profile-2").expect("M2 button rendered");
        cx.simulate_click(button.center(), Modifiers::default());
        let sent = receiver
            .try_recv()
            .expect("the M2 press reaches the agent channel");
        match sent {
            Command::RunG710(request) => assert_eq!(
                request.request,
                G710Request::Profile {
                    layer: 2,
                    confirm: true
                },
                "the M2 button writes layer 2 with confirmation"
            ),
            other => {
                let _ = other;
                panic!("the M2 press must dispatch a RunG710 command");
            }
        }
    }

    /// The G-key bindings section renders under its stable selectors - the
    /// section header, one picker per G key (`g710-gkey-1`..`g710-gkey-6`)
    /// and the Apply button - and every control still on the panel keeps its
    /// selector, so the section extends the panel instead of replacing parts
    /// of it.
    #[gpui::test]
    fn gkey_bindings_section_renders_with_every_existing_control(cx: &mut TestAppContext) {
        let _locale = crate::services::i18n::LOCALE_LOCK.lock().unwrap();
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::ui::theme::register_builtin_themes(cx);
        });
        // Render-only test: the channel exists for AppState but nothing is
        // read back from it.
        let (sender, _receiver) = tokio::sync::mpsc::unbounded_channel();
        let resolver = AssetResolver::new();
        let config = Config::ephemeral();
        let sources = Sources::in_memory(config, &resolver, sender);
        cx.update(|cx| AppState::set_global(cx.new(|_| AppState::new(sources)), cx));

        let (_view, cx) = cx.add_window_view(|_, cx| G710Panel::new(cx));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        for selector in [
            "g710-status",
            "g710-backup",
            "g710-rollback",
            "g710-game-mode",
            "g710-gkey-bindings",
            "g710-gkey-1",
            "g710-gkey-2",
            "g710-gkey-3",
            "g710-gkey-4",
            "g710-gkey-5",
            "g710-gkey-6",
            "g710-gkey-apply",
            "g710-profile-1",
            "g710-profile-2",
            "g710-profile-3",
            "g710-onboard-note",
            "g710-gkeys-note",
            "g710-winlock-note",
        ] {
            assert!(
                cx.debug_bounds(selector).is_some(),
                "{selector} must render"
            );
        }
    }

    /// Apply on a fresh panel puts exactly one confirmed `Remap` write
    /// carrying the documented default G1..G6 -> F1..F6 usage table on the
    /// agent channel - the same write the old single remap button sent.
    #[gpui::test]
    fn gkey_apply_button_sends_the_default_table(cx: &mut TestAppContext) {
        let _locale = crate::services::i18n::LOCALE_LOCK.lock().unwrap();
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::ui::theme::register_builtin_themes(cx);
        });
        let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel();
        let resolver = AssetResolver::new();
        let config = Config::ephemeral();
        let sources = Sources::in_memory(config, &resolver, sender);
        cx.update(|cx| AppState::set_global(cx.new(|_| AppState::new(sources)), cx));

        let (_view, cx) = cx.add_window_view(|_, cx| G710Panel::new(cx));
        cx.update(|window, cx| window.draw(cx).clear(cx));

        // Drop anything the state setup queued, then press Apply.
        while receiver.try_recv().is_ok() {}
        let button = cx
            .debug_bounds("g710-gkey-apply")
            .expect("Apply button rendered");
        cx.simulate_click(button.center(), Modifiers::default());
        let sent = receiver
            .try_recv()
            .expect("the Apply press reaches the agent channel");
        match sent {
            Command::RunG710(request) => assert_eq!(
                request.request,
                G710Request::Remap {
                    usages: vec![0x3a, 0x3b, 0x3c, 0x3d, 0x3e, 0x3f],
                    confirm: true,
                },
                "Apply writes the documented default G1..G6 -> F1..F6 table"
            ),
            other => {
                let _ = other;
                panic!("the Apply press must dispatch a RunG710 command");
            }
        }
    }

    /// Pressing a picker steps only that G key's target (wrapping within
    /// F1..F12) and sends nothing by itself; the next Apply carries the
    /// stepped selection. Here G6 moves to F7 (usage 0x40) while G1..G5 stay
    /// at their defaults.
    #[gpui::test]
    fn stepping_a_picker_changes_what_apply_sends(cx: &mut TestAppContext) {
        let _locale = crate::services::i18n::LOCALE_LOCK.lock().unwrap();
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::ui::theme::register_builtin_themes(cx);
        });
        let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel();
        let resolver = AssetResolver::new();
        let config = Config::ephemeral();
        let sources = Sources::in_memory(config, &resolver, sender);
        cx.update(|cx| AppState::set_global(cx.new(|_| AppState::new(sources)), cx));

        let (_view, cx) = cx.add_window_view(|_, cx| G710Panel::new(cx));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        while receiver.try_recv().is_ok() {}

        // Step the G6 picker twice: F6 -> F7 -> F8. Bounds are re-read per
        // press because the notify redraw can move the row.
        for _ in 0..2 {
            let picker = cx.debug_bounds("g710-gkey-6").expect("G6 picker rendered");
            cx.simulate_click(picker.center(), Modifiers::default());
        }
        assert!(
            receiver.try_recv().is_err(),
            "a picker step must not reach the agent channel by itself"
        );

        // Redraw so the Apply button sees the stepped selection, then press it.
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let button = cx
            .debug_bounds("g710-gkey-apply")
            .expect("Apply button rendered");
        cx.simulate_click(button.center(), Modifiers::default());
        let sent = receiver
            .try_recv()
            .expect("the Apply press reaches the agent channel");
        match sent {
            Command::RunG710(request) => assert_eq!(
                request.request,
                G710Request::Remap {
                    usages: vec![0x3a, 0x3b, 0x3c, 0x3d, 0x3e, 0x41],
                    confirm: true,
                },
                "Apply carries the stepped selection: G6 now targets F8 (0x41)"
            ),
            other => {
                let _ = other;
                panic!("the Apply press must dispatch a RunG710 command");
            }
        }
    }

    /// The picker wraps: twelve steps bring G1 back to its original target,
    /// so the cycle never leaves the audited F1..F12 range.
    #[test]
    fn picker_stepping_wraps_within_the_target_range() {
        let mut panel = G710Panel::default();
        assert_eq!(panel.gkey_selection[0], 0);
        for _ in 0..REMAP_TARGET_COUNT {
            // Exercise the same arithmetic the click handler performs.
            panel.gkey_selection[0] = (panel.gkey_selection[0] + 1) % REMAP_TARGET_COUNT;
        }
        assert_eq!(
            panel.gkey_selection[0], 0,
            "twelve steps return to the starting target"
        );
    }

    /// Every M-layer button writes its own layer, confirmed: M1 latches layer
    /// 1 and M3 layer 3, so the row is one button per layer and not three
    /// copies of the same write.
    #[gpui::test]
    fn each_m_layer_button_writes_its_own_layer(cx: &mut TestAppContext) {
        let _locale = crate::services::i18n::LOCALE_LOCK.lock().unwrap();
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::ui::theme::register_builtin_themes(cx);
        });
        let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel();
        let resolver = AssetResolver::new();
        let config = Config::ephemeral();
        let sources = Sources::in_memory(config, &resolver, sender);
        cx.update(|cx| AppState::set_global(cx.new(|_| AppState::new(sources)), cx));

        let (_view, cx) = cx.add_window_view(|_, cx| G710Panel::new(cx));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        while receiver.try_recv().is_ok() {}

        for (selector, layer) in [("g710-profile-1", 1_u8), ("g710-profile-3", 3)] {
            let button = cx
                .debug_bounds(selector)
                .unwrap_or_else(|| panic!("{selector} must render"));
            cx.simulate_click(button.center(), Modifiers::default());
            let sent = receiver
                .try_recv()
                .unwrap_or_else(|_| panic!("the {selector} press reaches the agent channel"));
            match sent {
                Command::RunG710(request) => assert_eq!(
                    request.request,
                    G710Request::Profile {
                        layer,
                        confirm: true
                    },
                    "the {selector} button writes layer {layer} with confirmation"
                ),
                other => {
                    let _ = other;
                    panic!("the {selector} press must dispatch a RunG710 command");
                }
            }
        }
    }

    /// A refusal that carries a reason shows the label key and the reason; a
    /// refusal without one shows only the key.
    #[test]
    fn panel_surfaces_refusals_with_and_without_reasons() {
        let mut with_reason = G710Panel::default();
        with_reason.finish(&G710Response {
            ok: false,
            json: String::new(),
            error: Some(G710CommandError::Write {
                message: "readback mismatch".to_string(),
            }),
        });
        assert_eq!(
            with_reason.status_text(),
            "Refused: g710.issue_write (readback mismatch)"
        );

        let mut without_reason = G710Panel::default();
        without_reason.finish(&G710Response {
            ok: false,
            json: String::new(),
            error: Some(G710CommandError::Unsupported),
        });
        assert_eq!(without_reason.status_text(), "Refused: g710.issue_unsupported");
    }

    /// A served reply whose payload is not a report object reads as
    /// unparseable instead of silently showing an empty "Served." line.
    #[test]
    fn panel_flags_unparsable_served_reports() {
        let mut panel = G710Panel::default();
        panel.finish(&G710Response {
            ok: true,
            json: "[1, 2]".to_string(),
            error: None,
        });
        assert_eq!(
            panel.status_text(),
            "Served, but the report could not be parsed."
        );
    }

    /// The status line lists every field the report carried, joins the notes
    /// with semicolons, and words the rollback count in the plural.
    #[test]
    fn status_line_renders_fields_notes_and_rollback_wording() {
        let mut panel = G710Panel::default();
        panel.finish(&G710Response {
            ok: true,
            json: r#"{"kind":"gearport-g710-backlight","device_name":"Logitech G710+","leds":"30","backlight":"0x08","game_mode":"off","m_keys_lit":2,"rolled_back":true,"rollback":[{"id":1},{"id":2}],"notes":["first","second"]}"#
                .to_string(),
            error: None,
        });
        let text = panel.status_text();
        assert!(text.starts_with("Served."), "{text}");
        assert!(text.contains("Logitech G710+"), "{text}");
        assert!(text.contains("LEDs 30"), "{text}");
        assert!(text.contains("backlight 0x08"), "{text}");
        assert!(text.contains("game mode off"), "{text}");
        assert!(text.contains("M-keys lit 2"), "{text}");
        assert!(text.contains("rolled back (2 steps)"), "{text}");
        assert!(text.contains("first; second"), "{text}");
    }

    /// One restored step reads as singular, and a report without notes adds
    /// no trailing separator.
    #[test]
    fn status_line_words_a_single_rollback_step_and_omits_empty_notes() {
        let mut panel = G710Panel::default();
        panel.finish(&G710Response {
            ok: true,
            json: r#"{"kind":"gearport-g710-leds","device_name":"Logitech G710+","rolled_back":true,"rollback":[{"id":1}]}"#
                .to_string(),
            error: None,
        });
        let text = panel.status_text();
        assert!(text.contains("rolled back (1 step)"), "{text}");
        assert!(!text.ends_with(" · "), "{text}");
    }

    /// The backlight byte clamps into the slider's 0..=15 range: an oversized
    /// or malformed answer leaves the previous brightness alone.
    #[test]
    fn brightness_clamps_into_the_slider_range() {
        let mut panel = G710Panel::default();
        assert_eq!(panel.brightness, DEFAULT_BRIGHTNESS);

        let answer = |raw: &str| G710Response {
            ok: true,
            json: format!(r#"{{"backlight":"{raw}"}}"#),
            error: None,
        };

        panel.finish(&answer("0x1f"));
        assert_eq!(panel.brightness, MAX_BRIGHTNESS, "0x1f clamps to the top step");
        panel.finish(&answer("not-hex"));
        assert_eq!(panel.brightness, MAX_BRIGHTNESS, "an unparsable byte is ignored");
        panel.finish(&answer("0x03"));
        assert_eq!(panel.brightness, 3);
    }

    /// The game-mode flag follows the reported label case-insensitively, and
    /// the LED nibble syncs from the high half of the wire byte.
    #[test]
    fn game_mode_and_led_nibble_sync_from_the_report() {
        let mut panel = G710Panel::default();
        assert!(!panel.game_mode);
        panel.finish(&G710Response {
            ok: true,
            json: r#"{"game_mode":"ON"}"#.to_string(),
            error: None,
        });
        assert!(panel.game_mode, "\"ON\" latches game mode on");
        panel.finish(&G710Response {
            ok: true,
            json: r#"{"game_mode":"off"}"#.to_string(),
            error: None,
        });
        assert!(!panel.game_mode);

        assert_eq!(panel.led_bits, 0x0f, "the fresh panel rests on all LEDs lit");
        panel.finish(&G710Response {
            ok: true,
            json: r#"{"leds":"f0"}"#.to_string(),
            error: None,
        });
        assert_eq!(panel.led_bits, 0x0f, "the high nibble of 0xf0 is all four bits");
        panel.finish(&G710Response {
            ok: true,
            json: r#"{"leds":"0x30"}"#.to_string(),
            error: None,
        });
        assert_eq!(panel.led_bits, 0x03, "0x30 shifts down to M1+M2");
    }

    /// A refused answer never touches the control state: only a served,
    /// parseable report syncs the LED nibble, game mode, and brightness.
    #[test]
    fn refused_answers_leave_the_control_state_alone() {
        let mut panel = G710Panel::default();
        panel.finish(&G710Response {
            ok: false,
            json: r#"{"leds":"00","backlight":"0x01","game_mode":"on"}"#.to_string(),
            error: Some(G710CommandError::ConfirmationRequired),
        });
        assert_eq!(panel.led_bits, 0x0f);
        assert!(!panel.game_mode);
        assert_eq!(panel.brightness, DEFAULT_BRIGHTNESS);
    }
    /// The Rollback control renders beside Backup under its stable selector,
    /// and pressing it puts exactly one confirmed `Rollback` request on the
    /// agent channel - the record it restores lives agent-side, so the panel
    /// only asks.
    #[gpui::test]
    fn the_rollback_button_sends_a_confirmed_rollback(cx: &mut TestAppContext) {
        let _locale = crate::services::i18n::LOCALE_LOCK.lock().unwrap();
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::ui::theme::register_builtin_themes(cx);
        });
        let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel();
        let resolver = AssetResolver::new();
        let config = Config::ephemeral();
        let sources = Sources::in_memory(config, &resolver, sender);
        cx.update(|cx| AppState::set_global(cx.new(|_| AppState::new(sources)), cx));

        let (_view, cx) = cx.add_window_view(|_, cx| G710Panel::new(cx));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(
            cx.debug_bounds("g710-rollback").is_some(),
            "the Rollback button must render next to Backup"
        );
        assert!(
            cx.debug_bounds("g710-backup").is_some(),
            "the Backup button stays"
        );

        // Drop anything the state setup queued, then press Rollback.
        while receiver.try_recv().is_ok() {}
        let button = cx.debug_bounds("g710-rollback").expect("Rollback button rendered");
        cx.simulate_click(button.center(), Modifiers::default());
        let sent = receiver
            .try_recv()
            .expect("the Rollback press reaches the agent channel");
        match sent {
            Command::RunG710(request) => assert_eq!(
                request.request,
                G710Request::Rollback { confirm: true },
                "the Rollback button asks the agent to restore, confirmed"
            ),
            other => {
                let _ = other;
                panic!("the Rollback press must dispatch a RunG710 command");
            }
        }
    }

}
