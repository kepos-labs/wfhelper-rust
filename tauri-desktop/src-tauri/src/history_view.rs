use serde_json::{json, Value};
use std::sync::Mutex;
use tauri::Manager;
use tauri_plugin_dialog::DialogExt;
use wfhelper_rust::{stats, trade_history as trades};

#[path = "history_follow.rs"]
pub(crate) mod follow;

#[path = "history_inventory.rs"]
pub(crate) mod inventory;

#[path = "trade_ledger.rs"]
pub(crate) mod ledger;

#[path = "history_trades.rs"]
mod daily_trades;

fn parse_stats(content: &str) -> Result<Value, String> {
    let value = serde_json::from_str(content.trim_start_matches('\u{feff}'))
        .map_err(|error| error.to_string())?;
    let mut result = project_stats(stats::parse(&value)?);
    // Statistics are a read-only archive. Never append embedded trades to the
    // local ledger or add them to the daily counters already in the export.
    if value.get("entries").is_none() {
        if let Some(rows) = value["trades"].as_array() {
            result["tradeArchive"] = embedded_trade_archive(rows)?;
        }
    }
    Ok(result)
}

fn project_stats(history: stats::StatsHistory) -> Value {
    let rows: Vec<_> = history.entries.into_iter().rev().map(|day| {
            let resources: Vec<_> = day.resources.into_iter().map(|(id, entry)| {
                json!({"id": id, "label": stats::resource_label(&id), "delta": entry.delta.to_string(),
                    "balance": entry.balance.map(|amount| amount.to_string())})
            }).collect();
            json!({"date": day.date, "trades": day.daily_trades.map(|value| value.to_string()),
                "relics": day.relics_opened.map(|value| value.to_string()), "days": day.days_played.to_string(), "resources": resources})
        }).collect();
    json!({"rows": rows, "basis": match history.basis {
        stats::DayBasis::LegacyUtc => "Jours UTC",
        stats::DayBasis::Local => "Jours locaux",
    }})
}

#[tauri::command]
pub(crate) async fn local_inventory_stats(app: tauri::AppHandle, seen: Option<String>) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        use std::hash::{DefaultHasher, Hash, Hasher};

        let trade_result = ledger_path(&app).and_then(|path| daily_trades::live_counts(&path));
        let state = app.state::<Mutex<crate::Library>>();
        let mut library = state.lock().map_err(|error| error.to_string())?;
        let source_warning = crate::refresh_inventory(&mut library).err();
        let recording = !library.inventory_disabled;
        let recorder = library.inventory_stats.as_mut()
            .ok_or("Dossier d’historique indisponible.")?;
        recorder.load()?;
        let mut revision = DefaultHasher::new();
        recorder.revision().hash(&mut revision);
        trade_result.as_ref().ok().hash(&mut revision);
        let revision = revision.finish().to_string();
        let snapshot = (Some(revision.as_str()) != seen.as_deref()).then(|| {
            let mut history = recorder.history();
            if let Ok(counts) = &trade_result {
                daily_trades::merge(&mut history, counts.clone());
            }
            project_stats(history)
        });
        Ok(json!({
            "snapshot": snapshot,
            "revision": revision,
            "recording": recording,
            "warning": recorder.warning.as_ref().or(source_warning.as_ref()),
            "tradeWarning": trade_result.err(),
        }))
    }).await.map_err(|error| error.to_string())?
}

#[tauri::command]
pub(crate) async fn import_stats(content: String) -> Result<Value, String> {
    if content.len() > LIMIT {
        return Err("Historique supérieur à 32 Mio.".into());
    }
    tauri::async_runtime::spawn_blocking(move || parse_stats(&content))
        .await
        .map_err(|error| error.to_string())?
}

static STATS_FOLLOW: Mutex<follow::Follow> = Mutex::new(follow::Follow::new());

#[tauri::command]
pub(crate) async fn choose_stats_source(
    window: tauri::WebviewWindow,
) -> Result<Option<Value>, String> {
    follow::choose(
        window,
        &STATS_FOLLOW,
        "Choisir l’historique des statistiques WFHelper",
        parse_stats,
    )
    .await
}

