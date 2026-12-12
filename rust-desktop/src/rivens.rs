use serde_json::Value;
use std::{borrow::Cow, collections::BTreeMap};

#[path = "riven_syllables.rs"]
mod syllables;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RivenState {
    Unveiled,
    Veiled,
    VeiledStack,
    Unknown,
}

impl RivenState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Unveiled => "Dévoilé",
            Self::Veiled => "Voilé",
            Self::VeiledStack => "Pile voilée",
            Self::Unknown => "État inconnu",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Riven {
    pub item_type: String,
    pub item_id: Option<String>,
    pub kind: &'static str,
    pub state: RivenState,
    pub quantity: u64,
    pub weapon: Option<String>,
    pub rank: Option<u64>,
    pub rerolls: Option<u64>,
    pub mastery: Option<u64>,
    pub polarity: Option<String>,
    pub challenge: Option<Challenge>,
    pub stats: Vec<Attribute>,
}

#[derive(Clone, Debug)]
pub struct Challenge {
    pub kind: Option<String>,
    pub progress: Option<u64>,
    pub required: Option<u64>,
    pub complication: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Attribute {
    pub tag: String,
    pub positive: bool,
    /// Encoded roll from the snapshot. Display values need disposition, rank and stat data.
    pub raw_roll: Option<i64>,
}

// WFHelper 06fa6897, services/rivenData.ts generateRivenSuffix (MIT).
// Sort a copy, keeping the original attribute order on the card.
impl Riven {
    pub fn generated_name(&self) -> Option<String> {
        if self.state != RivenState::Unveiled {
            return None;
        }
        let pool = match self.kind {
            "Fusil" => 0,
            "Fusil à pompe" => 1,
            "Pistolet" | "Kitgun" => 2,
            "Mêlée" | "Zaw" => 3,
            "Arch-fusil" => 4,
            _ => return None,
        };
        let mut buffs = Vec::new();
        for stat in self.stats.iter().filter(|stat| stat.positive) {
            let tag = match (pool, stat.tag.as_str()) {
                (3, "WeaponDamageAmountMod") => "WeaponMeleeDamageMod",
                (3, "WeaponFactionDamageCorpus") => "WeaponMeleeFactionDamageCorpus",
                (3, "WeaponFactionDamageGrineer") => "WeaponMeleeFactionDamageGrineer",
                (3, "WeaponFactionDamageInfested") => "WeaponMeleeFactionDamageInfested",
                (_, tag) => tag,
            };
            let (prefix, suffix, values) = syllables::lookup(tag)?;
            if values[pool] == 0.0 {
                return None;
            }
            buffs.push((stat.raw_roll?, values[pool], prefix, suffix));
        }
        buffs.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.total_cmp(&b.1)));
        let (last, prefixes) = buffs.split_last()?;
        let mut name = if prefixes.is_empty() {
            last.2.to_owned()
        } else {
            prefixes
                .iter()
                .map(|b| b.2)
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("-")
        };
        name.get_mut(..1)?.make_ascii_uppercase();
        name.push_str(last.3);
        Some(name)
    }
}

fn kind(item_type: &str) -> Option<&'static str> {
    let name = item_type.rsplit('/').next()?;
    let label = match name {
        "LotusRifleRandomModRare" | "RawRifleRandomMod" => "Fusil",
        "LotusShotgunRandomModRare" | "RawShotgunRandomMod" => "Fusil à pompe",
        "LotusPistolRandomModRare" | "RawPistolRandomMod" => "Pistolet",
        "PlayerMeleeWeaponRandomModRare" | "RawMeleeRandomMod" => "Mêlée",
        "LotusArchgunRandomModRare" | "RawArchgunRandomMod" => "Arch-fusil",
        "LotusModularPistolRandomModRare" | "RawModularPistolRandomMod" => "Kitgun",
        "LotusModularMeleeRandomModRare" | "RawModularMeleeRandomMod" => "Zaw",
        _ if item_type.starts_with("/Lotus/Upgrades/Mods/Randomized/")
            && (name.ends_with("RandomModRare") || name.ends_with("RandomMod")) =>
        {
            "Type inconnu"
        }
        _ => return None,
    };
    Some(label)
}

