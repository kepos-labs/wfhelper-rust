import { marketSubtypeName } from './marketFavorites.js';

export function marketWhisper(name, side, listing) {
  if (!listing.player) return '';
  const rank = listing.rank == null ? '' : ` · rang ${listing.rank}`;
  const variant = listing.subtype ? ` · ${marketSubtypeName(listing.subtype)}` : '';
  const stars = listing.amber_stars == null && listing.cyan_stars == null ? '' :
    ` · étoiles ambre ${listing.amber_stars ?? '?'} et cyan ${listing.cyan_stars ?? '?'}`;
  return `/w ${listing.player} Bonjour ! Je souhaite ${side === 'sell' ? 'acheter' : 'vendre'} ` +
    `${listing.per_trade} × ${name}${rank}${variant}${stars} pour ${listing.platinum} platines (warframe.market).`;
}

export const unitPrice = row => row.platinum / row.per_trade;

export function rankedOffers(book, side, rank, live, mode) {
  const direction = side === 'sell' ? 1 : -1;
  return (book?.[side] ?? []).filter(row => row.rank === rank &&
    (!live || row.status === 'ingame' || row.status === 'online')).sort((a,b) => {
      if (mode === 'quantity') return b.quantity - a.quantity;
      if (mode === 'name') return (a.player ?? '').localeCompare(b.player ?? '');
      return direction * (mode === 'best' ? 1 : -1) * (unitPrice(a) - unitPrice(b));
    });
}