#[tauri::command]
pub(crate) async fn poll_stats_source(seen: Option<u32>) -> Result<Option<Value>, String> {
    follow::poll(&STATS_FOLLOW, seen, parse_stats).await
}

#[tauri::command]
pub(crate) fn stop_stats_source() -> Result<(), String> {
    follow::stop(&STATS_FOLLOW)
}

#[tauri::command]
pub(crate) async fn import_trades(content: String) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || trade_archive(content.trim_start_matches('\u{feff}').as_bytes()))
        .await.map_err(|error| error.to_string())?
}

fn trade_archive(bytes: &[u8]) -> Result<Value, String> {
    let history = trades::parse_json(bytes).map_err(|error| error.to_string())?;
    Ok(json!({"rows": project_trades(history.trades), "duplicates": history.duplicate_trades,
        "rejected": history.rejected_trades, "rejectedItems": history.rejected_items}))
}

// Adapt AlecaFrame tx/rx to the existing validated, anonymous WFHelper reader.
fn embedded_trade_archive(rows: &[Value]) -> Result<Value, String> {
    if rows.len() > 10_000 {
        return Err("Archive AlecaFrame supérieure à 10 000 échanges".into());
    }
    let mut normalized = Vec::with_capacity(rows.len());
    for (index, row) in rows.iter().enumerate() {
        if row["type"].is_string() {
            // Electron's own stats export can contain native WFHelper trades.
            normalized.push(row.clone());
            continue;
        }
        let kind = match row["type"].as_u64() {
            Some(0) => "sale",
            Some(1) => "purchase",
            Some(2) => "trade",
            _ => {
                normalized.push(Value::Null);
                continue;
            }
        };
        let mut items = Vec::new();
        // The native reader rejects more than twelve items. Keep at most one
        // extra to trigger that validation without expanding unbounded arrays.
        for (key, direction) in [("tx", "given"), ("rx", "received")] {
            for item in row[key].as_array().into_iter().flatten() {
                if items.len() > 12 {
                    break;
                }
                let id = item["name"].as_str().unwrap_or("").trim();
                if id == "/AF_Special/Platinum" {
                    continue;
                }
                let display = item["displayName"].as_str().unwrap_or("").trim();
                let name = if display.is_empty() || display.starts_with('/') {
                    let path = if id.is_empty() { display } else { id };
                    path.rsplit('/').next().unwrap_or_default()
                } else {
                    display
                };
                items.push(json!({"internalName":id, "displayName":name,
                    "count":item.get("cnt").cloned().unwrap_or_else(|| 1.into()), "direction":direction}));
            }
        }
        // A temporary row key distinguishes simultaneous trades. It is never
        // persisted, returned to the renderer or derived from the partner.
        let platinum = row.get("totalPlat").cloned().or_else(|| (kind == "trade").then(|| json!(0)));
        normalized.push(json!({
            "id":format!("aleca-preview-{index}"), "date":row["ts"], "type":kind,
            "platChange":platinum, "items":items
        }));
    }
    trade_archive(&serde_json::to_vec(&normalized).map_err(|error| error.to_string())?)
}

fn project_trades(trades: Vec<trades::Trade>) -> Vec<Value> {
    trades.into_iter().map(|trade| {
        let kind = match trade.kind {
            trades::TradeKind::Sale => "Vente",
            trades::TradeKind::Purchase => "Achat",
            trades::TradeKind::Trade => "Échange",
        };
        let items: Vec<_> = trade.items.into_iter().map(|item| {
            let direction = match item.direction {
                trades::TradeDirection::Given => "Donné",
                trades::TradeDirection::Received => "Reçu",
                trades::TradeDirection::Unknown => "Sens inconnu",
            };
            json!({"name": item.display_name, "internalName": item.internal_name, "marketSlug": item.market_slug,
                "quantity": item.quantity.to_string(), "direction": direction})
        }).collect();
        json!({"date": trade.date, "kind": kind, "platinum": trade.platinum.to_string(),
            "credits": trade.credits.map(|value| value.to_string()), "tax": trade.tax.map(|value| value.to_string()),
            "itemsIncomplete": trade.items_incomplete, "items": items})
    }).collect()
}

