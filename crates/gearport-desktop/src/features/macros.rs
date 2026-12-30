//! The Macros screen: the library list, the selected macro's steps, the simple
//! create form (key + delay), repeat edits, replay requests and deletion.
//!
//! The library lives in [`AppState`]; this entity owns only the form inputs
//! and the last validation message. Replay is a recorded request — the agent
//! owns the input hook, so the GUI never types keys itself.

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement, IntoElement,
    ParentElement, Render, SharedString, Styled, Subscription, Window, div,
    prelude::FluentBuilder as _, px,
};
use gpui_kit::component::{
    Disableable as _, Icon, IconName, Selectable as _, button::ButtonVariants as _, h_flex,
    input::InputState, v_flex,
};
use gearport_core::macros::{MAX_REPEAT, Macro, MacroError, MacroStep};

use crate::state::{AppState, StateEvent, parse_delay_ms, parse_key_usage, parse_repeat};
use crate::ui::components::{
    MenuRow, PanelCard, control_button, control_input, localize_placeholder,
};
use crate::ui::section::section_label;
use crate::ui::status::status_line;
use crate::ui::theme::{self, Palette, Typography as _};

/// The Macros screen body.
pub struct MacrosPanel {
    name_input: Entity<InputState>,
    key_input: Entity<InputState>,
    delay_input: Entity<InputState>,
    repeat_input: Entity<InputState>,
    /// Why the last create attempt was refused; cleared on the next success.
    error: Option<SharedString>,
    #[expect(dead_code, reason = "held to keep the AppState subscription alive")]
    state_obs: Subscription,
}

impl MacrosPanel {
    /// Build the panel and its form inputs.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let name_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(tr!("macros.name_placeholder")));
        let key_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(tr!("macros.key_placeholder")));
        let delay_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(tr!("macros.delay_placeholder")));
        let repeat_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(tr!("macros.repeat_placeholder")));
        let state_obs =
            AppState::repaint_on(cx, |event| matches!(event, StateEvent::MacrosChanged));
        Self {
            name_input,
            key_input,
            delay_input,
            repeat_input,
            error: None,
            state_obs,
        }
    }
}

impl Render for MacrosPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = theme::palette(cx);
        self.sync_placeholders(window, cx);

        let (macros, selected, selected_id, replay_requests, last_replayed) =
            AppState::try_read(cx).map_or_else(
                || (Vec::new(), None, None, 0, None),
                |state| {
                    (
                        state.macros().iter().cloned().collect::<Vec<_>>(),
                        state.selected_macro().cloned(),
                        state.selected_macro_id(),
                        state.macro_replay_requests(),
                        state.last_replayed_macro(),
                    )
                },
            );
        let last_replayed_name = last_replayed
            .and_then(|id| macros.iter().find(|macro_| macro_.id == id))
            .map(|macro_| macro_.name.clone());

        let library = macros
            .iter()
            .map(|macro_| macro_row(macro_, selected_id == Some(macro_.id), pal))
            .collect::<Vec<_>>();

        v_flex()
            .debug_selector(|| "macros-panel".into())
            .w_full()
            .gap_4()
            .child(
                v_flex()
                    .gap_1()
                    .child(div().text_heading().child(tr!("macros.title")))
                    .child(
                        div()
                            .text_caption()
                            .text_color(pal.text_muted)
                            .child(tr!("macros.subtitle")),
                    ),
            )
            .child(self.create_card(pal, cx))
            .when_some(self.error.clone(), |panel, error| {
                panel.child(status_line(error, pal))
            })
            .child(
                h_flex()
                    .w_full()
                    .items_start()
                    .gap_4()
                    .flex_wrap()
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w(px(240.))
                            .gap_2()
                            .child(section_label(tr!("macros.library"), pal))
                            .when(library.is_empty(), |list| {
                                list.child(
                                    div()
                                        .debug_selector(|| "macros-empty".into())
                                        .text_body()
                                        .text_color(pal.text_muted)
                                        .child(tr!("macros.empty")),
                                )
                            })
                            .children(library),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w(px(240.))
                            .gap_2()
                            .child(section_label(tr!("macros.steps"), pal))
                            .when_some(selected, |detail, macro_| {
                                detail.child(macro_detail(
                                    &macro_,
                                    replay_requests,
                                    last_replayed_name.as_deref(),
                                    pal,
                                ))
                            })
                            .when(selected_id.is_none(), |detail| {
                                detail.child(
                                    div()
                                        .text_body()
                                        .text_color(pal.text_muted)
                                        .child(tr!("macros.select_hint")),
                                )
                            }),
                    ),
            )
    }
}

