import assert from 'node:assert/strict';
import {
  DEFAULT_RATES,
  MODS,
  MOD_CATEGORIES,
  TempoMap,
  activeRateMod,
  clearMods,
  createModState,
  formatModsUrlParam,
  formatMultiplier,
  formatMultiplierRange,
  fromModsSnapshot,
  isUnranked,
  parseModsUrlParam,
  rateLabel,
  rateMultiplier,
  scoreMultiplier,
  scoreMultiplierAtRate,
  scoreMultiplierRange,
  setModRate,
  singleModMultiplier,
  staticScoreMultiplier,
  toModsSnapshot,
  toggleMod,
  wsolaStretchChannels,
} from '../www/mods.mjs';

const MOD_IDS = [
  'easy',
  'half_time',
  'straight_fall',
  'double_time',
  'nightcore',
  'hard_rock',
  'sudden_death',
  'perfect',
  'hidden',
  'invisible',
  'flashlight',
  'autoplay',
  'relax',
  'custom_speed',
  'infinite_just_reflec',
  'muted',
  'synesthesia',
  'wind_up',
  'wind_down',
];

function descriptors() {
  assert.deepEqual(MOD_CATEGORIES, [
    'reduction',
    'increase',
    'automation',
    'custom',
    'fun',
  ]);
  assert.equal(MODS.length, 19);
  assert.deepEqual(MODS.map((mod) => mod.id), MOD_IDS);
  const codes = new Set();
  for (const mod of MODS) {
    assert.equal(typeof mod.code, 'string');
    assert.ok(mod.code.length >= 2);
    assert.equal(codes.has(mod.code), false, `duplicate mod code ${mod.code}`);
    codes.add(mod.code);
    assert.ok(MOD_CATEGORIES.includes(mod.category), `${mod.id} category`);
    assert.equal(typeof mod.isRate, 'boolean');
    assert.ok(['preserve', 'follow_rate'].includes(mod.defaultPitch));
    assert.ok(Array.isArray(mod.conflicts));
    for (const conflict of mod.conflicts) {
      assert.ok(MOD_IDS.includes(conflict), `${mod.id} conflict ${conflict}`);
      assert.notEqual(conflict, mod.id);
      const other = MODS.find((entry) => entry.id === conflict);
      assert.ok(other.conflicts.includes(mod.id), `${mod.id}/${conflict} conflicts are symmetric`);
    }
  }
  for (const id of ['half_time', 'double_time', 'nightcore', 'custom_speed', 'wind_up', 'wind_down']) {
    const mod = MODS.find((entry) => entry.id === id);
    assert.equal(mod.isRate, true);
    assert.equal(
      mod.conflicts.length,
      5,
      `${id} conflicts with every other rate mod`,
    );
  }
  assert.equal(MODS.find((mod) => mod.id === 'nightcore').category, 'increase');
  assert.equal(MODS.find((mod) => mod.id === 'wind_up').category, 'fun');
  assert.equal(MODS.find((mod) => mod.id === 'wind_down').category, 'fun');
  assert.equal(MODS.find((mod) => mod.id === 'nightcore').defaultPitch, 'follow_rate');
  assert.equal(MODS.find((mod) => mod.id === 'wind_up').defaultPitch, 'follow_rate');
  assert.equal(MODS.find((mod) => mod.id === 'wind_down').defaultPitch, 'follow_rate');
  assert.equal(MODS.find((mod) => mod.id === 'half_time').defaultPitch, 'preserve');
  assert.equal(MODS.find((mod) => mod.id === 'double_time').defaultPitch, 'preserve');
  assert.equal(MODS.find((mod) => mod.id === 'custom_speed').defaultPitch, 'preserve');
  assert.equal(MODS.find((mod) => mod.id === 'straight_fall').category, 'reduction');
  assert.equal(MODS.find((mod) => mod.id === 'infinite_just_reflec').category, 'custom');
  assert.equal(MODS.find((mod) => mod.id === 'custom_speed').category, 'custom');
  assert.equal(DEFAULT_RATES.half_time.rate, 0.75);
  assert.equal(DEFAULT_RATES.double_time.rate, 1.5);
  assert.equal(DEFAULT_RATES.nightcore.rate, 1.5);
  assert.equal(DEFAULT_RATES.custom_speed.rate, 1.0);
  assert.deepEqual(DEFAULT_RATES.wind_up, { initial: 1.0, final_rate: 1.5 });
  assert.deepEqual(DEFAULT_RATES.wind_down, { initial: 1.0, final_rate: 0.75 });
}

