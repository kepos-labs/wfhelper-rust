//! Forward computation from the WFHelper 2.1.1 fingerprint decoder and grade table.
//! Variant-specific dispositions and base magnitudes come from the game catalog.
//! Style grades, OCR inversion and market comparisons are separate calculations.

#[cfg(test)]
mod tests {
    use super::*;

    fn encoded(fraction: f64) -> i64 {
        (fraction * 1_073_741_823.0).round() as i64
    }

    #[test]
    fn grades_invert_curses_and_reject_missing_or_out_of_range_rolls() {
        assert_eq!(roll_grade(encoded(0.974), true), Some("A+"));
        assert_eq!(roll_grade(encoded(0.976), true), Some("S"));
        assert_eq!(roll_grade(encoded(0.0), false), Some("S"));
        assert_eq!(roll_grade(encoded(1.0), false), Some("F"));
        assert_eq!(roll_grade(-1, false), None);
        assert_eq!(roll_grade(1_073_741_824, true), None);
        assert_eq!(
            overall_grade([(Some(encoded(1.0)), true), (Some(0), false)]),
            Some("S")
        );
        assert_eq!(
            overall_grade([(Some(encoded(1.0)), true), (None, false)]),
            None
        );
        assert_eq!(overall_grade([]), None);
    }

    #[test]
    fn display_values_follow_rank_stack_attenuation_and_curse_direction() {
        let rubico = DisplayInput {
            base_value: 0.016666,
            disposition: 0.7,
            raw_roll: encoded(0.95),
            buffs: 3,
            curses: 1,
            rank: 8,
            positive: true,
            unit: StatUnit::Percent,
        };
        assert_eq!(display_value(rubico), Some(107.3));
        assert_eq!(
            display_value(DisplayInput { rank: 0, ..rubico }),
            Some(11.9)
        );
        assert_eq!(
            display_value(DisplayInput {
                positive: false,
                ..rubico
            }),
            Some(-85.8)
        );
        assert_eq!(
            display_value(DisplayInput {
                base_value: -rubico.base_value,
                positive: false,
                ..rubico
            }),
            Some(85.8)
        );
        assert_eq!(display_value(DisplayInput { rank: 9, ..rubico }), None);
    }

    #[test]
    fn special_units_round_after_the_correct_conversion() {
        let input = DisplayInput {
            base_value: 0.01,
            disposition: 1.0,
            raw_roll: encoded(0.5),
            buffs: 1,
            curses: 1,
            rank: 1,
            positive: true,
            unit: StatUnit::from_tag("WeaponFactionDamageCorpus"),
        };
        assert_eq!(input.unit, StatUnit::Multiplier);
        assert_eq!(display_value(input), Some(1.38));
        assert_eq!(
            display_value(DisplayInput {
                positive: false,
                ..input
            }),
            Some(0.7)
        );
        assert_eq!(StatUnit::from_tag("WeaponPunctureDepthMod"), StatUnit::Flat);
        assert_eq!(
            StatUnit::from_tag("WeaponDamageAmountMod"),
            StatUnit::Percent
        );
    }
}
const MAX_ENCODING: i64 = 0x3fff_ffff;
const MAX_RANK: u64 = 8;
const BUFF_ATTENUATION: [f64; 6] = [0.0, 1.0, 0.66000003, 0.5, 0.40000001, 0.34999999];
const CURSE_ATTENUATION: [f64; 6] = [0.0, 1.0, 0.33000001, 0.5, 1.25, 1.5];
const GRADES: &[(f64, &str)] = &[
    (9.5, "S"),
    (7.5, "A+"),
    (5.5, "A"),
    (3.5, "A-"),
    (1.5, "B+"),
    (-1.5, "B"),
    (-3.5, "B-"),
    (-5.5, "C+"),
    (-7.5, "C"),
    (-9.5, "C-"),
];

fn fraction(raw: i64) -> Option<f64> {
    (0..=MAX_ENCODING)
        .contains(&raw)
        .then_some(raw as f64 / MAX_ENCODING as f64)
}

fn quality(raw: i64, positive: bool) -> Option<f64> {
    let roll = fraction(raw)?;
    Some(if positive { roll } else { 1.0 - roll })
}

