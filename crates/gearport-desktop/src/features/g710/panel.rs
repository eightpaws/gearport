//! G710+ settings panel: a Logitech-style keyboard page over the agent's
//! `run_g710`.
//!
//! The G710+ answers no HID++ request: its configuration lives in vendor
//! reports on the keyboard's second USB interface, which only the agent
//! opens (`gearport-legacy`). Every reading and write here is therefore one
//! [`G710Request`] sent through [`crate::services::ipc::RunG710`] and one
//! [`G710Response`] parsed back with [`G710Report::parse`]. Writes carry
//! their own `confirm`: the agent refuses any write whose `confirm` is
//! `false`, and this panel's writes confirm up front.
//!
//! # Layout
//!
//! The page is shaped like the vendor software it stands in for:
//!
//! - a **profile bar** on top — M1/M2/M3 layer buttons (each sends the
//!   confirmed [`G710Request::Profile`] write that latches the layer and
//!   switches the displayed table) beside the MR button, which flips LED bit
//!   `0x08` exactly like the former M-R LED toggle did;
//! - the **left column**: the bundled keyboard photo ([`gearport_assets`]'s
//!   `g710-legacy` artwork, materialized through the ordinary asset cache)
//!   above the G1..G6 list — one clickable row per G key showing its current
//!   target;
//! - the **right column**: the Commands panel — the full audited target
//!   catalog (`state::g710::GKEY_TARGETS`, mirrored from
//!   `gearport-legacy`'s `gkey_commands`) as grouped, scrollable rows:
//!   function keys, letters, digits, then editing and navigation. Click a
//!   G key, then click a command, and the assignment lands in the *active
//!   layer's* table; Apply latches that whole table through feature 9
//!   ([`G710Request::Remap`]). Consumer-page (media) codes stay out: no
//!   capture shows feature 9 accepting them, and the agent refuses every
//!   usage outside its own catalog.
//! - below, full width: the maintenance controls the keyboard needs —
//!   Refresh/Backup/Rollback, the write-on-release brightness slider (0x00..=0x0F),
//!   Game Mode — then the honest limit notes and the last agent answer.
//!
//! The profile bar carries the layer semantics: pressing M-k writes the
//! layer (which lights its LED on the keyboard itself), the button highlights
//! follow the reported LED nibble, and MR keeps the `0x08` toggle. The raw
//! LED-nibble toggles (`M1`, `M2`, `M3`, `M-R`) stay below the brightness
//! slider: they flip individual bits of the nibble rather than write a
//! profile layer, so the two control groups keep one meaning each.
//!
//! Per-layer tables live in this panel: three `[usize; GKEY_COUNT]` target
//! selections plus the active layer index. Persistence across restarts is the
//! config-settings owner's job; this panel owns the editing session.

use std::fmt::Write as _;
use std::ops::Range;
use std::path::PathBuf;
use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement, Render,
    SharedString, Styled as _, Window, div, px,
};
use gpui_kit::component::{
    Icon, IconName, button::ButtonVariants as _, h_flex, scroll::ScrollableElement as _, slider::Slider,
    v_flex,
};
use gearport_core::config::G710Profiles;
use gearport_ipc::{G710CommandError, G710Request, G710Response};
use tokio::sync::oneshot;

use crate::services::assets::{ScaledImage, user_cache_root};
use crate::services::ipc::RunG710;
use crate::state::AppState;
use crate::state::g710::{
    DEFAULT_GKEY_SELECTION, DIGIT_GROUP, FUNCTION_KEY_GROUP, G710Issue, G710Report, GKEY_COUNT,
    GKEY_TARGET_COUNT, LETTER_GROUP, NAVIGATION_GROUP, issue_of, remap_target_label, remap_usages,
    tables_from_profiles, usages_from_layer,
};
use crate::ui::commit_slider::{CommitSlider, SliderRange};
use crate::ui::components::control_button;
use crate::ui::theme::{self, SelectableStyle as _, Typography as _};

/// The backlight nibble boundary, as one step of the slider.
const MAX_BRIGHTNESS: u8 = 0x0f;
/// The brightness a fresh panel rests on.
const DEFAULT_BRIGHTNESS: u8 = 8;
/// The hardware profile layers M1..M3, each holding its own G-key table.
const LAYER_COUNT: usize = 3;
/// Height of the keyboard-photo stage, in logical pixels.
const PHOTO_H: f32 = 190.0;
/// Width of the Commands column, in logical pixels.
const COMMANDS_W: f32 = 320.0;
/// Height of the scrollable Commands list, in logical pixels: tall enough
/// to show the whole F1..F12 function-key group without scrolling (twelve
/// 30 px rows plus gaps), short enough that the letters, digits, and
/// navigation groups beyond it scroll - the catalog runs to
/// [`GKEY_TARGET_COUNT`] rows, far past one screenful - while the Apply
/// button stays put below the stage.
const COMMANDS_LIST_H: f32 = 480.0;

