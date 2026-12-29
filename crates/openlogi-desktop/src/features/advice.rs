//! The inspector's «Советы» page, over the embedded `gearport-advice` base.
//!
//! The base is compiled into the binary (`include_str!`) and validated on
//! load, so this page reads no hardware, no file, and no network: it projects
//! the selected device's identity through [`gearport_advice::search`] and
//! renders the matched advice cards.

use std::sync::OnceLock;

use gearport_advice::validate::Advice;
use gpui::{
    Entity, InteractiveElement as _, IntoElement, ParentElement, Styled, div,
    prelude::FluentBuilder as _, px,
};
use gpui_kit::base::Button as BaseButton;
use gpui_kit::component::{h_flex, input::InputState, v_flex};

use crate::state::DeviceRecord;
use crate::ui::components::control_input;
use crate::ui::theme::{Palette, Typography as _};

/// One advice entry as the inspector shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AdviceCard {
    /// Advice file slug the card came from (`g502x`, `g710`, …).
    pub device: String,
    /// Topic group of the answer.
    pub topic: String,
    /// The question the answer addresses.
    pub question: String,
    /// The answer text.
    pub answer: String,
    /// Ordered steps, empty when the answer has none.
    pub steps: Vec<String>,
    /// Source the answer rests on.
    pub source: String,
    /// Last-updated date of the answer.
    pub updated: String,
}

/// Everything the advice page renders for the selected device.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct AdviceView {
    /// Matched advice cards, device identity cards first.
    pub cards: Vec<AdviceCard>,
    /// Why the embedded base could not be used, when it failed to load.
    pub error: Option<String>,
}

impl AdviceView {
    /// Project the advice for the selected device, if any.
    #[must_use]
    pub(crate) fn for_record(vid_pid: Option<&str>, record: &DeviceRecord) -> Self {
        let queries = queries_for(vid_pid, record);
        match base() {
            Ok(base) => Self::for_base(base, &queries),
            Err(error) => Self {
                cards: Vec::new(),
                error: Some(error.to_string()),
            },
        }
    }

    /// Match `queries` against `base` through the advice crate's own search:
    /// each query prefers an exact device/alias match and falls back to a
    /// substring match in the answer text.
    #[must_use]
    pub(crate) fn for_base(base: &[Advice], queries: &[String]) -> Self {
        Self {
            cards: cards_for(base, queries),
            error: None,
        }
    }
}

/// The embedded base, loaded and validated at most once per process.
fn base() -> Result<&'static [Advice], &'static str> {
    static BASE: OnceLock<Result<Vec<Advice>, String>> = OnceLock::new();
    BASE.get_or_init(|| gearport_advice::load_all().map_err(|error| format!("{error:#}")))
        .as_deref()
        .map_err(String::as_str)
}

/// The device's identity keys, most specific first: `vid:pid`, the model and
/// display names, the firmware codename, then the asset model key.
fn queries_for(vid_pid: Option<&str>, record: &DeviceRecord) -> Vec<String> {
    let mut queries: Vec<String> = Vec::new();
    let mut push = |query: &str| {
        let query = query.trim().to_lowercase();
        if !query.is_empty() && !queries.contains(&query) {
            queries.push(query);
        }
    };
    if let Some(vid_pid) = vid_pid {
        push(vid_pid);
    }
    push(&record.model_name);
    push(&record.display_name);
    if let Some(codename) = record.codename.as_deref() {
        push(codename);
    }
    push(&record.model_key);
    queries
}

/// Cards for every advice file the queries match, each file once.
fn cards_for(base: &[Advice], queries: &[String]) -> Vec<AdviceCard> {
    let mut matched: Vec<String> = Vec::new();
    let mut cards: Vec<AdviceCard> = Vec::new();
    for query in queries {
        for hit in gearport_advice::search::search(base, query) {
            if matched.contains(&hit.device) {
                continue;
            }
            let Some(advice) = base.iter().find(|advice| advice.device == hit.device) else {
                continue;
            };
            matched.push(hit.device);
            cards.extend(advice.items.iter().map(|item| AdviceCard {
                device: advice.device.clone(),
                topic: item.topic.clone(),
                question: item.q.clone(),
                answer: item.a.clone(),
                steps: item.steps.clone(),
                source: item.source.clone(),
                updated: item.updated.clone(),
            }));
        }
    }
    cards
}

