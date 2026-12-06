export function baroOffersForVisit(catalog, visit, stock) {
  if (!visit) return catalog;
  const known = new Map(catalog.map(offer => [offer.id, offer.owned]));
  const owned = new Set(stock?.ids ?? []);
  return visit.offers.map(offer => ({
    ...offer,
    current: false,
    lastSeen: visit.activation,
    owned: known.get(offer.id) ?? (owned.has(offer.id) ? true : stock?.available ? false : null),
  }));
}
