// Library data boundary for the browser viewer.
//
// This module owns the read-only library endpoints, song normalization, resource URLs, and
// catalog queries. It deliberately has no DOM or playback state so the page can keep those
// concerns local to main.js and the same catalog behavior can be tested with an injected fetch.

export const DIFFS = ['b', 'm', 'h', 's', 'w'];

export const DIFF_NAMES = {
  b: 'BASIC',
  m: 'MEDIUM',
  h: 'HARD',
  s: 'SPECIAL',
  w: 'WHITE HARD',
};

const PREFERRED_DIFFS = ['h', 'w', 'm', 'b', 's'];
const collator = new Intl.Collator('ja', { numeric: true, sensitivity: 'base' });

export function chartApiUrl(path) {
  return '/api/chart?path=' + encodeURIComponent(path);
}

export function coverUrl(song) {
  if (song?.cover && song.dir) return '/library/cover/' + encodeURIComponent(song.dir);
  if (song?.jacket) return '/library/jacket/' + encodeURIComponent(song.jacket) + '.png';
  return null;
}

export function audioUrl(song) {
  if (!song?.audio || !song.dir) return null;
  return '/library/audio/' + encodeURIComponent(song.dir) + '.ogg';
}

export function sfxUrl(file) {
  return '/library/sfx/' + encodeURIComponent(file);
}

export function prepareSong(song) {
  const charts = song?.charts || {};
  const levels = Object.values(charts)
    .map((chart) => chart.level)
    .filter((level) => Number.isFinite(level));
  const hasType4 = Object.values(charts).some((chart) => chart.type4);
  const search = [
    song.title,
    song.artist,
    song.id,
    song.version_name,
    hasType4 ? 'type4 type 4 switch long' : '',
    ...Object.values(charts).map((chart) => chart.path),
  ]
    .filter(Boolean)
    .join(' ')
    .toLocaleLowerCase();
  return {
    ...song,
    charts,
    search,
    hasType4,
    hasAudio: Boolean(song.audio),
    maxLevel: levels.length ? Math.max(...levels) : 0,
  };
}

export function preferredDiff(song) {
  for (const diff of PREFERRED_DIFFS) {
    if (song?.charts?.[diff]) return diff;
  }
  return Object.keys(song?.charts || {})[0] ?? null;
}

/// Difficulties of `song` in DIFFS order, with the file-import `x` slot as the fallback when no
/// numbered difficulty exists. This is the single availability list shared by card rendering,
/// browse cycling and difficulty resolution.
export function availableDiffs(song) {
  const diffs = DIFFS.filter((diff) => song?.charts?.[diff]);
  if (diffs.length === 0 && song?.charts?.x) diffs.push('x');
  return diffs;
}

/// Difficulty to play for `song` given a requested value, or null when the song has no charts.
/// A requested difficulty is honored only when the song actually carries it; otherwise the
/// catalog preference order decides, so deep links and explicit picks share one fallback rule.
export function resolveDiff(song, requested) {
  if (requested && song?.charts?.[requested]) return requested;
  return preferredDiff(song);
}

/// Browse difficulty after clicking a song card, in DIFFS availability order.
///
/// Re-clicking the browsed song cycles to the next available difficulty. Browsing a different
/// song keeps the current selection when that song carries it and otherwise falls back to the
/// catalog preference order.
export function cycleBrowseDiff(song, browse, selection) {
  const diffs = availableDiffs(song);
  if (diffs.length === 0) return null;
  if (browse?.id === song.id) {
    const index = diffs.indexOf(browse.diff);
    return diffs[(index + 1) % diffs.length];
  }
  if (selection?.id === song.id && diffs.includes(selection.diff)) return selection.diff;
  const preferred = preferredDiff(song);
  return diffs.includes(preferred) ? preferred : diffs[0];
}

function fileSong(path) {
  return prepareSong({
    id: path,
    title: path,
    artist: '',
    version: 0,
    version_name: 'file',
    jacket: null,
    charts: { x: { path, level: null } },
    chart_only: true,
  });
}

export class LibraryCatalog {
  constructor(fetchImpl = (...args) => globalThis.fetch(...args)) {
    this.fetchImpl = fetchImpl;
    this.reset();
  }

  reset() {
    this.data = null;
    this.source = '';
    this.songs = [];
    this.sfxManifest = null;
    this.bpmCache = new Map();
  }

