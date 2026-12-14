//! Signed cache stores the quoted ETag, manifest and original JSON atomically.
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::Path;
use std::time::Duration;
use wfhelper_rust::{recipes::parse_recipe_export, relics};

const URL: &str = "https://82.70.239.253/v1/catalog";
const CACHE: &str = "catalog-v1.cache";
const PREVIOUS: &str = "catalog-v1.previous";
const LIMIT: u64 = 80 * 1024 * 1024;
const TAG_LEN: usize = 2 + 64; // Quotes around a SHA-256 hex digest.
const LANGUAGES: [&str; 15] = [
    "en", "fr", "de", "es", "it", "ja", "ko", "pl", "pt", "ru", "tc", "th", "tr", "uk", "zh",
];
const PATTERN: &str = "/Lotus/Language/Items/BlueprintAndItem";

pub(crate) struct Catalog {
    pub(crate) data: Value,
    pub(crate) recipes: wfhelper_rust::recipes::RecipeBook,
    pub(crate) relics: relics::Catalog,
    pub(crate) equipment: Option<crate::equipment_catalog::Equipment>,
    /// Includes the quotes required by If-None-Match.
    pub(crate) etag: String,
}

struct Revision {
    generated_at: u64,
    generator: u64,
    pep: [u64; 3],
    wfcd: [u64; 3],
    counts: [usize; 4 + LANGUAGES.len() + 8],
}

impl Revision {
    fn accepts(&self, next: &Self) -> bool {
        next.generated_at > self.generated_at
            && next.generator >= self.generator
            && next.pep >= self.pep
            && next.wfcd >= self.wfcd
            && self
                .counts
                .iter()
                .zip(next.counts)
                .all(|(old, new)| new * 100 >= old * 95)
    }
}

fn version(value: &Value) -> Option<[u64; 3]> {
    let mut parts = value.as_str()?.split('.');
    let mut numbers = [0; 3];
    for number in &mut numbers {
        let part = parts.next()?;
        if !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        *number = part.parse().ok()?;
    }
    parts.next().is_none().then_some(numbers)
}

fn game_id(id: &str) -> bool {
    id.starts_with("/Lotus/") && id.len() > 7 && !id.chars().any(char::is_control)
}

fn named(row: &Value) -> bool {
    row["uniqueName"].as_str().is_some_and(game_id)
        && row["name"].as_str().is_some_and(|s| !s.trim().is_empty())
}

