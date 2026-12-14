use serde::Serialize;
use serde_json::Value;
use std::sync::LazyLock;

// Generated for the Electron companion panel from the public game catalogues.
static CATALOG: LazyLock<Value> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../src/data/petTraits.json"))
        .expect("bundled WFHelper pet trait catalogue")
});

const TRAITS: [(&str, &str); 9] = [
    ("BaseColor", "Couleur de base"),
    ("SecondaryColor", "Couleur secondaire"),
    ("TertiaryColor", "Couleur tertiaire"),
    ("AccentColor", "Accent"),
    ("EyeColor", "Yeux"),
    ("FurPattern", "Motif"),
    ("BodyType", "Morphologie"),
    ("Head", "Tête"),
    ("Tail", "Queue"),
];

#[derive(Serialize)]
pub(super) struct Animal {
    species: String,
    species_name: String,
    name: Option<String>,
    imprint: bool,
    is_male: Option<bool>,
    size: Option<f64>,
    status: Option<String>,
    is_puppy: bool,
    prints_remaining: Option<u64>,
    hatch_ms: Option<u64>,
    traits: Vec<TraitRow>,
}

#[derive(Serialize)]
struct TraitRow {
    kind: &'static str,
    dominant: Option<Trait>,
    recessive: Option<Trait>,
}

#[derive(Serialize)]
struct Trait {
    label: String,
    hex: Option<&'static str>,
}

fn text(value: &Value) -> Option<&str> {
    value
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

fn display_trait(value: &Value) -> Option<Trait> {
    let path = text(value)?;
    let color = &CATALOG["colors"][path];
    let name =
        text(&color["name"]["en"]).or_else(|| text(&CATALOG["patterns"][path]["name"]["en"]));
    let hex = text(&color["hex"]).filter(|hex| {
        hex.len() == 7
            && hex.starts_with('#')
            && hex.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
    });
    Some(Trait {
        label: name
            .unwrap_or_else(|| {
                path.rsplit('/')
                    .find(|part| !part.is_empty())
                    .unwrap_or(path)
            })
            .to_owned(),
        hex,
    })
}

fn hatch_ms(value: &Value) -> Option<u64> {
    let date = &value["$date"];
    let raw = date
        .get("$numberLong")
        .or_else(|| date.get("$numberDouble"))?;
    let millis = raw.as_f64().or_else(|| text(raw)?.parse().ok())?;
    (millis > 0.0 && millis <= 8.64e15).then_some(millis as u64)
}

fn animal(species: &str, details: &Value, imprint: bool) -> Animal {
    let dominant = &details["DominantTraits"];
    let recessive = &details["RecessiveTraits"];
    let traits = TRAITS
        .into_iter()
        .filter_map(|(field, kind)| {
            let dominant = display_trait(&dominant[field]);
            let recessive = display_trait(&recessive[field]);
            (dominant.is_some() || recessive.is_some()).then_some(TraitRow {
                kind,
                dominant,
                recessive,
            })
        })
        .collect();
    Animal {
        species: species.to_owned(),
        species_name: crate::item_catalog::name(species).to_owned(),
        name: text(&details["Name"]).map(str::to_owned),
        imprint,
        is_male: details["IsMale"].as_bool(),
        size: details["Size"].as_f64(),
        status: text(&details["Status"]).map(str::to_owned),
        is_puppy: details["IsPuppy"].as_bool() == Some(true),
        prints_remaining: details["PrintsRemaining"]
            .as_f64()
            .map(|count| count as u64),
        hatch_ms: hatch_ms(&details["HatchDate"]),
        traits,
    }
}

// The accepted Inventory snapshot already unwraps legacy export envelopes.
pub(super) fn project(snapshot: &Value) -> Vec<Animal> {
    let pets = snapshot["KubrowPets"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| Some(animal(text(&entry["ItemType"])?, &entry["Details"], false)));
    let imprints = snapshot["KubrowPetPrints"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let species = text(&entry["DominantTraits"]["Personality"])
                .or_else(|| text(&entry["RecessiveTraits"]["Personality"]))?;
            Some(animal(species, entry, true))
        });
    pets.chain(imprints).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const KUBROW: &str = "/Lotus/Types/Game/KubrowPet/HunterKubrowPetPowerSuit";
    const ASH_GREY: &str = "/Lotus/Types/Game/KubrowPet/Colors/KubrowPetColorMundaneA";
    const ALAD_BLUE: &str = "/Lotus/Types/Game/KubrowPet/Colors/KubrowPetColorVibrantG";
    const EYES_G: &str = "/Lotus/Types/Game/KubrowPet/Colors/KubrowPetColorEyesG";

    // Scenarios from tests/renderer/lib/petGenetics.test.ts.
    #[test]
    fn projects_owned_pets_and_imprints_using_their_respective_species_fields() {
        let rows = project(&json!({
            "KubrowPets": [
                {"ItemType": KUBROW, "ItemId": {"$oid": "private-instance"},
                 "Details": {"Name": "Fixture Kubrow", "IsMale": true, "Size": 1.0625,
                    "PrintsRemaining": 2, "Status": "STATUS_STASIS",
                    "HatchDate": {"$date": {"$numberLong": "1700000000000"}},
                    "DominantTraits": {"BaseColor": ASH_GREY, "EyeColor": EYES_G, "Tail": ""},
                    "RecessiveTraits": {"BaseColor": ALAD_BLUE}}},
                {"ItemType": KUBROW}, "malformed"
            ],
            "KubrowPetPrints": [
                {"ItemType": "generic-imprint", "Name": "Fixture Imprint", "IsMale": false,
                    "RecessiveTraits": {"Personality": KUBROW, "BaseColor": ALAD_BLUE}},
                {"ItemType": "generic-imprint"}
            ]
        }));
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].species, KUBROW);
        assert_eq!(rows[0].name.as_deref(), Some("Fixture Kubrow"));
        assert_eq!(rows[0].is_male, Some(true));
        assert_eq!(rows[0].size, Some(1.0625));
        assert_eq!(rows[0].prints_remaining, Some(2));
        assert_eq!(rows[0].status.as_deref(), Some("STATUS_STASIS"));
        assert_eq!(rows[0].hatch_ms, Some(1_700_000_000_000));
        assert_eq!(
            rows[0].traits[0].dominant.as_ref().unwrap().label,
            "Ash Grey"
        );
        assert_eq!(
            rows[0].traits[0].dominant.as_ref().unwrap().hex.as_deref(),
            Some("#868f8c")
        );
        assert_eq!(rows[0].traits[1].dominant.as_ref().unwrap().hex, None);
        assert!(!serde_json::to_string(&rows)
            .unwrap()
            .contains("private-instance"));
        assert!(rows[1].traits.is_empty());
        assert_eq!(rows[1].is_male, None);
        assert_eq!(rows[2].species, KUBROW);
        assert!(rows[2].imprint);
        assert_eq!(rows[2].is_male, Some(false));
        assert!(rows[2].traits[0].dominant.is_none());
        assert_eq!(
            rows[2].traits[0].recessive.as_ref().unwrap().label,
            "Alad Blue"
        );
    }

    #[test]
    fn missing_inventory_is_empty_and_neither_empty_traits_nor_bad_dates_are_invented() {
        assert!(project(&Value::Null).is_empty());
        let rows = project(&json!({"KubrowPets":[{"ItemType":KUBROW, "Details":{
            "DominantTraits":{"Head":42,"Tail":""}, "HatchDate":{"$date":{"$numberDouble":"1e50"}}
        }}]}));
        assert!(rows[0].traits.is_empty());
        assert_eq!(rows[0].hatch_ms, None);
    }
}
