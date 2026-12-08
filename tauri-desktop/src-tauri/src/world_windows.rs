use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{PhysicalPosition, PhysicalSize, WindowEvent};

#[path = "world_window_state.rs"]
mod state;
#[path = "world_workspaces.rs"]
mod workspaces;
use state::{Bounds, WindowState, WorkArea};
use workspaces::{Stored, Workspaces};

const MIN_WIDTH: f64 = 520.0;
const MIN_HEIGHT: f64 = 360.0;
const GEOMETRY_DELAY: Duration = Duration::from_millis(450);
static OPENING: Mutex<()> = Mutex::new(());
static RESTORE_SESSION: OnceLock<std::fs::File> = OnceLock::new();
static INTERACTION_STARTED: AtomicBool = AtomicBool::new(false);
use tauri::{ipc::Invoke, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

type Panel = (&'static str, &'static str, &'static [&'static str]);
const PANELS: &[Panel] = &[
    (
        "overview",
        "Monde",
        &[
            "world_snapshot",
            "world_open_link",
            "adversary_vendor_snapshot",
            "nightwave_tracker",
            "nightwave_offerings",
            "baro_catalog",
            "world_tracker_evidence",
            "arbitration_schedule",
            "arbitration_reminders",
            "wiki_open_page",
        ],
    ),
    ("cycles", "Cycles planétaires", &["world_snapshot"]),
    ("fissures", "Fissures", &["world_snapshot"]),
    ("fissure-alerts", "Réglages des alertes de rotation", &[]),
    ("activities", "Activités", &["world_snapshot"]),
    ("invasions", "Invasions", &["world_snapshot"]),
    (
        "baro",
        "Baro Ki’Teer",
        &["world_snapshot", "baro_catalog", "world_open_link"],
    ),
    (
        "tracker",
        "Quotidien / Hebdo",
        &[
            "world_snapshot",
            "world_tracker_evidence",
            "nightwave_tracker",
            "adversary_vendor_snapshot",
            "wiki_open_page",
            "world_open_link",
        ],
    ),
    (
        "arbitrations",
        "Arbitrages",
        &["arbitration_schedule", "arbitration_reminders"],
    ),
];

fn allowed(label: &str, command: &str) -> bool {
    if label == "main" {
        return !matches!(command, "world_window_pin" | "world_open_link");
    }
    panel_for_label(label).is_some_and(|(panel, _, commands)| {
        command == "world_window_pin" || commands.contains(&command) ||
            (matches!(*panel, "overview" | "baro") && matches!(command,
                "world_item_detail" | "item_recipe_tree" | "world_market_price" | "market_open_item"
                 | "world_relic_detail" | "relic_quotes"))
    })
}

fn panel_for_label(label: &str) -> Option<&'static Panel> {
    let id = label.strip_prefix("world-")?;
    PANELS.iter().find(|(panel, _, _)| *panel == id)
}

fn state_path(app: &tauri::AppHandle, id: &str) -> Result<PathBuf, String> {
    app.path()
        .app_config_dir()
        .map(|dir| dir.join("world-windows").join(format!("{id}.json")))
        .map_err(|error| error.to_string())
}

fn bounds(window: &WebviewWindow) -> Option<Bounds> {
    if window.is_minimized().ok()? || window.is_maximized().ok()? || window.is_fullscreen().ok()? {
        return None;
    }
    let position = window.outer_position().ok()?;
    let inner = window.inner_size().ok()?;
    let outer = window.outer_size().ok()?;
    if inner.width == 0 || inner.height == 0 {
        return None;
    }
    let rect = Bounds {
        x: position.x,
        y: position.y,
        width: outer.width,
        height: outer.height,
    };
    rect.sane().then_some(rect)
}

