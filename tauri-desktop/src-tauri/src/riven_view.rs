use crate::{fetch_json, item_name, refresh_inventory, source_time, Library, BROWSE_EXPORT};
use serde::Serialize;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};
use tauri::Manager;
use wfhelper_rust::{riven_grade, rivens};

#[derive(Serialize)]
pub(crate) struct Snapshot {
    rows: Vec<Row>,
    source: Option<u64>,
    warning: Option<String>,
    values_ready: bool,
    values_warning: Option<String>,
}

#[derive(Serialize)]
struct Row {
    id: Option<String>,
    weapon: Option<String>,
    name: String,
    generated_name: Option<String>,
    category: &'static str,
    state: &'static str,
    filter: &'static str,
    quantity: String,
    rank: Option<u64>,
    rerolls: Option<u64>,
    mastery: Option<u64>,
    dissolve_endo: Option<u64>,
    polarity: Option<String>,
    grade: Option<&'static str>,
    disposition: Option<f64>,
    challenge: Option<Challenge>,
    attributes: Vec<Attribute>,
}

#[derive(Serialize)]
struct Attribute {
    tag: String,
    label: String,
    market_key: Option<&'static str>,
    positive: bool,
    grade: Option<&'static str>,
    value: Option<f64>,
    rank_values: Option<[f64; 9]>,
    unit: Option<&'static str>,
}

#[derive(Serialize)]
struct Challenge {
    kind: Option<String>,
    progress: Option<u64>,
    required: Option<u64>,
    complication: Option<String>,
}

// From WFHelper 06fa6897, config/shared/rivenEndo.ts (MIT).
// Preserve unknown fingerprint fields rather than treating them as zero.
fn dissolve_endo(riven: &rivens::Riven) -> Option<u64> {
    let mastery = riven.mastery?.clamp(8, 16);
    let rank = riven.rank?.min(8);
    let rerolls = riven.rerolls?.min(10_000);
    let rank_endo = 45 * (1_u64 << rank) / 2;
    Some(100 * (mastery - 8) + rank_endo + 200 * rerolls - 7)
}

impl Row {
    fn from_riven(riven: rivens::Riven, catalog: Option<&MagnitudeCatalog>) -> Self {
        let dissolve_endo = dissolve_endo(&riven);
        let grade = riven_grade::overall_grade(
            riven
                .stats
                .iter()
                .map(|attribute| (attribute.raw_roll, attribute.positive)),
        );
        let disposition =
            catalog.and_then(|catalog| catalog.disposition.get(riven.weapon.as_deref()?).copied());
        let pool = catalog.and_then(|catalog| catalog.pools.get(&riven.item_type));
        let buffs = riven
            .stats
            .iter()
            .filter(|attribute| attribute.positive)
            .count();
        let curses = riven.stats.len() - buffs;
        Self {
            generated_name: riven.generated_name(),
            id: riven.item_id,
            weapon: riven.weapon.clone(),
            name: riven
                .weapon
                .as_deref()
                .map(item_name)
                .unwrap_or(riven.kind)
                .into(),
            category: riven.kind,
            state: riven.state.label(),
            filter: match riven.state {
                rivens::RivenState::Unveiled => "unveiled",
                rivens::RivenState::Veiled | rivens::RivenState::VeiledStack => "veiled",
                rivens::RivenState::Unknown => "unknown",
            },
            quantity: riven.quantity.to_string(),
            rank: riven.rank,
            rerolls: riven.rerolls,
            mastery: riven.mastery,
            dissolve_endo,
            polarity: riven.polarity,
            grade,
            disposition,
            challenge: riven.challenge.map(|challenge| Challenge {
                kind: challenge.kind,
                progress: challenge.progress,
                required: challenge.required,
                complication: challenge.complication,
            }),
            attributes: riven
                .stats
                .into_iter()
                .map(|attribute| {
                    let mapping =
                        attribute_metadata(&attribute.tag, matches!(riven.kind, "Mêlée" | "Zaw"));
                    let unit = riven_grade::StatUnit::from_tag(&attribute.tag);
                    let magnitude = |rank| {
                        riven_grade::display_value(riven_grade::DisplayInput {
                            base_value: *pool?.get(&attribute.tag)?,
                            disposition: disposition?,
                            raw_roll: attribute.raw_roll?,
                            buffs,
                            curses,
                            rank,
                            positive: attribute.positive,
                            unit,
                        })
                    };
                    let value = riven.rank.and_then(magnitude);
                    let rank_values: Option<[f64; 9]> = (0..=8)
                        .map(magnitude)
                        .collect::<Option<Vec<_>>>()
                        .and_then(|values| values.try_into().ok());
                    Attribute {
                        label: mapping
                            .map_or_else(|| attribute.tag.clone(), |(_, label)| label.into()),
                        market_key: mapping.map(|(key, _)| key),
                        value,
                        rank_values,
                        unit: rank_values.map(|_| match unit {
                            riven_grade::StatUnit::Percent => "percent",
                            riven_grade::StatUnit::Flat => "flat",
                            riven_grade::StatUnit::Multiplier => "multiplier",
                        }),
                        tag: attribute.tag,
                        positive: attribute.positive,
                        grade: attribute
                            .raw_roll
                            .and_then(|roll| riven_grade::roll_grade(roll, attribute.positive)),
                    }
                })
                .collect(),
        }
    }
}

