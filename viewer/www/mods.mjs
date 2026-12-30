// Pure play-mod domain model, tempo mapping and WSOLA time stretch for the browser viewer.
//
// This module is DOM-free. The wasm binding validates the same 19-mod snapshot; this module owns
// the UI state shape, conflict swapping, rate parameter rules, URL encoding and the closed-form
// tempo map used by the audio engine and transport clock.

export const MOD_CATEGORIES = Object.freeze([
  'reduction',
  'increase',
  'automation',
  'custom',
  'fun',
]);

const RATE_CONFLICTS = Object.freeze([
  'half_time',
  'double_time',
  'nightcore',
  'custom_speed',
  'wind_up',
  'wind_down',
]);

export const MODS = Object.freeze([
  {
    id: 'easy',
    code: 'EZ',
    category: 'reduction',
    isRate: false,
    defaultPitch: 'preserve',
    conflicts: Object.freeze(['hard_rock']),
  },
  {
    id: 'half_time',
    code: 'HT',
    category: 'reduction',
    isRate: true,
    defaultPitch: 'preserve',
    conflicts: Object.freeze(RATE_CONFLICTS.filter((id) => id !== 'half_time')),
  },
  {
    id: 'straight_fall',
    code: 'SF',
    category: 'reduction',
    isRate: false,
    defaultPitch: 'preserve',
    conflicts: Object.freeze([]),
  },
  {
    id: 'double_time',
    code: 'DT',
    category: 'increase',
    isRate: true,
    defaultPitch: 'preserve',
    conflicts: Object.freeze(RATE_CONFLICTS.filter((id) => id !== 'double_time')),
  },
  {
    id: 'nightcore',
    code: 'NC',
    category: 'increase',
    isRate: true,
    defaultPitch: 'follow_rate',
    conflicts: Object.freeze(RATE_CONFLICTS.filter((id) => id !== 'nightcore')),
  },
  {
    id: 'hard_rock',
    code: 'HR',
    category: 'increase',
    isRate: false,
    defaultPitch: 'preserve',
    conflicts: Object.freeze(['easy']),
  },
  {
    id: 'sudden_death',
    code: 'SD',
    category: 'increase',
    isRate: false,
    defaultPitch: 'preserve',
    conflicts: Object.freeze(['perfect']),
  },
  {
    id: 'perfect',
    code: 'PF',
    category: 'increase',
    isRate: false,
    defaultPitch: 'preserve',
    conflicts: Object.freeze(['sudden_death']),
  },
  {
    id: 'hidden',
    code: 'HD',
    category: 'increase',
    isRate: false,
    defaultPitch: 'preserve',
    conflicts: Object.freeze(['invisible']),
  },
  {
    id: 'invisible',
    code: 'IN',
    category: 'increase',
    isRate: false,
    defaultPitch: 'preserve',
    conflicts: Object.freeze(['hidden', 'flashlight']),
  },
  {
    id: 'flashlight',
    code: 'FL',
    category: 'increase',
    isRate: false,
    defaultPitch: 'preserve',
    conflicts: Object.freeze(['invisible']),
  },
  {
    id: 'autoplay',
    code: 'AT',
    category: 'automation',
    isRate: false,
    defaultPitch: 'preserve',
    conflicts: Object.freeze(['relax']),
  },
  {
    id: 'relax',
    code: 'RX',
    category: 'automation',
    isRate: false,
    defaultPitch: 'preserve',
    conflicts: Object.freeze(['autoplay']),
  },
  {
    id: 'custom_speed',
    code: 'CS',
    category: 'custom',
    isRate: true,
    defaultPitch: 'preserve',
    conflicts: Object.freeze(RATE_CONFLICTS.filter((id) => id !== 'custom_speed')),
  },
  {
    id: 'infinite_just_reflec',
    code: 'IJ',
    category: 'custom',
    isRate: false,
    defaultPitch: 'preserve',
    conflicts: Object.freeze([]),
  },
  {
    id: 'muted',
    code: 'MU',
    category: 'fun',
    isRate: false,
    defaultPitch: 'preserve',
    conflicts: Object.freeze([]),
  },
  {
    id: 'synesthesia',
    code: 'SY',
    category: 'fun',
    isRate: false,
    defaultPitch: 'preserve',
    conflicts: Object.freeze([]),
  },
  {
    id: 'wind_up',
    code: 'WU',
    category: 'fun',
    isRate: true,
    defaultPitch: 'follow_rate',
    conflicts: Object.freeze(RATE_CONFLICTS.filter((id) => id !== 'wind_up')),
  },
  {
    id: 'wind_down',
    code: 'WD',
    category: 'fun',
    isRate: true,
    defaultPitch: 'follow_rate',
    conflicts: Object.freeze(RATE_CONFLICTS.filter((id) => id !== 'wind_down')),
  },
]);

