use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{Read, Write},
    path::Path,
};
use tauri::Manager;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
enum OverlayCorner {
    TopLeft,
    #[default]
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Serialize)]
pub(crate) struct OverlayLayout {
    corner: OverlayCorner,
    percent: u8,
    #[serde(default = "default_opacity")]
    opacity: u8,
}

const fn default_opacity() -> u8 {
    96
}

impl Default for OverlayLayout {
    fn default() -> Self {
        Self {
            corner: OverlayCorner::TopRight,
            percent: 100,
            opacity: default_opacity(),
        }
    }
}

impl OverlayLayout {
    fn valid(self) -> bool {
        (75..=150).contains(&self.percent) && (25..=100).contains(&self.opacity)
    }

    #[cfg(windows)]
    pub(crate) fn native(self) -> wfhelper_rust::overlay::Layout {
        use wfhelper_rust::overlay::{Corner, Layout};
        let corner = match self.corner {
            OverlayCorner::TopLeft => Corner::TopLeft,
            OverlayCorner::TopRight => Corner::TopRight,
            OverlayCorner::BottomLeft => Corner::BottomLeft,
            OverlayCorner::BottomRight => Corner::BottomRight,
        };
        Layout::new(corner, self.percent)
            .and_then(|layout| layout.with_opacity(self.opacity))
            .unwrap_or_default()
    }
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum OverlayPanel {
    Fissures,
    Relics,
    Rivens,
}

impl OverlayPanel {
    fn file_name(self) -> &'static str {
        match self {
            Self::Fissures => "overlay-fissures.json",
            Self::Relics => "overlay-relics.json",
            Self::Rivens => "overlay-rivens.json",
        }
    }
}

const SHARED_LAYOUT_FILE: &str = "overlay-layout.json";
const RELIC_SELECTION_LIMIT: usize = 400;

fn read_valid_layout(file: &Path) -> Option<OverlayLayout> {
    let mut bytes = Vec::new();
    fs::File::open(file)
        .ok()?
        .take(1024)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() == 1024 {
        return None;
    }
    serde_json::from_slice::<OverlayLayout>(&bytes)
        .ok()
        .filter(|layout| layout.valid())
}

fn read_panel_layout(directory: &Path, panel: Option<OverlayPanel>) -> OverlayLayout {
    panel
        .and_then(|panel| read_valid_layout(&directory.join(panel.file_name())))
        .or_else(|| read_valid_layout(&directory.join(SHARED_LAYOUT_FILE)))
        .unwrap_or_default()
}

#[cfg(windows)]
pub(crate) fn relic_panel_layout(app: &tauri::AppHandle) -> wfhelper_rust::overlay::Layout {
    app.path()
        .app_config_dir()
        .map(|directory| read_panel_layout(&directory, Some(OverlayPanel::Relics)).native())
        .unwrap_or_default()
}

#[cfg(test)]
fn read_layout(file: &Path) -> OverlayLayout {
    read_valid_layout(file).unwrap_or_default()
}

fn write_layout(file: &Path, layout: OverlayLayout) -> Result<(), String> {
    if !layout.valid() {
        return Err(
            "L’échelle doit être comprise entre 75 et 150 % et l’opacité entre 25 et 100 %.".into(),
        );
    }
    let dir = file.parent().ok_or("Dossier des réglages indisponible.")?;
    fs::create_dir_all(dir).map_err(|error| error.to_string())?;
    let nonce = std::time::UNIX_EPOCH
        .elapsed()
        .unwrap_or_default()
        .as_nanos();
    let temporary = dir.join(format!(
        ".overlay-layout-{}-{nonce}.tmp",
        std::process::id()
    ));
    let mut output = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
        .map_err(|error| error.to_string())?;
    let written = serde_json::to_writer(&mut output, &layout)
        .map_err(|error| error.to_string())
        .and_then(|_| {
            output
                .flush()
                .and_then(|_| output.sync_all())
                .map_err(|error| error.to_string())
        });
    drop(output);
    let result =
        written.and_then(|_| fs::rename(&temporary, file).map_err(|error| error.to_string()));
    if result.is_err() {
        let _ = fs::remove_file(temporary);
    }
    result
}

