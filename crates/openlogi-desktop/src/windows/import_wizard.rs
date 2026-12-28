//! Import wizard window: bring G HUB or LGS 9.04 settings into a Gearport
//! sandbox and inspect the result.
//!
//! The window is a thin IPC client (`docs/specs/ui-inspector-plan.md` §4-5).
//! Every migration step - detect, plan preview, sandboxed apply, verify,
//! rollback and rollback-manifest status - runs in the agent through
//! [`openlogi_ipc::MigrateRequest`]; nothing is spawned from the render path
//! and no HID device is touched.

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, Size, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window, div, prelude::FluentBuilder as _, px,
};
use gpui_kit::component::{
    Disableable as _, Icon, IconName, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::InputState,
    spinner::Spinner,
    v_flex,
};
use openlogi_ipc::{MigrateRequest, MigrateResponse, MigrateSource};

use crate::services::ipc::RunMigrate;
use crate::state::AppState;
use crate::ui::components::{control_button, control_input, localize_placeholder};
use crate::ui::theme::{self, Palette, Typography as _};
use crate::windows::{self, AuxWindow};

/// Open the import wizard, or focus the existing window.
pub fn open(cx: &mut App) {
    windows::open_or_focus(
        |registry| &mut registry.import_wizard,
        window_title(),
        Size::new(px(760.), px(700.)),
        ImportWizardView::new,
        cx,
    );
}

/// The window's native title, shared by open and the live-language retitle.
pub(crate) fn window_title() -> SharedString {
    tr!("import_wizard.title")
}

/// One migration operation the wizard may run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Detect,
    Plan,
    Apply,
    Verify,
    Rollback,
    Status,
}

impl Op {
    fn running_key(self) -> &'static str {
        match self {
            Self::Detect => "import_wizard.status_running_detect",
            Self::Plan => "import_wizard.status_running_plan",
            Self::Apply => "import_wizard.status_running_apply",
            Self::Verify => "import_wizard.status_running_verify",
            Self::Rollback => "import_wizard.status_running_rollback",
            Self::Status => "import_wizard.status_running_status",
        }
    }
}

/// Status line state, kept as a key/value pair so a live language switch
/// re-renders it rather than leaving old localized text behind.
enum Status {
    Idle,
    Running(Op),
    Finished {
        ok: bool,
        exit_code: i32,
        error: Option<String>,
    },
}

/// Source detection facts shown in step 1.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Detection {
    ghub: bool,
    lgs: bool,
    conflict: bool,
}

/// Compact plan preview: device/profile/assignment/unmapped counts plus a few
/// human-readable rows from the plan JSON.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct PlanSummary {
    devices: usize,
    profiles: usize,
    assignments: usize,
    unmapped: usize,
    rows: Vec<String>,
}

/// Result lines parsed from an apply/verify/rollback JSON report.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct ReportSummary {
    written: usize,
    skipped: usize,
    failed: usize,
    verify_ok: Option<bool>,
    mismatches: usize,
    restored: usize,
    removed: usize,
}

/// Rollback manifest summary (`.gearport/manifest.json`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct ManifestSummary {
    status: String,
    created_at: String,
    sandbox: String,
    entries: Vec<(String, String, String)>,
}

/// Root view of the import wizard.
pub struct ImportWizardView {
    focus_handle: FocusHandle,
    appearance_obs: Option<Subscription>,
    source: MigrateSource,
    sandbox_path: Entity<InputState>,
    busy: bool,
    status: Status,
    detection: Option<Detection>,
    plan: Option<PlanSummary>,
    plan_json: Option<String>,
    report: Option<ReportSummary>,
    manifest: Option<ManifestSummary>,
    last_error: Option<String>,
}

