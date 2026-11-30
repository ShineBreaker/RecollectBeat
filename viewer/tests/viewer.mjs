import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { ViewerBridge } from '../www/viewer.mjs';

function rawBinding() {
  const calls = [];
  const json = (value) => JSON.stringify(value);
  return {
    calls,
    backend: () => 'fake',
    state_json: () => json({ frame: 12 }),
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
    set_skin: (...args) => {
      calls.push(['set_skin', ...args]);
      return json({ sprites: 4 });
    },
    timeline_json: (bins) => json({ bins, counts: [1, 2] }),
    events_json: (since) => json({ total: since + 1, events: [] }),
    validate_capture: () => json({ ok: true }),
    validate_route_capture: () => json({ ok: true }),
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
  assert.deepEqual(viewer.loaded(), { loaded: true });
  assert.deepEqual(viewer.debug(), { scene: null });
  assert.deepEqual(viewer.diagnostics(), { device_lost: false });
  assert.deepEqual(viewer.runToEnd(), { frame: 60 });
  assert.deepEqual(viewer.setChart('{}', 'chart.json'), { loaded: true, name: 'chart.json' });
  assert.deepEqual(viewer.setOptions(1, 0, true, 'auto', 1), { loaded: true });
  assert.deepEqual(viewer.setSkin('{}', new Uint8Array([0]), 1, 1), { sprites: 4 });
  assert.deepEqual(viewer.timeline(480), { bins: 480, counts: [1, 2] });
  assert.deepEqual(viewer.events(3), { total: 4, events: [] });
  assert.deepEqual(viewer.validateCapture('[]', 0), { ok: true });
  assert.deepEqual(viewer.validateRouteCapture('[]'), { ok: true });
  assert.equal(viewer.needsRender(), true);
  viewer.advance(2);
  viewer.resize(640, 480);
  viewer.setSpeed(1.5);
  viewer.setSkinEnabled(true);
  viewer.setObjectScale(1.1);
  viewer.setMultiFxClassic(false);
  assert.deepEqual(raw.calls, [
    ['set_chart', '{}', 'chart.json'],
    ['set_options', 1, 0, true, 'auto', 1],
    ['set_skin', '{}', new Uint8Array([0]), 1, 1],
    ['advance', 2],
    ['resize', 640, 480],
    ['set_speed', 1.5],
    ['set_skin_enabled', true],
    ['set_object_scale', 1.1],
    ['set_multi_fx_classic', false],
  ]);
}

function optionalExports() {
  const viewer = new ViewerBridge({
    events_json: undefined,
    timeline_json: undefined,
  });
  assert.deepEqual(viewer.events(), { total: 0, events: [] });
  assert.equal(viewer.timeline(480), null);
}

function architectureBoundary() {
  const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
  const main = fs.readFileSync(path.join(root, 'www', 'main.js'), 'utf8');
  for (const suffix of [
    'state_json',
    'loaded_json',
    'debug_json',
    'diagnostics_json',
    'timeline_json',
    'events_json',
    'set_chart',
    'set_options',
  ]) {
    assert.equal(main.includes(suffix), false, `main.js must not own wasm wire method ${suffix}`);
  }
  assert.equal(main.includes("from './viewer.mjs'"), true);
}

adapterContract();
optionalExports();
architectureBoundary();
console.log('viewer bridge tests passed');
