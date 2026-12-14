use std::collections::BTreeMap;

use serde_json::Value;

const SUIT_COLLECTIONS: &[&str] = &[
    "Suits",
    "Sentinels",
    "SpaceSuits",
    "MechSuits",
    "KubrowPets",
    "MoaPets",
    "Hoverboards",
];
const WEAPON_COLLECTIONS: &[&str] = &[
    "LongGuns",
    "Pistols",
    "Melee",
    "SentinelWeapons",
    "SpaceGuns",
    "SpaceMelee",
    "OperatorAmps",
];

const MOA_CHASSIS: &str = "/Lotus/Types/Friendly/Pets/MoaPets/MoaPetPowerSuit";
pub const PLEXUS_ID: &str = "/Lotus/Types/Game/CrewShip/RailjackHarness";
pub const VINQUIBUS_ID: &str = "/Lotus/Weapons/Tenno/Bayonet/TnBayonetRifleWeapon";
const HOUND_WEAPONS: [&str; 3] = [
    "/Lotus/Types/Friendly/Pets/ZanukaPets/ZanukaPetMeleeWeaponIP",
    "/Lotus/Types/Friendly/Pets/ZanukaPets/ZanukaPetMeleeWeaponIS",
    "/Lotus/Types/Friendly/Pets/ZanukaPets/ZanukaPetMeleeWeaponPS",
];
pub const K_DRIVE_DECKS: [&str; 5] = [
    "/Lotus/Types/Vehicles/Hoverboard/HoverboardParts/PartComponents/HoverboardCorpusA/HoverboardCorpusADeck",
    "/Lotus/Types/Vehicles/Hoverboard/HoverboardParts/PartComponents/HoverboardCorpusB/HoverboardCorpusBDeck",
    "/Lotus/Types/Vehicles/Hoverboard/HoverboardParts/PartComponents/HoverboardCorpusC/HoverboardCorpusCDeck",
    "/Lotus/Types/Vehicles/Hoverboard/HoverboardParts/PartComponents/HoverboardInfestedB/HoverboardInfestedBDeck",
    "/Lotus/Types/Vehicles/Hoverboard/HoverboardParts/PartComponents/HoverboardSolarisA/HoverboardSolarisADeck",
];
const MOA_HEADS: [&str; 4] = [
    "/Lotus/Types/Friendly/Pets/MoaPets/MoaPetParts/MoaPetHeadLambeo",
    "/Lotus/Types/Friendly/Pets/MoaPets/MoaPetParts/MoaPetHeadMelee",
    "/Lotus/Types/Friendly/Pets/MoaPets/MoaPetParts/MoaPetHeadOloro",
    "/Lotus/Types/Friendly/Pets/MoaPets/MoaPetParts/MoaPetHeadPara",
];
const HOUND_MODELS: [(&str, &str); 3] = [
    (
        "/Lotus/Types/Friendly/Pets/ZanukaPets/ZanukaPetAPowerSuit",
        "/Lotus/Types/Friendly/Pets/ZanukaPets/ZanukaPetParts/ZanukaPetPartHeadA",
    ),
    (
        "/Lotus/Types/Friendly/Pets/ZanukaPets/ZanukaPetBPowerSuit",
        "/Lotus/Types/Friendly/Pets/ZanukaPets/ZanukaPetParts/ZanukaPetPartHeadB",
    ),
    (
        "/Lotus/Types/Friendly/Pets/ZanukaPets/ZanukaPetCPowerSuit",
        "/Lotus/Types/Friendly/Pets/ZanukaPets/ZanukaPetParts/ZanukaPetPartHeadC",
    ),
];
const DEIMOS_COMPANIONS: [&str; 6] = [
    "/Lotus/Types/Friendly/Pets/CreaturePets/ArmoredInfestedCatbrowPetPowerSuit",
    "/Lotus/Types/Friendly/Pets/CreaturePets/HornedInfestedCatbrowPetPowerSuit",
    "/Lotus/Types/Friendly/Pets/CreaturePets/MedjayPredatorKubrowPetPowerSuit",
    "/Lotus/Types/Friendly/Pets/CreaturePets/PharaohPredatorKubrowPetPowerSuit",
    "/Lotus/Types/Friendly/Pets/CreaturePets/VizierPredatorKubrowPetPowerSuit",
    "/Lotus/Types/Friendly/Pets/CreaturePets/VulpineInfestedCatbrowPetPowerSuit",
];