struct MagnitudeCatalog {
    disposition: BTreeMap<String, f64>,
    pools: BTreeMap<String, BTreeMap<String, f64>>,
}

fn magnitude_catalog(weapons: &Value, upgrades: &Value) -> Result<MagnitudeCatalog, String> {
    let disposition: BTreeMap<_, _> = weapons
        .as_object()
        .ok_or("Catalogue d’armes non reconnu.")?
        .iter()
        .filter_map(|(id, row)| {
            let value = row["omegaAttenuation"].as_f64()?;
            (id.starts_with("/Lotus/") && value.is_finite() && value > 0.0)
                .then(|| (id.clone(), value))
        })
        .collect();
    let pools: BTreeMap<_, _> = upgrades
        .as_object()
        .ok_or("Catalogue de mods non reconnu.")?
        .iter()
        .filter_map(|(id, row)| {
            if !id.starts_with("/Lotus/Upgrades/Mods/Randomized/") {
                return None;
            }
            let entries: BTreeMap<_, _> = row["upgradeEntries"]
                .as_array()?
                .iter()
                .filter_map(|entry| {
                    let tag = entry["tag"].as_str()?;
                    let value = entry["upgradeValues"][0]["value"].as_f64()?;
                    (!tag.is_empty() && value.is_finite() && value != 0.0)
                        .then(|| (tag.to_owned(), value))
                })
                .collect();
            (!entries.is_empty()).then(|| (id.clone(), entries))
        })
        .collect();
    if disposition.is_empty() || pools.is_empty() {
        return Err("Dispositions ou valeurs de base indisponibles.".into());
    }
    Ok(MagnitudeCatalog { disposition, pools })
}

fn load_magnitude_catalog(load: bool) -> Result<Option<&'static MagnitudeCatalog>, String> {
    static CATALOG: OnceLock<MagnitudeCatalog> = OnceLock::new();
    if let Some(catalog) = CATALOG.get() {
        return Ok(Some(catalog));
    }
    if !load {
        return Ok(None);
    }
    let weapons = fetch_json(&format!("{BROWSE_EXPORT}/ExportWeapons.json"))?;
    let upgrades = fetch_json(&format!("{BROWSE_EXPORT}/ExportUpgrades.json"))?;
    let catalog = magnitude_catalog(&weapons, &upgrades)?;
    Ok(Some(CATALOG.get_or_init(|| catalog)))
}

