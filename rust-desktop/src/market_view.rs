use crate::public_data;
use std::{
    sync::{mpsc, Arc},
    thread,
    time::{Duration, Instant},
};
use wfhelper_rust::market::{self, MarketCatalog, OfferFilters};

pub enum Request {
    Search(String),
    InventoryItem(String),
    Offers(String),
    FilteredOffers(String, OfferFilters),
}

pub struct Row {
    pub text: String,
    pub slug: Option<String>,
}

impl Row {
    fn info(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            slug: None,
        }
    }
}

pub struct Selection {
    pub slug: String,
    pub ranks: Option<u16>,
    pub subtypes: Vec<String>,
    pub filters: OfferFilters,
}

struct Results {
    rows: Vec<Row>,
    selection: Option<Selection>,
}

type Reply = (Option<Arc<MarketCatalog>>, Result<Results, String>);

#[derive(Default)]
pub struct MarketView {
    catalog: Option<Arc<MarketCatalog>>,
    job: Option<mpsc::Receiver<Reply>>,
    last_request: Option<Instant>,
    pub rows: Vec<Row>,
    pub status: String,
    pub selection: Option<Selection>,
}

impl MarketView {
    pub fn request(&mut self, request: Request) {
        if self.job.is_some() {
            return;
        }
        if self
            .last_request
            .is_some_and(|time| time.elapsed() < Duration::from_secs(1))
        {
            self.status = "Patiente une seconde avant la prochaine requête.".into();
            return;
        }
        let cached = self.catalog.clone();
        let filtering = matches!(&request, Request::FilteredOffers(..));
        let (send, receive) = mpsc::channel();
        match thread::Builder::new().spawn(move || {
            let catalog = cached.map_or_else(load_catalog, Ok);
            let reply = match catalog {
                Ok(catalog) => {
                    let result = run(&catalog, request);
                    (Some(catalog), result)
                }
                Err(error) => (None, Err(error)),
            };
            let _ = send.send(reply);
        }) {
            Ok(_) => {
                self.job = Some(receive);
                if !filtering {
                    self.selection = None;
                }
                self.rows.clear();
                self.status = "Consultation de warframe.market…".into();
            }
            Err(error) => self.status = format!("Consultation impossible · {error}"),
        }
    }

    pub fn is_loading(&self) -> bool {
        self.job.is_some()
    }

    pub fn poll(&mut self) -> bool {
        let Some(job) = &self.job else {
            return false;
        };
        let (catalog, result) = match job.try_recv() {
            Ok(reply) => reply,
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(mpsc::TryRecvError::Disconnected) => (None, Err("Consultation interrompue".into())),
        };
        self.job = None;
        self.last_request = Some(Instant::now());
        if let Some(catalog) = catalog {
            self.catalog = Some(catalog);
        }
        match result {
            Ok(result) => {
                self.status = if result.rows.is_empty() {
                    "Aucun objet échangeable trouvé.".into()
                } else if result.selection.is_none() {
                    "Sélectionne un objet pour afficher ses offres.".into()
                } else {
                    "warframe.market · Offres publiques des joueurs en ligne".into()
                };
                self.rows = result.rows;
                self.selection = result.selection;
            }
            Err(error) => self.status = error,
        }
        true
    }
}

fn load_catalog() -> Result<Arc<MarketCatalog>, String> {
    let bytes = public_data::fetch(market::ITEMS_URL, 8 * 1024 * 1024)?;
    MarketCatalog::parse(&bytes)
        .map(Arc::new)
        .map_err(|error| error.to_string())
}

fn run(catalog: &MarketCatalog, request: Request) -> Result<Results, String> {
    let (item, filters) = match request {
        Request::Search(query) => {
            let rows = catalog
                .search(&query, 100)
                .into_iter()
                .map(|item| Row {
                    text: item.name.clone(),
                    slug: Some(item.slug.clone()),
                })
                .collect();
            return Ok(Results {
                rows,
                selection: None,
            });
        }
        Request::InventoryItem(id) => (
            catalog.by_game_ref(&id).ok_or(
                "Cet objet n’a pas de correspondance unique. Recherche son nom dans le catalogue.",
            )?,
            OfferFilters::default(),
        ),
        Request::Offers(slug) => (
            catalog.by_slug(&slug).ok_or("Objet absent du catalogue.")?,
            OfferFilters::default(),
        ),
        Request::FilteredOffers(slug, filters) => (
            catalog.by_slug(&slug).ok_or("Objet absent du catalogue.")?,
            filters,
        ),
    };
    let url = filters
        .url(item)
        .ok_or("Cette variante est absente du catalogue.")?;
    let bytes = public_data::fetch(&url, 256 * 1024)?;
    let orders = market::parse_top_orders(&bytes).map_err(|error| error.to_string())?;
    let mut rows = vec![Row::info(item.name.clone())];
    for (title, mut orders) in [("Ventes", orders.sell), ("Achats", orders.buy)] {
        orders.retain(|order| filters.matches(order));
        rows.push(Row::info(title));
        if orders.is_empty() {
            rows.push(Row::info("Aucune offre en ligne"));
        }
        rows.extend(orders.into_iter().map(|order| {
            let mut line = format!("{} platines · stock ×{}", order.platinum, order.quantity);
            if order.per_trade > 1 {
                line.push_str(&format!(" · lot de {}", order.per_trade));
            }
            if let Some(rank) = order.rank {
                line.push_str(&format!(" · rang {rank}"));
            }
            if let Some(subtype) = order.subtype {
                line.push_str(&format!(" · {}", subtype_name(&subtype)));
            }
            Row::info(line)
        }));
    }
    Ok(Results {
        rows,
        selection: Some(Selection {
            slug: item.slug.clone(),
            ranks: item.max_rank,
            subtypes: item.subtypes.clone(),
            filters,
        }),
    })
}

pub fn subtype_name(subtype: &str) -> &str {
    match subtype {
        "intact" => "Intacte",
        "exceptional" => "Exceptionnelle",
        "flawless" => "Impeccable",
        "radiant" => "Radieuse",
        "regular" => "Standard",
        value => value,
    }
}
