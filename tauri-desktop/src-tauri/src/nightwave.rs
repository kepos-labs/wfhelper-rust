use serde_json::{json, Value};

pub(super) fn offerings(value: &Value) -> Result<Value, String> {
    let invalid = "Catalogue des Ondes nocturnes indisponible.";
    let generated = value["generatedAt"]
        .as_i64()
        .filter(|time| (1..=8_640_000_000_000_000).contains(time))
        .ok_or(invalid)?;
    let tabs = value["tabs"]
        .as_array()
        .filter(|tabs| tabs.len() <= 12)
        .ok_or(invalid)?;
    if value["ok"].as_bool() != Some(true) {
        return Err(invalid.into());
    }
    let mut groups = Vec::new();
    for tab in tabs {
        let sections = tab["sections"]
            .as_array()
            .filter(|rows| rows.len() <= 40)
            .ok_or(invalid)?;
        let mut rows = Vec::new();
        for section in sections {
            let category = name(&section["name"]).ok_or(invalid)?;
            let items = section["items"]
                .as_array()
                .filter(|items| items.len() <= 120)
                .ok_or(invalid)?;
            for item in items {
                let quantity = item["quantity"]
                    .as_u64()
                    .filter(|quantity| (1..=100_000).contains(quantity));
                rows.push(json!({
                    "name": name(&item["name"]).ok_or(invalid)?,
                    "category": category,
                    "creds": credits(&item["creds"]).or_else(|| credits(&section["creds"])),
                    "always": item["always"].as_bool(),
                    "quantity": quantity,
                }));
            }
        }
        if !rows.is_empty() {
            groups.push(json!({"name": name(&tab["name"]).ok_or(invalid)?, "items": rows}));
        }
    }
    if groups.is_empty() {
        return Err(invalid.into());
    }
    Ok(json!({"generatedAt": generated, "groups": groups}))
}

fn name(value: &Value) -> Option<&str> {
    value
        .as_str()
        .map(str::trim)
        .filter(|name| !name.is_empty() && name.chars().count() <= 120)
}

fn credits(value: &Value) -> Option<u64> {
    value.as_u64().filter(|price| (1..=1000).contains(price))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offering_pool_keeps_category_cost_and_unknown_availability() {
        let document = json!({"ok": true,"generatedAt": 1796535172716i64,"tabs":[
            {"name":"Offerings","sections":[{"name":"Sample","creds":20,"items":[
                {"name":"First","always":true,"creds":15,"quantity":1},
                {"name":"Second","always":false,"creds":null,"quantity":3},
                {"name":"Third","creds":null}
            ]}]}
        ]});
        let rows = &offerings(&document).unwrap()["groups"][0]["items"];
        assert_eq!(rows[0]["creds"], 15);
        assert_eq!(rows[1]["creds"], 20);
        assert_eq!(rows[1]["quantity"], 3);
        assert_eq!(rows[1]["always"], false);
        assert!(rows[2]["always"].is_null());
        assert!(offerings(&json!({"ok":true,"generatedAt":100,"tabs":[]})).is_err());
    }
}
