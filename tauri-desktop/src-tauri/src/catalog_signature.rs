use ed25519_dalek::{Signature, VerifyingKey};

fn hex<const N: usize>(text: &str) -> Option<[u8; N]> {
    if text.len() != 2 * N
        || !text
            .bytes()
            .all(|c| c.is_ascii_digit() || matches!(c, b'a'..=b'f'))
    {
        return None;
    }
    let mut bytes = [0; N];
    for (i, b) in bytes.iter_mut().enumerate() {
        *b = u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).ok()?
    }
    Some(bytes)
}

// Trust anchors ship with the application. The network cannot supply its own key.
fn key(id: &str) -> Option<VerifyingKey> {
    let public = match id {
        "catalog-01" => hex("6d786adc574f90096cb6cdd0e97f76b075154edb6ebc194548654c323241a2b9")?,
        #[cfg(test)]
        "qa-1" => hex("d85c58ef25c0b28906a3ea7b14872a16428c84b8072e60321c9b09763a5b524e")?,
        #[cfg(test)]
        "fixture" => return Some(ed25519_dalek::SigningKey::from_bytes(&[19; 32]).verifying_key()),
        #[cfg(test)]
        "fixture-next" => return Some(ed25519_dalek::SigningKey::from_bytes(&[20; 32]).verifying_key()),
        _ => return None,
    };
    VerifyingKey::from_bytes(&public).ok()
}

pub(crate) fn verify(header: &str, tag: &str, stamp: u64, generator: u64) -> Option<()> {
    let (manifest, signature) = header.rsplit_once(':')?;
    let id = manifest.split(':').nth(1)?;
    let digest = tag.strip_prefix('"')?.strip_suffix('"')?;
    if manifest != format!("wfhelper-catalog-v1:{id}:{stamp}:{generator}:{digest}") {
        return None;
    }
    key(id)?
        .verify_strict(
            manifest.as_bytes(),
            &Signature::from_bytes(&hex(signature)?),
        )
        .ok()
}

#[cfg(test)]
pub(crate) fn fixture(tag: &str, stamp: u64, generator: u64, id: &str, seed: u8) -> String {
    use ed25519_dalek::{Signer, SigningKey};
    let text = format!(
        "wfhelper-catalog-v1:{id}:{stamp}:{generator}:{}",
        tag.trim_matches('"')
    );
    let signature = SigningKey::from_bytes(&[seed; 32]).sign(text.as_bytes());
    format!(
        "{text}:{}",
        signature
            .to_bytes()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    )
}

#[test]
fn openssl_interop_rejects_relabelled_payloads() {
    let digest = "a".repeat(64);
    let tag = format!("\"{digest}\"");
    let header=format!("wfhelper-catalog-v1:qa-1:1800000000:4:{digest}:c7b239d2b1476dc6ca51b5cc75c5aba88c714d6a3d7bb160faee7ea9c0ce94d5503c73de8200d938ba190406e984fdd18e2bccaa6e570b4c75c92a46e3748c04");
    assert_eq!(verify(&header, &tag, 1800000000, 4), Some(()));
    assert!(verify(&header, &tag, 1800000000, 3).is_none());
    assert!(verify(&header.replace("qa-1", "unknown"), &tag, 1800000000, 4).is_none());
    assert!(verify(
        &header.replace(&digest, &"b".repeat(64)),
        &tag.replace('a', "b"),
        1800000000,
        4
    )
    .is_none());
}