impl ImportWizardView {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);
        let default_sandbox = std::env::temp_dir()
            .join(format!("gearport-migrate-{}", std::process::id()))
            .display()
            .to_string();
        let sandbox_path = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(tr!("import_wizard.sandbox_path"))
                .default_value(default_sandbox)
        });
        let mut view = Self {
            focus_handle,
            appearance_obs: None,
            source: MigrateSource::Ghub,
            sandbox_path,
            busy: false,
            status: Status::Idle,
            detection: None,
            plan: None,
            plan_json: None,
            report: None,
            manifest: None,
            last_error: None,
        };
        // Probe both sources as soon as the window opens. The agent answers
        // even when nothing is installed (exit code 2 is not an error).
        view.start(Op::Detect, MigrateRequest::DetectBoth, cx);
        view
    }

    fn sandbox_value(&self, cx: &App) -> String {
        self.sandbox_path.read(cx).value().trim().to_owned()
    }

    /// Send one migrate step to the agent and await its answer off the render
    /// path. All writes stay inside the sandbox chosen by the user.
    fn start(&mut self, op: Op, request: MigrateRequest, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let Some(sender) = AppState::try_read(cx).map(AppState::ipc_sender) else {
            self.last_error = Some("import_wizard.status_agent_unavailable".to_string());
            return;
        };
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        if sender
            .send(
                RunMigrate {
                    request,
                    reply: reply_tx,
                }
                .into(),
            )
            .is_err()
        {
            self.last_error = Some("import_wizard.status_agent_unavailable".to_string());
            cx.notify();
            return;
        }
        self.busy = true;
        self.last_error = None;
        self.status = Status::Running(op);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let response = reply_rx.await.unwrap_or_else(|_| MigrateResponse {
                ok: false,
                exit_code: 2,
                json: String::new(),
                error: Some("agent_unavailable".to_string()),
            });
            this.update(cx, |view, cx| {
                view.finish(op, response, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn finish(&mut self, op: Op, response: MigrateResponse, cx: &mut Context<Self>) {
        self.busy = false;
        self.status = Status::Finished {
            ok: response.ok,
            exit_code: response.exit_code,
            error: response.error.clone(),
        };
        if let Some(error) = &response.error {
            self.last_error = Some(error.clone());
        }
        let parsed = serde_json::from_str::<serde_json::Value>(&response.json).ok();
        match op {
            Op::Detect => {
                if let Some(value) = parsed.as_ref() {
                    self.detection = Some(parse_detection(value));
                }
            }
            Op::Plan => {
                if response.ok {
                    if let Some(value) = parsed.as_ref() {
                        self.plan = Some(parse_plan(&self.source, value));
                        self.plan_json = Some(response.json.clone());
                    }
                } else {
                    self.plan = None;
                    self.plan_json = None;
                }
            }
            Op::Apply => {
                if let Some(value) = parsed.as_ref() {
                    self.report = Some(parse_report(value));
                }
                if response.ok {
                    self.refresh_status(&self.sandbox_value(cx), cx);
                }
            }
            Op::Verify | Op::Rollback => {
                if let Some(value) = parsed.as_ref() {
                    self.report = Some(parse_report(value));
                }
                if response.ok {
                    self.refresh_status(&self.sandbox_value(cx), cx);
                }
            }
            Op::Status => {
                self.manifest = parsed.as_ref().and_then(parse_manifest);
            }
        }
    }

    fn refresh_status(&mut self, sandbox: &str, cx: &mut Context<Self>) {
        if sandbox.is_empty() {
            return;
        }
        let request = MigrateRequest::Status {
            sandbox: sandbox.to_string(),
        };
        self.start(Op::Status, request, cx);
    }

    fn select_source(&mut self, source: MigrateSource, cx: &mut Context<Self>) {
        if self.source == source {
            return;
        }
        self.source = source;
        self.plan = None;
        self.plan_json = None;
        cx.notify();
    }

    fn preview_plan(&mut self, cx: &mut Context<Self>) {
        self.start(Op::Plan, MigrateRequest::Plan { source: self.source }, cx);
    }

    fn apply(&mut self, cx: &mut Context<Self>) {
        let sandbox = self.sandbox_value(cx);
        if sandbox.is_empty() {
            self.last_error = Some("import_wizard.error_missing_sandbox".to_string());
            cx.notify();
            return;
        }
        self.start(
            Op::Apply,
            MigrateRequest::Apply {
                source: self.source,
                sandbox,
                force: false,
            },
            cx,
        );
    }

    fn verify(&mut self, cx: &mut Context<Self>) {
        let sandbox = self.sandbox_value(cx);
        if sandbox.is_empty() {
            self.last_error = Some("import_wizard.error_missing_sandbox".to_string());
            cx.notify();
            return;
        }
        self.start(Op::Verify, MigrateRequest::Verify { sandbox }, cx);
    }

    fn rollback(&mut self, cx: &mut Context<Self>) {
        let sandbox = self.sandbox_value(cx);
        if sandbox.is_empty() {
            self.last_error = Some("import_wizard.error_missing_sandbox".to_string());
            cx.notify();
            return;
        }
        self.start(Op::Rollback, MigrateRequest::Rollback { sandbox }, cx);
    }
}

impl AuxWindow for ImportWizardView {
    fn set_appearance_obs(&mut self, sub: Subscription) {
        self.appearance_obs = Some(sub);
    }
}

impl Render for ImportWizardView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        theme::apply_ui_scale(window, cx);
        let pal = theme::palette(cx);
        localize_placeholder(
            &self.sandbox_path,
            tr!("import_wizard.sandbox_path"),
            window,
            cx,
        );
        let sandbox_ready = !self.sandbox_value(cx).is_empty();
        let busy = self.busy;

        v_flex()
            .size_full()
            .bg(pal.page)
            .text_color(pal.text_primary)
            .track_focus(&self.focus_handle)
            .when(windows::needs_client_titlebar(window), |this| {
                this.child(windows::aux_title_bar(window_title(), cx))
            })
            .child(header(pal, busy))
            .child(
                v_flex()
                    .id("import-wizard-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .gap_4()
                    .p_6()
                    .child(source_section(
                        &self.source,
                        self.detection,
                        busy,
                        pal,
                        cx,
                    ))
                    .child(plan_section(self.plan.as_ref(), busy, pal, cx))
                    .child(sandbox_section(
                        &self.sandbox_path,
                        self.detection,
                        busy,
                        sandbox_ready,
                        pal,
                        cx,
                    ))
                    .child(result_section(
                        self.report.as_ref(),
                        self.manifest.as_ref(),
                        pal,
                    )),
            )
            .child(footer(self, busy, pal, cx))
    }
}

fn header(pal: Palette, busy: bool) -> impl IntoElement {
    h_flex()
        .flex_shrink_0()
        .w_full()
        .items_center()
        .justify_between()
        .gap_3()
        .px_6()
        .py_4()
        .border_b_1()
        .border_color(pal.border)
        .child(
            v_flex()
                .gap_1()
                .child(div().text_heading().child(tr!("import_wizard.title")))
                .child(
                    div()
                        .text_caption()
                        .text_color(pal.text_muted)
                        .child(tr!("import_wizard.subtitle")),
                ),
        )
        .when(busy, |row| {
            row.child(Spinner::new().small().color(pal.text_muted))
        })
}

fn section_card(pal: Palette) -> gpui::Div {
    v_flex()
        .w_full()
        .gap_3()
        .p_4()
        .rounded(pal.card_radius)
        .border_1()
        .border_color(pal.border)
        .bg(pal.panel)
}

fn source_button(
    id: &'static str,
    label: SharedString,
    selected: bool,
    disabled: bool,
    pal: Palette,
    cx: &mut Context<ImportWizardView>,
) -> Button {
    let _ = pal;
    control_button(id)
        .label(label)
        .disabled(disabled)
        .when(selected, |b| b.primary())
        .when(!selected, |b| b.outline())
        .on_click(cx.listener(move |view, _, _, cx| {
            let source = match id {
                "import-source-lgs" => MigrateSource::Lgs,
                _ => MigrateSource::Ghub,
            };
            view.select_source(source, cx);
        }))
}

fn source_section(
    current: &MigrateSource,
    detection: Option<Detection>,
    busy: bool,
    pal: Palette,
    cx: &mut Context<ImportWizardView>,
) -> impl IntoElement {
    let card = section_card(pal)
        .child(div().text_subheading().child(tr!("import_wizard.source_section")))
        .child(
            h_flex()
                .gap_2()
                .child(source_button(
                    "import-source-ghub",
                    tr!("import_wizard.source_ghub"),
                    *current == MigrateSource::Ghub,
                    busy,
                    pal,
                    cx,
                ))
                .child(source_button(
                    "import-source-lgs",
                    tr!("import_wizard.source_lgs"),
                    *current == MigrateSource::Lgs,
                    busy,
                    pal,
                    cx,
                )),
        );
    match detection {
        None => card.child(hint(tr!("import_wizard.detecting"), pal)),
        Some(detection) => card
            .child(source_fact(
                if detection.ghub {
                    tr!("import_wizard.detected_ghub_found")
                } else {
                    tr!("import_wizard.detected_ghub_missing")
                },
                detection.ghub,
                pal,
            ))
            .child(source_fact(
                if detection.lgs {
                    tr!("import_wizard.detected_lgs_found")
                } else {
                    tr!("import_wizard.detected_lgs_missing")
                },
                detection.lgs,
                pal,
            ))
            .when(detection.conflict, |card| {
                card.child(hint(tr!("import_wizard.detected_conflict"), pal))
            })
            .when(!detection.ghub && !detection.lgs, |card| {
                card.child(hint(tr!("import_wizard.detected_none"), pal))
            }),
    }
}

fn source_fact(label: SharedString, found: bool, pal: Palette) -> impl IntoElement {
    h_flex()
        .gap_2()
        .items_center()
        .child(
            Icon::new(if found {
                IconName::CircleCheck
            } else {
                IconName::CircleX
            })
            .size_4()
            .text_color(if found {
                pal.text_primary
            } else {
                pal.text_muted
            }),
        )
        .child(div().text_body().child(label))
}

fn plan_section(
    plan: Option<&PlanSummary>,
    busy: bool,
    pal: Palette,
    cx: &mut Context<ImportWizardView>,
) -> impl IntoElement {
    let card = section_card(pal)
        .child(
            h_flex()
                .w_full()
                .items_center()
                .justify_between()
                .gap_3()
                .child(div().text_subheading().child(tr!("import_wizard.plan_section")))
                .child(
                    control_button("import-preview-plan")
                        .outline()
                        .disabled(busy)
                        .label(tr!("import_wizard.preview_plan"))
                        .on_click(cx.listener(|view, _, _, cx| view.preview_plan(cx))),
                ),
        );
    match plan {
        None => card.child(hint(tr!("import_wizard.plan_rows_empty"), pal)),
        Some(plan) => card
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_4()
                    .child(count_fact(
                        tr!("import_wizard.plan_devices", count => plan.devices),
                        pal,
                    ))
                    .child(count_fact(
                        tr!("import_wizard.plan_profiles", count => plan.profiles),
                        pal,
                    ))
                    .child(count_fact(
                        tr!("import_wizard.plan_assignments", count => plan.assignments),
                        pal,
                    ))
                    .child(count_fact(
                        tr!("import_wizard.plan_unmapped", count => plan.unmapped),
                        pal,
                    )),
            )
            .when(plan.unmapped > 0, |card| {
                card.child(div().text_caption().text_color(pal.text_muted).child(
                    tr!("import_wizard.plan_unmapped_warning"),
                ))
            })
            .when(!plan.rows.is_empty(), |card| {
                card.child(
                    v_flex()
                        .gap_1()
                        .children(
                            plan.rows
                                .iter()
                                .map(|row| div().text_caption().text_color(pal.text_muted).child(
                                    SharedString::from(row.clone()),
                                )),
                        ),
                )
            }),
    }
}

fn count_fact(label: SharedString, _pal: Palette) -> impl IntoElement {
    div().text_body().child(label)
}

fn sandbox_section(
    sandbox_path: &Entity<InputState>,
    detection: Option<Detection>,
    busy: bool,
    sandbox_ready: bool,
    pal: Palette,
    cx: &mut Context<ImportWizardView>,
) -> impl IntoElement {
    let _ = detection;
    section_card(pal)
        .child(div().text_subheading().child(tr!("import_wizard.sandbox_section")))
        .child(
            v_flex()
                .gap_2()
                .child(control_input(sandbox_path))
                .child(hint(tr!("import_wizard.sandbox_hint"), pal)),
        )
        .child(
            h_flex()
                .gap_2()
                .child(
                    control_button("import-apply")
                        .primary()
                        .disabled(busy || !sandbox_ready)
                        .label(tr!("import_wizard.apply"))
                        .on_click(cx.listener(|view, _, _, cx| view.apply(cx))),
                )
                .child(
                    control_button("import-verify")
                        .outline()
                        .disabled(busy || !sandbox_ready)
                        .label(tr!("import_wizard.verify"))
                        .on_click(cx.listener(|view, _, _, cx| view.verify(cx))),
                )
                .child(
                    control_button("import-rollback")
                        .outline()
                        .disabled(busy || !sandbox_ready)
                        .label(tr!("import_wizard.rollback"))
                        .on_click(cx.listener(|view, _, _, cx| view.rollback(cx))),
                ),
        )
}

fn result_section(
    report: Option<&ReportSummary>,
    manifest: Option<&ManifestSummary>,
    pal: Palette,
) -> impl IntoElement {
    let card = section_card(pal).child(div().text_subheading().child(tr!("import_wizard.result_section")));
    let card = match report {
        None => card.child(hint(tr!("import_wizard.result_empty"), pal)),
        Some(report) => card.child(
            v_flex()
                .gap_1()
                .child(
                    div().text_body().child(tr!(
                        "import_wizard.report_apply",
                        written => report.written,
                        skipped => report.skipped,
                        failed => report.failed,
                    )),
                )
                .when_some(report.verify_ok, |col, ok| {
                    col.child(div().text_body().child(if ok {
                        tr!("import_wizard.report_verify_ok")
                    } else {
                        tr!("import_wizard.report_verify_failed")
                    }))
                })
                .when(report.mismatches > 0, |col| {
                    col.child(div().text_body().child(tr!(
                        "import_wizard.report_mismatches",
                        count => report.mismatches,
                    )))
                })
                .when(report.restored > 0 || report.removed > 0, |col| {
                    col.child(div().text_body().child(tr!(
                        "import_wizard.report_rollback",
                        restored => report.restored,
                        removed => report.removed,
                    )))
                }),
        ),
    };
    card.child(div().text_subheading().child(tr!("import_wizard.manifest_section")))
        .child(match manifest {
            None => hint(tr!("import_wizard.manifest_none"), pal).into_any_element(),
            Some(manifest) => v_flex()
                .gap_1()
                .child(div().text_body().child(tr!(
                    "import_wizard.manifest_status",
                    status => manifest.status.clone(),
                )))
                .child(div().text_caption().text_color(pal.text_muted).child(tr!(
                    "import_wizard.manifest_created",
                    created => manifest.created_at.clone(),
                )))
                .child(
                    div()
                        .text_caption()
                        .text_color(pal.text_muted)
                        .child(manifest.sandbox.clone()),
                )
                .children(manifest.entries.iter().map(|(id, target, sha)| {
                    div()
                        .text_caption()
                        .text_color(pal.text_muted)
                        .child(format!("{id} {target} {sha}"))
                }))
                .into_any_element(),
        })
}

fn footer(
    view: &mut ImportWizardView,
    busy: bool,
    pal: Palette,
    cx: &mut Context<ImportWizardView>,
) -> impl IntoElement {
    let status_text: SharedString = match &view.status {
        Status::Idle => tr!("import_wizard.status_idle"),
        Status::Running(op) => tr!(op.running_key()),
        Status::Finished {
            ok,
            exit_code,
            error,
            ..
        } => {
            if *ok {
                tr!("import_wizard.status_ok", code => exit_code)
            } else if let Some(error) = error {
                if error == "agent_unavailable" {
                    tr!("import_wizard.status_agent_unavailable")
                } else {
                    tr!(
                        "import_wizard.status_failed_detail",
                        code => exit_code,
                        detail => error.clone()
                    )
                }
            } else {
                tr!("import_wizard.status_failed", code => exit_code)
            }
        }
    };
    let error_text: Option<SharedString> = view.last_error.as_ref().map(|error| {
        let key = match error.as_str() {
            "agent_unavailable" => "import_wizard.status_agent_unavailable",
            "import_wizard.error_missing_sandbox" => "import_wizard.error_missing_sandbox",
            other => return SharedString::from(other),
        };
        tr!(key)
    });
    h_flex()
        .flex_shrink_0()
        .w_full()
        .items_center()
        .justify_between()
        .gap_3()
        .px_6()
        .py_4()
        .border_t_1()
        .border_color(pal.border)
        .child(
            v_flex()
                .min_w_0()
                .gap_1()
                .child(
                    div()
                        .text_caption()
                        .text_color(pal.text_muted)
                        .child(status_text),
                )
                .when_some(error_text, |col, error| {
                    col.child(
                        div()
                            .text_caption()
                            .text_color(pal.text_muted)
                            .child(error),
                    )
                }),
        )
        .child(
            control_button("import-close")
                .outline()
                .disabled(busy)
                .label(tr!("import_wizard.close"))
                .on_click(cx.listener(|_, _, window, _| window.remove_window())),
        )
}

fn hint(text: SharedString, pal: Palette) -> impl IntoElement {
    div().text_caption().text_color(pal.text_muted).child(text)
}

/// Parse the `DetectionReport` JSON into the two source flags and conflict bit.
fn parse_detection(value: &serde_json::Value) -> Detection {
    let present = |key: &str| {
        value
            .get(key)
            .and_then(|section| section.get("present"))
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false)
    };
    Detection {
        ghub: present("ghub"),
        lgs: present("lgs"),
        conflict: value
            .get("conflict_ghub_lgs")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false),
    }
}

