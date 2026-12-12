//! Standing and rank bands from WFHelper's bundled Public Export catalog.

use serde_json::Value;
use std::{collections::BTreeMap, sync::LazyLock};

static CATALOG: LazyLock<Result<Vec<Meta>, String>> = LazyLock::new(|| {
    let value: Value = serde_json::from_str(include_str!("../../src/data/syndicateRanks.json"))
        .map_err(|error| error.to_string())?;
    let syndicates = value["syndicates"]
        .as_array()
        .ok_or("Catalogue des syndicats invalide")?;
    syndicates.iter().map(Meta::parse).collect()
});

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SyndicateKind {
    Normal,
    OpenWorld,
    Other,
}

#[derive(Clone, Debug)]
pub struct SyndicateStatus {
    pub tag: String,
    pub name: String,
    pub wiki_page: String,
    pub kind: SyndicateKind,
    pub daily_bin: String,
    pub standing_known: bool,
    pub level_known: bool,
    pub level: i64,
    pub title: Option<String>,
    pub standing: i64,
    pub next_level: Option<i64>,
    pub standing_to_next: u64,
    pub tier_start: i64,
    pub tier_end: i64,
    pub initiated: bool,
    pub daily_remaining: Option<u64>,
    pub steps: Vec<RankStep>,
    pub opposed: Vec<String>,
}

impl SyndicateStatus {
    pub fn progress_percent(&self) -> f64 {
        let span = self.tier_end as f64 - self.tier_start as f64;
        if span <= 0.0 {
            return 100.0;
        }
        let progress = self.standing as f64 - self.tier_start as f64;
        (progress / span).clamp(0.0, 1.0) * 100.0
    }
}

#[derive(Clone, Debug)]
pub struct SyndicateReport {
    pub daily_cap: Option<u64>,
    pub credits: Option<u64>,
    pub rows: Vec<SyndicateStatus>,
}

#[derive(Clone, Debug)]
pub struct SacrificeItem {
    pub item_type: String,
    pub name: String,
    pub count: u64,
}

#[derive(Clone, Debug)]
pub struct RankStep {
    pub level: i64,
    pub title: Option<String>,
    pub standing_needed: u64,
    pub credits: u64,
    pub items: Vec<SacrificeItem>,
    pub initiation: bool,
}

#[derive(Default)]
struct Sacrifice {
    credits: u64,
    items: Vec<SacrificeItem>,
}

