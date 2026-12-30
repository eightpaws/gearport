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
//! nibble, the four M-LED bits and GameMode send their nibble/flag the
//! moment they are pressed. Backup reads the pre-state the write session
//! restores; the agent reports whether a write rolled its steps back in
//! that session's own answer. There is no rollback request, so the button
//! that reads the pre-state is labelled as the snapshot it is.

use gpui::{
    Context, IntoElement, ParentElement, Render, SharedString, Styled as _, Window, div,
};
use gpui_kit::component::{h_flex, slider::Slider, v_flex};
use gearport_ipc::{G710CommandError, G710Request, G710Response};
use tokio::sync::oneshot;

use crate::services::ipc::RunG710;
use crate::state::g710::{G710Issue, G710Report, issue_of};
use crate::state::AppState;
use crate::ui::components::control_button;
use crate::ui::commit_slider::{CommitSlider, SliderRange};
use crate::ui::theme::Typography as _;

/// The backlight nibble boundary, as one step of the slider.
const MAX_BRIGHTNESS: u8 = 0x0f;
/// The brightness a fresh panel rests on.
const DEFAULT_BRIGHTNESS: u8 = 8;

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
}

impl Default for G710Panel {
    fn default() -> Self {
        Self {
            last_response: None,
            led_bits: 0x0f,
            game_mode: false,
            brightness: DEFAULT_BRIGHTNESS,
            slider: None,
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
                let _ = panel.send(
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
        }
    }

    /// Send one request to the agent. The answer lands in
    /// [`Self::last_response`] once the reply arrives.
    fn send(&mut self, request: G710Request, cx: &mut Context<Self>) -> Result<(), G710SendError> {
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
        if response.ok {
            if let Some(report) = G710Report::parse(&response.json) {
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

    fn status_button() -> impl IntoElement {
        v_flex().w_full().gap_2()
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
                let _ = panel.send(G710Request::Leds { bits: panel.led_bits & 0x0f, confirm: true }, cx);
            }))
    }

    /// The game-mode control: press it to flip the state and send it.
    fn game_mode_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let request = G710Request::GameMode { on: !self.game_mode, confirm: true };
        let label = if self.game_mode { tr!("g710.game_mode_off") } else { tr!("g710.game_mode_on") };
        send_button("g710-game-mode", label, request, cx)
    }
}

impl Render for G710Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .w_full()
            .gap_3()
            // Status, Backup and Rollback (the snapshot read).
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
                        tr!("g710.backup"),
                        G710Request::Backup,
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
                    .child(self.led_bit_button("g710-m4", "M4", 0x08, cx)),
            )
            // Game mode.
            .child(self.game_mode_button(cx))
            // The last answer.
            .child(div().text_body().child(SharedString::from(self.status_text())))
    }
}

/// One button: a stable id, a plain label, and the request it sends.
fn send_button(
    id: &'static str,
    label: impl Into<SharedString>,
    request: G710Request,
    cx: &mut Context<G710Panel>,
) -> impl IntoElement {
    control_button(id)
        .label(label)
        .on_click(cx.listener(move |panel, _, _, cx| {
            let _ = panel.send(request.clone(), cx);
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
        text.push_str(&format!(
            " · rolled back ({} {})",
            report.rollback_steps.unwrap_or(0),
            if report.rollback_steps.unwrap_or(0) == 1 {
                "step"
            } else {
                "steps"
            }
        ));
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
}
