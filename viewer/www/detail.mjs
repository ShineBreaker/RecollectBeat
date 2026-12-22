// DOM view for the selected song and difficulty.
//
import { createDifficultyDigits, difficultyFamily } from './difficulty.mjs';
import { installUiFallback } from './skin.mjs';
import { t } from './i18n.mjs';

// Orb <span>s carry their art as a CSS background, so they can use the same layering as
// style.css: the exported arcade PNG on top, the in-repo SVG underneath. The SVG is fully
// covered whenever the arcade export exists.
function layeredOrbBackground(uiUrl, name) {
  const png = uiUrl(`main_dif_base_${name}`);
  const svg = png.replace(/\/skin\/ui\/([^/]+)\.png$/, '/ui/$1.svg');
  return `url("${png}"), url("${svg}")`;
}

// This module owns the arcade-style difficulty slots, stacked HARD/WHITE HARD presentation,
// detail artwork and BPM lookup. Playback and selection state remain in the page and are exposed
// through the small callbacks below.

export class DetailView {
  constructor({
    catalog,
    coverUrl,
    uiUrl,
    diffNames,
    getBrowse,
    getLoaded,
    getTrackMeta,
    onBrowseChange,
    onDecide,
    documentRef = globalThis.document,
  }) {
    this.catalog = catalog;
    this.coverUrl = coverUrl;
    this.uiUrl = uiUrl;
    this.diffNames = diffNames;
    this.getBrowse = getBrowse;
    this.getLoaded = getLoaded;
    this.getTrackMeta = getTrackMeta;
    this.onBrowseChange = onBrowseChange;
    this.onDecide = onDecide;
    this.document = documentRef;
  }

  element(id) {
    return this.document.getElementById(id);
  }

