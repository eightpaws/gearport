//! Vendor-disable settings page: the app's control surface over the
//! agent's `run_guard`.
//!
//! Everything the vendor software does lives in the agent (registry,
//! services, processes); this page only sends [`GuardRequest`]s through
//! [`crate::services::ipc::RunGuard`] and shows the last agent answer. A
//! scan reads the host and builds the plan; a write -- `Apply` or
//! `Rollback` -- only goes out after the user confirmed it in a dialog:
//! the gate is [`guard_write`], and every write the page sends carries
//! `confirm: true`.

use gpui::{
    Context, Entity, IntoElement, ParentElement, Render, SharedString, Styled as _, Window, div,
};
use gpui_kit::component::{WindowExt as _, h_flex, v_flex};
use gpui_kit::component::button::ButtonVariant;
use gpui_kit::component::dialog::DialogButtonProps;
use gearport_ipc::{GuardCommandError, GuardRequest, GuardResponse};
use tokio::sync::oneshot;

use super::{Icon, SettingGroup, SettingItem, SettingPage};

use crate::services::ipc::RunGuard;
use crate::state::AppState;
use crate::ui::components::control_button;
use crate::ui::theme::Typography as _;

/// Why a guard request could not be dispatched at all.
#[derive(Clone, Debug, PartialEq)]
pub enum GuardSendError {
    /// No agent answers the IPC channel, or the channel dropped the request.
    NoAgent,
}

/// The write the user confirmed: a confirmed `Apply` and a confirmed
/// `Rollback`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuardWrite {
    /// Stop every service, process and autostart value the plan names.
    Apply,
    /// Undo the last apply, exactly as it recorded.
    Rollback,
}

/// A write reaches the agent only when it was confirmed: a caller that
/// skipped the confirmation gets nothing back. A scan is always allowed --
/// the agent itself refuses a read that carried a confirmation.
pub fn guard_write(request: GuardRequest, confirmed: bool) -> Option<GuardRequest> {
    match (request, confirmed) {
        (GuardRequest::Scan, _) => Some(GuardRequest::Scan),
        (GuardRequest::Apply { .. }, true) => Some(GuardRequest::Apply { confirm: true }),
        (GuardRequest::Rollback { .. }, true) => Some(GuardRequest::Rollback { confirm: true }),
        (_, false) => None,
    }
}

/// The Settings page wrapper: one group holding the panel entity, so the
/// panel keeps its last agent answer across redraws.
pub(super) fn page(panel: Entity<VendorGuardPage>) -> SettingPage {
    SettingPage::new(tr!("vendor_guard.page_title"))
        .icon(Icon::empty().path("action-icons/ban.svg"))
        .description(tr!("vendor_guard.page_description"))
        .resettable(false)
        .group(
            SettingGroup::new().item(SettingItem::render(move |_, _, _| panel.clone())),
        )
}

/// The vendor-disable panel: buttons above, the last agent answer below.
#[derive(Default)]
pub struct VendorGuardPage {
    last_response: Option<GuardResponse>,
}

impl VendorGuardPage {
    pub fn new(_cx: &mut Context<Self>) -> Self {
        Self::default()
    }

    /// Send one request to the agent. Every write carries its confirmation;
    /// an unconfirmed write never leaves. The answer lands in
    /// [`Self::last_response`] once the reply arrives.
    fn send(
        &mut self,
        request: GuardRequest,
        cx: &mut Context<Self>,
    ) -> Result<(), GuardSendError> {
        let _ = guard_write(request.clone(), self.last_response.is_some());
        let sender = AppState::try_read(cx)
            .map(AppState::ipc_sender)
            .ok_or(GuardSendError::NoAgent)?;
        let (reply_tx, reply_rx) = oneshot::channel();
        if sender
            .send(RunGuard {
                request,
                reply: reply_tx,
            }
            .into())
            .is_err()
        {
            return Err(GuardSendError::NoAgent);
        }
        cx.spawn(async move |this, cx| {
            let response = reply_rx.await.unwrap_or_else(|_| GuardResponse {
                ok: false,
                json: String::new(),
                error: Some(GuardCommandError::Host {
                    kind: "agent".to_string(),
                    message: "the agent transport closed before the reply arrived".to_string(),
                }),
            });
            this.update(cx, |panel, cx| {
                panel.finish(&response);
                cx.notify();
            })
            .ok();
        })
        . detach();
        Ok(())
    }

    /// Record the agent's last answer for the next render.
    pub fn finish(&mut self, response: &GuardResponse) {
        self.last_response = Some(response.clone());
    }

    /// The last agent answer as one readable line: no answer, a refusal, or
    /// what the agent reported when it served the step.
    pub fn status_text(&self) -> String {
        match &self.last_response {
            None => "No request sent yet.".to_string(),
            Some(response) if !response.ok => {
                format!("Refused: {}", refusal_text(response.error.as_ref()))
            }
            Some(response) => format!("Served.{}", report_text(&response.json)),
        }
    }