function toggleAndConflicts() {
  const empty = createModState();
  assert.equal(empty.enabled.size, 0);
  assert.equal(activeRateMod(empty), null);
  assert.equal(rateLabel(empty), '');

  const easy = toggleMod(empty, 'easy');
  assert.equal(empty.enabled.size, 0, 'toggleMod does not mutate the input state');
  assert.deepEqual(easy.removedConflicts, []);
  assert.deepEqual(toModsSnapshot(easy.state).enabled, ['easy']);

  const swapped = toggleMod(easy.state, 'hard_rock');
  assert.deepEqual(swapped.removedConflicts, ['easy']);
  assert.deepEqual(toModsSnapshot(swapped.state).enabled, ['hard_rock']);

  let state = toggleMod(createModState(), 'sudden_death').state;
  const pf = toggleMod(state, 'perfect');
  assert.deepEqual(pf.removedConflicts, ['sudden_death']);
  state = toggleMod(pf.state, 'autoplay').state;
  const rx = toggleMod(state, 'relax');
  assert.deepEqual(rx.removedConflicts, ['autoplay']);

  state = toggleMod(createModState(), 'hidden').state;
  const invisible = toggleMod(state, 'invisible');
  assert.deepEqual(invisible.removedConflicts, ['hidden']);
  const flashlight = toggleMod(toggleMod(createModState(), 'invisible').state, 'flashlight');
  assert.deepEqual(flashlight.removedConflicts, ['invisible']);

  const rateHalf = toggleMod(createModState(), 'half_time').state;
  const rateNightcore = toggleMod(rateHalf, 'nightcore');
  assert.deepEqual(rateNightcore.removedConflicts, ['half_time']);
  assert.equal(activeRateMod(rateNightcore.state).id, 'nightcore');

  const again = toggleMod(rateNightcore.state, 'nightcore');
  assert.deepEqual(again.removedConflicts, []);
  assert.equal(activeRateMod(again.state), null);

  const ignored = toggleMod(again.state, 'not_a_mod');
  assert.deepEqual(toModsSnapshot(ignored.state), { enabled: [] });

  assert.deepEqual(toModsSnapshot(clearMods(rateNightcore.state)), { enabled: [] });
}

