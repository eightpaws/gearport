//! Health of a rechargeable device cell, estimated from the readings and
//! the discharge history an agent collects.
//!
//! The module answers one question: **does the charge the device reports agree
//! with the terminal voltage it reports?** It does so with explicit thresholds
//! and no chemistry of its own: the usable voltage band comes in as
//! [`CellBand`], both ends supplied by the caller — this module holds no
//! nominal values and claims no defaults. When the evidence is too thin to
//! compare, the verdict is [`BatteryHealthVerdict::Unknown`]; every estimate
//! field stays honest about what it could not compute.
//!
//! This is an OCV-band consistency check, not a coulomb counter: it detects a
//! cell that no longer holds what its reported level suggests, not the exact
//! remaining capacity. Temperature, self-discharge, and the fuel gauge inside
//! the device are out of scope.

use serde::{Deserialize, Serialize};

/// The verdict on one cell's health, as decided by [`evaluate`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BatteryHealthVerdict {
    /// The reported charge agrees with the terminal voltage.
    Good,
    /// The charge the device claims reaches above what its voltage supports,
    /// but only within the fair band: the cell still works, its gauge is just
    /// drifting.
    Fair,
    /// The cell no longer holds what its reported level suggests, or it hits
    /// the bottom of its voltage band while still reporting a usable charge.
    Degraded,
    /// There is not enough evidence to compare — an empty history, too few
    /// samples, a flat level range, an invalid band, or no voltage at all.
    Unknown,
}

/// Where the readings behind a [`BatteryHealth`] came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HealthSource {
    /// Polled live from the device.
    Device,
    /// Scripted or simulated readings, e.g. the mock agent.
    Simulated,
}

/// One observed pair of the charge percentage the device reports and the
/// terminal voltage it reads at that moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DischargeSample {
    /// The reported charge percentage.
    pub level_pct: u8,
    /// The terminal voltage in millivolts.
    pub voltage_mv: u16,
}

/// The usable voltage band of one cell: where its terminal voltage sits when
/// the cell is full and at the end of its discharge.
///
/// Both ends come from the caller; this module invents no nominal values and
/// ships no defaults.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CellBand {
    /// Terminal voltage at a full charge, in millivolts.
    pub full_mv: u16,
    /// Terminal voltage at the end of the usable discharge band, in
    /// millivolts.
    pub empty_mv: u16,
}

impl CellBand {
    /// The band's width in millivolts, saturating at `0` when the band is
    /// inverted or empty.
    fn width_mv(self) -> u16 {
        self.full_mv.saturating_sub(self.empty_mv)
    }
}

/// The health of one cell, as estimated by [`evaluate`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BatteryHealth {
    /// The charge percentage the device reports, clamped to `0..=100`.
    pub level_pct: u8,
    /// The terminal voltage the verdict rests on, in millivolts: the current
    /// reading, or `None` when neither it nor any history sample carries one.
    pub voltage_mv: Option<u16>,
    /// The estimate of remaining cell capacity, as a percentage of the rated
    /// voltage band: the smaller of what the reported level and what the
    /// normalized voltage claim. `None` when there is no voltage to compare,
    /// or the band has no width.
    pub est_capacity_pct: Option<u8>,
    /// Completed discharge cycles observed since pairing, counted in whole
    /// 100-percentage-point drops of the reported level; a partial drop
    /// counts toward the next whole one. `0` when nothing has been observed.
    pub est_cycles: u32,
    /// The health verdict for this cell.
    pub verdict: BatteryHealthVerdict,
    /// Where the readings behind this estimate came from.
    pub source: HealthSource,
}

/// The fewest samples to compare a voltage against; below this the verdict is
/// [`BatteryHealthVerdict::Unknown`].
const MIN_SAMPLES: usize = 3;

/// The least level span — the percentage points between the most and the
/// least charged sample — a verdict may rest on. A flat history means the
/// cell never left its initial charge range, so there is nothing to compare.
const MIN_LEVEL_SPAN_PCT: u8 = 20;

/// How far above the voltage-normalized charge the reported level may sit
/// before the verdict drops to [`BatteryHealthVerdict::Fair`].
const FAIR_SHORTFALL_PCT: u8 = 15;

/// How far above the voltage-normalized charge the reported level may sit
/// before the verdict is [`BatteryHealthVerdict::Degraded`].
const DEGRADED_SHORTFALL_PCT: u8 = 30;