fn letter_grade(quality: f64) -> &'static str {
    let score = -10.0 + 20.0 * quality;
    GRADES
        .iter()
        .find_map(|&(threshold, grade)| (score >= threshold).then_some(grade))
        .unwrap_or("F")
}

/// Encoded individual roll quality. Lower curse magnitude yields a higher grade.
pub fn roll_grade(raw_roll: i64, positive: bool) -> Option<&'static str> {
    quality(raw_roll, positive).map(letter_grade)
}

/// Average of the individual roll qualities. Incomplete grades remain unknown.
pub fn overall_grade(rolls: impl IntoIterator<Item = (Option<i64>, bool)>) -> Option<&'static str> {
    let mut total = 0.0;
    let mut count = 0;
    for (raw_roll, positive) in rolls {
        total += quality(raw_roll?, positive)?;
        count += 1;
    }
    (count != 0).then(|| letter_grade(total / f64::from(count)))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StatUnit {
    Percent,
    Flat,
    Multiplier,
}

impl StatUnit {
    pub fn from_tag(tag: &str) -> Self {
        match tag {
            "WeaponFactionDamageGrineer"
            | "WeaponFactionDamageCorpus"
            | "WeaponFactionDamageInfested"
            | "WeaponMeleeFactionDamageGrineer"
            | "WeaponMeleeFactionDamageCorpus"
            | "WeaponMeleeFactionDamageInfested"
            | "WeaponMeleeComboInitialBonusMod" => Self::Multiplier,
            "ComboDurationMod" | "WeaponMeleeRangeIncMod" | "WeaponPunctureDepthMod" => Self::Flat,
            _ => Self::Percent,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct DisplayInput {
    pub base_value: f64,
    pub disposition: f64,
    pub raw_roll: i64,
    pub buffs: usize,
    pub curses: usize,
    pub rank: u64,
    pub positive: bool,
    pub unit: StatUnit,
}

// Math.round in the upstream decoder rounds half values toward positive infinity.
fn round(value: f64) -> f64 {
    let lower = value.floor();
    lower + f64::from(value - lower >= 0.5)
}

pub fn display_value(input: DisplayInput) -> Option<f64> {
    let DisplayInput {
        base_value,
        disposition,
        raw_roll,
        buffs,
        curses,
        rank,
        positive,
        unit,
    } = input;
    if rank > MAX_RANK
        || !base_value.is_finite()
        || base_value == 0.0
        || !disposition.is_finite()
        || disposition <= 0.0
        || buffs == 0
        || (!positive && curses == 0)
    {
        return None;
    }
    let roll = fraction(raw_roll)?;
    let attenuation = 1.5 * disposition * 10.0;
    let roll_multiplier = 0.9 + (1.1 - 0.9) * roll;
    let buff_scale = BUFF_ATTENUATION[buffs.min(BUFF_ATTENUATION.len() - 1)];
    let curse_scale = BUFF_ATTENUATION[curses.min(BUFF_ATTENUATION.len() - 1)];
    let curse_by_buffs = CURSE_ATTENUATION[buffs.min(CURSE_ATTENUATION.len() - 1)];
    let ranks = (rank + 1) as f64;
    let raw = if positive {
        base_value
            * attenuation
            * 1.25_f64.powf(curses as f64)
            * roll_multiplier
            * buff_scale
            * ranks
    } else {
        base_value.abs() * attenuation * roll_multiplier * curse_by_buffs * curse_scale * ranks
    };
    let magnitude = match unit {
        StatUnit::Percent => round(raw * 1000.0) / 10.0,
        StatUnit::Flat | StatUnit::Multiplier => round(raw * 100.0) / 100.0,
    };
    let displayed = match unit {
        StatUnit::Multiplier if positive => round((1.0 + magnitude) * 100.0) / 100.0,
        StatUnit::Multiplier => round((1.0 - magnitude) * 100.0) / 100.0,
        _ if !positive && base_value > 0.0 => -magnitude,
        _ => magnitude,
    };
    displayed.is_finite().then_some(displayed)
}
