const canonicalId = id => id?.replace(/^\/Lotus\/StoreItems\//, '/Lotus/');

export function baroLastSeen(data, id, now = Date.now()) {
  const canonical = canonicalId(id);
  const seen = data?.history?.rows?.find(row => row.id === canonical)?.lastSeen;
  return Number.isSafeInteger(seen) && seen > 0 && seen <= now ? seen : null;
}

export function baroCurrentOffer(data, id, now = Date.now()) {
  const canonical = canonicalId(id);
  const updated = data?.history?.updated;
  if (!canonical || !Number.isSafeInteger(updated) || updated > now) return null;
  return data.history.visits?.find(visit =>
    Number.isSafeInteger(visit.activation) && Number.isSafeInteger(visit.expiry) &&
    visit.activation > 0 && visit.activation <= updated && now < visit.expiry &&
    visit.offers?.some(offer => offer.id === canonical)
  ) ?? null;
}
