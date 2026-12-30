// Pure browser-side representation of the viewer playback options.
//
// The wasm binding owns the authoritative numeric validation. This module owns the conversion
// between controls/debug parameters and the stable option shape consumed by that binding.

import { t } from './i18n.mjs';

export const MODES = Object.freeze(['game', 'auto', 'preview']);
export const DEFAULT_MODE = 'auto';
export const DEFAULT_HI_SPEED = 1;
export const GAUGE_MODES = Object.freeze(['standard', 'hard']);
export const DEFAULT_GAUGE = 'standard';
export const FALL_MODES = Object.freeze(['arcade', 'vertical']);
export const DEFAULT_FALL_MODE = 'arcade';

export function parseFallMode(value) {
  const mode = String(value ?? '');
  return FALL_MODES.includes(mode) ? mode : null;
}

export function normalizeFallMode(value, fallback = DEFAULT_FALL_MODE) {
  return parseFallMode(value) ?? fallback;
}

// Legacy `?fall=vertical` links predate straight_fall becoming a play mod.
export function legacyFallMod(value) {
  return parseFallMode(value) === 'vertical' ? 'straight_fall' : null;
}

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
    const error = new Error(t('options.seed_invalid'));
    error.i18nKey = 'options.seed_invalid';
    throw error;
  }
  return seed >>> 0;
}

export function normalizeHiSpeed(value) {
  return Number(value) || DEFAULT_HI_SPEED;
}

export function readOptions(fields) {
  const options = {
    seed: parseSeed(fields.seed),
    side: Number(fields.side) === 1 ? 1 : 0,
    opponent: Boolean(fields.opponent),
    mode: String(fields.mode ?? ''),
    hiSpeed: normalizeHiSpeed(fields.hiSpeed),
    gauge: normalizeGauge(fields.gauge),
  };
  return options;
}

export function controlsFromSnapshot(snapshot) {
  const options = {
    seed: snapshot.seed_hex,
    side: String(snapshot.player_side),
    opponent: Boolean(snapshot.show_opponent),
    mode: normalizeMode(snapshot.mode),
    hiSpeed: String(snapshot.hi_speed ?? DEFAULT_HI_SPEED),
    gauge: normalizeGauge(snapshot.gauge),
  };
  return options;
}