fn ledger_path(app: &tauri::AppHandle) -> Result<std::path::PathBuf, String> {
    app.path()
        .app_config_dir()
        .map(|dir| dir.join("trade-ledger.json"))
        .map_err(|_| "Dossier du registre indisponible.".into())
}


fn project_ledger(path: &std::path::Path) -> Result<Value, String> {
    let ledger = ledger::read(path)?;
    let trades = ledger.trades;
    let mut rows = project_trades(trades);
    for (row, record) in rows.iter_mut().zip(ledger.rows) {
        row["id"] = record["id"].clone();
        row["partner"] = record["partner"].clone();
        row["source"] = record["source"].clone();
        row["editedAt"] = record["editedAt"].clone();
    }
    rows.sort_by_cached_key(|row| {
        std::cmp::Reverse(
            row["date"]
                .as_str()
                .and_then(|date| chrono::DateTime::parse_from_rfc3339(date).ok()),
        )
    });
    Ok(json!({"rows": rows}))
}


#[tauri::command]
pub(crate) async fn trade_ledger_snapshot(app: tauri::AppHandle) -> Result<Value, String> {
    let path = ledger_path(&app)?;
    tauri::async_runtime::spawn_blocking(move || project_ledger(&path))
        .await
        .map_err(|_| "Lecture du registre interrompue.".to_owned())?
}


#[tauri::command]
pub(crate) async fn trade_ledger_preview(
    app: tauri::AppHandle,
    content: String,
) -> Result<ledger::ImportReport, String> {
    let path = ledger_path(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        ledger::preview(&path, content.trim_start_matches('\u{feff}').as_bytes())
    })
    .await
    .map_err(|_| "Aperçu de l’import interrompu.".to_owned())?
}

#[tauri::command]
pub(crate) async fn trade_ledger_import(
    app: tauri::AppHandle,
    content: String,
) -> Result<Value, String> {
    let path = ledger_path(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let report = ledger::import(&path, content.trim_start_matches('\u{feff}').as_bytes())?;
        Ok(json!({"report": report, "snapshot": project_ledger(&path)?}))
    })
    .await
    .map_err(|_| "Import du registre interrompu.".to_owned())?
}


#[tauri::command]
pub(crate) async fn trade_ledger_update(
    app: tauri::AppHandle,
    id: String,
    patch: Value,
) -> Result<Value, String> {
    let path = ledger_path(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        ledger::edit(&path, &id, &patch)?;
        project_ledger(&path)
    })
    .await
    .map_err(|_| "Correction du registre interrompue.".to_owned())?
}


#[tauri::command]
pub(crate) async fn trade_ledger_export(
    window: tauri::WebviewWindow,
    ids: Vec<String>,
) -> Result<Option<String>, String> {
    let path = ledger_path(window.app_handle())?;
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = ledger::export(&path, ids)?;
        let Some(file) = window
            .dialog()
            .file()
            .set_parent(&window)
            .set_title("Exporter les échanges filtrés sans partenaire")
            .set_file_name("wfhelper-registre-echanges.json")
            .add_filter("Fichier JSON", &["json"])
            .blocking_save_file()
        else {
            return Ok(None);
        };
        let path = file.into_path().map_err(|_| "Destination d’export invalide.")?;
        crate::inventory_source::write_export(&path, &bytes)?;
        Ok(Some(
            path.file_name().unwrap_or_default().to_string_lossy().into_owned(),
        ))
    })
    .await
    .map_err(|_| "Export du registre interrompu.".to_owned())?
}

const LIMIT: usize = 32 * 1024 * 1024;

fn integer<T: std::str::FromStr + Into<Value>>(value: &Value) -> Result<Value, String> {
    value
        .as_str()
        .and_then(|text| text.parse::<T>().ok())
        .map(Into::into)
        .ok_or_else(|| "Montant invalide dans l’export.".into())
}

fn optional_amount(value: &Value) -> Result<Value, String> {
    if value.is_null() {
        Ok(Value::Null)
    } else {
        integer::<u64>(value)
    }
}

fn array(value: &Value) -> Result<&[Value], String> {
    value
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| "Liste invalide dans l’export.".into())
}