  render() {
    const browse = this.getBrowse();
    const song = browse ? this.catalog.findSong(browse.id) : null;
    const detail = this.element('detail');
    detail.classList.toggle('empty-detail', !song);
    this.element('decide').disabled = !song;
    this.element('analyzeChart').disabled = !song;

    const diffnameImg = this.element('detailDiffname');
    const jacketBox = this.element('detailJacket');
    jacketBox.replaceChildren();
    if (song) {
      const jacketUrl = this.coverUrl(song);
      if (jacketUrl) {
        const img = this.document.createElement('img');
        img.alt = '';
        img.src = jacketUrl;
        img.addEventListener('error', () => img.remove());
        jacketBox.appendChild(img);
      }
      this.element('detailTitle').textContent = song.title;
      this.element('detailArtist').textContent = song.artist || '—';
      this.element('detailBpm').textContent = '…';
      this.fillBpm(song, browse.diff);
      // 原版大字: WHITE HARD 就是紫色的 HARD,文件名后缀是 wh
      const nameKey = ['b', 'm', 'h'].includes(browse.diff) ? browse.diff : 'wh';
      installUiFallback(diffnameImg);
      diffnameImg.src = this.uiUrl(`main_dif_${nameKey}`);
      diffnameImg.alt = this.diffNames[browse.diff] || '';
      diffnameImg.classList.remove('hidden');
    } else {
      this.element('detailTitle').textContent = t('detail.select_song');
      this.element('detailArtist').textContent = '—';
      this.element('detailBpm').textContent = '—';
      diffnameImg.classList.add('hidden');
    }

    // 原版只有三个宝珠槽: BASIC / MEDIUM / HARD。WHITE HARD 不是第四个槽,
    // 而是 HARD 槽的切换态——再点一次已选中的 HARD 宝珠在两者之间翻转。
    const orbs = this.element('detailOrbs');
    orbs.replaceChildren();
    if (!song) return;
    const slots = [
      { diffs: ['b'], name: 'b' },
      { diffs: ['m'], name: 'm' },
      { diffs: ['h', 'w'], name: 'h' },
    ];
    if (!slots.some(({ diffs }) => diffs.some((diff) => song.charts[diff])) && song.charts.x) {
      slots[2] = { diffs: ['x'], name: 'h' };
    }
    for (const slot of slots) {
      const available = slot.diffs.filter((diff) => song.charts[diff]);
      const current = available.includes(browse.diff);
      // HARD 槽未选中时总是显示红色 HARD;只有选中后循环到 WHITE HARD 才变白紫
      const shownDiff = current
        ? browse.diff
        : slot.diffs[0] && song.charts[slot.diffs[0]]
          ? slot.diffs[0]
          : available[0];
      const chart = shownDiff ? song.charts[shownDiff] : null;
      const key = difficultyFamily(shownDiff ?? slot.diffs[0]);
      // 有 WHITE HARD 的曲子,HARD 槽交错叠放两颗宝珠:备用珠缩小退到左后方露出一截,
      // 一眼可知还有另一个难度(原版做法)。前台珠全尺寸,选中哪个哪个在前。
      const stacked = slot.name === 'h' && song.charts.h && song.charts.w;
      const frontDiff = stacked && current && browse.diff === 'w' ? 'w' : 'h';
      const backDiff = frontDiff === 'w' ? 'h' : 'w';

      const orb = this.document.createElement('button');
      orb.type = 'button';
      orb.className = `dslot ${key}${stacked ? ' stacked' : ''}`;
      orb.dataset.diff = shownDiff ?? slot.diffs[0];
      orb.disabled = !chart;
      orb.classList.toggle('available', Boolean(chart));
      orb.classList.toggle('current', current);
      const difficultyName = this.diffNames[shownDiff] || shownDiff;
      orb.title = chart
        ? t('detail.diff_title_level', { difficulty: difficultyName, level: chart.level ?? '?' })
        : t('detail.diff_title_missing', { difficulty: this.diffNames[slot.diffs[0]] || slot.diffs[0] });

      if (stacked) {
        const backChart = song.charts[backDiff];
        const backKey = difficultyFamily(backDiff);
        const back = this.document.createElement('span');
        back.className = 'dslot-back';
        back.title = t('detail.diff_title_level', {
          difficulty: this.diffNames[backDiff] || backDiff,
          level: backChart.level ?? '?',
        });
        const backBanner = this.document.createElement('img');
        backBanner.className = 'dslot-back-banner';
        backBanner.alt = '';
        installUiFallback(backBanner);
        backBanner.src = this.uiUrl(`main_dif_title_${backKey === 'wh' ? 'wh' : backKey}`);
        back.appendChild(backBanner);
        const backBall = this.document.createElement('span');
        backBall.className = 'dslot-back-orb';
        backBall.style.backgroundImage = layeredOrbBackground(this.uiUrl, backKey);
        back.appendChild(backBall);
        const backDigits = createDifficultyDigits(this.document, this.uiUrl, backDiff, backChart.level);
        backDigits.classList.add('dslot-back-digits');
        back.appendChild(backDigits);
        orb.appendChild(back);
      }

      const banner = this.document.createElement('img');
      banner.className = 'dslot-banner';
      banner.alt = '';
      installUiFallback(banner);
      banner.src = this.uiUrl(`main_dif_title_${key === 'wh' ? 'wh' : slot.name}`);
      orb.appendChild(banner);

      const ball = this.document.createElement('span');
      ball.className = 'dslot-orb';
      ball.style.backgroundImage = layeredOrbBackground(this.uiUrl, key);
      orb.appendChild(ball);

      const digits = createDifficultyDigits(
        this.document,
        this.uiUrl,
        shownDiff ?? slot.diffs[0],
        chart?.level,
      );
      digits.classList.add('dslot-digits');
      orb.appendChild(digits);

      if (chart?.type4) {
        const mark = this.document.createElement('span');
        mark.className = 'lv-type4-mark';
        mark.title = t('common.switch_long');
        orb.appendChild(mark);
      }
      if (chart) {
        orb.addEventListener('click', (event) => {
          const currentBrowse = this.getBrowse();
          if (!currentBrowse || currentBrowse.id !== song.id) return;
          let next = available[0];
          if (available.includes(currentBrowse.diff)) {
            next = available[(available.indexOf(currentBrowse.diff) + 1) % available.length];
          }
          if (stacked) {
            // 点中后方露出的一截(前台珠左缘 0.3H 之前)直接选中那个难度,不必先翻过前台
            const rect = orb.getBoundingClientRect();
            if (event.clientX - rect.left < rect.height * 0.3 && currentBrowse.diff !== backDiff) {
              next = backDiff;
            }
          }
          this.onBrowseChange({ id: song.id, diff: next });
        });
        orb.addEventListener('dblclick', () => this.onDecide());
      }
      orbs.appendChild(orb);
    }
  }

  async fillBpm(song, diff) {
    const path = song.charts?.[diff]?.path;
    const box = this.element('detailBpm');
    const apply = (bpm) => {
      if (this.getBrowse()?.id === song.id) box.textContent = bpm != null ? String(Math.round(bpm)) : '—';
    };
    if (!path) {
      const loaded = this.getLoaded();
      const trackMeta = this.getTrackMeta();
      apply(trackMeta?.id === song.id ? loaded?.info?.start_bpm : null);
      return;
    }
    apply(await this.catalog.chartBpm(path));
  }
}
