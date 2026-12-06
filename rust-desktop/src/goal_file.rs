use crate::recipes::{parse_recipe_export, Counts, RecipeBook};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

const LIMIT: u64 = 256 * 1024;

pub fn default_path() -> Option<PathBuf> {
    #[cfg(windows)]
    let config = PathBuf::from(std::env::var_os("APPDATA")?);
    #[cfg(not(windows))]
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
    Some(config.join("WFHelper Rust/fabrications.json"))
}

pub fn catalog_path() -> Option<PathBuf> {
    let path = default_path()?.with_file_name("catalogue-recettes.txt");
    let mut buffer = String::new();
    File::open(path)
        .ok()?
        .take(128 * 1024)
        .read_to_string(&mut buffer)
        .ok()?;
    (!buffer.is_empty()).then(|| PathBuf::from(buffer))
}

pub fn remember_catalog(catalog: &Path) -> Result<(), String> {
    let path = default_path()
        .ok_or("Dossier d’objectifs indisponible")?
        .with_file_name("catalogue-recettes.txt");
    let parent = path.parent().ok_or("Dossier d’objectifs indisponible")?;
    let text = catalog
        .to_str()
        .ok_or("Le chemin du catalogue ne peut pas être enregistré")?;
    fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    write_atomic(&path, parent, text.as_bytes())
}

pub fn recipe_cache_path() -> Option<PathBuf> {
    Some(default_path()?.with_file_name("catalogue-recettes-tauri.json"))
}

pub const RECIPE_LIMIT: u64 = 8 * 1024 * 1024;

fn parse_recipe_catalog(buffer: &[u8]) -> Result<RecipeBook, String> {
    if buffer.len() as u64 > RECIPE_LIMIT {
        return Err("Catalogue de recettes supérieur à 8 Mio".into());
    }
    let value = serde_json::from_slice(buffer).map_err(|error| error.to_string())?;
    let book = parse_recipe_export(&value)?;
    if book.is_empty() {
        return Err("Le catalogue ne contient aucune recette.".into());
    }
    Ok(book)
}

pub fn read_recipe_cache(path: &Path) -> Result<Option<RecipeBook>, String> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.to_string()),
    };
    let mut buffer = Vec::new();
    file.take(RECIPE_LIMIT + 1)
        .read_to_end(&mut buffer)
        .map_err(|error| error.to_string())?;
    parse_recipe_catalog(&buffer).map(Some)
}

pub fn persist_recipe_cache(path: &Path, buffer: &[u8]) -> Result<RecipeBook, String> {
    let book = parse_recipe_catalog(buffer)?;
    let parent = path.parent().ok_or("Dossier du catalogue indisponible")?;
    fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    write_atomic(path, parent, buffer)?;
    Ok(book)
}

pub fn load(path: &Path) -> Result<Counts, String> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Counts::new()),
        Err(error) => return Err(error.to_string()),
    };
    let mut buffer = Vec::new();
    file.take(LIMIT + 1)
        .read_to_end(&mut buffer)
        .map_err(|error| error.to_string())?;
    if buffer.len() as u64 > LIMIT {
        return Err("Fichier d’objectifs trop volumineux".into());
    }
    let goals: Counts = serde_json::from_slice(&buffer).map_err(|error| error.to_string())?;
    if goals
        .iter()
        .any(|(id, count)| id.trim().is_empty() || *count == 0)
    {
        return Err("Objectif de fabrication invalide".into());
    }
    Ok(goals)
}

pub fn replace(path: &Path, expected: &Counts, goals: &Counts) -> Result<(), String> {
    let parent = path.parent().ok_or("Dossier d’objectifs indisponible")?;
    let buffer = serde_json::to_vec_pretty(goals).map_err(|error| error.to_string())?;
    if buffer.len() as u64 > LIMIT {
        return Err("Trop d’objectifs enregistrés".into());
    }
    fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    let lock = parent.join(".fabrications.lock");
    let guard = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&lock)
        .map_err(|error| format!("Écriture des objectifs indisponible : {error}"))?;
    let result = if load(path).as_ref() == Ok(expected) {
        write_atomic(path, parent, &buffer)
    } else {
        Err("Le fichier des objectifs a changé. Rouvre WFHelper Rust.".into())
    };
    drop(guard);
    let _ = fs::remove_file(lock);
    result
}

fn write_atomic(path: &Path, parent: &Path, buffer: &[u8]) -> Result<(), String> {
    let unique = UNIX_EPOCH.elapsed().unwrap_or_default().as_nanos();
    let staged = parent.join(format!(".fabrications-{}-{unique}.tmp", std::process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&staged)
        .map_err(|error| error.to_string())?;
    let written = file.write_all(buffer).and_then(|_| file.sync_all());
    drop(file);
    let result = written.and_then(|_| fs::rename(&staged, path));
    if result.is_err() {
        let _ = fs::remove_file(staged);
    }
    result.map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persists_and_replaces_the_complete_set() {
        let unique = UNIX_EPOCH.elapsed().unwrap().as_nanos();
        let dir =
            std::env::temp_dir().join(format!("wfhelper-goals-{}-{unique}", std::process::id()));
        let path = dir.join("fabrications.json");
        assert!(load(&path).unwrap().is_empty());
        let initial = Counts::from([("/Test/A".into(), 1), ("/Test/B".into(), 4)]);
        replace(&path, &Counts::new(), &initial).unwrap();
        let expected = Counts::from([("/Test/A".into(), 2)]);
        replace(&path, &initial, &expected).unwrap();
        assert!(replace(&path, &initial, &Counts::new()).is_err());
        assert_eq!(load(&path).unwrap(), expected);
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn reopens_a_valid_catalog_and_preserves_it_after_an_invalid_replacement() {
        let unique = UNIX_EPOCH.elapsed().unwrap().as_nanos();
        let dir =
            std::env::temp_dir().join(format!("wfhelper-recipes-{}-{unique}", std::process::id()));
        let path = dir.join("catalogue-recettes.json");
        let first = br#"{"/Bp":{"resultType":"/Item","ingredients":[],"buildPrice":24000}}"#;
        let second = br#"{"ExportRecipes":[{"uniqueName":"/OtherBp","resultType":"/Other","ingredients":[],"buildTime":3600}]}"#;

        assert!(read_recipe_cache(&path).unwrap().is_none());
        assert_eq!(
            persist_recipe_cache(&path, first).unwrap()["/Bp"].credits,
            24_000
        );
        assert!(persist_recipe_cache(&path, b"{").is_err());
        assert!(persist_recipe_cache(&path, b"{}").is_err());
        assert_eq!(
            read_recipe_cache(&path).unwrap().unwrap()["/Bp"].credits,
            24_000
        );
        persist_recipe_cache(&path, second).unwrap();

        let loaded = read_recipe_cache(&path).unwrap().unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded["/OtherBp"].duration_seconds, Some(3600));
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
