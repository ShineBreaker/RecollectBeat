// Pure browser-side representation of the viewer playback options.
//
// The wasm binding owns the authoritative numeric validation. This module owns the conversion
// between controls/debug parameters and the stable option shape consumed by that binding.

export const MODES = Object.freeze(['game', 'auto', 'preview']);
export const DEFAULT_MODE = 'auto';
export const DEFAULT_HI_SPEED = 1;
export const GAUGE_MODES = Object.freeze(['standard', 'hard']);
export const DEFAULT_GAUGE = 'standard';

export function parseGauge(value) {
  const gauge = String(value ?? '');
  return GAUGE_MODES.includes(gauge) ? gauge : null;
}

export function normalizeGauge(value, fallback = DEFAULT_GAUGE) {
  return parseGauge(value) ?? fallback;
}

export function parseMode(value) {
  const mode = String(value ?? '');
  return MODES.includes(mode) ? mode : null;
}

export function normalizeMode(value, fallback = DEFAULT_MODE) {
  return parseMode(value) ?? fallback;
}

export function parseSeed(value) {
  const text = String(value ?? '').trim();
  const seed = /^0x/i.test(text)
    ? Number.parseInt(text.slice(2), 16)
    : Number(text);
  if (!Number.isFinite(seed) || seed < 0 || seed > 0xffffffff) {
    throw new Error('种子必须是 0…0xffffffff 之间的整数');
  }
  return seed >>> 0;
}

export function normalizeHiSpeed(value) {
  return Number(value) || DEFAULT_HI_SPEED;
}

export function readOptions(fields) {
  return {
    seed: parseSeed(fields.seed),
    side: Number(fields.side) === 1 ? 1 : 0,
    opponent: Boolean(fields.opponent),
    mode: String(fields.mode ?? ''),
    hiSpeed: normalizeHiSpeed(fields.hiSpeed),
    gauge: normalizeGauge(fields.gauge),
  };
}

export function controlsFromSnapshot(snapshot) {
  return {
    seed: snapshot.seed_hex,
    side: String(snapshot.player_side),
    opponent: Boolean(snapshot.show_opponent),
    mode: normalizeMode(snapshot.mode),
    hiSpeed: String(snapshot.hi_speed ?? DEFAULT_HI_SPEED),
    gauge: normalizeGauge(snapshot.gauge),
  };
}
