//! Read-only projection of public Warframe Public Export Plus icon metadata.

use crate::icons::browse_icon_url;
use serde_core::de::{Deserialize, Deserializer, IgnoredAny, MapAccess, Visitor};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fmt,
    fs::File,
    io::{BufReader, Read},
    path::Path,
};

/// Public category datasets used by WFHelper 2.1.1. Live data can change.
pub const BROWSE_CATEGORY_URLS: &[&str] = &[
    "https://browse.wf/warframe-public-export-plus/ExportWarframes.json",
    "https://browse.wf/warframe-public-export-plus/ExportWeapons.json",
    "https://browse.wf/warframe-public-export-plus/ExportResources.json",
    "https://browse.wf/warframe-public-export-plus/ExportRelics.json",
    "https://browse.wf/warframe-public-export-plus/ExportUpgrades.json",
    "https://browse.wf/warframe-public-export-plus/ExportArcanes.json",
    "https://browse.wf/warframe-public-export-plus/ExportSentinels.json",
    "https://browse.wf/warframe-public-export-plus/ExportRailjackWeapons.json",
    "https://browse.wf/warframe-public-export-plus/ExportKeys.json",
];

const MAX_BYTES: u64 = 32 * 1024 * 1024;
const MAX_ROWS: usize = 100_000;

#[derive(Debug, Default)]
pub struct IconCatalog(BTreeMap<String, String>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconCatalogError {
    Read,
    TooLarge,
    MalformedJson,
    WrongShape,
    TooManyRows,
    NoIcons,
}

impl fmt::Display for IconCatalogError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(match self {
            Self::Read => "Impossible de lire le catalogue d’icônes",
            Self::TooLarge => "Le catalogue d’icônes dépasse 32 Mio",
            Self::MalformedJson => "Le catalogue d’icônes contient du JSON illisible",
            Self::WrongShape => "Le catalogue d’icônes doit être indexé par identifiant de jeu",
            Self::TooManyRows => "Le catalogue d’icônes dépasse 100 000 lignes",
            Self::NoIcons => "Le catalogue ne contient aucune icône Browse.wf valide",
        })
    }
}

impl std::error::Error for IconCatalogError {}

impl IconCatalog {
    pub fn load(path: &Path) -> Result<Self, IconCatalogError> {
        let file = File::open(path).map_err(|_| IconCatalogError::Read)?;
        if file.metadata().map_err(|_| IconCatalogError::Read)?.len() > MAX_BYTES {
            return Err(IconCatalogError::TooLarge);
        }
        let mut reader = BufReader::new(file.take(MAX_BYTES + 1));
        let result = read_catalog(&mut serde_json::Deserializer::from_reader(&mut reader));
        if reader.get_ref().limit() == 0 {
            return Err(IconCatalogError::TooLarge);
        }
        result
    }

    pub fn parse(bytes: &[u8]) -> Result<Self, IconCatalogError> {
        if bytes.len() as u64 > MAX_BYTES {
            return Err(IconCatalogError::TooLarge);
        }
        read_catalog(&mut serde_json::Deserializer::from_slice(bytes))
    }

    pub fn get(&self, exact_id: &str) -> Option<&str> {
        self.0.get(exact_id).map(String::as_str)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Keep existing icons on conflict so callers can order data sources by priority.
    pub fn merge(&mut self, other: Self) {
        for (id, icon) in other.0 {
            self.0.entry(id).or_insert(icon);
        }
    }
}

fn read_catalog<'de, R: serde_json::de::Read<'de>>(
    stream: &mut serde_json::Deserializer<R>,
) -> Result<IconCatalog, IconCatalogError> {
    let catalog = stream.deserialize_map(CatalogVisitor).map_err(|error| {
        if error.is_io() {
            IconCatalogError::Read
        } else if error.is_data() {
            IconCatalogError::WrongShape
        } else {
            IconCatalogError::MalformedJson
        }
    })??;
    stream.end().map_err(|error| {
        if error.is_io() {
            IconCatalogError::Read
        } else {
            IconCatalogError::MalformedJson
        }
    })?;
    Ok(catalog)
}

fn valid_item_id(id: &str) -> bool {
    id.strip_prefix("/Lotus/").is_some_and(|tail| {
        id.len() <= 768
            && !tail.is_empty()
            && tail.split('/').all(|segment| {
                !segment.is_empty()
                    && !matches!(segment, "." | "..")
                    && segment.bytes().all(|c| {
                        c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b'.' | b'\'')
                    })
            })
    })
}

struct CatalogVisitor;

impl<'de> Visitor<'de> for CatalogVisitor {
    type Value = Result<IconCatalog, IconCatalogError>;