fn text(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)?
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .map(str::to_owned)
}

fn fingerprint(value: &Value) -> Option<Cow<'_, Value>> {
    if value.is_object() {
        return Some(Cow::Borrowed(value));
    }
    let mut decoded: Value = serde_json::from_str(value.as_str()?).ok()?;
    if let Some(inner) = decoded.as_str() {
        decoded = serde_json::from_str(inner).ok()?;
    }
    decoded.is_object().then_some(Cow::Owned(decoded))
}

fn individual(entry: &Value, item_type: &str, kind: &'static str) -> Riven {
    let decoded = entry.get("UpgradeFingerprint").and_then(fingerprint);
    let fp = decoded.as_deref().unwrap_or(&Value::Null);
    let weapon = text(fp, "compat");
    let challenge = fp
        .get("challenge")
        .filter(|value| value.is_object())
        .map(|value| Challenge {
            kind: text(value, "Type"),
            progress: value["Progress"].as_u64(),
            required: value["Required"].as_u64(),
            complication: text(value, "Complication"),
        });
    let state = match (challenge.is_some(), weapon.is_some()) {
        (true, _) => RivenState::Veiled,
        (false, true) => RivenState::Unveiled,
        _ => RivenState::Unknown,
    };
    let mut stats = Vec::new();
    for (field, positive) in [("buffs", true), ("curses", false)] {
        if let Some(entries) = fp[field].as_array() {
            stats.extend(entries.iter().filter_map(|stat| {
                Some(Attribute {
                    tag: text(stat, "Tag")?,
                    positive,
                    raw_roll: stat["Value"].as_i64(),
                })
            }));
        }
    }
    Riven {
        item_type: item_type.to_owned(),
        item_id: text(&entry["ItemId"], "$oid").or_else(|| text(entry, "ItemId")),
        kind,
        state,
        quantity: 1,
        weapon,
        rank: match fp.get("lvl") {
            Some(value) => value.as_u64().filter(|&rank| rank <= 8),
            None if state == RivenState::Unveiled => Some(0),
            None => None,
        },
        rerolls: fp["rerolls"].as_u64(),
        mastery: fp["lvlReq"].as_u64(),
        polarity: text(fp, "pol"),
        challenge,
        stats,
    }
}

fn entries<'a>(inventory: &'a Value, key: &str) -> Result<&'a [Value], String> {
    match inventory.get(key) {
        None => Ok(&[]),
        Some(entries) => entries
            .as_array()
            .map(Vec::as_slice)
            .ok_or_else(|| format!("{key} doit être une liste")),
    }
}

fn typed_entries(entries: &[Value]) -> impl Iterator<Item = (&Value, &str, &'static str)> {
    entries.iter().filter_map(|entry| {
        let item_type = entry["ItemType"].as_str()?;
        Some((entry, item_type, kind(item_type)?))
    })
}

