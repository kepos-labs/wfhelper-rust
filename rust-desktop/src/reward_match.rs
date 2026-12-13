use crate::relics::Catalog;
use std::collections::{BTreeMap, BTreeSet};

/// Metadata verified against the catalogue for one recognized reward.
#[derive(Debug, PartialEq, Eq)]
pub struct RewardItem {
    pub name: String,
    pub item_id: Option<String>,
    pub ducats: Option<u64>,
}

#[derive(Default)]
pub struct RewardIndex {
    names: BTreeMap<String, Candidate>,
}

struct Candidate {
    reward: RewardItem,
    ambiguous: bool,
    conflicting_ducats: bool,
}

impl RewardIndex {
    // WFCD can publish a relic before the translation dictionary adds its gear.
    // Restrict aliases to the full Prime name and a known part, never a partial title.
    pub fn french_prime_parts(title: &str) -> Vec<String> {
        let Some((name, suffix)) = title.rsplit_once(" Prime ") else { return vec![] };
        let parts: &[&str] = match suffix {
            "Blueprint" => return vec![format!("{name} Prime (Schéma)")],
            "Chassis Blueprint" => &["Châssis (Schéma)"],
            "Systems Blueprint" => &["Systèmes (Schéma)"],
            "Neuroptics Blueprint" => &["Neuroptiques (Schéma)"],
            "Barrel" => &["Canon"],
            "Stock" => &["Crosse"],
            "Receiver" => &["Culasse"],
            "Handle" => &["Manche", "Garde", "Poignée"],
            "Blade" => &["Lame"],
            _ => return vec![],
        };
        parts.iter().map(|part| format!("{name} Prime - {part}")).collect()
    }

    pub fn from_catalog(catalog: &Catalog) -> Self {
        Self::with_names(catalog, |_| "")
    }

    /// Also indexes localized names supplied for exact catalogue item IDs.
    pub fn with_names<'a>(catalog: &'a Catalog, localized_name: impl Fn(&'a str) -> &'a str) -> Self {
        let mut index = Self::default();
        let mut seen = BTreeSet::new();
        for id in catalog.all() {
            let Some(relic) = catalog.get(id) else {
                continue;
            };
            for reward in &relic.rewards {
                let item_id = reward.item_id.as_deref().filter(|id| {
                    id.starts_with("/Lotus/")
                        && !id.starts_with("/Lotus/Types/Game/Projections/")
                        && catalog.get(id).is_none()
                });
                if !seen.insert((reward.name.as_str(), item_id, reward.ducats)) {
                    continue;
                }
                index.insert(&reward.name, &reward.name, item_id, reward.ducats);
                if let Some(base) = reward.name.strip_suffix(" Blueprint").filter(|_| item_id.is_some()) {
                    // The client uses this syntax for standalone recipe names.
                    // Keep the entire name and any quantity prefix from the catalogue.
                    let label = format!("{base} (Schéma)");
                    index.insert(&label, &label, item_id, reward.ducats);
                }
                if let Some(id) = item_id {
                    let name = localized_name(id);
                    if name.is_empty() || name == reward.name || name == id.rsplit('/').next().unwrap_or(id) {
                        for label in Self::french_prime_parts(&reward.name) {
                            index.insert(&label, &reward.name, item_id, reward.ducats);
                        }
                    }
                    // The basename is a fallback from the presentation catalogue, not a game label.
                    if name != id.rsplit('/').next().unwrap_or(id) {
                        index.insert(name, name, item_id, reward.ducats);
                    }
                }
            }
        }
        index
    }