const MOTE_AMP: &str = "/Lotus/Weapons/Sentients/OperatorAmplifiers/SentTrainingAmplifier/OperatorTrainingAmpWeapon";
const AMP_PRISMS: [&str; 8] = [
    "/Lotus/Weapons/Corpus/OperatorAmplifiers/Set1/Barrel/CorpAmpSet1BarrelPartA",
    "/Lotus/Weapons/Corpus/OperatorAmplifiers/Set1/Barrel/CorpAmpSet1BarrelPartB",
    "/Lotus/Weapons/Corpus/OperatorAmplifiers/Set1/Barrel/CorpAmpSet1BarrelPartC",
    "/Lotus/Weapons/Sentients/OperatorAmplifiers/SentTrainingAmplifier/SentAmpTrainingBarrel",
    "/Lotus/Weapons/Sentients/OperatorAmplifiers/Set1/Barrel/SentAmpSet1BarrelPartA",
    "/Lotus/Weapons/Sentients/OperatorAmplifiers/Set1/Barrel/SentAmpSet1BarrelPartB",
    "/Lotus/Weapons/Sentients/OperatorAmplifiers/Set1/Barrel/SentAmpSet1BarrelPartC",
    "/Lotus/Weapons/Sentients/OperatorAmplifiers/Set2/Barrel/SentAmpSet2BarrelPartA",
];
const KITGUN_CHAMBERS: [&str; 6] = [
    "/Lotus/Weapons/Infested/Pistols/InfKitGun/Barrels/InfBarrelBeam/InfModularBarrelBeamPart",
    "/Lotus/Weapons/Infested/Pistols/InfKitGun/Barrels/InfBarrelEgg/InfModularBarrelEggPart",
    "/Lotus/Weapons/SolarisUnited/Secondary/SUModularSecondarySet1/Barrel/SUModularSecondaryBarrelAPart",
    "/Lotus/Weapons/SolarisUnited/Secondary/SUModularSecondarySet1/Barrel/SUModularSecondaryBarrelBPart",
    "/Lotus/Weapons/SolarisUnited/Secondary/SUModularSecondarySet1/Barrel/SUModularSecondaryBarrelCPart",
    "/Lotus/Weapons/SolarisUnited/Secondary/SUModularSecondarySet1/Barrel/SUModularSecondaryBarrelDPart",
];
const ZAW_STRIKES: [&str; 11] = [
    "/Lotus/Weapons/Ostron/Melee/ModularMelee01/Tip/TipOne",
    "/Lotus/Weapons/Ostron/Melee/ModularMelee01/Tip/TipTwo",
    "/Lotus/Weapons/Ostron/Melee/ModularMelee01/Tip/TipThree",
    "/Lotus/Weapons/Ostron/Melee/ModularMelee01/Tip/TipFour",
    "/Lotus/Weapons/Ostron/Melee/ModularMelee01/Tip/TipFive",
    "/Lotus/Weapons/Ostron/Melee/ModularMelee01/Tip/TipSix",
    "/Lotus/Weapons/Ostron/Melee/ModularMelee02/Tip/TipNine",
    "/Lotus/Weapons/Ostron/Melee/ModularMelee02/Tip/TipTen",
    "/Lotus/Weapons/Ostron/Melee/ModularMelee02/Tip/TipEleven",
    "/Lotus/Weapons/Ostron/Melee/ModularMeleeInfested/Tips/InfestedTipOne",
    "/Lotus/Weapons/Ostron/Melee/ModularMeleeInfested/Tips/InfestedTipTwo",
];

pub fn modular_weapon_ids() -> impl Iterator<Item = &'static str> {
    AMP_PRISMS.into_iter().chain(KITGUN_CHAMBERS)
}

#[derive(Clone, Copy)]
pub enum ModularWeaponPart {
    AmpPrism,
    KitgunChamber,
}

pub fn modular_weapon_kind(id: &str) -> Option<ModularWeaponPart> {
    if AMP_PRISMS.contains(&id) {
        Some(ModularWeaponPart::AmpPrism)
    } else if KITGUN_CHAMBERS.contains(&id) {
        Some(ModularWeaponPart::KitgunChamber)
    } else {
        None
    }
}

fn hound_head(chassis: &str) -> Option<&'static str> {
    HOUND_MODELS.iter().find_map(|&(id, head)| (id == chassis).then_some(head))
}

