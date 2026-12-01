// DOM view for song cards in the viewer library.
//
// This module owns card structure and difficulty-dependent decoration. Selection state and list
// filtering belong to the library view so card events can call back into the playback workflow.

import { DIFFS, DIFF_NAMES, preferredDiff } from './library.mjs';
import { createDifficultyDigits } from './difficulty.mjs';

export function availableDiffs(song) {
  const diffs = DIFFS.filter((diff) => song.charts[diff]);
  if (diffs.length === 0 && song.charts.x) diffs.push('x');
  return diffs;
}

export function displayedDiff(song, browse, selection) {
  if (browse?.id === song.id && song.charts[browse.diff]) return browse.diff;
  if (selection?.id === song.id && song.charts[selection.diff]) return selection.diff;
  return preferredDiff(song) ?? 'x';
}

export class SongCardView {
  constructor({ coverUrl, uiUrl, documentRef = globalThis.document }) {
    this.coverUrl = coverUrl;
    this.uiUrl = uiUrl;
    this.document = documentRef;
  }

  create(song, browse, selection) {
    const row = this.document.createElement('article');
    row.className = 'song';
    row.dataset.song = song.id;
    row.tabIndex = 0;
    row.setAttribute('role', 'listitem');

    const jacketUrl = this.coverUrl(song);
    if (jacketUrl) {
      const jacket = this.document.createElement('img');
      jacket.className = 'jacket';
      jacket.loading = 'lazy';
      jacket.alt = '';
      jacket.src = jacketUrl;
      jacket.addEventListener('error', () => {
        const placeholder = this.document.createElement('div');
        placeholder.className = 'jacket';
        jacket.replaceWith(placeholder);
      });
      row.appendChild(jacket);
    } else {
      const jacket = this.document.createElement('div');
      jacket.className = 'jacket';
      row.appendChild(jacket);
    }

    const main = this.document.createElement('div');
    main.className = 'song-main';
    const title = this.document.createElement('div');
    title.className = 'song-title';
    title.textContent = song.title;
    if (song.title_source === 'chart_stem') title.title = '原版曲名缺失，使用谱面文件名';
    const artist = this.document.createElement('div');
    artist.className = 'song-artist';
    artist.textContent = song.artist || '—';
    const meta = this.document.createElement('div');
    meta.className = 'song-meta';
    main.append(title, artist, meta);
    row.appendChild(main);

    const diffLabel = this.document.createElement('div');
    diffLabel.className = 'card-diff-label';
    row.appendChild(diffLabel);

    const orb = this.document.createElement('div');
    orb.className = 'card-orb';
    row.appendChild(orb);

    // browser.mjs 用 lv-type4 计数含开关长条的难度数;视觉上是宝珠右上角的金点。
    for (const diff of availableDiffs(song)) {
      if (!song.charts[diff]?.type4) continue;
      const mark = this.document.createElement('span');
      mark.className = 'lv-type4';
      mark.dataset.diff = diff;
      row.appendChild(mark);
    }

    this.update(row, song, browse, selection);
    return row;
  }

  update(row, song, browse, selection) {
    const diff = displayedDiff(song, browse, selection);
    const chart = song.charts[diff];
    row.classList.remove('diff-b', 'diff-m', 'diff-h', 'diff-w', 'diff-s', 'diff-x');
    row.classList.add(`diff-${diff}`);
    row.dataset.diff = diff;
    const orb = row.querySelector('.card-orb');
    orb.className = `card-orb ${diff}`;
    orb.classList.toggle('has-type4', Boolean(chart?.type4));
    const digits = createDifficultyDigits(this.document, this.uiUrl, diff, chart?.level);
    orb.replaceChildren(digits);
    const label = row.querySelector('.card-diff-label');
    label.className = `card-diff-label ${diff}`;
    label.textContent = diff === 'x' ? '' : DIFF_NAMES[diff] || diff;
  }
}
