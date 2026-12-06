use std::{collections::HashMap, sync::LazyLock};

static FRENCH: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../src/data/itemNames/fr.json"))
        .expect("catalogue français livré avec WFHelper")
});

pub fn localized(id: &str) -> Option<&str> {
    FRENCH.get(id).map(String::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_catalog_resolves_a_known_id_and_marks_a_missing_id() {
        assert_eq!(
            localized("/Lotus/Language/1999/1999HubName"),
            Some("Centre Commercial Höllvanien")
        );
        assert_eq!(localized("/Unknown/FutureComponent"), None);
    }
}
