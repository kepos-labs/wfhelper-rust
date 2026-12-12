//! Read-only client models for the public Warframe Market v2 catalog and quotes.
//! Request transport and caching belong to the caller. Order users and IDs are discarded.

use serde_json::Value;
use std::{collections::BTreeMap, fmt};

pub const ITEMS_URL: &str = "https://api.warframe.market/v2/items";
pub const ORDER_BOOK_MAX_BYTES: usize = 8 * 1024 * 1024;
const MAX_MANIFEST_BYTES: usize = 8 * 1024 * 1024;
const MAX_ORDERS_BYTES: usize = 256 * 1024;
const MAX_ITEMS: usize = 20_000;
const MAX_ORDERS_PER_SIDE: usize = 5;

pub fn top_orders_url(slug: &str, rank: Option<u16>, subtype: Option<&str>) -> Option<String> {
    if !valid_token(slug) || subtype.is_some_and(|value| !valid_token(value)) {
        return None;
    }
    let mut url = format!("https://api.warframe.market/v2/orders/item/{slug}/top");
    if let Some(rank) = rank {
        url.push_str(&format!("?rank={rank}"));
    }
    if let Some(subtype) = subtype {
        let separator = if rank.is_some() { '&' } else { '?' };
        url.push_str(&format!("{separator}subtype={subtype}"));
    }
    Some(url)
}

pub fn item_page_url(slug: &str) -> Option<String> {
    valid_token(slug).then(|| format!("https://warframe.market/items/{slug}"))
}