/// Why a request could not be dispatched at all.
#[derive(Clone, Debug, PartialEq)]
pub enum G710SendError {
    /// No agent answers the IPC channel, or the channel dropped the request.
    NoAgent,
}

/// The G710+ settings panel: the profile bar, the keyboard visual with the
/// G-key list, the Commands panel, the maintenance controls, and the latest
/// agent report under them.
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
    /// One target-selection table per hardware layer M1..M3: per-G-key
    /// indices into the audited command catalog
    /// ([`crate::state::g710::GKEY_TARGETS`]).
    layer_tables: [[usize; GKEY_COUNT]; LAYER_COUNT],
    /// Which layer's table the panel displays and Apply latches (0 = M1).
    active_layer: usize,
    /// The G key awaiting a command pick (`G1..G6` index), if any.
    selected_gkey: Option<usize>,
    /// The materialized bundled keyboard photo, when the asset wrote down.
    keyboard_photo: Option<PathBuf>,
}

impl Default for G710Panel {
    fn default() -> Self {
        Self {
            last_response: None,
            led_bits: 0x0f,
            game_mode: false,
            brightness: DEFAULT_BRIGHTNESS,
            slider: None,
            layer_tables: [DEFAULT_GKEY_SELECTION; LAYER_COUNT],
            active_layer: 0,
            selected_gkey: None,
            keyboard_photo: None,
        }
    }
}