function rateParametersAndSnapshots() {
  let state = toggleMod(createModState(), 'half_time').state;
  assert.equal(rateLabel(state), '0.75×');
  state = setModRate(state, { rate: 0.1 });
  assert.equal(state.rates.half_time.rate, 0.5);
  state = setModRate(state, { rate: 1.2 });
  assert.equal(state.rates.half_time.rate, 0.99);
  state = setModRate(state, { rate: 'bad' });
  assert.equal(state.rates.half_time.rate, 0.99);

  let dt = toggleMod(createModState(), 'double_time').state;
  dt = setModRate(dt, { rate: 0.5 });
  assert.equal(dt.rates.double_time.rate, 1.01);
  dt = setModRate(dt, { rate: 2.5 });
  assert.equal(dt.rates.double_time.rate, 2);

  let wu = toggleMod(createModState(), 'wind_up').state;
  assert.equal(rateLabel(wu), '1.00→1.50×');
  wu = setModRate(wu, { initial: 1.8 });
  assert.ok(wu.rates.wind_up.initial < wu.rates.wind_up.final_rate);
  assert.equal(wu.rates.wind_up.initial, 1.49);
  wu = setModRate(wu, { final_rate: 0.5 });
  assert.ok(wu.rates.wind_up.initial < wu.rates.wind_up.final_rate);
  assert.equal(wu.rates.wind_up.final_rate, 1.5);
  wu = setModRate(wu, { initial: 2, final_rate: 2 });
  assert.ok(wu.rates.wind_up.initial < wu.rates.wind_up.final_rate);
  assert.ok(wu.rates.wind_up.final_rate <= 2);

  const wuFinal = setModRate(toggleMod(createModState(), 'wind_up').state, { final_rate: 0.9 });
  assert.equal(wuFinal.rates.wind_up.initial, 1.0);
  assert.equal(wuFinal.rates.wind_up.final_rate, 1.01);
  const wuBoth = setModRate(toggleMod(createModState(), 'wind_up').state, { initial: 1.8, final_rate: 1.2 });
  assert.equal(wuBoth.rates.wind_up.initial, 1.8);
  assert.equal(wuBoth.rates.wind_up.final_rate, 1.81);

  const wdInitial = setModRate(toggleMod(createModState(), 'wind_down').state, { initial: 0.7 });
  assert.equal(wdInitial.rates.wind_down.initial, 0.76);
  assert.equal(wdInitial.rates.wind_down.final_rate, 0.75);
  const wdFinal = setModRate(toggleMod(createModState(), 'wind_down').state, { final_rate: 1.2 });
  assert.equal(wdFinal.rates.wind_down.initial, 1.0);
  assert.equal(wdFinal.rates.wind_down.final_rate, 0.99);
  const wdBoth = setModRate(toggleMod(createModState(), 'wind_down').state, { initial: 0.8, final_rate: 1.2 });
  assert.equal(wdBoth.rates.wind_down.initial, 0.8);
  assert.equal(wdBoth.rates.wind_down.final_rate, 0.79);

  let wd = toggleMod(createModState(), 'wind_down').state;
  assert.equal(rateLabel(wd), '1.00→0.75×');
  wd = setModRate(wd, { initial: 0.5 });
  assert.ok(wd.rates.wind_down.initial > wd.rates.wind_down.final_rate);
  wd = setModRate(wd, { final_rate: 2 });
  assert.ok(wd.rates.wind_down.initial > wd.rates.wind_down.final_rate);
  wd = setModRate(wd, { initial: 0.5, final_rate: 0.5 });
  assert.ok(wd.rates.wind_down.initial > wd.rates.wind_down.final_rate);

  const noRate = createModState();
  assert.deepEqual(setModRate(noRate, { rate: 0.8 }), noRate);

  let easyHalf = toggleMod(createModState(), 'half_time').state;
  easyHalf = toggleMod(easyHalf, 'easy').state;
  easyHalf = setModRate(easyHalf, { rate: 0.8 });
  assert.deepEqual(toModsSnapshot(easyHalf), {
    enabled: ['easy', 'half_time'],
    rate: {
      kind: 'half_time',
      rate: 0.8,
      initial: 0.8,
      final_rate: 0.8,
      pitch: 'preserve',
    },
  });

  const wind = setModRate(toggleMod(createModState(), 'wind_up').state, {
    initial: 0.75,
    final_rate: 1.6,
  });
  const snap = toModsSnapshot(wind);
  assert.deepEqual(snap.rate, {
    kind: 'wind_up',
    rate: 1.6,
    initial: 0.75,
    final_rate: 1.6,
    pitch: 'follow_rate',
  });
  assert.deepEqual(toModsSnapshot(fromModsSnapshot(JSON.parse(JSON.stringify(snap)))), snap);

  for (const id of MOD_IDS) {
    const toggled = toggleMod(createModState(), id).state;
    const snapshot = toModsSnapshot(toggled);
    assert.deepEqual(snapshot.enabled.length, 1);
    const restored = fromModsSnapshot(JSON.parse(JSON.stringify(snapshot)));
    assert.deepEqual(toModsSnapshot(restored), snapshot, `roundtrip ${id}`);
  }

  const parsed = fromModsSnapshot({
    enabled: ['nightcore'],
    rate: { kind: 'nightcore', rate: 1.25, pitch: 'follow_rate' },
  });
  assert.equal(parsed.rates.nightcore.rate, 1.25);
  assert.equal(toModsSnapshot(parsed).rate.pitch, 'follow_rate');
  const preserved = fromModsSnapshot({ enabled: ['easy'] }, parsed);
  assert.equal(preserved.rates.nightcore.rate, 1.25);
  assert.deepEqual(toModsSnapshot(fromModsSnapshot(null)), { enabled: [] });
}

