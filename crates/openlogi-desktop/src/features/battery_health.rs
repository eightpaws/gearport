//! The inspector's battery-health block, over
//! [`gearport_core::battery_health`].
//!
//! The verdict is the core module's: the inspector only presents it. The
//! inventory carries no terminal voltage or discharge history yet, so a live
//! reading honestly reads `Unknown`; the presentation still names every
//! verdict and carries the instruction a `Degraded` cell needs.

use gpui::{
    Hsla, InteractiveElement as _, IntoElement, ParentElement, Styled, div,
    prelude::FluentBuilder as _, rgb,
};
use gpui_kit::component::v_flex;
use gearport_core::battery_health::{BatteryHealth, BatteryHealthVerdict, from_reading};
use gearport_core::device::BatteryInfo;

use crate::ui::theme::{self, Palette, Typography as _};

/// How one verdict is presented: its word, the instruction a degraded cell
/// needs, and a muted note where the verdict word alone would mislead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct VerdictPresentation {
    /// Locale key of the verdict word.
    pub label: &'static str,
    /// Locale key of the action line under the verdict, if it has one.
    pub instruction: Option<&'static str>,
    /// Locale key of the muted context note, if the verdict needs one.
    pub note: Option<&'static str>,
}

/// The presentation rule for a verdict: `Degraded` carries the instruction to
/// calibrate or replace the cell; `Fair` and `Unknown` carry a note saying
/// what the word means; `Good` stands alone.
#[must_use]
pub(crate) fn present(verdict: BatteryHealthVerdict) -> VerdictPresentation {
    match verdict {
        BatteryHealthVerdict::Good => VerdictPresentation {
            label: "inspector.battery_health_good",
            instruction: None,
            note: None,
        },
        BatteryHealthVerdict::Fair => VerdictPresentation {
            label: "inspector.battery_health_fair",
            instruction: None,
            note: Some("inspector.battery_health_fair_note"),
        },
        BatteryHealthVerdict::Degraded => VerdictPresentation {
            label: "inspector.battery_health_degraded",
            instruction: Some("inspector.battery_health_degraded_instruction"),
            note: None,
        },
        BatteryHealthVerdict::Unknown => VerdictPresentation {
            label: "inspector.battery_health_unknown",
            instruction: None,
            note: Some("inspector.battery_health_unknown_note"),
        },
    }
}

/// The health estimate for the selected device's last reading, or `None` when
/// the device reports no battery at all (the block is hidden then).
#[must_use]
pub(crate) fn health_of(battery: Option<&BatteryInfo>) -> Option<BatteryHealth> {
    battery.map(|battery| from_reading(battery.percentage))
}

fn tone(verdict: BatteryHealthVerdict, pal: Palette) -> Hsla {
    match verdict {
        BatteryHealthVerdict::Good => rgb(theme::STATUS_CONNECTED).into(),
        BatteryHealthVerdict::Fair => rgb(theme::STATUS_CONNECTING).into(),
        BatteryHealthVerdict::Degraded => rgb(theme::STATUS_DISABLED).into(),
        BatteryHealthVerdict::Unknown => pal.text_muted,
    }
}

/// The battery-health block inside the inspector's overview.
pub(crate) fn battery_health_section(health: &BatteryHealth, pal: Palette) -> impl IntoElement {
    let presentation = present(health.verdict);
    v_flex()
        .debug_selector(|| "inspector-battery-health".into())
        .w_full()
        .gap_2()
        .child(
            div()
                .text_caption()
                .text_color(pal.text_muted)
                .child(tr!("inspector.battery_health")),
        )
        .child(
            v_flex()
                .w_full()
                .gap_1()
                .child(
                    div()
                        .text_body()
                        .text_color(tone(health.verdict, pal))
                        .child(tr!(presentation.label)),
                )
                .when_some(presentation.instruction, |column, key| {
                    column.child(
                        div()
                            .text_caption()
                            .text_color(pal.text_primary)
                            .child(tr!(key)),
                    )
                })
                .when_some(presentation.note, |column, key| {
                    column.child(
                        div()
                            .text_caption()
                            .text_color(pal.text_muted)
                            .child(tr!(key)),
                    )
                }),
        )
}

#[cfg(test)]
mod tests {
    use gearport_core::battery_health::{
        BatteryHealthVerdict, CellBand, DischargeSample, HealthSource, evaluate,
    };
    use gearport_core::device::{BatteryInfo, BatteryLevel, BatteryStatus};

    use super::{health_of, present};

    fn reading(percentage: Option<u8>) -> BatteryInfo {
        BatteryInfo {
            percentage,
            level: BatteryLevel::Good,
            status: BatteryStatus::Discharging,
        }
    }

    #[test]
    fn a_reading_without_a_voltage_is_presented_as_unknown_with_a_note() {
        let battery = reading(Some(64));
        let health = health_of(Some(&battery)).expect("показание даёт вердикт");
        assert_eq!(health.verdict, BatteryHealthVerdict::Unknown);
        assert_eq!(health.level_pct, 64);
        let presentation = present(health.verdict);
        assert_eq!(presentation.label, "inspector.battery_health_unknown");
        assert_eq!(presentation.instruction, None);
        assert_eq!(
            presentation.note,
            Some("inspector.battery_health_unknown_note")
        );
    }

    #[test]
    fn no_reading_hides_the_block() {
        assert_eq!(health_of(None), None);
    }

    #[test]
    fn every_verdict_has_a_word_and_only_degraded_has_an_instruction() {
        for (verdict, label, instruction) in [
            (
                BatteryHealthVerdict::Good,
                "inspector.battery_health_good",
                None,
            ),
            (
                BatteryHealthVerdict::Fair,
                "inspector.battery_health_fair",
                None,
            ),
            (
                BatteryHealthVerdict::Degraded,
                "inspector.battery_health_degraded",
                Some("inspector.battery_health_degraded_instruction"),
            ),
            (
                BatteryHealthVerdict::Unknown,
                "inspector.battery_health_unknown",
                None,
            ),
        ] {
            let presentation = present(verdict);
            assert_eq!(presentation.label, label, "{verdict:?}");
            assert_eq!(presentation.instruction, instruction, "{verdict:?}");
        }
    }

    #[test]
    fn a_degraded_verdict_from_the_core_model_carries_the_instruction() {
        let band = CellBand {
            full_mv: 4200,
            empty_mv: 3300,
        };
        let history: Vec<DischargeSample> =
            [(100, 4180), (85, 4050), (70, 3950), (55, 3860), (40, 3760)]
                .into_iter()
                .map(|(level_pct, voltage_mv)| DischargeSample {
                    level_pct,
                    voltage_mv,
                })
                .collect();
        let health = evaluate(80, Some(3420), band, &history, HealthSource::Device);
        assert_eq!(health.verdict, BatteryHealthVerdict::Degraded);
        let presentation = present(health.verdict);
        assert_eq!(presentation.label, "inspector.battery_health_degraded");
        assert_eq!(
            presentation.instruction,
            Some("inspector.battery_health_degraded_instruction")
        );
    }
}