const MODS_BY_ID = new Map(MODS.map((descriptor) => [descriptor.id, descriptor]));

export const DEFAULT_RATES = Object.freeze({
  half_time: Object.freeze({ rate: 0.75 }),
  double_time: Object.freeze({ rate: 1.5 }),
  nightcore: Object.freeze({ rate: 1.5 }),
  custom_speed: Object.freeze({ rate: 1 }),
  wind_up: Object.freeze({ initial: 1, final_rate: 1.5 }),
  wind_down: Object.freeze({ initial: 1, final_rate: 0.75 }),
});

const RATE_LIMITS = Object.freeze({
  half_time: Object.freeze([0.5, 0.99]),
  double_time: Object.freeze([1.01, 2]),
  nightcore: Object.freeze([1.01, 2]),
  custom_speed: Object.freeze([0.5, 2]),
  wind_up: Object.freeze([0.5, 2]),
  wind_down: Object.freeze([0.5, 2]),
});

const round2 = (value) => Math.round(value * 100) / 100;

function isRampMod(id) {
  return id === 'wind_up' || id === 'wind_down';
}

function cloneRates(rates) {
  const copy = {};
  for (const descriptor of MODS) {
    if (!descriptor.isRate) continue;
    const defaults = DEFAULT_RATES[descriptor.id];
    const entry = rates?.[descriptor.id] ?? {};
    copy[descriptor.id] = { ...defaults, ...entry };
  }
  return copy;
}

export function createModState() {
  return {
    enabled: new Set(),
    rates: cloneRates(DEFAULT_RATES),
  };
}

function cloneState(state) {
  return {
    enabled: new Set(state?.enabled ?? []),
    rates: cloneRates(state?.rates ?? DEFAULT_RATES),
  };
}

export function toggleMod(state, id) {
  const next = cloneState(state);
  const descriptor = MODS_BY_ID.get(id);
  if (!descriptor) return { state: next, removedConflicts: [] };
  if (next.enabled.has(id)) {
    next.enabled.delete(id);
    return { state: next, removedConflicts: [] };
  }
  const removedConflicts = [];
  for (const conflict of descriptor.conflicts) {
    if (next.enabled.has(conflict)) {
      next.enabled.delete(conflict);
      removedConflicts.push(conflict);
    }
  }
  next.enabled.add(id);
  return { state: next, removedConflicts };
}

function clampRound(value, lo, hi, fallback) {
  const number = Number(value);
  if (!Number.isFinite(number)) return fallback;
  return round2(Math.min(hi, Math.max(lo, number)));
}

export function setModRate(state, params = {}) {
  const next = cloneState(state);
  const active = activeRateMod(next);
  if (!active) return next;
  const id = active.id;
  const limits = RATE_LIMITS[id];
  const current = next.rates[id] ?? { ...DEFAULT_RATES[id] };

  if (!isRampMod(id)) {
    const rate = clampRound(
      params.rate ?? params.initial ?? params.final_rate ?? current.rate,
      limits[0],
      limits[1],
      current.rate,
    );
    const updated = { ...current, rate };
    if (params.pitch === 'preserve' || params.pitch === 'follow_rate') {
      updated.pitch = params.pitch;
    }
    next.rates[id] = updated;
    return next;
  }

  const hasInitial = params.initial != null && params.initial !== '';
  const hasFinal = params.final_rate != null && params.final_rate !== '';
  let initial = clampRound(
    hasInitial ? params.initial : current.initial,
    limits[0],
    limits[1],
    current.initial,
  );
  let finalRate = clampRound(
    hasFinal ? params.final_rate : current.final_rate,
    limits[0],
    limits[1],
    current.final_rate,
  );
  const step = 0.01;
  const low = limits[0];
  const high = limits[1];

  if (id === 'wind_up' && initial >= finalRate) {
    if (hasInitial && !hasFinal) {
      initial = Math.max(low, round2(finalRate - step));
    } else {
      finalRate = Math.min(high, round2(initial + step));
      if (initial >= finalRate) initial = Math.max(low, round2(finalRate - step));
    }
  } else if (id === 'wind_down' && initial <= finalRate) {
    if (hasInitial && !hasFinal) {
      initial = Math.min(high, round2(finalRate + step));
    } else {
      finalRate = Math.max(low, round2(initial - step));
      if (initial <= finalRate) initial = Math.min(high, round2(finalRate + step));
    }
  }

  const updated = { ...current, initial, final_rate: finalRate };
  if (params.pitch === 'preserve' || params.pitch === 'follow_rate') {
    updated.pitch = params.pitch;
  }
  next.rates[id] = updated;
  return next;
}

