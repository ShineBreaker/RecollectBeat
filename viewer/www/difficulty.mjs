// Shared difficulty visual mapping for viewer DOM views.
//
// Card and detail views use the same baked level glyphs. This module owns the family mapping and
// element construction so a change to the skin naming scheme has one migration point.

import { installUiFallback } from './skin.mjs';

export function difficultyFamily(diff) {
  return diff === 'b' || diff === 'm' || diff === 'h' ? diff : 'wh';
}

export function createDifficultyDigits(documentRef, uiUrl, diff, level) {
  const holder = documentRef.createElement('span');
  holder.className = 'lv-digits';
  if (!Number.isFinite(level) || level < 1 || level > 15) return holder;
  const family = difficultyFamily(diff);
  const img = documentRef.createElement('img');
  img.alt = String(level);
  installUiFallback(img);
  img.src = uiUrl(`main_difas_${family}_${String(level - 1).padStart(2, '0')}`);
  holder.appendChild(img);
  return holder;
}
