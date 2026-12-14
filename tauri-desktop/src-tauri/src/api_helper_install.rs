use serde::Serialize;

#[derive(Serialize)]
pub(crate) struct InstallStatus {
    available: bool,
    installed: bool,
    version: Option<&'static str>,
}

#[cfg(any(windows, test))]
mod files {
    use sha2::{Digest, Sha256};
    use std::{
        fs::{self, File},
        io::{self, Read, Write},
        path::{Path, PathBuf},
    };

    pub(super) const VERSION: &str = "1.1.2";
    pub(super) const EXE: &str = "warframe-api-helper.exe";
    pub(super) const SIZE: usize = 912_896;
    // https://github.com/Sainan/warframe-api-helper/releases/tag/1.1.2
    pub(super) const SHA256: [u8; 32] = [
        0x54, 0x98, 0x14, 0xf2, 0xa1, 0x3f, 0x6f, 0x07, 0x54, 0xfd, 0xf2, 0x5a, 0x86, 0x11, 0xba,
        0x05, 0xa8, 0x97, 0xce, 0x45, 0xb6, 0x68, 0x02, 0xc6, 0x41, 0xa9, 0x98, 0x2a, 0xe9, 0x9e,
        0x28, 0xfc,
    ];

    pub(super) fn directory(roaming: &Path) -> PathBuf {
        roaming.join("lab.kepos.wfhelper").join("api-helper")
    }

    pub(crate) fn preferred_snapshot(roaming: &Path) -> PathBuf {
        let legacy = roaming.join("WFHelper/api-helper/inventory.json");
        let managed = directory(roaming).join("inventory.json");
        let modified = |path: &Path| {
            let metadata = fs::symlink_metadata(path).ok()?;
            if !metadata.is_file() {
                return None;
            }
            metadata.modified().ok()
        };
        if modified(&managed).is_some_and(|managed_time| {
            modified(&legacy).is_none_or(|legacy_time| managed_time >= legacy_time)
        }) {
            managed
        } else {
            legacy
        }
    }

    fn matches_pin(bytes: &[u8], size: usize, digest: &[u8; 32]) -> bool {
        bytes.len() == size
            && bytes.starts_with(b"MZ")
            && Sha256::digest(bytes).as_slice() == digest
    }

    pub(super) fn is_installed(path: &Path, size: usize, digest: &[u8; 32]) -> bool {
        let Ok(metadata) = fs::symlink_metadata(path) else {
            return false;
        };
        if !metadata.is_file() || metadata.len() != size as u64 {
            return false;
        }
        let mut bytes = Vec::with_capacity(size);
        File::open(path)
            .and_then(|file| file.take(size as u64 + 1).read_to_end(&mut bytes))
            .is_ok()
            && matches_pin(&bytes, size, digest)
    }

    #[derive(Debug, PartialEq, Eq)]
    pub(super) enum InstallError {
        DownloadFailed,
        InvalidDownload,
        PathOccupied,
        WriteFailed,
    }

    pub(super) fn install(
        directory: &Path,
        size: usize,
        digest: &[u8; 32],
        fetch: impl FnOnce() -> Result<Vec<u8>, InstallError>,
    ) -> Result<(), InstallError> {
        let executable = directory.join(EXE);
        if is_installed(&executable, size, digest) {
            return Ok(());
        }
        match fs::symlink_metadata(&executable) {
            Ok(_) => return Err(InstallError::PathOccupied),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(_) => return Err(InstallError::WriteFailed),
        }
        let bytes = fetch()?;
        if !matches_pin(&bytes, size, digest) {
            return Err(InstallError::InvalidDownload);
        }
        fs::create_dir_all(directory).map_err(|_| InstallError::WriteFailed)?;
        let mut temporary =
            tempfile::NamedTempFile::new_in(directory).map_err(|_| InstallError::WriteFailed)?;
        temporary
            .write_all(&bytes)
            .map_err(|_| InstallError::WriteFailed)?;
        temporary
            .as_file()
            .sync_all()
            .map_err(|_| InstallError::WriteFailed)?;
        match temporary.persist_noclobber(&executable) {
            Ok(_) => Ok(()),
            Err(_) if is_installed(&executable, size, digest) => Ok(()),
            Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => {
                Err(InstallError::PathOccupied)
            }
            Err(_) => Err(InstallError::WriteFailed),
        }
    }
}

#[cfg(windows)]
pub(crate) use files::preferred_snapshot;

#[cfg(windows)]
mod windows {
    use super::{files, InstallStatus};
    use std::{
        path::{Path, PathBuf},
        sync::Mutex,
    };

    const RELEASE_URL: &str = "https://github.com/Sainan/warframe-api-helper/releases/download/1.1.2/warframe-api-helper.exe";
    static INSTALL: Mutex<()> = Mutex::new(());

    pub(super) fn directory() -> Result<PathBuf, String> {
        std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .map(|path| files::directory(&path))
            .ok_or_else(|| "Dossier d’installation du helper indisponible.".into())
    }

    pub(super) fn status() -> InstallStatus {
        let supported = cfg!(target_arch = "x86_64");
        InstallStatus {
            available: supported,
            installed: supported
                && directory().is_ok_and(|directory| {
                    files::is_installed(&directory.join(files::EXE), files::SIZE, &files::SHA256)
                }),
            version: supported.then_some(files::VERSION),
        }
    }

    pub(super) fn install() -> Result<InstallStatus, String> {
        if !cfg!(target_arch = "x86_64") {
            return Err(super::unsupported());
        }
        let _guard = INSTALL
            .lock()
            .map_err(|_| "Installation du helper indisponible.")?;
        let directory = directory()?;
        install_in(&directory).map(|()| status())
    }

