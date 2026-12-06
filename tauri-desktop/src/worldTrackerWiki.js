// Canonical article titles from the WFHelper 2.1.1 built-in tracker definitions.
const articles = new Map(Object.entries({
  sortie: 'Sortie',
  incursions: 'Steel Path',
  simaris: 'Cephalon Simaris',
  standing: 'Syndicate',
  focus: 'Focus',
  archonHunt: 'Archon Hunt',
  circuitNormal: 'The Circuit',
  circuitSteel: 'The Circuit',
  netracells: 'Netracell',
  archimedeaLab: 'Deep Archimedea',
  archimedeaHex: 'Temporal Archimedea',
  kahl: "Kahl's Garrison",
  clem: 'Clem',
  ayatan: 'Maroo',
  descendiaNormal: 'The Descendia',
  descendiaSteel: 'The Descendia',
  calendar1999: '1999 Calendar',
  steel: 'Teshin',
  palladino: 'Palladino',
  acrithis: 'Acrithis',
  bird3: 'Bird 3',
  yonta: 'Archimedean Yonta',
  baro: "Baro Ki'Teer",
  varzia: 'Prime Resurgence',
  darvo: 'Darvo',
  coda: 'Coda Weapons',
  tenet: 'Ergo Glast',
}));

export function trackerWikiArticle(id) {
  return articles.get(id);
}
