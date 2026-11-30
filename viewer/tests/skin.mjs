import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { SkinCatalog, uiUrl } from '../www/skin.mjs';

function response({ text = '', blob = null } = {}, ok = true) {
  return {
    ok,
    text: async () => text,
    blob: async () => blob,
  };
}

async function atlasAndUi() {
  const calls = [];
  const atlasBlob = { kind: 'atlas' };
  const uiBlob = { kind: 'card-select' };
  const catalog = new SkinCatalog(async (url, options) => {
    calls.push([url, options]);
    if (url === '/skin/atlas.json') return response({ text: '{"version":1}' });
    if (url === '/skin/atlas.png') return response({ blob: atlasBlob });
    if (url === uiUrl('card_select')) return response({ blob: uiBlob });
    throw new Error(`unexpected request ${url}`);
  });
  const atlas = await catalog.readAtlas();
  assert.equal(atlas.manifest, '{"version":1}');
  assert.equal(atlas.blob, atlasBlob);
  assert.equal(await catalog.readUi('card_select'), uiBlob);
  assert.deepEqual(calls, [
    ['/skin/atlas.json', { cache: 'no-store' }],
    ['/skin/atlas.png', { cache: 'no-store' }],
    ['/skin/ui/card_select.png', { cache: 'force-cache' }],
  ]);
}

async function missingAssets() {
  const catalog = new SkinCatalog(async (url) => {
    assert.equal(url, '/skin/atlas.json');
    return response({}, false);
  });
  assert.equal(await catalog.readAtlas(), null);
}

function architectureBoundary() {
  const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
  const main = fs.readFileSync(path.join(root, 'www', 'main.js'), 'utf8');
  const skin = fs.readFileSync(path.join(root, 'www', 'skin.mjs'), 'utf8');
  for (const endpoint of ['/skin/atlas.json', '/skin/atlas.png', '/skin/ui/']) {
    assert.equal(main.includes(endpoint), false, `main.js must not own ${endpoint}`);
  }
  assert.equal(skin.includes('document'), false, 'skin catalog must remain DOM-free');
}

await atlasAndUi();
await missingAssets();
architectureBoundary();
assert.equal(uiUrl('main_difas_wh_00'), '/skin/ui/main_difas_wh_00.png');
console.log('skin catalog tests passed');
