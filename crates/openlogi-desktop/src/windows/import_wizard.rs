//! Import wizard window: bring G HUB or LGS 9.04 settings into a Gearport
//! sandbox and inspect the result.
//!
//! The window is a thin IPC client (`docs/specs/ui-inspector-plan.md` §4-5).
//! Every migration step - detect, plan preview, sandboxed apply, commit into
//! the working config, verify, rollback and rollback-manifest status - runs in
//! the agent through [`openlogi_ipc::MigrateRequest`]; nothing is spawned from
//! the render path and no HID device is touched. A confirmed sandbox apply
//! chains into [`MigrateRequest::Commit`], which the agent only honors after
//! re-verifying the sandbox, so the working config is never written without
//! the owner's confirmation of the import. The preview is editable before
//! apply ([`EditPlan`]): rows can be excluded, mapped rows retargeted, the
//! summary recomputed, and the plan reset to the snapshot the agent returned.
//! Edits live in this UI model only; apply still rebuilds the plan inside the
//! agent, so nothing here writes config.

use gpui::{
    App, AppContext as _, Context, ElementId, Entity, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, Size, StatefulInteractiveElement as _,
    Styled as _, Subscription, Window, div, prelude::FluentBuilder as _, px,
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
    Commit,
    Verify,
    Rollback,
    Status,
}

impl Op {
    fn running_key(self) -> &'static str {
        match self {
            Self::Detect => "import_wizard.status_running_detect",
            Self::Plan => "import_wizard.status_running_plan",
            // The catalog has no dedicated commit line yet; the apply line is
            // the closest truthful reuse until the key exists.
            Self::Apply | Self::Commit => "import_wizard.status_running_apply",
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

/// One wizard stage in the progress strip: source detection, plan preview,
/// sandboxed apply, and result/rollback manifest.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum StepState {
    #[default]
    Pending,
    Current,
    Done,
}

/// Derive the four stage states from what the agent has answered so far.
/// `busy_op` marks the stage of an operation in flight as `Current`.
fn stage_states(
    detection: Option<&Detection>,
    plan: Option<&EditPlan>,
    busy_op: Option<Op>,
    report: Option<&ReportSummary>,
    manifest: Option<&ManifestSummary>,
) -> [StepState; 4] {
    let mut states = [StepState::Pending; 4];
    if detection.is_some() {
        states[0] = StepState::Done;
    }
    if plan.is_some() {
        states[1] = StepState::Done;
    }
    let applied = report.is_some() || manifest.is_some();
    if applied {
        states[2] = StepState::Done;
    }
    if manifest.is_some() {
        states[3] = StepState::Done;
    }
    // The in-flight operation owns the whole progress strip; when nothing
    // runs, the first unfinished stage is the one the owner is on.
    match busy_op {
        Some(op) => {
            let index = match op {
                Op::Detect => 0,
                Op::Plan => 1,
                Op::Apply | Op::Commit | Op::Verify | Op::Rollback => 2,
                Op::Status => 3,
            };
            states[index] = StepState::Current;
        }
        None => {
            if let Some(index) = states.iter().position(|state| *state == StepState::Pending) {
                states[index] = StepState::Current;
            }
        }
    }
    states
}

/// Shared label of a wizard stage, taken from the existing section titles so
/// the strip and the cards never disagree.
fn stage_label(index: usize) -> SharedString {
    match index {
        0 => tr!("import_wizard.source_section"),
        1 => tr!("import_wizard.plan_section"),
        2 => tr!("import_wizard.sandbox_section"),
        _ => tr!("import_wizard.result_section"),
    }
}

/// Contract §7 exit codes that already have a human line in the catalog:
/// `2` - no source installed (not an error), `6` - integrity mismatch.
/// Anything else falls through to the raw agent text with its exit code.
fn friendly_exit(exit_code: i32) -> Option<SharedString> {
    match exit_code {
        2 => Some(tr!("import_wizard.detected_none")),
        6 => Some(tr!("import_wizard.report_verify_failed")),
        _ => None,
    }
}

/// The status line the footer draws, with the contract exit codes first so
/// the owner never reads a raw agent string for a documented outcome.
fn status_text(status: &Status) -> SharedString {
    match status {
        Status::Idle => tr!("import_wizard.status_idle"),
        Status::Running(op) => tr!(op.running_key()),
        Status::Finished {
            ok,
            exit_code,
            error,
        } => {
            if *ok {
                return tr!("import_wizard.status_ok", code => exit_code);
            }
            if let Some(text) = friendly_exit(*exit_code) {
                return text;
            }
            match error {
                Some(error) if error == "agent_unavailable" => {
                    tr!("import_wizard.status_agent_unavailable")
                }
                Some(error) => tr!(
                    "import_wizard.status_failed_detail",
                    code => exit_code,
                    detail => error.clone()
                ),
                None => tr!("import_wizard.status_failed", code => exit_code),
            }
        }
    }
}

/// Source detection facts shown in step 1.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Detection {
    ghub: bool,
    lgs: bool,
    conflict: bool,
}

/// Planning state of one plan row.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum ItemState {
    /// Mapped to a concrete Gearport target.
    #[default]
    Mapped,
    /// Slot could not be mapped; the plan records it as it is.
    Unmapped,
}

/// One editable plan row: a G HUB slot assignment or an LGS plan item.
#[derive(Clone, Debug, PartialEq, Eq)]
struct EditItem {
    /// Stable key: G HUB `slotId`, or the LGS item id.
    key: String,
    /// Containing profile name (GHUB) or source artifact path (LGS).
    container: String,
    /// Target the plan currently carries (Gearport control or path).
    target: String,
    /// Target captured at preview time; [`EditPlan::reset`] restores it.
    original_target: String,
    /// Confidence label from the plan (`verified`, `inferred`, ...).
    confidence: String,
    state: ItemState,
    /// The plan model carries a concrete target, so the row may be retargeted.
    editable: bool,
    /// The user excluded the row from the apply set.
    excluded: bool,
}

impl EditItem {
    /// One-line label: `container: key -> target [confidence]`.
    fn label(&self) -> String {
        if self.confidence.is_empty() {
            format!("{}: {} -> {}", self.container, self.key, self.target)
        } else {
            format!(
                "{}: {} -> {} [{}]",
                self.container, self.key, self.target, self.confidence
            )
        }
    }
}

