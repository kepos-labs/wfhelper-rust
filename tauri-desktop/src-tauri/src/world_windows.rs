use std::sync::Mutex;
use tauri::{ipc::Invoke, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

const PANELS: &[(&str, &str, &[&str])] = &[
    ("cycles", "Cycles planétaires", &["world_snapshot"]),
    ("fissures", "Fissures", &["world_snapshot"]),
    ("activities", "Activités", &["world_snapshot"]),
    ("invasions", "Invasions", &["world_snapshot"]),
    ("baro", "Baro Ki’Teer", &["world_snapshot", "baro_catalog"]),
    (
        "tracker",
        "Quotidien / Hebdo",
        &[
            "world_snapshot",
            "world_tracker_evidence",
            "nightwave_tracker",
            "adversary_vendor_snapshot",
            "wiki_open_page",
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
        return true;
    }
    label.strip_prefix("world-").is_some_and(|id| {
        PANELS
            .iter()
            .any(|(panel, _, commands)| *panel == id && commands.contains(&command))
    })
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

#[tauri::command]
pub(crate) async fn open_world_window(parent: WebviewWindow, panel: String) -> Result<(), String> {
    static OPENING: Mutex<()> = Mutex::new(());
    if parent.label() != "main" {
        return Err("Ouvre ce panneau depuis la fenêtre principale.".into());
    }
    let (id, title, _) = PANELS
        .iter()
        .find(|(id, _, _)| *id == panel)
        .ok_or("Ce panneau Monde ne peut pas être détaché.")?;
    let app = parent.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _opening = OPENING.lock().map_err(|error| error.to_string())?;
        let label = format!("world-{id}");
        if let Some(window) = app.get_webview_window(&label) {
            window.unminimize().map_err(|error| error.to_string())?;
            return window.set_focus().map_err(|error| error.to_string());
        }
        let center = WebviewWindowBuilder::new(
            &app,
            label,
            WebviewUrl::App(format!("index.html?world-panel={id}").into()),
        )
        .title(format!("WFHelper Rust · {title}"))
        .inner_size(900., 650.)
        .min_inner_size(520., 360.)
        .center();
        center.build().map_err(|error| error.to_string())?;
        // A close racing an asynchronous creation must not orphan a window.
        if app.get_webview_window("main").is_none() {
            close_world_windows(&app);
        }
        Ok(())
    })
    .await
    .map_err(|error| error.to_string())?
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
        assert!(allowed("world-tracker", "world_tracker_evidence"));
        assert!(allowed("world-arbitrations", "arbitration_reminders"));
        assert!(!allowed("world-tracker", "arbitration_reminders"));
        assert!(!allowed("world-fissures", "nightwave_tracker"));
        assert!(!allowed("world-fissures", "notify_new_fissure"));
        assert!(!allowed("world-fissures", "configure_world_expirations"));
        assert!(allowed("world-invasions", "world_snapshot"));
        assert!(!allowed("world-invasions", "arbitration_reminders"));
        assert!(!allowed("world-fissures", "export_inventory"));
        assert!(!allowed("world-baro", "open_world_window"));
        assert!(!allowed("world-unknown", "world_snapshot"));
    }
}
