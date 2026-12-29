//! Named device profiles on the Device tab: the active device's profile list,
//! with create, rename, delete, and application assignment.
//!
//! The card reads [`openlogi_core::config::NamedProfile`] through
//! [`AppState`] and routes every edit through the state commit boundary, so
//! validation, persistence, and the agent reload stay in one place. The
//! presentation model ([`NamedProfilesModel`]) is plain data so its ordering
//! and summaries are testable without a window.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use gpui::{
    Anchor, AnyElement, App, AppContext as _, ElementId, InteractiveElement, IntoElement,
    ParentElement, SharedString, Styled, Window, div, prelude::FluentBuilder as _, px,
};
use gpui_kit::component::{
    Icon, IconName, Sizable as _, WindowExt as _,
    button::{Button, ButtonVariant, ButtonVariants as _},
    dialog::DialogButtonProps,
    h_flex,
    input::InputState,
    menu::{DropdownMenu as _, PopupMenu, PopupMenuItem},
    v_flex,
};
use openlogi_core::config::{NamedProfile, ProfileError};
use openlogi_core::hid::Dpi;

use crate::features::profiles::profile_name;
use crate::state::{AppState, NamedProfileEditError, StateEvents};
use crate::ui::components::{PanelCard, control_button, control_input, save_cancel_footer};
use crate::ui::theme::{self, Palette, Typography as _};

/// One row of the named-profile list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NamedProfileRow {
    /// The profile name as stored (trimmed).
    pub(crate) name: String,
    /// How many buttons the profile replaces.
    pub(crate) button_count: usize,
    /// The DPI the profile commits, or `None` to leave the sensor alone.
    pub(crate) dpi: Option<Dpi>,
    /// Application keys assigned to run this profile, in key order.
    pub(crate) assigned_apps: Vec<String>,
}

/// One application-to-profile assignment as the list shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NamedProfileAssignment {
    /// The application key stored in the configuration.
    pub(crate) app: String,
    /// The name the user knows the application by.
    pub(crate) app_name: String,
    /// The profile the application runs under.
    pub(crate) profile: String,
}

/// Everything the named-profile card renders, derived from [`AppState`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct NamedProfilesModel {
    /// The active device's profiles, in name order.
    pub(crate) rows: Vec<NamedProfileRow>,
    /// The active device's assignments, in application-key order.
    pub(crate) assignments: Vec<NamedProfileAssignment>,
}

/// Derive the card's list from the active device's configuration.
#[must_use]
pub(crate) fn named_profiles_model(state: &AppState) -> NamedProfilesModel {
    let profiles: BTreeMap<String, NamedProfile> = state.named_profiles();
    let assignments = state.named_profile_assignments();
    let rows = profiles
        .into_iter()
        .map(|(name, profile)| NamedProfileRow {
            assigned_apps: assignments
                .iter()
                .filter(|(_, assigned)| assigned.as_str() == name.as_str())
                .map(|(app, _)| app.clone())
                .collect(),
            button_count: profile.bindings.len(),
            dpi: profile.dpi,
            name,
        })
        .collect();
    let assignments = assignments
        .into_iter()
        .map(|(app, profile)| NamedProfileAssignment {
            app_name: profile_name(state, &app),
            app,
            profile,
        })
        .collect();
    NamedProfilesModel { rows, assignments }
}

/// The Device tab's named-profiles card, or `None` when no persistent device
/// is selected.
pub(crate) fn named_profiles_card(cx: &mut App) -> Option<AnyElement> {
    let model = {
        let state = AppState::try_read(cx)?;
        if !state.current_device_is_persistent() {
            return None;
        }
        named_profiles_model(state)
    };
    let pal = theme::palette(cx);
    Some(
        div()
            .debug_selector(|| "named-profiles-card".into())
            .w_full()
            .child(card_body(&model, pal))
            .into_any_element(),
    )
}

