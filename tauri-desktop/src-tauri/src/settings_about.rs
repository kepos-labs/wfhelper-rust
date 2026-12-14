const RELEASES_PAGE: &str = "https://github.com/kepos-labs/wfhelper-rust/releases";
const RELEASES_API: &str =
    "https://api.github.com/repos/kepos-labs/wfhelper-rust/releases?per_page=30";
const RELEASES_MAX_BYTES: u64 = 1024 * 1024;

fn public_url(key: &str) -> Option<&'static str> {
    match key {
        "project" => Some("https://github.com/kepos-labs/wfhelper-rust"),
        "feedback" => Some("https://github.com/kepos-labs/wfhelper-rust/issues"),
        "discord" => Some("https://discord.gg/7Gm3UvUSww"),
        "patreon" => Some("https://www.patreon.com/WFHelper"),
        "releases" => Some(RELEASES_PAGE),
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

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
enum UpdateStatus {
    Available,
    Current,
    NoCompatibleRelease,
    UnsupportedPlatform,
}

#[derive(serde::Serialize)]
struct Release {
    version: String,
    prerelease: bool,
}

#[derive(serde::Serialize)]
pub(crate) struct UpdateCheck {
    installed: String,
    status: UpdateStatus,
    release: Option<Release>,
}

#[derive(serde::Deserialize)]
struct GithubRelease {
    tag_name: String,
    html_url: String,
    draft: bool,
    prerelease: bool,
    published_at: Option<String>,
    assets: Vec<GithubAsset>,
}

#[derive(serde::Deserialize)]
struct GithubAsset {
    name: String,
    state: String,
    size: u64,
}

#[derive(Clone, Copy)]
enum Package {
    Windows,
    Debian,
    AppImage,
}

impl Package {
    fn installed() -> Option<Self> {
        if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
            Some(Self::Windows)
        } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            Some(
                if std::env::var_os("APPIMAGE").is_some_and(|path| !path.is_empty()) {
                    Self::AppImage
                } else {
                    Self::Debian
                },
            )
        } else {
            None
        }
    }

    fn asset_name(self, version: &str) -> String {
        let suffix = match self {
            Self::Windows => "windows-x64-setup.exe",
            Self::Debian => "linux-amd64.deb",
            Self::AppImage => "linux-amd64.AppImage",
        };
        format!("WFHelper-Rust-{version}-{suffix}")
    }
}

fn release_version(version: &str) -> Option<[u64; 3]> {
    let mut parts = version.split('.');
    let mut result = [0; 3];
    for number in &mut result {
        let part = parts.next()?;
        if (part.len() > 1 && part.starts_with('0')) || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        *number = part.parse().ok()?;
    }
    parts.next().is_none().then_some(result)
}

fn classify_releases_for_package(
    bytes: &[u8],
    installed: String,
    current: [u64; 3],
    package: Package,
) -> Result<UpdateCheck, String> {
    let releases: Vec<GithubRelease> =
        serde_json::from_slice(bytes).map_err(|_| "La liste des versions GitHub est illisible.")?;
    let newest = releases
        .into_iter()
        .filter_map(|release| {
            let version = release.tag_name.strip_prefix("rust-v")?;
            let number = release_version(version)?;
            if release.draft
                || !release
                    .published_at
                    .as_ref()
                    .is_some_and(|date| !date.is_empty())
                || release.html_url != format!("{RELEASES_PAGE}/tag/{}", release.tag_name)
            {
                return None;
            }
            let filename = package.asset_name(version);
            release
                .assets
                .iter()
                .any(|asset| asset.name == filename && asset.state == "uploaded" && asset.size > 0)
                .then(|| {
                    (
                        number,
                        Release {
                            version: version.into(),
                            prerelease: release.prerelease,
                        },
                    )
                })
        })
        .max_by_key(|(version, _)| *version);

    let status = match &newest {
        Some((version, _)) if *version > current => UpdateStatus::Available,
        Some(_) => UpdateStatus::Current,
        None => UpdateStatus::NoCompatibleRelease,
    };
    Ok(UpdateCheck {
        installed,
        status,
        release: newest.map(|(_, release)| release),
    })
}