#[derive(Clone, Serialize)]
struct Offer {
    id: String,
    price: u64,
    starting_price: Option<u64>,
    buyout_price: Option<u64>,
    direct: bool,
    seller_status: Option<&'static str>,
    rerolls: Option<u64>,
    polarity: Option<String>,
    attributes: Vec<OfferAttribute>,
}

#[derive(Clone, Serialize)]
struct OfferAttribute {
    key: String,
    label: String,
    value: f64,
    positive: bool,
}

// Exact game tags and Warframe.market keys from the WFHelper 2.1.1 vocabulary.
fn attribute_metadata(tag: &str, melee: bool) -> Option<(&'static str, &'static str)> {
    Some(match tag {
        "WeaponCritChanceMod" => ("critical_chance", "Chance de critique"),
        "WeaponCritDamageMod" => ("critical_damage", "Dégâts critiques"),
        "WeaponFireIterationsMod" => ("multishot", "Tir multiple"),
        "WeaponFireRateMod" => (
            "fire_rate_/_attack_speed",
            if melee {
                "Vitesse d’attaque"
            } else {
                "Cadence de tir"
            },
        ),
        "WeaponDamageAmountMod" => ("base_damage_/_melee_damage", "Dégâts de base"),
        "WeaponMeleeDamageMod" => ("base_damage_/_melee_damage", "Dégâts de mêlée"),
        "WeaponReloadSpeedMod" => ("reload_speed", "Vitesse de rechargement"),
        "WeaponStunChanceMod" => ("status_chance", "Chance de statut"),
        "WeaponProcTimeMod" => ("status_duration", "Durée de statut"),
        "WeaponPunctureDepthMod" => ("punch_through", "Pénétration"),
        "WeaponClipMaxMod" => ("magazine_capacity", "Capacité du chargeur"),
        "WeaponAmmoMaxMod" => ("ammo_maximum", "Munitions maximales"),
        "WeaponRecoilReductionMod" => ("recoil", "Recul"),
        "WeaponZoomFovMod" => ("zoom", "Zoom"),
        "WeaponProjectileSpeedMod" => ("projectile_speed", "Vitesse des projectiles"),
        "WeaponImpactDamageMod" => ("impact_damage", "Dégâts d’impact"),
        "WeaponArmorPiercingDamageMod" => ("puncture_damage", "Dégâts de perforation"),
        "WeaponSlashDamageMod" => ("slash_damage", "Dégâts tranchants"),
        "WeaponFreezeDamageMod" => ("cold_damage", "Dégâts de froid"),
        "WeaponFireDamageMod" => ("heat_damage", "Dégâts de chaleur"),
        "WeaponElectricityDamageMod" => ("electric_damage", "Dégâts électriques"),
        "WeaponToxinDamageMod" => ("toxin_damage", "Dégâts de poison"),
        "WeaponFactionDamageGrineer" | "WeaponMeleeFactionDamageGrineer" => {
            ("damage_vs_grineer", "Dégâts aux Grineer")
        }
        "WeaponFactionDamageCorpus" | "WeaponMeleeFactionDamageCorpus" => {
            ("damage_vs_corpus", "Dégâts aux Corpus")
        }
        "WeaponFactionDamageInfested" | "WeaponMeleeFactionDamageInfested" => {
            ("damage_vs_infested", "Dégâts aux Infestés")
        }
        "WeaponMeleeRangeIncMod" => ("range", "Portée"),
        "ComboDurationMod" => ("combo_duration", "Durée du combo"),
        "SlideAttackCritChanceMod" => (
            "critical_chance_on_slide_attack",
            "Chance de critique en glissade",
        ),
        "WeaponMeleeFinisherDamageMod" => ("finisher_damage", "Dégâts de finition"),
        "WeaponMeleeComboEfficiencyMod" => ("channeling_efficiency", "Efficacité d’attaque lourde"),
        "WeaponMeleeComboInitialBonusMod" => ("channeling_damage", "Combo initial"),
        "WeaponMeleeComboPointsOnHitMod" => {
            ("chance_to_gain_combo_count", "Chance de gagner du combo")
        }
        "WeaponMeleeComboBonusOnHitMod" => (
            "chance_to_gain_extra_combo_count",
            "Chance de combo supplémentaire",
        ),
        _ => return None,
    })
}