impl MacrosPanel {
    /// Keep the form placeholders in the live locale.
    fn sync_placeholders(&self, window: &mut Window, cx: &mut App) {
        localize_placeholder(&self.name_input, tr!("macros.name_placeholder"), window, cx);
        localize_placeholder(&self.key_input, tr!("macros.key_placeholder"), window, cx);
        localize_placeholder(
            &self.delay_input,
            tr!("macros.delay_placeholder"),
            window,
            cx,
        );
        localize_placeholder(
            &self.repeat_input,
            tr!("macros.repeat_placeholder"),
            window,
            cx,
        );
    }

    /// The "New macro" card: name, key, delay, repeat, and the create button.
    fn create_card(&self, pal: Palette, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.entity();
        let name_input = self.name_input.clone();
        let key_input = self.key_input.clone();
        let delay_input = self.delay_input.clone();
        let repeat_input = self.repeat_input.clone();
        let field = |input: &Entity<InputState>, width: f32| {
            div()
                .w(px(width))
                .flex_shrink_0()
                .child(control_input(input).cleanable(true))
        };
        PanelCard::new(
            tr!("macros.new_macro"),
            Icon::new(IconName::Plus),
            v_flex()
                .gap_3()
                .w_full()
                .child(
                    h_flex()
                        .w_full()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(field(&self.name_input, 180.))
                        .child(field(&self.key_input, 140.))
                        .child(field(&self.delay_input, 120.))
                        .child(field(&self.repeat_input, 100.))
                        .child(
                            control_button("macro-create")
                                .primary()
                                .icon(IconName::Plus)
                                .label(tr!("macros.create"))
                                .debug_selector(|| "macro-create".into())
                                .on_click(move |_, window, cx| {
                                    let name = name_input.read(cx).value().to_string();
                                    let key = key_input.read(cx).value().to_string();
                                    let delay = delay_input.read(cx).value().to_string();
                                    let repeat = repeat_input.read(cx).value().to_string();
                                    let result = submit_new_macro(cx, &name, &key, &delay, &repeat);
                                    if result.is_ok() {
                                        for input in
                                            [&name_input, &key_input, &delay_input, &repeat_input]
                                        {
                                            input.update(cx, |state, cx| {
                                                state.set_value("", window, cx);
                                            });
                                        }
                                    }
                                    view.update(cx, |this, cx| {
                                        this.error = result.err();
                                        cx.notify();
                                    });
                                }),
                        ),
                )
                .child(
                    div()
                        .text_caption()
                        .text_color(pal.text_muted)
                        .child(tr!("macros.form_hint")),
                ),
        )
        .into_any_element()
    }
}

/// One selectable library row.
fn macro_row(macro_: &Macro, selected: bool, pal: Palette) -> AnyElement {
    let id = macro_.id;
    let summary = format!(
        "{} · {}",
        tr!("macros.step_count", count => macro_.steps.len()),
        tr!("macros.repeat_times", count => macro_.repeat),
    );
    div()
        .debug_selector(move || format!("macro-row-{id}"))
        .w_full()
        .child(
            MenuRow::new(("macro-row", id))
                .selected(selected)
                .on_click(move |_, _, cx| {
                    AppState::apply(cx, |state| state.select_macro(Some(id)));
                })
                .child(div().min_w_0().truncate().child(macro_.name.clone()))
                .child(
                    div()
                        .flex_shrink_0()
                        .text_caption()
                        .text_color(pal.text_muted)
                        .child(summary),
                ),
        )
        .into_any_element()
}