fn card_body(model: &NamedProfilesModel, pal: Palette) -> impl IntoElement {
    let rows = model
        .rows
        .iter()
        .map(|row| profile_row(row, pal))
        .collect::<Vec<_>>();
    let assignments =
        (!model.assignments.is_empty()).then(|| assignments_list(&model.assignments, pal));
    let content = v_flex()
        .gap_3()
        .child(
            div()
                .text_caption()
                .text_color(pal.text_muted)
                .child(tr!("profiles.named_profiles_description")),
        )
        .when(model.rows.is_empty(), |column| {
            column.child(
                div()
                    .text_body()
                    .text_color(pal.text_muted)
                    .child(tr!("profiles.no_named_profiles")),
            )
        })
        .children(rows)
        .children(assignments)
        .child(
            h_flex().child(
                control_button("named-profile-new")
                    .debug_selector(|| "named-profile-new".into())
                    .outline()
                    .icon(IconName::Plus)
                    .label(tr!("profiles.new_profile"))
                    .on_click(|_, window, cx| {
                        open_name_dialog(window, cx, NameDialogMode::Create);
                    }),
            ),
        );
    PanelCard::new(
        tr!("profiles.named_profiles"),
        Icon::empty().path("action-icons/layers.svg"),
        content,
    )
}

fn profile_row(row: &NamedProfileRow, pal: Palette) -> impl IntoElement {
    let name = row.name.clone();
    let summary = profile_summary(row);
    let assigned_apps = row.assigned_apps.join(", ");
    let menu_name = row.name.clone();
    let menu_label = tr!("profiles.more_actions_for_profile", name => row.name.clone());
    let selector_name = row.name.clone();
    h_flex()
        .debug_selector(move || format!("named-profile-row:{selector_name}"))
        .w_full()
        .items_center()
        .justify_between()
        .gap_3()
        .py_2()
        .border_t_1()
        .border_color(pal.border)
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap_0p5()
                .child(div().text_body().text_color(pal.text_primary).child(name))
                .child(
                    div()
                        .text_caption()
                        .text_color(pal.text_muted)
                        .child(summary),
                )
                .when(!assigned_apps.is_empty(), |column| {
                    column.child(
                        div()
                            .text_caption()
                            .text_color(pal.text_muted)
                            .child(assigned_apps),
                    )
                }),
        )
        .child(
            Button::new((ElementId::from("named-profile-menu"), menu_name.clone()))
                .ghost()
                .small()
                .text_color(pal.text_muted)
                .icon(IconName::Ellipsis)
                .accessibility_label(menu_label.clone())
                .tooltip(menu_label)
                .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                    profile_menu(menu, menu_name.clone())
                }),
        )
}

fn profile_menu(menu: PopupMenu, name: String) -> PopupMenu {
    let rename_name = name.clone();
    let assign_name = name.clone();
    let delete_name = name;
    menu.item(
        PopupMenuItem::new(tr!("common.rename"))
            .icon(Icon::empty().path("action-icons/pencil.svg"))
            .on_click(move |_, window, cx| {
                let old = rename_name.clone();
                window.defer(cx, move |window, cx| {
                    open_name_dialog(window, cx, NameDialogMode::Rename { old });
                });
            }),
    )
    .item(
        PopupMenuItem::new(tr!("profiles.assign_application"))
            .icon(IconName::Plus)
            .on_click(move |_, window, cx| {
                let profile = assign_name.clone();
                window.defer(cx, move |window, cx| {
                    open_assign_dialog(window, cx, profile);
                });
            }),
    )
    .item(PopupMenuItem::separator())
    .item(
        PopupMenuItem::new(tr!("profiles.delete_profile"))
            .icon(IconName::Delete)
            .on_click(move |_, window, cx| {
                let profile = delete_name.clone();
                window.defer(cx, move |window, cx| {
                    confirm_delete_profile(window, cx, profile);
                });
            }),
    )
}

fn profile_summary(row: &NamedProfileRow) -> SharedString {
    let buttons = tr!(
        "profiles.profile_button_count",
        count => row.button_count
    );
    match row.dpi {
        Some(dpi) => {
            let dpi = u32::from(dpi);
            format!("{buttons} · {}", tr!("profiles.profile_dpi", dpi => dpi)).into()
        }
        None => buttons,
    }
}

fn assignments_list(assignments: &[NamedProfileAssignment], pal: Palette) -> impl IntoElement {
    let rows = assignments
        .iter()
        .map(|assignment| {
            let app = assignment.app.clone();
            let selector_app = assignment.app.clone();
            let remove_label = tr!(
                "common.remove_named_item",
                name => assignment.app_name.clone()
            );
            h_flex()
                .debug_selector(move || format!("named-profile-assignment:{selector_app}"))
                .w_full()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_body()
                        .text_color(pal.text_primary)
                        .child(tr!(
                            "profiles.assigned_to_profile",
                            app => assignment.app_name.clone(),
                            profile => assignment.profile.clone()
                        )),
                )
                .child(
                    control_button(format!("named-profile-unassign:{app}"))
                        .ghost()
                        .label(remove_label)
                        .on_click(move |_, _, cx| {
                            let app = app.clone();
                            AppState::apply(cx, |state| state.commit_unassign_named_profile(&app));
                        }),
                )
        })
        .collect::<Vec<_>>();
    v_flex()
        .gap_1()
        .child(
            div()
                .text_caption()
                .text_color(pal.text_muted)
                .child(tr!("profiles.assigned_applications")),
        )
        .children(rows)
}