/// Live counts shown in the plan card after editing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct PlanCounts {
    mapped: usize,
    unmapped: usize,
    excluded: usize,
}

/// Editable plan state: the snapshot exactly as the agent reported it plus
/// the live edit layer. Pure data - the wizard only previews; apply rebuilds
/// the plan inside the agent from the source, so nothing here writes config.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct EditPlan {
    devices: usize,
    profiles: usize,
    items: Vec<EditItem>,
    original: Vec<EditItem>,
}

impl EditPlan {
    fn new(devices: usize, profiles: usize, items: Vec<EditItem>) -> Self {
        let original = items.clone();
        Self {
            devices,
            profiles,
            items,
            original,
        }
    }

    /// Item at `index`, when the index is in range.
    fn item(&self, index: usize) -> Option<&EditItem> {
        self.items.get(index)
    }

    /// Exclude or back in the item at `index`.
    fn toggle_excluded(&mut self, index: usize) {
        if let Some(item) = self.items.get_mut(index) {
            item.excluded = !item.excluded;
        }
    }

    /// Retarget the item at `index`. Allowed only when the plan model carries
    /// a concrete target for the row (mapped, not excluded) and the new target
    /// is not empty.
    fn set_target(&mut self, index: usize, target: &str) {
        let target = target.trim();
        if target.is_empty() {
            return;
        }
        let Some(item) = self.items.get_mut(index) else {
            return;
        };
        if item.excluded || !item.editable {
            return;
        }
        item.target = target.to_string();
    }

    /// Back to the snapshot every item was previewed with.
    fn reset(&mut self) {
        self.items = self.original.clone();
    }

    /// Live mapped/unmapped/excluded counts.
    fn counts(&self) -> PlanCounts {
        let mut counts = PlanCounts::default();
        for item in &self.items {
            if item.excluded {
                counts.excluded += 1;
            } else if item.state == ItemState::Mapped {
                counts.mapped += 1;
            } else {
                counts.unmapped += 1;
            }
        }
        counts
    }

    /// Whether any item drifted from the preview snapshot.
    fn edited(&self) -> bool {
        self.items != self.original
    }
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

/// Result of [`MigrateRequest::Commit`]: the files the agent copied into
/// the working config directory and where the replaced ones were backed up.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct CommitReport {
    target: String,
    backups: Option<String>,
    copied: usize,
}

