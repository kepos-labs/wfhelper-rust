export function foundryReservations(lines) {
  const result = new Map();
  for (const line of lines) {
    const needed = BigInt(line.needed);
    const missing = BigInt(line.missing);
    const covered = needed - missing;
    const current = result.get(line.id) ?? { needed: 0n, reserved: 0n, missing: 0n };
    result.set(line.id, {
      needed: current.needed + needed,
      reserved: current.reserved + covered,
      missing: current.missing + missing,
    });
  }
  return result;
}

export function setReservation(parts, reservations) {
  let possible = null;
  const components = parts.map((part) => {
    const owned = BigInt(part.owned);
    const required = BigInt(part.required);
    const reserved = reservations.get(part.id)?.reserved ?? 0n;
    if (required > 0n) {
      const after = (owned > reserved ? owned - reserved : 0n) / required;
      if (possible === null || after < possible) possible = after;
    }
    return { ...part, reserved };
  });
  return { possible, components };
}

export const MAX_SPARE = 999;
export const protectionKey = (item) => JSON.stringify([item.parts ? 'set' : 'item', item.id]);
const validSpare = (value) => Number.isInteger(value) && value >= 0 && value <= MAX_SPARE;
export const readDefaultReserve = (value) => validSpare(value) ? value : 0;
export const effectiveReserve = (protection, defaultReserve) => protection?.spare ?? defaultReserve;

export function readProtections(value) {
  const protections = new Map();
  if (!Array.isArray(value)) return protections;
  for (const row of value) {
    if (!Array.isArray(row) || row.length !== 4) continue;
    const [type, id, locked, spare] = row;
    if (!['item', 'set'].includes(type) || typeof id !== 'string' || !id.startsWith('/Lotus/') ||
        id.length > 500 || typeof locked !== 'boolean' || (spare !== null && !validSpare(spare))) continue;
    if (locked || spare !== null) protections.set(JSON.stringify([type, id]), { locked, spare });
  }
  return protections;
}

export function writeProtections(protections) {
  return [...protections].map(([key, { locked, spare }]) => [...JSON.parse(key), locked, spare]);
}

function reservedCopies(owned, protection, defaultReserve) {
  const spare = BigInt(effectiveReserve(protection, defaultReserve));
  return protection?.locked || spare > owned ? owned : spare;
}

export function manualReservation(item, protections, defaultReserve = 0) {
  const reserved = reservedCopies(item.quantity, protections.get(protectionKey(item)), defaultReserve);
  if (!item.parts) return { reserved, free: item.quantity - reserved };
  const partProtection = new Map(item.parts.map((part) => [part.id, {
    reserved: reservedCopies(BigInt(part.owned), protections.get(protectionKey(part)), defaultReserve),
  }]));
  const partFree = setReservation(item.parts, partProtection).possible ?? 0n;
  const setFree = item.quantity - reserved;
  const free = partFree < setFree ? partFree : setFree;
  return { reserved: item.quantity - free, free };
}
