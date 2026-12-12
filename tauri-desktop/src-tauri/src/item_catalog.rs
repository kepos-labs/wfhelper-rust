//! Exact-ID presentation from the public, versioned WFCD and PEP projections.

use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
    sync::LazyLock,
};
use wfhelper_rust::icons::browse_icon_url;

const DATA: &str = include_str!("item_catalog/projection.tsv");
const WFCD_IMAGES: &str = "https://cdn.jsdelivr.net/gh/WFCD/warframe-items@1.1276.6/data/img/";

static NAME_KEYS: LazyLock<Vec<(&str, &str)>> = LazyLock::new(|| {
    include_str!("item_catalog/name-keys.tsv")
        .lines()
        .map(|line| line.split_once('\t').expect("item ID and name key"))
        .collect()
});

/// Direct PEP names only. Composed relics and recipes have no individual dictionary key.
pub(crate) fn name_key(id: &str) -> Option<&'static str> {
    let index = NAME_KEYS.binary_search_by_key(&id, |(key, _)| *key).ok()?;
    Some(NAME_KEYS[index].1)
}

type Dictionary = HashMap<String, String>;

fn dictionary(bytes: &[u8]) -> Dictionary {
    let decoder = flate2::read::ZlibDecoder::new(bytes);
    serde_json::from_reader(std::io::BufReader::new(decoder)).expect("bundled WFHelper item names")
}

static FRENCH_NAMES: LazyLock<Dictionary> =
    LazyLock::new(|| dictionary(include_bytes!(concat!(env!("OUT_DIR"), "/fr.zlib"))));
static ENGLISH_NAMES: LazyLock<Dictionary> =
    LazyLock::new(|| dictionary(include_bytes!(concat!(env!("OUT_DIR"), "/en.zlib"))));

/// Reuse one resolver per projection. The caller resolves "auto" before construction.
/// Only the selected dictionary is parsed, plus English on the first missing translation.
pub(crate) struct ItemNames {
    localized: Option<Cow<'static, Dictionary>>,
}

impl ItemNames {
    pub(crate) fn new(code: &str) -> Self {
        let json: &[u8] = match code {
            "fr" => {
                return Self {
                    localized: Some(Cow::Borrowed(&FRENCH_NAMES)),
                }
            }
            "de" => include_bytes!(concat!(env!("OUT_DIR"), "/de.zlib")),
            "es" => include_bytes!(concat!(env!("OUT_DIR"), "/es.zlib")),
            "it" => include_bytes!(concat!(env!("OUT_DIR"), "/it.zlib")),
            "ja" => include_bytes!(concat!(env!("OUT_DIR"), "/ja.zlib")),
            "ko" => include_bytes!(concat!(env!("OUT_DIR"), "/ko.zlib")),
            "pl" => include_bytes!(concat!(env!("OUT_DIR"), "/pl.zlib")),
            "pt" => include_bytes!(concat!(env!("OUT_DIR"), "/pt.zlib")),
            "ru" => include_bytes!(concat!(env!("OUT_DIR"), "/ru.zlib")),
            "tc" => include_bytes!(concat!(env!("OUT_DIR"), "/tc.zlib")),
            "th" => include_bytes!(concat!(env!("OUT_DIR"), "/th.zlib")),
            "tr" => include_bytes!(concat!(env!("OUT_DIR"), "/tr.zlib")),
            "uk" => include_bytes!(concat!(env!("OUT_DIR"), "/uk.zlib")),
            "zh" => include_bytes!(concat!(env!("OUT_DIR"), "/zh.zlib")),
            // English and unsupported codes both use the canonical English fallback.
            _ => return Self { localized: None },
        };
        Self {
            localized: Some(Cow::Owned(dictionary(json))),
        }
    }