    fn expecting(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("a PEP category map keyed by item identifier")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut entries: A) -> Result<Self::Value, A::Error> {
        let mut catalog = IconCatalog::default();
        let mut count = 0;
        while let Some(id) = entries.next_key::<String>()? {
            count += 1;
            if count > MAX_ROWS {
                return Ok(Err(IconCatalogError::TooManyRows));
            }
            if !valid_item_id(&id) || catalog.0.contains_key(&id) {
                entries.next_value::<IgnoredAny>()?;
                continue;
            }
            if let Some(icon) = entries.next_value::<IconRow>()?.0 {
                catalog.0.insert(id, icon);
            }
        }
        if catalog.is_empty() {
            return Ok(Err(IconCatalogError::NoIcons));
        }
        Ok(Ok(catalog))
    }
}

struct IconRow(Option<String>);

impl<'de> Deserialize<'de> for IconRow {
    fn deserialize<D: Deserializer<'de>>(input: D) -> Result<Self, D::Error> {
        input.deserialize_any(IconVisitor)
    }
}

struct IconVisitor;

impl<'de> Visitor<'de> for IconVisitor {
    type Value = IconRow;

    fn expecting(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("an icon-bearing record")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut fields: A) -> Result<IconRow, A::Error> {
        let mut icon = None;
        while let Some(field) = fields.next_key::<String>()? {
            if field == "icon" && icon.is_none() {
                icon = fields
                    .next_value::<Value>()?
                    .as_str()
                    .filter(|link| link.len() <= 2048)
                    .and_then(browse_icon_url);
            } else {
                fields.next_value::<IgnoredAny>()?;
            }
        }
        Ok(IconRow(icon))
    }

    fn visit_unit<E: serde_core::de::Error>(self) -> Result<IconRow, E> {
        Ok(IconRow(None))
    }
    fn visit_bool<E: serde_core::de::Error>(self, _: bool) -> Result<IconRow, E> {
        Ok(IconRow(None))
    }
    fn visit_i64<E: serde_core::de::Error>(self, _: i64) -> Result<IconRow, E> {
        Ok(IconRow(None))
    }
    fn visit_u64<E: serde_core::de::Error>(self, _: u64) -> Result<IconRow, E> {
        Ok(IconRow(None))
    }
    fn visit_f64<E: serde_core::de::Error>(self, _: f64) -> Result<IconRow, E> {
        Ok(IconRow(None))
    }
    fn visit_str<E: serde_core::de::Error>(self, _: &str) -> Result<IconRow, E> {
        Ok(IconRow(None))
    }
    fn visit_seq<A: serde_core::de::SeqAccess<'de>>(self, mut seq: A) -> Result<IconRow, A::Error> {
        while seq.next_element::<IgnoredAny>()?.is_some() {}
        Ok(IconRow(None))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indexes_exact_pep_keys_and_rejects_noncanonical_images() {
        let catalog = IconCatalog::parse(
            br#"{
          "/Lotus/Frame/A":{"name":"A","icon":"/Lotus/Interface/A.png","extra":{"foo":[1]}},
          "/Lotus/Frame/a":{"icon":"/Lotus/Interface/B.png"},
          "/Lotus/Frame/B":{"icon":"https://elsewhere.test/track.png"},
          "/Lotus/Frame/C":{"icon":"/Lotus/Interface/C.png?secret=test"},
          "/Lotus/Frame/D":{"icon":{"local":"invalid"}},
          "default":{"icon":"/Lotus/Interface/A.png"}
        }"#,
        )
        .unwrap();
        assert_eq!(catalog.len(), 2);
        assert_eq!(
            catalog.get("/Lotus/Frame/A"),
            Some("https://browse.wf/Lotus/Interface/A.png")
        );
        assert_eq!(
            catalog.get("/Lotus/Frame/a"),
            Some("https://browse.wf/Lotus/Interface/B.png")
        );
        assert!(catalog.get("/Lotus/Frame/B").is_none());
    }

    #[test]
    fn requires_a_complete_nonempty_projection_and_merges_sources_in_order() {
        let source = br#"{"/Lotus/Frame/A":{"icon":"/Lotus/Interface/A.png"}}"#;
        let mut catalog = IconCatalog::parse(source).unwrap();
        let newer =
            IconCatalog::parse(br#"{"/Lotus/Frame/A":{"icon":"/Lotus/Interface/B.png"}}"#).unwrap();
        catalog.merge(newer);
        assert_eq!(
            catalog.get("/Lotus/Frame/A"),
            Some("https://browse.wf/Lotus/Interface/A.png")
        );
        assert_eq!(
            IconCatalog::parse(b"[]").unwrap_err(),
            IconCatalogError::WrongShape
        );
        assert_eq!(
            IconCatalog::parse(b"{}").unwrap_err(),
            IconCatalogError::NoIcons
        );
        assert_eq!(
            IconCatalog::parse(&[source.as_slice(), b" null"].concat()).unwrap_err(),
            IconCatalogError::MalformedJson
        );
    }
}
