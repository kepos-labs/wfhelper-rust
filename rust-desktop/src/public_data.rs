use std::{
    io::Read,
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Command, Stdio},
};

pub fn fetch(url: &str, limit: u64) -> Result<Vec<u8>, String> {
    let curl = PathBuf::from(std::env::var_os("SystemRoot").ok_or("Dossier Windows introuvable")?)
        .join("System32")
        .join("curl.exe");
    let mut child = Command::new(curl)
        .args([
            "--disable",
            "--fail",
            "--silent",
            "--max-time",
            "22",
            "--max-filesize",
        ])
        .arg(limit.to_string())
        .arg("--url")
        .arg(url)
        .creation_flags(0x0800_0000)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| error.to_string())?;
    let mut bytes = Vec::new();
    let read = child
        .stdout
        .take()
        .ok_or("Réception indisponible")?
        .take(limit + 1)
        .read_to_end(&mut bytes);
    if read.is_err() || bytes.len() as u64 > limit {
        let _ = child.kill();
        let _ = child.wait();
        return Err("Réponse publique illisible ou trop volumineuse".into());
    }
    if !child.wait().map_err(|error| error.to_string())?.success() {
        return Err("Le service public est indisponible".into());
    }
    Ok(bytes)
}