/// The selected macro's steps and its repeat, replay and delete actions.
fn macro_detail(
    macro_: &Macro,
    replay_requests: u32,
    last_replayed_name: Option<&str>,
    pal: Palette,
) -> AnyElement {
    let id = macro_.id;
    let repeat = macro_.repeat;
    let steps = macro_
        .steps
        .iter()
        .enumerate()
        .map(|(index, step)| {
            h_flex()
                .debug_selector(move || format!("macro-step-{index}"))
                .w_full()
                .gap_2()
                .text_body()
                .text_color(pal.text_primary)
                .child(
                    div()
                        .w(px(20.))
                        .flex_shrink_0()
                        .text_caption()
                        .text_color(pal.text_muted)
                        .child(format!("{}", index + 1)),
                )
                .child(div().min_w_0().child(step_label(step)))
        })
        .collect::<Vec<_>>();

    PanelCard::new(
        macro_.name.clone(),
        Icon::new(IconName::Info),
        v_flex()
            .gap_3()
            .w_full()
            .child(v_flex().w_full().gap_1().children(steps))
            .child(detail_actions(id, repeat, pal))
            .child(
                div()
                    .text_caption()
                    .text_color(pal.text_muted)
                    .child(tr!("macros.replay_requests", count => replay_requests)),
            )
            .when_some(last_replayed_name, |card, name| {
                card.child(
                    div()
                        .text_caption()
                        .text_color(pal.text_muted)
                        .child(tr!("macros.last_replay", name => name.to_string())),
                )
            }),
    )
    .into_any_element()
}

/// The repeat stepper, replay and delete buttons for one macro.
fn detail_actions(id: u32, repeat: u32, pal: Palette) -> AnyElement {
    h_flex()
        .w_full()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(
            div()
                .text_body()
                .text_color(pal.text_muted)
                .child(tr!("macros.repeat")),
        )
        .child(
            control_button("macro-repeat-dec")
                .outline()
                .label("-")
                .debug_selector(|| "macro-repeat-dec".into())
                .disabled(repeat <= 1)
                .on_click(move |_, _, cx| {
                    let next = repeat.saturating_sub(1).max(1);
                    set_repeat(cx, id, next);
                }),
        )
        .child(
            div()
                .min_w(px(36.))
                .text_body()
                .text_color(pal.text_primary)
                .child(tr!("macros.repeat_times", count => repeat)),
        )
        .child(
            control_button("macro-repeat-inc")
                .outline()
                .label("+")
                .debug_selector(|| "macro-repeat-inc".into())
                .disabled(repeat >= MAX_REPEAT)
                .on_click(move |_, _, cx| {
                    let next = repeat.saturating_add(1).min(MAX_REPEAT);
                    set_repeat(cx, id, next);
                }),
        )
        .child(
            control_button("macro-replay")
                .primary()
                .icon(IconName::RotateCw)
                .label(tr!("macros.replay"))
                .debug_selector(|| "macro-replay".into())
                .on_click(move |_, _, cx| {
                    AppState::apply(cx, |state| state.replay_macro(id));
                }),
        )
        .child(
            control_button("macro-delete")
                .outline()
                .icon(IconName::Delete)
                .label(tr!("macros.delete"))
                .debug_selector(|| "macro-delete".into())
                .on_click(move |_, _, cx| {
                    AppState::apply(cx, |state| state.remove_macro(id));
                }),
        )
        .into_any_element()
}

/// Apply a repeat edit and announce it; an invalid value leaves the macro as
/// it was.
fn set_repeat(cx: &mut App, id: u32, repeat: u32) {
    AppState::update(cx, |state, cx| {
        if let Ok(events) = state.set_macro_repeat(id, repeat) {
            events.emit(cx);
        }
    });
}