/// Summarize either plan shape (G HUB `profiles`/`devices`/`unmapped_assignments`
/// or LGS `items[]`) for the preview card.
fn parse_plan(source: &MigrateSource, value: &serde_json::Value) -> PlanSummary {
    let mut summary = PlanSummary::default();
    match source {
        MigrateSource::Ghub => {
            summary.devices = value
                .get("devices")
                .and_then(serde_json::Value::as_array)
                .map_or(0, Vec::len);
            if let Some(profiles) = value.get("profiles").and_then(serde_json::Value::as_array) {
                summary.profiles = profiles.len();
                for profile in profiles {
                    let name = profile
                        .get("name")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("(profile)");
                    if let Some(assignments) =
                        profile.get("assignments").and_then(serde_json::Value::as_array)
                    {
                        summary.assignments += assignments.len();
                        for assignment in assignments.iter().take(20) {
                            let slot = assignment
                                .get("slot_id")
                                .and_then(serde_json::Value::as_str)
                                .unwrap_or("?");
                            let target = assignment
                                .get("gearport_control")
                                .or_else(|| assignment.get("card_id"))
                                .and_then(serde_json::Value::as_str)
                                .unwrap_or("?");
                            let confidence = assignment
                                .get("confidence")
                                .and_then(serde_json::Value::as_str)
                                .unwrap_or("");
                            if summary.rows.len() < 12 {
                                summary.rows.push(format!(
                                    "{name}: {slot} -> {target} [{confidence}]"
                                ));
                            }
                        }
                    }
                }
            }
            if let Some(unmapped) = value
                .get("unmapped_assignments")
                .and_then(serde_json::Value::as_array)
            {
                summary.unmapped = unmapped.len();
                for item in unmapped.iter().take(6) {
                    let text = item
                        .get("reason")
                        .and_then(serde_json::Value::as_str)
                        .or_else(|| item.get("slot_id").and_then(serde_json::Value::as_str))
                        .unwrap_or("unmapped");
                    if summary.rows.len() < 18 {
                        summary.rows.push(format!("UNMAPPED: {text}"));
                    }
                }
            }
        }
        MigrateSource::Lgs => {
            if let Some(items) = value.get("items").and_then(serde_json::Value::as_array) {
                summary.devices = 0;
                summary.profiles = items
                    .iter()
                    .filter(|item| {
                        item.pointer("/target/kind")
                            .and_then(serde_json::Value::as_str)
                            == Some("gearport-profile")
                    })
                    .count();
                for item in items {
                    let kind = item
                        .pointer("/target/kind")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("");
                    let target = item
                        .pointer("/target/path")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("");
                    let source_path = item
                        .pointer("/source_ref/path")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("");
                    if kind == "gearport-binding" {
                        summary.assignments += 1;
                    }
                    if target.to_ascii_lowercase().contains("unmapped") {
                        summary.unmapped += 1;
                    }
                    if summary.rows.len() < 12 {
                        summary
                            .rows
                            .push(format!("{source_path} -> {kind}:{target}"));
                    }
                }
            }
        }
    }
    summary
}

