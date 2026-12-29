import assert from 'node:assert/strict';
import {
  EVENT_KIND,
  PACKED_EVENTS_HEADER,
  PACKED_EVENT_STRIDE,
  ViewerBridge,
} from '../www/viewer.mjs';

function packedSnapshot(rows, total = rows.length) {
  const packed = new Float64Array(PACKED_EVENTS_HEADER + rows.length * PACKED_EVENT_STRIDE);
  packed[0] = total;
  packed[1] = rows.length;
  rows.forEach((row, index) => {
    const values = row.length >= PACKED_EVENT_STRIDE ? row : [...row, 1];
    packed.set(values, PACKED_EVENTS_HEADER + index * PACKED_EVENT_STRIDE);
  });
  return packed;
}

function rawBinding() {
  const calls = [];
  const json = (value) => JSON.stringify(value);
  return {
    calls,
    collection_key: () => "fixture",
    apply_collection() {},
    backend: () => 'fake',
    state_json: () => json({ frame: 12 }),
    hud_json: () => json({ loaded: true, frame: 12 }),
    calibration_json: (audioDriven, contaminated) => {
      calls.push(['calibration_json', audioDriven, contaminated]);
      return json({
        status: audioDriven ? (contaminated ? 'mixed_offset' : 'insufficient') : 'no_audio',
      });
    },
    loaded_json: () => json({ loaded: true }),
    debug_json: () => json({ scene: null }),
    diagnostics_json: () => json({ device_lost: false }),
    run_to_end: () => json({ frame: 60 }),
    set_chart: (text, name) => {
      calls.push(['set_chart', text, name]);
      return json({ loaded: true, name });
    },
    set_options: (...args) => {
      calls.push(['set_options', ...args]);
      return json({ loaded: true });
    },
    set_mods: (payload) => {
      calls.push(['set_mods', payload]);
      return json({ loaded: true });
    },
    set_skin: (...args) => {
      calls.push(['set_skin', ...args]);
      return json({ sprites: 4 });
    },
    timeline_json: (bins) => json({ bins, counts: [1, 2] }),
    events_json: (since) => json({ total: since + 1, events: [] }),
    events_packed: (since) => packedSnapshot([
      [since + 7, 1, 42, EVENT_KIND.tailKeep, 3, 11, -12, 1],
    ], since + 1),
    sfx_schedule_packed: () => Float64Array.from([2, 90, 0, 0, 1, 120, 1, 3, 0]),
    validate_capture: () => json({ ok: true }),
    validate_route_capture: () => json({ ok: true }),
    analyze_chart_json: (text, corpus) => {
      calls.push(['analyze_chart_json', text, corpus]);
      return json({ axes: { volume: 4 }, tags: ['bpm_changes'] });
    },
    needs_render: () => true,
    advance: (time) => calls.push(['advance', time]),
    resize: (...args) => calls.push(['resize', ...args]),
    set_speed: (speed) => calls.push(['set_speed', speed]),
    set_skin_enabled: (enabled) => calls.push(['set_skin_enabled', enabled]),
    set_object_scale: (scale) => calls.push(['set_object_scale', scale]),
    set_multi_fx_classic: (classic) => calls.push(['set_multi_fx_classic', classic]),
  };
}