#[tauri::command]
pub(crate) async fn about_check_update(app: tauri::AppHandle) -> Result<UpdateCheck, String> {
    let version = &app.package_info().version;
    let installed = version.to_string();
    let Some(package) = Package::installed() else {
        return Ok(UpdateCheck {
            installed,
            status: UpdateStatus::UnsupportedPlatform,
            release: None,
        });
    };
    let current = [version.major, version.minor, version.patch];
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = crate::fetch_bytes(RELEASES_API, RELEASES_MAX_BYTES)
            .map_err(|error| format!("Impossible de consulter les versions GitHub · {error}"))?;
        classify_releases_for_package(&bytes, installed, current, package)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub(crate) async fn about_open_link(key: String) -> Result<(), String> {
    let url = public_url(&key).ok_or("Lien de référence inconnu.")?;
    open_in_browser(url.to_owned()).await
}

#[tauri::command]
pub(crate) async fn about_open_release(version: String) -> Result<(), String> {
    release_version(&version).ok_or("Version de publication invalide.")?;
    open_in_browser(format!("{RELEASES_PAGE}/tag/rust-v{version}")).await
}

pub(crate) async fn open_in_browser(url: String) -> Result<(), String> {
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
    use super::*;

    #[test]
    fn community_keys_only_resolve_to_the_fixed_public_destinations() {
        assert_eq!(
            public_url("feedback"),
            Some("https://github.com/kepos-labs/wfhelper-rust/issues")
        );
        assert_eq!(public_url("discord"), Some("https://discord.gg/7Gm3UvUSww"));
        assert_eq!(
            public_url("patreon"),
            Some("https://www.patreon.com/WFHelper")
        );
        assert_eq!(public_url("https://discord.gg/7Gm3UvUSww"), None);
        assert_eq!(public_url("feedback?url=https://example.com"), None);
    }

    fn classify_releases(
        bytes: &[u8],
        installed: String,
        current: [u64; 3],
    ) -> Result<UpdateCheck, String> {
        classify_releases_for_package(bytes, installed, current, Package::Windows)
    }

    #[test]
    fn linux_update_checks_only_consider_the_requested_package_format() {
        let body = serde_json::to_vec(&[
            release(
                "rust-v1.0.0",
                "WFHelper-Rust-1.0.0-linux-amd64.deb",
                false,
                false,
            ),
            release(
                "rust-v1.1.0",
                "WFHelper-Rust-1.1.0-linux-amd64.AppImage",
                false,
                true,
            ),
            release(
                "rust-v2.0.0",
                "WFHelper-Rust-2.0.0-windows-x64-setup.exe",
                false,
                false,
            ),
        ])
        .unwrap();
        let check = |package| {
            serde_json::to_value(
                classify_releases_for_package(&body, "0.9.9".into(), [0, 9, 9], package).unwrap(),
            )
            .unwrap()
        };
        assert_eq!(check(Package::Debian)["release"]["version"], "1.0.0");
        assert_eq!(check(Package::AppImage)["release"]["version"], "1.1.0");
        assert_eq!(check(Package::Windows)["release"]["version"], "2.0.0");
    }

    fn release(tag: &str, filename: &str, draft: bool, prerelease: bool) -> serde_json::Value {
        serde_json::json!({
            "tag_name": tag,
            "html_url": format!("https://github.com/kepos-labs/wfhelper-rust/releases/tag/{tag}"),
            "draft": draft,
            "prerelease": prerelease,
            "published_at": "2026-12-06T08:52:29Z",
            "assets": [{ "name": filename, "state": "uploaded", "size": 6023394 }]
        })
    }

    #[test]
    fn update_check_orders_compatible_releases_numerically_and_keeps_previews() {
        let body = serde_json::to_vec(&[
            release(
                "rust-v0.9.9",
                "WFHelper-Rust-0.9.9-windows-x64-setup.exe",
                false,
                false,
            ),
            release(
                "rust-v0.99.0",
                "WFHelper-Rust-0.99.0-windows-arm64-setup.exe",
                false,
                false,
            ),
            release(
                "v99.0.0",
                "WFHelper-Rust-99.0.0-windows-x64-setup.exe",
                false,
                false,
            ),
            release(
                "rust-v0.10.0",
                "WFHelper-Rust-0.10.0-windows-x64-setup.exe",
                false,
                true,
            ),
            release(
                "rust-v99.0.0",
                "WFHelper-Rust-99.0.0-windows-x64-setup.exe",
                true,
                false,
            ),
        ])
        .unwrap();
        let result = classify_releases(&body, "0.9.9".into(), [0, 9, 9]).unwrap();
        assert_eq!(
            serde_json::to_value(result).unwrap(),
            serde_json::json!({
                "installed": "0.9.9",
                "status": "available",
                "release": { "version": "0.10.0", "prerelease": true }
            })
        );
        let result = classify_releases(&body, "0.10.0".into(), [0, 10, 0]).unwrap();
        assert_eq!(serde_json::to_value(result).unwrap()["status"], "current");
    }

    #[test]
    fn missing_compatible_release_and_invalid_feed_have_different_outcomes() {
        let mut unpublished = release(
            "rust-v1.2.3",
            "WFHelper-Rust-1.2.3-windows-x64-setup.exe",
            false,
            false,
        );
        unpublished["published_at"] = serde_json::Value::Null;
        let mut foreign = release(
            "rust-v3.2.1",
            "WFHelper-Rust-3.2.1-windows-x64-setup.exe",
            false,
            false,
        );
        foreign["html_url"] = "https://github.com/someone/other/releases/tag/rust-v3.2.1".into();
        let body = serde_json::to_vec(&[
            unpublished,
            foreign,
            release(
                "rust-v2.0.0",
                "WFHelper-Rust-1.9.0-windows-x64-setup.exe",
                false,
                false,
            ),
            release(
                "rust-v2.0.0-extra",
                "WFHelper-Rust-2.0.0-extra-windows-x64-setup.exe",
                false,
                false,
            ),
        ])
        .unwrap();
        let result = classify_releases(&body, "0.1.0".into(), [0, 1, 0]).unwrap();
        assert_eq!(
            serde_json::to_value(result).unwrap(),
            serde_json::json!({
                "installed": "0.1.0", "status": "noCompatibleRelease", "release": null
            })
        );
        assert!(classify_releases(
            br#"{"message":"API rate limit exceeded"}"#,
            "0.1.0".into(),
            [0, 1, 0]
        )
        .is_err());
    }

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
        assert_eq!(
            public_url("releases"),
            Some("https://github.com/kepos-labs/wfhelper-rust/releases")
        );
    }
}