pub(crate) fn canonical_mastery_id(id: &str) -> &str {
    match id {
        "/Lotus/Types/Game/CrewShip/RailJack/DefaultHarness" => PLEXUS_ID,
        "/Lotus/Weapons/Tenno/Bayonet/TnBayonetMeleeWeapon" => VINQUIBUS_ID,
        // The reference combines both exact Grimoire IDs into one mastery entry.
        "/Lotus/Weapons/Tenno/Grimoire/TnDoppelgangerGrimoire" => "/Lotus/Weapons/Tenno/Grimoire/TnGrimoire",
        _ => id,
    }
}

fn companion_head<'a>(chassis: &str, entry: &'a Value) -> Option<&'a str> {
    let hound = hound_head(chassis);
    entry["ModularParts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .find(|part| {
            (chassis == MOA_CHASSIS && MOA_HEADS.contains(part))
                || (hound.is_some() && HOUND_MODELS.iter().any(|&(_, head)| head == *part))
        })
        .or(hound)
}

pub(crate) fn modular_mastery_id<'a>(collection: &str, id: &str, entry: &'a Value) -> Option<&'a str> {
    let allowed = match collection {
        "MoaPets" | "KubrowPets" => return companion_head(id, entry),
        "OperatorAmps" => AMP_PRISMS.as_slice(),
        "LongGuns" | "Pistols" => KITGUN_CHAMBERS.as_slice(),
        "Melee" => ZAW_STRIKES.as_slice(),
        "Hoverboards" => K_DRIVE_DECKS.as_slice(),
        _ => return None,
    };
    entry["ModularParts"]
        .as_array()?
        .iter()
        .filter_map(Value::as_str)
        .find(|part| allowed.contains(part))
}

#[derive(Clone, Copy)]
enum Affinity {
    Suit,
    Weapon,
}

impl Affinity {
    fn affinity_factor(self) -> u64 {
        match self {
            Self::Suit => 1_000,
            Self::Weapon => 500,
        }
    }

    fn rank(self, xp: u64, cap: u8) -> u8 {
        (xp / self.affinity_factor()).isqrt().min(u64::from(cap)) as u8
    }

    fn credit(self, rank: u8) -> u16 {
        (self.affinity_factor() / 5) as u16 * u16::from(rank)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct MasteryItem<'a> {
    pub item_type: &'a str,
    pub owned: bool,
    pub current_rank: Option<u8>,
    pub mastery_rank: Option<u8>,
    pub max_rank: Option<u8>,
    pub mastery_xp: Option<u16>,
    pub needs_gilding: bool,
}

#[derive(Default)]
struct Evidence {
    affinity: Option<Affinity>,
    max_rank: Option<u8>,
    owned: bool,
    current_rank: Option<u8>,
    credited_rank: Option<u8>,
    needs_gilding: bool,
    has_eligible_copy: bool,
    has_unresolved_modular_copy: bool,
}

fn entries<'a>(
    snapshot: &'a Value,
    collection: &str,
) -> impl Iterator<Item = (&'a str, &'a Value)> {
    snapshot[collection]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let id = entry["ItemType"].as_str().filter(|id| !id.is_empty())?;
            Some((id, entry))
        })
}

fn history_affinity(id: &str) -> Option<Affinity> {
    if id == VINQUIBUS_ID || HOUND_WEAPONS.contains(&id) || modular_weapon_kind(id).is_some() {
        return Some(Affinity::Weapon);
    }
    if [
        "/SentinelWeapons/",
        "/SpaceGuns/",
        "/SpaceMelee/",
        "/OperatorAmplifiers/",
        "/LongGuns/",
        "/Pistols/",
        "/Melee/",
    ]
    .iter()
    .any(|part| id.contains(part))
    {
        return Some(Affinity::Weapon);
    }
    if DEIMOS_COMPANIONS.contains(&id) || [
        "/Powersuits/",
        "/SpaceSuits/",
        "/MechSuits/",
        "/Hoverboard/",
        "/MoaPetParts/MoaPetHead",
        "/ZanukaPetParts/ZanukaPetPartHead",
    ]
    .iter()
    .any(|part| id.contains(part))
        || (id.contains("/Sentinels/") && id.ends_with("PowerSuit"))
        || id == PLEXUS_ID
    {
        return Some(Affinity::Suit);
    }
    None
}

fn rank_cap(id: &str, collection: &str) -> u8 {
    // Narrow fallback families from masteryHelper.ts. Export metadata can replace this table.
    if collection == "MechSuits"
        || [
            "/Kuva/",
            "/Tenet/",
            "/InfestedLich/",
            "/MechSuits/",
            "/BallastSword/",
        ]
        .iter()
        .any(|part| id.contains(part))
    {
        40
    } else {
        30
    }
}

