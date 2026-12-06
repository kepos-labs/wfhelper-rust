use crate::mastery::MasteryItem;
use serde_json::Value;
use std::collections::BTreeMap;

const LEGENDARY_XP_PER_RANK: u64 = 147_500;
const XP_AT_RANK_30: u64 = 2_250_000;

#[derive(Debug, PartialEq, Eq)]
pub struct AccountProgress {
    pub rank: Option<u32>,
    pub total_xp: Option<u64>,
    pub xp_into_rank: Option<u64>,
    pub xp_required: Option<u64>,
    /// Tenths of a percentage point, 0 to 1,000.
    pub percent_to_next: Option<u16>,
    pub rank_test_ready: Option<bool>,
}

pub fn threshold_xp(rank: u32) -> u64 {
    let rank = u64::from(rank);
    if rank <= 30 {
        2_500 * rank * rank
    } else {
        XP_AT_RANK_30 + (rank - 30) * LEGENDARY_XP_PER_RANK
    }
}

fn uint(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| {
        let text = value.as_str()?.trim();
        if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        text.parse().ok()
    })
}

/// Reads explicit account fields. XPInfo contains gear affinity and is never
/// used here. Ambiguous values such as MasteryXP without its paired threshold
/// cannot prove either the account's total XP or its progress into this rank.
pub fn account_progress(snapshot: &Value) -> Option<AccountProgress> {
    let info = &snapshot["LevelInfo"];
    let rank = [
        &snapshot["MasteryRank"],
        &snapshot["MasteryLevel"],
        &snapshot["PlayerLevel"],
        &snapshot["PlayerRank"],
        &info["MasteryRank"],
        &info["PlayerLevel"],
    ]
    .into_iter()
    .filter_map(uint)
    .find_map(|value| u32::try_from(value).ok());
    let total_xp = [
        &snapshot["TotalMasteryXP"],
        &snapshot["TotalMasteryXp"],
        &info["TotalMasteryXP"],
    ]
    .into_iter()
    .find_map(uint);
    let mut progress = AccountProgress {
        rank,
        total_xp,
        xp_into_rank: None,
        xp_required: None,
        percent_to_next: None,
        rank_test_ready: None,
    };

    if let Some((rank, total)) = rank.zip(total_xp) {
        let current = threshold_xp(rank);
        if let (Some(next), Some(earned)) = (rank.checked_add(1), total.checked_sub(current)) {
            let required = threshold_xp(next) - current;
            progress.xp_into_rank = Some(earned);
            progress.xp_required = Some(required);
            progress.percent_to_next = Some(percent(earned, required));
            progress.rank_test_ready = Some(earned >= required);
        }
        return Some(progress);
    }

    progress.percent_to_next = [
        &snapshot["MasteryPercent"],
        &snapshot["MasteryProgressPercent"],
        &snapshot["PlayerLevelProgressPercent"],
        &info["MasteryPercent"],
        &info["ProgressPercent"],
    ]
    .into_iter()
    .find_map(|field| {
        let value = field.as_f64()?;
        (0.0..=100.0)
            .contains(&value)
            .then(|| (value * 10.0).round() as u16)
    });
    if progress.percent_to_next.is_none() {
        let pair = [
            (&info["CurrentXP"], &info["NextXP"]),
            (&snapshot["MasteryXP"], &snapshot["MasteryXPForNextRank"]),
        ]
        .into_iter()
        .find_map(|(earned, required)| {
            let pair = uint(earned).zip(uint(required))?;
            (pair.1 > 0).then_some(pair)
        });
        if let Some((earned, required)) = pair {
            progress.xp_into_rank = Some(earned);
            progress.xp_required = Some(required);
            progress.percent_to_next = Some(percent(earned, required));
        }
    }
    (rank.is_some() || total_xp.is_some() || progress.percent_to_next.is_some()).then_some(progress)
}

fn percent(earned: u64, required: u64) -> u16 {
    let scaled = u128::from(earned.min(required)) * 1_000 + u128::from(required / 2);
    (scaled / u128::from(required)) as u16
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Access {
    Owned,
    Gild,
    Claimable,
    Building,
    Buildable,
    FoundryParts,
    CraftParts,
    MarketBlueprint,
}

#[derive(Debug, Clone, Copy)]
pub struct Candidate<'a> {
    pub item_type: &'a str,
    pub name: &'a str,
    pub remaining_xp: Option<u64>,
    pub access: Option<Access>,
    pub relic_probability: Option<f64>,
    pub platinum_cost: Option<f64>,
}