/// The subset of `cards` a search query keeps: an empty or whitespace-only
/// query passes everything through, otherwise a card stays when the query
/// occurs - case-insensitively - in its topic, question, answer, steps,
/// device slug, or source.
#[must_use]
pub(crate) fn filter_cards(cards: &[AdviceCard], query: &str) -> Vec<AdviceCard> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return cards.to_vec();
    }
    cards
        .iter()
        .filter(|card| matches_card(card, &query))
        .cloned()
        .collect()
}

/// Whether the lowercased `query` occurs anywhere on the card.
fn matches_card(card: &AdviceCard, query: &str) -> bool {
    card.topic.to_lowercase().contains(query)
        || card.question.to_lowercase().contains(query)
        || card.answer.to_lowercase().contains(query)
        || card.device.to_lowercase().contains(query)
        || card.source.to_lowercase().contains(query)
        || card
            .steps
            .iter()
            .any(|step| step.to_lowercase().contains(query))
}

/// The advice page body inside the inspector: the search field, then the
/// cards the query keeps. The field is the single source of the query text;
/// `query` is the value the owning view read from it for this frame.
pub(crate) fn advice_panel(
    search: &Entity<InputState>,
    query: &str,
    view: &AdviceView,
    pal: Palette,
) -> impl IntoElement {
    let cards = filter_cards(&view.cards, query);
    let searching = !query.trim().is_empty();
    v_flex()
        .debug_selector(|| "inspector-advice".into())
        .w_full()
        .gap_3()
        .when(view.error.is_none(), |column| {
            column.child(
                h_flex()
                    .debug_selector(|| "inspector-advice-search".into())
                    .w_full()
                    .items_center()
                    .child(control_input(search).cleanable(true)),
            )
        })
        .when_some(view.error.as_deref(), |column, error| {
            column
                .child(
                    div()
                        .text_body()
                        .text_color(pal.text_muted)
                        .child(tr!("inspector.advice_unavailable")),
                )
                .child(
                    div()
                        .text_caption()
                        .text_color(pal.text_muted)
                        .child(error.to_owned()),
                )
        })
        .when(view.error.is_none() && view.cards.is_empty(), |column| {
            column.child(
                div()
                    .text_body()
                    .text_color(pal.text_muted)
                    .child(tr!("inspector.advice_empty")),
            )
        })
        .when(
            view.error.is_none() && searching && !view.cards.is_empty() && cards.is_empty(),
            |column| {
                column
                    .child(
                        div()
                            .text_body()
                            .text_color(pal.text_muted)
                            .child(tr!("inspector.advice_none_found")),
                    )
                    .child(
                        BaseButton::new("advice-search-reset")
                            .debug_selector(|| "advice-search-reset".into())
                            .accessibility_label(tr!("inspector.advice_search_reset"))
                            .text_caption()
                            .child(tr!("inspector.advice_search_reset"))
                            .on_click({
                                let search = search.clone();
                                move |_, window, cx| {
                                    search.update(cx, |search, cx| {
                                        search.set_value("", window, cx);
                                    });
                                }
                            }),
                    )
            },
        )
        .children(
            cards
                .iter()
                .enumerate()
                .map(|(index, card)| advice_card(index, card, pal)),
        )
}

fn advice_card(index: usize, card: &AdviceCard, pal: Palette) -> impl IntoElement {
    v_flex()
        .debug_selector(move || format!("advice-card-{index}"))
        .w_full()
        .gap_1p5()
        .p_3()
        .rounded(pal.card_radius)
        .border_1()
        .border_color(pal.border)
        .bg(pal.page)
        .child(
            div()
                .text_caption()
                .text_color(pal.text_muted)
                .child(card.topic.clone()),
        )
        .child(
            div()
                .text_body()
                .text_color(pal.text_primary)
                .child(card.question.clone()),
        )
        .child(
            div()
                .text_caption()
                .text_color(pal.text_primary)
                .child(card.answer.clone()),
        )
        .when(!card.steps.is_empty(), |column| {
            column
                .child(
                    div()
                        .text_caption()
                        .text_color(pal.text_muted)
                        .child(tr!("inspector.advice_steps")),
                )
                .children(card.steps.iter().enumerate().map(|(step_index, step)| {
                    div()
                        .text_caption()
                        .text_color(pal.text_primary)
                        .child(format!("{}. {step}", step_index + 1))
                }))
        })
        .child(
            div()
                .pt(px(2.))
                .text_caption()
                .text_color(pal.text_muted)
                .child(tr!(
                    "inspector.advice_source",
                    source => card.source.clone(),
                    updated => card.updated.clone()
                )),
        )
}