impl G710Panel {
    /// A fresh panel: no answer recorded yet, every layer resting on the
    /// factory G1..G6 -> F1..F6 table.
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
        let layer_tables = AppState::try_read(cx)
            .and_then(AppState::g710_saved_profiles)
            .map_or([DEFAULT_GKEY_SELECTION; LAYER_COUNT], |profiles| {
                tables_from_profiles(&profiles)
            });
        Self {
            keyboard_photo: bundled_keyboard_photo(),
            slider: Some(slider),
            layer_tables,
            ..Self::default()
        }
    }

    /// Write the current per-layer tables back to configuration through the
    /// shared state. Display state only: reaches `config.toml`, never the
    /// keyboard.
    fn persist_tables(&self, cx: &mut Context<Self>) {
        let profiles = G710Profiles {
            m1: Some(usages_from_layer(&self.layer_tables[0])),
            m2: Some(usages_from_layer(&self.layer_tables[1])),
            m3: Some(usages_from_layer(&self.layer_tables[2])),
        };
        AppState::update(cx, |state, _| state.commit_g710_profiles(profiles));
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
    /// device's own state synced for the controls around it. A report whose
    /// LED nibble lights exactly one M bit names the active layer, so the
    /// profile bar follows the keyboard's own state.
    fn finish(&mut self, response: &G710Response) {
        self.last_response = Some(response.clone());
        if response.ok
            && let Some(report) = G710Report::parse(&response.json)
        {
            if let Some(leds) = report.leds.as_deref() {
                let bit = u8::from_str_radix(leds.trim_start_matches("0x"), 16).ok();
                if let Some(bit) = bit {
                    self.led_bits = (bit >> 4) & 0x0f;
                    let m_mask = self.led_bits & 0x07;
                    if m_mask.is_power_of_two() {
                        self.active_layer =
                            (m_mask.trailing_zeros() as usize).min(LAYER_COUNT - 1);
                    }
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

    /// Mark G key `gkey` as the one awaiting a command pick.
    fn select_gkey(&mut self, gkey: usize) {
        self.selected_gkey = Some(gkey.min(GKEY_COUNT - 1));
    }

    /// Assign the catalog target `target` (an index into
    /// [`GKEY_TARGETS`]) to the selected G key of the active layer's table.
    /// Without a selected G key the pick goes nowhere — the Commands hint
    /// says to select one first.
    fn assign_selected(&mut self, target: usize) {
        if let Some(gkey) = self.selected_gkey {
            self.layer_tables[self.active_layer][gkey] = target.min(GKEY_TARGET_COUNT - 1);
        }
    }

    /// The usage list Apply sends: the active layer's table, one entry per
    /// G key in G1.. order.
    fn apply_usages(&self) -> Vec<u16> {
        remap_usages(&self.layer_tables[self.active_layer])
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

    /// The profile bar: the layer label, one button per hardware layer M1..M3
    /// (highlighting the active one), and the MR button that flips LED bit
    /// `0x08`.
    fn profile_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut bar = h_flex()
            .gap_2()
            .items_center()
            .child(
                div()
                    .debug_selector(|| "g710-profile-bar".to_string())
                    .text_subheading()
                    .child(tr!("g710.profiles")),
            )
            .child(div().flex_1());
        // The keyboard carries exactly three M-layers (`LAYER_COUNT`);
        // the render test pins the two together.
        for layer in 1u8..=3u8 {
            bar = bar.child(self.layer_button(layer, cx));
        }
        bar.child(self.mr_button(cx))
    }

    /// One M-layer button: selecting the layer switches the displayed table
    /// and sends the confirmed [`G710Request::Profile`] write that latches
    /// it; the active layer carries the accent fill.
    fn layer_button(&self, layer: u8, cx: &mut Context<Self>) -> impl IntoElement + use <> {
        let id = format!("g710-layer-{layer}");
        let selector = id.clone();
        let active = self.active_layer + 1 == layer as usize;
        let label = match layer {
            1 => tr!("g710.layer_m1"),
            2 => tr!("g710.layer_m2"),
            _ => tr!("g710.layer_m3"),
        };
        control_button(id)
            .debug_selector(move || selector.clone())
            .label(label)
            .selected_fill(active)
            .on_click(cx.listener(move |panel, _, _, cx| {
                panel.active_layer = (layer - 1) as usize;
                let _ = G710Panel::send(
                    G710Request::Profile { layer, confirm: true },
                    cx,
                );
                cx.notify();
            }))
    }

    /// The LED-bit toggles: one button per M-LED bit (`M1` = 0x01, `M2` =
    /// 0x02, `M3` = 0x04, `M-R` = 0x08), each flipping its bit in the nibble
    /// and sending the whole nibble. Kept beside the profile bar because they
    /// drive the raw LED nibble, not the profile-layer write.
    fn led_bits_row(&self, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .gap_1()
            .items_center()
            .child(self.led_bit_button("g710-m1", "M1", 0x01, cx))
            .child(self.led_bit_button("g710-m2", "M2", 0x02, cx))
            .child(self.led_bit_button("g710-m3", "M3", 0x04, cx))
            .child(self.led_bit_button("g710-m-r", "M-R", 0x08, cx))
    }

    /// One M-LED bit: press it to flip the bit in the nibble and send it.
    fn led_bit_button(&self, id: &'static str, name: &'static str, bit: u8, cx: &mut Context<Self>) -> impl IntoElement {
        let label = format!(
            "{} {}",
            name,
            if self.led_bits & bit != 0 { tr!("g710.led_on") } else { tr!("g710.led_off") }
        );
        control_button(id)
            .debug_selector(move || id.to_string())
            .label(label)
            .on_click(cx.listener(move |panel, _, _, cx| {
                panel.led_bits ^= bit;
                let _ = Self::send(G710Request::Leds { bits: panel.led_bits & 0x0f, confirm: true }, cx);
                cx.notify();
            }))
    }

    /// The MR button: flip LED bit `0x08` in the nibble and send it, the
    /// behaviour the former M-R LED toggle carried.
    fn mr_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let lit = self.led_bits & 0x08 != 0;
        control_button("g710-layer-mr")
            .debug_selector(|| "g710-layer-mr".to_string())
            .label(tr!("g710.layer_mr"))
            .selected_fill(lit)
            .on_click(cx.listener(|panel, _, _, cx| {
                panel.led_bits ^= 0x08;
                let _ = G710Panel::send(
                    G710Request::Leds {
                        bits: panel.led_bits & 0x0f,
                        confirm: true,
                    },
                    cx,
                );
                cx.notify();
            }))
    }

    /// The keyboard photo stage: the bundled `g710-legacy` artwork fitted to
    /// the column, or a neutral glyph when the asset could not be written.
    fn keyboard_visual(&self) -> AnyElement {
        let stage = div()
            .debug_selector(|| "g710-keyboard-view".to_string())
            .w_full()
            .h(px(PHOTO_H))
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_center();
        match &self.keyboard_photo {
            Some(path) => stage
                .child(ScaledImage::fill_stage(path.clone()))
                .into_any_element(),
            None => stage
                .child(Icon::new(IconName::Cpu).size_8())
                .into_any_element(),
        }
    }

    /// The G-key list: one clickable row per G key showing its current
    /// target on the active layer; the selected row carries the accent fill.
    /// Built eagerly: the row builder hands the window context to each click
    /// listener, and a closure over it would fight `FnMut`'s escape rules
    /// under edition 2024's RPIT capture.
    fn gkey_list(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut rows = Vec::with_capacity(GKEY_COUNT);
        for index in 0..GKEY_COUNT {
            rows.push(self.gkey_row(index, cx));
        }
        v_flex()
            .debug_selector(|| "g710-gkeys-list".to_string())
            .gap_1()
            .children(rows)
    }

    /// One G-key row: `G<n>` and its assigned target, clickable to pick the
    /// key before choosing a command.
    fn gkey_row(&self, index: usize, cx: &mut Context<Self>) -> impl IntoElement + use <> {
        let id = format!("g710-gkey-{}", index + 1);
        let selector = id.clone();
        let selected = self.selected_gkey == Some(index);
        let target = remap_target_label(self.layer_tables[self.active_layer][index]);
        control_button(id)
            .debug_selector(move || selector.clone())
            .w_full()
            .label(SharedString::from(format!("G{} · {target}", index + 1)))
            .selected_fill(selected)
            .on_click(cx.listener(move |panel, _, _, cx| {
                panel.select_gkey(index);
                cx.notify();
            }))
    }

    /// The Commands panel: the header, the pick-a-G-key hint, and the
    /// scrollable target catalog grouped into function keys, letters,
    /// digits, then editing and navigation. A row matching the selected
    /// G key's current assignment carries the accent fill; clicking a row
    /// assigns it to the selected G key of the active layer.
    fn commands_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = theme::palette(cx);
        // The four catalog groups, in display order, each behind its own
        // stable selector so tests and tooling can address them.
        let groups: [(&'static str, Range<usize>); 4] = [
            ("g710-cmds-function", FUNCTION_KEY_GROUP.clone()),
            ("g710-cmds-letters", LETTER_GROUP.clone()),
            ("g710-cmds-digits", DIGIT_GROUP.clone()),
            ("g710-cmds-navigation", NAVIGATION_GROUP.clone()),
        ];
        let mut list = v_flex().gap_2();
        for (index, (selector, range)) in groups.into_iter().enumerate() {
            if index > 0 {
                // A hairline between groups keeps the seams readable
                // without spending a translation on group captions.
                list = list.child(div().w_full().h(px(1.)).bg(pal.border));
            }
            // Each group is its own element so every group keeps one
            // stable selector; stacking selectors on one element would
            // let the last group win.
            let mut group = v_flex()
                .gap_2()
                .debug_selector(move || selector.to_string());
            for target in range {
                group = group.child(self.command_row(target, cx));
            }
            list = list.child(group);
        }
        v_flex()
            .gap_2()
            .child(
                div()
                    .debug_selector(|| "g710-commands".to_string())
                    .text_subheading()
                    .child(tr!("g710.commands")),
            )
            .child(
                div()
                    .debug_selector(|| "g710-commands-hint".to_string())
                    .text_caption()
                    .text_color(theme::palette(cx).text_muted)
                    .child(tr!("g710.select_key")),
            )
            .child(
                div()
                    .debug_selector(|| "g710-commands-list".to_string())
                    .h(px(COMMANDS_LIST_H))
                    .overflow_y_scrollbar()
                    .id("g710-commands-scroll")
                    .child(list),
            )
            .child(Self::gkey_apply_button(cx))
    }

    /// One command row: the catalog target's hardware key name (`F1`, `A`,
    /// `1`, `Page Up`, …); clicking assigns it. The id is the target's
    /// 1-based catalog index, stable across layers.
    fn command_row(&self, target: usize, cx: &mut Context<Self>) -> impl IntoElement + use <> {
        let id = format!("g710-cmd-{}", target + 1);
        let selector = id.clone();
        let highlighted = self.selected_gkey.is_some_and(|gkey| {
            self.layer_tables[self.active_layer][gkey] == target
        });
        control_button(id)
            .debug_selector(move || selector.clone())
            .w_full()
            .label(remap_target_label(target))
            .selected_fill(highlighted)
            .on_click(cx.listener(move |panel, _, _, cx| {
                panel.assign_selected(target);
                panel.persist_tables(cx);
                cx.notify();
            }))
    }

    /// The Apply button: sends the active layer's per-G-key targets as one
    /// confirmed [`G710Request::Remap`]. The usage list is built inside the
    /// click handler from the live tables, never captured at render time.
    fn gkey_apply_button(cx: &mut Context<Self>) -> impl IntoElement {
        control_button("g710-gkey-apply")
            .debug_selector(|| "g710-gkey-apply".to_string())
            .label(tr!("g710.apply_bindings"))
            .primary()
            .on_click(cx.listener(move |panel, _, _, cx| {
                let _ = Self::send(
                    G710Request::Remap {
                        usages: panel.apply_usages(),
                        confirm: true,
                    },
                    cx,
                );
                panel.persist_tables(cx);
            }))
    }
}

impl Render for G710Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = theme::palette(cx);
        v_flex()
            .w_full()
            .gap_3()
            // The profile bar: M1/M2/M3 layer writes beside the MR LED toggle.
            .child(self.profile_bar(cx))
            // Two columns: the keyboard visual with the G-key list on the
            // left, the Commands panel on the right.
            .child(
                h_flex()
                    .gap_4()
                    .items_start()
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_2()
                            .child(div().text_subheading().child(tr!("g710.keyboard_view")))
                            .child(self.keyboard_visual())
                            .child(self.gkey_list(cx))
                            .child(
                                div()
                                    .debug_selector(|| "g710-hardware-note".to_string())
                                    .text_caption()
                                    .text_color(pal.text_muted)
                                    .child(tr!("g710.hardware_note")),
                            ),
                    )
                    .child(div().w(px(COMMANDS_W)).child(self.commands_panel(cx))),
            )
            // Maintenance row: Status, Backup (the snapshot read), and
            // Rollback (rewrite the pre-state the agent recorded before its
            // last write), plus Game Mode.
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
                    ))
                    .child(self.game_mode_button(cx)),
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
            // Raw LED-nibble toggles: the profile bar writes layers, these
            // flip individual bits of the reported nibble.
            .child(self.led_bits_row(cx))
            // Honest limits of what Gearport does for this keyboard today.
            .child(limit_notes(cx))
            // The last answer.
            .child(div().text_body().child(SharedString::from(self.status_text())))
    }
}

