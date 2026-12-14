// Exact fingerprint identifiers from the upstream decoder. Unmapped identifiers remain visible.
const goals = new Map([
  ['RandomizedKill', 'Éliminer {n} ennemis.'],
  ['RandomizedKillPassengers', 'Éliminer {n} ennemis à bord d’un transport.'],
  ['RandomizedKillFallingPilots', 'Éliminer {n} pilotes par des tirs à la tête pendant leur chute.'],
  ['RandomizedFinisherKill', 'Éliminer {n} ennemis avec des attaques de finition.'],
  ['RandomizedHeadshot', 'Éliminer {n} ennemis par des tirs à la tête.'],
  ['RandomizedHeadshotGlide', 'Éliminer {n} ennemis par des tirs à la tête en une seule visée planée.'],
  ['RandomizedStyleKill', 'Éliminer {n} ennemis en glissant.'],
  ['RandomizedWallClingKillstreak', 'Éliminer {n} ennemis d’affilée en courant ou en restant accroché à un mur, sans toucher le sol.'],
  ['RandomizedHeadshotUnawareBallistas', 'Éliminer {n} Ballistas Tusk non alertées par des tirs à la tête.'],
  ['RandomizedKillSentients', 'Porter le coup fatal à {n} Sentients.'],
  ['RandomizedLongRangeSniper', 'Éliminer {n} ennemis par des tirs à la tête à 75 m ou plus.'],
  ['RandomizedSkiffArcher', 'Détruire {n} Dargyns en vol avec un arc.'],
  ['RandomizedAntiAntiAir', 'Détruire {n} tourelles Vruush en Archwing sans mourir ni tomber à terre.'],
  ['RandomizedFlyingHeadshotSeries', 'Réussir {n} tirs à la tête consécutifs en Archwing dans les Plaines d’Eidolon.'],
  ['RandomizedFindCaches', 'Trouver {n} caches.'],
  ['RandomizedFindRareMedallions', 'Ramasser {n} médaillons de syndicat.'],
  ['RandomizedFisherman', 'Attraper {n} poissons sans rater un lancer.'],
  ['SustainMeleeComboThree', 'Maintenir un multiplicateur de combo de mêlée de ×6 pendant 30 s.'],
  ['HighSurvivalPacifist', 'Terminer une Survie de niveau 30 ou plus sans éliminer d’ennemi.'],
  ['HighExterminationUndetected', 'Terminer une Extermination de niveau 30 ou plus sans se faire repérer.'],
  ['HighPerfectDefense', 'Terminer une Défense de niveau 30 ou plus sans que l’objectif subisse de dégâts.'],
  ['HighSoloInterceptionHobbled', 'Terminer en solo une Interception de niveau 30 ou plus avec une Clé Dragon Entravée.'],
  ['LimitedSynthesis', 'Synthétiser une cible de Simaris sans piège ni pouvoir avec une Clé Dragon Entravée.'],
  ['PlainsTimedVariety', 'Attraper un poisson, extraire une gemme ou un minerai et éliminer un ennemi en 30 s.'],
  ['KahlMissions', 'Terminer {n} missions de Kahl.'],
]);

const conditions = new Map([
  ['ResetOnDamageTaken', 'Sans subir de dégâts'],
  ['ResetOnDowned', 'Sans mourir ni tomber à terre'],
  ['ResetOnMissionFailure', 'Sans échouer à une mission'],
  ['ResetOnAlarmRaised', 'Sans déclencher d’alarme'],
  ['ResetOnAllyDowned', 'Sans qu’un allié tombe à terre'],
  ['ResetOnDisrupt', 'Sans subir de statut Magnétique'],
  ['ResetOnGearAirSupport', 'Sans utiliser de soutien aérien'],
  ['ResetOnGearAmmoRestores', 'Sans utiliser de consommable de munitions'],
  ['ResetOnGearCipher', 'Sans utiliser de décodeur'],
  ['ResetOnGearEnergyRestores', 'Sans utiliser de consommable d’énergie'],
  ['ResetOnGearHealthRestores', 'Sans utiliser de consommable de santé'],
  ['ResetOnGearShieldRestores', 'Sans utiliser de consommable de bouclier'],
  ['ResetOnProc', 'Sans subir d’effet de statut'],
  ['ResetOnNewDay', 'En une journée'],
  ['EquippedDamageDebuffKey', 'Avec une Clé Dragon Éteinte équipée'],
  ['EquippedHealthDebuffKey', 'Avec une Clé Dragon Saignante équipée'],
  ['EquippedShieldDebuffKey', 'Avec une Clé Dragon Déclinante équipée'],
  ['EquippedSpeedDebuffKey', 'Avec une Clé Dragon Entravée équipée'],
  ['SoloPlayer', 'Seul ou en mode Solo'],
  ['PetPresent', 'Avec un compagnon actif'],
  ['SentinelPresent', 'Avec une sentinelle active'],
  ['Invisible', 'En étant invisible'],
  ['AimGliding', 'En visée planée'],
  ['Sliding', 'En glissant'],
  ['Undetected', 'Sans être repéré'],
]);

function suffix(value) {
  return value?.split('/').filter(Boolean).at(-1) ?? null;
}

// Electron's veiledRivenGroups groups the objective independently of its
// target count, complication and weapon category. Keep stacks separate.
export function groupVeiledRivens(rows) {
  const groups = new Map();
  for (const row of rows) {
    if (row.filter !== 'veiled' || row.state === 'Pile voilée') continue;
    const type = suffix(row.challenge?.kind)?.replace(/^DJ(?=Randomized)/, '') ?? null;
    if (!groups.has(type)) {
      const label = goals.get(type)?.replace('{n} ', 'des ').replace(/\.$/, '') ?? type ?? 'Aucun défi assigné';
      groups.set(type, { type, label, entries: [] });
    }
    groups.get(type).entries.push(row);
  }
  return [...groups.values()].sort((a, b) =>
    Number(!a.type) - Number(!b.type) || b.entries.length - a.entries.length || a.label.localeCompare(b.label, 'fr'));
}

export function describeRivenChallenge(challenge) {
  const type = suffix(challenge.kind);
  const template = type && goals.get(type.replace(/^DJ(?=Randomized)/, ''));
  const condition = suffix(challenge.complication);
  const progress = challenge.progress ?? null;
  const required = challenge.required ?? null;
  return {
    goal: template?.replace('{n}', required ?? '?') ?? (type ? `Défi non répertorié · ${type}` : 'Objectif indisponible'),
    condition: condition ? conditions.get(condition) ?? `Contrainte non répertoriée · ${condition}` : null,
    progress,
    required,
    fraction: progress !== null && required > 0 ? Math.min(progress / required, 1) : null,
  };
}