function urls() {
  let state = toggleMod(createModState(), 'half_time').state;
  state = toggleMod(state, 'easy').state;
  state = setModRate(state, { rate: 0.8 });
  const packed = formatModsUrlParam(state);
  assert.deepEqual(packed, { mods: 'easy,half_time', modrate: '0.80' });
  const restored = parseModsUrlParam(packed.mods, packed.modrate);
  assert.deepEqual(toModsSnapshot(restored), toModsSnapshot(state));

  const ramp = setModRate(toggleMod(createModState(), 'wind_down').state, {
    initial: 1.25,
    final_rate: 0.7,
  });
  const rampPacked = formatModsUrlParam(ramp);
  assert.equal(rampPacked.mods, 'wind_down');
  assert.equal(rampPacked.modrate, '1.25-0.70');
  assert.deepEqual(toModsSnapshot(parseModsUrlParam(rampPacked.mods, rampPacked.modrate)), toModsSnapshot(ramp));
  assert.deepEqual(toModsSnapshot(parseModsUrlParam('wind_up', '0.8->1.5')), toModsSnapshot(
    setModRate(toggleMod(createModState(), 'wind_up').state, { initial: 0.8, final_rate: 1.5 }),
  ));

  assert.deepEqual(toModsSnapshot(parseModsUrlParam('bogus,easy', null)), { enabled: ['easy'] });
  assert.deepEqual(toModsSnapshot(parseModsUrlParam('easy,hard_rock', null)), { enabled: ['hard_rock'] });
  assert.deepEqual(toModsSnapshot(parseModsUrlParam('half_time', 'bad')), toModsSnapshot(
    toggleMod(createModState(), 'half_time').state,
  ));
  assert.deepEqual(formatModsUrlParam(createModState()), { mods: '', modrate: null });
  const extra = parseModsUrlParam('easy,straight_fall,infinite_just_reflec', null);
  assert.deepEqual(toModsSnapshot(extra).enabled, ['easy', 'straight_fall', 'infinite_just_reflec']);
  assert.equal(formatModsUrlParam(extra).mods, 'easy,straight_fall,infinite_just_reflec');
  for (const id of MOD_IDS) {
    const single = toggleMod(createModState(), id).state;
    const params = formatModsUrlParam(single);
    assert.deepEqual(
      toModsSnapshot(parseModsUrlParam(params.mods, params.modrate)),
      toModsSnapshot(single),
      `url roundtrip ${id}`,
    );
  }
}