/// Materialize the bundled `g710-legacy` keyboard artwork into the user asset
/// cache — the same one-shot write the device inventory performs — so the
/// panel renders the photo through the ordinary scaled-image path. `None`
/// when the write fails; the panel then shows the neutral glyph.
fn bundled_keyboard_photo() -> Option<PathBuf> {
    let art = gearport_assets::bundled::find_by_driver_id(
        gearport_device_registry::g710::G710_DRIVER_ID,
    )?;
    gearport_assets::bundled::materialize(art, &user_cache_root().join("bundled")).ok()
}

/// The game-mode control: press it to flip the state and send it.
impl G710Panel {
    fn game_mode_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let request = G710Request::GameMode { on: !self.game_mode, confirm: true };
        let label = if self.game_mode { tr!("g710.game_mode_off") } else { tr!("g710.game_mode_on") };
        send_button("g710-game-mode", label, request, cx)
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
    use crate::state::g710::GKEY_TARGETS;
    use crate::state::{AppState, Sources};
    use gearport_core::config::Config;
    use gpui::{AppContext as _, Modifiers, TestAppContext};

    /// Stand up the panel in a test window with the global AppState wired to
    /// a fresh agent channel, then hand the visual-test context and the
    /// receiving end to `run`. The window lives only as long as this call,
    /// so every interaction happens inside `run`.
    fn with_panel(
        cx: &mut TestAppContext,
        run: impl FnOnce(&mut gpui::VisualTestContext, &mut tokio::sync::mpsc::UnboundedReceiver<Command>),
    ) {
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
        // Drop anything the state setup queued so the first request seen is
        // the one under test.
        while receiver.try_recv().is_ok() {}
        run(cx, &mut receiver);
    }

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

