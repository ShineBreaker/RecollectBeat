// Run after scripts/build.sh. Only generated 8x8 PNGs and the synthetic chart are used.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { Cdp, ROOT, requireBuild, sleep, startChrome, startServer } from './browser-driver.mjs';

// Executed inside the isolated test origin before the viewer upgrades the v1 database.
async function seed() {
  const canvas = new OffscreenCanvas(8, 8);
  const ctx = canvas.getContext('2d');
  ctx.fillStyle = '#ff7733';
  ctx.fillRect(0, 0, 8, 8);
  const png = await canvas.convertToBlob();
  const manifest = { version: 1, atlas: { width: 8, height: 8 }, sprites: { tap_local: { x: 0, y: 0, w: 8, h: 8 } } };
  await new Promise((resolve, reject) => {
    const request = indexedDB.open('recollectbeat-imports', 1);
    request.onerror = () => reject(request.error);
    request.onupgradeneeded = () => {
      const store = request.result.createObjectStore('skin', { keyPath: 'path' });
      store.put({ path: 'atlas.json', blob: new Blob([JSON.stringify(manifest)]) });
      store.put({ path: 'atlas.png', blob: png });
      // All optional legacy scenes are absent. They must not block the valid atlas.
      const archive = { ir_version: 1, archive: 'gmparts', scenes: [] };
      store.put({ path: 'anim/gmparts.anim.json', blob: new Blob([JSON.stringify(archive)]) });
    };
    request.onsuccess = () => { request.result.close(); resolve(); };
  });
}

async function checkSkin(chart) {
  const viewer = window.__rbViewer;
  const preset = document.querySelector('#skinPreset');
  const first = preset.value;
  await viewer.loadChartText(chart, 'synthetic.json');
  viewer.setTime(2);
  const canvas = new OffscreenCanvas(8, 8);
  const ctx = canvas.getContext('2d');
  ctx.fillStyle = '#53baed';
  ctx.fillRect(0, 0, 8, 8);
  const png = await canvas.convertToBlob();
  const manifest = {
    schema_version: 2, id: 'test', name: 'Synthetic',
    components: [{ id: 'blue', slot: 'note.tap', sprites: { tap_local: 'tap.png' } }],
    presets: [
      { id: 'blue', slots: { 'note.tap': '@self#blue' }, layouts: { gameplay: 'layout.json' } },
      { id: 'plain', slots: { 'note.tap': 'builtin#default' } },
    ],
  };
  const layout = { widgets: [
    { type: 'score', anchor: 'top_left', offset: [20, 200], size: [100, 40] },
    { type: 'custom_widget', instance_id: 'custom_widget:art', anchor: 'top_left', offset: [40, 260], size: [80, 40], props: { image: 'test#tap.png' } },
  ] };
  const data = new DataTransfer();
  data.items.add(new File([JSON.stringify(manifest)], 'skin.json'));
  data.items.add(new File([JSON.stringify(layout)], 'layout.json'));
  data.items.add(new File([png], 'tap.png'));
  const input = document.querySelector('#importZip');
  input.files = data.files;
  input.dispatchEvent(new Event('change'));
  const wait = async value => {
    for (let i = 0; i < 250; i++) {
      await new Promise(resolve => setTimeout(resolve, 40));
      if (!preset.disabled && preset.value === value && viewer.skin().builtin === !value) return;
    }
    throw new Error(JSON.stringify({ value, actual: preset.value, status: viewer.status(), first }));
  };
  await wait('test#blue');
  await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  const hud = document.querySelector('#gameplayHud');
  const words = viewer.hudFrame();
  const ratio = hud.width / hud.clientWidth;
  const dx = words[47] / 1000 * Math.min(hud.clientWidth / 768, hud.clientHeight / 1360);
  const sample = x => hud.getContext('2d').getImageData((x + dx) * ratio, 202 * ratio, 1, 1).data[3];
  // The text casts a shadow but the corners and outer margins must stay transparent.
  const pixels = hud.getContext('2d').getImageData((40 + dx) * ratio, 202 * ratio, 60 * ratio, 36 * ratio).data;
  let alpha = 0;
  for (let i = 3; i < pixels.length; i += 4) alpha = Math.max(alpha, pixels[i]);
  if (!alpha || sample(17) || sample(22) || sample(123)) {
    throw new Error(JSON.stringify({ width: hud.width, height: hud.height, hidden: hud.hidden, ratio, dx, frame: words[2], alpha, samples: [17,22,55,100,123].map(sample) }));
  }
  const sticker = x => hud.getContext('2d').getImageData((x + dx) * ratio, 280 * ratio, 1, 1).data;
  if (sticker(80).join(',') !== '83,186,237,255' || sticker(50)[3] !== 0 || sticker(110)[3] !== 0) {
    throw new Error('The imported square sticker must be centered without stretching');
  }
  const keys = [...preset.options].map(item => item.value);
  const invalid = new DataTransfer();
  invalid.items.add(new File([JSON.stringify(manifest)], 'skin.json'));
  invalid.items.add(new File([JSON.stringify(layout)], 'layout.json'));
  invalid.items.add(new File(['not a PNG'], 'tap.png'));
  input.files = invalid.files;
  input.dispatchEvent(new Event('change'));
  for (let i = 0; i < 250 && !preset.disabled; i++) await new Promise(resolve => setTimeout(resolve, 5));
  await wait('test#blue');
  if (viewer.skin().sprites !== 1) throw new Error('Rejected atlas replaced previous skin');
  for (const value of ['', 'builtin-bar#bar-notes', 'legacy-imported#default', 'test#plain']) {
    preset.value = value;
    preset.dispatchEvent(new Event('change'));
    await wait(value);
  }
  return { first, keys, alpha, words: words.length, frame: words[2], time: words[23] };
}

