//! Exact-ID presentation from the public, versioned WFCD and PEP projections.

use std::{collections::HashMap, sync::LazyLock};
use wfhelper_rust::icons::browse_icon_url;

const DATA: &str = include_str!("item_catalog/projection.tsv");
const WFCD_IMAGES: &str = "https://cdn.jsdelivr.net/gh/WFCD/warframe-items@1.1276.6/data/img/";

static FRENCH_NAMES: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../src/data/itemNames/fr.json"))
        .expect("catalogue français WFHelper")
});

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