/// How a refused named-profile edit reads in a dialog.
pub(crate) fn edit_error_text(error: &NamedProfileEditError) -> SharedString {
    match error {
        NamedProfileEditError::DuplicateName(name) => {
            tr!("profiles.profile_exists", name => name.clone())
        }
        NamedProfileEditError::EmptyApplication => tr!("profiles.application_required"),
        NamedProfileEditError::Config(ProfileError::UnknownProfile { name, .. }) => {
            tr!("profiles.profile_missing", name => name.clone())
        }
        NamedProfileEditError::Config(
            ProfileError::EmptyName
            | ProfileError::NameTooLong(_)
            | ProfileError::ControlCharacters,
        ) => tr!("profiles.invalid_profile_name"),
    }
}

/// Run one fallible named-profile edit against the shared state and emit the
/// events it reports on success.
fn apply_named_profile_edit(
    cx: &mut App,
    edit: impl FnOnce(&mut AppState) -> Result<StateEvents, NamedProfileEditError>,
) -> Result<(), NamedProfileEditError> {
    AppState::update(cx, |state, cx| {
        let events = edit(state)?;
        events.emit(cx);
        Ok(())
    })
}

#[derive(Clone)]
enum NameDialogMode {
    Create,
    Rename { old: String },
}

fn open_name_dialog(window: &mut Window, cx: &mut App, mode: NameDialogMode) {
    let initial = match &mode {
        NameDialogMode::Create => String::new(),
        NameDialogMode::Rename { old } => old.clone(),
    };
    let input = cx.new(|cx| {
        let mut input =
            InputState::new(window, cx).placeholder(tr!("profiles.profile_name_placeholder"));
        if !initial.is_empty() {
            input.set_value(initial, window, cx);
        }
        input
    });
    let error: Rc<RefCell<Option<SharedString>>> = Rc::new(RefCell::new(None));
    window.open_dialog(cx, move |dialog, window, cx| {
        input.update(cx, |input, cx| input.focus(window, cx));
        let pal = theme::palette(cx);
        let caption = error
            .borrow()
            .clone()
            .unwrap_or_else(|| tr!("profiles.profile_name_help"));
        let title = match &mode {
            NameDialogMode::Create => tr!("profiles.new_profile"),
            NameDialogMode::Rename { old } => {
                tr!("profiles.rename_profile_title", name => old.clone())
            }
        };
        let input_for_ok = input.clone();
        let error_for_ok = error.clone();
        let mode_for_ok = mode.clone();
        dialog
            .w(px(420.))
            .title(title)
            .child(
                v_flex().gap_2().child(control_input(&input)).child(
                    div()
                        .debug_selector(|| "named-profile-name-caption".into())
                        .text_caption()
                        .text_color(pal.text_muted)
                        .child(caption),
                ),
            )
            .footer(save_cancel_footer())
            .on_ok(move |_, window, cx| {
                let name = input_for_ok.read(cx).value().to_string();
                let outcome = match &mode_for_ok {
                    NameDialogMode::Create => apply_named_profile_edit(cx, |state| {
                        state.commit_create_named_profile(&name)
                    }),
                    NameDialogMode::Rename { old } => apply_named_profile_edit(cx, |state| {
                        state.commit_rename_named_profile(old, &name)
                    }),
                };
                match outcome {
                    Ok(()) => true,
                    Err(error) => {
                        *error_for_ok.borrow_mut() = Some(edit_error_text(&error));
                        window.refresh();
                        false
                    }
                }
            })
    });
}

