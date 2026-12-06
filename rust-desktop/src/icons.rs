use serde_json::Value;

pub const BROWSE_WF_ORIGIN: &str = "https://browse.wf";

/// Validates a public-export texture path or a canonical Browse.wf asset URL.
/// The returned URL contains no account data. A downloader should disable
/// redirects or independently validate any redirect destination.
pub fn browse_icon_url(source: &str) -> Option<String> {
    let path = if source.starts_with('/') {
        source
    } else {
        let (scheme, address) = source.split_once("://")?;
        if !scheme.eq_ignore_ascii_case("https") {
            return None;
        }
        let slash = address.find('/')?;
        let authority = &address[..slash];
        if !authority.eq_ignore_ascii_case("browse.wf")
            && !authority.eq_ignore_ascii_case("browse.wf:443")
        {
            return None;
        }
        &address[slash..]
    };

    let asset = path.strip_prefix("/Lotus/")?;
    if asset.split('/').any(|part| {
        part.is_empty()
            || matches!(part, "." | "..")
            || !part.bytes().all(|byte| {
                byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'\'')
            })
    }) {
        return None;
    }

    let (_, extension) = asset.rsplit_once('.')?;
    if !matches!(
        extension.to_ascii_lowercase().as_str(),
        "png" | "webp" | "jpg" | "jpeg"
    ) {
        return None;
    }
    Some(format!("{BROWSE_WF_ORIGIN}{path}"))
}

/// Resolve the exact item's public metadata. An ItemType path identifies game
/// data and is never constructed into an image URL by guessing an extension.
pub fn item_icon(item_id: &str, catalog: &Value) -> Option<String> {
    let entry = catalog.get(item_id)?;
    ["icon", "browseWfUrl", "imageUrl"]
        .iter()
        .find_map(|field| browse_icon_url(entry.get(*field)?.as_str()?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn resolves_relative_and_same_origin_metadata_without_changing_asset_path() {
        let path = "/Lotus/Interface/Icons/StoreIcons/Captura/NewLokaAmaryn'sRetreat.png";
        let absolute = format!("{BROWSE_WF_ORIGIN}{path}");
        assert_eq!(browse_icon_url(path).as_deref(), Some(absolute.as_str()));
        assert_eq!(
            browse_icon_url(&absolute).as_deref(),
            Some(absolute.as_str())
        );
        assert_eq!(
            browse_icon_url("https://BROWSE.WF:443/Lotus/Interface/Icons/Player/LotusSymbol.png")
                .as_deref(),
            Some("https://browse.wf/Lotus/Interface/Icons/Player/LotusSymbol.png")
        );
    }

    #[test]
    fn rejects_other_origins_and_ambiguous_path_syntax() {
        for invalid in [
            "http://browse.wf/Lotus/Icon.png",
            "https://browse.wf.evil.invalid/Lotus/Icon.png",
            "https://browse.wf@evil.invalid/Lotus/Icon.png",
            "https://fake@browse.wf/Lotus/Icon.png",
            "https://browse.wf:444/Lotus/Icon.png",
            "//browse.wf/Lotus/Icon.png",
            "/Lotus/../Icon.png",
            "/Lotus/./Icon.png",
            "/Lotus/%2e%2e/Icon.png",
            "/Lotus/Icons%2fIcon.png",
            "/Lotus/Icons\\Icon.png",
            "/Lotus//Icon.png",
            "/Lotus/Icon.png?next=https://evil.invalid",
            "/Lotus/Icon.png#fragment",
            "/Lotus/Icon.svg",
            "/Lotus/Types/Game/AnItem",
            "/Private/Icon.png",
            "/Lotus/Icon.png\n",
        ] {
            assert_eq!(browse_icon_url(invalid), None, "{invalid}");
        }
    }

    #[test]
    fn uses_exact_catalog_id_then_falls_back_to_valid_browse_metadata() {
        let catalog = json!({
            "/Lotus/Item": {
                "icon":"/Lotus/Interface/Icons/Player/LotusSymbol.png",
                "browseWfUrl":"https://browse.wf/Lotus/Alternative.png"
            },
            "/Lotus/Fallback": {
                "icon":"https://cdn.warframestat.us/img/example.png",
                "browseWfUrl":"https://browse.wf/Lotus/Fallback.png"
            },
            "/Lotus/WrongOrigin": {
                "imageUrl":"https://assets.wfhelper.com/icons/example.png"
            }
        });
        assert_eq!(
            item_icon("/Lotus/Item", &catalog).as_deref(),
            Some("https://browse.wf/Lotus/Interface/Icons/Player/LotusSymbol.png")
        );
        assert_eq!(
            item_icon("/Lotus/Fallback", &catalog).as_deref(),
            Some("https://browse.wf/Lotus/Fallback.png")
        );
        assert_eq!(item_icon("/Lotus/WrongOrigin", &catalog), None);
        assert_eq!(item_icon("/Lotus/item", &catalog), None);
        assert_eq!(item_icon("/Lotus/Fallback.png", &catalog), None);
    }
}