// Match backend/catalog-vps/catalog.py. The regular relic parser tolerates
// incomplete source rows, so also check that it accepted every published row.
fn validate(data: Value, tag: &str) -> Option<(Catalog, Revision)> {
    let items = data["items"].as_object()?;
    let recipes = data["recipes"].as_object()?;
    let relics = data["relics"].as_array()?;
    let components = data["components"].as_array()?;
    let languages = data["languages"].as_object()?;
    let mut revision = Revision {
        generated_at: data["generated_at"].as_u64()?,
        // The first published schema-1 snapshot predates the generator field.
        generator: data.get("generator").map_or(Some(1), Value::as_u64)?,
        pep: version(&data["pep"])?,
        wfcd: version(&data["wfcd"])?,
        counts: [0; 4 + LANGUAGES.len() + 8],
    };
    if data["schema"] != 1
        || revision.generator == 0
        || !(1..=253_402_300_799).contains(&revision.generated_at)
        || items.len() < 6500
        || recipes.len() < 1800
        || relics.len() < 3000
        || components.len() < 500
        || languages.len() != LANGUAGES.len()
    {
        return None;
    }
    revision.counts[..4].copy_from_slice(&[
        items.len(),
        recipes.len(),
        relics.len(),
        components.len(),
    ]);
    for (count, code) in revision.counts[4..].iter_mut().zip(LANGUAGES) {
        let dict = languages.get(code)?.as_object()?;
        *count = dict.len();
        if dict.len() < 3000
            || !dict.get(PATTERN)?.as_str()?.contains("|ITEM|")
            || dict.iter().any(|(key, value)| {
                !key.starts_with("/Lotus/Language/")
                    || !value.as_str().is_some_and(|s| !s.trim().is_empty())
            })
        {
            return None;
        }
    }
    let english = languages.get("en")?.as_object()?;
    for (id, item) in items {
        let key = item["key"].as_str()?;
        let product = item["product"].as_str()?;
        if !game_id(id) || item["name"].as_str()?.trim().is_empty() {
            return None;
        }
        if product.is_empty() {
            if !english.contains_key(key) {
                return None;
            }
        } else if !key.is_empty()
            || !game_id(product)
            || !items.contains_key(product)
            || recipes.get(id)?["resultType"].as_str()? != product
        {
            return None;
        }
    }
    for (id, recipe) in recipes {
        if !game_id(id)
            || !game_id(recipe["resultType"].as_str()?)
            || recipe["ingredients"]
                .as_array()?
                .iter()
                .any(|ingredient| !ingredient["ItemType"].as_str().is_some_and(game_id))
        {
            return None;
        }
    }
    let mut component_ids = std::collections::HashSet::with_capacity(components.len());
    for row in components {
        if !named(row)
            || !component_ids.insert(row["uniqueName"].as_str()?)
            || row
                .get("ducats")
                .is_some_and(|v| !v.is_null() && !v.is_u64())
            || row
                .get("imageName")
                .is_some_and(|v| !v.is_null() && !v.is_string())
        {
            return None;
        }
    }
    for row in relics {
        if !named(row)
            || row["rewards"]
                .as_array()?
                .iter()
                .any(|drop| !named(&drop["item"]))
        {
            return None;
        }
    }
    let equipment = if revision.generator >= 3 || data.get("equipment").is_some() {
        let graph = crate::equipment_catalog::parse(&data)?;
        revision.counts[4 + LANGUAGES.len()..].copy_from_slice(&[
            graph.masterable.len(),
            graph.categories.len(),
            graph.images.len(),
            graph.prime_sets.len(),
            graph.mastery_sets.len(),
            graph.mastery_parts.len(),
            graph.varzia.as_object()?.len(),
            graph.names.len(),
        ]);
        Some(graph)
    } else {
        None
    };
    let recipes = parse_recipe_export(&data["recipes"]).ok()?;
    let parsed = relics::Catalog::parse(&data["relics"]).ok()?;
    if parsed.len() != relics.len() {
        return None;
    }
    Some((
        Catalog {
            data,
            recipes,
            relics: parsed,
            equipment,
            etag: tag.to_owned(),
        },
        revision,
    ))
}

fn digest(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut tag = String::with_capacity(TAG_LEN);
    tag.push('"');
    for byte in Sha256::digest(bytes) {
        write!(&mut tag, "{byte:02x}").unwrap();
    }
    tag.push('"');
    tag
}

fn decode(bytes: &[u8], tag: &str) -> Option<(Catalog, Revision)> {
    if tag.len() != TAG_LEN || digest(bytes) != tag {
        return None;
    }
    validate(serde_json::from_slice(bytes).ok()?, tag)
}

#[test]
#[ignore = "requires the public catalogue service"]
fn public_signed_catalogue_smoke() {
    let dir = tempfile::tempdir().unwrap();
    let fetched = refresh(dir.path()).unwrap().unwrap();
    assert_eq!(load(dir.path()).unwrap().etag, fetched.etag);
}

fn bounded(reader: impl Read, limit: u64) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Catalogue trop volumineux.",
        ));
    }
    Ok(bytes)
}

fn read_cache(dir: &Path) -> io::Result<Option<(Catalog, Revision)>> {
    read_generation(&dir.join(CACHE))
}

fn read_generation(path: &Path) -> io::Result<Option<(Catalog, Revision)>> {
    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let mut header = [0; TAG_LEN + 1];
    let size = file.metadata()?.len();
    if size <= header.len() as u64 || size > LIMIT + header.len() as u64 + 320 {
        return Ok(None);
    }
    file.read_exact(&mut header)?;
    let Ok(tag) = std::str::from_utf8(&header[..TAG_LEN]) else {
        return Ok(None);
    };
    if header[TAG_LEN] != b'\n' {
        return Ok(None);
    }
    let payload = bounded(file, LIMIT + 320)?;
    let Some(end) = payload.iter().take(320).position(|b| *b == b'\n') else {
        return Ok(None);
    };
    let Ok(line) = std::str::from_utf8(&payload[..end]) else {
        return Ok(None);
    };
    let bytes = &payload[end + 1..];
    if bytes.len() as u64 > LIMIT {
        return Ok(None);
    }
    Ok(decode(bytes, tag).filter(|(_, r)| {
        crate::catalog_signature::verify(line, tag, r.generated_at, r.generator).is_some()
    }))
}