/// Parse apply / verify / rollback reports into the counts the result card
/// shows. Absent arrays mean the field does not apply to this report kind.
fn parse_report(value: &serde_json::Value) -> ReportSummary {
    let len = |key: &str| {
        value
            .get(key)
            .and_then(serde_json::Value::as_array)
            .map_or(0, Vec::len)
    };
    ReportSummary {
        written: len("written"),
        skipped: len("skipped"),
        failed: len("failed"),
        verify_ok: value
            .get("mismatches")
            .and_then(serde_json::Value::as_array)
            .map(|_| value.get("ok").and_then(serde_json::Value::as_bool).unwrap_or(false)),
        mismatches: len("mismatches"),
        restored: len("restored"),
        removed: len("removed"),
    }
}

/// Parse `.gearport/manifest.json` into the status card.
fn parse_manifest(value: &serde_json::Value) -> Option<ManifestSummary> {
    if value.get("kind").and_then(serde_json::Value::as_str)
        != Some("gearport-sandbox-rollback-manifest")
    {
        return None;
    }
    let mut entries = Vec::new();
    if let Some(list) = value.get("entries").and_then(serde_json::Value::as_array) {
        for entry in list.iter().take(16) {
            let id = entry
                .get("id")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("?")
                .to_string();
            let target = entry
                .get("target")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("?")
                .to_string();
            let sha = entry
                .get("sha256")
                .and_then(serde_json::Value::as_str)
                .map(|sha| sha.chars().take(12).collect::<String>())
                .unwrap_or_default();
            entries.push((id, target, sha));
        }
    }
    Some(ManifestSummary {
        status: value
            .get("status")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_string(),
        created_at: value
            .get("created_at")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_string(),
        sandbox: value
            .get("sandbox")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_string(),
        entries,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detection_parses_both_sources_and_conflict() {
        let value: serde_json::Value = serde_json::from_str(
            r#"{"ghub":{"present":true},"lgs":{"present":false},"conflict_ghub_lgs":false}"#,
        )
        .unwrap();
        let detection = parse_detection(&value);
        assert!(detection.ghub);
        assert!(!detection.lgs);
        assert!(!detection.conflict);
        let both: serde_json::Value = serde_json::from_str(
            r#"{"ghub":{"present":true},"lgs":{"present":true},"conflict_ghub_lgs":true}"#,
        )
        .unwrap();
        assert!(parse_detection(&both).conflict);
    }

    #[test]
    fn ghub_plan_summary_counts_devices_profiles_assignments_and_unmapped() {
        let value: serde_json::Value = serde_json::from_str(
            r#"{
                "devices":[{"modelId":"g502x-lightspeed"}],
                "profiles":[{"name":"Default","assignments":[
                    {"slot_id":"g6","gearport_control":"ButtonId::G6","confidence":"verified"},
                    {"slot_id":"g1","gearport_control":"UNMAPPED","confidence":"unmapped"}
                ]}],
                "unmapped_assignments":[{"slot_id":"g1","reason":"no button id"}]
            }"#,
        )
        .unwrap();
        let summary = parse_plan(&MigrateSource::Ghub, &value);
        assert_eq!(summary.devices, 1);
        assert_eq!(summary.profiles, 1);
        assert_eq!(summary.assignments, 2);
        assert_eq!(summary.unmapped, 1);
        assert!(summary.rows.iter().any(|row| row.contains("UNMAPPED")));
    }

    #[test]
    fn lgs_plan_summary_counts_binding_items_and_unmapped_targets() {
        let value: serde_json::Value = serde_json::from_str(
            r#"{
                "items":[
                    {"source_ref":{"kind":"lgs-xml-path","path":"p.xml"},"target":{"kind":"gearport-binding","path":"bindings/g1"},"sha256":"aa"},
                    {"source_ref":{"kind":"lgs-json-path","path":"settings.json"},"target":{"kind":"gearport-profile","path":"profiles/main"},"sha256":"bb"},
                    {"source_ref":{"kind":"lgs-xml-path","path":"p.xml"},"target":{"kind":"gearport-binding","path":"UNMAPPED/g2"},"sha256":"cc"}
                ]
            }"#,
        )
        .unwrap();
        let summary = parse_plan(&MigrateSource::Lgs, &value);
        assert_eq!(summary.profiles, 1);
        assert_eq!(summary.assignments, 2);
        assert_eq!(summary.unmapped, 1);
        assert_eq!(summary.rows.len(), 3);
    }

    #[test]
    fn manifest_requires_the_contract_kind() {
        let other: serde_json::Value = serde_json::from_str(r#"{"kind":"x"}"#).unwrap();
        assert!(parse_manifest(&other).is_none());
        let manifest: serde_json::Value = serde_json::from_str(
            r#"{
                "kind":"gearport-sandbox-rollback-manifest",
                "status":"applied","created_at":"2026-12-28T00:00:00Z","sandbox":"C:/sbx",
                "entries":[{"id":"1","target":"profiles/main/profile.json","sha256":"0123456789abcdef"}]
            }"#,
        )
        .unwrap();
        let parsed = parse_manifest(&manifest).expect("manifest parses");
        assert_eq!(parsed.status, "applied");
        assert_eq!(parsed.entries.len(), 1);
        assert_eq!(parsed.entries[0].2, "0123456789ab");
    }

    #[test]
    fn reports_map_apply_verify_and_rollback_shapes() {
        let apply: serde_json::Value = serde_json::from_str(
            r#"{"written":[{"id":"1"}],"skipped":[{"id":"2"}],"failed":[]}"#,
        )
        .unwrap();
        let report = parse_report(&apply);
        assert_eq!((report.written, report.skipped, report.failed), (1, 1, 0));
        assert!(report.verify_ok.is_none());
        let verify: serde_json::Value =
            serde_json::from_str(r#"{"ok":false,"mismatches":[{"item_id":"1"}]}"#).unwrap();
        let report = parse_report(&verify);
        assert_eq!(report.verify_ok, Some(false));
        assert_eq!(report.mismatches, 1);
        let rollback: serde_json::Value = serde_json::from_str(
            r#"{"ok":true,"restored":[{"id":"1"}],"removed":[{"id":"2"},{"id":"3"}]}"#,
        )
        .unwrap();
        let report = parse_report(&rollback);
        assert_eq!((report.restored, report.removed), (1, 2));
    }

    #[test]
    fn import_wizard_command_is_offered_to_the_agent() {
        // Compile-time proof that the wizard's command variant exists; the
        // real round-trip is exercised in agent-core tests.
        let _ = std::any::type_name::<crate::services::ipc::Command>();
        let _ = std::any::type_name::<RunMigrate>();
    }
}
