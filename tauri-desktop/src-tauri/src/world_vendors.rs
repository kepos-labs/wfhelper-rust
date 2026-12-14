use super::{baro::Stock, currently_available, rows, text, time};
use crate::item_catalog;
use serde_json::{json, Value};
use std::{collections::BTreeSet, sync::LazyLock};
use wfhelper_rust::icons::browse_icon_url;

#[path = "adversary_vendors.rs"]
pub(crate) mod adversary;

fn vendor_id(entry: &Value) -> Option<String> {
    text(&entry["uniqueName"]).map(canonical_id)
}

pub(super) fn canonical_id(raw: &str) -> String {
    raw.strip_prefix("/Lotus/StoreItems/")
        .map_or_else(|| raw.to_owned(), |path| format!("/Lotus/{path}"))
}

fn named(entry: &Value) -> Option<String> {
    let source = text(&entry["item"]);
    let id = vendor_id(entry);
    let known = id
        .as_deref()
        .map(item_catalog::name)
        .zip(id.as_deref())
        .filter(|(name, id)| *name != id.rsplit('/').next().unwrap_or(id));
    known.map(|(name, _)| name).or(source).map(str::to_owned)
}

fn prime_item(id: &str, stock: &Stock) -> Option<Value> {
    let item = item_catalog::presentation(id);
    if !item.name.ends_with(" Prime") || (item.image.is_none() && item.fallback_image.is_none()) {
        return None;
    }
    Some(json!({
        "id": id, "name": item.name, "image": item.image, "fallbackImage": item.fallback_image,
        "owned": stock.owns(id),
        "masterable": crate::equipment_catalog::ids().any(|entry| entry == id),
    }))
}

fn resurgence_packs(inventory: &Value, stock: &Stock) -> Vec<Value> {
    const PACK_PREFIX: &str = "/Lotus/Types/StoreItems/Packages/MegaPrimeVault/";
    static CATALOG: LazyLock<Value> = LazyLock::new(|| {
        serde_json::from_str(include_str!("item_catalog/varzia-bundles.json")).expect("catalogue Varzia")
    });
    let mut seen = BTreeSet::new();
    rows(inventory)
        .take(500)
        .filter_map(|row| {
            let id = text(&row["uniqueName"])?;
            if !id.starts_with(PACK_PREFIX) || !seen.insert(id) {
                return None;
            }
            let pack = crate::equipment_catalog::active().and_then(|graph| graph.varzia.get(id)).unwrap_or(&CATALOG[id]);
            let equipment: Option<Vec<_>> = pack["components"].as_array().map(|components| {
                components.iter().filter_map(|component| {
                    let id = canonical_id(text(&component["typeName"])?);
                    let mut item = prime_item(&id, stock)?;
                    item["quantity"] = component["purchaseQuantity"].clone();
                    Some(item)
                }).collect()
            });
            Some(json!({
                "id": id, "name": named(row)?, "image": text(&pack["icon"]).and_then(browse_icon_url),
                "aya": row["credits"].as_u64(), "regalAya": row["ducats"].as_u64(),
                "equipment": equipment,
            }))
        })
        .collect()
}

fn featured_primes(inventory: &Value, stock: &Stock, packs: &[Value]) -> Vec<Value> {
    let mut featured = BTreeSet::new();
    let individual = rows(inventory).take(500).filter_map(|row| {
        let id = vendor_id(row)?;
        if !["/Lotus/Powersuits/", "/Lotus/Weapons/", "/Lotus/Types/Sentinels/"]
            .iter().any(|prefix| id.starts_with(prefix))
        {
            return None;
        }
        let mut item = prime_item(&id, stock)?;
        item["aya"] = json!(row["credits"].as_u64());
        item["regalAya"] = json!(row["ducats"].as_u64());
        Some(item)
    });
    let included = packs.iter().flat_map(|pack| rows(&pack["equipment"]).map(move |item| {
        let mut item = item.clone();
        item["bundleOnly"] = json!(true);
        item["bundleName"] = pack["name"].clone();
        item
    }));
    individual.chain(included)
        .filter(|item| item["id"].as_str().is_some_and(|id| featured.insert(id.to_owned())))
        .take(9)
        .collect()
}

