import { foundryReservations, manualReservation, readDefaultReserve, readProtections } from './inventoryReservations.js';

export function sacrificeProtection(item, savedProtections, savedReserve) {
  if (!Number.isSafeInteger(item.owned) || item.owned < 0) return null;
  const protections = readProtections(JSON.parse(savedProtections ?? '[]'));
  const reserve = readDefaultReserve(Number(savedReserve ?? '0'));
  return manualReservation({ id: item.id, quantity: BigInt(item.owned) }, protections, reserve);
}

export function sacrificeReservation(report, id, revision) {
  if (!revision || report?.revision !== revision || report.incomplete) return null;
  const exact = report.lines.filter(line => line.id === id);
  const { reserved, missing } = foundryReservations(exact).get(id) ?? { reserved: 0n, missing: 0n };
  return { reserved, missing };
}
