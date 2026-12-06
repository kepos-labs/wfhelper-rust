export const worldDate = new Intl.DateTimeFormat('fr-FR', { dateStyle: 'short', timeStyle: 'medium' });

export function remaining(end, now) {
  if (end <= now) return 'Échéance passée · actualise le relevé';
  const minutes = Math.ceil((end - now) / 60000);
  if (minutes < 60) return minutes + ' min';
  const hours = Math.floor(minutes / 60);
  return hours < 24 ? hours + ' h ' + minutes % 60 + ' min' :
    Math.floor(hours / 24) + ' j ' + hours % 24 + ' h';
}