  async readJson(url, cache = 'no-store') {
    try {
      const response = await this.fetchImpl(url, { cache });
      if (!response.ok) return null;
      return await response.json();
    } catch {
      return null;
    }
  }

  async chartText(path) {
    const url = chartApiUrl(path);
    const response = await this.fetchImpl(url, { cache: 'no-store' });
    if (!response.ok) {
      throw new Error(`HTTP ${response.status}: ${(await response.text()).slice(0, 200)}`);
    }
    return response.text();
  }

  async readBytes(url, cache = 'force-cache') {
    const response = await this.fetchImpl(url, { cache });
    if (!response.ok) throw new Error(`HTTP ${response.status}`);
    return response.arrayBuffer();
  }

  async audioData(song) {
    const url = audioUrl(song);
    if (!url) return null;
    return { url, data: await this.readBytes(url) };
  }

  sfxData(file) {
    return this.readBytes(sfxUrl(file));
  }

  async load() {
    this.reset();
    const arcade = await this.readJson('/api/library');
    if (Array.isArray(arcade?.songs) && arcade.songs.length > 0) {
      this.data = arcade;
      this.source = 'arcade';
      this.sfxManifest = arcade.sfx || null;
      this.songs = arcade.songs.map(prepareSong);
      return this.snapshot();
    }

    const files = await this.readJson('/api/charts');
    if (!files) return this.snapshot('none');
    const charts = Array.isArray(files.charts) ? files.charts : [];
    this.source = 'files';
    this.songs = charts
      .map((entry) => (typeof entry === 'string' ? entry : entry?.path))
      .filter(Boolean)
      .map(fileSong);
    return this.snapshot();
  }

  snapshot(source = this.source) {
    return {
      data: this.data,
      source,
      songs: this.songs,
      sfxManifest: this.sfxManifest,
    };
  }

  chartCount() {
    return this.songs.reduce((sum, song) => sum + Object.keys(song.charts).length, 0);
  }

  jacketCount() {
    return this.songs.filter((song) => song.cover).length;
  }

  audioCount() {
    return this.songs.filter((song) => song.audio).length;
  }

  type4ChartCount() {
    return this.songs.reduce(
      (sum, song) => sum + Object.values(song.charts).filter((chart) => chart.type4).length,
      0,
    );
  }

  findSong(id) {
    if (!id) return null;
    return (
      this.songs.find((song) => song.id === id) ??
      this.songs.find((song) => song.id.toLowerCase() === String(id).toLowerCase()) ??
      null
    );
  }

  findSongByPath(path) {
    for (const song of this.songs) {
      for (const [diff, chart] of Object.entries(song.charts)) {
        if (chart.path === path) return { song, diff };
      }
    }
    return null;
  }

  filtered(filters) {
    const query = filters.query.trim().toLocaleLowerCase();
    let list = this.songs;
    if (query) list = list.filter((song) => song.search.includes(query));
    if (filters.version) {
      list = list.filter((song) => String(song.version) === filters.version);
    }
    if (filters.diff === 't4') {
      list = list.filter((song) => song.hasType4);
    } else if (filters.diff) {
      list = list.filter((song) => Boolean(song.charts[filters.diff]));
    }
    list = [...list];
    switch (filters.sort) {
      case 'level':
        list.sort((a, b) => b.maxLevel - a.maxLevel || collator.compare(a.title, b.title));
        break;
      case 'id':
        list.sort((a, b) => (a.music_id ?? 9999) - (b.music_id ?? 9999));
        break;
      case 'new':
        list.sort((a, b) => (b.music_id ?? -1) - (a.music_id ?? -1));
        break;
      default:
        list.sort(
          (a, b) =>
            collator.compare(a.title, b.title) ||
            (a.music_id ?? 9999) - (b.music_id ?? 9999) ||
            a.id.localeCompare(b.id),
        );
    }
    return list;
  }

  chartBpm(path) {
    if (!path) return Promise.resolve(null);
    if (!this.bpmCache.has(path)) {
      this.bpmCache.set(
        path,
        this.readJson(chartApiUrl(path)).then((data) =>
          data && Number.isFinite(data.startbpm) ? data.startbpm : null,
        ),
      );
    }
    return this.bpmCache.get(path);
  }
}