requireBuild();
const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'viewer-skin-'));
const { child: server, port } = await startServer(dir, null, dir);
let chrome, cdp;
try {
  const browser = await startChrome(dir);
  chrome = browser.child;
  cdp = new Cdp(browser.wsUrl, []);
  await cdp.open();
  const { targetId } = await cdp.send('Target.createTarget', { url: 'about:blank' });
  const { sessionId } = await cdp.send('Target.attachToTarget', { targetId, flatten: true });
  const send = (method, params) => cdp.send(method, params, sessionId);
  await send('Runtime.enable', {});
  const evaluate = async expression => {
    const result = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true, userGesture: true });
    if (result.exceptionDetails) throw new Error(result.exceptionDetails.exception?.description ?? result.exceptionDetails.text);
    return result.result.value;
  };
  const base = `http://127.0.0.1:${port}/`;
  async function visit(page, condition) {
    await send('Page.navigate', { url: base + page });
    for (let i = 0; i < 200; i++) {
      await sleep(100);
      if (await evaluate(`location.href === ${JSON.stringify(base + page)} && (${condition})`)) return;
    }
    throw new Error(await evaluate('document.body.innerText.slice(-600)'));
  }
  await visit('favicon.svg', 'document.readyState === "complete"');
  await evaluate(`(${seed})()`);
  await visit('', 'window.__rbViewer?.ready');
  const chart = fs.readFileSync(path.join(ROOT, 'tests/fixtures/synthetic.json'), 'utf8');
  const result = await evaluate(`(${checkSkin})(${JSON.stringify(chart)})`);
  assert.equal(result.first, 'legacy-imported#default');
  assert.deepEqual(result.keys, ['', 'builtin-bar#bar-notes', 'legacy-imported#default', 'test#blue', 'test#plain']);
  assert.ok(result.alpha > 0, 'score drawn at imported layout location');
  assert.equal(result.words, 64);
  assert.equal(result.frame, 120);
  assert.equal(result.time, 2000);
  await visit('?reload', 'window.__rbViewer?.ready');
  assert.equal(await evaluate('document.querySelector("#skinPreset").value'), 'test#plain');
  assert.equal(await evaluate('window.__rbViewer.skin().builtin'), false);
  const counts = await evaluate(`(async () => {
    const { ImportStore } = await import('./import-store.mjs');
    const store = new ImportStore();
    const db = await store.open();
    return Promise.all(['skins', 'atlases'].map(name => new Promise((resolve, reject) => {
      const query = db.transaction(name).objectStore(name).count();
      query.onsuccess = () => resolve(query.result);
      query.onerror = () => reject(query.error);
    })));
  })()`);
  assert.deepEqual(counts, [2, 4], 'only four valid atlas fingerprints should be cached');
  assert.equal(cdp.events.filter(event => event.method === 'Runtime.exceptionThrown').length, 0);
  console.log('WebGL2 migration, preset switching, HUD pixels and reload passed', result);
} catch (error) {
  console.error(cdp?.events.filter(event => event.method === 'Runtime.exceptionThrown').slice(-2).map(event => event.params.exceptionDetails.exception?.description));
  throw error;
} finally {
  cdp?.close();
  server.kill();
  if (chrome) {
    chrome.kill();
    if (chrome.exitCode === null && chrome.signalCode === null) await new Promise(resolve => chrome.once('exit', resolve));
  }
  fs.rmSync(dir, { recursive: true, force: true, maxRetries: 3 });
}