/// Keep every individual roll. Only raw, unrevealed items are aggregated.
pub fn project(inventory: &Value) -> Result<Vec<Riven>, String> {
    let mut rivens: Vec<_> = typed_entries(entries(inventory, "Upgrades")?)
        .map(|(entry, item_type, kind)| individual(entry, item_type, kind))
        .collect();
    let mut stacks = BTreeMap::<(&str, &'static str), u64>::new();
    for (entry, item_type, kind) in typed_entries(entries(inventory, "RawUpgrades")?) {
        let quantity = match entry.get("ItemCount") {
            None => 1,
            Some(count) => count.as_u64().ok_or("Quantité de Rivens voilés invalide")?,
        };
        let total = stacks.entry((item_type, kind)).or_default();
        *total = total
            .checked_add(quantity)
            .ok_or("Quantité de Rivens voilés trop élevée")?;
    }
    rivens.extend(
        stacks
            .into_iter()
            .filter(|(_, quantity)| *quantity > 0)
            .map(|((item_type, kind), quantity)| Riven {
                item_type: item_type.to_owned(),
                item_id: None,
                kind,
                state: RivenState::VeiledStack,
                quantity,
                weapon: None,
                rank: None,
                rerolls: None,
                mastery: None,
                polarity: None,
                challenge: None,
                stats: Vec::new(),
            }),
    );
    Ok(rivens)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn keeps_rolls_and_challenges_individual_and_only_groups_unseen_stacks() {
        let rifle = "/Lotus/Upgrades/Mods/Randomized/LotusRifleRandomModRare";
        let raw = "/Lotus/Upgrades/Mods/Randomized/RawRifleRandomMod";
        let roll = json!({
            "compat": "/Lotus/Weapons/Tenno/Rifle/Rifle",
            "lvl": 7,
            "lvlReq": 9,
            "rerolls": 12,
            "buffs": [{"Tag": "WeaponFireDamageMod", "Value": 9007199254740993_u64}],
            "curses": [{"Tag": "WeaponFireRateMod", "Value": 0}],
        });
        let inventory = json!({
            "Upgrades": [
                {"ItemType": rifle, "ItemId": {"$oid": "first"}, "UpgradeFingerprint": roll},
                {"ItemType": rifle, "ItemId": {"$oid": "second"},
                    "UpgradeFingerprint": json!(roll.to_string()).to_string()},
                {"ItemType": rifle, "UpgradeFingerprint": {
                    "challenge": {"Type": "/Lotus/Types/Challenges/Seasons/RandomizedHeadshot",
                        "Progress": 3, "Required": 40}
                }},
                {"ItemType": rifle, "UpgradeFingerprint": "not JSON"},
                {"ItemType": "/Lotus/Upgrades/Mods/OtherRandomizedReward"},
            ],
            "RawUpgrades": [
                {"ItemType": raw, "ItemCount": 4},
                {"ItemType": raw},
                {"ItemType": raw, "ItemCount": 0}
            ]
        });
        let rivens = project(&inventory).unwrap();
        assert_eq!(rivens.len(), 5);
        assert_eq!(rivens[0].state, RivenState::Unveiled);
        assert_eq!(rivens[1].state, RivenState::Unveiled);
        assert_eq!(rivens[0].quantity, 1);
        assert_eq!(rivens[0].item_id.as_deref(), Some("first"));
        assert_eq!(rivens[1].item_id.as_deref(), Some("second"));
        assert_eq!(rivens[0].stats[0].raw_roll, Some(9_007_199_254_740_993));
        assert!(!rivens[0].stats[1].positive);
        assert_eq!(rivens[2].state, RivenState::Veiled);
        assert_eq!(rivens[2].rank, None);
        assert_eq!(rivens[2].challenge.as_ref().unwrap().progress, Some(3));
        assert_eq!(rivens[3].state, RivenState::Unknown);
        assert_eq!(rivens[3].rank, None);
        assert_eq!(rivens[4].state, RivenState::VeiledStack);
        assert_eq!(rivens[4].quantity, 5);
    }

    #[test]
    fn name_ignores_curses_and_breaks_equal_rolls_by_ascending_base_value() {
        let pool = "/Lotus/Upgrades/Mods/Randomized/LotusRifleRandomModRare";
        let mut fp = json!({"compat":"/Lotus/Weapons/Tenno/Rifle/Rifle",
            "buffs":[{"Tag":"WeaponFireDamageMod","Value":100}],
            "curses":[{"Tag":"WeaponFireRateMod","Value":500}]
        });
        let name = |fp: &Value| {
            individual(&json!({"UpgradeFingerprint":fp}), pool, "Fusil").generated_name()
        };
        assert_eq!(name(&fp).as_deref(), Some("Ignipha"));
        fp["buffs"].as_array_mut().unwrap().extend([
            json!({"Tag":"WeaponCritChanceMod","Value":50}),
            json!({"Tag":"WeaponCritDamageMod","Value":50}),
        ]);
        assert_eq!(name(&fp).as_deref(), Some("Igni-acricron"));
        fp["buffs"][0]["Value"] = Value::Null;
        assert_eq!(name(&fp), None);
    }

    #[test]
    fn malformed_stack_count_does_not_invent_inventory() {
        let raw = "/Lotus/Upgrades/Mods/Randomized/RawRifleRandomMod";
        for invalid in [json!(-1), json!(1.5), json!("3"), Value::Null] {
            assert!(
                project(&json!({"RawUpgrades":[{"ItemType": raw, "ItemCount": invalid}]})).is_err()
            );
        }
    }
}