#[derive(Debug, Default)]
pub struct Roadmap<'a> {
    pub easy: Vec<Candidate<'a>>,
    pub relics: Vec<Candidate<'a>>,
    pub platinum: Vec<Candidate<'a>>,
}

/// Extracts equipped-item candidates. Foundry, relic and market routes depend
/// on independently available catalog evidence supplied via Candidate.
pub fn owned_candidates<'a>(snapshot: &'a Value, items: &[MasteryItem<'a>]) -> Vec<Candidate<'a>> {
    let mut rates = BTreeMap::<&str, Option<u64>>::new();
    for (rate, collections) in [
        (
            200,
            &[
                "Suits",
                "Sentinels",
                "SpaceSuits",
                "MechSuits",
                "KubrowPets",
                "MoaPets",
                "Hoverboards",
            ][..],
        ),
        (
            100,
            &[
                "LongGuns",
                "Pistols",
                "Melee",
                "SentinelWeapons",
                "SpaceGuns",
                "SpaceMelee",
                "OperatorAmps",
            ][..],
        ),
    ] {
        for &collection in collections {
            for entry in snapshot[collection].as_array().into_iter().flatten() {
                if let Some(id) = entry["ItemType"].as_str() {
                    let id = crate::mastery::modular_mastery_id(collection, id, entry)
                        .unwrap_or_else(|| crate::mastery::canonical_mastery_id(id));
                    rates
                        .entry(id)
                        .and_modify(|previous| {
                            if *previous != Some(rate) {
                                *previous = None;
                            }
                        })
                        .or_insert(Some(rate));
                }
            }
        }
    }
    items
        .iter()
        .filter(|item| item.owned)
        .map(|item| {
            let remaining_xp = rates
                .get(item.item_type)
                .copied()
                .flatten()
                .zip(item.max_rank)
                .zip(item.mastery_xp)
                .map(|((per_rank, cap), banked)| {
                    (per_rank * u64::from(cap)).saturating_sub(u64::from(banked))
                });
            Candidate {
                item_type: item.item_type,
                name: item.item_type.rsplit('/').next().unwrap_or(item.item_type),
                remaining_xp,
                access: if item.needs_gilding {
                    Some(Access::Gild)
                } else {
                    remaining_xp.map(|_| Access::Owned)
                },
                relic_probability: None,
                platinum_cost: None,
            }
        })
        .collect()
}

fn identifier_order(a: &Candidate<'_>, b: &Candidate<'_>) -> std::cmp::Ordering {
    a.name
        .cmp(b.name)
        .then_with(|| a.item_type.cmp(b.item_type))
}

pub fn recommend<'a>(candidates: &[Candidate<'a>]) -> Roadmap<'a> {
    let mut roadmap = Roadmap::default();
    for &candidate in candidates {
        if candidate.remaining_xp == Some(0) {
            continue;
        }
        if candidate.access.is_some() {
            roadmap.easy.push(candidate);
            continue;
        }
        if candidate.remaining_xp.is_none() {
            continue;
        }
        if candidate
            .relic_probability
            .is_some_and(|chance| chance > 0.0 && chance <= 1.0)
        {
            roadmap.relics.push(candidate);
        }
        if xp_per_platinum(candidate).is_some() {
            roadmap.platinum.push(candidate);
        }
    }
    roadmap.easy.sort_by(|a, b| {
        a.access
            .cmp(&b.access)
            .then_with(|| b.remaining_xp.cmp(&a.remaining_xp))
            .then_with(|| identifier_order(a, b))
    });
    roadmap.relics.sort_by(|a, b| {
        b.relic_probability
            .unwrap_or(0.0)
            .total_cmp(&a.relic_probability.unwrap_or(0.0))
            .then_with(|| b.remaining_xp.cmp(&a.remaining_xp))
            .then_with(|| identifier_order(a, b))
    });
    roadmap.platinum.sort_by(|a, b| {
        xp_per_platinum(*b)
            .unwrap_or(0.0)
            .total_cmp(&xp_per_platinum(*a).unwrap_or(0.0))
            .then_with(|| {
                a.platinum_cost
                    .unwrap_or(f64::INFINITY)
                    .total_cmp(&b.platinum_cost.unwrap_or(f64::INFINITY))
            })
            .then_with(|| identifier_order(a, b))
    });
    roadmap
}