/// Parse the agent's commit report (`gearport-migrate-commit-report`).
/// Anything else is not a commit result.
fn parse_commit_report(value: &serde_json::Value) -> Option<CommitReport> {
    if value.get("kind").and_then(serde_json::Value::as_str)
        != Some("gearport-migrate-commit-report")
    {
        return None;
    }
    Some(CommitReport {
        target: value
            .get("target")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_string(),
        backups: value
            .get("backups")
            .and_then(serde_json::Value::as_str)
            .map(str::to_string),
        copied: value
            .get("copied")
            .and_then(serde_json::Value::as_array)
            .map_or(0, Vec::len),
    })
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
    plan: Option<EditPlan>,
    /// Row whose target is being edited inline: `(item index, input)`.
    retarget: Option<(usize, Entity<InputState>)>,
    report: Option<ReportSummary>,
    manifest: Option<ManifestSummary>,
    /// Result of the working-config commit that follows a confirmed
    /// sandbox apply; reset whenever a new apply starts.
    commit_report: Option<CommitReport>,
    last_error: Option<String>,
    /// The apply request is staged and waiting for the owner's explicit
    /// confirmation; the first press of Apply never writes anything.
    confirming: bool,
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
            retarget: None,
            report: None,
            manifest: None,
            commit_report: None,
            last_error: None,
            confirming: false,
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
                view.finish(op, &response, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn finish(&mut self, op: Op, response: &MigrateResponse, cx: &mut Context<Self>) {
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
                        self.plan = Some(parse_edit_plan(self.source, value));
                    }
                } else {
                    self.plan = None;
                }
                self.retarget = None;
            }
            Op::Apply => {
                if let Some(value) = parsed.as_ref() {
                    self.report = Some(parse_report(value));
                }
                if response.ok {
                    // The confirmed sandbox apply chains into the
                    // working-config commit. The agent re-verifies the
                    // sandbox before any write, so nothing reaches the
                    // real config without the owner confirming the
                    // apply above; a failed chain shows here as an
                    // error, never as a silent write.
                    let sandbox = self.sandbox_value(cx);
                    if sandbox.is_empty() {
                        self.last_error = Some("import_wizard.error_missing_sandbox".to_string());
                    } else {
                        self.commit(&sandbox, cx);
                    }
                }
            }
            Op::Commit => {
                if response.ok {
                    self.commit_report = parsed.as_ref().and_then(parse_commit_report);
                }
                self.refresh_status(&self.sandbox_value(cx), cx);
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
        self.retarget = None;
        // A freshly picked source invalidates any staged confirmation and
        // any stale commit result.
        self.confirming = false;
        self.commit_report = None;
        cx.notify();
    }

    fn preview_plan(&mut self, cx: &mut Context<Self>) {
        self.start(
            Op::Plan,
            MigrateRequest::Plan {
                source: self.source,
            },
            cx,
        );
    }

    fn apply(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let sandbox = self.sandbox_value(cx);
        if sandbox.is_empty() {
            self.confirming = false;
            self.last_error = Some("import_wizard.error_missing_sandbox".to_string());
            cx.notify();
            return;
        }
        if !self.confirming {
            // First press only stages the request; the confirmation panel
            // below is the only path that sends `Apply` to the agent.
            self.confirming = true;
            self.last_error = None;
            cx.notify();
            return;
        }
        self.confirming = false;
        // A fresh confirmed apply retires any stale commit result.
        self.commit_report = None;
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

    fn cancel_confirm(&mut self, cx: &mut Context<Self>) {
        self.confirming = false;
        cx.notify();
    }

    /// Commit the verified sandbox into the working config directory.
    /// Only reachable after the owner confirmed a successful sandbox
    /// apply; the agent re-verifies the sandbox before writing and
    /// reports the outcome through the same [`RunMigrate`] channel.
    fn commit(&mut self, sandbox: &str, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.commit_report = None;
        self.start(
            Op::Commit,
            MigrateRequest::Commit {
                dir: sandbox.to_string(),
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

    /// Exclude or back in one plan row. Closing the inline editor when the
    /// excluded row was being retargeted keeps the UI state consistent.
    fn toggle_item(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(plan) = self.plan.as_mut() else {
            return;
        };
        plan.toggle_excluded(index);
        if self
            .retarget
            .as_ref()
            .is_some_and(|(item, _)| *item == index)
        {
            self.retarget = None;
        }
        cx.notify();
    }

    /// Open the inline target editor for one row. The plan model must allow
    /// retargeting the row (mapped, not excluded).
    fn begin_retarget(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(plan) = self.plan.as_ref() else {
            return;
        };
        let Some(item) = plan.item(index) else {
            return;
        };
        if item.excluded || !item.editable {
            return;
        }
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(tr!("import_wizard.target_placeholder"))
                .default_value(item.target.clone())
        });
        self.retarget = Some((index, input));
        cx.notify();
    }

    /// Commit the inline editor into the plan model.
    fn commit_retarget(&mut self, cx: &mut Context<Self>) {
        let Some((index, input)) = self.retarget.take() else {
            return;
        };
        let value = input.read(cx).value();
        if let Some(plan) = self.plan.as_mut() {
            plan.set_target(index, &value);
        }
        cx.notify();
    }

    /// Discard every edit and return to the preview snapshot.
    fn reset_plan(&mut self, cx: &mut Context<Self>) {
        if let Some(plan) = self.plan.as_mut() {
            plan.reset();
        }
        self.retarget = None;
        cx.notify();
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
        let busy_op = match &self.status {
            Status::Running(op) => Some(*op),
            _ => None,
        };
        let stages = stage_states(
            self.detection.as_ref(),
            self.plan.as_ref(),
            busy_op,
            self.report.as_ref(),
            self.manifest.as_ref(),
        );

        v_flex()
            .size_full()
            .bg(pal.page)
            .text_color(pal.text_primary)
            .track_focus(&self.focus_handle)
            .when(windows::needs_client_titlebar(window), |this| {
                this.child(windows::aux_title_bar(window_title(), cx))
            })
            .child(header(pal, busy))
            .child(stage_strip(&stages, pal))
            .child(
                v_flex()
                    .id("import-wizard-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .gap_4()
                    .p_6()
                    .child(source_section(&self.source, self.detection, busy, pal, cx))
                    .child(plan_section(
                        self.plan.as_ref(),
                        self.retarget.as_ref(),
                        busy,
                        pal,
                        window,
                        cx,
                    ))
                    .child(sandbox_section(
                        &self.sandbox_path,
                        busy,
                        sandbox_ready,
                        self.confirming,
                        self.plan.as_ref(),
                        pal,
                        cx,
                    ))
                    .child(result_section(
                        self.report.as_ref(),
                        self.commit_report.as_ref(),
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

/// The visible progress strip: one numbered chip per wizard stage, marking
/// done, current and pending states. Mounted between the header and the
/// scrollable body, so the owner always sees which step of the import the
/// window is on.
fn stage_strip(stages: &[StepState; 4], pal: Palette) -> impl IntoElement {
    h_flex()
        .debug_selector(|| "stage-strip".into())
        .flex_shrink_0()
        .w_full()
        .items_center()
        .flex_wrap()
        .gap_4()
        .px_6()
        .pt_3()
        .pb_1()
        .border_b_1()
        .border_color(pal.border)
        .children(stages.iter().enumerate().map(|(index, state)| {
            let done = *state == StepState::Done;
            let current = *state == StepState::Current;
            h_flex()
                .gap_2()
                .items_center()
                .text_caption()
                .text_color(if current {
                    pal.text_primary
                } else {
                    pal.text_muted
                })
                .when(done, |chip| {
                    chip.child(
                        Icon::new(IconName::CircleCheck)
                            .size_4()
                            .text_color(pal.text_primary),
                    )
                })
                .when(!done, |chip| {
                    chip.child(
                        div()
                            .size(px(18.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .border_1()
                            .border_color(if current { pal.ring } else { pal.muted })
                            .text_caption()
                            .child(format!("{}", index + 1)),
                    )
                })
                .child(div().child(stage_label(index)))
        }))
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
        .when(selected, Button::primary)
        .when(!selected, Button::outline)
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
        .child(
            div()
                .text_subheading()
                .child(tr!("import_wizard.source_section")),
        )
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
    plan: Option<&EditPlan>,
    retarget: Option<&(usize, Entity<InputState>)>,
    busy: bool,
    pal: Palette,
    window: &mut Window,
    cx: &mut Context<ImportWizardView>,
) -> impl IntoElement {
    let edited = plan.is_some_and(EditPlan::edited);
    let card = section_card(pal).child(
        h_flex()
            .w_full()
            .items_center()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .text_subheading()
                    .child(tr!("import_wizard.plan_section")),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        control_button("import-reset-plan")
                            .outline()
                            .disabled(busy || !edited)
                            .label(tr!("import_wizard.plan_reset"))
                            .on_click(cx.listener(|view, _, _, cx| view.reset_plan(cx))),
                    )
                    .child(
                        control_button("import-preview-plan")
                            .outline()
                            .disabled(busy)
                            .label(tr!("import_wizard.preview_plan"))
                            .on_click(cx.listener(|view, _, _, cx| view.preview_plan(cx))),
                    ),
            ),
    );
    let Some(plan) = plan else {
        return card.child(hint(tr!("import_wizard.plan_rows_empty"), pal));
    };
    let counts = plan.counts();
    card.child(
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
            .child(div().text_body().child(tr!(
                "import_wizard.plan_edit_counts",
                mapped => counts.mapped,
                unmapped => counts.unmapped,
                excluded => counts.excluded,
            ))),
    )
    .when(counts.unmapped > 0, |card| {
        card.child(
            div()
                .text_caption()
                .text_color(pal.text_muted)
                .child(tr!("import_wizard.plan_unmapped_warning")),
        )
    })
    .when(counts.excluded > 0, |card| {
        card.child(
            div()
                .text_caption()
                .text_color(pal.text_muted)
                .child(tr!("import_wizard.plan_excluded_hint")),
        )
    })
    .child(
        div()
            .text_caption()
            .text_color(pal.text_muted)
            .child(tr!("import_wizard.plan_edit_hint")),
    )
    .child(
        v_flex().gap_2().children(
            plan.items
                .iter()
                .enumerate()
                .map(|(index, item)| plan_row(index, item, retarget, busy, pal, window, cx)),
        ),
    )
}

/// One editable plan row: exclude/restore button, label, and the inline
/// target editor when this row is being retargeted. Returns a plain `Div` so
/// the returned element owns nothing borrowed from the render context (the
/// 2024 edition would otherwise capture every input lifetime in the opaque
/// type, which `children()` cannot accept from a repeated closure).
fn plan_row(
    index: usize,
    item: &EditItem,
    retarget: Option<&(usize, Entity<InputState>)>,
    busy: bool,
    pal: Palette,
    window: &mut Window,
    cx: &mut Context<ImportWizardView>,
) -> gpui::Div {
    let exclude_id: ElementId = (
        ElementId::from("import-wizard-item"),
        format!("exclude-{index}"),
    )
        .into();
    let retarget_id: ElementId = (
        ElementId::from("import-wizard-retarget"),
        format!("target-{index}"),
    )
        .into();
    let label = if item.excluded {
        format!(
            "{} ({})",
            item.label(),
            tr!("import_wizard.item_excluded_mark")
        )
    } else {
        item.label()
    };
    let mut row = v_flex().gap_2().child(
        h_flex()
            .w_full()
            .gap_2()
            .items_center()
            .child(
                control_button(exclude_id)
                    .outline()
                    .disabled(busy)
                    .label(if item.excluded {
                        tr!("import_wizard.item_restore")
                    } else {
                        tr!("import_wizard.item_exclude")
                    })
                    .on_click(cx.listener(move |view, _, _, cx| view.toggle_item(index, cx))),
            )
            .child(
                div()
                    .text_body()
                    .when(item.excluded, |div| div.text_color(pal.text_muted))
                    .child(SharedString::from(label)),
            )
            .when(!item.excluded && item.editable, |row| {
                row.child(
                    control_button(retarget_id)
                        .outline()
                        .disabled(busy)
                        .label(tr!("import_wizard.item_target"))
                        .on_click(cx.listener(move |view, _, window, cx| {
                            view.begin_retarget(index, window, cx);
                        })),
                )
            }),
    );
    if retarget.is_some_and(|(active, _)| *active == index)
        && let Some((_, input)) = retarget
    {
        localize_placeholder(input, tr!("import_wizard.target_placeholder"), window, cx);
        row = row.child(
            v_flex()
                .gap_2()
                .child(h_flex().w_full().child(control_input(input)))
                .child(
                    h_flex()
                        .gap_2()
                        .child(
                            control_button("import-retarget-set")
                                .primary()
                                .label(tr!("import_wizard.item_retarget_set"))
                                .on_click(cx.listener(|view, _, _, cx| view.commit_retarget(cx))),
                        )
                        .child(
                            control_button("import-retarget-cancel")
                                .outline()
                                .label(tr!("import_wizard.item_retarget_cancel"))
                                .on_click(cx.listener(|view, _, _, cx| {
                                    view.retarget = None;
                                    cx.notify();
                                })),
                        ),
                ),
        );
    }
    row
}

fn count_fact(label: SharedString, _pal: Palette) -> impl IntoElement {
    div().text_body().child(label)
}

fn sandbox_section(
    sandbox_path: &Entity<InputState>,
    busy: bool,
    sandbox_ready: bool,
    confirming: bool,
    plan: Option<&EditPlan>,
    pal: Palette,
    cx: &mut Context<ImportWizardView>,
) -> impl IntoElement {
    let mut card = section_card(pal)
        .child(
            div()
                .text_subheading()
                .child(tr!("import_wizard.sandbox_section")),
        )
        .child(
            v_flex()
                .gap_2()
                .child(control_input(sandbox_path))
                .child(hint(tr!("import_wizard.sandbox_hint"), pal)),
        );
    if confirming {
        // The owner pressed Apply; nothing is sent until they confirm here.
        let counts = plan.map(EditPlan::counts);
        card = card.child(
            v_flex()
                .debug_selector(|| "apply-confirmation".into())
                .gap_2()
                .child(hint(tr!("import_wizard.sandbox_hint"), pal))
                .when_some(counts, |col, counts| {
                    col.child(div().text_body().child(tr!(
                        "import_wizard.plan_edit_counts",
                        mapped => counts.mapped,
                        unmapped => counts.unmapped,
                        excluded => counts.excluded,
                    )))
                })
                .child(
                    h_flex()
                        .gap_2()
                        .child(
                            control_button("import-apply-confirm")
                                .primary()
                                .disabled(busy)
                                .label(tr!("import_wizard.apply"))
                                .on_click(cx.listener(|view, _, _, cx| view.apply(cx))),
                        )
                        .child(
                            control_button("import-apply-cancel")
                                .outline()
                                .disabled(busy)
                                .debug_selector(|| "import-apply-cancel".into())
                                .label(tr!("common.cancel"))
                                .on_click(cx.listener(|view, _, _, cx| view.cancel_confirm(cx))),
                        ),
                ),
        );
        return card;
    }
    card.child(
        h_flex()
            .gap_2()
            .child(
                control_button("import-apply")
                    .primary()
                    .disabled(busy || !sandbox_ready)
                    .debug_selector(|| "import-apply".into())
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
    commit: Option<&CommitReport>,
    manifest: Option<&ManifestSummary>,
    pal: Palette,
) -> impl IntoElement {
    let card = section_card(pal).child(
        div()
            .text_subheading()
            .child(tr!("import_wizard.result_section")),
    );
    let card = match report {
        None => card.child(hint(tr!("import_wizard.result_empty"), pal)),
        Some(report) => card.child(
            v_flex()
                .gap_1()
                .child(div().text_body().child(tr!(
                    "import_wizard.report_apply",
                    written => report.written,
                    skipped => report.skipped,
                    failed => report.failed,
                )))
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
    let card = match commit {
        None => card,
        Some(commit) => card.child(
            v_flex()
                .debug_selector(|| "commit-report".into())
                .gap_1()
                .child(div().text_body().child(tr!(
                    "import_wizard.report_apply",
                    written => commit.copied,
                    skipped => 0,
                    failed => 0,
                )))
                .child(
                    div()
                        .text_caption()
                        .text_color(pal.text_muted)
                        .child(commit.target.clone()),
                )
                .when_some(commit.backups.clone(), |col, backups| {
                    col.child(
                        div()
                            .text_caption()
                            .text_color(pal.text_muted)
                            .child(backups),
                    )
                }),
        ),
    };
    card.child(
        div()
            .text_subheading()
            .child(tr!("import_wizard.manifest_section")),
    )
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

/// The footer error line for a stored `last_error` (w8-2).
///
/// The value is either the short agent-error name an agent response carries
/// or a full `import_wizard.*` key the wizard writes itself; both translate.
/// Anything else is shown as it arrived.
fn error_line(error: &str) -> SharedString {
    let key = match error {
        "agent_unavailable" | "import_wizard.status_agent_unavailable" => {
            "import_wizard.status_agent_unavailable"
        }
        "import_wizard.error_missing_sandbox" => "import_wizard.error_missing_sandbox",
        other => return SharedString::from(other),
    };
    tr!(key)
}

fn footer(
    view: &ImportWizardView,
    busy: bool,
    pal: Palette,
    cx: &mut Context<ImportWizardView>,
) -> impl IntoElement {
    let status_line: SharedString = status_text(&view.status);
    let error_text: Option<SharedString> = view.last_error.as_ref().map(|error| error_line(error));
    let can_rollback = view.report.is_some() || view.manifest.is_some();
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
                        .child(status_line),
                )
                .when_some(error_text, |col, error| {
                    col.child(div().text_caption().text_color(pal.text_muted).child(error))
                }),
        )
        .when(can_rollback, |row| {
            row.child(
                control_button("import-rollback-footer")
                    .outline()
                    .disabled(busy)
                    .debug_selector(|| "import-rollback-footer".into())
                    .label(tr!("import_wizard.rollback"))
                    .on_click(cx.listener(|view: &mut ImportWizardView, _, _, cx| {
                        let sandbox = view.sandbox_value(cx);
                        if sandbox.is_empty() {
                            view.last_error =
                                Some("import_wizard.error_missing_sandbox".to_string());
                            cx.notify();
                            return;
                        }
                        view.start(Op::Rollback, MigrateRequest::Rollback { sandbox }, cx);
                    })),
            )
        })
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

/// Contract §3 `target.kind` values a wizard row may retarget. Anything else
/// (including an unmapped slot) is not editable from the plan model.
const TARGET_RETARGET_KINDS: [&str; 6] = [
    "gearport-profile",
    "gearport-dpi",
    "gearport-macro",
    "gearport-backlight",
    "gearport-autostart",
    "gearport-binding",
];

/// First present string among the keys, in order.
fn first_str(value: &serde_json::Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| {
        value
            .get(*key)
            .and_then(serde_json::Value::as_str)
            .map(str::to_string)
    })
}

/// Build the editable model from either plan shape (G HUB
/// `profiles[].assignments[]` or LGS `items[]`). A slot is `Mapped` only
/// when the plan carries a concrete target for it; the same rows feed
/// `EditPlan`'s live counts.
fn parse_edit_plan(source: MigrateSource, value: &serde_json::Value) -> EditPlan {
    let mut devices = 0;
    let mut profiles = 0;
    let mut items: Vec<EditItem> = Vec::new();
    match source {
        MigrateSource::Ghub => {
            devices = value
                .get("devices")
                .and_then(serde_json::Value::as_array)
                .map_or(0, Vec::len);
            if let Some(list) = value.get("profiles").and_then(serde_json::Value::as_array) {
                profiles = list.len();
                for profile in list {
                    let name = profile
                        .get("name")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("(profile)")
                        .to_string();
                    let Some(assignments) = profile
                        .get("assignments")
                        .and_then(serde_json::Value::as_array)
                    else {
                        continue;
                    };
                    for assignment in assignments {
                        let slot = first_str(assignment, &["slot_id", "slotId"])
                            .unwrap_or_else(|| "?".into());
                        let target =
                            first_str(assignment, &["gearport_control", "card_id", "cardId"])
                                .unwrap_or_default();
                        let confidence = assignment
                            .get("confidence")
                            .and_then(serde_json::Value::as_str)
                            .unwrap_or("")
                            .to_string();
                        let mapped = !target.is_empty()
                            && !target.eq_ignore_ascii_case("UNMAPPED")
                            && !confidence.eq_ignore_ascii_case("unmapped");
                        items.push(EditItem {
                            key: slot,
                            container: name.clone(),
                            target: target.clone(),
                            original_target: target,
                            confidence,
                            state: if mapped {
                                ItemState::Mapped
                            } else {
                                ItemState::Unmapped
                            },
                            editable: mapped,
                            excluded: false,
                        });
                    }
                }
            }
        }
        MigrateSource::Lgs => {
            if let Some(list) = value.get("items").and_then(serde_json::Value::as_array) {
                for item in list {
                    let key = item
                        .get("id")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("?")
                        .to_string();
                    let container = item
                        .pointer("/source_ref/path")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let kind = item
                        .pointer("/target/kind")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("");
                    let target = item
                        .pointer("/target/path")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let mapped = !target.is_empty()
                        && !target.to_ascii_lowercase().contains("unmapped")
                        && TARGET_RETARGET_KINDS.contains(&kind);
                    items.push(EditItem {
                        key: key.clone(),
                        container,
                        target: target.clone(),
                        original_target: target,
                        confidence: kind.to_string(),
                        state: if mapped {
                            ItemState::Mapped
                        } else {
                            ItemState::Unmapped
                        },
                        editable: mapped,
                        excluded: false,
                    });
                }
            }
        }
    }
    EditPlan::new(devices, profiles, items)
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
            .map(|_| {
                value
                    .get("ok")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false)
            }),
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
                .map_or(String::new(), |sha| {
                    sha.chars().take(12).collect::<String>()
                });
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

    fn test_item(key: &str, target: &str, confidence: &str, mapped: bool) -> EditItem {
        EditItem {
            key: key.to_string(),
            container: "Default".to_string(),
            target: target.to_string(),
            original_target: target.to_string(),
            confidence: confidence.to_string(),
            state: if mapped {
                ItemState::Mapped
            } else {
                ItemState::Unmapped
            },
            editable: mapped,
            excluded: false,
        }
    }

    fn test_plan() -> EditPlan {
        EditPlan::new(
            1,
            1,
            vec![
                test_item("g6", "ButtonId::G6", "verified", true),
                test_item("g1", "UNMAPPED", "unmapped", false),
            ],
        )
    }

    #[test]
    fn edit_plan_parses_ghub_assignments_with_mapped_and_unmapped_states() {
        let value: serde_json::Value = serde_json::from_str(
            r#"{
                "devices":[{"modelId":"g502x-lightspeed"}],
                "profiles":[{"name":"Default","assignments":[
                    {"slotId":"g6","gearport_control":"ButtonId::G6","confidence":"verified"},
                    {"slotId":"g1","cardId":"UNMAPPED","confidence":"unmapped"}
                ]}]
            }"#,
        )
        .unwrap();
        let plan = parse_edit_plan(MigrateSource::Ghub, &value);
        assert_eq!(plan.devices, 1);
        assert_eq!(plan.profiles, 1);
        assert_eq!(plan.items.len(), 2);
        assert_eq!(plan.items[0].state, ItemState::Mapped);
        assert!(plan.items[0].editable);
        assert_eq!(plan.items[0].key, "g6");
        assert_eq!(plan.items[0].container, "Default");
        assert_eq!(plan.items[1].state, ItemState::Unmapped);
        assert!(!plan.items[1].editable);
        assert_eq!(
            plan.items[0].label(),
            "Default: g6 -> ButtonId::G6 [verified]"
        );
        let counts = plan.counts();
        assert_eq!((counts.mapped, counts.unmapped, counts.excluded), (1, 1, 0));
    }

    #[test]
    fn edit_plan_parses_lgs_items_and_gates_editing_on_contract_kinds() {
        let value: serde_json::Value = serde_json::from_str(
            r#"{
                "items":[
                    {"id":"b1","source_ref":{"kind":"lgs-xml-path","path":"p.xml"},"target":{"kind":"gearport-binding","path":"bindings/g1"}},
                    {"id":"p1","source_ref":{"kind":"lgs-json-path","path":"settings.json"},"target":{"kind":"gearport-profile","path":"profiles/main"}},
                    {"id":"u1","source_ref":{"kind":"lgs-xml-path","path":"p.xml"},"target":{"kind":"gearport-binding","path":"UNMAPPED/g2"}}
                ]
            }"#,
        )
        .unwrap();
        let plan = parse_edit_plan(MigrateSource::Lgs, &value);
        assert_eq!(plan.items.len(), 3);
        assert_eq!(plan.items[0].state, ItemState::Mapped);
        assert!(plan.items[0].editable);
        assert_eq!(plan.items[1].state, ItemState::Mapped);
        assert_eq!(plan.items[2].state, ItemState::Unmapped);
        assert!(!plan.items[2].editable);
        assert_eq!(plan.items[0].container, "p.xml");
        let counts = plan.counts();
        assert_eq!((counts.mapped, counts.unmapped, counts.excluded), (2, 1, 0));
    }

    #[test]
    fn excluding_rows_moves_them_out_of_mapped_and_unmapped() {
        let mut plan = test_plan();
        assert!(!plan.edited());
        plan.toggle_excluded(0);
        assert!(plan.items[0].excluded);
        assert!(!plan.items[1].excluded);
        assert!(plan.edited());
        let counts = plan.counts();
        assert_eq!((counts.mapped, counts.unmapped, counts.excluded), (0, 1, 1));
        plan.toggle_excluded(0);
        assert!(!plan.items[0].excluded);
        assert!(!plan.edited());
        let counts = plan.counts();
        assert_eq!((counts.mapped, counts.unmapped, counts.excluded), (1, 1, 0));
    }

    #[test]
    fn set_target_edits_only_unexcluded_mapped_rows() {
        let mut plan = test_plan();
        plan.set_target(0, "ButtonId::MB4");
        assert_eq!(plan.items[0].target, "ButtonId::MB4");
        assert!(plan.edited());
        plan.set_target(0, "   ");
        assert_eq!(plan.items[0].target, "ButtonId::MB4");
        plan.set_target(1, "ButtonId::G1");
        assert_eq!(plan.items[1].target, "UNMAPPED");
        plan.toggle_excluded(0);
        plan.set_target(0, "ButtonId::G6");
        assert_eq!(plan.items[0].target, "ButtonId::MB4");
        plan.set_target(9, "ButtonId::X");
        assert_eq!(plan.items.len(), 2);
    }

    #[test]
    fn reset_restores_original_targets_and_exclusions() {
        let mut plan = test_plan();
        plan.set_target(0, "ButtonId::MB4");
        plan.toggle_excluded(1);
        assert!(plan.edited());
        assert_eq!(plan.items[0].target, "ButtonId::MB4");
        plan.reset();
        assert!(!plan.edited());
        assert_eq!(plan.items[0].target, "ButtonId::G6");
        assert_eq!(plan.items[0].state, ItemState::Mapped);
        assert!(!plan.items[0].excluded);
        assert!(!plan.items[1].excluded);
        assert_eq!(plan.items[1].target, "UNMAPPED");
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
        let apply: serde_json::Value =
            serde_json::from_str(r#"{"written":[{"id":"1"}],"skipped":[{"id":"2"}],"failed":[]}"#)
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

    /// The footer translates every stored wizard error, including the full
    /// key `start()` writes when the agent is unavailable, and shows
    /// unknown text unchanged (w8-2).
    #[test]
    fn footer_error_line_translates_the_stored_keys() {
        use crate::services::i18n::LOCALE_LOCK;
        let _locale = LOCALE_LOCK.lock().unwrap();
        rust_i18n::set_locale("en");
        assert_eq!(
            error_line("agent_unavailable"),
            tr!("import_wizard.status_agent_unavailable")
        );
        assert_eq!(
            error_line("import_wizard.status_agent_unavailable"),
            tr!("import_wizard.status_agent_unavailable")
        );
        assert_eq!(
            error_line("import_wizard.error_missing_sandbox"),
            tr!("import_wizard.error_missing_sandbox")
        );
        // Unknown text stays as it arrived.
        assert_eq!(error_line("some detail"), SharedString::from("some detail"));
    }

    /// The progress strip marks every answered stage as `Done` and the first
    /// open one as `Current`; an in-flight operation always owns the stage it
    /// is running.
    #[test]
    fn stage_states_mark_done_current_and_busy_stages() {
        // Nothing answered yet: the first stage is current.
        assert_eq!(
            stage_states(None, None, None, None, None),
            [StepState::Current, StepState::Pending, StepState::Pending, StepState::Pending]
        );
        let detection = Detection {
            ghub: true,
            ..Detection::default()
        };
        let plan = test_plan();
        let report = ReportSummary::default();
        let manifest = ManifestSummary::default();
        assert_eq!(
            stage_states(Some(&detection), None, None, None, None),
            [StepState::Done, StepState::Current, StepState::Pending, StepState::Pending]
        );
        assert_eq!(
            stage_states(Some(&detection), Some(&plan), None, None, None),
            [StepState::Done, StepState::Done, StepState::Current, StepState::Pending]
        );
        assert_eq!(
            stage_states(Some(&detection), Some(&plan), None, Some(&report), None),
            [StepState::Done, StepState::Done, StepState::Done, StepState::Current]
        );
        assert_eq!(
            stage_states(Some(&detection), Some(&plan), None, Some(&report), Some(&manifest)),
            [StepState::Done, StepState::Done, StepState::Done, StepState::Done]
        );
        // An operation in flight owns the strip: only its stage is current.
        assert_eq!(
            stage_states(None, None, Some(Op::Apply), None, None),
            [StepState::Pending, StepState::Pending, StepState::Current, StepState::Pending]
        );
        // The commit belongs to the sandbox stage, like the apply itself.
        assert_eq!(
            stage_states(None, None, Some(Op::Commit), None, None),
            [StepState::Pending, StepState::Pending, StepState::Current, StepState::Pending]
        );
    }

    /// The commit report parser accepts only the agent's commit shape and
    /// reads the target, backup directory and copied file count.
    #[test]
    fn commit_report_parses_only_the_contract_shape() {
        let wrong: serde_json::Value = serde_json::from_str(r#"{"kind":"x"}"#).unwrap();
        assert!(parse_commit_report(&wrong).is_none());
        let right: serde_json::Value = serde_json::from_str(
            r#"{"kind":"gearport-migrate-commit-report","ok":true,"sandbox":"C:/sbx","target":"C:/cfg","backups":"C:/b","copied":["a","b"]}"#,
        )
        .unwrap();
        let report = parse_commit_report(&right).expect("commit report parses");
        assert_eq!(report.target, "C:/cfg");
        assert_eq!(report.backups.as_deref(), Some("C:/b"));
        assert_eq!(report.copied, 2);
        let no_backups: serde_json::Value = serde_json::from_str(
            r#"{"kind":"gearport-migrate-commit-report","ok":true,"target":"C:/cfg","backups":null,"copied":[]}"#,
        )
        .unwrap();
        let report = parse_commit_report(&no_backups).expect("without backups parses");
        assert_eq!(report.backups, None);
        assert_eq!(report.copied, 0);
    }

    /// A successful, confirmed sandbox apply must chain into
    /// `MigrateRequest::Commit` for the same sandbox; a failed apply must
    /// not write towards the working config at all.
    #[gpui::test]
    fn a_successful_sandbox_apply_chains_into_the_working_config_commit(
        cx: &mut gpui::TestAppContext,
    ) {
        use crate::services::assets::AssetResolver;
        use crate::services::i18n::LOCALE_LOCK;
        use crate::services::ipc::Command;
        use crate::state::{AppState, Sources};

        let _locale = LOCALE_LOCK.lock().unwrap();
        rust_i18n::set_locale("en");
        cx.update(gpui_kit::init);
        let (commands, mut receiver) = tokio::sync::mpsc::unbounded_channel();
        cx.update(|cx| {
            let resolver = AssetResolver::new();
            let state = cx.new(|_| {
                AppState::new(Sources::in_memory(
                    openlogi_core::config::Config::ephemeral(),
                    &resolver,
                    commands,
                ))
            });
            AppState::set_global(state, cx);
        });
        let (view, cx) = cx.add_window_view(ImportWizardView::new);
        view.update(cx, |view, _| {
            view.busy = false;
            view.confirming = false;
        });
        // Drain the constructor's detect probe so only the chain shows up.
        while receiver.try_recv().is_ok() {}
        let response = MigrateResponse {
            ok: true,
            exit_code: 0,
            json: String::new(),
            error: None,
        };
        view.update(cx, |view, cx| view.finish(Op::Apply, &response, cx));
        let mut commits = Vec::new();
        while let Ok(command) = receiver.try_recv() {
            if let Command::RunMigrate(run) = command
                && let MigrateRequest::Commit { dir } = run.request
            {
                commits.push(dir);
            }
        }
        assert_eq!(
            commits.len(),
            1,
            "the confirmed sandbox apply chains exactly one commit"
        );
        assert!(
            !commits[0].is_empty(),
            "the commit carries the sandbox directory"
        );
        view.update(cx, |view, _| {
            assert!(
                matches!(view.status, Status::Running(Op::Commit)),
                "the status line shows the commit is in flight"
            );
        });
    }

    /// A failed sandbox apply never chains into the working config: the
    /// commit request is only sent for a successful apply.
    #[gpui::test]
    fn a_failed_sandbox_apply_does_not_touch_the_working_config(cx: &mut gpui::TestAppContext) {
        use crate::services::assets::AssetResolver;
        use crate::services::i18n::LOCALE_LOCK;
        use crate::services::ipc::Command;
        use crate::state::{AppState, Sources};

        let _locale = LOCALE_LOCK.lock().unwrap();
        rust_i18n::set_locale("en");
        cx.update(gpui_kit::init);
        let (commands, mut receiver) = tokio::sync::mpsc::unbounded_channel();
        cx.update(|cx| {
            let resolver = AssetResolver::new();
            let state = cx.new(|_| {
                AppState::new(Sources::in_memory(
                    openlogi_core::config::Config::ephemeral(),
                    &resolver,
                    commands,
                ))
            });
            AppState::set_global(state, cx);
        });
        let (view, cx) = cx.add_window_view(ImportWizardView::new);
        view.update(cx, |view, _| {
            view.busy = false;
            view.confirming = false;
        });
        while receiver.try_recv().is_ok() {}
        let response = MigrateResponse {
            ok: false,
            exit_code: 5,
            json: String::new(),
            error: Some("apply failed".to_string()),
        };
        view.update(cx, |view, cx| view.finish(Op::Apply, &response, cx));
        while let Ok(command) = receiver.try_recv() {
            assert!(
                !matches!(command, Command::RunMigrate(run)
                    if matches!(run.request, MigrateRequest::Commit { .. })),
                "a failed apply must never send a commit"
            );
        }
    }

    /// Contract exit codes `2` and `6` render through the existing catalog
    /// strings; anything else keeps its raw agent detail, so the owner never
    /// reads an opaque error for a documented outcome.
    #[test]
    fn status_text_prefers_human_lines_for_contract_exit_codes() {
        use crate::services::i18n::LOCALE_LOCK;
        let _locale = LOCALE_LOCK.lock().unwrap();
        rust_i18n::set_locale("en");
        let ok = Status::Finished {
            ok: true,
            exit_code: 0,
            error: None,
        };
        assert_eq!(status_text(&ok), tr!("import_wizard.status_ok", code => 0));
        let no_source = Status::Finished {
            ok: false,
            exit_code: 2,
            error: Some("no ghub settings.db".to_string()),
        };
        assert_eq!(status_text(&no_source), tr!("import_wizard.detected_none"));
        let mismatch = Status::Finished {
            ok: false,
            exit_code: 6,
            error: Some("mismatch: profile.json".to_string()),
        };
        assert_eq!(status_text(&mismatch), tr!("import_wizard.report_verify_failed"));
        let unknown = Status::Finished {
            ok: false,
            exit_code: 3,
            error: Some("weird failure".to_string()),
        };
        assert_eq!(
            status_text(&unknown),
            tr!("import_wizard.status_failed_detail", code => 3, detail => "weird failure")
        );
        let no_detail = Status::Finished {
            ok: false,
            exit_code: 5,
            error: None,
        };
        assert_eq!(status_text(&no_detail), tr!("import_wizard.status_failed", code => 5));
        assert_eq!(
            status_text(&Status::Running(Op::Apply)),
            tr!("import_wizard.status_running_apply")
        );
        assert_eq!(status_text(&Status::Idle), tr!("import_wizard.status_idle"));
    }

    /// The first press of `Apply` must never write: it only stages an
    /// explicit confirmation panel, and `Cancel` steps back out of it.
    #[gpui::test]
    fn the_wizard_stages_an_explicit_confirmation_before_apply(cx: &mut gpui::TestAppContext) {
        use crate::services::assets::AssetResolver;
        use crate::services::i18n::LOCALE_LOCK;
        use crate::state::{AppState, Sources};
        use gpui::{AppContext as _, Modifiers};

        let _locale = LOCALE_LOCK.lock().unwrap();
        rust_i18n::set_locale("en");
        cx.update(gpui_kit::init);
        cx.update(|cx| {
            let (commands, _receiver) = tokio::sync::mpsc::unbounded_channel();
            let resolver = AssetResolver::new();
            let state = cx.new(|_| {
                AppState::new(Sources::in_memory(
                    openlogi_core::config::Config::ephemeral(),
                    &resolver,
                    commands,
                ))
            });
            AppState::set_global(state, cx);
        });
        let (view, cx) = cx.add_window_view(ImportWizardView::new);
        // The constructor probes the agent; in this harness nothing answers,
        // so take ownership back before simulating user presses.
        view.update(cx, |view, _| {
            view.busy = false;
            view.confirming = false;
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(
            cx.debug_bounds("stage-strip").is_some(),
            "the wizard shows its stages"
        );
        let apply = cx
            .debug_bounds("import-apply")
            .expect("the plain apply button starts the flow");
        assert!(
            cx.debug_bounds("apply-confirmation").is_none(),
            "nothing is confirmed before the owner presses apply"
        );
        cx.simulate_click(apply.center(), Modifiers::none());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(
            cx.debug_bounds("apply-confirmation").is_some(),
            "the first apply press stages a confirmation instead of writing"
        );
        assert!(
            cx.debug_bounds("import-apply").is_none(),
            "the untouched apply button is gone while the confirmation is up"
        );
        let cancel = cx
            .debug_bounds("import-apply-cancel")
            .expect("the confirmation invites cancel");
        cx.simulate_click(cancel.center(), Modifiers::none());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(
            cx.debug_bounds("apply-confirmation").is_none(),
            "cancel steps out of the confirmation"
        );
        assert!(
            cx.debug_bounds("import-apply").is_some(),
            "the plain apply button returns after cancel"
        );
    }

    /// Once a sandbox report exists, rollback lives in the footer next to
    /// `Close`, so the owner can undo without hunting through cards.
    #[gpui::test]
    fn the_footer_offers_rollback_once_a_report_exists(cx: &mut gpui::TestAppContext) {
        use crate::services::assets::AssetResolver;
        use crate::services::i18n::LOCALE_LOCK;
        use crate::state::{AppState, Sources};

        let _locale = LOCALE_LOCK.lock().unwrap();
        rust_i18n::set_locale("en");
        cx.update(gpui_kit::init);
        cx.update(|cx| {
            let (commands, _receiver) = tokio::sync::mpsc::unbounded_channel();
            let resolver = AssetResolver::new();
            let state = cx.new(|_| {
                AppState::new(Sources::in_memory(
                    openlogi_core::config::Config::ephemeral(),
                    &resolver,
                    commands,
                ))
            });
            AppState::set_global(state, cx);
        });
        let (view, cx) = cx.add_window_view(ImportWizardView::new);
        view.update(cx, |view, _| {
            view.busy = false;
            view.report = Some(ReportSummary {
                written: 1,
                ..ReportSummary::default()
            });
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(
            cx.debug_bounds("import-rollback-footer").is_some(),
            "the main path offers rollback once the sandbox wrote anything"
        );
        view.update(cx, |view, _| {
            view.report = None;
            view.manifest = None;
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(
            cx.debug_bounds("import-rollback-footer").is_none(),
            "with nothing written there is nothing to roll back"
        );
    }
}