pub fn item_set_url(slug: &str) -> Option<String> {
    valid_token(slug).then(|| format!("https://api.warframe.market/v2/item/{slug}/set"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarketError {
    TooLarge,
    MalformedJson,
    WrongShape,
    Remote,
    NoUsableItems,
}

impl fmt::Display for MarketError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(match self {
            Self::TooLarge => "Réponse Warframe Market trop volumineuse",
            Self::MalformedJson => "Réponse Warframe Market illisible",
            Self::WrongShape => "Format Warframe Market inattendu",
            Self::Remote => "Warframe Market a signalé une erreur",
            Self::NoUsableItems => {
                "Le catalogue Warframe Market ne contient aucun objet utilisable"
            }
        })
    }
}

impl std::error::Error for MarketError {}

#[derive(Debug)]
pub struct MarketItem {
    pub slug: String,
    pub game_ref: Option<String>,
    pub name: String,
    pub max_rank: Option<u16>,
    pub subtypes: Vec<String>,
    pub ducats: Option<u16>,
    search_key: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OfferFilters {
    pub rank: Option<u16>,
    pub subtype: Option<String>,
}

impl OfferFilters {
    pub fn url(&self, item: &MarketItem) -> Option<String> {
        if !self.supported_by(item) {
            return None;
        }
        top_orders_url(&item.slug, self.rank, self.subtype.as_deref())
    }

    pub fn book_url(&self, item: &MarketItem) -> Option<String> {
        (self.supported_by(item) && valid_token(&item.slug))
            .then(|| format!("https://api.warframe.market/v2/orders/item/{}", item.slug))
    }

    fn supported_by(&self, item: &MarketItem) -> bool {
        self.rank
            .is_none_or(|rank| item.max_rank.is_some_and(|max| rank <= max))
            && self
                .subtype
                .as_ref()
                .is_none_or(|value| item.subtypes.contains(value))
    }

    pub fn matches(&self, order: &Order) -> bool {
        self.rank.is_none_or(|rank| order.rank == Some(rank))
            && self
                .subtype
                .as_ref()
                .is_none_or(|subtype| order.subtype.as_ref() == Some(subtype))
    }
}

#[derive(Debug, Default)]
pub struct MarketCatalog {
    items: Vec<MarketItem>,
    by_slug: BTreeMap<String, usize>,
    by_game_ref: BTreeMap<String, Option<usize>>,
}

impl MarketCatalog {
    pub fn parse(bytes: &[u8]) -> Result<Self, MarketError> {
        let json = payload(bytes, MAX_MANIFEST_BYTES)?;
        let rows = json["data"].as_array().ok_or(MarketError::WrongShape)?;
        if rows.len() > MAX_ITEMS {
            return Err(MarketError::TooLarge);
        }
        let mut catalog = Self::default();
        for item in rows.iter().filter_map(parse_item) {
            if catalog.by_slug.contains_key(&item.slug) {
                continue;
            }
            let index = catalog.items.len();
            catalog.by_slug.insert(item.slug.clone(), index);
            if let Some(reference) = item.game_ref.as_ref() {
                catalog
                    .by_game_ref
                    .entry(reference.clone())
                    .and_modify(|previous| *previous = None)
                    .or_insert(Some(index));
            }
            catalog.items.push(item);
        }
        if catalog.is_empty() {
            return Err(MarketError::NoUsableItems);
        }
        Ok(catalog)
    }

    pub fn by_slug(&self, slug: &str) -> Option<&MarketItem> {
        self.items.get(*self.by_slug.get(slug)?)
    }

    /// An exact reference shared by more than one slug is ambiguous.
    pub fn by_game_ref(&self, exact_id: &str) -> Option<&MarketItem> {
        self.items
            .get(self.by_game_ref.get(exact_id).copied().flatten()?)
    }

    /// An ambiguous listing must not fall through to a different product.
    pub fn contains_game_ref(&self, id: &str) -> bool {
        self.by_game_ref.contains_key(id)
    }

    pub fn search(&self, query: &str, limit: usize) -> Vec<&MarketItem> {
        let query = fold(query);
        let terms: Vec<_> = query.split_whitespace().collect();
        let mut matches: Vec<_> = self
            .items
            .iter()
            .filter(|item| terms.iter().all(|term| item.search_key.contains(term)))
            .collect();
        let slug = query.split_whitespace().collect::<Vec<_>>().join("_");
        matches.sort_unstable_by(|a, b| {
            (a.slug != slug, &a.name, &a.slug).cmp(&(b.slug != slug, &b.name, &b.slug))
        });
        matches.truncate(limit);
        matches
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

fn parse_item(raw: &Value) -> Option<MarketItem> {
    let slug = raw["slug"]
        .as_str()
        .filter(|slug| valid_token(slug))?
        .to_owned();
    let english = text(&raw["i18n"]["en"]["name"], 240);
    let name = text(&raw["i18n"]["fr"]["name"], 240)
        .or(english)
        .map(str::to_owned)
        .unwrap_or_else(|| slug.replace('_', " "));
    let search_key = fold(&format!(
        "{name} {} {}",
        english.unwrap_or_default(),
        slug.replace('_', " ")
    ));
    let game_ref = text(&raw["gameRef"], 768)
        .filter(|id| id.starts_with("/Lotus/"))
        .map(str::to_owned);
    let subtypes = raw["subtypes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|value| valid_token(value))
        .take(64)
        .map(str::to_owned)
        .collect();
    Some(MarketItem {
        slug,
        game_ref,
        name,
        search_key,
        subtypes,
        max_rank: small_number(&raw["maxRank"]).filter(|&rank| rank <= 100),
        ducats: small_number(&raw["ducats"]),
    })
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct TopOrders {
    pub buy: Vec<Order>,
    pub sell: Vec<Order>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Order {
    pub platinum: u64,
    pub quantity: u64,
    pub per_trade: u64,
    pub rank: Option<u16>,
    pub subtype: Option<String>,
    pub charges: Option<u16>,
    pub amber_stars: Option<u16>,
    pub cyan_stars: Option<u16>,
    pub player: Option<String>,
    pub status: Option<&'static str>,
}

/// Keep the server's ranking, which can consider endo and lot size.
pub fn parse_top_orders(bytes: &[u8]) -> Result<TopOrders, MarketError> {
    parse_orders(bytes, false)
}

/// Include public player details when showing the interactive order book.
pub fn parse_contactable_orders(bytes: &[u8]) -> Result<TopOrders, MarketError> {
    parse_orders(bytes, true)
}

/// Keep all visible online offers for the selected rank and subtype.
pub fn parse_order_book(bytes: &[u8], filters: &OfferFilters) -> Result<TopOrders, MarketError> {
    let json = payload(bytes, ORDER_BOOK_MAX_BYTES)?;
    let rows = json["data"].as_array().ok_or(MarketError::WrongShape)?;
    let mut book = TopOrders::default();
    for row in rows {
        let kind = match row["type"].as_str() {
            Some(kind @ ("sell" | "buy")) => kind,
            _ => continue,
        };
        let Some(order) = parse_order(row, kind, true).filter(|order| {
            matches!(order.status, Some("ingame" | "online")) && filters.matches(order)
        }) else {
            continue;
        };
        if kind == "sell" {
            book.sell.push(order);
        } else {
            book.buy.push(order);
        }
    }
    let by_unit_price = |left: &Order, right: &Order| {
        (u128::from(left.platinum) * u128::from(right.per_trade))
            .cmp(&(u128::from(right.platinum) * u128::from(left.per_trade)))
    };
    book.sell.sort_by(by_unit_price);
    book.buy.sort_by(|left, right| by_unit_price(right, left));
    Ok(book)
}

fn parse_orders(bytes: &[u8], include_player: bool) -> Result<TopOrders, MarketError> {
    let json = payload(bytes, MAX_ORDERS_BYTES)?;
    let data = &json["data"];
    let side = |kind| {
        data[kind]
            .as_array()
            .map(|orders| {
                orders
                    .iter()
                    .filter_map(|order| parse_order(order, kind, include_player))
                    .take(MAX_ORDERS_PER_SIDE)
                    .collect()
            })
            .ok_or(MarketError::WrongShape)
    };
    Ok(TopOrders {
        buy: side("buy")?,
        sell: side("sell")?,
    })
}

fn parse_order(raw: &Value, kind: &str, include_player: bool) -> Option<Order> {
    if raw["type"].as_str().is_some_and(|order| order != kind)
        || raw["visible"].as_bool() == Some(false)
    {
        return None;
    }
    let platinum = raw["platinum"].as_u64().filter(|&amount| amount > 0)?;
    let quantity = raw["quantity"].as_u64().filter(|&amount| amount > 0)?;
    let per_trade = match raw["perTrade"].as_u64() {
        Some(amount) if (1..=quantity).contains(&amount) => amount,
        None if raw["perTrade"].is_null() => 1,
        _ => return None,
    };
    let player = include_player
        .then(|| text(&raw["user"]["ingameName"], 64))
        .flatten()
        .filter(|name| {
            name.chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.'))
        })
        .map(str::to_owned);
    let status = match raw["user"]["status"].as_str().filter(|_| include_player) {
        Some("ingame") => Some("ingame"),
        Some("online") => Some("online"),
        Some("offline") => Some("offline"),
        _ => None,
    };
    Some(Order {
        platinum,
        quantity,
        per_trade,
        rank: small_number(&raw["rank"]),
        subtype: raw["subtype"]
            .as_str()
            .filter(|value| valid_token(value))
            .map(str::to_owned),
        charges: small_number(&raw["charges"]),
        amber_stars: small_number(&raw["amberStars"]),
        cyan_stars: small_number(&raw["cyanStars"]),
        player,
        status,
    })
}

fn payload(bytes: &[u8], max_bytes: usize) -> Result<Value, MarketError> {
    if bytes.len() > max_bytes {
        return Err(MarketError::TooLarge);
    }
    let json: Value = serde_json::from_slice(bytes).map_err(|_| MarketError::MalformedJson)?;
    if !json["error"].is_null() {
        return Err(MarketError::Remote);
    }
    if json["data"].is_null() {
        return Err(MarketError::WrongShape);
    }
    Ok(json)
}

fn valid_token(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_'))
}

fn text(value: &Value, limit: usize) -> Option<&str> {
    value.as_str().map(str::trim).filter(|value| {
        !value.is_empty() && value.len() <= limit && !value.chars().any(char::is_control)
    })
}

fn small_number(value: &Value) -> Option<u16> {
    u16::try_from(value.as_u64()?).ok()
}

fn fold(value: &str) -> String {
    value
        .chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'à' | 'â' | 'ä' => 'a',
            'ç' => 'c',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            other => other,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_book_keeps_contactable_exact_variants_beyond_the_top_five() {
        let listing = |kind, platinum, per_trade, rank, subtype, status, visible| {
            serde_json::json!({
                "type": kind, "platinum": platinum, "quantity": 6, "perTrade": per_trade,
                "rank": rank, "subtype": subtype, "visible": visible, "user": { "status": status }
            })
        };
        let mut rows: Vec<_> = (10..16)
            .map(|price| listing("sell", price, 1, 0, "intact", "ingame", true))
            .collect();
        rows.extend([
            listing("sell", 36, 6, 0, "intact", "online", true),
            listing("sell", 1, 1, 0, "radiant", "online", true),
            listing("sell", 1, 1, 1, "intact", "online", true),
            listing("sell", 1, 1, 0, "intact", "offline", true),
            listing("sell", 1, 1, 0, "intact", "online", false),
            listing("sell", 1, 7, 0, "intact", "online", true),
            listing("buy", 30, 6, 0, "intact", "online", true),
            listing("buy", 8, 1, 0, "intact", "ingame", true),
        ]);
        let body = serde_json::to_vec(&serde_json::json!({ "data": rows, "error": null })).unwrap();
        let filters = OfferFilters {
            rank: Some(0),
            subtype: Some("intact".into()),
        };
        let book = parse_order_book(&body, &filters).unwrap();
        assert_eq!(
            book.sell
                .iter()
                .map(|order| order.platinum)
                .collect::<Vec<_>>(),
            [36, 10, 11, 12, 13, 14, 15]
        );
        assert_eq!(
            book.buy
                .iter()
                .map(|order| order.platinum)
                .collect::<Vec<_>>(),
            [8, 30]
        );
        assert_eq!(
            parse_order_book(br#"{"data":{"sell":[],"buy":[]}}"#, &filters),
            Err(MarketError::WrongShape)
        );
        assert!(parse_order_book(br#"{"data":[]}"#, &filters)
            .unwrap()
            .sell
            .is_empty());
    }

    #[test]
    fn preserves_exact_references_and_rejects_an_ambiguous_game_ref() {
        let catalog = MarketCatalog::parse(br#"{"data":[
            {"slug":"part_a","gameRef":"/Lotus/A","i18n":{"en":{"name":"A Part"},"fr":{"name":"Composant A"}}},
            {"slug":"part_a_set","gameRef":"/Lotus/A"},
            {"slug":"part_lower","gameRef":"/Lotus/a","i18n":{"en":{"name":"Lower"}}},
            {"slug":"bad/slash","gameRef":"/Lotus/B"}],"error":null}"#).unwrap();
        assert_eq!(catalog.len(), 3);
        assert!(catalog.by_game_ref("/Lotus/A").is_none());
        assert_eq!(catalog.by_game_ref("/Lotus/a").unwrap().slug, "part_lower");
        assert!(catalog.by_game_ref("/lotus/a").is_none());
        assert_eq!(catalog.search("composant", 3)[0].slug, "part_a");
        assert_eq!(catalog.search("a part", 3)[0].slug, "part_a");
    }

    #[test]
    fn only_builds_public_urls_with_safe_item_tokens() {
        assert_eq!(
            top_orders_url("lex_prime_receiver", Some(0), Some("radiant")).as_deref(),
            Some("https://api.warframe.market/v2/orders/item/lex_prime_receiver/top?rank=0&subtype=radiant")
        );
        for token in [
            "",
            "../token",
            "abc?x=3",
            "a%2fb",
            "https://evil.test/",
            "éclair",
            "a&b",
        ] {
            assert!(top_orders_url(token, None, None).is_none());
            assert!(top_orders_url("foo", None, Some(token)).is_none());
            assert!(item_page_url(token).is_none());
        }
    }

    #[test]
    fn keeps_server_ranking_and_variant_fields_without_user_data() {
        let book = parse_top_orders(
            br#"{"data":{"sell":[
            {"type":"sell","platinum":37,"quantity":8,"perTrade":2,"rank":10,"visible":true,
             "user":{"ingameName":"sample-user"}},
            {"type":"sell","platinum":28,"quantity":1,"rank":0},
            {"type":"buy","platinum":1,"quantity":1},
            {"type":"sell","platinum":1,"quantity":0},
            {"type":"sell","platinum":1,"quantity":1,"visible":false}
        ],"buy":[{"platinum":20,"quantity":1,"subtype":"radiant"}]},"error":null}"#,
        )
        .unwrap();
        assert_eq!(
            book.sell
                .iter()
                .map(|order| order.platinum)
                .collect::<Vec<_>>(),
            [37, 28]
        );
        assert_eq!(book.sell[0].per_trade, 2);
        assert_eq!(book.sell[1].rank, Some(0));
        assert_eq!(book.buy[0].subtype.as_deref(), Some("radiant"));
        assert!(!format!("{book:?}").contains("sample-user"));
        assert_eq!(
            parse_top_orders(br#"{"data":null,"error":{"code":"NOT_FOUND"}}"#),
            Err(MarketError::Remote)
        );
    }

    #[test]
    fn interactive_orders_keep_the_public_contact_on_its_own_listing() {
        let book = parse_contactable_orders(br#"{"data":{"sell":[
            {"platinum":30,"quantity":8,"perTrade":2,"user":{"ingameName":"Tenno-1","status":"ingame"}},
            {"platinum":3,"quantity":1,"user":{"ingameName":"fake /w","status":"online"}}
        ],"buy":[]},"error":null}"#).unwrap();
        assert_eq!(book.sell[0].player.as_deref(), Some("Tenno-1"));
        assert_eq!(book.sell[0].status, Some("ingame"));
        assert_eq!(book.sell[0].per_trade, 2);
        assert_eq!(book.sell[1].player, None);
        assert_eq!(book.sell[1].status, Some("online"));
    }

    #[test]
    fn validates_variant_queries_and_excludes_other_variants_from_quotes() {
        let catalog = MarketCatalog::parse(
            br#"{"data":[
            {"slug":"fixture","maxRank":10,"subtypes":["regular","atragraph"]}
        ]}"#,
        )
        .unwrap();
        let item = catalog.by_slug("fixture").unwrap();
        let filters = OfferFilters {
            rank: Some(0),
            subtype: Some("regular".into()),
        };
        assert!(filters
            .url(item)
            .unwrap()
            .ends_with("?rank=0&subtype=regular"));
        assert!(OfferFilters {
            rank: Some(11),
            ..filters.clone()
        }
        .url(item)
        .is_none());
        assert!(OfferFilters {
            subtype: Some("radiant".into()),
            ..filters.clone()
        }
        .url(item)
        .is_none());
        let orders = parse_top_orders(
            br#"{"data":{"buy":[],"sell":[
            {"platinum":2,"quantity":1,"rank":0,"subtype":"regular"},
            {"platinum":3,"quantity":1,"rank":10,"subtype":"regular"},
            {"platinum":4,"quantity":1,"rank":0,"subtype":"atragraph"},
            {"platinum":5,"quantity":1,"subtype":"regular"}
        ]}}"#,
        )
        .unwrap();
        let matching: Vec<_> = orders
            .sell
            .into_iter()
            .filter(|order| filters.matches(order))
            .map(|order| order.platinum)
            .collect();
        assert_eq!(matching, [2]);
    }
}