function multipliers() {
  const close = (a, b) => Math.abs(a - b) <= 1e-9;
  for (const [rate, expected] of [
    [0.2, 0.2],
    [0.5, 0.2],
    [0.75, 0.55],
    [1, 1],
    [1.5, 1.23],
    [2, 1.46],
    [2.5, 1.46],
  ]) {
    assert.ok(close(rateMultiplier(rate), expected), `rate ${rate}`);
  }
  assert.equal(rateMultiplier(Number.NaN), 1);
  assert.equal(rateMultiplier(Number.POSITIVE_INFINITY), 1);
  let previous = rateMultiplier(0.5);
  for (let rate = 0.51; rate <= 2; rate += 0.01) {
    const next = rateMultiplier(rate);
    assert.ok(next >= previous, `rate multiplier is monotonic at ${rate}`);
    previous = next;
  }

  assert.ok(close(rateMultiplier(0.90), 0.82));
  assert.ok(close(rateMultiplier(1.25), 1.115));
  let drift = toggleMod(createModState(), 'custom_speed').state;
  drift = setModRate(drift, { rate: 0.90 });
  drift = toggleMod(drift, 'invisible').state;
  assert.equal(formatMultiplierRange(drift), '×1.03');

  const empty = createModState();
  assert.equal(staticScoreMultiplier(empty), 1);
  assert.equal(scoreMultiplier(empty), 1);
  assert.deepEqual(scoreMultiplierRange(empty), [1, 1]);
  assert.equal(formatMultiplier(1), '×1.00');
  assert.equal(formatMultiplierRange(empty), '×1.00');
  assert.equal(isUnranked(empty), false);
  for (const id of MOD_IDS) {
    assert.equal(isUnranked(toggleMod(empty, id).state), id === 'autoplay', `unranked ${id}`);
  }

  const easy = toggleMod(empty, 'easy').state;
  assert.equal(staticScoreMultiplier(easy), 0.8);
  assert.equal(formatMultiplierRange(easy), '×0.80');
  assert.equal(singleModMultiplier(easy, 'easy'), 0.8);
  assert.equal(singleModMultiplier(empty, 'straight_fall'), 0.85);
  assert.equal(singleModMultiplier(empty, 'infinite_just_reflec'), 0.85);
  assert.equal(singleModMultiplier(empty, 'autoplay'), 1);
  assert.equal(singleModMultiplier(empty, 'not_a_mod'), 1);
  assert.equal(staticScoreMultiplier(toggleMod(toggleMod(empty, 'hidden').state, 'hard_rock').state), 1.04 * 1.09);

  const half = toggleMod(empty, 'half_time').state;
  assert.ok(close(scoreMultiplier(half), 0.55));
  assert.equal(formatMultiplierRange(half), '×0.55');
  assert.ok(close(singleModMultiplier(empty, 'half_time'), 0.55));
  const double = toggleMod(empty, 'double_time').state;
  assert.ok(close(scoreMultiplier(double), 1.23));
  assert.ok(close(singleModMultiplier(empty, 'double_time'), 1.23));
  const combined = toggleMod(easy, 'half_time').state;
  assert.ok(close(scoreMultiplier(combined), 0.8 * 0.55));
  assert.ok(close(scoreMultiplierAtRate(easy, 0.75), 0.44));

  const up = toggleMod(empty, 'wind_up').state;
  const upRange = scoreMultiplierRange(up);
  assert.ok(close(upRange[0], 1) && close(upRange[1], 1.23));
  assert.ok(close(scoreMultiplier(up), (1 + 1.23) / 2));
  assert.equal(formatMultiplierRange(up), '×1.00→1.23');
  const down = toggleMod(empty, 'wind_down').state;
  const downRange = scoreMultiplierRange(down);
  assert.ok(close(downRange[0], 1) && close(downRange[1], 0.55));
  assert.equal(formatMultiplierRange(down), '×1.00→0.55');

  let floor = toggleMod(empty, 'easy').state;
  for (const id of ['straight_fall', 'relax', 'infinite_just_reflec', 'synesthesia', 'half_time']) {
    floor = toggleMod(floor, id).state;
  }
  floor = setModRate(floor, { rate: 0.5 });
  assert.ok(close(staticScoreMultiplier(floor), 0.8 * 0.85 * 0.1 * 0.85 * 0.8));
  assert.equal(scoreMultiplierAtRate(floor, 0.5), 0.01);
  assert.equal(scoreMultiplier(floor), 0.01);
  assert.deepEqual(scoreMultiplierRange(floor), [0.01, 0.01]);
}