fn stat_key(raw: &str) -> Option<&str> {
    slug(raw).or_else(|| {
        matches!(
            raw,
            "fire_rate_/_attack_speed" | "base_damage_/_melee_damage"
        )
        .then_some(raw)
    })
}

fn market_filter(raw: Option<Vec<String>>) -> Result<Vec<String>, String> {
    let mut keys = raw.unwrap_or_default();
    if keys.len() > 4 || keys.iter().any(|key| stat_key(key).is_none()) {
        return Err("Filtres de comparaison Rivens non reconnus.".into());
    }
    keys.sort_unstable();
    keys.dedup();
    Ok(keys)
}

fn query_stats(keys: &[String]) -> String {
    keys.iter()
        .map(|key| key.replace('/', "%2F"))
        .collect::<Vec<_>>()
        .join("%2C")
}

#[derive(Clone, Serialize)]
pub(crate) struct Offers {
    rows: Vec<Offer>,
}

fn slug(raw: &str) -> Option<&str> {
    (!raw.is_empty()
        && raw.len() <= 100
        && raw
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_'))
    .then_some(raw)
}

fn parse_offers(payload: &Value, weapon_slug: &str) -> Result<Offers, String> {
    let rows = payload
        .pointer("/payload/auctions")
        .and_then(Value::as_array)
        .ok_or("Le marché n’a pas renvoyé une liste d’offres.")?;
    let mut ids = BTreeSet::new();
    let mut offers: Vec<_> = rows
        .iter()
        .filter_map(|row| {
            let item = &row["item"];
            if item["weapon_url_name"] != weapon_slug
                || row["closed"] == true
                || row["visible"] == false
            {
                return None;
            }
            let id = row["id"].as_str()?.trim();
            let amount = |key| row[key].as_u64().filter(|&value| value > 0);
            let buyout_price = amount("buyout_price");
            let starting_price = amount("starting_price");
            let direct = row["is_direct_sell"] == true;
            let price = if direct {
                buyout_price.or(starting_price)?
            } else {
                starting_price.or(buyout_price)?
            };
            if id.is_empty() || !ids.insert(id) {
                return None;
            }
            Some(Offer {
                id: id.into(),
                price,
                starting_price,
                buyout_price,
                direct,
                seller_status: match row["owner"]["status"]
                    .as_str()
                    .map(str::to_ascii_lowercase)
                    .as_deref()
                {
                    Some("online") => Some("online"),
                    Some("ingame") => Some("ingame"),
                    Some("offline") => Some("offline"),
                    _ => None,
                },
                rerolls: item["re_rolls"].as_u64(),
                polarity: item["polarity"].as_str().map(str::to_owned),
                attributes: item["attributes"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|attribute| {
                        let key = stat_key(attribute["url_name"].as_str()?)?;
                        let label = key.replace('_', " ");
                        let value = attribute["value"]
                            .as_f64()
                            .filter(|value| value.is_finite())?;
                        let positive = attribute["positive"].as_bool()?;
                        Some(OfferAttribute {
                            key: key.into(),
                            label,
                            value,
                            positive,
                        })
                    })
                    .collect(),
            })
        })
        .collect();
    offers.sort_by_key(|row| row.price);
    Ok(Offers { rows: offers })
}

#[tauri::command]
pub(crate) async fn riven_finder_catalog() -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let weapons = riven_weapons()?.iter()
            .filter(|(id, _)| id.starts_with("/Lotus/"))
            .map(|(id, slug)| serde_json::json!({
                "id": id, "name": crate::item_catalog::name(id), "slug": slug
            }))
            .collect::<Vec<_>>();
        let stats = [
            "WeaponCritChanceMod", "WeaponCritDamageMod", "WeaponFireIterationsMod",
            "WeaponFireRateMod", "WeaponDamageAmountMod", "WeaponReloadSpeedMod",
            "WeaponStunChanceMod", "WeaponProcTimeMod", "WeaponPunctureDepthMod",
            "WeaponClipMaxMod", "WeaponAmmoMaxMod", "WeaponRecoilReductionMod",
            "WeaponZoomFovMod", "WeaponProjectileSpeedMod", "WeaponImpactDamageMod",
            "WeaponArmorPiercingDamageMod", "WeaponSlashDamageMod", "WeaponFreezeDamageMod",
            "WeaponFireDamageMod", "WeaponElectricityDamageMod", "WeaponToxinDamageMod",
            "WeaponFactionDamageGrineer", "WeaponFactionDamageCorpus", "WeaponFactionDamageInfested",
            "WeaponMeleeRangeIncMod", "ComboDurationMod", "SlideAttackCritChanceMod",
            "WeaponMeleeFinisherDamageMod", "WeaponMeleeComboEfficiencyMod",
            "WeaponMeleeComboInitialBonusMod", "WeaponMeleeComboPointsOnHitMod",
            "WeaponMeleeComboBonusOnHitMod",
        ].into_iter().filter_map(|tag| attribute_metadata(tag, false)).collect::<BTreeMap<_, _>>();
        Ok(serde_json::json!({ "weapons": weapons, "stats": stats }))
    }).await.map_err(|error| error.to_string())?
}

