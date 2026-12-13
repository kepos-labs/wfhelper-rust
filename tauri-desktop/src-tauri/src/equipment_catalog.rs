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
    ACTIVE.set(data).is_err_and(|next| ACTIVE.get() != Some(&next))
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
    Some(graph)
}