export function clearMods() {
  return createModState();
}

export function activeRateMod(state) {
  if (!state?.enabled) return null;
  for (const descriptor of MODS) {
    if (descriptor.isRate && state.enabled.has(descriptor.id)) return descriptor;
  }
  return null;
}

function resolvedRateConfig(state, descriptor) {
  const defaults = DEFAULT_RATES[descriptor.id];
  const entry = state?.rates?.[descriptor.id] ?? {};
  if (isRampMod(descriptor.id)) {
    return {
      initial: Number(entry.initial ?? defaults.initial),
      final_rate: Number(entry.final_rate ?? defaults.final_rate),
    };
  }
  const rate = Number(entry.rate ?? defaults.rate);
  return { rate, initial: rate, final_rate: rate };
}

const STATIC_SCORE_MULTIPLIERS = Object.freeze({
  easy: 0.8,
  straight_fall: 0.85,
  hard_rock: 1.09,
  sudden_death: 1.0,
  perfect: 1.0,
  hidden: 1.04,
  invisible: 1.25,
  flashlight: 1.2,
  autoplay: 1.0,
  relax: 0.1,
  infinite_just_reflec: 0.85,
  muted: 1.0,
  synesthesia: 0.8,
});

export function isUnranked(state) {
  return Boolean(state?.enabled?.has('autoplay'));
}

/// Per-note score factor for a playback rate. Rates outside 0.50..2.00 are clamped and
/// non-finite values fall back to 1.00, matching rbsim::mods::rate_multiplier.
export function rateMultiplier(rate) {
  const value = Number(rate);
  if (!Number.isFinite(value)) return 1.0;
  const clamped = Math.min(2.0, Math.max(0.5, value));
  if (clamped <= 0.75) return 0.2 + ((clamped - 0.5) / 0.25) * (0.55 - 0.2);
  if (clamped < 1.0) return 0.55 + ((clamped - 0.75) / 0.25) * (1.0 - 0.55);
  if (clamped === 1.0) return 1.0;
  return 1.0 + (clamped - 1.0) * 0.46;
}

export function staticScoreMultiplier(state) {
  let multiplier = 1.0;
  for (const [id, factor] of Object.entries(STATIC_SCORE_MULTIPLIERS)) {
    if (state?.enabled?.has(id)) multiplier *= factor;
  }
  return Math.max(0.01, multiplier);
}

export function scoreMultiplierAtRate(state, rate) {
  return Math.max(0.01, staticScoreMultiplier(state) * rateMultiplier(rate));
}

export function scoreMultiplier(state) {
  const active = activeRateMod(state);
  if (!active) return staticScoreMultiplier(state);
  if (isRampMod(active.id)) {
    const [start, end] = scoreMultiplierRange(state);
    return (start + end) * 0.5;
  }
  const config = resolvedRateConfig(state, active);
  return scoreMultiplierAtRate(state, config.rate);
}

export function scoreMultiplierRange(state) {
  const active = activeRateMod(state);
  if (active && isRampMod(active.id)) {
    const config = resolvedRateConfig(state, active);
    return [
      scoreMultiplierAtRate(state, config.initial),
      scoreMultiplierAtRate(state, config.final_rate),
    ];
  }
  const multiplier = scoreMultiplier(state);
  return [multiplier, multiplier];
}

export function singleModMultiplier(state, id) {
  if (!MODS_BY_ID.has(id)) return 1.0;
  return scoreMultiplier({
    enabled: new Set([id]),
    rates: cloneRates(state?.rates ?? DEFAULT_RATES),
  });
}

export function formatMultiplier(value) {
  const number = Number(value);
  return `×${(Number.isFinite(number) ? number : 1.0).toFixed(2)}`;
}