function tempoMaps() {
  const identity = TempoMap.identity();
  assert.equal(identity.isIdentity(), true);
  assert.equal(identity.isConstant(), true);
  for (const t of [-5, -1, -0.25, 0, 0.5, 1, 42]) {
    assert.equal(identity.realAtChart(t), t);
    assert.equal(identity.chartAtReal(t), t);
  }
  assert.ok(Math.abs(identity.chartAtRealFrom(-2, 5 - 0.03) - (5 - 2 - 0.03)) < 1e-12);
  assert.equal(identity.realTimeFrom(-2, 0), 2);

  for (const rate of [0.75, 1.5, 0.5, 2]) {
    const tempo = TempoMap.constant(rate);
    assert.equal(tempo.isConstant(), true);
    assert.equal(tempo.isIdentity(), Math.abs(rate - 1) < 1e-9);
    for (const chartS of [-3, -0.5, 0, 0.25, 1, 7]) {
      assert.ok(Math.abs(tempo.rateAtChart(chartS) - rate) < 1e-12);
      assert.ok(Math.abs(tempo.realAtChart(chartS) - chartS / rate) < 1e-12);
      assert.ok(Math.abs(tempo.chartAtReal(chartS) - chartS * rate) < 1e-12);
    }
    for (let step = -60; step <= 240; step += 1) {
      const chartS = step * 0.05;
      const realS = tempo.realAtChart(chartS);
      assert.ok(Math.abs(tempo.chartAtReal(realS) - chartS) < 1e-9);
    }
  }

  const up = TempoMap.linearRamp(1, 1.5, 2);
  assert.equal(up.isIdentity(), false);
  assert.equal(up.isConstant(), false);
  assert.ok(Math.abs(up.rateAtChart(-1) - 1) < 1e-12);
  assert.ok(Math.abs(up.rateAtChart(0) - 1) < 1e-12);
  assert.ok(Math.abs(up.rateAtChart(1) - 1.25) < 1e-12);
  assert.ok(Math.abs(up.rateAtChart(2) - 1.5) < 1e-12);
  assert.ok(Math.abs(up.rateAtChart(10) - 1.5) < 1e-12);
  assert.ok(Math.abs(up.realAtChart(-0.5) - -0.5) < 1e-12);
  const atDuration = up.realAtChart(2);
  assert.ok(Math.abs(atDuration - Math.log(1.5) / 0.25) < 1e-12);
  assert.ok(Math.abs(up.realAtChart(3) - (atDuration + 1 / 1.5)) < 1e-12);
  assert.ok(Math.abs(up.chartAtReal(atDuration + 1 / 1.5) - 3) < 1e-12);
  for (let step = -60; step <= 240; step += 1) {
    const chartS = step * 0.05;
    const realS = up.realAtChart(chartS);
    assert.ok(Math.abs(up.chartAtReal(realS) - chartS) < 1e-9, `ramp roundtrip at ${chartS}`);
  }

  const down = TempoMap.linearRamp(1, 0.75, 1);
  assert.ok(Math.abs(down.rateAtChart(0.5) - 0.875) < 1e-12);
  assert.ok(Math.abs(down.realAtChart(-2) - -2) < 1e-12);
  const downAt = down.realAtChart(1);
  assert.ok(Math.abs(downAt - Math.log(0.75) / -0.25) < 1e-12);
  assert.ok(Math.abs(down.chartAtReal(downAt + 1.5 / 0.75) - 2.5) < 1e-12);

  for (const tempo of [up, down, TempoMap.constant(0.7), TempoMap.linearRamp(2, 0.5, 0.4)]) {
    for (const chartS of [-2, -1, 0, 0.4, 1, 3.5]) {
      const elapsed = tempo.realTimeFrom(-2, chartS);
      const back = tempo.chartAtRealFrom(-2, elapsed);
      assert.ok(Math.abs(back - chartS) < 1e-9, `stream helper roundtrip ${chartS}`);
    }
  }

  assert.equal(TempoMap.constant(0.01).initial, 0.25);
  assert.equal(TempoMap.constant(100).initial, 4);
  assert.equal(TempoMap.constant(Number.NaN).initial, 1);
  assert.equal(TempoMap.constant(Number.POSITIVE_INFINITY).initial, 4);
  const clampedRamp = TempoMap.linearRamp(0.01, 99, 0);
  assert.equal(clampedRamp.initial, 0.25);
  assert.equal(clampedRamp.finalRate, 4);
  assert.equal(clampedRamp.durationS, 1e-3);
  const nanRamp = TempoMap.linearRamp(1, 1.5, Number.NaN);
  assert.ok(Number.isFinite(nanRamp.durationS));
  assert.ok(Number.isFinite(nanRamp.realAtChart(0.01)));
  assert.ok(Number.isFinite(nanRamp.chartAtReal(0.01)));

  assert.equal(TempoMap.fromModState(createModState(), 10).isIdentity(), true);
  const htState = toggleMod(createModState(), 'half_time').state;
  const htTempo = TempoMap.fromModState(htState, 10);
  assert.equal(htTempo.isConstant(), true);
  assert.equal(htTempo.initial, 0.75);
  const wuState = toggleMod(createModState(), 'wind_up').state;
  const wuTempo = TempoMap.fromModState(wuState, 2);
  assert.equal(wuTempo.durationS, 2);
  assert.equal(wuTempo.initial, 1);
  assert.equal(wuTempo.finalRate, 1.5);
}