    /// The LED nibble syncs from the agent's report, and a nibble lighting
    /// exactly one M bit names the active layer the profile bar highlights.
    #[test]
    fn led_report_syncs_the_nibble_and_the_active_layer() {
        let mut panel = G710Panel::default();
        panel.finish(&G710Response {
            ok: true,
            json: r#"{"kind":"gearport-g710-status","leds":"80"}"#.to_string(),
            error: None,
        });
        assert_eq!(panel.led_bits, 0x08, "high nibble 8 is the M-R bit");
        assert_eq!(panel.active_layer, 0, "no M bit lit leaves M1 displayed");

        panel.finish(&G710Response {
            ok: true,
            json: r#"{"leds":"40"}"#.to_string(),
            error: None,
        });
        assert_eq!(panel.led_bits, 0x04, "M3 is bit 0x04");
        assert_eq!(panel.active_layer, 2, "the lit M bit names the active layer");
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

    /// Every selector the page promises renders: the profile-bar layer
    /// buttons and MR, the keyboard stage, the six G-key rows, the command
    /// catalog behind its scroll stage and four group sections, Apply, the
    /// maintenance buttons, and the notes.
    #[gpui::test]
    fn the_redesigned_page_renders_every_selector(cx: &mut TestAppContext) {
        let _locale = crate::services::i18n::LOCALE_LOCK.lock().unwrap();
        with_panel(cx, |cx, _receiver| {
            // Literal `&'static str`s: `debug_bounds` takes one, and the
            // counts come from the catalog constants. The first twelve
            // command rows keep their historical ids (`g710-cmd-1..12`).
            const EXPECTED: &[&str] = &[
                "g710-profile-bar",
                "g710-layer-1",
                "g710-layer-2",
                "g710-layer-3",
                "g710-layer-mr",
                "g710-keyboard-view",
                "g710-gkeys-list",
                "g710-commands",
                "g710-commands-hint",
                "g710-commands-list",
                "g710-cmds-function",
                "g710-cmds-letters",
                "g710-cmds-digits",
                "g710-cmds-navigation",
                "g710-gkey-apply",
                "g710-status",
                "g710-backup",
                "g710-rollback",
                "g710-game-mode",
                "g710-m1",
                "g710-m2",
                "g710-m3",
                "g710-m-r",
                "g710-hardware-note",
                "g710-onboard-note",
                "g710-gkeys-note",
                "g710-winlock-note",
                "g710-gkey-1",
                "g710-gkey-2",
                "g710-gkey-3",
                "g710-gkey-4",
                "g710-gkey-5",
                "g710-gkey-6",
                "g710-cmd-1",
                "g710-cmd-2",
                "g710-cmd-3",
                "g710-cmd-4",
                "g710-cmd-5",
                "g710-cmd-6",
                "g710-cmd-7",
                "g710-cmd-8",
                "g710-cmd-9",
                "g710-cmd-10",
                "g710-cmd-11",
                "g710-cmd-12",
            ];
            assert_eq!(GKEY_COUNT, 6, "the G-key list covers six rows");
            assert_eq!(
                GKEY_TARGET_COUNT, 61,
                "the command catalog covers F1..F12, A-Z, 1-0, and the 13 editing/navigation keys"
            );
            // The profile bar hard-codes its three layer buttons; pin the
            // constant they mirror.
            assert_eq!(LAYER_COUNT, 3, "the profile bar offers three M-layers");
            for selector in EXPECTED {
                assert!(
                    cx.debug_bounds(selector).is_some(),
                    "{selector} must render"
                );
            }
            // The catalog's tail rows render inside the scroll stage too:
            // "A", "Z", "0", and the last navigation key "Up". Literal
            // ids because `debug_bounds` takes one.
            for id in ["g710-cmd-13", "g710-cmd-38", "g710-cmd-48", "g710-cmd-61"] {
                assert!(
                    cx.debug_bounds(id).is_some(),
                    "{id} (catalog tail row) must render"
                );
            }
        });
    }

    /// Pressing a layer button puts exactly one confirmed `Profile` write
    /// for that layer on the agent channel, and switches the displayed
    /// table: a later Apply latches the newly selected layer.
    #[gpui::test]
    fn layer_buttons_send_profile_and_switch_the_table(cx: &mut TestAppContext) {
        let _locale = crate::services::i18n::LOCALE_LOCK.lock().unwrap();
        with_panel(cx, |cx, receiver| {
            let layer = cx.debug_bounds("g710-layer-2").expect("M2 button rendered");
            cx.simulate_click(layer.center(), Modifiers::default());
            let sent = receiver
                .try_recv()
                .expect("the M2 press reaches the agent channel");
            match sent {
                Command::RunG710(request) => assert_eq!(
                    request.request,
                    G710Request::Profile { layer: 2, confirm: true },
                    "the M2 button writes layer 2 with confirmation"
                ),
                _ => panic!("the M2 press must dispatch a RunG710 command"),
            }

            // Assign G1 -> F12 on the now-active layer 2, then Apply.
            let gkey = cx.debug_bounds("g710-gkey-1").expect("G1 row rendered");
            cx.simulate_click(gkey.center(), Modifiers::default());
            let command = cx.debug_bounds("g710-cmd-12").expect("F12 row rendered");
            cx.simulate_click(command.center(), Modifiers::default());
            let apply = cx
                .debug_bounds("g710-gkey-apply")
                .expect("Apply button rendered");
            cx.simulate_click(apply.center(), Modifiers::default());
            let sent = receiver
                .try_recv()
                .expect("the Apply press reaches the agent channel");
            match sent {
                Command::RunG710(request) => assert_eq!(
                    request.request,
                    G710Request::Remap {
                        usages: vec![0x45, 0x3b, 0x3c, 0x3d, 0x3e, 0x3f],
                        confirm: true,
                    },
                    "Apply latches layer 2 with the G1 -> F12 assignment"
                ),
                _ => panic!("the Apply press must dispatch a RunG710 command"),
            }
        });
    }

    /// The MR button flips LED bit `0x08` and sends the whole nibble: from
    /// the fresh all-lit rest state the first press writes `0x07`.
    #[gpui::test]
    fn mr_button_toggles_led_bit_eight(cx: &mut TestAppContext) {
        let _locale = crate::services::i18n::LOCALE_LOCK.lock().unwrap();
        with_panel(cx, |cx, receiver| {
            let mr = cx.debug_bounds("g710-layer-mr").expect("MR button rendered");
            cx.simulate_click(mr.center(), Modifiers::default());
            let sent = receiver
                .try_recv()
                .expect("the MR press reaches the agent channel");
            match sent {
                Command::RunG710(request) => assert_eq!(
                    request.request,
                    G710Request::Leds { bits: 0x07, confirm: true },
                    "MR flips bit 0x08 out of the 0x0f nibble"
                ),
                _ => panic!("the MR press must dispatch a RunG710 command"),
            }
        });
    }

    /// Selecting a G key and picking a command assigns that target on the
    /// active layer, and Apply carries it: G3 -> F7 here, everything else
    /// at the factory default.
    #[gpui::test]
    fn selecting_a_gkey_then_a_command_changes_what_apply_sends(cx: &mut TestAppContext) {
        let _locale = crate::services::i18n::LOCALE_LOCK.lock().unwrap();
        with_panel(cx, |cx, receiver| {
            let gkey = cx.debug_bounds("g710-gkey-3").expect("G3 row rendered");
            cx.simulate_click(gkey.center(), Modifiers::default());
            let command = cx.debug_bounds("g710-cmd-7").expect("F7 row rendered");
            cx.simulate_click(command.center(), Modifiers::default());
            assert!(
                receiver.try_recv().is_err(),
                "an assignment must not reach the agent channel by itself"
            );

            let apply = cx
                .debug_bounds("g710-gkey-apply")
                .expect("Apply button rendered");
            cx.simulate_click(apply.center(), Modifiers::default());
            let sent = receiver
                .try_recv()
                .expect("the Apply press reaches the agent channel");
            match sent {
                Command::RunG710(request) => assert_eq!(
                    request.request,
                    G710Request::Remap {
                        usages: vec![0x3a, 0x3b, 0x40, 0x3d, 0x3e, 0x3f],
                        confirm: true,
                    },
                    "Apply carries G3 -> F7 (0x40) with the rest at the factory default"
                ),
                _ => panic!("the Apply press must dispatch a RunG710 command"),
            }
        });
    }

    /// A command picked without a G key selected goes nowhere: Apply still
    /// sends the untouched table.
    #[test]
    fn assigning_without_a_selected_gkey_changes_nothing() {
        let mut panel = G710Panel::default();
        panel.assign_selected(11);
        assert_eq!(panel.apply_usages()[0], 0x3a, "the factory table survives");
    }

    /// The catalog beyond F1..F12 is reachable through the scroll stage:
    /// scrolling the command list brings the letters group into view, and
    /// clicking "A" assigns its keyboard-page usage like any other row.
    #[gpui::test]
    fn scrolling_the_catalog_reaches_and_assigns_a_letter(cx: &mut TestAppContext) {
        use gpui::{ScrollDelta, ScrollEvent, point};
        let _locale = crate::services::i18n::LOCALE_LOCK.lock().unwrap();
        with_panel(cx, |cx, receiver| {
            // Select G1, then scroll the list far enough that row 13 ("A",
            // twelve rows past the function keys) sits inside the stage.
            let gkey = cx.debug_bounds("g710-gkey-1").expect("G1 row rendered");
            cx.simulate_click(gkey.center(), Modifiers::default());
            let list = cx
                .debug_bounds("g710-commands-list")
                .expect("command list rendered");
            cx.simulate_event(ScrollEvent {
                position: list.origin + point(px(20.), px(20.)),
                delta: ScrollDelta::Pixels(point(px(0.), px(-400.))),
                ..Default::default()
            });
            cx.update(|window, cx| window.draw(cx).clear(cx));

            let letter = cx
                .debug_bounds("g710-cmd-13")
                .expect("letter A row rendered");
            assert!(
                list.contains(&letter.origin) || list.contains(&letter.bottom_right()),
                "after scrolling, A must be inside the list stage: {letter:?} vs {list:?}"
            );
            cx.simulate_click(letter.center(), Modifiers::default());
            assert!(
                receiver.try_recv().is_err(),
                "an assignment must not reach the agent channel by itself"
            );

            let apply = cx
                .debug_bounds("g710-gkey-apply")
                .expect("Apply button rendered");
            cx.simulate_click(apply.center(), Modifiers::default());
            let sent = receiver
                .try_recv()
                .expect("the Apply press reaches the agent channel");
            match sent {
                Command::RunG710(request) => assert_eq!(
                    request.request,
                    G710Request::Remap {
                        usages: vec![0x04, 0x3b, 0x3c, 0x3d, 0x3e, 0x3f],
                        confirm: true,
                    },
                    "Apply carries G1 -> A (0x04) with the rest at the factory default"
                ),
                _ => panic!("the Apply press must dispatch a RunG710 command"),
            }
        });
    }

    /// Targets from every catalog group land on their exact keyboard-page
    /// usages: a letter, a digit, and an editing/navigation key beyond the
    /// function-key window all ride Apply unchanged.
    #[test]
    fn assigning_targets_from_every_group_carries_their_usages() {
        // One representative per group past F1..F12: "A" (letters head),
        // "1" (digits head), "Page Up" (navigation middle).
        let cases: [(usize, u16, &str); 3] = [
            (LETTER_GROUP.start, 0x0004, "A"),
            (DIGIT_GROUP.start, 0x001e, "1"),
            (NAVIGATION_GROUP.start + 5, 0x004b, "Page Up"),
        ];
        for (index, usage, label) in cases {
            let mut panel = G710Panel::default();
            panel.select_gkey(0);
            panel.assign_selected(index);
            assert_eq!(
                panel.apply_usages()[0], usage,
                "{label} must carry usage 0x{usage:04x}"
            );
            assert_eq!(remap_target_label(index), label);
        }
    }

    /// Every catalog row is assignable: selecting G2 and picking each of
    /// the 61 targets writes that target's own usage into the table, with
    /// the other five G keys untouched at the factory default.
    #[test]
    fn every_catalog_row_assigns_its_own_usage() {
        for (target, entry) in GKEY_TARGETS.iter().enumerate() {
            let mut panel = G710Panel::default();
            panel.select_gkey(1);
            panel.assign_selected(target);
            let usages = panel.apply_usages();
            assert_eq!(usages[1], entry.usage, "{} must land on G2", entry.label);
            assert_eq!(
                usages,
                vec![0x3a, entry.usage, 0x3c, 0x3d, 0x3e, 0x3f],
                "only G2 changes for {}",
                entry.label
            );
        }
    }

    /// Each layer keeps its own table: an assignment on M1 is invisible on
    /// M2, and coming back restores it.
    #[test]
    fn layer_tables_are_independent() {
        let mut panel = G710Panel::default();
        panel.select_gkey(0);
        panel.assign_selected(11);
        assert_eq!(panel.layer_tables[0][0], 11);

        panel.active_layer = 1;
        assert_eq!(
            panel.apply_usages(),
            vec![0x3a, 0x3b, 0x3c, 0x3d, 0x3e, 0x3f],
            "M2 still shows the factory table"
        );
        panel.select_gkey(1);
        panel.assign_selected(5);
        assert_eq!(panel.layer_tables[1][1], 5);

        panel.active_layer = 0;
        assert_eq!(panel.apply_usages()[0], 0x45, "M1 kept the F12 assignment");
    }

    /// The fresh panel's Apply payload is the documented factory table:
    /// G1..G6 -> F1..F6, usages `0x3a..0x3f`.
    #[test]
    fn the_default_apply_payload_is_the_factory_table() {
        let panel = G710Panel::default();
        assert_eq!(panel.apply_usages(), vec![0x3a, 0x3b, 0x3c, 0x3d, 0x3e, 0x3f]);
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
        with_panel(cx, |cx, receiver| {
            assert!(
                cx.debug_bounds("g710-rollback").is_some(),
                "the Rollback button must render next to Backup"
            );
            assert!(
                cx.debug_bounds("g710-backup").is_some(),
                "the Backup button stays"
            );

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
                _ => panic!("the Rollback press must dispatch a RunG710 command"),
            }
        });
    }
}