export function formatMultiplierRange(state) {
  const [start, end] = scoreMultiplierRange(state);
  if (Math.abs(start - end) <= 1e-9) return formatMultiplier(start);
  return `${formatMultiplier(start)}→${end.toFixed(2)}`;
}

export function rateLabel(state) {
  const active = activeRateMod(state);
  if (!active) return '';
  const config = resolvedRateConfig(state, active);
  if (isRampMod(active.id)) {
    return `${config.initial.toFixed(2)}→${config.final_rate.toFixed(2)}×`;
  }
  return `${config.rate.toFixed(2)}×`;
}

export function toModsSnapshot(state) {
  const enabled = MODS.filter((descriptor) => state?.enabled?.has(descriptor.id)).map(
    (descriptor) => descriptor.id,
  );
  const active = activeRateMod(state);
  if (!active) return { enabled };
  const config = resolvedRateConfig(state, active);
  const entry = state?.rates?.[active.id] ?? {};
  const pitch =
    entry.pitch === 'follow_rate' || entry.pitch === 'preserve'
      ? entry.pitch
      : active.defaultPitch;
  return {
    enabled,
    rate: {
      kind: active.id,
      rate: config.rate ?? config.final_rate,
      initial: config.initial,
      final_rate: config.final_rate,
      pitch,
    },
  };
}

export function fromModsSnapshot(snapshot, baseState = null) {
  let state = {
    enabled: new Set(),
    rates: cloneRates(baseState?.rates ?? DEFAULT_RATES),
  };
  if (!snapshot || typeof snapshot !== 'object') return state;

  const enabled = Array.isArray(snapshot.enabled) ? snapshot.enabled : [];
  for (const raw of enabled) {
    const id = String(raw ?? '');
    if (!MODS_BY_ID.has(id) || state.enabled.has(id)) continue;
    state = toggleMod(state, id).state;
  }

  if (snapshot.rate && typeof snapshot.rate === 'object') {
    const kind = String(snapshot.rate.kind ?? '');
    const descriptor = MODS_BY_ID.get(kind);
    if (descriptor?.isRate) {
      if (!state.enabled.has(kind)) state = toggleMod(state, kind).state;
      const pitch = snapshot.rate.pitch;
      if (isRampMod(kind)) {
        const defaults = DEFAULT_RATES[kind];
        state = setModRate(state, {
          initial:
            snapshot.rate.initial ?? snapshot.rate.rate ?? defaults.initial,
          final_rate:
            snapshot.rate.final_rate ?? snapshot.rate.rate ?? defaults.final_rate,
          pitch,
        });
      } else {
        const defaults = DEFAULT_RATES[kind];
        state = setModRate(state, {
          rate: snapshot.rate.rate ?? snapshot.rate.initial ?? snapshot.rate.final_rate ?? defaults.rate,
          pitch,
        });
      }
    }
  }
  return state;
}

export function parseModsUrlParam(modsParam, rateParam) {
  let state = createModState();
  if (modsParam != null) {
    const ids = String(modsParam)
      .split(/[,\s]+/)
      .map((id) => id.trim().toLowerCase())
      .filter(Boolean);
    for (const id of ids) {
      if (!MODS_BY_ID.has(id) || state.enabled.has(id)) continue;
      state = toggleMod(state, id).state;
    }
  }
  const active = activeRateMod(state);
  if (active && rateParam != null && String(rateParam).trim() !== '') {
    const text = String(rateParam).trim();
    if (isRampMod(active.id)) {
      const parts = text
        .split(/->|[-~:,]/)
        .map((part) => part.trim())
        .filter(Boolean);
      if (parts.length >= 2) {
        state = setModRate(state, {
          initial: Number(parts[0]),
          final_rate: Number(parts[1]),
        });
      } else if (parts.length === 1) {
        state = setModRate(state, { final_rate: Number(parts[0]) });
      }
    } else {
      state = setModRate(state, { rate: Number(text) });
    }
  }
  return state;
}

export function formatModsUrlParam(state) {
  const snapshot = toModsSnapshot(state);
  const active = activeRateMod(state);
  let modrate = null;
  if (active) {
    const config = resolvedRateConfig(state, active);
    modrate = isRampMod(active.id)
      ? `${config.initial.toFixed(2)}-${config.final_rate.toFixed(2)}`
      : config.rate.toFixed(2);
  }
  return { mods: snapshot.enabled.join(','), modrate };
}

