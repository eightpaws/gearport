//! G710+ settings panel: a minimal GPUI control surface over the agent's
//! `run_g710` IPC.
//!
//! The G710+ answers no HID++ request: its configuration lives in vendor
//! reports on the keyboard's second USB interface, which only the agent
//! opens (`gearport-legacy`). Every reading and write here is therefore one
//! [`G710Request`] sent through [`crate::services::ipc::RunG710`] and one
//! [`G710Response`] parsed back with [`G710Report::parse`]. Writes carry
//! their own `confirm`: the agent refuses any write whose `confirm` is
//! `false`, and this panel's writes confirm up front.
//!
//! Rollback has no request of its own. The pre-state that a write session
//! restores is read through `Backup`, and the agent reports whether a write
//! rolled its steps back in that session's own answer.

use gpui::{
    Context, IntoElement, ParentElement, Render, SharedString, Styled as _, Window, div,
};
use gpui_kit::component::{h_flex, v_flex};
use openlogi_ipc::{G710CommandError, G710Request, G710Response};
use tokio::sync::oneshot;

use crate::services::ipc::RunG710;
use crate::state::g710::{G710Issue, G710Report, issue_of};
use crate::state::AppState;
use crate::ui::components::control_button;
use crate::ui::theme::Typography as _;

/// Why a request could not be dispatched at all.
#[derive(Clone, Debug, PartialEq)]
pub enum G710SendError {
    /// No agent answers the IPC channel, or the channel dropped the request.
    NoAgent,
}

/// The G710+ settings panel: one button per [`G710Request`] the agent
/// answers, and the latest agent report under the buttons.
#[derive(Default)]
pub struct G710Panel {
    /// The last [`G710Response`] the agent sent, if any.
    last_response: Option<G710Response>,
}

impl G710Panel {
    /// A fresh panel: no answer recorded yet.
    pub fn new(_cx: &mut Context<Self>) -> Self {
        Self::default()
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

    /// Record the agent's last answer for the next render.
    fn finish(&mut self, response: &G710Response) {
        self.last_response = Some(response.clone());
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
}

impl Render for G710Panel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .w_full()
            .gap_3()
            .child(
                h_flex()
                    .gap_2()
                    .child(send_button(
                        "g710-status",
                        "Status",
                        G710Request::Status,
                        cx,
                    ))
                    .child(send_button(
                        "g710-backlight",
                        "Backlight",
                        G710Request::Backlight {
                            brightness: 0x08,
                            confirm: true,
                        },
                        cx,
                    ))
                    .child(send_button(
                        "g710-game-mode",
                        "Game mode",
                        G710Request::GameMode {
                            on: true,
                            confirm: true,
                        },
                        cx,
                    ))
                    .child(send_button(
                        "g710-m-leds",
                        "LED M",
                        G710Request::Leds {
                            bits: 0x0f,
                            confirm: true,
                        },
                        cx,
                    ))
                    .child(send_button("g710-backup", "Backup", G710Request::Backup, cx))
                    .child(send_button("g710-rollback", "Rollback", G710Request::Backup, cx)),
            )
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
}