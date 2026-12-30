import assert from 'node:assert/strict';
import './skin-presets.mjs';
import { SkinCatalog, uiUrl } from '../www/skin.mjs';

function response({ text = '', blob = null, json = null } = {}, ok = true) {
  return {
    ok,
    text: async () => text,
    blob: async () => blob,
    json: async () => json ?? JSON.parse(text),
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
    return response({}, false);
  });
  assert.equal(await catalog.readAtlas(), null);
}

async function builtinFallback() {
  const calls = [];
  const svgBlob = { kind: 'atlas-svg' };
  const catalog = new SkinCatalog(async (url, options) => {
    calls.push(url);
    if (url === '/skin/atlas.json') return response({}, false);
    if (url === '/ui/atlas.json') return response({ text: '{"version":1,"builtin":true}' });
    if (url === '/ui/atlas.svg') return response({ blob: svgBlob });
    throw new Error(`unexpected request ${url}`);
  });
  const atlas = await catalog.readAtlas();
  assert.equal(atlas.manifest, '{"version":1,"builtin":true}');
  assert.equal(atlas.blob, svgBlob);
  assert.equal(atlas.builtin, true);
  assert.deepEqual(calls, ['/skin/atlas.json', '/ui/atlas.json', '/ui/atlas.svg']);
}

async function httpErrors() {
  const catalog = new SkinCatalog(async (url) => {
    if (url === '/anim/index.json') return { ok: false, status: 503 };
    if (url === '/anim/demo.anim.json') return { ok: false, status: 404 };
    return { ok: false, status: 502 };
  });
  await assert.rejects(() => catalog.animationArchives(), (error) => {
    assert.equal(error.i18nKey, 'skin_error.animation_index');
    assert.equal(error.i18nParams.status, 503);
    return true;
  });
  await assert.rejects(() => catalog.animationScene('demo'), (error) => {
    assert.equal(error.i18nKey, 'skin_error.archive_http');
    assert.equal(error.i18nParams.archive, 'demo');
    assert.equal(error.i18nParams.status, 404);
    return true;
  });
  await assert.rejects(() => catalog.animationTexture('demo', 'tex'), (error) => {
    assert.equal(error.i18nKey, 'skin_error.texture_http');
    assert.deepEqual(error.i18nParams, { archive: 'demo', name: 'tex', status: 502 });
    return true;
  });
}

async function builtinPacks() {
  const manifestBlob = { kind: 'skin-json' };
  const atlasBlob = { kind: 'atlas-png' };
  const catalog = new SkinCatalog(async (url) => {
    if (url === '/ui/packs/index.json') return response({ json: { packs: ['builtin-bar'] } });
    if (url === '/ui/packs/builtin-bar/skin.json') return response({ blob: manifestBlob });
    if (url === '/ui/packs/builtin-bar/atlas.png') return response({ blob: atlasBlob });
    return response({}, false);
  });
  const packs = await catalog.readBuiltinPacks();
  assert.deepEqual([...packs.keys()], ['builtin-bar']);
  assert.equal(packs.get('builtin-bar').get('skin.json'), manifestBlob);
  assert.equal(packs.get('builtin-bar').get('atlas.png'), atlasBlob);
}

await atlasAndUi();
await missingAssets();
await builtinFallback();
await builtinPacks();
await httpErrors();
assert.equal(uiUrl('main_difas_wh_00'), '/skin/ui/main_difas_wh_00.png');
console.log('skin catalog tests passed');
