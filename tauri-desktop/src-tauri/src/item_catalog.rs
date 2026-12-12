//! Exact-ID presentation from the public, versioned WFCD and PEP projections.

use std::{collections::{HashMap, HashSet}, sync::LazyLock};
use wfhelper_rust::icons::browse_icon_url;

const DATA: &str = include_str!("item_catalog/projection.tsv");
const WFCD_IMAGES: &str = "https://cdn.jsdelivr.net/gh/WFCD/warframe-items@1.1276.6/data/img/";

static FRENCH_NAMES: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../src/data/itemNames/fr.json"))
        .expect("catalogue français WFHelper")
});

static DESCRIPTIONS: LazyLock<Vec<(&str, &str)>> = LazyLock::new(|| {
    include_str!("item_catalog/descriptions.tsv")
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .collect()
});

pub(crate) fn description(id: &str) -> Option<&'static str> {
    let index = DESCRIPTIONS.binary_search_by_key(&id, |(key, _)| *key).ok()?;
    Some(DESCRIPTIONS[index].1)
}

pub(crate) fn mastery_category(id: &str) -> Option<&'static str> {
    static CATEGORIES: LazyLock<Vec<(&str, &str)>> = LazyLock::new(|| {
        include_str!("item_catalog/mastery-categories.tsv")
            .lines()
            .filter_map(|line| line.split_once('\t'))
            .collect()
    });
    let index = CATEGORIES.binary_search_by_key(&id, |(key, _)| *key).ok()?;
    Some(CATEGORIES[index].1)
}

struct Row {
    id: &'static str,
    name: &'static str,
    texture: &'static str,
    image: &'static str,
}

static INDEX: LazyLock<Vec<Row>> = LazyLock::new(|| {
    DATA.lines()
        .filter_map(|line| {
            let mut fields = line.split('\t');
            Some(Row {
                id: fields.next()?,
                name: fields.next()?,
                texture: fields.next()?,
                image: fields.next()?,
            })
        })
        .collect()
});

pub(crate) struct Presentation<'a> {
    pub(crate) name: &'a str,
    pub(crate) image: Option<String>,
    pub(crate) fallback_image: Option<String>,
}

fn row(id: &str) -> Option<&'static Row> {
    let index = INDEX.binary_search_by(|row| row.id.cmp(id)).ok()?;
    INDEX.get(index)
}

pub(crate) fn contains(id: &str) -> bool {
    row(id).is_some()
}

/// A drop location identifies a relic family, not a particular inventory stack.
/// Only accept an unambiguous canonical intact projection.
pub(crate) fn relic_source_id(location: &str) -> Option<&'static str> {
    let family = location.trim().strip_suffix(" Relic")?;
    let mut matches = INDEX.iter().filter(|row| {
        row.name.strip_suffix(" Intact")
            .is_some_and(|name| name.strip_suffix(" Relic").unwrap_or(name) == family)
            && (row.id.starts_with("/Lotus/Types/Game/Projections/") || row.id.starts_with("/Lotus/Relics/"))
    });
    let id = matches.next()?.id;
    matches.next().is_none().then_some(id)
}

#[test]
fn relic_source_requires_the_complete_location_and_preserves_the_code() {
    assert_eq!(relic_source_id("Lith S1 Relic"), Some("/Lotus/Types/Game/Projections/T1VoidProjectionABronze"));
    assert_eq!(relic_source_id("Lith S Relic"), None);
    assert_eq!(relic_source_id("Lith S1 Radiant Relic"), None);
}

pub(crate) fn canonical_name(id: &str) -> Option<&'static str> {
    row(id).map(|entry| entry.name).filter(|name| !name.is_empty())
}

pub(crate) fn name(id: &str) -> &str {
    let basename = id.rsplit('/').next().unwrap_or(id);
    if let Some(bundled) = FRENCH_NAMES.get(id).filter(|name| name.as_str() != basename) {
        return bundled;
    }
    row(id)
        .map(|row| row.name)
        .filter(|value| !value.is_empty())
        .unwrap_or(basename)
}

pub(crate) fn presentation(id: &str) -> Presentation<'_> {
    let source = row(id);
    Presentation {
        name: name(id),
        image: source.and_then(|row| browse_icon_url(row.texture)),
        fallback_image: source.and_then(|row| wfcd_image(row.image)),
    }
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FavoriteCandidate {
    id: &'static str,
    name: &'static str,
    image: Option<String>,
    fallback_image: Option<String>,
}