    /// Directly localizable items only, in canonical ID order. No per-row index search.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (&'static str, &str)> {
        NAME_KEYS.iter().map(move |&(id, key)| (id, self.name(key)))
    }

    // Same product join and language-specific word order as Electron localizeItemName.
    pub(crate) fn display_names(&self) -> std::collections::BTreeMap<&'static str, String> {
        let mut labels: std::collections::BTreeMap<_, _> =
            self.iter().map(|(id, label)| (id, label.to_owned())).collect();
        let pattern = self.name("/Lotus/Language/Items/BlueprintAndItem");
        let pattern = if pattern.contains("|ITEM|") { pattern } else { "|ITEM| Blueprint" };
        for line in include_str!("item_catalog/blueprint-products.tsv").lines() {
            let Some((id, product)) = line.split_once('\t') else { continue };
            if let Some(key) = name_key(product) {
                labels.entry(id).or_insert_with(|| pattern.replacen("|ITEM|", self.name(key), 1));
            }
        }
        labels
    }

    /// Accept an exact catalog ID or a DE language key already held by the caller.
    pub(crate) fn name<'a>(&'a self, id: &'a str) -> &'a str {
        let key = if id.starts_with("/Lotus/Language/") {
            id
        } else if let Some(key) = name_key(id) {
            key
        } else {
            return name(id);
        };
        self.localized
            .as_ref()
            .and_then(|dict| dict.get(key))
            .map(String::as_str)
            .filter(|value| !value.trim().is_empty())
            .or_else(|| english_name(key))
            .unwrap_or_else(|| name(id))
    }
}

// Electron's sanitizeDisplayName strips one leading DE category marker from
// the English fallback, keeping the marker if it is the entire name.
fn english_name(key: &str) -> Option<&'static str> {
    let raw = ENGLISH_NAMES.get(key)?.trim();
    if let Some((tag, rest)) = raw.strip_prefix('<').and_then(|s| s.split_once('>')) {
        if (1..=24).contains(&tag.len()) && !rest.trim().is_empty() {
            return Some(rest.trim());
        }
    }
    (!raw.is_empty()).then_some(raw)
}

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

static BLUEPRINT_PRODUCTS: LazyLock<Vec<(&str, &str)>> = LazyLock::new(|| {
    include_str!("item_catalog/blueprint-products.tsv").lines()
        .filter_map(|line| line.split_once('\t')).collect()
});

pub(crate) fn bundled_product(blueprint: &str) -> Option<&'static str> {
    let index = BLUEPRINT_PRODUCTS.binary_search_by_key(&blueprint, |(key, _)| *key).ok()?;
    Some(BLUEPRINT_PRODUCTS[index].1)
}

/// Prefer the active generation, even if its recipes aren't sold on the market.
pub(crate) fn component_blueprints<'a>(
    id: &str,
    recipes: Option<&'a wfhelper_rust::recipes::RecipeBook>,
) -> Vec<&'a str> {
    let active: Vec<_> = recipes.into_iter().flatten()
        .filter(|(_, recipe)| recipe.product == id)
        .map(|(key, _)| key.as_str())
        .collect();
    if !active.is_empty() { return active; }
    BLUEPRINT_PRODUCTS.iter()
        .filter_map(|&(key, product)| {
            (product == id && !recipes.is_some_and(|book| book.contains_key(key))).then_some(key)
        })
        .collect()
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
    row(id).is_some() || crate::equipment_catalog::active().is_some_and(|graph| graph.names.contains_key(id))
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
    if id.starts_with("/Lotus/Language/") {
        if let Some(bundled) = FRENCH_NAMES.get(id).filter(|name| name.as_str() != basename) {
            return bundled;
        }
    }
    row(id)
        .map(|row| row.name)
        .filter(|value| !value.is_empty())
        .or_else(|| crate::equipment_catalog::active()?.names.get(id).map(String::as_str))
        .unwrap_or(basename)
}