function adapterContract() {
  const raw = rawBinding();
  const viewer = new ViewerBridge(raw);
  assert.equal(viewer.backend(), 'fake');
  assert.deepEqual(viewer.state(), { frame: 12 });
  assert.deepEqual(viewer.hud(), { loaded: true, frame: 12 });
  assert.deepEqual(viewer.calibration(false, false), { status: 'no_audio' });
  assert.deepEqual(viewer.calibration(true, false), { status: 'insufficient' });
  assert.deepEqual(viewer.calibration(true, true), { status: 'mixed_offset' });
  assert.deepEqual(new ViewerBridge({ ...raw, hud_json: undefined }).hud(), { frame: 12 });
  assert.deepEqual(viewer.loaded(), { loaded: true });
  assert.deepEqual(viewer.debug(), { scene: null });
  assert.deepEqual(viewer.diagnostics(), { device_lost: false });
  assert.deepEqual(viewer.runToEnd(), { frame: 60 });
  assert.deepEqual(viewer.analyzeChart('{}', ['{}']), { axes: { volume: 4 }, tags: ['bpm_changes'] });
  assert.deepEqual(viewer.setChart('{}', 'chart.json'), { loaded: true, name: 'chart.json' });
  assert.deepEqual(viewer.setOptions(1, 0, true, 'auto', 1), { loaded: true });
  assert.deepEqual(viewer.setMods({ enabled: ['half_time'] }), { loaded: true });
  assert.deepEqual(viewer.setSkin('{}', new Uint8Array([0]), 1, 1), { sprites: 4 });
  assert.deepEqual(viewer.timeline(480), { bins: 480, counts: [1, 2] });
  assert.deepEqual(viewer.events(3), { total: 4, events: [] });
  const packed = viewer.eventsPacked(3);
  assert.ok(packed instanceof Float64Array);
  assert.equal(packed[0], 4);
  assert.equal(packed[1], 1);
  assert.deepEqual(
    [...packed.subarray(PACKED_EVENTS_HEADER, PACKED_EVENTS_HEADER + PACKED_EVENT_STRIDE)],
    [10, 1, 42, EVENT_KIND.tailKeep, 3, 11, -12, 1],
  );
  assert.deepEqual([...viewer.sfxSchedule()], [2, 90, 0, 0, 1, 120, 1, 3, 0]);
  assert.deepEqual(viewer.validateCapture('[]', 0), { ok: true });
  assert.deepEqual(viewer.validateRouteCapture('[]'), { ok: true });
  assert.equal(viewer.needsRender(), true);
  viewer.step(1.5);
  viewer.advance(2);
  viewer.resize(640, 480);
  viewer.setSpeed(1.5);
  viewer.setSkinEnabled(true);
  viewer.setObjectScale(1.1);
  viewer.setMultiFxClassic(false);
  assert.deepEqual(raw.calls, [
    ['calibration_json', false, false],
    ['calibration_json', true, false],
    ['calibration_json', true, true],
    ['analyze_chart_json', '{}', '["{}"]'],
    ['set_chart', '{}', 'chart.json'],
    ['set_options', 1, 0, 1, 'auto', 1],
    ['set_mods', '{"enabled":["half_time"]}'],
    ['set_skin', '{}', new Uint8Array([0]), 1, 1],
    ['advance', 1.5],
    ['advance', 2],
    ['resize', 640, 480],
    ['set_speed', 1.5],
    ['set_skin_enabled', 1],
    ['set_object_scale', 1.1],
    ['set_multi_fx_classic', 0],
  ]);
}

function audioBeforeDraw() {
  const calls = [];
  const viewer = new ViewerBridge({
    step(time) { calls.push(time); return 42; },
    draw_pending() { calls.push('draw'); },
  });
  assert.equal(viewer.advance(1, total => calls.push(total)), 42);
  assert.equal(viewer.advance(2), 42);
  assert.deepEqual(calls, [1, 42, 'draw', 2, 'draw']);
  assert.equal(viewer.step(2.5, total => calls.push(total)), 42);
  assert.deepEqual(calls, [1, 42, 'draw', 2, 'draw', 2.5, 42]);
  assert.throws(() => viewer.advance(3, () => { throw new Error('audio'); }), /audio/);
  assert.equal(calls.at(-1), 'draw');
  const legacy = new ViewerBridge({ advance() {}, events_json: since => {
    assert.equal(since, 0xffffffff);
    return { total: 5, events: [] };
  } });
  assert.equal(legacy.advance(4), 5);
}

function optionalExports() {
  const viewer = new ViewerBridge({
    events_json: undefined,
    events_packed: undefined,
    sfx_schedule_packed: undefined,
    timeline_json: undefined,
  });
  assert.deepEqual(viewer.events(), { total: 0, events: [] });
  assert.equal(viewer.eventsPacked(), null);
  assert.equal(viewer.sfxSchedule(), null);
  assert.equal(viewer.timeline(480), null);
  assert.equal(viewer.calibration(true, false), null);
  assert.equal(viewer.analyzeChart('{}'), null);
  const legacyMods = new ViewerBridge({ loaded_json: () => JSON.stringify({ loaded: false }) });
  assert.deepEqual(legacyMods.setMods({ enabled: [] }), { loaded: false });
}

function legacyEventFallback() {
  let requested = null;
  const viewer = new ViewerBridge({
    events_json: since => {
      requested = since;
      return JSON.stringify({ total: 2, events: [[12, 0, 1, 'hit', 0, 4, 5]] });
    },
  });
  assert.equal(viewer.eventsPacked(1), null);
  assert.deepEqual(viewer.events(1), {
    total: 2,
    events: [[12, 0, 1, 'hit', 0, 4, 5]],
  });
  assert.equal(requested, 1);
}

function perspectiveBinding() {
  const calls = [];
  const viewer = new ViewerBridge({
    set_perspective(...args) { calls.push(args); },
  });
  viewer.setPerspective(true, 50, 30, 1.1);
  viewer.setPerspective(false, 45, 0, 1);
  assert.deepEqual(calls, [
    [true, 50, 30, 1.1],
    [false, 45, 0, 1],
  ]);
}

adapterContract();
audioBeforeDraw();
optionalExports();
legacyEventFallback();
perspectiveBinding();
console.log('viewer bridge tests passed');
