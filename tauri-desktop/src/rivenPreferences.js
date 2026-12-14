import { choice } from './viewPreferences.js';
import { gradeFamilies } from './rivenFilters.js';

export const grades = ['S', 'A+', 'A', 'A-', 'B+', 'B', 'B-', 'C+', 'C', 'C-', 'F'];

export function rivenPreferences(view, saved) {
  // Voilés has no attribute or grade controls. Never hide its rows with an inherited filter.
  const veiled = view === 'veiled';
  return {
    category: choice(saved.category, ['', 'Fusil', 'Fusil à pompe', 'Pistolet', 'Mêlée', 'Arch-fusil', 'Kitgun', 'Zaw', 'Type inconnu']),
    sort: choice(saved.sort, ['name', 'grade', 'rerolls']),
    statSign: veiled ? '' : choice(saved.statSign, ['', 'bonus', 'malus']),
    grade: veiled ? '' : choice(saved.grade, ['', ...gradeFamilies]),
    attributeGrade: veiled ? '' : choice(saved.attributeGrade, ['', ...grades]),
  };
}
