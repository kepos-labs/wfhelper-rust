// Same sculpture catalogue and Maroo conversion as config/shared/ayatanEndo.ts.
// The standalone Tauri build does not install Electron's TypeScript dependencies.
const rows = [
  ['anasa', 2000, 0.5, 2, 2],
  ['kitha', 450, 3, 1, 4],
  ['hemakara', 450, 3, 1, 2],
  ['zambuka', 450, 3, 1, 2],
  ['chattraka', 450, 3, 1, 2],
  ['orta', 650, 2, 1, 3],
  ['vaya', 400, 2, 1, 2],
  ['piv', 375, 2, 1, 2],
  ['valana', 325, 2, 1, 2],
  ['sah', 300, 2, 1, 2],
  ['ayr', 325, 2, 0, 3]
];

const sculptures = new Map(rows.map(([slug, baseEndo, multiplier, maxAmber, maxCyan]) => [
  `ayatan_${slug}_sculpture`, { baseEndo, multiplier, maxAmber, maxCyan }
]));

export function ayatanSculpture(slug) {
  return sculptures.get(slug) ?? null;
}

function clampStars(stars, maximum) {
  return Number.isFinite(stars) ? Math.min(maximum, Math.max(0, Math.trunc(stars))) : 0;
}

export function ayatanListingValue(sculpture, listing) {
  const { baseEndo, multiplier, maxAmber, maxCyan } = sculpture;
  const amber = clampStars(listing.amber_stars, maxAmber);
  const cyan = clampStars(listing.cyan_stars, maxCyan);
  const bonus = multiplier * (amber + cyan) / (maxAmber + maxCyan);
  const endo = Math.round((baseEndo + 100 * amber + 50 * cyan) * (1 + bonus));
  const { platinum, per_trade: lot } = listing;
  const validLot = Number.isSafeInteger(lot) && lot > 0;
  return {
    stars: { amber, cyan },
    endo,
    endoPerPlatinum: validLot && Number.isFinite(platinum) && platinum > 0 ? endo * lot / platinum : null
  };
}