pub(crate) fn favorite_candidates(query: &str, exclude: &[String]) -> Vec<FavoriteCandidate> {
    let query = fold(query.trim());
    if query.chars().count() < 2 { return Vec::new() }
    let terms: Vec<_> = query.split_whitespace().collect();
    let exclude: HashSet<_> = exclude.iter().map(String::as_str).collect();
    let mut matching: Vec<_> = INDEX.iter()
        .filter(|item| item.id.starts_with("/Lotus/") && !exclude.contains(item.id))
        .filter_map(|item| {
            let label = name(item.id);
            if label.is_empty() || item.id.rsplit('/').next() == Some(label) { return None }
            let searchable = fold(label);
            let id = (item.id.rsplit('/').next().unwrap_or(item.id)).to_ascii_lowercase();
            terms.iter().all(|term| searchable.contains(term) || id.contains(term)).then_some((
                searchable != query, !searchable.starts_with(&query), searchable, item.id, label,
            ))
        }).collect();
    matching.sort_unstable();
    matching.into_iter().take(12).map(|(_, _, _, id, name)| {
        let item = presentation(id);
        FavoriteCandidate { id, name, image: item.image, fallback_image: item.fallback_image }
    }).collect()
}

pub(crate) fn fold(value: &str) -> String {
    value.chars().flat_map(char::to_lowercase).map(|character| match character {
        'à' | 'â' | 'ä' => 'a',
        'ç' => 'c',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'î' | 'ï' => 'i',
        'ô' | 'ö' => 'o',
        'ù' | 'û' | 'ü' => 'u',
        'ÿ' => 'y',
        other => other,
    }).collect()
}

fn wfcd_image(name: &str) -> Option<String> {
    let (base, extension) = name.rsplit_once('.')?;
    let safe = name.len() <= 180
        && !base.is_empty()
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b'.'))
        && matches!(extension, "png" | "webp" | "jpg" | "jpeg");
    safe.then(|| format!("{WFCD_IMAGES}{name}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wishlist_search_uses_localized_whole_names_and_keeps_exact_ids() {
        let rows = favorite_candidates("arcane concentration", &[]);
        assert_eq!(rows[0].name, "Arcane Concentration");
        assert_eq!(rows[0].id, "/Lotus/Upgrades/CosmeticEnhancers/Utility/AbilityDurationOnCast");
        let excluded = vec![rows[0].id.to_owned()];
        assert!(!favorite_candidates("arcane concentration", &excluded).iter().any(|item| item.id == excluded[0]));
        assert!(favorite_candidates("a", &[]).is_empty());
        assert!(favorite_candidates("coda", &[]).len() <= 12);
    }

    #[test]
    fn resolves_equipment_names_without_matching_an_unrelated_basename() {
        let daikyu = "/Lotus/Weapons/Tenno/Bows/AsymetricalBow/AsymetricalBow";
        assert_eq!(name(daikyu), "Daikyu");
        assert_eq!(name("/Lotus/Other/AsymetricalBow"), "AsymetricalBow");
        assert_eq!(
            name("/Lotus/Language/Menu/CraftingComponent_ArchRailgunBarrel"),
            "Velocitus - Canon"
        );
    }

    #[test]
    fn descriptions_use_the_canonical_item_and_preserve_localized_text() {
        assert!(DESCRIPTIONS.windows(2).all(|rows| rows[0].0 < rows[1].0));
        let rhino = description("/Lotus/Powersuits/Rhino/Rhino").unwrap();
        let rhino_prime = description("/Lotus/Powersuits/Rhino/RhinoPrime").unwrap();
        assert!(rhino.starts_with("Rhino a du punch"));
        assert_ne!(rhino, rhino_prime);
        assert_eq!(description("/Lotus/Other/Rhino"), None);
    }

    #[test]
    fn mastery_categories_classify_weapons_without_a_slot_in_their_path() {
        let flechette = "/Lotus/Weapons/Tenno/ThrowingWeapons/TnOraxiaFlechette/TnOraxiaFlechette";
        assert_eq!(mastery_category(flechette), Some("Secondaires"));
        assert_eq!(mastery_category("/Lotus/Other/TnOraxiaFlechette"), None);
    }

    #[test]
    fn resolves_arcane_by_exact_game_id_with_two_published_images() {
        let id = "/Lotus/Upgrades/CosmeticEnhancers/Utility/AbilityDurationOnCast";
        assert!(INDEX.windows(2).all(|rows| rows[0].id < rows[1].id));
        let metadata = presentation(id);
        assert_eq!(metadata.name, "Arcane Concentration");
        assert_eq!(metadata.image.as_deref(), Some("https://browse.wf/Lotus/Interface/Icons/CosmeticEnhancers/Arcanes/Projections/ArcaneProjectionAO.png"));
        assert_eq!(metadata.fallback_image.as_deref(), Some("https://cdn.jsdelivr.net/gh/WFCD/warframe-items@1.1276.6/data/img/ArcaneProjectionAO.png"));
        assert!(row(&id.to_lowercase()).is_none());
        assert!(presentation("/Lotus/Unknown").image.is_none());
        assert!(wfcd_image("../outside.png").is_none());
    }
}