pub(super) fn snapshot(payload: &Value, now: i64, stock: &Stock) -> Value {
    let darvo: Vec<_> = rows(&payload["dailyDeals"])
        .filter_map(|entry| {
            let end = time(&entry["expiry"]).filter(|_| currently_available(entry, now))?;
            let total = entry["total"].as_u64();
            let sold = entry["sold"].as_u64().filter(|sold| total.is_none_or(|total| *sold <= total));
            let catalog_id = vendor_id(entry).filter(|id| item_catalog::contains(id));
            let item = catalog_id.as_deref().map(item_catalog::presentation);
            let masterable = catalog_id.as_ref().is_some_and(|id|
                crate::equipment_catalog::ids().any(|entry| entry == id));
            Some(json!({
                "name": named(entry)?, "end": end,
                "id": catalog_id, "image": item.as_ref().and_then(|item| item.image.as_deref()),
                "fallbackImage": item.as_ref().and_then(|item| item.fallback_image.as_deref()),
                "masterable": masterable, "sold": sold, "total": total,
                "originalPrice": entry["originalPrice"].as_u64(),
                "salePrice": entry["salePrice"].as_u64(),
                "discount": entry["discount"].as_u64().filter(|value| *value <= 100),
                "remainingStock": total.zip(sold).and_then(|(total, sold)| total.checked_sub(sold)),
            }))
        })
        .collect();
    let vault = &payload["vaultTrader"];
    let varzia = time(&vault["activation"])
        .zip(time(&vault["expiry"]))
        .filter(|(start, end)| start < end && now < *end)
        .map(|(start, end)| {
            let offerings: Vec<_> = rows(&vault["inventory"])
                .take(500)
                .filter_map(|entry| {
                    // In this vendor's feed the generic PrimePrice and RegularPrice
                    // fields correspond to Regal Aya and Aya respectively.
                    Some(
                        json!({"name": named(entry)?, "aya": entry["credits"].as_u64(),
                    "regalAya": entry["ducats"].as_u64()}),
                    )
                })
                .collect();
            let next: Vec<_> = rows(&vault["schedule"])
                .filter_map(|entry| {
                    let expiry = time(&entry["expiry"]).filter(|expiry| *expiry > end)?;
                    Some(json!({"name": named(entry)?, "end": expiry}))
                })
                .collect();
            let packs = if now >= start { resurgence_packs(&vault["inventory"], stock) } else { Vec::new() };
            json!({"start": start, "end": end, "location": text(&vault["location"]),
                "offerings": offerings, "announced": next,
                "featured": if now >= start { featured_primes(&vault["inventory"], stock, &packs) } else { Vec::new() },
                "packs": packs})
        });
    let steel = &payload["steelPath"];
    let current = &steel["currentReward"];
    let reward =
        |row: &Value| Some(json!({"name": text(&row["name"])?, "cost": row["cost"].as_u64()}));
    let active = currently_available(steel, now);
    let next = if active { upcoming(steel) } else { Vec::new() };
    let permanent: Vec<_> = rows(&steel["evergreens"]).filter_map(reward).collect();
    let teshin = json!({
        "current": if active { reward(current) } else { None },
        "end": time(&steel["expiry"]).filter(|_| active),
        "next": next, "permanent": permanent,
    });
    let (tenet_end, coda_end) = adversary::windows(now);
    json!({
        "darvo": darvo, "varzia": varzia, "teshin": teshin,
        "adversary": {"tenet": {"end": tenet_end}, "coda": {"end": coda_end}},
    })
}