impl Sacrifice {
    fn parse(value: Option<&Value>) -> Result<Self, String> {
        let Some(value) = value else {
            return Ok(Self::default());
        };
        let credits = value["credits"]
            .as_u64()
            .ok_or("Coût en crédits invalide")?;
        let items = value["items"]
            .as_array()
            .ok_or("Liste des sacrifices invalide")?;
        let items = items
            .iter()
            .map(|row| {
                Ok(SacrificeItem {
                    item_type: required_text(row, "itemType")?,
                    name: required_text(row, "name")?,
                    count: row["count"]
                        .as_u64()
                        .ok_or("Quantité de sacrifice invalide")?,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        Ok(Self { credits, items })
    }
}

struct Title {
    name: String,
    min: i64,
    max: i64,
    sacrifice: Sacrifice,
}

struct Meta {
    tag: String,
    name: String,
    wiki_page: String,
    kind: SyndicateKind,
    daily_bin: String,
    daily_field: String,
    titles: BTreeMap<i64, Title>,
    initiation: Option<Sacrifice>,
    opposed: Vec<String>,
}

impl Meta {
    fn parse(value: &Value) -> Result<Self, String> {
        let mut titles = BTreeMap::new();
        for title in value["titles"]
            .as_array()
            .ok_or("Titres de syndicat invalides")?
        {
            let level = title["level"]
                .as_i64()
                .ok_or("Niveau de syndicat invalide")?;
            let min = title["minStanding"]
                .as_i64()
                .ok_or("Seuil inférieur invalide")?;
            let max = title["maxStanding"]
                .as_i64()
                .ok_or("Seuil supérieur invalide")?;
            if min > max || titles.contains_key(&level) {
                return Err("Doublon ou intervalle de syndicat invalide".into());
            }
            titles.insert(
                level,
                Title {
                    name: required_text(title, "name")?,
                    min,
                    max,
                    sacrifice: Sacrifice::parse(title.get("sacrifice"))?,
                },
            );
        }
        if !titles.contains_key(&1) {
            return Err("Le premier rang du syndicat est absent".into());
        }
        let kind = match value["kind"].as_str() {
            Some("normal") => SyndicateKind::Normal,
            Some("openWorld") => SyndicateKind::OpenWorld,
            Some("other") => SyndicateKind::Other,
            _ => return Err("Type de syndicat inconnu dans le catalogue".into()),
        };
        Ok(Self {
            tag: required_text(value, "tag")?,
            name: required_text(value, "name")?,
            wiki_page: required_text(value, "wikiPage")?,
            kind,
            daily_bin: required_text(value, "dailyBin")?,
            daily_field: required_text(value, "dailyField")?,
            titles,
            initiation: value
                .get("initiation")
                .map(|entry| Sacrifice::parse(Some(entry)))
                .transpose()?,
            opposed: value["alignments"]
                .as_object()
                .into_iter()
                .flatten()
                .filter(|(_, factor)| factor.as_f64().is_some_and(|factor| factor < 0.0))
                .map(|(tag, _)| tag.clone())
                .collect(),
        })
    }

    fn threshold(&self, level: i64) -> Option<i64> {
        self.titles
            .get(&level)
            .map(|title| title.min)
            // Rank 0 has no catalog title. The aligned six reach it at the end of rank -1.
            .or_else(|| {
                level
                    .checked_sub(1)
                    .and_then(|below| self.titles.get(&below))
                    .map(|title| title.max)
            })
            .or_else(|| (level == 0).then_some(0))
    }

    fn status(
        &self,
        inventory: &Value,
        entry: &Value,
        affiliations_present: bool,
    ) -> SyndicateStatus {
        // An unlisted faction starts neutral. A partial affiliation is not a new faction.
        let (level, standing) = if entry.is_null() && affiliations_present {
            (Some(0), Some(0))
        } else {
            (integer(&entry["Title"]), integer(&entry["Standing"]))
        };
        let level_known = affiliations_present && level.is_some();
        let standing_known = level_known && standing.is_some();
        let level = level.unwrap_or(0);
        let standing = standing.unwrap_or(0);
        let title = self.titles.get(&level);
        let top = self.titles.last_key_value().map_or(0, |(&top, _)| top);
        let next_level = (level < top).then(|| level + 1);
        let next_threshold = next_level.and_then(|next| self.threshold(next));
        let tier_start = self.threshold(level).unwrap_or(0);
        let tier_end = next_threshold
            .or_else(|| title.map(|title| title.max))
            .unwrap_or(tier_start);
        let initiated = entry["Initiated"].as_bool().unwrap_or(false);
        SyndicateStatus {
            tag: self.tag.clone(),
            name: self.name.clone(),
            wiki_page: self.wiki_page.clone(),
            kind: self.kind,
            daily_bin: self.daily_bin.clone(),
            standing_known,
            level_known,
            level,
            title: title.map(|title| title.name.clone()),
            standing,
            next_level,
            standing_to_next: next_threshold
                .filter(|&target| target > standing)
                .map_or(0, |target| target.abs_diff(standing)),
            tier_start,
            tier_end,
            initiated,
            daily_remaining: integer(&inventory[&self.daily_field])
                .and_then(|value| u64::try_from(value).ok()),
            // Sacrifices depend on rank and initiation, not current standing.
            steps: if level_known {
                self.steps(level, standing, initiated, top)
            } else {
                Vec::new()
            },
            opposed: self.opposed.clone(),
        }
    }

    fn steps(&self, level: i64, standing: i64, initiated: bool, top: i64) -> Vec<RankStep> {
        let mut steps = Vec::new();
        let mut reached = standing;
        // A malformed very negative snapshot rank is kept visible but cannot
        // make us iterate across values outside the catalog.
        let earliest = self
            .titles
            .first_key_value()
            .map_or(0, |(&first, _)| first.min(0));
        let start = level.saturating_add(1).max(earliest);
        for rank in start..=top {
            let Some(threshold) = self.threshold(rank) else {
                continue;
            };
            let initiation = (!initiated && rank == 1)
                .then_some(self.initiation.as_ref())
                .flatten();
            let charge = self
                .titles
                .get(&if rank <= 0 { rank - 1 } else { rank })
                .map(|title| &title.sacrifice);
            let mut credits: u64 = 0;
            let mut items = BTreeMap::<&str, SacrificeItem>::new();
            for sacrifice in initiation.into_iter().chain(charge) {
                credits = credits.saturating_add(sacrifice.credits);
                for item in &sacrifice.items {
                    items
                        .entry(item.item_type.as_str())
                        .and_modify(|previous| {
                            previous.count = previous.count.saturating_add(item.count);
                        })
                        .or_insert_with(|| item.clone());
                }
            }
            steps.push(RankStep {
                level: rank,
                title: self.titles.get(&rank).map(|title| title.name.clone()),
                standing_needed: if threshold > reached {
                    threshold.abs_diff(reached)
                } else {
                    0
                },
                credits,
                items: items.into_values().collect(),
                initiation: initiation.is_some(),
            });
            reached = threshold;
        }
        steps
    }
}

fn required_text(value: &Value, key: &str) -> Result<String, String> {
    value[key]
        .as_str()
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| format!("{key} manque dans le catalogue des syndicats"))
}

fn unbox(value: &Value) -> &Value {
    [
        "$numberInt",
        "$numberLong",
        "$numberDouble",
        "$numberDecimal",
        "$numberFloat",
    ]
    .into_iter()
    .find_map(|key| value.get(key))
    .unwrap_or(value)
}

fn numeric(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str()?.trim().parse::<f64>().ok())
        .filter(|value| value.is_finite())
}

fn integer(value: &Value) -> Option<i64> {
    let value = unbox(value);
    value
        .as_i64()
        .or_else(|| value.as_str()?.trim().parse::<i64>().ok())
        .or_else(|| {
            let number = numeric(value)?;
            ((i64::MIN as f64..i64::MAX as f64).contains(&number) && number.fract() == 0.0)
                .then_some(number as i64)
        })
}

static ACTIVE: std::sync::OnceLock<Vec<Meta>> = std::sync::OnceLock::new();

fn verified_ranks(value: &Value) -> Result<Vec<Meta>, String> {
    let defaults = CATALOG.as_ref().map_err(Clone::clone)?;
    let rows = value.as_object().ok_or("Catalogue de rangs invalide")?;
    if rows.len() != defaults.len() { return Err("Liste des syndicats incomplète".into()); }
    defaults.iter().map(|base| {
        let next = Meta::parse(&value[&base.tag])?;
        if next.tag != base.tag || next.daily_bin != base.daily_bin ||
           next.daily_field != base.daily_field || next.kind != base.kind ||
           !base.titles.keys().all(|rank|next.titles.contains_key(rank)) {
            return Err("Correspondance de syndicat invalide".into());
        }
        Ok(next)
    }).collect()
}

pub fn validate_ranks(value: &Value) -> Result<(), String> {
    verified_ranks(value).map(drop)
}

pub fn activate_ranks(value: &Value) -> Result<(), String> {
    let _ = ACTIVE.set(verified_ranks(value)?);
    Ok(())
}

fn current() -> Result<&'static Vec<Meta>, String> {
    ACTIVE.get().map(Ok).unwrap_or_else(|| CATALOG.as_ref().map_err(Clone::clone))
}

/// The public export's English search title for an exact rank or initiation sacrifice.
pub fn sacrifice_name(id: &str) -> Option<&'static str> {
    let catalogue = current().ok()?;
    let mut names = catalogue
        .iter()
        .flat_map(|meta| {
            meta.initiation
                .iter()
                .chain(meta.titles.values().map(|title| &title.sacrifice))
        })
        .flat_map(|sacrifice| &sacrifice.items)
        .filter(|item| item.item_type == id)
        .map(|item| item.name.as_str());
    let first = names.next()?;
    names
        .all(|name| first.eq_ignore_ascii_case(name))
        .then_some(first)
}