    /// Resolves one OCR slot. Unknown, incomplete and ambiguous text stays unresolved.
    pub fn find(&self, text: &str) -> Option<&RewardItem> {
        let title = normalize(text)?;
        let candidate = match self.names.get(&title) {
            Some(candidate) => candidate,
            None => {
                let reordered = title.replace(" (schema) assis", " assis (schema)");
                let reordered = [" (schema", " (schem", " schema", " (schema}", " (schema:"].into_iter()
                    .find_map(|suffix| reordered.strip_suffix(suffix))
                    .map_or(reordered.clone(), |base| format!("{base} (schema)"));
                let corrected = match reordered.as_str() {
                    // A bright edge can leave a stray mark at the end of the
                    // first line. Still require an exact, unique catalogue entry.
                    _ if title.contains(" prime ") && (title.ends_with("' blueprint") || title.ends_with("\\ blueprint")) => {
                        let base = title.strip_suffix(" blueprint")?.strip_suffix(['\'', '\\'])?;
                        format!("{base} blueprint")
                    }
                    _ if self.names.contains_key(&reordered) => reordered,
                    _ if reordered.ends_with(" (schema)") => {
                        let base = reordered.strip_suffix(" (schema)")?;
                        // On small frames Windows sometimes moves the final
                        // letter of Prime after the component on the same line.
                        let base = base.strip_suffix(" e").filter(|s| s.ends_with(" hassis")).unwrap_or(base);
                        let (name, component) = split_french_prime_component(base)?;
                        format!("{name} prime {component} (schema)")
                    }
                    _ => {
                        // Windows OCR can merge the gap after Prime and misread the capital N.
                        let (name, component) = title.split_once(" prime")?;
                        if !matches!(component.trim_start(), "meuroptics blueprint" | "a4europtics blueprint") {
                            return None;
                        }
                        format!("{name} prime neuroptics blueprint")
                    }
                };
                self.names.get(&corrected)?
            }
        };
        (!candidate.ambiguous).then_some(&candidate.reward)
    }