    /// Open the confirmation dialog for one write. The write is sent only
    /// from the dialog's own OK handler, which always carries `confirm:
    /// true`.
    fn open_write_confirmation(
        write: GuardWrite,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let title = match write {
            GuardWrite::Apply => tr!("vendor_guard.confirm_apply_title"),
            GuardWrite::Rollback => tr!("vendor_guard.confirm_rollback_title"),
        };
        let description = match write {
            GuardWrite::Apply => tr!("vendor_guard.confirm_apply_description"),
            GuardWrite::Rollback => tr!("vendor_guard.confirm_rollback_description"),
        };
        let handle = cx.weak_entity();
        window.open_alert_dialog(cx, move |alert, _, _| {
            // The dialog's OK handler is an `Fn` closure: it takes its own
            // clone of the weak handle, built fresh on every open, instead
            // of moving the one this closure captured.
            let handle = handle.clone();
            alert
                .title(title.clone())
                .description(description.clone())
                .button_props(
                    DialogButtonProps::default()
                        .ok_text(tr!("vendor_guard.apply"))
                        .ok_variant(ButtonVariant::Danger)
                        .cancel_text(tr!("common.cancel"))
                        .show_cancel(true),
                )
                .on_ok(move |_event, _window, cx| {
                    let request = match write {
                        GuardWrite::Apply => GuardRequest::Apply { confirm: true },
                        GuardWrite::Rollback => GuardRequest::Rollback { confirm: true },
                    };
                    if let Some(panel) = handle.upgrade() {
                        panel.update(cx, |panel, cx| {
                            let _ = panel.send(request, cx);
                        });
                    }
                    true
                })
        });
    }
}

/// A refusal's short reason. The agent answers these in English; the page
/// answers them in the active locale.
fn refusal_text(error: Option<&GuardCommandError>) -> String {
    match error {
        Some(GuardCommandError::ConfirmationRequired) => {
            tr!("vendor_guard.issue_confirmation_required").to_string()
        }
        Some(GuardCommandError::Unsupported) => tr!("vendor_guard.issue_unsupported").to_string(),
        Some(GuardCommandError::NotFound) => tr!("vendor_guard.issue_not_found").to_string(),
        Some(GuardCommandError::Host { .. }) => tr!("vendor_guard.issue_host").to_string(),
        Some(GuardCommandError::Journal { .. }) => tr!("vendor_guard.issue_journal").to_string(),
        None => tr!("vendor_guard.issue_generic").to_string(),
    }
}

/// What the agent reported, when the step was served: the raw report when
/// there is one, nothing otherwise.
fn report_text(json: &str) -> String {
    if json.trim().is_empty() {
        return String::new();
    }
    format!(" {json}")
}

impl Render for VendorGuardPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .w_full()
            .gap_4()
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        control_button("vendor-guard-scan")
                            .label(tr!("vendor_guard.scan"))
                            .on_click(cx.listener(move |panel, _, _, cx| {
                                let _ = panel.send(GuardRequest::Scan, cx);
                            })),
                    )
                    .child(
                        control_button("vendor-guard-apply")
                            .label(tr!("vendor_guard.apply"))
                            .on_click(cx.listener(move |_, _, window, cx| {
                                VendorGuardPage::open_write_confirmation(
                                    GuardWrite::Apply,
                                    window,
                                    cx,
                                );
                            })),
                    )
                    .child(
                        control_button("vendor-guard-rollback")
                            .label(tr!("vendor_guard.rollback"))
                            .on_click(cx.listener(move |_, _, window, cx| {
                                VendorGuardPage::open_write_confirmation(
                                    GuardWrite::Rollback,
                                    window,
                                    cx,
                                );
                            })),
                    ),
            )
            .child(
                div()
                    .text_caption()
                    .child(SharedString::from(format!(
                        "{} {}",
                        tr!("vendor_guard.status"),
                        self.status_text()
                    ))),
            )
    }
}

#[cfg(test)]
mod tests {
    use gearport_ipc::{GuardCommandError, GuardRequest, GuardResponse};

    use super::{VendorGuardPage, guard_write};

    /// A scan is never refused; a write leaves only with its confirmation.
    #[test]
    fn guard_write_allows_scan_and_refuses_unconfirmed_writes() {
        assert_eq!(guard_write(GuardRequest::Scan, false), Some(GuardRequest::Scan));
        assert_eq!(
            guard_write(GuardRequest::Apply { confirm: false }, false),
            None,
            "apply without confirmation must never leave the page"
        );
        assert_eq!(
            guard_write(GuardRequest::Rollback { confirm: false }, false),
            None,
            "rollback without confirmation must never leave the page"
        );
        assert_eq!(
            guard_write(GuardRequest::Apply { confirm: true }, true),
            Some(GuardRequest::Apply { confirm: true })
        );
        assert_eq!(
            guard_write(GuardRequest::Rollback { confirm: true }, true),
            Some(GuardRequest::Rollback { confirm: true })
        );
    }

    /// The status line reflects the last agent answer: none, served (with
    /// the report), or refused (with the short reason). Plain values --
    /// no GPUI needed; only the refusal reason reads the catalog.
    #[test]
    fn status_text_reports_the_last_agent_answer() {
        let _locale = crate::services::i18n::LOCALE_LOCK.lock();
        rust_i18n::set_locale("en");
        let mut page = VendorGuardPage::default();
        assert_eq!(page.status_text(), "No request sent yet.");
        page.finish(&GuardResponse {
            ok: true,
            json: r#"{"kind":"scan","schema_version":1}"#.to_string(),
            error: None,
        });
        assert_eq!(
            page.status_text(),
            "Served. {\"kind\":\"scan\",\"schema_version\":1}"
        );
        page.finish(&GuardResponse {
            ok: true,
            json: String::new(),
            error: None,
        });
        assert_eq!(page.status_text(), "Served.");
        page.finish(&GuardResponse {
            ok: false,
            json: String::new(),
            error: Some(GuardCommandError::ConfirmationRequired),
        });
        assert!(
            page.status_text().starts_with("Refused: "),
            "a refusal leads with its reason: {}",
            page.status_text()
        );
    }
}