/// Disk only. Try the last verified generation before falling back to bundled data.
pub(crate) fn load(dir: &Path) -> Option<Catalog> {
    read_cache(dir)
        .ok()
        .flatten()
        .or_else(|| read_generation(&dir.join(PREVIOUS)).ok().flatten())
        .map(|(catalog, _)| catalog)
}

fn store(dir: &Path, tag: &str, manifest: &str, bytes: &[u8]) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    writeln!(temp, "{tag}")?;
    writeln!(temp, "{manifest}")?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    temp.persist(dir.join(CACHE))?;
    Ok(())
}

/// Returns the verified replacement only after its atomic write succeeds.
pub(crate) fn refresh(dir: &Path) -> Result<Option<Catalog>, String> {
    // Serialize the read/compare/replace sequence, without ever blocking load().
    static UPDATE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = UPDATE
        .lock()
        .map_err(|_| "Actualisation du catalogue interrompue.")?;
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(60)))
        .max_redirects(0)
        .http_status_as_error(false)
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::NativeTls)
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .build(),
        )
        .build();
    refresh_from(dir, &ureq::Agent::new_with_config(config), URL)
}

fn refresh_from(dir: &Path, agent: &ureq::Agent, url: &str) -> Result<Option<Catalog>, String> {
    let current = read_cache(dir)
        .map_err(|_| "Lecture du cache du catalogue impossible.")?
        .map(|(catalog, revision)| (catalog.etag, revision));
    let client = concat!("WFHelper-Rust/", env!("CARGO_PKG_VERSION"));
    let mut request = agent
        .get(url)
        .header("Accept", "application/json")
        .header("User-Agent", client)
        .header("x-wfhelper-client", client);
    if let Some((tag, _)) = &current {
        request = request.header("If-None-Match", tag);
    }
    let mut response = request
        .call()
        .map_err(|_| "Catalogue public indisponible.")?;
    let header = response
        .headers()
        .get("ETag")
        .map(|v| v.to_str())
        .transpose()
        .map_err(|_| "ETag du catalogue invalide.")?;
    match response.status().as_u16() {
        304 if current
            .as_ref()
            .is_some_and(|(tag, _)| header.is_none_or(|h| h == tag)) =>
        {
            return Ok(None)
        }
        200 => {}
        status => return Err(format!("Réponse du catalogue refusée (HTTP {status}).")),
    }
    let tag = header.ok_or("ETag du catalogue absent.")?.to_owned();
    let manifest = response
        .headers()
        .get("X-WFHelper-Manifest")
        .and_then(|v| v.to_str().ok())
        .filter(|s| s.len() < 320)
        .ok_or("Manifeste du catalogue absent.")?
        .to_owned();
    // ureq's gzip reader yields the original JSON. Limit it after decompression.
    let bytes = bounded(response.body_mut().as_reader(), LIMIT)
        .map_err(|_| "Catalogue illisible ou supérieur à 80 Mio.")?;
    let (catalog, next) = decode(&bytes, &tag).ok_or("Catalogue invalide ou empreinte incorrecte.")?;
    crate::catalog_signature::verify(&manifest, &tag, next.generated_at, next.generator)
        .ok_or("Signature du catalogue refusée.")?;
    if let Some((old_tag, previous)) = current {
        if old_tag == tag {
            return Ok(None);
        }
        if !previous.accepts(&next) {
            return Err("Régression du catalogue refusée.".into());
        }
        // A bad current file must never displace a valid recovery copy.
        let preserve = || -> io::Result<()> {
            let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
            io::copy(
                &mut File::open(dir.join(CACHE))?.take(LIMIT + TAG_LEN as u64 + 322),
                &mut tmp,
            )?;
            tmp.as_file().sync_all()?;
            if !read_generation(tmp.path())?.is_some_and(|(copy, _)| copy.etag == old_tag) {
                return Err(io::Error::other(
                    "Le catalogue a changé pendant la mise à jour.",
                ));
            }
            tmp.persist(dir.join(PREVIOUS))?;
            Ok(())
        };
        preserve().map_err(|_| "Conservation du catalogue précédent impossible.")?;
    } else if let Some((backup, previous)) = read_generation(&dir.join(PREVIOUS)).ok().flatten() {
        if backup.etag != tag && !previous.accepts(&next) {
            return Err("Catalogue antérieur à la copie de secours.".into());
        }
    }
    store(dir, &tag, &manifest, &bytes)
        .map_err(|_| "Écriture du cache du catalogue impossible.")?;
    Ok(Some(catalog))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::BufRead;

    // Real ureq gzip decoding and conditional requests, bound only to loopback.
    fn request(
        dir: &Path,
        status: u16,
        tag: &str,
        gzip: &[u8],
        expected: Option<&str>,
    ) -> Result<bool, String> {
        signed_request(dir, status, tag, gzip, expected, ("fixture", 19))
    }

    fn signed_request(
        dir: &Path,
        status: u16,
        tag: &str,
        gzip: &[u8],
        expected: Option<&str>,
        signer: (&str, u8),
    ) -> Result<bool, String> {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1/catalog", listener.local_addr().unwrap());
        let config = ureq::Agent::config_builder()
            .proxy(None)
            .timeout_global(Some(Duration::from_secs(10)))
            .http_status_as_error(false)
            .build();
        std::thread::scope(|scope| {
            let client =
                scope.spawn(|| refresh_from(dir, &ureq::Agent::new_with_config(config), &url));
            listener.set_nonblocking(true).unwrap();
            let start = std::time::Instant::now();
            let mut socket = loop {
                match listener.accept() {
                    Ok((socket, _)) => break socket,
                    Err(e)
                        if e.kind() == io::ErrorKind::WouldBlock
                            && start.elapsed() < Duration::from_secs(10) =>
                    {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(e) => panic!("Local request failed: {e}"),
                }
            };
            socket.set_nonblocking(false).unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let headers = io::BufReader::new(&mut socket)
                .lines()
                .map(Result::unwrap)
                .take_while(|line| !line.is_empty())
                .collect::<Vec<_>>();
            assert_eq!(headers[0], "GET /v1/catalog HTTP/1.1");
            assert!(headers
                .iter()
                .any(|line| line.to_lowercase().starts_with("accept-encoding: gzip")));
            let sent = headers
                .iter()
                .filter_map(|line| line.split_once(':'))
                .find(|(key, _)| key.eq_ignore_ascii_case("if-none-match"))
                .map(|(_, v)| v.trim());
            assert_eq!(sent, expected);
            write!(
                socket,
                "HTTP/1.1 {status} Test\r\nETag: {tag}\r\nConnection: close\r\n"
            )
            .unwrap();
            if status == 200 {
                if let Ok(data) =
                    serde_json::from_reader::<_, Value>(flate2::read::GzDecoder::new(gzip))
                {
                    let signature = crate::catalog_signature::fixture(
                        tag,
                        data["generated_at"].as_u64().unwrap(),
                        1,
                        signer.0,
                        signer.1,
                    );
                    write!(socket, "X-WFHelper-Manifest: {signature}\r\n").unwrap();
                }
                write!(
                    socket,
                    "Content-Encoding: gzip\r\nContent-Length: {}\r\n",
                    gzip.len()
                )
                .unwrap();
            }
            socket.write_all(b"\r\n").unwrap();
            socket.write_all(gzip).unwrap();
            drop(socket);
            client.join().unwrap().map(|replacement| {
                if let Some(catalog) = replacement {
                    assert_eq!(catalog.etag, tag);
                    assert_eq!(catalog.data, load(dir).unwrap().data);
                    true
                } else {
                    false
                }
            })
        })
    }

    fn fixture() -> Value {
        let mut data = json!({
            "schema": 1, "pep":"0.6.14", "wfcd":"1.1276.57", "generated_at": 1_800_000_000,
            "items": {}, "recipes": {}, "relics": [], "components": [], "languages": {}
        });
        let mut dict = json!({ (PATTERN): "|ITEM| Blueprint" });
        for i in 0..3000 {
            dict[format!("/Lotus/Language/Test/{i}")] = json!("Test");
        }
        for code in LANGUAGES {
            data["languages"][code] = dict.clone();
        }
        for i in 0..6500 {
            data["items"][format!("/Lotus/Item/{i}")] = json!({
                "key":format!("/Lotus/Language/Test/{}",i%3000), "product":"", "name":"Test"
            });
        }
        for i in 0..1800 {
            data["recipes"][format!("/Lotus/Recipe/{i}")] = json!({
                "resultType": "/Lotus/Item/0", "ingredients":[], "buildPrice":0
            });
        }
        data["items"]["/Lotus/Recipe/0"] = json!({
            "key":"", "name":"Test Blueprint", "product":"/Lotus/Item/0"
        });
        for i in 0..500 {
            data["components"].as_array_mut().unwrap().push(json!({
                "uniqueName":format!("/Lotus/Item/{i}"), "name":"Test", "ducats":0
            }));
        }
        for i in 0..3000 {
            data["relics"].as_array_mut().unwrap().push(json!({
                "uniqueName":format!("/Lotus/Relic/{i}"), "name":"Lith X1 Intact",
                "rewards":[{"chance":100,"item":{"uniqueName":"/Lotus/Item/0","name":"Test"}}]
            }));
        }
        data
    }

    fn gzip(bytes: &[u8]) -> Vec<u8> {
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        encoder.write_all(bytes).unwrap();
        encoder.finish().unwrap()
    }

    #[test]
    fn gzip_round_trip_preserves_original_json_and_rejects_bad_updates() {
        let root = tempfile::tempdir().unwrap();
        let dir = &root.path().join("offline");
        assert!(load(dir).is_none());
        assert!(!dir.exists());
        let mut data = fixture();
        let body = serde_json::to_vec_pretty(&data).unwrap();
        let tag = digest(&body);
        let wire = gzip(&body);
        assert!(request(dir, 304, &tag, &[], None).is_err());
        // The pre-signature client stored the tag directly above the JSON.
        // Sending that tag on upgrade would trap the new client in a 304 loop.
        fs::create_dir_all(dir).unwrap();
        let legacy = [tag.as_bytes(), b"\n", body.as_slice()].concat();
        fs::write(dir.join(CACHE), &legacy).unwrap();
        assert!(load(dir).is_none());
        assert!(request(dir, 503, &tag, &[], None).is_err());
        assert_eq!(fs::read(dir.join(CACHE)).unwrap(), legacy);
        assert_eq!(request(dir, 200, &tag, &wire, None), Ok(true));
        let cached = load(dir).unwrap();
        assert_eq!(cached.etag, tag);
        assert_eq!(cached.data, data);
        assert_eq!(request(dir, 304, &tag, &[], Some(&tag)), Ok(false));
        assert_eq!(request(dir, 200, &tag, &wire, Some(&tag)), Ok(false));
        let wrong = digest(&wire);
        assert!(request(dir, 200, &wrong, &wire, Some(&tag)).is_err());
        assert!(request(dir, 304, &wrong, &[], Some(&tag)).is_err());
        data["generated_at"] = json!(1_800_000_001);
        data["wfcd"] = json!("1.999.99");
        let older = serde_json::to_vec(&data).unwrap();
        assert!(request(dir, 200, &digest(&older), &gzip(&older), Some(&tag)).is_err());
        assert_eq!(load(dir).unwrap().etag, tag);

        data["wfcd"] = json!("1.1276.100");
        // A game update introduces a relic and a reward absent from the bundled data.
        let id = "/Lotus/Types/Game/Projections/T1VoidProjectionFutureBronze";
        let part = "/Lotus/Item/Future";
        let key = "/Lotus/Language/Test/Future";
        data["items"][part] = json!({"key":key, "name":"Future Prime", "product":""});
        data["languages"]["en"][key] = json!("Future Prime");
        data["languages"]["fr"][key] = json!("Avenir Prime");
        data["relics"].as_array_mut().unwrap().push(json!({
            "uniqueName":id, "name":"Lith Z999 Intact",
            "rewards":[{"chance":2,"item":{"uniqueName":part,"name":"Future Prime","ducats":100}}]
        }));
        let newer = serde_json::to_vec(&data).unwrap();
        let next = digest(&newer);
        assert_eq!(
            request(dir, 200, &next, &gzip(&newer), Some(&tag)),
            Ok(true)
        );
        let offline = load(dir).unwrap();
        assert_eq!(offline.etag, next);
        let names = crate::catalog_apply::Names::new(&offline.data).unwrap();
        assert_eq!(names.french(part), Some("Avenir Prime"));
        let mut library = crate::Library {
            inventory_disabled: true,
            catalog: Some(offline.relics),
            ..Default::default()
        };
        let snapshot = crate::refresh(&mut library, false, Some("unseen".into()), Some(id))
            .unwrap().unwrap();
        assert_eq!(snapshot.relics.len(), 1);
        let relic = &snapshot.relics[0];
        assert_eq!(relic.name, "Lith Z999");
        assert_eq!(relic.counts, [0; 4]);
        let reward = &relic.variants[0].as_ref().unwrap().rewards[0];
        assert_eq!(reward.item_id.as_deref(), Some(part));
        assert_eq!(reward.owned, None);
        assert_eq!(reward.ducats, Some(100));
        assert_eq!(reward.chance, 2.0);
        assert_eq!(reward.rarity.as_deref(), Some("Rare"));

        // A syntactically valid local edit must invalidate the conditional request.
        fs::OpenOptions::new()
            .append(true)
            .open(dir.join(CACHE))
            .unwrap()
            .write_all(b" ")
            .unwrap();
        assert_eq!(load(dir).unwrap().etag, tag);
        assert!(request(dir, 200, &digest(&older), &gzip(&older), None).is_err());
        assert_eq!(load(dir).unwrap().etag, tag);
        assert_eq!(request(dir, 200, &next, &gzip(&newer), None), Ok(true));
    }

    #[test]
    fn key_rotation_requires_a_trusted_signer_and_preserves_offline_catalog() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path();
        let mut data = fixture();
        let first = serde_json::to_vec(&data).unwrap();
        let old = digest(&first);
        assert_eq!(request(dir, 200, &old, &gzip(&first), None), Ok(true));

        data["generated_at"] = json!(1_800_000_001);
        let bytes = serde_json::to_vec(&data).unwrap();
        let next = digest(&bytes);
        let wire = gzip(&bytes);
        let rotate = |key| signed_request(dir, 200, &next, &wire, Some(&old), key);
        for key in [("retired", 19), ("unknown", 21), ("fixture-next", 19)] {
            assert_eq!(rotate(key).unwrap_err(), "Signature du catalogue refusée.");
            assert_eq!(load(dir).unwrap().etag, old);
        }
        assert_eq!(rotate(("fixture-next", 20)), Ok(true));
        assert_eq!(load(dir).unwrap().etag, next);

        // Simulate reopening an installation whose signing key was removed.
        let retired = crate::catalog_signature::fixture(&next, 1_800_000_001, 1, "retired", 19);
        store(dir, &next, &retired, &bytes).unwrap();
        assert_eq!(load(dir).unwrap().etag, old);
        fs::copy(dir.join(CACHE), dir.join(PREVIOUS)).unwrap();
        assert!(load(dir).is_none());
    }

    #[test]
    fn rejects_partial_or_malformed_tables_even_when_other_rows_are_usable() {
        let mut data = fixture();
        assert!(validate(data.clone(), "").is_some());
        for (pointer, invalid) in [
            ("/schema", json!(2)),
            ("/generated_at", json!(1_800_000_000_000_u64)),
            ("/pep", json!("0.6")),
            ("/languages/tc", Value::Null),
            (
                "/languages/fr/~1Lotus~1Language~1Items~1BlueprintAndItem",
                json!("Schéma"),
            ),
            ("/items/~1Lotus~1Recipe~10/product", json!("/Lotus/Item/2")),
            ("/components/1/uniqueName", json!("/Lotus/Item/0")),
            ("/relics/0/rewards/0/chance", json!(101)),
            (
                "/recipes/~1Lotus~1Recipe~10/ingredients",
                json!([{"ItemType":"/Lotus/Item/1","ItemCount":-1}]),
            ),
        ] {
            let previous = data.pointer_mut(pointer).unwrap().take();
            *data.pointer_mut(pointer).unwrap() = invalid;
            assert!(validate(data.clone(), "").is_none(), "{pointer}");
            *data.pointer_mut(pointer).unwrap() = previous;
        }
    }

    #[test]
    fn prevents_rollback_of_either_package_timestamp_or_individual_dictionaries() {
        let previous = Revision {
            generated_at: 20,
            generator: 2,
            pep: [0, 6, 14],
            wfcd: [1, 1276, 57],
            counts: [4000; 4 + LANGUAGES.len() + 8],
        };
        let mut next = Revision {
            generated_at: 21,
            ..previous
        };
        next.counts[0] = 3800;
        assert!(previous.accepts(&next));
        next.counts[4] = 3799;
        assert!(!previous.accepts(&next));
        next.counts[4] = 4000;
        next.pep = [0, 6, 13];
        assert!(!previous.accepts(&next));
        next.pep = [0, 6, 15];
        next.generator = 1;
        assert!(!previous.accepts(&next));
        next.generator = 2;
        next.generated_at = 19;
        assert!(!previous.accepts(&next));
    }

    #[test]
    fn size_limit_is_inclusive_and_applies_to_the_decoded_stream() {
        assert_eq!(bounded(&b"test"[..], 4).unwrap(), b"test");
        let compressed = gzip(&[b'a'; 4096]);
        assert!(compressed.len() < 1024);
        assert!(bounded(flate2::read::GzDecoder::new(&compressed[..]), 1024).is_err());
    }
}