fn owned_rank(entry: &Value, affinity: Affinity, cap: u8) -> Option<u8> {
    let unlocked = if cap == 40 {
        30 + 2 * entry["Polarized"].as_u64().unwrap_or(0).min(5) as u8
    } else {
        cap
    };
    let xp_rank = entry["XP"].as_u64().map(|xp| affinity.rank(xp, unlocked));
    let feature_rank = entry["Features"]
        .as_u64()
        .filter(|features| cap > 30 && (30..40).contains(features))
        .map(|features| (features as u8 + 1).min(unlocked));
    xp_rank.max(feature_rank)
}

fn mastered_flag(entry: &Value) -> bool {
    [
        "Mastered", "mastered", "IsMastered", "isMastered",
        "Completed", "completed", "IsComplete", "isComplete",
    ]
    .into_iter()
    .find_map(|key| {
        let value = &entry[key];
        value.as_bool()
            .or_else(|| value.as_f64().map(|number| number != 0.0))
            .or_else(|| match value.as_str()?.trim().to_ascii_lowercase().as_str() {
                "true" | "yes" | "1" => Some(true),
                "false" | "no" | "0" => Some(false),
                _ => None,
            })
    })
    .unwrap_or(false)
}

/// Tracks observed equipment and historical evidence, with separate live and banked ranks.
///
/// The full catalog is needed for missing items and some rank caps.
/// An unclassified history record or unresolved modular build has no inferred credit.
/// These rows do not represent total account mastery (junctions and intrinsics are absent).
pub fn tracked(snapshot: &Value) -> Vec<MasteryItem<'_>> {
    tracked_with_catalog(snapshot, |_| (None, None))
}