/// The smallest reported level at which a cell is still expected to hold
/// usable charge.
const EARLY_CUTOFF_LEVEL_PCT: u8 = 20;

/// A normalized voltage span at or below which a cell — while still reporting
/// at least [`EARLY_CUTOFF_LEVEL_PCT`] — has spent its charge: it cuts off
/// early, and the verdict is therefore [`BatteryHealthVerdict::Degraded`].
const EARLY_CUTOFF_SPAN_PCT: u8 = 10;

/// The normalized position of `voltage_mv` inside the band, as a percentage
/// of the band's width; a voltage outside the band clamps to `0` or `100`.
fn normalized_pct(voltage_mv: u16, band: CellBand) -> u8 {
    let width = u32::from(band.width_mv());
    if width == 0 {
        return 0;
    }
    let mv = u32::from(voltage_mv.saturating_sub(band.empty_mv));
    let pct = ((mv * 100).div_euclid(width)).min(100);
    // `pct` is already capped, so the fallback below is unreachable.
    u8::try_from(pct).unwrap_or(100)
}

/// The completed discharge cycles in `history`: one whole
/// 100-percentage-point drop of the reported level counts as one.
fn estimated_cycles(history: &[DischargeSample]) -> u32 {
    history
        .windows(2)
        .map(|pair| u32::from(pair[0].level_pct.saturating_sub(pair[1].level_pct)))
        .sum::<u32>()
        / 100
}

/// The level range the cell has been seen across: the distance between the
/// highest and the lowest reported percentage.
fn level_span_pct(history: &[DischargeSample]) -> u8 {
    let (min, max) = history
        .iter()
        .map(|s| s.level_pct)
        .fold((u8::MAX, 0u8), |(min, max), level| {
            (min.min(level), max.max(level))
        });
    max.saturating_sub(min)
}

/// Whether any sample shows the cell at the bottom of its band while still
/// reporting at least [`EARLY_CUTOFF_LEVEL_PCT`]: the cell cuts off early.
fn cuts_off_early(history: &[DischargeSample], band: CellBand) -> bool {
    history.iter().any(|s| {
        s.level_pct >= EARLY_CUTOFF_LEVEL_PCT
            && normalized_pct(s.voltage_mv, band) <= EARLY_CUTOFF_SPAN_PCT
    })
}

/// Estimates the health of one rechargeable cell.
///
/// - `level_pct`: the charge percentage the device reports, clamped to
///   `0..=100`.
/// - `voltage_mv`: the terminal voltage of the current reading; when `None`,
///   the most recent sample of `history` stands in.
/// - `band`: the cell's usable voltage band — both ends are supplied by the
///   caller, this module holds no nominal values.
/// - `history`: the discharge observations gathered since pairing, oldest
///   first.
/// - `source`: where the readings came from.
///
/// The verdict answers whether the reported charge agrees with the terminal
/// voltage, normalized through [`CellBand`]; when the evidence is too thin
/// (empty history, fewer samples than the module requires, a flat level
/// range, an invalid band, or no voltage), the verdict is
/// [`BatteryHealthVerdict::Unknown`] and the estimate fields stay honest
/// about what they could not compute.
#[must_use]
pub fn evaluate(
    level_pct: u8,
    voltage_mv: Option<u16>,
    band: CellBand,
    history: &[DischargeSample],
    source: HealthSource,
) -> BatteryHealth {
    let level_pct = level_pct.min(100);
    let voltage_mv = voltage_mv.or_else(|| history.last().map(|s| s.voltage_mv));
    let est_capacity_pct = voltage_mv
        .filter(|_| band.width_mv() > 0)
        .map(|v| normalized_pct(v, band).min(level_pct));

    let verdict = match (band.width_mv() > 0, history, voltage_mv) {
        (false, _, _) | (_, _, None) => BatteryHealthVerdict::Unknown,
        (true, samples, Some(voltage)) => {
            if samples.len() < MIN_SAMPLES || level_span_pct(samples) < MIN_LEVEL_SPAN_PCT {
                BatteryHealthVerdict::Unknown
            } else if cuts_off_early(samples, band) {
                BatteryHealthVerdict::Degraded
            } else {
                let shortfall = level_pct.saturating_sub(normalized_pct(voltage, band));
                if shortfall > DEGRADED_SHORTFALL_PCT {
                    BatteryHealthVerdict::Degraded
                } else if shortfall > FAIR_SHORTFALL_PCT {
                    BatteryHealthVerdict::Fair
                } else {
                    BatteryHealthVerdict::Good
                }
            }
        }
    };

    BatteryHealth {
        level_pct,
        voltage_mv,
        est_capacity_pct,
        est_cycles: estimated_cycles(history),
        verdict,
        source,
    }
}