#[tauri::command]
pub(crate) async fn overlay_layout(
    app: tauri::AppHandle,
    panel: Option<OverlayPanel>,
) -> Result<OverlayLayout, String> {
    tauri::async_runtime::spawn_blocking(move || {
        app.path()
            .app_config_dir()
            .map(|directory| read_panel_layout(&directory, panel))
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub(crate) async fn save_overlay_layout(
    app: tauri::AppHandle,
    layout: OverlayLayout,
    panel: Option<OverlayPanel>,
) -> Result<OverlayLayout, String> {
    let backend = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let directory = backend
            .path()
            .app_config_dir()
            .map_err(|error| error.to_string())?;
        write_layout(
            &directory.join(panel.map_or(SHARED_LAYOUT_FILE, OverlayPanel::file_name)),
            layout,
        )
    })
    .await
    .map_err(|error| error.to_string())??;
    #[cfg(windows)]
    if matches!(panel, Some(OverlayPanel::Relics) | None) {
        let native = overlay_layout(app.clone(), Some(OverlayPanel::Relics))
            .await?
            .native();
        app.run_on_main_thread(move || {
            GAME.with(|game| {
                if let Some(game) = game.borrow().as_ref() {
                    let _ = game.set_layout(native);
                }
            })
        })
        .map_err(|error| error.to_string())?;
    }
    Ok(layout)
}

#[cfg(windows)]
thread_local! {
    static GAME: std::cell::RefCell<Option<wfhelper_rust::overlay::GameOverlay>> = const { std::cell::RefCell::new(None) };
}

#[derive(Deserialize)]
pub(crate) struct Fissure {
    tier: String,
    node: String,
    end: u64,
}

#[derive(Deserialize)]
pub(crate) struct RelicReward {
    name: String,
    chance: f64,
}

fn one_line(value: &str, limit: usize) -> String {
    value
        .chars()
        .filter(|ch| !ch.is_control())
        .take(limit)
        .collect()
}

fn relic_preview_text(value: RelicPreview) -> Result<(String, String), String> {
    if value.rewards.is_empty() || value.rewards.len() > 6 {
        return Err("L’aperçu nécessite entre une et six récompenses.".into());
    }
    let mode = match value.players {
        1 => "Solo".into(),
        players @ 2..=4 => format!("{players} joueurs"),
        _ => return Err("Taille d’escouade invalide.".into()),
    };
    let mut lines = Vec::with_capacity(value.rewards.len());
    for reward in value.rewards {
        if !(0.0..=100.0).contains(&reward.chance) {
            return Err("Probabilité de récompense invalide.".into());
        }
        let percent = format!("{:.2}", reward.chance).replace('.', ",");
        lines.push(format!("{} · {percent} %", one_line(&reward.name, 52)));
    }
    Ok((
        format!(
            "{} · {} · {mode}",
            one_line(&value.name, 44),
            one_line(&value.grade, 24)
        ),
        lines.join("\n"),
    ))
}

fn preview_text(rows: Vec<Fissure>, now: u64) -> String {
    let mut active: Vec<_> = rows.into_iter().filter(|row| row.end > now).collect();
    active.sort_by_key(|row| row.end);
    if active.is_empty() {
        return "Aucune fissure active dans le dernier relevé. Actualise le Monde.".into();
    }
    active
        .into_iter()
        .take(3)
        .map(|row| {
            let tier: String = row
                .tier
                .chars()
                .filter(|ch| !ch.is_control())
                .take(24)
                .collect();
            let node: String = row
                .node
                .chars()
                .filter(|ch| !ch.is_control())
                .take(80)
                .collect();
            format!("{tier} · {node} · {} min", (row.end - now).div_ceil(60_000))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(windows)]
#[tauri::command]
pub(crate) async fn overlay_preview(
    window: tauri::Window,
    show: bool,
    rows: Vec<Fissure>,
) -> Result<(), String> {
    use std::time::UNIX_EPOCH;
    if rows.len() > 200 {
        return Err("Trop de fissures dans le relevé.".into());
    }
    let text = preview_text(
        rows,
        UNIX_EPOCH.elapsed().unwrap_or_default().as_millis() as u64,
    );
    show_native_preview(
        window,
        show.then(|| PanelContent::Text("Aperçu · Fissures actives".into(), text)),
        OverlayPanel::Fissures,
    )
    .await
}

#[cfg(windows)]
#[tauri::command]
pub(crate) async fn overlay_relic_preview(
    window: tauri::Window,
    payload: Option<RelicPreview>,
) -> Result<(), String> {
    let content = payload
        .map(|payload| {
            relic_preview_text(payload).map(|(title, body)| PanelContent::Text(title, body))
        })
        .transpose()?;
    show_native_preview(window, content, OverlayPanel::Relics).await
}

#[cfg(windows)]
#[tauri::command]
pub(crate) async fn overlay_relic_shortcut(
    window: tauri::Window,
    payload: Option<RelicPreview>,
    selection: Option<RelicSelection>,
) -> Result<(), String> {
    use wfhelper_rust::overlay::GameOverlay;
    let content = match (payload, selection) {
        (Some(_), Some(_)) => return Err("Choisis soit une relique, soit la sélection.".into()),
        (Some(payload), None) => shortcut_content(Some(payload), None)?
            .map(|(title, body)| RelicShortcutContent::Text(title, body)),
        (None, Some(selection)) => Some(RelicShortcutContent::Picker(relic_selection_cards(
            selection,
        )?)),
        (None, None) => None,
    };
    let layout = if content.is_some() {
        overlay_layout(window.app_handle().clone(), Some(OverlayPanel::Relics))
            .await?
            .native()
    } else {
        Default::default()
    };
    let (respond, mut reply) = tauri::async_runtime::channel(1);
    let owner = window.clone();
    window
        .run_on_main_thread(move || {
            let result = GAME.with(|game| {
                let mut game = game.borrow_mut();
                let Some(content) = content else {
                    game.take();
                    return Ok(());
                };
                if let Some(overlay) = game.as_mut() {
                    match content {
                        RelicShortcutContent::Text(title, body) => overlay
                            .set_content(&title, &body)
                            .map_err(|error| error.to_string())?,
                        RelicShortcutContent::Picker(cards) => overlay.set_picker_content(cards),
                    }
                    overlay
                        .set_layout(layout)
                        .map_err(|error| error.to_string())?;
                    return Ok(());
                }
                let hwnd = owner.hwnd().map_err(|error| error.to_string())?;
                let overlay = match content {
                    RelicShortcutContent::Text(title, body) => {
                        GameOverlay::new(hwnd.0, &title, &body)
                    }
                    RelicShortcutContent::Picker(cards) => GameOverlay::new_picker(hwnd.0, cards),
                }
                .map_err(|error| error.to_string())?;
                overlay
                    .set_layout(layout)
                    .map_err(|error| error.to_string())?;
                *game = Some(overlay);
                Ok(())
            });
            let _ = respond.try_send(result);
        })
        .map_err(|error| error.to_string())?;
    reply
        .recv()
        .await
        .ok_or_else(|| "Raccourci indisponible.".to_owned())?
}

#[cfg(not(windows))]
#[tauri::command]
pub(crate) async fn overlay_relic_shortcut(
    payload: Option<RelicPreview>,
    selection: Option<RelicSelection>,
) -> Result<(), String> {
    let _ = (payload, selection);
    Err("Le raccourci natif est disponible sous Windows.".into())
}

#[derive(Deserialize)]
pub(crate) struct RelicPreview {
    name: String,
    grade: String,
    players: u8,
    rewards: Vec<RelicReward>,
}

#[derive(Clone, Deserialize)]
pub(crate) struct RelicSelection {
    players: u8,
    total: usize,
    rows: Vec<RelicSelectionRow>,
}

#[derive(Clone, Deserialize)]
struct RelicSelectionRow {
    name: String,
    grade: u8,
    owned: u64,
    platinum: Option<f64>,
    ducats: Option<f64>,
    vaulted: Option<bool>,
}

fn shortcut_content(
    payload: Option<RelicPreview>,
    selection: Option<RelicSelection>,
) -> Result<Option<(String, String)>, String> {
    let Some(selection) = selection else {
        return payload.map(relic_preview_text).transpose();
    };
    if payload.is_some()
        || !(1..=4).contains(&selection.players)
        || selection.rows.is_empty()
        || selection.rows.len() > RELIC_SELECTION_LIMIT
        || selection.total < selection.rows.len()
        || selection.total > 10_000
    {
        return Err("Sélection de reliques invalide.".into());
    }
    let mut lines = Vec::with_capacity(selection.rows.len());
    for row in selection.rows {
        let grade = ["Intacte", "Exceptionnelle", "Impeccable", "Éclatante"]
            .get(usize::from(row.grade))
            .ok_or("Raffinement invalide.")?;
        if row.owned == 0 {
            return Err("La sélection requiert des reliques en stock.".into());
        }
        if row.platinum.is_some_and(|value| !value.is_finite() || value < 0.0)
            || row.ducats.is_some_and(|value| !value.is_finite() || value < 0.0)
        {
            return Err("Une estimation de la sélection est invalide.".into());
        }
        lines.push(format!(
            "{} · {grade} · ×{}",
            one_line(&row.name, 44),
            row.owned
        ));
    }
    let group = if selection.players == 1 {
        "Solo".into()
    } else {
        format!("{} joueurs", selection.players)
    };
    Ok(Some((
        format!("Reliques · {} / {} · {group}", lines.len(), selection.total),
        lines.join("\n"),
    )))
}

#[cfg(windows)]
enum RelicShortcutContent {
    Text(String, String),
    Picker(wfhelper_rust::overlay::RewardCards),
}

#[cfg(windows)]
fn relic_selection_cards(
    selection: RelicSelection,
) -> Result<wfhelper_rust::overlay::RewardCards, String> {
    use wfhelper_rust::overlay::{RelicCard, RewardCards};

    let (subtitle, _) = shortcut_content(None, Some(selection.clone()))?
        .ok_or_else(|| "Sélection de reliques invalide.".to_owned())?;
    let cards = selection
        .rows
        .into_iter()
        .map(|row| RelicCard {
            name: one_line(&row.name, 44),
            refinement: ["Intacte", "Exceptionnelle", "Impeccable", "Éclatante"]
                [usize::from(row.grade)],
            count: row.owned,
            vaulted: row.vaulted,
            platinum: row.platinum,
            ducats: row.ducats,
        })
        .collect();
    Ok(RewardCards::relic_picker(subtitle, cards))
}

#[cfg(not(windows))]
#[tauri::command]
pub(crate) async fn overlay_relic_preview(payload: Option<RelicPreview>) -> Result<(), String> {
    let _ = payload;
    Err("L’aperçu natif est disponible sous Windows.".into())
}

#[derive(Deserialize)]
pub(crate) struct RivenPreview {
    name: String,
    rank: Option<u64>,
    rerolls: Option<u64>,
    grade: Option<String>,
    attributes: Vec<RivenPreviewAttribute>,
}

#[derive(Deserialize)]
struct RivenPreviewAttribute {
    label: String,
    positive: bool,
    value: Option<String>,
    grade: Option<String>,
}

fn riven_preview_text(roll: RivenPreview) -> Result<(String, String), String> {
    riven_roll_text(roll, "Jet actuel")
}

fn riven_comparison_text(
    reference: RivenPreview,
    candidate: RivenPreview,
) -> Result<(String, String, String), String> {
    if reference.name != candidate.name {
        return Err("Les deux jets doivent correspondre à la même arme.".into());
    }
    let (title, left) = riven_roll_text(reference, "Jet de référence")?;
    let (_, right) = riven_roll_text(candidate, "Jet comparé")?;
    Ok((title, left, right))
}

fn riven_roll_text(roll: RivenPreview, heading: &str) -> Result<(String, String), String> {
    let valid_line = |value: &str, max| {
        !value.trim().is_empty()
            && value.encode_utf16().count() <= max
            && !value.chars().any(|ch| ch.is_control())
    };
    let valid_grade = |grade: &str| {
        matches!(
            grade,
            "S" | "A+" | "A" | "A-" | "B+" | "B" | "B-" | "C+" | "C" | "C-" | "F"
        )
    };
    if !valid_line(&roll.name, 88)
        || roll.attributes.is_empty()
        || roll.attributes.len() > 4
        || roll
            .grade
            .as_deref()
            .is_some_and(|grade| !valid_grade(grade))
        || roll.attributes.iter().any(|stat| {
            !valid_line(&stat.label, 150)
                || stat
                    .value
                    .as_deref()
                    .is_some_and(|value| !valid_line(value, 40))
                || stat
                    .grade
                    .as_deref()
                    .is_some_and(|grade| !valid_grade(grade))
        })
    {
        return Err("Le jet sélectionné ne peut pas être affiché en aperçu.".into());
    }

    let mut lines = vec![
        match roll.grade {
            Some(grade) => format!("{heading} · Note {grade}"),
            None => format!("{heading} · Sans note"),
        },
        format!(
            "{} · {}",
            roll.rank
                .map_or_else(|| "Rang inconnu".into(), |rank| format!("Rang {rank}")),
            match roll.rerolls {
                Some(1) => "1 relance".into(),
                Some(count) => format!("{count} relances"),
                None => "Relances inconnues".into(),
            }
        ),
    ];
    for stat in roll.attributes {
        lines.push(format!(
            "{} · {}",
            if stat.positive { "Bonus" } else { "Malus" },
            stat.label
        ));
        let value = stat.value.as_deref().unwrap_or("Valeur indisponible");
        lines.push(match stat.grade {
            Some(grade) => format!("{value} · {grade}"),
            None => value.into(),
        });
    }
    Ok((format!("Riven · {}", roll.name), lines.join("\n")))
}

#[cfg(windows)]
#[tauri::command]
pub(crate) async fn overlay_riven_preview(
    window: tauri::Window,
    payload: Option<RivenPreview>,
    comparison: Option<RivenPreview>,
) -> Result<(), String> {
    if window.label() != "main" {
        return Err("L’aperçu Riven est réservé à la fenêtre principale.".into());
    }
    let content = match (payload, comparison) {
        (Some(reference), Some(candidate)) => {
            let (title, left, right) = riven_comparison_text(reference, candidate)?;
            Some(PreviewContent::Comparison(title, left, right))
        }
        (Some(roll), None) => {
            let (title, body) = riven_preview_text(roll)?;
            Some(PreviewContent::Panel(PanelContent::Text(title, body)))
        }
        (None, None) => None,
        (None, Some(_)) => return Err("Sélectionne un jet de référence.".into()),
    };
    show_scoped_preview(window, content, &RIVEN_PREVIEW, OverlayPanel::Rivens).await
}

#[cfg(not(windows))]
#[tauri::command]
pub(crate) async fn overlay_riven_preview(
    payload: Option<RivenPreview>,
    comparison: Option<RivenPreview>,
) -> Result<(), String> {
    match (payload, comparison) {
        (Some(reference), Some(candidate)) => {
            riven_comparison_text(reference, candidate)?;
        }
        (Some(roll), None) => {
            riven_preview_text(roll)?;
        }
        _ => {}
    }
    Err("L’aperçu natif est disponible sous Windows.".into())
}

#[cfg(windows)]
pub(crate) enum PanelContent {
    Text(String, String),
    Rewards(wfhelper_rust::overlay::RewardCards),
}

#[cfg(windows)]
enum PreviewContent {
    Panel(PanelContent),
    Comparison(String, String, String),
}

#[cfg(windows)]
type PreviewSlot = std::cell::RefCell<Option<wfhelper_rust::overlay::Overlay>>;

#[cfg(windows)]
thread_local! {
    static PREVIEW: PreviewSlot = const { std::cell::RefCell::new(None) };
    static RIVEN_PREVIEW: PreviewSlot = const { std::cell::RefCell::new(None) };
}

#[cfg(windows)]
pub(crate) async fn show_native_preview(
    window: tauri::Window,
    content: Option<PanelContent>,
    panel: OverlayPanel,
) -> Result<(), String> {
    show_scoped_preview(window, content.map(PreviewContent::Panel), &PREVIEW, panel).await
}

#[cfg(windows)]
async fn show_scoped_preview(
    window: tauri::Window,
    content: Option<PreviewContent>,
    slot: &'static std::thread::LocalKey<PreviewSlot>,
    panel: OverlayPanel,
) -> Result<(), String> {
    use wfhelper_rust::overlay::Overlay;
    let layout = if content.is_some() {
        overlay_layout(window.app_handle().clone(), Some(panel))
            .await?
            .native()
    } else {
        Default::default()
    };
    let (respond, mut reply) = tauri::async_runtime::channel(1);
    let owner = window.clone();
    window
        .run_on_main_thread(move || {
            let result = slot.with(|preview| {
                let mut preview = preview.borrow_mut();
                let Some(content) = content else {
                    preview.take();
                    return Ok(());
                };
                let hwnd = owner.hwnd().map_err(|error| error.to_string())?;
                if preview.is_none() {
                    *preview = Some(Overlay::new(hwnd.0).map_err(|error| error.to_string())?);
                }
                let preview = preview.as_mut().unwrap();
                preview
                    .set_layout(layout)
                    .map_err(|error| error.to_string())?;
                match content {
                    PreviewContent::Panel(PanelContent::Text(title, body)) => {
                        preview.show_preview(&title, &body)
                    }
                    PreviewContent::Comparison(title, left, right) => {
                        preview.show_comparison_preview(&title, &left, &right)
                    }
                    PreviewContent::Panel(PanelContent::Rewards(cards)) => {
                        preview.show_reward_preview(cards)
                    }
                }
                .map_err(|error| error.to_string())
            });
            let _ = respond.try_send(result);
        })
        .map_err(|error| error.to_string())?;
    reply
        .recv()
        .await
        .ok_or_else(|| "Fenêtre d’aperçu indisponible.".to_owned())?
}

#[cfg(not(windows))]
#[tauri::command]
pub(crate) async fn overlay_preview(show: bool, rows: Vec<Fissure>) -> Result<(), String> {
    let _ = (show, rows);
    Err("L’aperçu natif est disponible sous Windows.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn riven_comparison_keeps_both_rolls_in_distinct_ordered_columns() {
        let roll = |grade, value| {
            serde_json::from_value(serde_json::json!({
                "name": "Kuva Bramma", "rank": 0, "rerolls": 12, "grade": grade,
                "attributes": [{"label": "Dégâts aux Grineer", "positive": false, "value": value}]
            }))
            .unwrap()
        };
        let (title, left, right) =
            riven_comparison_text(roll("A+", "×0,7"), roll("B-", "×0,5")).unwrap();
        assert_eq!(title, "Riven · Kuva Bramma");
        assert_eq!(
            left,
            "Jet de référence · Note A+\nRang 0 · 12 relances\nMalus · Dégâts aux Grineer\n×0,7"
        );
        assert_eq!(
            right,
            "Jet comparé · Note B-\nRang 0 · 12 relances\nMalus · Dégâts aux Grineer\n×0,5"
        );
    }

    #[test]
    fn riven_preview_keeps_grade_sign_units_and_unknown_values() {
        let payload = serde_json::from_value(serde_json::json!({
            "name": "Kuva Bramma", "rank": 0, "rerolls": 12, "grade": "A+",
            "attributes": [
                {"label": "Chance critique", "positive": true, "value": "+82,5 %", "grade": "S"},
                {"label": "Dégâts aux Grineer", "positive": false, "value": "×0,7", "grade": "B-"},
                {"label": "Recul", "positive": true, "value": "-18 %", "grade": null},
                {"label": "Recharge", "positive": false, "value": null, "grade": null}
            ]
        }))
        .unwrap();
        let (title, body) = riven_preview_text(payload).unwrap();
        assert_eq!(title, "Riven · Kuva Bramma");
        assert_eq!(
            body.lines().collect::<Vec<_>>(),
            [
                "Jet actuel · Note A+",
                "Rang 0 · 12 relances",
                "Bonus · Chance critique",
                "+82,5 % · S",
                "Malus · Dégâts aux Grineer",
                "×0,7 · B-",
                "Bonus · Recul",
                "-18 %",
                "Malus · Recharge",
                "Valeur indisponible"
            ]
        );
        let invalid = serde_json::from_value(serde_json::json!({
            "name": "Nom\nUsurpé",
            "attributes": [{"label": "Recul", "positive": true}]
        }))
        .unwrap();
        assert!(riven_preview_text(invalid).is_err());
    }

    #[test]
    fn shortcut_selection_preserves_ranked_order_and_rejects_unowned_relics() {
        let selection = |owned| RelicSelection {
            players: 2,
            total: 14,
            rows: vec![
                RelicSelectionRow {
                    name: "Axi A1".into(),
                    grade: 3,
                    owned,
                    platinum: Some(12.5),
                    ducats: Some(42.0),
                    vaulted: Some(true),
                },
                RelicSelectionRow {
                    name: "Lith A4".into(),
                    grade: 0,
                    owned: 8,
                    platinum: None,
                    ducats: None,
                    vaulted: Some(false),
                },
            ],
        };
        let (title, body) = shortcut_content(None, Some(selection(2))).unwrap().unwrap();
        assert_eq!(title, "Reliques · 2 / 14 · 2 joueurs");
        assert_eq!(body, "Axi A1 · Éclatante · ×2\nLith A4 · Intacte · ×8");
        assert!(shortcut_content(None, Some(selection(0))).is_err());
    }

    #[test]
    fn panel_layouts_inherit_shared_settings_until_individually_saved() {
        let directory = tempfile::tempdir().unwrap();
        let directory = directory.path();
        let common = OverlayLayout {
            corner: OverlayCorner::BottomLeft,
            percent: 110,
            opacity: 60,
        };
        write_layout(&directory.join(SHARED_LAYOUT_FILE), common).unwrap();
        let riven = OverlayLayout {
            opacity: 90,
            ..common
        };
        write_layout(&directory.join(OverlayPanel::Rivens.file_name()), riven).unwrap();
        assert_eq!(
            read_panel_layout(directory, Some(OverlayPanel::Rivens)),
            riven
        );
        assert_eq!(
            read_panel_layout(directory, Some(OverlayPanel::Relics)),
            common
        );
        let fissures = directory.join(OverlayPanel::Fissures.file_name());
        fs::write(fissures, b"{").unwrap();
        assert_eq!(
            read_panel_layout(directory, Some(OverlayPanel::Fissures)),
            common
        );
    }

    #[test]
    fn saved_overlay_layout_round_trips_and_invalid_changes_preserve_it() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
        fs::create_dir_all(&dir).unwrap();
        struct Scratch(std::path::PathBuf);
        impl Drop for Scratch {
            fn drop(&mut self) {
                let _ = fs::remove_file(&self.0);
            }
        }
        let file = Scratch(dir.join(format!("overlay-layout-test-{}.json", std::process::id())));
        assert_eq!(read_layout(&file.0), OverlayLayout::default());
        fs::write(&file.0, br#"{"corner":"bottom-right","percent":110}"#).unwrap();
        let legacy = read_layout(&file.0);
        assert_eq!(legacy.corner, OverlayCorner::BottomRight);
        assert_eq!(legacy.percent, 110);
        assert_eq!(legacy.opacity, 96);
        let layout = OverlayLayout {
            corner: OverlayCorner::BottomLeft,
            percent: 125,
            opacity: 60,
        };
        write_layout(&file.0, layout).unwrap();
        assert_eq!(read_layout(&file.0), layout);
        assert!(write_layout(
            &file.0,
            OverlayLayout {
                percent: 151,
                ..layout
            }
        )
        .is_err());
        assert_eq!(read_layout(&file.0), layout);
        assert!(write_layout(
            &file.0,
            OverlayLayout {
                opacity: 24,
                ..layout
            }
        )
        .is_err());
        assert_eq!(read_layout(&file.0), layout);
        let next = OverlayLayout {
            corner: OverlayCorner::TopLeft,
            percent: 75,
            opacity: 100,
        };
        write_layout(&file.0, next).unwrap();
        assert_eq!(read_layout(&file.0), next);
    }

    #[test]
    fn relic_preview_preserves_the_reward_order_and_validates_probabilities() {
        let rewards = vec![
            RelicReward {
                name: "Schéma\nPrime".into(),
                chance: 4.0,
            },
            RelicReward {
                name: "Forma".into(),
                chance: 25.33,
            },
        ];
        let payload = |rewards| RelicPreview {
            name: "Lith A10".into(),
            grade: "Exceptionnelle".into(),
            players: 2,
            rewards,
        };
        let (title, body) = relic_preview_text(payload(rewards)).unwrap();
        assert_eq!(title, "Lith A10 · Exceptionnelle · 2 joueurs");
        assert_eq!(body, "SchémaPrime · 4,00 %\nForma · 25,33 %");
        let invalid = RelicReward {
            name: "Test".into(),
            chance: 101.0,
        };
        assert!(relic_preview_text(payload(vec![invalid])).is_err());
    }

    #[test]
    fn preview_shows_only_the_three_upcoming_fissures() {
        let rows = [
            ("later", 240_001),
            ("expired", 1),
            ("third", 180_001),
            ("first", 60_001),
            ("second", 120_001),
        ]
        .map(|(node, end)| Fissure {
            tier: "Lith".into(),
            node: node.into(),
            end,
        });
        assert_eq!(
            preview_text(rows.into(), 1),
            "Lith · first · 1 min\nLith · second · 2 min\nLith · third · 3 min"
        );
    }
}
