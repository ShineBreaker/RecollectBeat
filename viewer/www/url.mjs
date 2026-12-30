// URL contract for the browser viewer.
//
// This module owns query parameter names and their wire-level parsing. The page applies the
// resulting values to controls and playback, while this boundary stays independent from the DOM.

import { parseFallMode, parseGauge, parseMode } from './options.mjs';

const URL_BASE = 'http://viewer.invalid/';

function valueOrNull(params, name) {
  return params.has(name) ? params.get(name) : null;
}

function parseHiSpeed(value) {
  if (value == null) return null;
  const speed = Number(value);
  if (!Number.isFinite(speed) || speed < 1 || speed > 3) return null;
  const tenths = (speed - 1) * 10;
  return Math.abs(tenths - Math.round(tenths)) <= 1e-4 ? speed : null;
}

export function parseViewerUrl(value) {
  const url = new URL(value, URL_BASE);
  const params = url.searchParams;
  const filters = {
    query: valueOrNull(params, 'q'),
    version: valueOrNull(params, 'version'),
    diff: valueOrNull(params, 'diffFilter'),
    sort: valueOrNull(params, 'sort'),
  };

  return {
    mode: parseMode(params.get('mode')),
    side: params.has('side') ? (params.get('side') === '1' ? '1' : '0') : null,
    seed: valueOrNull(params, 'seed'),
    opponent: params.has('opponent') ? params.get('opponent') !== '0' : null,
    settings: params.get('settings') === '1',
    speed: valueOrNull(params, 'speed'),
    hiSpeed: parseHiSpeed(valueOrNull(params, 'hispeed')),
    gauge: parseGauge(params.get('gauge')),
    fall: parseFallMode(params.get('fall')),
    mods: valueOrNull(params, 'mods'),
    modrate: valueOrNull(params, 'modrate'),
    filters,
    filtersChanged: Object.values(filters).some((value) => value !== null),
    chart: valueOrNull(params, 'chart'),
    song: valueOrNull(params, 'song'),
    diff: valueOrNull(params, 'diff'),
    time: params.has('t') ? Number(params.get('t')) : null,
    playing: params.get('playing') === '1',
  };
}

export function songUrl(value, songId, diff) {
  const url = new URL(value, URL_BASE);
  url.searchParams.set('song', songId);
  url.searchParams.set('diff', diff);
  url.searchParams.delete('chart');
  return url;
}
