export function baroLastSeen(data, id, now = Date.now()) {
  const canonical = id?.replace(/^\/Lotus\/StoreItems\//, '/Lotus/');
  const seen = data?.history?.rows?.find(row => row.id === canonical)?.lastSeen;
  return Number.isSafeInteger(seen) && seen > 0 && seen <= now ? seen : null;
}
