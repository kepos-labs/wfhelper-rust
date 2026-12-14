//! The equipment graph supplies borrowed IDs to long-lived views. Keep one
//! immutable generation per session. A newer graph takes effect on restart.
use crate::inventory_sets::EquipmentStatus;
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::OnceLock,
};

type Parts = Vec<(String, u64)>;
pub(crate) type Set = (String, String, Parts);
type Status = (
    Option<bool>,
    Option<bool>,
    Option<u16>,
    Option<u8>,
    Option<u64>,
);
#[derive(Deserialize, PartialEq)]
pub(crate) struct Equipment {
    pub masterable: Vec<String>,
    status: BTreeMap<String, Status>,
    pub categories: BTreeMap<String, String>,
    pub images: BTreeMap<String, String>,
    pub prime_sets: Vec<Set>,
    #[serde(skip)]
    pub prime_products: BTreeMap<String, String>,
    pub mastery_sets: Vec<Set>,
    pub mastery_parts: Vec<(String, Parts)>,
    #[serde(skip)]
    pub names: BTreeMap<String, String>,
    #[serde(skip)]
    pub varzia: Value,
    #[serde(skip)]
    pub bounties: Value,
    #[serde(skip)]
    pub syndicates: Value,
    #[serde(skip)]
    pub version: String,
}
static ACTIVE: OnceLock<Equipment> = OnceLock::new();
pub(crate) fn active() -> Option<&'static Equipment> {
    ACTIVE.get()
}
pub(crate) fn activate(data: Equipment) -> bool {
    // A re-signature or a relic-only update changes the ETag without changing this graph.
    ACTIVE
        .set(data)
        .is_err_and(|next| ACTIVE.get() != Some(&next))
}
pub(crate) fn ids() -> impl Iterator<Item = &'static str> {
    let ready = active();
    crate::mastery_view::MASTERABLE_IDS
        .lines()
        .filter(move |_| ready.is_none())
        .chain(
            ready
                .into_iter()
                .flat_map(|data| data.masterable.iter().map(String::as_str)),
        )
}
fn valid(id: &str) -> bool {
    id.starts_with("/Lotus/") && id.len() <= 512 && !id.chars().any(char::is_control)
}
fn parts_ok(parts: &Parts) -> bool {
    let mut ids = BTreeSet::new();
    !parts.is_empty()
        && parts.len() <= 128
        && parts
            .iter()
            .all(|(id, n)| valid(id) && ids.insert(id) && (1..=1_000_000).contains(n))
}
impl Equipment {
    pub fn status(&self, id: &str) -> Option<EquipmentStatus> {
        let &(prime, vaulted, mastery_required, mastery_cap, mastery_xp_per_rank) =
            self.status.get(id)?;
        Some(EquipmentStatus {
            prime,
            vaulted,
            mastery_required,
            mastery_cap,
            mastery_xp_per_rank,
        })
    }
    fn coherent(&self) -> bool {
        let mut roots = BTreeSet::new();
        self.masterable.len() >= 760
            && self.masterable.windows(2).all(|pair| pair[0] < pair[1])
            && self.masterable.iter().all(|id| {
                valid(id)
                    && matches!(
                        self.status.get(id),
                        // WFCD can list new gear before the public export supplies its rank cap.
                        // Preserve the unknown cap rather than estimating XP from an invented rank.
                        Some((_, _, _, None | Some(1..=100), Some(100 | 200)))
                    )
            })
            && self.categories.len() >= 3000
            && self.categories.iter().all(|(id, kind)| {
                valid(id)
                    && matches!(
                        kind.as_str(),
                        "Warframe"
                            | "Archwing"
                            | "Companion"
                            | "Primary"
                            | "Secondary"
                            | "Melee"
                            | "Gear"
                            | "Appearance"
                            | "Modular"
                    )
            })
            && self.images.len() >= 10000
            && self
                .images
                .iter()
                .all(|(id, file)| valid(id) && crate::public_image(file).is_some())
            && self.prime_sets.len() >= 150
            && self.mastery_sets.len() >= 12
            && self.mastery_parts.len() >= 200
            && self
                .prime_sets
                .iter()
                .chain(&self.mastery_sets)
                .all(|(id, group, parts)| {
                    valid(id)
                        && roots.insert(id)
                        && !group.is_empty()
                        && parts.len() >= 2
                        && parts_ok(parts)
                })
            && self
                .mastery_parts
                .iter()
                .all(|(id, parts)| valid(id) && roots.insert(id) && parts_ok(parts))
    }
}
// A new Warframe can reach WFCD before the recipe export. Use a blueprint as
// the traded part only when the same signed generation confirms it as a drop.
// Keep the original product for mastery, never as an extra sellable copy.
fn reconcile_prime_parts(
    data: &Value,
    sets: &mut [Set],
    names: &mut BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    let mut products = BTreeMap::new();
    if !sets.iter().any(|(_, group, parts)| {
        group == "Warframes" && parts.iter().any(|(id, _)| id.ends_with("Component"))
    }) {
        return products;
    }
    let drops: BTreeMap<_, _> = data["relics"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|relic| relic["rewards"].as_array().into_iter().flatten())
        .filter_map(|reward| Some((reward["item"]["uniqueName"].as_str()?, &reward["item"])))
        .collect();
    for (root, group, parts) in sets {
        if group != "Warframes" {
            continue;
        }
        let Some(name) = root
            .rsplit('/')
            .next()
            .filter(|name| name.ends_with("Prime"))
        else {
            continue;
        };
        let prefix = format!("/Lotus/Types/Recipes/WarframeRecipes/{name}");
        let main = format!("{prefix}Blueprint");
        if !parts.iter().any(|(id, _)| id == &main) {
            continue;
        }
        // The signed reward title also covers the gap before translations
        // arrive. Never overwrite an existing catalogue name.
        let reward_name = |id: &str| {
            drops.get(id)?["name"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty() && s.len() <= 256 && !s.chars().any(char::is_control))
        };
        if let Some(title) = reward_name(&main) {
            names.entry(main).or_insert_with(|| title.to_owned());
            if let Some(base) = title
                .strip_suffix(" Blueprint")
                .filter(|base| base.ends_with(" Prime"))
            {
                names.entry(root.clone()).or_insert_with(|| base.to_owned());
            }
        }
        for slot in ["Chassis", "Helmet", "Systems"] {
            let component = format!("{prefix}{slot}Component");
            let blueprint = format!("{prefix}{slot}Blueprint");
            if !parts.iter().any(|(id, _)| id == &component)
                || parts.iter().any(|(id, _)| id == &blueprint)
                || !drops.contains_key(blueprint.as_str())
                || drops.contains_key(component.as_str())
                || data["recipes"]
                    .get(&blueprint)
                    .is_some_and(|recipe| recipe["resultType"].as_str() != Some(component.as_str()))
                || data["items"]
                    .get(&blueprint)
                    .is_some_and(|item| item["product"].as_str() != Some(component.as_str()))
            {
                continue;
            }
            if let Some((id, _)) = parts.iter_mut().find(|(id, _)| id == &component) {
                *id = blueprint.clone();
                if let Some(title) = reward_name(&blueprint) {
                    names
                        .entry(blueprint.clone())
                        .or_insert_with(|| title.to_owned());
                    if let Some(base) = title.strip_suffix(" Blueprint") {
                        names
                            .entry(component.clone())
                            .or_insert_with(|| base.to_owned());
                    }
                }
                products.insert(blueprint, component);
            }
        }
    }
    products
}

