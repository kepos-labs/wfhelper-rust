export function baroOffersForVisit(catalog, visit, stock) {
  if (!visit) return catalog;
  const known = new Map(catalog.map(offer => [offer.id, offer.owned]));
  const owned = new Set(stock?.ids ?? []);
  return visit.offers.map(offer => ({
    ...offer,
    current: false,
    lastSeen: visit.activation,
    owned: known.get(offer.id) ?? (owned.has(offer.id) ? true : stock?.available && offer.id.startsWith('/Lotus/') ? false : null),
  }));
}

export function baroBudget(offers, favorites, stock) {
  const currencies = ['ducats', 'credits'];
  const totals = { ducats: 0, credits: 0 };
  const unknown = new Set();
  let absent = 0;
  let unknownOffers = 0;
  for (const offer of offers) {
    const quantity = favorites[offer.id]?.quantity ?? 0;
    if (!quantity) continue;
    if (!offer.current) {
      absent++;
      continue;
    }
    if (currencies.some(currency => offer[currency] == null)) unknownOffers++;
    for (const currency of currencies) {
      if (offer[currency] == null) unknown.add(currency);
      else totals[currency] += offer[currency] * quantity;
    }
  }

  return {
    ...Object.fromEntries(currencies.map(currency => {
      const total = unknown.has(currency) ? null : totals[currency];
      const balance = stock?.[currency] ?? null;
      const shortfall = total == null || balance == null ? null : Math.max(0, total - balance);
      return [currency, { total, balance, shortfall }];
    })),
    absent,
    unknownOffers,
  };
}