/// Join the catalog with a previously acquired local inventory snapshot.
pub fn report(inventory: &Value) -> Result<SyndicateReport, String> {
    let catalog = current()?;
    let mut affiliations = BTreeMap::new();
    let entries = inventory["Affiliations"].as_array();
    if let Some(entries) = entries {
        for entry in entries {
            if let Some(tag) = entry["Tag"].as_str() {
                affiliations.entry(tag).or_insert(entry);
            }
        }
    }
    let daily_cap = integer(&inventory["PlayerLevel"])
        .and_then(|level| u64::try_from(level).ok())
        .and_then(|level| level.checked_mul(500))
        .and_then(|bonus| 16_000_u64.checked_add(bonus));
    let rows = catalog
        .iter()
        .map(|meta| {
            let entry = affiliations
                .get(meta.tag.as_str())
                .copied()
                .unwrap_or(&Value::Null);
            meta.status(inventory, entry, entries.is_some())
        })
        .collect();
    let credits = integer(&inventory["RegularCredits"]).and_then(|value| u64::try_from(value).ok());
    Ok(SyndicateReport {
        daily_cap,
        credits,
        rows,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn faction_rank_contract_matches_wfhelper_2_1_1() {
        // The FNV-1a digests were generated independently with v2.1.1's
        // syndicateStatus, planSteps and dailyStandingCap on the cases below.
        let expected = include_str!("syndicates-v2.1.1.tsv");
        let catalog = CATALOG.as_ref().unwrap();
        assert_eq!(catalog.len(), expected.lines().count());
        for (faction, line) in catalog.iter().zip(expected.lines()) {
            let (tag, digest) = line.split_once('\t').unwrap();
            assert_eq!(faction.tag, tag);
            let top = *faction.titles.last_key_value().unwrap().0;
            let bottom = (*faction.titles.first_key_value().unwrap().0).min(0);
            let mut cases = Vec::new();
            for level in bottom..=top {
                let min = faction.threshold(level).unwrap();
                let max = faction
                    .threshold(level + 1)
                    .or_else(|| faction.titles.get(&level).map(|title| title.max))
                    .unwrap();
                for standing in [min, max] {
                    for initiated in [false, true] {
                        let input = json!({
                            "PlayerLevel": {"$numberInt":"20"},
                            (faction.daily_field.clone()): if initiated { 4_000 } else { 0 },
                            "Affiliations": [{
                                "Tag": tag, "Title": level, "Standing": {"$numberLong":standing.to_string()},
                                "Initiated": initiated,
                            }],
                        });
                        let report = report(&input).unwrap();
                        let row = report.rows.iter().find(|row| row.tag == tag).unwrap();
                        assert!(
                            row.standing_known,
                            "{tag} level {level} standing {standing}"
                        );
                        cases.push(json!([
                            report.daily_cap,
                            row.daily_bin,
                            row.daily_remaining,
                            row.level,
                            row.title,
                            row.standing,
                            row.next_level,
                            row.standing_to_next,
                            row.tier_start,
                            row.tier_end,
                            row.initiated,
                            row.opposed,
                            row.steps
                                .iter()
                                .map(|step| json!([
                                    step.level,
                                    step.title,
                                    step.standing_needed,
                                    step.credits,
                                    step.initiation,
                                    step.items
                                        .iter()
                                        .map(|item| json!([item.item_type, item.name, item.count]))
                                        .collect::<Vec<_>>(),
                                ]))
                                .collect::<Vec<_>>()
                        ]));
                    }
                }
            }
            let canonical = serde_json::to_string(&cases).unwrap();
            let hash = canonical
                .bytes()
                .fold(0xcbf29ce484222325_u64, |hash, byte| {
                    (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
                });
            assert_eq!(
                format!("{hash:016x}"),
                digest,
                "{tag} rank plan differs from v2.1.1"
            );
        }
    }

    #[test]
    fn computes_negative_and_neutral_tiers_from_bundled_thresholds() {
        let report = report(&json!({
            "PlayerLevel": "20",
            "DailyAffiliation": {"$numberInt":"4000"},
            "DailyAffiliationVentkids": 0,
            "Affiliations": [
                {"Tag":"ArbitersSyndicate","Standing":{"$numberLong":"30000"},"Title":2,"Initiated":true},
                {"Tag":"RedVeilSyndicate","Standing":-20000,"Title":-1},
                {"Tag":"NewLokaSyndicate","Standing":2000,"Title":0}
            ]
        })).unwrap();
        assert_eq!(report.daily_cap, Some(26000));
        let row = |tag: &str| report.rows.iter().find(|row| row.tag == tag).unwrap();
        let arbiters = row("ArbitersSyndicate");
        assert_eq!(
            (arbiters.level, arbiters.standing, arbiters.next_level),
            (2, 30000, Some(3))
        );
        assert_eq!(arbiters.title.as_deref(), Some("Authentic"));
        assert_eq!(arbiters.standing_to_next, 41000);
        assert!(arbiters.initiated);
        let red_veil = row("RedVeilSyndicate");
        assert_eq!((red_veil.tier_start, red_veil.tier_end), (-27000, -5000));
        assert_eq!(red_veil.standing_to_next, 15000);
        assert_eq!(red_veil.daily_remaining, Some(4000));
        assert_eq!(red_veil.daily_bin, arbiters.daily_bin);
        let new_loka = row("NewLokaSyndicate");
        assert_eq!((new_loka.tier_start, new_loka.tier_end), (-5000, 5000));
        assert_eq!(new_loka.progress_percent(), 70.0);
        let ventkids = row("VentKidsSyndicate");
        assert_eq!(
            (
                ventkids.level,
                ventkids.tier_start,
                ventkids.standing_to_next
            ),
            (0, 0, 5000)
        );
        assert_eq!(ventkids.daily_remaining, Some(0));
    }

    #[test]
    fn max_rank_keeps_current_band_and_missing_daily_pool() {
        let report = report(&json!({
            "Affiliations": [{"Tag":"NecraloidSyndicate","Standing":145000,"Title":3}]
        }))
        .unwrap();
        let row = report
            .rows
            .iter()
            .find(|row| row.tag == "NecraloidSyndicate")
            .unwrap();
        assert_eq!(row.kind, SyndicateKind::OpenWorld);
        assert_eq!(row.next_level, None);
        assert_eq!(row.standing_to_next, 0);
        assert_eq!(row.daily_remaining, None);
        assert_eq!(row.progress_percent(), 100.0);
    }

    #[test]
    fn partial_exports_distinguish_unknown_standing_and_cap_from_measured_zero() {
        let missing = report(&json!({"DailyAffiliation": 12000})).unwrap();
        assert_eq!(missing.daily_cap, None);
        let row = &missing.rows[0];
        assert!(!row.standing_known);
        assert!(row.steps.is_empty());
        assert_eq!(row.daily_remaining, Some(12000));

        let observed = report(&json!({
            "PlayerLevel": {"$numberInt":"0"},
            "Affiliations": [
                {"Tag":"ArbitersSyndicate","Standing":{},"Title":1},
                {"Tag":"CephalonSudaSyndicate","Title":1},
                {"Tag":"RedVeilSyndicate","Standing":0,"Title":0},
                {"Tag":"SteelMeridianSyndicate","Standing":10000},
                {"Tag":"PerrinSyndicate","Title":0},
            ]
        }))
        .unwrap();
        assert_eq!(observed.daily_cap, Some(16000));
        let row = |tag: &str| observed.rows.iter().find(|row| row.tag == tag).unwrap();
        assert!(!row("ArbitersSyndicate").standing_known);
        assert!(row("ArbitersSyndicate").level_known);
        for tag in ["ArbitersSyndicate", "CephalonSudaSyndicate"] {
            let step = &row(tag).steps[0];
            assert_eq!(step.level, 2);
            assert_eq!(row(tag).steps.iter().take(2).map(|s| s.credits).sum::<u64>(), 150_000);
            assert!(step.items.iter().any(|item| item.name == "Forma" && item.count == 1));
        }
        assert!(!row("CephalonSudaSyndicate").standing_known);
        assert!(row("RedVeilSyndicate").standing_known);
        assert_eq!(row("RedVeilSyndicate").standing, 0);
        assert!(row("NewLokaSyndicate").standing_known);
        assert!(!row("SteelMeridianSyndicate").level_known);
        assert!(row("SteelMeridianSyndicate").steps.is_empty());
        assert!(row("PerrinSyndicate").level_known);
        assert!(!row("PerrinSyndicate").standing_known);
        assert_eq!(row("CephalonSudaSyndicate").steps[1].standing_needed, 44_000);
    }

    #[test]
    fn recovering_rank_zero_then_joining_uses_each_correct_sacrifice() {
        let report = report(&json!({
            "Affiliations": [{"Tag":"ArbitersSyndicate","Standing":-20000,"Title":-1}]
        }))
        .unwrap();
        let row = report
            .rows
            .iter()
            .find(|row| row.tag == "ArbitersSyndicate")
            .unwrap();
        let zero = &row.steps[0];
        assert_eq!(
            (zero.level, zero.standing_needed, zero.credits),
            (0, 15000, 50000)
        );
        assert_eq!(zero.items[0].name, "Forma");
        assert!(!zero.initiation);
        let one = &row.steps[1];
        assert_eq!(
            (one.level, one.standing_needed, one.credits),
            (1, 10000, 40000)
        );
        assert!(one.initiation);
        assert_eq!(
            one.items
                .iter()
                .map(|item| (item.name.as_str(), item.count))
                .collect::<Vec<_>>(),
            [("Alloy Plate", 500), ("Gallium", 2)]
        );
    }
}