fn open_assign_dialog(window: &mut Window, cx: &mut App, profile: String) {
    let input = cx.new(|cx| {
        InputState::new(window, cx).placeholder(tr!("profiles.application_key_placeholder"))
    });
    let error: Rc<RefCell<Option<SharedString>>> = Rc::new(RefCell::new(None));
    window.open_dialog(cx, move |dialog, window, cx| {
        input.update(cx, |input, cx| input.focus(window, cx));
        let pal = theme::palette(cx);
        let caption = error
            .borrow()
            .clone()
            .unwrap_or_else(|| tr!("profiles.assign_application_help"));
        let recent: Vec<(String, String)> = AppState::try_read(cx).map_or_else(Vec::new, |state| {
            state
                .recent_apps()
                .take(6)
                .map(|(id, name)| (id.to_string(), name.to_string()))
                .collect()
        });
        let recent_rows = recent
            .iter()
            .map(|(id, name)| {
                let id_for_click = id.clone();
                let input_for_click = input.clone();
                control_button(format!("named-profile-recent-app:{id}"))
                    .ghost()
                    .label(name.clone())
                    .on_click(move |_, window, cx| {
                        input_for_click.update(cx, |input, cx| {
                            input.set_value(id_for_click.clone(), window, cx);
                        });
                    })
            })
            .collect::<Vec<_>>();
        let input_for_ok = input.clone();
        let error_for_ok = error.clone();
        let profile_for_ok = profile.clone();
        dialog
            .w(px(420.))
            .title(tr!(
                "profiles.assign_application_title",
                name => profile.clone()
            ))
            .child(
                v_flex()
                    .gap_2()
                    .child(control_input(&input))
                    .child(
                        div()
                            .debug_selector(|| "named-profile-assign-caption".into())
                            .text_caption()
                            .text_color(pal.text_muted)
                            .child(caption),
                    )
                    .when(!recent.is_empty(), |column| {
                        column.child(
                            div()
                                .text_caption()
                                .text_color(pal.text_muted)
                                .child(tr!("profiles.recent_applications")),
                        )
                    })
                    .children(recent_rows),
            )
            .footer(save_cancel_footer())
            .on_ok(move |_, window, cx| {
                let app = input_for_ok.read(cx).value().to_string();
                let outcome = apply_named_profile_edit(cx, |state| {
                    state.commit_assign_named_profile(&app, &profile_for_ok)
                });
                match outcome {
                    Ok(()) => true,
                    Err(error) => {
                        *error_for_ok.borrow_mut() = Some(edit_error_text(&error));
                        window.refresh();
                        false
                    }
                }
            })
    });
}