    pub(super) fn install_in(directory: &Path) -> Result<(), String> {
        files::install(directory, files::SIZE, &files::SHA256, || {
            crate::fetch_bytes(RELEASE_URL, files::SIZE as u64)
                .map_err(|_| files::InstallError::DownloadFailed)
        })
        .map_err(|error| {
            match error {
                files::InstallError::DownloadFailed => {
                    "Téléchargement depuis GitHub impossible. Réessaie dans un instant."
                }
                files::InstallError::InvalidDownload => {
                    "Le fichier téléchargé ne correspond pas à la version vérifiée du helper."
                }
                files::InstallError::PathOccupied => {
                    "Un autre exécutable existe déjà dans le dossier du helper. Il a été conservé."
                }
                files::InstallError::WriteFailed => {
                    "Écriture du helper impossible dans le dossier de l’application."
                }
            }
            .into()
        })
    }
}

fn unsupported() -> String {
    "Le téléchargement intégré du helper est disponible sous Windows x64.".into()
}

#[tauri::command]
pub(crate) async fn api_helper_install_status() -> Result<InstallStatus, String> {
    #[cfg(windows)]
    return tauri::async_runtime::spawn_blocking(windows::status)
        .await
        .map_err(|error| error.to_string());
    #[cfg(not(windows))]
    Ok(InstallStatus {
        available: false,
        installed: false,
        version: None,
    })
}

#[tauri::command]
pub(crate) async fn install_api_helper(app: tauri::AppHandle) -> Result<InstallStatus, String> {
    #[cfg(windows)]
    return tauri::async_runtime::spawn_blocking(move || {
        let status = windows::install()?;
        crate::inventory_follow::reload(&app, true);
        Ok(status)
    })
    .await
    .map_err(|error| error.to_string())?;
    #[cfg(not(windows))]
    {
        let _ = app;
        Err(unsupported())
    }
}

#[tauri::command]
pub(crate) async fn open_api_helper_folder() -> Result<(), String> {
    #[cfg(windows)]
    return tauri::async_runtime::spawn_blocking(|| {
        let directory = windows::directory()?;
        if !directory.is_dir() {
            return Err("Dossier du helper introuvable.".into());
        }
        std::process::Command::new("explorer.exe")
            .arg(directory)
            .spawn()
            .map(|_| ())
            .map_err(|_| "Impossible d’ouvrir le dossier du helper.".into())
    })
    .await
    .map_err(|error| error.to_string())?;
    #[cfg(not(windows))]
    Err(unsupported())
}

#[cfg(test)]
mod tests {
    use super::files::*;
    use sha2::{Digest, Sha256};
    use std::fs;

    #[cfg(windows)]
    #[test]
    #[ignore = "downloads a pinned public release to an isolated temporary directory"]
    fn downloads_the_real_windows_asset_and_checks_its_digest_without_running_it() {
        let root = tempfile::tempdir().unwrap();
        let directory = directory(root.path());
        super::windows::install_in(&directory).unwrap();
        assert!(is_installed(&directory.join(EXE), SIZE, &SHA256));
        assert!(!directory.join("inventory.json").exists());
    }

    #[test]
    fn only_a_verified_download_creates_the_helper_and_existing_files_survive() {
        let root = tempfile::tempdir().unwrap();
        let directory = directory(root.path());
        let helper = directory.join(EXE);
        let bytes = b"MZ synthetic test executable, never run";
        let digest: [u8; 32] = Sha256::digest(bytes).into();
        assert_eq!(
            install(&directory, bytes.len(), &digest, || Ok(vec![
                0;
                bytes.len()
            ])),
            Err(InstallError::InvalidDownload)
        );
        assert!(!directory.exists());
        install(&directory, bytes.len(), &digest, || Ok(bytes.to_vec())).unwrap();
        assert!(is_installed(&helper, bytes.len(), &digest));
        install(&directory, bytes.len(), &digest, || {
            panic!("already installed")
        })
        .unwrap();
        assert!(!directory.join("inventory.json").exists());
        fs::write(directory.join("inventory.json"), b"{}").unwrap();
        assert_eq!(
            preferred_snapshot(root.path()),
            directory.join("inventory.json")
        );
        fs::write(&helper, b"other version").unwrap();
        assert_eq!(
            install(&directory, bytes.len(), &digest, || panic!(
                "existing helper"
            )),
            Err(InstallError::PathOccupied)
        );
        assert_eq!(fs::read(helper).unwrap(), b"other version");
        assert_eq!(fs::read(directory.join("inventory.json")).unwrap(), b"{}");
    }

    #[test]
    fn newest_helper_snapshot_wins_and_can_switch_back_without_reconfiguring() {
        use std::{
            fs::FileTimes,
            time::{Duration, SystemTime},
        };

        let root = tempfile::tempdir().unwrap();
        let legacy = root.path().join("WFHelper/api-helper/inventory.json");
        let managed = directory(root.path()).join("inventory.json");
        let update = |path: &std::path::Path, seconds| {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            let file = fs::File::create(path).unwrap();
            let modified = SystemTime::UNIX_EPOCH + Duration::from_secs(seconds);
            file.set_times(FileTimes::new().set_modified(modified))
                .unwrap();
        };
        let base = 1_700_000_000;

        assert_eq!(preferred_snapshot(root.path()), legacy);
        update(&managed, base);
        assert_eq!(preferred_snapshot(root.path()), managed);
        update(&legacy, base + 10);
        assert_eq!(preferred_snapshot(root.path()), legacy);
        update(&managed, base + 11);
        assert_eq!(preferred_snapshot(root.path()), managed);
    }
}