fn upcoming(steel: &Value) -> Vec<Value> {
    let current = &steel["currentReward"];
    let Some(rotation) = steel["rotation"].as_array().filter(|rows| rows.len() <= 52) else {
        return Vec::new();
    };
    let mut matching = rotation.iter().enumerate().filter(|(_, row)| {
        text(&row["name"]).is_some()
            && row["name"] == current["name"]
            && row["cost"] == current["cost"]
    });
    let (Some((index, _)), None) = (matching.next(), matching.next()) else {
        return Vec::new();
    };
    (1..rotation.len())
        .filter_map(|offset| {
            let row = &rotation[(index + offset) % rotation.len()];
            Some(json!({"name": text(&row["name"])?, "cost": row["cost"].as_u64(), "week": offset}))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn featured_resurgence_prefers_exact_nova_offer_over_the_same_item_in_a_pack() {
        // Adapted from the Nova case in WFHelper 06fa6897 (tests/fixtures/world/circuitFixture.ts).
        // The pinned Public Export maps this SKU to Nova's exact ID and its associated equipment.
        let nova = "/Lotus/Powersuits/AntiMatter/NovaPrime";
        let soma = "/Lotus/Weapons/Tenno/LongGuns/PrimeSoma/PrimeSomaRifle";
        let inventory = json!([
            {"uniqueName":"/Lotus/Types/StoreItems/Packages/MegaPrimeVault/MPVNovaPrimeSinglePack",
             "item":"Nova Prime Single Pack","ducats":6},
            {"uniqueName":"/Lotus/Powersuits/AntiMatter/NovaPrime","item":"Nova Prime","ducats":3},
            {"uniqueName":"/Lotus/Types/StoreItems/Packages/MegaPrimeVault/MPVUnpublishedNovaPack",
             "item":"Nova Prime Pack","ducats":9},
        ]);
        let stock = super::super::baro::stock(None);
        let packs = resurgence_packs(&inventory, &stock);
        let featured = featured_primes(&inventory, &stock, &packs);
        let offers = |id: &str| featured.iter().filter(|row| row["id"] == id).collect::<Vec<_>>();
        assert_eq!(offers(nova).len(), 1);
        assert_eq!(offers(nova)[0]["regalAya"], 3);
        assert!(offers(nova)[0]["bundleOnly"].as_bool().is_none());
        assert_eq!(offers(soma).len(), 1);
        assert_eq!(offers(soma)[0]["bundleOnly"], true);
        assert!(offers(soma)[0]["regalAya"].is_null());
        assert!(packs[1]["equipment"].is_null());
    }

    #[test]
    fn official_varzia_skus_resolve_sevagoth_and_dual_pack_equipment() {
        let sevagoth = "/Lotus/Types/StoreItems/Packages/MegaPrimeVault/MPVSevagothPrimeSinglePack";
        let dual = "/Lotus/Types/StoreItems/Packages/MegaPrimeVault/MPVSevagothHydroidPrimeDualPack";
        let inventory = json!([
            {"uniqueName":sevagoth, "item":"Sevagoth Prime Pack","ducats":6},
            {"uniqueName":dual, "item":"Dual Pack","ducats":10},
            {"uniqueName":"/Lotus/Types/StoreItems/Packages/MegaPrimeVault/UnknownSevagoth",
             "item":"Sevagoth Prime Pack","ducats":6}
        ]);
        let stock = super::super::baro::stock(None);
        let packs = resurgence_packs(&inventory, &stock);
        let ids = |pack: &Value| -> Vec<String> {
            rows(&pack["equipment"]).map(|item| item["id"].as_str().unwrap().to_owned()).collect()
        };
        assert_eq!(ids(&packs[0]), [
            "/Lotus/Powersuits/Wraith/SevagothPrime",
            "/Lotus/Weapons/Tenno/Pistols/PrimeEpitaph/PrimeEpitaphSidearmWeapon",
            "/Lotus/Types/Sentinels/SentinelPowersuits/NautilusPrimeSentinelPowerSuit",
        ]);
        assert_eq!(ids(&packs[1]), [
            "/Lotus/Powersuits/Pirate/HydroidPrime",
            "/Lotus/Powersuits/Wraith/SevagothPrime",
            "/Lotus/Weapons/Tenno/Pistols/PrimeBallistica/PrimeBallistica",
            "/Lotus/Weapons/Tenno/Pistols/PrimeEpitaph/PrimeEpitaphSidearmWeapon",
            "/Lotus/Weapons/Tenno/Melee/Swords/PrimeNamiSkyla/PrimeNamiSkyla",
            "/Lotus/Types/Sentinels/SentinelPowersuits/NautilusPrimeSentinelPowerSuit",
        ]);
        assert_eq!(packs[1]["regalAya"], 10);
        assert!(packs[2]["equipment"].is_null());
    }

    #[test]
    fn varzia_bundle_joins_exact_items_without_claiming_an_individual_price() {
        let bundle = "/Lotus/Types/StoreItems/Packages/MegaPrimeVault/MPVHydroidPrimeSinglePack";
        let unknown = "/Lotus/Types/StoreItems/Packages/MegaPrimeVault/MPVUnpublishedPack";
        let rows = json!([
            {"uniqueName":bundle,"item":"Hydroid Prime Pack","ducats":6},
            {"uniqueName":unknown,"item":"Unpublished Pack","ducats":10},
            {"uniqueName":"/Lotus/StoreItems/Powersuits/Pirate/HydroidPrime","item":"Hydroid Prime","ducats":3}
        ]);
        let stock = super::super::baro::stock(None);
        let packs = resurgence_packs(&rows, &stock);
        assert_eq!(packs[0]["id"], bundle);
        assert_eq!(packs[0]["regalAya"], 6);
        assert_eq!(packs[0]["equipment"].as_array().unwrap().len(), 3);
        assert_eq!(packs[0]["equipment"][0]["id"], "/Lotus/Powersuits/Pirate/HydroidPrime");
        assert_eq!(packs[0]["equipment"][0]["quantity"], 1);
        assert!(packs[1]["equipment"].is_null());
        let featured = featured_primes(&rows, &stock, &packs);
        assert_eq!(featured.len(), 3);
        assert_eq!(featured[0]["regalAya"], 3);
        assert!(featured[1]["regalAya"].is_null());
        assert!(featured[1]["bundleOnly"].as_bool().unwrap());
    }

    #[test]
    fn darvo_offer_resolves_exact_catalog_items_and_preserves_partial_stock() {
        let expiry = "2026-12-06T19:00:00Z";
        let now = wfhelper_rust::world::parse_time(expiry).unwrap() - 1;
        let payload = json!({"dailyDeals": [
            {"uniqueName":"/Lotus/StoreItems/Powersuits/Trapper/Trapper",
             "item":"Vauban","expiry":expiry,"total":150,"sold":71,"salePrice":180,"discount":40},
            {"uniqueName":"/Lotus/Unknown/Vauban","item":"Vauban","expiry":expiry,"total":10,"sold":11},
            {"item":"Hidden","activation":"2026-12-06T19:00:00Z","expiry":"2026-12-06T21:00:00Z"}
        ]});
        let stock = super::super::baro::stock(None);
        let result = snapshot(&payload, now, &stock);
        let deals = result["darvo"].as_array().unwrap();
        assert_eq!(deals.len(), 2);
        assert_eq!(deals[0]["id"], "/Lotus/Powersuits/Trapper/Trapper");
        assert!(deals[0]["image"].is_string());
        assert_eq!(deals[0]["masterable"], true);
        assert_eq!(deals[0]["total"], 150);
        assert_eq!(deals[0]["sold"], 71);
        assert_eq!(deals[0]["remainingStock"], 79);
        assert!(deals[1]["id"].is_null());
        assert!(deals[1]["remainingStock"].is_null());
        assert!(deals[1]["sold"].is_null());
        assert!(snapshot(&payload, now + 1, &stock)["darvo"]
            .as_array()
            .unwrap()
            .iter()
            .all(|deal| deal["name"] != "Vauban"));
    }

    #[test]
    fn featured_resurgence_requires_exact_prime_equipment_and_active_window() {
        let start = wfhelper_rust::world::parse_time("2026-11-26T19:00:00Z").unwrap();
        let end = wfhelper_rust::world::parse_time("2027-01-07T19:20:00Z").unwrap();
        let frame = "/Lotus/StoreItems/Powersuits/Wraith/SevagothPrime";
        let weapon = "/Lotus/StoreItems/Weapons/Tenno/Pistols/PrimeEpitaph/PrimeEpitaphSidearmWeapon";
        let payload = json!({"vaultTrader": {
            "activation":"2026-11-26T19:00:00Z", "expiry":"2027-01-07T19:20:00Z",
            "inventory":[
                {"uniqueName":frame,"ducats":3},
                {"uniqueName":weapon,"ducats":2},
                {"uniqueName":frame,"ducats":3},
                {"uniqueName":"/Lotus/StoreItems/Types/Items/ShipDecos/SevagothPrimeBobbleHead","ducats":1},
                {"uniqueName":"/Lotus/Unknown/SevagothPrime","item":"Sevagoth Prime","ducats":3}
            ]
        }});
        let stock = super::super::baro::stock(None);
        assert_eq!(snapshot(&payload, start - 1, &stock)["varzia"]["featured"], json!([]));
        let result = snapshot(&payload, start, &stock);
        let featured = result["varzia"]["featured"].as_array().unwrap();
        assert_eq!(featured.len(), 2);
        assert_eq!(featured[0]["id"], "/Lotus/Powersuits/Wraith/SevagothPrime");
        assert_eq!(featured[0]["regalAya"], 3);
        assert!(featured[0]["image"].is_string());
        assert_eq!(featured[0]["masterable"], true);
        assert!(featured[0]["owned"].is_null());
        assert!(snapshot(&payload, end, &stock)["varzia"].is_null());

        let inventory = json!({"Suits":[{"ItemType":"/Lotus/Powersuits/Wraith/SevagothPrime"}]});
        let stock = super::super::baro::stock(Some(&inventory));
        let result = snapshot(&payload, start, &stock);
        assert_eq!(result["varzia"]["featured"][0]["owned"], true);
        assert!(result["varzia"]["featured"][1]["owned"].is_null());
    }
    #[test]
    fn current_window_is_required_for_future_cycle_and_bad_stock_stays_unknown() {
        let now = wfhelper_rust::world::parse_time("2026-12-06T10:00:00Z").unwrap();
        let mut payload = json!({
            "dailyDeals": [{"item":"Offer","expiry":"2026-12-06T19:00:00Z","total":10,"sold":11}],
            "vaultTrader": {"activation":"2026-11-26T19:00:00Z","expiry":"2027-01-07T19:20:00Z",
                "inventory":[{"item":"Relic","credits":1},{"item":"Pack","ducats":6}],
                "schedule":[{"item":"Current","expiry":"2027-01-07T19:20:00Z"},
                    {"item":"Next","expiry":"2027-02-04T19:00:00Z"}]},
            "steelPath":{"expiry":"2026-12-07T00:00:00Z","currentReward":{"name":"B","cost":75},
                "rotation":[{"name":"A","cost":50},{"name":"B","cost":75},{"name":"C","cost":90}]}
        });
        let stock = super::super::baro::stock(None);
        let result = snapshot(&payload, now, &stock);
        assert!(result["darvo"][0]["remainingStock"].is_null());
        assert_eq!(result["varzia"]["offerings"][0]["aya"], 1);
        assert_eq!(result["varzia"]["offerings"][1]["regalAya"], 6);
        assert_eq!(result["varzia"]["announced"][0]["name"], "Next");
        assert_eq!(result["teshin"]["next"][0]["name"], "C");
        assert_eq!(result["teshin"]["next"][1]["name"], "A");
        payload["steelPath"]["expiry"] = json!("2026-12-06T09:00:00Z");
        assert!(snapshot(&payload, now, &stock)["teshin"]["next"]
            .as_array()
            .unwrap()
            .is_empty());
    }
}