fn riven_weapons() -> Result<&'static BTreeMap<String, String>, String> {
    static WEAPONS: OnceLock<BTreeMap<String, String>> = OnceLock::new();
    if let Some(weapons) = WEAPONS.get() {
        return Ok(weapons);
    }
    let body = market_fetch("https://api.warframe.market/v2/riven/weapons")?;
    let payload: Value = serde_json::from_slice(&body).map_err(|error| error.to_string())?;
    let entries = payload["data"]
        .as_array()
        .ok_or("Catalogue Rivens indisponible.")?;
    let weapons: BTreeMap<_, _> = entries
        .iter()
        .filter_map(|entry| {
            Some((
                entry["gameRef"].as_str()?.to_owned(),
                slug(entry["slug"].as_str()?)?.to_owned(),
            ))
        })
        .collect();
    if weapons.is_empty() {
        return Err("Catalogue Rivens vide.".into());
    }
    Ok(WEAPONS.get_or_init(|| weapons))
}

fn market_fetch(url: &str) -> Result<Vec<u8>, String> {
    let config = ureq::Agent::config_builder()
        .max_redirects(0)
        .max_redirects_will_error(true)
        .timeout_global(Some(Duration::from_secs(12)))
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::NativeTls)
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .build(),
        )
        .build();
    ureq::Agent::new_with_config(config)
        .get(url)
        .header(
            "User-Agent",
            "WFHelper-Rust/0.1.0 (+https://github.com/kepos-labs/wfhelper-rust)",
        )
        .call()
        .map_err(|error| error.to_string())?
        .body_mut()
        .with_config()
        .limit(2 * 1024 * 1024)
        .read_to_vec()
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub(crate) async fn riven_market_offers(
    game_ref: String,
    positive_stats: Option<Vec<String>>,
    negative_stats: Option<Vec<String>>,
) -> Result<Offers, String> {
    if !game_ref.starts_with("/Lotus/") || game_ref.len() > 350 {
        return Err("Identifiant d’arme non reconnu.".into());
    }
    let positive_stats = market_filter(positive_stats)?;
    let negative_stats = market_filter(negative_stats)?;
    tauri::async_runtime::spawn_blocking(move || {
        static CACHE: Mutex<BTreeMap<String, (Instant, Offers)>> = Mutex::new(BTreeMap::new());
        static LAST_CALL: Mutex<Option<Instant>> = Mutex::new(None);
        let weapon_slug = riven_weapons()?.get(&game_ref).ok_or("Cette arme est absente du catalogue Riven de warframe.market.")?;
        let query = format!("{weapon_slug}&positive_stats={}&negative_stats={}", query_stats(&positive_stats), query_stats(&negative_stats));
        let mut cache = CACHE.lock().map_err(|error| error.to_string())?;
        let ttl = Duration::from_secs(600);
        cache.retain(|_, (time, _)| time.elapsed() < ttl);
        if let Some((_, offers)) = cache.get(&query) { return Ok(offers.clone()); }
        {
            let mut last = LAST_CALL.lock().map_err(|error| error.to_string())?;
            if let Some(previous) = *last {
                std::thread::sleep(Duration::from_secs(6).saturating_sub(previous.elapsed()));
            }
            *last = Some(Instant::now());
        }
        // WFHelper 2.1.1 uses this legacy endpoint for public Riven auctions.
        // The returned attributes and prices are public. No player inventory or token is sent.
        let mut url = format!("https://api.warframe.market/v1/auctions/search?type=riven&weapon_url_name={weapon_slug}&sort_by=price_asc");
        for (parameter, keys) in [("positive_stats", &positive_stats), ("negative_stats", &negative_stats)] {
            if !keys.is_empty() {
                url.push_str(&format!("&{parameter}={}", query_stats(keys)));
            }
        }
        let body = market_fetch(&url)?;
        let payload = serde_json::from_slice(&body).map_err(|error| error.to_string())?;
        let mut offers = parse_offers(&payload, weapon_slug)?;
        offers.rows.retain(|offer| matches_attributes(offer, &positive_stats, &negative_stats));
        if cache.len() >= 32 {
            if let Some(oldest) = cache.iter().min_by_key(|(_, (time, _))| *time).map(|(key, _)| key.clone()) {
                cache.remove(&oldest);
            }
        }
        cache.insert(query, (Instant::now(), offers.clone()));
        Ok(offers)
    }).await.map_err(|error| error.to_string())?
}

