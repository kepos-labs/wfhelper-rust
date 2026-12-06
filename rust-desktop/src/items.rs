//! Slim projection of WFCD's item arrays. URLs are kept as metadata only.

use serde_core::de::{Deserialize, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fmt,
    fs::File,
    io::{BufReader, Read},
    path::Path,
};

const MAX_BYTES: u64 = 128 * 1024 * 1024;
const MAX_ROWS: usize = 100_000;

#[derive(Debug, Default)]
pub struct ItemCatalog {
    items: BTreeMap<String, Item>,
    duplicate_rows: usize,
    rejected_rows: usize,
}

#[derive(Debug, Default)]
pub struct Item {
    pub unique_name: String,
    pub name: String,
    pub category: Option<String>,
    pub item_type: Option<String>,
    pub product_category: Option<String>,
    pub image_name: Option<String>,
    pub wiki_thumbnail: Option<String>,
    pub wiki_url: Option<String>,
    pub tradable: Option<bool>,
    pub mastery_rank: Option<u16>,
    pub ducats: Option<u16>,
    pub vaulted: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemCatalogError {
    Read,
    TooLarge,
    MalformedJson,
    WrongShape,
    NoUsableItems,
    TooManyRows,
}

impl fmt::Display for ItemCatalogError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(match self {
            Self::Read => "Impossible de lire le catalogue WFCD",
            Self::TooLarge => "Le catalogue WFCD dépasse 128 Mio",
            Self::MalformedJson => "Le JSON du catalogue WFCD est illisible",
            Self::WrongShape => "Le catalogue WFCD doit contenir une liste d’objets",
            Self::NoUsableItems => "Le catalogue WFCD ne contient aucune entrée utilisable",
            Self::TooManyRows => "Le catalogue WFCD dépasse 100 000 lignes",
        })
    }
}

impl std::error::Error for ItemCatalogError {}

impl ItemCatalog {
    pub fn load(path: &Path) -> Result<Self, ItemCatalogError> {
        let file = File::open(path).map_err(|_| ItemCatalogError::Read)?;
        if file.metadata().map_err(|_| ItemCatalogError::Read)?.len() > MAX_BYTES {
            return Err(ItemCatalogError::TooLarge);
        }
        let mut reader = BufReader::new(file.take(MAX_BYTES + 1));
        let result = read_catalog(&mut serde_json::Deserializer::from_reader(&mut reader));
        if reader.get_ref().limit() == 0 {
            return Err(ItemCatalogError::TooLarge);
        }
        result
    }

    pub fn parse(bytes: &[u8]) -> Result<Self, ItemCatalogError> {
        if bytes.len() as u64 > MAX_BYTES {
            return Err(ItemCatalogError::TooLarge);
        }
        read_catalog(&mut serde_json::Deserializer::from_slice(bytes))
    }

    pub fn get(&self, exact_id: &str) -> Option<&Item> {
        self.items.get(exact_id)
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Item> {
        self.items.values()
    }

    pub fn duplicate_rows(&self) -> usize {
        self.duplicate_rows
    }

    pub fn rejected_rows(&self) -> usize {
        self.rejected_rows
    }
}

fn read_catalog<'de, R: serde_json::de::Read<'de>>(
    stream: &mut serde_json::Deserializer<R>,
) -> Result<ItemCatalog, ItemCatalogError> {
    let catalog = stream.deserialize_seq(CatalogVisitor).map_err(|error| {
        if error.is_io() {
            ItemCatalogError::Read
        } else if error.is_data() {
            ItemCatalogError::WrongShape
        } else {
            ItemCatalogError::MalformedJson
        }
    })??;
    stream.end().map_err(|error| {
        if error.is_io() {
            ItemCatalogError::Read
        } else {
            ItemCatalogError::MalformedJson
        }
    })?;
    Ok(catalog)
}

struct CatalogVisitor;

impl<'de> Visitor<'de> for CatalogVisitor {
    type Value = Result<ItemCatalog, ItemCatalogError>;

    fn expecting(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("a WFCD item array")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut rows: A) -> Result<Self::Value, A::Error> {
        let mut catalog = ItemCatalog::default();
        let mut count = 0;
        while let Some(ItemRow(item)) = rows.next_element()? {
            count += 1;
            if count > MAX_ROWS {
                return Ok(Err(ItemCatalogError::TooManyRows));
            }
            match item {
                Some(item) => {
                    use std::collections::btree_map::Entry;
                    match catalog.items.entry(item.unique_name.clone()) {
                        Entry::Vacant(slot) => {
                            slot.insert(item);
                        }
                        Entry::Occupied(_) => catalog.duplicate_rows += 1,
                    }
                }
                None => catalog.rejected_rows += 1,
            }
        }
        if count > 0 && catalog.is_empty() {
            return Ok(Err(ItemCatalogError::NoUsableItems));
        }
        Ok(Ok(catalog))
    }
}

struct ItemRow(Option<Item>);

impl<'de> Deserialize<'de> for ItemRow {
    fn deserialize<D: Deserializer<'de>>(input: D) -> Result<Self, D::Error> {
        input.deserialize_any(ItemVisitor)
    }
}

struct ItemVisitor;

impl<'de> Visitor<'de> for ItemVisitor {
    type Value = ItemRow;