function clampRate(rate) {
  const value = Number(rate);
  if (Number.isNaN(value)) return 1.0;
  if (value < 0.25) return 0.25;
  if (value > 4.0) return 4.0;
  return value;
}

function clampDuration(durationS) {
  const value = Number(durationS);
  return Number.isFinite(value) ? Math.max(1e-3, value) : 1e-3;
}

/// Monotonic, C1-smooth map between chart time and real playback time. Mirrors
/// `rbtime::TempoMap` so browser audio and native playback share the same closed-form curve.
export class TempoMap {
  constructor(initial, finalRate, durationS) {
    this.initial = clampRate(initial);
    this.finalRate = clampRate(finalRate);
    this.durationS = clampDuration(durationS);
  }

  static identity() {
    return new TempoMap(1.0, 1.0, 1.0);
  }

  static constant(rate) {
    const clamped = clampRate(rate);
    return new TempoMap(clamped, clamped, 1.0);
  }

  static linearRamp(initial, finalRate, durationS) {
    return new TempoMap(clampRate(initial), clampRate(finalRate), clampDuration(durationS));
  }

  static fromModState(state, durationS = 1.0) {
    const active = activeRateMod(state);
    if (!active) return TempoMap.identity();
    const config = resolvedRateConfig(state, active);
    if (isRampMod(active.id)) {
      return TempoMap.linearRamp(config.initial, config.final_rate, durationS);
    }
    return TempoMap.constant(config.rate);
  }

  key() {
    return `${this.initial}:${this.finalRate}:${this.durationS}`;
  }

  isIdentity() {
    return Math.abs(this.initial - 1.0) < 1e-9 && Math.abs(this.finalRate - 1.0) < 1e-9;
  }

  isConstant() {
    return Math.abs(this.initial - this.finalRate) < 1e-12;
  }

  rateAtChart(chartS) {
    const p = Math.min(1.0, Math.max(0.0, chartS / this.durationS));
    return this.initial + (this.finalRate - this.initial) * p;
  }

  realAtChart(chartS) {
    if (this.isConstant() || chartS <= 0.0) return chartS / this.initial;
    const k = (this.finalRate - this.initial) / this.durationS;
    if (chartS <= this.durationS) {
      return Math.log1p((k * chartS) / this.initial) / k;
    }
    const rampReal = Math.log(this.finalRate / this.initial) / k;
    return rampReal + (chartS - this.durationS) / this.finalRate;
  }

  chartAtReal(realS) {
    if (this.isConstant() || realS <= 0.0) return realS * this.initial;
    const k = (this.finalRate - this.initial) / this.durationS;
    const rampReal = Math.log(this.finalRate / this.initial) / k;
    if (realS <= rampReal) {
      return (this.initial / k) * Math.expm1(k * realS);
    }
    return this.durationS + (realS - rampReal) * this.finalRate;
  }

  realTimeFrom(startChartS, chartS) {
    return this.realAtChart(chartS) - this.realAtChart(startChartS);
  }

  chartAtRealFrom(startChartS, realElapsedS) {
    return this.chartAtReal(this.realAtChart(startChartS) + realElapsedS);
  }
}

const CORRELATION_STRIDE = 4;
const MIN_WINDOW_WEIGHT = 1e-6;

function sanitizeSample(sample) {
  if (!Number.isFinite(sample)) return 0.0;
  return Math.min(1.0, Math.max(-1.0, sample));
}

function resampleFallbackChannels(input, inFrames, rate, tempoMap, outFrames) {
  const channelCount = input.length;
  const output = Array.from({ length: channelCount }, () => new Float32Array(outFrames));
  for (let frame = 0; frame < outFrames; frame += 1) {
    const chartS = tempoMap.chartAtReal(frame / rate);
    const srcPos = chartS * rate;
    if (!Number.isFinite(srcPos) || srcPos < 0.0 || srcPos >= inFrames) continue;
    const index = Math.floor(srcPos);
    const next = Math.min(index + 1, inFrames - 1);
    const fraction = srcPos - index;
    for (let channel = 0; channel < channelCount; channel += 1) {
      const samples = input[channel];
      const first = samples[index];
      const second = samples[next];
      output[channel][frame] = sanitizeSample(first + (second - first) * fraction);
    }
  }
  return { channels: output, length: outFrames };
}

function hannWindow(win) {
  const window = new Float32Array(win);
  for (let index = 0; index < win; index += 1) {
    const phase = (Math.PI * 2.0 * index) / win;
    window[index] = 0.5 * (1.0 - Math.cos(phase));
  }
  return window;
}