function sine(channels, sampleRate, seconds, frequency) {
  const frames = Math.round(seconds * sampleRate);
  return Array.from({ length: channels }, (_, channel) => {
    const samples = new Float32Array(frames);
    for (let frame = 0; frame < frames; frame += 1) {
      const phase = channel === 0 ? frame : frame + 2;
      samples[frame] = Math.sin((Math.PI * 2 * frequency * phase) / sampleRate);
    }
    return samples;
  });
}

function zeroCrossingFrequency(samples, sampleRate) {
  const start = Math.max(1, Math.floor(samples.length * 0.1));
  const end = samples.length - Math.floor(samples.length * 0.1);
  let first = null;
  let last = null;
  let crossings = 0;
  for (let frame = start; frame < end; frame += 1) {
    if (samples[frame - 1] <= 0 && samples[frame] > 0) {
      if (first === null) first = frame;
      last = frame;
      crossings += 1;
    }
  }
  if (first === null || last <= first || crossings < 2) return 0;
  return ((crossings - 1) * sampleRate) / (last - first);
}

function wsola() {
  const rate = 48000;
  const input = sine(2, rate, 0.5, 440);
  const identity = wsolaStretchChannels(input, rate, TempoMap.identity());
  assert.equal(identity.length, input[0].length);
  assert.deepEqual(identity.channels[0], input[0]);
  assert.notEqual(identity.channels[0], input[0]);

  assert.deepEqual(wsolaStretchChannels([], rate, TempoMap.constant(0.75)), {
    channels: [],
    length: 0,
  });
  const empty = wsolaStretchChannels([new Float32Array(0)], rate, TempoMap.constant(0.75));
  assert.equal(empty.length, 0);
  assert.equal(empty.channels[0].length, 0);

  for (const [ratio, expectedRatio] of [
    [0.75, input[0].length / 0.75],
    [1.5, input[0].length / 1.5],
  ]) {
    const out = wsolaStretchChannels(input, rate, TempoMap.constant(ratio));
    const outFrames = out.channels[0].length;
    assert.equal(out.length, outFrames);
    assert.ok(Math.abs(outFrames - expectedRatio) <= 2, `ratio=${ratio} frames=${outFrames}`);
    for (const channel of out.channels) {
      assert.equal(channel.length, out.length);
      assert.ok(channel.every((sample) => Number.isFinite(sample) && Math.abs(sample) <= 1));
    }
    const measured = zeroCrossingFrequency(out.channels[0], rate);
    assert.ok(
      Math.abs(measured - 440) / 440 < 0.03,
      `ratio=${ratio} measured=${measured}`,
    );
  }

  const tiny = sine(1, rate, 0.004, 220);
  for (const channels of [1, 2]) {
    const source = channels === 1 ? tiny : [tiny[0], tiny[0]];
    for (const ratio of [0.75, 1.5]) {
      const out = wsolaStretchChannels(source, rate, TempoMap.constant(ratio));
      assert.ok(out.length > 0);
      for (const samples of out.channels) {
        assert.equal(samples.length, out.length);
        assert.ok(samples.every((sample) => Number.isFinite(sample) && Math.abs(sample) <= 1));
      }
    }
  }

  const smallRate = 8000;
  const small = sine(1, smallRate, 0.5, 220)[0];
  for (const tempo of [
    TempoMap.linearRamp(1, 1.5, 0.25),
    TempoMap.linearRamp(1, 0.75, 0.25),
    TempoMap.linearRamp(2, 0.5, 0.1),
  ]) {
    const out = wsolaStretchChannels([small], smallRate, tempo);
    const expected = Math.max(1, Math.round(tempo.realAtChart(small.length / smallRate) * smallRate));
    assert.equal(out.length, expected);
    assert.ok(out.channels[0].every((sample) => Number.isFinite(sample) && Math.abs(sample) <= 1));
  }
}

descriptors();
toggleAndConflicts();
rateParametersAndSnapshots();
urls();
multipliers();
tempoMaps();
wsola();
console.log('viewer mods tests passed');