fn stats_export(rows: &[Value], basis: &str) -> Result<Value, String> {
    let version = match basis {
        "Jours locaux" => 2,
        "Jours UTC" => 1,
        _ => return Err("Base de dates inconnue.".into()),
    };
    let entries = rows
        .iter()
        .map(|row| {
            let mut resources = serde_json::Map::new();
            for item in array(&row["resources"])? {
                let id = item["id"]
                    .as_str()
                    .ok_or("Identifiant de ressource invalide.")?;
                let mut resource = json!({"delta": integer::<i64>(&item["delta"])?});
                if !item["balance"].is_null() {
                    resource["abs"] = integer::<u64>(&item["balance"])?;
                }
                resources.insert(id.to_owned(), resource);
            }
            let mut entry = json!({"date": row["date"], "resourcesVersion": 1,
            "daysPlayed": integer::<u64>(&row["days"])?, "resources": resources});
            for (export, source) in [("dailyTrades", "trades"), ("relicsOpened", "relics")] {
                if !row[source].is_null() {
                    entry[export] = integer::<u64>(&row[source])?;
                }
            }
            Ok::<_, String>(entry)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let value = json!({"schemaVersion": version, "entries": entries});
    stats::parse(&value)?;
    Ok(value)
}

fn trades_export(rows: &[Value]) -> Result<Vec<Value>, String> {
    rows.iter()
        .enumerate()
        .map(|(index, row)| {
            let kind = match row["kind"].as_str() {
                Some("Vente") => "sale",
                Some("Achat") => "purchase",
                Some("Échange") => "trade",
                _ => return Err("Type de transaction invalide.".into()),
            };
            let items = array(&row["items"])?
                .iter()
                .map(|item| {
                    let direction = match item["direction"].as_str() {
                        Some("Donné") => "given",
                        Some("Reçu") => "received",
                        _ => "unknown",
                    };
                    Ok::<_, String>(
                        json!({"displayName": item["name"], "internalName": item["internalName"], "wfmSlug": item["marketSlug"],
                "count": integer::<u64>(&item["quantity"])?, "direction": direction}),
                    )
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok(
                json!({"id": format!("rust-{}-{index}", row["date"].as_str().unwrap_or_default()),
            "date": row["date"], "type": kind, "platChange": integer::<u64>(&row["platinum"])?,
            "credits": optional_amount(&row["credits"])?, "tradeTax": optional_amount(&row["tax"])?,
            "itemsIncomplete": row["itemsIncomplete"].as_bool().unwrap_or(false), "items": items}),
            )
        })
        .collect()
}

fn csv_cell(text: &str) -> String {
    let prefix = if text.trim_start().starts_with(['=', '+', '-', '@']) {
        "'"
    } else {
        ""
    };
    format!("\"{prefix}{}\"", text.replace('"', "\"\""))
}

fn trades_csv(rows: &[trades::Trade]) -> Vec<u8> {
    let mut csv = String::from("\u{feff}Date,Type,Objets,Platine,Crédits,Taxe\r\n");
    for row in rows {
        let kind = match row.kind {
            trades::TradeKind::Sale => "Vente",
            trades::TradeKind::Purchase => "Achat",
            trades::TradeKind::Trade => "Échange",
        };
        let items = row
            .items
            .iter()
            .map(|item| {
                let direction = match item.direction {
                    trades::TradeDirection::Given => "Donné",
                    trades::TradeDirection::Received => "Reçu",
                    trades::TradeDirection::Unknown => "Sens inconnu",
                };
                format!("{} ×{} ({direction})", item.display_name, item.quantity)
            })
            .collect::<Vec<_>>()
            .join(" / ");
        use std::fmt::Write;
        let _ = write!(
            csv,
            "{},{kind},{},{},{},{}\r\n",
            csv_cell(&row.date),
            csv_cell(&items),
            row.platinum,
            row.credits
                .map(|value| value.to_string())
                .unwrap_or_default(),
            row.tax.map(|value| value.to_string()).unwrap_or_default()
        );
    }
    csv.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aleca_stats_project_two_days_without_adding_the_same_trade_twice() {
        let payload = json!({
            "generalDataPoints":[
                {"ts":"2026-12-06T11:00:00.000Z","plat":100,"credits":0,"endo":0,"ducats":0,"aya":0,"vitus":0,"trades":0},
                {"ts":"2026-12-07T11:00:00.000Z","plat":125,"credits":10,"endo":0,"ducats":5,"aya":0,"vitus":0,"trades":1}
            ],
            "trades":[{"ts":"2026-12-07T11:00:00.000Z","type":0,"totalPlat":25,"user":"synthetic-partner",
                "tx":[{"name":"/Lotus/Types/Items/MiscItems/Forma","displayName":"Forma","cnt":1}]}]
        });
        let report = parse_stats(&payload.to_string()).unwrap();
        let rows = report["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["date"], "2026-12-07");
        assert_eq!(rows[0]["trades"], "1");
        assert_eq!(rows[1]["trades"], "0");
        let resource = |id: &str| rows[0]["resources"].as_array().unwrap().iter().find(|r| r["id"] == id).unwrap();
        assert_eq!(resource("plat")["balance"], "125");
        assert_eq!(resource("plat")["delta"], "25");
        assert_eq!(resource("credits")["delta"], "10");
        assert_eq!(resource("ducats")["delta"], "5");
        let archive = &report["tradeArchive"];
        assert_eq!(archive["rows"].as_array().unwrap().len(), 1);
        assert_eq!(archive["rows"][0]["kind"], "Vente");
        assert_eq!(archive["rows"][0]["platinum"], "25");
        assert_eq!(archive["rows"][0]["items"][0]["name"], "Forma");
        assert_eq!(archive["rows"][0]["items"][0]["direction"], "Donné");
        assert!(!report.to_string().contains("synthetic-partner"));
        let exported = stats_export(rows, report["basis"].as_str().unwrap()).unwrap();
        assert_eq!(parse_stats(&exported.to_string()).unwrap()["rows"], report["rows"]);
    }

    #[test]
    fn aleca_trade_archive_separates_same_time_rows_and_preserves_native_exports() {
        let ts = "2026-12-07T10:00:00+01:00";
        let value = json!({
            "history":[{"date":"2026-12-07","absPlat":0,"dailyTrades":0}],
            "trades":[
                {"ts":ts,"type":1,"totalPlat":15,"tx":[{"name":"/AF_Special/Platinum","cnt":15}],
                 "rx":[{"name":"/Lotus/Items/QA","displayName":"Objet","cnt":2}]},
                {"ts":ts,"type":2,"totalPlat":0,"tx":[{"name":"/AF_Special/Imprint/Félix"}]},
                {"ts":ts,"type":7,"totalPlat":8},
                {"id":"native","date":ts,"type":"sale","platChange":4,"items":[],"partner":"not-for-ui"}
            ]
        });
        let report = parse_stats(&value.to_string()).unwrap();
        let archive = &report["tradeArchive"];
        let rows = archive["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(archive["rejected"], 1);
        assert_eq!(rows[0]["items"].as_array().unwrap().len(), 1);
        assert_eq!(rows[0]["items"][0]["direction"], "Reçu");
        assert_eq!(rows[0]["items"][0]["quantity"], "2");
        assert_eq!(rows[1]["kind"], "Échange");
        assert_eq!(rows[1]["items"][0]["name"], "Félix");
        assert_eq!(rows[2]["platinum"], "4");
        assert!(!report.to_string().contains("not-for-ui"));
        assert_eq!(report["rows"][0]["trades"], "0");
    }

    #[test]
    fn aleca_rejects_incomplete_sales_without_inventing_zero_platinum() {
        let report = parse_stats(r#"{
          "generalDataPoints":[{"ts":"2026-12-07","plat":10}],
          "trades":[{"ts":"2026-12-07T10:00:00Z","type":0,"tx":[{"name":"Forma","cnt":1}]}]
        }"#).unwrap();
        assert_eq!(report["tradeArchive"]["rejected"], 1);
        assert_eq!(report["tradeArchive"]["rows"], json!([]));
        assert!(report["rows"][0]["trades"].is_null());
    }

    #[test]
    fn ledger_projection_and_selected_export_keep_edits_and_stable_ids() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("ledger.json");
        let bytes = br#"[{"id":"a","sourceRecordId":"row-1","source":"gdpr","partner":"Synthetic",
            "type":"sale","date":"2026-01-02T03:04:05Z","platChange":25,"items":[]},
            {"id":"b","type":"trade","date":"2026-01-03T03:04:05Z","platChange":0,"items":[]}]"#;
        assert_eq!(ledger::import(&path, bytes).unwrap().added, 2);
        ledger::edit(&path, "a", &json!({"platChange":0,"credits":0,"type":"purchase"})).unwrap();
        let snapshot = project_ledger(&path).unwrap();
        assert_eq!(snapshot["rows"][0]["id"], "b");
        assert_eq!(snapshot["rows"][1]["kind"], "Achat");
        assert_eq!(snapshot["rows"][1]["credits"], "0");
        assert_eq!(snapshot["rows"][1]["partner"], "Synthetic");
        assert_eq!(snapshot["rows"][1]["source"], "gdpr");
        assert!(snapshot["rows"][1]["editedAt"].is_string());
        assert!(snapshot["rows"][0]["editedAt"].is_null());
        let exported = ledger::export(&path, vec!["a".into()]).unwrap();
        let rows: Vec<Value> = serde_json::from_slice(&exported).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["id"], "a");
        assert_eq!(rows[0]["sourceRecordId"], "row-1");
        assert_eq!(rows[0]["platChange"], 0);
        assert!(rows[0].get("partner").is_none());
        let target = temp.path().join("reimported.json");
        assert_eq!(ledger::import(&target, &exported).unwrap().added, 1);
        assert_eq!(ledger::import(&target, &exported).unwrap().duplicates, 1);
        assert!(ledger::export(&path, vec!["obsolete".into()]).is_err());
    }

    #[test]
    fn following_stats_keeps_exact_balances_when_file_disappears_or_is_rewritten() {
        let parent = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
        std::fs::create_dir_all(&parent).unwrap();
        let path = parent.join(format!("stats-follow-test-{}.json", std::process::id()));
        struct Scratch(std::path::PathBuf);
        impl Drop for Scratch {
            fn drop(&mut self) {
                let _ = std::fs::remove_file(&self.0);
            }
        }
        let path = Scratch(path);
        let first = r#"{"schemaVersion":2,"entries":[{"date":"2026-01-03","resourcesVersion":1,"resources":{"plat":{"delta":0,"abs":9007199254740993}}}]}"#;
        let balance = |snapshot: &Value| {
            snapshot["rows"][0]["resources"]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["id"] == "plat")
                .unwrap()["balance"]
                .clone()
        };
        std::fs::write(&path.0, first).unwrap();
        let mut source = follow::Source::open(path.0.clone(), 42, parse_stats).unwrap();
        assert_eq!(source.snapshot["basis"], "Jours locaux");
        assert_eq!(balance(&source.snapshot), "9007199254740993");

        std::fs::remove_file(&path.0).unwrap();
        assert!(source.refresh(parse_stats).is_err());
        std::fs::write(&path.0, r#"{"schemaVersion":2,"entries":["#).unwrap();
        assert!(source.refresh(parse_stats).is_err());
        assert_eq!(balance(&source.snapshot), "9007199254740993");

        let next =
            r#"{"schemaVersion":1,"entries":[{"date":"2026-01-04","platDelta":12,"absPlat":42}]}"#;
        std::fs::write(&path.0, next).unwrap();
        assert!(source.refresh(parse_stats).unwrap());
        assert_eq!(source.snapshot["basis"], "Jours UTC");
        assert_eq!(balance(&source.snapshot), "42");
        assert!(!source.refresh(parse_stats).unwrap());
        assert_eq!(std::fs::read_to_string(&path.0).unwrap(), next);
    }

    #[test]
    fn exports_a_reimportable_local_history_with_exact_integer_values() {
        let rows = [
            json!({"date":"2026-01-03","days":"1","relics":"0","trades":"0","resources":[
                {"id":"plat","delta":"-12","balance":"9007199254740993"},
                {"id":"credits","delta":"0","balance":null}
            ]}),
        ];
        let parsed = stats::parse(&stats_export(&rows, "Jours locaux").unwrap()).unwrap();
        assert_eq!(
            parsed.entries[0].resources["plat"].balance,
            Some(9_007_199_254_740_993)
        );
        assert_eq!(parsed.entries[0].resources["plat"].delta, -12);
        assert_eq!(parsed.entries[0].resources["credits"].balance, None);
        assert!(matches!(parsed.basis, stats::DayBasis::Local));
    }

    #[test]
    fn stats_roundtrip_keeps_observed_zero_separate_from_a_missing_counter() {
        let payload = r#"{"schemaVersion":2,"entries":[{"date":"2024-02-29","daysPlayed":0,"dailyTrades":0}]}"#;
        let projected = parse_stats(payload).unwrap();
        let rows = projected["rows"].as_array().unwrap();
        assert_eq!(rows[0]["trades"], "0");
        assert!(rows[0]["relics"].is_null());
        let exported = stats_export(rows, "Jours locaux").unwrap();
        assert_eq!(exported["entries"][0]["dailyTrades"], 0);
        assert!(exported["entries"][0].get("relicsOpened").is_none());
    }

    #[test]
    fn exports_trades_with_distinct_ids_and_neutralizes_csv_formulas() {
        let row = json!({"date":"2026-01-02T03:04:05.000Z","kind":"Vente","platinum":"8","credits":null,"tax":"0",
            "itemsIncomplete":true,"items":[
            {"name":"=1+1, \"test\"","internalName":"/Lotus/Items/Test","marketSlug":"test_item","direction":"Donné","quantity":"2"}
        ]});
        let value = trades_export(&[row.clone(), row]).unwrap();
        let history = trades::parse_json(&serde_json::to_vec(&value).unwrap()).unwrap();
        assert_eq!(history.trades.len(), 2);
        assert_eq!(history.trades[0].tax, Some(0));
        assert!(history.trades[0].items_incomplete);
        assert_eq!(
            history.trades[0].items[0].market_slug.as_deref(),
            Some("test_item")
        );
        assert_eq!(
            history.trades[0].items[0].internal_name.as_deref(),
            Some("/Lotus/Items/Test")
        );
        let csv = String::from_utf8(trades_csv(&history.trades)).unwrap();
        assert!(csv.contains("\"'=1+1, \"\"test\"\" ×2 (Donné)\""));
    }
}

#[tauri::command]
pub(crate) async fn export_history(
    window: tauri::WebviewWindow,
    format: String,
    rows: Vec<Value>,
    basis: String,
) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (bytes, extension, default_name) = match format.as_str() {
            "stats-json" => (
                serde_json::to_vec_pretty(&stats_export(&rows, &basis)?)
                    .map_err(|error| error.to_string())?,
                "json",
                "wfhelper-statistiques.json",
            ),
            "trades-json" | "trades-csv" => {
                let bytes = serde_json::to_vec_pretty(&trades_export(&rows)?)
                    .map_err(|error| error.to_string())?;
                let history = trades::parse_json(&bytes).map_err(|error| error.to_string())?;
                if history.trades.len() != rows.len() || history.rejected_items > 0 {
                    return Err("Certaines transactions sont invalides.".into());
                }
                if format == "trades-csv" {
                    (trades_csv(&history.trades), "csv", "wfhelper-echanges.csv")
                } else {
                    (bytes, "json", "wfhelper-echanges.json")
                }
            }
            _ => return Err("Format d’export inconnu.".into()),
        };
        if bytes.len() > LIMIT {
            return Err("Export supérieur à 32 Mio. Réduis la période.".into());
        }
        let Some(file) = window
            .dialog()
            .file()
            .set_parent(&window)
            .set_title("Exporter les résultats filtrés")
            .set_file_name(default_name)
            .add_filter("Fichiers d’export", &[extension])
            .blocking_save_file()
        else {
            return Ok(None);
        };
        let path = file.into_path().map_err(|error| error.to_string())?;
        crate::inventory_source::write_export(&path, &bytes)?;
        Ok(Some(
            path.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
        ))
    })
    .await
    .map_err(|error| error.to_string())?
}