function bestWindowStart(mono, referenceStart, matchLen, low, high) {
  let best = low;
  let bestScore = -Infinity;
  for (let candidate = low; candidate <= high; candidate += 1) {
    let dot = 0.0;
    let energy = 0.0;
    for (let offset = 0; offset < matchLen; offset += CORRELATION_STRIDE) {
      const candidateSample = mono[candidate + offset];
      const referenceSample = mono[referenceStart + offset];
      dot += candidateSample * referenceSample;
      energy += candidateSample * candidateSample;
    }
    const score = energy > 1e-12 ? dot / Math.sqrt(energy) : 0.0;
    if (score > bestScore) {
      bestScore = score;
      best = candidate;
    }
  }
  return best;
}

/// Pitch-preserving time stretch over per-channel Float32Array samples. The output length is the
/// real-time frame count predicted by `tempoMap`, using a 24 ms Hann window at 50% overlap and a
/// short correlation search (WSOLA) between successive frames.
export function wsolaStretchChannels(channels, sampleRate, tempoMap) {
  const channelCount = channels?.length ?? 0;
  if (channelCount === 0) return { channels: [], length: 0 };
  const input = Array.from({ length: channelCount }, (_, channel) => {
    const source = channels[channel] ?? [];
    return source instanceof Float32Array ? source : Float32Array.from(source);
  });
  const inFrames = input[0].length;
  const rate = Number(sampleRate);
  const tempo = tempoMap ?? TempoMap.identity();
  if (inFrames === 0 || !Number.isFinite(rate) || rate <= 0 || tempo.isIdentity()) {
    return {
      channels: input.map((source) => Float32Array.from(source)),
      length: inFrames,
    };
  }

  const outFrames = Math.max(1, Math.round(tempo.realAtChart(inFrames / rate) * rate));
  let win = Math.min(2048, Math.max(256, Math.floor((rate * 24) / 1000)));
  win -= win % 2;
  const hop = win / 2;
  const search = Math.min(256, Math.max(32, Math.floor(hop / 2)));

  if (inFrames < win) {
    return resampleFallbackChannels(input, inFrames, rate, tempo, outFrames);
  }

  const mono = new Float32Array(inFrames);
  for (let frame = 0; frame < inFrames; frame += 1) {
    let sum = 0.0;
    for (let channel = 0; channel < channelCount; channel += 1) {
      sum += input[channel][frame];
    }
    mono[frame] = sum / channelCount;
  }
  const hann = hannWindow(win);
  const maxStart = inFrames - win;
  const output = Array.from({ length: channelCount }, () => new Float32Array(outFrames));
  const weights = new Float32Array(outFrames);
  let prevIn = null;
  let outPos = 0;

  while (outPos < outFrames) {
    const chartS = tempo.chartAtReal(outPos / rate);
    const idealIn = chartS * rate;
    const center = Number.isFinite(idealIn)
      ? Math.min(maxStart, Math.max(0, Math.round(idealIn)))
      : 0;
    let chosen = center;
    if (prevIn !== null) {
      const referenceStart = prevIn + hop;
      if (referenceStart + hop <= inFrames) {
        const low = Math.max(0, center - search);
        const high = Math.min(center + search, maxStart);
        chosen = bestWindowStart(mono, referenceStart, hop, low, high);
      }
    }

    const copyFrames = Math.min(win, outFrames - outPos);
    for (let offset = 0; offset < copyFrames; offset += 1) {
      const weight = hann[offset];
      const target = outPos + offset;
      weights[target] += weight;
      const inputFrame = chosen + offset;
      for (let channel = 0; channel < channelCount; channel += 1) {
        output[channel][target] += input[channel][inputFrame] * weight;
      }
    }
    prevIn = chosen;
    outPos += hop;
  }

  for (let frame = 0; frame < outFrames; frame += 1) {
    const weight = weights[frame];
    if (weight > MIN_WINDOW_WEIGHT) {
      const inv = 1.0 / weight;
      for (let channel = 0; channel < channelCount; channel += 1) {
        output[channel][frame] = sanitizeSample(output[channel][frame] * inv);
      }
    } else {
      for (let channel = 0; channel < channelCount; channel += 1) {
        output[channel][frame] = 0.0;
      }
    }
  }
  return { channels: output, length: outFrames };
}