fn xp_per_platinum(candidate: Candidate<'_>) -> Option<f64> {
    let cost = candidate
        .platinum_cost
        .filter(|cost| cost.is_finite() && *cost > 0.0)?;
    let ratio = candidate.remaining_xp? as f64 / cost;
    ratio.is_finite().then_some(ratio)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn account_rank_remains_explicit_and_inventory_affinity_never_fills_account_progress() {
        let inventory = json!({
            "PlayerLevel": 31,
            "XPInfo": [{"ItemType": "AnyWeapon", "XP": 100_000_000}],
            "MasteryXP": 999_999
        });
        let progress = account_progress(&inventory).expect("PlayerLevel");
        assert_eq!(progress.rank, Some(31));
        assert_eq!(progress.total_xp, None);
        assert_eq!(progress.percent_to_next, None);
        assert!(account_progress(&json!({"XPInfo": inventory["XPInfo"]})).is_none());
    }

    #[test]
    fn uses_normal_and_legendary_thresholds_and_preserves_a_ready_rank_test() {
        assert_eq!(threshold_xp(29), 2_102_500);
        assert_eq!(threshold_xp(30), 2_250_000);
        assert_eq!(threshold_xp(31), 2_397_500);
        let inventory = json!({"MasteryRank":30, "TotalMasteryXP": 2_400_000});
        let progress = account_progress(&inventory).unwrap();
        assert_eq!(progress.rank, Some(30));
        assert_eq!(progress.xp_into_rank, Some(150_000));
        assert_eq!(progress.xp_required, Some(147_500));
        assert_eq!(progress.percent_to_next, Some(1_000));
        assert_eq!(progress.rank_test_ready, Some(true));
        let undercount =
            account_progress(&json!({"PlayerLevel":31,"TotalMasteryXP":2_250_000})).unwrap();
        assert_eq!(undercount.rank, Some(31));
        assert_eq!(undercount.percent_to_next, None);
    }

    #[test]
    fn sorts_access_before_xp_and_scores_only_valid_route_evidence() {
        let mut candidates = [
            (
                "ready",
                Some(Access::Claimable),
                Some(6000),
                None,
                Some(2.0),
            ),
            ("owned-low", Some(Access::Owned), Some(1000), None, None),
            ("owned-high", Some(Access::Owned), Some(5000), None, None),
            ("gild", Some(Access::Gild), None, None, None),
            ("better-platinum", None, Some(3000), Some(0.35), Some(3.0)),
            ("better-relic", None, Some(4000), Some(0.75), Some(10.0)),
            ("invalid", None, Some(4000), Some(1.1), Some(f64::NAN)),
            (
                "already-mastered",
                Some(Access::Owned),
                Some(0),
                Some(0.8),
                Some(1.0),
            ),
        ]
        .map(
            |(name, access, remaining_xp, relic_probability, platinum_cost)| Candidate {
                item_type: name,
                name,
                access,
                remaining_xp,
                relic_probability,
                platinum_cost,
            },
        );
        candidates.reverse();
        let roadmap = recommend(&candidates);
        let names = |rows: Vec<Candidate<'static>>| {
            rows.into_iter().map(|row| row.name).collect::<Vec<_>>()
        };
        assert_eq!(
            names(roadmap.easy),
            ["owned-high", "owned-low", "gild", "ready"]
        );
        assert_eq!(names(roadmap.relics), ["better-relic", "better-platinum"]);
        assert_eq!(names(roadmap.platinum), ["better-platinum", "better-relic"]);
    }

    #[test]
    fn derives_actionable_owned_xp_using_equipment_type_and_banked_rank() {
        let snapshot = json!({
            "LongGuns":[{"ItemType":"A","XP":0},{"ItemType":"B","XP":0}],
            "Suits":[{"ItemType":"C","XP":0}],
            "MoaPets":[{"ItemType":"D","XP":900000}],
            "XPInfo":[{"ItemType":"A","XP":450000}]
        });
        let items = crate::mastery::tracked(&snapshot);
        let rows = owned_candidates(&snapshot, &items);
        assert_eq!(
            rows.iter()
                .map(|row| (row.item_type, row.remaining_xp, row.access))
                .collect::<Vec<_>>(),
            [
                ("A", Some(0), Some(Access::Owned)),
                ("B", Some(3_000), Some(Access::Owned)),
                ("C", Some(6_000), Some(Access::Owned)),
                ("D", None, Some(Access::Gild)),
            ]
        );
    }
}