fn confirm_delete_profile(window: &mut Window, cx: &mut App, name: String) {
    window.open_alert_dialog(cx, move |alert, _, _| {
        let name = name.clone();
        alert
            .title(tr!("profiles.delete_profile_title", name => name.clone()))
            .description(tr!("profiles.delete_profile_description"))
            .button_props(
                DialogButtonProps::default()
                    .ok_text(tr!("profiles.delete_profile"))
                    .ok_variant(ButtonVariant::Danger)
                    .cancel_text(tr!("common.cancel"))
                    .show_cancel(true),
            )
            .on_ok(move |_event, _window, cx| {
                let name = name.clone();
                AppState::apply(cx, |state| state.commit_remove_named_profile(&name));
                true
            })
    });
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use gpui::{
        AppContext as _, Context, IntoElement, ParentElement as _, Render, Styled as _,
        TestAppContext, Window,
    };
    use openlogi_core::app::ForegroundApp;
    use openlogi_core::binding::{Action, ButtonId};
    use openlogi_core::config::{Config, NamedProfile, ProfileError};
    use openlogi_core::hid::Dpi;
    use openlogi_ipc::ForegroundApps;

    use super::{
        NamedProfileEditError, edit_error_text, named_profiles_card, named_profiles_model,
    };
    use crate::services::assets::AssetResolver;
    use crate::state::tests::{KNOWN_MOUSE_KEY, direct_inventory};
    use crate::state::{AppState, Sources};
    use crate::ui::theme;

    fn state_with(config: Config) -> AppState {
        let resolver = AssetResolver::new();
        let (commands, _receiver) = tokio::sync::mpsc::unbounded_channel();
        AppState::new(Sources {
            inventories: &[direct_inventory([0xa3, 0x93, 0xca, 0xe0])],
            ..Sources::in_memory(config, &resolver, commands)
        })
    }

    #[test]
    fn the_model_lists_profiles_in_name_order_with_their_contents_and_assignments() {
        let mut config = Config::ephemeral();
        config
            .set_named_profile(
                KNOWN_MOUSE_KEY,
                "Work",
                NamedProfile {
                    bindings: BTreeMap::from([(ButtonId::Back, Action::Undo)]),
                    dpi: Some(Dpi::new(1600)),
                },
            )
            .expect("fixture profile");
        config
            .set_named_profile(KNOWN_MOUSE_KEY, "Play", NamedProfile::default())
            .expect("fixture profile");
        config
            .assign_app_profile(KNOWN_MOUSE_KEY, "com.apple.Safari", "Work")
            .expect("fixture assignment");
        let mut state = state_with(config);
        let _ = state.set_foreground(ForegroundApps {
            current: None,
            recent: vec![ForegroundApp {
                id: "com.apple.Safari".into(),
                display_name: "Safari".into(),
            }],
        });

        let model = named_profiles_model(&state);
        assert_eq!(
            model
                .rows
                .iter()
                .map(|row| row.name.as_str())
                .collect::<Vec<_>>(),
            ["Play", "Work"],
            "profiles sort by name"
        );
        let play = &model.rows[0];
        assert_eq!(play.button_count, 0);
        assert_eq!(play.dpi, None);
        assert!(play.assigned_apps.is_empty());
        let work = &model.rows[1];
        assert_eq!(work.button_count, 1);
        assert_eq!(work.dpi, Some(Dpi::new(1600)));
        assert_eq!(work.assigned_apps, ["com.apple.Safari"]);
        assert_eq!(model.assignments.len(), 1);
        assert_eq!(model.assignments[0].app, "com.apple.Safari");
        assert_eq!(model.assignments[0].app_name, "Safari");
        assert_eq!(model.assignments[0].profile, "Work");
    }

    #[test]
    fn a_device_without_named_profiles_has_an_empty_model() {
        let state = state_with(Config::ephemeral());
        assert_eq!(
            named_profiles_model(&state),
            super::NamedProfilesModel::default()
        );
    }

    #[test]
    fn profile_edit_errors_have_ui_copy() {
        let _locale = crate::services::i18n::LOCALE_LOCK
            .lock()
            .expect("locale lock");
        rust_i18n::set_locale("en");
        assert!(
            edit_error_text(&NamedProfileEditError::DuplicateName("Work".into())).contains("Work")
        );
        assert!(
            edit_error_text(&NamedProfileEditError::EmptyApplication)
                .to_lowercase()
                .contains("application")
        );
        assert!(
            edit_error_text(&NamedProfileEditError::Config(ProfileError::EmptyName))
                .to_lowercase()
                .contains("name")
        );
        assert!(
            edit_error_text(&NamedProfileEditError::Config(
                ProfileError::UnknownProfile {
                    device: KNOWN_MOUSE_KEY.into(),
                    name: "Ghost".into(),
                }
            ))
            .contains("Ghost")
        );
    }

    struct ProfilesHost;

    impl Render for ProfilesHost {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            theme::apply_ui_scale(window, cx);
            gpui_kit::component::v_flex()
                .size_full()
                .children(named_profiles_card(cx))
        }
    }

    fn draw(cx: &mut gpui::VisualTestContext) {
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }

    #[gpui::test]
    fn the_card_renders_one_row_per_named_profile(cx: &mut TestAppContext) {
        let _locale = crate::services::i18n::LOCALE_LOCK
            .lock()
            .expect("locale lock");
        rust_i18n::set_locale("en");
        cx.update(gpui_kit::init);
        cx.update(|cx| {
            let resolver = AssetResolver::new();
            let (commands, _sent) = tokio::sync::mpsc::unbounded_channel();
            let mut config = Config::ephemeral();
            config
                .set_named_profile(KNOWN_MOUSE_KEY, "Work", NamedProfile::default())
                .expect("fixture profile");
            config
                .set_named_profile(KNOWN_MOUSE_KEY, "Play", NamedProfile::default())
                .expect("fixture profile");
            let state = cx.new(|_| {
                AppState::new(Sources {
                    inventories: &[direct_inventory([0xa3, 0x93, 0xca, 0xe0])],
                    ..Sources::in_memory(config, &resolver, commands)
                })
            });
            AppState::set_global(state, cx);
        });
        let (_view, cx) = cx.add_window_view(|_window, _cx| ProfilesHost);
        draw(cx);
        cx.run_until_parked();
        draw(cx);

        assert!(cx.debug_bounds("named-profiles-card").is_some());
        assert!(cx.debug_bounds("named-profile-row:Work").is_some());
        assert!(cx.debug_bounds("named-profile-row:Play").is_some());
        assert!(cx.debug_bounds("named-profile-new").is_some());
    }
}