    // Only repair the fixed word "Prime". Both the equipment and the component
    // must be intact, and two different OCR readings must agree on the same ID.
    fn component_blueprint<'a>(&'a self, readings: &[String]) -> Option<&'a RewardItem> {
        let mut found: Option<(&RewardItem, String)> = None;
        let mut confirmed = false;
        let mut strong = false;
        for raw in readings {
            let Some(title) = normalize(raw) else { continue };
            // A bright card edge can swallow the P and add a vertical stroke
            // after Blueprint. Require a second intact reading of name + part.
            if let Some((name, part)) = title.trim_end_matches(['l', ']'])
                .strip_suffix(" blueprint").and_then(|s| s.rsplit_once(" rime "))
            {
                if name.len() >= 4 && matches!(part, "systems" | "chassis" | "neuroptics") {
                    let plain = format!("{name} {part} blueprint");
                    if readings.iter().any(|s| normalize(s).as_deref() == Some(&plain)) {
                        let candidate = self.names.get(&format!("{name} prime {part} blueprint"))?;
                        if candidate.ambiguous || candidate.reward.item_id.is_none()
                            || found.as_ref().is_some_and(|(prior, _)| prior.item_id != candidate.reward.item_id)
                        { return None; }
                        found = Some((&candidate.reward, "rime".into()));
                        confirmed = true;
                        strong = true;
                    }
                }
            }
            let Some(base) = title.strip_suffix(" blueprint") else { continue };
            let base = base.trim_end_matches(['\'', '\\']);
            for (at, _) in base.match_indices(" p") {
                let name = &base[..at];
                if name.len() < 3 || name.contains(" prime ") { continue; }
                let tail = base[at + 1..].replace(' ', "");
                for part in ["systems", "chassis", "neuroptics"] {
                    let Some(word) = tail.strip_suffix(part) else { continue };
                    // Allow dropped or substituted letters, never extra tokens.
                    let mut expected = "prime".chars();
                    let plausible = match word.chars().count() {
                        2..=4 => word.chars().all(|c| expected.any(|e| e == c)),
                        5 => word.chars().zip(expected).filter(|(a, b)| a == b).count() >= 3,
                        _ => false,
                    };
                    if !plausible { continue; }
                    strong |= word.starts_with("pri");
                    let candidate = self.names.get(&format!("{name} prime {part} blueprint"))?;
                    if candidate.ambiguous || candidate.reward.item_id.is_none() { return None; }
                    if let Some((prior, first)) = &found {
                        if prior.item_id != candidate.reward.item_id { return None; }
                        confirmed |= first != word;
                    } else {
                        found = Some((&candidate.reward, word.to_owned()));
                    }
                    break;
                }
            }
        }
        found.filter(|_| confirmed && strong).map(|(item, _)| item)
    }

    /// Recover distinct readings of an English Prime blueprint title when OCR dropped letters.
    pub fn recover_prime_blueprint<'a>(&'a self, readings: &[String]) -> Option<&'a RewardItem> {
        if readings.iter().any(|text| normalize(text).is_some_and(|alias| {
            self.names.get(&alias).is_some_and(|entry| entry.ambiguous)
        })) {
            return None;
        }
        let component = self.component_blueprint(readings);
        let readings = readings.iter().filter_map(|text| {
            let text = normalize(text)?;
            let (name, suffix) = text.rsplit_once(" prime ")?;
            if !matches!(suffix, "blueprint" | "blueprin") || name.contains(" prime ") {
                return None;
            }
            let name: String = name.chars().filter(|character| *character != ' ').collect();
            (name.len() >= 5 && name.bytes().all(|byte| byte.is_ascii_lowercase()))
                .then_some((name, usize::from(suffix == "blueprin")))
        }).collect::<BTreeSet<_>>();
        if readings.is_empty() { return component; }
        if component.is_some() { return None; }
        let first = &readings.first()?.0;
        if readings.iter().all(|(name, _)| name == first) {
            return None;
        }

        let mut matched = None;
        for (alias, candidate) in &self.names {
            let Some(name) = alias.strip_suffix(" prime blueprint") else { continue };
            if !readings.iter().all(|(reading, missing_suffix)| {
                let expected = name.bytes().filter(|byte| *byte != b' ');
                let full_len = expected.clone().count();
                if full_len < reading.len() || full_len - reading.len() + missing_suffix > 2 {
                    return false;
                }
                let mut missing = reading.bytes().peekable();
                for byte in expected {
                    if missing.peek() == Some(&byte) {
                        missing.next();
                    }
                }
                missing.peek().is_none()
            }) {
                continue;
            }
            let reward = &candidate.reward;
            let id = reward.item_id.as_deref()?;
            if candidate.ambiguous || matched.is_some_and(|prior: &RewardItem| prior.item_id.as_deref() != Some(id)) {
                return None;
            }
            matched = Some(reward);
        }
        matched
    }

    fn insert(&mut self, alias: &str, name: &str, item_id: Option<&str>, ducats: Option<u64>) {
        let Some(key) = normalize(alias) else { return };
        use std::collections::btree_map::Entry;
        match self.names.entry(key) {
            Entry::Vacant(entry) => {
                entry.insert(Candidate {
                    reward: RewardItem {
                        name: name.into(),
                        item_id: item_id.map(str::to_owned),
                        ducats: item_id.and(ducats),
                    },
                    ambiguous: false,
                    conflicting_ducats: false,
                });
            }
            Entry::Occupied(mut entry) => {
                let candidate = entry.get_mut();
                let previous_id = candidate.reward.item_id.as_deref();
                match (previous_id, item_id) {
                    (Some(previous), Some(current)) if previous != current => {
                        candidate.ambiguous = true;
                    }
                    (None, Some(current)) => {
                        candidate.reward.item_id = Some(current.into());
                        candidate.reward.ducats = ducats;
                    }
                    (Some(_), Some(_)) if !candidate.conflicting_ducats => {
                        match (candidate.reward.ducats, ducats) {
                            (Some(previous), Some(current)) if previous != current => {
                                candidate.reward.ducats = None;
                                candidate.conflicting_ducats = true;
                            }
                            (None, Some(current)) => candidate.reward.ducats = Some(current),
                            _ => {}
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}

fn split_french_prime_component(title: &str) -> Option<(&str, &'static str)> {
    // Match the exact component suffix even when OCR joins it to Prime.
    for (spelling, component) in [
        ("neuroptiques", "neuroptiques"), ("chassis", "chassis"),
        ("systemes", "systemes"), ("svstemesl", "systemes"), ("svstemes", "systemes"),
        ("stemes", "systemes"), ("stimes", "systemes"), ("hassis", "chassis"), ("assis", "chassis"),
    ] {
        let Some(prefix) = title.strip_suffix(spelling) else { continue };
        let prefix = prefix.trim_end_matches(|c: char| !c.is_ascii_alphanumeric());
        let Some((name, marker)) = prefix.rsplit_once(' ') else { continue };
        // A joined separator can be read as punctuation or an extra letter.
        let marker = marker.trim_end_matches(|c: char| !c.is_ascii_alphanumeric());
        if resembles_prime_marker(marker) {
            return Some((name.trim_end(), component));
        }
    }
    None
}

// The name, component and schema marker are validated separately. Only the
// short word between the name and component may have OCR substitutions.
fn resembles_prime_marker(word: &str) -> bool {
    if !word.starts_with('p') || word.len() > 7 || !word.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return false;
    }
    let mut row = [0, 1, 2, 3, 4, 5];
    for (i, glyph) in word.bytes().enumerate() {
        let mut next = [i + 1; 6];
        for (j, expected) in b"prime".iter().enumerate() {
            next[j + 1] = (next[j] + 1).min(row[j + 1] + 1)
                .min(row[j] + usize::from(glyph != *expected));
        }
        row = next;
    }
    word == "p" || row[5] <= 3
}

fn normalize(text: &str) -> Option<String> {
    if text.len() > 200 {
        return None;
    }
    let mut normalized = String::new();
    let mut separator = false;
    for character in text.chars().flat_map(char::to_lowercase) {
        if character.is_whitespace() || matches!(character, '-' | '–' | '—') {
            separator = !normalized.is_empty();
            continue;
        }
        if matches!(character, '\u{0300}'..='\u{036f}') {
            continue;
        }
        if separator {
            normalized.push(' ');
            separator = false;
        }
        normalized.push(match character {
            'à' | 'â' | 'ä' => 'a',
            'ç' => 'c',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' | 'ò' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ÿ' => 'y',
            '’' => '\'',
            other => other,
        });
    }
    // Reward cards and the catalogue can write the same quantity as "2 X" or "2X".
    let digits = normalized.bytes().take_while(u8::is_ascii_digit).count();
    if digits > 0 && normalized[digits..].starts_with(" x ") {
        normalized.remove(digits);
    }
    (!normalized.is_empty()).then_some(normalized)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn damaged_prime_requires_two_readings_and_one_unambiguous_part() {
        let catalog = Catalog::parse(&json!([{
            "uniqueName":"/Lotus/Test","name":"Lith X1 Intact","rewards":[
                {"chance":2,"item":{"name":"Fixture Prime Systems Blueprint","uniqueName":"/Lotus/Systems"}},
                {"chance":2,"item":{"name":"Fixture Prime Chassis Blueprint","uniqueName":"/Lotus/Chassis"}}
            ]
        }])).unwrap();
        let index = RewardIndex::from_catalog(&catalog);
        let recover = |a: &str, b: &str| {
            index.recover_prime_blueprint(&[a.into(), b.into()]).and_then(|item| item.item_id.as_deref())
        };
        let first = "Fixture Prih€Systems' Blueprint";
        let edge = "Fixtùre rime Systems Blueprintl";
        assert_eq!(recover(edge, "Fixture Systems Blueprint"), Some("/Lotus/Systems"));
        assert_eq!(recover(edge, "Fixture Chassis Blueprint"), None);
        assert_eq!(recover(edge, edge), None);
        assert_eq!(recover(first, "Fixture P eSystems Blueprint"), Some("/Lotus/Systems"));
        assert_eq!(recover(first, first), None);
        assert_eq!(recover(first, "Fixture PrimChassis Blueprint"), None);
        assert_eq!(recover(first, "Fixture PrimSystem Blueprint"), None);
        assert_eq!(recover("Fixture PeSystems Blueprint", "Fixture PmSystems Blueprint"), None);
    }

    #[test]
    fn prime_blueprint_line_break_noise_still_requires_an_exact_part() {
        let catalog = Catalog::parse(&json!([{
            "uniqueName":"/Lotus/MockRelic","name":"Lith X1 Intact","rewards":[
                {"chance":2,"item":{"name":"Fixture Prime Systems Blueprint","uniqueName":"/Lotus/Fixtures/Systems"}}
            ]
        }])).unwrap();
        let index = RewardIndex::from_catalog(&catalog);
        for mark in ["'", "’", "\\"] {
            let item = index.find(&format!("Fixture Prime Systems{mark}\nBlueprint")).unwrap();
            assert_eq!(item.item_id.as_deref(), Some("/Lotus/Fixtures/Systems"));
        }
        assert!(index.find("Fixture Prime System' Blueprint").is_none());
        assert!(index.find("Fixture Prime Systems'").is_none());
    }

    #[test]
    fn standalone_french_schema_uses_catalogue_name_and_preserves_quantity() {
        let catalog = Catalog::parse(&json!([
            {"uniqueName":"/Lotus/MockRelic","name":"Lith X1 Intact","rewards":[
                {"chance":2,"item":{"name":"Fixture Blueprint","uniqueName":"/Lotus/Fixtures/Regular"}},
                {"chance":5,"item":{"name":"2X Fixture Blueprint","uniqueName":"/Lotus/Fixtures/Double"}}
            ]}
        ])).unwrap();
        let index = RewardIndex::from_catalog(&catalog);
        assert_eq!(index.find("Fixture (Schéma)").unwrap().item_id.as_deref(), Some("/Lotus/Fixtures/Regular"));
        assert_eq!(index.find("2 X Fixture (Schéma)").unwrap().item_id.as_deref(), Some("/Lotus/Fixtures/Double"));
        assert!(index.find("3 X Fixture (Schéma)").is_none());
        assert!(index.find("Fixture").is_none());
    }

    #[test]
    fn resolves_ocr_spacing_for_the_catalogue_quantity_prefix() {
        let catalog = Catalog::parse(&json!([
            {"uniqueName":"/Lotus/MockRelicBronze","name":"Lith X1 Intact","rewards":[
                {"chance":2,"item":{"name":"2X Forma Blueprint","uniqueName":"/Lotus/Types/Recipes/Components/FormaBlueprint"}}
            ]}
        ])).unwrap();
        let index = RewardIndex::from_catalog(&catalog);
        let forma = index.find("2 X Forma Blueprint").unwrap();
        assert_eq!(forma.item_id.as_deref(), Some("/Lotus/Types/Recipes/Components/FormaBlueprint"));
        assert_eq!(forma.name, "2X Forma Blueprint");
        assert!(index.find("3 X Forma Blueprint").is_none());
        assert!(index.find("X2 Forma Blueprint").is_none());
    }

    #[test]
    fn matches_localized_and_source_labels_without_filling_unknown_or_partial_slots() {
        let catalog = Catalog::parse(&json!([
            {"uniqueName":"/Lotus/MockRelicBronze","name":"Lith X1 Intact","rewards":[
                {"chance":2,"item":{"name":"Fixture Prime Blueprint","uniqueName":"/Lotus/Fixtures/Part","ducats":100}}
            ]}
        ])).unwrap();
        let index = RewardIndex::with_names(&catalog, |_| "Schéma – Fixture Prime");
        let cards = [
            "",
            "SCHE\u{301}MA\nFIXTURE PRIME",
            "Fixture Prime",
            "Fixture Prime Blueprint",
        ];
        let matches = cards.map(|card| index.find(card).and_then(|item| item.item_id.as_deref()));
        assert_eq!(
            matches,
            [
                None,
                Some("/Lotus/Fixtures/Part"),
                None,
                Some("/Lotus/Fixtures/Part")
            ]
        );
        assert_eq!(index.find(cards[1]).unwrap().ducats, Some(100));
    }

    #[test]
    fn corrects_wrapped_neuroptics_without_guessing_the_item_or_component() {
        let catalog = Catalog::parse(&json!([
            {"uniqueName":"/Lotus/MockRelic","name":"Lith X1 Intact","rewards":[
                {"chance":2,"item":{"name":"Caliban Prime Neuroptics Blueprint","uniqueName":"/Lotus/CalibanHelmet"}},
                {"chance":11,"item":{"name":"Caliban Prime Blueprint","uniqueName":"/Lotus/Caliban"}}
            ]}
        ])).unwrap();
        let index = RewardIndex::from_catalog(&catalog);
        for title in ["Caliban Primemeuroptics Blueprint", "Caliban PrimeÄ4europtics Blueprint"] {
            assert_eq!(index.find(title).and_then(|item| item.item_id.as_deref()), Some("/Lotus/CalibanHelmet"));
        }
        for title in ["Caliba Primemeuroptics Blueprint", "Caliban Primemeuroptics", "Caliban Prime Systems Blueprint"] {
            assert!(index.find(title).is_none());
        }
    }

    #[test]
    fn rejects_homonyms_and_does_not_use_a_relic_as_reward_identity() {
        let catalog = Catalog::parse(&json!([
            {"uniqueName":"/Lotus/Types/Game/Projections/MockBronze","name":"Lith X1 Intact","rewards":[
                {"chance":2,"item":{"name":"Hyphen-Part","uniqueName":"/Lotus/Fixtures/First"}},
                {"chance":11,"item":{"name":"Hyphen Part","uniqueName":"/Lotus/Fixtures/Second"}},
                {"chance":25.33,"item":{"name":"Unknown identity","uniqueName":"/Lotus/Types/Game/Projections/MockBronze","ducats":15}},
                {"chance":25.33,"item":{"name":"Inconsistent","uniqueName":"/Lotus/Fixtures/Third","ducats":15}},
                {"chance":25.33,"item":{"name":"Inconsistent","uniqueName":"/Lotus/Fixtures/Third","ducats":100}}
            ]}
        ])).unwrap();
        let index = RewardIndex::from_catalog(&catalog);
        assert!(index.find("Hyphen Part").is_none());
        let label_only = index.find("Unknown identity").unwrap();
        assert_eq!(label_only.item_id, None);
        assert_eq!(label_only.ducats, None);
        let inconsistent = index.find("Inconsistent").unwrap();
        assert_eq!(
            inconsistent.item_id.as_deref(),
            Some("/Lotus/Fixtures/Third")
        );
        assert_eq!(inconsistent.ducats, None);
    }
}