pub(crate) fn presentation(id: &str) -> Presentation<'_> {
    let source = row(id);
    Presentation {
        name: name(id),
        image: source.and_then(|row| browse_icon_url(row.texture)),
        fallback_image: crate::equipment_catalog::active().and_then(|graph| {
            let file = graph.images.get(id)?;
            // Only a vetted basename and a validated numeric release are allowed.
            wfcd_image(file)?;
            Some(format!("https://cdn.jsdelivr.net/gh/WFCD/warframe-items@{}/data/img/{file}", graph.version))
        }).or_else(|| source.and_then(|row| wfcd_image(row.image))),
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
    fn name_keys_are_unique_exact_catalog_ids_with_an_english_fallback() {
        assert!(NAME_KEYS.windows(2).all(|pair| pair[0].0 < pair[1].0));
        for &(id, key) in NAME_KEYS.iter() {
            assert!(contains(id), "{id}");
            assert!(key.starts_with("/Lotus/Language/"), "{id}");
            assert!(ENGLISH_NAMES.get(key).is_some_and(|s| !s.trim().is_empty()), "{key}");
        }
        let id = "/Lotus/Types/Items/MiscItems/Tellurium";
        assert_eq!(name_key(id), Some("/Lotus/Language/Items/Tellurium"));
        assert_eq!(name_key("/Lotus/Other/Tellurium"), None);
        assert_eq!(name_key("/Lotus/Types/Items/MiscItems/tellurium"), None);
    }

    #[test]
    fn explicit_locales_do_not_change_default_names_or_invent_keys_for_composed_names() {
        let id = "/Lotus/Types/Items/MiscItems/Tellurium";
        let french = ItemNames::new("fr");
        let german = ItemNames::new("de");
        assert_eq!(french.name(id), "Tellure");
        // The sparse German dictionary omits names identical to English.
        assert_eq!(german.name(id), "Tellurium");
        assert_eq!(ItemNames::new("unsupported").name(id), "Tellurium");
        assert_eq!(name(id), "Tellure");
        assert_eq!(french.name("/Lotus/Language/Items/Tellurium"), "Tellure");
        assert_eq!(french.name("/Lotus/Other/Tellurium"), "Tellurium");
        for composed in [
            "/Lotus/Types/Game/Projections/T1VoidProjectionABronze",
            "/Lotus/Types/Gameplay/EntratiLab/Quest/GargoyleRecipeItem",
        ] {
            assert_eq!(name_key(composed), None);
            assert_eq!(german.name(composed), name(composed));
        }
        assert_eq!(german.name("/Lotus/Powersuits/Archwing/SupportJetPack/SupportJetPack"), "Amesha");
    }

    #[test]
    fn offline_dictionaries_resolve_each_game_locale_including_both_chinese_variants() {
        let id = "/Lotus/Objects/Tenno/Props/TnoLisetTextProjector";
        for (locale, expected) in [
            ("en", "Note Beacon"), ("de", "Nachrichten-Signal"), ("es", "Baliza de notas"),
            ("fr", "Balise d'Annonces"), ("it", "Segnalatore Annunci"), ("ja", "お知らせビーコン"),
            ("ko", "메모 비컨"), ("pl", "Znacznik Informacyjny"), ("pt", "Sinalizador de Mensagens"),
            ("ru", "Маяк с Текстом"), ("tc", "註解標示"), ("th", "ไฟสัญญาณแสดงข้อความ"),
            ("tr", "Not Göstergesi"), ("uk", "Маяк із текстом"), ("zh", "注释立标"),
        ] {
            assert_eq!(ItemNames::new(locale).name(id), expected, "{locale}");
        }
    }

    #[test]
    fn recipe_labels_use_the_exact_product_and_local_blueprint_pattern() {
        let id = "/Lotus/Types/Recipes/Components/FormaBlueprint";
        assert_eq!(ItemNames::new("fr").display_names()[id], "Forma (Schéma)");
        assert_eq!(ItemNames::new("en").display_names()[id], "Forma Blueprint");
        assert_eq!(ItemNames::new("es").display_names()[id], "Plano de Forma");
        assert!(!ItemNames::new("fr").display_names().contains_key("/Lotus/Other/FormaBlueprint"));
    }

    #[test]
    fn bulk_names_preserve_distinct_ids_sharing_a_key_and_match_single_lookups() {
        let names = ItemNames::new("de");
        let by_id: HashMap<_, _> = names.iter().collect();
        assert_eq!(by_id.len(), NAME_KEYS.len());
        for &(id, _) in NAME_KEYS.iter() {
            assert_eq!(by_id[id], names.name(id), "{id}");
        }
    }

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