fn matches_attributes(offer: &Offer, positives: &[String], negatives: &[String]) -> bool {
    [(true, positives), (false, negatives)]
        .into_iter()
        .all(|(positive, keys)| {
            keys.iter().all(|key| {
                offer
                    .attributes
                    .iter()
                    .any(|attribute| attribute.positive == positive && &attribute.key == key)
            })
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn projects_an_endo_estimate_only_from_complete_individual_riven_data() {
        let rifle = "/Lotus/Upgrades/Mods/Randomized/LotusRifleRandomModRare";
        let cases = [
            (json!({"lvlReq":13,"lvl":0,"rerolls":0}), Some(515_u64)),
            (json!({"lvlReq":8,"lvl":0,"rerolls":0}), Some(15)),
            (json!({"lvlReq":16,"lvl":8,"rerolls":10}), Some(8553)),
            (json!({"lvlReq":14,"lvl":3,"rerolls":2}), Some(1173)),
            (json!({"lvlReq":99,"lvl":0,"rerolls":u64::MAX}), Some(2_000_815)),
            (json!({"lvlReq":8,"lvl":99,"rerolls":0}), None),
            (json!({"lvlReq":8,"lvl":0}), None),
            (json!({"lvlReq":8,"rerolls":0}), Some(15)),
            (json!({"lvlReq":8,"rerolls":0,"lvl":null}), None),
            (json!({"lvl":0,"rerolls":0}), None),
        ];
        let upgrades: Vec<_> = cases.iter().map(|(fingerprint, _)| {
            let mut fingerprint = fingerprint.clone();
            fingerprint["compat"] = json!("/Lotus/Weapon/Fixture");
            json!({"ItemType":rifle,"UpgradeFingerprint":fingerprint})
        }).collect();
        let inventory = json!({
            "Upgrades": upgrades,
            "RawUpgrades": [{"ItemType":"/Lotus/Upgrades/Mods/Randomized/RawRifleRandomMod","ItemCount":6}],
        });
        let rows: Vec<_> = rivens::project(&inventory).unwrap().into_iter()
            .map(|riven| serde_json::to_value(Row::from_riven(riven, None)).unwrap())
            .collect();
        for (row, (_, expected)) in rows.iter().zip(cases) {
            assert_eq!(row.get("dissolve_endo"), Some(&json!(expected)));
        }
        assert_eq!(rows.last().unwrap().get("dissolve_endo"), Some(&Value::Null));
    }

    #[test]
    fn offer_comparison_keeps_bids_distinct_from_direct_sales_and_filters_invalid_rows() {
        let offer = |id, weapon, price, direct| json!({"id": id, "buyout_price": price, "is_direct_sell": direct, "item": {"weapon_url_name": weapon, "attributes": [{"positive": false, "url_name": "zoom", "value": -12.0}]}});
        let rows = parse_offers(
            &json!({"payload": {"auctions": [
                offer("sell","torid",50,true),
                {"id":"bid","buyout_price":85,"starting_price":30,"owner":{"status":"InGame","name":"fixture"},
                 "item":{"weapon_url_name":"torid","re_rolls":0,
                 "attributes":[{"positive":false,"url_name":"zoom","value":-12}]}},
                offer("other","lato",10,true), offer("invalid","torid",0,true)
            ]}}),
            "torid",
        )
        .unwrap()
        .rows;
        assert_eq!(
            rows.iter()
                .map(|offer| (offer.price, offer.direct))
                .collect::<Vec<_>>(),
            [(30, false), (50, true)]
        );
        assert_eq!(rows[0].starting_price, Some(30));
        assert_eq!(rows[0].buyout_price, Some(85));
        assert_eq!(rows[0].seller_status, Some("ingame"));
        assert_eq!(rows[0].rerolls, Some(0));
        assert!(!serde_json::to_string(&rows[0]).unwrap().contains("fixture"));
        assert!(!rows[0].attributes[0].positive);
        assert!(parse_offers(&json!({"error":"unavailable"}), "torid").is_err());
    }

    #[test]
    fn signed_filters_keep_exact_market_slugs_and_reject_query_delimiters() {
        let (key, label) = attribute_metadata("WeaponFireRateMod", true).unwrap();
        assert_eq!(label, "Vitesse d’attaque");
        let keys =
            market_filter(Some(vec![key.into(), "critical_chance".into(), key.into()])).unwrap();
        assert_eq!(
            query_stats(&keys),
            "critical_chance%2Cfire_rate_%2F_attack_speed"
        );
        assert!(market_filter(Some(vec!["zoom&weapon_url_name=x".into()])).is_err());
        let rows = parse_offers(
            &json!({"payload":{"auctions":[
                {"id":"a","buyout_price":10,"item":{"weapon_url_name":"x","attributes":[
                    {"url_name":key,"positive":true,"value":14.0},
                    {"url_name":"critical_chance","positive":false,"value":-15.0}
                ]}}
            ]}}),
            "x",
        )
        .unwrap()
        .rows;
        assert!(matches_attributes(
            &rows[0],
            &[key.into()],
            &["critical_chance".into()]
        ));
        assert!(!matches_attributes(&rows[0], &keys, &[]));
    }

    #[test]
    fn omitted_rank_matches_zero_on_braton_but_invalid_rank_stays_unknown() {
        let weapon = "/Lotus/Weapons/Tenno/Rifle/Rifle";
        let pool = "/Lotus/Upgrades/Mods/Randomized/LotusRifleRandomModRare";
        let catalog = magnitude_catalog(
            &json!({(weapon): {"omegaAttenuation": 1.35}}),
            &json!({(pool): {"upgradeEntries":[
                {"tag":"WeaponCritChanceMod", "upgradeValues":[{"value":0.016666}]},
                {"tag":"WeaponFireDamageMod", "upgradeValues":[{"value":0.01}]}
            ]}}),
        ).unwrap();
        let mut fp = json!({"compat":weapon,"buffs":[
            {"Tag":"WeaponCritChanceMod","Value":600000000},
            {"Tag":"WeaponFireDamageMod","Value":700000000}
        ]});
        let project = |fp: &Value| {
            let inventory = json!({"Upgrades":[{"ItemType":pool,"UpgradeFingerprint":fp.to_string()}]});
            let riven = rivens::project(&inventory).unwrap().pop().unwrap();
            serde_json::to_value(Row::from_riven(riven, Some(&catalog))).unwrap()
        };
        let row = project(&fp);
        assert_eq!(row["generated_name"], "Ignicron");
        assert_eq!(row["rank"], 0);
        assert_eq!(row["attributes"][0]["value"], 22.5);
        assert_eq!(row["attributes"][1]["value"], 13.8);
        fp["lvl"] = json!(0);
        assert_eq!(project(&fp), row);
        for invalid in [Value::Null, json!("0"), json!(-1), json!(9), json!(1.5)] {
            fp["lvl"] = invalid;
            let row = project(&fp);
            assert!(row["rank"].is_null());
            assert!(row["attributes"][0]["value"].is_null());
        }
    }

    #[test]
    fn computes_the_actual_variant_and_mod_pool_without_guessing_a_fallback() {
        let weapon = "/Lotus/Weapon/Variant";
        let base_weapon = "/Lotus/Weapon/Base";
        let pool = "/Lotus/Upgrades/Mods/Randomized/LotusRifleRandomModRare";
        let stat = "WeaponCritChanceMod";
        let catalog = magnitude_catalog(
            &json!({(weapon): {"omegaAttenuation": 0.7}, (base_weapon): {"omegaAttenuation": 1.4}}),
            &json!({(pool): {"upgradeEntries":[{"tag": stat, "upgradeValues":[{"value":0.016666}]}]}}),
        ).unwrap();
        let build = |item_type: &str| rivens::Riven {
            item_type: item_type.into(),
            item_id: None,
            kind: "Fusil",
            state: rivens::RivenState::Unveiled,
            quantity: 1,
            weapon: Some(weapon.into()),
            rank: Some(8),
            rerolls: None,
            mastery: None,
            polarity: None,
            challenge: None,
            stats: (0..4)
                .map(|index| rivens::Attribute {
                    tag: stat.into(),
                    positive: index < 3,
                    raw_roll: Some((0.95 * 1_073_741_823.0_f64).round() as i64),
                })
                .collect(),
        };
        let row = Row::from_riven(build(pool), Some(&catalog));
        assert_eq!(row.disposition, Some(0.7));
        assert_eq!(row.attributes[0].value, Some(107.3));
        let ranks = row.attributes[0].rank_values.unwrap();
        assert_eq!(ranks[0], 11.9);
        assert_eq!(ranks[8], 107.3);
        assert_eq!(row.attributes[0].unit, Some("percent"));
        let missing = Row::from_riven(
            build("/Lotus/Upgrades/Mods/Randomized/Future"),
            Some(&catalog),
        );
        assert_eq!(missing.attributes[0].value, None);
        assert_eq!(missing.attributes[0].rank_values, None);
    }
}

#[tauri::command]
pub(crate) async fn riven_snapshot(
    app: tauri::AppHandle,
    load_values: Option<bool>,
) -> Result<Snapshot, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (catalog, values_warning) = match load_magnitude_catalog(load_values == Some(true)) {
            Ok(catalog) => (catalog, None),
            Err(error) => (None, Some(error)),
        };
        let state = app.state::<Mutex<Library>>();
        let mut library = state.lock().map_err(|error| error.to_string())?;
        let warning = refresh_inventory(&mut library).err();
        let inventory = &library.inventory;
        let source = source_time(inventory);
        let rows = if source.is_some() {
            rivens::project(inventory.snapshot())?
                .into_iter()
                .map(|riven| Row::from_riven(riven, catalog))
                .collect()
        } else {
            Vec::new()
        };
        Ok(Snapshot {
            rows,
            source,
            warning,
            values_ready: catalog.is_some(),
            values_warning,
        })
    })
    .await
    .map_err(|error| error.to_string())?
}