fn restore_bounds(window: &WebviewWindow, saved: Bounds) -> Result<(), String> {
    let outer = window.outer_size().map_err(|error| error.to_string())?;
    let inner = window.inner_size().map_err(|error| error.to_string())?;
    let frame_width = outer.width.saturating_sub(inner.width);
    let frame_height = outer.height.saturating_sub(inner.height);
    let work_areas = window
        .available_monitors()
        .map_err(|error| error.to_string())?
        .into_iter()
        .map(|monitor| {
            let area = monitor.work_area();
            let scale = monitor.scale_factor();
            WorkArea {
                bounds: Bounds {
                    x: area.position.x,
                    y: area.position.y,
                    width: area.size.width,
                    height: area.size.height,
                },
                min_width: (MIN_WIDTH * scale).ceil() as u32 + frame_width,
                min_height: (MIN_HEIGHT * scale).ceil() as u32 + frame_height,
            }
        })
        .collect::<Vec<_>>();
    if let Some(rect) = saved.restore(&work_areas) {
        window
            .set_position(PhysicalPosition::new(rect.x, rect.y))
            .map_err(|error| error.to_string())?;
        // Use the physical size measured in the window, without scaling it twice.
        window
            .set_size(PhysicalSize::new(
                rect.width.saturating_sub(frame_width).max(1),
                rect.height.saturating_sub(frame_height).max(1),
            ))
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

enum GeometryEvent {
    Changed(Bounds),
    Scaled,
    Closed(mpsc::SyncSender<()>),
}

fn follow_geometry(window: &WebviewWindow, path: PathBuf) {
    let (sender, receiver) = mpsc::channel();
    if std::thread::Builder::new()
        .name("world-window-position".into())
        .spawn(move || {
            let mut pending = None;
            let mut scaled_at = None::<Instant>;
            loop {
                let event = if pending.is_some() {
                    receiver.recv_timeout(GEOMETRY_DELAY)
                } else {
                    receiver
                        .recv()
                        .map_err(|_| mpsc::RecvTimeoutError::Disconnected)
                };
                match event {
                    Ok(GeometryEvent::Changed(bounds)) => {
                        if scaled_at.is_none_or(|at| at.elapsed() >= GEOMETRY_DELAY) {
                            pending = Some(bounds);
                        }
                    }
                    Ok(GeometryEvent::Scaled) => {
                        pending = None;
                        scaled_at = Some(Instant::now());
                    }
                    Ok(GeometryEvent::Closed(done)) => {
                        if let Some(bounds) = pending.take() {
                            let _ = state::patch(&path, |state| state.bounds = Some(bounds));
                        }
                        let _ = done.try_send(());
                        break;
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        if let Some(bounds) = pending.take() {
                            let _ = state::patch(&path, |state| state.bounds = Some(bounds));
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
        })
        .is_err()
    {
        return;
    }
    let target = window.clone();
    window.on_window_event(move |event| match event {
        WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
            if let Some(rect) = bounds(&target) {
                let _ = sender.send(GeometryEvent::Changed(rect));
            }
        }
        WindowEvent::ScaleFactorChanged { .. } => {
            let _ = sender.send(GeometryEvent::Scaled);
        }
        WindowEvent::CloseRequested { .. } | WindowEvent::Destroyed => {
            let (done, finished) = mpsc::sync_channel(1);
            if sender.send(GeometryEvent::Closed(done)).is_ok() {
                // Persistence runs on a worker that never calls back into the event loop.
                let _ = finished.recv_timeout(GEOMETRY_DELAY);
            }
        }
        _ => {}
    });
}

pub(crate) fn scope<F: Fn(Invoke) -> bool>(handler: F) -> impl Fn(Invoke) -> bool {
    move |invoke| {
        if allowed(
            invoke.message.webview_ref().label(),
            invoke.message.command(),
        ) {
            handler(invoke)
        } else {
            invoke
                .resolver
                .reject("Commande indisponible dans cette fenêtre.");
            true
        }
    }
}

fn open_panel(
    app: &tauri::AppHandle,
    panel: &Panel,
    override_state: Option<WindowState>,
    activate: bool,
) -> Result<(), String> {
    if app.get_webview_window("main").is_none() {
        return Err("La fenêtre principale a été fermée.".into());
    }
    let (id, title, _) = *panel;
    let label = format!("world-{id}");
    let path = state_path(app, id)?;
    let saved = override_state.unwrap_or_else(|| state::read(&path));
    let existing = app.get_webview_window(&label);
    if let Some(window) = existing {
        window.unminimize().map_err(|error| error.to_string())?;
        if override_state.is_some() {
            if let Some(rect) = saved.bounds {
                window
                    .set_fullscreen(false)
                    .map_err(|error| error.to_string())?;
                window.unmaximize().map_err(|error| error.to_string())?;
                restore_bounds(&window, rect)?;
            }
            window
                .set_always_on_top(saved.pinned)
                .map_err(|error| error.to_string())?;
            let actual = bounds(&window);
            state::patch(&path, |state| {
                state.pinned = saved.pinned;
                if let Some(actual) = actual {
                    state.bounds = Some(actual);
                }
            })
            .map_err(|error| error.to_string())?;
        }
        window.show().map_err(|error| error.to_string())?;
        if activate {
            window.set_focus().map_err(|error| error.to_string())?;
        }
        return Ok(());
    }
    let window = WebviewWindowBuilder::new(
        app,
        label,
        WebviewUrl::App(format!("index.html?world-panel={id}").into()),
    )
    .title(format!("WFHelper Rust · {title}"))
    .inner_size(900., 650.)
    .min_inner_size(MIN_WIDTH, MIN_HEIGHT)
    .always_on_top(saved.pinned)
    .focused(activate)
    .focusable(activate)
    .visible(false)
    .center()
    .build()
    .map_err(|error| error.to_string())?;
    if let Some(rect) = saved.bounds {
        if let Err(error) = restore_bounds(&window, rect) {
            if override_state.is_some() {
                let _ = window.destroy();
                return Err(error);
            }
        }
    }
    if override_state.is_some() {
        let actual = bounds(&window);
        if let Err(error) = state::patch(&path, |state| {
            state.pinned = saved.pinned;
            if let Some(actual) = actual {
                state.bounds = Some(actual);
            }
        }) {
            let _ = window.destroy();
            return Err(error.to_string());
        }
    }
    follow_geometry(&window, path);
    if app.get_webview_window("main").is_none() {
        close_world_windows(app);
        return Err("La fenêtre principale a été fermée.".into());
    }
    let shown = window.show().map_err(|error| error.to_string());
    if !activate {
        let _ = window.set_focusable(true);
    }
    shown
}

fn workspace_path(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_config_dir()
        .map(|directory| directory.join("world-workspaces.json"))
        .map_err(|error| error.to_string())
}

pub(crate) fn restore_on_launch(app: tauri::AppHandle) {
    tauri::async_runtime::spawn_blocking(move || {
        let Ok(_opening) = OPENING.lock() else { return };
        if INTERACTION_STARTED.load(Ordering::Acquire) || RESTORE_SESSION.get().is_some() {
            return;
        }
        let Ok(path) = workspace_path(&app) else {
            return;
        };
        let Ok(saved) = Workspaces::read(&path) else {
            return;
        };
        let Some(workspace) = saved.startup() else {
            return;
        };
        let Some(lock) = workspaces::acquire_startup_lock(&path) else {
            return;
        };
        if RESTORE_SESSION.set(lock).is_err() {
            return;
        }
        for panel in PANELS {
            if INTERACTION_STARTED.load(Ordering::Acquire)
                || app.get_webview_window("main").is_none()
            {
                break;
            }
            if let Some(&state) = workspace.panels.get(panel.0) {
                // A failed panel should not hide or interfere with the main window.
                let _ = open_panel(&app, panel, Some(state), false);
            }
        }
    });
}

#[tauri::command]
pub(crate) async fn open_world_window(parent: WebviewWindow, panel: String) -> Result<(), String> {
    if parent.label() != "main" {
        return Err("Ouvre ce panneau depuis la fenêtre principale.".into());
    }
    let panel = PANELS
        .iter()
        .find(|(id, _, _)| *id == panel)
        .ok_or("Ce panneau Monde ne peut pas être détaché.")?;
    INTERACTION_STARTED.store(true, Ordering::Release);
    let app = parent.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _opening = OPENING.lock().map_err(|error| error.to_string())?;
        open_panel(&app, panel, None, true)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[derive(serde::Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum WorkspaceRequest {
    List,
    Capture { name: String },
    Apply { name: String },
    Remove { name: String },
    SetStartup { name: Option<String> },
    CloseAll,
}

fn open_panels(app: &tauri::AppHandle) -> Vec<(&'static str, WebviewWindow)> {
    PANELS
        .iter()
        .filter_map(|(id, _, _)| Some((*id, app.get_webview_window(&format!("world-{id}"))?)))
        .collect()
}

fn capture(app: &tauri::AppHandle, name: String) -> Result<Stored, String> {
    let mut panels = std::collections::BTreeMap::new();
    for (id, window) in open_panels(app) {
        let saved = state::read(&state_path(app, id)?);
        panels.insert(
            id.to_owned(),
            WindowState {
                bounds: bounds(&window).or(saved.bounds),
                pinned: window
                    .is_always_on_top()
                    .map_err(|error| error.to_string())?,
            },
        );
    }
    Ok(Stored { name, panels })
}

fn apply(app: &tauri::AppHandle, workspace: &Stored) -> Result<(), String> {
    let live = open_panels(app);
    let extra = workspaces::extra_panels(live.iter().map(|(id, _)| *id), workspace);
    // Open or update the wanted windows first. A failed native create should not
    // cause unrelated windows in the current layout to be closed.
    for panel in PANELS {
        if let Some(&state) = workspace.panels.get(panel.0) {
            open_panel(app, panel, Some(state), true)?;
        }
    }
    for (id, window) in live {
        if extra.contains(id) {
            window.destroy().map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

#[tauri::command]
pub(crate) async fn world_workspaces(
    parent: WebviewWindow,
    request: WorkspaceRequest,
) -> Result<Workspaces, String> {
    if parent.label() != "main" {
        return Err("Gère les espaces de Monde depuis la fenêtre principale.".into());
    }
    if !matches!(request, WorkspaceRequest::List) {
        INTERACTION_STARTED.store(true, Ordering::Release);
    }
    let app = parent.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _opening = OPENING.lock().map_err(|error| error.to_string())?;
        let path = workspace_path(&app)?;
        match request {
            WorkspaceRequest::List => Workspaces::read(&path),
            WorkspaceRequest::Capture { name } => {
                let name =
                    workspaces::valid_name(&name).ok_or("Saisis un nom de 1 à 60 caractères.")?;
                let entry = capture(&app, name.to_owned())?;
                let _guard = state::lock(&path).map_err(|error| error.to_string())?;
                let mut saved = Workspaces::read(&path)?;
                saved.save(entry)?;
                state::write(&path, &saved).map_err(|error| error.to_string())?;
                Ok(saved)
            }
            WorkspaceRequest::Apply { name } => {
                let saved = Workspaces::read(&path)?;
                apply(&app, saved.get(&name)?)?;
                Ok(saved)
            }
            WorkspaceRequest::Remove { name } => {
                let _guard = state::lock(&path).map_err(|error| error.to_string())?;
                let mut saved = Workspaces::read(&path)?;
                saved.remove(&name)?;
                state::write(&path, &saved).map_err(|error| error.to_string())?;
                Ok(saved)
            }
            WorkspaceRequest::SetStartup { name } => {
                let _guard = state::lock(&path).map_err(|error| error.to_string())?;
                let mut saved = Workspaces::read(&path)?;
                saved.set_startup(name)?;
                state::write(&path, &saved).map_err(|error| error.to_string())?;
                Ok(saved)
            }
            WorkspaceRequest::CloseAll => {
                apply(&app, &Stored::default())?;
                Workspaces::read(&path)
            }
        }
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub(crate) async fn world_window_pin(
    window: WebviewWindow,
    pinned: Option<bool>,
) -> Result<bool, String> {
    let (id, _, _) = panel_for_label(window.label())
        .ok_or("Ce réglage est réservé aux panneaux Monde détachés.")?;
    tauri::async_runtime::spawn_blocking(move || {
        let _opening = OPENING.lock().map_err(|error| error.to_string())?;
        let Some(pinned) = pinned else {
            return window.is_always_on_top().map_err(|error| error.to_string());
        };
        let path = state_path(window.app_handle(), id)?;
        let previous = window
            .is_always_on_top()
            .map_err(|error| error.to_string())?;
        window
            .set_always_on_top(pinned)
            .map_err(|error| error.to_string())?;
        if let Err(error) = state::patch(&path, |state| state.pinned = pinned) {
            let _ = window.set_always_on_top(previous);
            return Err(error.to_string());
        }
        Ok(pinned)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[derive(Clone, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum WorldLink {
    Sources,
    Equipment,
}

#[derive(Clone, serde::Deserialize, serde::Serialize)]
pub(crate) struct WorldLinkItem {
    id: String,
    name: String,
    bounty: Option<BountyLinkContext>,
}

#[derive(Clone, serde::Deserialize, serde::Serialize)]
struct BountyLinkContext {
    syndicate: String,
    job: String,
    levels: Option<Vec<u32>>,
    stage: Option<String>,
    rotation: Option<String>,
    chance: Option<f64>,
    rarity: Option<String>,
}

#[tauri::command]
pub(crate) async fn world_open_link(
    window: WebviewWindow,
    destination: WorldLink,
    item: WorldLinkItem,
) -> Result<(), String> {
    let panel = window.label();
    let permitted = matches!(
        (panel, &destination),
        ("world-overview", _) | ("world-baro", WorldLink::Sources) | ("world-tracker", WorldLink::Equipment)
    );
    if !permitted
        || !item.id.starts_with("/Lotus/")
        || item.id.len() > 512
        || item.name.trim().is_empty()
        || item.name.len() > 480
    {
        return Err("Lien Monde indisponible.".into());
    }
    let main = window
        .app_handle()
        .get_webview_window("main")
        .ok_or("La fenêtre principale a été fermée.")?;
    main.unminimize().map_err(|error| error.to_string())?;
    main.show().map_err(|error| error.to_string())?;
    main.set_focus().map_err(|error| error.to_string())?;
    main.emit_to("main", "world-open-link", (destination, item))
        .map_err(|error| error.to_string())
}

pub(crate) fn close_world_windows(app: &tauri::AppHandle) {
    for (label, window) in app.webview_windows() {
        if label.starts_with("world-") {
            let _ = window.destroy();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detached_permissions_only_cover_the_matching_panel() {
        assert!(allowed("main", "export_inventory"));
        assert!(allowed("main", "world_workspaces"));
        assert!(!allowed("world-baro", "world_workspaces"));
        assert!(!allowed("main", "world_window_pin"));
        assert!(allowed("world-tracker", "world_window_pin"));
        assert!(allowed("world-arbitrations", "world_window_pin"));
        assert!(!allowed("world-unknown", "world_window_pin"));
        assert!(allowed("world-tracker", "world_tracker_evidence"));
        assert!(allowed("world-arbitrations", "arbitration_reminders"));
        assert!(!allowed("world-tracker", "arbitration_reminders"));
        assert!(!allowed("world-fissures", "nightwave_tracker"));
        assert!(!allowed("world-fissures", "configure_world_alerts"));
        assert!(allowed("world-fissure-alerts", "world_window_pin"));
        assert!(!allowed("world-fissure-alerts", "configure_world_alerts"));
        assert!(!allowed("world-fissure-alerts", "world_snapshot"));
        assert!(!allowed("world-fissure-alerts", "export_inventory"));
        assert!(allowed("world-invasions", "world_snapshot"));
        assert!(!allowed("world-invasions", "arbitration_reminders"));
        assert!(!allowed("world-fissures", "export_inventory"));
        assert!(!allowed("world-baro", "open_world_window"));
        assert!(!allowed("world-unknown", "world_snapshot"));
        assert!(allowed("world-overview", "nightwave_offerings"));
        assert!(allowed("world-overview", "arbitration_schedule"));
        assert!(allowed("world-overview", "world_tracker_evidence"));
        assert!(!allowed("world-overview", "open_world_window"));
        assert!(!allowed("world-overview", "export_inventory"));
        assert!(!allowed("world-overview", "configure_world_alerts"));
        assert!(allowed("world-overview", "world_open_link"));
        assert!(allowed("world-baro", "world_open_link"));
        assert!(allowed("world-baro", "world_item_detail"));
        assert!(allowed("world-overview", "world_relic_detail"));
        assert!(!allowed("world-fissures", "world_item_detail"));
        assert!(allowed("world-tracker", "world_open_link"));
        assert!(!allowed("world-arbitrations", "world_open_link"));
        assert!(!allowed("main", "world_open_link"));
    }
}
