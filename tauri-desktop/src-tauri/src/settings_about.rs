fn public_url(key: &str) -> Option<&'static str> {
    match key {
        "project" => Some("https://github.com/kepos-labs/wfhelper-rust"),
        "upstream" => Some("https://github.com/WFHelper/WFHelper/releases/tag/v2.1.1"),
        "items" => Some("https://github.com/WFCD/warframe-items"),
        "drops" => Some("https://github.com/WFCD/warframe-drop-data"),
        "world" => Some("https://github.com/WFCD/warframe-worldstate-data"),
        "browse" => Some("https://browse.wf/"),
        "market" => Some("https://docs.warframe.market/docs/intro/"),
        "helper" => Some("https://github.com/Sainan/warframe-api-helper/releases"),
        _ => None,
    }
}

#[tauri::command]
pub(crate) fn about_versions(app: tauri::AppHandle) -> Versions {
    Versions {
        backend: env!("CARGO_PKG_VERSION"),
        application: app.package_info().version.to_string(),
        tauri: tauri::VERSION,
    }
}

#[derive(serde::Serialize)]
pub(crate) struct Versions {
    backend: &'static str,
    application: String,
    tauri: &'static str,
}

#[tauri::command]
pub(crate) async fn about_open_link(key: String) -> Result<(), String> {
    let url = public_url(&key).ok_or("Lien de référence inconnu.")?;
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "windows")]
        let mut command = {
            let mut command = std::process::Command::new("rundll32.exe");
            command.arg("url.dll,FileProtocolHandler");
            command
        };
        #[cfg(target_os = "macos")]
        let mut command = std::process::Command::new("open");
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        let mut command = std::process::Command::new("xdg-open");

        command
            .arg(url)
            .spawn()
            .map(|_| ())
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(test)]
mod tests {
    use super::public_url;

    #[test]
    fn opens_only_named_public_references() {
        let urls: Vec<_> = [
            "project", "upstream", "items", "drops", "world", "browse", "market",
        ]
        .into_iter()
        .map(|key| public_url(key).unwrap())
        .collect();
        assert!(urls.iter().all(|url| url.starts_with("https://")));
        assert!(public_url("https://other.example").is_none());
        assert!(public_url("project?other=1").is_none());
    }
}