#[cfg(test)]
mod tests {
    use gearport_advice::validate::{Advice, AdviceItem};

    use super::{AdviceView, cards_for, filter_cards};

    fn item(topic: &str, q: &str, a: &str) -> AdviceItem {
        AdviceItem {
            topic: topic.into(),
            q: q.into(),
            a: a.into(),
            steps: vec!["шаг".into()],
            source: "docs".into(),
            updated: "2026-12-29".into(),
        }
    }

    fn base() -> Vec<Advice> {
        vec![
            Advice {
                device: "g502x".into(),
                matches: vec!["g502x".into(), "046d:409f".into()],
                items: vec![
                    item("DPI", "Как сменить DPI?", "Через фичу 0x2202."),
                    item("Батарея", "Почему садится?", "Проверьте кабель."),
                ],
            },
            Advice {
                device: "g710".into(),
                matches: vec!["g710".into()],
                items: vec![item("Колесо", "Как настроить колесо?", "В приложении.")],
            },
        ]
    }

    #[test]
    fn a_vid_pid_matches_the_device_file_and_dedupes_later_queries() {
        let cards = cards_for(
            &base(),
            &["046d:409f".into(), "g502x".into(), "g502 x".into()],
        );
        assert_eq!(cards.len(), 2, "оба ответа файла g502x, без дублей");
        assert!(cards.iter().all(|card| card.device == "g502x"));
        assert_eq!(cards[0].topic, "DPI");
        assert_eq!(cards[0].question, "Как сменить DPI?");
        assert_eq!(cards[0].answer, "Через фичу 0x2202.");
        assert_eq!(cards[0].steps, vec!["шаг".to_string()]);
        assert_eq!(cards[0].source, "docs");
        assert_eq!(cards[0].updated, "2026-12-29");
    }

    #[test]
    fn a_device_name_matches_case_insensitively() {
        let cards = cards_for(&base(), &["G710".into()]);
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].device, "g710");
    }

    #[test]
    fn a_substring_falls_back_to_the_answer_text() {
        let cards = cards_for(&base(), &["колесо".into()]);
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].device, "g710");
    }

    #[test]
    fn an_unknown_device_yields_no_cards_and_no_error() {
        let view = AdviceView::for_base(&base(), &["0480:1234".into(), "unknown".into()]);
        assert!(view.cards.is_empty());
        assert_eq!(view.error, None);
    }

    #[test]
    fn empty_queries_yield_no_cards() {
        let view = AdviceView::for_base(&base(), &[]);
        assert!(view.cards.is_empty());
        assert_eq!(view.error, None);
    }

    #[test]
    fn an_empty_or_whitespace_query_passes_every_card_through() {
        let cards = cards_for(&base(), &["g502x".into()]);
        assert_eq!(cards.len(), 2);
        assert_eq!(filter_cards(&cards, ""), cards);
        assert_eq!(filter_cards(&cards, "   "), cards);
    }

    #[test]
    fn a_substring_matches_question_answer_topic_and_steps_case_insensitively() {
        let cards = cards_for(&base(), &["g502x".into()]);
        assert_eq!(
            filter_cards(&cards, "dpi").len(),
            1,
            "the question carries DPI"
        );
        assert_eq!(
            filter_cards(&cards, "DPI").len(),
            1,
            "matching is case-insensitive"
        );
        assert_eq!(
            filter_cards(&cards, "кабель").len(),
            1,
            "the answer carries the cable hint"
        );
        assert_eq!(
            filter_cards(&cards, "батарея").len(),
            1,
            "the topic matches too"
        );
        assert_eq!(
            filter_cards(&cards, "шаг").len(),
            2,
            "both cards carry the step"
        );
        assert_eq!(
            filter_cards(&cards, "0x2202").len(),
            1,
            "the answer's hex code"
        );
    }

    #[test]
    fn a_device_slug_and_source_also_match() {
        let cards = cards_for(&base(), &["g502x".into(), "g710".into()]);
        assert_eq!(cards.len(), 3);
        assert_eq!(
            filter_cards(&cards, "g710").len(),
            1,
            "only the other device's card carries the slug"
        );
        assert_eq!(
            filter_cards(&cards, "docs").len(),
            3,
            "every card shares the source"
        );
    }

    #[test]
    fn a_query_matching_nothing_keeps_no_cards() {
        let cards = cards_for(&base(), &["g502x".into(), "g710".into()]);
        assert!(filter_cards(&cards, "0x1234").is_empty());
    }
}