pub(crate) fn parse(data: &Value) -> Option<Equipment> {
    let mut graph = Equipment::deserialize(data.get("equipment")?).ok()?;
    if !graph.coherent() {
        return None;
    }
    let packs = data.get("varzia")?.as_object()?;
    if packs.len() < 110 {
        return None;
    }
    for (id, pack) in packs {
        if !id.starts_with("/Lotus/Types/StoreItems/Packages/MegaPrimeVault/") {
            return None;
        }
        for part in pack["components"].as_array()? {
            if !valid(part["typeName"].as_str()?)
                || !(1..=10000).contains(&part["purchaseQuantity"].as_u64()?)
            {
                return None;
            }
        }
    }
    graph.varzia = data["varzia"].clone();
    if data["generator"].as_u64()? >= 4 {
        let tasks = &data["bounties"];
        if tasks["stages"].as_object()?.len() < 76
            || tasks["objectives"].as_object()?.len() < 130
            || tasks["stages"]["oracleNodes"].as_object()?.len() < 20
        {
            return None;
        }
        graph.bounties = tasks.clone();
        wfhelper_rust::syndicates::validate_ranks(&data["syndicates"]).ok()?;
        graph.syndicates = data["syndicates"].clone();
    }
    // catalog_cache validates the upstream version before calling parse.
    graph.version = data["wfcd"].as_str()?.to_owned();
    for (id, item) in data["items"].as_object()? {
        if let Some(name) = item["name"].as_str().filter(|n| !n.trim().is_empty()) {
            graph.names.insert(id.clone(), name.to_owned());
        }
    }
    graph.prime_products = reconcile_prime_parts(data, &mut graph.prime_sets, &mut graph.names);
    Some(graph)
}

#[test]
fn signed_relic_id_reconciles_only_a_unique_uncontradicted_prime_slot() {
    use serde_json::json;
    let prefix = "/Lotus/Types/Recipes/WarframeRecipes/FuturePrime";
    let main = format!("{prefix}Blueprint");
    let chassis = format!("{prefix}ChassisComponent");
    let schema = format!("{prefix}ChassisBlueprint");
    let helmet = format!("{prefix}HelmetComponent");
    let systems = format!("{prefix}SystemsComponent");
    let mut sets = vec![(
        "/Lotus/Powersuits/Future/FuturePrime".into(),
        "Warframes".into(),
        vec![
            (main.clone(), 1),
            (chassis.clone(), 1),
            (helmet.clone(), 1),
            (systems.clone(), 1),
        ],
    )];
    let data = json!({
        "relics":[{"rewards":[
            {"item":{"uniqueName":main,"name":"Future Prime Blueprint"}},
            {"item":{"uniqueName":schema,"name":"Future Prime Chassis Blueprint"}},
            {"item":{"uniqueName":format!("{prefix}SystemsBlueprint")}}
        ]}],
        "recipes":{(format!("{prefix}SystemsBlueprint")):{"resultType":"/Lotus/Other"}}
    });
    let mut names = BTreeMap::from([(main.clone(), "Schéma localisé".to_owned())]);
    let links = reconcile_prime_parts(&data, &mut sets, &mut names);
    assert_eq!(names[&sets[0].0], "Future Prime");
    assert_eq!(names[&schema], "Future Prime Chassis Blueprint");
    assert_eq!(names[&main], "Schéma localisé");
    assert_eq!(links, BTreeMap::from([(schema.clone(), chassis.clone())]));
    assert_eq!(
        sets[0].2,
        [(main, 1), (schema, 1), (helmet, 1), (systems, 1)]
    );
    sets[0].2.push((chassis, 1));
    assert!(reconcile_prime_parts(&data, &mut sets, &mut names).is_empty());
}
