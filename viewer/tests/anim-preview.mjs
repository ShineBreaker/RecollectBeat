// Scene-inspector smoke test: load two synthetic AFP scenes through the wasm
// preview API, compare the same scene at zero error, and compare two distinct
// colours at a non-zero error. This exercises the arbitrary-scene path used by
// external .anim.json files, not the gameplay role table.

import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { Cdp, requireBuild, sleep, startChrome, startServer } from './browser-driver.mjs';

function scene(name, color) {
  return {
    name,
    exported_name: name,
    fps: 60,
    rect: [0, 64, 0, 64],
    width: 64,
    height: 64,
    frames: [{ start: 0, count: 2 }, { start: 0, count: 2 }],
    tags: [
      { kind: 'shape', tag_id: 132, index: 0, shape_id: 1, reference: 'patch' },
      {
        kind: 'place_object', tag_id: 127, index: 1, object_id: 1, depth: 1,
        source_tag_id: 1, update: false, projection: 'none',
        transform: { a: 1, b: 0, c: 0, d: 1, tx: 0, ty: 0, tz: 0 },
        mult_color: [1, 1, 1, 1], add_color: [0, 0, 0, 0],
        color_present: false, has_transform: true, has_color: false,
        has_blend: false, has_rotation_origin: false, unhandled_flags: 0,
      },
    ],
    shapes: {
      1: {
        bounds: [0, 64, 0, 64],
        vertex_points: [[0, 0], [64, 0], [64, 64], [0, 64]],
        render_params: [{
          mode: 4, flags: 9, tex_index: 0, tex2_index: 0, tri_count: 6,
          indices: [0, 1, 2, 0, 2, 3], rgba: 'ffffffff', blend_color: color,
        }],
      },
    },
  };
}

async function evaluate(cdp, sessionId, expression) {
  const result = await cdp.send(
    'Runtime.evaluate',
    { expression, returnByValue: true, awaitPromise: true, userGesture: true },
    sessionId,
  );
  if (result.exceptionDetails) {
    const detail = result.exceptionDetails.exception?.description
      ?? result.exceptionDetails.exception?.value
      ?? result.exceptionDetails.text;
    throw new Error(`page exception: ${detail}`);
  }
  return result.result?.value;
}

async function waitFor(cdp, sessionId, expression, timeout = 30000) {
  const deadline = Date.now() + timeout;
  while (Date.now() < deadline) {
    try {
      if (await evaluate(cdp, sessionId, expression)) return;
    } catch {
      // The page is still booting.
    }
    await sleep(100);
  }
  throw new Error(`timeout waiting for ${expression}`);
}

requireBuild();
const dir = await fs.mkdtemp(path.join(os.tmpdir(), 'rb-anim-preview-'));
let server;
let browser;
let cdp;
try {
  const packageJson = {
    ir_version: 1,
    archive: 'gmparts',
    scenes: [scene('red', [1, 0, 0, 1]), scene('blue', [0, 0, 1, 1])],
  };
  await fs.writeFile(path.join(dir, 'gmparts.anim.json'), JSON.stringify(packageJson));
  process.env.RB_ANIM_DIR = dir;
  server = await startServer(dir, '', dir);
  browser = await startChrome(path.join(dir, 'browser'));
  cdp = new Cdp(browser.wsUrl);
  await cdp.open();
  const { targetId } = await cdp.send('Target.createTarget', { url: 'about:blank' });
  const { sessionId } = await cdp.send('Target.attachToTarget', { targetId, flatten: true });
  const base = `http://127.0.0.1:${server.port}`;
  await cdp.send('Page.enable', {}, sessionId);
  await cdp.send('Runtime.enable', {}, sessionId);
  await cdp.send('Page.navigate', { url: `${base}/anim.html` }, sessionId);
  await waitFor(cdp, sessionId, 'window.__rbAnim?.ready');

  const loaded = await evaluate(cdp, sessionId, `window.__rbAnim.loadServer('gmparts', 'red', 'blue')`);
  assert.equal(loaded.frames, 2);
  assert.deepEqual(loaded.scenes, ['red', 'blue']);
  const different = await evaluate(cdp, sessionId, 'window.__rbAnim.diff()');
  assert.ok(different.mean > 1, `different scenes mean=${different.mean}`);
  assert.ok(different.changed > 1000, `different scenes changed=${different.changed}`);

  await evaluate(cdp, sessionId, `window.__rbAnim.loadServer('gmparts', 'red', 'red')`);
  await evaluate(cdp, sessionId, 'window.__rbAnim.setTick(0)');
  const same = await evaluate(cdp, sessionId, 'window.__rbAnim.diff()');
  assert.equal(same.changed, 0, `identical scenes changed=${same.changed}`);
  assert.equal(same.max, 0, `identical scenes max=${same.max}`);

  const rows = await evaluate(cdp, sessionId, 'window.__rbAnim.scan()');
  assert.equal(rows, 2);
  const frame = await evaluate(cdp, sessionId, 'window.__rbAnim.state()');
  assert.equal(frame.frames, 2);

  await evaluate(cdp, sessionId, `window.__rbAnim.loadServer('gmparts', 'red', 'blue')`);
  await evaluate(cdp, sessionId, `window.__rbAnim.useCanvasReference('A', 0)`);
  const refSame = await evaluate(cdp, sessionId, 'window.__rbAnim.diff()');
  assert.equal(refSame.changed, 0, `self reference changed=${refSame.changed}`);
  await evaluate(cdp, sessionId, `window.__rbAnim.useCanvasReference('B', 0)`);
  const refDifferent = await evaluate(cdp, sessionId, 'window.__rbAnim.diff()');
  assert.ok(refDifferent.changed > 1000, `cross reference changed=${refDifferent.changed}`);

  const shot = await cdp.send('Page.captureScreenshot', { format: 'png' }, sessionId);
  assert.ok(Buffer.from(shot.data, 'base64').length > 10_000);
  console.log('animation preview: identical zero, red/blue changed', different.changed);
} finally {
  cdp?.close();
  browser?.child.kill('SIGTERM');
  server?.child.kill('SIGTERM');
  await fs.rm(dir, { recursive: true, force: true, maxRetries: 5, retryDelay: 100 });
}