/// The health estimate for one battery reading the device inventory carries.
///
/// The inventory carries no terminal voltage and no discharge history yet, so
/// the verdict is the module's honest [`BatteryHealthVerdict::Unknown`]: the
/// comparison is refused, the estimate fields stay `None`, and no band or
/// nominal value is invented. `None` (no reading) is the same `Unknown` with a
/// zero level. Both the CLI and the GUI present a reading through this
/// function, so they cannot disagree about what the inventory proves.
#[must_use]
pub fn from_reading(level_pct: Option<u8>) -> BatteryHealth {
    evaluate(
        level_pct.unwrap_or(0),
        None,
        // A zero-width band is the module's own "no band to compare" input:
        // it refuses the verdict exactly like a missing voltage would.
        CellBand {
            full_mv: 0,
            empty_mv: 0,
        },
        &[],
        HealthSource::Device,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The fixture band: these ends exist for the fixtures only — the module
    /// itself ships no defaults.
    const BAND: CellBand = CellBand {
        full_mv: 4200,
        empty_mv: 3300,
    };

    fn sample(level_pct: u8, voltage_mv: u16) -> DischargeSample {
        DischargeSample {
            level_pct,
            voltage_mv,
        }
    }

    /// A healthy cell's history: a clean discharge spread across the band.
    fn healthy_history() -> Vec<DischargeSample> {
        vec![
            sample(100, 4180),
            sample(85, 4050),
            sample(70, 3950),
            sample(55, 3860),
            sample(40, 3760),
        ]
    }

    #[test]
    fn a_discharge_reading_that_agrees_is_good() {
        let health = evaluate(
            40,
            Some(3750),
            BAND,
            &healthy_history(),
            HealthSource::Device,
        );
        assert_eq!(health.verdict, BatteryHealthVerdict::Good);
        assert_eq!(health.level_pct, 40);
        assert_eq!(health.voltage_mv, Some(3750));
        // min(level 40, normalized 50) = 40.
        assert_eq!(health.est_capacity_pct, Some(40));
        assert_eq!(health.source, HealthSource::Device);
    }

    #[test]
    fn a_level_above_what_its_voltage_supports_is_fair() {
        let health = evaluate(
            50,
            Some(3525),
            BAND,
            &healthy_history(),
            HealthSource::Device,
        );
        // normalized(3525) = 25, so the shortfall is 50 - 25 = 25, inside the
        // fair band.
        assert_eq!(health.verdict, BatteryHealthVerdict::Fair);
        assert_eq!(health.est_capacity_pct, Some(25));
    }

    #[test]
    fn a_level_far_above_what_its_voltage_supports_is_degraded() {
        let health = evaluate(
            80,
            Some(3420),
            BAND,
            &healthy_history(),
            HealthSource::Device,
        );
        // normalized(3420) = 13, so the shortfall is 80 - 13 = 67, far past
        // DEGRADED_SHORTFALL_PCT.
        assert_eq!(health.verdict, BatteryHealthVerdict::Degraded);
    }

    #[test]
    fn a_cell_that_cuts_off_early_cutoff_is_degraded() {
        let history = vec![
            sample(100, 4180),
            sample(85, 4050),
            sample(70, 3970),
            sample(30, 3340),
        ];
        // The last sample sits at the bottom of the band while still reporting
        // 30%; its voltage stands in for the missing current reading.
        let health = evaluate(30, None, BAND, &history, HealthSource::Device);
        assert_eq!(health.voltage_mv, Some(3340));
        // The early cutoff holds even though the current reading alone would
        // only be fair.
        assert_eq!(health.verdict, BatteryHealthVerdict::Degraded);
    }

    #[test]
    fn an_empty_history_is_unknown() {
        let health = evaluate(50, Some(3700), BAND, &[], HealthSource::Device);
        assert_eq!(health.verdict, BatteryHealthVerdict::Unknown);
        // The reading itself still produces an estimate.
        assert_eq!(health.est_capacity_pct, Some(44));
        assert_eq!(health.est_cycles, 0);
    }

    #[test]
    fn an_unknown_history_produces_an_unknown_verdict() {
        // Two samples: too few to compare a voltage against.
        let history = vec![sample(85, 4050), sample(70, 3950)];
        assert_eq!(
            evaluate(70, None, BAND, &history, HealthSource::Device).verdict,
            BatteryHealthVerdict::Unknown
        );
        // A flat level range: the cell never left its initial charge range.
        let flat = vec![sample(80, 4000), sample(78, 3980), sample(75, 3950)];
        assert_eq!(
            evaluate(78, None, BAND, &flat, HealthSource::Device).verdict,
            BatteryHealthVerdict::Unknown
        );
        // No voltage anywhere.
        assert_eq!(
            evaluate(50, None, BAND, &[], HealthSource::Device).verdict,
            BatteryHealthVerdict::Unknown
        );
    }

    #[test]
    fn an_inverted_band_is_unknown() {
        let health = evaluate(
            50,
            Some(3600),
            CellBand {
                full_mv: 3000,
                empty_mv: 3900,
            },
            &healthy_history(),
            HealthSource::Device,
        );
        assert_eq!(health.verdict, BatteryHealthVerdict::Unknown);
        assert_eq!(health.est_capacity_pct, None);
    }

    #[test]
    fn an_empty_band_is_unknown() {
        let health = evaluate(
            50,
            Some(3600),
            CellBand {
                full_mv: 3300,
                empty_mv: 3300,
            },
            &healthy_history(),
            HealthSource::Device,
        );
        // A zero-width band cannot normalize a voltage.
        assert_eq!(health.verdict, BatteryHealthVerdict::Unknown);
        assert_eq!(health.est_capacity_pct, None);
    }

    #[test]
    fn cycles_count_whole_level_drops_only() {
        let history = vec![
            sample(100, 4180),
            sample(70, 3990),
            sample(50, 3900),
            // A recharge is not a cycle.
            sample(90, 4100),
            sample(20, 3620),
            sample(0, 3350),
        ];
        // Drops: 30 + 20 + 0 + 30 + 20 = 100 percentage points = 1 cycle.
        let health = evaluate(30, Some(3680), BAND, &history, HealthSource::Device);
        assert_eq!(health.est_cycles, 1);
        // None of the samples trip the early cutoff: the lowest-level ones sit
        // below EARLY_CUTOFF_LEVEL_PCT, and the 20% sample still reads 3620mV,
        // normalized 35.
        assert_eq!(health.verdict, BatteryHealthVerdict::Good);
    }

    #[test]
    fn an_out_of_band_voltage_clamps_to_the_edges() {
        // 4500 mV above full: the normalized charge clamps to 100.
        let high = evaluate(
            100,
            Some(4500),
            BAND,
            &healthy_history(),
            HealthSource::Device,
        );
        assert_eq!(high.level_pct, 100);
        assert_eq!(high.verdict, BatteryHealthVerdict::Good);
        // 1000 mV below empty: the normalized charge clamps to 0.
        let low = evaluate(
            5,
            Some(1000),
            BAND,
            &healthy_history(),
            HealthSource::Device,
        );
        assert_eq!(low.voltage_mv, Some(1000));
        assert_eq!(low.verdict, BatteryHealthVerdict::Good);
    }

    /// An inventory reading without a voltage or a history stays `Unknown`,
    /// and keeps the reading it did carry.
    #[test]
    fn an_inventory_reading_without_voltage_is_unknown() {
        let health = from_reading(Some(42));
        assert_eq!(health.verdict, BatteryHealthVerdict::Unknown);
        assert_eq!(health.level_pct, 42);
        assert_eq!(health.voltage_mv, None);
        assert_eq!(health.est_capacity_pct, None);
        assert_eq!(health.est_cycles, 0);
        assert_eq!(health.source, HealthSource::Device);
        // No reading at all is the same honest `Unknown` with a zero level.
        let none = from_reading(None);
        assert_eq!(none.verdict, BatteryHealthVerdict::Unknown);
        assert_eq!(none.level_pct, 0);
        assert_eq!(none.voltage_mv, None);
    }

    #[test]
    fn a_level_above_a_hundred_is_clamped() {
        let health = evaluate(
            130,
            Some(4150),
            BAND,
            &healthy_history(),
            HealthSource::Device,
        );
        assert_eq!(health.level_pct, 100);
        // normalized(4150) = 94, so the shortfall is 6: still good.
        assert_eq!(health.verdict, BatteryHealthVerdict::Good);
    }
}
