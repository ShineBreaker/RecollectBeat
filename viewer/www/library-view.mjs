// DOM view for the song library panel.
//
// This module owns filter controls, card list rendering and row interaction. Loading a chart or
// changing playback state remains in the page and is exposed through the two callbacks below.

const DEFAULT_FILTERS = Object.freeze({ query: '', version: '', diff: '', sort: 'title' });

export function normalizeFilters(filters = {}) {
  return {
    query: String(filters.query ?? ''),
    version: String(filters.version ?? ''),
    diff: String(filters.diff ?? ''),
    sort: String(filters.sort ?? DEFAULT_FILTERS.sort),
  };
}

export class LibraryView {
  constructor({
    catalog,
    cardView,
    columns,
    list,
    empty,
    count,
    controls,
    summary = {},
    getBrowse,
    getSelection,
    onMarkSelection,
    onSelect,
    onDecide,
    documentRef = globalThis.document,
    requestFrame = globalThis.requestAnimationFrame,
  }) {
    this.catalog = catalog;
    this.cardView = cardView;
    this.columns = columns;
    this.list = list;
    this.empty = empty;
    this.count = count;
    this.controls = controls;
    this.summary = summary;
    this.getBrowse = getBrowse;
    this.getSelection = getSelection;
    this.onMarkSelection = onMarkSelection;
    this.onSelect = onSelect;
    this.onDecide = onDecide;
    this.document = documentRef;
    this.requestFrame = requestFrame
      ? requestFrame.bind(globalThis)
      : (callback) => setTimeout(callback, 0);
    this.filters = normalizeFilters();
    this.renderQueued = false;
  }

  bind() {
    this.controls.search.addEventListener('input', () => {
      this.filters.query = this.controls.search.value;
      this.scheduleRender();
    });
    this.controls.version.addEventListener('change', () => {
      this.filters.version = this.controls.version.value;
      this.scheduleRender();
    });
    this.controls.diff.addEventListener('change', () => {
      this.filters.diff = this.controls.diff.value;
      this.scheduleRender();
    });
    this.controls.sort.addEventListener('change', () => {
      this.filters.sort = this.controls.sort.value;
      this.scheduleRender();
    });
    this.controls.reset.addEventListener('click', () => {
      this.resetFilters();
    });

    this.list.addEventListener('click', (event) => {
      const song = this.songFromEvent(event);
      if (song) this.onSelect(song);
    });
    this.list.addEventListener('dblclick', (event) => {
      const song = this.songFromEvent(event);
      if (!song) return;
      if (this.getBrowse()?.id !== song.id) this.onSelect(song);
      this.onDecide();
    });
    this.list.addEventListener('keydown', (event) => {
      if (event.key !== 'Enter' && event.key !== ' ') return;
      const song = this.songFromEvent(event);
      if (!song) return;
      event.preventDefault();
      if (event.key === 'Enter' && this.getBrowse()?.id === song.id) this.onDecide();
      else this.onSelect(song);
    });
  }

  setFilters(filters, { render = false } = {}) {
    this.filters = normalizeFilters({ ...this.filters, ...filters });
    this.controls.search.value = this.filters.query;
    this.controls.version.value = this.filters.version;
    this.controls.diff.value = this.filters.diff;
    this.controls.sort.value = this.filters.sort;
    if (render) this.render();
  }

  resetFilters() {
    this.setFilters(DEFAULT_FILTERS);
    this.scheduleRender();
  }

  filteredCount() {
    return this.catalog.filtered(this.filters).length;
  }

  updateCatalogSummary(loaded) {
    if (!this.summary.source || !this.summary.stats) return;
    if (loaded.source === 'arcade') {
      this.summary.source.textContent = loaded.data.data_version || '原版曲库';
      this.summary.stats.textContent = `${this.catalog.songs.length} 首 · ${this.catalog.chartCount()} 谱面 · ${this.catalog.jacketCount()} 曲绘 · ${this.catalog.audioCount()} 音频 · ${this.catalog.type4ChartCount()} type 4`;
    } else if (loaded.source === 'files') {
      this.summary.source.textContent = '文件列表';
      this.summary.stats.textContent = `${this.catalog.songs.length} 个 JSON（未导出原版曲库）`;
    } else {
      // Static hosting: the file picker and drag/drop remain the entry points.
      this.summary.source.textContent = '';
      this.summary.stats.textContent = '未导出曲库';
    }
  }

  render() {
    this.columns?.cancel();
    const songs = this.catalog.filtered(this.filters);
    const fragment = this.document.createDocumentFragment();
    for (const song of songs) {
      fragment.appendChild(this.cardView.create(song, this.getBrowse(), this.getSelection()));
    }
    this.list.replaceChildren(fragment);
    this.empty.classList.toggle('hidden', songs.length > 0);
    const filtered = this.filters.query || this.filters.version || this.filters.diff;
    this.count.textContent = filtered
      ? `${songs.length} / ${this.catalog.songs.length} 首`
      : `${this.catalog.songs.length} 首`;
    this.markSelection();
    this.requestFrame(() => {
      for (const row of this.list.children) {
        this.squeezeText(row.querySelector('.song-title'));
        this.squeezeText(row.querySelector('.song-artist'));
      }
    });
  }

  scheduleRender() {
    if (this.renderQueued) return;
    this.renderQueued = true;
    this.requestFrame(() => {
      this.renderQueued = false;
      this.render();
    });
  }

  syncSelection(songId) {
    this.markSelection();
    this.refresh(songId);
  }

  refresh(songId) {
    const song = this.catalog.findSong(songId);
    const row = this.rowFor(songId);
    if (song && row) this.cardView.update(row, song, this.getBrowse(), this.getSelection());
  }

  reveal(songId) {
    const row = this.rowFor(songId);
    if (row) this.columns.reveal(row);
  }

  markSelection() {
    const selected = this.getBrowse();
    let active = null;
    for (const row of this.list.children) {
      const matches = Boolean(selected && row.dataset.song === selected.id);
      row.classList.toggle('active', matches);
      if (matches) active = row;
    }
    this.onMarkSelection?.(active);
  }

  songFromEvent(event) {
    const row = event.target.closest('.song');
    if (!row) return null;
    return this.catalog.findSong(row.dataset.song);
  }

  rowFor(songId) {
    const escaped = this.document.defaultView?.CSS?.escape
      ? this.document.defaultView.CSS.escape(songId)
      : String(songId).replace(/["\\]/g, '\\$&');
    return this.list.querySelector(`.song[data-song="${escaped}"]`);
  }

  squeezeText(element) {
    if (!element) return;
    element.style.transform = '';
    const overflow = element.scrollWidth - element.clientWidth;
    if (overflow <= 0) return;
    const ratio = Math.max(0.55, element.clientWidth / element.scrollWidth);
    element.style.transform = `scaleX(${ratio.toFixed(3)})`;
  }
}
