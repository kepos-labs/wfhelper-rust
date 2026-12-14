const number = new Intl.NumberFormat('fr-FR');

export function reservationLabel(reserved = 0n, missing = 0n) {
  const label = number.format(reserved) + (reserved === 1n ? ' réservé' : ' réservés');
  return missing > 0n ? label + ' · ' + number.format(missing) + (missing === 1n ? ' manquant' : ' manquants') : label;
}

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

// WFHelper 06fa6897, src/lib/inventory/safetyRules.ts (MIT).
// Protection floors can cover the same stock, so only the largest binds.
export function stockProtection(item, {
  protections, defaultReserve = 0, foundry = null, mastery = null, partFacts = new Map(),
}) {
  const { id, quantity, parts, protection } = item;
  const floors = [];
  const unknown = [];
  const keep = (reason, count) => { if (count > 0n) floors.push([reason, count]); };
  keep('manual', reservedCopies(quantity, protections.get(protectionKey(item)), defaultReserve));
  if (parts) {
    let remaining = quantity;
    for (const part of parts) {
      const required = BigInt(part.required);
      if (required <= 0n) {
        unknown.push('component');
        continue;
      }
      const component = stockProtection({
        id: part.id, quantity: BigInt(part.owned), protection: partFacts.get(part.id),
      }, { protections, defaultReserve, foundry, mastery });
      if (component.free === null) unknown.push('component');
      const possible = (BigInt(part.owned) - component.reserved) / required;
      if (possible < remaining) remaining = possible;
    }
    keep('component', quantity - remaining);
  } else {
    if (!protection?.equipment_complete) unknown.push('equipment');
    keep('equipment', BigInt(protection?.equipment_reserved ?? 0));
    if (protection?.mastery_pending) keep('last-copy', 1n);
    if (protection?.tradable === false) keep('untradable', quantity);
    if (protection?.tradable == null) unknown.push('tradability');
    for (const [reason, records] of [['foundry', foundry], ['mastery', mastery]]) {
      if (!records) unknown.push(reason);
      else keep(reason, records.get(id)?.reserved ?? 0n);
    }
  }
  const highest = floors.reduce((max, [, count]) => count > max ? count : max, 0n);
  const reserved = highest < quantity ? highest : quantity;
  return {
    reserved,
    free: reserved === quantity || !unknown.length ? quantity - reserved : null,
    reasons: floors.filter(([, count]) => count === highest).map(([reason]) => reason),
    unknown: [...new Set(unknown)],
  };
}