/// Uses an exact catalog level cap and mastery XP per rank when available.
/// Observed equipment collections have priority over a catalog rate.
pub fn tracked_with_catalog(
    snapshot: &Value,
    catalog: impl Fn(&str) -> (Option<u8>, Option<u64>),
) -> Vec<MasteryItem<'_>> {
    let cap_for = |id, collection| {
        catalog(id).0.filter(|&cap| (30..=40).contains(&cap))
            .unwrap_or_else(|| rank_cap(id, collection))
    };
    let mut items = BTreeMap::<&str, Evidence>::new();
    for (collections, affinity) in [
        (SUIT_COLLECTIONS, Affinity::Suit),
        (WEAPON_COLLECTIONS, Affinity::Weapon),
    ] {
        for &collection in collections {
            for (id, entry) in entries(snapshot, collection) {
                let part = modular_mastery_id(collection, id, entry);
                if matches!(id, MOA_CHASSIS | MOTE_AMP) && part.is_none() {
                    continue;
                }
                if collection == "Hoverboards" && part.is_none() && !K_DRIVE_DECKS.contains(&id) {
                    continue;
                }
                let id = part.unwrap_or_else(|| canonical_mastery_id(id));
                let deimos_companion = collection == "KubrowPets" && DEIMOS_COMPANIONS.contains(&id)
                    && entry["ModularParts"].is_array();
                let cap = cap_for(id, collection);
                let item = items.entry(id).or_default();
                item.owned = true;
                item.affinity.get_or_insert(affinity);
                item.max_rank = item.max_rank.max(Some(cap));
                let gilded = entry["Features"].as_u64().unwrap_or(0) & 8 != 0;
                let needs_gilding = (part.is_some() && collection != "Hoverboards" || deimos_companion)
                    && !gilded;
                let current = if needs_gilding {
                    item.needs_gilding = true;
                    item.credited_rank = item.credited_rank.max(Some(0));
                    Some(0)
                } else {
                    owned_rank(entry, affinity, cap)
                };
                item.current_rank = item.current_rank.max(current);
                if needs_gilding {
                    continue;
                }

                let modular = part.is_none() && !deimos_companion
                    && (entry["ModularParts"].is_array() || collection == "MoaPets");
                if modular {
                    item.has_unresolved_modular_copy = true;
                    if matches!(
                        collection,
                        "MoaPets"
                            | "KubrowPets"
                            | "OperatorAmps"
                            | "LongGuns"
                            | "Pistols"
                            | "Melee"
                    ) && !gilded
                    {
                        item.needs_gilding = true;
                    }
                    continue;
                }
                item.has_eligible_copy = true;
                let credited = if mastered_flag(entry) { Some(cap) } else { current };
                item.credited_rank = item.credited_rank.max(credited);
            }
        }
    }

    for (id, entry) in entries(snapshot, "XPInfo") {
        if matches!(id, MOA_CHASSIS | MOTE_AMP) {
            continue;
        }
        let id = hound_head(id).unwrap_or_else(|| canonical_mastery_id(id));
        let item = items.entry(id).or_default();
        if item.has_unresolved_modular_copy && !item.has_eligible_copy {
            continue;
        }
        let Some(affinity) = item.affinity.or_else(|| match catalog(id).1 {
            Some(100) => Some(Affinity::Weapon),
            Some(200) => Some(Affinity::Suit),
            _ => history_affinity(id),
        }) else {
            continue;
        };
        let cap = *item.max_rank.get_or_insert_with(|| cap_for(id, ""));
        item.affinity = Some(affinity);
        let rank = if mastered_flag(entry) {
            Some(cap)
        } else {
            entry["XP"].as_u64().map(|xp| affinity.rank(xp, cap))
        };
        item.credited_rank = item.credited_rank.max(rank);
    }

    items
        .into_iter()
        .map(|(item_type, evidence)| MasteryItem {
            item_type,
            owned: evidence.owned,
            current_rank: evidence.current_rank,
            mastery_rank: evidence.credited_rank,
            max_rank: evidence.max_rank,
            mastery_xp: evidence
                .affinity
                .zip(evidence.credited_rank)
                .map(|(affinity, rank)| affinity.credit(rank)),
            needs_gilding: evidence.needs_gilding && !evidence.has_eligible_copy
                && !evidence.credited_rank.zip(evidence.max_rank).is_some_and(|(rank, cap)| rank >= cap),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn grimoire_alias_keeps_historical_rank_without_adding_a_second_item() {
        let canonical = "/Lotus/Weapons/Tenno/Grimoire/TnGrimoire";
        let duplicate = "/Lotus/Weapons/Tenno/Grimoire/TnDoppelgangerGrimoire";
        let snapshot = json!({
            "Pistols": [{"ItemType": canonical, "XP": 50000}],
            "XPInfo": [{"ItemType": duplicate, "XP": 450000}]
        });
        let rows = tracked(&snapshot);
        assert_eq!(rows.len(), 1);
        let grimoire = &rows[0];
        assert_eq!(grimoire.item_type, canonical);
        assert!(grimoire.owned);
        assert_eq!(grimoire.current_rank, Some(10));
        assert_eq!(grimoire.mastery_rank, Some(30));
        assert_eq!(grimoire.mastery_xp, Some(3000));
    }

    #[test]
    fn plexus_history_and_bayonet_modes_merge_without_ghost_roadmap_actions() {
        let harness = "/Lotus/Types/Game/CrewShip/RailjackHarness";
        let default_harness = "/Lotus/Types/Game/CrewShip/RailJack/DefaultHarness";
        let rifle = "/Lotus/Weapons/Tenno/Bayonet/TnBayonetRifleWeapon";
        let melee = "/Lotus/Weapons/Tenno/Bayonet/TnBayonetMeleeWeapon";
        let snapshot = json!({
            "Melee":[{"ItemType":melee,"XP":0}],
            "XPInfo":[
                {"ItemType":default_harness,"XP":900000},
                {"ItemType":harness,"XP":625000},
                {"ItemType":rifle,"XP":450000},
                {"ItemType":melee,"XP":405000}
            ]
        });
        let rows = tracked(&snapshot);
        assert_eq!(rows.len(), 2);
        let plexus = rows.iter().find(|item| item.item_type == harness).unwrap();
        let vinquibus = rows.iter().find(|item| item.item_type == rifle).unwrap();
        assert_eq!((plexus.owned, plexus.mastery_xp), (false, Some(6000)));
        assert_eq!((vinquibus.owned, vinquibus.current_rank, vinquibus.mastery_xp),
            (true, Some(0), Some(3000)));
        let routes = crate::mastery_roadmap::owned_candidates(&snapshot, &rows);
        assert!(crate::mastery_roadmap::recommend(&routes).easy.is_empty());
        let gain = json!({"Melee":[{"ItemType":melee,"XP":50000}]});
        let partial = tracked(&gain);
        let routes = crate::mastery_roadmap::owned_candidates(&gain, &partial);
        assert_eq!((routes[0].item_type, routes[0].remaining_xp), (rifle, Some(2000)));
    }

    #[test]
    fn zaws_credit_exact_blades_once_and_keep_ungilded_blades_available_to_gild() {
        let chassis = "/Lotus/Fixture/ZawChassis";
        let second = "/Lotus/Fixture/AnotherZawChassis";
        let blade = "/Lotus/Weapons/Ostron/Melee/ModularMelee01/Tip/TipOne";
        let other_blade = "/Lotus/Weapons/Ostron/Melee/ModularMeleeInfested/Tips/InfestedTipTwo";
        let handle = "/Lotus/Weapons/Ostron/Melee/ModularMelee01/Balance/BalanceDamageI";
        let inventory = json!({
            "Melee": [
                {"ItemType":chassis, "ModularParts":[handle, blade], "XP":450000, "Features":8},
                {"ItemType":second, "ModularParts":[other_blade], "XP":450000, "Features":0, "Mastered":true}
            ],
            "XPInfo":[{"ItemType":blade,"XP":405000}]
        });
        let rows = tracked(&inventory);
        assert_eq!(rows.len(), 2);
        let mastered = rows.iter().find(|row| row.item_type == blade).unwrap();
        assert_eq!((mastered.owned, mastered.current_rank, mastered.mastery_xp),
            (true, Some(30), Some(3000)));
        let ungilded = rows.iter().find(|row| row.item_type == other_blade).unwrap();
        assert_eq!((ungilded.owned, ungilded.current_rank, ungilded.mastery_xp, ungilded.needs_gilding),
            (true, Some(0), Some(0), true));
        let candidates = crate::mastery_roadmap::owned_candidates(&inventory, &rows);
        let roadmap = crate::mastery_roadmap::recommend(&candidates);
        assert_eq!(roadmap.easy.len(), 1);
        assert_eq!(roadmap.easy[0].item_type, other_blade);
        assert_eq!(roadmap.easy[0].remaining_xp, Some(3000));
        assert_eq!(roadmap.easy[0].access, Some(crate::mastery_roadmap::Access::Gild));
    }

    #[test]
    fn gilded_mote_prism_uses_its_own_credit_and_ignores_the_generic_amp_history() {
        let amp = "/Lotus/Weapons/Sentients/OperatorAmplifiers/SentTrainingAmplifier/OperatorTrainingAmpWeapon";
        let prism = "/Lotus/Weapons/Sentients/OperatorAmplifiers/SentTrainingAmplifier/SentAmpTrainingBarrel";
        let data = json!({
            "OperatorAmps": [
                {"ItemType":amp, "ModularParts":[prism], "XP":450000, "Features":9},
                {"ItemType":amp, "ModularParts":[prism], "XP":450000, "Features":1}
            ],
            "XPInfo":[{"ItemType":amp, "XP":450000},{"ItemType":prism, "XP":405000}]
        });
        let rows = tracked(&data);
        assert_eq!(rows.len(), 1);
        assert_eq!((rows[0].item_type, rows[0].mastery_xp, rows[0].needs_gilding),
            (prism, Some(3000), false));
        let mut sold_then_rebuilt = data;
        sold_then_rebuilt["OperatorAmps"].as_array_mut().unwrap().remove(0);
        sold_then_rebuilt["XPInfo"][1]["XP"] = json!(450000);
        let rows = tracked(&sold_then_rebuilt);
        assert_eq!((rows[0].current_rank, rows[0].mastery_xp, rows[0].needs_gilding),
            (Some(0), Some(3000), false));
        assert!(crate::mastery_roadmap::recommend(
            &crate::mastery_roadmap::owned_candidates(&sold_then_rebuilt, &rows)
        ).easy.is_empty());
    }

    #[test]
    fn modular_companions_credit_their_exact_heads_once_and_require_gilding() {
        let moa = "/Lotus/Types/Friendly/Pets/MoaPets/MoaPetPowerSuit";
        let lambeo = "/Lotus/Types/Friendly/Pets/MoaPets/MoaPetParts/MoaPetHeadLambeo";
        let dorma = "/Lotus/Types/Friendly/Pets/ZanukaPets/ZanukaPetAPowerSuit";
        let dorma_head = "/Lotus/Types/Friendly/Pets/ZanukaPets/ZanukaPetParts/ZanukaPetPartHeadA";
        let bhaira_head = "/Lotus/Types/Friendly/Pets/ZanukaPets/ZanukaPetParts/ZanukaPetPartHeadB";
        let hec = "/Lotus/Types/Friendly/Pets/ZanukaPets/ZanukaPetCPowerSuit";
        let hec_head = "/Lotus/Types/Friendly/Pets/ZanukaPets/ZanukaPetParts/ZanukaPetPartHeadC";
        let inventory = json!({
            "MoaPets": [
                {"ItemType":moa, "XP":900000, "Features":8, "ModularParts":[lambeo]},
                {"ItemType":moa, "XP":625000, "Features":1, "ModularParts":[lambeo]},
                {"ItemType":dorma, "XP":400000, "Features":8},
                {"ItemType":hec, "XP":900000, "Features":1, "Mastered":true, "ModularParts":[hec_head]}
            ],
            "XPInfo": [
                {"ItemType":lambeo, "XP":900000},
                {"ItemType":dorma, "XP":900000},
                {"ItemType":dorma_head, "XP":625000},
                {"ItemType":bhaira_head, "XP":900000}
            ]
        });
        let rows = tracked(&inventory);
        assert_eq!(rows.len(), 4);
        let row = |id| rows.iter().find(|row| row.item_type == id).unwrap();
        assert_eq!((row(lambeo).owned, row(lambeo).mastery_xp, row(lambeo).needs_gilding),
            (true, Some(6000), false));
        assert_eq!((row(dorma_head).current_rank, row(dorma_head).mastery_xp),
            (Some(20), Some(6000)));
        assert_eq!((row(hec_head).current_rank, row(hec_head).mastery_xp, row(hec_head).needs_gilding),
            (Some(0), Some(0), true));
        assert_eq!((row(bhaira_head).owned, row(bhaira_head).current_rank, row(bhaira_head).mastery_xp),
            (false, None, Some(6000)));
    }

    #[test]
    fn public_caps_handle_exact_owned_and_historical_equipment() {
        let bramma = "/Lotus/Weapons/Grineer/Bows/GrnBow/GrnBowWeapon";
        let voidrig = "/Lotus/Powersuits/EntratiMech/NechroTech";
        let data = json!({
            "LongGuns":[{"ItemType":bramma,"XP":500*36*36,"Polarized":2}],
            "XPInfo":[{"ItemType":bramma,"XP":500*38*38},{"ItemType":voidrig,"XP":1000*40*40}]
        });
        let rows = tracked_with_catalog(&data, |id| {
            if id == bramma { (Some(40), Some(100)) } else if id == voidrig { (Some(40), Some(200)) } else { (None, None) }
        });
        let bow = rows.iter().find(|row| row.item_type == bramma).unwrap();
        assert_eq!((bow.current_rank, bow.mastery_rank, bow.max_rank, bow.mastery_xp),
            (Some(34), Some(38), Some(40), Some(3800)));
        let mech = rows.iter().find(|row| row.item_type == voidrig).unwrap();
        assert_eq!((mech.owned, mech.mastery_rank, mech.mastery_xp), (false, Some(40), Some(8000)));
    }

    #[test]
    fn keeps_current_rank_and_highest_historical_rank_separate_after_forma() {
        let weapon = "/Lotus/Weapons/Tenno/LongGuns/PrimeAcceltra/PrimeAcceltraWeapon";
        let data = json!({
            "LongGuns": [
                {"ItemType": weapon, "XP": 0},
                {"ItemType": weapon, "XP": 500 * 10 * 10}
            ],
            "XPInfo": [
                {"ItemType": weapon, "XP": 500 * 30 * 30},
                {"ItemType": weapon, "XP": 500 * 22 * 22}
            ]
        });
        assert_eq!(
            tracked(&data),
            [MasteryItem {
                item_type: weapon,
                owned: true,
                current_rank: Some(10),
                mastery_rank: Some(30),
                max_rank: Some(30),
                mastery_xp: Some(3_000),
                needs_gilding: false,
            }]
        );
    }

    #[test]
    fn a_confirmed_mastered_flag_banks_xp_without_changing_live_rank_or_crediting_an_ungilded_amp() {
        let weapon = "/Lotus/Weapons/Tenno/LongGuns/PrimeAcceltra/PrimeAcceltraWeapon";
        let coda = "/Lotus/Weapons/Infested/InfestedLich/LongGuns/CodaBubonico/CodaBubonicoCannon";
        let amp = "/Lotus/Weapons/Sentients/OperatorAmplifiers/SentTrainingAmplifier/OperatorTrainingAmpWeapon";
        let prism = "/Lotus/Weapons/Sentients/OperatorAmplifiers/SentTrainingAmplifier/SentAmpTrainingBarrel";
        let unknown = "/Lotus/Future/Example";
        let data = json!({
            "LongGuns": [
                {"ItemType": weapon, "XP": 0, "IsMastered": " YES "},
                {"ItemType": weapon, "XP": 500 * 10 * 10, "Mastered": false}
            ],
            "OperatorAmps": [
                {"ItemType": amp, "XP": 450000, "Mastered": true, "ModularParts": [prism]}
            ],
            "XPInfo": [
                {"ItemType": coda, "IsComplete": 1},
                {"ItemType": coda, "XP": 500 * 29 * 29, "Completed": false},
                {"ItemType": amp, "Mastered": true},
                {"ItemType": unknown, "Mastered": true}
            ]
        });
        let rows = tracked(&data);
        let item = |id| rows.iter().find(|row| row.item_type == id).unwrap();
        let regular = item(weapon);
        assert_eq!((regular.current_rank, regular.mastery_rank, regular.mastery_xp),
            (Some(10), Some(30), Some(3000)));
        let historical = item(coda);
        assert_eq!((historical.owned, historical.current_rank, historical.mastery_rank, historical.mastery_xp),
            (false, None, Some(40), Some(4000)));
        assert!(item(prism).needs_gilding);
        assert_eq!(item(prism).mastery_xp, Some(0));
        assert!(!rows.iter().any(|row| row.item_type == amp));
        assert_eq!(item(unknown).mastery_xp, None);
    }

    #[test]
    fn caps_current_rank_by_unlocked_polarizations_but_banks_suit_and_history_credit() {
        let coda = "/Lotus/Weapons/Infested/InfestedLich/LongGuns/CodaBubonico/CodaBubonicoCannon";
        let suit = "/Lotus/Powersuits/Excalibur/Excalibur";
        let data = json!({
            "LongGuns": [{"ItemType": coda, "XP": 500 * 36 * 36, "Features": 35, "Polarized": 1}],
            "Suits": [{"ItemType": suit, "XP": 1_000 * 21 * 21}],
            "XPInfo": [{"ItemType": coda, "XP": 500 * 34 * 34}]
        });
        let items = tracked(&data);
        assert_eq!(items[0].current_rank, Some(21));
        assert_eq!(items[0].mastery_xp, Some(4_200));
        assert_eq!(items[1].current_rank, Some(32));
        assert_eq!(items[1].mastery_rank, Some(34));
        assert_eq!(items[1].max_rank, Some(40));
        assert_eq!(items[1].mastery_xp, Some(3_400));
    }

    #[test]
    fn retains_history_without_claiming_ownership_or_guessed_credit() {
        let amp = "/Lotus/Weapons/Tenno/OperatorAmplifiers/ExampleAmp";
        let sold = "/Lotus/Weapons/Tenno/LongGuns/ExampleSold";
        let unknown = "/Lotus/Future/Example";
        let data = json!({
            "OperatorAmps": [{"ItemType": amp, "XP": 450_000, "ModularParts": ["ExamplePrism"]}],
            "XPInfo": [
                {"ItemType": sold, "XP": 450_000},
                {"ItemType": unknown, "XP": 450_000},
                {"ItemType": amp, "XP": 450_000}
            ],
            "Recipes": [{"ItemType": "ExampleBlueprint", "XP": 450_000}]
        });
        let items = tracked(&data);
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].item_type, unknown);
        assert!(!items[0].owned);
        assert_eq!(items[0].mastery_xp, None);
        assert_eq!(items[1].item_type, sold);
        assert!(!items[1].owned);
        assert_eq!(items[1].current_rank, None);
        assert_eq!(items[1].mastery_xp, Some(3_000));
        assert_eq!(items[2].item_type, amp);
        assert!(items[2].owned && items[2].needs_gilding);
        assert_eq!(items[2].mastery_xp, None);
    }

    #[test]
    fn sentinel_weapons_do_not_use_the_companion_affinity_curve_in_history() {
        let data = json!({
            "XPInfo": [
                {"ItemType": "/Lotus/Types/Sentinels/Carrier/CarrierPowerSuit", "XP": 900_000},
                {"ItemType": "/Lotus/Types/Sentinels/Carrier/CarrierWeapon", "XP": 450_000}
            ]
        });
        let items = tracked(&data);
        assert_eq!(items[0].mastery_xp, Some(6_000));
        assert_eq!(items[1].mastery_xp, None);
    }
}