    fn expecting(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("an item record")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut fields: A) -> Result<ItemRow, A::Error> {
        let mut item = Item::default();
        while let Some(field) = fields.next_key::<String>()? {
            match field.as_str() {
                "uniqueName" => {
                    item.unique_name = text(fields.next_value()?, 768).unwrap_or_default()
                }
                "name" => item.name = display_name(fields.next_value()?).unwrap_or_default(),
                "category" => item.category = text(fields.next_value()?, 128),
                "type" => item.item_type = text(fields.next_value()?, 128),
                "productCategory" => item.product_category = text(fields.next_value()?, 128),
                "imageName" => {
                    item.image_name = text(fields.next_value()?, 255).filter(|name| {
                        let Some((base, extension)) = name.rsplit_once('.') else {
                            return false;
                        };
                        !base.is_empty()
                            && matches!(
                                extension.to_ascii_lowercase().as_str(),
                                "png" | "webp" | "jpg" | "jpeg" | "gif"
                            )
                            && base
                                .chars()
                                .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'))
                    })
                }
                "wikiaThumbnail" => item.wiki_thumbnail = wiki_link(fields.next_value()?),
                "wikiaUrl" => item.wiki_url = wiki_link(fields.next_value()?),
                "tradable" => item.tradable = fields.next_value::<Value>()?.as_bool(),
                "vaulted" => item.vaulted = fields.next_value::<Value>()?.as_bool(),
                "masteryReq" => item.mastery_rank = number(fields.next_value()?),
                "ducats" => item.ducats = number(fields.next_value()?),
                _ => {
                    fields.next_value::<IgnoredAny>()?;
                }
            }
        }
        Ok(ItemRow(
            (!item.unique_name.is_empty() && !item.name.is_empty()).then_some(item),
        ))
    }

    fn visit_unit<E: serde_core::de::Error>(self) -> Result<ItemRow, E> {
        Ok(ItemRow(None))
    }
    fn visit_bool<E: serde_core::de::Error>(self, _: bool) -> Result<ItemRow, E> {
        Ok(ItemRow(None))
    }
    fn visit_i64<E: serde_core::de::Error>(self, _: i64) -> Result<ItemRow, E> {
        Ok(ItemRow(None))
    }
    fn visit_u64<E: serde_core::de::Error>(self, _: u64) -> Result<ItemRow, E> {
        Ok(ItemRow(None))
    }
    fn visit_f64<E: serde_core::de::Error>(self, _: f64) -> Result<ItemRow, E> {
        Ok(ItemRow(None))
    }
    fn visit_str<E: serde_core::de::Error>(self, _: &str) -> Result<ItemRow, E> {
        Ok(ItemRow(None))
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut row: A) -> Result<ItemRow, A::Error> {
        while row.next_element::<IgnoredAny>()?.is_some() {}
        Ok(ItemRow(None))
    }
}

fn text(value: Value, limit: usize) -> Option<String> {
    match value {
        Value::String(value)
            if !value.trim().is_empty()
                && value.len() <= limit
                && !value.chars().any(char::is_control) =>
        {
            Some(value)
        }
        _ => None,
    }
}

fn number(value: Value) -> Option<u16> {
    u16::try_from(value.as_u64()?).ok()
}

fn display_name(value: Value) -> Option<String> {
    let Value::String(value) = value else {
        return None;
    };
    if value.contains(['\n', '\r', '\t']) {
        return text(
            Value::String(value.split_whitespace().collect::<Vec<_>>().join(" ")),
            240,
        );
    }
    text(Value::String(value), 240)
}

fn wiki_link(value: Value) -> Option<String> {
    text(value, 2048).filter(|link| {
        [
            "https://wiki.warframe.com/",
            "https://warframe.fandom.com/",
            "https://static.wikia.nocookie.net/",
        ]
        .iter()
        .any(|prefix| link.starts_with(prefix))
            && !link.chars().any(char::is_whitespace)
            && !link.contains('\\')
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indexes_exact_ids_with_optional_metadata_and_an_icon_filename() {
        let data = br#"[
            {"uniqueName":"/Lotus/A","name":"Alpha","category":"Primary","type":"Rifle","productCategory":"Weapons",
             "imageName":"alpha-a.png","wikiaThumbnail":"https://wiki.warframe.com/images/a.png",
             "wikiaUrl":"https://wiki.warframe.com/w/Alpha","tradable":false,"masteryReq":0,"ducats":100,
             "vaulted":true,"components":[{"irrelevant":[1,2,null]}]},
            {"uniqueName":"/Lotus/a","name":"Lowercase","imageName":"../../bad.png","wikiaUrl":"file:///x"},
            {"uniqueName":"/Lotus/A","name":"Duplicate"},
            {"uniqueName":"/Lotus/C"}
        ]"#;
        let catalog = ItemCatalog::parse(data).unwrap();
        assert_eq!(catalog.len(), 2);
        assert_eq!(catalog.rejected_rows(), 1);
        assert_eq!(catalog.duplicate_rows(), 1);
        let item = catalog.get("/Lotus/A").unwrap();
        assert_eq!(item.name, "Alpha");
        assert_eq!(item.item_type.as_deref(), Some("Rifle"));
        assert_eq!(item.image_name.as_deref(), Some("alpha-a.png"));
        assert_eq!(item.mastery_rank, Some(0));
        assert_eq!(item.vaulted, Some(true));
        assert_eq!(item.tradable, Some(false));
        let lower = catalog.get("/Lotus/a").unwrap();
        assert_eq!(lower.name, "Lowercase");
        assert_eq!(lower.image_name, None);
        assert_eq!(lower.wiki_url, None);
    }

    #[test]
    fn validates_the_full_document_and_leaves_existing_catalogs_to_the_caller() {
        assert_eq!(
            ItemCatalog::parse(b"[] {}").unwrap_err(),
            ItemCatalogError::MalformedJson
        );
        assert_eq!(
            ItemCatalog::parse(b"{}").unwrap_err(),
            ItemCatalogError::WrongShape
        );
        assert_eq!(
            ItemCatalog::parse(b"[null]").unwrap_err(),
            ItemCatalogError::NoUsableItems
        );
        assert!(ItemCatalog::parse(b"[]").unwrap().is_empty());
    }
}