/// A readable line for one [`MacroStep`].
fn step_label(step: &MacroStep) -> SharedString {
    match step {
        MacroStep::KeyPress(code) => tr!("macros.key_press", code => format!("0x{code:02X}")),
        MacroStep::KeyRelease(code) => tr!("macros.key_release", code => format!("0x{code:02X}")),
        MacroStep::DelayMs(ms) => tr!("macros.delay", ms => *ms),
        MacroStep::Text(text) => tr!("macros.text", text => text.clone()),
    }
}

/// Validate the create form and add the macro. `Err` carries the message the
/// form shows under the inputs.
fn submit_new_macro(
    cx: &mut App,
    name: &str,
    key: &str,
    delay: &str,
    repeat: &str,
) -> Result<(), SharedString> {
    let key_usage = parse_key_usage(key).ok_or_else(|| tr!("macros.error_key"))?;
    let delay_ms = parse_delay_ms(delay).ok_or_else(|| tr!("macros.error_delay"))?;
    let repeat = parse_repeat(repeat).ok_or_else(|| tr!("macros.error_repeat"))?;
    if name.trim().is_empty() {
        return Err(tr!("macros.error_name"));
    }
    AppState::update(cx, |state, cx| {
        match state.create_simple_macro(name, key_usage, delay_ms, repeat) {
            Ok(events) => {
                events.emit(cx);
                Ok(())
            }
            Err(error) => Err(error_label(&error)),
        }
    })
}

/// The user-facing message for a library validation error.
fn error_label(error: &MacroError) -> SharedString {
    match error {
        MacroError::EmptyName => tr!("macros.error_name"),
        MacroError::Empty | MacroError::TooManySteps { .. } => tr!("macros.error_empty"),
        MacroError::ZeroDelay
        | MacroError::DelayTooLong { .. }
        | MacroError::TotalDelayTooLong { .. } => tr!("macros.error_delay"),
        MacroError::InvalidRepeat { .. } => tr!("macros.error_repeat"),
        MacroError::TextTooLong { .. }
        | MacroError::DuplicateId { .. }
        | MacroError::UnknownId { .. } => {
            tr!("macros.error_rejected", reason => error.to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui::{TestAppContext, VisualTestContext, size};
    use gearport_core::config::Config;

    use super::*;
    use crate::services::assets::AssetResolver;
    use crate::state::Sources;

    struct Host {
        panel: Entity<MacrosPanel>,
    }

    impl Render for Host {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(self.panel.clone())
        }
    }

    /// Draw the panel against an ephemeral app state.
    fn draw(cx: &mut TestAppContext) -> &mut VisualTestContext {
        cx.update(gpui_kit::init);
        cx.update(|cx| {
            let (commands, _) = tokio::sync::mpsc::unbounded_channel();
            let resolver = AssetResolver::new();
            let state = cx.new(|_| {
                AppState::new(Sources::in_memory(Config::ephemeral(), &resolver, commands))
            });
            AppState::set_global(state, cx);
        });
        let (_, cx) = cx.add_window_view(|window, cx| Host {
            panel: cx.new(|cx| MacrosPanel::new(window, cx)),
        });
        cx.simulate_resize(size(px(900.), px(700.)));
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
        });
        cx
    }

    #[gpui::test]
    fn the_panel_shows_the_empty_state_then_a_created_macros_steps(cx: &mut TestAppContext) {
        let cx = draw(cx);
        assert!(cx.debug_bounds("macros-panel").is_some());
        assert!(cx.debug_bounds("macros-empty").is_some());

        cx.update(|_, cx| {
            AppState::update(cx, |state, cx| {
                if let Ok(events) = state.create_simple_macro("Copy", 0x04, 120, 2) {
                    events.emit(cx);
                }
            });
        });
        cx.update(|window, cx| {
            window.draw(cx).clear(cx);
        });

        assert!(cx.debug_bounds("macros-empty").is_none());
        assert!(cx.debug_bounds("macro-row-0").is_some());
        assert!(cx.debug_bounds("macro-step-0").is_some());
        assert!(cx.debug_bounds("macro-step-2").is_some());
        assert!(cx.debug_bounds("macro-replay").is_some());
        assert!(cx.debug_bounds("macro-delete").is_some());
    }
}
